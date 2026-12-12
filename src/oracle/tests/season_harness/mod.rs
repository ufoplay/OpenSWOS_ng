//! The season end's tests' harness: World 1996-97, synthetic team files (a league's divisions'
//! clubs, a listed competition's teams' files), a loaded career set on both sides the same (its
//! club, its contests' lists, stale qualified teams' caches, the second generator, the
//! simulation), ours played on it, then each side compared (the competition, the tournament's
//! state, the menus, the caches, the second generator, the career).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::LazyLock;

pub mod finishes;
mod saved;

use crate::career_harness::{load, read};
use crate::phase_host::Quiet;
use crate::sim_setup::core_tactics;
use crate::simulated::{england, variant};
use openswos_career_save_resource::{CareerScalars, SeasonInformation};
use openswos_common::{BugFixes, TeamFileNumber};
use openswos_core::career::auto_advance::{Running, Shown};
use openswos_core::career::european_entries::{Entrants, GRIDS, TMD_POOL};
use openswos_core::career::from_record::{
    FromRecord, Loads, RecordPlay, RecordStart, advance_from_record,
};
use openswos_core::career::match_stats::Game;
use openswos_core::career::params::CareerParams;
use openswos_core::career::round_names::engine_names;
use openswos_core::career::season_scratch::GLOBAL_TEAM_NUMBERS;
use openswos_core::career::season_start::{SlotStart, StartPlay, set_slot};
use openswos_core::career::selection::{SELECTED_TEAMS, SelectionWorld, Spec};
use openswos_core::career::slots::CareerSlot;
use openswos_core::career::squads::extras::TeamExtras;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, TeamFile, Teams};
use openswos_core::career::team_file::{TeamFiles, TeamReader};
use openswos_core::career::world_money::MoneyState;
use openswos_core::competition::cup::NoComponents;
use openswos_core::competition::league_phase::PhaseContests;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::team_pool::{PoolSources, TeamPools};
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_core::sim::{PLAYER_LEN, RECORD_LEN, Simulation, Squads, formation_orders};
use openswos_core::world::WorldDivision;
use openswos_core::world::{CompetitionRef, Source, TEAM_FILES, TableContent, World};
use openswos_oracle::Oracle;
use openswos_oracle::play::Advanced;
use openswos_oracle::rng::RandState;
use openswos_oracle::world_finance::{FairPlayRaw, FinanceState, PrizeRaw};
use openswos_rng::{Generator, Rng};
use openswos_test_utils::world_1996_97_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};

/// World 1996-97's package's `WORLD.ini`, its fingerprint none.
const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// England's team file.
const ENGLAND: u8 = 8;

/// An offer accepted (none to come).
const ACCEPTED: u16 = 0;

/// World 1996-97, from its committed package.
pub static WORLD: LazyLock<World> = LazyLock::new(|| {
    let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    files
        .insert("WORLD.ini", WORLD_INI.as_bytes().to_vec())
        .expect("a safe path");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    World::with_fixes(&opened.package, BugFixes::UPSTREAM_RIGS).expect("a valid world")
});

/// The session's pitch (upstream's seasonal type).
pub const SEASONAL: u16 = 0xFFFE;

/// No league phase.
const NO_PHASES: &PhaseContests = &PhaseContests::none();

/// The name pointer's bytes (an address: the C's own).
const NAME_POINTER: std::ops::Range<usize> = 40..48;

/// A team record's league's offset.
const LEAGUE_AT: usize = 25;

/// The regions a listed file's clubs are of.
const REGIONS: u8 = 5;

/// The listed teams' files' clubs past their highest ordinal listed.
const SPARE: u8 = 3;

/// A division's file's first ordinal.
pub const ORDINAL_OFFSET: u8 = 7;

/// The club's number: of no file the competitions list.
pub const CLUB: u16 = 0xFE01;

/// None (no menus' current team, no job accepted).
pub const NONE: u16 = u16::MAX;

/// A team record's global number's bytes.
const GLOBAL_AT: std::ops::Range<usize> = 2..4;

/// A stale cache's team.
const STALE: u16 = 0x1234;

/// A stale cache's record's bytes.
const STALE_RECORD: u8 = 0x5A;

/// A world of the test's files, amending none.
pub struct Files(Vec<(u8, Vec<[u8; RECORD_LEN]>)>);

impl TeamFiles for Files {
    fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        self.0
            .iter()
            .find(|(file, _)| *file == number)
            .map(|(_, records)| records.clone())
    }

    fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
}

