//! `openswos_core::career::season_end::end_country` against upstream's src/career_season.c
//! `Career_ProcessCompetitionForNextSeason`: each country of World 1996-97's season end, none
//! of its competitions the career's own, advanced on both sides as a loaded career's (an advance
//! of the career now and then), its clubs from a synthetic team file of its league's divisions
//! (the listed cups' teams' files besides), its matches simulated (upstream's loader the career's
//! held teams): the last competition advanced, the tournament's state, the menus shown, the
//! qualified teams' caches, the scratch, the competitions' finishes told, the career and the
//! second generator after alike; each halt alike. Countries ours refuses (a draw of no team
//! left: upstream draws forever) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod sim_setup;
mod simulated;
mod squad_names;

use std::collections::BTreeMap;
use std::sync::LazyLock;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_common::TeamFileNumber;
use openswos_core::career::auto_advance::{Running, Shown};
use openswos_core::career::european_entries::{Entrants, GRIDS};
use openswos_core::career::from_record::{FromRecordError, RecordPlay};
use openswos_core::career::match_stats::Game;
use openswos_core::career::season_end::{
    CountryEnd, EndRecords, Finished, FinishedKind, SeasonEndComponents, SeasonEndError,
    end_country,
};
use openswos_core::career::season_scratch::{GLOBAL_TEAM_NUMBERS, Scratch};
use openswos_core::career::selection::{SELECTED_TEAMS, SelectionError, SelectionWorld};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, TeamFile, Teams};
use openswos_core::career::team_file::{TeamFiles, TeamReader};
use openswos_core::competition::cup::NoComponents;
use openswos_core::competition::league::PlayError;
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league_phase::PhaseContests;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::table::TableTeams;
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_core::sim::{RECORD_LEN, Simulation, Squads, formation_orders};
use openswos_core::world::{TEAM_FILES, TableContent, World};
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_test_utils::world_1996_97_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use phase_host::Quiet;
use sim_setup::core_tactics;
use simulated::{england, variant};

/// World 1996-97's package's `WORLD.ini`, its fingerprint none.
const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

/// World 1996-97, from its committed package.
static WORLD: LazyLock<World> = LazyLock::new(|| {
    let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    files
        .insert("WORLD.ini", WORLD_INI.as_bytes().to_vec())
        .expect("a safe path");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    World::from_package(&opened.package).expect("a valid world")
});

/// The session's pitch (upstream's seasonal type).
const SEASONAL: u16 = 0xFFFE;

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
const ORDINAL_OFFSET: u8 = 7;

/// The club's number: of no file the competitions list.
const CLUB: u16 = 0xFE01;

/// None (no menus' current team, no job accepted).
const NONE: u16 = u16::MAX;

/// A team record's global number's bytes.
const GLOBAL_AT: std::ops::Range<usize> = 2..4;

/// A stale cache's team.
const STALE: u16 = 0x1234;

/// England.
const ENGLAND: TeamFileNumber = TeamFileNumber(8);

/// England's cases: the club outside its league, its top division's first, each time another
/// of its second division's.
const ENGLAND_CASES: usize = 36;

/// Upstream's halt for a scratch whose moves sum to something.
const SCRATCH_SUM: u16 = 0x4444;

/// A world of the test's files, amending none.
struct Files(Vec<(u8, Vec<[u8; RECORD_LEN]>)>);

impl TeamFiles for Files {
    fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        self.0
            .iter()
            .find(|(file, _)| *file == number)
            .map(|(_, records)| records.clone())
    }

    fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game) {}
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

/// The components of World 1996-97: none, but the finishes told recorded.
#[derive(Default)]
struct Recorded {
    /// The finishes told, in order.
    finished: Vec<Finished>,
}

impl SeasonEndComponents for Recorded {
    fn begin(&mut self) {}

    fn keep_table(
        &mut self,
        _: &RunningCompetition,
        _: &dyn TableTeams,
        _: u16,
    ) -> Result<(), PlayError> {
        Ok(())
    }

