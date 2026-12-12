//! `openswos_core::career::from_record::advance_from_record`'s cups against upstream's
//! src/career_status.c `Career_AutoAdvanceCupCompetitionFromRecord`: each knockout of World
//! 1996-97's country tables and career contests advanced from its record on both sides as a loaded
//! career's (what runs varied: the season's update, an advance of the career, an international
//! one), its teams selected from synthetic team files (its listed teams' files, or its own file's
//! clubs of a few regions; a division's now and then the career club's), its matches simulated (upstream's loader the career's held teams):
//! the competition, the tournament's state, the menus shown, the career, the squads and the
//! second generator after alike; likewise each of its career contests' tournaments (but those
//! whose lists their seasons fill: the qualifiers') and each division of its country leagues.
//! Cases ours refuses (a draw of no team left, a bracket's or a season's end: upstream draws or
//! plays on forever) are left out.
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
use openswos_common::{BugFixes, TeamFileNumber};
use openswos_core::career::auto_advance::{AdvanceError, Running, Shown};
use openswos_core::career::from_record::{
    FromRecord, FromRecordError, RecordPlay, RecordStart, advance_from_record,
};
use openswos_core::career::match_stats::Game;
use openswos_core::career::params::CareerParams;
use openswos_core::career::selection::{SELECTED_TEAMS, SelectionError, SelectionWorld, Spec};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, TeamFile, Teams};
use openswos_core::career::team_file::{TeamFiles, TeamReader};
use openswos_core::competition::cup::{CupPlayError, NoComponents};
use openswos_core::competition::league::split::Split;
use openswos_core::competition::league_phase::PhaseContests;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_core::sim::{RECORD_LEN, Simulation, Squads, formation_orders};
use openswos_core::world::WorldDivision;
use openswos_core::world::WorldKnockout;
use openswos_core::world::WorldTournament;
use openswos_core::world::{CompetitionRef, Source, TEAM_FILES, TableContent, World};
use openswos_oracle::Oracle;
use openswos_oracle::league::CompiledRecord;
use openswos_oracle::play::FromRecordCall;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_test_utils::world_1996_97_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use openswos_world_rules_resource::league_splits::table;
use openswos_world_rules_resource::{
    LeagueSplit, PointsRule, RegionWeights, SplitGroup, SplitPair, SplitStage,
};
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
    World::with_fixes(&opened.package, BugFixes::UPSTREAM_RIGS).expect("a valid world")
});

/// The session's pitch (upstream's seasonal type).
const SEASONAL: u16 = 0xFFFE;

/// No league phase.
const NO_PHASES: &PhaseContests = &PhaseContests::none();

/// The name pointer's bytes (an address: the C's own).
const NAME_POINTER: std::ops::Range<usize> = 40..48;

/// A team record's league's offset.
const LEAGUE_AT: usize = 25;

/// A team file's clubs drawn from (its regions 0 to 4 in turn).
const FILE_CLUBS: u8 = 80;

/// The regions a file's clubs are of.
const REGIONS: u8 = 5;

/// The listed teams' files' clubs past their highest ordinal listed.
const SPARE: u8 = 3;

/// A division's file's first ordinal.
const ORDINAL_OFFSET: u8 = 7;

/// The selected teams counted before the advance (its selection counts none again).
const COUNTED_BEFORE: u16 = 3;

/// A split's first day's week: no division's first month.
const FIRST_WEEK: u8 = 50;

/// The club's number: of no file the competitions list.
const CLUB: u16 = 0xFE01;

/// None (no menus' current team, no job accepted).
const NONE: u16 = u16::MAX;

/// A world of the test's files, amending none.
struct Files(Vec<(u8, Vec<[u8; RECORD_LEN]>)>);

impl TeamFiles for Files {
    fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        self.0
            .iter()
            .find(|(file, _)| *file == number)
            .map(|(_, records)| records.clone())
    }

    fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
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

/// The English cup's and league cup's ids (`COMPID_englishCup`, `COMPID_englishLeagueCup`).
const ENGLISH_CUP: u8 = 118;

/// See [`ENGLISH_CUP`].
const ENGLISH_LEAGUE_CUP: u8 = 119;

/// The world's competition of id `id`.
fn alias(world: &World, id: &str) -> CompetitionRef {
    world
        .competition(&openswos_competitions_json_resource::SymbolId(
            id.to_owned(),
        ))
        .expect("the world's record")
}

/// A knockout of upstream's tables: its record, the world's competition.
struct Compiled {
    /// Upstream's record.
    record: CompiledRecord,
    /// The world's cup.
    competition: CompetitionRef,
}

