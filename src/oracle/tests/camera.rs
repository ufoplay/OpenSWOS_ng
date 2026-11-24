//! `openswos_core::match_engine::camera` against upstream's src/camera.c, src/move_camera.c (and
//! the oracle's stub of src/display.c's `SetCameraCoordinates`, its simulation half), each run
//! on a random match state on both sides: the origin and height the simulation's draw width sees
//! (random views: the original's, the DOS view's, wide draws), the camera set, the camera's move
//! (a booking, a shoot-out, the bench and its menu, play and its set pieces, the breaks; both
//! releases' aim; training matches).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state};
use openswos_core::match_engine::camera::{
    move_camera, set_camera_coordinates, sim_draw_camera_x, sim_draw_camera_y, sim_draw_height,
};
use openswos_core::match_engine::game_types::PlayState;
use openswos_core::match_engine::portable::{Pointer, TeamSide};
use openswos_core::match_engine::rules::{MatchRules, SimView};
use openswos_core::match_engine::sprites::SpriteId;
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The directions a sprite faces.
const DIRECTIONS: i16 = 8;

/// The highest game state's code.
const LAST_STATE: u16 = 31;

/// The breaks' states, from the game's start to its end (21 to 30).
const BREAKS: std::ops::RangeInclusive<u16> = 21..=30;

/// The camera's y at the edges of the bench view's window (313 ± 10 in the original's view,
/// 349 ± 10 in the DOS view's).
const BENCH_EDGES: [i16; 8] = [302, 303, 323, 324, 338, 339, 359, 360];

fn view() -> impl Strategy<Value = SimView> {
    prop_oneof![
        Just(SimView::default()),
        Just(SimView {
            width: 320,
            height: 200,
            draw_width: 320
        }),
        (
            prop::sample::select(vec![320i16, 336, 546, 570, 598, 672]),
            prop::sample::select(vec![200i16, 272]),
            prop::sample::select(vec![336i32, 484, 650, 672, 700]),
        )
            .prop_map(|(width, height, draw_width)| SimView {
                width,
                height,
                draw_width
            }),
    ]
}

