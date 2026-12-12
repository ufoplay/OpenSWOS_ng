//! A world's league phase in the engine against upstream's (src/league_phase.c
//! `LeaguePhase_StageDays`, `_StageStart`, `_Pair`, `_Result`, `_Sort`, `_GroupsEnd`,
//! `_KnockoutDraw`, run in the league-phase world the oracle sets): World 2026-27's European
//! cups' records (the Champions League's and the Europa League's league phases of 4 pots, the
//! Conference League's of 6), each started (its stages' matchdays, the pots by the clubs' squads
//! or pot keys, the draw), its matches played (its own pairs, the away figures and the
//! disciplinary points drawn by the second generator, its own table), its stage ended (the
//! final table, the play-off ties and the round of 16's seeds), its knockouts drawn in their
//! order and played to the final; at every step both images alike, the second generators alike,
//! and the calls out to the coefficients, the prizes and the records alike. The clubs' countries
//! few or many, the coefficients kept or not, the prizes paid to one of them or not. Without
//! upstream's checkout the oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

mod given;
mod phase_host;
mod tournaments;

use given::Given;
use openswos_competitions_json_resource::shared::{RoundRules, RuleBits};
use openswos_core::competition::cup::NoComponents;
use openswos_core::competition::cup::{next_round, play_cup_match};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league::{Components, LeagueRules, play_result};
use openswos_core::competition::league_phase::{
    CLUBS, Cards, CareerResult, Format, PhaseContests, PhaseHost,
};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::states::ContestHost;
use openswos_core::competition::table::{Score, TableTeams, TeamNumbers};
use openswos_core::competition::tournament::{
    Advance, ResetNames, STATE_LEN, SeedRoom, TournamentStart, TournamentState, next_stage,
    start_tournament,
};
use openswos_core::competition::value::Prices;
use openswos_oracle::Oracle;
use openswos_oracle::cup::SelectedTeam;
use openswos_oracle::cup_play::{CachedResults, CupMatchSetup};
use openswos_oracle::league_phase::{PhaseCall, PhaseWorld};
use openswos_oracle::play::{ResultSetup, Teams};
use openswos_oracle::rng::RandState;
use openswos_oracle::stage::StageSetup;
use openswos_oracle::tournament::{TournamentBytes, TournamentSetup};
use openswos_rng::{Generator, Rng};
use proptest::collection::vec;
use proptest::prelude::*;
use tournaments::{
    DIY_CUP, DIY_LEAGUE, DIY_TOURNAMENT, NAME_POINTER, SEASONAL, SELECTED_TEAMS, TOURNAMENT, WORLD,
    core_record_in, selected, selected_loader,
};

/// The league-phase contests: each competition id and its format (World 2026-27's Champions
/// League, Europa League, Conference League).
const CONTESTS: [(u8, Format); 3] = [
    (0, Format::FourPots),
    (1, Format::FourPots),
    (2, Format::SixPots),
];

/// The career club's global team number here.
const CAREER_NUMBER: u16 = 1000;

/// The most matches a tournament plays here before it is called endless.
const MAX_MATCHES: usize = 1000;

/// The match from which every result is decisive, so replays end.
const DECISIVE_FROM: usize = 400;

/// The bytes of a name a team record holds (its 17, a 0 last).
const NAME_LEN: usize = 16;

/// The most countries the clubs come from here.
const COUNTRIES: u8 = 30;

/// A two-legged knockout round's rules, extra time and penalties (`roundRuleFlags`).
fn two_legs() -> i8 {
    rules(2)
}

/// A round's rules of `legs` legs, extra time and penalties.
fn rules(legs: u8) -> i8 {
    let bits = |value: u8| RuleBits::try_from(value).expect("2 bits");
    u8::from(RoundRules {
        legs: bits(legs),
        extra_time: bits(1),
        penalties: bits(1),
        low: None,
    })
    .cast_signed()
}

/// World 2026-27's European cup of competition id `comp_id`: 36 clubs in 2 groups of 18, the
/// knockout play-offs' 16 and the round of 16 two-legged, then 8, 4, and the final.
fn record(comp_id: u8) -> TournamentBytes {
    let byte = |value: i8| value.cast_unsigned();
    TournamentBytes {
        header: [comp_id, TOURNAMENT, byte(-1), 64, 32, 35, 0, 41, 1],
        seeding_type: 0,
        menu_state: 0,
        play_each_team: 1,
        away_goals_mode: 3,
        substitutes: 0x35,
        round_string_base: 6,
        rounds: [
            [36, 2, 18],
            [16, 0, 16],
            [16, 0, 16],
            [8, 0, 8],
            [4, 0, 4],
            [2, 0, 2],
        ],
        reserved: 1,
        round_rules: [0, two_legs(), two_legs(), two_legs(), two_legs(), rules(0)],
        names: [Some(b"UEFA CUP".to_vec()), Some(b"CUP".to_vec())],
        seeds: Vec::new(),
    }
}