/// Every knockout of World 1996-97's country tables and career contests (from their records).
fn compiled_knockouts(world: &World) -> Vec<Compiled> {
    let is_knockout =
        |competition| WorldKnockout::resolve(world, competition, Source::Record).is_ok();
    let mut records = Vec::new();
    for table in world.country_tables() {
        let TableContent::Own { cups, .. } = &table.content else {
            continue;
        };
        for (slot, &cup) in cups.iter().enumerate() {
            let competition = CompetitionRef::Cup(cup);
            if is_knockout(competition) {
                records.push(Compiled {
                    record: CompiledRecord::CountryCup {
                        country: table.number.0,
                        slot,
                    },
                    competition,
                });
            }
        }
    }
    for contest in world.career() {
        let Some(competition @ CompetitionRef::Cup(_)) = contest.competition else {
            continue;
        };
        if !is_knockout(competition) {
            continue;
        }
        let comp_id = world.header(competition).comp_id.byte();
        records.push(Compiled {
            record: CompiledRecord::CareerContest {
                comp_id,
                copy: false,
            },
            competition,
        });
    }
    records
}

/// What runs for knockout `index`: the season's update, an advance of the career, an
/// international advance, in turn.
fn running(index: usize) -> Running {
    Running {
        season_update: index.is_multiple_of(3),
        career: index % 3 == 1,
        international: index % 3 == 2,
        highlighted: false,
    }
}

/// Whether ours refuses for a reason upstream draws or plays on forever for.
fn legitimate(error: &FromRecordError) -> bool {
    matches!(
        error,
        FromRecordError::Selection(SelectionError::NoTeams)
            | FromRecordError::Advance(AdvanceError::Cup(
                CupPlayError::NoTies | CupPlayError::NotInOrder(_) | CupPlayError::TiesPastGrid(_)
            ))
    )
}

/// What every case reads: the oracle, the world, the tactics, the selection's weights, the
/// numbering and the files' bases.
struct Env<'w> {
    /// The oracle.
    oracle: Oracle,
    /// The scalars' fields.
    fields: Vec<openswos_oracle::career::ScalarField>,
    /// World 1996-97.
    world: &'w World,
    /// Upstream's compiled tactics' records.
    records: Vec<[u8; openswos_oracle::sim::TACTICS_LEN]>,
    /// The regions' weights.
    weights: RegionWeights,
    /// The world's numbering.
    numbering: openswos_core::world::TeamNumbering,
    /// Each team file's first global number.
    bases: Vec<u16>,
}

/// A case: upstream's record and call, ours start and spec, the record's id, the files it reads
/// (each's clubs: their regions by ordinal, or a league's divisions' counts).
struct Case<'a> {
    /// Upstream's record.
    record: CompiledRecord,
    /// Upstream's call.
    call: FromRecordCall,
    /// Ours.
    from: FromRecord<'a>,
    /// The files: each's clubs, of regions by ordinal (`None`) or of divisions by these counts.
    files: BTreeMap<u8, (u8, Option<Vec<u8>>)>,
    /// Its index (what runs, the seeds).
    index: usize,
    /// The career club's number (playing in it now and then).
    club: u16,
    /// Its name.
    id: String,
    /// The world's split divisions.
    splits: Vec<LeagueSplit>,
}

/// Whether ours refuses for a reason upstream draws or plays on forever for.
fn legitimate_any(error: &FromRecordError) -> bool {
    legitimate(error)
        || matches!(
            error,
            FromRecordError::Advance(AdvanceError::League(
                openswos_core::competition::league::PlayError::SeasonOver(_)
            ))
        )
}

