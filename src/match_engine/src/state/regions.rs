//! The match state's regions (upstream src/sim_state.c's registry, generated from it with the
//! sizes upstream's build reports): every global the match reads and writes, typed and grouped
//! as the registry groups them. The sprites are one table ([`Sprites`]); a long bench's places and
//! a gameplay mod's words are there only while the match has them.
#![allow(clippy::struct_field_names)]

use openswos_hil_resource::TeamGame;
use openswos_math::Fixed;

use super::super::portable::{Pointer, RingByte, TacticsByte, TeamSide, TileSlot};
use super::super::records::{ScorerInfo, TeamInfo};
use super::super::sprites::SpriteId;
use super::codes::{BenchMenu, BreakStep, CardShown, RefereeState, ReplayState};
use super::{GOAL_RING_LEN, blank_ring, blank_team_game};

/// `_gameTime`'s length.
pub(crate) const GAME_TIME_LEN: usize = 4;

/// `g_stoppageB`'s length.
pub(crate) const STOPPAGE_B_LEN: usize = 8;

/// `g_stoppageW`'s length.
pub(crate) const STOPPAGE_W_LEN: usize = 2;

/// `g_stoppageL`'s length.
pub(crate) const STOPPAGE_L_LEN: usize = 3;

/// `g_matchInputLatch`'s length.
pub(crate) const MATCH_INPUT_LATCH_LEN: usize = 6;

/// `_statsNumber`'s length.
pub(crate) const STATS_NUMBER_LEN: usize = 6;

/// `_team1StatsData`'s length.
pub(crate) const TEAM1_STATS_DATA_LEN: usize = 7;

/// `_team2StatsData`'s length.
pub(crate) const TEAM2_STATS_DATA_LEN: usize = 7;

/// `_benchColors`'s length.
pub(crate) const BENCH_COLORS_LEN: usize = 9;

/// `_plNamesLengthTableCopy`'s length.
pub(crate) const PL_NAMES_LENGTH_TABLE_COPY_LEN: usize = 32;

/// `_plOrdinalsTable`'s length.
pub const PL_ORDINALS_TABLE_LEN: usize = 32;

/// `g_lbExtra`'s length.
pub(crate) const LB_EXTRA_LEN: usize = 1220;

/// `g_lbOrdinals`'s length.
pub(crate) const LB_ORDINALS_LEN: usize = 20;

/// `g_lbNameLenCopy`'s length.
pub(crate) const LB_NAME_LEN_COPY_LEN: usize = 20;

/// `_animPatternsRandomTable`'s length.
pub(crate) const ANIM_PATTERNS_RANDOM_TABLE_LEN: usize = 64;

/// `_animatedPatterns`'s length.
pub(crate) const ANIMATED_PATTERNS_LEN: usize = 8;

/// `_pitchDatBuffer:top_fans`'s length.
pub(crate) const PITCH_DAT_BUFFER_TOP_FANS_LEN: usize = 126;

/// `_pitchDatBuffer:bottom_fans`'s length.
pub(crate) const PITCH_DAT_BUFFER_BOTTOM_FANS_LEN: usize = 126;

/// `_sortedSprites`'s length.
pub(crate) const SORTED_SPRITES_LEN: usize = 78;

/// `g_spriteAnimVisible`'s length.
pub(crate) const SPRITE_ANIM_VISIBLE_LEN: usize = 128;

/// `_team1Scorers`'s length.
pub(crate) const TEAM1_SCORERS_LEN: usize = 8;

/// `_team2Scorers`'s length.
pub(crate) const TEAM2_SCORERS_LEN: usize = 8;

/// `_team1ScorerSpritesWidths`'s length.
pub(crate) const TEAM1_SCORER_SPRITES_WIDTHS_LEN: usize = 8;

/// `_team2ScorerSpritesWidths`'s length.
pub(crate) const TEAM2_SCORER_SPRITES_WIDTHS_LEN: usize = 8;

/// The clock: the ticks, the frame and in-game counters, the game's time, a world's stoppage time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Clock {
    /// `_currentGameTick`.
    pub current_game_tick: u16,
    /// `_currentTick`.
    pub current_tick: u16,
    /// `_lastGameTick`.
    pub last_game_tick: u16,
    /// `_lastFrameTicks`.
    pub last_frame_ticks: u16,
    /// `_frameCount`.
    pub frame_count: u16,
    /// `_inGameCounter`.
    pub in_game_counter: u16,
    /// `_gameSeconds`.
    pub game_seconds: u16,
    /// `_secondsSwitchAccumulator`.
    pub seconds_switch_accumulator: u16,
    /// `_gameTime`.
    pub game_time: [u8; GAME_TIME_LEN],
    /// `g_stoppageB`.
    pub stoppage_b: [u8; STOPPAGE_B_LEN],
    /// `g_stoppageW`.
    pub stoppage_w: [u16; STOPPAGE_W_LEN],
    /// `g_stoppageL`.
    pub stoppage_l: [u32; STOPPAGE_L_LEN],
    /// `_playGame`.
    pub play_game: u16,
}

