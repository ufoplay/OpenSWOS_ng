//! src/world_finance.c, a world's club money (M8 #6c), compiled with its functions renamed
//! `upstream_*` (the stubs of their names answer the other units: 1996-97's game, none). A test
//! runs upstream's ([`apply`]) in World 2026-27: `World_Current` answering it, its league groups
//! World 2026-27's tables, the coefficients' world and state the test's
//! ([`super::uefa_coef`], `UefaCoef_On` and `UefaCoef_Club` upstream's while it plays), the
//! world mod's settings the test's (`ModApi_SettingInt`), the chairman's memo recorded
//! ([`super::career::take_shown`]) with its sum's digits (`Int2Pounds`).

use std::ffi::{c_char, c_void};

use super::bindings::world_finance_c as finance;
use super::{career, stubs, uefa_coef};
use crate::world_finance::{
    FairPlayRaw, FinanceAnswer, FinanceOp, FinanceSetup, FinanceState, PrizeRaw,
};

/// A career's game type (`GAME_TYPE_CAREER`).
const CAREER: u16 = 4;

/// A season's game type, a game other than a career's (`GAME_TYPE_SEASON`).
const SEASON: u16 = 3;

/// The ratio's buffer: ample for its text.
const RATIO_BUFFER: usize = 64;

/// The setting of the UEFA prizes (`uefa_prizes`).
const PRIZES_KEY: &[u8] = b"uefa_prizes";

/// The setting of financial fair play (`financial_fair_play`).
const FAIR_PLAY_KEY: &[u8] = b"financial_fair_play";

unsafe extern "C" {
    /// The address of `s_tvPeriod` (`int32_t`).
    #[link_name = "oracle_static_world_finance_s_tvPeriod"]
    fn tv_period() -> *mut c_void;
    /// The address of `s_tvPeriodKnown` (`uint8_t`).
    #[link_name = "oracle_static_world_finance_s_tvPeriodKnown"]
    fn tv_period_known() -> *mut c_void;
    /// The address of `s_ffpWagesEnd` (`int32_t`).
    #[link_name = "oracle_static_world_finance_s_ffpWagesEnd"]
    fn wages_end() -> *mut c_void;
    /// The address of `s_ffpSponsorship` (`int32_t`).
    #[link_name = "oracle_static_world_finance_s_ffpSponsorship"]
    fn sponsorship() -> *mut c_void;
}

/// Whether a test runs upstream's money ([`apply`]).
static mut PLAYING: bool = false;

/// The world mod's settings while it does: `uefa_prizes`, `financial_fair_play`.
static mut SETTINGS: [bool; 2] = [false; 2];

/// Whether a test runs upstream's money: the coefficients' stubs answer upstream's.
pub(super) fn playing() -> bool {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { PLAYING }
}

/// The world mod's setting of key `key` while a test runs upstream's money, none otherwise.
pub(super) fn setting(key: &[u8]) -> Option<bool> {
    // SAFETY: plain reads of globals the lock's holder owns.
    let (playing, [prizes, fair_play]) = unsafe { (PLAYING, SETTINGS) };
    if !playing {
        return None;
    }
    match key {
        PRIZES_KEY => Some(prizes),
        FAIR_PLAY_KEY => Some(fair_play),
        _ => None,
    }
}

/// No test running upstream's money, its state zero (the lock's start).
pub(crate) fn reset() {
    write_state(&FinanceState::default());
    // SAFETY: plain writes to globals the lock's holder owns.
    unsafe {
        PLAYING = false;
        SETTINGS = [false; 2];
    }
}

