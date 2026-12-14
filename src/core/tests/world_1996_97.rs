//! World 1996-97's committed package (`data/worlds/1996-97/`: upstream's competition files,
//! and the rules extracted from its compiled tables) is a valid world: its competitions,
//! countries and tables, every reference resolved, and its rules.

mod common;

use openswos_common::{BugFixes, TeamFileNumber, TeamId, TeamOrdinal};
use openswos_competitions_json_resource::{Continent, SymbolId};
use openswos_core::World;
use openswos_core::career::season_end::division_playoff;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::schedule::{Pair, Schedule};
use openswos_core::world::{CompetitionRef, GroupEntry, LeagueLink, TableContent};

/// The smallest round robin upstream has (`_fixtureSchedule2Teams`).
const FIRST_SCHEDULE: u8 = 2;

/// The largest (`_fixtureSchedule24Teams`).
const LAST_SCHEDULE: u8 = 24;

/// An id of no competition of the world's.
const NO_COMPETITION: u8 = 255;

/// The European Championships' groups' clubs.
const EURO_GROUP: u8 = 4;

fn id(text: &str) -> SymbolId {
    SymbolId(text.to_owned())
}

fn world() -> World {
    World::from_package(&common::package()).unwrap_or_else(|invalid| panic!("{invalid}"))
}

#[test]
fn upstreams_files_are_a_valid_world() {
    let world = world();
    assert_eq!(world.name(), "World 1996-97");
    assert_eq!(
        (
            world.leagues().len(),
            world.cups().len(),
            world.tournaments().len(),
            world.playoffs().len(),
        ),
        (66, 76, 14, 7)
    );
    assert_eq!(
        (
            world.qualifying_groups().len(),
            world.league_blocks().len(),
            world.career().len(),
            world.country_tables().len(),
        ),
        (10, 7, 36, 76)
    );
    // The Copa Libertadores appended to the career index before its end, as the game's loader
    // appends it; the season's end qualifies its countries' champions and runners-up.
    let (contest, copa) = world.copa().expect("the Copa");
    assert_eq!(contest, 34);
    assert_eq!(
        world.career()[contest].copy,
        Some(id("_copaLibertadoresCopy"))
    );
    assert_eq!((copa.countries.len(), copa.entrants), (10, 20));
    assert_eq!(world.career()[35].competition, None, "the index's end");
}

#[test]
fn the_season_s_update_names_its_cups_and_finals_career_contests() {
    let world = world();
    let end = world.season_end();
    let european = end.european.as_ref().expect("the European cups");
    let contests: Vec<Option<usize>> = european
        .cups
        .iter()
        .map(|cup| world.career_contest(cup))
        .collect();
    assert_eq!(contests, [Some(0), Some(1), Some(2)]);
    // Each cup's seed groups: the champions' cup's four, the cup winners' cup's four, the UEFA
    // Cup's four, as upstream compiles them.
    let groups: Vec<usize> = european.seeds.iter().map(Vec::len).collect();
    assert_eq!(groups, [4, 4, 4]);
    // The UEFA Cup's groups are the seed buckets' berths, each country once a berth (as the
    // game's loader expands `seed_buckets.json`).
    let [.., uefa] = european.seeds.as_slice() else {
        panic!("three cups");
    };
    for (bucket, group) in world.seed_buckets().iter().zip(uefa) {
        let expanded: Vec<TeamFileNumber> = bucket
            .allocation
            .iter()
            .flat_map(|berths| std::iter::repeat_n(berths.country, usize::from(berths.berths)))
            .collect();
        assert_eq!(expanded, group.countries, "{}", bucket.tier);
    }
    let championship = end.championship.as_ref().expect("the championship");
    assert_eq!(championship.file, Some(TeamFileNumber(0x50)));
    assert_eq!(world.career_contest(&championship.finals), Some(6));
    let qualifiers: Vec<Option<usize>> = championship
        .qualifiers
        .iter()
        .map(|qualifier| world.career_contest(&qualifier.competition))
        .collect();
    assert_eq!(qualifiers, (7..=14).map(Some).collect::<Vec<_>>());
    let world_cup = end.world_cup.as_ref().expect("the World Cup");
    assert_eq!(world_cup.file, None);
    assert_eq!(world.career_contest(&world_cup.finals), Some(20));
    let qualifiers: Vec<(Option<usize>, u16, Option<u8>)> = world_cup
        .qualifiers
        .iter()
        .map(|qualifier| {
            (
                world.career_contest(&qualifier.competition),
                qualifier.places,
                qualifier.counted,
            )
        })
        .collect();
    assert_eq!(qualifiers.len(), 13);
    assert_eq!(qualifiers[7], (Some(28), 2, Some(0)));
    assert_eq!(qualifiers[12], (Some(33), 1, Some(1)));
}

