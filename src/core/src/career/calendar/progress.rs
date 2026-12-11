//! A competition's matches to come in the calendar (docs/PLAN.md M7 #8k; upstream
//! src/diy_competition.c `DIY_RecordCupBracketProgress`, `DIY_RecordLeagueFixtureResultAndAdvanceProgress`,
//! `recordLeagueFixtures`, `diy_ResetCompetitionStatsAndProgress`): a cup's round's ties, a
//! league's fixtures, each of a team the player controls written into its day's entry (its
//! side's marker, its two teams' numbers), its matches and those left counted.

use super::{
    COMP_SLOT, CalendarError, FIRST_LEG, HEADER, KEY_CACHE_LEN, LEGS, MATCH_LEN, PHASE, REMAINING,
    REPLAY, ROUND, SECOND_LEG, TOTAL, byte, stride,
};
use crate::career::state::CareerState;
use crate::career::state_hooks::{CareerPhaseHost, StateHost};
use crate::competition::league::split::SplitState;
use crate::competition::league::{Components, LeagueRules, advance, fixture};
use crate::competition::league_phase;
use crate::competition::running::{RunningCompetition, STANDINGS_ROWS, StandingsRow};
use crate::competition::table::{Line, TableTeams};
use crate::competition::tournament::TournamentState;

/// A team record's controls' offset (`teamControls`); a computer's controls.
const CONTROLS_AT: usize = 4;

/// See [`CONTROLS_AT`].
const COMPUTER: u8 = 1;

/// A team record's number's bytes (its first: `{country, ordinal}`).
const NUMBER_LEN: usize = 2;

/// A recorded match's bytes from its start: its side's marker, a zero, its first team's
/// number, its second's.
const MARKER_AT: usize = 0;

/// See [`MARKER_AT`].
const ZERO_AT: usize = 1;

/// See [`MARKER_AT`].
const FIRST_AT: usize = 2;

/// See [`MARKER_AT`].
const SECOND_AT: usize = 4;

/// A side's marker: the player's team the first side, the second; none.
const PLAYER_FIRST: u8 = 1;

/// See [`PLAYER_FIRST`].
const PLAYER_SECOND: u8 = 2;

/// See [`PLAYER_FIRST`].
const NO_MARKER: u8 = 0;

/// The matches left of a round under way none recorded (`remainingElements` 0xFF).
const NONE_LEFT: u8 = 0xFF;

/// A cup's second legs under way (`competitionFormat` 1): recorded with the first legs.
const SECOND_LEGS: u16 = 1;

/// A league each opponent once (`playEachTeam` 1): no side's marker.
const ONCE: i16 = 1;

/// The bracket's teams (`teamOffsetTable[64]`).
const BRACKET_TEAMS: usize = 64;

/// The ties of a round at most (`teamGridPairings[64]`' pairs).
const MOST_TIES: i16 = 32;

/// Upstream's halts: a cup's round, a league, of no entry in the calendar.
const NO_CUP_ENTRY: u16 = 0x6666;

/// See [`NO_CUP_ENTRY`].
const NO_LEAGUE_ENTRY: u16 = 0x7777;

/// The fixtures a league's walk records at most (upstream walks on forever): past them,
/// refused.
const MOST_FIXTURES: usize = 100_000;

/// The record of identity `identity` (upstream `diy_resolve_team`: below 0 the career club's,
/// otherwise the selected team's).
fn team_of(state: &CareerState, identity: i32) -> Result<&[u8], CalendarError> {
    match usize::try_from(identity) {
        Ok(index) => state
            .teams
            .selected
            .get(index)
            .map(<[u8; _]>::as_slice)
            .ok_or(CalendarError::NoTeam(identity)),
        Err(_) => Ok(state.club.as_slice()),
    }
}

/// A team's number and controls.
fn number_and_controls(team: &[u8]) -> Result<([u8; NUMBER_LEN], u8), CalendarError> {
    let number = team
        .first_chunk::<NUMBER_LEN>()
        .copied()
        .ok_or(CalendarError::Past)?;
    let controls = *team.get(CONTROLS_AT).ok_or(CalendarError::Past)?;
    Ok((number, controls))
}

