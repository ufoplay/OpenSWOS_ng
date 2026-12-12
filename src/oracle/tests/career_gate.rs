//! `openswos_core::career::gate` against upstream's src/career_status.c
//! `UpdateCareerFinancesAfterMatch`: a random match of the career club's (its competition's type
//! word mostly a league's, a cup's or a tournament's, its competition's type, groups, teams,
//! rounds, legs, crowd and the league's places by standing mostly coherent, now and then any;
//! the tournament's stage; the club at home, away or neither, the other sides' records random),
//! a random career's money (the club's value and the team value divisor, its division, its
//! balance and receipts, a national team's manager now and then) and random gate params
//! (`gate_value_divisor`, the league's and the cup's multipliers, `league_gate_mult`, by
//! upstream's loader), a world's gate saturating or not: the career after alike, the gates
//! financial fair play counted, the receipts' index and the gate's factor upstream leaves
//! (`_ballSpeed`, `_gateReceiptsFactor`), each halt. Cases ours refuses (a zero value divisor,
//! an average price past the steps, a round or a stage past its table or the image, the club
//! nowhere in the league, a league of one: upstream reads past them or divides by zero) are
//! left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::finances::WorldMoney;
use openswos_core::career::gate::{GateError, GateTrace, Match, Side, match_money};
use openswos_core::career::params::CareerParams;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, MatchTeam, RECORD_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::career::MatchMoneySetup;
use proptest::prelude::*;
use std::path::PathBuf;

/// A stage slot's offset in the competition's image, its bytes, its league format's and its
/// legs' words.
const STAGE_SLOTS: usize = 0x15A;

/// See [`STAGE_SLOTS`].
const STAGE_SLOT_LEN: usize = 0x76;

/// See [`STAGE_SLOTS`].
const STAGE_FORMAT: usize = 4;

/// See [`STAGE_SLOTS`].
const STAGE_LEGS: usize = 20;

/// A standings row's bytes, which the places by standing count in.
const ROW_LEN: u16 = 18;

/// The most teams a drawn league has.
const MOST_TEAMS: i16 = 20;

/// The rounds a drawn cup has at most (its gate's tables').
const MOST_ROUNDS: i16 = 6;

/// A player record's price, its first record's offset.
const PRICE: usize = 32;

/// See [`PRICE`].
const FIRST: usize = 76;

/// The players a team's value counts.
const VALUED: usize = 16;

/// The competition's type words a match carries.
const KINDS: u16 = 5;

/// A world's money in the test: its gates' saturation, the gates counted.
struct Gates {
    /// Whether a gate saturates.
    saturates: bool,
    /// The gates counted.
    counted: Vec<i32>,
}

impl WorldMoney for Gates {
    fn charge_week(&mut self, _state: &mut CareerState) {}

    fn start_period(&mut self, _state: &mut CareerState) {}

    fn gate_saturates(&self) -> bool {
        self.saturates
    }

    fn count_gate(&mut self, _state: &mut CareerState, credited: i32) {
        self.counted.push(credited);
    }
}

/// The competition's shape, drawn: its type word, its competition's type, its groups, teams,
/// rounds, the round's index, its legs, its crowd, the club's row, the stage slots' format
/// and legs.
#[derive(Debug, Clone)]
struct Shape {
    /// The type word (`compSlot`, `slotId`).
    kind: u16,
    /// The competition's type.
    competition_type: i16,
    /// Its groups.
    groups: i16,
    /// Its teams.
    teams: i16,
    /// Its rounds.
    rounds: i16,
    /// The current round.
    round: i16,
    /// Each round's legs.
    legs: [u16; 6],
    /// The crowd (`avgSkill`).
    crowd: u8,
    /// The club's row among the league's teams, if it is one.
    club_row: Option<u8>,
    /// The order of the rows by standing.
    order: Vec<u8>,
    /// Each stage slot's league format and legs.
    stages: [(u16, u16); 6],
}

/// A shape: mostly coherent, now and then any.
fn shape() -> impl Strategy<Value = Shape> {
    let teams = prop_oneof![20 => 2..=MOST_TEAMS, 1 => -2..=MOST_TEAMS];
    (
        (
            prop_oneof![20 => 0..KINDS, 1 => any::<u16>()],
            prop_oneof![10 => 0..2i16, 1 => -1..4i16],
            prop_oneof![3 => Just(0i16), 1 => 0..3i16],
        ),
        (
            teams,
            prop_oneof![20 => 1..=MOST_ROUNDS, 1 => -1..9i16],
            prop_oneof![20 => 0..MOST_ROUNDS, 1 => -2..9i16],
        ),
        (prop::array::uniform6(1..=2u16), any::<u8>()),
        (
            prop::option::weighted(0.95, 0..20u8),
            Just((0..20u8).collect::<Vec<_>>()).prop_shuffle(),
        ),
        prop::array::uniform6((prop_oneof![Just(0u16), Just(1)], 1..=2u16)),
    )
        .prop_map(
            |(
                (kind, competition_type, groups),
                (teams, rounds, round),
                (legs, crowd),
                (club_row, order),
                stages,
            )| Shape {
                kind,
                competition_type,
                groups,
                teams,
                rounds,
                round,
                legs,
                crowd,
                club_row,
                order,
                stages,
            },
        )
}