/// What turning the players' inputs into game events remembers (`g_matchInputLatch`: two bench buttons held, two pending, two keys held).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct InputLatch {
    /// `g_matchInputLatch`.
    pub match_input_latch: [u8; MATCH_INPUT_LATCH_LEN],
}

/// The match's flow: its state, breaks, extra time and penalties, timers, the statistics shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Flow {
    /// `_gameState`.
    pub game_state: u16,
    /// `_gameStatePl`.
    pub game_state_pl: u16,
    /// `_breakState`.
    pub break_state: u16,
    /// `_breakCameraMode`.
    pub break_camera_mode: BreakStep,
    /// `_extraTimeState`.
    pub extra_time_state: u16,
    /// `_penaltiesState`.
    pub penalties_state: u16,
    /// `_fireBlocked`.
    pub fire_blocked: u16,
    /// `_statsTimer`.
    pub stats_timer: u16,
    /// `_resultTimer`.
    pub result_timer: u16,
    /// `_endGameCounter`.
    pub end_game_counter: u16,
    /// `_goalOut`.
    pub goal_out: u16,
    /// `_isGoalAttempt`.
    pub is_goal_attempt: u16,
    /// `_stoppageEventTimer`.
    pub stoppage_event_timer: u16,
    /// `_stoppageTimerActive`.
    pub stoppage_timer_active: u16,
    /// `_stoppageTimerTotal`.
    pub stoppage_timer_total: u16,
    /// `_AI_maxStoppageTime`.
    pub ai_max_stoppage_time: u16,
    /// `_teamPlayingUp`.
    pub team_playing_up: u16,
    /// `_teamStarting`.
    pub team_starting: u16,
    /// `_teamSwitchCounter`.
    pub team_switch_counter: u16,
    /// `_playRefereeWhistle`.
    pub play_referee_whistle: u16,
    /// `_endOfHalfWriteOnly`.
    pub end_of_half_write_only: u16,
    /// `_fadeState`.
    pub fade_state: u16,
    /// `_fadeInitFlag`.
    pub fade_init_flag: u16,
    /// `_foulXCoordinate`.
    pub foul_xcoordinate: u16,
    /// `_foulYCoordinate`.
    pub foul_ycoordinate: u16,
    /// `_strikeDestX`.
    pub strike_dest_x: u16,
    /// `_throwInPassOrKick`.
    pub throw_in_pass_or_kick: u16,
    /// `_waitForPlayerToGoInTimer`.
    pub wait_for_player_to_go_in_timer: u16,
    /// `_nobodysBallTimer`.
    pub nobodys_ball_timer: u16,
    /// `_nobodysBallLastFrame`.
    pub nobodys_ball_last_frame: u16,
    /// `_ballOutOfGameTimer`.
    pub ball_out_of_game_timer: u16,
    /// `_runSlower`.
    pub run_slower: u16,
    /// `_hideBall`.
    pub hide_ball: u16,
    /// `_goalScored`.
    pub goal_scored: u16,
    /// `_showStats`.
    pub show_stats: u16,
    /// `_statsNumber`.
    pub stats_number: [i8; STATS_NUMBER_LEN],
    /// `_statsTeam1Goals`.
    pub stats_team1_goals: u16,
    /// `_statsTeam2Goals`.
    pub stats_team2_goals: u16,
    /// `_statsTeam1GoalsCopy`.
    pub stats_team1_goals_copy: u16,
    /// `_statsTeam2GoalsCopy`.
    pub stats_team2_goals_copy: u16,
    /// `_statsTeam1GoalsCopy2`.
    pub stats_team1_goals_copy2: u16,
    /// `_statsTeam2GoalsCopy2`.
    pub stats_team2_goals_copy2: u16,
}

/// The camera.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Camera {
    /// `_cameraX`.
    pub camera_x: Fixed,
    /// `_cameraY`.
    pub camera_y: Fixed,
    /// `_cameraXVelocity`.
    pub camera_xvelocity: u16,
    /// `_cameraYVelocity`.
    pub camera_yvelocity: u16,
    /// `_cameraDirection`.
    pub camera_direction: u16,
    /// `_cameraCoordinatesValid`.
    pub camera_coordinates_valid: u16,
    /// `_cameraLeavingSubsTimer`.
    pub camera_leaving_subs_timer: u16,
    /// `_goalCameraMode`.
    pub goal_camera_mode: u16,
}

