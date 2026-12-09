//! `openswos_core::career::auto_advance`'s leagues against upstream's src/career_status.c
//! `Career_AutoAdvanceLeagueFixtures`: every division of World 1996-97's leagues, started as
//! upstream starts its compiled records, advanced twice on both sides as a loaded career's, what
//! runs varied by division (the season's update, an advance of the career, an international one,
//! or none: the calendar's phases from its key cache, the current one about the league's own, the
//! next one too or none; the season over now and then; a league team highlighted now and then; the
//! league's last match's phase its own now and then), its matches simulated: the competition, the
//! tournament's state, the menus shown (upstream's launchers the oracle's stubs: the league's
//! table sorted, the menu recorded), the career's last matches and simulated flag, the squads and
//! the second generator alike after each advance. An advance past the season's end ours refuses
//! (upstream plays on forever): the division's advances end there.
#![cfg(not(oracle_unavailable))]

mod phase_host;
mod sim_setup;
mod simulated;
mod tournaments;

use std::sync::LazyLock;

use openswos_career_save_resource::CareerScalars;
use openswos_core::career::auto_advance::{
    AdvanceError, Play, Running, Shown, advance_cup, advance_league, advance_stages,
};
use openswos_core::career::match_stats::Game;
use openswos_core::career::state::{
    CareerState, Contests, Markets, SeasonTotals, Teams as CareerTeams,
};
use openswos_core::competition::cup::{CupPlayError, NoComponents, WorldKnockout, start_cup};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league::start_division;
use openswos_core::competition::league::{PlayError, WorldDivision};
use openswos_core::competition::league_phase::PhaseContests;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::schedule::Schedule;
use openswos_core::competition::start::LoadedTeam;
use openswos_core::competition::start::Pitch;
use openswos_core::competition::tournament::{ResetNames, STATE_LEN, StageRules, TournamentState};
use openswos_core::sim::{CAREER_RECORD_LEN, Simulation, formation_orders};
use openswos_core::world::{CompetitionRef, Source, TableContent, World};
use openswos_oracle::Oracle;
use openswos_oracle::career::{ScalarKind, ScalarValue};
use openswos_oracle::cup::{CompiledCupSetup, SelectedTeam};
use openswos_oracle::cup_play::CupMatchSetup;
use openswos_oracle::league::{CompiledRecord, CompiledSetup};
use openswos_oracle::play::{AdvanceCall, AdvanceSetup, Teams};
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_team_resource::TeamControls;
use openswos_test_utils::world_1996_97_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use phase_host::Quiet;
use sim_setup::core_tactics;
use simulated::{
    CAREER_PLACE, CAREER_TEAM, england, england_numbered, generators_alike, squads_alike, variant,
};

/// World 1996-97's package's `WORLD.ini`, its fingerprint none.
const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

/// World 1996-97, from its committed package: its round robins are the ones upstream compiles.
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

/// The name pointer's bytes (an address: the C's own, which its start writes).
const NAME_POINTER: std::ops::Range<usize> = 40..48;

/// The key cache's bytes: two entries of ten, the stride's offset in an entry.
const KEY_CACHE: usize = 20;

/// See [`KEY_CACHE`].
const ENTRY: u8 = 10;

/// The advances each division is given.
const ADVANCES: usize = 2;

/// The scalars' fields the advance reads and writes, set and compared on both sides.
const FIELDS: [&str; 8] = [
    "career_last_match_index_by_competition_slot",
    "team_selection_key_cache",
    "team_selection_key_cache_offset",
    "team_selection_key_cache_index",
    "team_selection_key_cache_count",
    "season_finished",
    "career_match_simulated_flag",
    "pending_foreign_player_count",
];

/// Every division of every country's first league.
fn divisions(world: &World) -> Vec<(CompiledRecord, CompetitionRef, usize)> {
    let mut divisions = Vec::new();
    for table in world.country_tables() {
        let TableContent::Own { leagues, .. } = &table.content else {
            continue;
        };
        if let Some(&league) = leagues.first() {
            for division in 0..world.league(league).record.divisions.len() {
                divisions.push((
                    CompiledRecord::CountryLeague(table.number.0),
                    CompetitionRef::League(league),
                    division,
                ));
            }
        }
    }
    divisions
}

