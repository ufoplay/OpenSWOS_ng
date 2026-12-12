//! `openswos_core::match_engine::hud`'s player name against upstream's src/game_hud.c
//! `SetCurrentPlayerName`, run on a random match state on both sides: every corner and one past
//! them, the result up or not, the scorer and the booked player blinking, the last player
//! before the goalkeeper, the last player who played the ball in play and out of it (the team
//! with the ball or not, its controlled player or none), the nobody's-ball counters at their
//! edges, the name tables' ordinals (a long bench's substitutes' and past them), the players'
//! ordinals about the tables' edges, both releases' views, views of the original's width to wider
//! than the HUD's box, the camera across the pitch; cases ours refuses (upstream reads through
//! nothing) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::game_types::PlayState;
use openswos_core::match_engine::hud::set_current_player_name;
use openswos_core::match_engine::portable::{Pointer, TeamSide};
use openswos_core::match_engine::rules::{MatchRules, SimView};
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{PL_ORDINALS_TABLE_LEN, Shape};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The views' widths: the original's, wider, the HUD box's widest, wider still.
const VIEW_WIDTHS: [i16; 4] = [336, 400, 480, 672];

/// The nobody's-ball timer about its ends: run out, its last frames, its start.
const TIMERS: [u16; 6] = [0, 1, 2, 49, 50, 51];

/// The players' ordinals about the name tables' edges: none, a team's places, the bottom
/// team's, past both.
const ORDINALS: [i16; 7] = [0, 1, 16, 17, 32, 33, -1];

/// A team's player, by his slot of both teams'.
fn player() -> impl Strategy<Value = SpriteId> {
    (0..2 * TEAM_PLAYERS).prop_map(|slot| SpriteId::at_slot(slot).expect("a player"))
}

/// A player pointer: mostly a player, sometimes none.
fn pointer(none: u32) -> impl Strategy<Value = Pointer<SpriteId>> {
    prop_oneof![none => Just(Pointer::Null), 3 => player().prop_map(Pointer::To)]
}

/// A team pointer: mostly a team, now and then none.
fn team() -> impl Strategy<Value = Pointer<TeamSide>> {
    prop_oneof![
        4 => Just(Pointer::To(TeamSide::Top)),
        4 => Just(Pointer::To(TeamSide::Bottom)),
        1 => Just(Pointer::Null),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_player_s_name_is_upstream_s(
        seed in 1..u64::MAX,
        (corner, result_up, tick, dos_view, camera_y, (camera_x, width)) in (
            prop_oneof![4 => 0u16..=5, 1 => any::<u16>()],
            prop::bool::weighted(0.2),
            any::<u16>(),
            any::<bool>(),
            prop_oneof![0i16..=700, any::<i16>()],
            (prop_oneof![3 => 0i16..=336, 1 => any::<i16>()], prop::sample::select(VIEW_WIDTHS.to_vec())),
        ),
        (scorer, card, booked, before_keeper) in (
            pointer(6),
            prop_oneof![4 => Just(0u16), 1 => 1u16..=3],
            (pointer(1), team()),
            pointer(4),
        ),
        (played, play, teams, controlled, has_ball) in (
            (pointer(1), team(), team()),
            prop_oneof![Just(PlayState::InProgress.word()), Just(PlayState::Stopped.word())],
            (team(), team()),
            (pointer(1), pointer(1)),
            (any::<bool>(), any::<bool>()),
        ),
        (timer, last_frame, ordinals, table) in (
            prop::sample::select(TIMERS.to_vec()),
            prop_oneof![0u16..=2, any::<u16>()],
            prop::collection::vec(prop_oneof![6 => 1i16..=16, 2 => prop::sample::select(ORDINALS.to_vec()), 1 => any::<i16>()], 2 * usize::from(TEAM_PLAYERS)),
            prop::collection::vec(prop_oneof![4 => 0u8..16, 2 => 16u8..26, 1 => any::<u8>()], PL_ORDINALS_TABLE_LEN),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.result.current_player_indicator_position = corner;
        state.flow.result_timer = u16::from(result_up);
        state.clock.current_game_tick = tick;
        state.camera.camera_y = Fixed::from_parts(camera_y, 0);
        let ball = &mut state.ball;
        ball.current_scorer = scorer;
        ball.last_player_before_goalkeeper = before_keeper;
        (ball.last_player_played, ball.last_team_played, ball.last_team_scored) = played;
        state.referee.which_card = card.into();
        state.referee.booked_player = booked.0;
        state.unregistered.last_team_booked = booked.1;
        state.flow.game_state_pl = play;
        state.flow.nobodys_ball_timer = timer;
        state.flow.nobodys_ball_last_frame = last_frame;
        let data = &mut state.teams;
        data.top_team_data.in_game_team = teams.0;
        data.bottom_team_data.in_game_team = teams.1;
        data.top_team_data.controlled_player = controlled.0;
        data.bottom_team_data.controlled_player = controlled.1;
        data.top_team_data.player_has_ball = i16::from(has_ball.0);
        data.bottom_team_data.player_has_ball = i16::from(has_ball.1);
        for (slot, &ordinal) in (0..).zip(&ordinals) {
            state.sprites[SpriteId::at_slot(slot).expect("a player")].player_ordinal = ordinal;
        }
        state.bench.pl_ordinals_table.copy_from_slice(&table);
        state.camera.camera_x = state.camera.camera_x.with_whole(camera_x);
        let view = SimView { width, ..SimView::default() };
        let rules = MatchRules { dos_view, view, ..upstream_rules() };
        let setting = Setting { rules: rules.clone(), ..Setting::default() };
        if set_current_player_name(&mut state.clone(), &rules).is_err() {
            return Ok(());
        }
        alike_answer(&mut oracle, (&state, &setting), MatchFn::SetCurrentPlayerName, |state| {
            set_current_player_name(state, &rules).expect("accepted");
            0
        })?;
    }
}
