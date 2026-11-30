//! The golden careers (docs/PLAN.md M7 #10c, M8 #2; upstream tests/career_golden_careers.txt):
//! World 1996-97's careers of upstream's golden clubs on your copy of the game's data
//! (`OPENSWOS_GAME_DIR`: its team files, its European cups' first season's clubs, its foreign
//! players' pool), on ours and on upstream's, compared at every step. Skipped without the game.
//!
//! A career begins: each golden club's new career (`InitCareer`), its competitions, its
//! slots, its calendar, its markets and its save alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use openswos_career_save_resource::SeasonInformation;
use openswos_core::career::european_entries::TMD_POOL;
use openswos_core::career::finances::NoWorldMoney;
use openswos_core::career::init_career::{NoCareerComponents, init_career};
use openswos_core::career::national::NationalTeam;
use openswos_core::career::new_season::{NewSeasonWorld, NoNewSeasonComponents};
use openswos_core::career::opening::OpeningData;
use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::NoWorldSquad;
use openswos_core::career::season_start::StartPlay;
use openswos_core::career::selection::SELECTED_TEAMS;
use openswos_core::career::slots::CareerSlot;
use openswos_core::career::state::{
    Contests, CupPick, MARKET_PLAYER_LEN, ORIGINAL_FOREIGN_POOL, POOL_RECORD_LEN,
};
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::start::Pitch;
use openswos_core::sim::RECORD_LEN;
use openswos_core::world::World;
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_rng::Generator;
use openswos_save_json_resource::SaveString;
use openswos_test_utils::data::{find_ignoring_case, game_dir};
use openswos_test_utils::{require, world_1996_97_path};
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use season_harness::{FileClubs, Ours, Setting, WORLD, compare, no_adjust, play_prepared};
use sim_setup::core_tactics;

/// Upstream's golden careers of World 1996-97 (tests/career_golden_careers.txt): each club's
/// country and the label upstream's picker finds it by (its name, or the first starting so).
const GOLDEN: [(&str, &[u8]); 7] = [
    ("ENGLAND", b"ARSENAL"),
    ("ENGLAND", b"WOLVERHAMPTON W."),
    ("ITALY", b"JUVENTUS"),
    ("GERMANY", b"BAYERN"),
    ("SPAIN", b"BARCELONA"),
    ("SCOTLAND", b"CELTIC"),
    ("BRAZIL", b"FLAMENGO"),
];

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// The arrays' bytes upstream holds: the unavailable players' list, their lookup, the
/// competitions' last matches, the calendar.
const UNAVAILABLE_LIST: usize = 16;

/// See [`UNAVAILABLE_LIST`].
const UNAVAILABLE_LOOKUP: usize = 80;

/// See [`UNAVAILABLE_LIST`].
const LAST_MATCHES: usize = 256;

/// See [`UNAVAILABLE_LIST`].
const KEY_CACHE: usize = 8192;

/// The club's line-up's places; the training match's saved tactics' bytes.
const LINE_UP: usize = 32;

/// See [`LINE_UP`].
const SAVED_TACTICS: usize = 2;

/// A team file's count's bytes, before its records.
const TEAM_COUNT_LEN: usize = 2;

/// A team record's name (`teamName[17]` at 5).
const TEAM_NAME: std::ops::Range<usize> = 5..22;

/// The game's folder of its data files.
const DATA: &str = "DATA";

/// The foreign players' pool's file: the game's, and as upstream loads it (`LoadPoolplyrDat`).
const POOL: (&str, &str) = ("POOLPLYR.DAT", "data/poolplyr.dat");

/// The national teams' files (upstream 0x50 to 0x55).
const NATIONAL_FILES: std::ops::RangeInclusive<u8> = 0x50..=0x55;

/// A `WORLD.ini` for the committed package (its fingerprint not read here).
const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

/// A career's tick of the golden careers (upstream's autopilot pins its clock; any tick
/// compares alike).
const TICK: u16 = 0x1996;

/// The game's data folder.
fn data_dir(game: &Path) -> PathBuf {
    find_ignoring_case(game, DATA).expect("the game's data folder")
}

