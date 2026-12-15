//! `openswos_core::competition::states`' state contest in the engine against upstream's
//! src/states.c hooks (`States_StageDays`, `States_StageStart`, `States_Pair`,
//! `States_GroupsEnd`, `States_KnockoutStart`, `States_KnockoutEnd`): World 2026-27's Brazilian
//! states (its install's tables, their calendars and fixed draws of every kind), the state
//! played any, the overrides any (none, a spare of the pools' files, any word), the career club
//! Brazil's or not, a national coach's career or not. A case runs a sequence of hooks over the
//! same contest, the engine's counters, grid, results and team order written before each (the
//! stage's teams, groups and sizes mostly the contest's); after each, the answer, the played
//! ranking, the merit order, the round's list and the competition's image are upstream's.
//! Without upstream's checkout the oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

mod states_harness;

use std::sync::LazyLock;

use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::states::{
    ContestLists, ContestWorld, ENTRIES, MERIT, POOLS, PoolsState, ROUND_LIST, StatesState,
};
use openswos_core::competition::tournament::TournamentState;
use openswos_oracle::Oracle;
use openswos_oracle::states::{self as upstream, ContestHook, HookSetup};
use openswos_world_rules_resource::{StateContest, StateCountry};
use proptest::collection::vec;
use proptest::prelude::*;
use states_harness::{BRAZIL, brazil};

/// The competition id of the career club's state contest (`COMPID_stateContest`).
const COMP_ID: u8 = 247;

/// A team word's ordinal past its file's byte.
const ORDINAL_SHIFT: u32 = 8;

/// The states the tests draw at most (past Brazil's 13).
const STATES_DRAWN: u8 = 16;

/// A list's place of no club.
const NONE: u8 = 0xFF;

/// The rows a stage of no contest's draws from (a contest's clubs at most).
const ROWS: usize = 16;

/// The teams of a stage drawn at most (a tournament's 64).
const TEAMS_DRAWN: i16 = 64;

/// The groups of a stage drawn at most.
const GROUPS_DRAWN: i16 = 4;

/// A group's teams drawn at most.
const GROUP_TEAMS_DRAWN: i16 = 20;

/// The section's progress drawn at most (past a calendar's 72 pair steps).
const PROGRESS_DRAWN: u16 = 80;

/// The sub-round counter drawn at most.
const SUB_ROUND_DRAWN: i16 = 4;

/// The positions of a stage's list (`shuffleAndPad[64]`).
const POSITIONS: usize = 64;

/// The tournament's team order's places (`teamIndexOrder[64]`).
const ORDER: usize = 64;

/// The grid's places a knockout reads (32 clubs).
const GRID: usize = 32;

/// The round results a knockout's end reads (16 ties).
const RESULTS: usize = 16;

/// The hooks a case runs at most.
const STEPS: usize = 8;

/// A stage's teams drawn: the contest's clubs, a draw's, any.
#[derive(Debug, Clone, Copy)]
enum Teams {
    /// The contest's clubs.
    Clubs,
    /// A draw's clubs (modulo its draws).
    Draw(usize),
    /// Any count.
    Any(i16),
}

/// A stage's groups and group size drawn: the first stage's, any.
#[derive(Debug, Clone, Copy)]
enum Groups {
    /// The first stage's.
    First,
    /// Any.
    Any(i16, i16),
}

/// What a step's hook is.
#[derive(Debug, Clone, Copy)]
enum Hook {
    /// `States_StageDays`, of its groups.
    StageDays(Groups),
    /// `States_StageStart`.
    StageStart,
    /// `States_Pair`.
    Pair,
    /// `States_GroupsEnd`.
    GroupsEnd,
    /// `States_KnockoutStart`.
    KnockoutStart,
    /// `States_KnockoutEnd`.
    KnockoutEnd,
}

