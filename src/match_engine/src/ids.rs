//! The static tables match state points into, numbered (upstream src/sim_state_ids.h, which
//! upstream's scripts/gen_sim_state_ids.py generates): a pointer into one travels as its
//! table's place in these lists ([`super::portable`]). The animation tables, each its frames
//! at most (`AnimTable`: 32; `AnimTable_20`, `_12`, `_8`); the frame-index arrays, each its
//! length in words.

/// The animation tables, in identity order.
pub const ANIM_TABLES: usize = 33;

/// The frame-index arrays, in identity order.
pub(crate) const FRAME_ARRAYS: usize = 268;

/// A standard animation table's frames (`AnimTable`).
const STANDARD_FRAMES: u8 = 32;

/// An `AnimTable_20`'s frames.
const FRAMES_20: u8 = 20;

/// An `AnimTable_12`'s frames.
const FRAMES_12: u8 = 12;

/// An `AnimTable_8`'s frames.
const FRAMES_8: u8 = 8;

/// An animation table a sprite plays (`SIM_ANIM_TABLES`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AnimTable {
    /// `_aboutToThrowInAnimTable`.
    AboutToThrowIn,
    /// `_goalieCatchingBallAnimTable`.
    GoalieCatchingBall,
    /// `_goalieDeflectBallAnimTable`.
    GoalieDeflectBall,
    /// `_goalieDiveHighHoldAnimTable`.
    GoalieDiveHighHold,
    /// `_goalieDiveLandAnimTable`.
    GoalieDiveLand,
    /// `_goalieGoalKickAnimTable`.
    GoalieGoalKick,
    /// `_jumpHeaderAttemptAnimTable`.
    JumpHeaderAttempt,
    /// `_jumpHeaderHitAnimTable`.
    JumpHeaderHit,
    /// `_leftGoalieJumpingHighAnimTable`.
    LeftGoalieJumpingHigh,
    /// `_leftGoalieJumpingLowAnimTable`.
    LeftGoalieJumpingLow,
    /// `_plGetting2ndYellowCardAnimTable`.
    PlGetting2ndYellowCard,
    /// `_plGettingRedCardAnimTable`.
    PlGettingRedCard,
    /// `_plGettingYellowCardAnimTable`.
    PlGettingYellowCard,
    /// `_plInjuredAnimTable`.
    PlInjured,
    /// `_plTacklingAnimTable`.
    PlTackling,
    /// `_plTacklingAnimTable_2`.
    PlTackling2,
    /// `_playerLosingReactionAnimTable`.
    PlayerLosingReaction,
    /// `_playerNormalStandingAnimTable`.
    PlayerNormalStanding,
    /// `_playerRunningAnimTable`.
    PlayerRunning,
    /// `_playerTackledAnimTable`.
    PlayerTackled,
    /// `_playerWinningReactionAnimTable`.
    PlayerWinningReaction,
    /// `_refComingAnimTable`.
    RefComing,
    /// `_refRedCardAnimTable`.
    RefRedCard,
    /// `_refSecondYellowAnimTable`.
    RefSecondYellow,
    /// `_refWaitingAnimTable`.
    RefWaiting,
    /// `_refYellowCardAnimTable`.
    RefYellowCard,
    /// `_rightGoalieJumpingHighAnimTable`.
    RightGoalieJumpingHigh,
    /// `_rightGoalieJumpingLowAnimTable`.
    RightGoalieJumpingLow,
    /// `_staticHeaderAimAnimTable`.
    StaticHeaderAim,
    /// `_staticHeaderAttemptAnimTable`.
    StaticHeaderAttempt,
    /// `_staticHeaderHitAnimTable`.
    StaticHeaderHit,
    /// `_throwInKickAnimTable`.
    ThrowInKick,
    /// `_throwInPassAnimTable`.
    ThrowInPass,
}

impl AnimTable {
    /// Every table, in identity order.
    pub const ALL: [Self; ANIM_TABLES] = [
        Self::AboutToThrowIn,
        Self::GoalieCatchingBall,
        Self::GoalieDeflectBall,
        Self::GoalieDiveHighHold,
        Self::GoalieDiveLand,
        Self::GoalieGoalKick,
        Self::JumpHeaderAttempt,
        Self::JumpHeaderHit,
        Self::LeftGoalieJumpingHigh,
        Self::LeftGoalieJumpingLow,
        Self::PlGetting2ndYellowCard,
        Self::PlGettingRedCard,
        Self::PlGettingYellowCard,
        Self::PlInjured,
        Self::PlTackling,
        Self::PlTackling2,
        Self::PlayerLosingReaction,
        Self::PlayerNormalStanding,
        Self::PlayerRunning,
        Self::PlayerTackled,
        Self::PlayerWinningReaction,
        Self::RefComing,
        Self::RefRedCard,
        Self::RefSecondYellow,
        Self::RefWaiting,
        Self::RefYellowCard,
        Self::RightGoalieJumpingHigh,
        Self::RightGoalieJumpingLow,
        Self::StaticHeaderAim,
        Self::StaticHeaderAttempt,
        Self::StaticHeaderHit,
        Self::ThrowInKick,
        Self::ThrowInPass,
    ];

    /// Its upstream name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::AboutToThrowIn => "_aboutToThrowInAnimTable",
            Self::GoalieCatchingBall => "_goalieCatchingBallAnimTable",
            Self::GoalieDeflectBall => "_goalieDeflectBallAnimTable",
            Self::GoalieDiveHighHold => "_goalieDiveHighHoldAnimTable",
            Self::GoalieDiveLand => "_goalieDiveLandAnimTable",
            Self::GoalieGoalKick => "_goalieGoalKickAnimTable",
            Self::JumpHeaderAttempt => "_jumpHeaderAttemptAnimTable",
            Self::JumpHeaderHit => "_jumpHeaderHitAnimTable",
            Self::LeftGoalieJumpingHigh => "_leftGoalieJumpingHighAnimTable",
            Self::LeftGoalieJumpingLow => "_leftGoalieJumpingLowAnimTable",
            Self::PlGetting2ndYellowCard => "_plGetting2ndYellowCardAnimTable",
            Self::PlGettingRedCard => "_plGettingRedCardAnimTable",
            Self::PlGettingYellowCard => "_plGettingYellowCardAnimTable",
            Self::PlInjured => "_plInjuredAnimTable",
            Self::PlTackling => "_plTacklingAnimTable",
            Self::PlTackling2 => "_plTacklingAnimTable_2",
            Self::PlayerLosingReaction => "_playerLosingReactionAnimTable",
            Self::PlayerNormalStanding => "_playerNormalStandingAnimTable",
            Self::PlayerRunning => "_playerRunningAnimTable",
            Self::PlayerTackled => "_playerTackledAnimTable",
            Self::PlayerWinningReaction => "_playerWinningReactionAnimTable",
            Self::RefComing => "_refComingAnimTable",
            Self::RefRedCard => "_refRedCardAnimTable",
            Self::RefSecondYellow => "_refSecondYellowAnimTable",
            Self::RefWaiting => "_refWaitingAnimTable",
            Self::RefYellowCard => "_refYellowCardAnimTable",
            Self::RightGoalieJumpingHigh => "_rightGoalieJumpingHighAnimTable",
            Self::RightGoalieJumpingLow => "_rightGoalieJumpingLowAnimTable",
            Self::StaticHeaderAim => "_staticHeaderAimAnimTable",
            Self::StaticHeaderAttempt => "_staticHeaderAttemptAnimTable",
            Self::StaticHeaderHit => "_staticHeaderHitAnimTable",
            Self::ThrowInKick => "_throwInKickAnimTable",
            Self::ThrowInPass => "_throwInPassAnimTable",
        }
    }

    /// Its frames at most.
    #[must_use]
    pub const fn frames(self) -> u8 {
        match self {
            Self::AboutToThrowIn
            | Self::GoalieCatchingBall
            | Self::GoalieDeflectBall
            | Self::GoalieDiveHighHold
            | Self::GoalieDiveLand
            | Self::GoalieGoalKick
            | Self::JumpHeaderAttempt
            | Self::JumpHeaderHit
            | Self::LeftGoalieJumpingHigh
            | Self::LeftGoalieJumpingLow
            | Self::PlGetting2ndYellowCard
            | Self::PlGettingRedCard
            | Self::PlGettingYellowCard
            | Self::PlInjured
            | Self::PlTackling
            | Self::PlayerLosingReaction
            | Self::PlayerNormalStanding
            | Self::PlayerRunning
            | Self::PlayerWinningReaction
            | Self::RightGoalieJumpingHigh
            | Self::RightGoalieJumpingLow
            | Self::StaticHeaderAim
            | Self::StaticHeaderAttempt
            | Self::StaticHeaderHit
            | Self::ThrowInKick
            | Self::ThrowInPass => STANDARD_FRAMES,
            Self::PlTackling2 | Self::PlayerTackled => FRAMES_20,
            Self::RefComing | Self::RefRedCard | Self::RefSecondYellow | Self::RefYellowCard => {
                FRAMES_8
            }
            Self::RefWaiting => FRAMES_12,
        }
    }
}

