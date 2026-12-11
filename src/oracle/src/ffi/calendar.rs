//! The career's calendar (src/career_teams.c's team selection key cache): its buffer set and read
//! whole (src/career_key_cache.c `_teamSelectionKeyCache`; its count, place, offset and season
//! flag the career's scalars), its functions on the career's globals.

use std::ffi::CString;

use super::bindings::career_key_cache_c::_teamSelectionKeyCache;
use super::bindings::career_teams_c as teams;
use super::bindings::diy_competition_c as diy;
use super::bindings::swos_data_typed_stubs_c as typed;
use super::rows_save::{read_retired, reset_retired};
use crate::play::CalendarCall;
use crate::rows_save::RetiredRaw;

/// A cup's record's type (`Competition.type`).
const CUP_TYPE: i8 = 1;

/// The career's game's type (`GAME_TYPE_CAREER`); a season's (`GAME_TYPE_SEASON`).
const CAREER_GAME: u16 = 4;

/// See [`CAREER_GAME`].
const SEASON_GAME: u16 = 3;

/// The buffer's bytes.
fn len() -> usize {
    super::play::len_of(&raw const _teamSelectionKeyCache)
}

/// The buffer set to `cache` (the rest none).
pub(crate) fn set_cache(cache: &[u8]) {
    let len = len();
    assert!(cache.len() <= len, "a calendar of {} bytes", cache.len());
    // SAFETY: plain writes within the lock's holder's buffer.
    unsafe {
        let base = (&raw mut _teamSelectionKeyCache).cast::<u8>();
        base.write_bytes(0, len);
        base.copy_from_nonoverlapping(cache.as_ptr(), cache.len());
    }
}

/// The buffer, whole.
pub(crate) fn cache() -> Vec<u8> {
    // SAFETY: plain reads within the lock's holder's buffer.
    unsafe { std::slice::from_raw_parts((&raw const _teamSelectionKeyCache).cast::<u8>(), len()) }
        .to_vec()
}

/// An offset of the buffer's, of a pointer upstream gives into it.
fn offset_of(pointer: *const u8) -> usize {
    let base = (&raw const _teamSelectionKeyCache).cast::<u8>();
    pointer.addr().wrapping_sub(base.addr())
}

/// Upstream's calendar `call` on the career's globals, the game a career's or a season's: an
/// offset it gives (an insert's, an entry's), or its halt.
pub(crate) fn calendar(call: CalendarCall, career: bool) -> Result<usize, u16> {
    let mut offset = 0;
    // SAFETY: the game's type set, then upstream's function on the lock's holder's globals
    // (a slot's bytes its own copy's), the type put back.
    let halt = unsafe {
        let before = super::stubs::_gameType;
        super::stubs::_gameType = if career { CAREER_GAME } else { SEASON_GAME };
        let halt = super::halting(|| match &call {
            CalendarCall::Insert { key, bytes } => {
                offset = offset_of(teams::TeamSelectionKeyCache_InsertSpaceSorted(*key, *bytes));
            }
            CalendarCall::Build(slot) => {
                let mut copy = slot.clone();
                teams::TeamSelectionKeyCache_BuildFromCompetitionBlock(copy.as_mut_ptr());
            }
            CalendarCall::List(index) => {
                offset = offset_of(teams::TeamSelectionKeyCache_GetListPtr(*index));
            }
            CalendarCall::Element { index, element } => {
                offset = offset_of(teams::TeamSelectionKeyCache_GetListElementPtr(
                    *index, *element,
                ));
            }
            CalendarCall::CurrentElement => {
                offset = offset_of(teams::TeamSelectionKeyCache_GetCurrentSelectedElementPtr());
            }
            CalendarCall::Finished => teams::Career_UpdateCareerFinishedFlag(),
            CalendarCall::Advance => teams::Career_AdvanceToNextTeamSelectionKeyCacheEntry(),
            CalendarCall::Retire(slot) => teams::Career_RetireSlotCalendarEntries(*slot),
        });
        super::stubs::_gameType = before;
        halt
    };
    halt.map(|()| offset)
}

/// The held pointer of slot `slot` (`_currentCompetitionPtr` to `_diyCompetitionPtr`), none
/// past them.
fn held(slot: u8) -> Option<*mut *mut u8> {
    Some(match slot {
        0 => &raw mut typed::_currentCompetitionPtr,
        1 => &raw mut typed::_secondaryCompetitionPtr,
        2 => &raw mut typed::_tertiaryCompetitionPtr,
        3 => &raw mut typed::_quaternaryCompetitionPtr,
        4 => &raw mut typed::_diyCompetitionPtr,
        _ => return None,
    })
}

/// Upstream's retire of slot `slot`'s entries (`Career_RetireSlotCalendarEntries`), the slot
/// holding a cup's record named `names` (its long name, its short one: none a null pointer;
/// none: a null long one) for the call, the game a career's or a season's: its outcome as
/// [`calendar`]'s, the rows it kept (none before; none after).
pub(crate) fn retire_named(
    slot: u8,
    names: Option<&(Vec<u8>, Option<Vec<u8>>)>,
    career: bool,
) -> (Result<usize, u16>, Vec<RetiredRaw>) {
    let text = |name: &[u8]| CString::new(name).expect("no zero byte");
    let long = names.map(|(long, _)| text(long));
    let short = names.and_then(|(_, short)| short.as_deref()).map(text);
    let pointer =
        |name: Option<&CString>| name.map_or(std::ptr::null_mut(), |name| name.as_ptr().cast_mut());
    // SAFETY: a record of plain integers and pointers, all zero a valid one.
    let mut record: diy::CompetitionCup = unsafe { std::mem::zeroed() };
    record.header.comp.type_ = CUP_TYPE;
    record.name = [pointer(long.as_ref()), pointer(short.as_ref())];
    let held = held(slot);
    reset_retired();
    // SAFETY: the slot's pointer a global the lock's holder owns, pointing at the record (its
    // names alive) for the call alone.
    unsafe {
        if let Some(held) = held {
            *held = (&raw mut record).cast::<u8>();
        }
    }
    let outcome = calendar(CalendarCall::Retire(slot), career);
    // SAFETY: as above, the pointer cleared.
    unsafe {
        if let Some(held) = held {
            *held = std::ptr::null_mut();
        }
    }
    let rows = read_retired();
    reset_retired();
    (outcome, rows)
}
