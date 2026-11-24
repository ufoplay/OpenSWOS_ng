//! The knockouts' tie model (upstream src/rules/sr_gplay.c `gp_better`, `gp_str2`, `gp_tie`,
//! `gp_series`): which club is the better placed, a club's strength by its place and tier, a
//! tie decided by the strengths (the host 10% up, level now and then), a best of three. The
//! season end's ties and a contest's at its build share it.
//!
//! Copyright (c) 2026 Davide Lorigliola, Ben Baker. MIT licence (`LICENSE-MIT` beside this
//! module).

use super::play::{Club, place, tier};
use crate::competition::rules_library::generator::below;
use crate::competition::rules_library::table::{Row, Tables};

/// A tie's host: as listed (the first club), the better placed, drawn, neutral.
pub(super) const HOST_LISTED: u8 = 0;
/// See [`HOST_LISTED`].
pub(super) const HOST_BETTER: u8 = 1;
/// See [`HOST_LISTED`].
pub(super) const HOST_DRAWN: u8 = 2;
/// See [`HOST_LISTED`].
pub(super) const HOST_NEUTRAL: u8 = 3;

/// A tie level after its regulation time: the better placed through; extra time and penalties;
/// extra time, then the better placed; penalties; away goals then penalties; away goals then the
/// better placed.
pub(super) const LEVEL_BETTER: u8 = 0;
/// See [`LEVEL_BETTER`].
pub(super) const LEVEL_EXTRA_TIME_PENALTIES: u8 = 1;
/// See [`LEVEL_BETTER`].
pub(super) const LEVEL_EXTRA_TIME_BETTER: u8 = 2;
/// See [`LEVEL_BETTER`].
pub(super) const LEVEL_PENALTIES: u8 = 3;
/// See [`LEVEL_BETTER`].
pub(super) const LEVEL_AWAY_BETTER: u8 = 5;

/// A club's strength's base, its place's share and its tier's toll.
const STRENGTH_BASE: i32 = 30;
/// See [`STRENGTH_BASE`].
const STRENGTH_PLACE: i32 = 40;
/// See [`STRENGTH_BASE`].
const STRENGTH_TIER: i32 = 25;
/// The weakest strength.
const STRENGTH_FLOOR: i32 = 5;

/// The home side's strength, by tenths (11/10).
const HOME_TENTHS: i32 = 11;
/// A tenth's whole.
const TENTHS: i32 = 10;

/// A tie's legs: a single match, two, a best of three.
pub(super) const ONE_LEG: u8 = 1;
/// See [`ONE_LEG`].
pub(super) const TWO_LEGS: u8 = 2;
/// See [`ONE_LEG`].
pub(super) const SERIES: u8 = 3;

/// A coin toss's sides (a drawn host).
const COIN: u32 = 2;

/// Extra time and penalties: each side's strength counts twice in its own odds.
const OWN_WEIGHT: u32 = 2;

/// The odds in 100 of a single match level, and of two legs.
const LEVEL_SINGLE: u32 = 22;
/// See [`LEVEL_SINGLE`].
const LEVEL_LEGS: u32 = 12;

/// A percentage's whole.
const PERCENT: u32 = 100;

/// A series' games: best of three.
const SERIES_GAMES: usize = 3;
/// The wins that take a series.
const SERIES_WINS: u8 = 2;

/// The tie model over a league's tables.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ties<'t> {
    /// The tables.
    pub(super) tables: &'t Tables,
    /// The better record hosts within a division (a play-off's flag 2, `by_rec`).
    pub(super) by_record: bool,
}

