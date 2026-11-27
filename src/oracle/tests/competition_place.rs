//! `openswos_core::competition::place` against upstream's src/diy_competition.c `FindTeamInDIY`
//! and `GetMoreExpensiveTeamsCount`: a random competition (a league, a cup or a tournament,
//! coherent: its teams, their order, a cup's grid and bracket, a tournament's order, its stages
//! and its current stage's competition a league's or a cup's; now and then wild: any type, any
//! index), held in a career's slot or as the working tournament, its teams' records random (the
//! stubbed loader gives them), the team searched one of them or another, a national team's
//! manager or not, ranked or not: the place (or the halt) and what the search leaves
//! (`_diyFoundTeamIndex`, `_diyCompHasGroupStage`) alike; the dearer teams alike. Cases ours
//! refuses (an index past the image in a wild case; a league's or a cup's view of the working
//! tournament: upstream reads past them) are left out.
#![cfg(not(oracle_unavailable))]

mod slot_harness;

use openswos_core::competition::place::{Found, PlaceError, Searched, dearer_teams, find_team};
use openswos_oracle::Oracle;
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
