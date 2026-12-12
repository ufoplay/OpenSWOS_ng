//! A small valid world and its game data, for the tests: three countries (one listed twice),
//! two leagues linked to a play-off and a block, cups with seeds, a tournament, two
//! qualifying groups, two blocks, a career index, four competition tables and a tier of
//! UEFA Cup berths. The teams and the pool come from `assets/`, the tactics are the
//! game's (`data/tactics/`).

use std::collections::BTreeMap;

use openswos_common::{Importer, TeamFileNumber, TeamId, TeamOrdinal};
use openswos_competitions_json_resource::CompetitionsJsonFormat;
use openswos_competitions_json_resource::Continent;
use openswos_competitions_json_resource::SymbolId;
use openswos_poolplyr_resource::{PoolFile, PoolFileFormat};
use openswos_tac_resource::TeamTactics;
use openswos_tactics_json_resource::{PresetFile, read_folder};
use openswos_team_json_resource::{
    EntryIds, TeamJsonDocument, TeamJsonFile, TrailingNewline, WORLD_1996_97_TAG,
    WORLD_PACKAGE_INDENT, WORLD_PACKAGE_NON_ASCII,
};
use openswos_team_resource::{TeamFile, TeamFileFormat};
use openswos_test_utils::{assets_path, tactics_path};
use openswos_world_package_resource::{WorldIdentity, WorldPackage, WorldTag};
use openswos_world_rules_resource::{
    Calendar, CompetitionClasses, CompetitionSchedule, CountryDetail, CountryDetails, Draws,
    Fixtures, NationalCup as RulesNationalCup, NationalCups, REGION_WEIGHTS, RegionWeights, Rules,
    Schedule, Season, SeasonEnd, Strings, TeamFiles, TrophyClasses,
};

use crate::CupRef;
use openswos_competition::national_cups::{CupSlot, NationalCup};

/// Albania's number.
pub const ALBANIA: TeamFileNumber = TeamFileNumber(0);

/// England's number.
pub const ENGLAND: TeamFileNumber = TeamFileNumber(8);