fn style() -> impl Strategy<Value = &'static dyn GameStyle> {
    prop_oneof![
        Just(&Amiga50Hz as &'static dyn GameStyle),
        Just(&Dos70Hz as &'static dyn GameStyle),
    ]
}

fn position() -> impl Strategy<Value = (Fixed, Fixed)> {
    (
        prop_oneof![(0i16..=352, any::<u16>()), (any::<i16>(), any::<u16>())],
        (0i16..=700, any::<u16>()),
    )
        .prop_map(|((x, x_fraction), (y, y_fraction))| {
            (
                Fixed::from_parts(x, x_fraction),
                Fixed::from_parts(y, y_fraction),
            )
        })
}

fn sprite() -> impl Strategy<Value = SpriteId> {
    prop::sample::select(SpriteId::ALL.to_vec())
}

fn info(
    state: &mut MatchState,
    team: TeamSide,
) -> &mut openswos_core::match_engine::records::TeamInfo {
    match team {
        TeamSide::Top => &mut state.teams.top_team_data,
        TeamSide::Bottom => &mut state.teams.bottom_team_data,
    }
}

/// The camera's random situation: a booking, a shoot-out, the bench's timers and menu, the play's
/// state and the game's, the last team and its controlled player, the camera's direction.
type Situation = (
    (bool, bool, u16, u16, u16, u16),
    (u16, u16, u16),
    (Option<TeamSide>, Option<SpriteId>, i16, i16),
);

fn situation() -> impl Strategy<Value = Situation> {
    (
        (
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.1),
            prop_oneof![4 => Just(0u16), 1 => any::<u16>()],
            prop_oneof![4 => Just(0u16), 1 => any::<u16>()],
            prop_oneof![3 => Just(0u16), 1 => any::<u16>()],
            prop_oneof![Just(0u16), Just(1u16)],
        ),
        (
            prop_oneof![
                Just(PlayState::InProgress.word()),
                Just(PlayState::Stopped.word()),
                any::<u16>(),
            ],
            prop_oneof![0..=LAST_STATE, BREAKS, any::<u16>()],
            prop_oneof![Just(0u16), Just(0xFFFFu16), any::<u16>()],
        ),
        (
            prop_oneof![
                Just(None),
                Just(Some(TeamSide::Top)),
                Just(Some(TeamSide::Bottom)),
            ],
            prop_oneof![Just(None), sprite().prop_map(Some)],
            0..DIRECTIONS,
            -1..DIRECTIONS,
        ),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_draw_origin_is_upstream_s(
        seed in 1..u64::MAX,
        view in view(),
        (camera_x, camera_y) in position(),
        (x, y) in (any::<i16>(), any::<i16>()),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.camera.camera_x = camera_x;
        state.camera.camera_y = camera_y;
        let setting = Setting { rules: MatchRules { view, ..MatchRules::default() }, ..Setting::default() };
        alike_answer(&mut oracle, (&state, &setting), MatchFn::SimDrawCameraX, |state| {
            i64::from(sim_draw_camera_x(state, view))
        })?;
        alike_answer(&mut oracle, (&state, &setting), MatchFn::SimDrawHeight, |_| {
            i64::from(sim_draw_height(view))
        })?;
        alike_answer(&mut oracle, (&state, &setting), MatchFn::SimDrawCameraY, |state| {
            i64::from(sim_draw_camera_y(state, view))
        })?;
        alike_answer(&mut oracle, (&state, &setting), MatchFn::SetCameraCoordinates(x, y), |state| {
            set_camera_coordinates(state, x, y);
            0
        })?;
    }

}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_camera_moves_as_upstream_s(
        seed in 1..u64::MAX,
        (view, style, training) in (view(), style(), prop::bool::weighted(0.3)),
        situation in situation(),
        (camera, bench_y, ball, booked) in (
            position(),
            prop_oneof![Just(None), prop::sample::select(BENCH_EDGES.to_vec()).prop_map(Some)],
            position(),
            sprite(),
        ),
        (speeds, bench_x, fans) in (
            (prop_oneof![-44i16..=44, any::<i16>()], prop_oneof![-44i16..=44, any::<i16>()]),
            prop_oneof![0u16..=600, any::<u16>()],
            prop_oneof![4 => Just(0u16), 1 => Just(1u16), 1 => any::<u16>()],
        ),
        (ball_course, goals) in (
            (prop_oneof![Just(0i32), any::<i32>()], prop_oneof![Just(0i32), any::<i32>()]),
            ((prop_oneof![Just(-1i16), any::<i16>()], any::<bool>()), (prop_oneof![Just(-1i16), any::<i16>()], any::<bool>())),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let ((card, penalties, waiting, leaving, menu, substituting), (play, game, penalties_state), (last_team, controlled, direction, camera_direction)) = situation;
        state.referee.which_card = u16::from(card);
        state.referee.booked_player = Pointer::To(booked);
        state.penalties.playing_penalties = u16::from(penalties);
        state.flow.wait_for_player_to_go_in_timer = waiting;
        state.bench.leaving_subs_menu = leaving;
        state.bench.in_substitutes_menu = menu;
        state.bench.substitute_in_progress = substituting;
        state.bench.bench_xlimit = bench_x;
        state.flow.game_state_pl = play;
        state.flow.game_state = game;
        state.flow.penalties_state = penalties_state;
        state.ball.last_team_played_before_break = last_team.map_or(Pointer::Null, Pointer::To);
        for team in [TeamSide::Top, TeamSide::Bottom] {
            info(&mut state, team).controlled_player = controlled.map_or(Pointer::Null, Pointer::To);
        }
        if let Some(controlled) = controlled {
            state.sprites[controlled].direction = direction;
        }
        state.camera.camera_direction = camera_direction.cast_unsigned();
        state.camera.camera_x = camera.0;
        state.camera.camera_y = bench_y.map_or(camera.1, |y| camera.1.with_whole(y));
        state.camera.camera_xvelocity = speeds.0.cast_unsigned();
        state.camera.camera_yvelocity = speeds.1.cast_unsigned();
        state.animation.show_fans_counter = fans;
        let ball_sprite = &mut state.sprites[SpriteId::Ball];
        ball_sprite.x = ball.0;
        ball_sprite.y = ball.1;
        ball_sprite.delta_x = Fixed::from_raw(ball_course.0);
        ball_sprite.delta_y = Fixed::from_raw(ball_course.1);
        let ((image1, shown1), (image2, shown2)) = goals;
        state.sprites[SpriteId::Goal1Top].image_index = image1;
        state.sprites[SpriteId::Goal1Top].on_screen = i16::from(shown1);
        state.sprites[SpriteId::Goal2Bottom].image_index = image2;
        state.sprites[SpriteId::Goal2Bottom].on_screen = i16::from(shown2);
        let rules = MatchRules { view, training, ..MatchRules::default() };
        let setting = Setting { style, rules, ..Setting::default() };
        alike_answer(&mut oracle, (&state, &setting), MatchFn::MoveCamera, |state| {
            move_camera(state, &rules, style).expect("pointers and directions");
            0
        })?;
    }
}
