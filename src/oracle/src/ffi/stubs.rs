//! The externs the compiled units reference that the oracle does not compile, defined in Rust
//! with their upstream values (docs/PLAN.md §7.3). Each global is reset by [`reset`]. A
//! function stub records what the tests need to see, or panics as upstream halts.

use super::bindings::league_phase_c as phase;
use super::bindings::states_c;
use super::bindings::world_cups_c as cups;
use super::bindings::world_finance_c as finance;
use super::bindings::world_rules_c as rules;
use super::world_rules;
use std::ffi::{c_char, c_int, c_void};
use std::panic::panic_any;

/// `_replayFixedRandom`'s value when no recording pins the generators (upstream
/// src/replay_test.c).
pub(crate) const NO_FIXED_RANDOM: c_int = -1;

/// The second generator's counter (upstream src/career_settings.c `_seed2`).
#[unsafe(no_mangle)]
pub(crate) static mut _seed2: u8 = 0;

/// The second generator's key index (`_randXorIndex2`).
#[unsafe(no_mangle)]
pub(crate) static mut _randXorIndex2: u8 = 0;

/// The second generator's key (`_randXorKey2`).
#[unsafe(no_mangle)]
pub(crate) static mut _randXorKey2: u8 = 0;

/// The session's random seed, which `Randomize2` XORs its value with (upstream
/// src/career_settings.c `_randomSeed`).
#[unsafe(no_mangle)]
pub(crate) static mut _randomSeed: u16 = 0;

/// A recording's fixed random value pinning both generators, or [`NO_FIXED_RANDOM`]
/// (upstream src/replay_test.c `_replayFixedRandom`).
#[unsafe(no_mangle)]
pub(crate) static mut _replayFixedRandom: c_int = NO_FIXED_RANDOM;

/// Whether the DOS release's code runs (upstream src/dos_graphics.c `_gDosGameplay`, set by
/// `Gameplay_SetStyle`).
#[unsafe(no_mangle)]
pub(crate) static mut _gDosGameplay: c_int = 0;

/// [`FORMATIONS`] before `TacticsData_SelectRelease` is called.
pub(crate) const NO_FORMATIONS: c_int = -1;

/// The argument `TacticsData_SelectRelease` was last called with: 1 for the DOS release's
/// formations, 0 for the Amiga's, or [`NO_FORMATIONS`].
pub(crate) static mut FORMATIONS: c_int = NO_FORMATIONS;

/// The tweaks `Tweaks_On` says are on (upstream include/tweaks.h's bits).
pub(crate) static mut TWEAKS: u32 = 0;

/// Why the game halted (upstream `_panicReasonCode`, read by `PanicHaltLoop`).
#[unsafe(no_mangle)]
pub(crate) static mut _panicReasonCode: u16 = 0;

/// What [`PanicHaltLoop`] panics with: upstream's reason code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UpstreamPanic(pub(crate) u16);

/// Upstream halts the game here (src/panic.c): the stub panics with the reason code, and the
/// panic unwinds through the C frames (compiled with `-fexceptions`) to the safe caller.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn PanicHaltLoop() -> ! {
    // SAFETY: a plain read of a global the lock's holder owns.
    panic_any(UpstreamPanic(unsafe { _panicReasonCode }))
}

/// Upstream points the formations the DOS release re-tuned at its coverage or the Amiga's
/// (src/tactics_data.c): the stub records which.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn TacticsData_SelectRelease(dos: c_int) {
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe { FORMATIONS = dos };
}

/// Whether `tweak` is on (upstream src/tweaks.c, which also turns every tweak off online and
/// in the rigs): as [`TWEAKS`] says.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Tweaks_On(tweak: u32) -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    i32::from(unsafe { TWEAKS } & tweak != 0)
}

/// Upstream's number of the original world (include/world.h `WORLD_9697`).
pub(crate) const WORLD_9697: u32 = 0;

/// Upstream's number of World 2026-27 (include/world.h `WORLD_2627`).
pub(crate) const WORLD_2627: u32 = 1;

/// Upstream's number of Europe 1984-85 (include/world.h `WORLD_8485`).
pub(crate) const WORLD_8485: u32 = 2;

/// The world `World_Current` answers (upstream src/world.c, which reads it from the settings).
pub(crate) static mut WORLD: u32 = WORLD_9697;

/// Whether `LeaguePhase_InstallCups` was called: the European cups then play league phases.
pub(crate) static mut LEAGUE_PHASES: bool = false;

/// The world played (upstream src/world.c): as [`WORLD`] says.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_Current() -> u32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { WORLD }
}

/// World `world` played from now on ([`WORLD`]: a world whose baked install ran).
pub(crate) fn play_world(world: u32) {
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe { WORLD = world };
}

/// Upstream puts a world's league-phase cups in the career's contest table
/// (src/league_phase.c): the stub records it.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LeaguePhase_InstallCups(_cups: *mut std::ffi::c_void) {
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe { LEAGUE_PHASES = true };
}

/// A world's league phase sorts its own table (src/league_phase.c): upstream's in a
/// league-phase world a test sets, else none, so upstream's sort runs.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LeaguePhase_Sort() -> i32 {
    if !super::league_phase::on() {
        return 0;
    }
    // SAFETY: upstream's; the lock's holder calls.
    unsafe { phase::upstream_LeaguePhase_Sort() }
}

/// The season being played (src/career_settings.c `_seasonPlaying`): a league-phase world's.
#[unsafe(no_mangle)]
pub(crate) static mut _seasonPlaying: u8 = 0;

/// A world's split division as upstream lists it (include/league_split.h `LeagueSplit`).
#[repr(C)]
pub(crate) struct LeagueSplitEntry {
    /// `country`.
    country: u8,
    /// `division`.
    division: u8,
    /// `table`.
    table: *const u8,
}

/// The world's split divisions' tables a test sets (`set_league_splits`), each its country,
/// division and bytes; none by default.
pub(crate) static mut SPLIT_TABLES: Vec<(u8, u8, Vec<u8>)> = Vec::new();

/// The world's split divisions' tables from now on (until the lock is dropped).
pub(crate) fn set_league_splits(splits: &[(u8, u8, Vec<u8>)]) {
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe { SPLIT_TABLES = splits.to_vec() };
}

/// [`SPLIT_TABLES`] as upstream lists them, pointing at their bytes.
static mut SPLIT_LIST: Vec<LeagueSplitEntry> = Vec::new();

/// The world's split divisions (src/world_baked.c `World_LeagueSplits`): the tables a test
/// sets.
///
/// # Safety
///
/// `count` is an integer to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn World_LeagueSplits(
    count: *mut i32,
) -> *const LeagueSplitEntry {
    // SAFETY: plain reads and writes of globals the lock's holder owns; the list points at the
    // tables' bytes, which live until the next set or reset; `count` is the caller's.
    unsafe {
        let tables = (&raw const SPLIT_TABLES).as_ref().expect("a static");
        SPLIT_LIST = tables
            .iter()
            .map(|(country, division, table)| LeagueSplitEntry {
                country: *country,
                division: *division,
                table: table.as_ptr(),
            })
            .collect();
        let list = (&raw const SPLIT_LIST).as_ref().expect("a static");
        *count = i32::try_from(list.len()).expect("a few splits");
        list.as_ptr()
    }
}

/// The last stage knockout due a test's league called for (`WorldPlayoff_StageEnded`'s
/// arguments): its country, division, play-off and week.
pub(crate) static mut STAGE_ENDED: Option<(u8, u16, i32, u8)> = None;

/// The last stage knockout due ([`STAGE_ENDED`]).
pub(crate) fn stage_ended() -> Option<(u8, u16, i32, u8)> {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { STAGE_ENDED }
}

/// A split's stage-title knockout due (src/world_playoff.c `WorldPlayoff_StageEnded`, the
/// career's: its slot, M7): its arguments recorded ([`STAGE_ENDED`]).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_StageEnded(
    country: u8,
    division: u16,
    play_off: i32,
    week: u8,
) {
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe { STAGE_ENDED = Some((country, division, play_off, week)) };
}

// ---- A world's season end's other units (src/league_playoffs.c `LeaguePlayoffs_Decide`, M5 #9b5c) ----

/// Whether the world's play-offs', promedio's, groups' and pools' accessors answer World
/// 2026-27's tables (src/world_data.c's, `World_Current` answering it for the call alone):
/// off, none, as World 1996-97 (a test switches it on).
pub(crate) static mut WORLD_2627_TABLES: bool = false;

/// `call` while Europe 1984-85 is the world played (its install's process, [`WORLD`]), its
/// accessors answering it and its own units running upstream's; `none` otherwise.
pub(crate) fn world_8485<T>(call: impl FnOnce() -> T, none: T) -> T {
    // SAFETY: a plain read of a global the lock's holder owns.
    if unsafe { WORLD } == WORLD_8485 {
        call()
    } else {
        none
    }
}

/// `call` with `World_Current` answering World 2026-27 when [`WORLD_2627_TABLES`] is on;
/// `none` otherwise.
fn world_2627<T>(call: impl FnOnce() -> T, none: T) -> T {
    // SAFETY: plain reads and writes of globals the lock's holder owns, the world put back.
    unsafe {
        if !WORLD_2627_TABLES {
            return none;
        }
        let world = WORLD;
        WORLD = WORLD_2627;
        let answer = call();
        WORLD = world;
        answer
    }
}

/// The leagues' play-off rules a test sets (`set_league_playoffs`): their specs' bytes and the
/// rules over them; none, the world's.
static mut LEAGUE_PLAYOFFS: Option<(
    Vec<Vec<u8>>,
    Vec<super::bindings::world_data_c::LeaguePlayoffs>,
)> = None;

/// The leagues' play-off rules `World_LeaguePlayoffs` answers: each league's file and spec, the
/// rest of its rules none; none, the world's again.
pub(crate) fn set_league_playoffs(leagues: Option<&[(u8, Vec<u8>)]>) {
    let set = leagues.map(|leagues| {
        let specs: Vec<Vec<u8>> = leagues.iter().map(|(_, spec)| spec.clone()).collect();
        let rules = leagues
            .iter()
            .zip(&specs)
            .map(|(&(country, _), spec)| {
                // SAFETY: the rules are integers and pointers: all zeros is a value of them
                // (none of the pointers read past the spec's).
                let mut rules: super::bindings::world_data_c::LeaguePlayoffs =
                    unsafe { std::mem::zeroed() };
                rules.country = country;
                rules.spec = spec.as_ptr();
                rules
            })
            .collect();
        (specs, rules)
    });
    // SAFETY: a plain write of a global the lock's holder owns, read by upstream's calls only.
    unsafe { LEAGUE_PLAYOFFS = set };
}

/// The world's leagues' play-off rules (src/world_baked.c `World_LeaguePlayoffs`): a test's,
/// else World 2026-27's while its tables answer.
///
/// # Safety
///
/// `count` is an integer to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn World_LeaguePlayoffs(
    count: *mut i32,
) -> *const super::bindings::world_data_c::LeaguePlayoffs {
    // SAFETY: the caller's; the accessor writes the count it answers with; a plain read of a
    // global the lock's holder owns.
    unsafe {
        if let Some((_, rules)) = (&raw const LEAGUE_PLAYOFFS).as_ref().expect("a global") {
            *count = i32::try_from(rules.len()).expect("a few leagues");
            return rules.as_ptr();
        }
        *count = 0;
        world_2627(
            || super::bindings::world_data_c::WorldData2627_LeaguePlayoffs(count),
            std::ptr::null(),
        )
    }
}

/// A league's promedio history (src/world_baked.c `World_Promedio`).
///
/// # Safety
///
/// `count` is an integer to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn World_Promedio(
    country: u8,
    count: *mut i32,
) -> *const super::bindings::world_data_c::WorldPromedio {
    // SAFETY: the caller's; the accessor writes the count it answers with.
    unsafe {
        *count = 0;
        world_2627(
            || super::bindings::world_data_c::WorldData2627_Promedio(country, count),
            std::ptr::null(),
        )
    }
}