/// The competition files, by name.
const FILES: [(&str, &str); 10] = [
    (
        "countries.json",
        r#"{"type": "countries", "count": 4, "countries": [
            {"number": 8, "name": "ENGLAND", "define": "CN_ENGLAND", "team_file": "teams/ENGLAND.json"},
            {"number": 0, "name": "ALBANIA", "define": "CN_ALBANIA", "team_file": "teams/ALBANIA.json"},
            {"number": 8, "name": "ENGLAND", "define": "CN_ENGLAND", "team_file": "teams/ENGLAND.json"},
            {"number": 80, "name": "EUROPE", "define": "CN_EUROPE", "team_file": null}]}"#,
    ),
    (
        "leagues.json",
        r#"{"type": "competition_leagues", "count": 2, "leagues": [
            {"id": "_albanianLeague", "comp": {"comp_id": 37, "type": 0, "team_number": 0, "begin_month": 64, "end_month": 32, "name_table_offset": 0, "reserved": 0, "team_list_offset": 0, "seed_reorder_flag": 0},
             "divisions_count": 1, "rounds": 2, "points_for_win": 3, "substitutes": 3, "max_subs": 5,
             "divisions": [{"teams": 2, "promoted": 0, "promoted_po": 0, "relegated": 0, "relegated_po": 0, "qualifier_link_offset": 0}],
             "reserved1": 0, "name": []},
            {"id": "_englishLeague", "comp": {"comp_id": 44, "type": 0, "team_number": 8, "begin_month": 64, "end_month": 32, "name_table_offset": 0, "reserved": 0, "team_list_offset": 0, "seed_reorder_flag": 0},
             "divisions_count": 1, "rounds": 2, "points_for_win": 3, "substitutes": 3, "max_subs": 5,
             "divisions": [{"teams": 1, "promoted": 0, "promoted_po": 0, "relegated": 0, "relegated_po": 0, "qualifier_link_offset": 0}],
             "reserved1": 0, "name": [], "playoff_links": ["_div1Playoffs", "_englishLeagues1", null]}]}"#,
    ),
    (
        "cups.json",
        r#"{"type": "competition_cups", "count": 3, "competitions": [
            {"id": "_albanianCup", "type": "cup", "comp": {"comp_id": 109, "type": 1, "team_number": 0, "begin_month": 88, "end_month": 32, "name_table_offset": 0, "reserved": 0, "team_list_offset": 0, "seed_reorder_flag": 0},
             "num_rounds_override": 0, "teams": 2, "away_goals_mode": 1, "substitutes": 3, "points_for_win": 5, "round_string_base": 1,
             "round_rule_flags": [{"legs": 1, "extra_time": 1, "penalties": 1}], "name": [], "team_seed_list": []},
            {"id": "_cupWinnersCup", "type": "cup", "comp": {"comp_id": 1, "type": 1, "team_number": -1, "begin_month": 64, "end_month": 32, "name_table_offset": 15, "reserved": 0, "team_list_offset": 21, "seed_reorder_flag": 1},
             "num_rounds_override": 0, "teams": 2, "away_goals_mode": 1, "substitutes": 3, "points_for_win": 5, "round_string_base": 1,
             "round_rule_flags": [{"legs": 2, "extra_time": 1, "penalties": 1}], "name": ["_aEuropeanCupWin", "_aEuroCwCup"],
             "team_seed_list": [{"country": "CN_ENGLAND", "ordinal": 0, "team": null}, {"country": 0, "ordinal": 1, "team": null}]},
            {"id": "_friendly", "type": "cup", "comp": {"comp_id": 5, "type": 0, "team_number": -1, "begin_month": 0, "end_month": 0, "name_table_offset": 15, "reserved": 0, "team_list_offset": 21, "seed_reorder_flag": 0},
             "num_rounds_override": 0, "teams": 2, "away_goals_mode": 1, "substitutes": 3, "points_for_win": 3, "round_string_base": 0,
             "round_rule_flags": [{"legs": 0, "extra_time": 0, "penalties": 0}], "name": [], "team_seed_list": []}]}"#,
    ),
    (
        "tournaments.json",
        r#"{"type": "competition_tournaments", "count": 1, "competitions": [
            {"id": "_euroCup", "type": "tournament", "comp": {"comp_id": 0, "type": 2, "team_number": -1, "begin_month": 64, "end_month": 32, "name_table_offset": 35, "reserved": 0, "team_list_offset": 41, "seed_reorder_flag": 1},
             "seeding_type": 1, "menu_state": 1, "play_each_team": 2, "away_goals_mode": 3, "substitutes": 3, "points_for_win": 5, "round_string_base": 4,
             "rounds": [{"team_count": 2, "group_count": 0, "team_group_count": 2}], "header_reserved": 0,
             "round_rule_flags": [{"legs": 2, "extra_time": 1, "penalties": 1}], "name": ["_aEuropeanChampi_1", "_aEuropeanCup"],
             "team_seed_list": [{"country": "CN_ALBANIA", "ordinal": 0, "team": "TIRANA"}]}]}"#,
    ),
    (
        "playoffs.json",
        r#"{"type": "playoffs", "count": 1, "playoffs": [
            {"id": "_div1Playoffs", "comp": {"comp_id": 47, "type": 1, "team_number": 8, "begin_month": -128, "end_month": -124, "name_table_offset": 11, "reserved": 1, "team_list_offset": 17, "seed_reorder_flag": 1},
             "num_rounds_override": 0, "teams": 4, "away_goals_mode": 1, "substitutes": 3, "max_subs": 3, "round_string_base": 1,
             "round_rule_flags": [{"legs": 2, "extra_time": 1, "penalties": 1}], "name": ["_aDiv1Playoffs", "_aPlayoffs"]}]}"#,
    ),
    (
        "qualifying.json",
        r#"{"type": "qualifying_groups", "count": 2, "groups": [
            {"id": "_europeTable", "comp_cup": [252, "_euroCup", "_cupWinnersCup", -1], "countries": [0, 8, 255, 99]},
            {"id": "_customsTable", "comp_cup": [-2, -1], "countries": []}]}"#,
    ),
    (
        "league_blocks.json",
        r#"{"type": "league_blocks", "count": 2, "groups": [
            {"id": "_englishLeagues1", "leagues": [{"league": "_englishLeague", "link_params": [0, 0, 0, 1]}, {"league": null, "link_params": []}],
             "playoffs": "_div1Playoffs", "next_group": "_englishLeagues2", "qualifier_index_pairs": [0, 4, -1]},
            {"id": "_englishLeagues2", "leagues": [{"league": "_englishLeague", "link_params": [0]}], "next_group": null}]}"#,
    ),
    (
        "career.json",
        r#"{"type": "career_index", "count": 3, "contests": [
            {"competition": "_euroCup", "competition_copy": "_euroCupCopy"},
            {"competition": "_friendly", "competition_copy": "_friendlyCopy"},
            {"competition": null, "competition_copy": null}]}"#,
    ),
    (
        "country_competitions.json",
        r#"{"type": "country_competitions", "count": 4, "countries": [
            {"number": 0, "name": "ALBANIA", "table": "_albaniaTable", "leagues": ["_albanianLeague"], "cups": ["_albanianCup"]},
            {"number": 8, "name": "ENGLAND", "table": "_englandTable", "leagues": ["_englishLeague"]},
            {"number": 80, "name": "EUROPE", "table": "_europeTable"},
            {"number": 72, "name": "CUSTOM", "table": "_customsTable"}]}"#,
    ),
    (
        "seed_buckets.json",
        r#"{"type": "seed_buckets", "_comment": "test", "euro_cup_qual_seed_buckets": [
            {"tier": "bucket2", "size": 2, "allocation": [{"country": "ENGLAND", "number": 8, "berths": 1}, {"country": "ALBANIA", "number": 0, "berths": 1}]}]}"#,
    ),
];

