//! The career club's contest in the career's slot 4 (M8 #6i8): its record built (the static
//! `make_record`) or restored (`WorldPlayoff_RestoreSlot`) over the globals a test writes, read
//! back from the static `s_rec`; the league's end (`WorldPlayoff_CareerLeagueEnded`) over a
//! division's competition, the career's slot calls recorded by the level cup's stubs (renamed
//! for this unit too). M8 #6i9: a contest of groups set into the European cups' slot (the
//! qualifying ties' stub's call recorded, the static `s_groups` read), a loaded career's
//! (`WorldPlayoff_GroupsRecord`). The globals put back after.

use std::ffi::{CStr, c_char, c_void};

use super::super::bindings::career_status_flags_c as flags;
use super::super::bindings::competition_data_c as data;
use super::super::bindings::conti_season_c as glue;
use super::super::bindings::diy_competition_c as diy;
use super::super::bindings::league_playoffs_c as playoffs;
use super::super::bindings::swos_data_typed_stubs_c as typed;
use super::super::bindings::world_cups_c as cups;
use super::super::bindings::world_data_c::CompetitionCup;
use super::super::bindings::world_playoff_c as playoff;
use super::super::conti_season::record_bytes;
use super::super::{league_playoffs, level_cup, play, stubs, uefa_qual};
use super::hooks::{read_state, write_state};
use super::{
    EARLY_CUP_WINNER, EARLY_SEASONS, NAME_ROOM, SHORT_ROOM, contest_name, contest_short, early_of,
    placement_name, text_at, tie_name, write_text, zero,
};
use crate::conti_season::RecordBytes;
use crate::uefa_qual::QualSelected;
use crate::world_playoff_slot::{
    CLUBS, GroupsAfter, HeldNames, LeagueEndAfter, LeagueEndSetup, SlotAfter, SlotRecord, SlotSetup,
};

unsafe extern "C" {
    /// The address of `make_record` (`static void make_record(void)`).
    #[link_name = "oracle_static_world_playoff_make_record"]
    fn make_record_address() -> *mut c_void;
    /// The address of `s_rec` (`static CompetitionCup`).
    #[link_name = "oracle_static_world_playoff_s_rec"]
    fn record_address() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_playoff_s_rec"]
    fn record_size() -> usize;
    /// The address of `s_groups` (`static CompetitionTournament`).
    #[link_name = "oracle_static_world_playoff_s_groups"]
    fn groups_address() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_playoff_s_groups"]
    fn groups_size() -> usize;
}

/// The European cups' slot's index of a contest of groups (`GROUPS_INDEX`).
const GROUPS_INDEX: u16 = 9;

/// `s_groups` read.
///
/// # Safety
///
/// The lock's holder owns the unit's statics; its names null or C strings.
unsafe fn read_groups() -> RecordBytes {
    // SAFETY: the caller's: a tournament's record.
    unsafe { record_bytes(groups_address().cast()) }
}

/// The career club's contest's record's address (`s_rec`).
pub(in crate::ffi) fn contest_record() -> *mut u8 {
    // SAFETY: the accessor returns the static's address.
    unsafe { record_address() }.cast()
}

/// Another contest's record slot 4 holds (its address only compared).
static mut ANOTHER: [u8; 64] = [0; 64];

/// The play-offs' slot (`Career_SetCurrentCompetitionSlot`'s).
const PLAY_OFFS_SLOT: u16 = 4;

/// A calendar entry's byte of its sort key (`TeamSelectionKeyCacheEntry.sortKey`).
const SORT_KEY_AT: usize = 1;

/// The names held: `s_tieName`, `s_pName`, `s_kName`, `s_kShort`.
///
/// # Safety
///
/// The lock's holder owns the unit's statics.
unsafe fn names() -> HeldNames {
    // SAFETY: the caller's; each static's room.
    unsafe {
        [
            text_at(tie_name(), NAME_ROOM),
            text_at(placement_name(), NAME_ROOM),
            text_at(contest_name(), NAME_ROOM),
            text_at(contest_short(), SHORT_ROOM),
        ]
    }
}

/// `names` written as the names held.
///
/// # Safety
///
/// The lock's holder owns the unit's statics.
unsafe fn set_names(names: &HeldNames) {
    let [tie, placement, contest, short] = names;
    // SAFETY: the caller's; each within its static's room.
    unsafe {
        write_text(tie_name(), NAME_ROOM, tie);
        write_text(placement_name(), NAME_ROOM, placement);
        write_text(contest_name(), NAME_ROOM, contest);
        write_text(contest_short(), SHORT_ROOM, short);
    }
}

