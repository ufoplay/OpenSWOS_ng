//! src/squad_extras.c, a world's squads of 30 (M8 #6d1), compiled with its functions renamed
//! `upstream_*` (the stubs of their names answer the other units: 1996-97's game, none). A test
//! runs upstream's ([`apply`]) in World 2026-27, the game a career: the clubs' players past their
//! 16 its own (`DataJson_LoadTeamExtras`), the B team's call-ups its own (`BTeam_Holds`), the
//! computer clubs' replacements its own (`g_cpuRepl`), the career's globals set and read back.

use std::ffi::c_void;
use std::sync::Mutex;

use std::sync::atomic::{AtomicBool, Ordering};

use super::bindings::career_team_buffers_c as buffers;
use super::bindings::cpu_repl_c as replacements;
use super::bindings::squad_extras_c as squads;
use super::{career, stubs};
use crate::career::{CLUB_RECORD, ScalarValue};
use crate::squad_extras::{
    DepartedRaw, NAME_BYTES, PLACES, PLAYER_BYTES, Replaced, SquadAnswer, SquadCareer, SquadOp,
    SquadSetup,
};

/// A career's game type (`GAME_TYPE_CAREER`), a season's (`GAME_TYPE_SEASON`).
const CAREER: u16 = 4;

/// See [`CAREER`].
const SEASON: u16 = 3;

/// The bytes before a team record's first player (`PF_OFF`): what `SquadExtras_GetPlayer`
/// backs off.
const PLAYERS_AT: usize = 76;

/// The first departures' generation (`s_gen`'s start).
const FIRST_GENERATION: u32 = 1;

unsafe extern "C" {
    /// The address of `s_added` (`uint8_t`).
    #[link_name = "oracle_static_squad_extras_s_added"]
    fn added() -> *mut c_void;
    /// The address of `s_cache` (the clubs' blocks).
    #[link_name = "oracle_static_squad_extras_s_cache"]
    fn cache() -> *mut c_void;
    /// The size of `s_cache` in bytes.
    #[link_name = "oracle_static_size_squad_extras_s_cache"]
    fn cache_size() -> std::ffi::c_ulong;
    /// The address of `s_rr` (`uint8_t`).
    #[link_name = "oracle_static_squad_extras_s_rr"]
    fn next_block() -> *mut c_void;
    /// The address of `s_gen` (`uint32_t`).
    #[link_name = "oracle_static_squad_extras_s_gen"]
    fn generation() -> *mut c_void;
}

/// The clubs' players past their 16 while a test runs upstream's squads.
static EXTRAS: Mutex<Vec<(u16, Vec<[u8; PLAYER_BYTES]>)>> = Mutex::new(Vec::new());

/// The B team's call-ups while it does.
static HOLDS: Mutex<Vec<(u16, u16)>> = Mutex::new(Vec::new());

/// Whether upstream's squads answer the other units' calls (`SquadExtras_Player`,
/// `SquadExtras_Left`): while a test runs upstream's replacements.
static LIVE: AtomicBool = AtomicBool::new(false);

/// Whether upstream's squads answer the other units' calls.
pub(crate) fn live() -> bool {
    LIVE.load(Ordering::Relaxed)
}

/// The session's state and the departed list as upstream starts them: none kept, none gone, the
/// computer clubs' replacements none (the lock's start).
pub(crate) fn reset() {
    // SAFETY: plain writes to globals the lock's holder owns; the accessors give the statics'
    // addresses and sizes, of the types written.
    unsafe {
        cache()
            .cast::<u8>()
            .write_bytes(0, usize::try_from(cache_size()).expect("a static's size"));
        next_block().cast::<u8>().write(0);
        generation().cast::<u32>().write(FIRST_GENERATION);
        added().cast::<u8>().write(0);
        squads::g_sqx.n = 0;
        squads::g_sqx.ring = 0;
    }
    write_used(false, &[]);
    LIVE.store(false, Ordering::Relaxed);
    EXTRAS.lock().expect("the extras").clear();
    HOLDS.lock().expect("the call-ups").clear();
}

