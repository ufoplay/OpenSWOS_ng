//! `openswos_core::match_engine::game_init` and `match_setup`'s transitions against upstream's
//! src/game_init.c and src/match_setup.c (and src/goalkeeper.c's `NextPenalty`), each run on a
//! random match state on both sides: the teams' data (both ends played up, neither, every
//! team's controls), the players brought beside the pitch (at the match's start or not, fixed
//! draws), every break begun, half time, extra time's start and end (drawn ends), the kick-off,
//! a shoot-out's start and next kick (its ends at their edges, both releases, the takers'
//! indices at their wrap). Cases ours refuses (upstream reads through a pointer that is no
//! table) are left out; the last goalkeeper who played is none (see `init_teams_data`).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::game_init::init_teams_data;
use openswos_core::match_engine::match_setup::{
    end_first_extra_time, end_first_half, end_of_game, first_half_just_ended, go_to_halftime,
    init_players_before_entering_pitch, next_penalty, players_leaving_pitch,
    prepare_for_initial_kick, set_camera_moving_to_shower_state, start_first_extra_time,
    start_penalties, starting_match,
};
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot};
use openswos_core::match_engine::rules::{MatchRules, TeamPlayers};
use openswos_core::match_engine::sprites::TEAM_PLAYERS;
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// One of ours, run in a style by rules: whether it accepted the state.
type Ours = fn(&mut MatchState, &dyn GameStyle, &MatchRules) -> bool;

/// Ours, in the order of the oracle's `TRANSITION_FUNCTIONS`.
const OURS: [Ours; 14] = [
    |state, _, rules| {
        init_teams_data(state, rules);
        true
    },
    |state, _, rules| init_players_before_entering_pitch(state, rules).is_ok(),
    |state, style, rules| starting_match(state, style, rules).is_ok(),
    |state, style, rules| set_camera_moving_to_shower_state(state, style, rules).is_ok(),
    |state, _, _| {
        end_first_half(state);
        true
    },
    |state, style, _| first_half_just_ended(state, style).is_ok(),
    |state, _, _| {
        end_of_game(state);
        true
    },
    |state, style, _| players_leaving_pitch(state, style).is_ok(),
    |state, style, _| go_to_halftime(state, style).is_ok(),
    |state, style, rules| start_first_extra_time(state, style, rules).is_ok(),
    |state, style, rules| end_first_extra_time(state, style, rules).is_ok(),
    |state, style, _| prepare_for_initial_kick(state, style).is_ok(),
    |state, style, rules| next_penalty(state, style, rules).is_ok(),
    |state, style, rules| start_penalties(state, style, rules).is_ok(),
];

/// The draws at the masks' edges (a step's bits, a team's bit).
const DRAWS: [u8; 6] = [0, 1, 6, 7, 8, 255];

/// A shoot-out's kicks and goals at its ends' edges: the kicks of each team, the goals.
type ShootOut = ((u16, u16), (u16, u16), (u16, u16));

fn shoot_out() -> impl Strategy<Value = ShootOut> {
    (
        (
            prop_oneof![0u16..=7, any::<u16>()],
            prop_oneof![0u16..=7, any::<u16>()],
        ),
        (
            prop_oneof![0u16..=6, any::<u16>()],
            prop_oneof![0u16..=6, any::<u16>()],
        ),
        (
            prop_oneof![0u16..=12, any::<u16>()],
            prop_oneof![0u16..=12, any::<u16>()],
        ),
    )
}

fn controls() -> impl Strategy<Value = TeamPlayers> {
    (
        prop_oneof![0u16..=2, any::<u16>()],
        prop_oneof![0u16..=2, any::<u16>()],
        prop_oneof![Just(0u16), Just(0x00FFu16), any::<u16>()],
    )
        .prop_map(|(player, coach, player_coaches)| TeamPlayers {
            player,
            coach,
            player_coaches,
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_transitions_are_upstream_s(
        seed in 1..u64::MAX,
        (dos, function) in (any::<bool>(), 0..OURS.len()),
        (up, starting, game_state) in (
            prop_oneof![4 => 1u16..=2, 1 => any::<u16>()],
            prop_oneof![4 => 1u16..=2, 1 => any::<u16>()],
            prop_oneof![Just(21u16), 0u16..=31, any::<u16>()],
        ),
        (played, goal_counter, tables) in (
            any::<bool>(),
            prop_oneof![Just(0u16), any::<u16>()],
            prop::bool::weighted(0.95),
        ),
        ((kicks, goals, takers), number) in (shoot_out(), prop_oneof![1i16..=2, any::<i16>()]),
        (team1, team2, fixed) in (
            controls(),
            controls(),
            prop_oneof![3 => prop::sample::select(DRAWS.to_vec()).prop_map(Some), 1 => any::<u8>().prop_map(Some), 1 => Just(None)],
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        state.flow.team_playing_up = up;
        state.flow.team_starting = starting;
        state.flow.game_state = game_state;
        state.clock.play_game = u16::from(played);
        state.crowd.goal_counter = goal_counter;
        if tables {
            state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
            state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
            // The players' teams, as the match's set-up numbers them: their animations' slots.
            for (first, number) in [(0, 1), (TEAM_PLAYERS, 2)] {
                for player in SpritesTableSlot(first).players().expect("11 sprites") {
                    state.sprites[player].team_number = number;
                }
            }
        }
        state.teams.bottom_team_data.team_number = number;
        // Upstream's 64-bit build clears only this pointer's low half (a 32-bit declaration in
        // src/game_init.c); none, it is cleared whole on both sides.
        state.ball.last_keeper_played = Pointer::Null;
        let p = &mut state.penalties;
        (p.team1_penalty_attempts, p.team2_penalty_attempts) = kicks;
        (p.team1_penalty_goals, p.team2_penalty_goals) = goals;
        (p.team1_penalty_shooter_index, p.team2_penalty_shooter_index) = takers;
        let rules = MatchRules {
            fixed_random: fixed,
            team1_controls: team1,
            team2_controls: team2,
            ..upstream_rules()
        };
        let setting = Setting { style, rules: rules.clone(), ..Setting::default() };
        let ours = OURS[function];
        if !ours(&mut state.clone(), style, &rules) {
            return Ok(());
        }
        let index = u8::try_from(function).expect("14");
        alike_answer(&mut oracle, (&state, &setting), MatchFn::Transition(index), |state| {
            assert!(ours(state, style, &rules));
            0
        })?;
    }
}
