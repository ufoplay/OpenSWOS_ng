//! src/league_playoffs.c: a league's stage tables (`g_leagueStages`), read; reset as upstream
//! resets them (`LeaguePlayoffs_ResetStages`).

use super::bindings::league_playoffs_c as playoffs;
use crate::knockouts::{BankSetup, RowSetup};

/// A row of the setup's.
fn row_setup(row: &playoffs::sr_row) -> RowSetup {
    [row.team, row.glob, row.won, row.gf, row.ga, row.pts]
}

/// Every league's stage tables now, bank by bank.
pub(crate) fn stage_banks() -> Vec<BankSetup> {
    // SAFETY: a plain read of a global the lock's holder owns.
    let banks = unsafe { (&raw const playoffs::g_leagueStages).as_ref() }.expect("a global");
    banks
        .iter()
        .map(|bank| BankSetup {
            used: bank.used,
            key: bank.key,
            fresh: bank.fresh,
            counts: bank.n,
            tables: Box::new(bank.r.map(|table| table.map(|kept| row_setup(&kept)))),
            kept_division: bank.kept_div,
            kept_count: bank.n_kept,
            kept: Box::new(bank.kept.map(|kept| row_setup(&kept))),
        })
        .collect()
}

/// Every bank free, the promedio's history cleared (upstream's at a new career).
pub(super) fn reset() {
    // SAFETY: the function clears two globals the lock's holder owns.
    unsafe { playoffs::LeaguePlayoffs_ResetStages() };
}