/// A classic world's national teams' cycles (src/world_baked.c `World_Nationals`): Europe
/// 1984-85's while it is the world played ([`WORLD_8485`]), else none (World 1996-97's, World
/// 2026-27's).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_Nationals()
-> *const super::bindings::world_data_8485_c::WorldNationals {
    // SAFETY: plain reads and writes of globals the lock's holder owns, the world put back; the
    // accessor answers its static table while the world is its.
    unsafe {
        if NATIONALS_8485 {
            let world = WORLD;
            WORLD = WORLD_8485;
            let nationals = super::bindings::world_data_8485_c::WorldData8485_Nationals();
            WORLD = world;
            return nationals;
        }
    }
    // SAFETY: the accessor answers its static table, or null.
    world_8485(
        || unsafe { super::bindings::world_data_8485_c::WorldData8485_Nationals() },
        std::ptr::null(),
    )
}

/// Whether [`World_Nationals`] answers Europe 1984-85's national competitions whatever the world
/// played (a test of them over World 1996-97's tables switches it on).
pub(crate) static mut NATIONALS_8485: bool = false;

/// A classic world's European knockouts (src/world_baked.c `World_EuropeKnockouts`): Europe
/// 1984-85's while it is the world played ([`WORLD_8485`]), else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_EuropeKnockouts()
-> *const super::bindings::world_data_8485_c::WorldEuropeKO {
    // SAFETY: the accessor answers its static table, or null.
    world_8485(
        || unsafe { super::bindings::world_data_8485_c::WorldData8485_EuropeKnockouts() },
        std::ptr::null(),
    )
}

/// A world's B teams' call-ups for one match back (src/bteam.c `BTeam_ReturnMatch`): none in
/// the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn BTeam_ReturnMatch() {}

/// A world's computer clubs' injuries and suspensions counted down a day (src/world_rules.c
/// `WorldRules_CpuDay`): upstream's while a test plays a world ([`world_rules::playing`]), else
/// none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_CpuDay() {
    if world_rules::playing() {
        // SAFETY: upstream's day on the globals the lock's holder owns.
        unsafe { rules::upstream_WorldRules_CpuDay() };
    }
}

/// A world's Serie D cup's rounds come by the calendar's key (src/world_cupd.c `CupD_Step`):
/// none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_Step(_key: u8) {}

/// A world's Super Cups by the calendar's key (src/world_supercup.c `SuperCup_Step`): none in
/// the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_Step(_key: u8) {}

/// The 2026 Intercontinental Cup by the calendar's key (src/ic2026.c `Ic2026_Step`): none in the
/// oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ic2026_Step(_week: u16) {}

/// A world's other confederations' ties' day (src/conti_season.c `Conti_Daily`): none in the
/// oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_Daily() {}

/// A world's play-offs by the calendar's key (src/world_playoff.c `WorldPlayoff_Advance`): none
/// in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_Advance(_key: u8) {}

/// A world's other confederations' cups' next editions at the season's update
/// (src/conti_season.c `Conti_SeasonEnd`): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_SeasonEnd() {}

/// The European cups' holders before their next draw (src/world_supercup.c
/// `SuperCup_HoldersEnded`): none of the oracle's worlds' UEFA Super Cup.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_HoldersEnded(_champions: u16, _winners: u16, _uefa: u16) {}

/// A world's other confederations' cups' country's table at the season end (src/conti_season.c
/// `Conti_Country`): none in the oracle's worlds' seasons the tests play.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_Country() {}

/// The world's leagues with parallel groups (src/world_baked.c `World_LeagueGroups`).
///
/// # Safety
///
/// `count` is an integer to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn World_LeagueGroups(
    count: *mut i32,
) -> *const super::bindings::world_data_c::LeagueGroups {
    // SAFETY: the caller's; the accessor writes the count it answers with.
    unsafe {
        *count = 0;
        world_2627(
            || super::bindings::world_data_c::WorldData2627_LeagueGroups(count),
            std::ptr::null(),
        )
    }
}

/// A country's state championships (src/world_baked.c `World_States`): World 2026-27's while
/// [`WORLD_2627_TABLES`] is on, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_States(
    country: u8,
) -> *const super::bindings::world_data_c::WorldStates {
    world_2627(
        // SAFETY: the accessor returns its static table or null.
        || unsafe { super::bindings::world_data_c::WorldData2627_States(country) },
        std::ptr::null(),
    )
}

/// The world's off-file pools (src/world_baked.c `World_TeamPools`).
///
/// # Safety
///
/// `count` is an integer to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn World_TeamPools(
    count: *mut i32,
) -> *const super::bindings::world_data_c::TeamPool {
    // SAFETY: the caller's; the accessor writes the count it answers with.
    unsafe {
        *count = 0;
        world_2627(
            || super::bindings::world_data_c::WorldData2627_TeamPools(count),
            std::ptr::null(),
        )
    }
}

/// A country's second team file (src/world.c `World_SecondFile`), 0 none: World 2026-27's
/// while [`WORLD_2627_TABLES`] is on, else a test's (the first set, as [`set_second_files`]).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_SecondFile(country: u8) -> u8 {
    // SAFETY: a plain read of a global the lock's holder owns.
    let second_files = unsafe { (&raw const SECOND_FILES).as_ref() }.expect("a global");
    let set = second_files
        .iter()
        .find(|&&(of, _)| of == country)
        .map_or(0, |&(_, second)| second);
    // SAFETY: the accessor reads the world's static tables.
    world_2627(
        || unsafe { super::bindings::world_data_c::WorldData2627_SecondFile(country) },
        set,
    )
}

/// A world's national and league cups (src/world_data.c `World_Cups`): Europe 1984-85's while it
/// is the world played ([`WORLD_8485`]), World 2026-27's while [`WORLD_2627_TABLES`] is on, else
/// none.
///
/// # Safety
///
/// `count` is an `int32_t` to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn World_Cups(
    count: *mut i32,
) -> *const super::bindings::world_data_c::WorldCup {
    // SAFETY: the caller's; the accessors write the count they answer with, their static tables
    // the two bindings' one struct.
    unsafe {
        *count = 0;
        let cups: *const super::bindings::world_data_c::WorldCup = world_8485(
            || super::bindings::world_data_8485_c::WorldData8485_Cups(count).cast(),
            std::ptr::null(),
        );
        if !cups.is_null() {
            return cups;
        }
        world_2627(
            || super::bindings::world_data_c::WorldData2627_Cups(count),
            std::ptr::null(),
        )
    }
}

/// A classic world's country's cup clubs (src/world_baked.c `World_CupClubs`): Europe
/// 1984-85's while it is the world played ([`WORLD_8485`]), else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_CupClubs(
    country: u16,
) -> *const super::bindings::world_data_c::LeagueGroups {
    // SAFETY: the accessor answers its static table, or null; the two bindings' `LeagueGroups`
    // are upstream's one struct.
    world_8485(
        || unsafe { super::bindings::world_data_8485_c::WorldData8485_CupClubs(country).cast() },
        std::ptr::null(),
    )
}

/// The team word of a country's slot (src/world.c `World_SlotTeam`): its second file's past
/// 256 ([`World_SecondFile`]), else its own file's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_SlotTeam(country: u8, slot: u16) -> u16 {
    let second = if slot >= SECOND_FILE_SLOTS {
        World_SecondFile(country)
    } else {
        0
    };
    if second != 0 {
        u16::from(second) << u8::BITS | slot.wrapping_sub(SECOND_FILE_SLOTS)
    } else {
        u16::from(country) << u8::BITS | (slot & u16::from(u8::MAX))
    }
}

/// The slots of a country's own file, before its second file's (src/world.c `World_Slot`: 256).
const SECOND_FILE_SLOTS: u16 = 256;

/// The season's divisions' moves by global number (src/career_diy_league_state.c
/// `_diyLeagueSeasonStateTable`), as a test sets them.
#[unsafe(no_mangle)]
pub(crate) static mut _diyLeagueSeasonStateTable: [u8; GLOBAL_TEAM_NUMBERS] =
    [0; GLOBAL_TEAM_NUMBERS];

/// The global team numbers a world's career keeps (`GLOBAL_TEAM_NUMBERS`).
pub(crate) const GLOBAL_TEAM_NUMBERS: usize = 2560;

/// The career club's league's division (src/career_settings.c `_currentDivisionIndex`).
#[unsafe(no_mangle)]
pub(crate) static mut _currentDivisionIndex: u16 = 0;

/// A world's play-off's, the Serie D cup's, a Super Cup's, a UEFA qualifying tie's, another
/// confederation's round names (their components'): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_RoundStringIndex(_comp_id: u8, _round: u16) -> i32 {
    -1
}

/// See [`WorldPlayoff_RoundStringIndex`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_RoundStringIndex(_comp_id: u8, _round: u16) -> i32 {
    -1
}

/// See [`WorldPlayoff_RoundStringIndex`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_RoundStringIndex(_comp_id: u8) -> i32 {
    -1
}

/// See [`WorldPlayoff_RoundStringIndex`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ic2026_RoundStringIndex(_comp_id: u8) -> i32 {
    -1
}

/// See [`WorldPlayoff_RoundStringIndex`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaQual_RoundStringIndex(_comp_id: u8) -> i32 {
    -1
}

/// See [`WorldPlayoff_RoundStringIndex`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_RoundStringIndex(_comp_id: u8) -> i32 {
    -1
}

/// The second team files a test sets: each one's country and file.
static mut SECOND_FILES: Vec<(u8, u8)> = Vec::new();

/// `second_files` as [`World_FileCountry`] answers them.
pub(crate) fn set_second_files(second_files: &[(u8, u8)]) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { *(&raw mut SECOND_FILES).as_mut().expect("a global") = second_files.to_vec() };
}

/// The country a team file's clubs play for (src/world_baked.c `World_FileCountry`): a second
/// file's (a test's) its country, else the file.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_FileCountry(file: u8) -> u8 {
    // SAFETY: a plain read of a global the lock's holder owns.
    let second_files = unsafe { (&raw const SECOND_FILES).as_ref() }.expect("a global");
    second_files
        .iter()
        .find(|&&(_, second)| second == file)
        .map_or(file, |&(country, _)| country)
}

/// A club's slot in its country (src/world.c `World_Slot`): its ordinal, 256 past it in a second
/// file (a test's).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_Slot(file: u8, ordinal: u8) -> u16 {
    if World_FileCountry(file) == file {
        u16::from(ordinal)
    } else {
        SECOND_FILE_SLOTS + u16::from(ordinal)
    }
}

/// The career club's own play-off's state (src/world_playoff.c `g_worldPlayoff`), as a test
/// sets it: none by default.
#[unsafe(no_mangle)]
pub(crate) static mut g_worldPlayoff: super::bindings::league_playoffs_c::WorldPlayoffState =
    // SAFETY: an integers-only record: all 0 is its none.
    unsafe { std::mem::zeroed() };

/// The menus' current team's number (`_currentTeamNumber`, the career's loader compares): none.
#[unsafe(no_mangle)]
pub(crate) static mut _currentTeamNumber: u16 = 0;

/// The TMD pool's count (`_careerFileBuffer`'s first word): none.
#[unsafe(no_mangle)]
pub(crate) static mut _careerFileBuffer: u16 = 0;

/// The league cup's winner the season end reads (src/world_cups.c
/// `WorldCups_LeagueCupWinner`), as a test sets it.
pub(crate) static mut LEAGUE_CUP_WINNER: u16 = 0;

/// The league cup's winner: upstream's while Europe 1984-85 is the world played ([`WORLD_8485`]),
/// else [`LEAGUE_CUP_WINNER`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldCups_LeagueCupWinner(country: u8) -> u16 {
    // SAFETY: a plain read of a global the lock's holder owns; upstream's on its cups' state.
    world_8485(
        || unsafe { cups::upstream_WorldCups_LeagueCupWinner(country) },
        unsafe { LEAGUE_CUP_WINNER },
    )
}

/// The places the season end kept for the next season's cups (`WorldCups_KeepPlace`'s and
/// `CupD_KeepPlace`'s calls): each country, division, team word, place (from 0), clubs.
pub(crate) static mut PLACES_KEPT: Vec<(u8, u16, u16, i32, i32)> = Vec::new();