/// The ball's and the players' bookkeeping: quadrants, the ball's next and defensive positions, the last players and teams to play, score or keep.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct BallBook {
    /// `_ballQuadrantIndex`.
    pub ball_quadrant_index: u16,
    /// `_playerXQuadrantOffset`.
    pub player_xquadrant_offset: u16,
    /// `_playerYQuadrantOffset`.
    pub player_yquadrant_offset: u16,
    /// `_ballDefensiveX`.
    pub ball_defensive_x: u16,
    /// `_ballDefensiveY`.
    pub ball_defensive_y: u16,
    /// `_ballDefensiveZ`.
    pub ball_defensive_z: u16,
    /// `_ballInGoalkeeperArea`.
    pub ball_in_goalkeeper_area: u16,
    /// `_ballInLowerPenaltyArea`.
    pub ball_in_lower_penalty_area: u16,
    /// `_ballInUpperPenaltyArea`.
    pub ball_in_upper_penalty_area: u16,
    /// `_ballNextGroundX`.
    pub ball_next_ground_x: u16,
    /// `_ballNextX`.
    pub ball_next_x: u16,
    /// `_ballNextY`.
    pub ball_next_y: u16,
    /// `_ballNextYGroundY`.
    pub ball_next_yground_y: u16,
    /// `_ballNotHighX`.
    pub ball_not_high_x: u16,
    /// `_ballNotHighY`.
    pub ball_not_high_y: u16,
    /// `_ballNotHighZ`.
    pub ball_not_high_z: u16,
    /// `_playerHadBall`.
    pub player_had_ball: u16,
    /// `_playerTurnFlags`.
    pub player_turn_flags: u8,
    /// `_lastPlayerPlayed`.
    pub last_player_played: Pointer<SpriteId>,
    /// `_lastPlayerBeforeGoalkeeper`.
    pub last_player_before_goalkeeper: Pointer<SpriteId>,
    /// `_lastKeeperPlayed`.
    pub last_keeper_played: Pointer<SpriteId>,
    /// `_lastPlayerScored`.
    pub last_player_scored: Pointer<SpriteId>,
    /// `_lastTeamPlayed`.
    pub last_team_played: Pointer<TeamSide>,
    /// `_lastTeamPlayedBeforeBreak`.
    pub last_team_played_before_break: Pointer<TeamSide>,
    /// `_lastTeamScored`.
    pub last_team_scored: Pointer<TeamSide>,
    /// `_teamScoredDataPtr`.
    pub team_scored_data_ptr: Pointer<TeamSide>,
    /// `_teamScoredGamePtr`.
    pub team_scored_game_ptr: Pointer<TeamSide>,
    /// `_currentScorer`.
    pub current_scorer: Pointer<SpriteId>,
    /// `_winningTeamPtr`.
    pub winning_team_ptr: Pointer<TeamSide>,
    /// `_lastTeamScoredNumber`.
    pub last_team_scored_number: u16,
}

/// The computer's play: its counters and timers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Ai {
    /// `_aiCounter`.
    pub ai_counter: u16,
    /// `_aiResumePlayTimer`.
    pub ai_resume_play_timer: u16,
    /// `_aiTurnDirection`.
    pub ai_turn_direction: u16,
    /// `_aiRand`.
    pub ai_rand: u16,
    /// `_aiAttackHalf`.
    pub ai_attack_half: u16,
    /// `_totalSkillsFactorSum`.
    pub total_skills_factor_sum: u16,
}

/// The two teams: their game records, match info, statistics and tactics.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Teams {
    /// `_topTeamInGame`.
    pub top_team_in_game: TeamGame,
    /// `_bottomTeamInGame`.
    pub bottom_team_in_game: TeamGame,
    /// `_topTeamData`.
    pub top_team_data: TeamInfo,
    /// `_bottomTeamData`.
    pub bottom_team_data: TeamInfo,
    /// `_team1StatsData`.
    pub team1_stats_data: [u16; TEAM1_STATS_DATA_LEN],
    /// `_team2StatsData`.
    pub team2_stats_data: [u16; TEAM2_STATS_DATA_LEN],
    /// `_pl1Tactics`.
    pub pl1_tactics: u16,
    /// `_pl2Tactics`.
    pub pl2_tactics: u16,
}

impl Teams {
    /// The match info of the team of `side`.
    #[must_use]
    pub fn info(&self, side: TeamSide) -> &TeamInfo {
        match side {
            TeamSide::Top => &self.top_team_data,
            TeamSide::Bottom => &self.bottom_team_data,
        }
    }

    /// The match info of the team of `side`, to change.
    pub fn info_mut(&mut self, side: TeamSide) -> &mut TeamInfo {
        match side {
            TeamSide::Top => &mut self.top_team_data,
            TeamSide::Bottom => &mut self.bottom_team_data,
        }
    }

    /// The game's record of the team of `side`.
    #[must_use]
    pub(crate) fn in_game(&self, side: TeamSide) -> &TeamGame {
        match side {
            TeamSide::Top => &self.top_team_in_game,
            TeamSide::Bottom => &self.bottom_team_in_game,
        }
    }

