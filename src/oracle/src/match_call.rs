//! The match engine's functions run on a match state (M6 #2b): the state loaded into upstream
//! (`SimState_LoadPortable`), the function called, the state saved back.

use crate::Oracle;
use crate::ffi;
use crate::world_rules::KeeperWorld;

/// Which frames' states a whole match keeps ([`Oracle::set_frames_kept`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramesKept {
    /// Every frame's.
    Every,
    /// The last frame's alone (a whole match's end, its frames many).
    Last,
}

/// The bytes of the game's name and of its round the highlights' header copies (40).
pub const GAME_TEXT_LEN: usize = 40;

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
    /// `DrawSprites` with its render stacks empty, then again with an empty list when asked (the
    /// first frame's queue drawn again).
    DrawSprites(bool),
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
    /// `TryBookingThePlayer` of the sprite of a slot, of the top team (0) or the bottom's (1).
    TryBookingThePlayer(u16, u8),
    /// `TrySendingOffThePlayer` of the sprite of a slot, of a team.
    TrySendingOffThePlayer(u16, u8),
    /// `SendPlayerAway` of the sprite of a slot, of a team.
    SendPlayerAway(u16, u8),
    /// `UpdateControlledPlayer` of a team.
    UpdateControlledPlayer(u8),
    /// `UpdatePlayerBeingPassedTo` of a team.
    UpdatePlayerBeingPassedTo(u8),
    /// `ResetBothTeamSpinTimers`.
    ResetBothTeamSpinTimers,
    /// `GetPlayerPointerFromShirtNumber` of the sprite of a slot, of a team: answers the record's
    /// team code times 256 plus the player's place, or -1 when it points at no team's record.
    PlayerRecord(u16, u8),
    /// `UpdateControllingPlayer` of the sprite of a slot.
    UpdateControllingPlayer(u16),
    /// `UpdateBallWithControllingGoalkeeper` of the sprite of a slot.
    UpdateBallWithControllingGoalkeeper(u16),
    /// `UpdatePlayerWithBall` of the sprite of a slot.
    UpdatePlayerWithBall(u16),
    /// `SetThrowInPlayerDestinationCoordinates` of the sprite of a slot.
    SetThrowInPlayerDestination(u16),
    /// `CalculateNextBallPosition`.
    CalculateNextBallPosition,
    /// `UpdateBallVariables` of the keeper's slot, the ball's slot, a team.
    UpdateBallVariables(u16, u16, u8),
    /// `CalculateBallNextGroundXYPositions` of the ball's slot.
    CalculateBallNextGround(u16),
    /// `ApplyBallAfterTouch` of a team.
    ApplyBallAfterTouch(u8),
    /// `AI_SetDirectionTowardOpponentsGoal` of a team.
    AiSetDirectionTowardOpponentsGoal(u8),
    /// `AI_Kick` of the sprite of a slot, of a team.
    AiKick(u16, u8),
    /// `AI_DecideWhetherToTriggerFire` of the sprite of a slot, of a team, a direction: answers
    /// upstream's 0 (fire) or 1.
    AiDecideWhetherToTriggerFire(u16, u8, i16),
    /// `AI_SetControlsDirection` of a team.
    AiSetControlsDirection(u8),
    /// `FindClosestPlayerToBallFacing` of a full direction, of a team: answers the sprite's slot,
    /// -1 for none (`0xFFFFFFFF`).
    FindClosestPlayerToBallFacing(u16, u8),
    /// `GetBallDestCoordinatesTable`: answers the table's index (the default, the left and right
    /// throw-ins', the penalty's, the upper left, upper right, lower left and lower right
    /// corners'), -1 another.
    BallDestTable,
    /// `GetClosestNonControlledPlayerInDirection` of a direction, of a team: answers as
    /// [`MatchFn::FindClosestPlayerToBallFacing`].
    ClosestNonControlledInDirection(u16, u8),
    /// `Stoppage_Reset`.
    StoppageReset,
    /// `Stoppage_Delta` of a step: answers the step.
    StoppageDelta(u16),
    /// `Stoppage_MinuteRoll`: answers it.
    StoppageMinuteRoll,
    /// `Stoppage_Check`: answers it.
    StoppageCheck,
    /// `Stoppage_Whistle`.
    StoppageWhistle,
    /// `Stoppage_DeadBall` of ticks.
    StoppageDeadBall(u16),
    /// `Stoppage_ClockOnes` of a digit: answers it.
    StoppageClockOnes(u8),
    /// `Stoppage_ClockPlus`: answers it.
    StoppageClockPlus,
    /// `Stoppage_GoalMinute`: answers it.
    StoppageGoalMinute,
    /// `Sim_DrawCameraX`: answers it.
    SimDrawCameraX,
    /// `Sim_DrawHeight`: answers it.
    SimDrawHeight,
    /// `Sim_DrawCameraY`: answers it.
    SimDrawCameraY,
    /// `SetCameraCoordinates` of a position (the oracle's stub of upstream's simulation half).
    SetCameraCoordinates(i16, i16),
    /// `MoveCamera`.
    MoveCamera,
    /// `SetPlayerAnimationTable` of an animation table by its index of the 33, of the sprite of a
    /// slot.
    SetPlayerAnimationTable(u8, u16),
    /// `SetPlayerAnimationTableAndPictureIndex`, as [`MatchFn::SetPlayerAnimationTable`].
    SetPlayerAnimationTableAndPicture(u8, u16),
    /// `MovePlayers`.
    MovePlayers,
    /// A sound function of sfx_crowd.c by its index of [`SOUND_FUNCTIONS`].
    Sound(u8),
    /// `HandleKickSampleAndCrowd` of a wave, on channel 3: answers it.
    HandleKickSample(u16),
    /// `ActivateReferee`.
    ActivateReferee,
    /// `SetRefereeToLeavingState`.
    SetRefereeToLeavingState,
    /// `UpdateReferee`.
    UpdateReferee,
    /// `UpdateBookedPlayerNumberSprite`.
    UpdateBookedPlayerNumberSprite,
    /// `UpdateControlledPlayerNumbers`.
    UpdateControlledPlayerNumbers,
    /// `MarkPlayer`.
    MarkPlayer,
    /// `SetCurrentPlayerName`.
    SetCurrentPlayerName,
    /// A tackle's function of [`TACKLE_FUNCTIONS`] by index, of the sprite of a slot, of a team.
    Tackle(u8, u16, u8),
    /// `PlayerBeginTackling` of a direction, the sprite of a slot, a team.
    BeginTackling(i16, u16, u8),
    /// `ShouldGoalkeeperDive` of the keeper's slot, the ball's, a team: answers it.
    ShouldGoalkeeperDive(u16, u16, u8),
    /// `GoalkeeperDeflectedBall` of the ball's slot, a team.
    GoalkeeperDeflectedBall(u16, u8),
    /// `GoalkeeperClaimedTheBall` of the keeper's slot, the ball's, a team.
    GoalkeeperClaimedTheBall(u16, u16, u8),
    /// `CheckIfGoalkeeperClaimedTheBall`.
    CheckIfGoalkeeperClaimedTheBall,
    /// `GoalkeeperJumping` of a dive's direction, a speed's variant, a destination's direction,
    /// the keeper's slot, the ball's, a team.
    GoalkeeperJumping((i16, i16, i16), u16, u16, u8),
    /// `SetJumpHeaderHitAnimTable` of the sprite of a slot.
    SetJumpHeaderHitAnimTable(u16),
    /// `PlayerHittingJumpHeader` of the sprite of a slot, a team.
    PlayerHittingJumpHeader(u16, u8),
    /// `SetStaticHeaderDirection` of the sprite of a slot, a team.
    SetStaticHeaderDirection(u16, u8),
    /// `PlayerHittingStaticHeader` of the sprite of a slot, a team.
    PlayerHittingStaticHeader(u16, u8),
    /// `AttemptStaticHeader` of the sprite of a slot, a direction.
    AttemptStaticHeader(u16, u16),
    /// `PlayerAttemptingJumpHeader` of a direction, the sprite of a slot.
    PlayerAttemptingJumpHeader(u16, u16),
    /// A possession's function of [`POSSESSION_FUNCTIONS`] by index, of the sprite of a slot, of
    /// a team.
    Possession(u8, u16, u8),
    /// `CalculateIfPlayerWinsBall` of a direction, the sprite of a slot, a team.
    CalculateIfPlayerWinsBall(u16, u16, u8),
    /// A transition of [`TRANSITION_FUNCTIONS`] by index.
    Transition(u8),
    /// `GoalScored` by a team (1 the game's first), through the sprite of a slot.
    GoalScored(i16, u16),
    /// `CheckIfBallOutOfPlay`.
    CheckIfBallOutOfPlay,
    /// `UpdateBall`.
    UpdateBall,
    /// `DoGoalkeeperSprites`.
    DoGoalkeeperSprites,
    /// A result's or the clock's function of [`RESULT_FUNCTIONS`] by index.
    Result(u8),
    /// `UpdatePlayers` of a team.
    UpdatePlayers(u8),
    /// `SetPlayerWithNoBallDestination` of the sprite of a slot, a team, the ball's place.
    SetPlayerWithNoBallDestination(u16, u8, (i16, i16)),
    /// `UpdateGameTimersAndCameraBreakMode`, the two players' controls (`MATCH_*` bits) on the
    /// sticks.
    GameTimers([u8; 2]),
    /// `GameOver`.
    GameOver,
    /// `ResetAnimatedPatternsForBothTeams`.
    ResetAnimatedPatterns,
    /// `Player1StatusProc` (0) or `Player2StatusProc` (1), the players' controls on the sticks.
    PlayerStatus(u8, [u8; 2]),
    /// `UpdateAndApplyTeamControls`, the players' controls on the sticks.
    TeamControls([u8; 2]),
    /// An advert's function of [`ADVERT_FUNCTIONS`] by index.
    Adverts(u8),
    /// `DrawAnimatedPatterns`.
    DrawAnimatedPatterns,
    /// `UpdateAndDrawStatistics`, the players' controls on the sticks.
    Statistics([u8; 2]),
    /// `SaveCoordinatesForHighlights` of a sprite's picture or a marker, an x and a y.
    SaveCoordinates(i16, u16, u16),
    /// `SaveHighlightScene`.
    SaveHighlightScene,
    /// `HandleInstantReplayStateSwitch`.
    ReplaySwitch,
    /// `ApplyTeamTactics` of the top team's game record (0) or the bottom's (1).
    ApplyTeamTactics(u8),
    /// `InitializePlayerSpriteFrameIndices`.
    InitializePlayerSpriteFrameIndices,
    /// `BenchCheckControls`, the players' controls on the sticks.
    BenchCheckControls([u8; 2]),
    /// `DrawBenchAndSubsMenu`, its drawing the stubs'.
    DrawBenchAndSubsMenu,
    /// `MainKeysCheck` of a key, the formations' orders upstream's of the call's tactics: answers
    /// the highlights' loop asked (bit 0) and a fade (bit 1).
    MainKeysCheck(u16),
    /// `GetKey`: answers the key.
    GetKey,
    /// `MatchStep_ApplyInput` of each player's controls and key.
    ApplyInput([(u8, u8); 2]),
    /// `MatchStep_AdvanceClock`.
    AdvanceClock,
    /// `ReadTimerDelta`: answers the ticks.
    ReadTimerDelta,
    /// A frame stepped as src/netplay_match.c's step steps it, the players' controls and keys:
    /// `MatchStep_ApplyInput`, `GameLoop_Frame`; a frame played or held, `MatchStep_AdvanceClock`,
    /// the camera set where it is (`GameLoop_EndFrame`'s `SetCameraCoordinates`) and the vertical
    /// blank's fade ticks, no audio. Answers the frame's `GameFrameResult`, or [`STEP_PAUSED`]
    /// when the pause is held once its keys are read.
    Step([(u8, u8); 2]),
    /// The in-game teams' kits from two team files' (their kits' 10 bytes each, the shirt's
    /// pattern first): `SetTeamSecondaryColors` of each file's first kit, then
    /// `SetInGameTeamsFirstKits` when chosen, `SetInGameTeamsPrimaryColors` otherwise.
    Kits([u8; FILE_KITS], [u8; FILE_KITS], bool),
    /// `DetermineGoalieFaces` for both in-game teams into `_goalieFaces` (read with
    /// [`Oracle::goalie_faces`]).
    DetermineGoalieFaces,
    /// `InitInGamePlayer` of a player's file record (its bytes) into the top in-game team's
    /// player at a line-up place (of its 16), of a file index.
    InGamePlayer([u8; PLAYER_FILE], u16, u16),
    /// `SetPlayerNameAndFace` of a player's file record into the top in-game team's player at a
    /// line-up place (of its 16).
    PlayerNameAndFace([u8; PLAYER_FILE], u16),
    /// `InitInGameTeamStructure` of the setup's [`TeamBuild`], the formations from the tactics
    /// (`InitializeTacticsPositions`): answers the team's appearance, percent (`avgPricePct`).
    InGameTeam,
    /// A step of the match's end on the setup's [`EndBuild`]'s files from the in-game teams (the
    /// top's the first file's): read back with [`Oracle::form_teams`].
    AfterMatch(AfterMatch),
    /// A whole match (M6 #10s): the setup's [`StartBuild`] started as `StartMatch` starts it,
    /// its sequence then played (`InitGameRestoreTeams`, `GameLoop`), each frame by the next of
    /// the script's inputs as a recording's rig steps it (`MatchStep_ApplyInput`,
    /// `GameLoop_Frame`, `MatchStep_AdvanceClock`, `GameLoop_EndFrame`), until the script is
    /// played out or the match is over. The script is set with [`Oracle::set_match_script`], each
    /// frame's state after it read with [`Oracle::played_frames`] (which ones kept,
    /// [`Oracle::set_frames_kept`]); answers the frames played, none when upstream halts (the
    /// frames before its halt counted by [`Oracle::frames_played`]).
    WholeMatch,
    /// `InitializeInGameTeamsAndStartGame` of the setup's [`StartBuild`] up to its match (the
    /// match's sequence the oracle's: `SetPitchTypeAndNumber`, the match on, `InitGameSaveTeams`,
    /// then unwound): answers [`started`]'s packing. The teams as they kick off are read with
    /// [`Oracle::kick_off_teams`].
    StartMatch,
    /// `FadeOutToBlack`, waited for: answers the fade-out's level after (`_fadeCommand`).
    FadeOutToBlack,
    /// `FadeIn`, waited for: as [`MatchFn::FadeOutToBlack`].
    FadeIn,
    /// The match's highlights saved (`SetHilFileHeader` at the match's end, then
    /// `SaveJson_WriteHighlights`), the game's name, round and bench as
    /// [`Oracle::set_highlights_game`] set them: answers the writer's result, its file read with
    /// [`Oracle::highlights_written`].
    Highlights,
    /// `FadeOutAndIn`, waited for: as [`MatchFn::FadeOutToBlack`].
    FadeOutAndIn,
    /// A vertical blank's fade ticks (`_Int3TimerHandler`'s `FadeOutTick`, `FadeInTick`): as
    /// [`MatchFn::FadeOutToBlack`].
    FadeVBlank,
    /// `InitGameRestoreTeams`: answers the card chance (its high word) and the game's draw.
    InitGameRestoreTeams,
}