/// Every country's team file of the game, by its number.
fn team_files(data: &Path) -> BTreeMap<u8, Vec<[u8; RECORD_LEN]>> {
    WORLD
        .countries()
        .iter()
        .filter(|country| country.roster.is_some())
        .map(|country| {
            let name = format!("TEAM.{:03}", country.number.0);
            let path =
                find_ignoring_case(data, &name).unwrap_or_else(|_| panic!("the game has {name}"));
            let bytes = std::fs::read(path).expect("readable");
            let (records, _) = bytes[TEAM_COUNT_LEN..].as_chunks::<RECORD_LEN>();
            (country.number.0, records.to_vec())
        })
        .collect()
}

/// The world of the committed package with the game's first season's files (`teams/*.TMD`, as
/// the assembled package holds them), and each file as upstream loads it.
fn first_season_world(data: &Path) -> (World, Vec<(String, Vec<u8>)>) {
    let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    files
        .insert("WORLD.ini", WORLD_INI.as_bytes().to_vec())
        .expect("a safe path");
    let mut loaded = Vec::new();
    for first in WORLD
        .first_season_files()
        .expect("its first season's files")
    {
        let path = find_ignoring_case(data, &first.file).expect("the game's first season file");
        let bytes = std::fs::read(path).expect("readable");
        files
            .insert(&format!("teams/{}", first.file), bytes.clone())
            .expect("a safe path");
        loaded.push((format!("data/{}", first.file.to_ascii_lowercase()), bytes));
    }
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    let world = World::from_package(&opened.package).expect("a valid world");
    (world, loaded)
}

/// The number of `country`'s club `label` (its name, or the first starting so).
fn club_of(files: &BTreeMap<u8, Vec<[u8; RECORD_LEN]>>, (country, label): (&str, &[u8])) -> u16 {
    let number = WORLD
        .countries()
        .iter()
        .find(|entry| entry.name == country)
        .unwrap_or_else(|| panic!("{country}: a country"))
        .number;
    let records = &files[&number.0];
    let name = |record: &[u8; RECORD_LEN]| {
        let field = &record[TEAM_NAME];
        let end = field
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(field.len());
        field[..end].to_vec()
    };
    let record = records
        .iter()
        .find(|record| name(record) == label)
        .or_else(|| {
            records
                .iter()
                .find(|record| name(record).starts_with(label))
        })
        .unwrap_or_else(|| panic!("{country}: no club {}", String::from_utf8_lossy(label)));
    u16::from_be_bytes([record[0], record[1]])
}

/// The career prepared on ours for its start.
fn prepare(ours: &mut Ours<'_, '_>) {
    ours.state.seasons = vec![SeasonInformation::default(); ROWS];
    ours.state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL];
    ours.state.teams.selected = vec![[0; RECORD_LEN]; SELECTED_TEAMS];
    ours.state.teams.parked.records = vec![[0; RECORD_LEN]; SELECTED_TEAMS];
    ours.state.teams.file = None;
    ours.state.markets.foreign_pool = vec![[0; MARKET_PLAYER_LEN]; ORIGINAL_FOREIGN_POOL];
    let scalars = &mut ours.state.scalars;
    scalars.board_confidence_history = vec![0; 4];
    scalars.career_unavailable_player_list = vec![0; UNAVAILABLE_LIST];
    scalars.career_unavailable_player_lookup_table = vec![0; UNAVAILABLE_LOOKUP];
    scalars.career_last_match_index_by_competition_slot = vec![0; LAST_MATCHES];
    scalars.removed_player_stat_accum = vec![0];
    scalars.team_selection_key_cache = vec![0; KEY_CACHE];
    scalars.player_positions = (0..32).collect();
    scalars.training_match_saved_players = (0..32).collect();
    scalars.training_match_saved_shirt_nums = (1..=32).collect();
    scalars.training_match_saved_tactics = vec![0; SAVED_TACTICS];
    scalars.weekly_wage_by_player_index = vec![0; LINE_UP];
    scalars.player_form_modifiers = vec![0; LINE_UP];
    scalars.manager_name_buffer = SaveString(b"ALEX".to_vec());
    scalars.manager_surname_buffer = SaveString(b"BROWN".to_vec());
    for slot in [
        CareerSlot::Primary,
        CareerSlot::Secondary,
        CareerSlot::Tertiary,
        CareerSlot::EuroCups,
        CareerSlot::Diy,
    ] {
        slot.store(&mut ours.state, &SlotBuffer::from_image(&[0; SLOT_LEN]));
    }
}