/// The Serie D cup's arrivals (`CupD_NoteArrival`'s calls): each country and slot.
pub(crate) static mut ARRIVALS: Vec<(u8, u16)> = Vec::new();

/// A club's final place for the next season's national cups (src/world_cups.c
/// `WorldCups_KeepPlace`, its place from 1): upstream's while Europe 1984-85 is the world played
/// ([`WORLD_8485`]), else none (a test records `CupD_KeepPlace`'s, which it precedes).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldCups_KeepPlace(
    country: u8,
    division: u16,
    team: u16,
    place: u8,
) {
    // SAFETY: upstream's on its cups' state; plain arguments.
    world_8485(
        || unsafe { cups::upstream_WorldCups_KeepPlace(country, division, team, place) },
        (),
    );
}

/// A club's final place for the Serie D cup (src/world_cupd.c `CupD_KeepPlace`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_KeepPlace(
    country: u8,
    division: u16,
    team: u16,
    place: i32,
    clubs: i32,
) {
    // SAFETY: a plain write to a global the lock's holder owns.
    let kept = unsafe { (&raw mut PLACES_KEPT).as_mut() }.expect("a global");
    kept.push((country, division, team, place, clubs));
}

/// A pool club arriving in a slot, for the Serie D cup's entry order (src/world_cupd.c
/// `CupD_NoteArrival`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_NoteArrival(country: u8, slot: u16) {
    // SAFETY: a plain write to a global the lock's holder owns.
    let arrivals = unsafe { (&raw mut ARRIVALS).as_mut() }.expect("a global");
    arrivals.push((country, slot));
}

/// A play-off's tie the career club played (src/world_playoff.c `WorldPlayoff_PlayedTie`): none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_PlayedTie(
    _play_off: i32,
    _a: u16,
    _b: u16,
    _winner: *mut u16,
) -> i32 {
    0
}

/// A title the career club played as a group contest (`WorldPlayoff_PlayedTitle`): none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_PlayedTitle(
    _play_off: i32,
    _champion: *mut u16,
    _runner_up: *mut u16,
) -> i32 {
    0
}

/// Whether the career club's play-off answers the other units as upstream's (the SEASON
/// WINNERS page's test, M8 #6j2): `WorldPlayoff_StageTitle` upstream's, not none.
pub(crate) static mut PLAYOFF_ANSWERS: bool = false;

/// A stage title decided mid-season (`WorldPlayoff_StageTitle`): none, upstream's renamed while
/// a test asks ([`PLAYOFF_ANSWERS`]).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_StageTitle(stage: i32) -> *const c_void {
    // SAFETY: a plain read of a global the lock's holder owns; upstream's reads its own state.
    unsafe {
        if PLAYOFF_ANSWERS {
            return super::bindings::world_playoff_c::upstream_WorldPlayoff_StageTitle(stage)
                .cast();
        }
    }
    std::ptr::null()
}

/// Play-off `play_off`'s contest's tie `tie`'s winner (`WorldPlayoff_WinnerOf`): upstream's,
/// renamed.
///
/// # Safety
///
/// `team` is a word to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn WorldPlayoff_WinnerOf(
    play_off: i32,
    tie: i32,
    team: *mut u16,
) -> i32 {
    // SAFETY: the caller's; upstream's reads its own state.
    unsafe { super::bindings::world_playoff_c::upstream_WorldPlayoff_WinnerOf(play_off, tie, team) }
}

/// The Italian rules' contest `k`'s winner (`WorldPlayoff_ItalianResult`): upstream's, renamed.
///
/// # Safety
///
/// `team` is a word to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn WorldPlayoff_ItalianResult(k: i32, team: *mut u16) -> i32 {
    // SAFETY: the caller's; upstream's reads its own state.
    unsafe { super::bindings::world_playoff_c::upstream_WorldPlayoff_ItalianResult(k, team) }
}

/// A country's team file loaded (src/data_json.c, the career's; a pool's swaps read it too): the
/// test's world file of that number ([`WORLD_FILES`]: its count word, host-native, and its
/// records), its records' count; else none.
///
/// # Safety
///
/// `buffer` is the team files' buffer (`_teamFileBuffer`), as upstream's loader passes it.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn DataJson_LoadTeamFileForCountry(
    country: c_int,
    buffer: *mut u8,
    most: c_int,
) -> c_int {
    let files = WORLD_FILES.lock().expect("the files");
    let Some((_, records)) = files
        .iter()
        .find(|(number, _)| c_int::from(*number) == country)
    else {
        return 0;
    };
    let count = records.len().min(usize::try_from(most).unwrap_or_default());
    // SAFETY: the buffer holds a count word and the most records upstream asks for.
    unsafe {
        let word = u16::try_from(count)
            .expect("a file's records")
            .to_ne_bytes();
        buffer.copy_from_nonoverlapping(word.as_ptr(), COUNT_WORD);
        for (at, record) in records.iter().take(count).enumerate() {
            buffer
                .add(COUNT_WORD + at * TEAM_RECORD)
                .copy_from_nonoverlapping(record.as_ptr(), TEAM_RECORD);
        }
    }
    c_int::try_from(count).expect("a file's records")
}

/// A world's own team file by name (src/save_format_json.c `DataJson_LoadWorldTeamFile`: an
/// off-file pool's roster): the test's roster of that name ([`WORLD_ROSTERS`]), as
/// [`DataJson_LoadTeamFileForCountry`] serves a file; none (-1) without it, or of none.
///
/// # Safety
///
/// `name` is a C string; `buffer` holds a count word and `most` records.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn DataJson_LoadWorldTeamFile(
    name: *const std::ffi::c_char,
    buffer: *mut u8,
    most: c_int,
) -> c_int {
    // SAFETY: the caller's: a C string.
    let name = unsafe { std::ffi::CStr::from_ptr(name) };
    let rosters = WORLD_ROSTERS.lock().expect("the rosters");
    let Some((_, records)) = rosters
        .iter()
        .find(|(roster, _)| roster.as_bytes() == name.to_bytes())
    else {
        return -1;
    };
    let count = records.len().min(usize::try_from(most).unwrap_or_default());
    if count == 0 {
        return -1;
    }
    // SAFETY: the buffer holds a count word and the most records upstream asks for.
    unsafe {
        let word = u16::try_from(count)
            .expect("a roster's records")
            .to_ne_bytes();
        buffer.copy_from_nonoverlapping(word.as_ptr(), COUNT_WORD);
        for (at, record) in records[..count].iter().enumerate() {
            buffer
                .add(COUNT_WORD + at * TEAM_RECORD)
                .copy_from_nonoverlapping(record.as_ptr(), TEAM_RECORD);
        }
    }
    c_int::try_from(count).expect("a roster's records")
}

/// Whether the I/O layer's allocator gives blocks ([`swos_io_alloc`]): only while a pool's
/// records load ([`crate::Oracle::apply_to_file`]); none otherwise, as the oracle's units are
/// checked (a save's round-trip check, `verify_roundtrip_region`, skipped).
pub(crate) static mut ALLOCATES: bool = false;

/// The I/O layer's allocator (src/swos_io.c `swos_io_alloc`): while [`ALLOCATES`], `size` bytes,
/// zeroed and aligned for any word, never freed (src/team_pool.c keeps its buffers for the
/// process); none otherwise.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn swos_io_alloc(size: u32) -> *mut c_void {
    // SAFETY: a plain read of a global the lock's holder owns.
    if !unsafe { ALLOCATES } {
        return std::ptr::null_mut();
    }
    let words = usize::try_from(size)
        .expect("a size")
        .div_ceil(size_of::<u64>());
    Box::leak(vec![0u64; words].into_boxed_slice())
        .as_mut_ptr()
        .cast()
}

/// The selected teams `VerifyTeamLoaded` gives (upstream `SELECTED_TEAMS_MAX`).
pub(crate) const SELECTED_TEAMS: usize = 160;

/// The country of the team numbers `VerifyTeamLoaded` gives as the career club.
pub(crate) const CAREER_COUNTRY: u8 = 0xFF;

/// The team numbers a test assigned to the selected teams, by identity
/// ([`Oracle::assign_teams`](crate::Oracle::assign_teams)): none unless it did.
pub(crate) static mut ASSIGNED: [Option<u16>; SELECTED_TEAMS] = [None; SELECTED_TEAMS];

/// Upstream's team loader (src/career_teams.c `VerifyTeamLoaded`): upstream's own when a career
/// test asks ([`CAREER_TEAMS`]: the career's held teams); else the career club for a team of
/// [`CAREER_COUNTRY`], otherwise the selected team the number is assigned to
/// ([`ASSIGNED`]), else the one of the number's ordinal, so the identity upstream derives
/// from the record (`diy_team_to_identity`) is that team's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn VerifyTeamLoaded(
    team: u16,
) -> *mut super::bindings::diy_competition_c::TeamFileEx {
    // SAFETY: a plain read of a global the lock's holder owns; upstream's loader on the
    // career's held teams when a career test asks.
    if unsafe { CAREER_TEAMS } {
        return unsafe { super::bindings::career_teams_c::upstream_VerifyTeamLoaded(team) }.cast();
    }
    let [country, ordinal] = team.to_be_bytes();
    if country == CAREER_COUNTRY {
        return (&raw mut super::bindings::diy_competition_c::_careerTeam).cast();
    }
    // SAFETY: a plain read of a global the lock's holder owns.
    let assigned = unsafe { ASSIGNED }
        .iter()
        .position(|&number| number == Some(team));
    (&raw mut super::bindings::diy_competition_c::_selectedTeams)
        .cast::<super::bindings::diy_competition_c::TeamFileEx>()
        .wrapping_add(assigned.unwrap_or(usize::from(ordinal) % SELECTED_TEAMS))
}

/// The session's pitch type (upstream `_pitchType`, the settings': -2 the season's).
#[unsafe(no_mangle)]
pub(crate) static mut _pitchType: u16 = 0;

/// The view's month (upstream `_viewRandomPhase`).
#[unsafe(no_mangle)]
pub(crate) static mut _viewRandomPhase: u8 = 0;

/// What ends upstream's lists of records: a pointer-sized 0xFFFFFFFF.
pub(crate) const LIST_END: usize = 0xFFFF_FFFF;

/// A world's league phase counts its stage's own matches (src/league_phase.c
/// `LeaguePhase_StageDays`): upstream's in a league-phase world a test sets, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LeaguePhase_StageDays(
    comp_id: u8,
    groups: u16,
    per_group: u16,
) -> i32 {
    if !super::league_phase::on() {
        return 0;
    }
    // SAFETY: upstream's, its arguments passed on; the lock's holder calls.
    unsafe { phase::upstream_LeaguePhase_StageDays(comp_id, groups, per_group) }
}

/// A world's state championship counts its stage's own matches (src/states.c
/// `States_StageDays`): upstream's while a test plays a state contest, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn States_StageDays(comp_id: u8, groups: u16, per_group: u16) -> i32 {
    super::states::engine(
        // SAFETY: upstream's, its arguments passed on; the lock's holder calls.
        || unsafe { states_c::upstream_States_StageDays(comp_id, groups, per_group) },
        0,
    )
}

/// A world's league phase starts its stage of groups (src/league_phase.c
/// `LeaguePhase_StageStart`: its draw): upstream's in a league-phase world a test sets, else
/// none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LeaguePhase_StageStart() {
    if super::league_phase::on() {
        // SAFETY: upstream's; the lock's holder calls.
        unsafe { phase::upstream_LeaguePhase_StageStart() }
    }
}

/// A world's league phase draws its knockout its own way (src/league_phase.c
/// `LeaguePhase_KnockoutDraw`): upstream's in a league-phase world a test sets, else none, so
/// upstream's draw runs.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LeaguePhase_KnockoutDraw(diy: *mut u8, teams: u16) -> i32 {
    if !super::league_phase::on() {
        return 0;
    }
    // SAFETY: upstream's, its arguments passed on; the lock's holder calls.
    unsafe { phase::upstream_LeaguePhase_KnockoutDraw(diy, teams) }
}

