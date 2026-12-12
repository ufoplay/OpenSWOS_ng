//! The career's money (docs/PLAN.md M7 #2; upstream src/career_status.c): the new balance
//! clamped and the club's status after it (`ClampNewBalanceAndUpdateClubStatus`,
//! `ClearOverdraftStateIfRecovered`), the week's deductions (`ApplyWeeklyFinancialDeductions`:
//! the wages and the running costs of each week since the last one charged, a world's weekly
//! income after each); the season's totals committed (`Career_CommitNewBalanceAndResetFinanceTotals`,
//! src/transfer_market.c: the balance kept as the old one, the totals zeroed, the world's period
//! begun); a world's club money, a component its rules select ([`WorldMoney`]).

use thiserror::Error;

use openswos_career_save_resource::CareerScalars;

use super::state::CareerState;

/// The most a balance holds, in pounds (`ClampNewBalanceAndUpdateClubStatus`).
pub const MOST_BALANCE: i32 = 100_000_000;

/// The club's business flag when the balance is below zero (`_clubBusinessActive`: the
/// original's `smi`, a word of set bits).
const IN_DEBT: u16 = u16::MAX;

/// A key cache entry's byte of its week (`TeamSelectionKeyCache_GetCurrentListPtr()[1]`).
const WEEK_AT: usize = 1;

/// A world's club money (src/world_finance.c; a world's `rules/finance.json`, M7 #2e): its weekly
/// income, its gates' saturation, its financial fair play's count of them, its statement's
/// period. A world without it is [`NoWorldMoney`].
pub trait WorldMoney {
    /// The week's income, after its deductions (`WorldFinance_Charge`).
    fn charge_week(&mut self, state: &mut CareerState);

    /// The statement's period begun, the totals committed (`WorldFinance_PeriodStart`: its TV
    /// share's period).
    fn start_period(&mut self, state: &mut CareerState);

    /// Whether a match's gate past a word saturates rather than wraps (`WorldFinance_On`).
    fn gate_saturates(&self) -> bool;

    /// A match's gate credited, counted (`Ffp_Gate`: financial fair play's season income).
    fn count_gate(&mut self, state: &mut CareerState, credited: i32);
}

/// A world without club money of its own (World 1996-97): the original's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NoWorldMoney;

impl WorldMoney for NoWorldMoney {
    fn charge_week(&mut self, _state: &mut CareerState) {}

    fn start_period(&mut self, _state: &mut CareerState) {}

    fn gate_saturates(&self) -> bool {
        false
    }

    fn count_gate(&mut self, _state: &mut CareerState, _credited: i32) {}
}

/// A world's money when it has one, else the original's (as [`NoWorldMoney`]).
impl<M: WorldMoney> WorldMoney for Option<M> {
    fn charge_week(&mut self, state: &mut CareerState) {
        if let Some(money) = self {
            money.charge_week(state);
        }
    }

    fn start_period(&mut self, state: &mut CareerState) {
        if let Some(money) = self {
            money.start_period(state);
        }
    }

    fn gate_saturates(&self) -> bool {
        self.as_ref().is_some_and(WorldMoney::gate_saturates)
    }

    fn count_gate(&mut self, state: &mut CareerState, credited: i32) {
        if let Some(money) = self {
            money.count_gate(state, credited);
        }
    }
}

/// Why the career's money cannot move on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FinanceError {
    /// The key cache's current entry lies past the cache (upstream reads past the saved bytes).
    #[error("the key cache's current entry at {offset} lies past its {len} bytes")]
    KeyCache {
        /// The entry's offset (`_teamSelectionKeyCacheOffset`).
        offset: u16,
        /// The cache's bytes.
        len: usize,
    },
}

/// The new balance clamped to [`MOST_BALANCE`], the club's business flag set by its sign, the
/// overdraft's streak counted on (a week below zero) or ended
/// (`ClampNewBalanceAndUpdateClubStatus`).
pub fn clamp_balance(scalars: &mut CareerScalars) {
    scalars.new_balance = scalars.new_balance.min(MOST_BALANCE);
    let in_debt = scalars.new_balance < 0;
    scalars.club_business_active = if in_debt { IN_DEBT } else { 0 };
    scalars.overdraft_streak = if in_debt {
        scalars.overdraft_streak.wrapping_add(1)
    } else {
        0
    };
}

/// The overdraft's warning lifted once the balance is back above zero
/// (`ClearOverdraftStateIfRecovered`).
pub fn clear_overdraft_if_recovered(scalars: &mut CareerScalars) {
    if scalars.new_balance >= 0 {
        scalars.overdraft_warning_state = 0;
    }
}

/// The week the key cache's current entry is in (`TeamSelectionKeyCache_GetCurrentListPtr()[1]`).
///
/// # Errors
///
/// [`FinanceError::KeyCache`] when the entry lies past the cache.
pub(crate) fn current_week(scalars: &CareerScalars) -> Result<u8, FinanceError> {
    let offset = scalars.team_selection_key_cache_offset;
    let cache = &scalars.team_selection_key_cache;
    cache
        .get(usize::from(offset) + WEEK_AT)
        .copied()
        .ok_or(FinanceError::KeyCache {
            offset,
            len: cache.len(),
        })
}