/// `ours` and `theirs` tournament states alike, the name pointer aside.
fn assert_states_alike(ours: &[u8; STATE_LEN], theirs: &[u8; STATE_LEN], what: &str) {
    let mut theirs = *theirs;
    theirs[NAME_POINTER].copy_from_slice(&ours[NAME_POINTER]);
    for (offset, (&mine, &upstream)) in ours.iter().zip(theirs.iter()).enumerate() {
        assert_eq!(mine, upstream, "{what}: state byte {offset}");
    }
}

/// The career club's identity in a competition.
const CAREER_CLUB: i32 = -1;

/// The core's name of identity `identity` among `teams`.
fn name_of(teams: &Teams) -> impl Fn(i32) -> Option<Vec<u8>> + '_ {
    |identity| match identity {
        CAREER_CLUB => Some(teams.career.0.clone()),
        _ => usize::try_from(identity)
            .ok()
            .and_then(|index| teams.selected.get(index))
            .map(|(name, _)| name.clone()),
    }
}

/// `ours` and `theirs` alike, the name pointer aside.
fn assert_alike(ours: &[u8; IMAGE_LEN], theirs: &[u8; IMAGE_LEN], what: &str) {
    let mut theirs = *theirs;
    theirs[NAME_POINTER].copy_from_slice(&ours[NAME_POINTER]);
    for (offset, (&mine, &upstream)) in ours.iter().zip(theirs.iter()).enumerate() {
        assert_eq!(mine, upstream, "{what}: byte {offset}");
    }
}

/// What runs for division `index` (one in five each mode, a fifth none), a team highlighted
/// every third.
fn running(index: usize) -> Running {
    Running {
        season_update: index.is_multiple_of(5),
        career: index % 5 == 1,
        international: index % 5 == 2,
        highlighted: index.is_multiple_of(3),
    }
}

/// The calendar of division `index` about the league's `phase`: its current entry's sort key,
/// the next's (none at the cache's end), the season over now and then, the league's last
/// match's phase.
fn calendar(index: usize, phase: u8) -> CareerScalars {
    let around = |step: usize| {
        phase
            .wrapping_add(u8::try_from(step % 4).expect("small"))
            .wrapping_sub(1)
    };
    let current = around(index);
    let last = index % 4 == 3;
    let mut cache = vec![0; KEY_CACHE];
    cache[1] = current;
    cache[2] = ENTRY;
    cache[usize::from(ENTRY) + 1] = around(index / 3);
    let mut last_matches = vec![0; usize::from(u8::MAX) + 1];
    if index.is_multiple_of(2) {
        last_matches.iter_mut().for_each(|byte| *byte = phase);
    }
    CareerScalars {
        career_last_match_index_by_competition_slot: last_matches,
        team_selection_key_cache: cache,
        team_selection_key_cache_offset: 0,
        team_selection_key_cache_index: 0,
        team_selection_key_cache_count: if last { 1 } else { 2 },
        season_finished: u16::from(index % 7 == 6),
        current_match_players: (0..32).collect(),
        // The career loaded: no career's statistics of the matches (upstream's the oracle
        // skips here; the match day's tests and the season's flow's check them).
        career_loaded_flag: 1,
        ..CareerScalars::default()
    }
}

