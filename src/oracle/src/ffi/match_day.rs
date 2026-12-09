//! The career's match day (src/career_teams.c `Career_ProcessCurrentCompetitionSlotForMatch`,
//! `Career_ProcessCurrentCompetitionSlotAfterMatch`) on the career's slots, and the calendar's
//! records of a slot's competition (src/diy_competition.c
//! `DIY_RecordLeagueFixtureResultAndAdvanceProgress`, `DIY_PostLoadCompetitionDispatch`'s
//! record and reset of a league stage, `DIY_RecordCupBracketProgress`), the career's held teams
//! its loads.

use super::bindings::career_teams_c as teams;
use super::bindings::diy_competition_c as diy;
use super::bindings::swos_amiga_strings_c as strings;
use super::bindings::swos_competition_slots_c as slots;
use super::bindings::swos_data_typed_stubs_c as typed;
use super::league::image;
use super::play::run_kept;
use super::running::IMAGE_LEN;
use super::stubs;
use super::tournament::{STATE_LEN, read, write};
use crate::play::{Advanced, CalendarRecord, DaySequence, MenuCommand};

/// The name pointer's bytes in the competition under way (an address: `namePtr`).
const NAME_POINTER: std::ops::Range<usize> = 40..48;

/// The career's five slots' buffers (`_careerCompetitionSlotPtrTable`'s, as src/career_init.c
/// sets it).
pub(super) fn slot_buffers() -> [*mut u8; 5] {
    [
        (&raw mut slots::_primaryCompetitionBuf).cast::<u8>(),
        (&raw mut slots::_competitionContextBuf).cast::<u8>(),
        (&raw mut slots::_tertiaryCompetitionContextBuf).cast::<u8>(),
        (&raw mut slots::_euroCupsCompetitionContextBuf).cast::<u8>(),
        (&raw mut slots::_diyCompetitionContextBuf).cast::<u8>(),
    ]
}

/// A competition's name's offset in its image (`competitionName`).
const NAME_AT: usize = 4;

/// Each slot's name pointers, its header's and its stage snapshot's, re-pointed at the slot's
/// name when set (src/career_init.c `RebuildPointersAfterLoad`'s, as after a save's load): a
/// career of ours marks a named competition's pointer (1), which is no address of upstream's.
pub(super) fn repoint_slot_names() {
    for buffer in slot_buffers() {
        for at in [NAME_POINTER.start, STATE_LEN + NAME_POINTER.start] {
            // SAFETY: within the slot's buffer (its header's and its snapshot's pointer, a
            // pointer's width each); the lock's holder owns it.
            unsafe {
                let pointer = buffer.add(at).cast::<usize>();
                if pointer.read_unaligned() != 0 {
                    pointer.write_unaligned(buffer.add(NAME_AT).addr());
                }
            }
        }
    }
}

/// The career's game set up for upstream's calls: the career's teams, its matches' records,
/// the slots' table, no play-offs' competition (unless the pointers are kept, [`KEEP_POINTERS`]),
/// the competition under way and the tournament's state cleared.
fn set_up() {
    // SAFETY: plain writes of globals the lock's holder owns, the competition under way cleared
    // within its size.
    unsafe {
        stubs::CAREER_TEAMS = true;
        stubs::CAREER_MATCH = true;
        typed::_careerCompetitionSlotPtrTable = slot_buffers();
        if !KEEP_POINTERS.load(std::sync::atomic::Ordering::SeqCst) {
            typed::_diyCompetitionPtr = std::ptr::null_mut();
        }
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .write_bytes(0, IMAGE_LEN);
    }
    write(&[0; STATE_LEN]);
}

/// The career's game's set-up undone.
fn tear_down() {
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        stubs::CAREER_TEAMS = false;
        stubs::CAREER_MATCH = false;
        typed::_careerCompetitionSlotPtrTable = [std::ptr::null_mut(); 5];
    }
}