/// `case` advanced on both sides: whether it was (not refused), each side alike after.
fn check(env: &mut Env<'_>, case: &Case<'_>) -> bool {
    let Env {
        oracle,
        fields,
        world,
        records,
        weights,
        numbering,
        bases,
    } = env;
    let tactics = core_tactics(records);
    let orders = formation_orders(&tactics);
    let england = england();
    let templates: Vec<[u8; RECORD_LEN]> = england
        .squads
        .selected
        .iter()
        .map(|team| team.image().try_into().expect("a record"))
        .collect();
    let world_files: Vec<(u8, Vec<[u8; RECORD_LEN]>)> = case
        .files
        .iter()
        .map(|(&file, (clubs, divisions))| {
            let records = match divisions {
                None => (0..*clubs)
                    .map(|ordinal| club(&templates, file, ordinal))
                    .collect(),
                Some(counts) => {
                    let mut records = Vec::new();
                    // Ordinals past the selection's places (its teams' identities not theirs).
                    let mut ordinal = ORDINAL_OFFSET;
                    for (division, &count) in counts.iter().enumerate() {
                        for _ in 0..count {
                            let mut record = club(&templates, file, ordinal);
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
        .collect();
    oracle.set_world_team_files(world_files.clone(), bases.clone());
    let index = case.index;
    let variant = variant(index);
    let session = variant.oracle_session(&england, records);
    let scalars = CareerScalars {
        sel_team_number: case.club,
        current_team_number: NONE,
        team_no_offer_accepted: NONE,
        season_playing: u8::try_from(index % 7).expect("small"),
        view_random_phase: u8::try_from(index % 11).expect("small"),
        random_seed: u16::try_from(index * 31 % 997).expect("small"),
        game_type: session.game_type,
        pitch_type: SEASONAL,
        current_match_players: (0..32).collect(),
        ..CareerScalars::default()
    };
    let drawn = CareerState {
        scalars,
        club: Box::new([0; openswos_core::sim::CAREER_RECORD_LEN]),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams {
            selected: vec![[0; RECORD_LEN]; SELECTED_TEAMS].into(),
            // A stale copy of its first file loaded (its records none): the advance's loads anew.
            file: case.files.keys().next().map(|&number| TeamFile {
                number,
                records: vec![[0; RECORD_LEN]; 2].into(),
            }),
            ..Teams::default()
        },
        contests: Contests::default(),
        seasons: Vec::new().into(),
        world: Default::default(),
    };
    let mut drawn = drawn;
    drawn.scalars.num_selected_teams_inner = COUNTED_BEFORE;
    load(oracle, fields, &drawn).expect("the career");
    oracle.set_simulation(&session);
    let seed = u8::try_from(index % 256).expect("a byte");
    oracle.set_rand2_state(RandState {
        seed,
        xor_index: seed,
        xor_key: 0,
    });
    // The club's record its number's (as the session's career club is England's).
    let mut club_record: [u8; openswos_oracle::career::CLUB_RECORD] =
        *read(oracle, fields).expect("the career read").club;
    club_record[..2].copy_from_slice(&case.club.to_be_bytes());
    oracle.set_career_club(&club_record);
    let state = read(oracle, fields).expect("the career read");
    let files = Files(world_files);
    let reader = TeamReader {
        files: &files,
        numbering,
        game: Game::Career,
        auto_advance: false,
    };
    let selection = SelectionWorld {
        cup_weights: &weights.cup,
        tournament_weights: &weights.tournament,
        second_file: |_: u8| None,
    };
    let schedule = |competition: &RunningCompetition| world.round_robin(competition).cloned();
    let splits: Vec<Split> = case
        .splits
        .iter()
        .map(|split| Split::new(split.clone()).expect("a split"))
        .collect();
    let mut host = Quiet;
    let mut hooks = NoComponents;
    let mut play = RecordPlay {
        reader: &reader,
        selection: &selection,
        schedules: world.schedules(),
        schedule: &schedule,
        splits: &splits,
        phases: NO_PHASES,
        host: &mut host,
        hooks: &mut hooks,
        wages: &CareerParams::default(),
    };
    let mut simulation = Simulation::new(
        Squads {
            selected: Vec::new(),
            career: None,
        },
        variant.session(&tactics, &orders),
        england.loader(),
    );
    let tables: Vec<(u8, u8, Vec<u8>)> = case
        .splits
        .iter()
        .map(|split| {
            let bytes = table::encode(split, 0).expect("a table");
            (split.country, split.division, bytes)
        })
        .collect();
    oracle.set_league_splits(&tables);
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
    let mut shown = Vec::new();
    let mut show = |_: &mut RunningCompetition, menu: Shown| shown.push(menu);
    let id = &case.id;
    let outcome = advance_from_record(
        &mut ours,
        (&mut competition, &mut tournament),
        (&case.from, &mut play),
        (&mut simulation, running, Game::Career),
        &mut show,
        &mut rng,
    );
    if let Err(error) = &outcome {
        assert!(legitimate_any(error), "{id}: refused: {error}");
        return false;
    }
    let (image, state_after, menus) = oracle
        .advance_from_record(
            case.record,
            case.call,
            (
                (
                    running.career,
                    running.season_update,
                    running.international,
                    running.highlighted,
                ),
                SEASONAL,
            ),
        )
        .expect("upstream's record")
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    let mut theirs = *image;
    theirs[NAME_POINTER].copy_from_slice(&competition.image()[NAME_POINTER]);
    for (offset, (&mine, &upstream)) in competition.image().iter().zip(theirs.iter()).enumerate() {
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
    let theirs_career = read(oracle, fields).expect("the career read");
    assert_eq!(theirs_career, ours, "{id}: the career after");
    true
}

/// The environment of the checks.
fn env(world: &World) -> Env<'_> {
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    let records = oracle.compiled_tactics();
    let weights = *squad_names::WORLD.region_weights();
    let numbering = squad_names::WORLD.team_numbering().clone();
    let bases: Vec<u16> = (0..TEAM_FILES)
        .map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file"))))
        .collect();
    Env {
        oracle,
        fields,
        world,
        records,
        weights,
        numbering,
        bases,
    }
}

/// The listed teams' files, each its clubs past the highest ordinal listed.
fn listed_files(listed: &[u16]) -> BTreeMap<u8, (u8, Option<Vec<u8>>)> {
    let mut files: BTreeMap<u8, (u8, Option<Vec<u8>>)> = BTreeMap::new();
    for &team in listed {
        let [file, ordinal] = team.to_be_bytes();
        let entry = files.entry(file).or_insert((0, None));
        entry.0 = entry.0.max(ordinal.saturating_add(SPARE));
    }
    files
}

/// The numbers of `seeds`, the first `count`.
fn numbers(seeds: &[openswos_common::TeamId], count: u8) -> Vec<u16> {
    seeds
        .iter()
        .map(|seed| u16::from_be_bytes([seed.file.0, seed.ordinal.0]))
        .take(usize::from(count))
        .collect()
}

#[test]
fn world_1996_97s_cups_advance_from_their_records_as_upstream_s() {
    let world = &*WORLD;
    let mut env = env(world);
    let (mut advanced, mut refused) = (0, 0);
    for (index, compiled) in compiled_knockouts(world).iter().enumerate() {
        // Upstream advances the English cups' second records for the first ones: the world's.
        let advanced_cup = match world.header(compiled.competition).comp_id.byte() {
            ENGLISH_CUP => alias(world, "_englishCup_1"),
            ENGLISH_LEAGUE_CUP => alias(world, "_englishLeagueCup_1"),
            _ => compiled.competition,
        };
        let header = world.header(advanced_cup);
        let CompetitionRef::Cup(cup) = advanced_cup else {
            continue;
        };
        let teams = world.cup(cup).record.teams.byte();
        let listed = numbers(&world.cup(cup).seeds, teams);
        let by_list = header.team_list_offset.byte() != 0;
        let files = if by_list {
            listed_files(&listed)
        } else {
            BTreeMap::from([(header.team_number.byte(), (FILE_CLUBS, None))])
        };
        let resolved = WorldKnockout::resolve(world, advanced_cup, Source::Record)
            .expect("a knockout of the world");
        let start = resolved.start(Pitch::Seasonal);
        let spec = if by_list {
            Spec::Listed(&listed)
        } else {
            Spec::Cup {
                file: header.team_number.byte(),
                teams: i16::from(teams.cast_signed()),
            }
        };
        let case = Case {
            record: compiled.record,
            call: FromRecordCall::Cup,
            from: FromRecord {
                start: RecordStart::Cup(&start),
                spec,
                comp_id: header.comp_id.byte(),
            },
            files,
            index,
            club: CLUB,
            id: world
                .competition_id(compiled.competition)
                .as_str()
                .to_owned(),
            splits: Vec::new(),
        };
        if check(&mut env, &case) {
            advanced += 1;
        } else {
            refused += 1;
        }
    }
    assert!(advanced > 0, "{advanced} advanced, {refused} refused");
}

#[test]
fn world_1996_97s_tournaments_advance_from_their_records_as_upstream_s() {
    let world = &*WORLD;
    let mut env = env(world);
    let (mut advanced, mut refused) = (0, 0);
    for (index, contest) in world.career().iter().enumerate() {
        let Some(competition @ CompetitionRef::Tournament(tournament)) = contest.competition else {
            continue;
        };
        let header = world.header(competition);
        let record = &world.tournament(tournament).record;
        let teams = record
            .rounds
            .first()
            .map_or(0, |round| round.team_count.byte());
        let listed = numbers(&world.tournament(tournament).seeds, teams);
        let by_list = header.team_list_offset.byte() != 0;
        // A list its season fills (the qualifiers'): left out.
        if by_list && listed.len() < usize::from(teams) {
            continue;
        }
        let files = if by_list {
            listed_files(&listed)
        } else {
            BTreeMap::from([(header.team_number.byte(), (FILE_CLUBS, None))])
        };
        let Ok(resolved) = WorldTournament::resolve(world, competition, Source::Record) else {
            continue;
        };
        let start = resolved.start(Pitch::Seasonal);
        let spec = if by_list {
            Spec::Listed(&listed)
        } else {
            Spec::Tournament {
                file: header.team_number.byte(),
                teams: i16::from(teams.cast_signed()),
            }
        };
        let comp_id = header.comp_id.byte();
        let case = Case {
            record: CompiledRecord::CareerContest {
                comp_id,
                copy: false,
            },
            call: FromRecordCall::League,
            from: FromRecord {
                start: RecordStart::Tournament(&start),
                spec,
                comp_id,
            },
            files,
            index,
            club: CLUB,
            id: world.competition_id(competition).as_str().to_owned(),
            splits: Vec::new(),
        };
        if check(&mut env, &case) {
            advanced += 1;
        } else {
            refused += 1;
        }
    }
    assert!(advanced > 0, "{advanced} advanced, {refused} refused");
}

/// A split of `country`'s first division of `clubs` clubs, an even number: one meeting each,
/// then a day of the final table's neighbours, its days from week `first_week` on.
fn split_of(country: u8, clubs: u8, first_week: u8) -> LeagueSplit {
    let days_before = clubs - 1;
    LeagueSplit {
        country,
        division: 0,
        clubs,
        cycles: 2,
        days_before,
        days: vec![
            (0..clubs / 2)
                .map(|pair| SplitPair {
                    home: pair * 2,
                    away: pair * 2 + 1,
                    matrix: false,
                })
                .collect(),
        ],
        weeks: Some((first_week..=first_week + days_before).collect()),
        stages: vec![SplitStage {
            first_day: 0,
            groups: vec![SplitGroup {
                first: 0,
                size: clubs,
                points: PointsRule::Kept,
            }],
            reset: false,
            keep: false,
            rows: false,
            wins: false,
            hosts: None,
            places: None,
            members: None,
            stage_title: None,
            table: None,
            annual: false,
        }],
    }
}

#[test]
fn split_divisions_advance_from_their_records_as_upstream_s() {
    divisions_advance(&|country, division, clubs| {
        (division == 0 && clubs.is_multiple_of(2) && clubs <= 24)
            .then(|| split_of(country, clubs, FIRST_WEEK))
    });
}

#[test]
fn world_1996_97s_divisions_advance_from_their_records_as_upstream_s() {
    divisions_advance(&|_, _, _| None);
}

/// Each division of World 1996-97's country leagues advanced on both sides, split as `split_of`
/// a country's division of some clubs says.
fn divisions_advance(split_of: &dyn Fn(u8, u8, u8) -> Option<LeagueSplit>) {
    let world = &*WORLD;
    let mut env = env(world);
    let (mut advanced, mut refused) = (0, 0);
    let mut index = 0;
    for table in world.country_tables() {
        let TableContent::Own { leagues, .. } = &table.content else {
            continue;
        };
        let Some(&league) = leagues.first() else {
            continue;
        };
        let competition = CompetitionRef::League(league);
        let header = world.header(competition);
        let record = &world.league(league).record;
        let counts: Vec<u8> = record
            .divisions
            .iter()
            .map(|division| division.teams.byte())
            .collect();
        for division in 0..counts.len() {
            index += 1;
            let Ok(resolved) = WorldDivision::resolve(world, competition, Source::Record, division)
            else {
                continue;
            };
            let start = resolved.start(Pitch::Seasonal);
            let file = header.team_number.byte();
            let division_byte = u8::try_from(division).expect("few");
            let split = split_of(file, division_byte, counts[division]);
            let case = Case {
                record: CompiledRecord::CountryLeague(table.number.0),
                call: FromRecordCall::International(u16::from(division_byte)),
                from: FromRecord {
                    start: RecordStart::Division(&start),
                    spec: Spec::Division {
                        file,
                        division: division_byte,
                        teams: i16::from(counts[division].cast_signed()),
                    },
                    comp_id: header.comp_id.byte(),
                },
                files: BTreeMap::from([(file, (0, Some(counts.clone())))]),
                index,
                // Now and then the career club the division's first club (playing in it), but in
                // a split one: its last match's flag, which upstream's season's update writes
                // and ours does not, never read there (no career's club plays in a league
                // advanced from its record).
                club: if split.is_none() && index.is_multiple_of(3) && division == 0 {
                    u16::from_be_bytes([file, ORDINAL_OFFSET])
                } else {
                    CLUB
                },
                id: format!("{} {division}", world.competition_id(competition).as_str()),
                splits: split.into_iter().collect(),
            };
            if check(&mut env, &case) {
                advanced += 1;
            } else {
                refused += 1;
            }
        }
    }
    assert!(advanced > 0, "{advanced} advanced, {refused} refused");
}