/// A step: what the engine writes before its hook, and the hook.
#[derive(Debug, Clone)]
struct Step {
    /// The tournament under way the contest (else any id).
    contest: Result<(), u8>,
    /// The stage's teams.
    teams: Teams,
    /// Its groups and group size.
    groups: Groups,
    /// The section's progress.
    progress: u16,
    /// The sub-round counter.
    sub_round: i16,
    /// The tournament's team order (row seeds), when written.
    order: Option<Vec<usize>>,
    /// The grid (row seeds), when written.
    grid: Option<Vec<usize>>,
    /// The round's results.
    results: Vec<u8>,
    /// The hook.
    hook: Hook,
}

/// A case: the overrides' seeds, the state played, the career club, a national coach's, the
/// lists' first state, the stage's list, the steps.
#[derive(Debug, Clone)]
struct Case {
    /// Each override: none, a spare's (its seed), any word.
    overrides: Vec<Option<Result<usize, u16>>>,
    /// `g_stateCup`.
    played: u8,
    /// The career club's ordinal; Brazil's file, else any word.
    club: Result<u8, u16>,
    /// A national coach's career.
    national: bool,
    /// The played ranking: none, or any bytes.
    ranking: Option<Vec<u8>>,
    /// The merit order (row seeds) and its count.
    merit: (Vec<usize>, u8),
    /// The round's list: each none or a row seed.
    round: Vec<Option<usize>>,
    /// The stage's list (`shuffleAndPad`).
    positions: Vec<u8>,
    /// The steps.
    steps: Vec<Step>,
}

fn groups() -> impl Strategy<Value = Groups> {
    prop_oneof![
        3 => Just(Groups::First),
        1 => (0..=GROUPS_DRAWN, 0..=GROUP_TEAMS_DRAWN).prop_map(|(g, n)| Groups::Any(g, n)),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    let teams = prop_oneof![
        2 => Just(Teams::Clubs),
        3 => any::<usize>().prop_map(Teams::Draw),
        1 => (0..=TEAMS_DRAWN).prop_map(Teams::Any),
    ];
    let hook = prop_oneof![
        1 => groups().prop_map(Hook::StageDays),
        1 => Just(Hook::StageStart),
        1 => Just(Hook::Pair),
        2 => Just(Hook::GroupsEnd),
        3 => Just(Hook::KnockoutStart),
        2 => Just(Hook::KnockoutEnd),
    ];
    (
        prop_oneof![9 => Just(Ok(())), 1 => any::<u8>().prop_map(Err)],
        teams,
        groups(),
        (0..PROGRESS_DRAWN, 0..SUB_ROUND_DRAWN),
        prop::option::weighted(0.7, vec(any::<usize>(), ORDER)),
        prop::option::weighted(0.5, vec(any::<usize>(), GRID)),
        vec(any::<u8>(), RESULTS),
        hook,
    )
        .prop_map(
            |(contest, teams, groups, (progress, sub_round), order, grid, results, hook)| Step {
                contest,
                teams,
                groups,
                progress,
                sub_round,
                order,
                grid,
                results,
                hook,
            },
        )
}

fn case() -> impl Strategy<Value = Case> {
    let over = prop_oneof![
        8 => Just(None),
        2 => any::<usize>().prop_map(|spare| Some(Ok(spare))),
        1 => any::<u16>().prop_map(|word| Some(Err(word))),
    ];
    (
        vec(over, POOLS * ENTRIES),
        prop_oneof![1 => any::<u8>(), 9 => 0..STATES_DRAWN],
        prop_oneof![9 => any::<u8>().prop_map(Ok), 1 => any::<u16>().prop_map(Err)],
        prop::bool::weighted(0.1),
        prop::option::weighted(0.25, vec(any::<u8>(), upstream::RANKING_LEN)),
        (
            vec(any::<usize>(), MERIT),
            0..=u8::try_from(MERIT).expect("64"),
        ),
        vec(prop::option::of(any::<usize>()), ROUND_LIST),
        vec(any::<u8>(), POSITIONS),
        vec(step(), 1..=STEPS),
    )
        .prop_map(
            |(overrides, played, club, national, ranking, merit, round, positions, steps)| Case {
                overrides,
                played,
                club,
                national,
                ranking,
                merit,
                round,
                positions,
                steps,
            },
        )
}

/// Brazil's state championships.
static STATES: LazyLock<StateCountry> =
    LazyLock::new(|| brazil(&Oracle::lock().world_2627_states()));

/// The spares of `states`' pool files, as the Mod's words.
fn spares(states: &StateCountry) -> Vec<u16> {
    states
        .pool_files
        .iter()
        .flat_map(|file| {
            file.spares
                .iter()
                .map(|&spare| u16::from(file.file) | u16::from(spare) << ORDINAL_SHIFT)
        })
        .collect()
}

/// The overrides of `case`.
fn overrides(case: &Case, states: &StateCountry) -> [[u16; ENTRIES]; POOLS] {
    let spares = spares(states);
    let mut overrides = [[0; ENTRIES]; POOLS];
    for (over, seed) in overrides.as_flattened_mut().iter_mut().zip(&case.overrides) {
        *over = match seed {
            None => 0,
            Some(Ok(spare)) => spares[spare % spares.len()],
            Some(Err(word)) => *word,
        };
    }
    overrides
}

/// The contest of the state played, when one of Brazil's.
fn contest<'s>(case: &Case, states: &'s StateCountry) -> Option<&'s StateContest> {
    states
        .states
        .get(usize::from(case.played))
        .map(|state| &state.contest)
}

