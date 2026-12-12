//! A long's low half, as a word-sized store of one keeps it.

/// The low word of `value`.
#[must_use]
pub const fn low_word(value: u32) -> u16 {
    let [low, high, ..] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// The low half of `value`, signed.
#[must_use]
pub const fn low_half(value: i32) -> i16 {
    low_word(value.cast_unsigned()).cast_signed()
}

/// A count as upstream walks it: below 1, none.
#[must_use]
pub fn walked(count: i16) -> usize {
    usize::try_from(count).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{low_half, low_word, walked};

    proptest! {
        #[test]
        fn the_high_half_is_dropped(value in any::<u32>()) {
            prop_assert_eq!(u32::from(low_word(value)), value % (1 << u16::BITS));
            prop_assert_eq!(low_half(value.cast_signed()).cast_unsigned(), low_word(value));
        }
    }

    #[test]
    fn a_count_below_one_walks_none() {
        assert_eq!([-1, 0, 1, i16::MAX].map(walked), [0, 0, 1, 0x7FFF]);
    }
}
