//! The 36-club league phase of a world's European cups (upstream src/league_phase.c; docs/PLAN.md
//! M5 #9b6). The UEFA format from 2024-25 as the SWOS 96/97 Mod plays it (tools/lp36.py, MIT,
//! Davide Lorigliola: `draw`, `_bijection`, `_schedule`, `_matching`, `draw6`, `check`, `lp_rank`):
//! 36 clubs dealt into pots by strength ([`pots`]), each meeting 8 different opponents, one at
//! home and one away from each of 4 pots of 9 (the Conference League: 6, one from each of 6 pots
//! of 6, 3 at home), never a club of its own country, at most 2 of one country, on matchdays of
//! 18 matches ([`draw`]); one table of 36 ([`rank`]). The draw's rules are checked by [`check`].
//! In the engine (#9b6b), a contest the world plays so has its stage of 2 groups of 18 played as
//! the league phase ([`stage_start`], [`pair`], [`all_played`], [`after_result`], [`sort`],
//! [`final_table`], [`seed_knockouts`], [`knockout_drawn`], [`stage_days`]).

mod draw;
mod engine;

use thiserror::Error;

pub use draw::{Drawn, Relaxation, draw};
pub(crate) use engine::seed_knockouts;
#[cfg(test)]
pub(crate) use engine::testing;
pub use engine::{
    Cards, CareerResult, NoPhaseHost, PhaseContests, PhaseError, PhaseHost, after_result,
    all_played, awaits_round_of_16, final_table, knockout_drawn, pair, showing, sort, stage_days,
    stage_start,
};

/// The clubs of a league phase (`LEAGUE_PHASE_CLUBS`).
pub const CLUBS: usize = 36;

/// A league phase's matches at most (`LEAGUE_PHASE_MATCHES`: 4 pots, 8 matchdays of 18).
pub const MATCHES: usize = 144;

/// The matches of a matchday: every club once.
pub const DAY_MATCHES: usize = CLUBS / 2;

/// The opponents a club meets at most (4 pots: 8).
const OPPONENTS: usize = 8;

/// A league phase's format: its pots and matchdays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// The Champions League's and the Europa League's: 4 pots of 9, 8 matchdays, a club one
    /// opponent at home and one away from each pot.
    FourPots,
    /// The Conference League's: 6 pots of 6, 6 matchdays, a club one opponent from each pot, 3
    /// at home.
    SixPots,
}

/// The clubs of a pot of four.
const FOUR_POT_CLUBS: usize = 9;

/// The pots of the four-pot format.
const FOUR_POTS: usize = 4;

/// The clubs of a pot of six.
const SIX_POT_CLUBS: usize = 6;

/// The pots of the six-pot format.
const SIX_POTS: usize = 6;

/// The clubs of one country a pot of four takes, while others are left.
const FOUR_POT_CAP: usize = 3;

/// The clubs of one country a pot of six takes, while others are left.
const SIX_POT_CAP: usize = 2;

/// The matchdays of the four-pot format.
const FOUR_POT_DAYS: usize = 8;

/// The matchdays of the six-pot format.
const SIX_POT_DAYS: usize = 6;

impl Format {
    /// Its clubs a pot.
    #[must_use]
    pub const fn pot_clubs(self) -> usize {
        match self {
            Self::FourPots => FOUR_POT_CLUBS,
            Self::SixPots => SIX_POT_CLUBS,
        }
    }

    /// Its pots.
    #[must_use]
    pub const fn pots(self) -> usize {
        match self {
            Self::FourPots => FOUR_POTS,
            Self::SixPots => SIX_POTS,
        }
    }

    /// The clubs of one country a pot takes while others are left (upstream's `cap`).
    const fn pot_cap(self) -> usize {
        match self {
            Self::FourPots => FOUR_POT_CAP,
            Self::SixPots => SIX_POT_CAP,
        }
    }

    /// Its matchdays: each club's matches.
    #[must_use]
    pub const fn matchdays(self) -> usize {
        match self {
            Self::FourPots => FOUR_POT_DAYS,
            Self::SixPots => SIX_POT_DAYS,
        }
    }

    /// Its matches: 144 (four pots), 108 (six).
    #[must_use]
    pub const fn matches(self) -> usize {
        self.matchdays() * DAY_MATCHES
    }
}

/// A club past the league phase's 36 in a calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("club {0} is past the league phase's 36")]
pub struct ClubPastField(pub u8);