    fn competition_finished(&mut self, finished: Finished) {
        self.finished.push(finished);
    }

    fn table_ended(&mut self, _: TeamFileNumber) {}

    fn cup_ended(&mut self, _: TeamFileNumber, _: u16, _: u16) {}

    fn decide(&mut self, _: TeamFileNumber, _: &[u8], _: &mut [u8]) {}
}

/// A finish's kind as upstream tells it (`MODCOMP_*`).
fn kind_code(kind: FinishedKind) -> u8 {
    match kind {
        FinishedKind::League => 0,
        FinishedKind::SecondCup => 2,
        FinishedKind::ThirdCup => 3,
    }
}

/// Whether ours refuses for a reason upstream draws on forever for.
fn legitimate(error: &SeasonEndError) -> bool {
    matches!(
        error,
        SeasonEndError::Advance(FromRecordError::Selection(SelectionError::NoTeams))
    )
}

/// A synthetic team file's clubs: a league's, each division's count; or a listed cup's teams',
/// so many clubs of regions by ordinal.
enum FileClubs {
    /// A league's divisions' counts.
    Divisions(Vec<u8>),
    /// A listed cup's teams' clubs.
    Listed(u8),
}

/// Country `country`'s files: its league's, each division's clubs from [`ORDINAL_OFFSET`]
/// on; each listed cup's teams' files, their clubs past the highest listed.
fn files_of(world: &World, country: TeamFileNumber) -> BTreeMap<u8, FileClubs> {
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
        for seed in &cup.seeds {
            let clubs = seed.ordinal.0.saturating_add(SPARE);
            match files.entry(seed.file.0).or_insert(FileClubs::Listed(clubs)) {
                FileClubs::Listed(most) => *most = (*most).max(clubs),
                FileClubs::Divisions(_) => {}
            }
        }
    }
    files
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
            };
            (file, records)
        })
        .collect()
}

/// The career club of case `index`: of no file the competitions list; its league file's top
/// division's first club; its second division's first (playing in the league, its play-offs
/// now and then).
fn club_of(files: &BTreeMap<u8, FileClubs>, index: usize) -> u16 {
    let league = files.iter().find_map(|(&file, clubs)| match clubs {
        FileClubs::Divisions(counts) => Some((file, counts)),
        FileClubs::Listed(_) => None,
    });
    match (index % 3, league) {
        (1, Some((file, _))) => u16::from_be_bytes([file, ORDINAL_OFFSET]),
        (2, Some((file, counts))) if counts.len() > 1 && counts[1] > 0 => {
            // Each time another of the second division's (its play-offs' now and then).
            let [place, ..] = (index / 3 % usize::from(counts[1])).to_le_bytes();
            u16::from_be_bytes([
                file,
                ORDINAL_OFFSET.wrapping_add(counts[0]).wrapping_add(place),
            ])
        }
        _ => CLUB,
    }
}

/// What runs for country `index`: the season's update, an advance of the career now and then.
fn running(index: usize) -> Running {
    Running {
        season_update: true,
        career: index.is_multiple_of(2),
        international: false,
        highlighted: false,
    }
}

/// How a country's season end went on both sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    /// Each side alike after.
    Alike,
    /// Each side halted alike, with this reason.
    Halted(u16),
    /// Ours refused.
    Refused,
}

