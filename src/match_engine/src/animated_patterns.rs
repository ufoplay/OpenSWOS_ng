//! The crowd's animated patterns (upstream src/animated_patterns.c): the crowd's frame (`frame`,
//! `DrawAnimatedPatterns`); the fans calmed after a goal (`ResetAnimatedPatternsForBothTeams`):
//! each fan tile of the stands shown in its animated picture back to its still one, no pattern
//! animating. The drawn copy of the tiles (`set_drawn_tile`) is the view's.

mod frame;

pub use frame::*;

use super::portable::TileSlot;
use super::rules::MatchRules;
use super::state::MatchState;

/// The last fan tile (upstream include/display.h `MAX_FAN_TILE_INDEX`).
const LAST_FAN_TILE: u16 = 22;

/// No pattern animating (`_animatedPatterns`' -1).
pub(crate) const NO_PATTERN: u16 = 0xFFFF;

/// The fan tile of `slot` calmed: an animated (even) fan tile to its still one before it.
fn calmed(slot: TileSlot) -> TileSlot {
    match slot.0 {
        Some(tile) if tile != 0 && tile <= LAST_FAN_TILE && tile % 2 == 0 => {
            TileSlot(Some(tile - 1))
        }
        Some(_) | None => slot,
    }
}

/// Both stands' fans calmed, outside training (upstream `ResetAnimatedPatternsForBothTeams`).
pub fn reset_animated_patterns_for_both_teams(state: &mut MatchState, rules: &MatchRules) {
    if rules.training {
        return;
    }
    let animation = &mut state.animation;
    for slot in animation
        .pitch_dat_buffer_top_fans
        .iter_mut()
        .chain(animation.pitch_dat_buffer_bottom_fans.iter_mut())
    {
        *slot = calmed(*slot);
    }
    animation.animated_patterns = [NO_PATTERN; super::state::ANIMATED_PATTERNS_LEN];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_animated_fan_tile_calms() {
        assert_eq!(calmed(TileSlot(Some(4))), TileSlot(Some(3)));
        assert_eq!(calmed(TileSlot(Some(3))), TileSlot(Some(3)));
        assert_eq!(calmed(TileSlot(Some(0))), TileSlot(Some(0)));
        assert_eq!(calmed(TileSlot(Some(24))), TileSlot(Some(24)));
        assert_eq!(calmed(TileSlot(Some(22))), TileSlot(Some(21)));
        assert_eq!(calmed(TileSlot(None)), TileSlot(None));
    }

    #[test]
    fn training_leaves_the_fans() {
        let mut state = MatchState::default();
        state.animation.pitch_dat_buffer_top_fans[0] = TileSlot(Some(2));
        let training = MatchRules {
            training: true,
            ..MatchRules::default()
        };
        reset_animated_patterns_for_both_teams(&mut state, &training);
        assert_eq!(
            state.animation.pitch_dat_buffer_top_fans[0],
            TileSlot(Some(2))
        );
        reset_animated_patterns_for_both_teams(&mut state, &MatchRules::default());
        assert_eq!(
            state.animation.pitch_dat_buffer_top_fans[0],
            TileSlot(Some(1))
        );
        assert_eq!(state.animation.animated_patterns, [NO_PATTERN; 8]);
    }
}
