//! `openswos_core::match_engine::form` against upstream's src/match_sim.c `ApplyTeamTactics`, run
//! on a random match state on both sides: either side's eleven, two random team records (each
//! team's controls the computer's, a player's, a player and his coach's, any), their players'
//! record indices (past the records now and then), any tactics of the session's, any
//! appearance, game's draw, day and session's seed, a friendly or not, the pitch drawn at random
//! or not, a recording's fixed draw. No standing counts (the competition is cleared). Cases ours
//! refuses (upstream reads past the records or the tactics) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, tactics};
use openswos_core::match_engine::form::{FormRoll, GameTeam, apply_team_tactics};
use openswos_core::match_engine::portable::TeamSide;
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::state::Shape;
use openswos_core::sim::{Day, MatchTeam};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{FormSetup, MatchFn, TEAM_RECORD};
use proptest::prelude::*;

/// A team record's byte of its country, of its place in the file, of its controls.
const COUNTRY: usize = 0;

/// See [`COUNTRY`].
const ORDINAL: usize = 1;

/// See [`COUNTRY`].
const CONTROLS: usize = 4;

/// The tactics the session's table holds.
const TACTICS: u16 = 18;

/// A team's record's players: their records' first byte, its bytes, a player's price's byte.
const PLAYERS: std::ops::Range<usize> = 76..TEAM_RECORD;

/// See [`PLAYERS`].
const PLAYER_BYTES: usize = 38;

/// See [`PLAYERS`].
const PRICE: usize = 32;

/// The price steps a player's file price is within (`0` to `49`).
const PRICE_STEPS: u8 = 50;

/// A team's record: random bytes, its controls drawn, its players' prices within the steps but
/// now and then.
fn record() -> impl Strategy<Value = [u8; TEAM_RECORD]> {
    (
        prop::collection::vec(any::<u8>(), TEAM_RECORD),
        prop_oneof![3 => 0u8..=2, 1 => any::<u8>()],
        prop::bool::weighted(0.05),
    )
        .prop_map(|(bytes, controls, wild)| {
            let mut record = [0; TEAM_RECORD];
            record.copy_from_slice(&bytes);
            record[CONTROLS] = controls;
            if !wild {
                for at in PLAYERS.step_by(PLAYER_BYTES) {
                    record[at + PRICE] %= PRICE_STEPS;
                }
            }
            record
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_form_is_upstream_s(
        seed in 1..u64::MAX,
        (bottom, records, indices) in (
            any::<bool>(),
            (record(), record()),
            (prop::collection::vec(0i8..16, 11), prop_oneof![9 => Just(None), 1 => (0..11usize, any::<i8>()).prop_map(Some)]),
        ),
        (chosen, appearances, game_draw, friendly, random_pitch) in (
            prop_oneof![19 => 0..TACTICS, 1 => any::<u16>()],
            (prop_oneof![3 => 50u16..150, 1 => any::<u16>()], prop_oneof![3 => 50u16..150, 1 => any::<u16>()]),
            any::<u16>(),
            any::<bool>(),
            any::<bool>(),
        ),
        (day, random_seed, fixed) in (
            (any::<u16>(), any::<u8>()),
            any::<u16>(),
            prop_oneof![4 => Just(None), 1 => any::<u8>().prop_map(Some)],
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let mut records = [records.0, records.1];
        // Distinct teams: `GetPlayer` finds each by its number.
        records[1][COUNTRY] = records[0][COUNTRY];
        records[1][ORDINAL] = records[0][ORDINAL] ^ 1;
        let team = if bottom { TeamSide::Bottom } else { TeamSide::Top };
        let game = match team {
            TeamSide::Top => &mut state.teams.top_team_in_game,
            TeamSide::Bottom => &mut state.teams.bottom_team_in_game,
        };
        for (player, &index) in game.players.iter_mut().zip(&indices.0) {
            player.player_index = index;
        }
        if let Some((at, index)) = indices.1 {
            game.players[at].player_index = index;
        }
        match team {
            TeamSide::Top => state.teams.pl1_tactics = chosen,
            TeamSide::Bottom => state.teams.pl2_tactics = chosen,
        }
        let (table, tactics_records) = tactics(seed);
        let form = FormRoll {
            teams: [0, 1].map(|at| GameTeam {
                record: MatchTeam::selected(&records[at]),
                price_rank: 0,
                appearance: [appearances.0, appearances.1][at],
            }),
            game_draw,
            friendly,
            random_pitch,
            day: Day { season: day.0, seed: day.1, phase: 0 },
            random_seed,
        };
        let rules = MatchRules { fixed_random: fixed, ..MatchRules::default() };
        if apply_team_tactics(&mut state.clone(), (&rules, &table), &form, team).is_err() {
            return Ok(());
        }
        let setting = Setting {
            rules,
            tactics: Some(tactics_records),
            form: Some(FormSetup {
                teams: records,
                appearances: [appearances.0, appearances.1],
                game_draw,
                friendly,
                random_pitch,
                day,
                random_seed,
            }),
            ..Setting::default()
        };
        alike_answer(&mut oracle, (&state, &setting), MatchFn::ApplyTeamTactics(u8::from(bottom)), |state| {
            apply_team_tactics(state, (&rules, &table), &form, team).expect("accepted");
            0
        })?;
    }
}