/// The small world's package, without rosters.
#[must_use]
pub fn package() -> WorldPackage {
    package_with(&[])
}

/// The small world's package with `changes` made to its files' text: each `(file, from,
/// to)` replaces the first `from` in `file`, which must hold it.
#[must_use]
pub fn package_with(changes: &[(&str, &str, &str)]) -> WorldPackage {
    let competitions = FILES
        .iter()
        .map(|(name, text)| {
            let text = changes.iter().filter(|(file, _, _)| file == name).fold(
                (*text).to_owned(),
                |text, (_, from, to)| {
                    assert!(text.contains(from), "{name} has no {from}");
                    text.replacen(from, to, 1)
                },
            );
            let document = CompetitionsJsonFormat::import(text.as_bytes())
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            ((*name).to_owned(), document)
        })
        .collect();
    WorldPackage {
        identity: WorldIdentity {
            comments: Vec::new(),
            tag: WorldTag("9697".to_owned()),
            name: "World 1996-97".to_owned(),
            other: Vec::new(),
        },
        manifest: None,
        teams: BTreeMap::new(),
        competitions,
        national_teams: None,
        bteams: None,
        stadiums: None,
        career_params: None,
        rules: rules(),
        pool: None,
        first_season: BTreeMap::new(),
    }
}

/// Europe's number: a region, with a table of its own.
pub const EUROPE: TeamFileNumber = TeamFileNumber(80);

/// The first year of the small world's seasons.
pub const FIRST_YEAR: u16 = 1996;

/// Each team file's first global team number: ten numbers a file.
pub(crate) const NUMBERS_A_FILE: u16 = 10;

/// The small world's round robins, no world's: 2 clubs the away club first (the sizes it
/// plays: Albania's league, the friendly), 3 clubs in real rounds; its friendly plays its own
/// 2 clubs' the home club first. Odd-sized tournament groups refused.
/// The package with a world's cup: the cup winners' cup, Albania's league cup of its first two
/// listed clubs (one tie) from its first division.
#[must_use]
pub fn package_of_cups() -> WorldPackage {
    let mut package = package();
    package.rules.national_cups = Some(NationalCups {
        cups: vec![RulesNationalCup {
            id: "_cupWinnersCup".to_owned(),
            country: 0,
            slot: 2,
            clubs: 2,
            ties: 1,
            europe: false,
            rounds: 2,
            flips: vec![0],
            quotas: vec![[0, 2, 0]],
            order1: None,
            numbered_from: None,
        }],
    });
    package
}