    /// The game's record of the team of `side`, to change.
    pub fn in_game_mut(&mut self, side: TeamSide) -> &mut TeamGame {
        match side {
            TeamSide::Top => &mut self.top_team_in_game,
            TeamSide::Bottom => &mut self.bottom_team_in_game,
        }
    }
}

impl Default for Teams {
    fn default() -> Self {
        Self {
            top_team_in_game: blank_team_game(),
            bottom_team_in_game: blank_team_game(),
            top_team_data: TeamInfo::default(),
            bottom_team_data: TeamInfo::default(),
            team1_stats_data: [0; TEAM1_STATS_DATA_LEN],
            team2_stats_data: [0; TEAM2_STATS_DATA_LEN],
            pl1_tactics: 0,
            pl2_tactics: 0,
        }
    }
}

/// The referee and the cards.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Referee {
    /// `_refState`.
    pub ref_state: RefereeState,
    /// `_refTimer`.
    pub ref_timer: u16,
    /// `_whichCard`.
    pub which_card: CardShown,
    /// `_bookedPlayer`.
    pub booked_player: Pointer<SpriteId>,
}

/// The controls the game derived from the inputs, last frame's included.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Controls {
    /// `_pl1Direction`.
    pub pl1_direction: u16,
    /// `_pl2Direction`.
    pub pl2_direction: u16,
    /// `_pl1Fire`.
    pub pl1_fire: u8,
    /// `_pl2Fire`.
    pub pl2_fire: u8,
    /// `_pl1ShortFire`.
    pub pl1_short_fire: u8,
    /// `_pl2ShortFire`.
    pub pl2_short_fire: u8,
    /// `_pl1Up`.
    pub pl1_up: u8,
    /// `_pl1Down`.
    pub pl1_down: u8,
    /// `_pl1Left`.
    pub pl1_left: u8,
    /// `_pl1Right`.
    pub pl1_right: u8,
    /// `_pl2Up`.
    pub pl2_up: u8,
    /// `_pl2Down`.
    pub pl2_down: u8,
    /// `_pl2Left`.
    pub pl2_left: u8,
    /// `_pl2Right`.
    pub pl2_right: u8,
    /// `_pl1UpRight`.
    pub pl1_up_right: u8,
    /// `_pl1UpLeft`.
    pub pl1_up_left: u8,
    /// `_pl1DownLeft`.
    pub pl1_down_left: u8,
    /// `_pl1DownRight`.
    pub pl1_down_right: u8,
    /// `_pl2UpRight`.
    pub pl2_up_right: u8,
    /// `_pl2UpLeft`.
    pub pl2_up_left: u8,
    /// `_pl2DownLeft`.
    pub pl2_down_left: u8,
    /// `_pl2DownRight`.
    pub pl2_down_right: u8,
    /// `_pl1WasUp`.
    pub pl1_was_up: u8,
    /// `_pl1WasDown`.
    pub pl1_was_down: u8,
    /// `_pl1WasLeft`.
    pub pl1_was_left: u8,
    /// `_pl1WasRight`.
    pub pl1_was_right: u8,
    /// `_pl2WasUp`.
    pub pl2_was_up: u8,
    /// `_pl2WasDown`.
    pub pl2_was_down: u8,
    /// `_pl2WasLeft`.
    pub pl2_was_left: u8,
    /// `_pl2WasRight`.
    pub pl2_was_right: u8,
    /// `_pl1UpPress`.
    pub pl1_up_press: u8,
    /// `_pl1DownPress`.
    pub pl1_down_press: u8,
    /// `_pl1LeftPress`.
    pub pl1_left_press: u8,
    /// `_pl1RightPress`.
    pub pl1_right_press: u8,
    /// `_pl2UpPress`.
    pub pl2_up_press: u8,
    /// `_pl2DownPress`.
    pub pl2_down_press: u8,
    /// `_pl2LeftPress`.
    pub pl2_left_press: u8,
    /// `_pl2RightPress`.
    pub pl2_right_press: u8,
    /// `_pl1FireCounter`.
    pub pl1_fire_counter: u16,
    /// `_pl2FireCounter`.
    pub pl2_fire_counter: u16,
    /// `_pl1LastFired`.
    pub pl1_last_fired: u8,
    /// `_pl2LastFired`.
    pub pl2_last_fired: u8,
    /// `_subsFire`.
    pub subs_fire: u8,
}

