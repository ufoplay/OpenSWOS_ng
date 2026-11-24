//! `openswos_core::match_engine::match_setup` and `referee` against upstream's src/match_setup.c
//! and src/referee.c, each function run on a random match state on both sides: the ball placed,
//! the teams' passing and kicking reset, the players stopped (both releases' rules, random states
//! and sent-away flags, the teams' sprites' tables the game's), the referee removed, the crowd's
//! animation reset, a referee's animation table set (each table, a direction it has frames for).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike, alike_answer, random_state};
use openswos_core::match_engine::ids::AnimTable;
use openswos_core::match_engine::match_setup::{
    init_animated_patterns, remove_referee, reset_both_teams_passing_kicking, set_ball_position,
    stop_all_players,
};
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot};
use openswos_core::match_engine::referee::init_referee_animation_table;
use openswos_core::match_engine::sprites::SpriteId;
use openswos_core::match_engine::state::Shape;
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The bottom team's first slot of the sprites' table.
const BOTTOM_SLOT: u16 = 11;

/// The players of both teams.
const PLAYERS: usize = 22;

fn style() -> impl Strategy<Value = &'static dyn GameStyle> {
    prop_oneof![
        Just(&Amiga50Hz as &'static dyn GameStyle),
        Just(&Dos70Hz as &'static dyn GameStyle)
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_setup_s_leaves_are_upstream_s(seed in 1..u64::MAX, x in any::<i16>(), y in any::<i16>()) {
        let mut oracle = Oracle::lock();
        let state = random_state(&mut oracle, seed, Shape::default());
        alike(&mut oracle, &state, MatchFn::SetBallPosition(x, y), |state| {
            set_ball_position(state, x, y);
        })?;
        alike(
            &mut oracle,
            &state,
            MatchFn::ResetBothTeamsPassingKicking,
            reset_both_teams_passing_kicking,
        )?;
        alike(&mut oracle, &state, MatchFn::RemoveReferee, |state| {
            remove_referee(state).expect("the waiting table's first direction");
        })?;
        alike(&mut oracle, &state, MatchFn::InitAnimatedPatterns, init_animated_patterns)?;
    }

    #[test]
    fn the_players_stop_as_upstream_s(
        seed in 1..u64::MAX,
        style in style(),
        states in prop::collection::vec(prop_oneof![0u8..=16, any::<u8>()], PLAYERS),
        sent_away in prop::collection::vec(prop_oneof![Just(0i16), any::<i16>()], PLAYERS),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(BOTTOM_SLOT));
        for (index, sprite) in SpriteId::ALL.iter().take(PLAYERS).enumerate() {
            state.sprites[*sprite].player_state = states[index];
            state.sprites[*sprite].sent_away = sent_away[index];
        }
        let setting = Setting { style, ..Setting::default() };
        alike_answer(&mut oracle, (&state, &setting), MatchFn::StopAllPlayers, |state| {
            stop_all_players(state, style).expect("the game's tables");
            0
        })?;
    }

    #[test]
    fn a_referee_s_table_is_set_as_upstream_s(
        seed in 1..u64::MAX,
        table in 0..AnimTable::ALL.len(),
        pick in any::<usize>(),
    ) {
        let table_id = AnimTable::ALL[table];
        let (_, arrays) = table_id.data();
        let directions: Vec<usize> = (0..usize::from(table_id.frames()))
            .filter(|&direction| arrays.get(direction).copied().flatten().is_some())
            .collect();
        prop_assume!(!directions.is_empty());
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let direction = directions[pick % directions.len()];
        state.sprites[SpriteId::Referee].direction = i16::try_from(direction).expect("32");
        let index = u8::try_from(table).expect("33 tables");
        alike(&mut oracle, &state, MatchFn::InitRefereeAnimationTable(index), |state| {
            init_referee_animation_table(state, table_id).expect("a direction of frames");
        })?;
    }
}