/// A club's players from place 17 on (src/save_format_json.c `DataJson_LoadTeamExtras`): the
/// test's of the club, at most `max`; none outside a test.
///
/// # Safety
///
/// `out` holds `max` records.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn DataJson_LoadTeamExtras(
    file: i32,
    ordinal: i32,
    out: *mut c_void,
    max: i32,
) -> i32 {
    let (Ok(file), Ok(ordinal)) = (u8::try_from(file), u8::try_from(ordinal)) else {
        return 0;
    };
    let team = u16::from_be_bytes([file, ordinal]);
    let extras = EXTRAS.lock().expect("the extras");
    let Some((_, players)) = extras.iter().find(|(number, _)| *number == team) else {
        return 0;
    };
    let count = players.len().min(usize::try_from(max).unwrap_or(0));
    for (at, player) in players.iter().take(count).enumerate() {
        // SAFETY: the caller's buffer holds `max` records.
        unsafe {
            out.cast::<u8>()
                .add(at * PLAYER_BYTES)
                .copy_from_nonoverlapping(player.as_ptr(), PLAYER_BYTES);
        }
    }
    i32::try_from(count).expect("a few players")
}

/// Whether team `team`'s player `index` is called up from a B team (src/bteam.c `BTeam_Holds`):
/// upstream's while a test runs its call-ups, else the test's call-ups; none outside a test.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn BTeam_Holds(team: u16, index: u16) -> i32 {
    if live() {
        return super::b_team::holds(team, index);
    }
    i32::from(HOLDS.lock().expect("the call-ups").contains(&(team, index)))
}

/// Team `team`'s players past its 16 (src/squad_extras.c `SquadExtras_Count`): upstream's while
/// a test runs its call-ups; none else.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SquadExtras_Count(team: u16) -> i32 {
    if live() {
        // SAFETY: upstream's squads set.
        unsafe { squads::upstream_SquadExtras_Count(team) }
    } else {
        0
    }
}

/// The departures changed (src/squad_extras.c `SquadExtras_Changed`): upstream's.
pub(crate) fn changed() {
    // SAFETY: upstream's squads set.
    unsafe { squads::upstream_SquadExtras_Changed() };
}

/// Whether the club's player `player` is one of its own players past its 16
/// (`SquadExtras_IsOwnExtra`): upstream's.
///
/// # Safety
///
/// `player` holds a player's record.
pub(crate) unsafe fn is_own_extra(player: *const c_void) -> i32 {
    // SAFETY: the caller's.
    unsafe { squads::upstream_SquadExtras_IsOwnExtra(player.cast()) }
}

/// The club's player of record `slot` leaving it (`SquadExtras_OwnLeaving`): upstream's.
pub(crate) fn own_leaving(slot: u16) {
    // SAFETY: upstream's squads set.
    unsafe { squads::upstream_SquadExtras_OwnLeaving(slot) };
}

/// Whether upstream's squads answer the other units' calls set.
pub(crate) fn set_live(live: bool) {
    LIVE.store(live, Ordering::Relaxed);
}

/// The world's squads `setup` set, upstream's state as it starts but FROM SQUAD `from_squad`
/// and the departed list `departed`.
pub(crate) fn prepare(setup: &SquadSetup, (from_squad, departed): (bool, &DepartedRaw)) {
    reset();
    EXTRAS.lock().expect("the extras").clone_from(&setup.extras);
    HOLDS.lock().expect("the call-ups").clone_from(&setup.holds);
    write_used(from_squad, &setup.used);
    write_departed(departed);
}

/// The departed list.
pub(crate) fn departed() -> DepartedRaw {
    read_departed()
}

/// Team `team`'s player `index` past its 16, named `name`, gone from it (src/squad_extras.c
/// `SquadExtras_Left`): upstream's while a test runs its replacements; nothing else.
///
/// # Safety
///
/// `name` holds a player's name.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn SquadExtras_Left(team: u16, index: u16, name: *const i8) {
    if live() {
        // SAFETY: the caller's name, upstream's squads set.
        unsafe { squads::upstream_SquadExtras_Left(team, index, name) };
    }
}

