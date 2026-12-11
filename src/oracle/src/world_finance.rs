//! A world's club money (upstream src/world_finance.c, M8 #6c), compiled with its functions
//! renamed `upstream_*`: the oracle's stubs of their names answer the other units (1996-97's
//! game: none; Europe 1984-85's career: upstream's); a test runs upstream's in World 2026-27 (`World_Current` answering it, its
//! league groups World 2026-27's tables), the coefficients' world and state its own
//! ([`crate::uefa_coef`]), the settings its own, the career's scalars as the harness sets them.

use crate::Oracle;
use crate::ffi;
use crate::uefa_coef::{CoefSetup, CoefState, PHASE_CLUBS};

/// The world around the money.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FinanceSetup {
    /// Whether the game is a career (`_gameType` 4, else a season's).
    pub career: bool,
    /// The coefficients' world.
    pub coef: CoefSetup,
    /// The coefficients' state (`g_uefaCoef`).
    pub coef_state: CoefState,
    /// The settings `uefa_prizes` and `financial_fair_play` (`ModApi_SettingInt`'s answers).
    pub settings: [bool; 2],
}

/// The UEFA prizes' state (`UefaPrizeState`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PrizeRaw {
    /// `ok`.
    pub ok: u8,
    /// `cup`.
    pub cup: u8,
    /// `season`.
    pub season: u8,
    /// `flags`.
    pub flags: u8,
    /// `wins`.
    pub wins: u8,
    /// `draws`.
    pub draws: u8,
    /// `stage`.
    pub stage: u8,
    /// `off`.
    pub off: u8,
}

/// Financial fair play's state (`FfpState`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FairPlayRaw {
    /// `on`.
    pub on: u8,
    /// `block`.
    pub block: u8,
    /// `valid`.
    pub valid: u8,
    /// `inc`.
    pub income: i32,
    /// `iprev`.
    pub last_income: i32,
    /// `fine`.
    pub fine: i32,
    /// `nch`.
    pub charges: u16,
}

/// The money's state: the saved prizes and fair play, the file's statics.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FinanceState {
    /// `g_uefaPrize`.
    pub prizes: PrizeRaw,
    /// `g_ffp`.
    pub fair_play: FairPlayRaw,
    /// `s_tvPeriod`.
    pub tv_period: i32,
    /// `s_tvPeriodKnown`.
    pub tv_period_known: u8,
    /// `s_ffpWagesEnd`.
    pub wages_end: i32,
    /// `s_ffpSponsorship`.
    pub sponsorship: i32,
}

/// An operation on the money.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinanceOp {
    /// `WorldFinance_On`.
    On,
    /// `WorldFinance_Charge`.
    Charge,
    /// `WorldFinance_PeriodStart`.
    PeriodStart,
    /// `WorldFinance_Loaded`.
    Loaded,
    /// `WorldFinance_PeriodTv(rowsTotal, &show)`.
    PeriodTv(i32),
    /// `UefaPrize_On`.
    PrizesOn,
    /// `UefaPrize_NewCareer`.
    PrizesNewCareer,
    /// `UefaPrize_LoadedWithout`.
    PrizesLoadedWithout,
    /// `UefaPrize_Result(compId, row, played, wins, draws, won, drawn, words)`.
    Result {
        /// `compId`.
        competition: u8,
        /// `row`.
        row: i32,
        /// `played`, `wins`, `draws`.
        line: [u16; 3],
        /// `won`, `drawn`.
        outcome: [bool; 2],
        /// `words`.
        teams: [u16; PHASE_CLUBS],
    },
    /// `UefaPrize_PhaseEnd(compId, finalOrder)`.
    PhaseEnd(u8, [u16; PHASE_CLUBS]),
    /// `UefaPrize_Stage(compId, stage, numTeams, teams)`.
    Stage(u8, i32, Vec<u16>),
    /// `UefaPrize_CupWon(compId, winner)`.
    CupWon(u8, u16),
    /// `UefaPrize_SkipSeasonStartTerm(index)`.
    SkipTerm(u16),
    /// `UefaPrize_ShowRow`.
    ShowRow,
    /// `UefaPrize_Shown`.
    PrizesShown,
    /// `Ffp_NewCareer`.
    FairPlayNewCareer,
    /// `Ffp_LoadedWithout`.
    FairPlayLoadedWithout,
    /// `Ffp_Gate(credited)`.
    Gate(i32),
    /// `Ffp_SeasonStartBefore`.
    SeasonStartBefore,
    /// `Ffp_SeasonStartAfter`.
    SeasonStartAfter,
    /// `Ffp_PurchasesBlocked`.
    PurchasesBlocked,
    /// `Ffp_Shown`.
    FairPlayShown,
    /// `Ffp_RatioText(out, size)`, a buffer of ample size.
    RatioText,
}

/// What an operation answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinanceAnswer {
    /// Nothing.
    None,
    /// A number (a switch, a test).
    Number(i32),
    /// The statement's TV row: whether it is shown, its amount.
    PeriodTv(i32, i32),
    /// A text.
    Text(Vec<u8>),
    /// The chairman's messages shown, each its number and the name it shows.
    Shown(Vec<(u16, Vec<u8>)>),
}

impl Oracle {
    /// `op` on the money's `state` in the world `setup`, the career's scalars as set: its
    /// answer, the state after.
    #[must_use]
    pub fn world_finance(
        &mut self,
        setup: &FinanceSetup,
        state: &FinanceState,
        op: &FinanceOp,
    ) -> (FinanceAnswer, FinanceState) {
        ffi::world_finance::apply(setup, state, op)
    }

    /// The money's state as upstream's globals hold it (a world's career played in it: Europe
    /// 1984-85's).
    #[must_use]
    pub fn world_money(&mut self) -> FinanceState {
        ffi::world_finance::read_state()
    }

    /// The money's state `state` written as upstream's globals hold it (a career's load undone:
    /// its period's TV unknown).
    pub fn set_world_money(&mut self, state: &FinanceState) {
        ffi::world_finance::write_state(state);
    }
}
