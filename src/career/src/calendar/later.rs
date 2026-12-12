//! The career club's contest's calendar entries after the one under way, changed as its rounds
//! are skipped (docs/PLAN.md M8 #6i6a; upstream src/world_playoff.c `retire_entries`,
//! `relabel_entries`): of its slot, not yet played, those past the rounds it still plays
//! retired, the rest renamed and renumbered by the rounds they now hold.

use super::{COMP_SLOT, CalendarError, PHASE, REMAINING, ROUND, ROUND_NAME, byte, stride};
use crate::state::CareerState;
use openswos_competition::world_playoff::{EntriesChanged, EntryLabel};

/// An entry's phase's flag once retired (played: the walk passes it).
const RETIRED_PHASE: u8 = 1;

/// The walk over slot `slot`'s entries after the current one, not yet played (phase flag 0),
/// `visit` called on each one's offset in turn while it asks for more.
fn walk_later(
    state: &mut CareerState,
    slot: u8,
    mut visit: impl FnMut(&mut Vec<u8>, usize) -> Result<bool, CalendarError>,
) -> Result<(), CalendarError> {
    let scalars = &mut state.scalars;
    let (count, current) = (
        scalars.team_selection_key_cache_count,
        scalars.team_selection_key_cache_index,
    );
    let mut at = usize::from(scalars.team_selection_key_cache_offset);
    let cache = &mut scalars.team_selection_key_cache;
    for index in current..count {
        if index > current
            && byte(cache, at + COMP_SLOT)? == slot
            && byte(cache, at + PHASE)? == 0
            && !visit(cache, at)?
        {
            return Ok(());
        }
        at += usize::from(stride(cache, at)?);
    }
    Ok(())
}

/// The byte at `at` of the cache, to write.
fn byte_mut(cache: &mut [u8], at: usize) -> Result<&mut u8, CalendarError> {
    cache.get_mut(at).ok_or(CalendarError::Past)
}

/// Slot `slot`'s entries after the current one, not yet played, all but the first `keep`
/// retired (`retire_entries`): played, no match left.
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk past the cache's bytes.
pub(crate) fn retire_later(
    state: &mut CareerState,
    slot: u8,
    keep: usize,
) -> Result<(), CalendarError> {
    let mut kept = 0;
    walk_later(state, slot, |cache, at| {
        if kept < keep {
            kept += 1;
        } else {
            *byte_mut(cache, at + PHASE)? = RETIRED_PHASE;
            *byte_mut(cache, at + REMAINING)? = 0;
        }
        Ok(true)
    })
}

/// Slot `slot`'s entries after the current one, not yet played, renamed and renumbered by
/// `labels` in turn (`relabel_entries`), till they run out.
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk past the cache's bytes.
pub(crate) fn relabel_later(
    state: &mut CareerState,
    slot: u8,
    labels: &[EntryLabel],
) -> Result<(), CalendarError> {
    let mut labels = labels.iter();
    let mut next = labels.next();
    walk_later(state, slot, |cache, at| {
        let Some(label) = next else {
            return Ok(false);
        };
        *byte_mut(cache, at + ROUND_NAME)? = label.name;
        *byte_mut(cache, at + ROUND)? = label.round;
        next = labels.next();
        Ok(next.is_some())
    })
}

