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

use career_harness::told::Told;
use openswos_career_save_resource::SeasonInformation;
use openswos_common::TeamFileNumber;
use openswos_core::career::after_match::after_match;
use openswos_core::career::auto_advance::{Running, Shown};
use openswos_core::career::autopilot::{Autopilot, HubAction, club_simulated, hub_action};
use openswos_core::career::board::{BoardError, confidence_score};
use openswos_core::career::calendar::NoCalendarComponents;
use openswos_core::career::chairman::Others;
use openswos_core::career::european_entries::TMD_POOL;
use openswos_core::career::finances::NoWorldMoney;
use openswos_core::career::from_record::RecordPlay;
use openswos_core::career::init_career::{NoCareerComponents, init_career};
use openswos_core::career::job_offers::generate::JobWorld;
use openswos_core::career::match_day::{
    Calendar, CupCommand, CupMenu, DayCalls, DayFlags, DayPlay, LeagueCommand, LeagueMenu,
    MatchDayError, MenuDriver, NoMatchDayComponents, ResultWorld, next_match,
};
use openswos_core::career::match_stats::Game;
use openswos_core::career::national::NationalTeam;
use openswos_core::career::national_data::NationalData;
use openswos_core::career::new_season::loaded::Loaded;
use openswos_core::career::new_season::{NewSeason, held_prices};
use openswos_core::career::new_season::{NewSeasonWorld, NoNewSeasonComponents};
use openswos_core::career::offers::OfferWorld;
use openswos_core::career::opening::OpeningData;
use openswos_core::career::params::CareerParams;
use openswos_core::career::play_offs::PlayOffsWorld;
use openswos_core::career::roster::{NoWorldSquad, Roster};
use openswos_core::career::season_flow::{FlowError, FlowWorld, post_match_update};
use openswos_core::career::season_record::{RecordComponents, fill_current_season};
use openswos_core::career::season_start::StartPlay;
use openswos_core::career::selection::SELECTED_TEAMS;
use openswos_core::career::slots::CareerSlot;
use openswos_core::career::state::CareerState;
use openswos_core::career::state::{
    Contests, CupPick, MARKET_PLAYER_LEN, ORIGINAL_FOREIGN_POOL, POOL_RECORD_LEN,
};
use openswos_core::career::trophies::{Class, Played as InPlay};
use openswos_core::competition::cup::NoComponents;
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league_phase::PhaseContests;
use openswos_core::competition::place::{PlaceError, Searched, Zones, find_team};
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::tournament::{ResetNames, StageRules};
use openswos_core::sim::RECORD_LEN;
use openswos_core::world::LeagueRef;
use openswos_core::world::{TableContent, World};
use openswos_oracle::Oracle;
use openswos_oracle::career::RosterOutcome;
use openswos_oracle::play::{DaySequence, MenuCommand, SeasonFlowCall};
use openswos_oracle::rng::RandState;
use openswos_rng::Generator;
use openswos_save_json_resource::SaveString;
use openswos_test_utils::data::{find_ignoring_case, game_dir};
use openswos_test_utils::{require, world_1996_97_path};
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

/// No league phase (World 1996-97's).
const NO_PHASES: &PhaseContests = &PhaseContests::none();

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

/// The match days a golden season plays at most (a season's calendar holds fewer).
const MOST_DAYS: usize = 200;

/// The match day a golden manager is sacked after, in the sacked season's test (every golden
/// club's league's season longer).
const SACKED_DAY: usize = 10;

/// The text a tie of three or more scorers gives (upstream's `_aSeveral`).
const SEVERAL: &[u8] = b"SEVERAL";

/// World 1996-97's record of no trophies of a world's own.
struct NoOwnTrophies;

impl RecordComponents for NoOwnTrophies {
    fn super_cup_won(&self, _: bool) -> bool {
        false
    }

    fn title_won(&self) -> bool {
        false
    }

    fn league_phases(&self) -> bool {
        false
    }

    fn conti_trophy_bit(&self) -> Option<u8> {
        None
    }
}

/// The autopilot's menus' choices, as upstream's script, and the menus shown in turn (each at
/// its exit).
#[derive(Default)]
struct Recorded {
    /// The choices.
    script: Vec<MenuCommand>,
    /// The menus shown.
    shown: Vec<Shown>,
}

