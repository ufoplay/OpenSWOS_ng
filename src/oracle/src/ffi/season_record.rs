//! The manager's record of each season (src/career_season_info.c `_seasonInformationsArray`) set
//! and read as the save's typed rows; upstream's season record's functions
//! (src/statistics.c `Career_FillCurrentSeasonInfo`,
//! `Career_StorePromotionRelegationInSeasonInfo`; src/job_offers.c `AcceptJobOffer`) on the
//! career's globals; the world components' answers they read (World 2026-27's), the test's.

use std::ffi::{c_char, c_int};
use std::sync::Mutex;

use openswos_career_save_resource::SeasonInformation;
use openswos_save_json_resource::SaveString;

use super::bindings::career_season_info_c::{_seasonInformationsArray, SeasonInformations};
use super::bindings::job_offers_c as job_offers;
use super::bindings::league_phase_c as phase;
use super::bindings::statistics_c as statistics;
use super::bindings::swos_amiga_data_imports_c as imports;
use super::career::{CAREER_GAME, CONTI_TIER, set_selected, with_in_play};
use crate::career::{POOL_TEAM_LEN, RecordHooks};

/// The rows upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// The bytes a name of a row's competitions is read within (the save's, `emit_str_pool_field`).
const NAME_MOST: usize = 128;

/// The bytes of a row's club's name kept (one less than its 18: the save's loader's).
const CLUB_NAME_KEPT: usize = 17;

/// The rows the last set gave: as many are read back.
static ROWS_SET: Mutex<usize> = Mutex::new(0);

/// The names the rows' competitions' pointers point at, each ended by its terminator; kept until
/// the next set.
static NAMES: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

/// The world components' answers, the test's (none: World 1996-97's).
static mut HOOKS: RecordHooks = RecordHooks {
    super_cups: [false; 2],
    title_won: false,
    league_phases: false,
    trophy_bit: -1,
};

/// `call` with `LeaguePhase_IsCup` answering `phases` for any contest (no league-phase world
/// set), the answer put back after.
pub(crate) fn with_league_phases<T>(phases: bool, call: impl FnOnce() -> T) -> T {
    // SAFETY: plain writes of a global the lock's holder owns, put back after.
    unsafe {
        let held = HOOKS.league_phases;
        HOOKS.league_phases = phases;
        let answer = call();
        HOOKS.league_phases = held;
        answer
    }
}

/// A Super Cup's record line's name, the national one's and the UEFA one's: any, the record
/// reads whether there is one (the titles' lines its name).
static SUPER_CUP_LINES: [&[u8]; 2] = [b"SUPER CUP\0", b"UEFA SUPER CUP\0"];

/// A world's Super Cup's record line this season (src/world_supercup.c `SuperCup_RecordLine`):
/// one when the test's says the club won it, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_RecordLine(uefa: c_int) -> *const c_char {
    let cup = usize::from(uefa != 0);
    // SAFETY: a plain read of a global the lock's holder owns.
    let won = unsafe { HOOKS.super_cups[cup] };
    if won {
        SUPER_CUP_LINES[cup].as_ptr().cast()
    } else {
        std::ptr::null()
    }
}

/// `call` with the Super Cups won `won` (the national one, the UEFA one), the answer put back
/// after.
pub(crate) fn with_super_cups<T>(won: [bool; 2], call: impl FnOnce() -> T) -> T {
    // SAFETY: plain writes of a global the lock's holder owns, put back after.
    unsafe {
        let held = HOOKS.super_cups;
        HOOKS.super_cups = won;
        let answer = call();
        HOOKS.super_cups = held;
        answer
    }
}

/// A title of the league won after it (src/world_playoff.c `WorldPlayoff_TitleWon`): the
/// test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_TitleWon() -> c_int {
    // SAFETY: a plain read of a global the lock's holder owns.
    c_int::from(unsafe { HOOKS.title_won })
}

/// Whether a competition is a league phase's cup (src/league_phase.c `LeaguePhase_IsCup`):
/// upstream's in a league-phase world a test sets, else the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LeaguePhase_IsCup(comp_id: u8) -> c_int {
    if super::league_phase::on() {
        // SAFETY: upstream's; the lock's holder calls.
        return unsafe { phase::upstream_LeaguePhase_IsCup(comp_id) };
    }
    // SAFETY: a plain read of a global the lock's holder owns.
    c_int::from(unsafe { HOOKS.league_phases })
}