/// The .HIL file's scenes' bytes (`_hilStartOfGoalsBuffer` and `_inGameHilBuffer`: ten of 19000).
pub const HIL_SCENES_LEN: usize = 190_000;

/// The adverts' functions [`MatchFn::Adverts`] calls, by index.
pub const ADVERT_FUNCTIONS: [&str; 6] = [
    "InitAdvertisements",
    "SetAdvertisementsVisible",
    "SetAdvertisementsInvisible",
    "ManageAdvertisements",
    "UpdateCornerFlagSprite",
    "SpinBig_S_Sprite",
];

/// The engine's tactic slots the oracle sets (`_teamTacticsTable`'s first 18).
pub const TACTICS_SLOTS: usize = 18;

/// The bytes of a tactics record (`sizeof(TeamTactics)`).
pub const TACTICS_RECORD: usize = 370;

/// The pictures whose geometry the oracle sets (the SDL build's `_spriteGraphics`, 2931).
pub const PICTURES: usize = 2931;

/// A picture's geometry: its width, height and hotspot's x and y (`SpriteGraphics`' `pixWidth`,
/// `nlines`, `centerX`, `centerY`).
pub type PictureGeometry = [i16; 4];

/// The result's and the clock's functions [`MatchFn::Result`] calls, by index.
pub const RESULT_FUNCTIONS: [&str; 5] = [
    "ResetTime",
    "ResetResultSprites",
    "CopyPlayerNameLengths",
    "ShowResult",
    "UpdateTime",
];