/// The step's writes before its hook: the tournament's id and order, the stage's counters, its
/// grid and results.
fn write(
    step: &Step,
    played: Option<&StateContest>,
    (tournament, competition): (&mut TournamentState, &mut RunningCompetition),
) {
    let rows = played.map_or(ROWS, |contest| contest.teams.len());
    let row = |seed: usize| u8::try_from(seed % rows).expect("32 rows at most");
    tournament.set_comp_id(match step.contest {
        Ok(()) => COMP_ID,
        Err(id) => id,
    });
    if let Some(order) = &step.order {
        for (place, &seed) in order.iter().enumerate() {
            tournament.set_team_index(place, row(seed));
        }
    }
    let clubs = i16::try_from(rows).expect("32 clubs at most");
    let teams = match (step.teams, played) {
        (Teams::Clubs, _) => clubs,
        (Teams::Draw(seed), Some(contest)) if !contest.draws.is_empty() => {
            let draw = &contest.draws[seed % contest.draws.len()];
            i16::try_from(draw.codes.len()).expect("32 clubs at most")
        }
        (Teams::Draw(_), _) => clubs,
        (Teams::Any(teams), _) => teams,
    };
    competition.set_num_teams(teams);
    let (groups, per_group) = sizes(step.groups, played);
    competition.set_match_pairs_per_round(groups);
    competition.set_total_matches_in_round(per_group);
    competition.set_section_matches_progress(step.progress);
    competition.set_sub_round_counter(step.sub_round);
    if let Some(grid) = &step.grid {
        for (place, &seed) in grid.iter().enumerate() {
            competition.set_grid_pairing(place, row(seed));
        }
    }
    for (tie, &result) in step.results.iter().enumerate() {
        competition.set_cup_round_result(tie, result);
    }
}

/// The groups and group size `groups` names.
fn sizes(groups: Groups, played: Option<&StateContest>) -> (i16, i16) {
    match (groups, played.and_then(|contest| contest.stages.first())) {
        (Groups::First, Some(first)) => (i16::from(first.groups), i16::from(first.clubs)),
        (Groups::First, None) => (1, i16::try_from(ROWS).expect("16 rows")),
        (Groups::Any(groups, per_group), _) => (groups, per_group),
    }
}

