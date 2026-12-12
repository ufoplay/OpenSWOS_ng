//! src/bteam.c, a world's B teams' call-ups (M8 #6d3), compiled with the functions the other
//! units call renamed `upstream_*` (the stubs of their names answer them: 1996-97's game, nobody
//! called up). A test runs upstream's `BTeam_Add`, `BTeam_ReturnMatch` and `BTeam_ReturnAll`
//! ([`call_up`], [`return_call_ups`]) in World 2026-27, the game a career's: the world's B teams
//! its `competitions/bteams.json` (read by upstream's own `load`, from the test's data folder),
//! its players' years its own (`DataJson_LoadTeamBorn`), the squads of 30 upstream's
//! ([`super::squad_extras`]), the career's globals set and read back.

use std::ffi::c_void;
use std::path::Path;
use std::sync::Mutex;

use super::bindings::bteam_c as b_team;
use super::{career, squad_extras, stubs};
use crate::b_team::{BTeamSetup, CallRaw, CalledUp};
use crate::squad_extras::SquadSetup;

/// A career's game type (`GAME_TYPE_CAREER`), a season's (`GAME_TYPE_SEASON`).
const CAREER: u16 = 4;

/// See [`CAREER`].
const SEASON: u16 = 3;

/// 1996-97's world (`WORLD_9697`): `BTeam_Born`'s cache moved off it.
const WORLD_9697: u32 = 0;

/// A team no test's (`BTeam_Born`'s cache moved off it).
const NO_TEAM: u16 = 0xFFFF;

/// No world read for (`B.world`'s start): the B teams' table read again.
const NO_WORLD: i32 = -1;

unsafe extern "C" {
    /// The address of `B` (the B teams' table; its first word the world read for).
    #[link_name = "oracle_static_bteam_B"]
    fn table() -> *mut c_void;
}

/// The players' years of birth a test gives: each team's.
static BORN: Mutex<Vec<(u16, Vec<u16>)>> = Mutex::new(Vec::new());

/// A team's players' years of birth (src/save_format_json.c `DataJson_LoadTeamBorn`): the test's
/// of team file `file`'s team `ordinal`, at most `max`, the rest 0, and how many; none (0, `born`
/// untouched) for a team of none.
///
/// # Safety
///
/// `born` holds `max` words.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn DataJson_LoadTeamBorn(
    file: i32,
    ordinal: i32,
    born: *mut u16,
    max: i32,
) -> i32 {
    let team = u16::from_be_bytes([
        u8::try_from(file).expect("a file"),
        u8::try_from(ordinal).expect("an ordinal"),
    ]);
    let Some(years) = BORN
        .lock()
        .expect("the years")
        .iter()
        .find(|(of, _)| *of == team)
        .map(|(_, years)| years.clone())
    else {
        return 0;
    };
    let max = usize::try_from(max).expect("a count");
    for at in 0..max {
        // SAFETY: the caller's room.
        unsafe { born.add(at).write(years.get(at).copied().unwrap_or(0)) };
    }
    i32::try_from(years.len().min(max)).expect("a few")
}

/// The call-ups set (their first `BTEAM_MAX`), the rest of the list 0.
pub(super) fn write_calls(calls: &[CallRaw]) {
    // SAFETY: a plain read of a global the lock's holder owns.
    let mut state = unsafe { b_team::g_bteam };
    state.n = 0;
    for entry in &mut state.call {
        (entry.kind, entry.index, entry.team, entry.name) = (0, 0, 0, [0; 23]);
    }
    for (entry, call) in state.call.iter_mut().zip(calls) {
        entry.kind = call.kind;
        entry.index = call.index;
        entry.team = call.team;
        entry.name = call.name.map(u8::cast_signed);
        state.n += 1;
    }
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { b_team::g_bteam = state };
}

/// The call-ups.
pub(super) fn read_calls() -> Vec<CallRaw> {
    // SAFETY: a plain read of a global the lock's holder owns.
    let state = unsafe { b_team::g_bteam };
    state
        .call
        .iter()
        .take(usize::from(state.n))
        .map(|entry| CallRaw {
            kind: entry.kind,
            index: entry.index,
            team: entry.team,
            name: entry.name.map(i8::cast_unsigned),
        })
        .collect()
}

/// The world's `bteams.json` in the data folder `folder` (upstream's `load` reads it there): its
/// bytes, none removed.
fn write_b_teams(folder: &Path, bytes: Option<&[u8]>) {
    // SAFETY: the stub's string, of the world `run` plays in, put back after.
    let tag = unsafe {
        let before = stubs::WORLD;
        stubs::WORLD = stubs::WORLD_2627;
        let tag = std::ffi::CStr::from_ptr(career::World_Tag());
        stubs::WORLD = before;
        tag
    }
    .to_string_lossy()
    .into_owned();
    let path = folder
        .join("data_json/worlds")
        .join(tag)
        .join("competitions/bteams.json");
    match bytes {
        Some(bytes) => {
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder made");
            std::fs::write(&path, bytes).expect("the B teams written");
        }
        None => {
            if path.exists() {
                std::fs::remove_file(&path).expect("the B teams removed");
            }
        }
    }
}

