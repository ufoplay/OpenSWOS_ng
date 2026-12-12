//! `openswos_core::match_engine::animated_patterns`' crowd frame against upstream's
//! src/animated_patterns.c `DrawAnimatedPatterns`, run on a random match state on both sides:
//! the crowd's mood (training, the kick-off's wait, in play, the keeper holding the ball, out of
//! play, a goal's cheers at their edges by the stand in sight and the fans' sides, an instant
//! replay's kept mood and an unknown one), the patterns animating or free, the stands' fan
//! tiles at their edges (none, still, animated, the last), the camera at the stands' sight's
//! edges and across the pitch, a wider simulated view's mirror. Cases ours refuses are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::animated_patterns::draw_animated_patterns;
use openswos_core::match_engine::game_types::{GameState, PlayState};
use openswos_core::match_engine::portable::{Pointer, TeamSide, TileSlot};
use openswos_core::match_engine::rules::{MatchRules, SimView};
use openswos_core::match_engine::state::Shape;
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The fan tiles at their edges: none, the first, still and animated ones, the last, past it.
const FAN_TILES: [u16; 8] = [0, 1, 2, 3, 4, 21, 22, 23];

/// The goal's cheers' counter at its phases' edges.
const GOAL_COUNTERS: [u16; 10] = [0, 1, 24, 25, 199, 200, 224, 225, 299, 300];

/// The camera's y at the stands' sight's and the halves' edges.
const CAMERA_YS: [i16; 7] = [0, 63, 64, 440, 441, 543, 544];

/// The camera's x across the pitch.
const CAMERA_XS: [i16; 5] = [0, 15, 16, 160, 336];

/// The views the patterns' columns are measured in: the Amiga's, a draw a column wider, a wider
/// draw.
fn view() -> impl Strategy<Value = SimView> {
    prop_oneof![
        2 => Just(SimView::default()),
        1 => Just(SimView {
            width: 336,
            height: 272,
            draw_width: 337
        }),
        1 => Just(SimView {
            width: 336,
            height: 272,
            draw_width: 480
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_crowd_is_upstream_s(
        seed in 1..u64::MAX,
        (training, replay, mood, play, game) in (
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.2),
            prop_oneof![3 => 0u16..=7, 1 => any::<u16>()],
            prop_oneof![1 => Just(PlayState::InProgress.word()), 3 => Just(PlayState::Stopped.word())],
            prop_oneof![4 => Just(GameState::GoalOutLeft), 1 => Just(GameState::KeeperHoldsBall)],
        ),
        (counter, goal, fans, scored, swapped) in (
            prop::sample::select(GOAL_COUNTERS.to_vec()),
            any::<bool>(),
            prop_oneof![3 => Just(0u16), 1 => 1u16..=3, 1 => any::<u16>()],
            prop_oneof![Just(Pointer::To(TeamSide::Top)), Just(Pointer::To(TeamSide::Bottom)), Just(Pointer::Null)],
            any::<bool>(),
        ),
        (camera, view, fixed, patterns) in (
            (prop::sample::select(CAMERA_XS.to_vec()), prop::sample::select(CAMERA_YS.to_vec())),
            view(),
            prop_oneof![1 => any::<u8>().prop_map(Some), 1 => Just(None)],
            prop::collection::vec(prop_oneof![3 => Just(0xFFFFu16), 1 => Just(0), 1 => 42u16..168, 1 => 2142u16..2268], 8),
        ),
        (tiles, table, index) in (
            prop::collection::vec(prop_oneof![1 => Just(None), 4 => prop::sample::select(FAN_TILES.to_vec()).prop_map(Some)], 252),
            prop::collection::vec(0u8..63, 64),
            prop_oneof![3 => 0u16..64, 1 => any::<u16>()],
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.replay.replay_state = u16::from(replay).into();
        state.flow.game_state_pl = play;
        state.flow.game_state = u16::from(u8::from(game));
        state.crowd.goal_counter = u16::from(goal);
        state.ball.team_scored_game_ptr = scored;
        state.ball.last_team_played_before_break = Pointer::To(TeamSide::Top);
        state.camera.camera_x = Fixed::from_parts(camera.0, 0);
        state.camera.camera_y = Fixed::from_parts(camera.1, 0);
        let animation = &mut state.animation;
        animation.anim_patterns_state = mood;
        animation.patterns_goal_counter = counter;
        animation.show_fans_counter = fans;
        animation.anim_patterns_index = index;
        animation.anim_patterns_random_table.copy_from_slice(&table);
        for (slot, &pattern) in animation.animated_patterns.iter_mut().zip(&patterns) {
            *slot = pattern;
        }
        for (slot, &tile) in animation
            .pitch_dat_buffer_top_fans
            .iter_mut()
            .chain(animation.pitch_dat_buffer_bottom_fans.iter_mut())
            .zip(&tiles)
        {
            *slot = TileSlot(tile);
        }
        let rules = MatchRules {
            training,
            view,
            fixed_random: fixed,
            fans_sides_swapped: swapped,
            ..upstream_rules()
        };
        let setting = Setting { rules: rules.clone(), ..Setting::default() };
        if draw_animated_patterns(&mut state.clone(), &rules).is_err() {
            return Ok(());
        }
        alike_answer(&mut oracle, (&state, &setting), MatchFn::DrawAnimatedPatterns, |state| {
            draw_animated_patterns(state, &rules).expect("accepted");
            0
        })?;
    }
}