#[test]
fn brazil_is_listed_twice() {
    let world = world();
    let countries = world.countries();
    assert_eq!(countries.iter().count(), 71);
    let listed: Vec<&str> = countries
        .listed()
        .map(|country| country.name.as_str())
        .collect();
    assert_eq!(listed.len(), 72);
    assert_eq!(listed.iter().filter(|name| **name == "BRAZIL").count(), 2);
    assert_eq!(listed.first(), Some(&"BRAZIL"));
}

#[test]
fn englands_league_links_its_play_offs_and_its_block() {
    let world = world();
    let Some(CompetitionRef::League(english)) = world.competition(&id("_englishLeague")) else {
        panic!("England's league is a league");
    };
    let links = world.league(english).playoff_links.as_ref().expect("links");
    let [
        Some(LeagueLink::Playoff(playoffs)),
        Some(LeagueLink::Block(block)),
    ] = links.as_slice()
    else {
        panic!("a play-off and a block: {links:?}");
    };
    assert_eq!(world.playoff(*playoffs).record.id, id("_div1Playoffs"));
    let block = world.league_block(*block);
    assert_eq!(block.id, id("_englishLeagues1"));
    let next = block.next.map(|next| &world.league_block(next).id);
    assert_eq!(next, Some(&id("_englishLeagues2")));
}

#[test]
fn englands_divisions_lead_to_their_play_offs_at_the_seasons_end() {
    let world = world();
    let league = |name: &str| match world.competition(&id(name)) {
        Some(CompetitionRef::League(league)) => league,
        other => panic!("{name}: {other:?}"),
    };
    let english = league("_englishLeague");
    let playoffs: Vec<Option<(String, Vec<u8>)>> = (0..4)
        .map(|division| {
            division_playoff(&world, english, division).map(|playoff| {
                let id = world.playoff(playoff.playoff).record.id.as_str().to_owned();
                (id, playoff.link)
            })
        })
        .collect();
    // Each play-off's four qualified teams' indices (big-endian words), then its weights: the
    // winner up a division.
    let link = |indices: [u8; 4]| {
        let mut link: Vec<u8> = indices.iter().flat_map(|&index| [0, index]).collect();
        link.extend([u8::MAX; 4]);
        link.extend([0; 12]);
        link
    };
    assert_eq!(
        playoffs,
        [
            None,
            Some(("_div1Playoffs".to_owned(), link([0, 3, 1, 2]))),
            Some(("_div2Playoffs".to_owned(), link([4, 7, 5, 6]))),
            Some(("_div3Playoffs".to_owned(), link([8, 11, 9, 10]))),
        ]
    );
    // The other leagues of links play none (upstream's English league alone).
    for other in ["_dutchLeague", "_scottishLeague", "_spanishLeague"] {
        let other = league(other);
        assert!((0..4).all(|division| division_playoff(&world, other, division).is_none()));
    }
    // The English cups advance from their second records.
    let cup = |name: &str| match world.competition(&id(name)) {
        Some(CompetitionRef::Cup(cup)) => cup,
        other => panic!("{name}: {other:?}"),
    };
    assert_eq!(
        world.advanced_from(cup("_englishCup")),
        cup("_englishCup_1")
    );
    assert_eq!(
        world.advanced_from(cup("_englishLeagueCup")),
        cup("_englishLeagueCup_1")
    );
    assert_eq!(
        world.advanced_from(cup("_scottishCup")),
        cup("_scottishCup")
    );
}