/// Upstream's first generator as ours starts (the harness sets the second).
fn reset_primary(oracle: &mut Oracle) {
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = Generator::default();
    oracle.set_rand_state(RandState {
        seed,
        xor_index,
        xor_key,
    });
}

#[test]
fn the_golden_careers_begin_as_upstream_s() {
    let game = require!(game_dir());
    let data = data_dir(&game);
    let files = team_files(&data);
    let (world, mut loaded) = first_season_world(&data);
    let pool_bytes = std::fs::read(find_ignoring_case(&data, POOL.0).expect("the game's pool"))
        .expect("readable");
    let (pool, _) = pool_bytes.as_chunks::<POOL_RECORD_LEN>();
    loaded.push((POOL.1.to_owned(), pool_bytes.clone()));
    let opening = OpeningData::of_world(&world).expect("the career's opening");
    let mut oracle = Oracle::lock();
    let (records, (_, counted), _) = oracle.national_jobs();
    let national: Vec<NationalTeam> = records
        .into_iter()
        .take(usize::from(counted))
        .map(|(team, nationality, club_file, skill)| NationalTeam {
            team,
            nationality,
            club_file,
            skill,
        })
        .collect();
    let lengths = oracle.career_contest_list_lengths();
    let empty: Vec<Vec<u8>> = lengths
        .iter()
        .map(|len| vec![0; len.unwrap_or_default()])
        .collect();
    for (index, golden) in GOLDEN.into_iter().enumerate() {
        let club = club_of(&files, golden);
        let setting = Setting {
            files: files
                .iter()
                .map(|(&number, records)| (number, FileClubs::Records(records.clone())))
                .collect(),
            index,
            club,
            contests: Contests {
                team_lists: empty.clone(),
                ..Contests::default()
            },
            adjust: no_adjust,
        };
        oracle.set_career_contests(&(empty.clone(), [0; 2], [CupPick::Empty.id(); 5]));
        let mut tactics = core_tactics(&oracle.compiled_tactics());
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(&mut oracle, &setting, prepare, |ours| {
            let params = CareerParams::default();
            let new_season = NewSeasonWorld {
                world: &world,
                params: &params,
                pitch: Pitch::Seasonal,
                national: |country: u8| NATIONAL_FILES.contains(&country),
                national_teams: &national,
                national_tables: None,
                pool,
                splits: world.splits(),
            };
            let none = |_: &RunningCompetition| false;
            let mut play = StartPlay {
                play: &mut *ours.play,
                cups: &[],
                friendly: &none,
            };
            init_career(
                &mut ours.state,
                (&mut ours.competition, &mut ours.tournament),
                (&new_season, &opening.opening(club, TICK), &mut tactics),
                (&mut play, &mut NoWorldSquad, &mut NoWorldMoney),
                (&mut NoNewSeasonComponents, &mut NoCareerComponents),
                &mut ours.rng,
            )
        });
        let id = format!("{} {}", golden.0, String::from_utf8_lossy(golden.1));
        let begun = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        oracle.set_loaded_files(loaded.clone());
        let (advanced, shown) = oracle
            .career_init(club, TICK)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        oracle.set_loaded_files(Vec::new());
        assert_eq!(
            shown,
            vec![(begun.message.code(), Vec::new())],
            "{id}: the chairman's message"
        );
        let primary = played.rng.primary;
        compare(&mut oracle, &id, played, advanced);
        assert_eq!(
            oracle.rand_state(),
            RandState {
                seed: primary.seed,
                xor_index: primary.xor_index,
                xor_key: primary.xor_key,
            },
            "{id}: the first generator"
        );
    }
}