/// The match's transitions [`MatchFn::Transition`] calls, by index.
pub const TRANSITION_FUNCTIONS: [&str; 14] = [
    "InitTeamsData",
    "InitPlayersBeforeEnteringPitch",
    "StartingMatch",
    "SetCameraMovingToShowerState",
    "EndFirstHalf",
    "FirstHalfJustEnded",
    "EndOfGame",
    "PlayersLeavingPitch",
    "GoToHalftime",
    "StartFirstExtraTime",
    "EndFirstExtraTime",
    "PrepareForInitialKick",
    "NextPenalty",
    "StartPenalties",
];

/// The possession's functions [`MatchFn::Possession`] calls, by index.
pub const POSSESSION_FUNCTIONS: [&str; 4] = [
    "DoPass",
    "PlayerKickingBall",
    "UpdatePlayerSpeed",
    "UpdatePlayerShotChanceTable",
];

/// The tackles' functions [`MatchFn::Tackle`] calls, by index.
pub const TACKLE_FUNCTIONS: [&str; 7] = [
    "PlayerTackledTheBallWeak",
    "PlayerTackledTheBallStrong",
    "SetPlayerDowntimeAfterTackle",
    "PlayerTackled",
    "PlayerTacklingTestFoul",
    "GoalkeeperCaughtTheBall",
    "TestFoulForPenaltyAndFreeKick",
];

