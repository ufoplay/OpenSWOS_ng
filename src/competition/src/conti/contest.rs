//! The career club in its cup's game contest (upstream src/world_conti.c `ct_gamein`,
//! `reported`, `ct_gplace`, `ct_gend`): the rounds it gets past or loses there, its group's
//! place, the next stage's list as the real draw.

use std::cmp::Reverse;

use openswos_world_rules_resource::{ContinentalCups, Draw, RoundKind, Route};

use super::edition::main_round;
use super::season_end::contest_id;
use super::{Conti, EDITION_MARK, EditionResult, RESULTS, round_spec, rounds_of};
use crate::rules_library::below;

/// A contest's groups at most (`16`).
const MOST_GROUPS: usize = 16;

/// A contest's group's clubs at least (`2`).
const LEAST_GROUP_SIZE: usize = 2;

/// A contest's group's clubs at most (`16`).
const MOST_GROUP_SIZE: usize = 16;

/// A group stage's matches against each other club when its round says none (`2`: home and
/// away).
const DEFAULT_GROUNDS: u8 = 2;

/// The groups of a Libertadores-style stage whose knockout is drawn after it (`ng == 8`).
const SEEDED_GROUPS: usize = 8;

/// A group winner's points' scale, a draw for ties below it (`* 64 + below(64)`).
const POINTS_SCALE: u32 = 64;

/// The draws of the runners-up while one meets its own group's winner (`50`).
const RUNNER_UP_DRAWS: usize = 50;

/// The group end's mix of the career club's place into the generator (`2654435761`, Knuth's
/// multiplicative hash).
const PLACE_MIX: u32 = 2_654_435_761;

/// A group stage of the game's contest, in the game's order: `groups` groups of `size` rows,
/// each row's team word (the Mod's) and one count of its (`ng`, `gs`, `word`, and `played` or
/// `pts`).
#[derive(Debug, Clone, Copy)]
pub struct ContestGroups<'a> {
    /// Its groups.
    pub groups: usize,
    /// Each group's rows.
    pub size: usize,
    /// Each row's team word.
    pub words: &'a [u16],
    /// Each row's matches played ([`Conti::group_place`]) or points ([`Conti::group_end`]).
    pub counts: &'a [u16],
}

impl ContestGroups<'_> {
    /// Whether its shape is one the engine takes: 1 to 16 groups of 2 to 16.
    fn fits(&self) -> bool {
        (1..=MOST_GROUPS).contains(&self.groups)
            && (LEAST_GROUP_SIZE..=MOST_GROUP_SIZE).contains(&self.size)
    }

    /// Row `row`'s team word, 0 past the words.
    fn word(&self, row: usize) -> u16 {
        self.words.get(row).copied().unwrap_or_default()
    }

    /// Row `row`'s count, 0 past the counts.
    fn count(&self, row: usize) -> u16 {
        self.counts.get(row).copied().unwrap_or_default()
    }
}

/// A forced group place (a test build's data, `CONTI_GPLACE`), 0 none.
fn forced_place(cups: &ContinentalCups) -> usize {
    cups.forced
        .and_then(|forced| forced.group_place)
        .map_or(0, usize::from)
}

/// `rows`' byte `row`, 0 past them.
fn row_at(rows: &[u8], row: usize) -> u8 {
    rows.get(row).copied().unwrap_or_default()
}

/// `byte` into `list`'s place `place`, while there is room.
fn put(list: &mut [u8], place: usize, byte: u8) {
    if let Some(slot) = list.get_mut(place) {
        *slot = byte;
    }
}