/// Upstream's match day on the calendar's current slot: its matches up to the club's
/// (`Career_ProcessCurrentCompetitionSlotForMatch`), or with `after` on after it
/// (`Career_ProcessCurrentCompetitionSlotAfterMatch`), its matches simulated: the competition,
/// the tournament's state and the menus after; or its halt.
pub(crate) fn match_day(
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    after: bool,
) -> Result<Advanced, u16> {
    set_up();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { stubs::_pitchType = pitch_type };
    // SAFETY: a plain read of a global the lock's holder owns.
    let selected = usize::from(unsafe { stubs::_numSelectedTeams });
    super::sim_play::arm();
    let outcome = run_kept(running, selected, || {
        // SAFETY: upstream's functions on the globals set.
        unsafe {
            if after {
                teams::Career_ProcessCurrentCompetitionSlotAfterMatch();
            } else {
                teams::Career_ProcessCurrentCompetitionSlotForMatch();
            }
        }
    });
    super::sim_play::disarm();
    tear_down();
    outcome.map(|menus| (image(), read(), menus))
}

/// Upstream's season's flow (src/career_status.c `Career_HandleRetirement`,
/// `Career_PostMatchUpdate`; src/menus.c `SeasonFinished`) on the career's globals, the slots'
/// table the career's buffers, the competitions' pointers none (the league's slot the one played
/// on), its matches simulated: the competition, the tournament's state and the menus after; or
/// its halt.
pub(crate) fn season_flow(
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    call: crate::play::SeasonFlowCall,
) -> Result<Advanced, u16> {
    use super::bindings::career_status_c as status;
    use super::bindings::menus_c as menus;
    set_up();
    clear_pointers();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { stubs::_pitchType = pitch_type };
    // SAFETY: a plain read of a global the lock's holder owns.
    let selected = usize::from(unsafe { stubs::_numSelectedTeams });
    super::sim_play::arm();
    let outcome = run_kept(running, selected, || {
        // SAFETY: upstream's functions on the globals set.
        unsafe {
            match call {
                crate::play::SeasonFlowCall::Retirement => status::Career_HandleRetirement(),
                crate::play::SeasonFlowCall::PostMatch => status::Career_PostMatchUpdate(),
                crate::play::SeasonFlowCall::Finished => menus::SeasonFinished(),
            }
        }
    });
    super::sim_play::disarm();
    clear_pointers();
    tear_down();
    outcome.map(|menus| (image(), read(), menus))
}

/// Upstream's calendar record `record` of slot `slot` loaded
/// (`Career_LoadCompetitionSlotStateFromBuffer`; a friendly's league its name upstream's
/// `_aFriendly`; a league reset after its walk the tournament's first stage a league's, its
/// record and reset `DIY_PostLoadCompetitionDispatch`'s): the competition and the tournament's
/// state after, no menus; or its halt.
pub(crate) fn record(slot: usize, record: CalendarRecord) -> Result<Advanced, u16> {
    set_up();
    let buffer = slot_buffers()[slot];
    // SAFETY: upstream's slot load on its own slot's buffer, then the name pointer written
    // within the competition under way.
    unsafe {
        teams::Career_LoadCompetitionSlotStateFromBuffer(buffer);
        if let CalendarRecord::League { friendly: true, .. } = record {
            let name = (&raw mut strings::_aFriendly).cast::<u8>().addr();
            (&raw mut diy::_diyCompetitionStart)
                .cast::<u8>()
                .add(NAME_POINTER.start)
                .cast::<usize>()
                .write_unaligned(name);
        }
    }
    let halt = super::halting(|| {
        // SAFETY: upstream's functions on the globals set, the tournament's first stage written
        // within it.
        unsafe {
            match record {
                CalendarRecord::League { reset: false, .. } => {
                    diy::DIY_RecordLeagueFixtureResultAndAdvanceProgress();
                }
                CalendarRecord::League { reset: true, .. } => {
                    diy::_diyFileBufferCopy.slots[0].isLeagueFormat = 1;
                    diy::DIY_PostLoadCompetitionDispatch();
                }
                CalendarRecord::Bracket => diy::DIY_RecordCupBracketProgress(),
            }
        }
    });
    tear_down();
    halt.map(|()| (image(), read(), Vec::new()))
}

