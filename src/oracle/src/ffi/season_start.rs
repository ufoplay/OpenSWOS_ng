//! Upstream's helpers of a season's start (M7 #9b1) on the career's globals: the markets' state
//! (src/career_init.c), the season's money (src/career_status.c), the teams' budget ranks
//! (src/diy_competition.c), a national team's nationality and file (src/teams.c).

use std::ffi::c_char;
use std::sync::atomic::{AtomicBool, Ordering};

use super::bindings::career_init_c as init;
use super::bindings::career_status_c as status;
use super::bindings::diy_competition_c as diy;
use super::bindings::season_extra_c as extra;
use super::bindings::swos_data_typed_stubs_c as typed;
use super::bindings::teams_c as teams;
use super::bindings::world_finance_c as finance;
use super::career::{CONTI_TIER, TEAM_LEN, set_selected};

/// Whether a world's UEFA prizes pay the season's European term (`UefaPrize_SkipSeasonStartTerm`):
/// the test's.
static mut PRIZES_PAY: bool = false;

/// The record the European slot's pointer points at when the club plays a continental cup (its
/// bytes are not read).
static mut EUROPEAN: [u8; 2] = [0; 2];

/// Whether a world's UEFA prizes pay the season's European term of the cup of index `index`
/// (src/world_finance.c `UefaPrize_SkipSeasonStartTerm`): the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaPrize_SkipSeasonStartTerm(index: u16) -> i32 {
    // SAFETY: upstream's on its own state (Europe 1984-85's money); a plain read of a global the
    // lock's holder owns.
    super::stubs::world_8485(
        || unsafe { finance::upstream_UefaPrize_SkipSeasonStartTerm(index) },
        i32::from(unsafe { PRIZES_PAY }),
    )
}

/// A world club's own players past its 16 taken into the squad at a season's start
/// (src/squad_extras.c `SquadExtras_TakeAdded`): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_TakeAdded() -> i32 {
    0
}

/// Upstream's markets at a career's start (`Career_InitTransferMarketState`) or a season's
/// (`Career_InitSeasonTransferMarketState`).
pub(crate) fn markets(season: bool) {
    // SAFETY: upstream's functions on the career's globals the lock's holder owns.
    unsafe {
        if season {
            init::Career_InitSeasonTransferMarketState();
        } else {
            init::Career_InitTransferMarketState();
        }
    }
}

/// Upstream's season's money at its start (`Career_InitializeNewSeasonFinances`): the club
/// playing a continental cup or not (its pointer), the world's UEFA prizes paying its term or
/// not, another confederation's tie's trophy tier (-1 none): its halt, if any.
pub(crate) fn new_season_finances(
    (european, prizes_pay, conti_tier): (bool, bool, i32),
) -> Result<(), u16> {
    // SAFETY: the lock's holder's globals set, then upstream's function, the globals cleared.
    unsafe {
        PRIZES_PAY = prizes_pay;
        CONTI_TIER = conti_tier;
        typed::_quaternaryCompetitionPtr = if european {
            (&raw mut EUROPEAN).cast::<u8>()
        } else {
            std::ptr::null_mut()
        };
        let halt = super::halting(|| status::Career_InitializeNewSeasonFinances());
        typed::_quaternaryCompetitionPtr = std::ptr::null_mut();
        PRIZES_PAY = false;
        CONTI_TIER = -1;
        halt
    }
}

/// Upstream's teams' budget ranks (`InitializeNewSeason_BuildTeamBudgetRankTable`), the selected
/// teams `teams` the stubbed loader gives: its halt, if any.
pub(crate) fn budget_ranks(teams: &[([u8; 2], [u8; TEAM_LEN])]) -> Result<(), u16> {
    // SAFETY: the lock's holder's globals set, then upstream's function.
    unsafe {
        set_selected(teams);
        super::halting(|| diy::InitializeNewSeason_BuildTeamBudgetRankTable())
    }
}