impl Conti {
    /// A knockout round of the career club's cup's game contest decided (`ct_gamein`): `id` the
    /// contest's id, `next` its next round there counted from the cup's main round (none: none
    /// left), `won` whether it won the contest. The rounds it got past are won; none left, its
    /// round is lost (its final won when `won`; a group stage's its last place). The edition
    /// played again up to its next game; false when the segment is not the contest's round.
    pub fn game_in(
        &mut self,
        cups: &ContinentalCups,
        id: u8,
        (next, won): (Option<u8>, bool),
    ) -> bool {
        if self.edition.mark != EDITION_MARK {
            return false;
        }
        let Some(segment) = &self.segment else {
            return false;
        };
        if !segment.live && !segment.main {
            return false;
        }
        let (cup, round) = (usize::from(segment.cup), usize::from(segment.round));
        let Some(main) = main_round(cups, cup) else {
            return false;
        };
        // A knockout main round's cup has no contest id, 0: the caller passes only the main
        // round's contest, with its id, 0 or not.
        if contest_id(cups, cup) != id {
            return false;
        }
        let next = next.map(|next| main + usize::from(next));
        if next.is_some_and(|next| next <= round || next >= rounds_of(cups, cup)) {
            // (its other leg, or not this contest's)
            return false;
        }
        let spec = round_spec(cups, cup, round);
        match next {
            Some(next) => {
                for passed in round..next {
                    self.push_result(cup, passed, 1);
                }
            }
            None => {
                let value = match spec.kind {
                    RoundKind::Groups => spec.group_size,
                    RoundKind::Knockout => u8::from(spec.winners == Route::Champion && won),
                };
                self.push_result(cup, round, value);
            }
        }
        self.run(cups, true);
        true
    }

    /// The career club's result `value` of cup `cup`'s round `round` kept, while there is room.
    fn push_result(&mut self, cup: usize, round: usize, value: u8) {
        let count = usize::from(self.edition.results_count);
        if count >= RESULTS {
            return;
        }
        self.edition.results[count] = EditionResult {
            cup: u8::try_from(cup).unwrap_or(u8::MAX),
            round: u8::try_from(round).unwrap_or(u8::MAX),
            value,
        };
        self.edition.results_count += 1;
    }

    /// Whether the career club's result of cup `cup`'s round `round` is kept (`reported`).
    fn reported(&self, cup: usize, round: usize) -> bool {
        self.edition.results[..usize::from(self.edition.results_count).min(RESULTS)]
            .iter()
            .any(|result| usize::from(result.cup) == cup && usize::from(result.round) == round)
    }

    /// The career club's place in its complete group of cup `cup`'s game contest, `contest`'s
    /// counts its matches played (`ct_gplace`): once, its main round a group stage of
    /// `contest`'s shape; 0 none, not yet.
    #[must_use]
    pub fn group_place(
        &self,
        cups: &ContinentalCups,
        cup: usize,
        contest: ContestGroups<'_>,
    ) -> u8 {
        let manager = self.edition.manager;
        if self.edition.mark != EDITION_MARK || manager == 0 || cup >= cups.cups.len() {
            return 0;
        }
        let Some(main) = main_round(cups, cup) else {
            return 0;
        };
        let spec = round_spec(cups, cup, main);
        if spec.kind != RoundKind::Groups || self.reported(cup, main) {
            return 0;
        }
        let ContestGroups { groups, size, .. } = contest;
        if groups != usize::from(spec.groups)
            || size != usize::from(spec.group_size)
            || !contest.fits()
        {
            return 0;
        }
        let grounds = if spec.grounds == 0 {
            DEFAULT_GROUNDS
        } else {
            spec.grounds
        };
        let need = (size - 1) * usize::from(grounds);
        for group in 0..groups {
            let first = group * size;
            let Some(place) = (0..size).rposition(|row| contest.word(first + row) == manager)
            else {
                continue;
            };
            if (0..size).any(|row| usize::from(contest.count(first + row)) != need) {
                // (its group not complete)
                return 0;
            }
            let forced = forced_place(cups);
            let place = if forced != 0 && forced <= size {
                forced
            } else {
                place + 1
            };
            return u8::try_from(place).unwrap_or_default();
        }
        0
    }