/// Upstream's play-offs' caches rebuilt at the league's end
/// (`DIY_RebuildCompetitionAndTeamSelectionCaches`) of England's division `division` (its
/// play-off and its block the slot 4 link's, as src/career_init.c's `slot4_link` gives them; the
/// current competition England's league), the career's slots, its matches simulated: the
/// competition, the tournament's state and the menus after; or its halt.
pub(crate) fn play_offs(
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    division: u16,
) -> Result<Advanced, u16> {
    use super::bindings::competition_data_c as data;
    /// England's team file.
    const ENGLAND: u8 = 8;
    let (playoff, block) = match division {
        1 => (
            (&raw mut data::_div1Playoffs).cast::<u8>(),
            (&raw mut data::_englishLeagues1).cast::<u32>(),
        ),
        2 => (
            (&raw mut data::_div2Playoffs).cast::<u8>(),
            (&raw mut data::_englishLeagues2).cast::<u32>(),
        ),
        _ => (
            (&raw mut data::_div3Playoffs).cast::<u8>(),
            (&raw mut data::_englishLeagues3).cast::<u32>(),
        ),
    };
    let league = super::league::with_compiled(
        crate::league::CompiledRecord::CountryLeague(ENGLAND),
        |record| record,
    )
    .expect("England's league");
    set_up();
    // SAFETY: plain writes of globals the lock's holder owns, the pointers upstream's own data.
    unsafe {
        stubs::_pitchType = pitch_type;
        typed::_diyCompetitionPtr = playoff;
        typed::_diyCompetitionTablePtr = block;
        typed::_currentCompetitionPtr = league;
    }
    // SAFETY: a plain read of a global the lock's holder owns.
    let selected = usize::from(unsafe { stubs::_numSelectedTeams });
    super::sim_play::arm();
    let outcome = run_kept(running, selected, || {
        // SAFETY: upstream's function on the globals set.
        unsafe { diy::DIY_RebuildCompetitionAndTeamSelectionCaches() }
    });
    super::sim_play::disarm();
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        typed::_diyCompetitionPtr = std::ptr::null_mut();
        typed::_diyCompetitionTablePtr = std::ptr::null_mut();
        typed::_currentCompetitionPtr = std::ptr::null_mut();
    }
    tear_down();
    outcome.map(|menus| (image(), read(), menus))
}

/// Upstream's match day's sequence `sequence` (src/career_teams.c), its menus' entries chosen by
/// `script` in turn (the oracle's menus' stubs: upstream's handlers), its matches simulated:
/// the competition, the tournament's state and the menus after, the entries left; or its halt.
pub(crate) fn sequence(
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    sequence: DaySequence,
    script: Vec<MenuCommand>,
) -> Result<(Advanced, Vec<MenuCommand>), u16> {
    set_up();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { stubs::_pitchType = pitch_type };
    *stubs::MENU_SCRIPT.lock().expect("the script") = Some(script.into());
    // SAFETY: a plain read of a global the lock's holder owns.
    let selected = usize::from(unsafe { stubs::_numSelectedTeams });
    super::sim_play::arm();
    let outcome = run_kept(running, selected, || {
        // SAFETY: upstream's functions on the globals set.
        unsafe {
            match sequence {
                DaySequence::PlayMatchMenuLoop => teams::Career_PlayMatchMenuLoop(),
                DaySequence::NextMatch => teams::Career_NextMatch(),
                DaySequence::CareerPlayMatch => teams::CareerPlayMatch(),
            }
        }
    });
    super::sim_play::disarm();
    let left: Vec<MenuCommand> = stubs::MENU_SCRIPT
        .lock()
        .expect("the script")
        .take()
        .map_or_else(Vec::new, Vec::from);
    tear_down();
    outcome.map(|menus| ((image(), read(), menus), left))
}