/// The sound functions [`MatchFn::Sound`] calls, by index.
pub const SOUND_FUNCTIONS: [&str; 24] = [
    "CrowdResetMatchState",
    "TurnCrowdChantsOn",
    "TurnCrowdChantsOff",
    "PlayCrowdChants",
    "PlayEnqueuedSamples",
    "PlayPenaltySample",
    "PlaySample7IfNotTraining",
    "PlaySample1IfNotTraining",
    "PlaySample1",
    "PlaySample2IfNotTraining",
    "PlaySample4IfNotTraining",
    "PlaySample3IfNotTraining",
    "PlaySfxSample16",
    "PlayGoodPassSample",
    "PlayKickSample",
    "PlayRefereeWhistleSample",
    "PlayFoulWhistleSample",
    "PlayEndGameWhistleSample",
    "PlayMissGoalSample",
    "PlayPenalty",
    "PlayGameStateWhistleSample",
    "PlayGoalReplayBottomSample",
    "PlayGoalKickOffSample",
    "PlayCornerKickSample",
];

/// What a call is set up with: the match's shape and game style, the rules it is played by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchSetup {
    /// A long bench, a mod's words.
    pub shape: (bool, bool),
    /// The game style's upstream code.
    pub style: u8,
    /// The competition's suspensions' track (`_plgD3Param`).
    pub cards_track: u16,
    /// The tweaks on (`TWEAK_*` bits).
    pub tweaks: u32,
    /// A world's match rules on (`WRULE_*` bits).
    pub world_rules: u32,
    /// The testers' rule: no injuries, no cards.
    pub no_injuries_cards: bool,
    /// The world the match is played in, by its first year, none for 1996-97's game
    /// (`WorldRules_World`, `World_FirstYear`).
    pub world: Option<u16>,
    /// The game's type (`_gameType`: 4 a career).
    pub game_type: u16,
    /// A training match (`_trainingGame`).
    pub training: bool,
    /// The view the match is simulated in: its width, its height, the width it draws
    /// (`_sim_view_width`, `_sim_view_height`, `_sim_draw_width`).
    pub view: (i16, i16, i32),
    /// A recording's fixed random value (`_replayFixedRandom`), none.
    pub fixed_random: Option<u8>,
    /// Whether the match's shirt numbers 17 to 99 have sprites (`ShirtNumber_Sprite`'s
    /// `s_match.ok`, the oracle's stub's).
    pub shirt_numbers_made: bool,
    /// The game's length's index (`_gameLengthInGame`).
    pub game_length: u16,
    /// The chance of a foul's card (`_playerCardChance`).
    pub card_chance: i16,
    /// Whether the computer plays the game's first and second teams (`_team1Computer`,
    /// `_team2Computer`).
    pub computer_teams: (bool, bool),
    /// Who plays the game's first and second teams: the player's number, the coach's, whether
    /// the player coaches (`_topTeamPlayerNo`, `_topTeamCoachNo`, `_pl1Coach` and the bottom's).
    pub team_controls: [(u16, u16, u16); 2],
    /// The scorers' font (the stub `Text2Sprite`'s): each character's glyph's width from the
    /// space on, the glyphs' spacing, a space's width, a row's width.
    pub scorer_font: ([u16; 224], u16, u16, u16),
    /// The pitch's type (`_pitchNumberAndType`'s low byte): its ball factors set from upstream's
    /// tables after the style (`ApplyPitchPaletteAndFactors`'s factors).
    pub pitch: u8,
    /// The players' names' widths (`_plNamesLengthTable`).
    pub name_widths: [u8; 32],
    /// The game's first team's name's width (`_team1NameLength`).
    pub team1_name_width: u16,
    /// A second leg: whether the tie's second game, the first leg's goals (`_secondLeg`,
    /// `_playing2ndGame`, `_team1GoalsFirstLeg`, `_team2GoalsFirstLeg`), none.
    pub second_leg: Option<(bool, (u16, u16))>,
    /// The DOS release's view (`_gDosView`).
    pub dos_view: bool,
    /// The tactics of each engine slot's record (`_teamTacticsTable`), none for upstream's as
    /// compiled.
    pub tactics: Option<[[u8; TACTICS_RECORD]; TACTICS_SLOTS]>,
    /// The pictures' geometry (`SpriteGraphics` through `_spriteGraphicsPtr`, each its ordinal's).
    pub pictures: [PictureGeometry; PICTURES],
    /// The settings' highlights saved and replays of each goal (`_autoSaveHighlights`,
    /// `_autoReplays`).
    pub highlights: (bool, bool),
    /// An online match (the stub `NetplayMatch_IsLive`'s).
    pub online: bool,
    /// The original's fire hold lockout (`_gOriginalFireHoldLockout`).
    pub fire_hold_lockout: bool,
    /// The kits' colours judged alike by the extended rule, else by the original's tables
    /// (`KitVariants_SetRule`).
    pub extended_kits: bool,
    /// The stands' fans swapped (`_fansSidesSwapped`).
    pub fans_sides_swapped: bool,
    /// What the players' form is rolled from, none to leave it as it was.
    pub form: Option<FormSetup>,
    /// The faces the players' pictures are drawn with, none to leave them.
    pub faces: Option<FacesSetup>,
    /// The bench's settings.
    pub bench: BenchSetup,
    /// The keyboard's queue (`_keyBuffer`, `_keyCount`), none to leave it.
    pub keys: Option<KeyQueueSetup>,
    /// The teams as they kicked off, none to leave them.
    pub kick_off: Option<KickOffSetup>,
    /// What [`MatchFn::InGameTeam`] builds an in-game team from, none for the other calls.
    pub team_build: Option<TeamBuild>,
    /// What [`MatchFn::StartMatch`] starts the match from, none for the other calls.
    pub start_build: Option<StartBuild>,
    /// What [`MatchFn::AfterMatch`] keeps the match's end in, none for the other calls.
    pub end_build: Option<EndBuild>,
    /// Whether the highlights are asked for (`_goIntoHighlightsLoop`), no replay of them running
    /// (`_normalReplayRunning`): [`MatchFn::Step`]'s.
    pub go_into_highlights: bool,
}

