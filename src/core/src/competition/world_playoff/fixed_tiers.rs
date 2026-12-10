//! The fixed tiers' contests the career club is in at its league's end (upstream
//! src/world_playoff.c `league_ended`'s upper tier, `c_playoff`; the Mod's dplay.c `dp_lend`,
//! `c_lend`): the upper tier's play-off and play-out, the lower tier's play-off of its three
//! groups (the other two simulated now, as the season end will, their tables kept). Each is
//! built into a reset state.

use super::group_contests::{FinalPlaces, set_entrant};
use super::state::{ContestKind, EARLY_ROWS, EarlyTable, PlayoffState, TableRow};
use crate::competition::rules_library::{FixedTiers, cup_out, play_off_held, play_out_held};

/// The upper tier's play-off's entrants' places (from 0): 5th v 8th, 6th v 7th, then the 3rd
/// and the 4th each with itself, its bye (`kPlayoffPlaces`).
const PLAY_OFF_PLACES: [usize; 8] = [4, 7, 5, 6, 2, 2, 3, 3];

/// The upper tier's play-off's places (from 0) whose clubs play it: the 3rd to the 8th.
const PLAY_OFF_CLUBS: std::ops::RangeInclusive<usize> = 2..=7;

/// The upper tier's 3rd and 4th (from 0): the 3rd's lead over the 4th holds the play-off.
const THIRD: usize = 2;
/// See [`THIRD`].
const FOURTH: usize = 3;

/// The upper tier's play-out's places (from 0): the 16th and the 17th.
const SIXTEENTH: usize = 15;
/// See [`SIXTEENTH`].
const SEVENTEENTH: usize = 16;

/// The upper tier's play-out's entrants.
const PLAY_OUT_ENTRANTS: u8 = 2;

/// The lower tier's groups the play-off takes.
const LOWER_GROUPS: usize = 3;

/// A lower tier's group's clubs at least for its play-off: an 11th.
const GROUP_CLUBS: usize = 11;

/// The 11th (from 0): the cup place's by default.
const ELEVENTH: usize = 10;

/// The places (from 0) whose clubs play the play-off, besides the cup place: the 2nd to the
/// 10th.
const PLAY_OFF_GROUP_PLACES: std::ops::RangeInclusive<usize> = 1..=9;

/// Each group's group rounds' places (from 0), in the list's order: 5th v 10th, 6th v 9th, 7th
/// v 8th (`r1`).
const GROUP_ROUND_PLACES: [u8; 6] = [4, 9, 5, 8, 6, 7];

/// The places (from 0) that wait for a later round, in the list's order: the 4ths, the 3rds,
/// the 2nds (the 1sts up directly).
const WAITING_PLACES: [u8; 3] = [3, 2, 1];

/// The waiting place after whose clubs the cup place is listed: the 3rds.
const CUP_AFTER: u8 = 2;

/// The cup place's entrant (`cup`).
const CUP_ENTRANT: u8 = 24;

/// What a club's lot multiplies its global number by (`glob * 37 + 11`).
const LOT_FACTOR: u16 = 37;

/// What it adds.
const LOT_OFFSET: u16 = 11;

/// The other divisions' seasons a lower tier's play-off needs now, and its league cup's
/// winner: as the season end will play them (upstream `simulate_early`,
/// `WorldCups_PlayLeagueCupEarly`).
pub trait EarlySeasons {
    /// What a season or the cup may fail with.
    type Error;

    /// Division `division`'s season simulated now: its final table, by place (`read_table`).
    ///
    /// # Errors
    ///
    /// The implementation's.
    fn season(&mut self, division: u8) -> Result<Vec<TableRow>, Self::Error>;

    /// The league cup's winner, the cup played now if it is not yet, none for none (a team
    /// word 0 none too: `WorldCups_LeagueCupWinner`).
    ///
    /// # Errors
    ///
    /// The implementation's.
    fn league_cup_winner(&mut self) -> Result<Option<u16>, Self::Error>;
}