impl Ties<'_> {
    /// Club `club`'s row.
    fn row(&self, club: Club) -> Row {
        self.tables.row(index(tier(club)), index(place(club)))
    }

    /// Whether club `a` is better placed than club `b` (upstream `gp_better`): the higher tier,
    /// then, by record within a division when the spec says (points, wins, goal difference,
    /// goals), the better place.
    pub(super) fn better(&self, a: Club, b: Club) -> bool {
        if tier(a) != tier(b) {
            return tier(a) < tier(b);
        }
        if self.by_record {
            let (x, y) = (self.row(a), self.row(b));
            let difference = |row: &Row| i32::from(row.goals_for) - i32::from(row.goals_against);
            if x.points != y.points {
                return x.points > y.points;
            }
            if x.won != y.won {
                return x.won > y.won;
            }
            if difference(&x) != difference(&y) {
                return difference(&x) > difference(&y);
            }
            if x.goals_for != y.goals_for {
                return x.goals_for > y.goals_for;
            }
        }
        place(a) < place(b)
    }

    /// Club `club`'s strength (upstream `gp_str2`): by its place in its division and its tier,
    /// 10% up at home, squared.
    pub(super) fn strength(&self, club: Club, home: bool) -> u32 {
        let clubs = i32::try_from(self.tables.count(index(tier(club)))).expect("32 clubs");
        let mut strength = STRENGTH_BASE + STRENGTH_PLACE * (clubs - place(club)) / clubs.max(1)
            - STRENGTH_TIER * tier(club);
        strength = strength.max(STRENGTH_FLOOR);
        if home {
            strength = strength * HOME_TENTHS / TENTHS;
        }
        (strength * strength).cast_unsigned()
    }

    /// A tie between `a` (the single match's host, the first leg's home club, as listed) and
    /// `b` (upstream `gp_tie`), drawn from `rng`: the better placed hosting the single match or
    /// the return leg (`host` 1, or 3 neutral), or drawn (2); level 22 times in 100 (one leg) or
    /// 12, then the better placed through, or extra time and penalties, close to a coin toss;
    /// else by the strengths.
    pub(super) fn tie(
        &self,
        rng: &mut u32,
        (a, b): (Club, Club),
        legs: u8,
        host: u8,
        level: u8,
    ) -> Club {
        let (mut home, mut other) = (a, b);
        if host == HOST_BETTER || host == HOST_NEUTRAL {
            if self.better(b, a) {
                (home, other) = (b, a);
            }
            if legs == TWO_LEGS || host == HOST_NEUTRAL {
                (home, other) = (other, home);
            }
        } else if host == HOST_DRAWN && below(rng, COIN) != 0 {
            (home, other) = (b, a);
        }
        let advantage = if legs == ONE_LEG {
            (host != HOST_NEUTRAL).then_some(home)
        } else {
            Some(other)
        };
        let mut home_strength = self.strength(home, advantage == Some(home));
        let mut other_strength = self.strength(other, advantage == Some(other));
        let odds = if legs == ONE_LEG {
            LEVEL_SINGLE
        } else {
            LEVEL_LEGS
        };
        if below(rng, PERCENT) < odds {
            let better_placed = if self.better(home, other) {
                home
            } else {
                other
            };
            if [LEVEL_BETTER, LEVEL_EXTRA_TIME_BETTER, LEVEL_AWAY_BETTER].contains(&level) {
                return better_placed;
            }
            let (x, y) = (self.strength(home, false), self.strength(other, false));
            home_strength = x.wrapping_mul(OWN_WEIGHT).wrapping_add(y);
            other_strength = x.wrapping_add(y.wrapping_mul(OWN_WEIGHT));
        }
        if below(rng, home_strength.wrapping_add(other_strength)) < home_strength {
            home
        } else {
            other
        }
    }

    /// A best of three (upstream `gp_series`), drawn from `rng`: games 1 and 3 at the better
    /// placed's.
    pub(super) fn series(&self, rng: &mut u32, (a, b): (Club, Club), level: u8) -> Club {
        let home = if self.better(a, b) { a } else { b };
        let other = if home == a { b } else { a };
        let (mut home_wins, mut other_wins) = (0, 0);
        for game in 0..SERIES_GAMES {
            if home_wins >= SERIES_WINS || other_wins >= SERIES_WINS {
                break;
            }
            let pair = if game == 1 {
                (other, home)
            } else {
                (home, other)
            };
            if self.tie(rng, pair, ONE_LEG, HOST_LISTED, level) == home {
                home_wins += 1;
            } else {
                other_wins += 1;
            }
        }
        if home_wins == SERIES_WINS {
            home
        } else {
            other
        }
    }
}