/// A world's cup of `clubs` clubs in a bracket of `bracket`: England's, of no real list, levels
/// nor draws of its own.
#[must_use]
pub fn national_cup(clubs: u8, bracket: u8) -> NationalCup {
    NationalCup {
        cup: CupRef(0),
        comp_id: 0,
        bracket,
        real: Vec::new(),
        country: ENGLAND,
        slot: CupSlot::National,
        clubs,
        ties: 0,
        europe: false,
        rounds: 0,
        flips: Vec::new(),
        quotas: Vec::new(),
        order1: None,
        numbered_from: None,
    }
}

/// The world's fixtures: each round robin of its leagues and its groups.
#[must_use]
pub fn fixtures() -> Fixtures {
    let schedule = |teams: u8, pairs: Vec<[u8; 2]>| Schedule {
        teams,
        rounds: true,
        pairs,
    };
    Fixtures {
        odd_tournament_groups: false,
        schedules: vec![
            schedule(2, vec![[1, 0]]),
            schedule(3, vec![[1, 2], [0, 1], [2, 0]]),
        ],
        competition_schedules: vec![CompetitionSchedule {
            competitions: vec![SymbolId("_friendly".to_owned())],
            schedule: schedule(2, vec![[0, 1]]),
        }],
    }
}

/// The small world's texts: its records' symbols, a reset name and three division names.
pub fn strings() -> Strings {
    let symbols = [
        ("_aCup_0", "CUP"),
        ("_aDiv1Playoffs", "DIVISION 1 PLAY-OFFS"),
        ("_aDiyCup", "DIY CUP"),
        ("_aDiyLeague", "DIY LEAGUE"),
        ("_aDiyTournament", "DIY TOURNAMENT"),
        ("_aDivision1", "DIVISION 1"),
        ("_aEuroCwCup", "EURO CW CUP"),
        ("_aEuropeanChampi_1", "EUROPEAN CHAMPIONS' CUP"),
        ("_aEuropeanCup", "EUROPEAN CUP"),
        ("_aEuropeanCupWin", "EUROPEAN CUP WINNERS' CUP"),
        ("_aLeague_1", "LEAGUE"),
        ("_aPlayoffs", "PLAY-OFFS"),
    ];
    Strings {
        symbols: symbols
            .into_iter()
            .map(|(symbol, text)| (symbol.to_owned(), text.to_owned()))
            .collect(),
        league_reset_name: "_aDiyLeague".to_owned(),
        cup_reset_name: "_aDiyCup".to_owned(),
        tournament_reset_name: "_aDiyTournament".to_owned(),
        division_names: ["PREMIER DIVISION", "_aDivision1", "DIVISION 2"]
            .map(str::to_owned)
            .to_vec(),
        cup_name: "_aCup_0".to_owned(),
        tournament_name: "_aLeague_1".to_owned(),
        cup_round_names: [
            "FIRST ROUND",
            "SECOND ROUND",
            "QUARTER-FINAL",
            "SEMI-FINAL",
            "FINAL",
        ]
        .map(str::to_owned)
        .to_vec(),
    }
}

/// The small world's classes: the friendly's career copy a national teams' competition, the
/// European Cup and the friendly, each from its record and its copy, the continental track's.
#[must_use]
pub fn competition_classes() -> CompetitionClasses {
    let ids = |ids: &[&str]| ids.iter().map(|&id| SymbolId(id.to_owned())).collect();
    CompetitionClasses {
        national_teams: ids(&["_friendlyCopy"]),
        continental: ids(&["_euroCup", "_euroCupCopy", "_friendly", "_friendlyCopy"]),
        promotion_play_offs: Vec::new(),
        advanced_from: Vec::new(),
        appended_contests: Vec::new(),
        trophies: TrophyClasses::default(),
    }
}