/// `bytes` written at `at` of the cache, grown to upstream's buffer for them.
fn put(cache: &mut Vec<u8>, at: usize, bytes: &[u8]) -> Result<(), CalendarError> {
    let end = at + bytes.len();
    if end > KEY_CACHE_LEN {
        return Err(CalendarError::Past);
    }
    if cache.len() < end {
        cache.resize(KEY_CACHE_LEN, 0);
    }
    cache[at..end].copy_from_slice(bytes);
    Ok(())
}

/// The match at `at` recorded (its side's marker, its teams' numbers), its entry's (at
/// `entry`) matches and those left one more each.
fn record_match(
    cache: &mut Vec<u8>,
    (entry, at): (usize, usize),
    marker: u8,
    numbers: [[u8; NUMBER_LEN]; 2],
) -> Result<(), CalendarError> {
    let total = byte(cache, entry + TOTAL)?.wrapping_add(1);
    let left = byte(cache, entry + REMAINING)?.wrapping_add(1);
    put(cache, entry + TOTAL, &[total])?;
    put(cache, entry + REMAINING, &[left])?;
    let start = at + usize::from(HEADER);
    put(cache, start + MARKER_AT, &[marker])?;
    put(cache, start + ZERO_AT, &[0])?;
    put(cache, start + FIRST_AT, &numbers[0])?;
    put(cache, start + SECOND_AT, &numbers[1])?;
    Ok(())
}

/// The entries a walk counts down (upstream's `dbf` count: the entries less one, a signed
/// word; below 0, none).
fn signed_count(count: u16) -> i16 {
    count.wrapping_sub(1).cast_signed()
}

/// Which of a round's entries a pass of [`record_bracket`] records: a first pass, a first leg's,
/// a single match's or (a round of replays) a replay's; a second pass, a second leg's.
fn bracket_entry(legs: u8, second_pass: bool, replays: bool) -> bool {
    if second_pass {
        legs == SECOND_LEG
    } else if legs == FIRST_LEG {
        true
    } else if replays {
        legs == REPLAY
    } else {
        legs != REPLAY
    }
}

/// A cup's round to come in the calendar (`DIY_RecordCupBracketProgress`): none once the cup is
/// finished or while its second legs run; the entry of its slot and round (a tournament's
/// stage, the stage's) found, of a pass's legs ([`bracket_entry`]; a round of replays its
/// replays' entry, its phase's flag cleared), its matches none, then each tie a team the player
/// controls plays (the sides the other way round in a second leg's entry) recorded: its
/// marker (a round of one match none; the player's side), its teams' numbers. A round under way
/// none recorded, none left (0xFF). A first leg's entry, its second legs' next.
///
/// # Errors
///
/// [`CalendarError::Halt`] when the calendar holds no entry of the round (upstream's 0x6666),
/// [`CalendarError`]'s for a place of no team, a walk or a write past the cache.
pub fn record_bracket(
    state: &mut CareerState,
    competition: &RunningCompetition,
    tournament: &TournamentState,
) -> Result<(), CalendarError> {
    let mut second_pass = false;
    loop {
        if competition.competition_finished() != 0
            || competition.competition_format() == SECOND_LEGS
        {
            return Ok(());
        }
        let round = if competition.has_groups() != 0 {
            tournament.round_complete()
        } else {
            competition.current_round_index()
        };
        let [round, _] = round.to_le_bytes();
        let slot = competition.comp_slot();
        let replays = competition.group_section_flag() != 0;
        let cache = &state.scalars.team_selection_key_cache;
        let mut left = signed_count(state.scalars.team_selection_key_cache_count);
        let mut entry = 0;
        let legs = loop {
            if left < 0 {
                return Err(CalendarError::Halt(NO_CUP_ENTRY));
            }
            if byte(cache, entry + COMP_SLOT)? == slot && byte(cache, entry + ROUND)? == round {
                let legs = byte(cache, entry + LEGS)?;
                if bracket_entry(legs, second_pass, replays) {
                    break legs;
                }
            }
            entry += usize::from(stride(cache, entry)?);
            left -= 1;
        };
        let mut matches = Vec::new();
        let ties = competition.total_matches_in_round();
        if ties > MOST_TIES {
            return Err(CalendarError::Past);
        }
        for tie in 0..usize::try_from(ties).unwrap_or(0) {
            let side = |place: u8| -> Result<([u8; NUMBER_LEN], u8), CalendarError> {
                let place = usize::try_from(place.cast_signed())
                    .ok()
                    .filter(|&place| place < BRACKET_TEAMS)
                    .ok_or(CalendarError::Past)?;
                number_and_controls(team_of(state, competition.team_offset(place))?)
            };
            let mut first = side(competition.grid_pairing(2 * tie))?;
            let mut second = side(competition.grid_pairing(2 * tie + 1))?;
            if legs == SECOND_LEG {
                std::mem::swap(&mut first, &mut second);
            }
            let player = if first.1 == COMPUTER {
                if second.1 == COMPUTER {
                    continue;
                }
                PLAYER_SECOND
            } else {
                PLAYER_FIRST
            };
            let marker = if competition.round_format() != 0 {
                player
            } else {
                NO_MARKER
            };
            matches.push((marker, [first.0, second.0]));
        }
        let cache = &mut state.scalars.team_selection_key_cache;
        if replays && legs == REPLAY && !second_pass {
            put(cache, entry + PHASE, &[0])?;
        }
        put(cache, entry + TOTAL, &[0])?;
        put(cache, entry + REMAINING, &[0])?;
        for (number, (marker, numbers)) in matches.into_iter().enumerate() {
            let at = entry + number * usize::from(MATCH_LEN);
            record_match(cache, (entry, at), marker, numbers)?;
        }
        if byte(cache, entry + TOTAL)? == 0 && competition.round_iterator() != 0 {
            put(cache, entry + REMAINING, &[NONE_LEFT])?;
        }
        second_pass = true;
        if legs != FIRST_LEG {
            return Ok(());
        }
    }
}

