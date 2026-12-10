//! src/ic2026.c, a world's first season's cup (M8 #6e2), and src/season_extra.c, a season's lines
//! past the record's four, compiled with their functions and the cup's state renamed
//! `upstream_*` (the stubs of their names answer the other units: none kept). A test runs
//! upstream's ([`apply`]) in World 2026-27, the career around it the test's; the cup's calls into
//! the career's slots are recorded as the level cup's ([`super::level_cup`]), its lines reach
//! upstream's season_extra.c.

use std::ffi::{CString, c_char, c_void};

use super::bindings::diy_competition_c as diy;
use super::bindings::ic2026_c as ic;
use super::bindings::season_extra_c as extra;
use super::bindings::swos_data_typed_stubs_c as typed;
use super::bindings::world_cups_c as cups;
use super::level_cup;
use super::stubs;
use crate::first_season_cup::{
    EXTRA_LINES, EXTRA_SEASONS, ExtraLineRaw, Ic2026Answer, Ic2026Op, Ic2026Raw, Ic2026Setup,
};
use crate::level_cup::PlayOffsSlot;

unsafe extern "C" {
    /// The address of `s_rec` (`CompetitionCup`).
    #[link_name = "oracle_static_ic2026_s_rec"]
    pub(super) fn tie_record() -> *mut c_void;
    /// The address of `s_extra` (`SeasonExtraLine[CAREER_MAX_SEASONS][SEASON_EXTRA_LINES]`).
    #[link_name = "oracle_static_season_extra_s_extra"]
    fn season_lines() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_season_extra_s_extra"]
    fn season_lines_size() -> usize;
}

/// A club's career game (`_gameType` 4).
const CAREER_GAME: u16 = 4;

/// A line's name's bytes (`SEASON_EXTRA_NAME`).
const NAME_LEN: usize = 32;

/// A line's bytes: its name, its code, its frozen flag.
const LINE_LEN: usize = NAME_LEN + 2;

/// The seasons' lines read.
pub(super) fn read_lines() -> Vec<[ExtraLineRaw; EXTRA_LINES]> {
    // SAFETY: the accessors give the static's address and size, checked; plain reads of a
    // global the lock's holder owns.
    unsafe {
        assert_eq!(
            season_lines_size(),
            EXTRA_SEASONS * EXTRA_LINES * LINE_LEN,
            "the seasons' lines"
        );
        let bytes = std::slice::from_raw_parts(
            season_lines().cast::<u8>(),
            EXTRA_SEASONS * EXTRA_LINES * LINE_LEN,
        );
        let (lines, _) = bytes.as_chunks::<LINE_LEN>();
        let (seasons, _) = lines.as_chunks::<EXTRA_LINES>();
        seasons
            .iter()
            .map(|season| season.each_ref().map(line_of))
            .collect()
    }
}

/// A line read from its bytes.
fn line_of(bytes: &[u8; LINE_LEN]) -> ExtraLineRaw {
    let (name, [code, frozen]) = bytes.split_at(NAME_LEN) else {
        unreachable!("a line's name, code and flag");
    };
    ExtraLineRaw {
        name: name
            .split(|&byte| byte == 0)
            .next()
            .unwrap_or_default()
            .to_vec(),
        code: code.cast_signed(),
        frozen: *frozen,
    }
}

/// The cup's state read.
pub(super) fn read_state() -> Ic2026Raw {
    // SAFETY: a plain read of a global the lock's holder owns.
    let state = unsafe { ic::upstream_g_ic2026 };
    Ic2026Raw {
        stage: state.stage,
        built: state.built,
        lines_done: state.linesDone,
        season: state.season,
        teams: [state.teamA, state.teamB],
        winners: state.winner,
        week: state.week,
    }
}

/// The cup's state written.
pub(super) fn write_state(raw: &Ic2026Raw) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe {
        let state = &raw mut ic::upstream_g_ic2026;
        let state = &mut *state;
        state.stage = raw.stage;
        state.built = raw.built;
        state.linesDone = raw.lines_done;
        state.season = raw.season;
        [state.teamA, state.teamB] = raw.teams;
        state.winner = raw.winners;
        state.week = raw.week;
    }
}

/// A name as a C string, cut at its first zero byte.
fn c_name(name: &[u8]) -> CString {
    let name = name.split(|&byte| byte == 0).next().unwrap_or_default();
    CString::new(name).expect("no zero byte")
}

