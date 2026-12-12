//! The Mod's generator (dplay.c `dp_below`, gplay.c's `below`): a linear congruential
//! generator, a draw below a bound by the high half of its state.
//!
//! Copyright (c) 2026 Davide Lorigliola, Ben Baker. MIT licence (`LICENSE-MIT` beside this
//! module).

/// The generator's multiplier.
const MULTIPLIER: u32 = 1_103_515_245;

/// Its increment.
const INCREMENT: u32 = 12_345;

/// How far its state is shifted, and a draw's product.
const DRAW_SHIFT: u32 = 16;

/// The next draw below `bound`, `state` stepped. Faithful to the original: the product wraps
/// past 32 bits.
pub(crate) fn below(state: &mut u32, bound: u32) -> u32 {
    step(state);
    ((*state >> DRAW_SHIFT).wrapping_mul(bound)) >> DRAW_SHIFT
}

/// The next draw below `bound`, its product 64 bits wide (gplay.c `cd_below`: a bound past
/// 16 bits draws below it).
pub(crate) fn below_wide(state: &mut u32, bound: u32) -> u32 {
    step(state);
    let draw = (u64::from(*state >> DRAW_SHIFT) * u64::from(bound)) >> DRAW_SHIFT;
    u32::try_from(draw).expect("a draw below a 32-bit bound")
}

/// The generator stepped.
pub(crate) fn step(state: &mut u32) {
    *state = state.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT);
}

/// The seed's multiplier over the tables, over the entrants' team words.
pub(crate) const SEED_MULTIPLIER: u32 = 31;

/// The odds in 100 of a single match level.
pub(crate) const LEVEL_SINGLE: u32 = 22;

/// The odds in 100 of two legs level.
pub(crate) const LEVEL_LEGS: u32 = 12;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draw_is_the_high_half_scaled() {
        // From 0: the state the increment, its high half 0, a draw of 0.
        let mut state = 0;
        assert_eq!(below(&mut state, 100), 0);
        assert_eq!(state, 12_345);
        let mut state = 1;
        let draw = below(&mut state, 256);
        assert!(draw < 256);
        assert_eq!(state, 1_103_515_245 + 12_345);
    }

    #[test]
    fn a_wide_draw_keeps_a_bound_past_16_bits() {
        // State 0 steps to 12345 + 1103515245 * 12345 (mod 2^32); its high half's product with
        // a bound of 2^31 wraps in the narrow draw, not in the wide.
        let (mut narrow, mut wide) = (12_345, 12_345);
        let bound = 1 << 31;
        let high = 12_345u32.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT) >> DRAW_SHIFT;
        assert_eq!(
            below(&mut narrow, bound),
            high.wrapping_mul(bound) >> DRAW_SHIFT
        );
        assert_eq!(below_wide(&mut wide, bound), high << (31 - DRAW_SHIFT));
        assert_eq!(narrow, wide);
        let mut small = (12_345, 12_345);
        assert_eq!(below(&mut small.0, 100), below_wide(&mut small.1, 100));
    }
}