/// A world's state championship starts its stage of groups (src/states.c
/// `States_StageStart`: its calendar): upstream's while a test plays a state contest, else
/// none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn States_StageStart() {
    // SAFETY: upstream's; the lock's holder calls.
    super::states::engine(|| unsafe { states_c::upstream_States_StageStart() }, ());
}

/// A world's state championship starts its knockout (src/states.c `States_KnockoutStart`: its
/// fixed draw): upstream's while a test plays a state contest, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn States_KnockoutStart() {
    // SAFETY: upstream's; the lock's holder calls.
    super::states::engine(|| unsafe { states_c::upstream_States_KnockoutStart() }, ());
}

/// A world's league phase at a stage of groups' end (src/league_phase.c
/// `LeaguePhase_GroupsEnd`: its play-off ties): upstream's in a league-phase world a test sets,
/// else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LeaguePhase_GroupsEnd(diy: *mut u8, after: i32) {
    if super::league_phase::on() {
        // SAFETY: upstream's, its arguments passed on; the lock's holder calls.
        unsafe { phase::upstream_LeaguePhase_GroupsEnd(diy, after) }
    }
}

/// Another confederation's main round at a stage of groups' end (src/conti_season.c
/// `Conti_GroupsEnd`): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_GroupsEnd(_diy: *mut u8, _after: i32) {}

/// A world's state championship at a stage of groups' end (src/states.c `States_GroupsEnd`):
/// upstream's while a test plays a state contest, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn States_GroupsEnd(diy: *mut u8, after: i32) {
    // SAFETY: upstream's, its arguments passed on; the lock's holder calls.
    super::states::engine(
        || unsafe { states_c::upstream_States_GroupsEnd(diy, after) },
        (),
    );
}

/// A world's state championship at its knockout's end (src/states.c `States_KnockoutEnd`):
/// upstream's while a test plays a state contest, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn States_KnockoutEnd() {
    // SAFETY: upstream's; the lock's holder calls.
    super::states::engine(|| unsafe { states_c::upstream_States_KnockoutEnd() }, ());
}

/// The bytes of a tactics record (`sizeof(TeamTactics)`).
const TACTICS_LEN: usize = 370;

/// The user's tactics A to F, which the tactics table points at (src/career_settings.c): the
/// oracle's, empty (the tests point the table at their own records).
#[unsafe(no_mangle)]
pub(crate) static mut _teamTacticsUSERA: [u8; TACTICS_LEN] = [0; TACTICS_LEN];

/// See [`_teamTacticsUSERA`].
#[unsafe(no_mangle)]
pub(crate) static mut _teamTacticsUSERB: [u8; TACTICS_LEN] = [0; TACTICS_LEN];

/// See [`_teamTacticsUSERA`].
#[unsafe(no_mangle)]
pub(crate) static mut _teamTacticsUSERC: [u8; TACTICS_LEN] = [0; TACTICS_LEN];

/// See [`_teamTacticsUSERA`].
#[unsafe(no_mangle)]
pub(crate) static mut _teamTacticsUSERD: [u8; TACTICS_LEN] = [0; TACTICS_LEN];

/// See [`_teamTacticsUSERA`].
#[unsafe(no_mangle)]
pub(crate) static mut _teamTacticsUSERE: [u8; TACTICS_LEN] = [0; TACTICS_LEN];

/// See [`_teamTacticsUSERA`].
#[unsafe(no_mangle)]
pub(crate) static mut _teamTacticsUSERF: [u8; TACTICS_LEN] = [0; TACTICS_LEN];

/// The season shown (upstream `_currentSeasonShowing`, src/career_status_flags.c).
#[unsafe(no_mangle)]
pub(crate) static mut _currentSeasonShowing: u16 = 0;

/// The session's seed (upstream `_newRandomSeedCopy`, src/career_settings.c).
#[unsafe(no_mangle)]
pub(crate) static mut _newRandomSeedCopy: u8 = 0;

/// Whether the career's manager selects a national team (upstream `_isNationalSelector`).
#[unsafe(no_mangle)]
pub(crate) static mut _isNationalSelector: u16 = 0;

/// The edited team's players and line-up (upstream `_numPlayers`, `_playerPositions`): the
/// menus' current team, which no test plays.
#[unsafe(no_mangle)]
pub(crate) static mut _numPlayers: u16 = 0;

/// See [`_numPlayers`].
#[unsafe(no_mangle)]
pub(crate) static mut _playerPositions: [u8; 32] = [0; 32];

/// The career's primary competition (upstream `_primaryCompetitionBuf`): only its address is
/// compared (a world's league in zones), and no test's competition is it.
#[unsafe(no_mangle)]
pub(crate) static mut _primaryCompetitionBuf: [u8; 8192] = [0; 8192];

/// A friendly club's long bench (src/long_bench.c `LongBench_FrOrder`): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LongBench_FrOrder(_team: u16, _count: *mut u16) -> *const u8 {
    std::ptr::null()
}

/// A long bench's record past the team's (src/squad_extras.c `SquadExtras_BenchRecord`): a long
/// bench's test's club's player of index `index`, of a name; none here otherwise.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_BenchRecord(team: u16, index: u16) -> *mut c_void {
    /// A player record's name's first byte.
    const NAME_AT: usize = 3;
    bench_club(team)
        .and_then(|(_, extras)| {
            extras
                .iter_mut()
                .find(|(at, player)| *at == index && player[NAME_AT] != 0)
        })
        .map_or(std::ptr::null_mut(), |(_, player)| {
            player.as_mut_ptr().cast()
        })
}

/// The kinds of statuses a computer club's records keep (`WorldRules_CpuOpen`: its cards,
/// its injuries), as the test sets them.
pub(crate) static mut COMPUTER_STATUSES: (bool, bool) = (false, false);

/// A world's computer clubs' cards (src/world_rules.c `WRULE_CPU_CARDS`).
const CPU_CARDS: c_int = 1;

/// A world's computer clubs' injuries (`WRULE_CPU_INJURIES`).
const CPU_INJURIES: c_int = 2;

/// Whether a computer club's records keep kind `rule` (src/world_rules.c
/// `WorldRules_CpuOpen`): upstream's while a test plays a world ([`world_rules::playing`]), else
/// as [`COMPUTER_STATUSES`] says.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_CpuOpen(rule: c_int) -> c_int {
    if world_rules::playing() {
        // SAFETY: upstream's answer of the world's settings.
        return unsafe { rules::upstream_WorldRules_CpuOpen(rule) };
    }
    // SAFETY: a plain read of a global the lock's holder owns.
    let (cards, injuries) = unsafe { COMPUTER_STATUSES };
    c_int::from(match rule {
        CPU_CARDS => cards,
        CPU_INJURIES => injuries,
        _ => false,
    })
}

/// Whether a computer club's records keep either kind (`WorldRules_CpuAny`): upstream's while a
/// test plays a world.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_CpuAny() -> c_int {
    if world_rules::playing() {
        // SAFETY: upstream's answer of the world's settings.
        return unsafe { rules::upstream_WorldRules_CpuAny() };
    }
    c_int::from(WorldRules_CpuOpen(CPU_CARDS) != 0 || WorldRules_CpuOpen(CPU_INJURIES) != 0)
}

/// A DIY competition's game type (`GAME_TYPE_DIY_COMPETITION`).
const DIY_GAME: u16 = 1;

/// A preset competition's (`GAME_TYPE_PRESET_COMPETITION`).
const PRESET_GAME: u16 = 2;

/// Whether a computer club's statuses of kind `rule` count down before a simulated match
/// (src/world_rules.c `WorldRules_CpuCountdown`): upstream's while a test plays a world (every
/// one in a calendar's day); else, no day running, the kind kept ([`WorldRules_CpuOpen`]), in a
/// DIY or a preset competition.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_CpuCountdown(rule: c_int) -> c_int {
    if world_rules::playing() {
        // SAFETY: upstream's answer of the world's settings and its day.
        return unsafe { rules::upstream_WorldRules_CpuCountdown(rule) };
    }
    // SAFETY: a plain read of a global the lock's holder owns.
    let game = unsafe { _gameType };
    c_int::from(WorldRules_CpuOpen(rule) != 0 && (game == DIY_GAME || game == PRESET_GAME))
}

/// A mod's setting as a number (src/mod_api.c `ModApi_SettingInt`): the world mod's money's
/// while a test runs upstream's (`super::world_finance::setting`); its fallback while Europe
/// 1984-85 is the world played (its world holds no mod of the slug: upstream's money asks the
/// World 2026-27 mod's); only the stubbed `WorldRules_On` asks it otherwise, never reached.
///
/// # Safety
///
/// `key` is a C string.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn ModApi_SettingInt(
    _slug: *const c_char,
    key: *const c_char,
    fallback: c_int,
) -> c_int {
    // SAFETY: the caller's string.
    let key = unsafe { std::ffi::CStr::from_ptr(key) };
    match super::world_finance::setting(key.to_bytes()) {
        Some(on) => c_int::from(on),
        // Europe 1984-85's world holds no mod of the slug: its fallback.
        None => world_8485(|| Some(fallback), None)
            .expect("a world's rules are the test's, its money's settings the test's"),
    }
}

/// A mod's setting changed (src/mod_api.c `ModApi_SetSetting`): only the stubbed
/// `WorldRules_CareerLoaded` asks it, never reached.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModApi_SetSetting(
    _slug: *const c_char,
    _key: *const c_char,
    _value: *const c_char,
) -> c_int {
    unreachable!("a world's rules are the test's");
}

/// Whether the replay corpus is armed (src/replay_test.c `ReplayTest_Armed`): no recording
/// plays here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayTest_Armed() -> c_int {
    0
}

/// Whether a recording is replayed (src/replay_test.c `ReplayTest_Running`): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayTest_Running() -> c_int {
    0
}

/// Whether the rollback rig runs (src/rollback_rig.c `Rollback_Enabled`): not here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Rollback_Enabled() -> c_int {
    0
}

/// Whether a world's league phase shows its one table (src/league_phase.c
/// `LeaguePhase_Showing`; the career's calendar walk asks, M7): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LeaguePhase_Showing() -> i32 {
    0
}

/// The match engine's and the career's globals a league match reads and writes
/// (src/diy_competition.c `DIY_PlayOrSimulateLeagueFixture` and the career updates after it):
/// none of the oracle's checks reads them.
#[unsafe(no_mangle)]
pub(crate) static mut _careerLoadedFlag: u16 = 0;
/// See [`_careerLoadedFlag`].
#[unsafe(no_mangle)]
pub(crate) static mut _careerMatchSimulatedFlag: u16 = 0;
/// See [`_careerLoadedFlag`].
#[unsafe(no_mangle)]
pub(crate) static mut _careerTeamLostMatch: u16 = 0;
/// See [`_careerLoadedFlag`]: 0, no career game, so the career's statistics are not updated.
#[unsafe(no_mangle)]
pub(crate) static mut _gameType: u16 = 0;
/// See [`_careerLoadedFlag`].
#[unsafe(no_mangle)]
pub(crate) static mut _isCareer: u16 = 0;
/// See [`_careerLoadedFlag`].
#[unsafe(no_mangle)]
pub(crate) static mut _numSelectedTeams: u16 = 0;
/// See [`_careerLoadedFlag`].
#[unsafe(no_mangle)]
pub(crate) static mut _selTeamNumber: u16 = 0;
/// The career club's promotion, which the season's moves flag
/// (`DIY_UpdatePromotionRelegationScratchCounts`).
#[unsafe(no_mangle)]
pub(crate) static mut _playPromotedAnimation: u16 = 0;
/// The career club's relegation, likewise.
#[unsafe(no_mangle)]
pub(crate) static mut _playRelegatedAnimation: u16 = 0;

/// The countdown of a simulated match's teams' statuses (src/career_status.c
/// `InitInGameTeams_WithMatchParam`): upstream's (renamed `upstream_*`, `units.toml`) when
/// [`UPSTREAM_SIMULATION`] says so, else none, the competitions' tests giving their results.
/// With it, the match engine's and the career's functions a match calls: none of them writes
/// what the oracle checks, so none runs (the career's own records of a match are M7's, the
/// players' match state M6's).
///
/// # Safety
///
/// `team1` and `team2` are team records upstream's countdown reads and writes.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn InitInGameTeams_WithMatchParam(
    team1: *mut u8,
    team2: *mut u8,
) {
    // SAFETY: the caller's; a plain read of a global the lock's holder owns.
    unsafe {
        if UPSTREAM_SIMULATION {
            super::bindings::career_status_c::upstream_InitInGameTeams_WithMatchParam(
                team1.cast(),
                team2.cast(),
            );
        }
    }
}