/// A frame-index array a sprite steps through (`SIM_FRAME_ARRAYS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum FrameArray {
    /// `_aboutToThrowInTeam1DownFrames` (7 words).
    AboutToThrowInTeam1Down,
    /// `_aboutToThrowInTeam1DownLeftFrames` (7 words).
    AboutToThrowInTeam1DownLeft,
    /// `_aboutToThrowInTeam1DownRightFrames` (7 words).
    AboutToThrowInTeam1DownRight,
    /// `_aboutToThrowInTeam1LeftFrames` (7 words).
    AboutToThrowInTeam1Left,
    /// `_aboutToThrowInTeam1RightFrames` (7 words).
    AboutToThrowInTeam1Right,
    /// `_aboutToThrowInTeam1UpFrames` (7 words).
    AboutToThrowInTeam1Up,
    /// `_aboutToThrowInTeam1UpLeftFrames` (7 words).
    AboutToThrowInTeam1UpLeft,
    /// `_aboutToThrowInTeam1UpRightFrames` (7 words).
    AboutToThrowInTeam1UpRight,
    /// `_aboutToThrowInTeam2DownFrames` (7 words).
    AboutToThrowInTeam2Down,
    /// `_aboutToThrowInTeam2DownLeftFrames` (7 words).
    AboutToThrowInTeam2DownLeft,
    /// `_aboutToThrowInTeam2DownRightFrames` (7 words).
    AboutToThrowInTeam2DownRight,
    /// `_aboutToThrowInTeam2LeftFrames` (7 words).
    AboutToThrowInTeam2Left,
    /// `_aboutToThrowInTeam2RightFrames` (7 words).
    AboutToThrowInTeam2Right,
    /// `_aboutToThrowInTeam2UpFrames` (7 words).
    AboutToThrowInTeam2Up,
    /// `_aboutToThrowInTeam2UpLeftFrames` (7 words).
    AboutToThrowInTeam2UpLeft,
    /// `_aboutToThrowInTeam2UpRightFrames` (7 words).
    AboutToThrowInTeam2UpRight,
    /// `_ballMovingFrameIndices` (5 words).
    BallMovingFrameIndices,
    /// `_ballStaticFrameIndices` (3 words).
    BallStaticFrameIndices,
    /// `_goalie1CatchBallFacingDownFrames` (10 words).
    Goalie1CatchBallFacingDown,
    /// `_goalie1CatchBallFacingUpFrames` (10 words).
    Goalie1CatchBallFacingUp,
    /// `_goalie1DeflectBallFacingDownFrames` (6 words).
    Goalie1DeflectBallFacingDown,
    /// `_goalie1DeflectBallFacingUpFrames` (6 words).
    Goalie1DeflectBallFacingUp,
    /// `_goalie1DiveLandFacingDownFrames` (6 words).
    Goalie1DiveLandFacingDown,
    /// `_goalie1DiveLandFacingUpFrames` (6 words).
    Goalie1DiveLandFacingUp,
    /// `_goalie1GoalKickLeftFrames` (13 words).
    Goalie1GoalKickLeft,
    /// `_goalie1GoalKickRightFrames` (13 words).
    Goalie1GoalKickRight,
    /// `_goalie1HighDiveHoldLeftFrames` (13 words).
    Goalie1HighDiveHoldLeft,
    /// `_goalie1HighDiveHoldRightFrames` (13 words).
    Goalie1HighDiveHoldRight,
    /// `_goalie1HighDiveReachLeftFaceDownFrames` (13 words).
    Goalie1HighDiveReachLeftFaceDown,
    /// `_goalie1HighDiveReachLeftFaceUpFrames` (13 words).
    Goalie1HighDiveReachLeftFaceUp,
    /// `_goalie1HighDiveReachRightFaceDownFrames` (13 words).
    Goalie1HighDiveReachRightFaceDown,
    /// `_goalie1HighDiveReachRightFaceUpFrames` (13 words).
    Goalie1HighDiveReachRightFaceUp,
    /// `_goalie1LowDiveLeftFaceDownFrames` (13 words).
    Goalie1LowDiveLeftFaceDown,
    /// `_goalie1LowDiveLeftFaceUpFrames` (13 words).
    Goalie1LowDiveLeftFaceUp,
    /// `_goalie1LowDiveRightFaceDownFrames` (13 words).
    Goalie1LowDiveRightFaceDown,
    /// `_goalie1LowDiveRightFaceUpFrames` (13 words).
    Goalie1LowDiveRightFaceUp,
    /// `_goalie1StandingFacingDownFrames` (2 words).
    Goalie1StandingFacingDown,
    /// `_goalie1StandingFacingDownLeftFrames` (2 words).
    Goalie1StandingFacingDownLeft,
    /// `_goalie1StandingFacingDownRightFrames` (2 words).
    Goalie1StandingFacingDownRight,
    /// `_goalie1StandingFacingLeftFrames` (2 words).
    Goalie1StandingFacingLeft,
    /// `_goalie1StandingFacingRightFrames` (2 words).
    Goalie1StandingFacingRight,
    /// `_goalie1StandingFacingUpFrames` (2 words).
    Goalie1StandingFacingUp,
    /// `_goalie1StandingFacingUpLeftFrames` (2 words).
    Goalie1StandingFacingUpLeft,
    /// `_goalie1StandingFacingUpRightFrames` (2 words).
    Goalie1StandingFacingUpRight,
    /// `_goalie2CatchBallFacingDownFrames` (10 words).
    Goalie2CatchBallFacingDown,
    /// `_goalie2CatchBallFacingUpFrames` (10 words).
    Goalie2CatchBallFacingUp,
    /// `_goalie2DeflectBallFacingDownFrames` (6 words).
    Goalie2DeflectBallFacingDown,
    /// `_goalie2DeflectBallFacingUpFrames` (6 words).
    Goalie2DeflectBallFacingUp,
    /// `_goalie2DiveLandFacingDownFrames` (6 words).
    Goalie2DiveLandFacingDown,
    /// `_goalie2DiveLandFacingUpFrames` (6 words).
    Goalie2DiveLandFacingUp,
    /// `_goalie2GoalKickLeftFrames` (13 words).
    Goalie2GoalKickLeft,
    /// `_goalie2GoalKickRightFrames` (13 words).
    Goalie2GoalKickRight,
    /// `_goalie2HighDiveHoldLeftFrames` (13 words).
    Goalie2HighDiveHoldLeft,
    /// `_goalie2HighDiveHoldRightFrames` (13 words).
    Goalie2HighDiveHoldRight,
    /// `_goalie2HighDiveReachLeftFaceDownFrames` (13 words).
    Goalie2HighDiveReachLeftFaceDown,
    /// `_goalie2HighDiveReachLeftFaceUpFrames` (13 words).
    Goalie2HighDiveReachLeftFaceUp,
    /// `_goalie2HighDiveReachRightFaceDownFrames` (13 words).
    Goalie2HighDiveReachRightFaceDown,
    /// `_goalie2HighDiveReachRightFaceUpFrames` (13 words).
    Goalie2HighDiveReachRightFaceUp,
    /// `_goalie2LowDiveLeftFaceDownFrames` (13 words).
    Goalie2LowDiveLeftFaceDown,
    /// `_goalie2LowDiveLeftFaceUpFrames` (13 words).
    Goalie2LowDiveLeftFaceUp,
    /// `_goalie2LowDiveRightFaceDownFrames` (13 words).
    Goalie2LowDiveRightFaceDown,
    /// `_goalie2LowDiveRightFaceUpFrames` (13 words).
    Goalie2LowDiveRightFaceUp,
    /// `_goalie2StandingFacingDownFrames` (2 words).
    Goalie2StandingFacingDown,
    /// `_goalie2StandingFacingDownLeftFrames` (2 words).
    Goalie2StandingFacingDownLeft,
    /// `_goalie2StandingFacingDownRightFrames` (2 words).
    Goalie2StandingFacingDownRight,
    /// `_goalie2StandingFacingLeftFrames` (2 words).
    Goalie2StandingFacingLeft,
    /// `_goalie2StandingFacingRightFrames` (2 words).
    Goalie2StandingFacingRight,
    /// `_goalie2StandingFacingUpFrames` (2 words).
    Goalie2StandingFacingUp,
    /// `_goalie2StandingFacingUpLeftFrames` (2 words).
    Goalie2StandingFacingUpLeft,
    /// `_goalie2StandingFacingUpRightFrames` (2 words).
    Goalie2StandingFacingUpRight,
    /// `_goalkeeperRunningDownLeftTeam1` (5 words).
    GoalkeeperRunningDownLeftTeam1,
    /// `_goalkeeperRunningDownLeftTeam2` (5 words).
    GoalkeeperRunningDownLeftTeam2,
    /// `_goalkeeperRunningDownRightTeam1` (5 words).
    GoalkeeperRunningDownRightTeam1,
    /// `_goalkeeperRunningDownRightTeam2` (5 words).
    GoalkeeperRunningDownRightTeam2,
    /// `_goalkeeperRunningDownTeam1` (5 words).
    GoalkeeperRunningDownTeam1,
    /// `_goalkeeperRunningDownTeam2` (5 words).
    GoalkeeperRunningDownTeam2,
    /// `_goalkeeperRunningLeftTeam1` (5 words).
    GoalkeeperRunningLeftTeam1,
    /// `_goalkeeperRunningLeftTeam2` (5 words).
    GoalkeeperRunningLeftTeam2,
    /// `_goalkeeperRunningRightTeam1` (5 words).
    GoalkeeperRunningRightTeam1,
    /// `_goalkeeperRunningRightTeam2` (5 words).
    GoalkeeperRunningRightTeam2,
    /// `_goalkeeperRunningUpLeftTeam1` (5 words).
    GoalkeeperRunningUpLeftTeam1,
    /// `_goalkeeperRunningUpLeftTeam2` (5 words).
    GoalkeeperRunningUpLeftTeam2,
    /// `_goalkeeperRunningUpRightTeam1` (5 words).
    GoalkeeperRunningUpRightTeam1,
    /// `_goalkeeperRunningUpRightTeam2` (5 words).
    GoalkeeperRunningUpRightTeam2,
    /// `_goalkeeperRunningUpTeam1` (5 words).
    GoalkeeperRunningUpTeam1,
    /// `_goalkeeperRunningUpTeam2` (5 words).
    GoalkeeperRunningUpTeam2,
    /// `_jumpHeaderAttemptTeam1DownFrames` (8 words).
    JumpHeaderAttemptTeam1Down,
    /// `_jumpHeaderAttemptTeam1DownLeftFrames` (8 words).
    JumpHeaderAttemptTeam1DownLeft,
    /// `_jumpHeaderAttemptTeam1DownRightFrames` (8 words).
    JumpHeaderAttemptTeam1DownRight,
    /// `_jumpHeaderAttemptTeam1LeftFrames` (8 words).
    JumpHeaderAttemptTeam1Left,
    /// `_jumpHeaderAttemptTeam1RightFrames` (8 words).
    JumpHeaderAttemptTeam1Right,
    /// `_jumpHeaderAttemptTeam1UpFrames` (8 words).
    JumpHeaderAttemptTeam1Up,
    /// `_jumpHeaderAttemptTeam1UpLeftFrames` (8 words).
    JumpHeaderAttemptTeam1UpLeft,
    /// `_jumpHeaderAttemptTeam1UpRightFrames` (8 words).
    JumpHeaderAttemptTeam1UpRight,
    /// `_jumpHeaderAttemptTeam2DownFrames` (8 words).
    JumpHeaderAttemptTeam2Down,
    /// `_jumpHeaderAttemptTeam2DownLeftFrames` (8 words).
    JumpHeaderAttemptTeam2DownLeft,
    /// `_jumpHeaderAttemptTeam2DownRightFrames` (8 words).
    JumpHeaderAttemptTeam2DownRight,
    /// `_jumpHeaderAttemptTeam2LeftFrames` (8 words).
    JumpHeaderAttemptTeam2Left,
    /// `_jumpHeaderAttemptTeam2RightFrames` (8 words).
    JumpHeaderAttemptTeam2Right,
    /// `_jumpHeaderAttemptTeam2UpFrames` (8 words).
    JumpHeaderAttemptTeam2Up,
    /// `_jumpHeaderAttemptTeam2UpLeftFrames` (8 words).
    JumpHeaderAttemptTeam2UpLeft,
    /// `_jumpHeaderAttemptTeam2UpRightFrames` (8 words).
    JumpHeaderAttemptTeam2UpRight,
    /// `_jumpHeaderHitTeam1DownFrames` (12 words).
    JumpHeaderHitTeam1Down,
    /// `_jumpHeaderHitTeam1DownLeftFrames` (12 words).
    JumpHeaderHitTeam1DownLeft,
    /// `_jumpHeaderHitTeam1DownRightFrames` (12 words).
    JumpHeaderHitTeam1DownRight,
    /// `_jumpHeaderHitTeam1LeftFrames` (12 words).
    JumpHeaderHitTeam1Left,
    /// `_jumpHeaderHitTeam1RightFrames` (12 words).
    JumpHeaderHitTeam1Right,
    /// `_jumpHeaderHitTeam1UpLeftFrames` (12 words).
    JumpHeaderHitTeam1UpLeft,
    /// `_jumpHeaderHitTeam1UpRightFrames` (12 words).
    JumpHeaderHitTeam1UpRight,
    /// `_jumpHeaderHitTeam2DownFrames` (12 words).
    JumpHeaderHitTeam2Down,
    /// `_jumpHeaderHitTeam2DownLeftFrames` (12 words).
    JumpHeaderHitTeam2DownLeft,
    /// `_jumpHeaderHitTeam2DownRightFrames` (12 words).
    JumpHeaderHitTeam2DownRight,
    /// `_jumpHeaderHitTeam2LeftFrames` (12 words).
    JumpHeaderHitTeam2Left,
    /// `_jumpHeaderHitTeam2RightFrames` (12 words).
    JumpHeaderHitTeam2Right,
    /// `_jumpHeaderHitTeam2UpFrames` (12 words).
    JumpHeaderHitTeam2Up,
    /// `_jumpHeaderHitTeam2UpLeftFrames` (12 words).
    JumpHeaderHitTeam2UpLeft,
    /// `_jumpHeaderHitTeam2UpRightFrames` (12 words).
    JumpHeaderHitTeam2UpRight,
    /// `_jumpHeaderTeam1UpFrames` (12 words).
    JumpHeaderTeam1Up,
    /// `_playerRunningDownLeftTeam1` (5 words).
    PlayerRunningDownLeftTeam1,
    /// `_playerRunningDownLeftTeam2` (5 words).
    PlayerRunningDownLeftTeam2,
    /// `_playerRunningDownRightTeam1` (5 words).
    PlayerRunningDownRightTeam1,
    /// `_playerRunningDownRightTeam2` (5 words).
    PlayerRunningDownRightTeam2,
    /// `_playerRunningDownTeam1` (5 words).
    PlayerRunningDownTeam1,
    /// `_playerRunningDownTeam2` (5 words).
    PlayerRunningDownTeam2,
    /// `_playerRunningLeftTeam1` (5 words).
    PlayerRunningLeftTeam1,
    /// `_playerRunningLeftTeam2` (5 words).
    PlayerRunningLeftTeam2,
    /// `_playerRunningRightTeam1` (5 words).
    PlayerRunningRightTeam1,
    /// `_playerRunningRightTeam2` (5 words).
    PlayerRunningRightTeam2,
    /// `_playerRunningUpLeftTeam1` (5 words).
    PlayerRunningUpLeftTeam1,
    /// `_playerRunningUpLeftTeam2` (5 words).
    PlayerRunningUpLeftTeam2,
    /// `_playerRunningUpRightTeam1` (5 words).
    PlayerRunningUpRightTeam1,
    /// `_playerRunningUpRightTeam2` (5 words).
    PlayerRunningUpRightTeam2,
    /// `_playerRunningUpTeam1` (5 words).
    PlayerRunningUpTeam1,
    /// `_playerRunningUpTeam2` (5 words).
    PlayerRunningUpTeam2,
    /// `_refComingDownFrames` (5 words).
    RefComingDown,
    /// `_refComingUpFrames` (5 words).
    RefComingUp,
    /// `_refRedCardFrames` (25 words).
    RefRedCard,
    /// `_refSecondYellowFrames` (29 words).
    RefSecondYellow,
    /// `_refStandingFacingDownFrames` (2 words).
    RefStandingFacingDown,
    /// `_refStandingFacingSideFrames` (2 words).
    RefStandingFacingSide,
    /// `_refStandingFacingUpFrames` (2 words).
    RefStandingFacingUp,
    /// `_refYellowCardFrames` (25 words).
    RefYellowCard,
    /// `_staticHeaderAimHitTeam1DownFrames` (9 words).
    StaticHeaderAimHitTeam1Down,
    /// `_staticHeaderAimHitTeam1DownLeftFrames` (9 words).
    StaticHeaderAimHitTeam1DownLeft,
    /// `_staticHeaderAimHitTeam1DownRightFrames` (9 words).
    StaticHeaderAimHitTeam1DownRight,
    /// `_staticHeaderAimHitTeam1LeftFrames` (9 words).
    StaticHeaderAimHitTeam1Left,
    /// `_staticHeaderAimHitTeam1RightFrames` (9 words).
    StaticHeaderAimHitTeam1Right,
    /// `_staticHeaderAimHitTeam1UpFrames` (9 words).
    StaticHeaderAimHitTeam1Up,
    /// `_staticHeaderAimHitTeam1UpLeftFrames` (9 words).
    StaticHeaderAimHitTeam1UpLeft,
    /// `_staticHeaderAimHitTeam1UpRightFrames` (9 words).
    StaticHeaderAimHitTeam1UpRight,
    /// `_staticHeaderAimHitTeam2DownFrames` (9 words).
    StaticHeaderAimHitTeam2Down,
    /// `_staticHeaderAimHitTeam2DownLeftFrames` (9 words).
    StaticHeaderAimHitTeam2DownLeft,
    /// `_staticHeaderAimHitTeam2DownRightFrames` (9 words).
    StaticHeaderAimHitTeam2DownRight,
    /// `_staticHeaderAimHitTeam2LeftFrames` (9 words).
    StaticHeaderAimHitTeam2Left,
    /// `_staticHeaderAimHitTeam2RightFrames` (9 words).
    StaticHeaderAimHitTeam2Right,
    /// `_staticHeaderAimHitTeam2UpFrames` (9 words).
    StaticHeaderAimHitTeam2Up,
    /// `_staticHeaderAimHitTeam2UpLeftFrames` (9 words).
    StaticHeaderAimHitTeam2UpLeft,
    /// `_staticHeaderAimHitTeam2UpRightFrames` (9 words).
    StaticHeaderAimHitTeam2UpRight,
    /// `_staticHeaderAttemptTeam1DownFrames` (9 words).
    StaticHeaderAttemptTeam1Down,
    /// `_staticHeaderAttemptTeam1DownLeftFrames` (9 words).
    StaticHeaderAttemptTeam1DownLeft,
    /// `_staticHeaderAttemptTeam1DownRightFrames` (9 words).
    StaticHeaderAttemptTeam1DownRight,
    /// `_staticHeaderAttemptTeam1LeftFrames` (9 words).
    StaticHeaderAttemptTeam1Left,
    /// `_staticHeaderAttemptTeam1RightFrames` (9 words).
    StaticHeaderAttemptTeam1Right,
    /// `_staticHeaderAttemptTeam1UpFrames` (9 words).
    StaticHeaderAttemptTeam1Up,
    /// `_staticHeaderAttemptTeam1UpLeftFrames` (9 words).
    StaticHeaderAttemptTeam1UpLeft,
    /// `_staticHeaderAttemptTeam1UpRightFrames` (9 words).
    StaticHeaderAttemptTeam1UpRight,
    /// `_staticHeaderAttemptTeam2DownFrames` (9 words).
    StaticHeaderAttemptTeam2Down,
    /// `_staticHeaderAttemptTeam2DownLeftFrames` (9 words).
    StaticHeaderAttemptTeam2DownLeft,
    /// `_staticHeaderAttemptTeam2DownRightFrames` (9 words).
    StaticHeaderAttemptTeam2DownRight,
    /// `_staticHeaderAttemptTeam2LeftFrames` (9 words).
    StaticHeaderAttemptTeam2Left,
    /// `_staticHeaderAttemptTeam2RightFrames` (9 words).
    StaticHeaderAttemptTeam2Right,
    /// `_staticHeaderAttemptTeam2UpFrames` (9 words).
    StaticHeaderAttemptTeam2Up,
    /// `_staticHeaderAttemptTeam2UpLeftFrames` (9 words).
    StaticHeaderAttemptTeam2UpLeft,
    /// `_staticHeaderAttemptTeam2UpRightFrames` (9 words).
    StaticHeaderAttemptTeam2UpRight,
    /// `_team1InjuredPlayerTopLeftTable` (5 words).
    Team1InjuredPlayerTopLeftTable,
    /// `_team1InjuredPlayerTopRightTable` (5 words).
    Team1InjuredPlayerTopRightTable,
    /// `_team1LosingReactionFrames` (6 words).
    Team1LosingReaction,
    /// `_team1PlGetting2ndYellowCardFrames` (10 words).
    Team1PlGetting2ndYellowCard,
    /// `_team1PlGettingYellowCardFrames` (6 words).
    Team1PlGettingYellowCard,
    /// `_team1PlayerGettingRedCardFrames` (8 words).
    Team1PlayerGettingRedCard,
    /// `_team1PlayerStandingFacingBottomFrames` (2 words).
    Team1PlayerStandingFacingBottom,
    /// `_team1PlayerStandingFacingBottomLeftFrames` (2 words).
    Team1PlayerStandingFacingBottomLeft,
    /// `_team1PlayerStandingFacingBottomRightFrames` (2 words).
    Team1PlayerStandingFacingBottomRight,
    /// `_team1PlayerStandingFacingLeftFrames` (2 words).
    Team1PlayerStandingFacingLeft,
    /// `_team1PlayerStandingFacingRightFrames` (2 words).
    Team1PlayerStandingFacingRight,
    /// `_team1PlayerStandingFacingTopLeftFrames` (2 words).
    Team1PlayerStandingFacingTopLeft,
    /// `_team1PlayerStandingFacingUpFrames` (2 words).
    Team1PlayerStandingFacingUp,
    /// `_team1PlayerStandingFacingUpRightFrames` (2 words).
    Team1PlayerStandingFacingUpRight,
    /// `_team1TackledDownFrames` (2 words).
    Team1TackledDown,
    /// `_team1TackledDownLeftFrames` (2 words).
    Team1TackledDownLeft,
    /// `_team1TackledDownRightFrames` (2 words).
    Team1TackledDownRight,
    /// `_team1TackledLeftFrames` (2 words).
    Team1TackledLeft,
    /// `_team1TackledRightFrames` (2 words).
    Team1TackledRight,
    /// `_team1TackledUpFrames` (2 words).
    Team1TackledUp,
    /// `_team1TackledUpLeftFrames` (2 words).
    Team1TackledUpLeft,
    /// `_team1TackledUpRightFrames` (2 words).
    Team1TackledUpRight,
    /// `_team1TacklingDownFrames` (2 words).
    Team1TacklingDown,
    /// `_team1TacklingDownLeftFrames` (2 words).
    Team1TacklingDownLeft,
    /// `_team1TacklingDownRightFrames` (2 words).
    Team1TacklingDownRight,
    /// `_team1TacklingLeftFrames` (2 words).
    Team1TacklingLeft,
    /// `_team1TacklingRightFrames` (2 words).
    Team1TacklingRight,
    /// `_team1TacklingUpFrames` (2 words).
    Team1TacklingUp,
    /// `_team1TacklingUpLeftFrames` (2 words).
    Team1TacklingUpLeft,
    /// `_team1TacklingUpRightFrames` (2 words).
    Team1TacklingUpRight,
    /// `_team1WinningReactionFrames` (5 words).
    Team1WinningReaction,
    /// `_team2InjuredPlayerTopLeftTable` (5 words).
    Team2InjuredPlayerTopLeftTable,
    /// `_team2InjuredPlayerTopRightTable` (5 words).
    Team2InjuredPlayerTopRightTable,
    /// `_team2LosingReactionFrames` (6 words).
    Team2LosingReaction,
    /// `_team2PlGetting2ndYellowCardFrames` (10 words).
    Team2PlGetting2ndYellowCard,
    /// `_team2PlGettingYellowCardFrames` (6 words).
    Team2PlGettingYellowCard,
    /// `_team2PlayerGettingRedCardFrames` (8 words).
    Team2PlayerGettingRedCard,
    /// `_team2PlayerStandingFacingDownFrames` (2 words).
    Team2PlayerStandingFacingDown,
    /// `_team2PlayerStandingFacingDownLeftFrames` (2 words).
    Team2PlayerStandingFacingDownLeft,
    /// `_team2PlayerStandingFacingDownRightFrames` (2 words).
    Team2PlayerStandingFacingDownRight,
    /// `_team2PlayerStandingFacingLeftFrames` (2 words).
    Team2PlayerStandingFacingLeft,
    /// `_team2PlayerStandingFacingRightFrames` (2 words).
    Team2PlayerStandingFacingRight,
    /// `_team2PlayerStandingFacingUpFrames` (2 words).
    Team2PlayerStandingFacingUp,
    /// `_team2PlayerStandingFacingUpLeftFrames` (2 words).
    Team2PlayerStandingFacingUpLeft,
    /// `_team2PlayerStandingFacingUpRightFrames` (2 words).
    Team2PlayerStandingFacingUpRight,
    /// `_team2TackledDownFrames` (2 words).
    Team2TackledDown,
    /// `_team2TackledDownLeftFrames` (26 words).
    Team2TackledDownLeft,
    /// `_team2TackledDownRightFrames` (2 words).
    Team2TackledDownRight,
    /// `_team2TackledLeftFrames` (2 words).
    Team2TackledLeft,
    /// `_team2TackledRightFrames` (2 words).
    Team2TackledRight,
    /// `_team2TackledUpFrames` (2 words).
    Team2TackledUp,
    /// `_team2TackledUpLeftFrames` (2 words).
    Team2TackledUpLeft,
    /// `_team2TackledUpRightFrames` (2 words).
    Team2TackledUpRight,
    /// `_team2TacklingDownFrames` (2 words).
    Team2TacklingDown,
    /// `_team2TacklingDownLeftFrames` (2 words).
    Team2TacklingDownLeft,
    /// `_team2TacklingDownRightFrames` (2 words).
    Team2TacklingDownRight,
    /// `_team2TacklingLeftFrames` (2 words).
    Team2TacklingLeft,
    /// `_team2TacklingRightFrames` (2 words).
    Team2TacklingRight,
    /// `_team2TacklingUpFrames` (2 words).
    Team2TacklingUp,
    /// `_team2TacklingUpLeftFrames` (2 words).
    Team2TacklingUpLeft,
    /// `_team2TacklingUpRightFrames` (2 words).
    Team2TacklingUpRight,
    /// `_team2WinningReactionFrames` (5 words).
    Team2WinningReaction,
    /// `_throwInKickTeam1DownFrames` (6 words).
    ThrowInKickTeam1Down,
    /// `_throwInKickTeam1DownLeftFrames` (6 words).
    ThrowInKickTeam1DownLeft,
    /// `_throwInKickTeam1DownRightFrames` (6 words).
    ThrowInKickTeam1DownRight,
    /// `_throwInKickTeam1LeftFrames` (6 words).
    ThrowInKickTeam1Left,
    /// `_throwInKickTeam1RightFrames` (6 words).
    ThrowInKickTeam1Right,
    /// `_throwInKickTeam1UpFrames` (6 words).
    ThrowInKickTeam1Up,
    /// `_throwInKickTeam1UpLeftFrames` (6 words).
    ThrowInKickTeam1UpLeft,
    /// `_throwInKickTeam1UpRightFrames` (6 words).
    ThrowInKickTeam1UpRight,
    /// `_throwInKickTeam2DownFrames` (6 words).
    ThrowInKickTeam2Down,
    /// `_throwInKickTeam2DownLeftFrames` (6 words).
    ThrowInKickTeam2DownLeft,
    /// `_throwInKickTeam2DownRightFrames` (6 words).
    ThrowInKickTeam2DownRight,
    /// `_throwInKickTeam2LeftFrames` (6 words).
    ThrowInKickTeam2Left,
    /// `_throwInKickTeam2RightFrames` (6 words).
    ThrowInKickTeam2Right,
    /// `_throwInKickTeam2UpFrames` (6 words).
    ThrowInKickTeam2Up,
    /// `_throwInKickTeam2UpLeftFrames` (6 words).
    ThrowInKickTeam2UpLeft,
    /// `_throwInKickTeam2UpRightFrames` (6 words).
    ThrowInKickTeam2UpRight,
    /// `_throwInPassTeam1DownFrames` (4 words).
    ThrowInPassTeam1Down,
    /// `_throwInPassTeam1DownLeftFrames` (4 words).
    ThrowInPassTeam1DownLeft,
    /// `_throwInPassTeam1DownRightFrames` (4 words).
    ThrowInPassTeam1DownRight,
    /// `_throwInPassTeam1LeftFrames` (4 words).
    ThrowInPassTeam1Left,
    /// `_throwInPassTeam1RightFrames` (4 words).
    ThrowInPassTeam1Right,
    /// `_throwInPassTeam1UpFrames` (4 words).
    ThrowInPassTeam1Up,
    /// `_throwInPassTeam1UpLeftFrames` (4 words).
    ThrowInPassTeam1UpLeft,
    /// `_throwInPassTeam1UpRightFrames` (4 words).
    ThrowInPassTeam1UpRight,
    /// `_throwInPassTeam2DownFrames` (4 words).
    ThrowInPassTeam2Down,
    /// `_throwInPassTeam2DownLeftFrames` (4 words).
    ThrowInPassTeam2DownLeft,
    /// `_throwInPassTeam2DownRightFrames` (4 words).
    ThrowInPassTeam2DownRight,
    /// `_throwInPassTeam2LeftFrames` (4 words).
    ThrowInPassTeam2Left,
    /// `_throwInPassTeam2RightFrames` (4 words).
    ThrowInPassTeam2Right,
    /// `_throwInPassTeam2UpFrames` (4 words).
    ThrowInPassTeam2Up,
    /// `_throwInPassTeam2UpLeftFrames` (4 words).
    ThrowInPassTeam2UpLeft,
    /// `_throwInPassTeam2UpRightFrames` (4 words).
    ThrowInPassTeam2UpRight,
}