/// The substitutes' bench and its menus.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Bench {
    /// `_bench1Called`.
    pub bench1_called: u16,
    /// `_bench2Called`.
    pub bench2_called: u16,
    /// `_subsPl1TapCount`.
    pub subs_pl1_tap_count: u16,
    /// `_subsPl2TapCount`.
    pub subs_pl2_tap_count: u16,
    /// `_subsPrevPl1Direction`.
    pub subs_prev_pl1_direction: u16,
    /// `_subsPrevPl2Direction`.
    pub subs_prev_pl2_direction: u16,
    /// `_pl1BenchBlockWhileHoldingDirection`.
    pub pl1_bench_block_while_holding_direction: u16,
    /// `_pl2BenchBlockWhileHoldingDirection`.
    pub pl2_bench_block_while_holding_direction: u16,
    /// `_subsDirection`.
    pub subs_direction: u16,
    /// `_subsState`.
    pub subs_state: BenchMenu,
    /// `_goToSubsTimer`.
    pub go_to_subs_timer: u16,
    /// `_subsBlockDirections`.
    pub subs_block_directions: u16,
    /// `_subsFireTimer`.
    pub subs_fire_timer: u16,
    /// `_subsBlockFire`.
    pub subs_block_fire: u16,
    /// `_subsPrevDirection`.
    pub subs_prev_direction: u16,
    /// `_subsMovementDelayTimer`.
    pub subs_movement_delay_timer: u16,
    /// `_subsTrainingTopTeam`.
    pub subs_training_top_team: u16,
    /// `_subsTeamsSwapped`.
    pub subs_teams_swapped: u16,
    /// `_benchPickTeamCounter`.
    pub bench_pick_team_counter: u16,
    /// `_plToEnterGameIndex`.
    pub pl_to_enter_game_index: u16,
    /// `_plToBeSubstitutedPos`.
    pub pl_to_be_substituted_pos: u16,
    /// `_plToBeSubstitutedOrd`.
    pub pl_to_be_substituted_ord: u16,
    /// `_selectedFormationEntry`.
    pub selected_formation_entry: u16,
    /// `_benchPlayerIndex`.
    pub bench_player_index: u16,
    /// `_inSubstitutesMenu`.
    pub in_substitutes_menu: u16,
    /// `_leavingSubsMenu`.
    pub leaving_subs_menu: u16,
    /// `_substituteInProgress`.
    pub substitute_in_progress: u16,
    /// `_substitutedPlDestX`.
    pub substituted_pl_dest_x: u16,
    /// `_substitutedPlDestY`.
    pub substituted_pl_dest_y: u16,
    /// `_pl1BenchTimeoutCounter`.
    pub pl1_bench_timeout_counter: u16,
    /// `_pl2BenchTimeoutCounter`.
    pub pl2_bench_timeout_counter: u16,
    /// `_benchColors`.
    pub bench_colors: [u16; BENCH_COLORS_LEN],
    /// `_benchOff`.
    pub bench_off: u16,
    /// `_benchTeam`.
    pub bench_team: Pointer<TeamSide>,
    /// `_benchTeamGame`.
    pub bench_team_game: Pointer<TeamSide>,
    /// `_benchXLimit`.
    pub bench_xlimit: u16,
    /// `_benchY`.
    pub bench_y: u16,
    /// `_opponentBenchY`.
    pub opponent_bench_y: u16,
    /// `_formationMenuX`.
    pub formation_menu_x: u16,
    /// `_subsMenuX`.
    pub subs_menu_x: u16,
    /// `_subsMenuBackgroundColor`.
    pub subs_menu_background_color: u16,
    /// `_subsMenuEntryFrameColor`.
    pub subs_menu_entry_frame_color: u16,
    /// `_subsMenuHighlightColor`.
    pub subs_menu_highlight_color: u16,
    /// `_plComingX`.
    pub pl_coming_x: u16,
    /// `_plComingY`.
    pub pl_coming_y: u16,
    /// `_plComingYTmp`.
    pub pl_coming_ytmp: u16,
    /// `_plLeavingX`.
    pub pl_leaving_x: u16,
    /// `_plNamesLengthTableCopy`.
    pub pl_names_length_table_copy: [u8; PL_NAMES_LENGTH_TABLE_COPY_LEN],
    /// `_plOrdinalsTable`.
    pub pl_ordinals_table: [u8; PL_ORDINALS_TABLE_LEN],
    /// `_plPositions`.
    pub pl_positions: Pointer<TacticsByte>,
    /// `_teamThatSubstitutes`.
    pub team_that_substitutes: Pointer<TeamSide>,
    /// `_plSubstitutedX`.
    pub pl_substituted_x: u16,
    /// `_plSubstitutedY`.
    pub pl_substituted_y: u16,
    /// `_substitutedPlSprite`.
    pub substituted_pl_sprite: Pointer<SpriteId>,
    /// `_initialSubsState`.
    pub initial_subs_state: BenchMenu,
    /// `_selectedPlayerInSubs`.
    pub selected_player_in_subs: u16,
    /// `_showingUserStats`.
    pub showing_user_stats: u16,
    /// `_team1NumSubs`.
    pub team1_num_subs: u16,
    /// `_team2NumSubs`.
    pub team2_num_subs: u16,
    /// `_team1NumAllowedInjuries`.
    pub team1_num_allowed_injuries: u16,
    /// `_team2NumAllowedInjuries`.
    pub team2_num_allowed_injuries: u16,
    /// `_team1GoalkeeperReplaced`.
    pub team1_goalkeeper_replaced: u16,
    /// `_team2GoalkeeperReplaced`.
    pub team2_goalkeeper_replaced: u16,
    /// `_penalty`.
    pub penalty: u16,
    /// `_currentKey`.
    pub current_key: u16,
}