/// A team file's kits' bytes (`prShirtType` to `secSocksColor`).
pub const FILE_KITS: usize = 10;

/// A player's file record's bytes (`sizeof(PlayerFile)`).
pub const PLAYER_FILE: usize = 38;

/// The goalkeepers' faces' bytes (`sizeof(GoalieFaceState)`).
pub const GOALIE_FACES: usize = 10;

/// [`MatchFn::Step`]'s answer for a frame held paused, once its pause's keys are read (upstream
/// waits for the keyboard inside the frame).
pub const STEP_PAUSED: i64 = 5;

/// The bytes of a team's game record in the C struct's own layout (`sizeof(TeamGame)`).
pub const TEAM_GAME: usize = 1018;

/// The bytes of a long bench's places past the game's (`g_lbExtra`'s 2 teams' 10 of 61).
pub const LONG_BENCH_EXTRA: usize = 1220;

/// The teams as they kicked off (M6 #10i): `_topTeamSaved`, `_bottomTeamSaved` (the C struct's
/// layout, its words native) and a long bench's `s_kickoff`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KickOffSetup {
    /// The top team's record.
    pub top: [u8; TEAM_GAME],
    /// The bottom team's.
    pub bottom: [u8; TEAM_GAME],
    /// A long bench's places.
    pub long_bench: [u8; LONG_BENCH_EXTRA],
}