/// `s_rec` read.
///
/// # Safety
///
/// The lock's holder owns the unit's statics; its names null or C strings.
unsafe fn read_record() -> SlotRecord {
    // SAFETY: the caller's; a plain read of the static.
    let record = unsafe { record_address().cast::<CompetitionCup>().read_unaligned() };
    let header = record.header;
    let comp = header.comp;
    let name = |text: *mut c_char| {
        if text.is_null() {
            Vec::new()
        } else {
            // SAFETY: the caller's: a C string.
            unsafe { CStr::from_ptr(text) }.to_bytes().to_vec()
        }
    };
    let names = record.name;
    let list = record.teamSeedList;
    SlotRecord {
        comp_id: comp.compId,
        kind: comp.type_,
        team_number: comp.teamNumber,
        weeks: [comp.beginMonth, comp.endMonth],
        flags: [
            comp.reserved1,
            comp.isPlayoff,
            comp.reserved2,
            comp.seedReorderFlag,
        ],
        rounds_override: header.numRoundsOverride,
        teams: header.teams,
        away_goals: header.awayGoalsMode,
        substitutes: header.subsAndPointsForWin,
        round_string_base: header.roundStringBase,
        round_rules: record.roundRuleFlags,
        names: [name(names[0]), name(names[1])],
        clubs: std::array::from_fn::<_, CLUBS, _>(|at| {
            u16::from_be_bytes([list[at].countryNumber, list[at].teamOrdinal])
        }),
    }
}

/// `s_rec` zeroed.
///
/// # Safety
///
/// The lock's holder owns the unit's statics.
unsafe fn zero_record() {
    // SAFETY: the caller's; the statics' bytes, integers and pointers, zero valid for each.
    unsafe {
        std::ptr::write_bytes(record_address().cast::<u8>(), 0, record_size());
        std::ptr::write_bytes(groups_address().cast::<u8>(), 0, groups_size());
    }
}

/// The globals the record reads that a test sets, held to be put back.
struct Held {
    world: u32,
    tables: bool,
    file: u8,
    ordinal: u8,
    pointers: (*mut u8, *mut u32),
    header: (i8, i8, i8),
    names: HeldNames,
}

/// `setup` written (the state zero first), the globals it sets held.
///
/// # Safety
///
/// The lock's holder owns the globals.
unsafe fn set_up(setup: &SlotSetup) -> Held {
    // SAFETY: the caller's: plain reads and writes.
    unsafe {
        let held = Held {
            world: stubs::WORLD,
            tables: stubs::WORLD_2627_TABLES,
            file: diy::_careerTeam.team.countryNumber,
            ordinal: diy::_careerTeam.team.teamOrdinal,
            pointers: (typed::_diyCompetitionPtr, typed::_diyCompetitionTablePtr),
            header: (
                data::_div1Playoffs.comp.beginMonth,
                data::_div1Playoffs.comp.endMonth,
                data::_div1Playoffs.subsAndMaxSubs,
            ),
            names: names(),
        };
        stubs::WORLD = stubs::WORLD_2627;
        stubs::WORLD_2627_TABLES = true;
        diy::_careerTeam.team.countryNumber = setup.club_file;
        (
            data::_div1Playoffs.comp.beginMonth,
            data::_div1Playoffs.comp.endMonth,
            data::_div1Playoffs.subsAndMaxSubs,
        ) = setup.header;
        typed::_diyCompetitionPtr = std::ptr::null_mut();
        typed::_diyCompetitionTablePtr = std::ptr::null_mut();
        set_names(&setup.names);
        zero();
        zero_record();
        write_state(
            (&raw mut playoff::upstream_g_worldPlayoff)
                .as_mut()
                .expect("a global"),
            &setup.state,
        );
        held
    }
}

/// `held` put back, the state and the record zero.
///
/// # Safety
///
/// The lock's holder owns the globals.
unsafe fn put_back(held: Held) {
    // SAFETY: the caller's: plain writes.
    unsafe {
        set_names(&held.names);
        zero();
        zero_record();
        stubs::WORLD = held.world;
        stubs::WORLD_2627_TABLES = held.tables;
        diy::_careerTeam.team.countryNumber = held.file;
        diy::_careerTeam.team.teamOrdinal = held.ordinal;
        (typed::_diyCompetitionPtr, typed::_diyCompetitionTablePtr) = held.pointers;
        (
            data::_div1Playoffs.comp.beginMonth,
            data::_div1Playoffs.comp.endMonth,
            data::_div1Playoffs.subsAndMaxSubs,
        ) = held.header;
    }
}