/// Upstream's nationality and clubs' team file of the national team of number `team`
/// (`GetNationalityAndTeamFile`), or its halt.
pub(crate) fn nationality_and_file(team: u16) -> Result<(u8, u8), u16> {
    let mut packed = 0;
    // SAFETY: upstream's function on the tables the lock's holder owns.
    super::halting(|| unsafe { packed = teams::GetNationalityAndTeamFile(team) })?;
    let [file, _, nationality, _] = packed.to_le_bytes();
    Ok((nationality, file))
}

/// The career club's tie in another confederation's cup this season (src/conti_season.c
/// `Conti_SeasonTie`): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_SeasonTie(_index: *mut u16) -> *mut u8 {
    std::ptr::null_mut()
}

/// The career club's state's championship for the league cup's slot (src/states.c
/// `States_SlotContest`): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn States_SlotContest() -> *mut u8 {
    std::ptr::null_mut()
}

/// Last season's play-off gone (src/world_playoff.c `WorldPlayoff_Reset`): none in the
/// oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_Reset() {}

/// The Serie D cup's rounds before the first match (src/world_cupd.c `CupD_SeasonStart`): none
/// in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_SeasonStart() {}

/// A world's Super Cup's tie built early (src/world_supercup.c `SuperCup_SeasonStart`): none in
/// the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_SeasonStart() {}

/// A world's cups' summary begun again (src/cup_record.c `CupRecord_SeasonStart`): none in the
/// oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupRecord_SeasonStart() {}

/// A world's financial fair play before the season's money (src/world_finance.c
/// `Ffp_SeasonStartBefore`): upstream's while Europe 1984-85 is the world played, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ffp_SeasonStartBefore() {
    // SAFETY: upstream's on the career's globals.
    super::stubs::world_8485(|| unsafe { finance::upstream_Ffp_SeasonStartBefore() }, ());
}

/// A world's financial fair play after the season's money (`Ffp_SeasonStartAfter`): upstream's
/// while Europe 1984-85 is the world played, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ffp_SeasonStartAfter() {
    // SAFETY: upstream's on the career's globals.
    super::stubs::world_8485(|| unsafe { finance::upstream_Ffp_SeasonStartAfter() }, ());
}

/// A club taken on (src/squad_extras.c `SquadExtras_ClubLoaded`): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_ClubLoaded() {}

/// The manager leaving his club (src/squad_extras.c `SquadExtras_JobChange`): none in the
/// oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_JobChange() {}

/// SWOS.ini's options a game applies over its defaults (src/arcade.c `g_arcadeOpts`, the SDL
/// front end's, which `SetDefaultOptions` reads): none, as a game of no saved options starts.
#[unsafe(no_mangle)]
pub(crate) static mut g_arcadeOpts: *mut std::ffi::c_void = std::ptr::null_mut();

/// Upstream's `call` on the career's globals, upstream's own loader of the career's held teams:
/// what it returns (a division), or its halt.
pub(crate) fn club_call(call: crate::career::ClubCall) -> Result<Option<i16>, u16> {
    use super::bindings::career_teams_c as career_teams;
    use super::bindings::menus_c as menus;
    use super::bindings::transfer_market_c as market;
    let mut answer = None;
    // SAFETY: plain writes of globals the lock's holder owns; upstream's functions on them.
    let halt = super::halting(|| unsafe {
        super::stubs::CAREER_TEAMS = true;
        match call {
            crate::career::ClubCall::UserTactics => menus::InitUserTactics(),
            crate::career::ClubCall::Variables(game, tick) => {
                super::bindings::swos_amiga_data_imports_c::_currentTick = [tick];
                menus::InitCareerVariables(game);
            }
            crate::career::ClubCall::League(team) => {
                answer = Some(career_teams::GetTeamLeague(team))
            }
            crate::career::ClubCall::Take(team, balance) => {
                init::Career_InitializeSelectedTeamAndStartingBalance(team, balance);
            }
            crate::career::ClubCall::Next(team, funds) => {
                init::Career_ContinueToNextSeasonInitTeamAndFunds(team, funds);
            }
            crate::career::ClubCall::Pool => {
                market::Career_BuildForeignMarketPoolFromSelectedTeam()
            }
            crate::career::ClubCall::DefaultOptions => menus::SetDefaultOptions(),
        }
    });
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { super::stubs::CAREER_TEAMS = false };
    halt.map(|()| answer)
}

