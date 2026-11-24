//! The referee (upstream src/referee.c). Today his animation table set.

use thiserror::Error;

use super::ids::AnimTable;
use super::portable::{FrameRef, Pointer};
use super::sprites::SpriteId;
use super::state::MatchState;

/// A frame-index array's first word, where an animation starts.
const FIRST_WORD: u16 = 0;

/// Upstream's halt code for a referee's table of no frames for his direction (`0x1112`).
pub const NO_FRAMES_PANIC: u16 = 0x1112;

/// A sprite's frame index and switch counter before its first frame.
const BEFORE_FIRST_FRAME: i16 = -1;

/// Why the referee's animation cannot be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RefereeError {
    /// His direction past the table's (upstream reads past it).
    #[error("direction {0} is past the animation table's")]
    DirectionPastTable(u16),
    /// The table has no frames for his direction: upstream halts (`PanicHaltLoop`).
    #[error("the animation table has no frames for direction {0}: upstream halts")]
    NoFrames(u16),
}

/// The referee playing animation table `table` from its start in his direction (upstream
/// `InitRefereeAnimationTable`): its frame delay, its frames for his direction.
///
/// # Errors
///
/// [`RefereeError`] when his direction is past the table or the table has no frames for it
/// (nothing changed).
pub fn init_referee_animation_table(
    state: &mut MatchState,
    table: AnimTable,
) -> Result<(), RefereeError> {
    let referee = &mut state.sprites[SpriteId::Referee];
    let direction = referee.direction.cast_unsigned();
    if direction >= u16::from(table.frames()) {
        return Err(RefereeError::DirectionPastTable(direction));
    }
    let (delay, arrays) = table.data();
    let array = arrays
        .get(usize::from(direction))
        .copied()
        .flatten()
        .ok_or(RefereeError::NoFrames(direction))?;
    referee.frame_delay = delay;
    referee.frame_indices_table = Pointer::To(FrameRef {
        array,
        element: FIRST_WORD,
    });
    referee.frame_switch_counter = BEFORE_FIRST_FRAME;
    referee.frame_index = BEFORE_FIRST_FRAME;
    referee.cycle_frames_timer = 1;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_engine::ids::FrameArray;

    #[test]
    fn the_table_s_frames_for_the_referee_s_direction_are_set() {
        let mut state = MatchState::default();
        state.sprites[SpriteId::Referee].direction = 8;
        assert_eq!(
            init_referee_animation_table(&mut state, AnimTable::RefWaiting),
            Ok(())
        );
        let referee = &state.sprites[SpriteId::Referee];
        assert_eq!(
            referee.frame_indices_table,
            Pointer::To(FrameRef {
                array: FrameArray::RefStandingFacingDown,
                element: 0
            })
        );
        assert_eq!(
            (
                referee.frame_delay,
                referee.frame_index,
                referee.cycle_frames_timer
            ),
            (5, -1, 1)
        );
        state.sprites[SpriteId::Referee].direction = 12;
        assert_eq!(
            init_referee_animation_table(&mut state, AnimTable::RefWaiting),
            Err(RefereeError::DirectionPastTable(12))
        );
        state.sprites[SpriteId::Referee].direction = -1;
        assert_eq!(
            init_referee_animation_table(&mut state, AnimTable::RefWaiting),
            Err(RefereeError::DirectionPastTable(0xFFFF))
        );
    }

    #[test]
    fn a_direction_of_no_frames_is_upstream_s_halt() {
        let mut state = MatchState::default();
        let (_, arrays) = AnimTable::JumpHeaderHit.data();
        let empty = arrays
            .iter()
            .position(Option::is_none)
            .expect("a null entry");
        let direction = u16::try_from(empty).expect("32");
        state.sprites[SpriteId::Referee].direction = direction.cast_signed();
        assert_eq!(
            init_referee_animation_table(&mut state, AnimTable::JumpHeaderHit),
            Err(RefereeError::NoFrames(direction))
        );
    }
}