/// The table's view of the clubs: their names, their team words and global numbers, their
/// squads' prices, their coefficients while kept.
struct Clubs<'a> {
    /// The names and numbers.
    names: &'a Teams,
    /// Each selected club's team word.
    words: &'a [u16],
    /// The selected clubs.
    teams: &'a [SelectedTeam],
    /// The coefficients by team word, none while none are kept.
    coefficients: Option<&'a [(u16, u32)]>,
}

impl Clubs<'_> {
    /// The selected club of `identity`, none for the career club.
    fn index(identity: i32) -> Option<usize> {
        usize::try_from(identity).ok()
    }
}

impl TableTeams for Clubs<'_> {
    fn name(&self, identity: i32) -> Option<Vec<u8>> {
        Some(match Self::index(identity) {
            Some(index) => self.names.selected.get(index)?.0.clone(),
            None => self.names.career.0.clone(),
        })
    }

    fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
        let index = Self::index(identity)?;
        Some(TeamNumbers {
            word: *self.words.get(index)?,
            global: self.names.selected.get(index)?.1,
        })
    }

    fn prices(&self, identity: i32) -> Option<Prices> {
        Some(self.teams.get(Self::index(identity)?)?.prices)
    }

    fn coefficient(&self, word: u16) -> Option<u32> {
        self.coefficients.map(|table| {
            table
                .iter()
                .find(|&&(team, _)| team == word)
                .map_or(0, |&(_, coefficient)| coefficient)
        })
    }
}

/// The port's side of the league-phase world: answering as the oracle's stubs answer, each call
/// recorded as upstream's calls out are.
struct Recorder {
    /// The world.
    world: PhaseWorld,
    /// The calls so far.
    calls: Vec<PhaseCall>,
}

impl PhaseHost for Recorder {
    fn file_country(&self, file: u8) -> u8 {
        file
    }

    fn season(&self) -> u8 {
        self.world.season
    }

    fn pot_key(&mut self, competition: u8, team: u16, value: u32) -> u32 {
        self.calls.push(PhaseCall::PotKey(competition, team, value));
        self.world
            .pot_keys
            .iter()
            .find(|&&(word, _)| word == team)
            .map_or(value, |&(_, key)| key)
    }

    fn stage_started(&mut self, competition: u8, teams: &[u16; CLUBS]) {
        self.calls
            .push(PhaseCall::StageStarted(competition, teams.to_vec()));
    }

    fn played_cards(&mut self, _home: u16, _away: u16) -> Option<[Cards; 2]> {
        None
    }

    fn result(&mut self, competition: u8, home: u16, away: u16, score: Score) {
        self.calls.push(PhaseCall::Result(
            competition,
            home,
            away,
            score.home,
            score.away,
        ));
    }

    fn prized_club(&self) -> Option<u16> {
        self.world.prized_club
    }

    fn career_result(&mut self, result: CareerResult<'_>) {
        self.calls.push(PhaseCall::PrizeResult {
            comp_id: result.competition,
            row: i32::try_from(result.row).expect("36 rows"),
            line: [result.line.played, result.line.won, result.line.drawn],
            outcome: [i32::from(result.won), i32::from(result.drawn)],
            teams: result.teams.to_vec(),
        });
    }

    fn phase_ended(&mut self, competition: u8, order: &[u16; CLUBS], points: &[u16; CLUBS]) {
        self.calls
            .push(PhaseCall::CoefficientsPhaseEnd(competition, order.to_vec()));
        self.calls
            .push(PhaseCall::PrizesPhaseEnd(competition, order.to_vec()));
        self.calls.push(PhaseCall::RecordPhaseEnd(
            competition,
            order.to_vec(),
            points.to_vec(),
        ));
    }

    fn knockout_drawn(&mut self, competition: u8, stage: i16, teams: &[u16]) {
        self.calls.push(PhaseCall::CoefficientsDraw(
            competition,
            i32::from(stage),
            teams.to_vec(),
        ));
        self.calls.push(PhaseCall::PrizesStage(
            competition,
            i32::from(stage),
            teams.to_vec(),
        ));
    }

