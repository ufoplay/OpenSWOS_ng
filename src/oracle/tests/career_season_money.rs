//! `openswos_core::career::season_money` against upstream's src/career_status.c: a random career
//! at a season's start (its league's slot and its other slots random competitions of the club's,
//! each in play or not; its weekly wages, wages' divisor, balances, bonuses' flags, trophies'
//! points, division and expected rank random; its club's and the other teams' records random,
//! the stubbed loader giving them), random value and running costs params (by upstream's
//! loader): the season's financials (`InitializeCareerSeasonFinancials`) and the starting
//! balance (`InitializeStartingBalanceForNewSeason`, the second generator at a random state)
//! alike, each halt alike. Cases ours refuses (a wild competition's index past its image, a
//! zero wages' divisor, a club's value past a word, a league of no teams: upstream reads past
//! them, divides by zero or overflows) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod slot_harness;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::params::CareerParams;
use openswos_core::career::season_money::{
    InPlay, SeasonMoneyError, season_finances, starting_balance,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league_phase::PhaseContests;
use openswos_core::competition::place::{PlaceError, Zones};
use openswos_core::competition::value::Prices;
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use slot_harness::{
    CLUB_COUNTRY, Drawn, FIRST, PLAYER, PRICE, RECORD, VALUED, drawn, loaded, record, searched,
};
use std::path::PathBuf;

/// The slots a career keeps: its league's, the secondary, the tertiary, the European cups'.
const SLOTS: usize = 4;

/// A drawn competition holding the club, as a slot's image.
fn slot_with(drawn: &mut Drawn, at: usize, club: u16) -> Vec<u8> {
    let place = at % drawn.numbers.len();
    drawn.numbers[place] = club.to_be_bytes();
    let (slot, _, _, _) = searched(drawn, false);
    slot.image().to_vec()
}

/// The career's money at a season's start.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![10 => 0..20_000u32, 1 => any::<u32>()],
            prop_oneof![20 => 1..30u16, 1 => Just(0), 1 => any::<u16>()],
        ),
        (
            any::<bool>(),
            any::<(i32, i32, i32)>(),
            any::<(u16, u16, u16, u16, u16)>(),
        ),
        (
            0..5u16,
            prop_oneof![10 => 0..30u16, 1 => any::<u16>()],
            prop_oneof![20 => Just(0u16), 1 => any::<u16>()],
        ),
        prop::array::uniform7(prop_oneof![Just(0u16), Just(1)]),
        any::<u8>(),
    )
        .prop_map(
            |(
                (wages, divisor),
                (staying, (copy, bonuses, old), warnings),
                (division, expected, selector),
                flags,
                ordinal,
            )| {
                let (streak, state, performance, cooldown, performance_cooldown) = warnings;
                let [win, promoted, minor, title, major, first, second] = flags;
                CareerScalars {
                    weekly_player_wages: wages,
                    wage_scaling_divisor: divisor,
                    staying_in_old_club: u16::from(staying),
                    starting_balance_copy: copy,
                    competition_bonuses: bonuses,
                    old_balance: old,
                    overdraft_streak: streak,
                    overdraft_warning_state: state,
                    performance_warning_state: performance,
                    overdraft_warning_cooldown: cooldown,
                    performance_warning_cooldown: performance_cooldown,
                    current_division_index: division,
                    expected_league_rank_index: expected,
                    is_national_selector: selector,
                    play_win_cup_animation: win,
                    play_promoted_animation: promoted,
                    minor_trophy_bonus_active: minor,
                    league_title_bonus_active: title,
                    major_trophy_bonus_active: major,
                    cup_bonus_1_active: first,
                    cup_bonus_2_active: second,
                    sel_team_number: u16::from_be_bytes([CLUB_COUNTRY, ordinal]),
                    current_match_players: (0..32).collect(),
                    ..CareerScalars::default()
                }
            },
        )
}

/// A knob's value: its default, its neighbourhood, or any word.
fn knob(default: u16) -> impl Strategy<Value = u16> {
    prop_oneof![3 => Just(default), 3 => 0..=2 * default.max(1), 1 => any::<u16>()]
}

/// Random value and running costs params, as a world's `career_params.json`.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (
        knob(100),
        prop_oneof![Just(0u16), Just(1), any::<u16>()],
        knob(100),
    )
        .prop_map(|(value, mode, running)| {
            format!(
                "{{\"team_value_wage_pct\": {value}, \"running_cost_mode\": {mode}, \
                 \"running_cost_pct\": {running}}}"
            )
            .into_bytes()
        })
}

/// The club's record: its players' prices mostly within the steps.
fn club() -> impl Strategy<Value = Vec<u8>> {
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec(prop_oneof![10 => 0..50u8, 1 => any::<u8>()], VALUED),
    )
        .prop_map(|(mut club, prices)| {
            for (slot, price) in prices.into_iter().enumerate() {
                club[FIRST + slot * PLAYER + PRICE] = price;
            }
            club
        })
}