    /// A group stage of cup `cup`'s game contest ended (`ct_gend`), `contest`'s counts its
    /// points, `rows` each place's row in the game's table: the career club's place in its
    /// group, 0 none. Its next stage's list written into `list` as the real draw: a
    /// Libertadores-style knockout's (8 groups, drawn [`Draw::Seed12`]) the winners by points,
    /// each against a drawn runner-up of another group; a league stage's top clubs into a
    /// round drawn [`Draw::Place`].
    pub fn group_end(
        &mut self,
        cups: &ContinentalCups,
        cup: usize,
        contest: ContestGroups<'_>,
        rows: &mut [u8],
        list: &mut [u8],
    ) -> u8 {
        if cup >= cups.cups.len() || !contest.fits() {
            return 0;
        }
        let ContestGroups { groups, size, .. } = contest;
        let manager = self.edition.manager;
        let mut place = 0;
        let mut manager_group = 0;
        for group in 0..groups {
            for row in 0..size {
                if manager != 0 && contest.word(group * size + row) == manager {
                    place = row + 1;
                    manager_group = group;
                }
            }
        }
        let forced = forced_place(cups);
        if place != 0 && forced != 0 && forced <= size {
            // (the club's row moved to that place, so the game's qualifiers agree)
            let first = manager_group * size;
            if first + size <= rows.len() {
                rows.swap(first + place - 1, first + forced - 1);
            }
            place = forced;
        }
        if let Some(main) = main_round(cups, cup)
            && main + 1 < rounds_of(cups, cup)
        {
            let next = round_spec(cups, cup, main + 1);
            if groups == SEEDED_GROUPS
                && next.kind == RoundKind::Knockout
                && next.draw == Draw::Seed12
            {
                self.seeded_list(contest, rows, (place, list));
            }
            let stage = usize::from(round_spec(cups, cup, main).league_stage);
            if stage != 0 && next.draw == Draw::Place {
                let mut at = 0;
                for group in 0..groups {
                    let first = group * size;
                    for row in 0..stage / 2 {
                        put(list, at, row_at(rows, first + stage - 1 - row));
                        put(list, at + 1, row_at(rows, first + row));
                        at += 2;
                    }
                }
            }
        }
        u8::try_from(place).unwrap_or_default()
    }