/// Its team files the pools' sources: no world of the harness pools a file, none has a roster
/// of its own.
impl PoolSources for Files {
    fn file(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        self.records(number)
    }

    fn roster(&self, _: &str) -> Option<Vec<[u8; RECORD_LEN]>> {
        None
    }
}

/// Its teams' records hold their 16 players only: none past them.
impl TeamExtras for Files {
    fn extras(&self, _: u8, _: u8) -> Vec<[u8; PLAYER_LEN]> {
        Vec::new()
    }

    fn born(&self, _: u8, _: u8) -> Vec<u16> {
        Vec::new()
    }
}

/// A synthetic team file's clubs: a league's, each division's count; or a listed
/// competition's teams', so many clubs of regions by ordinal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileClubs {
    /// A league's divisions' counts.
    Divisions(Vec<u8>),
    /// A listed competition's teams' clubs.
    Listed(u8),
    /// A real file's records, whole (a world's team file).
    Records(Vec<[u8; RECORD_LEN]>),
}

/// The files of `teams`, each its clubs past the highest ordinal listed, into `files` (a
/// league's file kept).
pub fn add_listed(files: &mut BTreeMap<u8, FileClubs>, teams: &[u16]) {
    for &team in teams {
        let [file, ordinal] = team.to_be_bytes();
        let clubs = ordinal.saturating_add(SPARE);
        match files.entry(file).or_insert(FileClubs::Listed(clubs)) {
            FileClubs::Listed(most) => *most = (*most).max(clubs),
            FileClubs::Divisions(_) | FileClubs::Records(_) => {}
        }
    }
}

/// Country `country`'s files: its league's, each division's clubs from [`ORDINAL_OFFSET`]
/// on; each listed cup's teams' files.
pub fn files_of(world: &World, country: TeamFileNumber) -> BTreeMap<u8, FileClubs> {
    let mut files = BTreeMap::new();
    let table = world
        .country_tables()
        .iter()
        .find(|table| table.number == country)
        .expect("the country's table");
    let TableContent::Own { leagues, cups, .. } = &table.content else {
        panic!("a country's table");
    };
    if let Some(&league) = leagues.first() {
        let record = &world.league(league).record;
        let counts = record
            .divisions
            .iter()
            .map(|division| division.teams.byte())
            .collect();
        files.insert(record.comp.team_number.byte(), FileClubs::Divisions(counts));
    }
    for &cup in cups {
        let cup = world.cup(world.advanced_from(cup));
        if cup.record.comp.team_list_offset.byte() == 0 {
            continue;
        }
        let teams: Vec<u16> = cup
            .seeds
            .iter()
            .map(|seed| u16::from_be_bytes([seed.file.0, seed.ordinal.0]))
            .collect();
        add_listed(&mut files, &teams);
    }
    files
}

/// Country `country`'s league and cups.
pub fn competitions(
    world: &World,
    country: TeamFileNumber,
) -> (CompetitionRef, Vec<CompetitionRef>) {
    let table = world
        .country_tables()
        .iter()
        .find(|table| table.number == country)
        .expect("the country's table");
    let TableContent::Own { leagues, cups, .. } = &table.content else {
        panic!("a country's table");
    };
    (
        CompetitionRef::League(leagues[0]),
        cups.iter()
            .map(|&cup| CompetitionRef::Cup(world.advanced_from(cup)))
            .collect(),
    )
}