/// The small world's rules: its calendar, its countries' continents and adjectives, ten global
/// numbers a team file, its season ending through England then Albania, its fixture
/// behaviours, its texts and its classes; no own draw.
#[must_use]
pub fn rules() -> Rules {
    let detail = |number: TeamFileNumber, adjective: &str| CountryDetail {
        number,
        continent: Continent::Europe,
        adjective: adjective.to_owned(),
    };
    Rules {
        calendar: Some(Calendar {
            first_year: FIRST_YEAR,
        }),
        country_details: Some(CountryDetails {
            countries: vec![
                detail(ALBANIA, "ALBANIAN"),
                detail(ENGLAND, "ENGLISH"),
                detail(EUROPE, "EUROPEAN"),
            ],
        }),
        team_files: Some(TeamFiles {
            bases: (0..crate::TEAM_FILES)
                .map(|file| u16::try_from(file).expect("under 256") * NUMBERS_A_FILE)
                .collect(),
            second_files: Vec::new(),
            squad_numbers: false,
            national_files: false,
            todays_names: None,
            guest_files: Vec::new(),
        }),
        season: Some(Season {
            end: SeasonEnd {
                countries: vec![ENGLAND, ALBANIA],
                own_country_first: true,
                copa: None,
                european: None,
                championship: None,
                world_cup: None,
            },
        }),
        fixtures: Some(fixtures()),
        strings: Some(strings()),
        competition_classes: Some(competition_classes()),
        draws: Some(Draws {
            own_draws: Vec::new(),
            region_weights: RegionWeights {
                cup: [0; REGION_WEIGHTS],
                tournament: [0; REGION_WEIGHTS],
            },
        }),
        league_splits: None,
        league_playoffs: None,
        league_groups: None,
        team_pools: None,
        league_phases: None,
        national_cups: None,
        uefa_seeds: None,
        national_seasons: None,
        europe: None,
        match_rules: None,
        finance: None,
        benches: None,
        simulated_cups: None,
        super_cups: None,
        state_championships: None,
        continental_cups: None,
        european_knockouts: None,
        national_competitions: None,
        cup_clubs: None,
        transfer_market: None,
        corrections: None,
    }
}

/// `count` teams of the PC game's `TEAM.085` (four), renumbered as `country`'s.
#[must_use]
pub fn teams_of(country: TeamFileNumber, count: usize) -> TeamFile {
    let bytes = std::fs::read(assets_path().join("TEAM/TEAM.085")).expect("the fixture");
    let mut file = TeamFileFormat::import(&bytes).expect("a team file");
    file.teams.truncate(count);
    for (ordinal, team) in (0u8..).zip(&mut file.teams) {
        team.id = TeamId {
            file: country,
            ordinal: TeamOrdinal(ordinal),
        };
    }
    file
}

/// A roster as World 1996-97's are made: derived ids and checksums.
#[must_use]
pub fn roster(file: &TeamFile, name: &str) -> TeamJsonDocument {
    TeamJsonDocument {
        file: TeamJsonFile::from_team_file(file, Some(name), |team| {
            EntryIds::derived(WORLD_1996_97_TAG, team)
        }),
        indent: WORLD_PACKAGE_INDENT,
        non_ascii: WORLD_PACKAGE_NON_ASCII,
        trailing_newline: TrailingNewline::Present,
    }
}

/// The small world's rosters: Albania's two teams, England's one, Europe none.
#[must_use]
pub fn teams() -> BTreeMap<String, TeamJsonDocument> {
    BTreeMap::from([
        (
            "ALBANIA.json".to_owned(),
            roster(&teams_of(ALBANIA, 2), "ALBANIA"),
        ),
        (
            "ENGLAND.json".to_owned(),
            roster(&teams_of(ENGLAND, 1), "ENGLAND"),
        ),
    ])
}

/// A pool of one player: the fourth of Albania's second team.
#[must_use]
pub fn pool() -> PoolFile {
    let bytes = std::fs::read(assets_path().join("POOLPLYR/POOLPLYR.DAT")).expect("the fixture");
    let mut pool = PoolFileFormat::import(&bytes).expect("a pool");
    pool.players.truncate(1);
    for player in &mut pool.players {
        player.team = TeamId {
            file: ALBANIA,
            ordinal: TeamOrdinal(1),
        };
        player.player_ordinal = 3;
    }
    pool
}

/// The built-in tactics (`data/tactics/`).
#[must_use]
pub fn tactics() -> BTreeMap<PresetFile, TeamTactics> {
    read_folder(&tactics_path()).expect("the built-in tactics")
}
