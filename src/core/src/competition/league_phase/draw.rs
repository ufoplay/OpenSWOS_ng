//! The league phase's draw (upstream src/league_phase.c `LeaguePhase_Draw`, `draw`, `bij`,
//! `schedule`, `matching`, `match6`; the Mod's lp36.py `draw`, `_bijection`, `_schedule`,
//! `_matching`, `draw6`). Four pots: for each ordered pair of pots, in a random order, a
//! one-to-one "p hosts q" found by backtracking (never a rematch, a club of its own country, a
//! third opponent of one country); then the matchdays, perfect matchings of the matches, the club
//! with the fewest choices first. Six pots: a perfect matching for every pair of pots (its own
//! included), each club's 6 matches turned 3 home and 3 away by walks along them, then 6
//! matchdays. Its random numbers are its own, seeded by the caller, so a season replays the same.

use super::{CLUBS, Calendar, DAY_MATCHES, Format, MATCHES, OPPONENTS, club_byte};

/// The generator's multiplier (`s_rng * 1103515245u + 12345u`).
const MULTIPLIER: u32 = 1_103_515_245;

/// The generator's increment.
const INCREMENT: u32 = 12_345;

/// How far the generator's state is shifted for a draw, and its product.
const HALF: u32 = 16;

/// The ordered pairs of the four pots (4 x 4).
const FOUR_POT_PAIRS: usize = 16;

/// How far an ordered pair's first pot is shifted in its number.
const PAIR_SHIFT: u8 = 2;

/// The second pot's bits of an ordered pair's number.
const PAIR_MASK: u8 = 3;

/// The pairs of the six pots, its own included (6 + 5 + ... + 1).
const SIX_POT_PAIRS: usize = 21;

/// A draw's attempts with every rule held.
const STRICT_ATTEMPTS: usize = 1000;

/// A draw's attempts with a rule relaxed.
const RELAXED_ATTEMPTS: usize = 200;

/// The schedule's tries of its matchdays.
const SCHEDULE_TRIES: usize = 200;

/// A matchday's matching's steps at most.
const MATCHING_STEPS: u32 = 20_000;

/// A club's choices before any (above its 8 matches).
const NO_CHOICE: usize = 99;

/// A club of a pair of six pots taken as the first's.
const FIRST_SIDE: u8 = 1;

/// A club of a pair of six pots taken as the second's.
const SECOND_SIDE: u8 = 2;

/// How far a draw relaxed the country rules when no draw held them all (upstream
/// `LeaguePhase_Relaxed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Relaxation {
    /// Every rule held.
    None,
    /// The cap of 2 opponents of one country dropped.
    CountryCap,
    /// The own country dropped too.
    OwnCountry,
}

impl Relaxation {
    /// Every relaxation, in upstream's order.
    const ALL: [Self; 3] = [Self::None, Self::CountryCap, Self::OwnCountry];
}

/// A league phase drawn: how far it relaxed, its matches matchday by matchday (positions, pot
/// order).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Drawn {
    /// How far the country rules were relaxed.
    pub relaxed: Relaxation,
    /// The matches: 144 (four pots), 108 (six).
    pub calendar: Calendar,
}

/// The draw (upstream `LeaguePhase_Draw`): `countries` of the 36 clubs in pot order (a byte
/// equal for one country), in `format`, from `seed`. A field no draw fits (too many clubs of one
/// country) is drawn with the country rules relaxed, the cap of 2 first, then the own country.
/// None when none was found at all.
#[must_use]
pub fn draw(countries: &[u8; CLUBS], format: Format, seed: u32) -> Option<Drawn> {
    let mut state = Draw::new(countries, seed);
    for relaxed in Relaxation::ALL {
        state.relax = relaxed;
        if let Some(matches) = state.draw(format) {
            return Some(Drawn {
                relaxed,
                calendar: Calendar::new(matches).expect("the draw's clubs and matches"),
            });
        }
    }
    None
}

/// The draw's state (upstream's statics): its generator, the clubs' countries, how far it
/// relaxed, each club's opponents so far, the matches found, their matchdays.
struct Draw<'a> {
    /// The generator (`s_rng`).
    rng: u32,
    /// The clubs' countries, in pot order (`s_country`).
    countries: &'a [u8; CLUBS],
    /// How far the rules are relaxed (`s_relax`).
    relax: Relaxation,
    /// Each club's opponents so far (`s_opp`, `s_nopp`).
    opponents: [Vec<u8>; CLUBS],
    /// The matches found (`s_m`, `s_nm`).
    matches: Vec<[u8; 2]>,
}