/// The career of case `index` prepared on ours: the season shown (its index), the records
/// upstream holds, no offer to come, its slots empty, no team selected or team file loaded, no
/// calendar; then England's league set into the league's slot.
pub fn english_career(ours: &mut Ours<'_, '_>, index: usize) {
    let showing = u16::try_from(index).expect("a season");
    ours.simulation.session.day.season = showing;
    ours.preparation.session.day.season = showing;
    ours.state.seasons = vec![SeasonInformation::default(); ROWS].into();
    ours.state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL].into();
    ours.state.teams.parked.records = vec![[0; RECORD_LEN]; SELECTED_TEAMS].into();
    ours.state.teams.file = None;
    let scalars = &mut ours.state.scalars;
    scalars.current_season_showing = showing;
    scalars.current_division_index = 0;
    scalars.team_no_offer_accepted = ACCEPTED;
    scalars.num_selected_teams_inner = 0;
    scalars.team_selection_key_cache_count = 0;
    for slot in [
        CareerSlot::Primary,
        CareerSlot::Secondary,
        CareerSlot::Tertiary,
        CareerSlot::EuroCups,
        CareerSlot::Diy,
    ] {
        slot.store(&mut ours.state, &SlotBuffer::from_image(&[0; SLOT_LEN]));
    }
    let league = english_league();
    let league_record = &WORLD.league(league).record;
    let resolved =
        WorldDivision::resolve(&WORLD, CompetitionRef::League(league), Source::Record, 0)
            .expect("the division");
    let start = resolved.start(Pitch::Seasonal);
    let from = FromRecord {
        start: RecordStart::Division(&start),
        spec: Spec::Division {
            file: league_record.comp.team_number.byte(),
            division: 0,
            teams: i16::from(league_record.divisions[0].teams.byte().cast_signed()),
        },
        comp_id: league_record.comp.comp_id.byte(),
    };
    let mut play = StartPlay {
        play: &mut *ours.play,
        round_names: &engine_names,
    };
    set_slot(
        &mut ours.state,
        (&mut ours.competition, &mut ours.tournament),
        &SlotStart {
            slot: CareerSlot::Primary,
            record: &from,
            names: None,
            division: 0,
            selected: false,
            state_contest: false,
        },
        (&mut play, Game::Career),
        &mut ours.rng,
    )
    .expect("England's league set");
}

/// England's league.
pub fn english_league() -> openswos_core::world::LeagueRef {
    let table = WORLD
        .country_tables()
        .iter()
        .find(|table| table.number == TeamFileNumber(ENGLAND))
        .expect("England's table");
    let TableContent::Own { leagues, .. } = &table.content else {
        panic!("a country's table");
    };
    leagues[0]
}

/// `competition`'s image in a slot (a fresh one's, its type the competition's).
pub fn slot_of(competition: &RunningCompetition) -> Vec<u8> {
    let mut slot = SlotBuffer::from_image(&[0; SLOT_LEN]);
    slot.store(competition, &TournamentState::default());
    slot.image().to_vec()
}

/// `record` advanced from its record on ours' preparation (its results apart): the
/// competition after.
pub fn advanced(ours: &mut Ours<'_, '_>, record: &FromRecord<'_>) -> RunningCompetition {
    let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
    let mut tournament = TournamentState::default();
    let mut show = |_: &mut RunningCompetition, _: Shown| {};
    advance_from_record(
        &mut ours.state,
        (&mut competition, &mut tournament),
        (record, &mut *ours.play),
        (&mut *ours.preparation, ours.running, Game::Career),
        &mut show,
        &mut ours.rng,
    )
    .expect("a competition of the season");
    competition
}

/// The club's league's division `division` prepared on ours: advanced, its image in the primary
/// slot, its selection parked.
pub fn prepare_division(
    ours: &mut Ours<'_, '_>,
    (league, file, division): (CompetitionRef, u8, u8),
) {
    let world = &*WORLD;
    let resolved = WorldDivision::resolve(world, league, Source::Record, usize::from(division))
        .expect("a division");
    let start = resolved.start(Pitch::Seasonal);
    let CompetitionRef::League(record) = league else {
        panic!("a league");
    };
    let teams = world.league(record).record.divisions[usize::from(division)]
        .teams
        .byte();
    let header = world.header(league);
    let competition = advanced(
        ours,
        &FromRecord {
            start: RecordStart::Division(&start),
            spec: Spec::Division {
                file,
                division,
                teams: i16::from(teams.cast_signed()),
            },
            comp_id: header.comp_id.byte(),
        },
    );
    // Its table as a season's last match may leave it: not sorted (the menu sorts it).
    let mut competition = competition;
    let places = usize::from(teams);
    let order: Vec<u16> = (0..places)
        .map(|place| competition.team_entry_offset(place))
        .collect();
    for (place, &entry) in order.iter().rev().enumerate() {
        competition.set_team_entry_offset(place, entry);
    }
    ours.state.scalars.primary_competition_context = slot_of(&competition);
    ours.state.park_selected();
}

/// A record of `file`'s `ordinal`: one of `templates` (England's real teams) renumbered, a
/// region by its ordinal.
fn club(templates: &[[u8; RECORD_LEN]], file: u8, ordinal: u8) -> [u8; RECORD_LEN] {
    let mut record = templates[usize::from(ordinal) % templates.len()];
    record[0] = file;
    record[1] = ordinal;
    record[LEAGUE_AT] = ordinal % REGIONS;
    record
}