/// Team `team`'s player `index` past its 16 (src/squad_extras.c `SquadExtras_Player`):
/// upstream's while a test runs its replacements; none else (no world's own players past them).
pub(crate) fn player(team: u16, index: u16) -> *mut c_void {
    if live() {
        // SAFETY: upstream's squads set.
        unsafe { squads::upstream_SquadExtras_Player(team, index).cast() }
    } else {
        std::ptr::null_mut()
    }
}

/// A mod's setting (src/mod_api.c `ModApi_Setting`): none set, its fallback.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModApi_Setting(
    _slug: *const std::ffi::c_char,
    _key: *const std::ffi::c_char,
    fallback: *const std::ffi::c_char,
) -> *const std::ffi::c_char {
    fallback
}

/// The record at `player`, none for `NULL`.
///
/// # Safety
///
/// `player` is `NULL` or holds a record.
unsafe fn record(player: *const u8) -> Option<[u8; PLAYER_BYTES]> {
    // SAFETY: the caller's.
    (!player.is_null()).then(|| unsafe { player.cast::<[u8; PLAYER_BYTES]>().read_unaligned() })
}

/// The name's bytes as upstream's `int8_t` field.
fn name(bytes: &[u8; NAME_BYTES]) -> [i8; NAME_BYTES] {
    bytes.map(u8::cast_signed)
}

/// The career's globals the unit reads and writes set.
fn write_career(career: &SquadCareer) -> Result<(), String> {
    let SquadCareer {
        national,
        club_team,
        current_team,
        players,
        club,
        current,
        line_up,
        positions,
    } = career;
    career::set(&[
        (
            "is_national_selector".to_owned(),
            ScalarValue::Number(i64::from(*national)),
        ),
        (
            "sel_team_number".to_owned(),
            ScalarValue::Number(i64::from(*club_team)),
        ),
        (
            "current_team_number".to_owned(),
            ScalarValue::Number(i64::from(*current_team)),
        ),
        (
            "career_num_players".to_owned(),
            ScalarValue::Number(i64::from(*players)),
        ),
        (
            "current_match_players".to_owned(),
            ScalarValue::Bytes(line_up.to_vec()),
        ),
        (
            "player_positions".to_owned(),
            ScalarValue::Bytes(positions.to_vec()),
        ),
    ])?;
    // SAFETY: plain writes to the career's buffers, of the club's record's bytes.
    unsafe {
        (&raw mut buffers::_careerTeam)
            .cast::<u8>()
            .copy_from_nonoverlapping(club.as_ptr(), CLUB_RECORD);
        (&raw mut buffers::_currentTeam)
            .cast::<u8>()
            .copy_from_nonoverlapping(current.as_ptr(), CLUB_RECORD);
    }
    Ok(())
}

/// The career's globals the unit reads and writes.
fn read_career() -> SquadCareer {
    let values = career::get();
    let number = |field: &str| {
        values
            .iter()
            .find_map(|(name, value)| match value {
                ScalarValue::Number(number) if name == field => u16::try_from(*number).ok(),
                ScalarValue::Number(_) | ScalarValue::Bytes(_) | ScalarValue::Words(_) => None,
            })
            .unwrap_or_else(|| panic!("the career's {field}"))
    };
    let places = |field: &str| -> [u8; PLACES] {
        values
            .iter()
            .find_map(|(name, value)| match value {
                ScalarValue::Bytes(bytes) if name == field => bytes.get(..PLACES)?.try_into().ok(),
                ScalarValue::Number(_) | ScalarValue::Bytes(_) | ScalarValue::Words(_) => None,
            })
            .unwrap_or_else(|| panic!("the career's {field}"))
    };
    let mut club = Box::new([0; CLUB_RECORD]);
    let mut current = Box::new([0; CLUB_RECORD]);
    // SAFETY: plain reads of the career's buffers, of the club's record's bytes.
    unsafe {
        club.as_mut_ptr()
            .copy_from_nonoverlapping((&raw const buffers::_careerTeam).cast::<u8>(), CLUB_RECORD);
        current
            .as_mut_ptr()
            .copy_from_nonoverlapping((&raw const buffers::_currentTeam).cast::<u8>(), CLUB_RECORD);
    }
    SquadCareer {
        national: number("is_national_selector"),
        club_team: number("sel_team_number"),
        current_team: number("current_team_number"),
        players: number("career_num_players"),
        club,
        current,
        line_up: places("current_match_players"),
        positions: places("player_positions"),
    }
}

