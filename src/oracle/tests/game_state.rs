//! `openswos_core::match_engine::game_state` against upstream's src/game_state.c, each function
//! run on a random match state on both sides, the states after it alike: the goal attempt, the
//! statistics' overlay, the goals' save flags, the players' halves played (random cards and
//! halves), the highlight ring's start (its base the ring's start or a scene's within it).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{alike, random_state};
use openswos_core::match_engine::game_state::{
    allow_statistics, bump_players_at_half_end, bump_players_at_half_start,
    clear_save_flag_for_goal_sprites, init_current_goal_highlight, reset_goal_attempt,
    statistics_off,
};
use openswos_core::match_engine::portable::{GOAL_SCENE_BYTES, Pointer, RingByte};
use openswos_core::match_engine::state::Shape;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// A team's players.
const PLAYERS: usize = 16;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_small_steps_are_upstream_s(seed in 1..u64::MAX, long_bench in any::<bool>()) {
        let shape = Shape { long_bench, mod_words: false };
        let mut oracle = Oracle::lock();
        let state = random_state(&mut oracle, seed, shape);
        alike(&mut oracle, &state, MatchFn::ResetGoalAttempt, reset_goal_attempt)?;
        alike(&mut oracle, &state, MatchFn::AllowStatistics, allow_statistics)?;
        alike(&mut oracle, &state, MatchFn::StatisticsOff, statistics_off)?;
        alike(
            &mut oracle,
            &state,
            MatchFn::ClearSaveFlagForGoalSprites,
            clear_save_flag_for_goal_sprites,
        )?;
    }

    #[test]
    fn the_halves_played_are_upstream_s(
        seed in 1..u64::MAX,
        cards in prop::collection::vec(0i8..4, 2 * PLAYERS),
        halves in prop::collection::vec(-1i8..4, 2 * PLAYERS),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let teams = &mut state.teams;
        for (team, offset) in [(&mut teams.top_team_in_game, 0), (&mut teams.bottom_team_in_game, PLAYERS)] {
            for (index, player) in team.players.iter_mut().enumerate() {
                player.num_yellow_cards = cards[offset + index];
                player.half_played = halves[offset + index];
            }
        }
        alike(&mut oracle, &state, MatchFn::BumpPlayersAtHalfStart, bump_players_at_half_start)?;
        alike(&mut oracle, &state, MatchFn::BumpPlayersAtHalfEnd, bump_players_at_half_end)?;
    }

    #[test]
    fn the_highlight_ring_starts_as_upstream_s(
        seed in 1..u64::MAX,
        base in prop_oneof![Just(0u16), 1..=u16::try_from(GOAL_SCENE_BYTES).expect("19000")],
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.highlights.goal_base_ptr = Pointer::To(RingByte(base));
        alike(&mut oracle, &state, MatchFn::InitCurrentGoalHighlight, |state| {
            init_current_goal_highlight(state).expect("a scene within the ring");
        })?;
    }
}
