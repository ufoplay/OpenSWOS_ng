//! `openswos_core::match_engine::ball_physics` against upstream's src/ball_physics.c, each
//! function run on a random match state on both sides: the ball and a player placed by his
//! direction, a player's game record, where the ball lands and crosses a goalkeeper's lines
//! (random flights over the pitch, every game style's gravity), a kick's and a pass's
//! aftertouch (random spin timers, spins, turns, passes, saves and breaks).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike, alike_answer, random_state};
use openswos_core::match_engine::ball_physics::{
    apply_ball_after_touch, calculate_ball_next_ground, calculate_next_ball_position,
    player_record, reset_both_team_spin_timers, set_throw_in_player_destination,
    update_ball_variables, update_ball_with_controlling_goalkeeper, update_controlling_player,
    update_player_with_ball,
};
use openswos_core::match_engine::game_types::{GameState, PlayState};
use openswos_core::match_engine::portable::{Pointer, TeamSide};
use openswos_core::match_engine::sprites::SpriteId;
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_game_style::{GameStyle, STYLES};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The directions a sprite faces.
const DIRECTIONS: i16 = 8;

/// A coordinate's whole part on the pitch: the integrations over it stay short of wrapping.
const PITCH: i16 = 900;

/// The ball's height's whole part, at most.
const HEIGHT: i16 = 60;

/// A step of a pixel a frame, 16.16.
const ONE_PIXEL: i32 = 1 << 16;

/// A step, 16.16, at most: 8 pixels a frame.
const STEP: i32 = 8 * ONE_PIXEL;

/// A vertical speed, at most: 4 pixels a frame.
const LIFT: i32 = 4 * ONE_PIXEL;

/// A team's game record's players.
const RECORD_PLAYERS: i16 = 16;

/// The places of a team's code in the record's answer.
const TEAM_CODE_PLACES: i64 = 256;

/// The spin timer's frames.
const SPIN_FRAMES: i16 = 10;

/// The ball's random flight: x, y, height, their steps.
type Flight = ((i16, u16), (i16, u16), (i16, u16), (i32, i32, i32));

fn style() -> impl Strategy<Value = &'static dyn GameStyle> {
    prop::sample::select(STYLES.to_vec())
}

fn sprite() -> impl Strategy<Value = SpriteId> {
    prop::sample::select(SpriteId::ALL.to_vec())
}

fn team() -> impl Strategy<Value = TeamSide> {
    prop_oneof![Just(TeamSide::Top), Just(TeamSide::Bottom)]
}

/// A team's code in the oracle's calls.
fn code(team: TeamSide) -> u8 {
    match team {
        TeamSide::Top => 0,
        TeamSide::Bottom => 1,
    }
}

/// The heights (whole) where the landing's integration changes its step: 20, 30, 35 and above.
const HEIGHT_EDGES: [i16; 6] = [20, 21, 30, 31, 35, 36];

/// A step: often under a pixel a frame (too slow to predict), at a pixel's edges, else up to
/// [`STEP`].
fn step() -> impl Strategy<Value = i32> {
    prop_oneof![
        -ONE_PIXEL..=ONE_PIXEL,
        prop::sample::select(vec![-ONE_PIXEL - 1, -ONE_PIXEL, ONE_PIXEL, ONE_PIXEL + 1]),
        -STEP..=STEP,
    ]
}

fn flight() -> impl Strategy<Value = Flight> {
    (
        (0..PITCH, any::<u16>()),
        (0..PITCH, any::<u16>()),
        (
            prop_oneof![-2..HEIGHT, prop::sample::select(HEIGHT_EDGES.to_vec())],
            any::<u16>(),
        ),
        (step(), step(), prop_oneof![Just(0), -LIFT..=LIFT]),
    )
}

/// `state` with the ball flying by `flight` at speed `speed`.
fn flying(mut state: MatchState, flight: Flight, speed: i16) -> MatchState {
    let ((x, x_fraction), (y, y_fraction), (z, z_fraction), (dx, dy, dz)) = flight;
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.x = Fixed::from_parts(x, x_fraction);
    ball.y = Fixed::from_parts(y, y_fraction);
    ball.z = Fixed::from_parts(z, z_fraction);
    ball.delta_x = Fixed::from_raw(dx);
    ball.delta_y = Fixed::from_raw(dy);
    ball.delta_z = Fixed::from_raw(dz);
    ball.speed = speed;
    state
}

/// A team's spin and controls: its timer, spins, long passes, directions, a pass under way.
type Controls = (i16, (bool, bool, bool, bool), (i16, i16), bool);

