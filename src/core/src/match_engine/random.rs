//! The match's random draws (upstream src/random.c `Rand`): the first generator's next value, 0 to
//! 255, or a recording's fixed value.

use super::rules::MatchRules;
use super::state::MatchState;

/// The first generator's next value, or the match's fixed value, which does not move it
/// (upstream `Rand`).
pub fn rand(state: &mut MatchState, rules: &MatchRules) -> u16 {
    rules
        .fixed_random
        .map_or_else(|| state.generators.primary.next_value(), u16::from)
}

/// The second generator's next value, 0 to 255, or a recording's fixed value (upstream `Rand2`).
pub fn rand2(state: &mut MatchState, rules: &MatchRules) -> u16 {
    rules
        .fixed_random
        .map_or_else(|| state.generators.secondary.next_value(), u16::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_value_holds_the_generator() {
        let mut state = MatchState::default();
        let mut free = state.clone();
        let fixed = MatchRules {
            fixed_random: Some(7),
            ..MatchRules::default()
        };
        assert_eq!(rand(&mut state, &fixed), 7);
        assert_eq!(state, MatchState::default(), "not moved");
        let drawn = free.generators.primary.clone().next_value();
        assert_eq!(rand(&mut free, &MatchRules::default()), drawn);
    }
}
