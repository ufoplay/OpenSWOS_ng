//! The engine's functions run on a loaded match state (`crate::match_call`).

use super::bindings::game_state_c as game_state;
use super::bindings::match_setup_c as setup;
use super::bindings::referee_c as referee;
use super::bindings::sim_state_c as sim;
use super::bindings::sprites_c as sprites;
use super::{sim_state, style};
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

/// The animation table of index `table` of the 33 (`SIM_ANIM_TABLES`).
///
/// # Safety
///
/// A plain address of a global.
unsafe fn anim_table(table: u8) -> *mut u8 {
    match table {
        0 => (&raw mut sim::_aboutToThrowInAnimTable).cast(),
        1 => (&raw mut sim::_goalieCatchingBallAnimTable).cast(),
        2 => (&raw mut sim::_goalieDeflectBallAnimTable).cast(),
        3 => (&raw mut sim::_goalieDiveHighHoldAnimTable).cast(),
        4 => (&raw mut sim::_goalieDiveLandAnimTable).cast(),
        5 => (&raw mut sim::_goalieGoalKickAnimTable).cast(),
        6 => (&raw mut sim::_jumpHeaderAttemptAnimTable).cast(),
        7 => (&raw mut sim::_jumpHeaderHitAnimTable).cast(),
        8 => (&raw mut sim::_leftGoalieJumpingHighAnimTable).cast(),
        9 => (&raw mut sim::_leftGoalieJumpingLowAnimTable).cast(),
        10 => (&raw mut sim::_plGetting2ndYellowCardAnimTable).cast(),
        11 => (&raw mut sim::_plGettingRedCardAnimTable).cast(),
        12 => (&raw mut sim::_plGettingYellowCardAnimTable).cast(),
        13 => (&raw mut sim::_plInjuredAnimTable).cast(),
        14 => (&raw mut sim::_plTacklingAnimTable).cast(),
        15 => (&raw mut sim::_plTacklingAnimTable_2).cast(),
        16 => (&raw mut sim::_playerLosingReactionAnimTable).cast(),
        17 => (&raw mut sim::_playerNormalStandingAnimTable).cast(),
        18 => (&raw mut sim::_playerRunningAnimTable).cast(),
        19 => (&raw mut sim::_playerTackledAnimTable).cast(),
        20 => (&raw mut sim::_playerWinningReactionAnimTable).cast(),
        21 => (&raw mut sim::_refComingAnimTable).cast(),
        22 => (&raw mut sim::_refRedCardAnimTable).cast(),
        23 => (&raw mut sim::_refSecondYellowAnimTable).cast(),
        24 => (&raw mut sim::_refWaitingAnimTable).cast(),
        25 => (&raw mut sim::_refYellowCardAnimTable).cast(),
        26 => (&raw mut sim::_rightGoalieJumpingHighAnimTable).cast(),
        27 => (&raw mut sim::_rightGoalieJumpingLowAnimTable).cast(),
        28 => (&raw mut sim::_staticHeaderAimAnimTable).cast(),
        29 => (&raw mut sim::_staticHeaderAttemptAnimTable).cast(),
        30 => (&raw mut sim::_staticHeaderHitAnimTable).cast(),
        31 => (&raw mut sim::_throwInKickAnimTable).cast(),
        32 => (&raw mut sim::_throwInPassAnimTable).cast(),
        _ => panic!("no animation table {table}"),
    }
}

/// `function` run on the state `state` and `extra`: its bytes and extra after and its answer,
/// none when upstream refuses it.
pub(crate) fn call(
    (state, extra): (&[u8], MatchExtra),
    (shape, game_style): ((bool, bool), u8),
    function: MatchFn,
) -> Option<(Vec<u8>, MatchExtra, i64)> {
    style::set_style(i32::from(game_style));
    style::apply_game_style();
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
            MatchFn::SetBallPosition(x, y) => setup::SetBallPosition(x, y),
            MatchFn::ResetBothTeamsPassingKicking => setup::ResetBothTeamsPlayerPassingKicking(),
            MatchFn::StopAllPlayers => setup::StopAllPlayers(),
            MatchFn::RemoveReferee => setup::RemoveReferee(),
            MatchFn::InitAnimatedPatterns => setup::InitAnimatedPatterns(),
            MatchFn::InitRefereeAnimationTable(table) => {
                referee::InitRefereeAnimationTable(anim_table(table));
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