/// `state` written as upstream's.
pub(super) fn write_state(state: &FinanceState) {
    let FinanceState {
        prizes,
        fair_play,
        tv_period: period,
        tv_period_known: known,
        wages_end: wages,
        sponsorship: sponsor,
    } = *state;
    // SAFETY: plain writes to globals the lock's holder owns; the accessors give the statics'
    // addresses, of the types written.
    unsafe {
        finance::g_uefaPrize = finance::UefaPrizeState {
            ok: prizes.ok,
            cup: prizes.cup,
            season: prizes.season,
            flags: prizes.flags,
            wins: prizes.wins,
            draws: prizes.draws,
            stage: prizes.stage,
            off: prizes.off,
        };
        finance::g_ffp = finance::FfpState {
            on: fair_play.on,
            block: fair_play.block,
            valid: fair_play.valid,
            inc: fair_play.income,
            iprev: fair_play.last_income,
            fine: fair_play.fine,
            nch: fair_play.charges,
        };
        tv_period().cast::<i32>().write(period);
        tv_period_known().cast::<u8>().write(known);
        wages_end().cast::<i32>().write(wages);
        sponsorship().cast::<i32>().write(sponsor);
    }
}

/// Upstream's state read.
pub(super) fn read_state() -> FinanceState {
    // SAFETY: plain reads of globals the lock's holder owns; the accessors give the statics'
    // addresses, of the types read.
    unsafe {
        let prizes = finance::g_uefaPrize;
        let fair_play = finance::g_ffp;
        FinanceState {
            prizes: PrizeRaw {
                ok: prizes.ok,
                cup: prizes.cup,
                season: prizes.season,
                flags: prizes.flags,
                wins: prizes.wins,
                draws: prizes.draws,
                stage: prizes.stage,
                off: prizes.off,
            },
            fair_play: FairPlayRaw {
                on: fair_play.on,
                block: fair_play.block,
                valid: fair_play.valid,
                income: fair_play.inc,
                last_income: fair_play.iprev,
                fine: fair_play.fine,
                charges: fair_play.nch,
            },
            tv_period: tv_period().cast::<i32>().read(),
            tv_period_known: tv_period_known().cast::<u8>().read(),
            wages_end: wages_end().cast::<i32>().read(),
            sponsorship: sponsorship().cast::<i32>().read(),
        }
    }
}

/// The text upstream wrote into `buffer`, to its 0.
fn text(buffer: &[c_char]) -> Vec<u8> {
    buffer
        .iter()
        .map(|&byte| byte.to_ne_bytes()[0])
        .take_while(|&byte| byte != 0)
        .collect()
}

/// `count` of `teams`, as upstream takes a count of words.
fn count(teams: &[u16]) -> i32 {
    i32::try_from(teams.len()).expect("a few clubs")
}