/// Whether the entry at `at` is the league's: its slot's, of its stage's round (a tournament's
/// stage).
fn league_entry(
    cache: &[u8],
    at: usize,
    (slot, round, groups): (u8, u8, bool),
) -> Result<bool, CalendarError> {
    Ok(byte(cache, at + COMP_SLOT)? == slot && (!groups || byte(cache, at + ROUND)? == round))
}

/// A league's parts the career lends the engine as it walks: a split league's state, the world
/// around a league phase.
pub type LeagueParts<'a> = (&'a mut SplitState, &'a mut dyn CareerPhaseHost);

/// A league's fixtures in the calendar (`DIY_RecordLeagueFixtureResultAndAdvanceProgress`,
/// `recordLeagueFixtures`), its split's walk marked meanwhile: none once its cycles are done;
/// from its slot's first entry (a tournament's stage, of the stage's round), each fixture
/// ([`fixture`]) walked past ([`advance`]; the view's phase the competition's as a phase ends),
/// a fixture of a team the player controls recorded
/// into the day's entry (its marker the player's side, but in a league each opponent once,
/// neither a friendly's (`friendly`) nor a league phase's; its teams' numbers); at a day's end,
/// the next entry of the league's while its cycles run. The caller resets its progress after
/// ([`reset_progress`]).
///
/// # Errors
///
/// [`CalendarError::Halt`] when the calendar holds no entry of the league (upstream's 0x7777),
/// [`CalendarError::League`] for a fixture not walked, [`CalendarError::Endless`] for a walk
/// that does not end; [`CalendarError`]'s for a row of no team, a walk or a write past the
/// cache.
pub fn record_league(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &TournamentState),
    (rules, (split, host), teams): (&LeagueRules<'_>, LeagueParts<'_>, &impl TableTeams),
    friendly: bool,
) -> Result<(), CalendarError> {
    split.walking = true;
    let walked = walk_league(
        state,
        (competition, tournament),
        (rules, (&mut *split, &mut *host), teams),
        friendly,
    );
    split.walking = false;
    walked
}