/// A new career's reset (src/bteam.c `BTeam_Reset`: a world's B teams' call-ups none): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn BTeam_Reset() {}

/// A loaded career's world's play-off groups' record (src/world_playoff.c
/// `WorldPlayoff_GroupsRecord`): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_GroupsRecord() -> *mut u8 {
    std::ptr::null_mut()
}

/// A loaded career's state championship (src/states.c `States_RestoreContest`): none in the
/// oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn States_RestoreContest() -> *mut u8 {
    std::ptr::null_mut()
}

/// A loaded career's other confederation's tie (src/conti_season.c `Conti_RestoreTie`): none
/// in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_RestoreTie(_index: u16) -> *mut u8 {
    std::ptr::null_mut()
}

/// A loaded career's world's play-off slot restored (src/world_playoff.c
/// `WorldPlayoff_RestoreSlot`): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_RestoreSlot() {}

/// A loaded career's Super Cup slot restored (src/world_supercup.c `SuperCup_RestoreSlot`):
/// none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_RestoreSlot() {}

/// A loaded career's Coppa Italia Serie D slot restored (src/world_cupd.c `CupD_RestoreSlot`):
/// none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_RestoreSlot() {}

/// A season's end (src/bteam.c `BTeam_ReturnAll`: a world's B teams' call-ups back): none in
/// the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn BTeam_ReturnAll() {}

/// A mod's hook of the season set up (src/mod_hooks.c `ModHooks_CareerSeasonEnd`): the front
/// end's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_CareerSeasonEnd(_season: u16) {}

/// A mod's screen before the next season's menu (src/mod_hooks.c
/// `ModHooks_CareerBeforeContinue`): the front end's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_CareerBeforeContinue() {}

/// A new career's reset (src/conti_season.c `Conti_Reset`: another confederation's cups begun again): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_Reset() {}

/// A new career's reset (src/cpu_replace.c `CpuRepl_NewCareer`: a world's computer replacements begun again): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CpuRepl_NewCareer() {}

/// A new career's reset (src/world_cupd.c `CupD_Reset`: the Serie D cup begun again): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_Reset() {}

/// A new career's reset (src/cup_record.c `CupRecord_Reset`: a world's cups' summary begun again): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupRecord_Reset() {}

/// A new career's reset (src/world_finance.c `Ffp_NewCareer`: a world's financial fair play
/// begun again): upstream's while Europe 1984-85 is the world played, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ffp_NewCareer() {
    // SAFETY: upstream's on its own state.
    super::stubs::world_8485(|| unsafe { finance::upstream_Ffp_NewCareer() }, ());
}

/// A new career's reset (src/mod_hooks.c `ModHooks_CareerNew`: a career mod's new career (mods are out of scope)): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_CareerNew() {}

/// A new career's reset (src/squad_extras.c `SquadExtras_Reset`: a world club's players past its 16 none gone): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_Reset() {}

/// A new career's reset (src/states.c `States_Reset`: a world's state championships begun again): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn States_Reset() {}

/// A new career's reset (src/world_supercup.c `SuperCup_Reset`: a world's Super Cups begun again): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_Reset() {}

