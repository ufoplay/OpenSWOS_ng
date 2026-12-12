//! A draw scaled to a range.

/// The bits of a draw, dropped once it is scaled: a draw is one of 256.
const DRAW_BITS: u32 = u8::BITS;

/// `draw` (0 to 255) scaled to `0..range`: upstream's `(uint32_t)Rand() * range >> 8`.
#[must_use]
pub const fn scaled(draw: u16, range: u32) -> u32 {
    (draw as u32).wrapping_mul(range) >> DRAW_BITS
}

/// `draw` scaled to `0..range` in words: upstream's `(uint16_t)(Rand() * range) >> 8`, whose
/// product past a word loses its high bits.
#[must_use]
pub const fn scaled_word(draw: u16, range: u16) -> u16 {
    draw.wrapping_mul(range) >> DRAW_BITS
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{scaled, scaled_word};

    proptest! {
        #[test]
        fn a_scaled_draw_is_within_the_range(draw in 0u16..256, range in 1u16..=u16::MAX) {
            prop_assert!(scaled(draw, u32::from(range)) < u32::from(range));
        }

        #[test]
        fn words_agree_while_the_product_is_a_word(draw in 0u16..256, range in 0u16..=256) {
            prop_assert_eq!(u32::from(scaled_word(draw, range)), scaled(draw, u32::from(range)));
        }
    }

    #[test]
    fn a_word_s_product_loses_its_high_bits() {
        assert_eq!(scaled(255, 1000), 996);
        assert_eq!(scaled_word(255, 1000), 996 - 3 * 256);
    }
}