/// The records of `files`, each one of `templates` renumbered: a league's file's divisions'
/// clubs from [`ORDINAL_OFFSET`] on, each its division its league byte; a listed one's clubs.
fn records_of(
    files: &BTreeMap<u8, FileClubs>,
    templates: &[[u8; RECORD_LEN]],
) -> Vec<(u8, Vec<[u8; RECORD_LEN]>)> {
    files
        .iter()
        .map(|(&file, clubs)| {
            let records = match clubs {
                FileClubs::Listed(count) => (0..*count)
                    .map(|ordinal| club(templates, file, ordinal))
                    .collect(),
                FileClubs::Divisions(counts) => {
                    let mut records = Vec::new();
                    let mut ordinal = ORDINAL_OFFSET;
                    for (division, &count) in counts.iter().enumerate() {
                        for _ in 0..count {
                            let mut record = club(templates, file, ordinal);
                            record[LEAGUE_AT] = u8::try_from(division).expect("few");
                            records.push(record);
                            ordinal = ordinal.wrapping_add(1);
                        }
                    }
                    records
                }
                FileClubs::Records(records) => records.clone(),
            };
            (file, records)
        })
        .collect()
}

/// What runs for case `index`: the season's update, an advance of the career now and then.
pub fn running(index: usize) -> Running {
    Running {
        season_update: true,
        career: index.is_multiple_of(2),
        international: false,
        highlighted: false,
    }
}

/// A case's setting: its files, its index (its seeds, what runs), its club, its contests' lists,
/// its scalars' own (by its index).
pub struct Setting {
    /// The files.
    pub files: BTreeMap<u8, FileClubs>,
    /// The index.
    pub index: usize,
    /// The career club's number.
    pub club: u16,
    /// The contests' copies' lists.
    pub contests: Contests,
    /// Its scalars' own.
    pub adjust: fn(&mut CareerScalars, usize),
}

/// No scalars of a case's own.
pub fn no_adjust(_: &mut CareerScalars, _: usize) {}

/// Ours' side of a case: the career, the competition under way and the tournament's state, the
/// records' play, the results, what runs, the generators, the qualified teams' caches, the
/// menus shown.
pub struct Ours<'s, 'p> {
    /// The career.
    pub state: CareerState,
    /// The competition under way.
    pub competition: RunningCompetition,
    /// The tournament's state.
    pub tournament: TournamentState,
    /// The records' play.
    pub play: &'s mut RecordPlay<'p, Files, fn(u8) -> Option<u8>>,
    /// The results.
    pub simulation: &'s mut Simulation<'p, Loads>,
    /// A preparation's results, apart (the case's own left as upstream's).
    pub preparation: &'s mut Simulation<'p, Loads>,
    /// What runs.
    pub running: Running,
    /// The generators.
    pub rng: Rng,
    /// The qualified teams' caches.
    pub entrants: Entrants,
    /// The menus shown.
    pub shown: Vec<Shown>,
}

/// Ours after a case: the career, the competition, the tournament's state, the generators, the
/// caches, the menus.
#[derive(Clone)]
pub struct Played {
    /// The career.
    pub state: CareerState,
    /// The competition.
    pub competition: RunningCompetition,
    /// The tournament's state.
    pub tournament: TournamentState,
    /// The generators.
    pub rng: Rng,
    /// The caches.
    pub entrants: Entrants,
    /// The menus.
    pub shown: Vec<Shown>,
}

/// No country's second team file.
fn no_second_file(_: u8) -> Option<u8> {
    None
}

/// `setting` set on upstream's side and ours, then `ours` played on ours: its outcome and ours
/// after.
pub fn play_case<T>(
    oracle: &mut Oracle,
    setting: &Setting,
    ours: impl FnOnce(&mut Ours<'_, '_>) -> T,
) -> (T, Played) {
    play_prepared(oracle, setting, |_| {}, ours)
}

/// `setting` set on upstream's side and ours, the career prepared by `prepare` on ours (its
/// results apart, its generators put back) and set on upstream's again, then `ours` played on
/// ours (the competition under way and the tournament's state cleared first, as upstream's
/// calls clear theirs): its outcome and ours after.
pub fn play_prepared<T>(
    oracle: &mut Oracle,
    setting: &Setting,
    prepare: impl FnOnce(&mut Ours<'_, '_>),
    ours: impl FnOnce(&mut Ours<'_, '_>) -> T,
) -> (T, Played) {
    play_with((oracle, &WORLD), setting, None, prepare, ours)
}

