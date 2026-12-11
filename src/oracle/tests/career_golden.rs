//! The golden careers (docs/PLAN.md M7 #10c, M8 #2; upstream tests/career_golden_careers.txt):
//! World 1996-97's careers of upstream's golden clubs on your copy of the game's data
//! (`OPENSWOS_GAME_DIR`: its team files, its European cups' first season's clubs, its foreign
//! players' pool), on ours and on upstream's, compared at every step. Skipped without the game.
//!
//! A career begins: each golden club's new career (`InitCareer`), its competitions, its
//! slots, its calendar, its markets and its save alike.
#![cfg(not(oracle_unavailable))]

#[path = "career_golden/career.rs"]
mod career;
mod career_harness;
#[path = "career_golden/day.rs"]
mod day;
#[path = "career_golden/national.rs"]
mod national;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use career::{Run, Went, golden_career};
use career_harness::told::Told;
use openswos_common::TeamFileNumber;
use openswos_core::career::auto_advance::Shown;
use openswos_core::career::autopilot::{Autopilot, HubAction, club_simulated, hub_action};
use openswos_core::career::career_start::user_tactics;
use openswos_core::career::job_offers::generate::TestNationalJob;
use openswos_core::career::match_day::{
    CupCommand, CupMenu, LeagueCommand, LeagueMenu, MenuDriver,
};
use openswos_core::career::national_data::NationalData;
use openswos_core::career::new_season::NewSeason;
use openswos_core::career::opening::OpeningData;
use openswos_core::career::options::GameOptions;
use openswos_core::career::params::CareerParams;
use openswos_core::career::session::{self, SessionError};
use openswos_core::career::state::{CareerState, Contests, CupPick, POOL_RECORD_LEN};
use openswos_core::career::trophies::Played as InPlay;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::start::Pitch;
use openswos_core::data::{CpuTactics, PresetTactics};
use openswos_core::sim::RECORD_LEN;
use openswos_core::world::{TableContent, World};
use openswos_game_style::Release;
use openswos_oracle::Oracle;
use openswos_oracle::career::{NationalSwitch, RosterOutcome};
use openswos_oracle::play::{DaySequence, MenuCommand, SeasonFlowCall};
use openswos_oracle::rng::RandState;
use openswos_rng::Generator;
use openswos_save_json_resource::SaveString;
use openswos_tac_resource::TeamTactics;
use openswos_tactics_json_resource::read_folder;
use openswos_test_utils::data::{find_ignoring_case, game_dir};
use openswos_test_utils::{require, tactics_path, world_1996_97_path};
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use season_harness::{
    FileClubs, Ours, Played, Setting, WORLD, compare, compare_career, no_adjust, play_continued,
    play_prepared,
};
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

/// A team file's count's bytes, before its records.
const TEAM_COUNT_LEN: usize = 2;

/// A team record's name (`teamName[17]` at 5).
const TEAM_NAME: std::ops::Range<usize> = 5..22;

/// The game's folder of its data files.
const DATA: &str = "DATA";

/// The foreign players' pool's file: the game's, and as upstream loads it (`LoadPoolplyrDat`).
const POOL: (&str, &str) = ("POOLPLYR.DAT", "data/poolplyr.dat");

/// Upstream's golden national coach's career (tests/career_golden_careers.txt `ENG-NATIONAL`,
/// `SWOS_TEST_NATIONAL_JOB`): the club whose manager his nation's job is offered.
const NATIONAL: (&str, &[u8]) = ("ENGLAND", b"ARSENAL");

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