/// The competition's image of `shape` over random bytes, the club `club` at its row.
fn competition(bytes: &[u8], shape: &Shape, club: u16) -> RunningCompetition {
    let mut image: [u8; IMAGE_LEN] = bytes.try_into().expect("an image's bytes");
    for (stage, &(format, legs)) in shape.stages.iter().enumerate() {
        let at = STAGE_SLOTS + stage * STAGE_SLOT_LEN;
        image[at + STAGE_FORMAT..at + STAGE_FORMAT + 2].copy_from_slice(&format.to_le_bytes());
        image[at + STAGE_LEGS..at + STAGE_LEGS + 2].copy_from_slice(&legs.to_le_bytes());
    }
    let mut competition = RunningCompetition::from_image(&image);
    let [low, high] = shape.kind.to_le_bytes();
    competition.set_comp_slot(low);
    competition.set_slot_id(high);
    competition.set_competition_type(shape.competition_type);
    competition.set_has_groups(shape.groups.into());
    competition.set_num_teams(shape.teams);
    competition.set_num_rounds(shape.rounds);
    competition.set_current_round_index(shape.round);
    for (round, &legs) in shape.legs.iter().enumerate() {
        competition.set_cup_round_legs(round, legs);
    }
    competition.set_avg_skill(shape.crowd);
    for (place, &row) in shape.order.iter().enumerate() {
        competition.set_team_entry_offset(place, u16::from(row) * ROW_LEN);
        if competition.league_team(usize::from(row)) == club.to_be_bytes() {
            competition.set_league_team(usize::from(row), [0, 0]);
        }
    }
    if let Some(row) = shape.club_row {
        competition.set_league_team(usize::from(row), club.to_be_bytes());
    }
    competition
}

/// A side's record: random, its valued players' prices mostly within the steps.
fn side() -> impl Strategy<Value = Option<Vec<u8>>> {
    prop::option::weighted(
        0.5,
        (
            prop::collection::vec(any::<u8>(), RECORD_LEN),
            prop::collection::vec(prop_oneof![20 => 0..50u8, 1 => any::<u8>()], VALUED),
        )
            .prop_map(|(mut record, prices)| {
                set_prices(&mut record, &prices);
                record
            }),
    )
}

/// `record`'s valued players' prices set to `prices`.
fn set_prices(record: &mut [u8], prices: &[u8]) {
    for (slot, &price) in prices.iter().enumerate() {
        record[FIRST + slot * openswos_core::sim::PLAYER_LEN + PRICE] = price;
    }
}

/// The career's money: the club's value and the team value divisor, its division, its
/// balance and receipts, its overdraft's streak and warning, a national team's manager now and
/// then, its number.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![0..2_000_000i32, any::<i32>()],
            prop_oneof![20 => 1..60u16, 1 => any::<u16>(), 1 => Just(0)],
        ),
        (
            0..6u16,
            prop_oneof![20 => Just(0u16), 1 => any::<u16>()],
            1..=u16::MAX,
        ),
        (
            near_most(-1000..1000i32),
            near_most(0..1000i32),
            any::<(u16, u16)>(),
        ),
    )
        .prop_map(
            |(
                (value, divisor),
                (division, selector, number),
                (balance, receipts, (streak, warning)),
            )| CareerScalars {
                total_team_value: value,
                team_value_divisor: divisor,
                current_division_index: division,
                is_national_selector: selector,
                sel_team_number: number,
                new_balance: balance,
                gate_receipts: receipts,
                overdraft_streak: streak,
                overdraft_warning_state: warning,
                current_match_players: (0..32).collect(),
                ..CareerScalars::default()
            },
        )
}

/// An amount: small, near the most a word holds (a gate saturating or wrapping past it), or
/// any.
fn near_most(small: std::ops::Range<i32>) -> impl Strategy<Value = i32> {
    prop_oneof![small, i32::MAX - 0x10_0000..=i32::MAX, any::<i32>()]
}

/// A gate knob's value: its default's neighbourhood, or any word.
fn knob(default: u16) -> impl Strategy<Value = u16> {
    prop_oneof![3 => Just(default), 3 => 0..=2 * default, 1 => any::<u16>()]
}

/// Random gate params, as a world's `career_params.json`.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (
        prop_oneof![10 => Just(4000u16), 10 => 1..8000u16, 1 => Just(0)],
        (knob(10_000), knob(2000), knob(6000)),
        prop_oneof![Just(1u16), 0..6u16, any::<u16>()],
    )
        .prop_map(|(divisor, (home, away, cup), times)| {
            format!(
                "{{\"gate_value_divisor\": {divisor}, \"gate_league_mult_home\": {home}, \
                 \"gate_league_mult_away\": {away}, \"gate_cup_mult\": {cup}, \
                 \"league_gate_mult\": {times}}}"
            )
            .into_bytes()
        })
}

