//! The golden careers' harness (docs/PLAN.md M7 #10c, M8 #2; upstream
//! tests/career_golden_careers.txt): a golden club's career on ours and on upstream's, begun
//! (`InitCareer`), then played step by step from the hubs in lockstep ([`career`]), compared at
//! every step. Its world World 1996-97's on your copy of the game's data, or a world's completed
//! package (upstream's in that world's baked install: `Oracle::lock_installed`).
#![allow(dead_code)]

pub mod career;
pub mod day;
pub mod national;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::career_harness;
use crate::season_harness::{
    self, FileClubs, Ours, Played, Setting, WORLD, compare_career_in, compare_in, no_adjust,
    play_continued_in, play_prepared_in,
};
use crate::sim_setup::core_tactics;
use career_harness::told::Told;
use openswos_common::BugFixes;
use openswos_core::career::auto_advance::Shown;
use openswos_core::career::autopilot::{Autopilot, HubAction, club_simulated, hub_action};
use openswos_core::career::game_files::GameFiles;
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
use openswos_core::career::state::{CareerState, CupPick, POOL_RECORD_LEN};
use openswos_core::career::team_file::TeamFiles;
use openswos_core::career::trophies::Played as InPlay;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::start::Pitch;
use openswos_core::data::GameData;
use openswos_core::sim::RECORD_LEN;
use openswos_core::world::World;
use openswos_oracle::Oracle;
use openswos_oracle::career::{NationalSwitch, RosterOutcome};
use openswos_oracle::play::{DaySequence, MenuCommand, SeasonFlowCall};
use openswos_oracle::rng::RandState;
use openswos_rng::Generator;
use openswos_save_json_resource::SaveString;
use openswos_tac_resource::TeamTactics;
use openswos_tactics_json_resource::read_folder;
use openswos_test_utils::data::find_ignoring_case;
use openswos_test_utils::{tactics_path, world_1996_97_path};
use openswos_world_package_resource::{POOL_FILE, PackageFiles, WorldPackage};

/// A team file's count's bytes, before its records.
const TEAM_COUNT_LEN: usize = 2;

/// A team record's name (`teamName[17]` at 5).
const TEAM_NAME: std::ops::Range<usize> = 5..22;

/// The game's folder of its data files.
const DATA: &str = "DATA";

/// The foreign players' pool's file: the game's, and as upstream loads it (`LoadPoolplyrDat`).
const POOL: (&str, &str) = ("POOLPLYR.DAT", "data/poolplyr.dat");

/// A package's folder of its team files, its pool's among them.
const TEAMS: &str = "teams";

/// A `WORLD.ini` for the committed package (its fingerprint not read here).
const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

/// A career's tick of the golden careers (upstream's autopilot pins its clock; any tick
/// compares alike).
pub const TICK: u16 = 0x1996;

/// The match days a golden season plays at most (a season's calendar holds fewer).
pub const MOST_DAYS: usize = 200;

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
    let world = World::with_fixes(&opened.package, BugFixes::UPSTREAM_RIGS).expect("a valid world");
    (world, loaded)
}