/// The departed list set (its first 256).
pub(super) fn write_departed(departed: &DepartedRaw) {
    // SAFETY: a plain read of a global the lock's holder owns.
    let mut sqx = unsafe { squads::g_sqx };
    sqx.ring = departed.ring;
    sqx.n = 0;
    for (entry, &(team, index, ref text)) in sqx.left.iter_mut().zip(&departed.left) {
        entry.team = team;
        entry.index = index;
        entry.name = name(text);
        sqx.n += 1;
    }
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { squads::g_sqx = sqx };
}

/// The departed list.
pub(super) fn read_departed() -> DepartedRaw {
    // SAFETY: a plain read of a global the lock's holder owns.
    let sqx = unsafe { squads::g_sqx };
    DepartedRaw {
        ring: sqx.ring,
        left: sqx
            .left
            .iter()
            .take(usize::from(sqx.n))
            .map(|entry| (entry.team, entry.index, entry.name.map(i8::cast_unsigned)))
            .collect(),
    }
}

/// The computer clubs' replacements set: FROM SQUAD or not, the players used (the first
/// `CPU_REPL_CLUBS`).
pub(super) fn write_used(from_squad: bool, used: &[(u16, u16)]) {
    // SAFETY: a plain read of a global the lock's holder owns.
    let mut state = unsafe { replacements::g_cpuRepl };
    state.fromSquad = u8::from(from_squad);
    state.n = 0;
    for entry in &mut state.used {
        (entry.team, entry.mask) = (0, 0);
    }
    for (entry, &(team, mask)) in state.used.iter_mut().zip(used) {
        (entry.team, entry.mask) = (team, mask);
        state.n += 1;
    }
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { replacements::g_cpuRepl = state };
}

/// The computer clubs' replacements' players used.
pub(super) fn read_used() -> Vec<(u16, u16)> {
    // SAFETY: a plain read of a global the lock's holder owns.
    let state = unsafe { replacements::g_cpuRepl };
    state
        .used
        .iter()
        .take(usize::from(state.n))
        .map(|entry| (entry.team, entry.mask))
        .collect()
}

/// Upstream's `op`.
///
/// # Safety
///
/// The world, the career and the departed list are set.
unsafe fn call(op: &SquadOp) -> SquadAnswer {
    // SAFETY: the caller's; the records the calls give are read where they point.
    unsafe {
        match op {
            SquadOp::On => SquadAnswer::Number(squads::upstream_SquadExtras_On()),
            SquadOp::Reset => {
                squads::upstream_SquadExtras_Reset();
                SquadAnswer::None
            }
            SquadOp::Changed => {
                squads::upstream_SquadExtras_Changed();
                SquadAnswer::None
            }
            SquadOp::ClubLoaded => {
                squads::upstream_SquadExtras_ClubLoaded();
                SquadAnswer::None
            }
            SquadOp::TakeAdded => SquadAnswer::Number(squads::upstream_SquadExtras_TakeAdded()),
            &SquadOp::IsOwnExtra(slot) => {
                let player = (&raw const buffers::_careerTeam)
                    .cast::<u8>()
                    .add(PLAYERS_AT + usize::from(slot) * PLAYER_BYTES);
                SquadAnswer::Number(squads::upstream_SquadExtras_IsOwnExtra(player.cast()))
            }
            &SquadOp::Count(team) => SquadAnswer::Number(squads::upstream_SquadExtras_Count(team)),
            &SquadOp::Player(team, index) => SquadAnswer::Record(record(
                squads::upstream_SquadExtras_Player(team, index)
                    .cast::<u8>()
                    .cast_const(),
            )),
            &SquadOp::GetPlayer(team, index) => {
                let player = squads::upstream_SquadExtras_GetPlayer(team, index);
                SquadAnswer::Record(record(if player.is_null() {
                    player
                } else {
                    player.add(PLAYERS_AT)
                }))
            }
            &SquadOp::Nth(team, n) => {
                SquadAnswer::Number(squads::upstream_SquadExtras_Nth(team, n))
            }
            &SquadOp::BenchPlayer(team, n) => {
                let mut index = 0;
                let player = squads::upstream_SquadExtras_BenchPlayer(team, n, &raw mut index);
                SquadAnswer::Bench(record(player.cast::<u8>().cast_const()).map(|p| (index, p)))
            }
            &SquadOp::BenchRecord(team, index) => SquadAnswer::Record(record(
                squads::upstream_SquadExtras_BenchRecord(team, index)
                    .cast::<u8>()
                    .cast_const(),
            )),
            &SquadOp::Write(team, index, at, value) => {
                let player = squads::upstream_SquadExtras_BenchRecord(team, index).cast::<u8>();
                if !player.is_null() {
                    player.add(usize::from(at) % PLAYER_BYTES).write(value);
                }
                SquadAnswer::Record(record(player.cast_const()))
            }
            &SquadOp::MarketPick(team, pick) => SquadAnswer::Number(i32::from(
                squads::upstream_SquadExtras_MarketPick(team, pick),
            )),
            SquadOp::Left(team, index, text) => {
                let text = name(text);
                squads::upstream_SquadExtras_Left(*team, *index, text.as_ptr());
                SquadAnswer::None
            }
            &SquadOp::OwnLeaving(slot) => {
                squads::upstream_SquadExtras_OwnLeaving(slot);
                SquadAnswer::None
            }
            SquadOp::JobChange => {
                squads::upstream_SquadExtras_JobChange();
                SquadAnswer::None
            }
            SquadOp::Bought(team, index, text) => {
                let text = name(text);
                SquadAnswer::Number(squads::upstream_SquadExtras_Bought(
                    *team,
                    *index,
                    text.as_ptr(),
                ))
            }
        }
    }
}