impl FrameArray {
    /// Every array, in identity order.
    pub const ALL: [Self; FRAME_ARRAYS] = [
        Self::AboutToThrowInTeam1Down,
        Self::AboutToThrowInTeam1DownLeft,
        Self::AboutToThrowInTeam1DownRight,
        Self::AboutToThrowInTeam1Left,
        Self::AboutToThrowInTeam1Right,
        Self::AboutToThrowInTeam1Up,
        Self::AboutToThrowInTeam1UpLeft,
        Self::AboutToThrowInTeam1UpRight,
        Self::AboutToThrowInTeam2Down,
        Self::AboutToThrowInTeam2DownLeft,
        Self::AboutToThrowInTeam2DownRight,
        Self::AboutToThrowInTeam2Left,
        Self::AboutToThrowInTeam2Right,
        Self::AboutToThrowInTeam2Up,
        Self::AboutToThrowInTeam2UpLeft,
        Self::AboutToThrowInTeam2UpRight,
        Self::BallMovingFrameIndices,
        Self::BallStaticFrameIndices,
        Self::Goalie1CatchBallFacingDown,
        Self::Goalie1CatchBallFacingUp,
        Self::Goalie1DeflectBallFacingDown,
        Self::Goalie1DeflectBallFacingUp,
        Self::Goalie1DiveLandFacingDown,
        Self::Goalie1DiveLandFacingUp,
        Self::Goalie1GoalKickLeft,
        Self::Goalie1GoalKickRight,
        Self::Goalie1HighDiveHoldLeft,
        Self::Goalie1HighDiveHoldRight,
        Self::Goalie1HighDiveReachLeftFaceDown,
        Self::Goalie1HighDiveReachLeftFaceUp,
        Self::Goalie1HighDiveReachRightFaceDown,
        Self::Goalie1HighDiveReachRightFaceUp,
        Self::Goalie1LowDiveLeftFaceDown,
        Self::Goalie1LowDiveLeftFaceUp,
        Self::Goalie1LowDiveRightFaceDown,
        Self::Goalie1LowDiveRightFaceUp,
        Self::Goalie1StandingFacingDown,
        Self::Goalie1StandingFacingDownLeft,
        Self::Goalie1StandingFacingDownRight,
        Self::Goalie1StandingFacingLeft,
        Self::Goalie1StandingFacingRight,
        Self::Goalie1StandingFacingUp,
        Self::Goalie1StandingFacingUpLeft,
        Self::Goalie1StandingFacingUpRight,
        Self::Goalie2CatchBallFacingDown,
        Self::Goalie2CatchBallFacingUp,
        Self::Goalie2DeflectBallFacingDown,
        Self::Goalie2DeflectBallFacingUp,
        Self::Goalie2DiveLandFacingDown,
        Self::Goalie2DiveLandFacingUp,
        Self::Goalie2GoalKickLeft,
        Self::Goalie2GoalKickRight,
        Self::Goalie2HighDiveHoldLeft,
        Self::Goalie2HighDiveHoldRight,
        Self::Goalie2HighDiveReachLeftFaceDown,
        Self::Goalie2HighDiveReachLeftFaceUp,
        Self::Goalie2HighDiveReachRightFaceDown,
        Self::Goalie2HighDiveReachRightFaceUp,
        Self::Goalie2LowDiveLeftFaceDown,
        Self::Goalie2LowDiveLeftFaceUp,
        Self::Goalie2LowDiveRightFaceDown,
        Self::Goalie2LowDiveRightFaceUp,
        Self::Goalie2StandingFacingDown,
        Self::Goalie2StandingFacingDownLeft,
        Self::Goalie2StandingFacingDownRight,
        Self::Goalie2StandingFacingLeft,
        Self::Goalie2StandingFacingRight,
        Self::Goalie2StandingFacingUp,
        Self::Goalie2StandingFacingUpLeft,
        Self::Goalie2StandingFacingUpRight,
        Self::GoalkeeperRunningDownLeftTeam1,
        Self::GoalkeeperRunningDownLeftTeam2,
        Self::GoalkeeperRunningDownRightTeam1,
        Self::GoalkeeperRunningDownRightTeam2,
        Self::GoalkeeperRunningDownTeam1,
        Self::GoalkeeperRunningDownTeam2,
        Self::GoalkeeperRunningLeftTeam1,
        Self::GoalkeeperRunningLeftTeam2,
        Self::GoalkeeperRunningRightTeam1,
        Self::GoalkeeperRunningRightTeam2,
        Self::GoalkeeperRunningUpLeftTeam1,
        Self::GoalkeeperRunningUpLeftTeam2,
        Self::GoalkeeperRunningUpRightTeam1,
        Self::GoalkeeperRunningUpRightTeam2,
        Self::GoalkeeperRunningUpTeam1,
        Self::GoalkeeperRunningUpTeam2,
        Self::JumpHeaderAttemptTeam1Down,
        Self::JumpHeaderAttemptTeam1DownLeft,
        Self::JumpHeaderAttemptTeam1DownRight,
        Self::JumpHeaderAttemptTeam1Left,
        Self::JumpHeaderAttemptTeam1Right,
        Self::JumpHeaderAttemptTeam1Up,
        Self::JumpHeaderAttemptTeam1UpLeft,
        Self::JumpHeaderAttemptTeam1UpRight,
        Self::JumpHeaderAttemptTeam2Down,
        Self::JumpHeaderAttemptTeam2DownLeft,
        Self::JumpHeaderAttemptTeam2DownRight,
        Self::JumpHeaderAttemptTeam2Left,
        Self::JumpHeaderAttemptTeam2Right,
        Self::JumpHeaderAttemptTeam2Up,
        Self::JumpHeaderAttemptTeam2UpLeft,
        Self::JumpHeaderAttemptTeam2UpRight,
        Self::JumpHeaderHitTeam1Down,
        Self::JumpHeaderHitTeam1DownLeft,
        Self::JumpHeaderHitTeam1DownRight,
        Self::JumpHeaderHitTeam1Left,
        Self::JumpHeaderHitTeam1Right,
        Self::JumpHeaderHitTeam1UpLeft,
        Self::JumpHeaderHitTeam1UpRight,
        Self::JumpHeaderHitTeam2Down,
        Self::JumpHeaderHitTeam2DownLeft,
        Self::JumpHeaderHitTeam2DownRight,
        Self::JumpHeaderHitTeam2Left,
        Self::JumpHeaderHitTeam2Right,
        Self::JumpHeaderHitTeam2Up,
        Self::JumpHeaderHitTeam2UpLeft,
        Self::JumpHeaderHitTeam2UpRight,
        Self::JumpHeaderTeam1Up,
        Self::PlayerRunningDownLeftTeam1,
        Self::PlayerRunningDownLeftTeam2,
        Self::PlayerRunningDownRightTeam1,
        Self::PlayerRunningDownRightTeam2,
        Self::PlayerRunningDownTeam1,
        Self::PlayerRunningDownTeam2,
        Self::PlayerRunningLeftTeam1,
        Self::PlayerRunningLeftTeam2,
        Self::PlayerRunningRightTeam1,
        Self::PlayerRunningRightTeam2,
        Self::PlayerRunningUpLeftTeam1,
        Self::PlayerRunningUpLeftTeam2,
        Self::PlayerRunningUpRightTeam1,
        Self::PlayerRunningUpRightTeam2,
        Self::PlayerRunningUpTeam1,
        Self::PlayerRunningUpTeam2,
        Self::RefComingDown,
        Self::RefComingUp,
        Self::RefRedCard,
        Self::RefSecondYellow,
        Self::RefStandingFacingDown,
        Self::RefStandingFacingSide,
        Self::RefStandingFacingUp,
        Self::RefYellowCard,
        Self::StaticHeaderAimHitTeam1Down,
        Self::StaticHeaderAimHitTeam1DownLeft,
        Self::StaticHeaderAimHitTeam1DownRight,
        Self::StaticHeaderAimHitTeam1Left,
        Self::StaticHeaderAimHitTeam1Right,
        Self::StaticHeaderAimHitTeam1Up,
        Self::StaticHeaderAimHitTeam1UpLeft,
        Self::StaticHeaderAimHitTeam1UpRight,
        Self::StaticHeaderAimHitTeam2Down,
        Self::StaticHeaderAimHitTeam2DownLeft,
        Self::StaticHeaderAimHitTeam2DownRight,
        Self::StaticHeaderAimHitTeam2Left,
        Self::StaticHeaderAimHitTeam2Right,
        Self::StaticHeaderAimHitTeam2Up,
        Self::StaticHeaderAimHitTeam2UpLeft,
        Self::StaticHeaderAimHitTeam2UpRight,
        Self::StaticHeaderAttemptTeam1Down,
        Self::StaticHeaderAttemptTeam1DownLeft,
        Self::StaticHeaderAttemptTeam1DownRight,
        Self::StaticHeaderAttemptTeam1Left,
        Self::StaticHeaderAttemptTeam1Right,
        Self::StaticHeaderAttemptTeam1Up,
        Self::StaticHeaderAttemptTeam1UpLeft,
        Self::StaticHeaderAttemptTeam1UpRight,
        Self::StaticHeaderAttemptTeam2Down,
        Self::StaticHeaderAttemptTeam2DownLeft,
        Self::StaticHeaderAttemptTeam2DownRight,
        Self::StaticHeaderAttemptTeam2Left,
        Self::StaticHeaderAttemptTeam2Right,
        Self::StaticHeaderAttemptTeam2Up,
        Self::StaticHeaderAttemptTeam2UpLeft,
        Self::StaticHeaderAttemptTeam2UpRight,
        Self::Team1InjuredPlayerTopLeftTable,
        Self::Team1InjuredPlayerTopRightTable,
        Self::Team1LosingReaction,
        Self::Team1PlGetting2ndYellowCard,
        Self::Team1PlGettingYellowCard,
        Self::Team1PlayerGettingRedCard,
        Self::Team1PlayerStandingFacingBottom,
        Self::Team1PlayerStandingFacingBottomLeft,
        Self::Team1PlayerStandingFacingBottomRight,
        Self::Team1PlayerStandingFacingLeft,
        Self::Team1PlayerStandingFacingRight,
        Self::Team1PlayerStandingFacingTopLeft,
        Self::Team1PlayerStandingFacingUp,
        Self::Team1PlayerStandingFacingUpRight,
        Self::Team1TackledDown,
        Self::Team1TackledDownLeft,
        Self::Team1TackledDownRight,
        Self::Team1TackledLeft,
        Self::Team1TackledRight,
        Self::Team1TackledUp,
        Self::Team1TackledUpLeft,
        Self::Team1TackledUpRight,
        Self::Team1TacklingDown,
        Self::Team1TacklingDownLeft,
        Self::Team1TacklingDownRight,
        Self::Team1TacklingLeft,
        Self::Team1TacklingRight,
        Self::Team1TacklingUp,
        Self::Team1TacklingUpLeft,
        Self::Team1TacklingUpRight,
        Self::Team1WinningReaction,
        Self::Team2InjuredPlayerTopLeftTable,
        Self::Team2InjuredPlayerTopRightTable,
        Self::Team2LosingReaction,
        Self::Team2PlGetting2ndYellowCard,
        Self::Team2PlGettingYellowCard,
        Self::Team2PlayerGettingRedCard,
        Self::Team2PlayerStandingFacingDown,
        Self::Team2PlayerStandingFacingDownLeft,
        Self::Team2PlayerStandingFacingDownRight,
        Self::Team2PlayerStandingFacingLeft,
        Self::Team2PlayerStandingFacingRight,
        Self::Team2PlayerStandingFacingUp,
        Self::Team2PlayerStandingFacingUpLeft,
        Self::Team2PlayerStandingFacingUpRight,
        Self::Team2TackledDown,
        Self::Team2TackledDownLeft,
        Self::Team2TackledDownRight,
        Self::Team2TackledLeft,
        Self::Team2TackledRight,
        Self::Team2TackledUp,
        Self::Team2TackledUpLeft,
        Self::Team2TackledUpRight,
        Self::Team2TacklingDown,
        Self::Team2TacklingDownLeft,
        Self::Team2TacklingDownRight,
        Self::Team2TacklingLeft,
        Self::Team2TacklingRight,
        Self::Team2TacklingUp,
        Self::Team2TacklingUpLeft,
        Self::Team2TacklingUpRight,
        Self::Team2WinningReaction,
        Self::ThrowInKickTeam1Down,
        Self::ThrowInKickTeam1DownLeft,
        Self::ThrowInKickTeam1DownRight,
        Self::ThrowInKickTeam1Left,
        Self::ThrowInKickTeam1Right,
        Self::ThrowInKickTeam1Up,
        Self::ThrowInKickTeam1UpLeft,
        Self::ThrowInKickTeam1UpRight,
        Self::ThrowInKickTeam2Down,
        Self::ThrowInKickTeam2DownLeft,
        Self::ThrowInKickTeam2DownRight,
        Self::ThrowInKickTeam2Left,
        Self::ThrowInKickTeam2Right,
        Self::ThrowInKickTeam2Up,
        Self::ThrowInKickTeam2UpLeft,
        Self::ThrowInKickTeam2UpRight,
        Self::ThrowInPassTeam1Down,
        Self::ThrowInPassTeam1DownLeft,
        Self::ThrowInPassTeam1DownRight,
        Self::ThrowInPassTeam1Left,
        Self::ThrowInPassTeam1Right,
        Self::ThrowInPassTeam1Up,
        Self::ThrowInPassTeam1UpLeft,
        Self::ThrowInPassTeam1UpRight,
        Self::ThrowInPassTeam2Down,
        Self::ThrowInPassTeam2DownLeft,
        Self::ThrowInPassTeam2DownRight,
        Self::ThrowInPassTeam2Left,
        Self::ThrowInPassTeam2Right,
        Self::ThrowInPassTeam2Up,
        Self::ThrowInPassTeam2UpLeft,
        Self::ThrowInPassTeam2UpRight,
    ];