/// The number of world `world`'s club `label` of `country` (its name, or the first starting so),
/// its team files `files`.
pub fn club_of(
    (world, files): (&World, &BTreeMap<u8, Vec<[u8; RECORD_LEN]>>),
    (country, label): (&str, &[u8]),
) -> u16 {
    let number = world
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
pub fn prepare(ours: &mut Ours<'_, '_>) {
    let mut fresh = CareerState::fresh();
    GameOptions::default().apply(&mut fresh.scalars);
    // The contests' copies' room upstream's (its reader gives as many lists as set); a career
    // begun makes them its templates.
    fresh.contests = std::mem::take(&mut ours.state.contests);
    // The European title holders upstream's globals past the career's buffer: a career begun
    // finds them as the session held them.
    fresh.world.title_holders = ours.state.world.title_holders;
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
pub fn reset_primary(oracle: &mut Oracle) {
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

/// What a golden career plays with: the team files, the world with its first season's files
/// and the files as upstream loads them (the pool's among them), the pool's records, the
/// career's opening, the national teams' data, the national coach's test switch if on.
pub struct Golden {
    /// The team files.
    pub files: BTreeMap<u8, Vec<[u8; RECORD_LEN]>>,
    /// The world.
    pub world: World,
    /// The files upstream loads.
    pub loaded: Vec<(String, Vec<u8>)>,
    /// The pool's records.
    pub pool: Vec<[u8; POOL_RECORD_LEN]>,
    /// The career's opening.
    pub opening: OpeningData,
    /// The national teams' data.
    pub national: NationalData,
    /// The national coach's test switch (`SWOS_TEST_NATIONAL_JOB`), if on.
    pub national_job: Option<TestNationalJob>,
}

impl Golden {
    /// World 1996-97 with the game's data of folder `game`: its team files, its first season's
    /// files, its pool.
    pub fn of(game: &Path) -> Self {
        let data = data_dir(game);
        let files = team_files(&data);
        let (world, mut loaded) = first_season_world(&data);
        let pool_bytes =
            std::fs::read(find_ignoring_case(&data, POOL.0).expect("the pool")).expect("readable");
        loaded.push((POOL.1.to_owned(), pool_bytes.clone()));
        Self::with(world, files, (loaded, &pool_bytes))
    }

    /// The world of the completed package at `path`: its rosters as its team files, its pool
    /// as upstream loads a world's own (`LoadPoolplyrDat`: `data_json/worlds/<tag>/teams/`).
    pub fn of_package(path: &Path) -> Self {
        let package = WorldPackage::open_dir(path)
            .expect("the package opens")
            .package;
        let world = World::with_fixes(&package, BugFixes::UPSTREAM_RIGS).expect("a valid world");
        let pool = package.pool.clone().expect("its pool");
        let tactics = read_folder(&tactics_path()).expect("the built-in tactics");
        let data =
            GameData::new(world.clone(), &package.teams, pool, tactics).expect("its game data");
        let reader = GameFiles::new(&data);
        let files = world
            .countries()
            .iter()
            .filter_map(|country| {
                let number = country.number.0;
                reader.records(number).map(|records| (number, records))
            })
            .collect();
        let pool_bytes =
            std::fs::read(path.join(TEAMS).join(POOL_FILE)).expect("its pool's file readable");
        let rel = format!(
            "data_json/worlds/{}/{TEAMS}/{POOL_FILE}",
            world.tag().0.as_str()
        );
        Self::with(world, files, (vec![(rel, pool_bytes.clone())], &pool_bytes))
    }

    /// World `world`, its team files `files`, the files upstream loads `loaded`, its pool's
    /// bytes `pool`.
    fn with(
        world: World,
        files: BTreeMap<u8, Vec<[u8; RECORD_LEN]>>,
        (loaded, pool): (Vec<(String, Vec<u8>)>, &[u8]),
    ) -> Self {
        let (pool, _) = pool.as_chunks::<POOL_RECORD_LEN>();
        let opening = OpeningData::of_world(&world).expect("the career's opening");
        let national = NationalData::of_world(&world).expect("the national teams' data");
        Self {
            files,
            world,
            loaded,
            pool: pool.to_vec(),
            opening,
            national,
            national_job: None,
        }
    }

    /// The number of `country`'s club `label` (its name, or the first starting so).
    pub fn club(&self, label: (&str, &[u8])) -> u16 {
        club_of((&self.world, &self.files), label)
    }

    /// The setting of the career of `club`, case `index`.
    pub fn setting(&self, club: u16, index: usize, empty: &[Vec<u8>]) -> Setting {
        Setting {
            files: self
                .files
                .iter()
                .map(|(&number, records)| (number, FileClubs::Records(records.clone())))
                .collect(),
            index,
            club,
            contests: openswos_core::career::state::Contests {
                team_lists: empty.to_vec().into(),
                ..Default::default()
            },
            adjust: no_adjust,
        }
    }
}

/// The oracle playing a career in lockstep: its competitions' pointers kept between the calls,
/// cleared again once done.
pub struct Lockstep<'o>(&'o mut Oracle);

impl<'o> Lockstep<'o> {
    /// `oracle` in lockstep.
    pub fn of(oracle: &'o mut Oracle) -> Self {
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
pub fn empty_lists(oracle: &mut Oracle) -> Vec<Vec<u8>> {
    oracle
        .career_contest_list_lengths()
        .iter()
        .map(|len| vec![0; len.unwrap_or_default()])
        .collect()
}

/// The career of `club` begun on both sides (`InitCareer`), compared: ours after it and the
/// competitions it put in play.
pub fn begin(
    oracle: &mut Oracle,
    golden: &Golden,
    (setting, id): (&Setting, &str),
) -> (Played, NewSeason) {
    let club = setting.club;
    let empty = setting.contests.team_lists.to_vec();
    oracle.set_career_contests(&(empty, [0; 2], [CupPick::Empty.id(); 5]));
    let mut tactics = core_tactics(&oracle.compiled_tactics());
    reset_primary(oracle);
    let (outcome, played) = play_prepared_in((oracle, &golden.world), setting, prepare, |ours| {
        begin_on_ours(ours, golden, (club, &mut tactics))
    });
    let begun = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
    oracle.set_loaded_files(golden.loaded.clone());
    let (advanced, _) = oracle
        .career_init(club, TICK)
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    oracle.set_loaded_files(Vec::new());
    compare_in((oracle, &golden.world), id, played.clone(), advanced);
    (played, begun)
}

/// Ours' career of `club` begun (`InitCareer`) through the session, its world `golden`'s, the
/// session's tactics `tactics`.
pub fn begin_on_ours(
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