/// A pair of four pots' one-to-one (upstream `s_P`, `s_f`, `s_used`, `s_same`, `s_Q`): the
/// first pot's clubs in a random order, the second pot's club each hosts, the second pot's clubs
/// taken.
struct Bijection {
    /// The first pot's clubs, shuffled.
    hosts: [u8; super::FOUR_POT_CLUBS],
    /// The second pot's club each hosts.
    visitors: [u8; super::FOUR_POT_CLUBS],
    /// The clubs taken.
    used: [bool; CLUBS],
    /// Both pots the same.
    same: bool,
    /// The second pot.
    pot: usize,
}

/// The matchdays' matching (upstream `s_left`, `s_free`, `s_day`, `s_steps`, `s_nday`).
struct Matching {
    /// The matches not on a day yet.
    left: Vec<bool>,
    /// The clubs without a match this matchday.
    free: [bool; CLUBS],
    /// This matchday's matches.
    day: Vec<usize>,
    /// Its steps.
    steps: u32,
}

impl<'a> Draw<'a> {
    /// A draw of `countries` from `seed`.
    fn new(countries: &'a [u8; CLUBS], seed: u32) -> Self {
        Self {
            rng: seed,
            countries,
            relax: Relaxation::None,
            opponents: std::array::from_fn(|_| Vec::with_capacity(OPPONENTS)),
            matches: Vec::with_capacity(MATCHES),
        }
    }