/// See [`InitInGameTeams_WithMatchParam`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SetupPlayers(
    _team1: *mut u8,
    _team2: *mut u8,
    _max_subs: i16,
    _exclude: i16,
    _changes: i16,
    _mode: i16,
) {
}

/// See [`InitInGameTeams_WithMatchParam`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupRecord_Match(
    _team1: *const u8,
    _team2: *const u8,
    _goals1: u16,
    _goals2: u16,
    _flags: u16,
    _penalties1: u16,
    _penalties2: u16,
    _league: i32,
) {
}

/// Whether a career's match test asks for the career's records of a match: upstream's form after
/// it, its contract negotiation's start and its statistics run (M7 #8k1).
pub(crate) static mut CAREER_MATCH: bool = false;

/// See [`InitInGameTeams_WithMatchParam`]; upstream's when [`CAREER_MATCH`] says so.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn UpdateCareerPlayersFormAfterMatch(
    competition: *mut u8,
    team1: *mut u8,
    team2: *mut u8,
    goals1: u16,
    goals2: u16,
) {
    // SAFETY: the caller's; a plain read of a global the lock's holder owns.
    unsafe {
        if CAREER_MATCH {
            super::bindings::career_status_c::upstream_UpdateCareerPlayersFormAfterMatch(
                competition.cast(),
                team1.cast(),
                team2.cast(),
                goals1,
                goals2,
            );
        }
    }
}

/// See [`InitInGameTeams_WithMatchParam`]; upstream's when [`CAREER_MATCH`] says so.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn BeginContractNegotiationSequence(
    competition: *mut u8,
    team: *mut u8,
    opponent: *mut u8,
) {
    // SAFETY: the caller's; a plain read of a global the lock's holder owns.
    unsafe {
        if CAREER_MATCH {
            super::bindings::career_season_c::upstream_BeginContractNegotiationSequence(
                competition.cast(),
                team.cast(),
                opponent.cast(),
            );
        }
    }
}

/// See [`InitInGameTeams_WithMatchParam`]; upstream's when [`CAREER_MATCH`] says so.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn Career_UpdateStatsAfterMatch(
    team1: *mut u8,
    team2: *mut u8,
    kind: u16,
    goals: u16,
    aggregate: u16,
    penalty: u16,
    flags: u16,
) {
    // SAFETY: the caller's; a plain read of a global the lock's holder owns.
    unsafe {
        if CAREER_MATCH {
            super::bindings::career_status_c::upstream_Career_UpdateStatsAfterMatch(
                team1.cast(),
                team2.cast(),
                kind,
                goals,
                aggregate,
                penalty,
                flags,
            );
        }
    }
}

/// See [`InitInGameTeams_WithMatchParam`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_CareerEvent(
    _kind: u8,
    _goal_difference: i16,
    _message: u16,
    _flags: u8,
) {
}

/// See [`InitInGameTeams_WithMatchParam`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LongBench_LeagueMatch(_on: i32) {}

/// A team file's records at most (`TEAM_FILE_MAX_TEAMS`), a record's bytes, its count word's.
pub(crate) const TEAM_FILE_TEAMS: usize = 256;

/// See [`TEAM_FILE_TEAMS`].
pub(crate) const TEAM_RECORD: usize = 684;

/// See [`TEAM_FILE_TEAMS`].
pub(crate) const COUNT_WORD: usize = 2;

/// The team files' buffer's bytes (`TEAM_FILE_BUFFER_SIZE`: a count word, then the records).
const TEAM_FILE_BUFFER: usize = COUNT_WORD + TEAM_RECORD * TEAM_FILE_TEAMS;

/// The team file loaded (src/swos_amiga_data_stubs.c `_teamFileBuffer`), which upstream's
/// `GetTeamPointer` loads a team not held into: a test's world files'
/// ([`WORLD_FILES`]), its storage the link's.
#[unsafe(no_mangle)]
pub(crate) static mut _teamFileBuffer: [u8; TEAM_FILE_BUFFER] = [0; TEAM_FILE_BUFFER];

/// The bid's screen (src/menus.c `_playerTransferMenu`, the view's): `ShowMenu` the oracle's
/// none, its address alone taken.
#[unsafe(no_mangle)]
pub(crate) static mut _playerTransferMenu: [u8; 1] = [0];

/// The file system's error screen (src/menus.c `_continueMenu`, the view's): never shown here.
#[unsafe(no_mangle)]
pub(crate) static mut _continueMenu: [u8; 1] = [0];

/// A file system error shown (src/menus.c `ShowFsErrorByCode`, the view's): never reached here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ShowFsErrorByCode(_code: u16) {
    unreachable!("a team file's error: the career tests hold their teams")
}

/// The world's team files a test sets (`DataJson_LoadTeamFileForCountry`'s): each's number and
/// records; none by default.
pub(crate) static WORLD_FILES: std::sync::Mutex<Vec<(u8, Vec<[u8; TEAM_RECORD]>)>> =
    std::sync::Mutex::new(Vec::new());

/// The world's rosters by name a test sets (`DataJson_LoadWorldTeamFile`'s): each's name and
/// records; none by default.
pub(crate) static WORLD_ROSTERS: std::sync::Mutex<Vec<(String, Vec<[u8; TEAM_RECORD]>)>> =
    std::sync::Mutex::new(Vec::new());

/// Each team file's first global number a test sets (`World_GlobalBase`'s): none by default.
pub(crate) static FILE_BASES: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

/// A team file's first global number (src/world.c `World_GlobalBase`): the test's
/// ([`FILE_BASES`]); never reached without them.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_GlobalBase(file: u8) -> u16 {
    *FILE_BASES
        .lock()
        .expect("the bases")
        .get(usize::from(file))
        .expect("a team file's numbers: the test's bases")
}

/// Whether a team's record by its number is upstream's (the career's held teams: a career
/// test's), not the match's teams'.
pub(crate) static mut CAREER_TEAMS: bool = false;

/// A team's record by its number (src/career_teams.c `GetTeamPointer`, which loads the team
/// files): a long bench's test's club while it holds clubs ([`set_bench_clubs`], none for another
/// number); upstream's when a career test asks ([`CAREER_TEAMS`]: the career's held teams, the
/// team files never loaded); else the form's team of that number (the first's when both are), no
/// other team loaded here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn GetTeamPointer(team: u16) -> *mut std::ffi::c_void {
    if let Some(record) = bench_club_record(team) {
        return record;
    }
    // SAFETY: plain reads of globals the lock's holder owns; the address is the C's, for it to
    // read through.
    unsafe {
        if CAREER_TEAMS {
            return super::bindings::career_teams_c::upstream_GetTeamPointer(team).cast();
        }
        let teams = &raw mut super::match_call::FORM_TEAMS;
        for at in 0..2 {
            let record = (&raw mut (*teams)[at]).cast::<u8>();
            if u16::from_be_bytes([record.read(), record.add(1).read()]) == team {
                return record.cast();
            }
        }
    }
    unreachable!("team {team:#06x} is not loaded");
}

/// The game's length option (src/career_settings.c `_gameLength`): the oracle's storage, the
/// call's.
#[unsafe(no_mangle)]
pub(crate) static mut _gameLength: u16 = 0;

/// A pitch's file loaded (src/pitch.c `LoadPitchMap`): the view's; its fans' tiles the state's
/// own here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LoadPitchMap(_map: u16) {}

/// Whether a world's other confederations' cups take the Copa Libertadores' place
/// (src/conti_season.c `Conti_ReplacesCopa`): not the oracle's worlds'.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_ReplacesCopa() -> i32 {
    0
}

/// A world's own season's countries (src/world_data.c `World_SeasonCountries`): Europe
/// 1984-85's while it is played, else none, the original's table serving (World 1996-97's).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_SeasonCountries() -> *const u8 {
    world_8485(
        // SAFETY: upstream's accessor of its own table.
        || unsafe { super::bindings::world_data_8485_c::WorldData8485_SeasonCountries() },
        std::ptr::null(),
    )
}

/// A string symbol's translation (src/translations.c `tr`): none, no translation loaded (the
/// oracle's), its callers falling back on the compiled strings.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn tr(_symbol: *const std::ffi::c_char) -> *const std::ffi::c_char {
    std::ptr::null()
}

/// The compiled string a symbol names (src/translations.c `Translations_SymbolAddr`, over
/// `_stringSymbols`): none for a name of none.
///
/// # Safety
///
/// `name` is none or a string ended by a NUL.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn Translations_SymbolAddr(
    name: *const std::ffi::c_char,
) -> *const std::ffi::c_void {
    if name.is_null() {
        return std::ptr::null();
    }
    // SAFETY: the caller's.
    let name = unsafe { std::ffi::CStr::from_ptr(name) }.to_string_lossy();
    super::tables::string_table()
        .into_iter()
        .find(|(symbol, _)| *symbol == name)
        .map_or(std::ptr::null(), |(_, address)| address)
}

/// A country's top table ended (src/world_supercup.c `SuperCup_TableEnded`): a world of no
/// Super Cups' (the oracle's), none kept.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_TableEnded(_country: u8) {}

/// A country's cup ended (src/world_supercup.c `SuperCup_CupEnded`): none kept, as
/// [`SuperCup_TableEnded`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_CupEnded(_country: u8, _winner: u16, _finalist: u16) {}

/// A country's state championships' season end (src/states.c `States_SeasonEnd`): a world of
/// none (the oracle's).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn States_SeasonEnd(_country: u8) {}

/// The season's winners decided (src/world_winners.c `WorldWinners_SeasonDecided`): a world of
/// no winners' page (the oracle's).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldWinners_SeasonDecided() {}

/// A division's early table put back (src/world_playoff.c `WorldPlayoff_RestoreEarlyTable`): a
/// world of no career play-offs (the oracle's), none kept.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_RestoreEarlyTable(_division: u16) {}

/// The competitions' finishes upstream told the career's mods, in order, until a test takes
/// them.
pub(crate) static FINISHED: std::sync::Mutex<Vec<crate::play::FinishedCall>> =
    std::sync::Mutex::new(Vec::new());

/// A competition's finish told the career's mods (src/mod_hooks.c
/// `ModHooks_CompetitionFinished`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_CompetitionFinished(
    season: u16,
    competition: u8,
    kind: u8,
    division: u8,
    winner: u16,
) {
    FINISHED
        .lock()
        .expect("the finishes")
        .push((season, competition, kind, division, winner));
}

/// The DIY competitions' menus shown (`ShowDiyLeaguesTournamentMenu`'s: 0, `ShowDIYCupMenuWithParams`'s:
/// 1), each with its view-only argument, in order, until a test takes them.
pub(crate) static DIY_MENUS: std::sync::Mutex<Vec<(u8, u16)>> = std::sync::Mutex::new(Vec::new());

/// [`DIY_MENUS`]' league's menu, its cup's.
pub(crate) const LEAGUE_MENU: u8 = 0;

/// See [`LEAGUE_MENU`].
pub(crate) const CUP_MENU: u8 = 1;

/// The DIY league's menu shown (src/diy_competition.c `ShowDiyLeaguesTournamentMenu`): its table
/// sorted, as upstream's sorts it before the menu, the menu recorded ([`DIY_MENUS`]); with a
/// script armed ([`MENU_SCRIPT`]), its globals set, upstream's `DIYLeagueTournamentInit` run and
/// each scripted entry chosen through upstream's handler up to the menu's exit; else the menu
/// itself the view's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ShowDiyLeaguesTournamentMenu(
    kind: u16,
    view_only: u16,
    focus: u16,
) {
    use super::bindings::diy_competition_c as diy;
    // SAFETY: upstream's sort on the lock's holder's competition.
    unsafe { diy::DIY_SortLeagueTableByStandings() };
    DIY_MENUS
        .lock()
        .expect("the menus")
        .push((LEAGUE_MENU, view_only));
    if MENU_SCRIPT.lock().expect("the script").is_none() {
        return;
    }
    // SAFETY: plain writes of globals the lock's holder owns, then upstream's menu's init.
    unsafe {
        diy::_diyTournamentType = kind;
        diy::_diyFixtureViewMode = kind;
        diy::_diyTournamentViewOnly = view_only;
        diy::_diyInitFocusOverride = focus;
        diy::DIYLeagueTournamentInit();
    }
    run_script(LEAGUE_MENU);
}

