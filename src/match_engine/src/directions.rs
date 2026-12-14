//! The directions: an eighth of a turn (0 up the pitch, clockwise to 7), and a full direction
//! (256 a turn).

/// The directions a sprite faces, a ball's table lists.
pub(crate) const DIRECTIONS: usize = 8;

/// A direction's bits, which a turn is measured in (`& 7`).
pub(crate) const DIRECTION_MASK: i16 = 7;

/// A turn of half the compass.
pub(crate) const HALF_TURN: i16 = 4;

/// No direction: none held, none allowed, a ball not moving.
pub(crate) const NO_DIRECTION: i16 = -1;

/// An eighth of a turn in a full direction's units (`* 32`).
pub(crate) const EIGHTH: i16 = 32;

/// The shift of a full direction to its eighth.
pub(crate) const EIGHTH_SHIFT: u32 = 5;

/// Half an eighth of a turn, which rounds a full direction to the nearest eighth.
pub(crate) const HALF_EIGHTH: u16 = 16;

/// A full direction's byte.
pub(crate) const FULL_TURN_MASK: u16 = 0xFF;

/// The directions down the pitch, towards the bottom goal.
pub(crate) const DOWN_THE_PITCH: [i16; 3] = [3, 4, 5];

/// Half a turn in a full direction's units.
pub(crate) const FULL_HALF_TURN: u16 = 128;

/// The eighth of a turn full direction `full` is in, by its byte.
pub(crate) const fn eighth_of(full: u16) -> i16 {
    ((full & FULL_TURN_MASK) >> EIGHTH_SHIFT).cast_signed()
}

/// The eighth of a turn full direction `full` rounds to.
pub(crate) const fn nearest_eighth(full: u16) -> i16 {
    eighth_of(full.wrapping_add(HALF_EIGHTH))
}

/// Direction `facing` as a full direction.
pub(crate) const fn full_of(facing: i16) -> u16 {
    facing.cast_unsigned() << EIGHTH_SHIFT
}

/// Whether `flags`, a bit a direction, hold `direction` (upstream `(1 << direction) & flags`).
/// Faithful to the original: the shift's count is its 5 low bits, as the x86 build shifts.
pub(crate) fn turn_allowed(flags: u8, direction: i16) -> bool {
    1_i32.wrapping_shl(u32::from(direction.cast_unsigned())) & i32::from(flags) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flags_hold_a_direction_by_its_bit() {
        for direction in 0..=DIRECTION_MASK {
            let only = 1 << direction;
            assert!(turn_allowed(only, direction));
            assert!(!turn_allowed(!only, direction));
        }
        assert!(!turn_allowed(u8::MAX, NO_DIRECTION), "the 32nd bit");
    }

    #[test]
    fn a_full_direction_is_in_one_eighth_and_rounds_to_the_nearest() {
        assert_eq!([0, 15, 16, 31, 32, 255].map(eighth_of), [0, 0, 0, 0, 1, 7]);
        assert_eq!(
            [0, 15, 16, 31, 32, 239, 240, 255].map(nearest_eighth),
            [0, 0, 1, 1, 1, 7, 0, 0]
        );
        // Only the byte counts.
        assert_eq!(eighth_of(0x0140), 2);
        for facing in 0..=DIRECTION_MASK {
            assert_eq!(nearest_eighth(full_of(facing)), facing);
            assert_eq!(
                eighth_of(full_of(facing) + FULL_HALF_TURN),
                facing ^ HALF_TURN
            );
        }
    }
}