/// Another confederation's cup's trophy bit (src/conti_season.c `Conti_TrophyBit`): the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_TrophyBit() -> c_int {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { HOOKS.trophy_bit }
}

/// `bytes` into a C string's array of `N`, up to `kept` of them, then its terminator; the rest
/// zero.
fn c_array<const N: usize>(bytes: &[u8], kept: usize) -> [c_char; N] {
    let mut array = [0; N];
    for (slot, &byte) in array.iter_mut().zip(bytes.iter().take(kept.min(N - 1))) {
        *slot = byte.cast_signed();
    }
    array
}

/// The C string of `array`: its bytes up to its terminator (all of them without one).
fn of_array<const N: usize>(array: [c_char; N]) -> SaveString {
    SaveString(
        array
            .iter()
            .map(|&byte| byte.cast_unsigned())
            .take_while(|&byte| byte != 0)
            .collect(),
    )
}

/// The rows set as upstream holds them (`seasons`, the rest none), each name of a competition
/// a pointer at its own copy (none for an empty one).
pub(crate) fn set_seasons(seasons: &[SeasonInformation]) {
    assert!(seasons.len() <= ROWS, "{} seasons", seasons.len());
    *ROWS_SET.lock().expect("the rows") = seasons.len();
    let mut names = NAMES.lock().expect("the names");
    names.clear();
    let mut pointer = |name: &SaveString| -> *mut u8 {
        if name.as_bytes().is_empty() {
            return std::ptr::null_mut();
        }
        let mut owned = name.as_bytes().to_vec();
        owned.push(0);
        names.push(owned);
        names.last_mut().expect("pushed").as_mut_ptr()
    };
    let rows: Vec<SeasonInformations> = (0..ROWS)
        .map(|at| {
            let Some(season) = seasons.get(at) else {
                // SAFETY: a row of integers and pointers: all zero is none.
                return unsafe { std::mem::zeroed() };
            };
            SeasonInformations {
                clubNo: season.club_no,
                clubName: c_array(season.club_name.as_bytes(), CLUB_NAME_KEPT),
                trophyFlags: season.trophy_flags,
                leagueStrPtr: pointer(&season.league),
                strPtr1: pointer(&season.cup_1),
                strPtr2: pointer(&season.cup_2),
                strPtr3: pointer(&season.cup_3),
                bestScorerNumGoals: season.best_scorer_goals,
                bestScorerName: c_array(season.best_scorer_name.as_bytes(), usize::MAX),
                secondScorerName: c_array(season.second_scorer_name.as_bytes(), usize::MAX),
                comp1Result: season.comp_1_result,
                comp2Result: season.comp_2_result,
                comp3Result: season.comp_3_result,
                comp4Result: season.comp_4_result,
                totalGoalsScored: season.total_goals_scored,
                totalGoalsTaken: season.total_goals_taken,
                totalGames: season.total_games,
                totalWins: season.total_wins,
                totalDrawn: season.total_drawn,
                totalLost: season.total_lost,
                friendlyWins: season.friendly_wins,
                friendlyDraws: season.friendly_draws,
                friendlyLost: season.friendly_lost,
                tourWins: season.tour_wins,
                tourDraws: season.tour_draws,
                tourLost: season.tour_lost,
                tournamentStatus: season.tournament_status,
                managerStatus: season.manager_status,
            }
        })
        .collect();
    // SAFETY: plain writes of whole rows to the lock's holder's array.
    unsafe {
        let array = &raw mut _seasonInformationsArray;
        for (at, row) in rows.into_iter().enumerate() {
            array
                .cast::<SeasonInformations>()
                .add(at)
                .write_unaligned(row);
        }
    }
}

/// The name a row's pointer points at, within the save's bytes (none for none, or past them).
///
/// # Safety
///
/// `pointer` none, or at a C string upstream's rows point at.
unsafe fn name_at(pointer: *const u8) -> SaveString {
    if pointer.is_null() {
        return SaveString::default();
    }
    // SAFETY: the caller's; read up to its terminator, within the save's bytes.
    let bytes: Vec<u8> = unsafe {
        (0..NAME_MOST)
            .map(|at| pointer.add(at).read())
            .take_while(|&byte| byte != 0)
            .collect()
    };
    if bytes.len() >= NAME_MOST {
        return SaveString::default();
    }
    SaveString(bytes)
}