/// [`play_prepared`] in `world` (World 1996-97's but its round robins: its records play its
/// schedules).
pub fn play_prepared_in<T>(
    (oracle, world): (&mut Oracle, &World),
    setting: &Setting,
    prepare: impl FnOnce(&mut Ours<'_, '_>),
    ours: impl FnOnce(&mut Ours<'_, '_>) -> T,
) -> (T, Played) {
    play_with((oracle, world), setting, None, prepare, ours)
}

/// World 1996-97 playing round robins `schedules` (upstream's, as the oracle's table has them),
/// its own national competitions `nationals` if any.
pub fn world_with(
    schedules: &[openswos_oracle::tables::FixtureSchedule],
    nationals: Option<openswos_world_rules_resource::NationalCompetitions>,
) -> World {
    let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    files
        .insert("WORLD.ini", WORLD_INI.as_bytes().to_vec())
        .expect("a safe path");
    let mut package = WorldPackage::from_files(&files)
        .expect("the package opens")
        .package;
    package
        .rules
        .fixtures
        .as_mut()
        .expect("its round robins")
        .schedules = schedules
        .iter()
        .map(|schedule| openswos_world_rules_resource::Schedule {
            teams: schedule.teams,
            rounds: schedule.rounds,
            pairs: schedule
                .pairs
                .iter()
                .map(|&(home, away)| [home, away])
                .collect(),
        })
        .collect();
    package.rules.national_competitions = nationals;
    World::with_fixes(&package, BugFixes::UPSTREAM_RIGS).expect("a valid world")
}

/// [`play_prepared`] of the career `carried` (a step of ours before, alike upstream's): its
/// career, its generators and its qualified teams' caches on both sides, then `prepare`'s.
pub fn play_continued<T>(
    oracle: &mut Oracle,
    setting: &Setting,
    carried: &Played,
    prepare: impl FnOnce(&mut Ours<'_, '_>),
    ours: impl FnOnce(&mut Ours<'_, '_>) -> T,
) -> (T, Played) {
    play_with((oracle, &WORLD), setting, Some(carried), prepare, ours)
}

/// [`play_continued`] in `world` (its team files' numbers, its rules).
pub fn play_continued_in<T>(
    (oracle, world): (&mut Oracle, &World),
    setting: &Setting,
    carried: &Played,
    prepare: impl FnOnce(&mut Ours<'_, '_>),
    ours: impl FnOnce(&mut Ours<'_, '_>) -> T,
) -> (T, Played) {
    play_with((oracle, world), setting, Some(carried), prepare, ours)
}