/// Whether ours refuses for a reason upstream reads past its tables or divides by zero for.
fn legitimate(
    error: GateError,
    (params, competition): (&CareerParams, &RunningCompetition),
    placed: bool,
) -> bool {
    use openswos_career_params_json_resource::UnsignedKnob;
    match error {
        GateError::ValueDivisor => params.unsigned(UnsignedKnob::GateValueDivisor) == 0,
        GateError::Price(price) => price.to_le_bytes()[0] >= 0x80,
        GateError::Round(to_final) => !(0..MOST_ROUNDS).contains(&to_final),
        GateError::CupRound(round) => {
            usize::try_from(round).map_or(true, |at| !RunningCompetition::has_cup_round(at))
        }
        GateError::Stage(stage) => competition.stage_legs(usize::from(stage)).is_none(),
        // The club, placed, is in one of the first places' rows.
        GateError::Standing => !placed,
        GateError::Teams(teams) => teams == 1,
        GateError::Halt(_) | GateError::State(_) => false,
    }
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_gate")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn a_match_s_money_is_upstream_s(
        (bytes, shape) in (prop::collection::vec(any::<u8>(), IMAGE_LEN), shape()),
        (tournament, stage, stages) in (prop::collection::vec(any::<u8>(), STATE_LEN), prop_oneof![20 => 0..6i16, 1 => any::<i16>()], prop_oneof![20 => 1..=6i16, 1 => any::<i16>()]),
        (scalars, club_prices) in (scalars(), prop::collection::vec(prop_oneof![20 => 0..50u8, 1 => any::<u8>()], VALUED)),
        (home, opponent, club_home) in (side(), side(), any::<bool>()),
        (text, saturates, trace) in (params(), any::<bool>(), any::<(u16, u16)>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let club_number = scalars.sel_team_number;
        let mut club = [0; CAREER_RECORD_LEN];
        set_prices(&mut club, &club_prices);
        let drawn = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams: Teams::default(), contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        prop_assert_eq!(state.scalars.current_match_players.len(), CAREER_LINE_UP);
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let competition = competition(&bytes, &shape, club_number);
        let tournament = {
            let image: [u8; STATE_LEN] = tournament.as_slice().try_into().expect("a state's bytes");
            let mut state = TournamentState::from_image(&image);
            state.set_round_complete(stage);
            state.set_total_matches_in_round(stages);
            state
        };
        // The club at home unless a home record is drawn and it is not; the opponent the club
        // when it is not at home and no opponent's record is drawn.
        let home = home.filter(|_| !club_home);
        let opponent = if home.is_some() { opponent } else { opponent.or_else(|| Some(vec![0; RECORD_LEN])) };
        let teams = [&home, &opponent].map(|side| {
            side.as_ref().map(|record| {
                let record: [u8; RECORD_LEN] = record.as_slice().try_into().expect("a record");
                MatchTeam::selected(&record)
            })
        });
        fn side(team: &Option<MatchTeam>) -> Side<'_> {
            team.as_ref().map_or(Side::Club, Side::Team)
        }
        let played = Match {
            competition: &competition,
            tournament: &tournament,
            home: side(&teams[0]),
            opponent: side(&teams[1]),
        };
        let mut ours = state.clone();
        let mut world = Gates { saturates, counted: Vec::new() };
        let outcome = match_money(&mut ours, &params, &mut world, &played);
        let halt = match outcome {
            Err(GateError::Halt(code)) => Some(code),
            Err(error) => {
                prop_assert!(legitimate(error, (&params, &competition), shape.club_row.is_some()), "refused: {}", error);
                prop_assert_eq!(&ours, &state, "left");
                return Ok(());
            }
            Ok(_) => None,
        };
        let record = |side: &Option<Vec<u8>>| side.as_ref().map(|record| record.as_slice().try_into().expect("a record"));
        let setup = MatchMoneySetup {
            competition: Box::new(*competition.image()),
            tournament: tournament.image().to_vec(),
            home: record(&home),
            opponent: record(&opponent),
            saturates,
            trace,
        };
        let theirs = oracle.career_match_money(&setup);
        prop_assert_eq!(theirs.halt, halt, "the halt");
        let GateTrace { receipts_index, gate_factor } = outcome.unwrap_or_default();
        let expected = (
            receipts_index.unwrap_or(trace.0),
            gate_factor.map_or(trace.1, i16::cast_unsigned),
        );
        prop_assert_eq!(theirs.trace, expected, "the receipts' index and the gate's factor");
        prop_assert_eq!(&theirs.gates, &world.counted, "the gates counted");
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