/// A league phase's matches, each its home club and its away club (positions or rows, 0 to 35),
/// matchday by matchday: at most [`MATCHES`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Calendar(Vec<[u8; 2]>);

/// Too many matches for a calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CalendarError {
    /// A club past the 36.
    #[error(transparent)]
    Club(#[from] ClubPastField),
    /// More matches than a league phase plays.
    #[error("{0} matches are past a league phase's {MATCHES}")]
    Matches(usize),
}

impl Calendar {
    /// The calendar of `matches`.
    ///
    /// # Errors
    ///
    /// [`CalendarError`] when a club is past the 36, or there are more than [`MATCHES`].
    pub fn new(matches: Vec<[u8; 2]>) -> Result<Self, CalendarError> {
        if matches.len() > MATCHES {
            return Err(CalendarError::Matches(matches.len()));
        }
        if let Some(&club) = matches
            .iter()
            .flatten()
            .find(|&&club| usize::from(club) >= CLUBS)
        {
            return Err(ClubPastField(club).into());
        }
        Ok(Self(matches))
    }

    /// Its matches.
    #[must_use]
    pub fn matches(&self) -> &[[u8; 2]] {
        &self.0
    }
}

/// The pots (upstream `LeaguePhase_Pots`, the Mod's `lp_mkdraw`): the 36 clubs by `keys`,
/// strongest first (the earlier first at equal), dealt into `format`'s pots in order, each
/// position the strongest club left whose country (`countries`) has fewer than the pot's cap
/// there (3 of a pot of nine, 2 of six), else the strongest left. Each position's club.
#[must_use]
pub fn pots(keys: &[u32; CLUBS], countries: &[u8; CLUBS], format: Format) -> [u8; CLUBS] {
    let mut by = [0; CLUBS];
    for club in 0..CLUBS {
        let mut at = club;
        while at > 0 && keys[usize::from(by[at - 1])] < keys[club] {
            by[at] = by[at - 1];
            at -= 1;
        }
        by[at] = club_byte(club);
    }
    let (pot, cap) = (format.pot_clubs(), format.pot_cap());
    let mut used = [false; CLUBS];
    let mut order = [0; CLUBS];
    for position in 0..CLUBS {
        let pot_first = position - position % pot;
        let fits = |club: u8| {
            order[pot_first..position]
                .iter()
                .filter(|&&placed| countries[usize::from(placed)] == countries[usize::from(club)])
                .count()
                < cap
        };
        let pick = by
            .iter()
            .copied()
            .find(|&club| !used[usize::from(club)] && fits(club))
            .or_else(|| by.iter().copied().find(|&club| !used[usize::from(club)]))
            .expect("a club left for each position");
        used[usize::from(pick)] = true;
        order[position] = pick;
    }
    order
}

/// Club `club` (below 36) as a byte.
fn club_byte(club: usize) -> u8 {
    u8::try_from(club).expect("36 clubs")
}

/// The first of a draw's rules a calendar breaks (upstream `LeaguePhase_Check`'s numbers, the
/// Mod's `lp36.check`, `check6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Error)]
pub enum CheckFault {
    /// A club not once on a matchday (1).
    #[error("a club is not on a matchday once")]
    NotOnceADay = 1,
    /// A club not half its matches at home (2).
    #[error("a club does not play half its matches at home")]
    NotHalfAtHome = 2,
    /// A club not one opponent at home and one away from each pot (four pots), or one from each
    /// (six) (3).
    #[error("a club's opponents are not one a pot")]
    Pots = 3,
    /// A club meeting its own country (4).
    #[error("a club meets its own country")]
    OwnCountry = 4,
    /// A club meeting an opponent twice (5).
    #[error("a club meets an opponent twice")]
    Twice = 5,
    /// A club meeting more than 2 of one country (6).
    #[error("a club meets more than 2 of one country")]
    CountryCap = 6,
}

/// The clubs of one country a club meets at most.
const COUNTRY_OPPONENTS: usize = 2;