/// The contest's entries changed as its next round's arrangement says
/// ([`PlayoffState::arrange_next_round`](openswos_competition::world_playoff::PlayoffState::arrange_next_round)):
/// those past its rounds retired, then the rest relabelled.
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk past the cache's bytes.
pub fn change_later(
    state: &mut CareerState,
    changed: &EntriesChanged,
) -> Result<(), CalendarError> {
    if let Some(keep) = changed.retire {
        retire_later(state, changed.slot, keep)?;
    }
    if !changed.labels.is_empty() {
        relabel_later(state, changed.slot, &changed.labels)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{HEADER, KEY_CACHE_LEN, STRIDE};
    use super::*;
    use crate::roster::tests::career;

    /// The contest's slot, another's.
    const OURS: u8 = 4;

    /// See [`OURS`].
    const OTHER: u8 = 0;

    /// A career whose calendar is `entries` (each its slot and phase's flag, a header's bytes
    /// with 3 matches left), the current one `current`.
    fn calendar(entries: &[(u8, u8)], current: u16) -> CareerState {
        let mut state = career();
        let mut cache = vec![0; KEY_CACHE_LEN];
        for (index, &(slot, phase)) in entries.iter().enumerate() {
            let at = index * usize::from(HEADER);
            cache[at + COMP_SLOT] = slot;
            cache[at + STRIDE..at + STRIDE + 2].copy_from_slice(&HEADER.to_le_bytes());
            cache[at + PHASE] = phase;
            cache[at + REMAINING] = 3;
            cache[at + ROUND] = 9;
            cache[at + ROUND_NAME] = 9;
        }
        state.scalars.team_selection_key_cache = cache;
        state.scalars.team_selection_key_cache_count = u16::try_from(entries.len()).expect("a few");
        state.scalars.team_selection_key_cache_index = current;
        state.scalars.team_selection_key_cache_offset = current * HEADER;
        state
    }

    /// Entry `index`'s phase's flag, matches left, round and round's name.
    fn entry(state: &CareerState, index: usize) -> [u8; 4] {
        let at = index * usize::from(HEADER);
        let cache = &state.scalars.team_selection_key_cache;
        [
            cache[at + PHASE],
            cache[at + REMAINING],
            cache[at + ROUND],
            cache[at + ROUND_NAME],
        ]
    }

    #[test]
    fn retiring_keeps_the_first_later_entries_of_the_slot() {
        let entries = [
            (OURS, 0),
            (OURS, 0),
            (OTHER, 0),
            (OURS, 1),
            (OURS, 0),
            (OURS, 0),
        ];
        let mut state = calendar(&entries, 1);
        retire_later(&mut state, OURS, 1).expect("within the cache");
        // The current one and those before it, another slot's, a played one: untouched.
        for (index, &(_, phase)) in entries.iter().enumerate().take(4) {
            assert_eq!(entry(&state, index), [phase, 3, 9, 9]);
        }
        assert_eq!(entry(&state, 4), [0, 3, 9, 9]);
        assert_eq!(entry(&state, 5), [RETIRED_PHASE, 0, 9, 9]);
    }

    #[test]
    fn retiring_none_kept_retires_every_later_one() {
        let mut state = calendar(&[(OURS, 0), (OURS, 0), (OURS, 0)], 0);
        retire_later(&mut state, OURS, 0).expect("within the cache");
        assert_eq!(entry(&state, 0), [0, 3, 9, 9]);
        assert_eq!(entry(&state, 1), [RETIRED_PHASE, 0, 9, 9]);
        assert_eq!(entry(&state, 2), [RETIRED_PHASE, 0, 9, 9]);
    }

    #[test]
    fn relabelling_names_the_later_entries_till_the_labels_run_out() {
        let entries = [
            (OURS, 0),
            (OTHER, 0),
            (OURS, 0),
            (OURS, 1),
            (OURS, 0),
            (OURS, 0),
        ];
        let mut state = calendar(&entries, 0);
        let labels = [
            EntryLabel { name: 20, round: 2 },
            EntryLabel { name: 21, round: 3 },
        ];
        relabel_later(&mut state, OURS, &labels).expect("within the cache");
        assert_eq!(entry(&state, 0), [0, 3, 9, 9]);
        assert_eq!(entry(&state, 1), [0, 3, 9, 9]);
        assert_eq!(entry(&state, 2), [0, 3, 2, 20]);
        assert_eq!(entry(&state, 3), [1, 3, 9, 9]);
        assert_eq!(entry(&state, 4), [0, 3, 3, 21]);
        assert_eq!(entry(&state, 5), [0, 3, 9, 9]);
    }

    #[test]
    fn relabelling_stops_the_walk_when_the_labels_run_out() {
        // The entry after the last label's has a stride past the cache: never reached.
        let mut state = calendar(&[(OURS, 0), (OURS, 0), (OURS, 0)], 0);
        let at = 2 * usize::from(HEADER) + STRIDE;
        state.scalars.team_selection_key_cache.truncate(at);
        let labels = [EntryLabel { name: 20, round: 2 }];
        assert_eq!(relabel_later(&mut state, OURS, &labels), Ok(()));
        assert_eq!(entry(&state, 1), [0, 3, 2, 20]);
        assert_eq!(
            retire_later(&mut state, OURS, 0),
            Err(CalendarError::Past),
            "a walk to the count reads past the cache"
        );
    }

    #[test]
    fn a_change_retires_then_relabels_what_is_left() {
        let mut state = calendar(&[(OURS, 0), (OURS, 0), (OURS, 0), (OURS, 0)], 0);
        let changed = EntriesChanged {
            slot: OURS,
            retire: Some(1),
            labels: vec![
                EntryLabel { name: 20, round: 2 },
                EntryLabel { name: 21, round: 3 },
            ],
        };
        change_later(&mut state, &changed).expect("within the cache");
        assert_eq!(entry(&state, 1), [0, 3, 2, 20]);
        assert_eq!(entry(&state, 2), [RETIRED_PHASE, 0, 9, 9]);
        assert_eq!(entry(&state, 3), [RETIRED_PHASE, 0, 9, 9]);
        let before = state.scalars.team_selection_key_cache.clone();
        change_later(&mut state, &EntriesChanged::default()).expect("nothing to walk");
        assert_eq!(state.scalars.team_selection_key_cache, before);
    }
}