/// Country `country` (the `index`th) ended on both sides, each side alike after.
#[expect(clippy::too_many_lines, reason = "one case's setup and comparison")]
fn check(oracle: &mut Oracle, (country, index): (TeamFileNumber, usize), moves: &[u8]) -> Ended {
    let world = &*WORLD;
    let fields = oracle.career_scalar_fields();
    let records = oracle.compiled_tactics();
    let weights = oracle.region_weights();
    let numbering = squad_names::WORLD.team_numbering().clone();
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
    let files_clubs = files_of(world, country);
    let world_files = records_of(&files_clubs, &templates);
    let club = club_of(&files_clubs, index);
    oracle.set_world_team_files(world_files.clone(), bases.clone());
    let variant = variant(index);
    let session = variant.oracle_session(&england, &records);
    let scalars = CareerScalars {
        sel_team_number: club,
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
    let drawn = CareerState {
        scalars,
        club: Box::new([0; openswos_core::sim::CAREER_RECORD_LEN]),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams {
            selected: vec![[0; RECORD_LEN]; SELECTED_TEAMS],
            file: world_files.first().map(|(number, _)| TeamFile {
                number: *number,
                records: vec![[0; RECORD_LEN]; 2],
            }),
            ..Teams::default()
        },
        contests: Contests::default(),
    };
    load(oracle, &fields, &drawn).expect("the career");
    oracle.set_simulation(&session);
    let seed = u8::try_from(index % 256).expect("a byte");
    oracle.set_rand2_state(RandState {
        seed,
        xor_index: seed,
        xor_key: 0,
    });
    let mut club_record = *read(oracle, &fields).expect("the career read").club;
    // A club of the league: its file's record (its strength its slot's).
    if let Some(record) = world_files
        .iter()
        .flat_map(|(_, records)| records)
        .find(|record| record[..2] == club.to_be_bytes())
    {
        club_record[..RECORD_LEN].copy_from_slice(record);
    }
    club_record[..2].copy_from_slice(&club.to_be_bytes());
    // Its global number its file's slot's, as a career's club has it.
    let [file, ordinal] = club.to_be_bytes();
    let global = numbering.base(TeamFileNumber(file)) + u16::from(ordinal);
    club_record[GLOBAL_AT].copy_from_slice(&global.to_le_bytes());
    oracle.set_career_club(&club_record);
    // Stale caches: what the season end writes, or clears, is seen.
    let entrants_before = (
        vec![[0x5A; RECORD_LEN]; GRIDS],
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
        cup_weights: &weights.0,
        tournament_weights: &weights.1,
        second_file: |_: u8| None,
    };
    let schedule = |size: u8| world.schedules().of_size(size).cloned();
    let mut split = SplitState::default();
    let mut host = Quiet;
    let mut hooks = NoComponents;
    let mut play = RecordPlay {
        reader: &reader,
        selection: &selection,
        schedules: world.schedules(),
        schedule: &schedule,
        splits: world.splits(),
        phases: NO_PHASES,
        split: &mut split,
        host: &mut host,
        hooks: &mut hooks,
    };
    let mut simulation = Simulation::new(
        Squads {
            selected: Vec::new(),
            career: None,
        },
        variant.session(&tactics, &orders),
        england.loader(),
    );
    let mut ours = state.clone();
    let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
    let mut tournament = TournamentState::from_image(&[0; STATE_LEN]);
    let running = running(index);
    let mut rng = Rng::default();
    rng.secondary = Generator {
        seed,
        xor_index: seed,
        xor_key: 0,
    };
    let (records_before, primary, secondary, tertiary, holders) = entrants_before;
    let mut entrants = Entrants {
        records: records_before,
        primary,
        secondary,
        tertiary,
        holders,
    };
    let mut scratch = Scratch {
        moves: moves.to_vec(),
    };
    let mut components = Recorded::default();
    let mut shown = Vec::new();
    let mut show = |_: &mut RunningCompetition, menu: Shown| shown.push(menu);
    let end = CountryEnd {
        world,
        country,
        pitch: Pitch::Seasonal,
    };
    let id = format!("country {}", country.0);
    let outcome = end_country(
        &mut ours,
        (&mut competition, &mut tournament),
        (
            &end,
            EndRecords {
                entrants: &mut entrants,
                scratch: &mut scratch,
            },
        ),
        (&mut play, &mut simulation, &mut components),
        (running, Game::Career),
        &mut show,
        &mut rng,
    );
    let session_flags = (
        running.career,
        running.season_update,
        running.international,
        running.highlighted,
    );
    let mut theirs = || oracle.end_country(country.0, (session_flags, SEASONAL), moves);
    match outcome {
        Err(SeasonEndError::Halt(code)) => {
            assert_eq!(theirs().err(), Some(code), "{id}: upstream's halt");
            return Ended::Halted(code);
        }
        Err(SeasonEndError::Scratch(
            openswos_core::career::season_scratch::ScratchError::Halt(code),
        )) => {
            assert_eq!(theirs().err(), Some(code), "{id}: upstream's halt");
            return Ended::Halted(code);
        }
        Err(error) => {
            assert!(legitimate(&error), "{id}: refused: {error}");
            return Ended::Refused;
        }
        Ok(()) => {}
    }
    let ((image, state_after, menus), scratch_after, finished) =
        theirs().unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    let mut their_image = *image;
    their_image[NAME_POINTER].copy_from_slice(&competition.image()[NAME_POINTER]);
    for (offset, (&mine, &upstream)) in competition
        .image()
        .iter()
        .zip(their_image.iter())
        .enumerate()
    {
        assert_eq!(mine, upstream, "{id}: competition byte {offset}");
    }
    let mut their_state = *state_after;
    their_state[NAME_POINTER].copy_from_slice(&tournament.image()[NAME_POINTER]);
    for (offset, (&mine, &upstream)) in tournament
        .image()
        .iter()
        .zip(their_state.iter())
        .enumerate()
    {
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
    assert_eq!(scratch.moves, scratch_after, "{id}: the scratch");
    let ours_finished: Vec<(u8, u8, u8, u16)> = components
        .finished
        .iter()
        .map(|finished| {
            (
                finished.comp_id,
                kind_code(finished.kind),
                finished.division,
                finished.winner,
            )
        })
        .collect();
    let their_finished: Vec<(u8, u8, u8, u16)> = finished
        .iter()
        .map(|&(_, comp_id, kind, division, winner)| (comp_id, kind, division, winner))
        .collect();
    assert_eq!(ours_finished, their_finished, "{id}: the finishes told");
    let Entrants {
        records,
        primary,
        secondary,
        tertiary,
        holders,
    } = entrants;
    assert_eq!(
        oracle.european_entrants(),
        (records, primary, secondary, tertiary, holders),
        "{id}: the qualified teams' caches"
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
    let theirs_career = read(oracle, &fields).expect("the career read");
    assert_eq!(theirs_career, ours, "{id}: the career after");
    Ended::Alike
}

#[test]
fn englands_season_ends_as_upstreams() {
    let mut oracle = Oracle::lock();
    let balanced = vec![0; GLOBAL_TEAM_NUMBERS];
    for index in 0..ENGLAND_CASES {
        assert_eq!(
            check(&mut oracle, (ENGLAND, index), &balanced),
            Ended::Alike,
            "the club of case {index}"
        );
    }
    // A move of no team's: the scratch's check halts.
    let mut unbalanced = balanced;
    unbalanced[0] = 1;
    assert_eq!(
        check(&mut oracle, (ENGLAND, 0), &unbalanced),
        Ended::Halted(SCRATCH_SUM)
    );
}

#[test]
fn every_countrys_season_ends_as_upstreams() {
    let mut oracle = Oracle::lock();
    let mut ended = BTreeMap::new();
    for (index, &country) in WORLD.season_end().countries.iter().enumerate() {
        ended
            .entry(format!(
                "{:?}",
                check(&mut oracle, (country, index), &[0; GLOBAL_TEAM_NUMBERS])
            ))
            .or_insert_with(Vec::new)
            .push(country.0);
    }
    eprintln!("{ended:?}");
    assert!(
        ended
            .get("Alike")
            .is_some_and(|alike| alike.len() > WORLD.season_end().countries.len() / 2),
        "{ended:?}"
    );
}