/// [`record_league`]'s walk.
fn walk_league(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &TournamentState),
    (rules, (split, host), teams): (&LeagueRules<'_>, LeagueParts<'_>, &impl TableTeams),
    friendly: bool,
) -> Result<(), CalendarError> {
    if competition.min_substitutes() == 0 {
        return Ok(());
    }
    let [round, _] = tournament.round_complete().to_le_bytes();
    let league = (
        competition.comp_slot(),
        round,
        competition.has_groups() != 0,
    );
    let mut left = signed_count(state.scalars.team_selection_key_cache_count);
    let mut entry = 0;
    loop {
        if left < 0 {
            return Err(CalendarError::Halt(NO_LEAGUE_ENTRY));
        }
        if league_entry(&state.scalars.team_selection_key_cache, entry, league)? {
            break;
        }
        entry += usize::from(stride(&state.scalars.team_selection_key_cache, entry)?);
        left -= 1;
    }
    let mut at = entry;
    let mut walked = 0;
    loop {
        walked += 1;
        if walked > MOST_FIXTURES {
            return Err(CalendarError::Endless);
        }
        let next = fixture(
            competition,
            (rules, tournament.comp_id()),
            &mut Components {
                split: &mut *split,
                phase: &mut StateHost::new(&mut *host, state),
            },
            teams,
        )?;
        let progress = competition.league_match_progress();
        advance(competition, next, rules.splits, split)?;
        // Upstream mirrors the competition's month into the view's (`_viewRandomPhase`) as a
        // phase ends.
        if competition.league_match_progress() != progress {
            state.scalars.view_random_phase = competition.view_random_phase();
        }
        let sides = [next.home(), next.away()].map(|row| competition.row(row).team);
        let first = number_and_controls(team_of(state, sides[0])?)?;
        let second = number_and_controls(team_of(state, sides[1])?)?;
        if first.1 != COMPUTER || second.1 != COMPUTER {
            let marked = friendly
                || competition.play_each_team() != ONCE
                || league_phase::showing(rules.phases, competition);
            let player = if first.1 == COMPUTER {
                PLAYER_SECOND
            } else {
                PLAYER_FIRST
            };
            let marker = if marked { player } else { NO_MARKER };
            let cache = &mut state.scalars.team_selection_key_cache;
            record_match(cache, (entry, at), marker, [first.0, second.0])?;
            at += usize::from(MATCH_LEN);
        }
        if competition.league_current_slot() == 0 {
            continue;
        }
        if competition.min_substitutes() == 0 {
            return Ok(());
        }
        // Faithful to the original (upstream's C, not its asm, which halts): the walk past the
        // calendar's last entry ends it.
        loop {
            let cache = &state.scalars.team_selection_key_cache;
            entry += usize::from(stride(cache, entry)?);
            left -= 1;
            if left < 0 {
                return Ok(());
            }
            if league_entry(cache, entry, league)? {
                break;
            }
        }
        at = entry;
    }
}