/// [`play_prepared`], of the career `carried` when given ([`play_continued`]).
fn play_with<T>(
    (oracle, world): (&mut Oracle, &World),
    setting: &Setting,
    carried: Option<&Played>,
    prepare: impl FnOnce(&mut Ours<'_, '_>),
    ours: impl FnOnce(&mut Ours<'_, '_>) -> T,
) -> (T, Played) {
    let index = setting.index;
    let fields = oracle.career_scalar_fields();
    let records = oracle.compiled_tactics();
    let weights = *world.region_weights();
    let numbering = world.team_numbering().clone();
    let bases: Vec<u16> = (0..TEAM_FILES)
        .map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file"))))
        .collect();
    let tactics = core_tactics(&records);
    let orders = formation_orders(&tactics);
    let england = england();
    let templates: Vec<[u8; RECORD_LEN]> = england
        .squads
        .selected
        .iter()
        .map(|team| team.image().try_into().expect("a record"))
        .collect();
    let world_files = records_of(&setting.files, &templates);
    oracle.set_world_team_files(world_files.clone(), bases);
    // A career's game: only a career ends a season.
    let variant = variant(index).in_career();
    let session = variant.oracle_session(&england, &records);
    let mut scalars = CareerScalars {
        sel_team_number: setting.club,
        current_team_number: NONE,
        team_no_offer_accepted: NONE,
        season_playing: u8::try_from(index % 7).expect("small"),
        view_random_phase: u8::try_from(index % 11).expect("small"),
        random_seed: u16::try_from(index * 31 % 997).expect("small"),
        game_type: session.game_type,
        pitch_type: SEASONAL,
        current_match_players: (0..32).collect(),
        diy_league_season_state_table: vec![0; GLOBAL_TEAM_NUMBERS],
        ..CareerScalars::default()
    };
    (setting.adjust)(&mut scalars, index);
    let drawn = CareerState {
        scalars,
        club: Box::new([0; openswos_core::sim::CAREER_RECORD_LEN]),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams {
            selected: vec![[0; RECORD_LEN]; SELECTED_TEAMS].into(),
            file: world_files.first().map(|(number, _)| TeamFile {
                number: *number,
                records: vec![[0; RECORD_LEN]; 2].into(),
            }),
            ..Teams::default()
        },
        contests: setting.contests.clone(),
        seasons: Vec::new().into(),
        world: Default::default(),
    };
    load(oracle, &fields, &drawn).expect("the career");
    oracle.set_simulation(&session);
    // The first generator as a new one's: an earlier case's matches drew from upstream's.
    oracle.set_rand_state(RandState {
        seed: 0,
        xor_index: 0,
        xor_key: 0,
    });
    let seed = u8::try_from(index % 256).expect("a byte");
    oracle.set_rand2_state(RandState {
        seed,
        xor_index: seed,
        xor_key: 0,
    });
    let mut club_record = *read(oracle, &fields).expect("the career read").club;
    // A club of the files: its file's record (its strength its slot's).
    if let Some(record) = world_files
        .iter()
        .flat_map(|(_, records)| records)
        .find(|record| record[..2] == setting.club.to_be_bytes())
    {
        club_record[..RECORD_LEN].copy_from_slice(record);
    }
    club_record[..2].copy_from_slice(&setting.club.to_be_bytes());
    // Its global number its file's slot's, as a career's club has it.
    let [file, ordinal] = setting.club.to_be_bytes();
    let global = numbering.base(TeamFileNumber(file)) + u16::from(ordinal);
    club_record[GLOBAL_AT].copy_from_slice(&global.to_le_bytes());
    oracle.set_career_club(&club_record);
    // Stale caches: what the season end writes, or clears, is seen.
    let entrants_before = (
        vec![[STALE_RECORD; RECORD_LEN]; GRIDS],
        [STALE; 9],
        [STALE; 3],
        STALE,
        [STALE; 3],
    );
    oracle.set_european_entrants(&entrants_before);
    let state = read(oracle, &fields).expect("the career read");
    let files = Files(world_files);
    let reader = TeamReader {
        files: &files,
        numbering: &numbering,
        game: Game::Career,
        auto_advance: false,
    };
    let selection = SelectionWorld {
        cup_weights: &weights.cup,
        tournament_weights: &weights.tournament,
        second_file: no_second_file as fn(u8) -> Option<u8>,
    };
    let schedule = |competition: &RunningCompetition| world.round_robin(competition).cloned();
    let mut host = Quiet;
    let mut hooks = NoComponents;
    let mut play = RecordPlay {
        reader: &reader,
        selection: &selection,
        schedules: world.schedules(),
        schedule: &schedule,
        splits: world.splits(),
        phases: NO_PHASES,
        host: &mut host,
        hooks: &mut hooks,
        wages: &CareerParams::default(),
    };
    let simulation = || {
        Simulation::new(
            Squads {
                selected: Vec::new(),
                career: None,
            },
            variant.session(&tactics, &orders),
            england.loader(),
        )
    };
    let (mut preparation, mut simulation) = (simulation(), simulation());
    let mut rng = Rng::default();
    rng.secondary = Generator {
        seed,
        xor_index: seed,
        xor_key: 0,
    };
    let (records_before, primary, secondary, tertiary, holders) = entrants_before;
    // The title holders the career's (upstream's globals), as stale as the caches.
    let mut state = state;
    state.world.title_holders = holders;
    let mut side = Ours {
        state,
        competition: RunningCompetition::from_image(&[0; IMAGE_LEN]),
        tournament: TournamentState::from_image(&[0; STATE_LEN]),
        play: &mut play,
        simulation: &mut simulation,
        preparation: &mut preparation,
        running: running(index),
        rng,
        entrants: Entrants {
            records: records_before,
            primary,
            secondary,
            tertiary,
        },
        shown: Vec::new(),
    };
    let carried_on = carried.is_some();
    if let Some(carried) = carried {
        side.state = carried.state.clone();
        side.rng = carried.rng.clone();
        // The career's scalars of the second generator its own (the career's load writes them
        // into upstream's generator).
        let Generator {
            seed,
            xor_index,
            xor_key,
        } = carried.rng.secondary;
        let scalars = &mut side.state.scalars;
        (
            scalars.seed_2,
            scalars.rand_xor_index_2,
            scalars.rand_xor_key_2,
        ) = (seed, xor_index, xor_key);
        side.entrants = carried.entrants.clone();
        let Entrants {
            records,
            primary,
            secondary,
            tertiary,
        } = carried.entrants.clone();
        let holders = carried.state.world.title_holders;
        oracle.set_european_entrants(&(records, primary, secondary, tertiary, holders));
        let [primary, secondary] = [carried.rng.primary, carried.rng.secondary].map(|generator| {
            let Generator {
                seed,
                xor_index,
                xor_key,
            } = generator;
            RandState {
                seed,
                xor_index,
                xor_key,
            }
        });
        oracle.set_rand_state(primary);
        oracle.set_rand2_state(secondary);
    }
    let generators = side.rng.clone();
    prepare(&mut side);
    side.rng = generators;
    load(oracle, &fields, &side.state).expect("the career prepared");
    // The world's parts upstream's globals past the career's buffer the read reads: a carried
    // career's as ours carried them (upstream's kept between the calls); else none but the title
    // holders, which the entrants' caches set upstream.
    let world = std::mem::take(&mut side.state.world);
    side.state = read(oracle, &fields).expect("the career read");
    if carried_on {
        side.state.world = world;
    } else {
        side.state.world.title_holders = world.title_holders;
    }
    side.competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
    side.tournament = TournamentState::from_image(&[0; STATE_LEN]);
    let outcome = ours(&mut side);
    let Ours {
        state,
        competition,
        tournament,
        rng,
        entrants,
        shown,
        ..
    } = side;
    (
        outcome,
        Played {
            state,
            competition,
            tournament,
            rng,
            entrants,
            shown,
        },
    )
}

