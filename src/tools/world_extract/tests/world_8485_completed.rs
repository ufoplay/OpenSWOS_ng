//! Europe 1984-85 completed (`just world_complete_8485`): its download over World 1996-97, its
//! rules, its European knockouts, its national competitions and its national cups from its
//! baked install, its pool unpacked: a valid world with valid game data. A file of its own: the
//! baked install writes the oracle's 96/97 tables for good, so it runs in a process of its own.
//! Skipped without the oracle or the network.

use openswos_common::TeamFileNumber;
use openswos_competitions_json_resource::{Continent, SymbolId};
use openswos_core::world::CompetitionRef;
use openswos_test_utils::tactics_path;
use openswos_world_extract::check::{builtin_tactics, game_data};
use openswos_world_extract::commands::complete_8485;
use openswos_world_package_resource::WorldPackage;
use openswos_world_rules_resource::KNOCKOUT_CUPS;

mod common;
use common::completed;

/// The world's countries: 96/97's and East Germany.
const COUNTRIES: usize = 72;

/// The world's leagues: 96/97's and East Germany's.
const LEAGUES: usize = 67;

/// The package's rosters: 32 countries' clubs, the six continents' national teams.
const ROSTERS: usize = 38;

/// The pool's players (`POOLPLYR.DAT`).
const POOL_PLAYERS: usize = 900;

/// The countries whose seasons the world plays (`World_SeasonCountries`).
const SEASON_COUNTRIES: usize = 32;

/// East Germany: a country of the world's own (`kWorld8485_worldGdrLeagueTable`).
const EAST_GERMANY: u8 = 99;

/// West Germany, renamed from 96/97's Germany.
const WEST_GERMANY: u8 = 14;

/// The world's knockout cups, in career order (`kWorld8485EuropeKO`), with their clubs.
const KNOCKOUTS: [(&str, usize); KNOCKOUT_CUPS] = [
    ("_worldEuropeCc", 32),
    ("_worldEuropeCwc", 32),
    ("_worldEuropeUefa", 64),
];

/// The national competitions' cycles of four seasons, and each one's qualifying groups.
const CYCLES: usize = 3;

/// A cycle's World Cup and European Championship qualifying groups.
const QUALIFYING_GROUPS: usize = 8;

/// A win's points in the national competitions (`WorldNationals`: 2, the era's).
const POINTS_FOR_WIN: u8 = 2;

/// The World Cup's teams (`WorldNationals`: 24, Mexico 1986's).
const WORLD_CUP_TEAMS: u8 = 24;

#[test]
fn world_8485_completes_into_a_valid_world() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("1984-85");
    let Some(completed) = completed(complete_8485, &out) else {
        return;
    };
    assert_eq!(
        (completed.countries, completed.leagues, completed.rosters),
        (COUNTRIES, LEAGUES, ROSTERS)
    );
    assert_eq!(completed.pool, POOL_PLAYERS);

    let opened = WorldPackage::open_dir(&out).expect("the package opens");
    assert!(opened.fingerprint.is_match(), "it states its own files'");
    assert!(opened.ignored.is_empty(), "{:?}", opened.ignored);
    let tactics = builtin_tactics(&tactics_path()).expect("the tactics");
    let data = game_data(&opened.package, tactics).unwrap_or_else(|error| panic!("{error}"));
    let world = data.world();
    assert_eq!(world.name(), "Europe 1984-85");
    assert_eq!(world.first_year(), 1984);
    assert_eq!(
        world.continent(TeamFileNumber(EAST_GERMANY)),
        Some(Continent::Europe)
    );
    assert_eq!(
        world.adjective(TeamFileNumber(WEST_GERMANY)),
        Some(&b"WEST GERMAN"[..])
    );
    let gdr = world.competition(&SymbolId("_worldGdrLeague".to_owned()));
    assert!(matches!(gdr, Some(CompetitionRef::League(_))));
    let season = &world.season_end().countries;
    assert_eq!(season.len(), SEASON_COUNTRIES);
    assert_eq!(season.last(), Some(&TeamFileNumber(EAST_GERMANY)));
    assert!(world.benches().is_none(), "the era's benches are short");
    assert!(world.continental_cups().is_none());

    // Its knockouts take the European cups' places in the career; the Copa stays appended to
    // it, unplayed: South America is not in the world.
    for (index, (id, clubs)) in KNOCKOUTS.iter().enumerate() {
        let Some(CompetitionRef::Cup(cup)) = world.competition(&SymbolId((*id).to_owned())) else {
            panic!("{id}");
        };
        let contest = world
            .career()
            .get(index)
            .and_then(|contest| contest.competition);
        assert_eq!(contest, Some(CompetitionRef::Cup(cup)), "{id}");
        assert!(world.is_played(CompetitionRef::Cup(cup)), "{id}");
        assert_eq!(world.cup(cup).seeds.len(), *clubs, "{id}");
    }
    let copa = SymbolId("_copaLibertadores".to_owned());
    let copa_cup = world.competition(&copa).expect("still a record");
    assert!(world.career_contest(&copa).is_some());
    assert!(!world.is_played(copa_cup));
    assert!(world.copa().is_none());

    let rules = &opened.package.rules;
    let knockouts = rules.european_knockouts.as_ref().expect("its knockouts");
    assert_eq!(knockouts.places.len(), SEASON_COUNTRIES);
    for (cup, (id, clubs)) in KNOCKOUTS.iter().enumerate() {
        let placed: usize = knockouts
            .places
            .iter()
            .map(|country| usize::from(country.places[cup]))
            .sum();
        assert_eq!(placed + 1, *clubs, "{id}: its places and its holder");
    }
    let nationals = rules
        .national_competitions
        .as_ref()
        .expect("its national competitions");
    assert_eq!(
        (nationals.points_for_win, nationals.world_cup_teams),
        (POINTS_FOR_WIN, WORLD_CUP_TEAMS)
    );
    assert_eq!(nationals.cycles.len(), CYCLES);
    for cycle in &nationals.cycles {
        assert_eq!(cycle.world_cup_groups.len(), QUALIFYING_GROUPS);
        assert_eq!(cycle.championship_groups.len(), QUALIFYING_GROUPS);
    }
    let cup_clubs = rules.cup_clubs.as_ref().expect("its cup clubs");
    assert!(!cup_clubs.countries.is_empty());
    assert!(
        cup_clubs
            .countries
            .iter()
            .all(|country| season.contains(&TeamFileNumber(country.country)))
    );
}