/// The career prepared on ours for its start, as the command line's careers begin: a new
/// career's storage (as a process starts it), the game's options as it starts, the manager
/// named.
fn prepare(ours: &mut Ours<'_, '_>) {
    let mut fresh = CareerState::fresh();
    GameOptions::default().apply(&mut fresh.scalars);
    // The contests' copies' room upstream's (its reader gives as many lists as set); a career
    // begun makes them its templates.
    fresh.contests = std::mem::take(&mut ours.state.contests);
    ours.state = fresh;
    let scalars = &mut ours.state.scalars;
    // The second generator's scalars its own (the career's load writes them into upstream's).
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = ours.rng.secondary;
    (
        scalars.seed_2,
        scalars.rand_xor_index_2,
        scalars.rand_xor_key_2,
    ) = (seed, xor_index, xor_key);
    scalars.manager_name_buffer = SaveString(b"ALEX".to_vec());
    scalars.manager_surname_buffer = SaveString(b"BROWN".to_vec());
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
    let golden = Golden::of(&game);
    let mut oracle = Oracle::lock();
    let empty = empty_lists(&mut oracle);
    for (index, golden_club) in GOLDEN.into_iter().enumerate() {
        let club = club_of(&golden.files, golden_club);
        let setting = golden.setting(club, index, &empty);
        oracle.set_career_contests(&(empty.clone(), [0; 2], [CupPick::Empty.id(); 5]));
        let mut tactics = core_tactics(&oracle.compiled_tactics());
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(&mut oracle, &setting, prepare, |ours| {
            begin_on_ours(ours, &golden, (club, &mut tactics))
        });
        let id = format!(
            "{} {}",
            golden_club.0,
            String::from_utf8_lossy(golden_club.1)
        );
        let begun = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        oracle.set_loaded_files(golden.loaded.clone());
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

#[test]
fn a_new_career_s_storage_is_upstream_s_as_a_process_starts_it() {
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    let mut fresh = CareerState::fresh();
    // The contests' copies' room is upstream's (ours makes them its templates as a career begins).
    fresh.contests.team_lists = empty_lists(&mut oracle);
    career_harness::load(&mut oracle, &fields, &fresh).expect("the storage fits upstream's");
    let read = career_harness::read(&mut oracle, &fields).expect("the storage read");
    assert_eq!(read, fresh);
}

#[test]
fn the_session_s_tactics_are_upstream_s_as_the_game_starts_them() {
    let mut oracle = Oracle::lock();
    let presets = PresetTactics::new(read_folder(&tactics_path()).expect("the built-in tactics"))
        .expect("every preset");
    let ours = presets.session_table(Release::Amiga, CpuTactics::Normal);
    let mut theirs = core_tactics(&oracle.compiled_tactics());
    theirs.truncate(ours.len());
    // Upstream's start's `InitUserTactics` (a retired career's tactics begin them again).
    user_tactics(&mut theirs).expect("the user slots");
    assert_eq!(ours, theirs);
}

#[test]
fn the_world_s_national_teams_files_are_upstream_s() {
    let national = NationalData::of_world(&WORLD).expect("the national teams' data");
    for file in 0..=u8::MAX {
        assert_eq!(
            national.is_national_file(file),
            NATIONAL_FILES.contains(&file),
            "file {file:#04x}"
        );
    }
}

/// The divisions the world's outside-league test is checked over (past every league's).
const DIVISIONS_CHECKED: u8 = 8;

#[test]
fn a_club_outside_its_country_s_league_is_upstream_s() {
    let mut oracle = Oracle::lock();
    // The world's countries (upstream's table holds none past them) but a region's, whose
    // table upstream reads as no competition's (the national teams' files: no club's).
    let regions: Vec<TeamFileNumber> = WORLD
        .country_tables()
        .iter()
        .filter(|table| matches!(table.content, TableContent::Region(_)))
        .map(|table| table.number)
        .collect();
    let countries = WORLD
        .countries()
        .iter()
        .map(|country| country.number)
        .filter(|number| !regions.contains(number));
    for country in countries {
        for division in 0..DIVISIONS_CHECKED {
            assert_eq!(
                WORLD.outside_league(country, division),
                oracle.outside_league(country.0, division),
                "country {}, division {division}",
                country.0
            );
        }
    }
}

/// The golden careers whose first season is played as the career's last (Arsenal's, Wolves').
const RETIRING: usize = 2;

/// The seasons each golden career plays.
const SEASONS: usize = 3;

/// The match days a golden season plays at most (a season's calendar holds fewer).
const MOST_DAYS: usize = 200;

/// The match day a golden manager is sacked after, in the sacked season's test (every golden
/// club's league's season longer).
const SACKED_DAY: usize = 10;

/// What a golden career plays with: the game's team files, the world with its first season's
/// files and those files as upstream loads them (and the pool's), the pool's records, the
/// career's opening, the national teams' data, the national coach's test switch if on.
struct Golden {
    /// The game's team files.
    files: BTreeMap<u8, Vec<[u8; RECORD_LEN]>>,
    /// The world.
    world: World,
    /// The files upstream loads.
    loaded: Vec<(String, Vec<u8>)>,
    /// The pool's records.
    pool: Vec<[u8; POOL_RECORD_LEN]>,
    /// The career's opening.
    opening: OpeningData,
    /// The national teams' data.
    national: NationalData,
    /// The national coach's test switch (`SWOS_TEST_NATIONAL_JOB`), if on.
    national_job: Option<TestNationalJob>,
}

impl Golden {
    /// The game's data of folder `game`.
    fn of(game: &Path) -> Self {
        let data = data_dir(game);
        let files = team_files(&data);
        let (world, mut loaded) = first_season_world(&data);
        let pool_bytes =
            std::fs::read(find_ignoring_case(&data, POOL.0).expect("the pool")).expect("readable");
        let (pool, _) = pool_bytes.as_chunks::<POOL_RECORD_LEN>();
        let pool = pool.to_vec();
        loaded.push((POOL.1.to_owned(), pool_bytes));
        let opening = OpeningData::of_world(&world).expect("the career's opening");
        let national = NationalData::of_world(&world).expect("the national teams' data");
        Self {
            files,
            world,
            loaded,
            pool,
            opening,
            national,
            national_job: None,
        }
    }

    /// The setting of the career of `club`, case `index`.
    fn setting(&self, club: u16, index: usize, empty: &[Vec<u8>]) -> Setting {
        Setting {
            files: self
                .files
                .iter()
                .map(|(&number, records)| (number, FileClubs::Records(records.clone())))
                .collect(),
            index,
            club,
            contests: Contests {
                team_lists: empty.to_vec(),
                ..Contests::default()
            },
            adjust: no_adjust,
        }
    }
}

/// The oracle playing a career in lockstep: its competitions' pointers kept between the calls,
/// cleared again once done.
struct Lockstep<'o>(&'o mut Oracle);

impl<'o> Lockstep<'o> {
    /// `oracle` in lockstep.
    fn of(oracle: &'o mut Oracle) -> Self {
        oracle.keep_competition_pointers(true);
        Self(oracle)
    }
}

impl Drop for Lockstep<'_> {
    fn drop(&mut self) {
        self.0.keep_competition_pointers(false);
    }
}