/// Our lists as upstream keeps them.
fn lists(career: &StatesState) -> upstream::ContestLists {
    upstream::ContestLists {
        ranking: career.played_ranking,
        merit: career.lists.merit,
        merit_count: career.lists.merit_count,
        round: career.lists.round,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_state_contests_hooks_are_upstream_s(case in case()) {
        let states = &*STATES;
        let mut oracle = Oracle::lock();
        let overrides = overrides(&case, states);
        let career_team = match case.club {
            Ok(ordinal) => u16::from(BRAZIL) << ORDINAL_SHIFT | u16::from(ordinal),
            Err(word) => word,
        };
        let played = contest(&case, states);
        let rows = played.map_or(ROWS, |contest| contest.teams.len());
        let row = |seed: usize| u8::try_from(seed % rows).expect("32 rows at most");
        let mut merit = [0; MERIT];
        for (at, &seed) in merit.iter_mut().zip(&case.merit.0) {
            *at = row(seed);
        }
        let mut round = [NONE; ROUND_LIST];
        for (at, seed) in round.iter_mut().zip(&case.round) {
            *at = seed.map_or(NONE, row);
        }
        let mut ranking = [0; upstream::RANKING_LEN];
        if let Some(bytes) = &case.ranking {
            ranking.copy_from_slice(bytes);
        }
        let mut career = StatesState {
            pools: PoolsState {
                overrides,
                ..PoolsState::default()
            },
            played: (case.played != NONE).then_some(case.played),
            played_ranking: ranking,
            lists: ContestLists {
                merit,
                merit_count: case.merit.1,
                round,
            },
            ..StatesState::default()
        };
        // The career's country's states (`career_states`): none for a national coach's or
        // another country's club.
        let own = !case.national && career_team >> ORDINAL_SHIFT == u16::from(BRAZIL);
        let mut competition = RunningCompetition::default();
        for (position, &row) in case.positions.iter().enumerate() {
            competition.set_shuffle_and_pad(position, row);
        }
        let mut tournament = TournamentState::default();
        for (index, step) in case.steps.iter().enumerate() {
            write(step, played, (&mut tournament, &mut competition));
            let hook = match step.hook {
                Hook::StageDays(groups) => {
                    let (groups, per_group) = sizes(groups, played);
                    ContestHook::StageDays {
                        groups: groups.cast_unsigned(),
                        per_group: per_group.cast_unsigned(),
                    }
                }
                Hook::StageStart => ContestHook::StageStart,
                Hook::Pair => ContestHook::Pair,
                Hook::GroupsEnd => ContestHook::GroupsEnd,
                Hook::KnockoutStart => ContestHook::KnockoutStart,
                Hook::KnockoutEnd => ContestHook::KnockoutEnd,
            };
            let read = oracle.states_hook(&HookSetup {
                overrides,
                played: case.played,
                lists: lists(&career),
                career_team,
                national: case.national,
                tournament: Box::new(*tournament.image()),
                competition: Box::new(*competition.image()),
                hook,
            });
            let world = ContestWorld {
                comp_id: COMP_ID,
                states: own.then_some(states),
                tournament: tournament.comp_id(),
            };
            let (answer, rows) = match hook {
                ContestHook::StageDays { groups, per_group } => (
                    i32::from(career.stage_days(&world, groups, per_group).unwrap_or(0)),
                    None,
                ),
                ContestHook::StageStart => {
                    career.stage_start(&world, &mut competition);
                    (0, None)
                }
                ContestHook::Pair => {
                    let rows = career.pair(&world, &competition).expect("a match counted");
                    (i32::from(rows.is_some()), rows)
                }
                ContestHook::GroupsEnd => {
                    career
                        .groups_end(&world, &tournament, &competition)
                        .expect("its rows the contest's clubs");
                    (0, None)
                }
                ContestHook::KnockoutStart => {
                    career.knockout_start(&world, &mut competition);
                    (0, None)
                }
                ContestHook::KnockoutEnd => {
                    career.knockout_end(&world, &competition);
                    (0, None)
                }
            };
            prop_assert_eq!(answer, read.answer, "step {}'s answer", index);
            prop_assert_eq!(rows, read.rows, "step {}'s rows", index);
            prop_assert_eq!(lists(&career), read.lists, "step {}'s lists", index);
            prop_assert!(
                competition.image() == &*read.competition,
                "step {}'s competition",
                index
            );
        }
    }
}