    /// A Libertadores-style round of 16 into `list`: the 8 group winners ordered by points
    /// (ties drawn), each at home in the second leg against a runner-up drawn from another
    /// group (50 draws; the last kept), the generator mixed with the edition's seed and the
    /// career club's `place` first.
    fn seeded_list(
        &mut self,
        contest: ContestGroups<'_>,
        rows: &[u8],
        (place, list): (usize, &mut [u8]),
    ) {
        let size = contest.size;
        let mut winners: [(u8, usize, u32); SEEDED_GROUPS] = [(0, 0, 0); SEEDED_GROUPS];
        let mut runners_up: [(u8, usize); SEEDED_GROUPS] = [(0, 0); SEEDED_GROUPS];
        for (group, (winner, runner_up)) in winners.iter_mut().zip(&mut runners_up).enumerate() {
            let first = group * size;
            let key = u32::from(contest.count(first)) * POINTS_SCALE
                + below(&mut self.work.rng, POINTS_SCALE);
            *winner = (row_at(rows, first), group, key);
            *runner_up = (row_at(rows, first + 1), group);
        }
        // (a stable sort, as the original's insertion sort)
        winners.sort_by_key(|winner| Reverse(winner.2));
        let place = u32::try_from(place).unwrap_or_default();
        self.work.rng ^= self
            .edition
            .seed
            .wrapping_add(place.wrapping_mul(PLACE_MIX));
        for _ in 0..RUNNER_UP_DRAWS {
            for index in (1..SEEDED_GROUPS).rev() {
                let bound = u32::try_from(index + 1).unwrap_or(u32::MAX);
                let other = usize::try_from(below(&mut self.work.rng, bound)).unwrap_or_default();
                runners_up.swap(index, other);
            }
            if winners
                .iter()
                .zip(&runners_up)
                .all(|(winner, runner_up)| winner.1 != runner_up.1)
            {
                break;
            }
        }
        for (index, (winner, runner_up)) in winners.iter().zip(&runners_up).enumerate() {
            put(list, 2 * index, runner_up.0);
            put(list, 2 * index + 1, winner.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{ContinentalRound, ForcedPlaces, TieLevel};

    use super::*;
    use crate::conti::Segment;
    use crate::conti::fixture::{cups, group_stage, knockout};
    use crate::round_rules::ONE_MATCH_EXTRA_TIME;

    /// The fixture's contest id.
    const CONTEST: u8 = 5;

    /// The career club's team word.
    const MANAGER: u16 = 0x0105;

    /// The fixture's cups, each with its contest.
    fn contest_cups() -> ContinentalCups {
        let mut cups = cups();
        for cup in &mut cups.cups {
            cup.contest_id = Some(CONTEST);
        }
        cups
    }

    /// An engine with an edition under way, the career club's, its segment cup `cup`'s round
    /// `round`, `main` and `live`.
    fn under_way((cup, round): (u8, u8), (main, live): (bool, bool)) -> Conti {
        let mut conti = Conti::new();
        conti.edition.mark = EDITION_MARK;
        conti.edition.manager = MANAGER;
        conti.segment = Some(Segment {
            cup,
            round,
            kind: RoundKind::Knockout,
            main,
            live,
            legs: ONE_MATCH_EXTRA_TIME,
            level: TieLevel::Penalties,
            month: 0,
            position: 0,
            clubs: Vec::new(),
        });
        conti
    }

    /// The results kept: cup, round, value.
    fn results(conti: &Conti) -> Vec<(u8, u8, u8)> {
        conti.edition.results[..usize::from(conti.edition.results_count)]
            .iter()
            .map(|result| (result.cup, result.round, result.value))
            .collect()
    }

    #[test]
    fn a_contest_s_rounds_got_past_are_won() {
        let cups = contest_cups();
        let mut conti = under_way((1, 0), (true, false));
        assert!(conti.game_in(&cups, CONTEST, (Some(1), false)));
        assert_eq!(results(&conti), vec![(1, 0, 1)]);
    }

    #[test]
    fn a_contest_s_last_round_is_lost_or_its_final_won() {
        let cups = contest_cups();
        let mut conti = under_way((0, 1), (true, false));
        assert!(conti.game_in(&cups, CONTEST, (None, true)));
        assert_eq!(results(&conti), vec![(0, 1, 1)], "the final won");
        let mut conti = under_way((0, 1), (false, true));
        assert!(conti.game_in(&cups, CONTEST, (None, false)));
        assert_eq!(results(&conti), vec![(0, 1, 0)]);
        let mut conti = under_way((1, 0), (true, false));
        assert!(conti.game_in(&cups, CONTEST, (None, false)));
        assert_eq!(
            results(&conti),
            vec![(1, 0, 2)],
            "a group stage's last place"
        );
    }

    #[test]
    fn a_game_not_the_contest_s_round_is_ignored() {
        let cups = contest_cups();
        for (mut conti, id, next) in [
            (under_way((1, 0), (false, false)), CONTEST, None),
            (under_way((1, 0), (true, false)), CONTEST + 1, None),
            (under_way((1, 1), (false, true)), CONTEST, Some(1)),
            (under_way((1, 0), (true, false)), CONTEST, Some(2)),
        ] {
            assert!(!conti.game_in(&cups, id, (next, false)));
            assert_eq!(results(&conti), vec![]);
        }
        let mut conti = under_way((1, 0), (true, false));
        conti.edition.mark = 0;
        assert!(!conti.game_in(&cups, CONTEST, (None, false)), "no edition");
        conti.edition.mark = EDITION_MARK;
        let mut plain = contest_cups();
        plain.cups[1].contest_id = None;
        assert!(!conti.game_in(&plain, CONTEST, (None, false)), "not its id");
        assert_eq!(results(&conti), vec![]);
        assert!(
            conti.game_in(&plain, 0, (None, false)),
            "a knockout main round's: no contest id"
        );
        assert_ne!(results(&conti), vec![]);
    }

    #[test]
    fn a_complete_group_gives_the_career_club_s_place_once() {
        let mut cups = contest_cups();
        let mut conti = under_way((1, 0), (true, false));
        let words = [1, 2, 3, MANAGER];
        let groups = |counts| ContestGroups {
            groups: 2,
            size: 2,
            words: &words,
            counts,
        };
        assert_eq!(conti.group_place(&cups, 1, groups(&[2, 2, 2, 2])), 2);
        assert_eq!(
            conti.group_place(&cups, 1, groups(&[2, 2, 2, 1])),
            0,
            "not yet"
        );
        let mut other = groups(&[2; 4]);
        other.groups = 1;
        assert_eq!(conti.group_place(&cups, 1, other), 0, "another shape");
        assert_eq!(
            conti.group_place(&cups, 0, groups(&[2; 4])),
            0,
            "a knockout"
        );
        cups.forced = Some(ForcedPlaces {
            entry: None,
            second: None,
            group_place: Some(1),
        });
        assert_eq!(conti.group_place(&cups, 1, groups(&[2; 4])), 1, "forced");
        conti.push_result(1, 0, 2);
        assert_eq!(conti.group_place(&cups, 1, groups(&[2; 4])), 0, "reported");
    }

    #[test]
    fn a_group_end_gives_the_career_club_s_place_its_row_moved_when_forced() {
        let mut cups = contest_cups();
        let mut conti = under_way((1, 0), (true, false));
        let words = [1, 2, MANAGER, 4];
        let contest = ContestGroups {
            groups: 2,
            size: 2,
            words: &words,
            counts: &[0; 4],
        };
        let mut rows = [0, 1, 2, 3];
        let mut list = [0xFF; 64];
        assert_eq!(conti.group_end(&cups, 1, contest, &mut rows, &mut list), 1);
        cups.forced = Some(ForcedPlaces {
            entry: None,
            second: None,
            group_place: Some(2),
        });
        assert_eq!(conti.group_end(&cups, 1, contest, &mut rows, &mut list), 2);
        assert_eq!(rows, [0, 1, 3, 2]);
        assert_eq!(list, [0xFF; 64], "no list of a knockout drawn in order");
        assert_eq!(conti.group_end(&cups, 2, contest, &mut rows, &mut list), 0);
    }

    #[test]
    fn a_libertadores_round_of_16_pairs_winners_by_points_with_other_groups_runners_up() {
        let mut cups = contest_cups();
        cups.cups[1].rounds = vec![
            ContinentalRound {
                main: true,
                ..group_stage(9, (8, 2), Route::Round { cup: 1, round: 1 })
            },
            knockout(11, Draw::Seed12, 16, Route::Champion),
        ];
        let mut conti = under_way((1, 0), (true, false));
        let words: Vec<u16> = (1..=16).collect();
        let points: Vec<u16> = (0..16).map(|row| row / 2 * 3).collect();
        let contest = ContestGroups {
            groups: 8,
            size: 2,
            words: &words,
            counts: &points,
        };
        for seed in 1..20 {
            conti.work.rng = seed;
            let mut rows: Vec<u8> = (0..16).collect();
            let mut list = [0xFF; 64];
            assert_eq!(conti.group_end(&cups, 1, contest, &mut rows, &mut list), 0);
            let winners: Vec<u8> = list[..16].iter().skip(1).step_by(2).copied().collect();
            assert_eq!(winners, vec![14, 12, 10, 8, 6, 4, 2, 0], "by points");
            for pair in list[..16].chunks(2) {
                assert_eq!(pair[0] % 2, 1, "a runner-up");
                assert_ne!(pair[0] / 2, pair[1] / 2, "of another group");
            }
            assert_eq!(list[16..], [0xFF; 48]);
        }
    }

    #[test]
    fn a_league_stage_s_top_clubs_meet_by_place() {
        let mut cups = contest_cups();
        cups.cups[1].rounds = vec![
            ContinentalRound {
                main: true,
                league_stage: 4,
                ..group_stage(9, (2, 4), Route::Round { cup: 1, round: 1 })
            },
            knockout(11, Draw::Place, 8, Route::Champion),
        ];
        let mut conti = Conti::new();
        let mut rows: Vec<u8> = (10..18).collect();
        let mut list = [0xFF; 64];
        let contest = ContestGroups {
            groups: 2,
            size: 4,
            words: &[0; 8],
            counts: &[0; 8],
        };
        assert_eq!(conti.group_end(&cups, 1, contest, &mut rows, &mut list), 0);
        assert_eq!(list[..8], [13, 10, 12, 11, 17, 14, 16, 15]);
        assert_eq!(list[8], 0xFF);
    }
}