impl std::ops::Deref for Lockstep<'_> {
    type Target = Oracle;

    fn deref(&self) -> &Oracle {
        self.0
    }
}

impl std::ops::DerefMut for Lockstep<'_> {
    fn deref_mut(&mut self) -> &mut Oracle {
        self.0
    }
}

/// The career's contests' copies' lists, each its length, empty (as a new career finds them).
fn empty_lists(oracle: &mut Oracle) -> Vec<Vec<u8>> {
    oracle
        .career_contest_list_lengths()
        .iter()
        .map(|len| vec![0; len.unwrap_or_default()])
        .collect()
}

/// The career of `club` begun on both sides (`InitCareer`), compared: ours after it and the
/// competitions it put in play.
fn begin(
    oracle: &mut Oracle,
    golden: &Golden,
    (setting, id): (&Setting, &str),
) -> (season_harness::Played, NewSeason) {
    let club = setting.club;
    let empty = setting.contests.team_lists.clone();
    oracle.set_career_contests(&(empty, [0; 2], [CupPick::Empty.id(); 5]));
    let mut tactics = core_tactics(&oracle.compiled_tactics());
    reset_primary(oracle);
    let (outcome, played) = play_prepared(oracle, setting, prepare, |ours| {
        begin_on_ours(ours, golden, (club, &mut tactics))
    });
    let begun = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
    oracle.set_loaded_files(golden.loaded.clone());
    let (advanced, _) = oracle
        .career_init(club, TICK)
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    oracle.set_loaded_files(Vec::new());
    compare(oracle, id, played.clone(), advanced);
    (played, begun)
}