/// Upstream's `op`.
///
/// # Safety
///
/// The career is set.
unsafe fn call(op: &Ic2026Op) -> (i32, Option<ExtraLineRaw>) {
    // SAFETY: the caller's; the names live through their calls.
    unsafe {
        let number = match op {
            Ic2026Op::Reset => {
                ic::upstream_Ic2026_Reset();
                0
            }
            &Ic2026Op::Step(week) => {
                ic::upstream_Ic2026_Step(week);
                0
            }
            &Ic2026Op::TieDecided(team1, team2, second_won) => {
                ic::upstream_Ic2026_TieDecided(team1, team2, second_won);
                0
            }
            Ic2026Op::InSlot4 => ic::upstream_Ic2026_InSlot4(),
            Ic2026Op::RestoreSlot => {
                ic::upstream_Ic2026_RestoreSlot();
                0
            }
            &Ic2026Op::RoundStringIndex(comp_id) => ic::upstream_Ic2026_RoundStringIndex(comp_id),
            Ic2026Op::Winner => i32::from(ic::upstream_Ic2026_Winner()),
            Ic2026Op::Load(raw) => {
                write_state(raw);
                0
            }
            Ic2026Op::ExtraReset => {
                extra::upstream_SeasonExtra_Reset();
                0
            }
            &Ic2026Op::ExtraClear(season) => {
                extra::upstream_SeasonExtra_Clear(season);
                0
            }
            Ic2026Op::ExtraHas(season, name) => {
                let name = c_name(name);
                extra::upstream_SeasonExtra_Has(*season, name.as_ptr().cast::<c_char>())
            }
            Ic2026Op::ExtraAdd(season, name, code) => {
                let name = c_name(name);
                extra::upstream_SeasonExtra_Add(*season, name.as_ptr().cast::<c_char>(), *code)
            }
            Ic2026Op::ExtraFreeze(season, name, code) => {
                let name = c_name(name);
                extra::upstream_SeasonExtra_Freeze(*season, name.as_ptr().cast::<c_char>(), *code)
            }
            &Ic2026Op::ExtraCount(season) => extra::upstream_SeasonExtra_Count(season),
            &Ic2026Op::ExtraGet(season, index) => {
                let line = extra::upstream_SeasonExtra_Get(season, index).cast::<u8>();
                if line.is_null() {
                    return (0, None);
                }
                return (1, Some(line_of(&line.cast::<[u8; LINE_LEN]>().read())));
            }
        };
        (number, None)
    }
}

/// See [`crate::Oracle::first_season_cup`].
pub(crate) fn apply(setup: &Ic2026Setup, op: &Ic2026Op) -> Ic2026Answer {
    level_cup::start(setup.slot == PlayOffsSlot::GivingWay, setup.season_row);
    // SAFETY: the oracle's lock is held by the caller (`Oracle`); plain writes and reads of
    // globals it owns, each put back; the records are the cup's.
    unsafe {
        let before = (
            stubs::WORLD,
            stubs::_gameType,
            stubs::_isNationalSelector,
            cups::g_worldCups.seasons,
            stubs::_selTeamNumber,
        );
        stubs::WORLD = stubs::WORLD_2627;
        stubs::_gameType = if setup.career_game { CAREER_GAME } else { 0 };
        stubs::_isNationalSelector = u16::from(setup.national_selector);
        cups::g_worldCups.seasons = setup.seasons;
        stubs::_selTeamNumber = setup.club;
        typed::_diyCompetitionPtr = match setup.slot {
            PlayOffsSlot::Empty => std::ptr::null_mut(),
            PlayOffsSlot::Own => tie_record().cast(),
            PlayOffsSlot::GivingWay | PlayOffsSlot::Held => level_cup::scratch(),
        };
        let contest = &raw mut diy::_diyCompetitionStart;
        (*contest).base.field_2E = setup.comp_id;
        let (number, line) = call(op);
        let restored = (*op == Ic2026Op::RestoreSlot
            && typed::_diyCompetitionPtr == tie_record().cast())
        .then(|| level_cup::read_record(tie_record().cast_const().cast()));
        let (set, retired) = level_cup::finish();
        typed::_diyCompetitionPtr = std::ptr::null_mut();
        (
            stubs::WORLD,
            stubs::_gameType,
            stubs::_isNationalSelector,
            cups::g_worldCups.seasons,
            stubs::_selTeamNumber,
        ) = before;
        Ic2026Answer {
            number,
            line,
            set,
            retired,
            restored,
            state: read_state(),
            lines: read_lines(),
        }
    }
}
