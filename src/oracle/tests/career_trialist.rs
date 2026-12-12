//! `openswos_core::career::trialist` against upstream's src/transfer_market.c: a random career
//! (its selected and transfer market's teams mostly of the club's country, their players' names
//! one to three words, now and then long, a removed player's or led by a space; the club's
//! records random, its players' prices mostly within the steps; the menus' current team now and
//! then the club, its buffer the one upstream's `GetPlayer` writes the trialist in), the second
//! generator at a random state: the club's player made a trialist
//! (`Career_GenerateTrialistForTeamPlayer`) or one of his own club
//! (`Career_ConvertPlayerToTrialistFromName`, the club its team): the career and the generator
//! after alike. World 1996-97's numbering (no second files: upstream's `World_FileCountry`).
//! Cases ours refuses (no players to price by, no selected team of the club's country, no name
//! made: upstream divides by zero or draws for ever) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::trialist::{TrialistError, convert_to_trialist, generate_trialist};
use openswos_core::sim::{CAREER_RECORD_LEN, PLAYER_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use squad_names::{COUNTRY, FIRST, OTHER, PRICE_AT, WORLD, country, team};

/// Whether ours refuses for a reason upstream divides by zero or draws for ever for (the counts
/// are the teams held: no draw is past them).
fn legitimate(error: TrialistError, state: &CareerState) -> bool {
    match error {
        TrialistError::NoPlayers => state.scalars.career_num_players == 0,
        TrialistError::NoCountryTeam => !state
            .teams
            .selected
            .iter()
            .any(|record| record[0] == COUNTRY),
        TrialistError::NoName => true,
        TrialistError::Team(_)
        | TrialistError::Name
        | TrialistError::Record(_)
        | TrialistError::State(_)
        | TrialistError::TeamFile(_)
        | TrialistError::Pool(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_club_s_trialists_are_upstream_s(
        (selected, tmd) in (prop::collection::vec(team(country()), 1..8), prop::collection::vec(team(country()), 0..4)),
        (club, prices) in (prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN), prop::collection::vec(prop_oneof![10 => 0..50u8, 1 => any::<u8>()], 32)),
        (slot, players, convert) in (0..32u16, prop_oneof![10 => 1..=32u16, 1 => Just(0)], any::<bool>()),
        (rand2, current, shown) in (any::<(u8, u8, u8)>(), prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN), prop_oneof![3 => Just(false), 1 => Just(true)]),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        club[0] = COUNTRY;
        for (record, price) in prices.iter().enumerate() {
            club[FIRST + record * PLAYER_LEN + PRICE_AT] = *price;
        }
        let club_number = u16::from_be_bytes([COUNTRY, 1]);
        let scalars = CareerScalars {
            sel_team_number: club_number,
            current_team_number: if shown { club_number } else { u16::from_be_bytes([OTHER, 1]) },
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            tmd_team_count: u16::try_from(tmd.len()).expect("few"),
            career_num_players: players,
            current_match_players: (0..32).collect(),
            ..CareerScalars::default()
        };
        let current = Box::new(current.try_into().expect("the current team's bytes"));
        let drawn = CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams { selected: selected.into(), tmd: tmd.into(), current, file: None, ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let mut ours = state.clone();
        let numbering = WORLD.team_numbering();
        let outcome = if convert {
            convert_to_trialist(&mut ours, numbering, usize::from(slot), &mut rng)
        } else {
            generate_trialist(&mut ours, numbering, usize::from(slot), &mut rng)
        };
        if let Err(error) = outcome {
            prop_assert!(legitimate(error, &state), "refused: {}", error);
            return Ok(());
        }
        prop_assert_eq!(oracle.career_trialist(slot, convert), Ok(()));
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