/// Ours' career of `club` begun (`InitCareer`) through the session, its world `golden`'s, the
/// session's tactics `tactics`.
fn begin_on_ours(
    ours: &mut Ours<'_, '_>,
    golden: &Golden,
    (club, tactics): (u16, &mut [TeamTactics]),
) -> Result<NewSeason, SessionError> {
    let params = CareerParams::default();
    let (mut parts, files, _) = day::session_of(ours);
    let world = day::career_world(golden, &params, files);
    let opening = golden.opening.opening(club, TICK);
    session::begin(&mut parts, &world, (&opening, tactics))
}

#[test]
fn a_golden_career_s_seasons_are_upstream_s() {
    let game = require!(game_dir());
    let golden = Golden::of(&game);
    let mut oracle = Oracle::lock();
    let mut oracle = Lockstep::of(&mut oracle);
    let empty = empty_lists(&mut oracle);
    let run = Run {
        sack: None,
        seasons: SEASONS,
        retiring: false,
        national: false,
    };
    for (index, golden_club) in GOLDEN.into_iter().enumerate() {
        let went = golden_career(&mut oracle, &golden, (golden_club, index), (&empty, &run));
        assert_eq!(went.seasons, SEASONS, "{golden_club:?}: its seasons ended");
    }
}

#[test]
fn a_sacked_golden_manager_s_season_is_upstream_s() {
    let game = require!(game_dir());
    let golden = Golden::of(&game);
    let mut oracle = Oracle::lock();
    let mut oracle = Lockstep::of(&mut oracle);
    let empty = empty_lists(&mut oracle);
    let run = Run {
        sack: Some(SACKED_DAY),
        seasons: 1,
        retiring: false,
        national: false,
    };
    for (index, golden_club) in GOLDEN.into_iter().enumerate() {
        let went = golden_career(&mut oracle, &golden, (golden_club, index), (&empty, &run));
        assert_eq!(
            went,
            Went {
                seasons: 1,
                sackings: 1,
                retired: false,
                national: false,
            },
            "{golden_club:?}: sacked on day {SACKED_DAY}, the season ended"
        );
    }
}

#[test]
fn a_golden_manager_retires_after_the_career_s_last_season_as_upstream_s() {
    let game = require!(game_dir());
    let golden = Golden::of(&game);
    let mut oracle = Oracle::lock();
    let mut oracle = Lockstep::of(&mut oracle);
    let empty = empty_lists(&mut oracle);
    let run = Run {
        sack: None,
        seasons: 1,
        retiring: true,
        national: false,
    };
    // Two clubs: a league's and a league of play-offs'.
    for (index, golden_club) in GOLDEN.into_iter().enumerate().take(RETIRING) {
        let went = golden_career(&mut oracle, &golden, (golden_club, index), (&empty, &run));
        assert!(went.retired, "{golden_club:?}: retired");
    }
}

#[test]
fn the_golden_national_coach_s_career_is_upstream_s() {
    let game = require!(game_dir());
    let mut golden = Golden::of(&game);
    golden.national_job = Some(TestNationalJob::default());
    let mut oracle = Oracle::lock();
    let mut oracle = Lockstep::of(&mut oracle);
    oracle.set_national_switch(NationalSwitch::Waiting);
    let empty = empty_lists(&mut oracle);
    let run = Run {
        sack: None,
        seasons: SEASONS,
        retiring: false,
        national: true,
    };
    let went = golden_career(&mut oracle, &golden, (NATIONAL, 0), (&empty, &run));
    assert_eq!(
        went,
        Went {
            seasons: SEASONS,
            sackings: 0,
            retired: false,
            national: true,
        },
        "{NATIONAL:?}: his nation's coach from the second season, its seasons ended"
    );
}
