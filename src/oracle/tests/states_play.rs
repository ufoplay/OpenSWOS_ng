//! The career club's state contest in the engine against upstream's (src/states.c's hooks run
//! where upstream's engine runs them, World 2026-27's tables answering): a Brazilian state's
//! contest of World 2026-27 (its record as the career writes it: its stages, round bytes and
//! clubs, the overrides none or a spare's) started (its first stage's days on its calendar,
//! its calendar's matches), its first stage played (its calendar's pairs, then the game's
//! round robin), ended (its merit order, the played ranking), its knockouts drawn by its fixed
//! draws (labels, merit positions, its ties' winners and byes; the better placed at home) and
//! played to the final; at every step both images alike, the second generators alike, and the
//! contest's lists alike, each club once in the tournament's order after every stage. Without
//! upstream's checkout the oracle is not built and these tests
//! are not either.
#![cfg(not(oracle_unavailable))]

mod given;
mod phase_host;
mod states_harness;
mod tournaments;

use std::sync::LazyLock;

use given::Given;
use openswos_core::competition::cup::NoComponents;
use openswos_core::competition::cup::{next_round, play_cup_match};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league::{Components, LeagueRules, play_result};
use openswos_core::competition::league_phase::{
    CLUBS, Cards, CareerResult, PhaseContests, PhaseHost,
};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::states::{ContestHost, ENTRIES, POOLS, PoolsState, StatesState};
use openswos_core::competition::table::{Score, TableTeams, TeamNumbers};
use openswos_core::competition::tournament::{
    Advance, ResetNames, STATE_LEN, SeedRoom, TournamentStart, TournamentState, next_stage,
    start_tournament,
};
use openswos_core::competition::value::Prices;
use openswos_oracle::Oracle;
use openswos_oracle::cup::SelectedTeam;
use openswos_oracle::cup_play::{CachedResults, CupMatchSetup};
use openswos_oracle::play::{ResultSetup, Teams};
use openswos_oracle::rng::RandState;
use openswos_oracle::stage::StageSetup;
use openswos_oracle::states::{self as upstream, EngineSetup};
use openswos_oracle::tournament::{TournamentBytes, TournamentSetup};
use openswos_rng::{Generator, Rng};
use openswos_world_rules_resource::StateCountry;
use proptest::collection::vec;
use proptest::prelude::*;
use states_harness::{BRAZIL, brazil};
use tournaments::{
    DIY_CUP, DIY_LEAGUE, DIY_TOURNAMENT, NAME_POINTER, SEASONAL, SELECTED_TEAMS, TOURNAMENT, WORLD,
    core_record_in, selected, selected_loader,
};

/// The competition id of the career club's state contest (`COMPID_stateContest`).
const COMP_ID: u8 = 247;

/// The template's substitutes and a win's points (`_euroCup`'s `subsAndPointsForWin`).
const SUBSTITUTES: u8 = 0x35;

/// The template's header bytes past its months: its names' offset, its reserved byte, its
/// teams' list (`_euroCup`'s).
const TEMPLATE_BYTES: [u8; 3] = [35, 0, 41];

/// The header's team file of none (`teamNumber` -1).
const NO_TEAM_FILE: u8 = 0xFF;

/// A team word's ordinal past its file's byte.
const ORDINAL_SHIFT: u32 = 8;

/// The bytes of a stage in a record: its teams, its groups, its teams a group.
const STAGE_BYTES: usize = 3;

/// The stages a record holds.
const STAGES: usize = 6;

/// The career club's global team number here.
const CAREER_NUMBER: u16 = 1000;

/// The most matches a tournament plays here before it is called endless.
const MAX_MATCHES: usize = 1000;

/// The match from which every result is decisive, so replays end.
const DECISIVE_FROM: usize = 400;

/// The bytes of a name a team record holds (its 17, a 0 last).
const NAME_LEN: usize = 16;

/// Brazil's state championships.
static STATES: LazyLock<StateCountry> =
    LazyLock::new(|| brazil(&Oracle::lock().world_2627_states()));

/// The table's view of the clubs: their names, their team words and global numbers, their
/// squads' prices.
struct Clubs<'a> {
    /// The names and numbers.
    names: &'a Teams,
    /// The selected clubs.
    teams: &'a [SelectedTeam],
}