/// An index of the tables (never below 0 where the C reads).
pub(super) fn index(value: i32) -> usize {
    usize::try_from(value).expect("an index of the tables")
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{rows, tables, tables_of};
    use super::super::play::club_at;
    use super::*;

    /// A seed whose first draw below `bound` meets `wanted`.
    fn seed_where(bound: u32, wanted: impl Fn(u32) -> bool) -> u32 {
        (0..)
            .find(|&seed| {
                let mut state = seed;
                wanted(below(&mut state, bound))
            })
            .expect("a seed")
    }

    #[test]
    fn the_better_placed_is_the_higher_tier_then_the_place_or_the_record() {
        let counts = [4, 4];
        let mut better_record = rows(&counts);
        // The 3rd of division 1 level on points with the 2nd, more wins.
        better_record[1][2].points = better_record[1][1].points;
        better_record[1][2].won += 1;
        let tables = tables_of(&counts, better_record);
        let mut ties = Ties {
            tables: &tables,
            by_record: false,
        };
        assert!(ties.better(club_at(0, 3), club_at(1, 0)));
        assert!(!ties.better(club_at(1, 0), club_at(0, 3)));
        assert!(ties.better(club_at(1, 1), club_at(1, 2)));
        ties.by_record = true;
        assert!(ties.better(club_at(1, 2), club_at(1, 1)));
        assert!(ties.better(club_at(1, 0), club_at(1, 1)), "more points");
        assert_eq!(index(3), 3);
    }

    #[test]
    fn a_club_s_strength_is_its_place_and_tier_squared() {
        let tables = tables(&[4, 4, 4, 4]);
        let ties = Ties {
            tables: &tables,
            by_record: false,
        };
        // 30 + 40 * (4 - 0) / 4 = 70, 77 at home.
        assert_eq!(ties.strength(club_at(0, 0), false), 70 * 70);
        assert_eq!(ties.strength(club_at(0, 0), true), 77 * 77);
        // 30 + 40 * 1 / 4 - 25 = 15.
        assert_eq!(ties.strength(club_at(1, 3), false), 15 * 15);
        // Below the floor: 5.
        assert_eq!(ties.strength(club_at(3, 3), false), 5 * 5);
    }

    #[test]
    fn a_tie_level_after_its_time_goes_to_the_better_placed_by_its_level() {
        let tables = tables(&[4, 4]);
        let ties = Ties {
            tables: &tables,
            by_record: false,
        };
        let (better, worse) = (club_at(0, 0), club_at(1, 3));
        let level = seed_where(PERCENT, |percent| percent < LEVEL_SINGLE);
        let mut rng = level;
        let pair = (worse, better);
        assert_eq!(
            ties.tie(&mut rng, pair, ONE_LEG, HOST_LISTED, LEVEL_BETTER),
            better
        );
        // Extra time and penalties: close to a coin toss, the strengths' draw.
        let (mut rng, mut state) = (level, level);
        below(&mut state, PERCENT);
        let (x, y) = (ties.strength(worse, false), ties.strength(better, false));
        let (home, other) = (2 * x + y, x + 2 * y);
        let expected = if below(&mut state, home + other) < home {
            worse
        } else {
            better
        };
        let level = LEVEL_EXTRA_TIME_PENALTIES;
        assert_eq!(
            ties.tie(&mut rng, pair, ONE_LEG, HOST_LISTED, level),
            expected
        );
        assert_eq!(rng, state);
    }

    #[test]
    fn a_tie_decided_in_its_time_goes_by_the_strengths_the_host_up() {
        let tables = tables(&[4, 4]);
        let ties = Ties {
            tables: &tables,
            by_record: false,
        };
        let (better, worse) = (club_at(0, 1), club_at(1, 0));
        let decided = seed_where(PERCENT, |percent| percent >= LEVEL_LEGS.max(LEVEL_SINGLE));
        for (legs, host) in [
            (ONE_LEG, HOST_LISTED),
            (TWO_LEGS, HOST_BETTER),
            (ONE_LEG, HOST_NEUTRAL),
        ] {
            let (mut rng, mut state) = (decided, decided);
            below(&mut state, PERCENT);
            // The better placed hosts the single match, the return leg; none at neutral.
            let (home, other) = if legs == TWO_LEGS || host == HOST_NEUTRAL {
                (worse, better)
            } else if host == HOST_BETTER {
                (better, worse)
            } else {
                (worse, better)
            };
            let advantage = if legs == ONE_LEG {
                (host != HOST_NEUTRAL).then_some(home)
            } else {
                Some(other)
            };
            let x = ties.strength(home, advantage == Some(home));
            let y = ties.strength(other, advantage == Some(other));
            let expected = if below(&mut state, x + y) < x {
                home
            } else {
                other
            };
            let won = ties.tie(&mut rng, (worse, better), legs, host, LEVEL_BETTER);
            assert_eq!(won, expected, "{legs} {host}");
            assert_eq!(rng, state);
        }
    }

    #[test]
    fn a_drawn_host_tosses_a_coin_first() {
        let tables = tables(&[4]);
        let ties = Ties {
            tables: &tables,
            by_record: false,
        };
        let (a, b) = (club_at(0, 0), club_at(0, 1));
        for (coin, pair) in [(0, (a, b)), (1, (b, a))] {
            let seed = seed_where(COIN, |side| side == coin);
            let mut rng = seed;
            let drawn = ties.tie(&mut rng, (a, b), ONE_LEG, HOST_DRAWN, LEVEL_BETTER);
            let mut state = seed;
            below(&mut state, COIN);
            assert_eq!(
                ties.tie(&mut state, pair, ONE_LEG, HOST_LISTED, LEVEL_BETTER),
                drawn
            );
            assert_eq!(rng, state);
        }
    }

    #[test]
    fn a_series_is_best_of_three_its_games_1_and_3_at_the_better_placed_s() {
        let tables = tables(&[6]);
        let ties = Ties {
            tables: &tables,
            by_record: false,
        };
        let (better, worse) = (club_at(0, 1), club_at(0, 4));
        for seed in 0..50 {
            let mut rng = seed;
            let mut wins = [0u8; 2];
            for game in 0..SERIES_GAMES {
                if wins.contains(&SERIES_WINS) {
                    break;
                }
                let pair = if game == 1 {
                    (worse, better)
                } else {
                    (better, worse)
                };
                let won = ties.tie(&mut rng, pair, ONE_LEG, HOST_LISTED, LEVEL_BETTER);
                wins[usize::from(won != better)] += 1;
            }
            let expected = if wins[0] == SERIES_WINS {
                better
            } else {
                worse
            };
            let mut series = seed;
            assert_eq!(
                ties.series(&mut series, (worse, better), LEVEL_BETTER),
                expected
            );
            assert_eq!(series, rng);
        }
    }
}