/// `scalars`' values of [`FIELDS`], as upstream's table holds them.
fn values(
    fields: &[openswos_oracle::career::ScalarField],
    scalars: &CareerScalars,
) -> Vec<(String, ScalarValue)> {
    let all = serde_json::to_value(scalars).expect("the scalars serialise");
    FIELDS
        .iter()
        .map(|&name| {
            let field = fields
                .iter()
                .find(|field| field.name == name)
                .expect("a field");
            let value = &all[name];
            let value = match field.kind {
                ScalarKind::Bytes => {
                    let mut bytes: Vec<u8> = value
                        .as_array()
                        .expect("bytes")
                        .iter()
                        .map(|byte| u8::try_from(byte.as_u64().expect("a byte")).expect("a byte"))
                        .collect();
                    bytes.resize(field.size, 0);
                    ScalarValue::Bytes(bytes)
                }
                ScalarKind::U8
                | ScalarKind::S8
                | ScalarKind::U16
                | ScalarKind::S16
                | ScalarKind::U32
                | ScalarKind::S32 => ScalarValue::Number(value.as_i64().expect("a number")),
                ScalarKind::Text | ScalarKind::Words16 | ScalarKind::Words32 => {
                    panic!("{name}: not a field the advance reads")
                }
            };
            (name.to_owned(), value)
        })
        .collect()
}

/// The [`FIELDS`] of upstream's table now, by name.
fn upstream_fields(oracle: &mut Oracle) -> Vec<(String, ScalarValue)> {
    sorted(
        oracle
            .career_scalars()
            .into_iter()
            .filter(|(name, _)| FIELDS.contains(&name.as_str()))
            .collect(),
    )
}

/// `values` by name.
fn sorted(mut values: Vec<(String, ScalarValue)>) -> Vec<(String, ScalarValue)> {
    values.sort_by(|(one, _), (other, _)| one.cmp(other));
    values
}