impl TableTeams for Clubs<'_> {
    fn name(&self, identity: i32) -> Option<Vec<u8>> {
        Some(match usize::try_from(identity) {
            Ok(index) => self.names.selected.get(index)?.0.clone(),
            Err(_) => self.names.career.0.clone(),
        })
    }

    fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
        let index = usize::try_from(identity).ok()?;
        let (_, global) = self.names.selected.get(index)?;
        Some(TeamNumbers {
            word: u16::from(BRAZIL) << ORDINAL_SHIFT | u16::try_from(index).ok()?,
            global: *global,
        })
    }

    fn prices(&self, identity: i32) -> Option<Prices> {
        Some(self.teams.get(usize::try_from(identity).ok()?)?.prices)
    }

    fn coefficient(&self, _word: u16) -> Option<u32> {
        None
    }
}

/// The port's world around the engine: no league phase, the career's state contest.
struct Contest<'a> {
    /// Brazil's state championships.
    states: &'a StateCountry,
    /// The career's states.
    career: StatesState,
}

impl PhaseHost for Contest<'_> {
    fn file_country(&self, file: u8) -> u8 {
        file
    }

    fn season(&self) -> u8 {
        0
    }

    fn pot_key(&mut self, _competition: u8, _team: u16, value: u32) -> u32 {
        value
    }

    fn stage_started(&mut self, _competition: u8, _teams: &[u16; CLUBS]) {}

    fn played_cards(&mut self, _home: u16, _away: u16) -> Option<[Cards; 2]> {
        None
    }

    fn result(&mut self, _competition: u8, _home: u16, _away: u16, _score: Score) {}

    fn prized_club(&self) -> Option<u16> {
        None
    }

    fn career_result(&mut self, _result: CareerResult<'_>) {}

    fn phase_ended(&mut self, _competition: u8, _order: &[u16; CLUBS], _points: &[u16; CLUBS]) {}

    fn knockout_drawn(&mut self, _competition: u8, _stage: i16, _teams: &[u16]) {}

    fn state_contest(&mut self) -> Option<ContestHost<'_>> {
        Some(ContestHost {
            comp_id: COMP_ID,
            states: Some(self.states),
            career: &mut self.career,
        })
    }
}

/// Match `number`'s results from `seed` (decisive from [`DECISIVE_FROM`] on).
fn results_of(seed: u64, number: usize) -> CachedResults {
    let mut state =
        seed ^ (u64::try_from(number).expect("a match") + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut next = |bound: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        u16::try_from(state % bound).expect("small")
    };
    let normal = if number >= DECISIVE_FROM {
        (1, 0)
    } else {
        (next(4), next(4))
    };
    CachedResults {
        normal,
        extra: (next(3), next(3)),
        penalties: (next(10), next(10)),
    }
}

/// Both sides of a tournament under way.
struct Sides {
    /// The port's state.
    state: TournamentState,
    /// The port's competition.
    competition: RunningCompetition,
    /// Upstream's state.
    their_state: Box<[u8; STATE_LEN]>,
    /// Upstream's competition.
    their_competition: Box<[u8; IMAGE_LEN]>,
}