/// Upstream's competition of record `record` set into the career's slot `slot`
/// (src/career_status.c `Career_SetCurrentCompetitionSlot`, of division `division`, its teams the
/// selection's when `selected`), the slots' table the career's buffers: the competition, the
/// tournament's state and the menus after; or its halt.
pub(crate) fn set_slot(
    record: crate::league::CompiledRecord,
    (slot, division, selected): (u16, u16, bool),
) -> Result<Advanced, u16> {
    use super::bindings::career_status_c as status;
    let comp = super::league::with_compiled(record, |record| record).expect("the record");
    set_up();
    let outcome = super::halting(|| {
        // SAFETY: upstream's function on the globals set, the record upstream's own.
        unsafe {
            status::Career_SetCurrentCompetitionSlot(comp, slot, division, u16::from(selected))
        }
    });
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        typed::_currentCompetitionPtr = std::ptr::null_mut();
        typed::_secondaryCompetitionPtr = std::ptr::null_mut();
        typed::_tertiaryCompetitionPtr = std::ptr::null_mut();
        typed::_quaternaryCompetitionPtr = std::ptr::null_mut();
        typed::_diyCompetitionPtr = std::ptr::null_mut();
    }
    tear_down();
    outcome.map(|()| (image(), read(), Vec::new()))
}

/// Upstream's new season (`InitializeNewSeason`) on the career's globals, the divisions'
/// scratch `scratch` (`_diyLeagueScratchBuffer`, the season update's): the competition, the
/// tournament's state and no menus after, the chairman's messages shown; or its halt.
pub(crate) fn new_season(scratch: &[u8]) -> Result<(Advanced, crate::play::Messages), u16> {
    use super::bindings::swos_data_bulk_imports_c as bulk;
    set_up();
    super::career::clear_shown();
    // SAFETY: a plain write of a global the lock's holder owns, within its array.
    unsafe {
        let buffer = (&raw mut bulk::_diyLeagueScratchBuffer).cast::<u8>();
        let len = super::play::len_of(&raw const bulk::_diyLeagueScratchBuffer);
        buffer.copy_from_nonoverlapping(scratch.as_ptr(), scratch.len().min(len));
    }
    // SAFETY: upstream's function on the globals set.
    let outcome =
        super::halting(|| unsafe { super::bindings::career_init_c::InitializeNewSeason() });
    clear_pointers();
    tear_down();
    let shown = super::career::take_shown();
    outcome.map(|()| ((image(), read(), Vec::new()), shown))
}

/// Upstream's loaded career's rebuild (`RebuildPointersAfterLoad`) on the career's globals, the
/// competitions' pointers none first (as a fresh load finds them), a club's career (the save's
/// country and pick list upstream's loader's, unread): the competition, the tournament's state
/// and no menus after, and the competitions' pointers after (`_currentCompetitionPtr`, `_secondaryCompetitionPtr`,
/// `_tertiaryCompetitionPtr`, `_quaternaryCompetitionPtr`, `_diyCompetitionPtr`: addresses);
/// or its halt.
pub(crate) fn rebuild_after_load() -> Result<(Advanced, [usize; 5]), u16> {
    set_up();
    clear_pointers();
    // SAFETY: upstream's function on the globals set.
    let outcome = super::halting(|| unsafe {
        super::bindings::career_init_c::upstream_RebuildPointersAfterLoad();
    });
    // SAFETY: plain reads of globals the lock's holder owns.
    let pointers = unsafe {
        [
            typed::_currentCompetitionPtr.addr(),
            typed::_secondaryCompetitionPtr.addr(),
            typed::_tertiaryCompetitionPtr.addr(),
            typed::_quaternaryCompetitionPtr.addr(),
            typed::_diyCompetitionPtr.addr(),
        ]
    };
    clear_pointers();
    tear_down();
    outcome.map(|()| ((image(), read(), Vec::new()), pointers))
}