    /// A number below `bound` (upstream `below`), 0 for none.
    fn below(&mut self, bound: u32) -> u32 {
        self.rng = self.rng.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT);
        if bound == 0 {
            0
        } else {
            ((self.rng >> HALF) * bound) >> HALF
        }
    }

    /// `items` shuffled (upstream `shuffle`).
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for index in (1..items.len()).rev() {
            let other = self.below(u32::try_from(index + 1).expect("36 at most"));
            items.swap(index, usize::try_from(other).expect("below the index"));
        }
    }

    /// The opponents of `club` so far of country `country` (upstream `same_country`).
    fn of_country(&self, club: u8, country: u8) -> usize {
        self.opponents[usize::from(club)]
            .iter()
            .filter(|&&opponent| self.countries[usize::from(opponent)] == country)
            .count()
    }

    /// Whether `club` may meet `opponent` (upstream `fits`): not again, not its own country, at
    /// most 2 opponents of one country (both sides); relaxed, the cap dropped, then the own
    /// country.
    fn fits(&self, club: u8, opponent: u8) -> bool {
        if self.opponents[usize::from(club)].contains(&opponent) {
            return false;
        }
        let country = |club: u8| self.countries[usize::from(club)];
        if self.relax < Relaxation::OwnCountry && country(club) == country(opponent) {
            return false;
        }
        self.relax >= Relaxation::CountryCap
            || (self.of_country(club, country(opponent)) < super::COUNTRY_OPPONENTS
                && self.of_country(opponent, country(club)) < super::COUNTRY_OPPONENTS)
    }

    /// `club` and `opponent` meet (upstream `link`).
    fn link(&mut self, club: u8, opponent: u8) {
        self.opponents[usize::from(club)].push(opponent);
        self.opponents[usize::from(opponent)].push(club);
    }

    /// `club` and `opponent` do not meet after all (upstream `unlink`).
    fn unlink(&mut self, club: u8, opponent: u8) {
        self.opponents[usize::from(club)].pop();
        self.opponents[usize::from(opponent)].pop();
    }

    /// One draw (upstream `draw`): its attempts, each the matches then their matchdays; none
    /// when every attempt failed.
    fn draw(&mut self, format: Format) -> Option<Vec<[u8; 2]>> {
        let attempts = if self.relax == Relaxation::None {
            STRICT_ATTEMPTS
        } else {
            RELAXED_ATTEMPTS
        };
        for _ in 0..attempts {
            for opponents in &mut self.opponents {
                opponents.clear();
            }
            self.matches.clear();
            let found = match format {
                Format::FourPots => self.four_pots(),
                Format::SixPots => self.six_pots(),
            };
            if found && let Some(calendar) = self.schedule(format.matchdays()) {
                return Some(calendar);
            }
        }
        None
    }

    /// The four pots' matches (upstream `draw`'s first branch): each ordered pair of pots, in a
    /// random order, its one-to-one.
    fn four_pots(&mut self) -> bool {
        let pot_clubs = super::FOUR_POT_CLUBS;
        let mut order: [u8; FOUR_POT_PAIRS] = std::array::from_fn(club_byte);
        self.shuffle(&mut order);
        for pair in order {
            let (first, second) = (
                usize::from(pair >> PAIR_SHIFT),
                usize::from(pair & PAIR_MASK),
            );
            let mut bijection = Bijection {
                hosts: std::array::from_fn(|index| club_byte(pot_clubs * first + index)),
                visitors: [0; super::FOUR_POT_CLUBS],
                used: [false; CLUBS],
                same: first == second,
                pot: second,
            };
            self.shuffle(&mut bijection.hosts);
            if !self.bijection(&mut bijection, 0) {
                return false;
            }
            for (&host, &visitor) in bijection.hosts.iter().zip(&bijection.visitors) {
                self.matches.push([host, visitor]);
            }
        }
        true
    }

    /// The one-to-one from host `index` on (upstream `bij`): each host's candidates of the second
    /// pot, shuffled, tried in turn.
    fn bijection(&mut self, bijection: &mut Bijection, index: usize) -> bool {
        let pot_clubs = super::FOUR_POT_CLUBS;
        if index == pot_clubs {
            return true;
        }
        let host = bijection.hosts[index];
        let mut candidates = Vec::with_capacity(pot_clubs);
        for visitor in (pot_clubs * bijection.pot..pot_clubs * (bijection.pot + 1)).map(club_byte) {
            if bijection.used[usize::from(visitor)] || !self.fits(host, visitor) {
                continue;
            }
            if bijection.same {
                // Same pot: not itself, not each other's.
                let back = (0..index).any(|earlier| {
                    bijection.hosts[earlier] == visitor && bijection.visitors[earlier] == host
                });
                if visitor == host || back {
                    continue;
                }
            }
            candidates.push(visitor);
        }
        self.shuffle(&mut candidates);
        for visitor in candidates {
            // A pair linked deeper may rule it out now.
            if !self.fits(host, visitor) {
                continue;
            }
            bijection.visitors[index] = visitor;
            bijection.used[usize::from(visitor)] = true;
            self.link(host, visitor);
            if self.bijection(bijection, index + 1) {
                return true;
            }
            self.unlink(host, visitor);
            bijection.used[usize::from(visitor)] = false;
        }
        false
    }

    /// The six pots' matches (upstream `draw`'s second branch): every pair of pots, in a random
    /// order, a perfect matching; then each club's matches turned 3 at home by walks along them.
    fn six_pots(&mut self) -> bool {
        let pots = super::SIX_POTS;
        let mut pairs = Vec::with_capacity(SIX_POT_PAIRS);
        for first in 0..pots {
            for second in first..pots {
                pairs.push(club_byte(first * pots + second));
            }
        }
        self.shuffle(&mut pairs);
        for pair in pairs {
            let (first, second) = (usize::from(pair) / pots, usize::from(pair) % pots);
            let mut sides = [0u8; CLUBS];
            if !self.matching_of_pots(first, second, &mut sides, 0) {
                return false;
            }
        }
        let mut meets = [[false; CLUBS]; CLUBS];
        for (club, opponents) in self.opponents.iter().enumerate() {
            for &opponent in opponents {
                meets[club][usize::from(opponent)] = true;
            }
        }
        for start in 0..CLUBS {
            while meets[start].iter().any(|&meet| meet) {
                let mut at = start;
                while let Some(next) = meets[at].iter().position(|&meet| meet) {
                    meets[at][next] = false;
                    meets[next][at] = false;
                    self.matches.push([club_byte(at), club_byte(next)]);
                    at = next;
                }
            }
        }
        self.matches.len() == Format::SixPots.matches()
    }

    /// A perfect matching of pots `first` and `second` (upstream `match6`), `taken` of the
    /// pairs' clubs so far, `sides` the clubs taken (on the first pot's side, the second's).
    fn matching_of_pots(
        &mut self,
        first: usize,
        second: usize,
        sides: &mut [u8; CLUBS],
        taken: usize,
    ) -> bool {
        let pot_clubs = super::SIX_POT_CLUBS;
        let host = (pot_clubs * first..pot_clubs * (first + 1)).find(|&club| sides[club] == 0);
        let Some(host) = host.filter(|_| taken != pot_clubs) else {
            return true;
        };
        let host = club_byte(host);
        let mut candidates: Vec<u8> = (pot_clubs * second..pot_clubs * (second + 1))
            .map(club_byte)
            .filter(|&visitor| {
                visitor != host && sides[usize::from(visitor)] == 0 && self.fits(host, visitor)
            })
            .collect();
        self.shuffle(&mut candidates);
        let step = if first == second { 2 } else { 1 };
        for visitor in candidates {
            // Two pots: each once; one pot: both of the pair at once.
            sides[usize::from(host)] = FIRST_SIDE;
            sides[usize::from(visitor)] |= SECOND_SIDE;
            self.link(host, visitor);
            if self.matching_of_pots(first, second, sides, taken + step) {
                return true;
            }
            self.unlink(host, visitor);
            sides[usize::from(host)] = 0;
            sides[usize::from(visitor)] &= !SECOND_SIDE;
        }
        false
    }

    /// The matches into `days` matchdays of 18 (upstream `schedule`): each try its days, each a
    /// perfect matching of the matches left; none after every try.
    fn schedule(&mut self, days: usize) -> Option<Vec<[u8; 2]>> {
        for _ in 0..SCHEDULE_TRIES {
            let mut calendar = Vec::with_capacity(days * DAY_MATCHES);
            let mut matching = Matching {
                left: vec![true; self.matches.len()],
                free: [true; CLUBS],
                day: Vec::with_capacity(DAY_MATCHES),
                steps: 0,
            };
            let mut scheduled = 0;
            while scheduled < days {
                matching.free = [true; CLUBS];
                matching.steps = 0;
                matching.day.clear();
                if !self.matching(&mut matching) {
                    break;
                }
                for &found in &matching.day {
                    matching.left[found] = false;
                    calendar.push(self.matches[found]);
                }
                scheduled += 1;
            }
            if scheduled == days {
                return Some(calendar);
            }
        }
        None
    }

    /// Whether the match `found` is left and both its clubs free.
    fn open(&self, matching: &Matching, found: usize) -> bool {
        let [home, away] = self.matches[found];
        matching.left[found] && matching.free[usize::from(home)] && matching.free[usize::from(away)]
    }

    /// The open matches of `club` (upstream `choices`'s count).
    fn choices(&self, matching: &Matching, club: u8) -> usize {
        (0..self.matches.len())
            .filter(|&found| self.matches[found].contains(&club) && self.open(matching, found))
            .count()
    }

    /// A matchday's perfect matching (upstream `matching`): the free club with the fewest
    /// choices first, its open matches shuffled, tried in turn; none past its steps.
    fn matching(&mut self, matching: &mut Matching) -> bool {
        let mut club = None;
        let mut best = NO_CHOICE;
        for free in (0..CLUBS).map(club_byte) {
            if matching.free[usize::from(free)] {
                let choices = self.choices(matching, free);
                if choices < best {
                    best = choices;
                    club = Some(free);
                }
            }
        }
        let Some(club) = club else {
            // Every club has its match.
            return true;
        };
        matching.steps += 1;
        if matching.steps > MATCHING_STEPS {
            return false;
        }
        let mut candidates: Vec<usize> = (0..self.matches.len())
            .filter(|&found| self.matches[found].contains(&club) && self.open(matching, found))
            .take(OPPONENTS)
            .collect();
        self.shuffle(&mut candidates);
        for found in candidates {
            let [home, away] = self.matches[found];
            matching.free[usize::from(home)] = false;
            matching.free[usize::from(away)] = false;
            matching.day.push(found);
            if self.matching(matching) {
                return true;
            }
            matching.day.pop();
            matching.free[usize::from(home)] = true;
            matching.free[usize::from(away)] = true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CheckFault, check};
    use super::*;

    /// 36 clubs of 18 countries, two each, a pair in two pots.
    fn pairs() -> [u8; CLUBS] {
        std::array::from_fn(|club| club_byte(club % 18))
    }

    #[test]
    fn the_generator_is_the_mod_s() {
        let countries = pairs();
        let mut draw = Draw::new(&countries, 1);
        // 1 * 1103515245 + 12345 = 1103527590; its upper half times 36, shifted.
        assert_eq!(draw.below(36), ((1_103_527_590u32 >> 16) * 36) >> 16);
        assert_eq!(draw.below(0), 0);
    }

    #[test]
    fn a_four_pot_draw_holds_every_rule() {
        let countries = pairs();
        let drawn = draw(&countries, Format::FourPots, 7).expect("drawn");
        assert_eq!(drawn.relaxed, Relaxation::None);
        assert_eq!(drawn.calendar.matches().len(), MATCHES);
        assert_eq!(check(&countries, Format::FourPots, &drawn.calendar), Ok(()));
        assert_eq!(
            draw(&countries, Format::FourPots, 7),
            Some(drawn),
            "the same seed"
        );
    }

    #[test]
    fn a_six_pot_draw_holds_every_rule() {
        let countries = pairs();
        let drawn = draw(&countries, Format::SixPots, 11).expect("drawn");
        assert_eq!(drawn.relaxed, Relaxation::None);
        assert_eq!(drawn.calendar.matches().len(), Format::SixPots.matches());
        assert_eq!(check(&countries, Format::SixPots, &drawn.calendar), Ok(()));
    }

    #[test]
    fn a_field_of_too_many_of_one_country_is_drawn_relaxed() {
        // Half the field one country: no club of it can avoid its own.
        let mut countries = pairs();
        countries[..18].fill(0);
        let drawn = draw(&countries, Format::SixPots, 3).expect("drawn");
        assert_eq!(drawn.relaxed, Relaxation::OwnCountry);
        assert_eq!(
            check(&countries, Format::SixPots, &drawn.calendar),
            Err(CheckFault::OwnCountry)
        );
    }
}