fn controls() -> impl Strategy<Value = Controls> {
    (
        prop_oneof![Just(0i16), Just(4i16), -1..SPIN_FRAMES],
        (
            prop::bool::weighted(0.25),
            prop::bool::weighted(0.25),
            prop::bool::weighted(0.25),
            prop::bool::weighted(0.25),
        ),
        (
            -1..DIRECTIONS,
            prop_oneof![Just(0i16), Just(4i16), 0..DIRECTIONS],
        ),
        any::<bool>(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_ball_and_its_players_are_placed_as_upstream_s(
        seed in 1..u64::MAX,
        player in sprite(),
        direction in 0..DIRECTIONS,
        ball_x in prop_oneof![Just(335i16), Just(336i16), any::<i16>()],
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.sprites[player].direction = direction;
        state.sprites[SpriteId::Ball].x = state.sprites[SpriteId::Ball].x.with_whole(ball_x);
        let slot = player.slot();
        alike(&mut oracle, &state, MatchFn::UpdateControllingPlayer(slot), |state| {
            update_controlling_player(state, player).expect("a direction");
        })?;
        alike(&mut oracle, &state, MatchFn::UpdateBallWithControllingGoalkeeper(slot), |state| {
            update_ball_with_controlling_goalkeeper(state, player).expect("a direction");
        })?;
        alike(&mut oracle, &state, MatchFn::UpdatePlayerWithBall(slot), |state| {
            update_player_with_ball(state, player).expect("a direction");
        })?;
        alike(&mut oracle, &state, MatchFn::SetThrowInPlayerDestination(slot), |state| {
            set_throw_in_player_destination(state, player);
        })?;
        alike(&mut oracle, &state, MatchFn::ResetBothTeamSpinTimers, reset_both_team_spin_timers)?;
    }

    #[test]
    fn a_player_s_record_is_upstream_s(
        seed in 1..u64::MAX,
        player in sprite(),
        ordinal in 1..=RECORD_PLAYERS,
        (team, record) in (team(), team()),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.sprites[player].player_ordinal = ordinal;
        let info = match team {
            TeamSide::Top => &mut state.teams.top_team_data,
            TeamSide::Bottom => &mut state.teams.bottom_team_data,
        };
        info.in_game_team = Pointer::To(record);
        let call = MatchFn::PlayerRecord(player.slot(), code(team));
        alike_answer(&mut oracle, (&state, &Setting::default()), call, |state| {
            let (side, place) = player_record(state, player, team).expect("a place");
            (i64::from(code(side)) + 1) * TEAM_CODE_PLACES + i64::try_from(place).expect("16")
        })?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_ball_s_flight_is_predicted_as_upstream_s(
        seed in 1..u64::MAX,
        flight in flight(),
        speed in prop_oneof![Just(0i16), any::<i16>()],
        (keeper, keeper_place) in (sprite(), ((0..PITCH, any::<u16>()), (0..PITCH, any::<u16>()))),
        team in team(),
        style in style(),
    ) {
        let mut oracle = Oracle::lock();
        let state = random_state(&mut oracle, seed, Shape::default());
        let mut state = flying(state, flight, speed);
        let ((x, x_fraction), (y, y_fraction)) = keeper_place;
        if keeper != SpriteId::Ball {
            state.sprites[keeper].x = Fixed::from_parts(x, x_fraction);
            state.sprites[keeper].y = Fixed::from_parts(y, y_fraction);
        }
        let setting = Setting { style, ..Setting::default() };
        let ball = SpriteId::Ball.slot();
        alike_answer(&mut oracle, (&state, &setting), MatchFn::CalculateNextBallPosition, |state| {
            calculate_next_ball_position(state, style);
            0
        })?;
        let call = MatchFn::UpdateBallVariables(keeper.slot(), ball, code(team));
        alike_answer(&mut oracle, (&state, &setting), call, |state| {
            update_ball_variables(state, style, keeper, team);
            0
        })?;
        alike_answer(&mut oracle, (&state, &setting), MatchFn::CalculateBallNextGround(ball), |state| {
            calculate_ball_next_ground(state, style);
            0
        })?;
    }

    #[test]
    fn the_aftertouch_is_upstream_s(
        seed in 1..u64::MAX,
        (team, opponents) in (team(), team()),
        controls in controls(),
        saved in (
            prop_oneof![3 => Just(0i16), 1 => any::<i16>()],
            prop_oneof![3 => Just(0i16), 1 => any::<i16>()],
        ),
        (game_state_pl, game_state) in (
            prop_oneof![
                Just(PlayState::InProgress.word()),
                Just(PlayState::Stopped.word()),
                any::<u16>(),
            ],
            prop_oneof![
                1 => Just(u16::from(u8::from(GameState::KeeperHoldsBall))),
                3 => any::<u16>(),
            ],
        ),
        (ball_direction, ball_speed) in (0..DIRECTIONS, prop_oneof![Just(0x0A00i16), any::<i16>()]),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let (timer, (left, right, long, long_spin), (allowed, controlled), passing) = controls;
        let (theirs, ours) = saved;
        let teams = &mut state.teams;
        let (info, other) = match team {
            TeamSide::Top => (&mut teams.top_team_data, &mut teams.bottom_team_data),
            TeamSide::Bottom => (&mut teams.bottom_team_data, &mut teams.top_team_data),
        };
        info.opponents_team = Pointer::To(opponents);
        info.spin_timer = timer;
        info.left_spin = i16::from(left);
        info.right_spin = i16::from(right);
        info.long_pass = i16::from(long);
        info.long_spin_pass = i16::from(long_spin);
        info.current_allowed_direction = allowed;
        info.controlled_pl_direction = controlled;
        info.pass_in_progress = i16::from(passing);
        info.goalkeeper_saved_comment_timer = ours;
        other.goalkeeper_saved_comment_timer = theirs;
        state.flow.game_state_pl = game_state_pl;
        state.flow.game_state = game_state;
        state.sprites[SpriteId::Ball].direction = ball_direction;
        state.sprites[SpriteId::Ball].speed = ball_speed;
        alike(&mut oracle, &state, MatchFn::ApplyBallAfterTouch(code(team)), |state| {
            apply_ball_after_touch(state, team).expect("the tables");
        })?;
    }
}