/// The DIY cup's menu shown (src/diy_competition.c `ShowDIYCupMenuWithParams`): recorded
/// ([`DIY_MENUS`]); with a script armed ([`MENU_SCRIPT`]), its globals set, upstream's
/// `DIYCupInit` run and each scripted entry chosen through upstream's handler up to the menu's
/// exit; else the menu itself the view's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ShowDIYCupMenuWithParams(kind: u16, view_only: u16, focus: u16) {
    use super::bindings::diy_competition_c as diy;
    DIY_MENUS
        .lock()
        .expect("the menus")
        .push((CUP_MENU, view_only));
    if MENU_SCRIPT.lock().expect("the script").is_none() {
        return;
    }
    // SAFETY: plain writes of globals the lock's holder owns, then upstream's menu's init.
    unsafe {
        diy::_diyCupMenuArg0 = kind;
        diy::_diyCupMenuArg0Copy = kind;
        diy::_diyCupMenuArg1 = view_only;
        diy::_diyCupMenuArg2 = focus;
        diy::DIYCupInit();
    }
    run_script(CUP_MENU);
}

/// The entries a scripted run chooses in its menus, in turn (none armed: the menus the view's).
pub(crate) static MENU_SCRIPT: std::sync::Mutex<
    Option<std::collections::VecDeque<crate::play::MenuCommand>>,
> = std::sync::Mutex::new(None);

/// The scripted entries of menu `menu` (a [`LEAGUE_MENU`] or a [`CUP_MENU`]) chosen through
/// upstream's handlers, up to the menu's exit (`_exitMenu`).
fn run_script(menu: u8) {
    use super::bindings::diy_competition_c as diy;
    use super::bindings::swos_data_typed_stubs_c as typed;
    use crate::play::MenuCommand;
    loop {
        let command = MENU_SCRIPT
            .lock()
            .expect("the script")
            .as_mut()
            .and_then(std::collections::VecDeque::pop_front)
            .unwrap_or_else(|| panic!("the script ended in menu {menu}"));
        // SAFETY: a zeroed entry upstream's handlers read the ordinal of, the handlers on the
        // lock's holder's globals.
        unsafe {
            typed::_exitMenu = 0;
            let entry = |ordinal: u16| {
                let mut entry: diy::MenuEntry = std::mem::zeroed();
                entry.ordinal = ordinal;
                entry
            };
            match (menu, command) {
                (LEAGUE_MENU, MenuCommand::LeagueNext) => diy::DIYLeagueTournamentNextMatch(),
                (LEAGUE_MENU, MenuCommand::LeagueResult(ordinal)) => {
                    diy::DIYLeagueTournamentResult(&mut entry(ordinal));
                }
                (LEAGUE_MENU, MenuCommand::LeagueViewResult(ordinal)) => {
                    diy::DIYLeagueTournamentViewResult(&mut entry(ordinal));
                }
                (LEAGUE_MENU, MenuCommand::LeagueExit) => diy::DIYLeagueTournamentExit(),
                (CUP_MENU, MenuCommand::CupNext) => diy::DIYCupOnSelect1(),
                (CUP_MENU, MenuCommand::CupResult(ordinal)) => {
                    diy::DIYCupOnSelect5(&mut entry(ordinal));
                }
                (CUP_MENU, MenuCommand::CupViewResult(ordinal)) => {
                    diy::DIYCupOnSelect8(&mut entry(ordinal));
                }
                (CUP_MENU, MenuCommand::CupExit) => diy::DIYCupOnSelect10(),
                (LEAGUE_MENU, MenuCommand::LeagueMatch(ordinal, stand_in)) => {
                    super::played::scripted(stand_in, || {
                        diy::DIYLeagueTournamentMatch(&mut entry(ordinal));
                    });
                }
                (LEAGUE_MENU, MenuCommand::LeagueWatch(ordinal, stand_in)) => {
                    super::played::scripted(stand_in, || {
                        diy::DIYLeagueTournamentOnSelect4(&mut entry(ordinal));
                    });
                }
                (LEAGUE_MENU, MenuCommand::LeagueViewMatch(ordinal, stand_in)) => {
                    super::played::scripted(stand_in, || {
                        diy::DIYLeagueTournamentViewMatch(&mut entry(ordinal));
                    });
                }
                (CUP_MENU, MenuCommand::CupMatch(ordinal, stand_in)) => {
                    super::played::scripted(stand_in, || {
                        diy::DIYCupOnSelect3(&mut entry(ordinal));
                    });
                }
                (CUP_MENU, MenuCommand::CupWatch(ordinal, stand_in)) => {
                    super::played::scripted(stand_in, || diy::DIYCupOnSelect4(&mut entry(ordinal)));
                }
                (CUP_MENU, MenuCommand::CupViewMatch(ordinal, stand_in)) => {
                    super::played::scripted(stand_in, || diy::DIYCupOnSelect6(&mut entry(ordinal)));
                }
                (CUP_MENU, MenuCommand::CupViewWatch(ordinal, stand_in)) => {
                    super::played::scripted(stand_in, || diy::DIYCupOnSelect7(&mut entry(ordinal)));
                }
                (menu, command) => panic!("{command:?} in menu {menu}"),
            }
            if typed::_exitMenu != 0 {
                return;
            }
        }
    }
}

/// The menu drawn (src/menu_system.c `DrawMenu`): the view's, nothing here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DrawMenu() {}

/// A menu's entry drawn (src/menu_system.c `DrawMenuItem`): the view's, nothing here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DrawMenuItem(_entry: *mut u8) {}

/// A DIY league's or cup's menu's strings, entries' places and focus drawn
/// (src/diy_competition.c `DIYLeagueTournamentOnRestore`, `DIYSetTeamNamesAndResults`, the
/// `DIYLeagueTournament_*` and `DesignDIYCup_*` drawing): the view's, nothing here.
macro_rules! view_only {
    ($($name:ident),* $(,)?) => {
        $(
            /// See the macro's.
            #[unsafe(no_mangle)]
            pub(crate) extern "C-unwind" fn $name() {}
        )*
        /// The drawing's stubs kept linked.
        pub(crate) fn keep_menus_drawing() {
            $(std::hint::black_box($name as extern "C-unwind" fn());)*
        }
    };
}

view_only!(
    DIYLeagueTournamentOnRestore,
    DIYSetTeamNamesAndResults,
    DIYLeagueTournament_UpdateMenuEntryVisibilityAndFocus,
    DIYLeagueTournament_ScrollFixtureListToCurrentFixture,
    DIYLeagueTournament_DrawPlayMatchAndFixtureHeader,
    DIYLeagueTournament_SetupCurrentFixtureTeamNames,
    DesignDIYCup_BuildMatchListEntryStrings,
    DesignDIYCup_UpdateRoundOptionsVisibility,
    DesignDIYCup_BuildMenuTitleString,
    DesignDIYCup_UpdateCurrentMatchTeamEntryStrings,
    DesignDIYCup_DrawCurrentMatchTeamEntries,
    DesignDIYCup_HideCurrentMatchTeamEntries,
    DesignDIYCup_UpdateMatchListAndRedrawIfNeeded,
    DesignDIYCup_UpdateCurrentMatchResultHeaderEntries,
    DesignDIYCup_UpdateMenuEntriesVisibilityAndSelection,
);

/// A DIY league's menu's current fixture scrolled into view
/// (src/diy_competition.c `DIYLeagueTournament_EnsureCurrentFixtureVisible`): the view's, none
/// here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DIYLeagueTournament_EnsureCurrentFixtureVisible() -> u16 {
    0
}

/// A menu's entry drawn by its own function (src/menu_system.c `CallDrawMenuItem`): the
/// view's, nothing here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CallDrawMenuItem(_entry: *mut u8) {}

/// A menu's entries drawn (src/menu_system.c `CallDrawMultipleItems`): the view's, nothing here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CallDrawMultipleItems(_count: u16, _first: *mut u8) {}

/// A menu shown (src/menu_system.c `ShowMenu`: the stadium's before a match): the view's,
/// nothing here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ShowMenu(_menu: *mut u8) {}

/// A long bench's further pages of the line-ups (src/menus.c `Stadium_LongBenchPages`): the
/// view's, nothing here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Stadium_LongBenchPages(_wait: i32) {}

/// A career player's record after a match (src/career_status.c
/// `Career_UpdateSinglePlayerPostMatchStats`): upstream's when a career test asks
/// ([`CAREER_FORM`]), else never reached.
///
/// # Safety
///
/// `player` a club player's record, when upstream's run.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn Career_UpdateSinglePlayerPostMatchStats(player: *mut u8) {
    // SAFETY: the caller's; a plain read of a global the lock's holder owns.
    unsafe {
        assert!(CAREER_FORM, "a match's end");
        super::bindings::career_status_c::upstream_Career_UpdateSinglePlayerPostMatchStats(player);
    }
}

/// A world's goalkeepers' injuries after a match (src/world_rules.c `WorldRules_GkAfterMatch`):
/// upstream's while a test plays a world ([`world_rules::playing`]), else never reached.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_GkAfterMatch(game: *mut c_void, team: *mut c_void) {
    assert!(world_rules::playing(), "a match's end");
    // SAFETY: the caller's in-game team and its file, for upstream's roll.
    unsafe { rules::upstream_WorldRules_GkAfterMatch(game.cast(), team.cast()) };
}

/// Whether the career's autopilot plays (src/career_autopilot.c `CareerAutopilot_Active`): no.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CareerAutopilot_Active() -> i32 {
    0
}

/// Whether a recording is played again from its results (src/srp_resim.c `SrpResim_Armed`): no.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SrpResim_Armed() -> i32 {
    0
}

/// Whether a mod's match skips the stadium's screen (src/mod_match.c `ModMatch_SkipStadium`):
/// no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_SkipStadium() -> i32 {
    0
}

/// A mod's match's pitch (src/mod_match.c `ModMatch_PitchNumber`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_PitchNumber() -> i16 {
    0
}

/// The teams a test makes edited by the user, by number ([`CustomTeam_IsEdited`]'s).
static mut EDITED_TEAMS: Vec<u16> = Vec::new();

/// `teams` as [`CustomTeam_IsEdited`] answers them, edited.
pub(crate) fn set_edited_teams(teams: &[u16]) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { *(&raw mut EDITED_TEAMS).as_mut().expect("a global") = teams.to_vec() };
}

/// Whether a team was edited by the user (src/custom_team.c `CustomTeam_IsEdited`: a team made
/// from a club): those a test sets, by number.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CustomTeam_IsEdited(team: *const c_void) -> i32 {
    // SAFETY: upstream passes a team's record, its number its first two bytes; a plain read of
    // a global the lock's holder owns.
    unsafe {
        let bytes = team.cast::<u8>();
        let number = u16::from_be_bytes([bytes.read(), bytes.add(1).read()]);
        let edited = (&raw const EDITED_TEAMS).as_ref().expect("a global");
        i32::from(edited.contains(&number))
    }
}

/// A club a long bench's test holds: its record, its players past its 16 (each one's index and
/// record, in order).
pub(crate) type BenchClub = (Box<[u8; TEAM_RECORD]>, Vec<(u16, [u8; PLAYER_FILE])>);

/// A player's file record's bytes (`sizeof(PlayerFile)`).
const PLAYER_FILE: usize = 38;

/// The clubs a long bench's test holds (M8 #6d4b): `GetTeamPointer`, `GetPlayer`,
/// `SquadExtras_BenchPlayer` and `SquadExtras_BenchRecord` answer them while any are set.
static mut BENCH_CLUBS: Vec<BenchClub> = Vec::new();