#[test]
fn world_1996_97s_leagues_auto_advance_as_upstream_s() {
    let world = &*WORLD;
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    let records = oracle.compiled_tactics();
    let tactics = core_tactics(&records);
    let orders = formation_orders(&tactics);
    let mut before = RunningCompetition::default();
    for ordinal in 0..=u8::MAX >> 2 {
        before.set_league_team(usize::from(ordinal), [0, ordinal]);
    }
    before.set_league_team(CAREER_PLACE, CAREER_TEAM);
    let before = *before.image();
    let state_image = [0; STATE_LEN];
    let (mut advanced, mut menus) = (0, 0);
    for (index, (record, competition, division)) in divisions(world).into_iter().enumerate() {
        let england = england();
        let names = england.names();
        oracle.set_rand2_state(RandState {
            seed: 0,
            xor_index: 0,
            xor_key: 0,
        });
        let started = oracle
            .start_compiled_division(&CompiledSetup {
                before: Box::new(before),
                record,
                division: u16::try_from(division).expect("a few"),
                pitch_type: SEASONAL,
                teams: england.prices(),
                career_team: england.career_prices(),
            })
            .expect("upstream's record");
        let Ok(mut theirs) = started else {
            continue;
        };
        let resolved = WorldDivision::resolve(world, competition, Source::Record, division)
            .expect("a division");
        let mut rng = Rng::default();
        rng.secondary = Generator::default();
        let mut ours = RunningCompetition::from_image(&before);
        start_division(
            &mut ours,
            &resolved.start(Pitch::Seasonal),
            world.schedules(),
            world.splits(),
            england.loader(),
            &mut rng,
        )
        .expect("started");
        let id = world.competition_id(competition).as_str();
        assert_alike(ours.image(), &theirs, &format!("{id} {division}: started"));
        let variant = variant(index);
        oracle.set_simulation(&variant.oracle_session(&england, &records));
        let mut simulation = Simulation::new(
            england.squads.clone(),
            variant.session(&tactics, &orders),
            england.loader(),
        );
        let scalars = calendar(index, ours.view_random_phase());
        oracle
            .set_career_scalars(&values(&fields, &scalars))
            .expect("the fields");
        let mut state = CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: CareerTeams::default(),
            contests: Contests::default(),
            seasons: Vec::new(),
            world: Default::default(),
        };
        let running = running(index);
        let mut our_tournament = TournamentState::from_image(&state_image);
        let mut their_state = Box::new(state_image);
        let schedule = |size: u8| world.schedules().of(competition, size).cloned();
        let loader = england.loader();
        for advance in 0..ADVANCES {
            let what = format!("{id} {division}, advance {advance}");
            let mut split = SplitState::default();
            let mut host = Quiet;
            let mut hooks = NoComponents;
            let names_of = name_of(&names);
            let mut play = Play {
                schedule: &schedule as &dyn Fn(u8) -> Option<Schedule>,
                splits: world.splits(),
                phases: NO_PHASES,
                split: &mut split,
                host: &mut host,
                names: &names_of,
                teams: &*loader,
                hooks: &mut hooks,
                stages: StageRules {
                    reset_names: ResetNames {
                        tournament: b"",
                        league: b"",
                        cup: b"",
                    },
                    own_draw: None,
                    splits: world.splits(),
                    phases: NO_PHASES,
                },
            };
            let mut shown = Vec::new();
            let mut show = |_: &mut RunningCompetition, menu: Shown| shown.push(menu);
            let outcome = advance_league(
                &mut state,
                (&mut ours, &mut our_tournament),
                (&mut play, &mut simulation),
                (running, Game::Career, &mut show),
                &mut rng,
            );
            match outcome {
                Ok(()) => {}
                // Played on past its season's end: upstream plays on forever.
                Err(AdvanceError::League(PlayError::SeasonOver(_))) => break,
                Err(error) => panic!("{what}: {error}"),
            }
            let (image, state_after, their_menus) = oracle
                .auto_advance(&AdvanceSetup {
                    competition: theirs.clone(),
                    state: their_state.clone(),
                    teams: names.clone(),
                    call: AdvanceCall::League,
                    running: (
                        running.career,
                        running.season_update,
                        running.international,
                        running.highlighted,
                    ),
                })
                .unwrap_or_else(|code| panic!("{what}: upstream halts with {code:#06x}"));
            (theirs, their_state) = (image, state_after);
            assert_alike(ours.image(), &theirs, &what);
            assert_states_alike(our_tournament.image(), &their_state, &what);
            let ours_shown: Vec<(u8, u16)> = shown
                .iter()
                .map(|&menu| match menu {
                    Shown::League { view_only } => (0, u16::from(view_only)),
                    Shown::Cup { view_only } => (1, u16::from(view_only)),
                })
                .collect();
            assert_eq!(ours_shown, their_menus, "{what}: the menus");
            menus += ours_shown.len();
            assert_eq!(
                sorted(values(&fields, &state.scalars)),
                upstream_fields(&mut oracle),
                "{what}: the career"
            );
            squads_alike(&mut oracle, &simulation.squads)
                .unwrap_or_else(|error| panic!("{what}: {error}"));
            generators_alike(&mut oracle, &rng).unwrap_or_else(|error| panic!("{what}: {error}"));
            advanced += 1;
        }
    }
    assert!(
        advanced > 0 && menus > 0,
        "{advanced} advances, {menus} menus"
    );
}

/// The country of the career club's team numbers in the stubbed loader.
const CAREER_COUNTRY: u8 = 0xFF;

/// The selected teams the stubbed loader gives, by ordinal.
const SELECTED_TEAMS: usize = 160;

/// A knockout of upstream's tables: its record, the world's competition, whether its copy.
struct Compiled {
    /// Upstream's record.
    record: CompiledRecord,
    /// The world's competition.
    competition: CompetitionRef,
    /// Whether the career's copy is started.
    source: Source,
}

/// Every knockout of World 1996-97 upstream's tables reach: each country table's cups, each
/// career contest played as a knockout, from its record and from its copy, and each play-off.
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
                    source: Source::Record,
                });
            }
        }
    }
    for contest in world.career() {
        let Some(competition) = contest.competition else {
            continue;
        };
        if !is_knockout(competition) {
            continue;
        }
        let comp_id = world.header(competition).comp_id.byte();
        for (source, copy) in [(Source::Record, false), (Source::CareerCopy, true)] {
            records.push(Compiled {
                record: CompiledRecord::CareerContest { comp_id, copy },
                competition,
                source,
            });
        }
    }
    for playoff in world.playoffs() {
        let competition = world
            .competition(&playoff.record.id)
            .expect("the world's play-off");
        records.push(Compiled {
            record: CompiledRecord::Bound(playoff.record.comp.comp_id.byte()),
            competition,
            source: Source::Record,
        });
    }
    records
}