/// What [`MatchFn::InGameTeam`] builds an in-game team from (M6 #10p).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamBuild {
    /// The team's record (`TeamFileEx`): the form's first team's (`GetPlayer` finds it by its
    /// number), its number the menus' current team's (`_currentTeamNumber`).
    pub record: [u8; TEAM_RECORD],
    /// The in-game team built: the bottom's, the top's otherwise.
    pub bottom: bool,
    /// Whether the record is the menus' current team's own (`_currentTeam`, a copy of it).
    pub current: bool,
    /// The file index of each line-up place's player (`_playerPositions`).
    pub order: [u8; LINE_UP],
    /// The players picked: the top's, the bottom's (`_team1SelectedPlayerIndex`,
    /// `_team2SelectedPlayerIndex`), the current team's (`_currentTeamSelectedPlayerPosition`).
    pub picked: [u16; 3],
    /// A training game's teams' names (`_teamAName`, `_teamBName`).
    pub names: [[u8; TEAM_NAME]; 2],
    /// A game of equal player teams (`_allPlayerTeamsEqual`): the selected teams' average value
    /// (`_avgSelectedTeamsPlayerPrice`); none otherwise.
    pub equal_teams: Option<u16>,
}

/// A step of the match's end ([`MatchFn::AfterMatch`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterMatch {
    /// `InitInGameTeams_PlayerControlled` of both files, the track of cards its mode.
    Countdown,
    /// `AccumulateMatchGoalsIntoTeamFile` of each team into its file, the goals' column.
    Goals(u16),
    /// `UpdatePlayerInjuries` of each team into its file.
    Injuries,
    /// `ApplyPlayerStatusAfterSim` of each team into its file.
    Status,
    /// `WorldRules_GkAfterMatch` of each team into its file (in a world [`EndBuild`] plays).
    Keepers,
}

/// What [`MatchFn::AfterMatch`] keeps the match's end in (M6 #10r).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndBuild {
    /// The game's teams' records (`TeamFileEx`, the form's: `GetPlayer` finds each by its
    /// number), the top's first.
    pub files: [[u8; TEAM_RECORD]; 2],
    /// The statuses a computer club's records keep: its cards, its injuries
    /// (`WorldRules_CpuOpen`).
    pub computer: (bool, bool),
    /// Whether the players' cards are kept as drawn (`ShouldApplyRandomPlayerStatusAfterSim`).
    pub drawn_cards: bool,
    /// The world played through the step, none for 1996-97's game (its keepers' generator's
    /// state after: [`Oracle::keepers_seed`]).
    pub world: Option<KeeperWorld>,
}

/// The selected teams [`StartBuild`] gives (`_selectedTeams`' first).
pub const START_SELECTED: usize = 4;

/// What [`MatchFn::StartMatch`] starts the match from (M6 #10q).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartBuild {
    /// The game's teams' records (`TeamFileEx`), the first the top's: the form's teams
    /// (`GetPlayer`, `GetTeamPointer` find each by its number), each line-up its file's.
    pub records: [[u8; TEAM_RECORD]; 2],
    /// Whether a kit was chosen before the match (`Uniform_Kits`' answer, the files' kits
    /// copied).
    pub kits_chosen: bool,
    /// The players picked (`_team1SelectedPlayerIndex`, `_team2SelectedPlayerIndex`).
    pub picked: [u16; 2],
    /// A training game's teams' names (`_teamAName`, `_teamBName`).
    pub names: [[u8; TEAM_NAME]; 2],
    /// The selected teams' players' prices (`_selectedTeams`' first `_numSelectedTeams`), their
    /// count, and whether the player teams are made equal (`_allPlayerTeamsEqual`).
    pub selected: ([[u8; LINE_UP]; START_SELECTED], u16, bool),
    /// The pitch: by month (`_gamePitchTypeOrSeason`), the month (`_gameSeason`), the type
    /// (`_gamePitchType`, below 0 drawn), its picture drawn (`randomizePitch`).
    pub pitch: (u16, u16, i16, bool),
    /// The substitutes a team may make and names (`minSubs`, `maxSubs`).
    pub subs: (u16, u16),
    /// A friendly (`_isGameFriendly`).
    pub friendly: bool,
    /// The game's length (`_gameLength`).
    pub game_length: u16,
    /// Each player's stick held (`MATCH_*` controls) as the fire's release is waited for.
    pub held: [u8; 2],
    /// The mode a player's availability is read in as his match value is reckoned
    /// (`_inEditTactics`).
    pub value_mode: i16,
    /// The stadium's screen's wait left out (`_gNoLoadPause`, SWOS.ini's `no_load_pause`).
    pub no_load_pause: bool,
}