/// `clubs` the clubs [`GetTeamPointer`] and the bench's stubs answer, none to leave them.
pub(crate) fn set_bench_clubs(clubs: Vec<BenchClub>) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { *(&raw mut BENCH_CLUBS).as_mut().expect("a global") = clubs };
}

/// The clubs a long bench's test holds, none when none are set.
fn bench_clubs() -> Option<&'static mut Vec<BenchClub>> {
    // SAFETY: a plain access of a global the lock's holder owns, as long as the call it serves.
    let clubs = unsafe { (&raw mut BENCH_CLUBS).as_mut().expect("a global") };
    (!clubs.is_empty()).then_some(clubs)
}

/// The club of team number `team` a long bench's test holds.
fn bench_club(team: u16) -> Option<&'static mut BenchClub> {
    bench_clubs()?
        .iter_mut()
        .find(|(record, _)| u16::from_be_bytes([record[0], record[1]]) == team)
}

/// A club's record by its number while a long bench's test holds clubs, none for another.
pub(crate) fn bench_club_record(team: u16) -> Option<*mut c_void> {
    bench_clubs()?;
    Some(
        bench_club(team).map_or(std::ptr::null_mut(), |(record, _)| {
            record.as_mut_ptr().cast()
        }),
    )
}

/// A club's bench player past its 16 (src/squad_extras.c `SquadExtras_BenchPlayer`): the
/// `n`-th of a long bench's test's club, his index into `index`; none here otherwise (no long
/// bench).
///
/// # Safety
///
/// `index` is a word to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn SquadExtras_BenchPlayer(
    team: u16,
    n: i32,
    index: *mut u16,
) -> *mut c_void {
    let Some((_, extras)) = bench_club(team) else {
        return std::ptr::null_mut();
    };
    let Some((at, player)) = usize::try_from(n).ok().and_then(|n| extras.get_mut(n)) else {
        return std::ptr::null_mut();
    };
    // SAFETY: the caller's.
    unsafe { index.write(*at) };
    player.as_mut_ptr().cast()
}

/// A live online match's crowd (src/netplay_setup.c `NetplaySetup_TakeCrowd`): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn NetplaySetup_TakeCrowd(_map: u16) -> *const u16 {
    std::ptr::null()
}

/// The host's crowd over a pitch (src/pitch.c `Pitch_ApplyCrowdLayout`): never reached here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Pitch_ApplyCrowdLayout(_crowd: *const u16) {
    unreachable!("a live online match's crowd");
}

/// The menus' music (src/career_settings.c `_menuMusic`): off.
#[unsafe(no_mangle)]
pub(crate) static mut _menuMusic: u16 = 0;

/// The stadium's menu (src/menus_data.c `_stadiumMenu`): the view's, an empty one.
#[unsafe(no_mangle)]
pub(crate) static mut _stadiumMenu: [u8; 1] = [0];

/// Whether [`Uniform_Kits`] answers a kit chosen, as a test sets it.
pub(crate) static mut KITS_CHOSEN: bool = false;

/// A team file's header (`sizeof(TeamFile)`).
const TEAM_FILE: usize = 76;

/// The kits the teams play in (src/uniform_menu.c `Uniform_Kits`): each team's header copied,
/// a kit chosen as a test says ([`KITS_CHOSEN`]).
///
/// # Safety
///
/// Each pointer to a team file's header.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn Uniform_Kits(
    team1: *const u8,
    team2: *const u8,
    kit1: *mut u8,
    kit2: *mut u8,
) -> i32 {
    // SAFETY: the caller's; a plain read of a global the lock's holder owns.
    unsafe {
        kit1.copy_from_nonoverlapping(team1, TEAM_FILE);
        kit2.copy_from_nonoverlapping(team2, TEAM_FILE);
        i32::from(KITS_CHOSEN)
    }
}

/// The kits chosen before the match forgotten (src/uniform_menu.c `Uniform_Clear`): nothing
/// here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Uniform_Clear() {}

/// Whether the player teams are made equal (src/career_settings.c `_allPlayerTeamsEqual`): the
/// oracle's storage, the call's.
#[unsafe(no_mangle)]
pub(crate) static mut _allPlayerTeamsEqual: u16 = 0;

/// The current team's player picked (src/career_match_state.c
/// `_currentTeamSelectedPlayerPosition`): the oracle's storage, the call's.
#[unsafe(no_mangle)]
pub(crate) static mut _currentTeamSelectedPlayerPosition: u16 = 0;

/// The file index `GetPlayerAtIndex` last gave (src/transfer_market.c
/// `_cGetPlayerAtIndexFileIdx`): the oracle's storage.
#[unsafe(no_mangle)]
pub(crate) static mut _cGetPlayerAtIndexFileIdx: u16 = 0;

/// A long bench's place past the game's 16 (src/long_bench.c `LongBench_InitPlace`): never
/// reached by the other units here (no long bench; its own tests call upstream's).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LongBench_InitPlace(
    _team: *mut std::ffi::c_void,
    _game: *mut std::ffi::c_void,
    _place: u16,
) {
    unreachable!("a long bench's place past the 16");
}

/// The results the simulation's stubs give a cup match (normal time's, extra time's, the
/// shoot-out's), each the home side's and the away side's.
pub(crate) static mut SIMULATED: [(u16, u16); 3] = [(0, 0); 3];

/// What the simulation's stubs were asked: normal time (with its mode flag), extra time,
/// penalties.
pub(crate) static mut ASKED: (Option<u16>, bool, bool) = (None, false, false);

/// Whether the simulation's stubs hand over to upstream's simulation (renamed `upstream_*`,
/// `units.toml`), as a test of competitions simulated to their end asks.
pub(crate) static mut UPSTREAM_SIMULATION: bool = false;

/// A simulated result (src/match_sim.c `CalculateViewResult`): the oracle's
/// ([`SIMULATED`]), its mode flag (0 the home side's ground, 0xFF neutral) recorded; or
/// upstream's, when [`UPSTREAM_SIMULATION`] says so.
///
/// # Safety
///
/// `out1` and `out2` are words to write; upstream's simulation reads the competition and the
/// teams.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn CalculateViewResult(
    context: *mut u8,
    mode: u16,
    goals1: u16,
    goals2: u16,
    column: u16,
    team1: *mut u8,
    team2: *mut u8,
    out1: *mut u16,
    out2: *mut u16,
) {
    // SAFETY: the caller's; plain reads and writes of globals the lock's holder owns.
    unsafe {
        ASKED.0 = Some(mode);
        if UPSTREAM_SIMULATION {
            super::bindings::match_sim_c::upstream_CalculateViewResult(
                context.cast(),
                mode,
                goals1,
                goals2,
                column,
                team1.cast(),
                team2.cast(),
                out1,
                out2,
            );
            return;
        }
        let [(home, away), _, _] = SIMULATED;
        out1.write(home);
        out2.write(away);
    }
}

/// A world's computer clubs field available players for a result (src/world_rules.c
/// `WorldRules_CpuLineupsBegin`, the SWOS 96/97 Mod's rules in another world): upstream's while
/// a test plays a world ([`world_rules::playing`]), else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_CpuLineupsBegin(
    which: i32,
    team1: *mut u8,
    team2: *mut u8,
    mode: i16,
) {
    if world_rules::playing() {
        // SAFETY: the caller's teams, for upstream's swaps.
        unsafe {
            rules::upstream_WorldRules_CpuLineupsBegin(which, team1.cast(), team2.cast(), mode);
        }
    }
}

/// The line-ups put back after a result (`WorldRules_CpuLineupsEnd`): upstream's while a test
/// plays a world, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_CpuLineupsEnd(which: i32) {
    if world_rules::playing() {
        // SAFETY: upstream's, on the teams its begin kept.
        unsafe { rules::upstream_WorldRules_CpuLineupsEnd(which) };
    }
}

/// A world's keeper injuries after a result (`WorldRules_GkAfterSim`): upstream's while a test
/// plays a world, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_GkAfterSim(team: *mut u8, stand_ins: *const u8) {
    if world_rules::playing() {
        // SAFETY: the caller's team, for upstream's roll.
        unsafe { rules::upstream_WorldRules_GkAfterSim(team.cast(), stand_ins) };
    }
}

/// Whether a simulated match's statuses apply (src/career_status.c
/// `ShouldApplyRandomPlayerStatusAfterSim`: the career's competitions, M7), as the test sets it.
pub(crate) static mut STATUSES_APPLY: bool = true;

/// Whether [`ShouldApplyRandomPlayerStatusAfterSim`] answers as upstream's own does each time it
/// is asked (a career's game's national coach's only in a major tournament letting them), not
/// as the test sets it ([`STATUSES_APPLY`]).
pub(crate) static mut STATUSES_LIVE: bool = false;

/// See [`STATUSES_APPLY`] and [`STATUSES_LIVE`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ShouldApplyRandomPlayerStatusAfterSim() -> u16 {
    use super::bindings::career_status_c as status;
    // SAFETY: plain reads of globals the lock's holder owns; upstream's test on them.
    unsafe {
        if !STATUSES_LIVE {
            return u16::from(STATUSES_APPLY);
        }
        let national = _gameType == super::career::CAREER_GAME && _isNationalSelector != 0;
        u16::from(!national || status::IsMajorTournamentAllowingRandomStatus() != 0)
    }
}

/// Whether the career's post-match form changes are upstream's (a career test's), not none.
pub(crate) static mut CAREER_FORM: bool = false;

/// The career club's post-match form changes (src/career_status.c
/// `Career_ApplyPostMatchPlayerStatModsIfCareerTeam`, M7): upstream's when a career test asks
/// ([`CAREER_FORM`]), else none.
///
/// # Safety
///
/// `team` a team record, `mods` its 32 stand-ins, when upstream's run.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn Career_ApplyPostMatchPlayerStatModsIfCareerTeam(
    team: *mut u8,
    mods: *mut u8,
) {
    // SAFETY: the caller's; a plain read of a global the lock's holder owns.
    unsafe {
        if CAREER_FORM {
            super::bindings::career_status_c::upstream_Career_ApplyPostMatchPlayerStatModsIfCareerTeam(
                team.cast(),
                mods,
            );
        }
    }
}

/// A world's league phase and state championships pair and record their own matches
/// (src/league_phase.c, src/states.c): a league phase's upstream's in a league-phase world a
/// test sets, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LeaguePhase_Pair(team1: *mut *mut u8, team2: *mut *mut u8) -> i32 {
    if !super::league_phase::on() {
        return 0;
    }
    // SAFETY: upstream's, its arguments passed on; the lock's holder calls.
    unsafe { phase::upstream_LeaguePhase_Pair(team1, team2) }
}

/// A world's state championship's match (src/states.c `States_Pair`: its calendar's):
/// upstream's while a test plays a state contest, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn States_Pair(team1: *mut *mut u8, team2: *mut *mut u8) -> i32 {
    // SAFETY: upstream's, its arguments passed on; the lock's holder calls.
    super::states::engine(
        || unsafe { states_c::upstream_States_Pair(team1, team2) },
        0,
    )
}

/// See [`LeaguePhase_Pair`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn LeaguePhase_Result(
    team1: *mut u8,
    team2: *mut u8,
    goals1: u16,
    goals2: u16,
) {
    if super::league_phase::on() {
        // SAFETY: upstream's, its arguments passed on; the lock's holder calls.
        unsafe { phase::upstream_LeaguePhase_Result(team1, team2, goals1, goals2) }
    }
}

/// A simulated extra time (src/match_sim.c `ExtraTimeSecondPhaseScoring`): the oracle's
/// ([`SIMULATED`]), recorded.
///
/// # Safety
///
/// `home` and `away` are words to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn ExtraTimeSecondPhaseScoring(home: *mut u16, away: *mut u16) {
    // SAFETY: the caller's; plain reads and writes of globals the lock's holder owns.
    unsafe {
        if UPSTREAM_SIMULATION {
            ASKED.1 = true;
            super::bindings::match_sim_c::upstream_ExtraTimeSecondPhaseScoring(home, away);
            return;
        }
        let [_, (extra_home, extra_away), _] = SIMULATED;
        home.write(extra_home);
        away.write(extra_away);
        ASKED.1 = true;
    }
}