/// A league's progress and table reset after its walk (`diy_ResetCompetitionStatsAndProgress`):
/// its view's phase its first month, its matches, groups, days and cycles none or its own, each
/// row's line none.
pub fn reset_progress(competition: &mut RunningCompetition) {
    competition.set_view_random_phase(competition.start_month().cast_unsigned());
    competition.set_matches_played_count(0);
    competition.set_sub_round_counter(0);
    competition.set_section_matches_progress(0);
    competition.set_half_groups_counter(0);
    competition.set_league_match_progress(0);
    competition.set_league_current_slot(0);
    competition.set_total_matches_per_section_live(competition.total_matches_per_section());
    competition.set_min_substitutes(competition.play_each_team().cast_unsigned());
    for row in 0..STANDINGS_ROWS {
        let team = competition.row(row).team;
        competition.set_row(
            row,
            StandingsRow {
                team,
                line: Line::default(),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use openswos_team_resource::TeamControls;

    use super::super::{SINGLE_MATCH, build, list};
    use super::*;
    use crate::career::auto_advance::tests::{NO_PHASES, schedules, started as league_of_four};
    use crate::career::match_stats::Game;
    use crate::career::roster::tests::{CLUB, career};
    use crate::competition::cup::play_tests::{ONE_LEG, REPLAYED, TWO_LEGGED, started as cup_of};
    use crate::competition::league::split::SplitState;
    use crate::competition::league_phase::NoPhaseHost;
    use crate::competition::schedule::Schedule;
    use crate::competition::slot::{SLOT_LEN, SlotBuffer};
    use crate::competition::table::TeamNumbers;
    use crate::competition::value::Prices;
    use crate::sim::RECORD_LEN;

    /// A cup's slot byte, a league's.
    const CUP_SLOT: u8 = 1;

    /// See [`CUP_SLOT`].
    const LEAGUE_SLOT: u8 = 0;

    /// The tests' cup's teams, its player's.
    const CUP_TEAMS: u8 = 8;

    /// See [`CUP_TEAMS`].
    const PLAYER: u8 = 1;

    /// The league of four's selected teams (its fourth the club).
    const LEAGUE_SELECTED: u8 = 3;

    /// The league of four's days.
    const LEAGUE_DAYS: usize = 6;

    /// The league of four's teams.
    const LEAGUE_TEAMS: u8 = 4;

    /// No team's name, number or prices: a league of no split nor league phase reads none.
    struct NoTeams;

    impl TableTeams for NoTeams {
        fn name(&self, _: i32) -> Option<Vec<u8>> {
            None
        }

        fn numbers(&self, _: i32) -> Option<TeamNumbers> {
            None
        }

        fn prices(&self, _: i32) -> Option<Prices> {
            None
        }
    }

    /// Selected team `[0, ordinal]` of `controls`.
    fn record(ordinal: u8, controls: TeamControls) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[1] = ordinal;
        record[CONTROLS_AT] = controls as u8;
        record
    }

    /// The career of `count` selected teams `[0, n]`, the computer's but `player`, the club
    /// the player's; its calendar `competition`'s (its slot byte `slot`), a career's.
    fn calendar_of(
        competition: &mut RunningCompetition,
        slot: u8,
        (count, player): (u8, Option<u8>),
    ) -> CareerState {
        let mut state = career();
        state.teams.selected = (0..count)
            .map(|ordinal| {
                let controls = if Some(ordinal) == player {
                    TeamControls::PlayerCoach
                } else {
                    TeamControls::Computer
                };
                record(ordinal, controls)
            })
            .collect();
        state.scalars.num_selected_teams_inner = u16::from(count);
        state.club[CONTROLS_AT] = TeamControls::PlayerCoach as u8;
        state.scalars.team_selection_key_cache = vec![0; KEY_CACHE_LEN];
        competition.set_comp_slot(slot);
        let mut buffer = SlotBuffer::from_image(&[0; SLOT_LEN]);
        buffer.store(competition, &TournamentState::default());
        build(&mut state, &buffer, (Game::Career, &[])).expect("the calendar");
        state
    }

    /// The offsets of the calendar's entries.
    fn entries(state: &CareerState) -> Vec<usize> {
        (0..state.scalars.team_selection_key_cache_count)
            .map(|index| list(state, index).expect("an entry"))
            .collect()
    }

    /// The offset of the calendar's entry of round `round` and legs `legs`.
    fn entry(state: &CareerState, round: u8, legs: u8) -> usize {
        let cache = &state.scalars.team_selection_key_cache;
        entries(state)
            .into_iter()
            .find(|&at| cache[at + ROUND] == round && cache[at + LEGS] == legs)
            .expect("the entry")
    }

    /// The first match recorded of the entry at `at`: its marker, its teams' numbers.
    fn recorded(state: &CareerState, at: usize) -> (u8, [u8; 2], [u8; 2]) {
        let cache = &state.scalars.team_selection_key_cache;
        let start = at + usize::from(HEADER);
        (
            cache[start + MARKER_AT],
            [cache[start + FIRST_AT], cache[start + FIRST_AT + 1]],
            [cache[start + SECOND_AT], cache[start + SECOND_AT + 1]],
        )
    }

    /// The tie of the cup's player: its home team's ordinal, its away team's.
    fn player_tie(competition: &RunningCompetition) -> (u8, u8) {
        (0..usize::from(CUP_TEAMS / 2))
            .map(|tie| {
                let side = |place: usize| {
                    let at = usize::from(competition.grid_pairing(place));
                    u8::try_from(competition.team_offset(at)).expect("a team")
                };
                (side(2 * tie), side(2 * tie + 1))
            })
            .find(|&(home, away)| home == PLAYER || away == PLAYER)
            .expect("the player's tie")
    }

    #[test]
    fn a_cup_s_round_records_the_player_s_tie() {
        let mut competition = cup_of(8, [ONE_LEG; 6]);
        let mut state = calendar_of(&mut competition, CUP_SLOT, (CUP_TEAMS, Some(PLAYER)));
        record_bracket(&mut state, &competition, &TournamentState::default()).expect("recorded");
        let at = entry(&state, 0, SINGLE_MATCH);
        let cache = &state.scalars.team_selection_key_cache;
        assert_eq!((cache[at + TOTAL], cache[at + REMAINING]), (1, 1));
        let (home, away) = player_tie(&competition);
        let marker = if competition.round_format() == 0 {
            NO_MARKER
        } else if home == PLAYER {
            PLAYER_FIRST
        } else {
            PLAYER_SECOND
        };
        assert_eq!(recorded(&state, at), (marker, [0, home], [0, away]));
    }

    #[test]
    fn a_tie_s_legs_record_each_its_own_way_round() {
        let mut competition = cup_of(8, [TWO_LEGGED; 6]);
        let mut state = calendar_of(&mut competition, CUP_SLOT, (CUP_TEAMS, Some(PLAYER)));
        record_bracket(&mut state, &competition, &TournamentState::default()).expect("recorded");
        let (home, away) = player_tie(&competition);
        let (first, second) = (entry(&state, 0, FIRST_LEG), entry(&state, 0, SECOND_LEG));
        let marker = |first_side: u8| {
            if first_side == PLAYER {
                PLAYER_FIRST
            } else {
                PLAYER_SECOND
            }
        };
        assert_eq!(
            recorded(&state, first),
            (marker(home), [0, home], [0, away])
        );
        assert_eq!(
            recorded(&state, second),
            (marker(away), [0, away], [0, home])
        );
    }

    #[test]
    fn a_round_of_replays_records_its_replays_entry_its_phase_cleared() {
        let mut competition = cup_of(8, [REPLAYED; 6]);
        let mut state = calendar_of(&mut competition, CUP_SLOT, (CUP_TEAMS, Some(PLAYER)));
        let (single, replay) = (entry(&state, 0, SINGLE_MATCH), entry(&state, 0, REPLAY));
        assert_eq!(state.scalars.team_selection_key_cache[replay + PHASE], 1);
        competition.set_group_section_flag(1);
        record_bracket(&mut state, &competition, &TournamentState::default()).expect("recorded");
        let cache = &state.scalars.team_selection_key_cache;
        assert_eq!((cache[replay + TOTAL], cache[replay + PHASE]), (1, 0));
        assert_eq!(cache[single + TOTAL], 0, "the round's first matches left");
        // Not a round of replays: its single matches'.
        let mut state = calendar_of(&mut competition, CUP_SLOT, (CUP_TEAMS, Some(PLAYER)));
        competition.set_group_section_flag(0);
        record_bracket(&mut state, &competition, &TournamentState::default()).expect("recorded");
        let cache = &state.scalars.team_selection_key_cache;
        assert_eq!((cache[single + TOTAL], cache[replay + TOTAL]), (1, 0));
    }

    #[test]
    fn a_round_of_no_player_s_tie_records_none() {
        let mut competition = cup_of(8, [ONE_LEG; 6]);
        let mut state = calendar_of(&mut competition, CUP_SLOT, (CUP_TEAMS, None));
        competition.set_round_iterator(0);
        record_bracket(&mut state, &competition, &TournamentState::default()).expect("recorded");
        let at = entry(&state, 0, SINGLE_MATCH);
        assert_eq!(state.scalars.team_selection_key_cache[at + REMAINING], 0);
        // A round under way: none left.
        competition.set_round_iterator(1);
        record_bracket(&mut state, &competition, &TournamentState::default()).expect("recorded");
        assert_eq!(
            state.scalars.team_selection_key_cache[at + REMAINING],
            NONE_LEFT
        );
    }

    #[test]
    fn a_finished_cup_or_its_second_legs_record_nothing() {
        let mut competition = cup_of(8, [ONE_LEG; 6]);
        let state = calendar_of(&mut competition, CUP_SLOT, (CUP_TEAMS, Some(PLAYER)));
        for (finished, format) in [(1, 0), (0, SECOND_LEGS)] {
            let mut done = competition.clone();
            done.set_competition_finished(finished);
            done.set_competition_format(format);
            let mut after = state.clone();
            record_bracket(&mut after, &done, &TournamentState::default()).expect("nothing");
            assert_eq!(after, state);
        }
    }

    #[test]
    fn a_round_of_no_entry_or_of_no_team_is_refused() {
        let mut competition = cup_of(8, [ONE_LEG; 6]);
        let mut state = calendar_of(&mut competition, CUP_SLOT, (CUP_TEAMS, Some(PLAYER)));
        let mut other = competition.clone();
        other.set_comp_slot(CUP_SLOT + 1);
        assert_eq!(
            record_bracket(&mut state, &other, &TournamentState::default()),
            Err(CalendarError::Halt(NO_CUP_ENTRY))
        );
        state.teams.selected.truncate(usize::from(PLAYER));
        assert_eq!(
            record_bracket(&mut state, &competition, &TournamentState::default()),
            Err(CalendarError::NoTeam(i32::from(PLAYER)))
        );
    }

    /// The league of four's rules: its round robin, no split nor league phase.
    fn walk(
        state: &mut CareerState,
        competition: &mut RunningCompetition,
        friendly: bool,
    ) -> Result<(), CalendarError> {
        let schedules = schedules();
        let schedule: Option<Schedule> = schedules.of_size(LEAGUE_TEAMS).cloned();
        let rules = LeagueRules {
            schedule: schedule.as_ref(),
            splits: &[],
            phases: NO_PHASES,
        };
        let mut split = SplitState::default();
        let walked = record_league(
            state,
            (competition, &TournamentState::default()),
            (&rules, (&mut split, &mut NoPhaseHost), &NoTeams),
            friendly,
        );
        assert!(!split.walking, "the walk's mark cleared");
        walked
    }

    #[test]
    fn a_league_s_walk_records_the_club_s_fixture_each_day() {
        let mut competition = league_of_four();
        let mut state = calendar_of(&mut competition, LEAGUE_SLOT, (LEAGUE_SELECTED, None));
        walk(&mut state, &mut competition, false).expect("walked");
        let days = entries(&state);
        assert_eq!(days.len(), LEAGUE_DAYS);
        let club = CLUB.to_be_bytes();
        for at in days {
            let cache = &state.scalars.team_selection_key_cache;
            assert_eq!((cache[at + TOTAL], cache[at + REMAINING]), (1, 1));
            let (marker, first, second) = recorded(&state, at);
            let expected = if first == club {
                PLAYER_FIRST
            } else {
                PLAYER_SECOND
            };
            assert!(first == club || second == club, "the club's fixture");
            assert_eq!(marker, expected, "a league of two cycles marks its sides");
        }
        assert_eq!(competition.min_substitutes(), 0, "walked to its end");
        assert_eq!(
            state.scalars.view_random_phase,
            competition.view_random_phase(),
            "the view's phase the last phase's"
        );
        // Its progress reset after.
        reset_progress(&mut competition);
        assert_eq!(
            (
                competition.section_matches_progress(),
                competition.league_match_progress(),
                competition.league_current_slot(),
                competition.min_substitutes(),
            ),
            (0, 0, 0, competition.play_each_team().cast_unsigned())
        );
        assert_eq!(
            competition.view_random_phase(),
            competition.start_month().cast_unsigned()
        );
        assert!((0..STANDINGS_ROWS).all(|row| competition.row(row).line == Line::default()));
    }

    #[test]
    fn a_league_each_opponent_once_marks_a_friendly_s_sides_only() {
        for friendly in [false, true] {
            let mut competition = league_of_four();
            competition.set_play_each_team(ONCE);
            let mut state = calendar_of(&mut competition, LEAGUE_SLOT, (LEAGUE_SELECTED, None));
            walk(&mut state, &mut competition, friendly).expect("walked");
            let at = entries(&state)[0];
            let (marker, ..) = recorded(&state, at);
            assert_eq!(marker != NO_MARKER, friendly);
        }
    }

    #[test]
    fn a_league_done_records_nothing_and_one_of_no_entry_is_refused() {
        let mut competition = league_of_four();
        let state = calendar_of(&mut competition, LEAGUE_SLOT, (LEAGUE_SELECTED, None));
        let mut done = competition.clone();
        done.set_min_substitutes(0);
        let mut after = state.clone();
        walk(&mut after, &mut done, false).expect("nothing");
        assert_eq!(after, state);
        let mut other = competition.clone();
        other.set_comp_slot(CUP_SLOT);
        assert_eq!(
            walk(&mut state.clone(), &mut other, false),
            Err(CalendarError::Halt(NO_LEAGUE_ENTRY))
        );
    }
}