/// Whether `calendar` holds a draw's rules for the clubs of `countries` (in pot order) in
/// `format` (upstream `LeaguePhase_Check`, for the tests): every club once a matchday, half its
/// matches at home, one opponent from each pot as the format has it, never its own country, never
/// twice, at most 2 of one country.
///
/// # Errors
///
/// The first rule broken, a [`CheckFault`]; [`CheckFault::NotOnceADay`] also when the calendar
/// is shorter than the format's matches.
pub fn check(
    countries: &[u8; CLUBS],
    format: Format,
    calendar: &Calendar,
) -> Result<(), CheckFault> {
    let days = format.matchdays();
    let matches = calendar.matches();
    if matches.len() < format.matches() {
        return Err(CheckFault::NotOnceADay);
    }
    for day in matches.chunks(DAY_MATCHES).take(days) {
        let mut seen = [0u8; CLUBS];
        for &club in day.iter().flatten() {
            seen[usize::from(club)] += 1;
        }
        if seen.iter().any(|&count| count != 1) {
            return Err(CheckFault::NotOnceADay);
        }
    }
    let pot = CLUBS / format.pots();
    for club in 0..CLUBS {
        let mut opponents = Vec::with_capacity(OPPONENTS);
        let (mut at_home, mut away) = ([0u8; SIX_POTS], [0u8; SIX_POTS]);
        for &[home, visitor] in &matches[..days * DAY_MATCHES] {
            if usize::from(home) == club {
                opponents.push(visitor);
                at_home[usize::from(visitor) / pot] += 1;
            } else if usize::from(visitor) == club {
                opponents.push(home);
                away[usize::from(home) / pot] += 1;
            }
        }
        let home_matches: usize = at_home.iter().map(|&count| usize::from(count)).sum();
        if opponents.len() != days || home_matches != days / 2 {
            return Err(CheckFault::NotHalfAtHome);
        }
        let pots_held = (0..format.pots()).all(|pot| match format {
            Format::SixPots => at_home[pot] + away[pot] == 1,
            Format::FourPots => at_home[pot] == 1 && away[pot] == 1,
        });
        if !pots_held {
            return Err(CheckFault::Pots);
        }
        let country = |club: u8| countries[usize::from(club)];
        for (index, &opponent) in opponents.iter().enumerate() {
            if country(opponent) == countries[club] {
                return Err(CheckFault::OwnCountry);
            }
            let mut same = 0;
            for (other_index, &other) in opponents.iter().enumerate() {
                if other_index != index && other == opponent {
                    return Err(CheckFault::Twice);
                }
                same += usize::from(country(other) == country(opponent));
            }
            if same > COUNTRY_OPPONENTS {
                return Err(CheckFault::CountryCap);
            }
        }
    }
    Ok(())
}

/// A club's figures for the league phase's table (upstream `LeaguePhaseRow`): its row's, the
/// league phase's own (away goals, away wins, disciplinary points), its club coefficient, its
/// name's place in name order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PhaseRow {
    /// Its points.
    pub points: u16,
    /// Its goals scored.
    pub goals_for: u16,
    /// Its goals conceded.
    pub goals_against: u16,
    /// Its wins.
    pub wins: u16,
    /// Its goals away.
    pub away_goals: u8,
    /// Its wins away.
    pub away_wins: u8,
    /// Its disciplinary points.
    pub discipline: u8,
    /// How many of the 36 sort before it by name.
    pub name_rank: u8,
    /// Its club coefficient.
    pub coefficient: u32,
}

/// Whether the league phase is over: its table's criteria then the full ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Progress {
    /// Under way: after the away wins, the names only (UEFA).
    Running,
    /// Over: the opponents' figures, the discipline, the coefficient.
    Finished,
}

/// A key's half of a goal difference's offset (`0x8000`): the difference as an unsigned word.
const DIFFERENCE_BIAS: i32 = 0x8000;

/// How far a key's higher word is shifted.
const WORD_SHIFT: u32 = 16;

/// A byte's mask.
const BYTE: u32 = 0xFF;

/// A nibble's mask.
const NIBBLE: u16 = 0xF;

/// How far a key's second byte is shifted.
const BYTE_SHIFT: u32 = 8;

/// How far a key's upper nibble is shifted.
const NIBBLE_SHIFT: u32 = 4;

/// How far a key's top byte is shifted.
const TOP_SHIFT: u32 = 24;

/// The 12 bits of the opponents' goal figures in a key.
const TWELVE_BITS: i32 = 0xFFF;

/// The bias of the opponents' goal difference (`0x800`).
const OPPONENTS_DIFFERENCE_BIAS: i32 = 0x800;

/// How far the opponents' goal difference is shifted in its key.
const TWELVE_SHIFT: u32 = 12;

/// The coefficient's 24 bits, its largest.
const COEFFICIENT_MAX: u32 = 0x00FF_FFFF;

/// The key words of a club's table criteria.
const KEYS: usize = 4;

