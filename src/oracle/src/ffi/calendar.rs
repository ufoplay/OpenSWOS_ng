//! The career's calendar (src/career_teams.c's team selection key cache): its buffer set and read
//! whole (src/career_key_cache.c `_teamSelectionKeyCache`; its count, place, offset and season
//! flag the career's scalars), its functions on the career's globals.

use super::bindings::career_key_cache_c::_teamSelectionKeyCache;
use super::bindings::career_teams_c as teams;
use crate::play::CalendarCall;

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