    fn state_contest(&mut self) -> Option<ContestHost<'_>> {
        None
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
    /// Both images alike (the name pointers aside), the generators and the calls out too.
    fn alike(
        &self,
        oracle: &mut Oracle,
        (rng, host): (&Rng, &mut Recorder),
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
        let calls = std::mem::take(&mut host.calls);
        prop_assert_eq!(calls, oracle.phase_calls(), "{}: the calls out", what);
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

/// A case: the contest, the clubs (their squads, their countries), the names, the world's
/// coefficients, pot keys and prizes, the generator, the results.
#[derive(Debug, Clone)]
struct Case {
    /// The contest's index in [`CONTESTS`].
    contest: usize,
    /// The selected clubs.
    teams: Vec<SelectedTeam>,
    /// Each club's country.
    countries: Vec<u8>,
    /// Each club's name.
    names: Vec<Vec<u8>>,
    /// The coefficients by club, none while none are kept.
    coefficients: Option<Vec<u32>>,
    /// The clubs given a pot key, and theirs.
    pot_keys: Vec<(usize, u32)>,
    /// The club the prizes are paid to.
    prized: Option<usize>,
    /// The season.
    season: u8,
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
        0..CONTESTS.len(),
        vec(selected(), SELECTED_TEAMS),
        (2..=COUNTRIES).prop_flat_map(|count| vec(1..=count, CLUBS)),
        vec(club_name(), CLUBS),
        proptest::option::of(vec(0u32..2000, CLUBS)),
        vec((0..CLUBS, any::<u32>()), 0..6),
        proptest::option::of(0..CLUBS),
        (any::<u8>(), any::<(u8, u8, u8)>(), any::<u64>()),
    )
        .prop_map(
            |(
                contest,
                teams,
                countries,
                names,
                coefficients,
                pot_keys,
                prized,
                (season, rand, seed),
            )| {
                Case {
                    contest,
                    teams,
                    countries,
                    names,
                    coefficients,
                    pot_keys,
                    prized,
                    season,
                    rand,
                    seed,
                }
            },
        )
}

/// The league-phase tournament of `case` played through on both sides.
#[allow(clippy::too_many_lines, reason = "one walk through a tournament")]
fn plays_through(case: &Case) -> Result<(), TestCaseError> {
    let (comp_id, format) = CONTESTS[case.contest];
    let contests = PhaseContests::new(vec![(comp_id, format)]);
    // Each club's team word: its country, then its ordinal.
    let words: Vec<u16> = (0..CLUBS)
        .map(|club| u16::from_be_bytes([case.countries[club], u8::try_from(club).expect("36")]))
        .collect();
    let names = Teams {
        selected: (0..SELECTED_TEAMS)
            .map(|club| {
                let name = case
                    .names
                    .get(club)
                    .cloned()
                    .unwrap_or_else(|| b"OTHER".to_vec());
                let number = words.get(club).map_or(0, |word| word.swap_bytes());
                (name, number)
            })
            .collect(),
        career: (b"CAREER".to_vec(), CAREER_NUMBER),
    };
    let coefficients: Option<Vec<(u16, u32)>> = case
        .coefficients
        .as_ref()
        .map(|table| words.iter().copied().zip(table.iter().copied()).collect());
    let world = PhaseWorld {
        season: case.season,
        coefficients: coefficients.clone(),
        pot_keys: case
            .pot_keys
            .iter()
            .map(|&(club, key)| (words[club], key))
            .collect(),
        prized_club: case.prized.map(|club| words[club]),
    };
    let clubs = Clubs {
        names: &names,
        words: &words,
        teams: &case.teams,
        coefficients: coefficients.as_deref(),
    };
    let mut host = Recorder {
        world: world.clone(),
        calls: Vec::new(),
    };
    let career_team = case.teams[SELECTED_TEAMS - 1];
    let bytes = record(comp_id);
    let core_record = core_record_in(&bytes, SeedRoom::LeaguePhase);
    let name = b"UEFA CUP".to_vec();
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
        phases: &contests,
        pitch: Pitch::Seasonal,
    };
    let mut before = TournamentState::default();
    for club in 0..CLUBS {
        before.set_team(club, [0, u8::try_from(club).expect("36")]);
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
    oracle.set_phase_world(&world);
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
    sides.alike(&mut oracle, (&rng, &mut host), "started")?;
    let schedule = WORLD.schedules().of_size(18).cloned();
    let rules = LeagueRules {
        schedule: schedule.as_ref(),
        splits: &[],
        phases: &contests,
    };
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
                sides.alike(&mut oracle, (&rng, &mut host), &format!("match {number}"))?;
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
                sides.alike(
                    &mut oracle,
                    (&rng, &mut host),
                    &format!("after match {number}"),
                )?;
            }
        } else {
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
                sides.alike(&mut oracle, (&rng, &mut host), &format!("match {number}"))?;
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
            (&rng, &mut host),
            &format!("stage {current}'s end"),
        )?;
        match advanced {
            Advance::Ended => return Ok(()),
            Advance::Loaded => {}
            Advance::Over => return Err(TestCaseError::fail("over before its end")),
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn a_league_phase_plays_through_as_upstream_s(case in case()) {
        plays_through(&case)?;
    }
}
