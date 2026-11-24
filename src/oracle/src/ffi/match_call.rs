//! The engine's functions run on a loaded match state (`crate::match_call`).

use super::bindings::game_state_c as game_state;
use super::sim_state;
use crate::match_call::{MatchExtra, MatchFn};

/// Both tiers of the match state (`SIM_TIER_ALL`).
const ALL_TIERS: u32 = 3;

/// `function` run on the state `state` and `extra`: its bytes and extra after, none when
/// upstream refuses it.
pub(crate) fn call(
    (state, extra): (&[u8], MatchExtra),
    shape: (bool, bool),
    function: MatchFn,
) -> Option<(Vec<u8>, MatchExtra)> {
    sim_state::load(state, ALL_TIERS, shape)?;
    // SAFETY: upstream's functions over the globals the load wrote; a plain write of a global.
    unsafe {
        game_state::_overlayActiveFlag = extra.overlay_active;
        match function {
            MatchFn::ResetGoalAttempt => game_state::ResetGoalAttempt(),
            MatchFn::AllowStatistics => game_state::AllowStatistics(),
            MatchFn::StatisticsOff => game_state::StatisticsOff(),
            MatchFn::ClearSaveFlagForGoalSprites => game_state::ClearSaveFlagForGoalSprites(),
            MatchFn::BumpPlayersAtHalfStart => {
                game_state::BumpPlayersLastPlayedHalfAtHalfStart();
            }
            MatchFn::BumpPlayersAtHalfEnd => game_state::BumpPlayersLastPlayedHalfAtHalfEnd(),
            MatchFn::InitCurrentGoalHighlight => game_state::InitCurrentGoalHighlight(),
        }
    }
    // SAFETY: a plain read of a global.
    let overlay_active = unsafe { game_state::_overlayActiveFlag };
    Some((sim_state::save(ALL_TIERS), MatchExtra { overlay_active }))
}