/// Where [`started`] puts the bottom team's appearance: past the top's word.
const BOTTOM_APPEARANCE_AT: u32 = 16;

/// Where [`started`] puts the pitch (`_pitchNumberAndType`'s word).
const PITCH_AT: u32 = 32;

/// Where [`started`] puts the fans' sides swapped.
const SWAPPED_AT: u32 = 48;

/// Where [`started`] puts whether the computer plays the top team, the bottom's the next bit.
const COMPUTER_AT: u32 = 49;

/// Where [`started`] puts the game's length played.
const GAME_LENGTH_AT: u32 = 52;

/// [`MatchFn::StartMatch`]'s answer: the appearances (the top's word, then the bottom's), the
/// pitch (`_pitchNumberAndType`), the fans' sides swapped, whether the computer plays each team,
/// the game's length played (`_gameLengthInGame`).
#[must_use]
pub fn started(
    appearances: [u16; 2],
    pitch: u16,
    swapped: bool,
    (computer, game_length): ([bool; 2], u16),
) -> i64 {
    let bit = |on: bool, at: u32| i64::from(on) << at;
    i64::from(appearances[0])
        | i64::from(appearances[1]) << BOTTOM_APPEARANCE_AT
        | i64::from(pitch) << PITCH_AT
        | bit(swapped, SWAPPED_AT)
        | bit(computer[0], COMPUTER_AT)
        | bit(computer[1], COMPUTER_AT + 1)
        | i64::from(game_length) << GAME_LENGTH_AT
}

/// The line-up places a team's record orders (`_playerPositions`' first 16).
pub const LINE_UP: usize = 16;

/// A team's name's bytes (`teamName[17]`).
pub const TEAM_NAME: usize = 17;

/// The keyboard's queue's scancodes (`_keyBuffer`'s 12) and their count (`_keyCount`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyQueueSetup {
    /// The scancodes.
    pub buffer: [u8; 12],
    /// Their count.
    pub count: u16,
}

/// The bench's settings (M6 #10g): a team's places (long_bench.c `s_places`), the substitutes a
/// team may make (`_maxSubsPerTeam`) and names (`_gameMaxSubstitutes`), one more in extra time
/// (`s_et`), the taps not counted (`_gBenchTapsOff`), the computer's injury substitutions allowed
/// each team (`_aiInjurySubsTeam1Allowed`, `_aiInjurySubsTeam2Allowed`; the tweak is the call's
/// tweaks').
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BenchSetup {
    /// A team's places: none to leave them as the match's shape has them.
    pub places: Option<u16>,
    /// The substitutes a team may make.
    pub max_subs: u16,
    /// The substitutes a team names.
    pub bench_size: u16,
    /// One more in extra time.
    pub extra_time_sub: bool,
    /// The taps not counted, each player's (the first's, the second's).
    pub taps_off: [bool; 2],
    /// The computer's injury substitutions allowed each team.
    pub ai_injury_subs: [bool; 2],
}

/// The faces the players' pictures are drawn with (M6 #10f): each in his own skin
/// (`_useIndividualPlayerSkinColor`), the goalkeepers' faces (`_goalieFaces`), each team's face
/// 3's frame offset (the oracle's `Face3_FrameOffset`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FacesSetup {
    /// Each in his own skin.
    pub individual: bool,
    /// The goalkeepers' faces.
    pub goalkeepers: [u8; 10],
    /// Each team's face 3's frame offset.
    pub face3: [i16; 2],
}

/// The bytes of a selected team's record (`sizeof(TeamFileEx)`).
pub const TEAM_RECORD: usize = 684;

/// What the players' form is rolled from (M6 #10e): the game's two teams' records (`_gameTeam1`,
/// `_gameTeam2`, and the records `GetPlayer` finds by their numbers), their appearance
/// (`_team1AppPercent`, `_team2AppPercent`), the game's draw (`_gameRandValue`), a friendly
/// (`_isGameFriendly`), the pitch drawn at random (`_plgD0Param`), the day
/// (`_currentSeasonShowing`, `_newRandomSeedCopy`) and the session's seed (`_randomSeed`). The
/// competition is cleared: no standing counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormSetup {
    /// The game's teams' records.
    pub teams: [[u8; TEAM_RECORD]; 2],
    /// Their appearance.
    pub appearances: [u16; 2],
    /// The game's draw.
    pub game_draw: u16,
    /// A friendly.
    pub friendly: bool,
    /// The pitch drawn at random.
    pub random_pitch: bool,
    /// The day: the season shown, the seed's copy.
    pub day: (u16, u8),
    /// The session's seed.
    pub random_seed: u16,
}

