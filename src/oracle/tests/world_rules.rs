//! `openswos_core::sim::computer_day` against upstream's src/world_rules.c `WorldRules_CpuDay`
//! (M8 #6b): from any selected teams (the computer's, a human's), any count of them counted,
//! any cards' track, a training game or not, any of the SWOS 96/97 Mod's rules on and any state
//! of the generators (pinned now and then), a calendar day's countdowns of the computer's clubs
//! alike: the records after byte for byte, both generators after. Cases ours refuses (where
//! upstream reads past a team's records) are not run.
#![cfg(not(oracle_unavailable))]

mod sim_setup;
mod world_setup;

use openswos_core::sim::{MatchTeam, RECORD_LEN, StatusRules, computer_day};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::TEAM_RECORD;
use openswos_oracle::rng::RandState;
use openswos_oracle::world_rules::{DaySetup, KeeperWorld};
use openswos_rng::{Generator, Rng};
use proptest::collection::vec;
use proptest::prelude::*;
use sim_setup::{CONTROLS, PINNED, record};
use world_setup::{ALL_RULES, mod_rules};

/// The most selected teams a day is drawn over.
const MOST_TEAMS: usize = 8;

/// The computer's team controls' code.
const COMPUTER: u8 = 1;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn a_calendar_day_counts_the_computer_s_clubs_down_as_upstream_s(
        teams in vec((record(RECORD_LEN, 16), any::<bool>()), 0..=MOST_TEAMS),
        counted in any::<usize>(),
        mode in prop_oneof![2 => Just(0u16), 2 => Just(1u16), 1 => any::<u16>()],
        training in prop::bool::weighted(0.2),
        rules in 0..=ALL_RULES,
        rand in any::<[(u8, u8, u8); 2]>(),
        fixed in prop_oneof![3 => Just(None), 1 => proptest::sample::select(&PINNED[..]).prop_map(Some)],
    ) {
        let selected: Vec<[u8; TEAM_RECORD]> = teams
            .iter()
            .map(|(record, computer)| {
                let mut selected: [u8; TEAM_RECORD] =
                    record.as_slice().try_into().expect("a selected team's record");
                if *computer {
                    selected[CONTROLS] = COMPUTER;
                }
                selected
            })
            .collect();
        // Upstream counts the first `_numSelectedTeams` of its storage: those the test writes.
        let count = counted % (selected.len() + 1);
        let mut ours: Vec<MatchTeam> = selected.iter().map(MatchTeam::selected).collect();
        let status = StatusRules { mode: mode.cast_signed().into(), training, no_injuries_cards: false };
        let [primary, secondary] = rand.map(|(seed, xor_index, xor_key)| Generator { seed, xor_index, xor_key });
        let mut rng = Rng::default();
        rng.primary = primary;
        rng.secondary = secondary;
        rng.fixed = fixed;
        let world = mod_rules(Some(KeeperWorld { rules, seed: 0 }));
        let counted_down = computer_day(&mut ours[..count], &status, &world, &mut rng);
        // Refused where upstream reads past a team's records: not run.
        prop_assume!(counted_down.is_ok(), "{:?}", counted_down);
        let mut oracle = Oracle::lock();
        let [primary, secondary] = rand.map(|(seed, xor_index, xor_key)| RandState { seed, xor_index, xor_key });
        oracle.set_rand_state(primary);
        oracle.set_rand2_state(secondary);
        oracle.set_fixed_random(fixed);
        let setup = DaySetup {
            selected,
            count: u16::try_from(count).expect("a few teams"),
            mode,
            training,
            rules,
        };
        let theirs = oracle.computer_day(&setup);
        oracle.set_fixed_random(None);
        for (at, (theirs, ours)) in theirs.iter().zip(&ours).enumerate() {
            prop_assert_eq!(&theirs[..], ours.image(), "team {}'s record after", at);
        }
        for (name, ours, theirs) in [
            ("first", rng.primary, oracle.rand_state()),
            ("second", rng.secondary, oracle.rand2_state()),
        ] {
            prop_assert_eq!(
                (ours.seed, ours.xor_index, ours.xor_key),
                (theirs.seed, theirs.xor_index, theirs.xor_key),
                "the {} generator after",
                name
            );
        }
    }
}
