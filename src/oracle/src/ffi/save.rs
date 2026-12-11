//! Upstream's career save writer (src/save_format_json.c `SaveJson_WriteCareer`, M7 #10a): the
//! file it writes kept (`WriteFile`), and the world components it reads (src/world_*.c,
//! src/states.c, src/bteam.c and the rest) none, as World 1996-97 has none: their states zero,
//! their tables none, their hooks quiet. Its loader (`SaveJson_LoadCareer`, M8 #4b) of a test's
//! bytes (`swos_io_load_alloc`), the loaded career's rebuild left to its own check. The
//! competition saves' writers and loaders (`SaveJson_WritePreset`, `SaveJson_LoadDIY` and the
//! rest, M8 #4c) alike.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use openswos_competition_save_resource::CompetitionKind;

use super::bindings::world_finance_c as finance;

use crate::states::RANKING_LEN;

/// The bytes upstream's last `WriteFile` wrote (the save the writer made).
static WRITTEN: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Upstream's file write (src/file_io.c `WriteFile`): its bytes kept, none written.
///
/// # Safety
///
/// `src` of `size` bytes.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn WriteFile(_name: *mut u8, src: *mut u8, size: u32) -> i16 {
    // SAFETY: the caller's buffer of `size` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(src, usize::try_from(size).unwrap_or(0)) };
    *WRITTEN.lock().expect("the written file") = bytes.to_vec();
    0
}

/// The bytes the save folder's file loader gives ([`load_career`]): none but while a load runs.
static LOADING: Mutex<Vec<u8>> = Mutex::new(Vec::new());

unsafe extern "C" {
    /// src/swos_io.c's own allocator (`swos_io_alloc`, compiled renamed): a block
    /// `swos_io_free` frees.
    fn upstream_swos_io_alloc(size: u32) -> *mut c_void;
}

/// The save folder's file loader (src/swos_io.c `swos_io_load_alloc`): the bytes a load gives
/// ([`load_career`]), NUL-terminated in a block of upstream's allocator, and their length; none
/// (1) but while a load runs.
///
/// # Safety
///
/// `out_buf` and `out_size` writable.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn swos_io_load_alloc(
    _name: *const u8,
    out_buf: *mut *mut u8,
    out_size: *mut u32,
) -> c_int {
    let bytes = LOADING.lock().expect("the loaded file");
    let Ok(size) = u32::try_from(bytes.len()) else {
        return 1;
    };
    if bytes.is_empty() {
        return 1;
    }
    // SAFETY: a block of the bytes and their NUL from upstream's allocator, filled; the caller's
    // outputs written.
    unsafe {
        let block = upstream_swos_io_alloc(size + 1).cast::<u8>();
        if block.is_null() {
            return 1;
        }
        block.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        block.add(bytes.len()).write(0);
        out_buf.write(block);
        out_size.write(size);
    }
    0
}

/// A loaded career's rebuild (src/career_init.c `RebuildPointersAfterLoad`, compiled renamed
/// `upstream_*`) as the save's loader calls it: none (ours' `after_load` is checked against
/// upstream's apart: [`super::match_day::rebuild_after_load`]).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn RebuildPointersAfterLoad() {}

/// Upstream's career loader (`SaveJson_LoadCareer`) of `bytes` on the career's globals, the
/// loaded career's rebuild not run: its result (0 loaded, 1 refused), or its halt.
pub(crate) fn load_career(bytes: &[u8]) -> Result<i16, u16> {
    *LOADING.lock().expect("the loaded file") = bytes.to_vec();
    let name = c"SAVE.CAR";
    let mut result = 0;
    // SAFETY: upstream's loader on the globals; its name a C string, no buffer of its own.
    let outcome = super::halting(|| unsafe {
        result = super::bindings::save_format_json_c::SaveJson_LoadCareer(
            name.as_ptr().cast_mut().cast(),
            std::ptr::null(),
            0,
        );
    });
    LOADING.lock().expect("the loaded file").clear();
    outcome.map(|()| result)
}

/// Upstream's career save of the career's globals (`SaveJson_WriteCareer`): its bytes, or the
/// writer's failure.
pub(crate) fn write_career() -> Result<Vec<u8>, i16> {
    let name = c"SAVE.CAR";
    // SAFETY: upstream's writer on the globals; its name a C string.
    let result = unsafe {
        super::bindings::save_format_json_c::SaveJson_WriteCareer(name.as_ptr().cast_mut().cast())
    };
    if result != 0 {
        return Err(result);
    }
    Ok(std::mem::take(
        &mut *WRITTEN.lock().expect("the written file"),
    ))
}