/// See [`crate::Oracle::world_playoff_slot_record`].
pub(crate) fn record(setup: &SlotSetup, restore: bool) -> SlotAfter {
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's functions on them, `make_record` through its address with its signature; the
    // record's names the unit's strings, read before they are put back.
    unsafe {
        let held = set_up(setup);
        if restore {
            playoff::upstream_WorldPlayoff_RestoreSlot();
        } else {
            let make: unsafe extern "C" fn() = std::mem::transmute(make_record_address());
            make();
        }
        let after = SlotAfter {
            record: read_record(),
            names: names(),
            in_slot: (
                typed::_diyCompetitionPtr == contest_record(),
                typed::_diyCompetitionTablePtr.is_null(),
            ),
        };
        put_back(held);
        after
    }
}

/// See [`crate::Oracle::world_playoff_groups_record`].
pub(crate) fn groups_record(setup: &SlotSetup) -> GroupsAfter {
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's function on them; the record's names the unit's strings, read before they are
    // put back.
    unsafe {
        let held = set_up(setup);
        let record = playoff::upstream_WorldPlayoff_GroupsRecord();
        let after = GroupsAfter {
            record: (!record.is_null()).then(|| record_bytes(record)),
            names: names(),
        };
        put_back(held);
        after
    }
}

/// See [`crate::Oracle::world_playoff_league_end`].
pub(crate) fn league_end(setup: &LeagueEndSetup) -> LeagueEndAfter {
    play::set_teams(&setup.teams);
    play::set_words(&setup.teams, &setup.words);
    play::write_competition(&setup.image);
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's function on them and the competition just written; the record's names the
    // unit's strings, read before they are put back.
    unsafe {
        let held = set_up(&setup.slot);
        let others = (
            stubs::_selTeamNumber,
            cups::g_worldCups.seasons,
            stubs::_currentDivisionIndex,
            stubs::LEAGUE_CUP_WINNER,
            playoffs::LeaguePlayoffs_TestHeld,
            stubs::_teamSelectionKeyCache[SORT_KEY_AT],
            glue::_teamSelectionKeyCacheOffset,
            flags::_competitionSlotUpdatedFlag,
            typed::_quaternaryCompetitionPtr,
        );
        let [file, ordinal] = setup.club.to_be_bytes();
        diy::_careerTeam.team.countryNumber = file;
        diy::_careerTeam.team.teamOrdinal = ordinal;
        stubs::_selTeamNumber = setup.club;
        cups::g_worldCups.seasons = setup.seasons;
        stubs::_currentDivisionIndex = setup.division;
        stubs::LEAGUE_CUP_WINNER = setup.cup_winner;
        playoffs::LeaguePlayoffs_TestHeld = 0;
        stubs::_teamSelectionKeyCache[SORT_KEY_AT] = setup.key;
        glue::_teamSelectionKeyCacheOffset = 0;
        EARLY_SEASONS = setup.early_seasons.clone();
        EARLY_CUP_WINNER = setup.early_cup_winner;
        league_playoffs::reset();
        playoffs::g_promedio = std::mem::zeroed();
        if setup.slot_taken {
            typed::_diyCompetitionPtr = (&raw mut ANOTHER).cast();
        }
        typed::_quaternaryCompetitionPtr = if setup.euro_slot_taken {
            (&raw mut ANOTHER).cast()
        } else {
            std::ptr::null_mut()
        };
        let _ = level_cup::take_calls();
        let _ = uefa_qual::take_selected();
        let result = playoff::upstream_WorldPlayoff_CareerLeagueEnded();
        let (set, retired) = level_cup::take_calls();
        let selected = uefa_qual::take_selected();
        let groups = selected
            .iter()
            .any(|&(contest, index)| contest == QualSelected::Other && index == GROUPS_INDEX)
            .then(|| read_groups());
        let set: Vec<u16> = set.into_iter().map(|(slot, _)| slot).collect();
        let kept = (&raw const playoff::upstream_g_worldPlayoff)
            .as_ref()
            .expect("a global");
        let after = LeagueEndAfter {
            result,
            state: read_state(kept),
            early: early_of(kept),
            names: names(),
            record: set.contains(&PLAY_OFFS_SLOT).then(|| read_record()),
            retired,
            set,
            groups,
            selected: selected.into_iter().map(|(_, index)| index).collect(),
        };
        EARLY_SEASONS = Vec::new();
        EARLY_CUP_WINNER = 0;
        (
            stubs::_selTeamNumber,
            cups::g_worldCups.seasons,
            stubs::_currentDivisionIndex,
            stubs::LEAGUE_CUP_WINNER,
            playoffs::LeaguePlayoffs_TestHeld,
            stubs::_teamSelectionKeyCache[SORT_KEY_AT],
            glue::_teamSelectionKeyCacheOffset,
            flags::_competitionSlotUpdatedFlag,
            typed::_quaternaryCompetitionPtr,
        ) = others;
        put_back(held);
        after
    }
}