/// The upper tier's play-off when the career club (`places`' 3rd to 8th of a division of 17
/// clubs at least) plays it and it is held (the 3rd not more than 14 points clear of the 4th;
/// `dp_lend`): the 5th, 8th, 6th, 7th, then the 3rd and the 4th each twice (its bye). False
/// for none.
///
/// # Panics
///
/// On a table of fewer than 8 places.
pub fn upper_play_off(state: &mut PlayoffState, places: &FinalPlaces<'_>) -> bool {
    if !places
        .mine
        .is_some_and(|mine| PLAY_OFF_CLUBS.contains(&mine))
        || !play_off_held(places.points[THIRD], places.points[FOURTH])
    {
        return false;
    }
    state.kind = Some(ContestKind::UpperPlayOff);
    state.count = u8::try_from(PLAY_OFF_PLACES.len()).expect("8 entrants");
    for (index, &place) in PLAY_OFF_PLACES.iter().enumerate() {
        set_entrant(state, index, places, place);
    }
    true
}

/// The upper tier's play-out when the career club (`places`' 16th or 17th) plays it and it is
/// held (the 16th not more than 4 points clear of the 17th; `dp_lend`): the 17th, then the
/// 16th, the first leg at the 17th's; extra time and penalties when level on points. False for
/// none.
///
/// # Panics
///
/// On a table of fewer than 17 places.
pub fn upper_play_out(state: &mut PlayoffState, places: &FinalPlaces<'_>) -> bool {
    let (sixteenth, seventeenth) = (places.points[SIXTEENTH], places.points[SEVENTEENTH]);
    if !places
        .mine
        .is_some_and(|mine| mine == SIXTEENTH || mine == SEVENTEENTH)
        || !play_out_held(sixteenth, seventeenth)
    {
        return false;
    }
    state.kind = Some(ContestKind::UpperPlayOut);
    state.count = PLAY_OUT_ENTRANTS;
    state.penalties = u8::from(sixteenth == seventeenth);
    set_entrant(state, 0, places, SEVENTEENTH);
    set_entrant(state, 1, places, SIXTEENTH);
    true
}

/// The lower tier's groups' final tables (`tab`): each group's rows from its own on, a group's
/// past its room the next one's (upstream's rows in a row).
struct GroupTables {
    /// The groups' rows, [`EARLY_ROWS`] each.
    rows: [TableRow; LOWER_GROUPS * EARLY_ROWS],
    /// Each group's clubs.
    counts: [usize; LOWER_GROUPS],
}

impl GroupTables {
    /// Place `at`'s row of group `group`: past the rows a default one (upstream reads past
    /// them: a group of more than 24 clubs, which no world has).
    fn row(&self, group: usize, at: usize) -> TableRow {
        self.rows
            .get(group * EARLY_ROWS + at)
            .copied()
            .unwrap_or_default()
    }

    /// The cup winner's group and place in the play-off (`dplay.c cup_place`): the winner
    /// itself when it finished 11th or lower and is neither relegated nor in a play-out place,
    /// the 11th of its group when promoted, already in or one of those; unknown, the best 11th.
    fn cup_place(&self, winner: Option<u16>) -> (usize, usize) {
        if let Some(winner) = winner.filter(|&winner| winner != 0)
            && let Some(group) = (0..LOWER_GROUPS).find(|&group| {
                (0..self.counts[group]).any(|at| self.row(group, at).row.team == winner)
            })
        {
            let clubs = self.counts[group];
            let at = (0..clubs)
                .rev()
                .find(|&at| self.row(group, at).row.team == winner)
                .expect("found above");
            let out = cup_out(clubs, at, |place| self.row(group, place).row.points);
            return (group, if at >= ELEVENTH && !out { at } else { ELEVENTH });
        }
        let best = (1..LOWER_GROUPS).fold(0, |best, group| {
            if self.better_eleventh(group, best) {
                group
            } else {
                best
            }
        });
        (best, ELEVENTH)
    }

    /// Whether group `a`'s 11th is better than group `b`'s: points, wins, goals scored, then a
    /// lot of their global numbers.
    fn better_eleventh(&self, a: usize, b: usize) -> bool {
        let (a, b) = (self.row(a, ELEVENTH), self.row(b, ELEVENTH));
        let lot = |row: &TableRow| {
            row.global
                .wrapping_mul(LOT_FACTOR)
                .wrapping_add(LOT_OFFSET)
                .to_le_bytes()[0]
        };
        if a.row.points != b.row.points {
            a.row.points > b.row.points
        } else if a.row.won != b.row.won {
            a.row.won > b.row.won
        } else if a.row.scored != b.row.scored {
            a.row.scored > b.row.scored
        } else {
            lot(&a) < lot(&b)
        }
    }
}

