//! `openswos_core::career::finances` against upstream's src/career_status.c, on a career whose
//! money is random (the balance near its most and below zero or any, the weekly wages and
//! running costs, the bills, the club's status, the season's totals) and whose key cache's
//! current entry is random (mostly within the cache, its week near the last one charged or
//! any): the balance clamped (`ClampNewBalanceAndUpdateClubStatus`), the overdraft's warning
//! lifted (`ClearOverdraftStateIfRecovered`), the week's deductions
//! (`ApplyWeeklyFinancialDeductions`, a world's weekly income the oracle's stub crediting a
//! random amount each week, ours the same), the season's totals committed (src/transfer_market.c
//! `Career_CommitNewBalanceAndResetFinanceTotals`, its flag now and then set, a world's period
//! start the oracle's stub crediting a random amount, ours the same). The career after alike,
//! the income charged as often. An entry past the cache, which ours refuses (upstream reads past the saved bytes),
//! is left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::finances::{
    FinanceError, MOST_BALANCE, WorldMoney, clamp_balance, clear_overdraft_if_recovered,
    commit_balance, deduct_weeks,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::career::CareerFn;
use proptest::prelude::*;

/// The key cache's saved bytes (`_teamSelectionKeyCache`'s field in the save's table).
const CACHE: usize = 1870;

/// The weeks either side of the last one charged a current week is mostly drawn within.
const NEAR: u8 = 6;

/// A balance: near its most, near zero, or any.
fn balance() -> impl Strategy<Value = i32> {
    prop_oneof![
        (MOST_BALANCE - 2000..=MOST_BALANCE + 2000),
        (-2000..2000i32),
        any::<i32>(),
    ]
}

/// A weekly amount: a small one, or any word.
fn weekly() -> impl Strategy<Value = u32> {
    prop_oneof![3 => 0..5000u32, 1 => any::<u32>()]
}

/// The key cache's current entry's offset: mostly within the cache, now and then past it.
fn offset() -> impl Strategy<Value = u16> {
    let within = u16::try_from(CACHE - 1).expect("the cache's bytes");
    prop_oneof![20 => 0..within, 1 => any::<u16>()]
}

/// The career's money and its week: the scalars that move, the season's totals.
fn money() -> impl Strategy<Value = (CareerScalars, SeasonTotals)> {
    (
        (balance(), weekly(), weekly(), any::<(i32, i32)>()),
        (any::<u16>(), prop_oneof![Just(0u16), Just(1), any::<u16>()], any::<u16>(), prop_oneof![Just(0u16), Just(1), any::<u16>()]),
        (offset(), any::<u8>(), prop_oneof![3 => -i16::from(NEAR)..=i16::from(NEAR), 1 => any::<u8>().prop_map(i16::from)]),
        prop::collection::vec(any::<u8>(), CACHE),
        (any::<(u16, i32, i32, i32)>(), any::<(i32, i32, u16)>()),
        any::<(i32, i32, i32, i32, i32, i32)>(),
    )
        .prop_map(
            |(
                (new_balance, wages, running, (wages_bill, running_bill)),
                (business, streak, warning, due),
                (offset, last, ahead),
                mut cache,
                (
                    (weeks_deducted, running_costs, running_costs_again, season_wages),
                    (gate_receipts, gate_receipts_again, match_receipts),
                ),
                (purchases, sales, gates, copy, bonuses, old_balance),
            )| {
                let week = u8::try_from((i16::from(last) + ahead).rem_euclid(256)).expect("a byte");
                if let Some(byte) = cache.get_mut(usize::from(offset) + 1) {
                    *byte = week;
                }
                let scalars = CareerScalars {
                    new_balance,
                    weekly_player_wages: wages,
                    weekly_running_costs: running,
                    player_wages_bill: wages_bill,
                    general_running_costs: running_bill,
                    club_business_active: business,
                    overdraft_streak: streak,
                    overdraft_warning_state: warning,
                    last_financial_week_index: last,
                    team_selection_key_cache: cache,
                    team_selection_key_cache_offset: offset,
                    finance_totals_need_reset_flag: due,
                    player_purchases: purchases,
                    player_sales: sales,
                    gate_receipts: gates,
                    starting_balance_copy: copy,
                    competition_bonuses: bonuses,
                    old_balance,
                    ..CareerScalars::default()
                };
                let season = SeasonTotals {
                    weeks_deducted,
                    running_costs,
                    running_costs_again,
                    wages: season_wages,
                    gate_receipts,
                    gate_receipts_again,
                    match_receipts,
                };
                (scalars, season)
            },
        )
}

/// A function of the career's money.
fn function() -> impl Strategy<Value = CareerFn> {
    prop_oneof![
        1 => Just(CareerFn::ClampBalance),
        1 => Just(CareerFn::ClearOverdraft),
        4 => prop_oneof![Just(0), -5000..5000i32, any::<i32>()]
            .prop_map(|credit| CareerFn::DeductWeeks { credit }),
        2 => prop_oneof![Just(0), -5000..5000i32, any::<i32>()]
            .prop_map(|credit| CareerFn::CommitBalance { credit }),
    ]
}

/// A world's weekly income crediting a fixed amount (wrapping), the charges counted.
struct Credit {
    /// The credit.
    credit: i32,
    /// The charges.
    charges: u32,
}

impl WorldMoney for Credit {
    fn charge_week(&mut self, state: &mut CareerState) {
        state.scalars.new_balance = state.scalars.new_balance.wrapping_add(self.credit);
        self.charges += 1;
    }

    fn start_period(&mut self, state: &mut CareerState) {
        self.charge_week(state);
    }

    fn gate_saturates(&self) -> bool {
        false
    }

    fn count_gate(&mut self, _state: &mut CareerState, _credited: i32) {}
}

/// Ours: `function` on `state`, the times a world's weekly income was charged.
fn ours(state: &mut CareerState, function: CareerFn) -> Result<u32, FinanceError> {
    match function {
        CareerFn::ClampBalance => clamp_balance(&mut state.scalars),
        CareerFn::ClearOverdraft => clear_overdraft_if_recovered(&mut state.scalars),
        CareerFn::DeductWeeks { credit } => {
            let mut world = Credit { credit, charges: 0 };
            deduct_weeks(state, &mut world)?;
            return Ok(world.charges);
        }
        CareerFn::CommitBalance { credit } => {
            let mut world = Credit { credit, charges: 0 };
            commit_balance(state, &mut world);
            return Ok(world.charges);
        }
        CareerFn::UpdateWage { .. } | CareerFn::RemoveWage { .. } => {
            panic!("not the money's: {function:?}")
        }
    }
    Ok(0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_career_s_money_is_upstream_s((scalars, season) in money(), function in function()) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let drawn = CareerState { scalars, club: Box::new([0; CAREER_RECORD_LEN]), season, markets: Markets::default(), teams: Teams::default(), contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut ours_state = state.clone();
        let charges = match ours(&mut ours_state, function) {
            Ok(charges) => charges,
            Err(FinanceError::KeyCache { offset, len }) => {
                prop_assert!(usize::from(offset) + 1 >= len, "refused within the cache");
                prop_assert_eq!(ours_state, state, "left");
                return Ok(());
            }
        };
        let theirs = oracle.call_career(function);
        prop_assert_eq!(theirs, charges, "the weekly income's charges");
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours_state);
    }
}