/// The week's deductions (`ApplyWeeklyFinancialDeductions`): for each week since the last one
/// charged, the weekly wages and running costs out of the balance and into the season's bills
/// and totals, then the `world`'s weekly income ([`WorldMoney::charge_week`]); the week kept as
/// the last charged; a week before the last one charges nothing and is not kept. Then the
/// balance clamped and the overdraft's warning lifted if recovered.
///
/// # Errors
///
/// [`FinanceError::KeyCache`] when the key cache's current entry lies past the cache; the state
/// is left.
pub fn deduct_weeks(
    state: &mut CareerState,
    world: &mut impl WorldMoney,
) -> Result<(), FinanceError> {
    let week = current_week(&state.scalars)?;
    let last = state.scalars.last_financial_week_index;
    // The same week charges none and keeps itself, as upstream's `diff == 0` does.
    if week >= last {
        for _ in last..week {
            deduct_week(state);
            world.charge_week(state);
        }
        state.scalars.last_financial_week_index = week;
    }
    let scalars = &mut state.scalars;
    clamp_balance(scalars);
    clear_overdraft_if_recovered(scalars);
    Ok(())
}

/// The season's totals committed, once they are due (`Career_CommitNewBalanceAndResetFinanceTotals`:
/// `_financeTotalsNeedResetFlag`): the flag cleared, the new balance kept as the old one, the
/// `world`'s period begun ([`WorldMoney::start_period`]), then the purchases, the sales, the
/// wages' and running costs' bills, the gate receipts, the starting balance's copy and the
/// competitions' bonuses zeroed.
pub fn commit_balance(state: &mut CareerState, world: &mut impl WorldMoney) {
    if state.scalars.finance_totals_need_reset_flag == 0 {
        return;
    }
    state.scalars.finance_totals_need_reset_flag = 0;
    state.scalars.old_balance = state.scalars.new_balance;
    world.start_period(state);
    let scalars = &mut state.scalars;
    scalars.player_purchases = 0;
    scalars.player_sales = 0;
    scalars.player_wages_bill = 0;
    scalars.general_running_costs = 0;
    scalars.gate_receipts = 0;
    scalars.starting_balance_copy = 0;
    scalars.competition_bonuses = 0;
}