/// A simulated shoot-out (src/match_sim.c `PenaltyShootoutScorerPair`): the oracle's
/// ([`SIMULATED`]), recorded.
///
/// # Safety
///
/// `home` and `away` are words to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn PenaltyShootoutScorerPair(home: *mut i16, away: *mut u16) {
    // SAFETY: the caller's; plain reads and writes of globals the lock's holder owns.
    unsafe {
        if UPSTREAM_SIMULATION {
            ASKED.2 = true;
            super::bindings::match_sim_c::upstream_PenaltyShootoutScorerPair(home, away);
            return;
        }
        let [_, _, (penalties_home, penalties_away)] = SIMULATED;
        home.write(penalties_home.cast_signed());
        away.write(penalties_away);
        ASKED.2 = true;
    }
}

/// A world's play-off's answer to a level tie, as a test sets it (`WorldPlayoff_LevelWinner`: 1
/// the first side, 2 the second, 0 none), and the sides it was asked of while the test keeps
/// them.
pub(crate) static mut LEVEL_WINNER: (i32, Option<Vec<(u16, u16)>>) = (0, None);

/// A world's play-off decides a level tie by its rule's club (src/world_playoff.c): a test's
/// answer ([`LEVEL_WINNER`], none else), the sides asked kept.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_LevelWinner(team1: u16, team2: u16) -> i32 {
    // SAFETY: a plain read and write of a global the lock's holder owns.
    let (answer, asked) = unsafe { (&raw mut LEVEL_WINNER).as_mut() }.expect("a global");
    if let Some(asked) = asked {
        asked.push((team1, team2));
    }
    *answer
}

/// A world's components told a tie's decision (src/world_playoff.c, src/world_cups.c,
/// src/world_cupd.c, src/world_supercup.c, src/uefa_access.c, src/conti_season.c): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_TieDecided(_team1: u16, _team2: u16, _won: i32) {}

/// See [`WorldPlayoff_TieDecided`]: a world's national cups' upstream's while Europe 1984-85 is
/// the world played ([`WORLD_8485`]).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldCups_TieDecided(team1: u16, team2: u16, won: i32) {
    // SAFETY: upstream's on its cups' state; plain arguments.
    world_8485(
        || unsafe { cups::upstream_WorldCups_TieDecided(team1, team2, won) },
        (),
    );
}

/// See [`WorldPlayoff_TieDecided`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_TieDecided(_team1: u16, _team2: u16, _won: i32) {}

/// See [`WorldPlayoff_TieDecided`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_TieDecided(_team1: u16, _team2: u16, _won: i32) {}

/// See [`WorldPlayoff_TieDecided`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaQual_TieDecided(_team1: u16, _team2: u16, _won: i32) {}

/// See [`WorldPlayoff_TieDecided`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Conti_TieDecided(_team1: u16, _team2: u16, _won: i32) {}

/// A world's UEFA prize for a cup won (src/world_finance.c `UefaPrize_CupWon`): upstream's while
/// Europe 1984-85 is the world played ([`WORLD_8485`]), else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaPrize_CupWon(comp_id: u8, winner: u16) {
    // SAFETY: upstream's on the career's globals; plain arguments.
    world_8485(
        || unsafe { finance::upstream_UefaPrize_CupWon(comp_id, winner) },
        (),
    );
}

/// A world's own next round of a cup (src/world_playoff.c, src/world_cups.c,
/// src/world_cupd.c, src/world_europe.c): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_ArrangeNextRound() {}

/// See [`WorldPlayoff_ArrangeNextRound`]: a world's national cups' upstream's while Europe
/// 1984-85 is the world played ([`WORLD_8485`]).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldCups_ArrangeNextRound() {
    // SAFETY: upstream's on the competition under way.
    world_8485(
        || unsafe { cups::upstream_WorldCups_ArrangeNextRound() },
        (),
    );
}

/// See [`WorldPlayoff_ArrangeNextRound`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_ArrangeNextRound() {}

/// See [`WorldPlayoff_ArrangeNextRound`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_RoundSize() {}

/// A world's own round names (src/world_cups.c, src/world_playoff.c): upstream's while Europe
/// 1984-85 is the world played ([`WORLD_8485`]), else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldCups_RoundStringIndex(
    comp_id: u8,
    round: u16,
    rounds: u16,
) -> i32 {
    // SAFETY: upstream's on its cups' tables; plain arguments.
    world_8485(
        || unsafe { cups::upstream_WorldCups_RoundStringIndex(comp_id, round, rounds) },
        -1,
    )
}

/// See [`WorldCups_RoundStringIndex`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_RoundName(_round: u16, _rounds: u16) -> *const u8 {
    std::ptr::null()
}

/// Whether a world's play-off the career club plays holds the play-offs' slot as the career's
/// league ends (src/world_playoff.c `WorldPlayoff_CareerLeagueEnded`): no world here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_CareerLeagueEnded() -> i32 {
    0
}

/// Whether a world's Serie D cup's tie holds the play-offs' slot (src/world_cupd.c
/// `CupD_InSlot4`): no world here, but its tie while a test of upstream's Super Cups sets it
/// ([`super::super_cup`]), upstream's own while the world's cups play together
/// ([`super::slot_cups`]).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_InSlot4() -> i32 {
    if super::slot_cups::together() {
        // SAFETY: the world's cups' test holds the lock, the cup's state set.
        return unsafe { super::bindings::world_cupd_c::upstream_CupD_InSlot4() };
    }
    super::super_cup::level_cup_in_slot()
}

/// The week of a world's Serie D cup's tie decided this season (src/world_cupd.c
/// `CupD_DecidedWeek`): none, but the week a test of upstream's Super Cups sets
/// ([`super::super_cup`]), upstream's own while the world's cups play together.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupD_DecidedWeek() -> i32 {
    if super::slot_cups::together() {
        // SAFETY: the world's cups' test holds the lock, the cup's state set.
        return unsafe { super::bindings::world_cupd_c::upstream_CupD_DecidedWeek() };
    }
    super::super_cup::level_cup_decided_week()
}

/// Whether a world's Super Cup's tie holds the play-offs' slot (src/world_supercup.c
/// `SuperCup_InSlot4`): no world here, but a decided one giving way while a test of upstream's
/// level cup sets it ([`super::level_cup`]), upstream's own while the world's cups play
/// together.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_InSlot4() -> i32 {
    if super::slot_cups::together() {
        // SAFETY: the world's cups' test holds the lock, the cups' state set.
        return unsafe { super::bindings::world_supercup_c::upstream_SuperCup_InSlot4() };
    }
    i32::from(super::level_cup::giving_way())
}

/// Whether the 2026 Intercontinental Cup's tie holds the play-offs' slot (src/ic2026.c
/// `Ic2026_InSlot4`): no world here, but its tie while a test of upstream's Super Cups sets it
/// ([`super::super_cup`]), upstream's own while the world's cups play together.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ic2026_InSlot4() -> i32 {
    if super::slot_cups::together() {
        // SAFETY: the world's cups' test holds the lock, the cup's state set.
        return unsafe { super::bindings::ic2026_c::upstream_Ic2026_InSlot4() };
    }
    super::super_cup::first_season_cup_in_slot()
}

/// The career calendar's cache's bytes (src/career_key_cache.c `KEY_CACHE_BUF_SIZE`).
const KEY_CACHE_LEN: usize = 8192;

/// The career calendar's cache (src/career_key_cache.c), upstream's size: a cup's progress
/// writes it in a career game only (`DIY_RecordCupBracketProgress`), the career's statistics
/// after a match (M7 #5c) and the career harness (the save's first 1870 bytes of it).
#[unsafe(no_mangle)]
pub(crate) static mut _teamSelectionKeyCache: [u8; KEY_CACHE_LEN] = [0; KEY_CACHE_LEN];

/// See [`_teamSelectionKeyCache`].
#[unsafe(no_mangle)]
pub(crate) static mut _teamSelectionKeyCacheCount: u16 = 0;

/// A world's national cup just made (src/world_cups.c `WorldCups_CupMade`: its byes, a later
/// season's draw): upstream's while Europe 1984-85 is the world played ([`WORLD_8485`]), else
/// none.
///
/// # Safety
///
/// `record` is a competition's record: upstream's.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn WorldCups_CupMade(record: *const u8) {
    // SAFETY: the caller's record; upstream's on the competition under way.
    world_8485(|| unsafe { cups::upstream_WorldCups_CupMade(record) }, ());
}

/// Whether a world's Super Cup is the UEFA's (src/world_supercup.c `SuperCup_UefaTie`): no
/// world here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SuperCup_UefaTie() -> i32 {
    0
}

/// Upstream's string length (src/string_utils.c `GetStringLength`): the bytes before the end,
/// wrapping as its `uint16_t` does.
///
/// # Safety
///
/// `text` is a string ended by a 0.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn GetStringLength(text: *const u8) -> u16 {
    let mut length: u16 = 0;
    // SAFETY: the caller's.
    while unsafe { text.add(usize::from(length)).read() } != 0 {
        length = length.wrapping_add(1);
    }
    length
}

/// Upstream's string copy (src/string_utils.c `StringCopy`): `src` and its end into `dst`, the
/// end's place returned; a null `src` copies only an end.
///
/// # Safety
///
/// `src` is null or a string ended by a 0; `dst` has room for it.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn StringCopy(src: *const u8, dst: *mut u8) -> *mut u8 {
    // SAFETY: the caller's; plain reads of globals the lock's holder owns, their addresses only.
    unsafe {
        let round = (&raw mut _gameRound).cast::<u8>();
        let game_text =
            dst == (&raw mut _gameName).cast::<u8>() || dst == round || dst == round.add(1);
        if GAME_TEXT_LEFT && game_text {
            return dst;
        }
        if src.is_null() {
            dst.write(0);
            return dst;
        }
        let mut at = 0;
        loop {
            let byte = src.add(at).read();
            dst.add(at).write(byte);
            if byte == 0 {
                return dst.add(at);
            }
            at += 1;
        }
    }
}

/// Whether the game's name and round (`_gameName`, `_gameRound`: the view's text) are left
/// unwritten by [`StringCopy`]: a played fixture's, whose round's name upstream may take from
/// past its table.
pub(crate) static mut GAME_TEXT_LEFT: bool = false;

unsafe extern "C" {
    /// `_gameName`'s first byte.
    pub(crate) static mut _gameName: u8;
    /// `_gameRound`'s first byte.
    pub(crate) static mut _gameRound: u8;
}

/// Upstream copies a country's table entries to its second team file (src/world.c): no
/// world has one at the pin, so nothing to copy.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_SyncSecondFiles() {}

/// Resets the stubbed globals to upstream's values.
pub(crate) fn reset() {
    // SAFETY: plain writes to globals the lock's holder owns.
    unsafe {
        WORLD_2627_TABLES = false;
        STATUSES_LIVE = false;
        g_worldPlayoff = std::mem::zeroed();
        _currentTeamNumber = 0;
        _careerFileBuffer = 0;
        LEAGUE_CUP_WINNER = 0;
        PLACES_KEPT = Vec::new();
        ARRIVALS = Vec::new();
        SECOND_FILES = Vec::new();
        ALLOCATES = false;
    }
    WORLD_ROSTERS.lock().expect("the rosters").clear();
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe { STAGE_ENDED = None };
    // SAFETY: plain writes to globals the lock's holder owns.
    unsafe {
        _seed2 = 0;
        _randXorIndex2 = 0;
        _randXorKey2 = 0;
        _randomSeed = 0;
        _replayFixedRandom = NO_FIXED_RANDOM;
        _gDosGameplay = 0;
        FORMATIONS = NO_FORMATIONS;
        TWEAKS = 0;
        _panicReasonCode = 0;
        WORLD = WORLD_9697;
        LEAGUE_PHASES = false;
        ASSIGNED = [None; SELECTED_TEAMS];
        UPSTREAM_SIMULATION = false;
        SPLIT_TABLES = Vec::new();
        SPLIT_LIST = Vec::new();
    }
}
