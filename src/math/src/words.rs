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

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{low_half, low_word};

    proptest! {
        #[test]
        fn the_high_half_is_dropped(value in any::<u32>()) {
            prop_assert_eq!(u32::from(low_word(value)), value % (1 << u16::BITS));
            prop_assert_eq!(low_half(value.cast_signed()).cast_unsigned(), low_word(value));
        }
    }
}
