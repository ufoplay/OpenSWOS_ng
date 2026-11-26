//! `openswos_core::match_engine::statistics` against upstream's src/statistics.c
//! `UpdateAndDrawStatistics`, run on a random match state on both sides: a user's overlay asked
//! for or up, closed by either player's fire or held; outside a shoot-out or in it, in play or
//! out of it, the last team to play's possession (either team's, none), a goal attempt under
//! way ended or kept by the ball's way and the line, a shot from the goalkeeper's area at the
//! attempt's and the posts' edges (the ball by the middle line, its way, the team with the
//! ball); the overlay's timer at its start, its end and past it. Drawing the statistics is the
//! view's; cases ours refuses (upstream writes through no team's statistics) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state};
use openswos_core::match_engine::game_types::PlayState;
use openswos_core::match_engine::input::Controls;
use openswos_core::match_engine::portable::{Pointer, TeamSide};
use openswos_core::match_engine::sprites::SpriteId;
use openswos_core::match_engine::state::Shape;
use openswos_core::match_engine::statistics::update_statistics;
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The strikes about the attempt's and the posts' edges (x).
const STRIKES: [u16; 8] = [239, 240, 302, 303, 367, 368, 431, 432];

/// The ball about the middle line (y).
const MIDDLE_YS: [i16; 3] = [448, 449, 450];

/// The overlay's timer at its start, up, its last frames, run out and past it.
const TIMERS: [u16; 8] = [0, 1, 2, 3, 30_000, 32_000, 0x8000, 0xFFFF];

/// A team pointer: mostly a team, now and then none.
fn team(none: u32) -> impl Strategy<Value = Pointer<TeamSide>> {
    prop_oneof![
        4 => Just(Pointer::To(TeamSide::Top)),
        4 => Just(Pointer::To(TeamSide::Bottom)),
        none => Just(Pointer::Null),
    ]
}

/// A player's controls: mostly none, a fire, any.
fn controls() -> impl Strategy<Value = u8> {
    prop_oneof![3 => Just(0u8), 1 => Just(Controls::FIRE), 1 => any::<u8>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_statistics_are_upstream_s(
        seed in 1..u64::MAX,
        (show, showing, inputs, penalties, in_play) in (
            prop::bool::weighted(0.15),
            prop::bool::weighted(0.25),
            (controls(), controls()),
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.8),
        ),
        (last, stats, attempt, area, has_ball) in (
            team(1),
            (team(0), team(0)),
            prop::bool::weighted(0.3),
            prop::bool::weighted(0.6),
            (prop::bool::weighted(0.3), prop::bool::weighted(0.3)),
        ),
        (y, delta_y, strike, timer, ticks) in (
            prop_oneof![2 => prop::sample::select(MIDDLE_YS.to_vec()), 1 => 0i16..900],
            prop_oneof![1 => -1i32..=1, 2 => -0x4_0000i32..0x4_0000, 1 => any::<i32>()],
            prop_oneof![2 => prop::sample::select(STRIKES.to_vec()), 1 => 200u16..480, 1 => any::<u16>()],
            prop_oneof![2 => prop::sample::select(TIMERS.to_vec()), 1 => any::<u16>()],
            prop_oneof![3 => 0u16..=4, 1 => any::<u16>()],
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.flow.show_stats = u16::from(show);
        state.bench.showing_user_stats = u16::from(showing);
        state.penalties.playing_penalties = u16::from(penalties);
        state.flow.game_state_pl = if in_play {
            PlayState::InProgress.word()
        } else {
            PlayState::Stopped.word()
        };
        state.ball.last_team_played = last;
        state.teams.top_team_data.team_stats = stats.0;
        state.teams.bottom_team_data.team_stats = stats.1;
        state.flow.is_goal_attempt = u16::from(attempt);
        state.ball.ball_in_goalkeeper_area = u16::from(area);
        state.teams.top_team_data.player_has_ball = i16::from(has_ball.0);
        state.teams.bottom_team_data.player_has_ball = i16::from(has_ball.1);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.y = Fixed::from_parts(y, ball.y.fraction());
        ball.delta_y = Fixed::from_raw(delta_y);
        state.flow.strike_dest_x = strike;
        state.flow.stats_timer = timer;
        state.clock.last_frame_ticks = ticks;
        let inputs = [inputs.0, inputs.1];
        let controls = inputs.map(Controls);
        if update_statistics(&mut state.clone(), controls).is_err() {
            return Ok(());
        }
        alike_answer(&mut oracle, (&state, &Setting::default()), MatchFn::Statistics(inputs), |state| {
            update_statistics(state, controls).expect("accepted");
            0
        })?;
    }
}