#[test]
fn the_tables_are_the_countries_and_the_regions() {
    let world = world();
    let england = world
        .country_tables()
        .iter()
        .find(|table| table.number == TeamFileNumber(8))
        .expect("England's table");
    let TableContent::Own { leagues, cups, .. } = &england.content else {
        panic!("England's own table");
    };
    assert_eq!(leagues.len(), 1);
    let cups: Vec<&SymbolId> = cups.iter().map(|cup| &world.cup(*cup).record.id).collect();
    assert_eq!(cups, [&id("_englishCup"), &id("_englishLeagueCup")]);
    let regions = world
        .country_tables()
        .iter()
        .filter(|table| matches!(table.content, TableContent::Region(_)))
        .count();
    assert_eq!(regions, 11);
}

#[test]
fn europes_group_holds_the_european_cups_and_countries() {
    let world = world();
    let europe = world
        .qualifying_groups()
        .iter()
        .find(|group| group.id == id("_europeTable"))
        .expect("Europe's group");
    let competitions: Vec<&SymbolId> = europe
        .entries
        .iter()
        .filter_map(|entry| match entry {
            GroupEntry::Competition(competition) => Some(world.competition_id(*competition)),
            GroupEntry::Marker(_) => None,
        })
        .collect();
    assert_eq!(
        competitions,
        [
            &id("_europeanChampionships"),
            &id("_euroCup"),
            &id("_cupWinnersCup"),
            &id("_uefaCup")
        ]
    );
    assert_eq!(europe.countries.len(), 43);
}

#[test]
fn the_cup_winners_cup_starts_from_32_teams() {
    let world = world();
    let Some(CompetitionRef::Cup(cup)) = world.competition(&id("_cupWinnersCup")) else {
        panic!("a cup");
    };
    let seeds = &world.cup(cup).seeds;
    assert_eq!(seeds.len(), 32);
    // `{"country": "CN_GREECE", "ordinal": 0, "team": "AEK ATHENS"}`.
    assert_eq!(
        seeds.first(),
        Some(&TeamId {
            file: TeamFileNumber(15),
            ordinal: TeamOrdinal(0)
        })
    );
}