/// Upstream's `op`, the world set.
///
/// # Safety
///
/// The world, the coefficients and the state are set; the words passed are as many as each
/// count states.
unsafe fn call(op: &FinanceOp) -> FinanceAnswer {
    // SAFETY: the caller's.
    unsafe {
        match op {
            FinanceOp::On => FinanceAnswer::Number(finance::upstream_WorldFinance_On()),
            FinanceOp::Charge => {
                finance::upstream_WorldFinance_Charge();
                FinanceAnswer::None
            }
            FinanceOp::PeriodStart => {
                finance::upstream_WorldFinance_PeriodStart();
                FinanceAnswer::None
            }
            FinanceOp::Loaded => {
                finance::upstream_WorldFinance_Loaded();
                FinanceAnswer::None
            }
            &FinanceOp::PeriodTv(rows) => {
                let mut show = 0;
                let tv = finance::upstream_WorldFinance_PeriodTv(rows, &raw mut show);
                FinanceAnswer::PeriodTv(show, tv)
            }
            FinanceOp::PrizesOn => FinanceAnswer::Number(finance::upstream_UefaPrize_On()),
            FinanceOp::PrizesNewCareer => {
                finance::upstream_UefaPrize_NewCareer();
                FinanceAnswer::None
            }
            FinanceOp::PrizesLoadedWithout => {
                finance::upstream_UefaPrize_LoadedWithout();
                FinanceAnswer::None
            }
            FinanceOp::Result {
                competition,
                row,
                line: [played, wins, draws],
                outcome: [won, drawn],
                teams,
            } => {
                finance::upstream_UefaPrize_Result(
                    *competition,
                    *row,
                    *played,
                    *wins,
                    *draws,
                    i32::from(*won),
                    i32::from(*drawn),
                    teams.as_ptr(),
                );
                FinanceAnswer::None
            }
            FinanceOp::PhaseEnd(competition, order) => {
                finance::upstream_UefaPrize_PhaseEnd(*competition, order.as_ptr());
                FinanceAnswer::None
            }
            FinanceOp::Stage(competition, stage, teams) => {
                finance::upstream_UefaPrize_Stage(
                    *competition,
                    *stage,
                    count(teams),
                    teams.as_ptr(),
                );
                FinanceAnswer::None
            }
            &FinanceOp::CupWon(competition, winner) => {
                finance::upstream_UefaPrize_CupWon(competition, winner);
                FinanceAnswer::None
            }
            &FinanceOp::SkipTerm(index) => {
                FinanceAnswer::Number(finance::upstream_UefaPrize_SkipSeasonStartTerm(index))
            }
            FinanceOp::ShowRow => FinanceAnswer::Number(finance::upstream_UefaPrize_ShowRow()),
            FinanceOp::PrizesShown => FinanceAnswer::Number(finance::upstream_UefaPrize_Shown()),
            FinanceOp::FairPlayNewCareer => {
                finance::upstream_Ffp_NewCareer();
                FinanceAnswer::None
            }
            FinanceOp::FairPlayLoadedWithout => {
                finance::upstream_Ffp_LoadedWithout();
                FinanceAnswer::None
            }
            &FinanceOp::Gate(credited) => {
                finance::upstream_Ffp_Gate(credited);
                FinanceAnswer::None
            }
            FinanceOp::SeasonStartBefore => {
                finance::upstream_Ffp_SeasonStartBefore();
                FinanceAnswer::None
            }
            FinanceOp::SeasonStartAfter => {
                finance::upstream_Ffp_SeasonStartAfter();
                FinanceAnswer::Shown(career::take_shown())
            }
            FinanceOp::PurchasesBlocked => {
                FinanceAnswer::Number(finance::upstream_Ffp_PurchasesBlocked())
            }
            FinanceOp::FairPlayShown => FinanceAnswer::Number(finance::upstream_Ffp_Shown()),
            FinanceOp::RatioText => {
                let mut buffer: [c_char; RATIO_BUFFER] = [0; RATIO_BUFFER];
                finance::upstream_Ffp_RatioText(
                    buffer.as_mut_ptr(),
                    i32::try_from(RATIO_BUFFER).expect("a small buffer"),
                );
                FinanceAnswer::Text(text(&buffer))
            }
        }
    }
}

/// See [`crate::Oracle::world_finance`].
pub(crate) fn apply(
    setup: &FinanceSetup,
    state: &FinanceState,
    op: &FinanceOp,
) -> (FinanceAnswer, FinanceState) {
    uefa_coef::set_world(&setup.coef);
    uefa_coef::write_state(&setup.coef_state);
    write_state(state);
    career::clear_shown();
    // SAFETY: plain reads and writes of globals the lock's holder owns, put back after the call.
    let (world, game) = unsafe {
        let before = (stubs::WORLD, stubs::_gameType);
        PLAYING = true;
        SETTINGS = setup.settings;
        stubs::WORLD = stubs::WORLD_2627;
        stubs::WORLD_2627_TABLES = true;
        stubs::_gameType = if setup.career { CAREER } else { SEASON };
        before
    };
    // SAFETY: the world, the coefficients and the state just set; the operations' words are
    // as many as their counts.
    let answer = unsafe { call(op) };
    let after = read_state();
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        PLAYING = false;
        stubs::WORLD = world;
        stubs::WORLD_2627_TABLES = false;
        stubs::_gameType = game;
    }
    uefa_coef::reset();
    (answer, after)
}

/// A sum of money as text (src/string_utils.c `Int2Pounds`, which the oracle does not compile):
/// its decimal digits, as the tests read the chairman's memo's sum.
///
/// # Safety
///
/// `dst` holds the digits and their 0.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn Int2Pounds(pounds: u32, dst: *mut u8) {
    for (at, byte) in pounds
        .to_string()
        .bytes()
        .chain(std::iter::once(0))
        .enumerate()
    {
        // SAFETY: the caller's buffer holds them.
        unsafe { dst.add(at).write(byte) };
    }
}
