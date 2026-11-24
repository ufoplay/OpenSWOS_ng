//! The match engine's functions run on a match state (M6 #2b): the state loaded into upstream
//! (`SimState_LoadPortable`), the function called, the state saved back.

use crate::Oracle;
use crate::ffi;

/// An engine function, its arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchFn {
    /// `ResetGoalAttempt`.
    ResetGoalAttempt,
    /// `AllowStatistics`.
    AllowStatistics,
    /// `StatisticsOff`.
    StatisticsOff,
    /// `ClearSaveFlagForGoalSprites`.
    ClearSaveFlagForGoalSprites,
    /// `BumpPlayersLastPlayedHalfAtHalfStart`.
    BumpPlayersAtHalfStart,
    /// `BumpPlayersLastPlayedHalfAtHalfEnd`.
    BumpPlayersAtHalfEnd,
    /// `InitCurrentGoalHighlight`.
    InitCurrentGoalHighlight,
    /// `SortSprites`.
    SortSprites,
    /// `InitDisplaySprites`.
    InitDisplaySprites,
    /// `Sprite_AnimVisible` of the sprite of a slot of `_teamSpritesTable`.
    SpriteAnimVisible(u16),
    /// `Sprite_WalkedOff` of the sprite of a slot of `_teamSpritesTable`.
    SpriteWalkedOff(u16),
    /// `SetBallPosition(x, y)`.
    SetBallPosition(i16, i16),
    /// `ResetBothTeamsPlayerPassingKicking`.
    ResetBothTeamsPassingKicking,
    /// `StopAllPlayers`.
    StopAllPlayers,
    /// `RemoveReferee`.
    RemoveReferee,
    /// `InitAnimatedPatterns`.
    InitAnimatedPatterns,
    /// `InitRefereeAnimationTable` of the animation table of an index of the 33.
    InitRefereeAnimationTable(u8),
}

/// What the match keeps outside the registry that its state reads back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MatchExtra {
    /// `_overlayActiveFlag`.
    pub overlay_active: u16,
}

impl Oracle {
    /// `function` run on the match state of portable bytes `state` (both tiers) and `extra`, the
    /// match having a long bench and a mod's words or not, game style `style` (its upstream code)
    /// applied: the state's bytes and extra after
    /// it and the function's answer (0 for none), none when upstream refuses the state.
    #[must_use]
    pub fn match_call(
        &mut self,
        (state, extra): (&[u8], MatchExtra),
        (shape, style): ((bool, bool), u8),
        function: MatchFn,
    ) -> Option<(Vec<u8>, MatchExtra, i64)> {
        ffi::match_call::call((state, extra), (shape, style), function)
    }
}