/// The world's money `money` as upstream's globals hold it.
fn money_of(money: &MoneyState) -> FinanceState {
    let MoneyState {
        prizes,
        fair_play,
        tv_period,
        tv_period_known,
        wages_end,
        sponsorship_end,
    } = *money;
    FinanceState {
        prizes: PrizeRaw {
            ok: prizes.ok.0,
            cup: prizes.cup,
            season: prizes.season,
            flags: prizes.flags,
            wins: prizes.wins,
            draws: prizes.draws,
            stage: prizes.stage,
            off: prizes.off.0,
        },
        fair_play: FairPlayRaw {
            on: fair_play.on.0,
            block: fair_play.blocked.0,
            valid: fair_play.valid.0,
            income: fair_play.income,
            last_income: fair_play.last_income,
            fine: fair_play.fine,
            charges: fair_play.charges,
        },
        tv_period,
        tv_period_known: u8::from(tv_period_known),
        wages_end,
        sponsorship: sponsorship_end,
    }
}

/// What runs, as upstream's calls take it.
pub fn session_flags(running: Running) -> (bool, bool, bool, bool) {
    (
        running.career,
        running.season_update,
        running.international,
        running.highlighted,
    )
}

/// A league's slot's type word, a cup's: any other a tournament's.
const TOURNAMENT_SLOTS: u16 = 2;

/// Upstream's slots' (`theirs`) name pointers ours' (`ours`): their bytes the C's addresses, its
/// competition's (a league's, a cup's) or its tournament's state's and its stage's.
fn mask_slot_pointers(theirs: &mut CareerScalars, ours: &CareerScalars) {
    let pairs = [
        (
            &mut theirs.primary_competition_context,
            &ours.primary_competition_context,
        ),
        (&mut theirs.competition_context, &ours.competition_context),
        (
            &mut theirs.tertiary_competition_context,
            &ours.tertiary_competition_context,
        ),
        (
            &mut theirs.euro_cups_competition_context,
            &ours.euro_cups_competition_context,
        ),
        (
            &mut theirs.diy_competition_context,
            &ours.diy_competition_context,
        ),
    ];
    for (their_slot, our_slot) in pairs {
        if their_slot.len() != SLOT_LEN || our_slot.len() != SLOT_LEN {
            continue;
        }
        let mut ranges = vec![NAME_POINTER];
        if u16::from_le_bytes([their_slot[0], their_slot[1]]) >= TOURNAMENT_SLOTS {
            ranges.push(STATE_LEN + NAME_POINTER.start..STATE_LEN + NAME_POINTER.end);
        }
        for range in ranges {
            their_slot[range.clone()].copy_from_slice(&our_slot[range]);
        }
    }
}

