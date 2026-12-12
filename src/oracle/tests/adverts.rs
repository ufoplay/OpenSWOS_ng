//! `openswos_core::match_engine::adverts` against upstream's src/adverts.c's simulation half, run
//! on a random match state on both sides (the HUD sprites' display-local fields left out, the
//! view's): the adverts' state reset, shown and hidden; their frame in training, in play, with
//! the camera down the pitch, after a goal, while the keeper holds the ball, at full time, a new
//! one by the draws (the restart's place at its edges, fixed draws at the chance's edge), its
//! slide's lines and pause at their edges; the corner flags by the camera at the pitch's middle
//! in three views; the spinning S held or turned. Cases ours refuses are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::adverts::{
    init_advertisements, manage_advertisements, set_advertisements_visible, spin_big_s_sprite,
    update_corner_flag_sprite,
};
use openswos_core::match_engine::game_types::{GameState, PlayState};
use openswos_core::match_engine::rules::{MatchRules, SimView};
use openswos_core::match_engine::sprites::SpriteId;
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The restart's x at the adverts' picks' edges.
const FOUL_XS: [u16; 6] = [325, 326, 327, 345, 346, 347];

/// The slide's lines at its pause's and its end's edges.
const LINES: [u16; 4] = [5, 6, 12, 13];

/// The player indicator's places about the spinning S's lower one.
const INDICATORS: [u16; 3] = [2, 3, 4];

/// The fixed draws at the advert's chance's edge and its picks'.
const DRAWS: [u8; 6] = [0, 1, 85, 86, 128, 129];

/// The camera's y at the adverts' sight's edge and the flags' middle.
const CAMERA_YS: [i16; 6] = [84, 85, 0, 312, 313, 400];

/// The camera's x at the flags' middle.
const CAMERA_XS: [i16; 4] = [0, 167, 168, 336];

/// The views the flags are measured in: the Amiga's, a wider draw.
fn view() -> impl Strategy<Value = SimView> {
    prop_oneof![
        Just(SimView::default()),
        Just(SimView {
            width: 336,
            height: 272,
            draw_width: 480
        }),
        Just(SimView {
            width: 320,
            height: 200,
            draw_width: 320
        }),
        Just(SimView {
            width: 336,
            height: 272,
            draw_width: 337
        }),
    ]
}

/// `state`'s sprites hidden but the adverts: the draw list holds them.
fn mostly_hidden(state: &mut MatchState) {
    for sprite in SpriteId::ALL {
        state.sprites[sprite].visible = 0;
    }
}

/// One of ours, run: whether it accepted the state.
type Ours = fn(&mut MatchState, &MatchRules) -> bool;

/// Ours, in the order of the oracle's `ADVERT_FUNCTIONS`.
const OURS: [Ours; 6] = [
    |state, _| init_advertisements(state).is_ok(),
    |state, _| set_advertisements_visible(state, true).is_ok(),
    |state, _| set_advertisements_visible(state, false).is_ok(),
    |state, rules| manage_advertisements(state, rules).is_ok(),
    |state, rules| {
        update_corner_flag_sprite(state, rules);
        true
    },
    |state, rules| {
        spin_big_s_sprite(state, rules);
        true
    },
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_adverts_are_upstream_s(
        seed in 1..u64::MAX,
        function in 0..OURS.len(),
        (training, play, game_state, goal) in (
            prop::bool::weighted(0.1),
            prop_oneof![1 => Just(PlayState::InProgress.word()), 4 => Just(PlayState::Stopped.word())],
            prop_oneof![
                4 => Just(GameState::GoalOutLeft),
                1 => Just(GameState::KeeperHoldsBall),
                1 => Just(GameState::ResultAfterTheGame),
                1 => Just(GameState::ThrowInBackLeft),
            ],
            prop::bool::weighted(0.1),
        ),
        (index, slide, line, frames) in (
            prop_oneof![3 => Just(0u16), 1 => 1u16..=3, 1 => Just(0xFFFF), 1 => any::<u16>()],
            prop_oneof![3 => Just(0u16), 1 => 1u16..=2, 1 => any::<u16>()],
            prop_oneof![2 => prop::sample::select(LINES.to_vec()), 2 => 4u16..=13, 1 => any::<u16>()],
            prop_oneof![2 => (0u16..64).prop_map(|eighths| eighths * 8), 1 => any::<u16>()],
        ),
        (foul, fixed, camera, view) in (
            prop::sample::select(FOUL_XS.to_vec()),
            prop_oneof![3 => prop::sample::select(DRAWS.to_vec()).prop_map(Some), 1 => Just(None)],
            (prop::sample::select(CAMERA_XS.to_vec()), prop::sample::select(CAMERA_YS.to_vec())),
            view(),
        ),
        (spinning, subs, stats, ticks, visible) in (
            any::<bool>(),
            (any::<bool>(), any::<bool>()),
            (any::<bool>(), any::<bool>()),
            prop_oneof![1u16..=3, any::<u16>()],
            any::<bool>(),
        ),
        indicator in prop::sample::select(INDICATORS.to_vec()),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.flow.game_state_pl = play;
        state.flow.game_state = u16::from(u8::from(game_state));
        state.flow.foul_xcoordinate = foul;
        state.camera.goal_camera_mode = u16::from(goal);
        state.camera.camera_x = Fixed::from_parts(camera.0, 0);
        state.camera.camera_y = Fixed::from_parts(camera.1, 0);
        let adverts = &mut state.adverts;
        adverts.advert_index = index;
        adverts.advert_slide_timer = slide;
        adverts.current_animated_ad_line = line;
        adverts.spin_big_s = u16::from(spinning);
        state.clock.frame_count = frames;
        state.clock.last_frame_ticks = ticks;
        state.bench.in_substitutes_menu = u16::from(subs.0);
        state.bench.subs_state = u16::from(subs.1).into();
        state.bench.showing_user_stats = u16::from(stats.0);
        state.flow.stats_timer = u16::from(stats.1);
        mostly_hidden(&mut state);
        state.sprites[SpriteId::Advert0].visible = i16::from(visible);
        state.result.current_player_indicator_position = indicator;
        let rules = MatchRules { training, fixed_random: fixed, view, ..upstream_rules() };
        let setting = Setting { rules: rules.clone(), display_local_ignored: true, ..Setting::default() };
        let ours = OURS[function];
        if !ours(&mut state.clone(), &rules) {
            return Ok(());
        }
        let index = u8::try_from(function).expect("6");
        alike_answer(&mut oracle, (&state, &setting), MatchFn::Adverts(index), |state| {
            assert!(ours(state, &rules));
            0
        })?;
    }
}