/// The lower tier's play-off when the career club (`mine`, from 0, of division `division`'s
/// final table `own`) plays it (`c_playoff`): the tiers' three groups, the other two's seasons
/// simulated now and kept in `state` (whatever follows), each of 11 clubs at least; the club
/// 2nd to 10th of its group, or its group's cup place (the league cup's winner 11th or lower,
/// else the best 11th). Its 28 entrants: each group's 5th, 10th, 6th, 9th, 7th, 8th, then the
/// 4ths, the 3rds, the cup place and the 2nds. False for none.
///
/// # Errors
///
/// `seasons`' errors.
///
/// # Panics
///
/// On a group's table of more than 255 clubs (a division's: 32 at most).
pub fn lower_play_off<S: EarlySeasons>(
    state: &mut PlayoffState,
    tiers: &FixedTiers,
    division: u16,
    own: &[TableRow],
    mine: Option<usize>,
    seasons: &mut S,
) -> Result<bool, S::Error> {
    let own_group = division
        .checked_sub(u16::from(tiers.lower_first))
        .map(usize::from)
        .filter(|&group| group < LOWER_GROUPS);
    let (Some(own_group), Some(mine)) = (own_group, mine.filter(|&mine| mine >= 1)) else {
        return Ok(false);
    };
    if usize::from(tiers.lower_groups) != LOWER_GROUPS {
        return Ok(false);
    }
    let mut tables = GroupTables {
        rows: [TableRow::default(); LOWER_GROUPS * EARLY_ROWS],
        counts: [0; LOWER_GROUPS],
    };
    let mut early = 0;
    for group in 0..LOWER_GROUPS {
        let rows = &mut tables.rows[group * EARLY_ROWS..(group + 1) * EARLY_ROWS];
        if group == own_group {
            for (slot, row) in rows.iter_mut().zip(own) {
                *slot = *row;
            }
            tables.counts[group] = own.len();
            continue;
        }
        let division = tiers
            .lower_first
            .wrapping_add(u8::try_from(group).expect("3 groups"));
        let season = seasons.season(division)?;
        let kept = &season[..season.len().min(EARLY_ROWS)];
        for (slot, row) in rows.iter_mut().zip(kept) {
            *slot = *row;
        }
        tables.counts[group] = kept.len();
        let table: &mut EarlyTable = &mut state.early_tables[early];
        table.division = division;
        table.count = u8::try_from(kept.len()).expect("24 rows");
        for (slot, row) in table.rows.iter_mut().zip(kept) {
            *slot = row.row;
        }
        early += 1;
    }
    state.early = u8::try_from(early).expect("2 groups");
    if tables.counts.iter().any(|&clubs| clubs < GROUP_CLUBS) {
        return Ok(false);
    }
    let (cup_group, cup_place) = tables.cup_place(seasons.league_cup_winner()?);
    if !PLAY_OFF_GROUP_PLACES.contains(&mine) && !(cup_group == own_group && mine == cup_place) {
        return Ok(false);
    }
    let cup_place = u8::try_from(cup_place).expect("a place of 32 at most");
    let groups = 0..u8::try_from(LOWER_GROUPS).expect("3 groups");
    let mut list: Vec<(u8, u8)> = groups
        .clone()
        .flat_map(|group| GROUP_ROUND_PLACES.map(|place| (place, group)))
        .collect();
    for place in WAITING_PLACES {
        list.extend(groups.clone().map(|group| (place, group)));
        if place == CUP_AFTER {
            list.push((cup_place, u8::try_from(cup_group).expect("3 groups")));
        }
    }
    state.kind = Some(ContestKind::LowerPlayOff);
    state.count = u8::try_from(list.len()).expect("28 entrants");
    state.cup = CUP_ENTRANT;
    for (entrant, (place, group)) in state.entrants.iter_mut().zip(list) {
        let row = tables.row(usize::from(group), usize::from(place));
        entrant.place = place;
        entrant.group = group;
        entrant.team = row.row.team;
        entrant.points = row.row.points;
        entrant.won = row.row.won;
        entrant.scored = row.row.scored;
        entrant.priority = place;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::competition::world_playoff::EarlyRow;

    /// A table of `clubs` places, place `n`'s team word `0x0E00 + n`, its points `60 - 2n`.
    fn table(clubs: u16) -> (Vec<u16>, Vec<u16>) {
        (0..clubs)
            .map(|place| (0x0E00 + place, 60 - 2 * place))
            .unzip()
    }

    #[test]
    fn the_upper_tier_s_play_off_is_its_3rd_to_8th_s() {
        let (teams, mut points) = table(20);
        let built = |points: &[u16], mine: Option<usize>| {
            let mut state = PlayoffState::default();
            let places = FinalPlaces {
                teams: &teams,
                points,
                mine,
            };
            upper_play_off(&mut state, &places).then_some(state)
        };
        let state = built(&points, Some(7)).expect("the 8th's");
        assert_eq!(state.kind, Some(ContestKind::UpperPlayOff));
        assert_eq!(state.count, 8);
        let priorities: Vec<u8> = state.entrants[..8].iter().map(|e| e.priority).collect();
        assert_eq!(priorities, [4, 7, 5, 6, 2, 2, 3, 3]);
        assert_eq!(state.entrants[1].team, 0x0E07);
        assert_eq!(state.entrants[1].points, 60 - 14);
        assert!(built(&points, Some(2)).is_some());
        assert!(built(&points, Some(1)).is_none(), "the 2nd up");
        assert!(built(&points, Some(8)).is_none());
        assert!(built(&points, None).is_none());
        points[2] = points[3] + 15;
        assert!(built(&points, Some(4)).is_none(), "the 3rd up directly");
        points[2] = points[3] + 14;
        assert!(built(&points, Some(4)).is_some());
    }

    #[test]
    fn the_upper_tier_s_play_out_is_its_17th_v_its_16th() {
        let (teams, mut points) = table(20);
        let built = |points: &[u16], mine: usize| {
            let mut state = PlayoffState::default();
            let places = FinalPlaces {
                teams: &teams,
                points,
                mine: Some(mine),
            };
            upper_play_out(&mut state, &places).then_some(state)
        };
        let state = built(&points, 15).expect("the 16th's");
        assert_eq!(state.kind, Some(ContestKind::UpperPlayOut));
        assert_eq!(state.count, 2);
        assert_eq!(
            [state.entrants[0].priority, state.entrants[1].priority],
            [16, 15]
        );
        assert_eq!(state.penalties, 0);
        assert!(built(&points, 16).is_some());
        assert!(built(&points, 17).is_none());
        points[15] = points[16];
        assert_eq!(built(&points, 16).expect("held").penalties, 1, "level");
        points[15] = points[16] + 5;
        assert!(built(&points, 16).is_none(), "the 16th safe");
    }

    /// The early seasons: each division's table, the league cup's winner and whether it was
    /// asked.
    struct Seasons {
        tables: Vec<(u8, Vec<TableRow>)>,
        winner: Option<u16>,
        asked: Vec<u8>,
    }

    impl EarlySeasons for Seasons {
        type Error = u8;

        fn season(&mut self, division: u8) -> Result<Vec<TableRow>, u8> {
            self.asked.push(division);
            self.tables
                .iter()
                .find(|(of, _)| *of == division)
                .map(|(_, table)| table.clone())
                .ok_or(division)
        }

        fn league_cup_winner(&mut self) -> Result<Option<u16>, u8> {
            Ok(self.winner)
        }
    }

    /// Group `group`'s table of `clubs`: place `n`'s team word `group << 8 | n`, its points
    /// `70 - 3n`, its global number `group * 100 + n`.
    fn group(group: u16, clubs: u16) -> Vec<TableRow> {
        (0..clubs)
            .map(|place| TableRow {
                global: group * 100 + place,
                row: EarlyRow {
                    team: group << 8 | place,
                    points: 70 - 3 * place,
                    won: 20 - place,
                    scored: 50 - place,
                    ..EarlyRow::default()
                },
            })
            .collect()
    }

    /// The tiers: the lower one's groups divisions 2 to 4.
    const TIERS: FixedTiers = FixedTiers {
        upper: 1,
        lower_first: 2,
        lower_groups: 3,
    };

    /// The lower tier's play-off of the club `mine` of division 3 (group 1), the other groups'
    /// tables `group`'s of `clubs`, the cup's winner `winner`.
    fn lower(
        mine: Option<usize>,
        clubs: [u16; 3],
        winner: Option<u16>,
    ) -> (Result<bool, u8>, PlayoffState, Seasons) {
        let mut seasons = Seasons {
            tables: vec![(2, group(0, clubs[0])), (4, group(2, clubs[2]))],
            winner,
            asked: Vec::new(),
        };
        let mut state = PlayoffState::default();
        let own = group(1, clubs[1]);
        let built = lower_play_off(&mut state, &TIERS, 3, &own, mine, &mut seasons);
        (built, state, seasons)
    }

    #[test]
    fn the_lower_tier_s_play_off_lists_its_groups_places() {
        let (built, state, seasons) = lower(Some(3), [20, 20, 20], None);
        assert_eq!(built, Ok(true));
        assert_eq!(seasons.asked, [2, 4], "the other groups now");
        assert_eq!(state.kind, Some(ContestKind::LowerPlayOff));
        assert_eq!((state.count, state.cup), (28, 24));
        let listed: Vec<(u8, u8)> = state.entrants[..28]
            .iter()
            .map(|e| (e.place, e.group))
            .collect();
        let mut expected = Vec::new();
        for group in 0..3 {
            expected.extend([4, 9, 5, 8, 6, 7].map(|place| (place, group)));
        }
        expected.extend([(3, 0), (3, 1), (3, 2), (2, 0), (2, 1), (2, 2)]);
        expected.push((10, 2));
        expected.extend([(1, 0), (1, 1), (1, 2)]);
        assert_eq!(
            listed, expected,
            "the best 11th, all level: the lot's (101 < 125, 241)"
        );
        let cup = state.entrants[24];
        assert_eq!((cup.team, cup.priority, cup.points), (0x020A, 10, 40));
        assert_eq!((cup.won, cup.scored), (10, 40));
        assert_eq!(state.early, 2);
        assert_eq!(state.early_tables[1].division, 4);
        assert_eq!(state.early_tables[1].count, 20);
        assert_eq!(state.early_tables[1].rows[3].team, 0x0203);
    }

    #[test]
    fn the_cup_place_is_its_winner_s_or_an_11th() {
        let cup = |winner: Option<u16>, mine: usize| {
            let (built, state, _) = lower(Some(mine), [20, 20, 20], winner);
            (built, (state.entrants[24].place, state.entrants[24].group))
        };
        assert_eq!(
            cup(Some(0x020C), 3),
            (Ok(true), (12, 2)),
            "13th: its own place"
        );
        assert_eq!(
            cup(Some(0x0203), 3),
            (Ok(true), (10, 2)),
            "already in: its 11th"
        );
        assert_eq!(
            cup(Some(0x0212), 3),
            (Ok(true), (10, 2)),
            "relegated: its 11th"
        );
        assert_eq!(
            cup(Some(0x0210), 3),
            (Ok(true), (10, 2)),
            "in a play-out: its 11th"
        );
        assert_eq!(
            cup(Some(0x020F), 3),
            (Ok(true), (15, 2)),
            "its play-out not played, 9 points apart"
        );
        assert_eq!(
            cup(Some(0x0D0D), 3),
            (Ok(true), (10, 2)),
            "not in: the best 11th"
        );
        assert_eq!(
            cup(Some(0x010C), 12),
            (Ok(true), (12, 1)),
            "the club's own cup place"
        );
        assert_eq!(cup(Some(0x020C), 12).0, Ok(false), "another group's");
        assert_eq!(
            cup(None, 10).0,
            Ok(false),
            "the 11th of a group not the best"
        );
    }

    #[test]
    fn the_lower_tier_s_play_off_needs_three_groups_of_11() {
        let (built, state, seasons) = lower(Some(3), [20, 20, 10], None);
        assert_eq!(built, Ok(false));
        assert_eq!(state.kind, None);
        assert_eq!(state.early, 2, "the other groups kept all the same");
        assert_eq!(state.early_tables[1].count, 10);
        assert_eq!(seasons.asked, [2, 4]);
        let (built, _, seasons) = lower(Some(0), [20, 20, 20], None);
        assert_eq!(built, Ok(false), "the 1st up directly");
        assert!(seasons.asked.is_empty(), "nothing simulated");
        assert_eq!(lower(None, [20, 20, 20], None).0, Ok(false));
        let mut state = PlayoffState::default();
        let mut seasons = Seasons {
            tables: Vec::new(),
            winner: None,
            asked: Vec::new(),
        };
        let two_groups = FixedTiers {
            lower_groups: 2,
            ..TIERS
        };
        let own = group(1, 20);
        assert_eq!(
            lower_play_off(&mut state, &two_groups, 3, &own, Some(3), &mut seasons),
            Ok(false)
        );
        assert_eq!(
            lower_play_off(&mut state, &TIERS, 5, &own, Some(3), &mut seasons),
            Ok(false),
            "a division past the groups"
        );
        assert_eq!(
            lower_play_off(&mut state, &TIERS, 3, &own, Some(3), &mut seasons),
            Err(2),
            "a season's error"
        );
    }
}