/// The penalty shoot-out and the score's digits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Penalties {
    /// `_penaltiesTimer`.
    pub penalties_timer: u16,
    /// `_playingPenalties`.
    pub playing_penalties: u16,
    /// `_penaltyShooterSprite`.
    pub penalty_shooter_sprite: Pointer<SpriteId>,
    /// `_team1PenaltyAttempts`.
    pub team1_penalty_attempts: u16,
    /// `_team1PenaltyGoals`.
    pub team1_penalty_goals: u16,
    /// `_team1PenaltyShooterIndex`.
    pub team1_penalty_shooter_index: u16,
    /// `_team2PenaltyAttempts`.
    pub team2_penalty_attempts: u16,
    /// `_team2PenaltyGoals`.
    pub team2_penalty_goals: u16,
    /// `_team2PenaltyShooterIndex`.
    pub team2_penalty_shooter_index: u16,
    /// `_savedTeam1Goals`.
    pub saved_team1_goals: u16,
    /// `_savedTeam2Goals`.
    pub saved_team2_goals: u16,
    /// `_dontShowScorers`.
    pub dont_show_scorers: u16,
    /// `_team1GoalsDigit1`.
    pub team1_goals_digit1: u16,
    /// `_team1GoalsDigit2`.
    pub team1_goals_digit2: u16,
    /// `_team2GoalsDigit1`.
    pub team2_goals_digit1: u16,
    /// `_team2GoalsDigit2`.
    pub team2_goals_digit2: u16,
}

/// The instant replay and pausing: the game loop leaves the match on these.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Replay {
    /// `_instantReplayFlag`.
    pub instant_replay_flag: u16,
    /// `_saveHighlightScene`.
    pub save_highlight_scene: u16,
    /// `_fadeAndSaveHighlightScene`.
    pub fade_and_save_highlight_scene: u16,
    /// `_userRequestedReplay`.
    pub user_requested_replay: u16,
    /// `_replayState`.
    pub replay_state: ReplayState,
    /// `_spaceReplayTimer`.
    pub space_replay_timer: u16,
    /// `_gameCanceled`.
    pub game_canceled: u16,
    /// `_paused`.
    pub paused: u16,
    /// `_playHighlightFlag`.
    pub play_highlight_flag: u16,
}

/// The crowd's chants and the sound queue (their `Rand` calls).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Crowd {
    /// `_nextChantTimer`.
    pub next_chant_timer: u16,
    /// `_fadeInChantTimer`.
    pub fade_in_chant_timer: u16,
    /// `_fadeOutChantTimer`.
    pub fade_out_chant_timer: u16,
    /// `_crowdChantVolume`.
    pub crowd_chant_volume: u16,
    /// `_currentCrowdSample`.
    pub current_crowd_sample: u16,
    /// `_crowdEventFlags`.
    pub crowd_event_flags: u16,
    /// `_sfxQueueCount`.
    pub sfx_queue_count: u16,
    /// `_sfxQueueWriteIdx`.
    pub sfx_queue_write_idx: u16,
    /// `_goalCounter`.
    pub goal_counter: u16,
    /// `_lastKickSampleTick`.
    pub last_kick_sample_tick: u16,
    /// `_crowdChantsOn`.
    pub crowd_chants_on: u16,
}

/// The advertising boards and the spinning S (their `Rand` calls).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Adverts {
    /// `_advertSlideTimer`.
    pub advert_slide_timer: u16,
    /// `_advertIndex`.
    pub advert_index: u16,
    /// `_currentAnimatedAdLine`.
    pub current_animated_ad_line: u16,
    /// `_spinBigS`.
    pub spin_big_s: u16,
    /// `_bigSIndex`.
    pub big_sindex: u16,
}

/// The crowd's animation and the fans' tiles of the pitch (their `Rand` calls).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Animation {
    /// `_animPatternsIndex`.
    pub anim_patterns_index: u16,
    /// `_animPatternsState`.
    pub anim_patterns_state: u16,
    /// `_animPatternsRandomTable`.
    pub anim_patterns_random_table: [u8; ANIM_PATTERNS_RANDOM_TABLE_LEN],
    /// `_animatedPatterns`.
    pub animated_patterns: [u16; ANIMATED_PATTERNS_LEN],
    /// `_otherTeamScored`.
    pub other_team_scored: u16,
    /// `_patternStatic`.
    pub pattern_static: u16,
    /// `_patternsGoalCounter`.
    pub patterns_goal_counter: u16,
    /// `_showFansCounter`.
    pub show_fans_counter: u16,
    /// `_pitchDatBuffer:top_fans`.
    pub pitch_dat_buffer_top_fans: [TileSlot; PITCH_DAT_BUFFER_TOP_FANS_LEN],
    /// `_pitchDatBuffer:bottom_fans`.
    pub pitch_dat_buffer_bottom_fans: [TileSlot; PITCH_DAT_BUFFER_BOTTOM_FANS_LEN],
}

