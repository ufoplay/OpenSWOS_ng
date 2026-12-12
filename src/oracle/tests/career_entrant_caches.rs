//! `openswos_core::career::european_entries::Entrants`' caches against upstream's
//! src/career_eurocups.c `DIY_CachePrimaryQualifiedTeamsGrid`,
//! `DIY_CacheSecondaryQualifiedTeamsGrid`, `DIY_CacheTertiaryQualifiedTeamGrid` and
//! `Career_Copy…TeamGridAndTitleHolder`: a random competition under way (its league's order and
//! teams, its cup's grid, ties' results and teams, of a few teams, each held by the career mostly, the
//! club among them now and then), random entrants before: the entrants and the competition after
//! alike, each halt (a team the career holds none of) alike. Cases ours refuses (a place or a team
//! past the competition: upstream reads past it) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::europe::CUPS;
use openswos_core::career::european_entries::{Entrants, EntrantsError, GRIDS, NONE};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::competition::cup::CupPlayError;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_oracle::Oracle;
use proptest::prelude::*;

/// The teams' file, the teams' ordinals (more than the selected hold).
const FILE: u8 = 0x0E;

/// See [`FILE`].
const ORDINALS: u8 = 12;

/// A standings row's bytes.
const ROW_BYTES: u16 = 18;

/// The calls: the league's, the cup's, the tertiary's, each cup's holder's.
const CALLS: u8 = 6;

/// A team's number of [`FILE`].
fn team() -> impl Strategy<Value = u16> {
    (0..ORDINALS).prop_map(|ordinal| u16::from_be_bytes([FILE, ordinal]))
}

/// A competition's image: random, its league's and cup's fields of the teams.
fn competition() -> impl Strategy<Value = [u8; IMAGE_LEN]> {
    (
        prop::collection::vec(any::<u8>(), IMAGE_LEN),
        (
            1..16i16,
            prop::collection::vec((0..16u16, any::<bool>()), 16),
        ),
        prop::collection::vec(team(), 16),
        (
            1..5i16,
            prop::collection::vec(0..10u8, 10),
            prop::collection::vec(any::<u8>(), 8),
        ),
        prop::collection::vec(team(), 16),
    )
        .prop_map(
            |(bytes, (teams, order), league, (pairs, grid, results), cup)| {
                let image: [u8; IMAGE_LEN] = bytes.try_into().expect("an image");
                let mut competition = RunningCompetition::from_image(&image);
                competition.set_num_teams(teams);
                for (place, &(row, odd)) in order.iter().enumerate() {
                    competition.set_team_entry_offset(place, row * ROW_BYTES + u16::from(odd));
                }
                for (row, &team) in league.iter().enumerate() {
                    competition.set_league_team(row, team.to_be_bytes());
                }
                competition.set_match_pairs_per_round(pairs);
                for (place, &index) in grid.iter().enumerate() {
                    competition.set_grid_pairing(place, index);
                }
                for (tie, &result) in results.iter().enumerate() {
                    competition.set_cup_round_result(tie, result);
                }
                for (index, &team) in cup.iter().enumerate() {
                    competition.set_cup_team(index, team.to_be_bytes());
                }
                *competition.image()
            },
        )
}

/// Whether ours refuses for a reason upstream reads past the competition for.
fn legitimate(error: EntrantsError) -> bool {
    matches!(
        error,
        EntrantsError::PastLeague | EntrantsError::Cup(CupPlayError::TiesPastGrid(_))
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_entrants_are_cached_as_upstream_caches_them(
        image in competition(),
        (selected, club) in (prop::collection::vec((prop::collection::vec(any::<u8>(), RECORD_LEN), prop::bool::weighted(0.92)), usize::from(ORDINALS)), prop::option::weighted(0.2, team())),
        (records, primary, secondary, tertiary, holders) in (
            prop::collection::vec(prop::collection::vec(any::<u8>(), RECORD_LEN), GRIDS),
            any::<[u16; 9]>(),
            any::<[u16; 3]>(),
            any::<u16>(),
            any::<[u16; CUPS]>(),
        ),
        call in 0..CALLS,
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        // Each team held mostly, in order.
        let selected: Vec<[u8; RECORD_LEN]> = selected
            .into_iter()
            .zip(0..ORDINALS)
            .filter(|((_, held), _)| *held)
            .map(|((bytes, _), ordinal)| {
                let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
                record[..2].copy_from_slice(&[FILE, ordinal]);
                record
            })
            .collect();
        let scalars = CareerScalars {
            sel_team_number: club.unwrap_or(NONE),
            current_team_number: NONE,
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            current_match_players: (0..32).collect(),
            ..CareerScalars::default()
        };
        let mut club_record = [0x5A; CAREER_RECORD_LEN];
        if let Some(club) = club {
            club_record[..2].copy_from_slice(&club.to_be_bytes());
        }
        let drawn = CareerState {
            scalars,
            club: Box::new(club_record),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams { selected: selected.into(), ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let records: Vec<[u8; RECORD_LEN]> = records.into_iter().map(|bytes| bytes.try_into().expect("a record")).collect();
        oracle.set_european_entrants(&(records.clone(), primary, secondary, tertiary, holders));
        let mut state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        state.world.title_holders = holders;
        let mut entrants = Entrants { records, primary, secondary, tertiary };
        let mut ours = RunningCompetition::from_image(&image);
        let outcome = match call {
            0 => entrants.cache_primary(&state, &ours, false),
            1 => entrants.cache_secondary(&state, &mut ours, false),
            2 => entrants.cache_tertiary(&state, &mut ours, false),
            cup => entrants.copy_holder(&mut state, (&mut ours, usize::from(cup - 3)), false),
        };
        match outcome {
            Ok(()) => {
                let theirs = oracle.cache_entrants(&image, call);
                prop_assert!(theirs.is_ok(), "upstream halts: {:?}", theirs.as_ref().err());
                let theirs = theirs.expect("cached");
                prop_assert_eq!(ours.image(), &*theirs, "the competition after");
                let Entrants { records, primary, secondary, tertiary } = entrants;
                let holders = state.world.title_holders;
                prop_assert_eq!(oracle.european_entrants(), (records, primary, secondary, tertiary, holders), "the entrants");
            }
            Err(EntrantsError::NotHeld(_)) => {
                prop_assert!(oracle.cache_entrants(&image, call).is_err(), "upstream halts");
            }
            Err(error) => prop_assert!(legitimate(error), "refused: {}", error),
        }
    }
}
