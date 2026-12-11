//! Europe 1984-85's baked install (`openswos_oracle::tables::world_8485`), against what
//! upstream's src/world_data_8485.c and src/world_nationals.c state. A file of its own: the
//! install writes 96/97's tables for good, so this test runs in a process of its own (cargo runs
//! each test file apart).

#![cfg(not(oracle_unavailable))]

use openswos_oracle::Oracle;
use openswos_oracle::tables::world_8485;

/// The clubs `resize_country(8, 95)` gives England.
const ENGLAND_CLUBS: u16 = 95;

/// East Germany's number, a country new to the game (`kWorld8485_country99`).
const EAST_GERMANY: u8 = 99;

/// The clubs `resize_country(99, 14)` gives it.
const EAST_GERMANY_CLUBS: u16 = 14;

/// The countries of its season end (`kWorld8485SeasonCountries`).
const SEASON_COUNTRIES: usize = 32;

/// Its national cups (`kWorld8485Cups`): one a country.
const WORLD_CUPS: usize = 32;

/// The clubs of its knockouts: the Champions', Cup Winners' and UEFA Cup's (include/world_europe.h).
const KNOCKOUT_CLUBS: [i8; 3] = [32, 32, 64];

/// The countries of their places (`kWorld8485EuropePlaces`).
const PLACE_COUNTRIES: usize = 32;

/// England's places (`{ 8, 1, 1, 4 }`).
const ENGLAND_PLACES: [u8; 3] = [1, 1, 4];

/// The cycles of its national competitions (`kWorld8485NatCycles`).
const CYCLES: usize = 3;

/// A cycle's qualifying groups, each competition's.
const CYCLE_GROUPS: usize = 8;

/// A win's points (`kWorld8485Nationals`).
const POINTS: u8 = 2;

/// The World Cup's teams.
const WORLD_CUP_TEAMS: u8 = 24;

/// The first cycle's non-European qualifiers (`kWorld8485NatDirect0`).
const FIRST_DIRECT: usize = 13;

/// The European Championship's first stage after the install (src/world_nationals.c
/// `kEcStages`: 8 teams, 2 groups of 4).
const CHAMPIONSHIP_FIRST_STAGE: [i8; 3] = [8, 2, 4];

#[test]
fn the_install_resizes_adds_renames_and_plays_its_own_europe() {
    let baked = world_8485().expect("built");
    let range = |country: usize| baked.bases[country + 1] - baked.bases[country];
    assert_eq!(range(8), ENGLAND_CLUBS);
    assert_eq!(range(usize::from(EAST_GERMANY)), EAST_GERMANY_CLUBS);
    let name = |number: u8| {
        baked
            .countries
            .iter()
            .find(|(found, _)| *found == number)
            .map(|(_, entry)| (entry.name.clone(), entry.adjective.clone()))
    };
    assert_eq!(
        name(EAST_GERMANY),
        Some((b"EAST GERMANY".to_vec(), b"EAST GERMANY".to_vec()))
    );
    assert_eq!(
        name(14),
        Some((b"WEST GERMANY".to_vec(), b"WEST GERMAN".to_vec())),
        "renamed"
    );
    assert_eq!(baked.season_countries.len(), SEASON_COUNTRIES);
    assert_eq!(baked.season_countries.last(), Some(&EAST_GERMANY));
    assert_eq!(
        baked.country_team_files,
        [(EAST_GERMANY, "teams/EAST_GERMANY.json".to_owned())]
    );
    assert!(baked.second_files.is_empty());
    assert!(!baked.league_phases && baked.league_phase_cups.is_empty());
    assert_eq!(baked.cups.len(), WORLD_CUPS);
    assert!(
        baked.cups.iter().all(|cup| cup.slot == 1),
        "national cups alone"
    );
    // Its cup clubs: each season country's but Albania's (its real list: a cup-only club).
    assert!(!baked.cup_clubs.is_empty());
    assert!(
        baked
            .cup_clubs
            .iter()
            .all(|groups| baked.season_countries.contains(&groups.country))
    );
    // Its knockouts: three records of their sizes, each country's places.
    let knockouts = baked.europe_knockouts.as_ref().expect("knockouts");
    let teams: Vec<i8> = knockouts.cups.iter().map(|cup| cup.teams).collect();
    assert_eq!(teams, KNOCKOUT_CLUBS);
    for cup in &knockouts.cups {
        assert_eq!(
            cup.team_seed_list.len(),
            usize::try_from(cup.teams).expect("a size"),
            "a list past the record's 32 read on"
        );
    }
    let ids: Vec<u8> = knockouts.cups.iter().map(|cup| cup.comp.comp_id).collect();
    assert_eq!(ids, [0, 1, 2], "the European cups' ids");
    assert_eq!(knockouts.places.len(), PLACE_COUNTRIES);
    assert!(knockouts.places.contains(&(8, ENGLAND_PLACES)));
    // The places and a holder fill each cup.
    for (cup, record) in knockouts.cups.iter().enumerate() {
        let places: usize = knockouts
            .places
            .iter()
            .map(|(_, places)| usize::from(places[cup]))
            .sum();
        assert_eq!(
            places + 1,
            usize::try_from(record.teams).expect("a size"),
            "cup {cup}"
        );
    }
    // Its national competitions and their install.
    let (nationals, install) = baked.nationals.as_ref().expect("nationals");
    assert_eq!(nationals.points, POINTS);
    assert_eq!(nationals.world_cup_teams, WORLD_CUP_TEAMS);
    assert_eq!(nationals.cycles.len(), CYCLES);
    let [first, ..] = nationals.cycles.as_slice() else {
        panic!("its cycles");
    };
    assert_eq!(first.world_cup_groups.len(), CYCLE_GROUPS);
    assert_eq!(first.championship_groups.len(), CYCLE_GROUPS);
    assert_eq!(first.direct.len(), FIRST_DIRECT);
    assert_eq!(
        install.world_cup.away_goals_mode,
        i8::try_from(POINTS).expect("points"),
        "a win's points in byte 12"
    );
    let stage = install.championship.rounds.first().copied();
    assert_eq!(stage, Some(CHAMPIONSHIP_FIRST_STAGE));
    let national = &install.national;
    assert!(
        national.job_offer_pick <= national.counted && national.counted <= national.drawn,
        "the jobs' teams, then those with a nationality, then the rest"
    );
    assert_eq!(world_8485().expect("remembered"), baked, "installed once");
    let locked = std::panic::catch_unwind(|| drop(Oracle::lock()));
    assert!(
        locked.is_err(),
        "the oracle serves nothing else after a world's install"
    );
}