#[test]
fn its_rules_are_upstreams_compiled_tables() {
    let world = world();
    assert_eq!(world.first_year(), 1996);
    // `_countriesTable` (src/strings_data.c): `"\000ENGLAND…"`, `"\002ARGENTINA…"`,
    // `"\005ALGERIA…"`, the regions their own continents.
    let continent = |number: u8| world.continent(TeamFileNumber(number));
    assert_eq!(continent(8), Some(Continent::Europe));
    assert_eq!(continent(43), Some(Continent::SouthAmerica));
    assert_eq!(continent(42), Some(Continent::Africa));
    assert_eq!(continent(84), Some(Continent::Asia));
    let europeans = world
        .countries()
        .iter()
        .filter(|country| world.continent(country.number) == Some(Continent::Europe))
        .count();
    assert_eq!(europeans, 44, "43 countries and the region");
    // `_teamsCountryNumbers` (src/swos_amiga_data_imports.c): England's file starts at 114.
    let england = TeamId {
        file: TeamFileNumber(8),
        ordinal: TeamOrdinal(2),
    };
    assert_eq!(world.team_numbering().global_number(england), 116);
    // `_careerCompetitionIdRemapTable` (src/competition_data.c).
    let end = world.season_end();
    assert_eq!(end.countries.len(), 65);
    assert_eq!(
        &end.countries[..3],
        &[TeamFileNumber(0), TeamFileNumber(1), TeamFileNumber(76)]
    );
    assert!(end.own_country_first);
    // The original's round robins of 2 to 24 clubs, real rounds the even ones and, a match a
    // day, 3 clubs' (`_fixtureSchedulePtrTable`); the European Championships' groups their own.
    let schedules = world.schedules();
    for teams in FIRST_SCHEDULE..=LAST_SCHEDULE {
        let schedule = schedules.of_size(teams).expect("a round robin");
        assert_eq!(schedule.rounds(), teams % 2 == 0 || teams == 3, "{teams}");
    }
    assert!(schedules.of_size(LAST_SCHEDULE + 1).is_none());
    let euro = world
        .competition(&SymbolId("_europeanChampionships".to_owned()))
        .expect("the European Championships");
    let first = |schedule: Option<&Schedule>| schedule.and_then(|s| s.pairs().first().copied());
    assert_eq!(
        first(schedules.of(euro, EURO_GROUP)),
        Some(Pair { home: 1, away: 0 }),
        "`_euroChampFixtureData`"
    );
    assert_eq!(
        first(schedules.of_size(EURO_GROUP)),
        Some(Pair { home: 0, away: 1 }),
        "`_fixtureSchedule4Teams`"
    );
    // A running competition's, by its record's id and its groups' size.
    let mut running = RunningCompetition::default();
    running.set_total_matches_in_round(i16::from(EURO_GROUP));
    running.set_comp_id(world.header(euro).comp_id.byte());
    assert_eq!(
        world.round_robin(&running),
        schedules.of(euro, EURO_GROUP),
        "the Championships' own"
    );
    running.set_comp_id(NO_COMPETITION);
    assert_eq!(world.round_robin(&running), schedules.of_size(EURO_GROUP));
    running.set_total_matches_in_round(i16::from(LAST_SCHEDULE) + 1);
    assert_eq!(world.round_robin(&running), None, "none of its size");
    assert!(!world.odd_tournament_groups());
}

/// The rounds of league `id`, and its divisions' clubs promoted and relegated.
fn league_rules(world: &World, id: &str) -> (u8, Vec<(u8, u8)>) {
    let league = world
        .leagues()
        .iter()
        .find(|league| league.record.id.as_str() == id)
        .expect("a league of the world");
    let exchanged = league.record.divisions.iter();
    (
        league.record.rounds.byte(),
        exchanged
            .map(|division| (division.promoted.byte(), division.relegated.byte()))
            .collect(),
    )
}

#[test]
fn three_leagues_are_corrected_unless_the_original_s_are_asked_for() {
    let fixed = world();
    let original = BugFixes::all() - BugFixes::LEAGUES;
    let original = World::with_fixes(&common::package(), original).expect("a valid world");
    let (israel, italy, scotland) = ("_israeliLeague", "_italianLeague", "_scottishLeague");
    assert_eq!(league_rules(&fixed, israel).0, 2);
    assert_eq!(league_rules(&original, israel).0, 3);
    assert_eq!(league_rules(&fixed, italy), (2, vec![(0, 3), (3, 0)]));
    assert_eq!(league_rules(&original, italy), (2, vec![(0, 4), (4, 0)]));
    assert_eq!(league_rules(&fixed, scotland).0, 3);
    assert_eq!(league_rules(&original, scotland).0, 4);
    assert_eq!(
        league_rules(&fixed, scotland).1,
        league_rules(&original, scotland).1
    );
    for (fixed, original) in fixed.leagues().iter().zip(original.leagues()) {
        let id = original.record.id.as_str();
        let corrected = [israel, italy, scotland].contains(&id);
        assert_eq!(fixed != original, corrected, "{id}");
    }
}
