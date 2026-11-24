//! The 16.16 fixed point (upstream include/game_types.h `FixedPoint`): a 32-bit word whose high
//! half is the whole part (signed) and whose low half the fraction, read and written as the
//! whole word (`raw`) or by halves (`s.i`, `s.frac`), as the 68000 did on its big-endian words.

/// The bits of a fixed point's fraction: its low half.
const FRACTION_BITS: u32 = u16::BITS;

/// A 16.16 fixed-point value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fixed(i32);

impl Fixed {
    /// The value of the word `raw` (`.raw`).
    #[must_use]
    pub const fn from_raw(raw: i32) -> Self {
        Self(raw)
    }

    /// The value of the whole part `whole` and the fraction `fraction` (`.s.i`, `.s.frac`).
    #[must_use]
    pub const fn from_parts(whole: i16, fraction: u16) -> Self {
        Self((whole as i32) << FRACTION_BITS | fraction as i32)
    }

    /// Its word (`.raw`).
    #[must_use]
    pub const fn raw(self) -> i32 {
        self.0
    }

    /// Its whole part (`.s.i`): the word's high half.
    #[must_use]
    pub const fn whole(self) -> i16 {
        let [high, low, ..] = self.0.to_be_bytes();
        i16::from_be_bytes([high, low])
    }

    /// Its fraction (`.s.frac`): the word's low half.
    #[must_use]
    pub const fn fraction(self) -> u16 {
        let [.., high, low] = self.0.to_be_bytes();
        u16::from_be_bytes([high, low])
    }

    /// The value with the whole part `whole`, the fraction kept (`.s.i = whole`).
    #[must_use]
    pub const fn with_whole(self, whole: i16) -> Self {
        Self::from_parts(whole, self.fraction())
    }

    /// The value with the fraction `fraction`, the whole part kept (`.s.frac = fraction`).
    #[must_use]
    pub const fn with_fraction(self, fraction: u16) -> Self {
        Self::from_parts(self.whole(), fraction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_point_s_halves_are_its_word_s() {
        let value = Fixed::from_parts(-2, 0x8000);
        assert_eq!(value.raw(), -0x1_8000);
        assert_eq!((value.whole(), value.fraction()), (-2, 0x8000));
        assert_eq!(Fixed::from_raw(0x0003_0001).whole(), 3);
        assert_eq!(Fixed::from_raw(0x0003_0001).fraction(), 1);
        assert_eq!(Fixed::from_raw(-1).whole(), -1);
        assert_eq!(Fixed::from_raw(-1).fraction(), u16::MAX);
    }

    #[test]
    fn a_half_is_set_alone() {
        let value = Fixed::from_parts(7, 0x1234);
        assert_eq!(value.with_whole(-1), Fixed::from_parts(-1, 0x1234));
        assert_eq!(value.with_fraction(9), Fixed::from_parts(7, 9));
        assert!(Fixed::from_raw(-1) < Fixed::from_raw(0));
    }
}