impl MenuDriver for Recorded {
    fn league(&mut self, menu: &LeagueMenu, competition: &RunningCompetition) -> LeagueCommand {
        let command = Autopilot.league(menu, competition);
        self.script.push(match command {
            LeagueCommand::NextMatch => MenuCommand::LeagueNext,
            LeagueCommand::Result { entry } => MenuCommand::LeagueResult(entry),
            LeagueCommand::ViewResult { entry } => MenuCommand::LeagueViewResult(entry),
            LeagueCommand::Exit => {
                self.shown.push(Shown::League { view_only: false });
                MenuCommand::LeagueExit
            }
        });
        command
    }

    fn cup(&mut self, menu: &CupMenu, competition: &RunningCompetition) -> CupCommand {
        let command = Autopilot.cup(menu, competition);
        self.script.push(match command {
            CupCommand::Next => MenuCommand::CupNext,
            CupCommand::Result { entry } => MenuCommand::CupResult(entry),
            CupCommand::ViewResult { entry } => MenuCommand::CupViewResult(entry),
            CupCommand::Exit => {
                self.shown.push(Shown::Cup { view_only: false });
                MenuCommand::CupExit
            }
        });
        command
    }
}

/// What a golden career plays with: the game's team files, the world with its first season's
/// files and those files as upstream loads them (and the pool's), the pool's records, the
/// career's opening, the national teams' data.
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
    let world = &golden.world;
    let (outcome, played) = play_prepared(oracle, setting, prepare, |ours| {
        let params = CareerParams::default();
        let new_season = NewSeasonWorld {
            world,
            params: &params,
            pitch: Pitch::Seasonal,
            national: |country: u8| NATIONAL_FILES.contains(&country),
            national_teams: golden.national.teams(),
            national_tables: None,
            pool: &golden.pool,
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
            (
                &new_season,
                &golden.opening.opening(club, TICK),
                &mut tactics,
            ),
            (&mut play, &mut NoWorldSquad, &mut NoWorldMoney),
            (&mut NoNewSeasonComponents, &mut NoCareerComponents),
            &mut ours.rng,
        )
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

/// The competitions in play of a club's career begun so: each club competition's class none of
/// a national team's (the World Cup's, a qualifier's).
fn classes_of(begun: &NewSeason) -> InPlay {
    let in_play = |playing: bool| playing.then_some(Class::Other);
    InPlay {
        current: Class::Other,
        secondary: in_play(begun.cups[0]),
        tertiary: in_play(begun.cups[1]),
        european: begun.in_play.quaternary.map(|_| Class::Other),
        conti_tier: None,
    }
}

/// Ours' NEXT MATCH day (`Career_NextMatch`) of the career, its world `golden`'s, its
/// competitions' classes `classes`: the autopilot's choices recorded.
fn day_on_ours(
    ours: &mut Ours<'_, '_>,
    (golden, classes): (&Golden, &InPlay),
    recorded: &mut Recorded,
) -> Result<(), MatchDayError> {
    let world = &golden.world;
    let params = CareerParams::default();
    let rules = ours.simulation.session.rules.status;
    let offers = OfferWorld {
        params: &params,
        outside_league: outside_of(world),
        top_twelve: false,
        rules,
    };
    let national = &golden.national;
    let jobs = jobs_of(golden);
    let mut money = NoWorldMoney;
    let reader = ours.play.reader;
    let selection = ours.play.selection;
    let mut records = ResultWorld {
        params: &params,
        reader,
        offers: &offers,
        jobs: &jobs,
        money: &mut money,
        rules,
    };
    let schedule = |size: u8| world.schedules().of_size(size).cloned();
    let friendly = |competition: &RunningCompetition| national.is_friendly(competition);
    let league = league_of(world, ours.state.scalars.sel_team_number);
    let mut split = SplitState::default();
    let mut host = phase_host::Quiet;
    let mut hooks = NoComponents;
    let mut offs_play = RecordPlay {
        reader,
        selection,
        schedules: world.schedules(),
        schedule: &schedule,
        splits: world.splits(),
        phases: NO_PHASES,
        split: &mut split,
        host: &mut host,
        hooks: &mut hooks,
    };
    let mut play_offs = PlayOffsWorld {
        world,
        league,
        pitch: Pitch::Seasonal,
        play: &mut offs_play,
        friendly: &friendly,
    };
    let mut calendar_money = NoWorldMoney;
    let mut calendar_components = NoCalendarComponents;
    let mut fill = |state: &mut CareerState| {
        let held = state.clone();
        let mut split = SplitState::default();
        let zones = Zones {
            splits: world.splits(),
            state: &mut split,
        };
        fill_current_season(
            state,
            (Game::Career, &params, classes),
            (&NoOwnTrophies, SEVERAL),
            zones,
            &|number| held_prices(&held, number),
        )
    };
    let mut calendar = Calendar {
        money: &mut calendar_money,
        components: &mut calendar_components,
        fill: &mut fill,
    };
    let flags = DayFlags {
        running: Running::default(),
        game: Game::Career,
    };
    with_day_play(&mut *ours.play, golden, |play| {
        let mut calls = DayCalls {
            play,
            records: &mut records,
            play_offs: &mut play_offs,
            driver: recorded,
            played: classes,
            calendar: &mut calendar,
        };
        next_match(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            &mut calls,
            (&mut *ours.simulation, flags),
            &mut ours.rng,
        )
    })
}

/// Whether a club of a country and division of `world` plays outside its league.
fn outside_of(world: &World) -> impl Fn(u8, u8) -> bool + Copy + '_ {
    |country: u8, division: u8| world.outside_league(TeamFileNumber(country), division)
}

/// Whether a club of a country and division plays outside its league.
type Outside<'a> = Box<dyn Fn(u8, u8) -> bool + 'a>;

/// The board's confidence in a career.
type Confidence<'a> = Box<dyn Fn(&CareerState) -> Result<i16, BoardError> + 'a>;

/// A team's place in a career's club's league.
type Place<'a> = Box<dyn Fn(&CareerState, u16) -> Result<u16, PlaceError> + 'a>;

/// The job offers' world of the golden careers.
type GoldenJobs<'a> = JobWorld<'a, Outside<'a>, Confidence<'a>, Place<'a>>;

/// The job offers' world of the golden careers' world `golden`: its national teams, the
/// board's confidence and a team's place in the club's league by the career's cache's prices.
fn jobs_of(golden: &Golden) -> GoldenJobs<'_> {
    let world = &golden.world;
    let national = &golden.national;
    JobWorld {
        national: national.teams(),
        picks: national.job_offer_pick(),
        hiring: national.hiring(),
        outside_league: Box::new(outside_of(world)),
        confidence: Box::new(|state: &CareerState| {
            let mut split = SplitState::default();
            let zones = Zones {
                splits: world.splits(),
                state: &mut split,
            };
            confidence_score(state, zones, &|number| held_prices(state, number))
        }),
        place: Box::new(|state: &CareerState, team: u16| {
            let mut split = SplitState::default();
            let zones = Zones {
                splits: world.splits(),
                state: &mut split,
            };
            let primary = CareerSlot::Primary
                .buffer(state)
                .expect("the league's slot");
            find_team(
                Searched::Slot(&primary),
                team,
                (false, false),
                Some(zones),
                &|number| held_prices(state, number),
            )
            .map(|found| found.place)
        }),
    }
}