/// See [`crate::Oracle::squad_extras`].
pub(crate) fn apply(
    setup: &SquadSetup,
    (career, departed): (&SquadCareer, &DepartedRaw),
    ops: &[SquadOp],
) -> (Vec<SquadAnswer>, SquadCareer, DepartedRaw) {
    reset();
    EXTRAS.lock().expect("the extras").clone_from(&setup.extras);
    HOLDS.lock().expect("the call-ups").clone_from(&setup.holds);
    write_used(false, &setup.used);
    write_departed(departed);
    write_career(career).expect("the career's globals");
    // SAFETY: plain reads and writes of globals the lock's holder owns, put back after the calls.
    let (world, game) = unsafe {
        let before = (stubs::WORLD, stubs::_gameType);
        stubs::WORLD = stubs::WORLD_2627;
        stubs::_gameType = CAREER;
        before
    };
    // SAFETY: the world, the career and the departed list just set.
    let answers = ops.iter().map(|op| unsafe { call(op) }).collect();
    let after = (read_career(), read_departed());
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        stubs::WORLD = world;
        stubs::_gameType = game;
    }
    reset();
    (answers, after.0, after.1)
}

/// See [`crate::Oracle::replace_sold`].
pub(crate) fn replace_sold(
    setup: &SquadSetup,
    (from_squad, departed): (bool, &DepartedRaw),
    (team, slot): (u16, u16),
    season: bool,
) -> Result<Replaced, u16> {
    prepare(setup, (from_squad, departed));
    let mut replaced = 0;
    // SAFETY: plain reads and writes of globals the lock's holder owns, put back after the call;
    // upstream's function on the career's globals and the squads just set.
    let halt = unsafe {
        let before = (stubs::WORLD, stubs::_gameType);
        stubs::WORLD = stubs::WORLD_2627;
        stubs::_gameType = if season { SEASON } else { CAREER };
        stubs::CAREER_TEAMS = true;
        set_live(true);
        let halt =
            super::halting(|| replaced = replacements::upstream_CpuRepl_AfterSale(team, slot));
        set_live(false);
        stubs::CAREER_TEAMS = false;
        (stubs::WORLD, stubs::_gameType) = before;
        halt
    };
    let after = Replaced {
        replaced: replaced != 0,
        used: read_used(),
        departed: read_departed(),
    };
    reset();
    halt.map(|()| after)
}