/// What the match keeps outside the registry that it reads back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MatchExtra {
    /// `_overlayActiveFlag`.
    pub overlay_active: u16,
    /// `_lastTeamBooked`: 0 null, 1 the top team, 2 the bottom, 3 the -1 sentinel.
    pub last_team_booked: u8,
    /// `_audioDbgFlagA`.
    pub audio_flag: u8,
    /// src/bench_subs.c's `s_opponentPage`.
    pub opponent_page: u16,
}

/// A call the match made to the audio (the oracle's stubs record them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCall {
    /// `AudioChannelQueueNextWaveIfEnabled`.
    Wave {
        /// The channel.
        channel: u16,
        /// The wave.
        wave: u16,
    },
    /// `AudioApplyPresetToChannels`.
    Preset(u16),
    /// `AudioSetChannelVolume`.
    Volume {
        /// The channel.
        channel: u16,
        /// The volume.
        volume: u16,
    },
    /// `Audio_DosEvent`.
    Dos {
        /// The event.
        event: u8,
        /// Its argument.
        arg: u16,
    },
}

impl Oracle {
    /// `function` run on the match state of portable bytes `state` (both tiers) and `extra`, the
    /// match set up by `setup`: the state's bytes and extra after
    /// it and the function's answer (0 for none), none when upstream refuses the state.
    #[must_use]
    pub fn match_call(
        &mut self,
        (state, extra): (&[u8], MatchExtra),
        setup: MatchSetup,
        function: MatchFn,
    ) -> Option<(Vec<u8>, MatchExtra, i64)> {
        ffi::match_call::call((state, extra), setup, function)
    }

    /// The calls the last [`Oracle::match_call`] made to the audio, oldest first.
    #[must_use]
    pub fn audio_calls(&mut self) -> Vec<AudioCall> {
        ffi::engine::audio_calls()
    }

    /// The keyboard's queue, as upstream has it.
    #[must_use]
    pub fn key_queue(&mut self) -> KeyQueueSetup {
        ffi::match_call::key_queue()
    }

    /// The goalkeepers' faces (`_goalieFaces`'s 10 bytes), as upstream has them.
    #[must_use]
    pub fn goalie_faces(&mut self) -> [u8; GOALIE_FACES] {
        ffi::match_call::goalie_faces()
    }

    /// The game's teams' records (the form's, `GetPlayer`'s), as upstream has them.
    #[must_use]
    pub fn form_teams(&mut self) -> [[u8; TEAM_RECORD]; 2] {
        ffi::match_call::form_teams()
    }

    /// The teams as they kicked off (`_topTeamSaved`, `_bottomTeamSaved`), the C struct's
    /// layout.
    #[must_use]
    pub fn kick_off_teams(&mut self) -> [[u8; TEAM_GAME]; 2] {
        ffi::match_call::kick_off_teams()
    }

    /// The .HIL file's scenes' bytes, as upstream has them.
    #[must_use]
    pub fn hil_scenes(&mut self) -> Vec<u8> {
        ffi::match_call::hil_scenes()
    }

    /// The .HIL file's scenes' bytes set to `scenes`' (their first [`HIL_SCENES_LEN`]).
    pub fn set_hil_scenes(&mut self, scenes: &[u8]) {
        ffi::match_call::set_hil_scenes(scenes);
    }

    /// The game's name and round (`_gameName`, `_gameRound`: 40 bytes each) and its bench
    /// (`_gameMaxSubstitutes`) the next [`MatchFn::Highlights`] saves.
    pub fn set_highlights_game(&mut self, names: [[u8; GAME_TEXT_LEN]; 2], bench: u16) {
        ffi::match_call::set_highlights_game(names, bench);
    }

    /// The highlights file the last [`MatchFn::Highlights`] wrote, taken.
    #[must_use]
    pub fn highlights_written(&mut self) -> Vec<u8> {
        ffi::save::take_written()
    }

    /// The inputs [`MatchFn::WholeMatch`] plays its frames by: each frame's two players'
    /// controls and keys.
    pub fn set_match_script(&mut self, script: &[[(u8, u8); 2]]) {
        ffi::match_call::set_match_script(script);
    }

    /// The frames the last [`MatchFn::WholeMatch`] played to its end, the script's end or
    /// upstream's halt (the frame it halts in not counted).
    #[must_use]
    pub fn frames_played(&mut self) -> usize {
        ffi::match_call::frames_played()
    }

    /// Which frames' states the next [`MatchFn::WholeMatch`] keeps (every frame's after it
    /// otherwise).
    pub fn set_frames_kept(&mut self, kept: FramesKept) {
        ffi::match_call::set_frames_kept(kept);
    }

    /// The frames the last [`MatchFn::WholeMatch`] played: each one's state after it (the
    /// portable encoding) and the unregistered state, oldest first; its last alone when
    /// [`FramesKept::Last`] was set.
    #[must_use]
    pub fn played_frames(&mut self) -> Vec<(Vec<u8>, MatchExtra)> {
        ffi::match_call::played_frames()
    }
}