impl Default for Animation {
    fn default() -> Self {
        Self {
            anim_patterns_index: 0,
            anim_patterns_state: 0,
            anim_patterns_random_table: [0; ANIM_PATTERNS_RANDOM_TABLE_LEN],
            animated_patterns: [0; ANIMATED_PATTERNS_LEN],
            other_team_scored: 0,
            pattern_static: 0,
            patterns_goal_counter: 0,
            show_fans_counter: 0,
            pitch_dat_buffer_top_fans: [TileSlot(None); PITCH_DAT_BUFFER_TOP_FANS_LEN],
            pitch_dat_buffer_bottom_fans: [TileSlot(None); PITCH_DAT_BUFFER_BOTTOM_FANS_LEN],
        }
    }
}

/// The draw list: the sprites the render pass sets `onScreen` for, in their order, and the animation gate's.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DrawList {
    /// `_sortedSprites`.
    pub sorted_sprites: [Pointer<SpriteId>; SORTED_SPRITES_LEN],
    /// `_numSpritesToRender`.
    pub num_sprites_to_render: u16,
    /// `g_spriteAnimVisible`.
    pub sprite_anim_visible: [Pointer<SpriteId>; SPRITE_ANIM_VISIBLE_LEN],
    /// `g_spriteAnimVisibleCount`.
    pub sprite_anim_visible_count: i16,
}

impl Default for DrawList {
    fn default() -> Self {
        Self {
            sorted_sprites: [Pointer::Null; SORTED_SPRITES_LEN],
            num_sprites_to_render: 0,
            sprite_anim_visible: [Pointer::Null; SPRITE_ANIM_VISIBLE_LEN],
            sprite_anim_visible_count: 0,
        }
    }
}

/// The highlight ring and where the next frame goes in it (the VIEW tier).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Highlights {
    /// `_goalBase`.
    pub goal_base: Box<[u8; GOAL_RING_LEN]>,
    /// `_currentHilPtr`.
    pub current_hil_ptr: Pointer<RingByte>,
    /// `_currentGoalPtr`.
    pub current_goal_ptr: Pointer<RingByte>,
    /// `_goalBasePtr`.
    pub goal_base_ptr: Pointer<RingByte>,
    /// `_nextGoalPtr`.
    pub next_goal_ptr: Pointer<RingByte>,
    /// `_numScenesInHilFile`.
    pub num_scenes_in_hil_file: u16,
    /// `_hilSceneNumber`.
    pub hil_scene_number: u16,
}

impl Default for Highlights {
    fn default() -> Self {
        Self {
            goal_base: blank_ring(),
            current_hil_ptr: Pointer::Null,
            current_goal_ptr: Pointer::Null,
            goal_base_ptr: Pointer::Null,
            next_goal_ptr: Pointer::Null,
            num_scenes_in_hil_file: 0,
            hil_scene_number: 0,
        }
    }
}

/// The result's panel: the scorers, their totals and widths, what the clock and the panel keep.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ResultPanel {
    /// `_team1Scorers`.
    pub team1_scorers: [ScorerInfo; TEAM1_SCORERS_LEN],
    /// `_team2Scorers`.
    pub team2_scorers: [ScorerInfo; TEAM2_SCORERS_LEN],
    /// `_team1TotalGoals`.
    pub team1_total_goals: u16,
    /// `_team2TotalGoals`.
    pub team2_total_goals: u16,
    /// `_team1ScorerSpritesWidths`.
    pub team1_scorer_sprites_widths: [u16; TEAM1_SCORER_SPRITES_WIDTHS_LEN],
    /// `_team2ScorerSpritesWidths`.
    pub team2_scorer_sprites_widths: [u16; TEAM2_SCORER_SPRITES_WIDTHS_LEN],
    /// `_copyTimeSprite`.
    pub copy_time_sprite: u16,
    /// `_overlayFlagBackup`.
    pub overlay_flag_backup: u16,
    /// `_currentPlayerIndicatorPosition`.
    pub current_player_indicator_position: u16,
    /// `g_modKeeperDive`.
    pub mod_keeper_dive: KeeperDive,
}

/// The height a dive is high from, as the game starts (src/mod_match.c `KEEPER_HEIGHT_NORMAL`).
const KEEPER_HEIGHT_NORMAL: i16 = 6;