/// A week's wages and running costs out of the balance, into the bills and the season's totals
/// (each in a 32-bit word that wraps, as upstream's).
fn deduct_week(state: &mut CareerState) {
    let scalars = &mut state.scalars;
    let season = &mut state.season;
    let wages = scalars.weekly_player_wages.cast_signed();
    scalars.player_wages_bill = scalars.player_wages_bill.wrapping_add(wages);
    scalars.new_balance = scalars.new_balance.wrapping_sub(wages);
    season.wages = season.wages.wrapping_add(wages);
    let running = scalars.weekly_running_costs.cast_signed();
    scalars.general_running_costs = scalars.general_running_costs.wrapping_add(running);
    scalars.new_balance = scalars.new_balance.wrapping_sub(running);
    season.running_costs = season.running_costs.wrapping_add(running);
    season.running_costs_again = season.running_costs_again.wrapping_add(running);
    season.weeks_deducted = season.weeks_deducted.wrapping_add(1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_sim::CAREER_RECORD_LEN;

    /// A key cache's bytes in the tests.
    const CACHE: usize = 24;

    /// A world crediting 1 each week, counted.
    #[derive(Default)]
    struct Weekly(u32);

    impl WorldMoney for Weekly {
        fn charge_week(&mut self, state: &mut CareerState) {
            self.0 += 1;
            state.scalars.new_balance += 1;
        }

        fn start_period(&mut self, state: &mut CareerState) {
            self.0 += 1;
            state.scalars.new_balance += 1;
        }

        fn gate_saturates(&self) -> bool {
            false
        }

        fn count_gate(&mut self, _state: &mut CareerState, _credited: i32) {}
    }

    fn state(week: u8, last: u8) -> CareerState {
        let mut cache = vec![0; CACHE];
        cache[12 + WEEK_AT] = week;
        let scalars = CareerScalars {
            team_selection_key_cache: cache,
            team_selection_key_cache_offset: 12,
            last_financial_week_index: last,
            new_balance: 1000,
            weekly_player_wages: 100,
            weekly_running_costs: 30,
            player_wages_bill: 5,
            general_running_costs: 7,
            ..CareerScalars::default()
        };
        CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        }
    }

    #[test]
    fn a_world_without_money_charges_and_counts_nothing() {
        let mut state = state(5, 2);
        let mut world = NoWorldMoney;
        world.charge_week(&mut state);
        world.start_period(&mut state);
        world.count_gate(&mut state, 7);
        assert_eq!(state, self::state(5, 2));
        assert!(!world.gate_saturates());
    }

    #[test]
    fn a_world_s_money_is_its_own_when_it_has_one() {
        let mut state = state(5, 2);
        let mut none: Option<Weekly> = None;
        none.charge_week(&mut state);
        none.start_period(&mut state);
        none.count_gate(&mut state, 7);
        assert_eq!(state, self::state(5, 2));
        assert!(!none.gate_saturates());
        let mut weekly = Some(Weekly::default());
        weekly.charge_week(&mut state);
        weekly.start_period(&mut state);
        assert_eq!(state.scalars.new_balance, 1002);
        assert_eq!(weekly.map(|world| world.0), Some(2));
    }

    #[test]
    fn a_balance_is_clamped_and_its_debt_counted() {
        let mut scalars = CareerScalars {
            new_balance: MOST_BALANCE + 1,
            overdraft_streak: 3,
            ..CareerScalars::default()
        };
        clamp_balance(&mut scalars);
        assert_eq!(scalars.new_balance, MOST_BALANCE);
        assert_eq!(
            (scalars.club_business_active, scalars.overdraft_streak),
            (0, 0)
        );
        scalars.new_balance = -1;
        clamp_balance(&mut scalars);
        clamp_balance(&mut scalars);
        assert_eq!(scalars.club_business_active, IN_DEBT);
        assert_eq!(scalars.overdraft_streak, 2, "two weeks in debt");
        scalars.new_balance = 0;
        clamp_balance(&mut scalars);
        assert_eq!(
            (scalars.club_business_active, scalars.overdraft_streak),
            (0, 0),
            "nothing is no debt"
        );
    }

    #[test]
    fn an_overdraft_s_warning_is_lifted_once_recovered() {
        let mut scalars = CareerScalars {
            new_balance: -1,
            overdraft_warning_state: 2,
            ..CareerScalars::default()
        };
        clear_overdraft_if_recovered(&mut scalars);
        assert_eq!(scalars.overdraft_warning_state, 2, "still in debt");
        scalars.new_balance = 0;
        clear_overdraft_if_recovered(&mut scalars);
        assert_eq!(scalars.overdraft_warning_state, 0);
    }

    #[test]
    fn each_week_since_the_last_is_charged() {
        let mut state = state(5, 2);
        let mut world = Weekly::default();
        deduct_weeks(&mut state, &mut world).expect("the week");
        assert_eq!(world.0, 3);
        assert_eq!(state.scalars.new_balance, 1000 - 3 * 130 + 3);
        assert_eq!(state.scalars.player_wages_bill, 5 + 300);
        assert_eq!(state.scalars.general_running_costs, 7 + 90);
        assert_eq!(state.scalars.last_financial_week_index, 5);
        assert_eq!(
            state.season,
            SeasonTotals {
                weeks_deducted: 3,
                running_costs: 90,
                running_costs_again: 90,
                wages: 300,
                ..SeasonTotals::default()
            }
        );
    }

    #[test]
    fn the_same_week_or_an_earlier_one_charges_nothing() {
        for (week, last, kept) in [(4, 4, 4), (3, 4, 4)] {
            let mut state = state(week, last);
            state.scalars.new_balance = -5;
            let mut world = Weekly::default();
            deduct_weeks(&mut state, &mut world).expect("the week");
            assert_eq!(world.0, 0, "no charge");
            assert_eq!(state.scalars.new_balance, -5);
            assert_eq!(state.scalars.last_financial_week_index, kept);
            assert_eq!(state.scalars.overdraft_streak, 1, "clamped all the same");
        }
    }

    #[test]
    fn the_totals_are_committed_once_due_the_world_s_period_begun() {
        let mut state = state(5, 2);
        let totals = |scalars: &CareerScalars| {
            [
                scalars.player_purchases,
                scalars.player_sales,
                scalars.player_wages_bill,
                scalars.general_running_costs,
                scalars.gate_receipts,
                scalars.starting_balance_copy,
                scalars.competition_bonuses,
            ]
        };
        let scalars = &mut state.scalars;
        (scalars.player_purchases, scalars.player_sales) = (11, 12);
        (scalars.gate_receipts, scalars.starting_balance_copy) = (13, 14);
        (scalars.competition_bonuses, scalars.old_balance) = (15, 16);
        let before = state.clone();
        let mut world = Weekly::default();
        commit_balance(&mut state, &mut world);
        assert_eq!((state.clone(), world.0), (before.clone(), 0), "not due");
        state.scalars.finance_totals_need_reset_flag = 2;
        commit_balance(&mut state, &mut world);
        assert_eq!(world.0, 1, "the period begun");
        // The old balance the new before the world's period moved it.
        assert_eq!(state.scalars.old_balance, before.scalars.new_balance);
        assert_eq!(state.scalars.new_balance, before.scalars.new_balance + 1);
        assert_eq!(state.scalars.finance_totals_need_reset_flag, 0);
        assert_eq!(totals(&state.scalars), [0; 7]);
    }

    #[test]
    fn an_entry_past_the_cache_is_refused() {
        let mut state = state(5, 2);
        let offset = u16::try_from(CACHE - WEEK_AT).expect("small");
        state.scalars.team_selection_key_cache_offset = offset;
        let before = state.clone();
        assert_eq!(
            deduct_weeks(&mut state, &mut NoWorldMoney),
            Err(FinanceError::KeyCache { offset, len: CACHE })
        );
        assert_eq!(state, before);
    }
}