/// Upstream's competition save of the career's globals' primary competition
/// (`SaveJson_WritePreset`, `SaveJson_WriteDIY` by `kind`): its bytes, or the writer's failure.
pub(crate) fn write_competition(kind: CompetitionKind) -> Result<Vec<u8>, i16> {
    use super::bindings::save_format_json_c::{SaveJson_WriteDIY, SaveJson_WritePreset};
    let name = c"SAVE.DIY";
    let name = name.as_ptr().cast_mut().cast();
    // SAFETY: upstream's writer on the globals; its name a C string.
    let result = unsafe {
        match kind {
            CompetitionKind::Preset => SaveJson_WritePreset(name),
            CompetitionKind::Diy => SaveJson_WriteDIY(name),
        }
    };
    if result != 0 {
        return Err(result);
    }
    Ok(std::mem::take(
        &mut *WRITTEN.lock().expect("the written file"),
    ))
}

/// Upstream's competition loader (`SaveJson_LoadPreset`, `SaveJson_LoadDIY` by `kind`) of
/// `bytes` on the career's globals: its result (0 loaded, 1 refused), or its halt.
pub(crate) fn load_competition(bytes: &[u8], kind: CompetitionKind) -> Result<i16, u16> {
    use super::bindings::save_format_json_c::{SaveJson_LoadDIY, SaveJson_LoadPreset};
    *LOADING.lock().expect("the loaded file") = bytes.to_vec();
    let name = c"SAVE.DIY";
    let name = name.as_ptr().cast_mut().cast();
    let mut result = 0;
    // SAFETY: upstream's loader on the globals; its name a C string, no buffer of its own.
    let outcome = super::halting(|| unsafe {
        result = match kind {
            CompetitionKind::Preset => SaveJson_LoadPreset(name, std::ptr::null(), 0),
            CompetitionKind::Diy => SaveJson_LoadDIY(name, std::ptr::null(), 0),
        };
    });
    LOADING.lock().expect("the loaded file").clear();
    outcome.map(|()| result)
}

/// The rate a loaded replay plays at (src/dos_replay_load.c `_replayPlaybackFps`, which the
/// highlights' loader sets): upstream's 50 at first.
#[unsafe(no_mangle)]
pub(crate) static mut _replayPlaybackFps: i32 = REPLAY_FPS;

/// See [`_replayPlaybackFps`].
const REPLAY_FPS: i32 = 50;

/// Upstream's highlights writer (`SaveJson_WriteHighlights`) of its highlights' buffer: its
/// result, the file kept ([`take_written`]).
pub(crate) fn write_highlights() -> i16 {
    let name = c"HIGHLIGHTS.HIL";
    // SAFETY: upstream's writer on the globals; its name a C string.
    unsafe {
        super::bindings::save_format_json_c::SaveJson_WriteHighlights(
            name.as_ptr().cast_mut().cast(),
        )
    }
}

/// The bytes upstream's last `WriteFile` wrote, taken.
pub(crate) fn take_written() -> Vec<u8> {
    std::mem::take(&mut *WRITTEN.lock().expect("the written file"))
}

/// The cup whose main round is in the European cups' slot (src/conti_season.c
/// `g_contiMainCup`, which the save writes and loads), as a test sets it: 0 by default.
#[unsafe(no_mangle)]
pub(crate) static mut g_contiMainCup: u8 = 0;

/// The state pools (src/state_pool.c `RI_STATE`, which the save writes and loads), as a test
/// sets them: none by default.
#[unsafe(no_mangle)]
pub(crate) static mut RI_STATE: super::bindings::state_pool_c::StatePoolState =
    // SAFETY: an integers-only record: all 0 is its none.
    unsafe { std::mem::zeroed() };

/// The season ends of the state championships simulated (src/states.c `g_stateSeasons`), as a
/// test sets them: none by default.
#[unsafe(no_mangle)]
pub(crate) static mut g_stateSeasons: u16 = 0;

/// Last season's champion of each state (src/states.c `g_stateChampions`), as a test sets them:
/// none by default.
#[unsafe(no_mangle)]
pub(crate) static mut g_stateChampions: [u16; STATES] = [0; STATES];

/// The played ranking (src/states.c `g_stateRank0`), as a test sets it: none by default.
#[unsafe(no_mangle)]
pub(crate) static mut g_stateRank0: [u8; RANKING_LEN] = [0; RANKING_LEN];

