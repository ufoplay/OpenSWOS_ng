//! `openswos_core::competition::european_knockouts` against upstream's src/world_europe.c
//! `WorldEurope_DrawMade` and `WorldEurope_RoundPlayed` in Europe 1984-85's knockouts: a random
//! cup under way (its id one of the knockouts' mostly, the game a career's mostly, its round
//! the first mostly, its ties a round, its teams of few countries, one to six, so that ties of
//! one country are many and a pass leaves some to the next, its grid a shuffle of its places
//! mostly), its countries' second files now and then: the grid after alike.
#![cfg(not(oracle_unavailable))]

use openswos_core::competition::european_knockouts::KnockoutCups;
use openswos_core::competition::running::RunningCompetition;
use openswos_oracle::Oracle;
use openswos_oracle::european_knockouts::{KnockoutCup, KnockoutHook, PLACES};
use proptest::prelude::*;

/// Europe 1984-85's knockouts' competition ids (`kWorld8485EuropeKO`'s records': upstream takes
/// those of 2 and under).
const KNOCKOUT_IDS: [u8; 3] = [0, 1, 2];

/// A club's career (`GAME_TYPE_CAREER`).
const CAREER: u16 = 4;

/// The cup's places, a byte.
const PLACE_BYTES: u8 = 64;

/// The cup's teams' files: four countries' and two second files'.
const FILES: [u8; 6] = [8, 14, 20, 21, 108, 114];

/// The second files: England's and Germany's.
const SECOND_FILES: [(u8, u8); 2] = [(8, 108), (14, 114)];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_knockouts_draws_are_upstream_s(
        (comp_id, game_type, current_round, pairs) in (
            prop_oneof![4 => 0_u8..3, 1 => 3_u8..8],
            prop_oneof![6 => Just(CAREER), 1 => 0_u16..6],
            prop_oneof![4 => Just(0_i16), 1 => -1_i16..4],
            prop_oneof![6 => 1_i16..=32, 1 => -2_i16..1],
        ),
        (files, ordinals, grid) in (
            prop::sample::subsequence(FILES.to_vec(), 1..=FILES.len()).prop_flat_map(|files| {
                prop::collection::vec(prop::sample::select(files), PLACES)
            }),
            prop::collection::vec(any::<u8>(), PLACES),
            prop_oneof![
                4 => Just((0..PLACE_BYTES).collect::<Vec<_>>()).prop_shuffle(),
                1 => prop::collection::vec(0..PLACE_BYTES, PLACES),
            ],
        ),
        (second, draw) in (prop::bool::ANY, prop::bool::ANY),
    ) {
        let cup_teams: Vec<u16> = files
            .iter()
            .zip(&ordinals)
            .map(|(&file, &ordinal)| u16::from_be_bytes([file, ordinal]))
            .collect();
        let second_files = if second { SECOND_FILES.to_vec() } else { Vec::new() };
        let hook = if draw { KnockoutHook::DrawMade } else { KnockoutHook::RoundPlayed };
        let cup = KnockoutCup {
            comp_id,
            game_type,
            current_round,
            pairs,
            cup_teams: cup_teams.clone(),
            grid: grid.clone(),
            second_files: second_files.clone(),
        };
        let upstream = Oracle::lock().knockout_draw(&cup, hook);

        let mut competition = RunningCompetition::default();
        competition.set_comp_id(comp_id);
        competition.set_current_round_index(current_round);
        competition.set_match_pairs_per_round(pairs);
        for (place, (&team, &pairing)) in cup_teams.iter().zip(&grid).enumerate() {
            competition.set_cup_team(place, team.to_be_bytes());
            competition.set_grid_pairing(place, pairing);
        }
        let knockouts = KnockoutCups {
            comp_ids: KNOCKOUT_IDS,
            file_country: |file| {
                second_files
                    .iter()
                    .find(|&&(_, second)| second == file)
                    .map_or(file, |&(country, _)| country)
            },
        };
        match hook {
            KnockoutHook::DrawMade => knockouts.draw_made(&mut competition, game_type.into()),
            KnockoutHook::RoundPlayed => knockouts.round_played(&mut competition, game_type.into()),
        }
        let ours: Vec<u8> = (0..PLACES).map(|place| competition.grid_pairing(place)).collect();
        prop_assert_eq!(ours, upstream);
    }
}
