//! `openswos_core::match_engine::game_timers::check_if_ball_out_of_play` against upstream's
//! src/game_timers.c `CheckIfBallOutOfPlay`, run on a random match state on both sides: the
//! ball at the goal mouth's, the lines', the touchlines' thirds' and a near miss's edges, in
//! play or stopped; goals into both goals by either game team (the scorer the last player or
//! the goalkeeper who last had it, scores at each celebration's edges, a shoot-out's), corners
//! off either defender, goal kicks (a computer's keeper or a human's), throw-ins by either team;
//! fixed draws. Cases ours refuses (upstream reads through a pointer that is no team, or past a
//! record) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_common::FixedName;
use openswos_core::match_engine::game_timers::check_if_ball_out_of_play;
use openswos_core::match_engine::game_types::PlayState;
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The players of both teams.
const PLAYERS: u16 = 2 * TEAM_PLAYERS;

/// A short name's bytes (a game record's player's).
const SHORT_NAME_LEN: usize = 15;

/// The ball's x at the near miss's, the goal mouth's and the middle's edges.
const X_EDGES: [i16; 14] = [
    289, 290, 291, 302, 303, 304, 335, 336, 337, 366, 367, 368, 381, 382,
];

/// The ball's y at the lines', the thirds' and the middle's edges.
const Y_EDGES: [i16; 15] = [
    128, 129, 130, 341, 342, 343, 448, 449, 450, 555, 556, 557, 768, 769, 770,
];

/// The ball's height at the goal's and the near miss's edges.
const Z_EDGES: [i16; 6] = [14, 15, 16, 22, 23, 24];

/// The ball's speed at the near miss's edge.
const SPEED_EDGES: [i16; 3] = [767, 768, 769];

/// The draws at the celebration's edges.
const DRAWS: [u8; 5] = [0, 1, 2, 254, 255];

fn team_pointer() -> impl Strategy<Value = Pointer<TeamSide>> {
    prop_oneof![
        10 => Just(Pointer::To(TeamSide::Top)),
        10 => Just(Pointer::To(TeamSide::Bottom)),
        1 => Just(Pointer::Null),
        1 => Just(Pointer::Sentinel),
    ]
}

fn player() -> impl Strategy<Value = Pointer<SpriteId>> {
    prop_oneof![
        20 => (0..PLAYERS).prop_map(|slot| Pointer::To(SpriteId::at_slot(slot).expect("a player"))),
        1 => Just(Pointer::Null),
        1 => Just(Pointer::Sentinel),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_ball_out_of_play_is_upstream_s(
        seed in 1..u64::MAX,
        (dos, in_play, fixed) in (
            any::<bool>(),
            prop::bool::weighted(0.9),
            prop_oneof![3 => prop::sample::select(DRAWS.to_vec()).prop_map(Some), 1 => any::<u8>().prop_map(Some), 1 => Just(None)],
        ),
        (x, y, z, speed) in (
            prop_oneof![prop::sample::select(X_EDGES.to_vec()), 0i16..=672, any::<i16>()],
            prop_oneof![prop::sample::select(Y_EDGES.to_vec()), 0i16..=900, any::<i16>()],
            prop_oneof![prop::sample::select(Z_EDGES.to_vec()), 0i16..=30, any::<i16>()],
            prop_oneof![prop::sample::select(SPEED_EDGES.to_vec()), any::<i16>()],
        ),
        (numbers, humans, kept, opponents) in (
            prop_oneof![
                4 => any::<bool>().prop_map(|swapped| if swapped { (2i16, 1i16) } else { (1, 2) }),
                1 => (any::<i16>(), any::<i16>()),
            ],
            (any::<bool>(), any::<bool>()),
            prop::bool::weighted(0.95),
            (team_pointer(), team_pointer(), prop::bool::weighted(0.9)),
        ),
        (last_team, last_player, last_keeper, scorer_number, ordinal) in (
            team_pointer(),
            player(),
            prop_oneof![Just(Pointer::Null), player()],
            prop_oneof![8 => 1i16..=2, 1 => any::<i16>()],
            prop_oneof![9 => 1i16..=16, 1 => any::<i16>()],
        ),
        (goals, shoot_out, shoot_out_state, scorers_cleared) in (
            (0u16..=3, 0u16..=3),
            prop_oneof![9 => Just(0u16), 1 => Just(1u16), 1 => any::<u16>()],
            prop_oneof![Just(0xFFFFu16), any::<u16>()],
            any::<bool>(),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        state.flow.game_state_pl = if in_play { PlayState::InProgress.word() } else { PlayState::Stopped.word() };
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.x = Fixed::from_parts(x, 0);
        ball.y = Fixed::from_parts(y, 0);
        ball.z = Fixed::from_parts(z, 0);
        ball.speed = speed;
        if kept {
            for (info, (slot, side, other)) in [&mut state.teams.top_team_data, &mut state.teams.bottom_team_data].into_iter().zip([
                (0, TeamSide::Top, TeamSide::Bottom),
                (TEAM_PLAYERS, TeamSide::Bottom, TeamSide::Top),
            ]) {
                info.sprites_table = Pointer::To(SpritesTableSlot(slot));
                info.opponents_team = Pointer::To(other);
                info.team_stats = Pointer::To(side);
                info.in_game_team = Pointer::To(side);
            }
        }
        (state.teams.top_team_data.team_number, state.teams.bottom_team_data.team_number) = numbers;
        if !opponents.2 {
            state.teams.top_team_data.opponents_team = opponents.0;
            state.teams.bottom_team_data.opponents_team = opponents.1;
        }
        state.teams.top_team_data.player_number = i16::from(humans.0);
        state.teams.bottom_team_data.player_number = i16::from(humans.1);
        state.ball.last_team_played = last_team;
        state.ball.last_player_played = last_player;
        state.ball.last_keeper_played = last_keeper;
        for scorer in [last_player, last_keeper] {
            if let Pointer::To(scorer) = scorer {
                state.sprites[scorer].team_number = scorer_number;
                state.sprites[scorer].player_ordinal = ordinal;
            }
        }
        // Every record's names terminated: the goals' scorers' rows measured.
        let mut name = [0; SHORT_NAME_LEN];
        name[..5].copy_from_slice(b"SMITH");
        for record in [&mut state.teams.top_team_in_game, &mut state.teams.bottom_team_in_game] {
            for player in &mut record.players {
                player.short_name = FixedName::from_bytes(name);
            }
        }
        if scorers_cleared {
            for scorer in state.result.team1_scorers.iter_mut().chain(&mut state.result.team2_scorers) {
                scorer.shirt_num = 0;
            }
        }
        (state.flow.stats_team1_goals, state.flow.stats_team2_goals) = goals;
        state.result.team1_total_goals = goals.0;
        state.result.team2_total_goals = goals.1;
        state.penalties.playing_penalties = shoot_out;
        state.flow.penalties_state = shoot_out_state;
        let rules = MatchRules { fixed_random: fixed, ..upstream_rules() };
        let setting = Setting { style, rules: rules.clone(), ..Setting::default() };
        let ours = |state: &mut MatchState| check_if_ball_out_of_play(state, style, &rules);
        if ours(&mut state.clone()).is_err() {
            return Ok(());
        }
        alike_answer(&mut oracle, (&state, &setting), MatchFn::CheckIfBallOutOfPlay, |state| {
            ours(state).expect("accepted");
            0
        })?;
    }
}
