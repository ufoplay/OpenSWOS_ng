//! `openswos_core::match_engine::end` against upstream's src/game_init.c and
//! src/career_status.c, run on a random match state on both sides: each step of the match's end
//! on two random team files from the random in-game teams (their players' record indices mostly
//! within the files, now and then below 0 or past the 16; substituted, injured, booked and scoring
//! or not): the countdown by the track of cards
//! (`InitInGameTeams_PlayerControlled`, from the match's second generator or a recording's fixed
//! value), the goals into a column (`AccumulateMatchGoalsIntoTeamFile`), the injuries
//! (`UpdatePlayerInjuries`), the cards (`ApplyPlayerStatusAfterSim`), a world's keepers' injuries
//! (`WorldRules_GkAfterMatch`, M8 #6b); a computer club's statuses kept or not, the cards drawn or
//! not, every game type, a training game, in 1996-97's game or a world of the SWOS 96/97 Mod's
//! rules. The state, the files and the keepers' generator after alike. Cases ours refuses (a
//! line-up or a goals' column past the team's) or upstream reads and writes past the records (a
//! keeper's record past them) are left out. Now and then the match has a long bench (M8 #6d4b:
//! 17 to 26 places), its places past the 16 kept as theirs are (`LongBench_Record`: none of a
//! selected team's past its 16).
#![cfg(not(oracle_unavailable))]

mod match_harness;
mod world_setup;