/// The world `setup` set: the squads of 30's, the years, the call-ups, the B teams' file in
/// `folder` (the table read again at the call).
fn prepare(setup: &BTeamSetup, folder: &Path) {
    let squads = SquadSetup {
        extras: setup.extras.clone(),
        holds: Vec::new(),
        used: setup.used.clone(),
    };
    squad_extras::prepare(&squads, (false, &setup.departed));
    BORN.lock().expect("the years").clone_from(&setup.born);
    write_calls(&setup.calls);
    write_b_teams(folder, setup.b_teams.as_deref());
    // SAFETY: the table's first word, an `int32_t`.
    unsafe { table().cast::<i32>().write(NO_WORLD) };
    super::engine::set_world(Some(setup.first_year));
}

/// The world set back: none of the test's.
fn finish() {
    squad_extras::reset();
    BORN.lock().expect("the years").clear();
    write_calls(&[]);
    // SAFETY: the table's first word, an `int32_t`.
    unsafe { table().cast::<i32>().write(NO_WORLD) };
    super::engine::set_world(None);
}

/// `call` of upstream's in World 2026-27, a career's game (a season's when `season`), the
/// career's teams read as a career's, the squads of 30 upstream's, the data folder `folder`:
/// its halt, if any.
fn run(season: bool, folder: &Path, call: impl FnOnce()) -> Result<(), u16> {
    // SAFETY: plain reads and writes of globals the lock's holder owns, put back after the call;
    // upstream's years' cache moved off any team of the test's.
    unsafe {
        let before = (stubs::WORLD, stubs::_gameType);
        stubs::WORLD = WORLD_9697;
        b_team::BTeam_Born(NO_TEAM, 0);
        stubs::WORLD = stubs::WORLD_2627;
        stubs::_gameType = if season { SEASON } else { CAREER };
        stubs::CAREER_TEAMS = true;
        *career::DATA_FOLDER.lock().expect("the data folder") = Some(folder.to_path_buf());
        squad_extras::set_live(true);
        let halt = super::halting(call);
        squad_extras::set_live(false);
        *career::DATA_FOLDER.lock().expect("the data folder") = None;
        stubs::CAREER_TEAMS = false;
        (stubs::WORLD, stubs::_gameType) = before;
        halt
    }
}

/// Upstream's `BTeam_Add(kind, index)` in the world `setup`, the data folder `folder`, a
/// career's game (a season's when `season`): its code, the call-ups and the departed list after;
/// or its halt.
pub(crate) fn call_up(
    setup: &BTeamSetup,
    folder: &Path,
    (kind, index): (i32, u16),
    season: bool,
) -> Result<CalledUp, u16> {
    prepare(setup, folder);
    let mut code = 0;
    // SAFETY: upstream's function on the career's globals and the world set.
    let halt = run(season, folder, || {
        code = unsafe { b_team::BTeam_Add(kind, index) }
    });
    let after = CalledUp {
        code,
        calls: read_calls(),
        departed: squad_extras::departed(),
    };
    finish();
    halt.map(|()| after)
}

/// Upstream's `BTeam_ReturnAll` (`all`) or `BTeam_ReturnMatch` in the world `setup`, the data
/// folder `folder`, a career's game: the call-ups and the departed list after (its code 0); or
/// its halt.
pub(crate) fn return_call_ups(
    setup: &BTeamSetup,
    folder: &Path,
    all: bool,
) -> Result<CalledUp, u16> {
    prepare(setup, folder);
    // SAFETY: upstream's functions on the career's globals and the world set.
    let halt = run(false, folder, || unsafe {
        if all {
            b_team::upstream_BTeam_ReturnAll();
        } else {
            b_team::upstream_BTeam_ReturnMatch();
        }
    });
    let after = CalledUp {
        code: 0,
        calls: read_calls(),
        departed: squad_extras::departed(),
    };
    finish();
    halt.map(|()| after)
}

/// Whether team `team`'s player `index` is called up (`BTeam_Holds`): upstream's.
pub(crate) fn holds(team: u16, index: u16) -> i32 {
    // SAFETY: upstream's function on its list.
    unsafe { b_team::upstream_BTeam_Holds(team, index) }
}

/// A player's call-up's kind (`BTeam_CalledKind`): upstream's.
///
/// # Safety
///
/// `player` holds a player's record.
pub(crate) unsafe fn called_kind(player: *const c_void) -> i32 {
    // SAFETY: the caller's.
    unsafe { b_team::upstream_BTeam_CalledKind(player.cast()) }
}
