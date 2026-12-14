//! `openswos_core::competition::place` against upstream's src/diy_competition.c `FindTeamInDIY`
//! and `GetMoreExpensiveTeamsCount`: a random competition (a league, a cup or a tournament,
//! coherent: its teams, their order, a cup's grid and bracket, a tournament's order, its stages
//! and its current stage's competition a league's or a cup's; now and then wild: any type, any
//! index), held in a career's slot or as the working tournament, its teams' records random (the
//! stubbed loader gives them), the team searched one of them or another, a national team's
//! manager or not, ranked or not: the place (or the halt) and what the search leaves
//! (`_diyFoundTeamIndex`, `_diyCompHasGroupStage`) alike; the dearer teams alike. Cases ours
//! refuses (an index past the image in a wild case; a league's or a cup's view of the working
//! tournament: upstream reads past them) are left out. A world's league phases' tournament (its
//! competition, its stage, its first stage's groups as a league phase's or near): every club's
//! place alike, its seeds awaiting the round of 16 (src/league_phase.c
//! `LeaguePhase_SeedAwaitingR16`) among them.
#![cfg(not(oracle_unavailable))]

mod slot_harness;

use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league_phase::{Format, PhaseContests};
use openswos_core::competition::place::{
    Found, PlaceError, Searched, Zones, dearer_teams, find_team,
};
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::tournament::STATE_LEN;
use openswos_oracle::league_phase::PhaseWorld;
use openswos_oracle::{Oracle, career};
use proptest::prelude::*;
use slot_harness::{Drawn, MOST_TEAMS, RECORD, drawn, loaded, record, searched};

/// Whether ours refuses for a reason upstream reads past its buffers for.
fn legitimate(error: PlaceError, drawn: &Drawn, working: bool) -> bool {
    match error {
        PlaceError::PastImage => drawn.wild,
        PlaceError::Working => working,
        PlaceError::Halt(_) | PlaceError::NotLoaded(_) | PlaceError::Zones(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn a_team_s_place_and_its_dearer_teams_are_upstream_s(
        drawn in drawn(),
        records in prop::collection::vec(record(), MOST_TEAMS),
        (working, pick, other) in (prop::bool::weighted(0.3), prop::option::weighted(0.9, 0..MOST_TEAMS), (0..0xFEu8, any::<u8>())),
        flags in any::<(bool, bool)>(),
    ) {
        let mut oracle = Oracle::lock();
        let (slot, state, stage, theirs) = searched(&drawn, working);
        let ours_searched = if working {
            Searched::Working { tournament: &state, stage: &stage }
        } else {
            Searched::Slot(&slot)
        };
        let team = pick
            .and_then(|at| drawn.numbers.get(at % drawn.numbers.len()))
            .map_or(u16::from_be_bytes([other.0, other.1]), |&number| u16::from_be_bytes(number));
        let teams: Vec<([u8; 2], [u8; RECORD])> = drawn.numbers.iter().copied().zip(records).collect();
        let prices = |number: u16| Some(loaded(&teams, number));
        match find_team(ours_searched, team, flags, None, &prices) {
            Ok(Found { place, found_index, group_stage }) => {
                let place_theirs = oracle.find_team_in_competition(&theirs, team, &teams, flags);
                prop_assert_eq!(place_theirs.place, Ok(place), "the place");
                prop_assert_eq!(place_theirs.found_index, u16::from(found_index), "the found index");
                prop_assert_eq!(place_theirs.group_stage, if group_stage { 0xFF00 } else { 0 }, "the group stage");
            }
            Err(PlaceError::Halt(code)) => {
                let place_theirs = oracle.find_team_in_competition(&theirs, team, &teams, flags);
                prop_assert_eq!(place_theirs.place, Err(code), "the halt");
            }
            Err(error) => prop_assert!(legitimate(error, &drawn, working), "refused: {}", error),
        }
        match dearer_teams(ours_searched, team, None, &prices) {
            Ok(count) => prop_assert_eq!(oracle.dearer_teams(&theirs, team, &teams), Ok(count), "the dearer"),
            Err(error) => prop_assert!(legitimate(error, &drawn, working), "refused: {}", error),
        }
    }
}

/// A league phase's clubs.
const PHASE_CLUBS: u8 = 36;

/// The contests a world plays as league phases (upstream's `compId <= CONFERENCE`).
const PHASES: [(u8, Format); 3] = [
    (0, Format::FourPots),
    (1, Format::FourPots),
    (2, Format::SixPots),
];

/// A league phase's stages' clubs: the phase, the play-offs, the round of 16 and after.
const PHASE_STAGES: [u16; 6] = [36, 16, 16, 8, 4, 2];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_league_phase_s_clubs_places_are_upstream_s(
        order in Just((0..PHASE_CLUBS).collect::<Vec<u8>>()).prop_shuffle(),
        (comp_id, stage) in (0..5u8, prop_oneof![3 => Just(1i16), 2 => 0..5i16]),
        (groups, clubs) in (prop_oneof![4 => Just(2u16), 1 => 1..4u16], prop_oneof![4 => Just(18u16), 1 => 17..20u16]),
        installed in prop::bool::weighted(0.8),
    ) {
        let mut oracle = Oracle::lock();
        if installed {
            oracle.set_phase_world(&PhaseWorld::default());
        }
        let phases = if installed { PhaseContests::new(PHASES.to_vec()) } else { PhaseContests::none() };
        let mut image = [0; SLOT_LEN];
        let mut state = SlotBuffer::from_image(&image).tournament();
        state.set_competition_type(2);
        state.set_comp_id(comp_id);
        state.set_num_teams(i16::from(PHASE_CLUBS));
        for (place, &index) in order.iter().enumerate() {
            state.set_team(place, [1, u8::try_from(place).expect("36")]);
            state.set_team_index(place, index);
        }
        for (stage, teams) in PHASE_STAGES.into_iter().enumerate() {
            state.set_slot_num_teams(stage, teams);
        }
        state.set_slot_groups(0, groups);
        state.set_slot_teams_per_group(0, clubs);
        state.set_round_complete(stage);
        image[..STATE_LEN].copy_from_slice(state.image());
        let slot = SlotBuffer::from_image(&image);
        let theirs = career::Searched::Slot(image.to_vec());
        for club in 0..PHASE_CLUBS {
            let team = u16::from_be_bytes([1, club]);
            let mut split = SplitState::default();
            let zones = Zones { splits: &[], state: &mut split, phases: &phases };
            let ours = find_team(Searched::Slot(&slot), team, (false, false), Some(zones), &|_| None)
                .map_err(|error| TestCaseError::fail(error.to_string()))?;
            let place = oracle.find_team_in_competition(&theirs, team, &[], (false, false));
            prop_assert_eq!(place.place, Ok(ours.place), "club {}'s place", club);
            prop_assert_eq!(place.found_index, u16::from(ours.found_index), "club {}", club);
        }
    }
}