impl Sides {
    /// Both images alike (the name pointers aside), the generators and the contest's lists too.
    fn alike(
        &self,
        oracle: &mut Oracle,
        (rng, host): (&Rng, &Contest<'_>),
        what: &str,
    ) -> Result<(), TestCaseError> {
        let mut theirs = *self.their_competition;
        theirs[NAME_POINTER].copy_from_slice(&self.competition.image()[NAME_POINTER]);
        for (offset, (&mine, &upstream)) in self
            .competition
            .image()
            .iter()
            .zip(theirs.iter())
            .enumerate()
        {
            prop_assert_eq!(mine, upstream, "{}: competition byte {}", what, offset);
        }
        let mut theirs = *self.their_state;
        theirs[NAME_POINTER].copy_from_slice(&self.state.image()[NAME_POINTER]);
        for (offset, (&mine, &upstream)) in self.state.image().iter().zip(theirs.iter()).enumerate()
        {
            prop_assert_eq!(mine, upstream, "{}: state byte {}", what, offset);
        }
        let generator = oracle.rand2_state();
        prop_assert_eq!(
            (
                rng.secondary.seed,
                rng.secondary.xor_index,
                rng.secondary.xor_key
            ),
            (generator.seed, generator.xor_index, generator.xor_key),
            "{}: the second generators",
            what
        );
        let career = &host.career;
        let ours = upstream::ContestLists {
            ranking: career.played_ranking,
            merit: career.lists.merit,
            merit_count: career.lists.merit_count,
            round: career.lists.round,
        };
        prop_assert_eq!(ours, oracle.state_contest_lists(), "{}: the lists", what);
        Ok(())
    }
}

/// The career's copy of a stage's progress into the state before its advance.
fn keep_stage_progress(
    state: &mut TournamentState,
    competition: &RunningCompetition,
    knockout: bool,
) {
    state.set_match_started(competition.match_started());
    state.set_career_team_involved(competition.career_team_involved());
    state.set_result_code(competition.result_code());
    if knockout {
        state.set_managed_teams(competition.round_iterator());
    }
}

/// A case: the state, its overrides (each entry's: none, a spare's seed), the selected clubs,
/// their names, the generator, the results.
#[derive(Debug, Clone)]
struct Case {
    /// The state (modulo Brazil's).
    state: usize,
    /// Each entry of its contest's override.
    overrides: Vec<Option<usize>>,
    /// The selected clubs.
    teams: Vec<SelectedTeam>,
    /// Each selected club's name.
    names: Vec<Vec<u8>>,
    /// The second generator's start.
    rand: (u8, u8, u8),
    /// The results' seed.
    seed: u64,
}

/// A name of 1 to 16 letters.
fn club_name() -> impl Strategy<Value = Vec<u8>> {
    vec(b'A'..=b'Z', 1..=NAME_LEN)
}

/// Any case.
fn case() -> impl Strategy<Value = Case> {
    (
        any::<usize>(),
        vec(prop::option::weighted(0.2, any::<usize>()), ENTRIES),
        vec(selected(), SELECTED_TEAMS),
        vec(club_name(), SELECTED_TEAMS),
        (any::<(u8, u8, u8)>(), any::<u64>()),
    )
        .prop_map(|(state, overrides, teams, names, (rand, seed))| Case {
            state,
            overrides,
            teams,
            names,
            rand,
            seed,
        })
}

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

/// Upstream's record of `career`'s contest of state `state`, as `make_contest` writes it over
/// `_euroCup`.
fn contest_bytes(career: &StatesState, states: &StateCountry, state: u8) -> TournamentBytes {
    let record = career.contest_record(states, state, (COMP_ID, SUBSTITUTES));
    let contest = &states.states[usize::from(state)].contest;
    let [names, reserved, list] = TEMPLATE_BYTES;
    let mut rounds = [[0; STAGE_BYTES]; STAGES];
    let (stages, _) = record.stages.as_chunks::<STAGE_BYTES>();
    for (round, bytes) in rounds.iter_mut().zip(stages) {
        *round = bytes.map(u8::cast_signed);
    }
    let [name, short_name] = contest.names.clone().map(String::into_bytes);
    TournamentBytes {
        header: [
            record.comp_id,
            TOURNAMENT,
            NO_TEAM_FILE,
            record.begin_month.cast_unsigned(),
            record.end_month.cast_unsigned(),
            names,
            reserved,
            list,
            record.seed_reorder.cast_unsigned(),
        ],
        seeding_type: record.seeding_type,
        menu_state: record.menu_state,
        play_each_team: record.play_each_team,
        away_goals_mode: record.away_goals_mode,
        substitutes: record.substitutes,
        round_string_base: record.stage_count,
        rounds,
        reserved: record.stages[STAGE_BYTES * STAGES].cast_signed(),
        round_rules: record.round_rules.map(u8::cast_signed),
        names: [Some(name), Some(short_name)],
        seeds: record.seeds.clone(),
    }
}

/// The state contest of `case` played through on both sides.
#[allow(clippy::too_many_lines, reason = "one walk through a tournament")]
fn plays_through(case: &Case) -> Result<(), TestCaseError> {
    let states = &*STATES;
    let played = u8::try_from(case.state % states.states.len()).expect("13 states");
    let spares = spares(states);
    let mut overrides = [[0; ENTRIES]; POOLS];
    for (over, seed) in overrides[usize::from(played)]
        .iter_mut()
        .zip(&case.overrides)
    {
        *over = seed.map_or(0, |seed| spares[seed % spares.len()]);
    }
    let career = StatesState {
        pools: PoolsState {
            overrides,
            ..PoolsState::default()
        },
        played: Some(played),
        ..StatesState::default()
    };
    let contest = &states.states[usize::from(played)].contest;
    let bytes = contest_bytes(&career, states, played);
    let core_record = core_record_in(&bytes, SeedRoom::Tournament);
    let names = Teams {
        selected: case
            .names
            .iter()
            .enumerate()
            .map(|(index, name)| (name.clone(), u16::try_from(index).expect("160 clubs")))
            .collect(),
        career: (b"CAREER".to_vec(), CAREER_NUMBER),
    };
    let clubs = Clubs {
        names: &names,
        teams: &case.teams,
    };
    let career_team = case.teams[SELECTED_TEAMS - 1];
    // A club of Brazil's file: the career's states Brazil's (`career_states`).
    let career_word = u16::from(BRAZIL) << ORDINAL_SHIFT;
    let mut host = Contest { states, career };
    let phases = PhaseContests::none();
    let [name, _] = contest.names.clone().map(String::into_bytes);
    let start = TournamentStart {
        record: &core_record,
        name: &name,
        prefix: None,
        reset_names: ResetNames {
            tournament: DIY_TOURNAMENT,
            league: DIY_LEAGUE,
            cup: DIY_CUP,
        },
        continental: false,
        own_draws: WORLD.own_draws(),
        odd_groups: true,
        splits: &[],
        phases: &phases,
        pitch: Pitch::Seasonal,
    };
    let mut before = TournamentState::default();
    for (index, &team) in contest.teams.iter().enumerate() {
        before.set_team(index, team.to_be_bytes());
    }
    let (seed, xor_index, xor_key) = case.rand;
    let mut rng = Rng::default();
    rng.secondary = Generator {
        seed,
        xor_index,
        xor_key,
    };
    let loader = selected_loader(&case.teams, &career_team);
    let mut state = before.clone();
    let mut competition = RunningCompetition::default();
    start_tournament(
        &mut state,
        &mut competition,
        &start,
        (&loader, &clubs),
        &mut host,
        &mut rng,
    )
    .map_err(|error| TestCaseError::fail(format!("the start: {error}")))?;
    let mut oracle = Oracle::lock();
    oracle.set_team_words(&names);
    oracle.set_state_contest(&EngineSetup {
        overrides,
        played,
        career_team: career_word,
    });
    oracle.set_rand2_state(RandState {
        seed,
        xor_index,
        xor_key,
    });
    let (their_state, their_competition) = oracle
        .start_tournament(&TournamentSetup {
            state: Box::new(*before.image()),
            competition: Box::new([0; IMAGE_LEN]),
            record: bytes,
            national: false,
            continental: false,
            odd_groups: true,
            pitch_type: SEASONAL,
            teams: case.teams.clone(),
            career_team,
        })
        .map_err(|halt| TestCaseError::fail(format!("upstream halts at the start: {halt:#06X}")))?;
    let mut sides = Sides {
        state,
        competition,
        their_state,
        their_competition,
    };
    sides.alike(&mut oracle, (&rng, &host), "started")?;
    let mut split = SplitState::default();
    let mut number = 0;
    loop {
        let current = usize::try_from(sides.state.round_complete()).expect("a stage");
        let knockout = sides.state.slot_is_league_format(current) == 0;
        if knockout {
            loop {
                prop_assert!(number < MAX_MATCHES, "a tournament that never ends");
                let results = results_of(case.seed, number);
                let mut given = Given::new(results);
                play_cup_match(
                    &mut sides.competition,
                    &mut sides.state,
                    &mut given,
                    &loader,
                    &mut NoComponents,
                    &mut rng,
                )
                .map_err(|error| TestCaseError::fail(format!("match {number}: {error}")))?;
                let (after, state_after, their_taken) = oracle.play_cup_match(&CupMatchSetup {
                    competition: sides.their_competition.clone(),
                    state: sides.their_state.clone(),
                    teams: case.teams.clone(),
                    career_team,
                    results: Some(results),
                });
                (sides.their_competition, sides.their_state) = (after, state_after);
                prop_assert_eq!(
                    given.taken,
                    their_taken,
                    "match {}: the parts taken",
                    number
                );
                sides.alike(&mut oracle, (&rng, &host), &format!("match {number}"))?;
                number += 1;
                if sides.competition.round_complete() == 0 {
                    continue;
                }
                if sides.competition.competition_finished() != 0 {
                    break;
                }
                next_round(&mut sides.competition, &mut NoComponents).map_err(|error| {
                    TestCaseError::fail(format!("after match {number}: {error}"))
                })?;
                sides.their_competition =
                    oracle.next_round(&sides.their_competition, &sides.their_state);
                sides.alike(&mut oracle, (&rng, &host), &format!("after match {number}"))?;
            }
        } else {
            let size = u8::try_from(sides.competition.total_matches_in_round()).ok();
            let schedule = size.and_then(|size| WORLD.schedules().of_size(size).cloned());
            let rules = LeagueRules {
                schedule: schedule.as_ref(),
                splits: &[],
                phases: &phases,
            };
            while sides.competition.min_substitutes() != 0 {
                prop_assert!(number < MAX_MATCHES, "a tournament that never ends");
                let goals = results_of(case.seed, number).normal;
                play_result(
                    &mut sides.competition,
                    &mut sides.state,
                    &rules,
                    &mut Components {
                        split: &mut split,
                        phase: &mut host,
                    },
                    &mut Given::goals(goals),
                    &clubs,
                    &mut rng,
                )
                .map_err(|error| TestCaseError::fail(format!("match {number}: {error}")))?;
                let (after, state_after) = oracle.play_result(&ResultSetup {
                    competition: sides.their_competition.clone(),
                    state: sides.their_state.clone(),
                    teams: names.clone(),
                    goals: Some(goals),
                });
                (sides.their_competition, sides.their_state) = (after, state_after);
                sides.alike(&mut oracle, (&rng, &host), &format!("match {number}"))?;
                number += 1;
            }
        }
        keep_stage_progress(&mut sides.state, &sides.competition, knockout);
        let mut their_state = TournamentState::from_image(&sides.their_state);
        let their_competition = RunningCompetition::from_image(&sides.their_competition);
        keep_stage_progress(&mut their_state, &their_competition, knockout);
        let advanced = next_stage(
            &mut sides.state,
            &mut sides.competition,
            &start.stage_rules(),
            &loader,
            &clubs,
            &mut host,
            &mut rng,
        )
        .map_err(|error| TestCaseError::fail(format!("stage {current}'s end: {error}")))?;
        let (state, competition) = oracle
            .next_stage(&StageSetup {
                state: Box::new(*their_state.image()),
                competition: sides.their_competition.clone(),
                teams: case.teams.clone(),
                career_team,
                names: names.clone(),
            })
            .map_err(|halt| {
                TestCaseError::fail(format!(
                    "upstream halts at stage {current}'s end: {halt:#06X}"
                ))
            })?;
        (sides.their_state, sides.their_competition) = (state, competition);
        sides.alike(
            &mut oracle,
            (&rng, &host),
            &format!("stage {current}'s end"),
        )?;
        let clubs_listed = usize::try_from(sides.state.num_teams()).expect("a contest's clubs");
        let mut listed: Vec<usize> = (0..clubs_listed)
            .map(|place| usize::from(sides.state.team_index(place)))
            .collect();
        listed.sort_unstable();
        prop_assert!(
            listed.iter().copied().eq(0..clubs_listed),
            "stage {}'s end: each club once in the order: {:?}",
            current,
            listed
        );
        match advanced {
            Advance::Ended => return Ok(()),
            Advance::Loaded => {}
            Advance::Over => return Err(TestCaseError::fail("over before its end")),
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(26))]

    #[test]
    fn a_state_contest_plays_through_as_upstream_s(case in case()) {
        plays_through(&case)?;
    }
}
