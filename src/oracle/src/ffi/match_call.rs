//! The engine's functions run on a loaded match state (`crate::match_call`).

use super::bindings::game_state_c as game_state;
use super::bindings::sim_state_c as sim;
use super::bindings::sprites_c as sprites;
use super::sim_state;
use crate::match_call::{MatchExtra, MatchFn};

/// Both tiers of the match state (`SIM_TIER_ALL`).
const ALL_TIERS: u32 = 3;

/// The sprite at slot `slot` of `_teamSpritesTable`.
///
/// # Safety
///
/// `slot` is within the table.
unsafe fn sprite(slot: u16) -> *mut sprites::Sprite {
    // SAFETY: the caller's; the table holds a sprite at each slot before its sentinel.
    unsafe {
        (&raw const sim::_teamSpritesTable)
            .cast::<*mut sprites::Sprite>()
            .add(usize::from(slot))
            .read()
    }
}

/// `function` run on the state `state` and `extra`: its bytes and extra after and its answer,
/// none when upstream refuses it.
pub(crate) fn call(
    (state, extra): (&[u8], MatchExtra),
    shape: (bool, bool),
    function: MatchFn,
) -> Option<(Vec<u8>, MatchExtra, i64)> {
    sim_state::load(state, ALL_TIERS, shape)?;
    // SAFETY: upstream's functions over the globals the load wrote; a plain write of a global.
    let answer = unsafe {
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
            MatchFn::SortSprites => sprites::SortSprites(),
            MatchFn::InitDisplaySprites => sprites::InitDisplaySprites(),
            MatchFn::SpriteAnimVisible(slot) => {
                return answered(i64::from(sprites::Sprite_AnimVisible(sprite(slot))));
            }
            MatchFn::SpriteWalkedOff(slot) => {
                return answered(i64::from(sprites::Sprite_WalkedOff(
                    sprite(slot),
                    std::ptr::null(),
                )));
            }
        }
        0
    };
    answered(answer)
}

/// The state saved after a call, its extra and `answer`.
fn answered(answer: i64) -> Option<(Vec<u8>, MatchExtra, i64)> {
    // SAFETY: a plain read of a global.
    let overlay_active = unsafe { game_state::_overlayActiveFlag };
    Some((
        sim_state::save(ALL_TIERS),
        MatchExtra { overlay_active },
        answer,
    ))
}