/// A world's states (src/states.c's `g_stateChampions[13]`).
const STATES: usize = 13;

/// The stage titles the career club's division decided mid-season (src/world_playoff.c
/// `g_worldStageTitle`, which the save writes and loads), as a test sets them: none by default.
#[unsafe(no_mangle)]
pub(crate) static mut g_worldStageTitle: [super::bindings::world_playoff_c::WorldStageTitle;
    STAGE_TITLES] =
    // SAFETY: an integers-only record: all 0 is its none.
    unsafe { std::mem::zeroed() };

/// A world's Super Cups' state (src/world_supercup.c `g_worldSuperCup`, which the save writes and
/// loads), as a test sets it: none by default.
#[unsafe(no_mangle)]
pub(crate) static mut g_worldSuperCup: super::bindings::world_supercup_c::WorldSuperCupState =
    // SAFETY: an integers-only record: all 0 is its none.
    unsafe { std::mem::zeroed() };

/// A world's cups' summary (src/cup_record.c `g_cupRecord`, which the save writes and loads), as
/// a test sets it: none by default.
#[unsafe(no_mangle)]
pub(crate) static mut g_cupRecord: super::bindings::cup_record_c::CupRecordState =
    // SAFETY: an integers-only record: all 0 is its none.
    unsafe { std::mem::zeroed() };

/// The world's Super Cups' count and whether it has a level's cup while a test writes a save's
/// cups ([`super::cups_save`]: `World_SuperCups`, `World_CupD` answering them, their tables
/// unread), else none (the components' tests' answers).
pub(crate) static SAVED_CUPS: Mutex<Option<(i32, bool)>> = Mutex::new(None);

/// [`SAVED_CUPS`] now.
fn saved_cups() -> Option<(i32, bool)> {
    *SAVED_CUPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The stage titles a league holds (`g_worldStageTitle[3]`).
const STAGE_TITLES: usize = 3;

/// No state the career club plays (src/states.c's reset value).
pub(crate) const NO_STATE: u8 = 0xFF;

/// The state the career club plays (src/states.c `g_stateCup`): none, as a 96/97 career's
/// (the writer saves the state pools once it is one).
#[unsafe(no_mangle)]
pub(crate) static mut g_stateCup: u8 = NO_STATE;

/// A world's Super Cups (src/world_baked.c `World_SuperCups`): World 2026-27's while a test runs
/// upstream's ([`super::super_cup`]), else none.
///
/// # Safety
///
/// `count` is null or the caller's count.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn World_SuperCups(count: *mut i32) -> *const c_void {
    if let Some((cups, _)) = saved_cups() {
        if !count.is_null() {
            // SAFETY: the caller's count.
            unsafe { count.write(cups) };
        }
        return if cups > 0 {
            (&raw const SAVED_CUPS).cast()
        } else {
            std::ptr::null()
        };
    }
    // SAFETY: the caller's.
    unsafe { super::super_cup::world_super_cups(count) }
}

/// A world's Coppa Italia Serie D (src/world_baked.c `World_CupD`): World 2026-27's while a test
/// runs upstream's level cup ([`super::level_cup`]), else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_CupD() -> *const c_void {
    match saved_cups() {
        Some((_, true)) => (&raw const SAVED_CUPS).cast(),
        Some((_, false)) => std::ptr::null(),
        None => super::level_cup::world_cupd(),
    }
}

/// Upstream's worlds' tags, by their numbers (src/world.c `kTags`).
pub(crate) const WORLD_TAGS: [&CStr; 3] = [c"9697", c"2627", c"8485"];

/// A world's id by its tag (src/world.c `World_FromTag`): its number among upstream's worlds'
/// tags, none (-1) for another.
///
/// # Safety
///
/// `tag` a C string, or null.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn World_FromTag(tag: *const c_char) -> i32 {
    if tag.is_null() {
        return -1;
    }
    // SAFETY: the caller's C string.
    let tag = unsafe { CStr::from_ptr(tag) };
    WORLD_TAGS
        .iter()
        .position(|known| known.to_bytes() == tag.to_bytes())
        .and_then(|world| i32::try_from(world).ok())
        .unwrap_or(-1)
}

/// A world's tag by its id (src/world.c `World_TagOf`): World 1996-97's (0) tag, none for
/// another (the competition writer asks it of another world's pack only, of which there is none).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_TagOf(world: i32) -> *const c_char {
    if world == 0 {
        c"9697".as_ptr()
    } else {
        std::ptr::null()
    }
}