use match_harness::{Setting, WorldSetting, alike_answer, random_state, upstream_rules};
use openswos_common::{ByteReader, ByteWriter};
use openswos_core::match_engine::end::{
    MatchEnd, TeamPlaces, accumulate_goals, apply_player_status, count_down, keeper_after_match,
    long_bench_places, update_player_injuries,
};
use openswos_core::match_engine::portable::TeamSide;
use openswos_core::match_engine::rules::{BenchPlaces, MatchRules};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_core::sim::{ComputerStatuses, GameType, KeeperDraws, KeeperRoll, MatchTeam};
use openswos_hil_resource::{DosPlayerGame, PLAYER_GAME_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{AfterMatch, EndBuild, MatchFn, TEAM_RECORD};
use openswos_oracle::world_rules::KeeperWorld;
use openswos_rng::Rng;
use proptest::prelude::*;
use world_setup::{ALL_RULES, mod_rules, world};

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

/// A long bench's places drawn: past the game's 16, up to 26.
const LONG_BENCH: std::ops::RangeInclusive<u16> = 17..=26;

/// A long bench's places past the 16, each team's (`LB_EXTRA_PLACES`).
const LONG_BENCH_SEATS: usize = 10;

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
        Just(AfterMatch::Keepers),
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

/// Whether upstream's keepers' step reads and writes past the records: a keeper rolled for (not
/// substituted, not injured, no training game) of an index not one of the 16.
fn keeper_past_records(state: &MatchState, rules: &MatchRules) -> bool {
    let teams = &state.teams;
    !rules.training
        && [&teams.top_team_in_game, &teams.bottom_team_in_game]
            .iter()
            .any(|game| {
                let [keeper, ..] = &game.players;
                keeper.skip == 0
                    && keeper.is_injured == 0
                    && !(0..i8::try_from(PLACES).expect("16")).contains(&keeper.player_index)
            })
}

/// Ours: `step` on `files` from `state`'s in-game teams, the keepers drawn by `keepers`.
fn ours(
    state: &mut MatchState,
    (rules, end): (&MatchRules, &MatchEnd),
    ([top, bottom], keepers): (&mut [MatchTeam; 2], &mut KeeperDraws),
    step: AfterMatch,
) -> bool {
    let games = [
        state.teams.top_team_in_game.clone(),
        state.teams.bottom_team_in_game.clone(),
    ];
    let benches = [TeamSide::Top, TeamSide::Bottom]
        .map(|side| long_bench_places(state, side, rules.bench_places).expect("its places"));
    let places: Vec<TeamPlaces<'_>> = games
        .iter()
        .zip(&benches)
        .map(|(game, long_bench)| TeamPlaces { game, long_bench })
        .collect();
    let files = [&mut *top, &mut *bottom];
    match step {
        AfterMatch::Countdown => count_down(state, rules, files, end).is_ok(),
        AfterMatch::Goals(column) => places
            .iter()
            .zip(files)
            .all(|(team, file)| accumulate_goals(*team, file, column).is_ok()),
        AfterMatch::Injuries => places
            .iter()
            .zip(files)
            .all(|(team, file)| update_player_injuries(*team, file, end.computer).is_ok()),
        AfterMatch::Status => places
            .iter()
            .zip(files)
            .all(|(team, file)| apply_player_status(*team, file, (rules, end)).is_ok()),
        AfterMatch::Keepers => {
            let mut rng = Rng::default();
            rng.primary = state.generators.primary;
            rng.secondary = state.generators.secondary;
            let mut roll = KeeperRoll {
                rules: &end.mod_rules,
                game: end.game,
                draws: keepers,
                rng: &rng,
            };
            games
                .iter()
                .zip(files)
                .all(|(game, file)| keeper_after_match(game, file, rules, &mut roll).is_ok())
        }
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
        world in prop::option::weighted(0.5, world()),
        (places, bench_players) in (
            prop::option::weighted(0.3, LONG_BENCH),
            prop::collection::vec(player(), 2 * LONG_BENCH_SEATS),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let shape = Shape { long_bench: places.is_some(), ..Shape::default() };
        let mut state = random_state(&mut oracle, seed, shape);
        let drawn_into = |player: &mut DosPlayerGame, drawn: &(i8, bool, bool, i8, i8)| {
            let &(index, skip, injured, cards, goals) = drawn;
            player.player_index = index;
            player.skip = i8::from(skip);
            player.is_injured = i8::from(injured);
            player.num_yellow_cards = cards;
            player.goals_scored = goals;
        };
        let teams = &mut state.teams;
        for (player, drawn) in teams
            .top_team_in_game
            .players
            .iter_mut()
            .chain(teams.bottom_team_in_game.players.iter_mut())
            .zip(&players)
        {
            drawn_into(player, drawn);
        }
        if let Some(long) = state.long_bench.as_mut() {
            let (records, _) = long.lb_extra.as_chunks_mut::<PLAYER_GAME_LEN>();
            for (record, drawn) in records.iter_mut().zip(&bench_players) {
                let mut player =
                    DosPlayerGame::read(&mut ByteReader::new(record)).expect("a record");
                drawn_into(&mut player, drawn);
                let mut writer = ByteWriter::new();
                player.write(&mut writer);
                record.copy_from_slice(&writer.into_bytes());
            }
        }
        let mut records = [files.0, files.1];
        // Distinct teams: `GetPlayer` finds each by its number.
        records[1][COUNTRY] = records[0][COUNTRY];
        records[1][ORDINAL] = records[0][ORDINAL] ^ 1;
        let rules = MatchRules {
            cards_track,
            training,
            fixed_random: fixed,
            bench_places: places.map_or(BenchPlaces::default(), BenchPlaces),
            ..upstream_rules()
        };
        // The keepers' step is a world's: every rule on when none is drawn.
        let world = world.or((step == AfterMatch::Keepers).then_some(KeeperWorld { rules: ALL_RULES, seed: 0 }));
        let mod_rules = mod_rules(world);
        // In a world, its rules say what a computer club's records keep.
        let computer = if world.is_some() {
            let kept = mod_rules.computer();
            (kept.cards, kept.injuries)
        } else {
            computer
        };
        let end = MatchEnd {
            canceled: false,
            goals_column: None,
            drawn_cards,
            computer: ComputerStatuses { cards: computer.0, injuries: computer.1 },
            game: game_type(code),
            mod_rules,
        };
        if step == AfterMatch::Keepers && keeper_past_records(&state, &rules) {
            return Ok(());
        }
        let mut ours_state = state.clone();
        let mut files = records.map(|record| MatchTeam::selected(&record));
        let mut keepers = KeeperDraws { seed: world.map_or(0, |world| world.seed) };
        if !ours(&mut ours_state, (&rules, &end), (&mut files, &mut keepers), step) {
            return Ok(());
        }
        let setting = Setting {
            rules,
            world: WorldSetting { game_type: code, ..WorldSetting::default() },
            end_build: Some(EndBuild { files: records, computer, drawn_cards, world }),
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
        if world.is_some() {
            prop_assert_eq!(oracle.keepers_seed(), keepers.seed, "the keepers' generator after");
        }
    }
}