/// `run` with a day's play of the golden careers' world `golden` (its schedules, its texts' reset
/// names, its friendly), on the harness's play `play` (its split's state, its host, its hooks).
fn with_day_play<F, S, T>(
    play: &mut RecordPlay<'_, F, S>,
    golden: &Golden,
    run: impl FnOnce(&mut DayPlay<'_>) -> T,
) -> T {
    let world = &golden.world;
    let schedule = |size: u8| world.schedules().of_size(size).cloned();
    let friendly = |competition: &RunningCompetition| golden.national.is_friendly(competition);
    let none = |_: &RunningCompetition| false;
    let mut components = NoMatchDayComponents;
    let texts = world.texts();
    let mut day = DayPlay {
        schedule: &schedule,
        splits: world.splits(),
        phases: NO_PHASES,
        split: &mut *play.split,
        host: &mut *play.host,
        hooks: &mut *play.hooks,
        stages: StageRules {
            reset_names: ResetNames {
                tournament: texts.tournament_reset_name(),
                league: texts.league_reset_name(),
                cup: texts.cup_reset_name(),
            },
            own_draw: None,
            splits: world.splits(),
            phases: NO_PHASES,
        },
        friendly: &friendly,
        tour: &none,
        components: &mut components,
    };
    run(&mut day)
}

/// Ours' sacked manager's season played out after his match (`Career_PostMatchUpdate`), its
/// world `golden`'s, its competitions' classes `classes`, its competitions in play `begun`'s.
fn post_match_on_ours(
    ours: &mut Ours<'_, '_>,
    (golden, classes, begun): (&Golden, &InPlay, &NewSeason),
) -> Result<(), FlowError> {
    let params = CareerParams::default();
    let jobs = jobs_of(golden);
    let loaded = Loaded {
        in_play: begun.in_play,
        cups: begun.cups,
    };
    let world = FlowWorld {
        params: &params,
        reader: ours.play.reader,
        jobs: &jobs,
        played: classes,
        loaded: &loaded,
        records: &NoOwnTrophies,
        several: SEVERAL,
    };
    let shown = &mut ours.shown;
    let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
    with_day_play(&mut *ours.play, golden, |play| {
        post_match_update(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            &world,
            (play, &mut *ours.simulation),
            (Game::Career, &mut show),
            &mut ours.rng,
        )
    })
}

/// The league of club `club`'s country.
fn league_of(world: &World, club: u16) -> LeagueRef {
    let [country, _] = club.to_be_bytes();
    world
        .country_tables()
        .iter()
        .find(|table| table.number.0 == country)
        .and_then(|table| match &table.content {
            TableContent::Own { leagues, .. } => leagues.first().copied(),
            TableContent::Region(_) => None,
        })
        .expect("the club's country's league")
}

#[test]
fn a_golden_season_s_match_days_are_upstream_s() {
    let game = require!(game_dir());
    let golden = Golden::of(&game);
    let mut oracle = Oracle::lock();
    let mut oracle = Lockstep::of(&mut oracle);
    let empty = empty_lists(&mut oracle);
    for (index, golden_club) in GOLDEN.into_iter().enumerate() {
        golden_season(&mut oracle, &golden, (golden_club, index), (&empty, None));
    }
}

#[test]
fn a_sacked_golden_manager_s_season_is_upstream_s() {
    let game = require!(game_dir());
    let golden = Golden::of(&game);
    let mut oracle = Oracle::lock();
    let mut oracle = Lockstep::of(&mut oracle);
    let empty = empty_lists(&mut oracle);
    for (index, golden_club) in GOLDEN.into_iter().enumerate() {
        let sackings = golden_season(
            &mut oracle,
            &golden,
            (golden_club, index),
            (&empty, Some(SACKED_DAY)),
        );
        assert_eq!(sackings, 1, "{golden_club:?}: sacked on day {SACKED_DAY}");
    }
}

/// Golden club `club`'s first season, case `index`: begun, then each NEXT MATCH day on both
/// sides, compared, to the season's end; its manager sacked after the match of day `sack`, when
/// given (as the chairman sacks him: `_youreSacked` set). The sackings played out.
fn golden_season(
    oracle: &mut Oracle,
    golden: &Golden,
    (club_label, index): ((&str, &[u8]), usize),
    (empty, sack): (&[Vec<u8>], Option<usize>),
) -> usize {
    let params = CareerParams::default();
    let session = ((false, false, false, false), season_harness::SEASONAL);
    let club = club_of(&golden.files, club_label);
    let setting = golden.setting(club, index, empty);
    let name = format!("{} {}", club_label.0, String::from_utf8_lossy(club_label.1));
    let (mut carried, begun) = begin(oracle, golden, (&setting, &name));
    let classes = classes_of(&begun);
    let mut sackings = 0;
    for day in 0..MOST_DAYS {
        match hub_action(&carried.state, &params) {
            HubAction::NextMatch => {}
            HubAction::FinishSeason | HubAction::ContinueCareer | HubAction::Over => {
                return sackings;
            }
        }
        let id = format!("{name}, day {day}");
        let mut recorded = Recorded::default();
        let (outcome, mut played) =
            play_continued(oracle, &setting, &carried, autopiloted, |ours| {
                day_on_ours(ours, (golden, &classes), &mut recorded)
            });
        outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        played.shown.extend(recorded.shown);
        // A club's career: a simulated match's statuses apply (upstream's stub answers so).
        oracle.set_statuses_apply(true);
        let (advanced, left) = oracle
            .career_day_sequence(session, DaySequence::NextMatch, recorded.script)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        assert!(
            left.is_empty(),
            "{id}: upstream's menus took every choice: {left:?} left"
        );
        compare(oracle, &id, played.clone(), advanced);
        after_the_match(oracle, golden, (&begun, &id), &mut played);
        if sack == Some(day) {
            played.state.scalars.youre_sacked = 1;
        }
        carried = if played.state.scalars.youre_sacked == 0 {
            played
        } else {
            sackings += 1;
            sacked(
                oracle,
                (golden, &setting),
                (&classes, &begun),
                (&played, &id),
            )
        };
    }
    panic!("{name}: the season past {MOST_DAYS} days");
}

/// The career `ours` as upstream's autopilot plays it: the club's matches simulated, the
/// session's day the career's (upstream's simulation reads its globals), a simulated match's
/// statuses applying (a club's career's).
fn autopiloted(ours: &mut Ours<'_, '_>) {
    club_simulated(&mut ours.state);
    let scalars = &ours.state.scalars;
    let (season, seed) = (scalars.current_season_showing, scalars.new_random_seed_copy);
    for session in [&mut ours.simulation.session, &mut ours.preparation.session] {
        session.day.season = season;
        session.day.seed = seed;
        session.statuses_apply = true;
    }
}

/// The sacked manager's season of case `id` (ours `played`, its setting `setting`) played out
/// after his match (`Career_PostMatchUpdate`) on both sides, compared: ours after it.
fn sacked(
    oracle: &mut Oracle,
    (golden, setting): (&Golden, &Setting),
    (classes, begun): (&InPlay, &NewSeason),
    (played, id): (&Played, &str),
) -> Played {
    let id = format!("{id}, sacked");
    let (outcome, after) = play_continued(oracle, setting, played, autopiloted, |ours| {
        post_match_on_ours(ours, (golden, classes, begun))
    });
    outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
    oracle.set_statuses_apply(true);
    let session = ((false, false, false, false), season_harness::SEASONAL);
    let advanced = oracle
        .career_season_flow(session, SeasonFlowCall::PostMatch)
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    compare(oracle, &id, after.clone(), advanced);
    after
}

/// The career after case `id`'s match day (`UpdateCareerAfterMatch`) on both sides (ours
/// `played`), its competitions in play `begun`'s: the messages shown and the records told left
/// alike, then the career.
fn after_the_match(
    oracle: &mut Oracle,
    golden: &Golden,
    (begun, id): (&NewSeason, &str),
    played: &mut Played,
) {
    let params = CareerParams::default();
    let mut told = Told::default();
    let mut roster = Roster {
        params: &params,
        numbering: golden.world.team_numbering(),
        world: &mut told,
    };
    let mut split = SplitState::default();
    let zones = Zones {
        splits: golden.world.splits(),
        state: &mut split,
    };
    let held = played.state.clone();
    let prices = |number: u16| held_prices(&held, number);
    let [secondary, tertiary] = begun.cups;
    let done = after_match(
        &mut played.state,
        &mut roster,
        (
            Others {
                secondary,
                tertiary,
            },
            TICK,
        ),
        (zones, &prices),
        &mut played.rng,
    )
    .unwrap_or_else(|error| panic!("{id}: after the match refused: {error}"));
    let theirs = oracle
        .career_after_match((begun.cups, TICK), &[], false)
        .unwrap_or_else(|code| panic!("{id}: upstream halts after the match with {code:#06x}"));
    let shown = done
        .warning
        .map(|message| (message.code(), Vec::new()))
        .into_iter()
        .chain(done.news.map(|news| (news.message.code(), news.name)))
        .collect();
    assert_eq!(
        theirs,
        RosterOutcome {
            shown,
            leaving: told.0,
            answer: None
        },
        "{id}: after the match"
    );
    compare_career(
        oracle,
        &format!("{id}, after the match"),
        (played.state.clone(), &played.rng, played.entrants.clone()),
    );
}