/// Another world's country a pack number names (src/world_packs.c `WorldPacks_Info`): none (0),
/// no other world installed.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPacks_Info(
    _number: i32,
    _world: *mut i32,
    _file: *mut *const c_char,
) -> i32 {
    0
}

/// A save's pack number given to another world's country (src/world_packs.c
/// `WorldPacks_UseAt`): none (0), no other world installed.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPacks_UseAt(
    _number: i32,
    _world: i32,
    _file: *const c_char,
) -> i32 {
    0
}

/// The match rules' bits a career keeps as a test sets them ([`WorldRules_CareerBits`]'s
/// answer): none by default.
pub(crate) static RULE_BITS: AtomicU32 = AtomicU32::new(0);

/// The last loaded career's match rules (`WorldRules_CareerLoaded`'s `have` and `bits`), none
/// since taken.
pub(crate) static LOADED_RULES: Mutex<Option<(i32, u32)>> = Mutex::new(None);

/// A world's match rules' bits a career keeps (src/world_rules.c `WorldRules_CareerBits`): the
/// test's ([`RULE_BITS`]).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_CareerBits() -> u32 {
    RULE_BITS.load(Ordering::Relaxed)
}

/// A loaded career's match rules (src/world_rules.c `WorldRules_CareerLoaded`): kept for the
/// test ([`LOADED_RULES`]), no setting changed.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_CareerLoaded(have: i32, bits: u32) {
    *LOADED_RULES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((have, bits));
}

/// A loaded career's finances (src/world_finance.c `WorldFinance_Loaded`): upstream's while
/// Europe 1984-85 is the world played, else none kept.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldFinance_Loaded() {
    // SAFETY: upstream's on its own state.
    super::stubs::world_8485(|| unsafe { finance::upstream_WorldFinance_Loaded() }, ());
}

/// A save without UEFA prizes (src/world_finance.c `UefaPrize_LoadedWithout`): upstream's while
/// Europe 1984-85 is the world played, else none kept.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaPrize_LoadedWithout() {
    // SAFETY: upstream's on its own state.
    super::stubs::world_8485(
        || unsafe { finance::upstream_UefaPrize_LoadedWithout() },
        (),
    );
}

/// A save without financial fair play (src/world_finance.c `Ffp_LoadedWithout`): upstream's
/// while Europe 1984-85 is the world played, else none kept.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ffp_LoadedWithout() {
    // SAFETY: upstream's on its own state.
    super::stubs::world_8485(|| unsafe { finance::upstream_Ffp_LoadedWithout() }, ());
}

/// A save without CPU replacements (src/cpu_repl.c `CpuRepl_LoadedWithout`): none kept.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CpuRepl_LoadedWithout() {}

/// A loaded squads of 30's list (src/squad_extras.c `SquadExtras_Changed`): none kept, but
/// upstream's while a test runs its call-ups (`ffi::b_team`).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_Changed() {
    if super::squad_extras::live() {
        super::squad_extras::changed();
    }
}

/// The mods' section of a career save (src/mod_hooks.c `ModHooks_CareerSaveSection`): none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_CareerSaveSection() -> *mut c_char {
    std::ptr::null_mut()
}

/// A loaded career's mods' section (src/mod_hooks.c `ModHooks_CareerLoadSection`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_CareerLoadSection(_json: *const c_char, _len: i32) {}

/// SDL's preferences path (`SDL_GetPrefPath`, which src/swos_io.c asks without a HOME): none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SDL_GetPrefPath(
    _org: *const c_char,
    _app: *const c_char,
) -> *mut c_char {
    std::ptr::null_mut()
}

/// SDL's last error (`SDL_GetError`): none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SDL_GetError() -> *const c_char {
    c"".as_ptr()
}

/// SDL's free (`SDL_free`): nothing of SDL's to free (its preferences path none).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SDL_free(_memory: *mut c_void) {}

/// A menu activated (src/menu_system.c `ActivateMenu`: the contest menu after the season's
/// end): the view's, nothing here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ActivateMenu(_menu: *mut u8) {}

/// The contest menu (src/menus.c `_contestMenu`, the view's): its address alone taken.
#[unsafe(no_mangle)]
pub(crate) static mut _contestMenu: [u8; 1] = [0];

/// A world's play-off titles into the season's record (src/world_playoff.c
/// `WorldPlayoff_RecordLines`): none in the oracle's worlds.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldPlayoff_RecordLines() {}