/// The prices the stubbed loader gives: the club's for its country, else the selected teams'.
fn prices_with<'a>(
    club: &'a [u8],
    teams: &'a [([u8; 2], [u8; RECORD])],
) -> impl Fn(u16) -> Option<Prices> + 'a {
    move |number: u16| {
        if number.to_be_bytes()[0] == CLUB_COUNTRY {
            Some(std::array::from_fn(|slot| {
                club[FIRST + slot * PLAYER + PRICE]
            }))
        } else {
            Some(loaded(teams, number))
        }
    }
}

/// Whether ours refuses for a reason upstream reads past, divides by zero or overflows for.
fn legitimate(
    error: SeasonMoneyError,
    (state, params): (&CareerState, &CareerParams),
    wild: bool,
) -> bool {
    let scalars = &state.scalars;
    match error {
        SeasonMoneyError::Place(PlaceError::PastImage)
        | SeasonMoneyError::Stage
        | SeasonMoneyError::Teams => wild,
        SeasonMoneyError::Divisor => scalars.wage_scaling_divisor == 0,
        SeasonMoneyError::Overflow => {
            let percent = params
                .unsigned(openswos_career_params_json_resource::UnsignedKnob::TeamValueWagePct);
            let wages =
                i64::from(scalars.weekly_player_wages.cast_signed()) * i64::from(percent) / 100;
            let value = wages * i64::from(scalars.wage_scaling_divisor);
            wages < 0 || i32::try_from(value).is_err() || i32::try_from(wages).is_err()
        }
        SeasonMoneyError::Gate(_) => {
            let total: u16 = (0..VALUED)
                .map(|slot| u16::from(state.club[FIRST + slot * PLAYER + PRICE]))
                .sum();
            total / 16 >= 0x80
        }
        SeasonMoneyError::Halt(_)
        | SeasonMoneyError::Slot(_)
        | SeasonMoneyError::State(_)
        | SeasonMoneyError::Wage(_)
        | SeasonMoneyError::Ranks(_)
        | SeasonMoneyError::Place(
            PlaceError::Halt(_)
            | PlaceError::NotLoaded(_)
            | PlaceError::Working
            | PlaceError::Zones(_),
        ) => false,
    }
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_season_money")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_season_s_money_is_upstream_s(
        (scalars, club) in (scalars(), club()),
        (slots, places, in_play) in (prop::collection::vec(drawn(), SLOTS), prop::array::uniform4(0..24usize), prop::array::uniform3(any::<bool>())),
        records in prop::collection::vec(record(), 4 * slot_harness::MOST_TEAMS),
        (text, rand2, starting) in (params(), any::<(u8, u8, u8)>(), any::<bool>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let club_number = scalars.sel_team_number;
        let mut slots = slots;
        let images: Vec<Vec<u8>> = slots.iter_mut().zip(places).map(|(drawn, at)| slot_with(drawn, at, club_number)).collect();
        let wild = slots.iter().any(|drawn| drawn.wild);
        let mut scalars = scalars;
        scalars.primary_competition_context = images[0].clone();
        scalars.competition_context = images[1].clone();
        scalars.tertiary_competition_context = images[2].clone();
        scalars.euro_cups_competition_context = images[3].clone();
        let club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        let drawn_state = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams: Teams::default(), contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        // The second generator's state, which the save's scalars hold.
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut numbers: Vec<[u8; 2]> = slots.iter().flat_map(|drawn| drawn.numbers.iter().copied()).filter(|number| number[0] != CLUB_COUNTRY).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let teams: Vec<([u8; 2], [u8; RECORD])> = numbers.into_iter().zip(records).collect();
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let prices = prices_with(state.club.as_slice(), &teams);
        let mut ours = state.clone();
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let outcome = if starting {
            let mut split = SplitState::default();
            starting_balance(&mut ours, &mut rng, Zones { splits: &[], state: &mut split, phases: &PhaseContests::none() }, &prices)
        } else {
            let [secondary, tertiary, european] = in_play;
            season_finances(&mut ours, &params, (InPlay { secondary, tertiary, european }, &[]), &prices)
        };
        let halt = match outcome {
            Ok(()) => None,
            Err(SeasonMoneyError::Halt(code) | SeasonMoneyError::Place(PlaceError::Halt(code))) => Some(code),
            Err(error) => {
                prop_assert!(legitimate(error, (&state, &params), wild), "refused: {}", error);
                return Ok(());
            }
        };
        let theirs = if starting {
            oracle.career_starting_balance(&teams)
        } else {
            oracle.career_season_finances(in_play, &teams)
        };
        prop_assert_eq!(theirs.err(), halt, "the halt");
        if halt.is_none() {
            let Generator { seed, xor_index, xor_key } = rng.secondary;
            ours.scalars.seed_2 = seed;
            ours.scalars.rand_xor_index_2 = xor_index;
            ours.scalars.rand_xor_key_2 = xor_key;
            prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
            let after = oracle.rand2_state();
            prop_assert_eq!(
                (after.seed, after.xor_index, after.xor_key),
                (rng.secondary.seed, rng.secondary.xor_index, rng.secondary.xor_key),
                "the second generator"
            );
        }
    }
}