/// The core's view of a selected team.
fn loaded(identity: i32, team: &SelectedTeam) -> LoadedTeam {
    LoadedTeam {
        identity,
        controls: TeamControls::try_from(team.controls).expect("a control"),
        prices: team.prices,
    }
}

/// The loader the stub is: the career club for country 0xFF, else the selected team of the
/// ordinal.
fn loader<'a>(
    teams: &'a [SelectedTeam],
    career_team: &'a SelectedTeam,
) -> impl Fn([u8; 2]) -> Option<LoadedTeam> + 'a {
    move |[country, ordinal]| {
        Some(if country == CAREER_COUNTRY {
            loaded(-1, career_team)
        } else {
            let index = usize::from(ordinal) % SELECTED_TEAMS;
            loaded(i32::try_from(index).expect("160"), &teams[index])
        })
    }
}

/// Whether the port refuses where upstream runs past the bracket, or plays on past the cup's end.
fn past_bracket(error: CupPlayError) -> bool {
    matches!(
        error,
        CupPlayError::NoTies | CupPlayError::NotInOrder(_) | CupPlayError::TiesPastGrid(_)
    )
}

/// The calendar of knockout `index` about its `phase`, as a league's ([`calendar`]).
fn cup_calendar(index: usize, phase: u8) -> CareerScalars {
    calendar(index, phase)
}

