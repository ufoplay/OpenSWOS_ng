//! `openswos_core::career::wages` against upstream's src/career_status.c and src/teams.c: the
//! career's tables (`_avgTeamValues`, `_avgTeamValueBases`, `kPlayerAgeToFormDivisorTable`) as
//! upstream's; on a random career club (its 32 records random, their prices mostly within the
//! steps, their forms now and then a trialist's or a reserve's, its form modifiers, wages and
//! line-up random, its players mostly within its places, the wages' divisor mostly not zero;
//! the menus' current team now and then the club, its copy random), random wage params
//! (`wage_trialist_pct`, `wage_reserve_pct`, `wage_scale`, `wage_pct`, by upstream's loader)
//! and random world facts of each record (a world club's own extra, a B team's call-up's kind,
//! the oracle's stubs): a player's age-adjusted form, displayed value and value's base
//! (`GetAgeAdjustedPlayerFormFactor`, `GetDisplayedPlayerValue`,
//! `GetAvgTeamValueBaseForCurrentPlayer`, the base of the player `GetPlayer` reaches), his wage
//! reckoned (`Career_UpdatePlayerWeeklyWageCache`) or removed
//! (`Career_RemovePlayerWeeklyWageAndRecalcWeeklyWages`), the career after alike. Cases ours
//! refuses (a record past the club's, a price past the steps, a zero divisor, a line-up past
//! the wages: upstream reads past its tables or divides by zero; a trialist's or a reserve's
//! wage or base while the menus show the club: upstream reads his modifier at an address of
//! its layout) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::params::CareerParams;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::tables::{FORM_DIVISORS, VALUE_BASES, VALUE_INDICES};
use openswos_core::career::wages::{
    WageError, WageFacts, age_adjusted_form, displayed_value, remove_wage, update_wage, value_base,
};
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, PLAYER_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::career::{self, CareerFn};
use proptest::prelude::*;
use std::path::PathBuf;

/// A player record's offsets: his price, his form.
const PRICE: usize = 32;

/// See [`PRICE`].
const FORM: usize = 37;

/// The first player's record in the club's.
const FIRST: usize = 76;

/// A trialist's and a reserve's form bytes.
const TRIAL_FORMS: [u8; 2] = [0x9B, 0x9A];

/// The price steps (the form divisors').
const STEPS: u8 = 50;

/// The B team's call-up kinds (`kind & 3`).
const CALL_UP_KINDS: u8 = 4;

/// The records a slot is drawn from: the club's 32, and past them.
const SLOTS: u16 = 40;

/// A club's record: its players' prices mostly within the steps, their forms now and then a
/// trialist's or a reserve's.
fn club() -> impl Strategy<Value = Vec<u8>> {
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec(
            prop_oneof![30 => 0..STEPS, 1 => any::<u8>()],
            CAREER_LINE_UP,
        ),
        prop::collection::vec(
            prop_oneof![3 => any::<u8>(), 1 => prop::sample::select(TRIAL_FORMS.to_vec())],
            CAREER_LINE_UP,
        ),
    )
        .prop_map(|(mut club, prices, forms)| {
            for (slot, (price, form)) in prices.into_iter().zip(forms).enumerate() {
                let at = FIRST + slot * PLAYER_LEN;
                club[at + PRICE] = price;
                club[at + FORM] = form;
            }
            club
        })
}

/// The club's money and line-up: its form modifiers, its wages, its line-up and the menus'
/// positions (mostly within its records), its players (mostly within its places), the wages'
/// divisor (mostly not zero), its number (not the menus' current team's, none: the test makes
/// it the current team's now and then, the copy's players random).
fn scalars() -> impl Strategy<Value = CareerScalars> {
    let places = u8::try_from(CAREER_LINE_UP).expect("32");
    (
        prop::collection::vec(any::<u8>(), CAREER_LINE_UP),
        prop::collection::vec(prop_oneof![-5000..5000i32, any::<i32>()], CAREER_LINE_UP),
        prop::collection::vec(
            prop::collection::vec(
                prop_oneof![60 => 0..places, 1 => any::<u8>()],
                CAREER_LINE_UP,
            ),
            2,
        ),
        prop_oneof![30 => 0..=u16::from(places), 1 => any::<u16>()],
        prop_oneof![30 => 1..=u16::MAX, 1 => Just(0)],
        1..=u16::MAX,
    )
        .prop_map(
            |(modifiers, wages, mut orders, players, divisor, number)| CareerScalars {
                player_form_modifiers: modifiers,
                weekly_wage_by_player_index: wages,
                player_positions: orders.pop().expect("the menus' positions"),
                current_match_players: orders.pop().expect("the line-up"),
                career_num_players: players,
                wage_scaling_divisor: divisor,
                sel_team_number: number,
                ..CareerScalars::default()
            },
        )
}

/// A wage knob's value: its default's neighbourhood, or any word.
fn knob(default: u16) -> impl Strategy<Value = u16> {
    prop_oneof![Just(default), 0..=2 * default, any::<u16>()]
}

/// Random wage params, as a world's `career_params.json`.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (knob(33), knob(66), knob(96), knob(100)).prop_map(|(trialist, reserve, scale, pct)| {
        format!(
            "{{\"wage_trialist_pct\": {trialist}, \"wage_reserve_pct\": {reserve}, \
             \"wage_scale\": {scale}, \"wage_pct\": {pct}}}"
        )
        .into_bytes()
    })
}