/// The table of the 36 (upstream `LeaguePhase_Rank`, the Mod's `lp_rank`; UEFA regulations
/// 2025-26 art. 18): points, goal difference, goals, away goals, wins, away wins, then the
/// opponents' points, goal difference and goals over `calendar`'s matches (played or not), fewer
/// disciplinary points, the club coefficient, the contest order; while the phase runs, after the
/// away wins only the names. Each place's row, best first. Faithful to the original: each figure
/// packed as upstream packs its key (a byte of the goals, a nibble of the wins, wrapping).
#[must_use]
pub fn rank(rows: &[PhaseRow; CLUBS], calendar: &Calendar, progress: Progress) -> [u8; CLUBS] {
    let mut opponents_points = [0i32; CLUBS];
    let mut opponents_difference = [0i32; CLUBS];
    let mut opponents_goals = [0i32; CLUBS];
    for &[home, away] in calendar.matches() {
        for (club, opponent) in [(home, away), (away, home)] {
            let (club, row) = (usize::from(club), rows[usize::from(opponent)]);
            opponents_points[club] += i32::from(row.points);
            opponents_goals[club] += i32::from(row.goals_for);
            opponents_difference[club] +=
                i32::from(row.goals_for.cast_signed()) - i32::from(row.goals_against.cast_signed());
        }
    }
    let keys: Vec<[u32; KEYS]> = rows
        .iter()
        .enumerate()
        .map(|(club, row)| {
            let difference =
                i32::from(row.goals_for) - i32::from(row.goals_against) + DIFFERENCE_BIAS;
            let [low, high, ..] = difference.to_le_bytes();
            let first =
                u32::from(row.points) << WORD_SHIFT | u32::from(u16::from_le_bytes([low, high]));
            let second = (u32::from(row.goals_for) & BYTE) << WORD_SHIFT
                | u32::from(row.away_goals) << BYTE_SHIFT
                | u32::from(row.wins & NIBBLE) << NIBBLE_SHIFT
                | u32::from(u16::from(row.away_wins) & NIBBLE);
            let (third, fourth) = match progress {
                Progress::Running => (0, u32::from(u8::MAX - row.name_rank)),
                Progress::Finished => (
                    (opponents_points[club] & BYTE.cast_signed()).cast_unsigned() << TOP_SHIFT
                        | ((opponents_difference[club] + OPPONENTS_DIFFERENCE_BIAS) & TWELVE_BITS)
                            .cast_unsigned()
                            << TWELVE_SHIFT
                        | (opponents_goals[club] & TWELVE_BITS).cast_unsigned(),
                    u32::from(!row.discipline) << TOP_SHIFT | row.coefficient.min(COEFFICIENT_MAX),
                ),
            };
            [first, second, third, fourth]
        })
        .collect();
    let mut order = [0u8; CLUBS];
    for club in 0..CLUBS {
        let mut at = club;
        while at > 0 {
            let before = &keys[usize::from(order[at - 1])];
            let differing = (0..KEYS).find(|&key| before[key] != keys[club][key]);
            match differing {
                None => break,
                Some(key) if before[key] > keys[club][key] => break,
                Some(_) => {
                    order[at] = order[at - 1];
                    at -= 1;
                }
            }
        }
        order[at] = club_byte(club);
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each club its own country.
    fn every_country() -> [u8; CLUBS] {
        std::array::from_fn(club_byte)
    }

    #[test]
    fn a_format_counts_its_pots_and_matches() {
        assert_eq!(
            (
                Format::FourPots.pots(),
                Format::FourPots.pot_clubs(),
                Format::FourPots.matches()
            ),
            (4, 9, 144)
        );
        assert_eq!(
            (
                Format::SixPots.pots(),
                Format::SixPots.pot_clubs(),
                Format::SixPots.matches()
            ),
            (6, 6, 108)
        );
    }

    #[test]
    fn a_calendar_holds_the_36_and_144_matches() {
        assert_eq!(
            Calendar::new(vec![[0, 36]]),
            Err(CalendarError::Club(ClubPastField(36)))
        );
        assert_eq!(
            Calendar::new(vec![[0, 1]; MATCHES + 1]),
            Err(CalendarError::Matches(MATCHES + 1))
        );
        assert_eq!(
            Calendar::new(vec![[0, 35]; MATCHES]).map(|calendar| calendar.matches().len()),
            Ok(MATCHES)
        );
    }

    #[test]
    fn the_pots_take_the_strongest_left_a_country_capped() {
        // Keys falling with the club, ties kept in order; clubs 0-3 of one country.
        let keys: [u32; CLUBS] =
            std::array::from_fn(|club| 100 - u32::try_from(club / 2).expect("18"));
        let mut countries = every_country();
        countries[..4].fill(0);
        let order = pots(&keys, &countries, Format::FourPots);
        // The first pot: clubs 0-2, then not 3 (a fourth of its country) but 4 on.
        assert_eq!(order[..9], [0, 1, 2, 4, 5, 6, 7, 8, 9]);
        assert_eq!(order[9], 3, "the next pot's strongest");
        // Six pots: 2 of a country a pot.
        let order = pots(&keys, &countries, Format::SixPots);
        assert_eq!(order[..6], [0, 1, 4, 5, 6, 7]);
        assert_eq!(order[6..8], [2, 3]);
    }

    #[test]
    fn a_pot_of_one_country_takes_it_when_none_else_is_left() {
        let keys = [0; CLUBS];
        let countries = [7; CLUBS];
        let order = pots(&keys, &countries, Format::FourPots);
        assert_eq!(order, every_country());
    }

    /// A rotation calendar of `days` matchdays: club `n` (of the first 18) at home on day `d` to
    /// the second 18's `n + d`.
    fn rotation(days: usize) -> Calendar {
        let mut matches = Vec::new();
        for day in 0..days {
            for first in 0..DAY_MATCHES {
                let second = DAY_MATCHES + (first + day) % DAY_MATCHES;
                matches.push([club_byte(first), club_byte(second)]);
            }
        }
        Calendar::new(matches).expect("within the field")
    }

    #[test]
    fn a_short_or_doubled_calendar_breaks_the_first_rule() {
        let countries = every_country();
        assert_eq!(
            check(&countries, Format::SixPots, &rotation(5)),
            Err(CheckFault::NotOnceADay)
        );
        let mut matches = rotation(6).matches().to_vec();
        matches[1] = matches[0];
        assert_eq!(
            check(
                &countries,
                Format::SixPots,
                &Calendar::new(matches).expect("within")
            ),
            Err(CheckFault::NotOnceADay)
        );
        // Clubs 0-17 always at home.
        assert_eq!(
            check(&countries, Format::SixPots, &rotation(6)),
            Err(CheckFault::NotHalfAtHome)
        );
    }

    #[test]
    fn the_table_ranks_points_then_the_difference_then_the_names_while_running() {
        let mut rows = [PhaseRow::default(); CLUBS];
        rows[5].points = 3;
        rows[7].points = 3;
        rows[7].goals_for = 2;
        rows[9].name_rank = 40;
        let calendar = Calendar::new(Vec::new()).expect("none");
        let order = rank(&rows, &calendar, Progress::Running);
        assert_eq!(order[..2], [7, 5]);
        // The rest by name rank, lower first: club 9 (40 sort before it) the last.
        assert_eq!(order[CLUBS - 1], 9);
        assert_eq!(order[2], 0, "the contest order among equals");
    }

    #[test]
    fn a_finished_table_counts_the_opponents_then_the_discipline_and_coefficient() {
        let mut rows = [PhaseRow::default(); CLUBS];
        // Clubs 0 and 1 equal; 0 met club 2 (3 points), 1 met club 3 (none).
        rows[2].points = 3;
        rows[2].goals_for = 1;
        let calendar = Calendar::new(vec![[0, 2], [1, 3]]).expect("within");
        let order = rank(&rows, &calendar, Progress::Finished);
        assert_eq!(order[0], 2);
        let before = |a: u8, b: u8| {
            order.iter().position(|&club| club == a) < order.iter().position(|&club| club == b)
        };
        assert!(before(0, 1), "the opponents' points");
        // Equal opponents: fewer disciplinary points, then the coefficient.
        rows[4].discipline = 1;
        rows[6].coefficient = 9;
        let order = rank(&rows, &calendar, Progress::Finished);
        let before = |a: u8, b: u8| {
            order.iter().position(|&club| club == a) < order.iter().position(|&club| club == b)
        };
        assert!(before(5, 4), "the discipline");
        assert!(before(6, 5), "the coefficient");
        // The coefficient capped at 24 bits.
        rows[8].coefficient = u32::MAX;
        rows[10].coefficient = COEFFICIENT_MAX;
        let order = rank(&rows, &calendar, Progress::Finished);
        let before = |a: u8, b: u8| {
            order.iter().position(|&club| club == a) < order.iter().position(|&club| club == b)
        };
        assert!(before(8, 10), "equal: the contest order");
    }
}