#[test]
fn world_1996_97s_knockouts_auto_advance_as_upstream_s() {
    let world = &*WORLD;
    let compiled = compiled_knockouts(world);
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    let records = oracle.compiled_tactics();
    let tactics = core_tactics(&records);
    let orders = formation_orders(&tactics);
    let mut image = RunningCompetition::default();
    for ordinal in 0..=u8::MAX >> 2 {
        image.set_cup_team(usize::from(ordinal), [0, ordinal]);
    }
    image.set_cup_team(CAREER_PLACE, CAREER_TEAM);
    let before = Box::new(*image.image());
    let (mut advanced, mut menus) = (0, 0);
    for (index, compiled) in compiled.iter().enumerate() {
        let england = england();
        let (teams, career_team) = england.selected_teams();
        oracle.set_rand2_state(RandState {
            seed: 0,
            xor_index: 0,
            xor_key: 0,
        });
        let started = oracle
            .start_compiled_cup(&CompiledCupSetup {
                before: before.clone(),
                record: compiled.record,
                pitch_type: SEASONAL,
                teams: teams.clone(),
                career_team,
            })
            .expect("upstream's record");
        let Ok(mut theirs) = started else {
            continue;
        };
        let resolved = WorldKnockout::resolve(world, compiled.competition, compiled.source)
            .expect("a knockout of the world");
        let mut rng = Rng::default();
        rng.secondary = Generator::default();
        let mut ours = RunningCompetition::from_image(&before);
        start_cup(
            &mut ours,
            &resolved.start(Pitch::Seasonal),
            loader(&teams, &career_team),
            &mut NoComponents,
            &mut rng,
        )
        .expect("started");
        let id = world.competition_id(compiled.competition).as_str();
        let variant = variant(index);
        oracle.set_simulation(&variant.oracle_session(&england, &records));
        let mut simulation = Simulation::new(
            england.squads.clone(),
            variant.session(&tactics, &orders),
            england.loader(),
        );
        let scalars = cup_calendar(index, ours.view_random_phase());
        oracle
            .set_career_scalars(&values(&fields, &scalars))
            .expect("the fields");
        let mut state = CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: CareerTeams::default(),
            contests: Contests::default(),
            seasons: Vec::new(),
            world: Default::default(),
        };
        let running = running(index);
        let mut our_tournament = TournamentState::default();
        let mut their_state = Box::new([0; STATE_LEN]);
        let schedule = |_: u8| -> Option<Schedule> { None };
        let cup_loader = loader(&teams, &career_team);
        for advance in 0..ADVANCES {
            if ours.competition_finished() != 0 {
                break;
            }
            let what = format!("{id} ({:?}), advance {advance}", compiled.source);
            let mut split = SplitState::default();
            let mut host = Quiet;
            let mut hooks = NoComponents;
            let no_names = |_: i32| -> Option<Vec<u8>> { None };
            let mut play = Play {
                schedule: &schedule as &dyn Fn(u8) -> Option<Schedule>,
                splits: world.splits(),
                phases: NO_PHASES,
                split: &mut split,
                host: &mut host,
                names: &no_names,
                teams: &cup_loader,
                hooks: &mut hooks,
                stages: StageRules {
                    reset_names: ResetNames {
                        tournament: b"",
                        league: b"",
                        cup: b"",
                    },
                    own_draw: None,
                    splits: world.splits(),
                    phases: NO_PHASES,
                },
            };
            let mut shown = Vec::new();
            let mut show = |_: &mut RunningCompetition, menu: Shown| shown.push(menu);
            let outcome = advance_cup(
                &mut state,
                (&mut ours, &mut our_tournament),
                (&mut play, &mut simulation),
                (running, Game::Career, &mut show),
                &mut rng,
            );
            match outcome {
                Ok(()) => {}
                Err(AdvanceError::Cup(error)) if past_bracket(error) => break,
                Err(error) => panic!("{what}: {error}"),
            }
            let (image, state_after, their_menus) = oracle
                .auto_advance_cup(
                    &CupMatchSetup {
                        competition: theirs.clone(),
                        state: their_state.clone(),
                        teams: teams.clone(),
                        career_team,
                        results: None,
                    },
                    (
                        running.career,
                        running.season_update,
                        running.international,
                        running.highlighted,
                    ),
                )
                .unwrap_or_else(|code| panic!("{what}: upstream halts with {code:#06x}"));
            (theirs, their_state) = (image, state_after);
            assert_alike(ours.image(), &theirs, &what);
            assert_states_alike(our_tournament.image(), &their_state, &what);
            let ours_shown: Vec<(u8, u16)> = shown
                .iter()
                .map(|&menu| match menu {
                    Shown::League { view_only } => (0, u16::from(view_only)),
                    Shown::Cup { view_only } => (1, u16::from(view_only)),
                })
                .collect();
            assert_eq!(ours_shown, their_menus, "{what}: the menus");
            menus += ours_shown.len();
            assert_eq!(
                sorted(values(&fields, &state.scalars)),
                upstream_fields(&mut oracle),
                "{what}: the career"
            );
            squads_alike(&mut oracle, &simulation.squads)
                .unwrap_or_else(|error| panic!("{what}: {error}"));
            generators_alike(&mut oracle, &rng).unwrap_or_else(|error| panic!("{what}: {error}"));
            advanced += 1;
        }
    }
    assert!(
        advanced > 0 && menus > 0,
        "{advanced} advances, {menus} menus"
    );
}