/// Ours after case `id` (`played`) and upstream's (`advanced`, the oracle's globals) alike: the
/// competition, the tournament's state, the menus, the qualified teams' caches, the second
/// generator, the career.
pub fn compare(oracle: &mut Oracle, id: &str, played: Played, advanced: Advanced) {
    compare_in((oracle, &WORLD), id, played, advanced);
}

/// [`compare`] in world `world` (its save's).
pub fn compare_in(
    (oracle, world): (&mut Oracle, &World),
    id: &str,
    played: Played,
    advanced: Advanced,
) {
    let (image, state_after, menus) = advanced;
    let Played {
        state,
        competition,
        tournament,
        rng,
        entrants,
        shown,
    } = played;
    let mut their_image = *image;
    their_image[NAME_POINTER].copy_from_slice(&competition.image()[NAME_POINTER]);
    for (offset, (&mine, &upstream)) in competition.image().iter().zip(&their_image).enumerate() {
        assert_eq!(mine, upstream, "{id}: competition byte {offset}");
    }
    let mut their_state = *state_after;
    their_state[NAME_POINTER].copy_from_slice(&tournament.image()[NAME_POINTER]);
    for (offset, (&mine, &upstream)) in tournament.image().iter().zip(&their_state).enumerate() {
        assert_eq!(mine, upstream, "{id}: state byte {offset}");
    }
    let ours_shown: Vec<(u8, u16)> = shown
        .iter()
        .map(|&menu| match menu {
            Shown::League { view_only } => (0, u16::from(view_only)),
            Shown::Cup { view_only } => (1, u16::from(view_only)),
        })
        .collect();
    assert_eq!(ours_shown, menus, "{id}: the menus");
    compare_career_in((oracle, world), id, (state, &rng, entrants));
}

/// Ours' career after case `id` (`state`, the generators `rng`, the qualified teams' caches
/// `entrants`) and upstream's alike: the caches, the generators, the career, its save (upstream's
/// career left as it was).
pub fn compare_career(
    oracle: &mut Oracle,
    id: &str,
    (state, rng, entrants): (CareerState, &Rng, Entrants),
) {
    compare_career_in((oracle, &WORLD), id, (state, rng, entrants));
}

/// [`compare_career`] in world `world` (its save's).
pub fn compare_career_in(
    (oracle, world): (&mut Oracle, &World),
    id: &str,
    (state, rng, entrants): (CareerState, &Rng, Entrants),
) {
    let Entrants {
        records,
        primary,
        secondary,
        tertiary,
    } = entrants;
    let holders = state.world.title_holders;
    assert_eq!(
        oracle.european_entrants(),
        (records, primary, secondary, tertiary, holders),
        "{id}: the qualified teams' caches"
    );
    let state_of = |Generator {
                        seed,
                        xor_index,
                        xor_key,
                    }| RandState {
        seed,
        xor_index,
        xor_key,
    };
    assert_eq!(
        oracle.rand_state(),
        state_of(rng.primary),
        "{id}: the first generator"
    );
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = rng.secondary;
    assert_eq!(
        oracle.rand2_state(),
        RandState {
            seed,
            xor_index,
            xor_key
        },
        "{id}: the second generator"
    );
    let fields = oracle.career_scalar_fields();
    let mut theirs_career = read(oracle, &fields).expect("the career read");
    // The career's scalars of the second generator ours' (the save writes them from it).
    let mut state = state;
    mask_slot_pointers(&mut theirs_career.scalars, &state.scalars);
    // The world's money as upstream's globals hold it, its statics with it.
    assert_eq!(
        oracle.world_money(),
        money_of(&state.world.money),
        "{id}: the world's money"
    );
    // The world's other parts upstream's globals hold are compared through the save (each its
    // section, upstream's written from them); what its components keep in the session, never
    // saved (upstream's pointers and statics, none read here: the slots' holders, the squads'
    // copies, …), is not: the season's competitions in play are compared.
    theirs_career.world = state.world.clone();
    state.scalars.seed_2 = seed;
    state.scalars.rand_xor_index_2 = xor_index;
    state.scalars.rand_xor_key_2 = xor_key;
    assert_eq!(theirs_career, state, "{id}: the career after");
    saved::assert_saved((oracle, world), id, &state);
    // Upstream's writer clears its strings' tails in memory (as ours' `to_save` does): its
    // career ours' again, as compared, for a case played on.
    load(oracle, &fields, &state).expect("the career restored");
}