    /// Its upstream name and its length in words.
    #[must_use]
    pub const fn info(self) -> (&'static str, u16) {
        FRAME_ARRAY_INFO[self as usize]
    }
}

/// Each frame-index array's upstream name and length in words, in identity order (upstream
/// src/sim_state_ids.h `SIM_FRAME_ARRAYS`).
const FRAME_ARRAY_INFO: [(&str, u16); FRAME_ARRAYS] = [
    ("_aboutToThrowInTeam1DownFrames", 7),
    ("_aboutToThrowInTeam1DownLeftFrames", 7),
    ("_aboutToThrowInTeam1DownRightFrames", 7),
    ("_aboutToThrowInTeam1LeftFrames", 7),
    ("_aboutToThrowInTeam1RightFrames", 7),
    ("_aboutToThrowInTeam1UpFrames", 7),
    ("_aboutToThrowInTeam1UpLeftFrames", 7),
    ("_aboutToThrowInTeam1UpRightFrames", 7),
    ("_aboutToThrowInTeam2DownFrames", 7),
    ("_aboutToThrowInTeam2DownLeftFrames", 7),
    ("_aboutToThrowInTeam2DownRightFrames", 7),
    ("_aboutToThrowInTeam2LeftFrames", 7),
    ("_aboutToThrowInTeam2RightFrames", 7),
    ("_aboutToThrowInTeam2UpFrames", 7),
    ("_aboutToThrowInTeam2UpLeftFrames", 7),
    ("_aboutToThrowInTeam2UpRightFrames", 7),
    ("_ballMovingFrameIndices", 5),
    ("_ballStaticFrameIndices", 3),
    ("_goalie1CatchBallFacingDownFrames", 10),
    ("_goalie1CatchBallFacingUpFrames", 10),
    ("_goalie1DeflectBallFacingDownFrames", 6),
    ("_goalie1DeflectBallFacingUpFrames", 6),
    ("_goalie1DiveLandFacingDownFrames", 6),
    ("_goalie1DiveLandFacingUpFrames", 6),
    ("_goalie1GoalKickLeftFrames", 13),
    ("_goalie1GoalKickRightFrames", 13),
    ("_goalie1HighDiveHoldLeftFrames", 13),
    ("_goalie1HighDiveHoldRightFrames", 13),
    ("_goalie1HighDiveReachLeftFaceDownFrames", 13),
    ("_goalie1HighDiveReachLeftFaceUpFrames", 13),
    ("_goalie1HighDiveReachRightFaceDownFrames", 13),
    ("_goalie1HighDiveReachRightFaceUpFrames", 13),
    ("_goalie1LowDiveLeftFaceDownFrames", 13),
    ("_goalie1LowDiveLeftFaceUpFrames", 13),
    ("_goalie1LowDiveRightFaceDownFrames", 13),
    ("_goalie1LowDiveRightFaceUpFrames", 13),
    ("_goalie1StandingFacingDownFrames", 2),
    ("_goalie1StandingFacingDownLeftFrames", 2),
    ("_goalie1StandingFacingDownRightFrames", 2),
    ("_goalie1StandingFacingLeftFrames", 2),
    ("_goalie1StandingFacingRightFrames", 2),
    ("_goalie1StandingFacingUpFrames", 2),
    ("_goalie1StandingFacingUpLeftFrames", 2),
    ("_goalie1StandingFacingUpRightFrames", 2),
    ("_goalie2CatchBallFacingDownFrames", 10),
    ("_goalie2CatchBallFacingUpFrames", 10),
    ("_goalie2DeflectBallFacingDownFrames", 6),
    ("_goalie2DeflectBallFacingUpFrames", 6),
    ("_goalie2DiveLandFacingDownFrames", 6),
    ("_goalie2DiveLandFacingUpFrames", 6),
    ("_goalie2GoalKickLeftFrames", 13),
    ("_goalie2GoalKickRightFrames", 13),
    ("_goalie2HighDiveHoldLeftFrames", 13),
    ("_goalie2HighDiveHoldRightFrames", 13),
    ("_goalie2HighDiveReachLeftFaceDownFrames", 13),
    ("_goalie2HighDiveReachLeftFaceUpFrames", 13),
    ("_goalie2HighDiveReachRightFaceDownFrames", 13),
    ("_goalie2HighDiveReachRightFaceUpFrames", 13),
    ("_goalie2LowDiveLeftFaceDownFrames", 13),
    ("_goalie2LowDiveLeftFaceUpFrames", 13),
    ("_goalie2LowDiveRightFaceDownFrames", 13),
    ("_goalie2LowDiveRightFaceUpFrames", 13),
    ("_goalie2StandingFacingDownFrames", 2),
    ("_goalie2StandingFacingDownLeftFrames", 2),
    ("_goalie2StandingFacingDownRightFrames", 2),
    ("_goalie2StandingFacingLeftFrames", 2),
    ("_goalie2StandingFacingRightFrames", 2),
    ("_goalie2StandingFacingUpFrames", 2),
    ("_goalie2StandingFacingUpLeftFrames", 2),
    ("_goalie2StandingFacingUpRightFrames", 2),
    ("_goalkeeperRunningDownLeftTeam1", 5),
    ("_goalkeeperRunningDownLeftTeam2", 5),
    ("_goalkeeperRunningDownRightTeam1", 5),
    ("_goalkeeperRunningDownRightTeam2", 5),
    ("_goalkeeperRunningDownTeam1", 5),
    ("_goalkeeperRunningDownTeam2", 5),
    ("_goalkeeperRunningLeftTeam1", 5),
    ("_goalkeeperRunningLeftTeam2", 5),
    ("_goalkeeperRunningRightTeam1", 5),
    ("_goalkeeperRunningRightTeam2", 5),
    ("_goalkeeperRunningUpLeftTeam1", 5),
    ("_goalkeeperRunningUpLeftTeam2", 5),
    ("_goalkeeperRunningUpRightTeam1", 5),
    ("_goalkeeperRunningUpRightTeam2", 5),
    ("_goalkeeperRunningUpTeam1", 5),
    ("_goalkeeperRunningUpTeam2", 5),
    ("_jumpHeaderAttemptTeam1DownFrames", 8),
    ("_jumpHeaderAttemptTeam1DownLeftFrames", 8),
    ("_jumpHeaderAttemptTeam1DownRightFrames", 8),
    ("_jumpHeaderAttemptTeam1LeftFrames", 8),
    ("_jumpHeaderAttemptTeam1RightFrames", 8),
    ("_jumpHeaderAttemptTeam1UpFrames", 8),
    ("_jumpHeaderAttemptTeam1UpLeftFrames", 8),
    ("_jumpHeaderAttemptTeam1UpRightFrames", 8),
    ("_jumpHeaderAttemptTeam2DownFrames", 8),
    ("_jumpHeaderAttemptTeam2DownLeftFrames", 8),
    ("_jumpHeaderAttemptTeam2DownRightFrames", 8),
    ("_jumpHeaderAttemptTeam2LeftFrames", 8),
    ("_jumpHeaderAttemptTeam2RightFrames", 8),
    ("_jumpHeaderAttemptTeam2UpFrames", 8),
    ("_jumpHeaderAttemptTeam2UpLeftFrames", 8),
    ("_jumpHeaderAttemptTeam2UpRightFrames", 8),
    ("_jumpHeaderHitTeam1DownFrames", 12),
    ("_jumpHeaderHitTeam1DownLeftFrames", 12),
    ("_jumpHeaderHitTeam1DownRightFrames", 12),
    ("_jumpHeaderHitTeam1LeftFrames", 12),
    ("_jumpHeaderHitTeam1RightFrames", 12),
    ("_jumpHeaderHitTeam1UpLeftFrames", 12),
    ("_jumpHeaderHitTeam1UpRightFrames", 12),
    ("_jumpHeaderHitTeam2DownFrames", 12),
    ("_jumpHeaderHitTeam2DownLeftFrames", 12),
    ("_jumpHeaderHitTeam2DownRightFrames", 12),
    ("_jumpHeaderHitTeam2LeftFrames", 12),
    ("_jumpHeaderHitTeam2RightFrames", 12),
    ("_jumpHeaderHitTeam2UpFrames", 12),
    ("_jumpHeaderHitTeam2UpLeftFrames", 12),
    ("_jumpHeaderHitTeam2UpRightFrames", 12),
    ("_jumpHeaderTeam1UpFrames", 12),
    ("_playerRunningDownLeftTeam1", 5),
    ("_playerRunningDownLeftTeam2", 5),
    ("_playerRunningDownRightTeam1", 5),
    ("_playerRunningDownRightTeam2", 5),
    ("_playerRunningDownTeam1", 5),
    ("_playerRunningDownTeam2", 5),
    ("_playerRunningLeftTeam1", 5),
    ("_playerRunningLeftTeam2", 5),
    ("_playerRunningRightTeam1", 5),
    ("_playerRunningRightTeam2", 5),
    ("_playerRunningUpLeftTeam1", 5),
    ("_playerRunningUpLeftTeam2", 5),
    ("_playerRunningUpRightTeam1", 5),
    ("_playerRunningUpRightTeam2", 5),
    ("_playerRunningUpTeam1", 5),
    ("_playerRunningUpTeam2", 5),
    ("_refComingDownFrames", 5),
    ("_refComingUpFrames", 5),
    ("_refRedCardFrames", 25),
    ("_refSecondYellowFrames", 29),
    ("_refStandingFacingDownFrames", 2),
    ("_refStandingFacingSideFrames", 2),
    ("_refStandingFacingUpFrames", 2),
    ("_refYellowCardFrames", 25),
    ("_staticHeaderAimHitTeam1DownFrames", 9),
    ("_staticHeaderAimHitTeam1DownLeftFrames", 9),
    ("_staticHeaderAimHitTeam1DownRightFrames", 9),
    ("_staticHeaderAimHitTeam1LeftFrames", 9),
    ("_staticHeaderAimHitTeam1RightFrames", 9),
    ("_staticHeaderAimHitTeam1UpFrames", 9),
    ("_staticHeaderAimHitTeam1UpLeftFrames", 9),
    ("_staticHeaderAimHitTeam1UpRightFrames", 9),
    ("_staticHeaderAimHitTeam2DownFrames", 9),
    ("_staticHeaderAimHitTeam2DownLeftFrames", 9),
    ("_staticHeaderAimHitTeam2DownRightFrames", 9),
    ("_staticHeaderAimHitTeam2LeftFrames", 9),
    ("_staticHeaderAimHitTeam2RightFrames", 9),
    ("_staticHeaderAimHitTeam2UpFrames", 9),
    ("_staticHeaderAimHitTeam2UpLeftFrames", 9),
    ("_staticHeaderAimHitTeam2UpRightFrames", 9),
    ("_staticHeaderAttemptTeam1DownFrames", 9),
    ("_staticHeaderAttemptTeam1DownLeftFrames", 9),
    ("_staticHeaderAttemptTeam1DownRightFrames", 9),
    ("_staticHeaderAttemptTeam1LeftFrames", 9),
    ("_staticHeaderAttemptTeam1RightFrames", 9),
    ("_staticHeaderAttemptTeam1UpFrames", 9),
    ("_staticHeaderAttemptTeam1UpLeftFrames", 9),
    ("_staticHeaderAttemptTeam1UpRightFrames", 9),
    ("_staticHeaderAttemptTeam2DownFrames", 9),
    ("_staticHeaderAttemptTeam2DownLeftFrames", 9),
    ("_staticHeaderAttemptTeam2DownRightFrames", 9),
    ("_staticHeaderAttemptTeam2LeftFrames", 9),
    ("_staticHeaderAttemptTeam2RightFrames", 9),
    ("_staticHeaderAttemptTeam2UpFrames", 9),
    ("_staticHeaderAttemptTeam2UpLeftFrames", 9),
    ("_staticHeaderAttemptTeam2UpRightFrames", 9),
    ("_team1InjuredPlayerTopLeftTable", 5),
    ("_team1InjuredPlayerTopRightTable", 5),
    ("_team1LosingReactionFrames", 6),
    ("_team1PlGetting2ndYellowCardFrames", 10),
    ("_team1PlGettingYellowCardFrames", 6),
    ("_team1PlayerGettingRedCardFrames", 8),
    ("_team1PlayerStandingFacingBottomFrames", 2),
    ("_team1PlayerStandingFacingBottomLeftFrames", 2),
    ("_team1PlayerStandingFacingBottomRightFrames", 2),
    ("_team1PlayerStandingFacingLeftFrames", 2),
    ("_team1PlayerStandingFacingRightFrames", 2),
    ("_team1PlayerStandingFacingTopLeftFrames", 2),
    ("_team1PlayerStandingFacingUpFrames", 2),
    ("_team1PlayerStandingFacingUpRightFrames", 2),
    ("_team1TackledDownFrames", 2),
    ("_team1TackledDownLeftFrames", 2),
    ("_team1TackledDownRightFrames", 2),
    ("_team1TackledLeftFrames", 2),
    ("_team1TackledRightFrames", 2),
    ("_team1TackledUpFrames", 2),
    ("_team1TackledUpLeftFrames", 2),
    ("_team1TackledUpRightFrames", 2),
    ("_team1TacklingDownFrames", 2),
    ("_team1TacklingDownLeftFrames", 2),
    ("_team1TacklingDownRightFrames", 2),
    ("_team1TacklingLeftFrames", 2),
    ("_team1TacklingRightFrames", 2),
    ("_team1TacklingUpFrames", 2),
    ("_team1TacklingUpLeftFrames", 2),
    ("_team1TacklingUpRightFrames", 2),
    ("_team1WinningReactionFrames", 5),
    ("_team2InjuredPlayerTopLeftTable", 5),
    ("_team2InjuredPlayerTopRightTable", 5),
    ("_team2LosingReactionFrames", 6),
    ("_team2PlGetting2ndYellowCardFrames", 10),
    ("_team2PlGettingYellowCardFrames", 6),
    ("_team2PlayerGettingRedCardFrames", 8),
    ("_team2PlayerStandingFacingDownFrames", 2),
    ("_team2PlayerStandingFacingDownLeftFrames", 2),
    ("_team2PlayerStandingFacingDownRightFrames", 2),
    ("_team2PlayerStandingFacingLeftFrames", 2),
    ("_team2PlayerStandingFacingRightFrames", 2),
    ("_team2PlayerStandingFacingUpFrames", 2),
    ("_team2PlayerStandingFacingUpLeftFrames", 2),
    ("_team2PlayerStandingFacingUpRightFrames", 2),
    ("_team2TackledDownFrames", 2),
    ("_team2TackledDownLeftFrames", 26),
    ("_team2TackledDownRightFrames", 2),
    ("_team2TackledLeftFrames", 2),
    ("_team2TackledRightFrames", 2),
    ("_team2TackledUpFrames", 2),
    ("_team2TackledUpLeftFrames", 2),
    ("_team2TackledUpRightFrames", 2),
    ("_team2TacklingDownFrames", 2),
    ("_team2TacklingDownLeftFrames", 2),
    ("_team2TacklingDownRightFrames", 2),
    ("_team2TacklingLeftFrames", 2),
    ("_team2TacklingRightFrames", 2),
    ("_team2TacklingUpFrames", 2),
    ("_team2TacklingUpLeftFrames", 2),
    ("_team2TacklingUpRightFrames", 2),
    ("_team2WinningReactionFrames", 5),
    ("_throwInKickTeam1DownFrames", 6),
    ("_throwInKickTeam1DownLeftFrames", 6),
    ("_throwInKickTeam1DownRightFrames", 6),
    ("_throwInKickTeam1LeftFrames", 6),
    ("_throwInKickTeam1RightFrames", 6),
    ("_throwInKickTeam1UpFrames", 6),
    ("_throwInKickTeam1UpLeftFrames", 6),
    ("_throwInKickTeam1UpRightFrames", 6),
    ("_throwInKickTeam2DownFrames", 6),
    ("_throwInKickTeam2DownLeftFrames", 6),
    ("_throwInKickTeam2DownRightFrames", 6),
    ("_throwInKickTeam2LeftFrames", 6),
    ("_throwInKickTeam2RightFrames", 6),
    ("_throwInKickTeam2UpFrames", 6),
    ("_throwInKickTeam2UpLeftFrames", 6),
    ("_throwInKickTeam2UpRightFrames", 6),
    ("_throwInPassTeam1DownFrames", 4),
    ("_throwInPassTeam1DownLeftFrames", 4),
    ("_throwInPassTeam1DownRightFrames", 4),
    ("_throwInPassTeam1LeftFrames", 4),
    ("_throwInPassTeam1RightFrames", 4),
    ("_throwInPassTeam1UpFrames", 4),
    ("_throwInPassTeam1UpLeftFrames", 4),
    ("_throwInPassTeam1UpRightFrames", 4),
    ("_throwInPassTeam2DownFrames", 4),
    ("_throwInPassTeam2DownLeftFrames", 4),
    ("_throwInPassTeam2DownRightFrames", 4),
    ("_throwInPassTeam2LeftFrames", 4),
    ("_throwInPassTeam2RightFrames", 4),
    ("_throwInPassTeam2UpFrames", 4),
    ("_throwInPassTeam2UpLeftFrames", 4),
    ("_throwInPassTeam2UpRightFrames", 4),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_animation_tables_are_upstream_s_33_in_order() {
        assert_eq!(AnimTable::ALL.len(), ANIM_TABLES);
        assert_eq!(AnimTable::ALL[0].name(), "_aboutToThrowInAnimTable");
        assert_eq!(AnimTable::ALL[32].name(), "_throwInPassAnimTable");
        assert_eq!(AnimTable::PlTackling2.name(), "_plTacklingAnimTable_2");
        assert_eq!(AnimTable::PlayerRunning.frames(), STANDARD_FRAMES);
        assert_eq!(AnimTable::PlayerTackled.frames(), FRAMES_20);
        assert_eq!(AnimTable::RefWaiting.frames(), FRAMES_12);
        assert_eq!(AnimTable::RefComing.frames(), FRAMES_8);
    }

    #[test]
    fn the_frame_arrays_are_upstream_s_268_in_order() {
        assert_eq!(FrameArray::ALL.len(), FRAME_ARRAYS);
        for (index, array) in FrameArray::ALL.iter().enumerate() {
            assert_eq!(*array as usize, index);
        }
        assert_eq!(
            FrameArray::BallMovingFrameIndices.info(),
            ("_ballMovingFrameIndices", 5)
        );
        assert_eq!(
            FrameArray::ALL[FRAME_ARRAYS - 1].info(),
            ("_throwInPassTeam2UpRightFrames", 4)
        );
    }
}