/// The rows upstream holds, as many as the last set.
pub(crate) fn seasons() -> Vec<SeasonInformation> {
    let len = *ROWS_SET.lock().expect("the rows");
    let _names = NAMES.lock().expect("the names");
    (0..len)
        .map(|at| {
            // SAFETY: a plain read of a row of the lock's holder's array; its pointers at the
            // names set or at upstream's.
            unsafe {
                let row = (&raw const _seasonInformationsArray)
                    .cast::<SeasonInformations>()
                    .add(at)
                    .read_unaligned();
                SeasonInformation {
                    club_no: row.clubNo,
                    club_name: of_array(row.clubName),
                    trophy_flags: row.trophyFlags,
                    league: name_at(row.leagueStrPtr),
                    cup_1: name_at(row.strPtr1),
                    cup_2: name_at(row.strPtr2),
                    cup_3: name_at(row.strPtr3),
                    best_scorer_goals: row.bestScorerNumGoals,
                    best_scorer_name: of_array(row.bestScorerName),
                    second_scorer_name: of_array(row.secondScorerName),
                    comp_1_result: row.comp1Result,
                    comp_2_result: row.comp2Result,
                    comp_3_result: row.comp3Result,
                    comp_4_result: row.comp4Result,
                    total_goals_scored: row.totalGoalsScored,
                    total_goals_taken: row.totalGoalsTaken,
                    total_games: row.totalGames,
                    total_wins: row.totalWins,
                    total_drawn: row.totalDrawn,
                    total_lost: row.totalLost,
                    friendly_wins: row.friendlyWins,
                    friendly_draws: row.friendlyDraws,
                    friendly_lost: row.friendlyLost,
                    tour_wins: row.tourWins,
                    tour_draws: row.tourDraws,
                    tour_lost: row.tourLost,
                    tournament_status: row.tournamentStatus,
                    manager_status: row.managerStatus,
                }
            }
        })
        .collect()
}

/// Upstream's `Career_FillCurrentSeasonInfo` on the career's globals, a career's game (else
/// `game`'s type), the competitions in play of `ids` and the other confederation's tier (as the
/// trophies' call's), the world components' `hooks`, the selected teams `teams`: its halt, if any.
pub(crate) fn fill(
    (game, ids, tier): (Option<u16>, [Option<u8>; 4], i32),
    hooks: RecordHooks,
    teams: &[([u8; 2], [u8; POOL_TEAM_LEN])],
) -> Result<(), u16> {
    // SAFETY: the lock's holder's globals set, then upstream's function, then the globals put
    // back.
    unsafe {
        set_selected(teams);
        CONTI_TIER = tier;
        HOOKS = hooks;
        let before = super::stubs::_gameType;
        super::stubs::_gameType = game.unwrap_or(CAREER_GAME);
        let halt = with_in_play(ids, || statistics::Career_FillCurrentSeasonInfo());
        super::stubs::_gameType = before;
        HOOKS = RecordHooks {
            super_cups: [false; 2],
            title_won: false,
            league_phases: false,
            trophy_bit: -1,
        };
        CONTI_TIER = -1;
        halt
    }
}

/// Upstream's `Career_StorePromotionRelegationInSeasonInfo` on the career's globals: its halt,
/// if any.
pub(crate) fn store_promotion() -> Result<(), u16> {
    // SAFETY: upstream's function on the lock's holder's globals.
    super::halting(|| unsafe { statistics::Career_StorePromotionRelegationInSeasonInfo() })
}

/// Upstream's `AcceptJobOffer` on the career's globals, the menu's choice a new offer of
/// `ordinal` (`_jobOfferOrdinal`), or with `new` none an old one of `old` (`_oldJobOfferOrdinal`):
/// its halt, if any.
pub(crate) fn accept_job_offer(new: Option<u16>, old: u16) -> Result<(), u16> {
    // SAFETY: the menu's globals set, then upstream's function on the lock's holder's globals.
    unsafe {
        imports::_jobOfferOrdinal[0] = new.unwrap_or(u16::MAX);
        imports::_oldJobOfferOrdinal[0] = old;
        super::halting(|| job_offers::AcceptJobOffer())
    }
}