/// The sides the game's dives 2 and 6 go, as the game starts (`g_modKeeperDive`'s `dir2`,
/// `dir6`).
const DIVE_SIDES: (i16, i16) = (2, 6);

/// No stick held (`g_modKeeperDive`'s `stick` -1).
const NO_STICK: i16 = -1;

/// The keeper's dive a player chose in an online shoot-out (src/mod_match.c `g_modKeeperDive`,
/// include/mod_api.h `ModKeeperDive`, PRACTICE's rules); as the game starts offline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeeperDive {
    /// The keeper's team (1, 2; 0 none).
    pub team: i16,
    /// Dived by hand.
    pub manual: i16,
    /// The dive.
    pub dive: i16,
    /// The height from which a dive is high.
    pub height: i16,
    /// The side the game's dive 2 goes.
    pub dir2: i16,
    /// The side the game's dive 6 goes.
    pub dir6: i16,
    /// The stick (-1 none).
    pub stick: i16,
}

impl Default for KeeperDive {
    fn default() -> Self {
        Self::START
    }
}

impl KeeperDive {
    /// As the game starts (upstream's initializer).
    pub(crate) const START: Self = Self {
        team: 0,
        manual: 0,
        dive: 0,
        height: KEEPER_HEIGHT_NORMAL,
        dir2: DIVE_SIDES.0,
        dir6: DIVE_SIDES.1,
        stick: NO_STICK,
    };

    /// Its words in upstream's order.
    #[must_use]
    pub const fn words(self) -> [i16; 7] {
        [
            self.team,
            self.manual,
            self.dive,
            self.height,
            self.dir2,
            self.dir6,
            self.stick,
        ]
    }

    /// The dive of `words` in upstream's order.
    #[must_use]
    pub const fn of_words(words: [i16; 7]) -> Self {
        let [team, manual, dive, height, dir2, dir6, stick] = words;
        Self {
            team,
            manual,
            dive,
            height,
            dir2,
            dir6,
            stick,
        }
    }
}

/// A long bench's places past the game's 16 and their names (long_bench.c, `SIM_LONGBENCH`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LongBench {
    /// `g_lbExtra`.
    pub lb_extra: [u8; LB_EXTRA_LEN],
    /// `g_lbOrdinals`.
    pub lb_ordinals: [u8; LB_ORDINALS_LEN],
    /// `g_lbNameLenCopy`.
    pub lb_name_len_copy: [u8; LB_NAME_LEN_COPY_LEN],
}

impl Default for LongBench {
    fn default() -> Self {
        Self {
            lb_extra: [0; LB_EXTRA_LEN],
            lb_ordinals: [0; LB_ORDINALS_LEN],
            lb_name_len_copy: [0; LB_NAME_LEN_COPY_LEN],
        }
    }
}

/// The HUD's sprites.
pub(crate) const HUD_SPRITE_COUNT: usize = 41;

/// The HUD's sprites (`k_hudSpriteFields`): their `x` and `onScreen` this display's, 0 in the
/// checksum.
pub const HUD_SPRITES: [SpriteId; HUD_SPRITE_COUNT] = [
    SpriteId::CurrentPlayerName,
    SpriteId::BigS,
    SpriteId::Team1Scorer0,
    SpriteId::Team1Scorer1,
    SpriteId::Team1Scorer2,
    SpriteId::Team1Scorer3,
    SpriteId::Team1Scorer4,
    SpriteId::Team1Scorer5,
    SpriteId::Team1Scorer6,
    SpriteId::Team1Scorer7,
    SpriteId::Team2Scorer0,
    SpriteId::Team2Scorer1,
    SpriteId::Team2Scorer2,
    SpriteId::Team2Scorer3,
    SpriteId::Team2Scorer4,
    SpriteId::Team2Scorer5,
    SpriteId::Team2Scorer6,
    SpriteId::Team2Scorer7,
    SpriteId::Team1GoalsDigit1,
    SpriteId::Team1GoalsDigit2,
    SpriteId::Team2GoalsDigit1,
    SpriteId::Team2GoalsDigit2,
    SpriteId::Team1TotalGoalsDigit1,
    SpriteId::Team1TotalGoalsDigit2,
    SpriteId::Team2TotalGoalsDigit1,
    SpriteId::Team2TotalGoalsDigit2,
    SpriteId::Team1Name,
    SpriteId::Team2Name,
    SpriteId::Dash,
    SpriteId::GridUpperRowLeft,
    SpriteId::GridUpperRowRight,
    SpriteId::GridUpperRowExtra,
    SpriteId::GridMiddleRowLeft,
    SpriteId::GridMiddleRowRight,
    SpriteId::GridMiddleRowExtra,
    SpriteId::GridBottomRowLeft,
    SpriteId::GridBottomRowRight,
    SpriteId::GridBottomRowExtra,
    SpriteId::ResultAfterTheGame,
    SpriteId::ResultOnHalftime,
    SpriteId::CurrentTime,
];