#[test]
fn world_1996_97s_tournaments_auto_advance_as_upstream_s() {
    let world: &World = &tournaments::WORLD;
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    let records = oracle.compiled_tactics();
    let tactics = core_tactics(&records);
    let orders = formation_orders(&tactics);
    let (mut advanced, mut menus) = (0, 0);
    for (index, tournament) in tournaments::tournaments(world).iter().enumerate() {
        // The squads numbered by the tournament's teams: its seeds' own numbers.
        let numbers = tournaments::state_teams(world, tournament);
        let england = england_numbered(&numbers);
        oracle.assign_teams(&numbers);
        let (teams, career_team) = england.selected_teams();
        let names = england.names();
        let loader = england.loader();
        let both = tournaments::start_9697(
            &mut oracle,
            world,
            tournament,
            (&teams, career_team),
            &loader,
        );
        let id = world.competition_id(tournament.competition).as_str();
        let Ok((mut their_state, mut theirs)) = both.upstream else {
            continue;
        };
        both.result
            .unwrap_or_else(|error| panic!("{id}: {error:?}"));
        let (mut our_tournament, mut ours, mut rng) = (both.state, both.competition, both.rng);
        let start = both.resolved.start(Pitch::Seasonal);
        let competition = tournament.competition;
        let schedule = |size: u8| world.schedules().of(competition, size).cloned();
        let variant = variant(index);
        oracle.set_simulation(&variant.oracle_session(&england, &records));
        let mut simulation = Simulation::new(
            england.squads.clone(),
            variant.session(&tactics, &orders),
            england.loader(),
        );
        let scalars = calendar(index, ours.view_random_phase());
        oracle
            .set_career_scalars(&values(&fields, &scalars))
            .expect("the fields");
        let mut state = CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: CareerTeams::default(),
            contests: Contests::default(),
            seasons: Vec::new(),
            world: Default::default(),
        };
        let running = running(index);
        for advance in 0..ADVANCES {
            if our_tournament.current_round_index() != 0 {
                break;
            }
            let what = format!("{id} ({:?}), advance {advance}", tournament.source);
            let mut split = SplitState::default();
            let mut host = Quiet;
            let mut hooks = NoComponents;
            let names_of = name_of(&names);
            let mut play = Play {
                schedule: &schedule as &dyn Fn(u8) -> Option<Schedule>,
                splits: &[],
                phases: NO_PHASES,
                split: &mut split,
                host: &mut host,
                names: &names_of,
                teams: &*loader,
                hooks: &mut hooks,
                stages: start.stage_rules(),
            };
            let mut shown = Vec::new();
            let mut show = |_: &mut RunningCompetition, menu: Shown| shown.push(menu);
            let outcome = advance_stages(
                &mut state,
                (&mut ours, &mut our_tournament),
                (&mut play, &mut simulation),
                (running, Game::Career, &mut show),
                &mut rng,
            );
            match outcome {
                Ok(()) => {}
                Err(AdvanceError::Cup(error)) if past_bracket(error) => break,
                Err(AdvanceError::League(PlayError::SeasonOver(_))) => break,
                Err(error) => panic!("{what}: {error}"),
            }
            let (image, state_after, their_menus) = oracle
                .auto_advance(&AdvanceSetup {
                    competition: theirs.clone(),
                    state: their_state.clone(),
                    teams: names.clone(),
                    call: AdvanceCall::Stages,
                    running: (
                        running.career,
                        running.season_update,
                        running.international,
                        running.highlighted,
                    ),
                })
                .unwrap_or_else(|code| panic!("{what}: upstream halts with {code:#06x}"));
            (theirs, their_state) = (image, state_after);
            assert_alike(ours.image(), &theirs, &what);
            assert_states_alike(our_tournament.image(), &their_state, &what);
            let ours_shown: Vec<(u8, u16)> = shown
                .iter()
                .map(|&menu| match menu {
                    Shown::League { view_only } => (0, u16::from(view_only)),
                    Shown::Cup { view_only } => (1, u16::from(view_only)),
                })
                .collect();
            assert_eq!(ours_shown, their_menus, "{what}: the menus");
            menus += ours_shown.len();
            assert_eq!(
                sorted(values(&fields, &state.scalars)),
                upstream_fields(&mut oracle),
                "{what}: the career"
            );
            squads_alike(&mut oracle, &simulation.squads)
                .unwrap_or_else(|error| panic!("{what}: {error}"));
            generators_alike(&mut oracle, &rng).unwrap_or_else(|error| panic!("{what}: {error}"));
            advanced += 1;
        }
    }
    assert!(
        advanced > 0 && menus > 0,
        "{advanced} advances, {menus} menus"
    );
}