/// src/ic2026.c `g_ic2026` (World 2026-27's 2026 Intercontinental Cup's state): none running in
/// the oracle's worlds (its season 0: the save writes none of it) but as a test sets it.
#[unsafe(no_mangle)]
pub(crate) static mut g_ic2026: super::bindings::ic2026_c::Ic2026State =
    // SAFETY: an integers-only record: all 0 is its none.
    unsafe { std::mem::zeroed() };

/// A new career's reset (src/ic2026.c `Ic2026_Reset`: the 2026 Intercontinental Cup begun
/// again): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ic2026_Reset() {}

/// A loaded career's 2026 Intercontinental Cup tie back in slot 4 (src/ic2026.c
/// `Ic2026_RestoreSlot`): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ic2026_RestoreSlot() {}

/// A tie decided, told the 2026 Intercontinental Cup (src/ic2026.c `Ic2026_TieDecided`): none in
/// the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ic2026_TieDecided(_first: u16, _second: u16, _second_won: i32) {}

/// Whether the season's extra rows' stubs reach upstream's src/season_extra.c (renamed
/// `upstream_*`): while a test runs upstream's career save over them ([`super::rows_save`]).
pub(super) static LIVE_EXTRAS: AtomicBool = AtomicBool::new(false);

/// Whether the stubs reach upstream's.
fn live_extras() -> bool {
    LIVE_EXTRAS.load(Ordering::Relaxed)
}

/// A new career's reset (src/season_extra.c `SeasonExtra_Reset`: a season's competition rows past
/// the record's four none): none in the oracle's worlds, upstream's when live.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SeasonExtra_Reset() {
    if live_extras() {
        // SAFETY: upstream's reset of a global the lock's holder owns.
        unsafe { extra::upstream_SeasonExtra_Reset() };
    }
}

/// A season's extra row (src/season_extra.c `SeasonExtra_Get`): none in the oracle's worlds,
/// upstream's when live.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SeasonExtra_Get(season: i32, row: i32) -> *const u8 {
    if live_extras() {
        // SAFETY: upstream's read of a global the lock's holder owns.
        return unsafe { extra::upstream_SeasonExtra_Get(season, row) }.cast::<u8>();
    }
    std::ptr::null()
}

/// A season's extra row added (src/season_extra.c `SeasonExtra_Add`): no room in the oracle's
/// worlds, upstream's when live.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SeasonExtra_Add(season: i32, name: *const u8, code: i8) -> i32 {
    if live_extras() {
        // SAFETY: upstream's write of a global the lock's holder owns; the name is the caller's
        // C string.
        return unsafe { extra::upstream_SeasonExtra_Add(season, name.cast::<c_char>(), code) };
    }
    0
}

/// A contest's line kept as a season's extra row (src/season_extra.c `SeasonExtra_Freeze`): no
/// room in the oracle's worlds; its code recorded while a test runs upstream's other
/// confederations' glue ([`super::conti_season::frozen`]); upstream's when live.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SeasonExtra_Freeze(season: i32, name: *const u8, code: i8) -> i32 {
    if live_extras() {
        // SAFETY: as `SeasonExtra_Add`.
        return unsafe { extra::upstream_SeasonExtra_Freeze(season, name.cast::<c_char>(), code) };
    }
    super::conti_season::frozen(code);
    0
}

/// A new career's reset (src/world_finance.c `UefaPrize_NewCareer`: a world's UEFA prizes none
/// reached): upstream's while Europe 1984-85 is the world played, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaPrize_NewCareer() {
    // SAFETY: upstream's on its own state.
    super::stubs::world_8485(|| unsafe { finance::upstream_UefaPrize_NewCareer() }, ());
}

/// A new career's reset (src/world_playoff.c `WorldPlayoff_ResetStageTitles`: a world's play-offs' stage titles none): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_ResetStageTitles() {}

/// A new career's reset (src/world_rules.c `WorldRules_NewCareer`: a world's rules' generator anew): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_NewCareer() {}

/// A new career's reset (src/world_winners.c `WorldWinners_Reset`: a world's winners none): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldWinners_Reset() {}