/// Each record's world facts.
fn facts() -> impl Strategy<Value = [career::WageFacts; CAREER_LINE_UP]> {
    prop::array::uniform32((
        prop::bool::weighted(0.2),
        prop_oneof![4 => Just(0u8), 1 => 0..CALL_UP_KINDS],
    ))
    .prop_map(|facts| facts.map(|(own_extra, call_up)| career::WageFacts { own_extra, call_up }))
}

/// What a case runs.
#[derive(Debug, Clone, Copy)]
enum Case {
    /// A player's form, value and base.
    Value(u16),
    /// Upstream's function.
    Call(CareerFn),
}

/// A case: a slot mostly within the club's.
fn case() -> impl Strategy<Value = Case> {
    let slot = prop_oneof![10 => 0..u16::try_from(CAREER_LINE_UP).expect("32"), 1 => 0..SLOTS];
    (slot, 0..3u8).prop_map(|(slot, kind)| match kind {
        0 => Case::Value(slot),
        1 => Case::Call(CareerFn::UpdateWage { slot }),
        _ => Case::Call(CareerFn::RemoveWage { slot }),
    })
}

/// Whether ours refuses for a reason upstream reads past its tables or divides by zero for.
fn legitimate(state: &CareerState, error: WageError) -> bool {
    let scalars = &state.scalars;
    match error {
        WageError::Player(slot) => slot >= CAREER_LINE_UP,
        WageError::Price { slot, price } => {
            let at = FIRST + slot * PLAYER_LEN + PRICE;
            let copy = state.club_players_in_current() && state.teams.current[at] == price;
            (state.club[at] == price || copy) && price >= STEPS
        }
        WageError::Divisor => scalars.wage_scaling_divisor == 0,
        WageError::Players(players) => usize::from(players) > CAREER_LINE_UP,
        WageError::LineUp { place, record } => {
            state.club_order()[place] == record && usize::from(record) >= CAREER_LINE_UP
        }
        WageError::ShownModifier(slot) => {
            let form = state.teams.current[FIRST + slot * PLAYER_LEN + FORM];
            state.club_players_in_current() && TRIAL_FORMS.contains(&form)
        }
        WageError::Entries(_) | WageError::State(_) => false,
    }
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_wages")
}

#[test]
fn the_career_s_tables_are_upstream_s() {
    let tables = Oracle::lock().career_tables();
    assert_eq!(tables.value_indices, VALUE_INDICES);
    assert_eq!(tables.value_bases, VALUE_BASES);
    assert_eq!(tables.form_divisors, FORM_DIVISORS);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_club_s_wages_are_upstream_s(
        (club, scalars) in (club(), scalars()),
        (text, facts) in (params(), facts()),
        (case, current, shown) in (case(), club(), prop_oneof![3 => Just(false), 1 => Just(true)]),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        let current: [u8; CAREER_RECORD_LEN] = current.try_into().expect("the copy's bytes");
        let mut scalars = scalars;
        if shown {
            scalars.current_team_number = scalars.sel_team_number;
        }
        let teams = Teams { current: Box::new(current), ..Teams::default() };
        let drawn = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams, contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        oracle.set_wage_facts(facts);
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let mut ours = state.clone();
        let team = state.club_team().map_err(|error| TestCaseError::fail(error.to_string()))?;
        let outcome = match case {
            Case::Value(slot) => {
                let slot = usize::from(slot);
                // The base is of the player upstream's `GetPlayer` reaches: the copy's when the
                // menus show the club, its trialists' and reserves' modifiers the layout's.
                let players = state.club_players().map_err(|error| TestCaseError::fail(error.to_string()))?;
                let shown = slot < CAREER_LINE_UP
                    && state.club_players_in_current()
                    && TRIAL_FORMS.contains(&players.form(slot).cast_unsigned());
                if shown {
                    return Ok(());
                }
                (
                    age_adjusted_form(&state, &team, slot),
                    displayed_value(&state, &team, slot),
                    value_base(&state, &players, slot),
                )
            }
            Case::Call(CareerFn::UpdateWage { slot }) => {
                let at = usize::from(slot).min(CAREER_LINE_UP - 1);
                let fact = facts[at];
                let facts = WageFacts { own_extra: fact.own_extra, match_call_up: fact.call_up == 1 };
                let done = update_wage(&mut ours, &params, usize::from(slot), facts);
                (done.map(|()| 0), Ok(0), Ok(0))
            }
            Case::Call(CareerFn::RemoveWage { slot }) => {
                (remove_wage(&mut ours, usize::from(slot)).map(|()| 0), Ok(0), Ok(0))
            }
            Case::Call(other) => panic!("not a wage's: {other:?}"),
        };
        let (form, displayed, base) = match outcome {
            (Ok(form), Ok(displayed), Ok(base)) => (form, displayed, base),
            (Err(error), _, _) | (_, Err(error), _) | (_, _, Err(error)) => {
                prop_assert!(legitimate(&state, error), "refused: {error}");
                prop_assert_eq!(ours, state, "left");
                return Ok(());
            }
        };
        match case {
            Case::Value(slot) => {
                let theirs = oracle.career_player_value(slot);
                prop_assert_eq!((theirs.form, theirs.displayed, theirs.base), (form, displayed, base));
            }
            Case::Call(function) => {
                oracle.call_career(function);
                prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
            }
        }
    }
}
