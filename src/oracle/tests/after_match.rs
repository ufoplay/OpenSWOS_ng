//! `openswos_core::match_engine::end` against upstream's src/game_init.c and
//! src/career_status.c, run on a random match state on both sides: each step of the match's end
//! on two random team files from the random in-game teams (their players' record indices mostly
//! within the files, now and then below 0 or past the 16; substituted, injured, booked and scoring
//! or not): the countdown by the track of cards
//! (`InitInGameTeams_PlayerControlled`, from the match's second generator or a recording's fixed
//! value), the goals into a column (`AccumulateMatchGoalsIntoTeamFile`), the injuries
//! (`UpdatePlayerInjuries`), the cards (`ApplyPlayerStatusAfterSim`); a computer club's statuses
//! kept or not, the cards drawn or not, every game type, a training game. The state and the files
//! after alike. Cases ours refuses (a line-up or a goals' column past the team's: upstream reads
//! and writes past them) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, WorldSetting, alike_answer, random_state};
use openswos_core::match_engine::end::{
    MatchEnd, accumulate_goals, apply_player_status, count_down, update_player_injuries,
};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_core::sim::{ComputerStatuses, GameType, MatchTeam};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{AfterMatch, EndBuild, MatchFn, TEAM_RECORD};
use proptest::prelude::*;

/// A team file's byte of its country, of its place in its file, of its controls.
const COUNTRY: usize = 0;

/// See [`COUNTRY`].
const ORDINAL: usize = 1;

/// See [`COUNTRY`].
const CONTROLS: usize = 4;

/// A team file's line-up's first byte (`playerNumbers[16]`).
const LINE_UP_AT: usize = 60;

/// The places a team's line-up orders, and its records.
const PLACES: u8 = 16;

/// The team controls' codes.
const CONTROL_CODES: u8 = 4;

/// The game's types (`_gameType`: none, a DIY competition, a preset one, a season, a career).
const GAME_TYPES: u16 = 5;

/// The goals' columns drawn: a record's five, and past them.
const COLUMNS: u16 = 8;

/// A team file: random bytes, its controls drawn, its line-up mostly within its records.
fn record() -> impl Strategy<Value = [u8; TEAM_RECORD]> {
    (
        prop::collection::vec(any::<u8>(), TEAM_RECORD),
        prop_oneof![3 => 0..CONTROL_CODES, 1 => any::<u8>()],
        prop::array::uniform16(prop_oneof![200 => 0..PLACES, 1 => any::<u8>()]),
    )
        .prop_map(|(bytes, controls, line_up)| {
            let mut record = [0; TEAM_RECORD];
            record.copy_from_slice(&bytes);
            record[CONTROLS] = controls;
            record[LINE_UP_AT..LINE_UP_AT + line_up.len()].copy_from_slice(&line_up);
            record
        })
}

/// A player's record index: mostly one of the 16, now and then none or past them.
fn player_index() -> impl Strategy<Value = i8> {
    let places = i8::try_from(PLACES).expect("16");
    prop_oneof![16 => 0..places, 1 => -1i8..0, 1 => places..=i8::MAX]
}

/// A player's match: his record index, whether he was substituted, injured, his cards, his
/// goals (now and then any).
fn player() -> impl Strategy<Value = (i8, bool, bool, i8, i8)> {
    (
        player_index(),
        prop::bool::weighted(0.2),
        prop::bool::weighted(0.3),
        prop_oneof![8 => 0i8..4, 1 => any::<i8>()],
        prop_oneof![8 => 0i8..3, 1 => any::<i8>()],
    )
}

/// A step of the match's end.
fn step() -> impl Strategy<Value = AfterMatch> {
    prop_oneof![
        Just(AfterMatch::Countdown),
        (0..COLUMNS).prop_map(AfterMatch::Goals),
        Just(AfterMatch::Injuries),
        Just(AfterMatch::Status),
    ]
}

/// The game type of code `code` (`_gameType`).
fn game_type(code: u16) -> GameType {
    match code {
        0 => GameType::NoCompetition,
        3 => GameType::Season,
        4 => GameType::Career,
        _ => GameType::Competition,
    }
}

/// Ours: `step` on `files` from `state`'s in-game teams.
fn ours(
    state: &mut MatchState,
    (rules, end): (&MatchRules, &MatchEnd),
    [top, bottom]: &mut [MatchTeam; 2],
    step: AfterMatch,
) -> bool {
    let games = [
        state.teams.top_team_in_game.clone(),
        state.teams.bottom_team_in_game.clone(),
    ];
    let files = [&mut *top, &mut *bottom];
    match step {
        AfterMatch::Countdown => count_down(state, rules, files, end).is_ok(),
        AfterMatch::Goals(column) => games
            .iter()
            .zip(files)
            .all(|(game, file)| accumulate_goals(game, file, column).is_ok()),
        AfterMatch::Injuries => games
            .iter()
            .zip(files)
            .all(|(game, file)| update_player_injuries(game, file, end.computer).is_ok()),
        AfterMatch::Status => games
            .iter()
            .zip(files)
            .all(|(game, file)| apply_player_status(game, file, (rules, end)).is_ok()),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn a_match_s_end_is_upstream_s(
        seed in 1..u64::MAX,
        files in (record(), record()),
        players in prop::collection::vec(player(), 32),
        step in step(),
        (cards_track, training, fixed) in (
            prop_oneof![Just(0u16), Just(1), any::<u16>()],
            prop::bool::weighted(0.2),
            prop::option::weighted(0.1, any::<u8>()),
        ),
        (code, computer, drawn_cards) in (0..GAME_TYPES, any::<(bool, bool)>(), prop::bool::weighted(0.8)),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let teams = &mut state.teams;
        for (player, drawn) in teams
            .top_team_in_game
            .players
            .iter_mut()
            .chain(teams.bottom_team_in_game.players.iter_mut())
            .zip(&players)
        {
            let &(index, skip, injured, cards, goals) = drawn;
            player.player_index = index;
            player.skip = i8::from(skip);
            player.is_injured = i8::from(injured);
            player.num_yellow_cards = cards;
            player.goals_scored = goals;
        }
        let mut records = [files.0, files.1];
        // Distinct teams: `GetPlayer` finds each by its number.
        records[1][COUNTRY] = records[0][COUNTRY];
        records[1][ORDINAL] = records[0][ORDINAL] ^ 1;
        let rules = MatchRules { cards_track, training, fixed_random: fixed, ..MatchRules::default() };
        let end = MatchEnd {
            canceled: false,
            goals_column: None,
            drawn_cards,
            computer: ComputerStatuses { cards: computer.0, injuries: computer.1 },
            game: game_type(code),
        };
        let mut ours_state = state.clone();
        let mut files = records.map(|record| MatchTeam::selected(&record));
        if !ours(&mut ours_state, (&rules, &end), &mut files, step) {
            return Ok(());
        }
        let setting = Setting {
            rules,
            world: WorldSetting { game_type: code, ..WorldSetting::default() },
            end_build: Some(EndBuild { files: records, computer, drawn_cards }),
            ..Setting::default()
        };
        alike_answer(&mut oracle, (&state, &setting), MatchFn::AfterMatch(step), |state| {
            *state = ours_state.clone();
            0
        })?;
        let theirs = oracle.form_teams();
        for (theirs, file) in theirs.iter().zip(&files) {
            prop_assert_eq!(&theirs[..], file.image(), "a team's file after");
        }
    }
}