/// The address of compiled record `record` (none of no such record), of career contest
/// `contest`'s copy (null past the contests).
pub(crate) fn addresses(
    record: Option<crate::league::CompiledRecord>,
    contest: usize,
) -> (Option<usize>, usize) {
    let record = record.and_then(|record| super::league::with_compiled(record, <*mut u8>::addr));
    (record, super::play::contest_copy(contest).addr())
}

/// Upstream's new career of club `team` at tick `tick` (`InitCareer`) on the career's globals:
/// the competition, the tournament's state and no menus after, the chairman's messages shown;
/// or its halt.
pub(crate) fn init_career(team: u16, tick: u16) -> Result<(Advanced, crate::play::Messages), u16> {
    set_up();
    super::career::clear_shown();
    // SAFETY: a plain write of a global the lock's holder owns, then upstream's function.
    let outcome = super::halting(|| unsafe {
        super::bindings::swos_amiga_data_imports_c::_currentTick = [tick];
        super::bindings::career_init_c::InitCareer(team);
    });
    clear_pointers();
    tear_down();
    let shown = super::career::take_shown();
    outcome.map(|()| ((image(), read(), Vec::new()), shown))
}

/// Upstream's season game's start of compiled record `record`'s country, of division
/// `division` (`InitNewSeason`): the competition, the tournament's state and no menus after;
/// or its halt.
pub(crate) fn season_game(
    record: crate::league::CompiledRecord,
    division: u16,
) -> Result<Advanced, u16> {
    let comp = super::league::with_compiled(record, |record| record).expect("the record");
    set_up();
    // SAFETY: upstream's function on the globals set, the record upstream's own.
    let outcome =
        super::halting(|| unsafe { super::bindings::career_init_c::InitNewSeason(comp, division) });
    clear_pointers();
    tear_down();
    outcome.map(|()| (image(), read(), Vec::new()))
}

/// Whether the career's competitions' pointers are kept between the calls (a career played in
/// lockstep: upstream's as its own calls leave them), else cleared before and after each.
static KEEP_POINTERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The career's competitions' pointers kept between the calls, or cleared ([`KEEP_POINTERS`]).
pub(crate) fn keep_pointers(keep: bool) {
    KEEP_POINTERS.store(keep, std::sync::atomic::Ordering::SeqCst);
}

/// The country of upstream's current competition (`_currentCompetitionPtr`'s
/// `Competition.teamNumber`, as the career's writer takes it: its byte); none without one.
pub(crate) fn current_competition_country() -> Option<u8> {
    use super::bindings::competition_data_c::Competition;
    // SAFETY: a plain read of a global the lock's holder owns; a pointer set points at a
    // competition's record.
    unsafe {
        let pointer = typed::_currentCompetitionPtr;
        (!pointer.is_null()).then(|| {
            let record = pointer.cast::<Competition>().read_unaligned();
            record.teamNumber.cast_unsigned()
        })
    }
}

/// Whether the career's competitions' pointers are kept between the calls ([`KEEP_POINTERS`]).
pub(crate) fn pointers_kept() -> bool {
    KEEP_POINTERS.load(std::sync::atomic::Ordering::SeqCst)
}

/// The career's competitions' pointers cleared, unless they are kept ([`KEEP_POINTERS`]).
fn clear_pointers() {
    if KEEP_POINTERS.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        typed::_currentCompetitionPtr = std::ptr::null_mut();
        typed::_secondaryCompetitionPtr = std::ptr::null_mut();
        typed::_tertiaryCompetitionPtr = std::ptr::null_mut();
        typed::_quaternaryCompetitionPtr = std::ptr::null_mut();
        typed::_diyCompetitionPtr = std::ptr::null_mut();
    }
}
