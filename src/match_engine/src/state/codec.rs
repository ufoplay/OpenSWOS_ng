//! The match state's portable encoding, region by region in the registry's order (generated
//! from upstream src/sim_state.c's registry with the sizes its build reports).

use openswos_common::{ByteReader, ByteWriter};
use openswos_math::Fixed;

use super::super::portable::{Pointer, Portable, PortableError, TileSlot};
use super::super::records::ScorerInfo;
use super::super::sprites::SpriteId;
use super::{Encoding, GOAL_RING_LEN, KeeperDive, MatchState, Tiers};

impl MatchState {
    /// The regions of `tiers` in their portable encoding, as `encoding` writes them.
    pub(super) fn encode_regions(&self, tiers: Tiers, encoding: Encoding, out: &mut ByteWriter) {
        // _seed
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.generators.primary.seed);
        }
        // _randXorIndex
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.generators.primary.xor_index);
        }
        // _randXorKey
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.generators.primary.xor_key);
        }
        // _seed2
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.generators.secondary.seed);
        }
        // _randXorIndex2
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.generators.secondary.xor_index);
        }
        // _randXorKey2
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.generators.secondary.xor_key);
        }
        // _currentGameTick
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.clock.current_game_tick);
        }
        // _currentTick
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.clock.current_tick);
        }
        // _lastGameTick
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.clock.last_game_tick);
        }
        // _lastFrameTicks
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.clock.last_frame_ticks);
        }
        // _frameCount
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.clock.frame_count);
        }
        // _inGameCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.clock.in_game_counter);
        }
        // _gameSeconds
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.clock.game_seconds);
        }
        // _secondsSwitchAccumulator
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.clock.seconds_switch_accumulator);
        }
        // _gameTime
        if tiers.contains(Tiers::SIM) {
            out.write_bytes(&self.clock.game_time);
        }
        // g_stoppageB
        if tiers.contains(Tiers::SIM) {
            out.write_bytes(&self.clock.stoppage_b);
        }
        // g_stoppageW
        if tiers.contains(Tiers::SIM) {
            for &value in &self.clock.stoppage_w {
                out.write_u16_be(value);
            }
        }
        // g_stoppageL
        if tiers.contains(Tiers::SIM) {
            for &value in &self.clock.stoppage_l {
                out.write_u32_be(value);
            }
        }
        // _playGame
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.clock.play_game);
        }
        // g_matchInputLatch
        if tiers.contains(Tiers::SIM) {
            out.write_bytes(&self.input.match_input_latch);
        }
        // _gameState
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.game_state);
        }
        // _gameStatePl
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.game_state_pl);
        }
        // _breakState
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.break_state);
        }
        // _breakCameraMode
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.break_camera_mode.into());
        }
        // _extraTimeState
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.extra_time_state);
        }
        // _penaltiesState
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.penalties_state);
        }
        // _fireBlocked
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.fire_blocked);
        }
        // _statsTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.stats_timer);
        }
        // _resultTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.result_timer);
        }
        // _endGameCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.end_game_counter);
        }
        // _goalOut
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.goal_out);
        }
        // _isGoalAttempt
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.is_goal_attempt);
        }
        // _stoppageEventTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.stoppage_event_timer);
        }
        // _stoppageTimerActive
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.stoppage_timer_active);
        }
        // _stoppageTimerTotal
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.stoppage_timer_total);
        }
        // _AI_maxStoppageTime
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.ai_max_stoppage_time);
        }
        // _teamPlayingUp
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.team_playing_up);
        }
        // _teamStarting
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.team_starting);
        }
        // _teamSwitchCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.team_switch_counter);
        }
        // _playRefereeWhistle
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.play_referee_whistle);
        }
        // _endOfHalfWriteOnly
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.end_of_half_write_only);
        }
        // _fadeState
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.fade_state);
        }
        // _fadeInitFlag
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.fade_init_flag);
        }
        // _foulXCoordinate
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.foul_xcoordinate);
        }
        // _foulYCoordinate
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.foul_ycoordinate);
        }
        // _strikeDestX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.strike_dest_x);
        }
        // _throwInPassOrKick
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.throw_in_pass_or_kick);
        }
        // _waitForPlayerToGoInTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.wait_for_player_to_go_in_timer);
        }
        // _nobodysBallTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.nobodys_ball_timer);
        }
        // _nobodysBallLastFrame
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.nobodys_ball_last_frame);
        }
        // _ballOutOfGameTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.ball_out_of_game_timer);
        }
        // _runSlower
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.run_slower);
        }
        // _hideBall
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.hide_ball);
        }
        // _goalScored
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.goal_scored);
        }
        // _showStats
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.show_stats);
        }
        // _statsNumber
        if tiers.contains(Tiers::SIM) {
            for &value in &self.flow.stats_number {
                out.write_i8(value);
            }
        }
        // _statsTeam1Goals
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.stats_team1_goals);
        }
        // _statsTeam2Goals
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.stats_team2_goals);
        }
        // _statsTeam1GoalsCopy
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.stats_team1_goals_copy);
        }
        // _statsTeam2GoalsCopy
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.stats_team2_goals_copy);
        }
        // _statsTeam1GoalsCopy2
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.stats_team1_goals_copy2);
        }
        // _statsTeam2GoalsCopy2
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.flow.stats_team2_goals_copy2);
        }
        // _cameraX
        if tiers.contains(Tiers::SIM) {
            out.write_i32_be(self.camera.camera_x.raw());
        }
        // _cameraY
        if tiers.contains(Tiers::SIM) {
            out.write_i32_be(self.camera.camera_y.raw());
        }
        // _cameraXVelocity
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.camera.camera_xvelocity);
        }
        // _cameraYVelocity
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.camera.camera_yvelocity);
        }
        // _cameraDirection
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.camera.camera_direction);
        }
        // _cameraCoordinatesValid
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.camera.camera_coordinates_valid);
        }
        // _cameraLeavingSubsTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.camera.camera_leaving_subs_timer);
        }
        // _goalCameraMode
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.camera.goal_camera_mode);
        }
        // _ballQuadrantIndex
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_quadrant_index);
        }
        // _playerXQuadrantOffset
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.player_xquadrant_offset);
        }
        // _playerYQuadrantOffset
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.player_yquadrant_offset);
        }
        // _ballDefensiveX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_defensive_x);
        }
        // _ballDefensiveY
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_defensive_y);
        }
        // _ballDefensiveZ
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_defensive_z);
        }
        // _ballInGoalkeeperArea
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_in_goalkeeper_area);
        }
        // _ballInLowerPenaltyArea
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_in_lower_penalty_area);
        }
        // _ballInUpperPenaltyArea
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_in_upper_penalty_area);
        }
        // _ballNextGroundX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_next_ground_x);
        }
        // _ballNextX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_next_x);
        }
        // _ballNextY
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_next_y);
        }
        // _ballNextYGroundY
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_next_yground_y);
        }
        // _ballNotHighX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_not_high_x);
        }
        // _ballNotHighY
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_not_high_y);
        }
        // _ballNotHighZ
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.ball_not_high_z);
        }
        // _playerHadBall
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.player_had_ball);
        }
        // _playerTurnFlags
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.ball.player_turn_flags);
        }
        // _lastPlayerPlayed
        if tiers.contains(Tiers::SIM) {
            self.ball.last_player_played.encode(out);
        }
        // _lastPlayerBeforeGoalkeeper
        if tiers.contains(Tiers::SIM) {
            self.ball.last_player_before_goalkeeper.encode(out);
        }
        // _lastKeeperPlayed
        if tiers.contains(Tiers::SIM) {
            self.ball.last_keeper_played.encode(out);
        }
        // _lastPlayerScored
        if tiers.contains(Tiers::SIM) {
            self.ball.last_player_scored.encode(out);
        }
        // _lastTeamPlayed
        if tiers.contains(Tiers::SIM) {
            self.ball.last_team_played.encode(out);
        }
        // _lastTeamPlayedBeforeBreak
        if tiers.contains(Tiers::SIM) {
            self.ball.last_team_played_before_break.encode(out);
        }
        // _lastTeamScored
        if tiers.contains(Tiers::SIM) {
            self.ball.last_team_scored.encode(out);
        }
        // _teamScoredDataPtr
        if tiers.contains(Tiers::SIM) {
            self.ball.team_scored_data_ptr.encode(out);
        }
        // _teamScoredGamePtr
        if tiers.contains(Tiers::SIM) {
            self.ball.team_scored_game_ptr.encode(out);
        }
        // _currentScorer
        if tiers.contains(Tiers::SIM) {
            self.ball.current_scorer.encode(out);
        }
        // _winningTeamPtr
        if tiers.contains(Tiers::SIM) {
            self.ball.winning_team_ptr.encode(out);
        }
        // _lastTeamScoredNumber
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ball.last_team_scored_number);
        }
        // _aiCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ai.ai_counter);
        }
        // _aiResumePlayTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ai.ai_resume_play_timer);
        }
        // _aiTurnDirection
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ai.ai_turn_direction);
        }
        // _aiRand
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ai.ai_rand);
        }
        // _aiAttackHalf
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ai.ai_attack_half);
        }
        // _totalSkillsFactorSum
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.ai.total_skills_factor_sum);
        }
        // _topTeamInGame
        if tiers.contains(Tiers::SIM) {
            self.teams.top_team_in_game.encode(out);
        }
        // _bottomTeamInGame
        if tiers.contains(Tiers::SIM) {
            self.teams.bottom_team_in_game.encode(out);
        }
        // _topTeamData
        if tiers.contains(Tiers::SIM) {
            self.teams.top_team_data.encode(out);
        }
        // _bottomTeamData
        if tiers.contains(Tiers::SIM) {
            self.teams.bottom_team_data.encode(out);
        }
        // _team1StatsData
        if tiers.contains(Tiers::SIM) {
            for &value in &self.teams.team1_stats_data {
                out.write_u16_be(value);
            }
        }
        // _team2StatsData
        if tiers.contains(Tiers::SIM) {
            for &value in &self.teams.team2_stats_data {
                out.write_u16_be(value);
            }
        }
        // _pl1Tactics
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.teams.pl1_tactics);
        }
        // _pl2Tactics
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.teams.pl2_tactics);
        }
        // _ballShadowSprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::BallShadow].encode(out);
        }
        // _ballSprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Ball].encode(out);
        }
        // _goal1TopSprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Goal1Top].encode(out);
        }
        // _goal2BottomSprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Goal2Bottom].encode(out);
        }
        // _goalie1Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Goalie1].encode(out);
        }
        // _goalie2Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Goalie2].encode(out);
        }
        // _team1Player2Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1Player2].encode(out);
        }
        // _team1Player3Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1Player3].encode(out);
        }
        // _team1Player4Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1Player4].encode(out);
        }
        // _team1Player5Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1Player5].encode(out);
        }
        // _team1Player6Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1Player6].encode(out);
        }
        // _team1Player7Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1Player7].encode(out);
        }
        // _team1Player8Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1Player8].encode(out);
        }
        // _team1Player9Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1Player9].encode(out);
        }
        // _team1Player10Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1Player10].encode(out);
        }
        // _team1Player11Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1Player11].encode(out);
        }
        // _team2Player2Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2Player2].encode(out);
        }
        // _team2Player3Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2Player3].encode(out);
        }
        // _team2Player4Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2Player4].encode(out);
        }
        // _team2Player5Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2Player5].encode(out);
        }
        // _team2Player6Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2Player6].encode(out);
        }
        // _team2Player7Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2Player7].encode(out);
        }
        // _team2Player8Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2Player8].encode(out);
        }
        // _team2Player9Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2Player9].encode(out);
        }
        // _team2Player10Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2Player10].encode(out);
        }
        // _team2Player11Sprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2Player11].encode(out);
        }
        // _team1CurPlayerNumSprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team1CurPlayerNum].encode(out);
        }
        // _team2CurPlayerNumSprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Team2CurPlayerNum].encode(out);
        }
        // _playerMarkSprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::PlayerMark].encode(out);
        }
        // _bookedPlayerCardOrNumberSprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::BookedPlayerCardOrNumber].encode(out);
        }
        // _refereeSprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Referee].encode(out);
        }
        // _cornerFlagSprite
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::CornerFlag].encode(out);
        }
        // _currentPlayerNameSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::CurrentPlayerName], true)
                .encode(out);
        }
        // _refState
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.referee.ref_state.into());
        }
        // _refTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.referee.ref_timer);
        }
        // _whichCard
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.referee.which_card.into());
        }
        // _bookedPlayer
        if tiers.contains(Tiers::SIM) {
            self.referee.booked_player.encode(out);
        }
        // _pl1Direction
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.controls.pl1_direction);
        }
        // _pl2Direction
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.controls.pl2_direction);
        }
        // _pl1Fire
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_fire);
        }
        // _pl2Fire
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_fire);
        }
        // _pl1ShortFire
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_short_fire);
        }
        // _pl2ShortFire
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_short_fire);
        }
        // _pl1Up
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_up);
        }
        // _pl1Down
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_down);
        }
        // _pl1Left
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_left);
        }
        // _pl1Right
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_right);
        }
        // _pl2Up
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_up);
        }
        // _pl2Down
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_down);
        }
        // _pl2Left
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_left);
        }
        // _pl2Right
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_right);
        }
        // _pl1UpRight
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_up_right);
        }
        // _pl1UpLeft
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_up_left);
        }
        // _pl1DownLeft
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_down_left);
        }
        // _pl1DownRight
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_down_right);
        }
        // _pl2UpRight
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_up_right);
        }
        // _pl2UpLeft
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_up_left);
        }
        // _pl2DownLeft
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_down_left);
        }
        // _pl2DownRight
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_down_right);
        }
        // _pl1WasUp
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_was_up);
        }
        // _pl1WasDown
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_was_down);
        }
        // _pl1WasLeft
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_was_left);
        }
        // _pl1WasRight
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_was_right);
        }
        // _pl2WasUp
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_was_up);
        }
        // _pl2WasDown
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_was_down);
        }
        // _pl2WasLeft
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_was_left);
        }
        // _pl2WasRight
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_was_right);
        }
        // _pl1UpPress
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_up_press);
        }
        // _pl1DownPress
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_down_press);
        }
        // _pl1LeftPress
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_left_press);
        }
        // _pl1RightPress
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_right_press);
        }
        // _pl2UpPress
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_up_press);
        }
        // _pl2DownPress
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_down_press);
        }
        // _pl2LeftPress
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_left_press);
        }
        // _pl2RightPress
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_right_press);
        }
        // _pl1FireCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.controls.pl1_fire_counter);
        }
        // _pl2FireCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.controls.pl2_fire_counter);
        }
        // _pl1LastFired
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl1_last_fired);
        }
        // _pl2LastFired
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.pl2_last_fired);
        }
        // _subsFire
        if tiers.contains(Tiers::SIM) {
            out.write_u8(self.controls.subs_fire);
        }
        // _bench1Called
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.bench1_called);
        }
        // _bench2Called
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.bench2_called);
        }
        // _subsPl1TapCount
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_pl1_tap_count);
        }
        // _subsPl2TapCount
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_pl2_tap_count);
        }
        // _subsPrevPl1Direction
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_prev_pl1_direction);
        }
        // _subsPrevPl2Direction
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_prev_pl2_direction);
        }
        // _pl1BenchBlockWhileHoldingDirection
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl1_bench_block_while_holding_direction);
        }
        // _pl2BenchBlockWhileHoldingDirection
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl2_bench_block_while_holding_direction);
        }
        // _subsDirection
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_direction);
        }
        // _subsState
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_state.into());
        }
        // _goToSubsTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.go_to_subs_timer);
        }
        // _subsBlockDirections
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_block_directions);
        }
        // _subsFireTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_fire_timer);
        }
        // _subsBlockFire
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_block_fire);
        }
        // _subsPrevDirection
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_prev_direction);
        }
        // _subsMovementDelayTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_movement_delay_timer);
        }
        // _subsTrainingTopTeam
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_training_top_team);
        }
        // _subsTeamsSwapped
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_teams_swapped);
        }
        // _benchPickTeamCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.bench_pick_team_counter);
        }
        // _plToEnterGameIndex
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl_to_enter_game_index);
        }
        // _plToBeSubstitutedPos
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl_to_be_substituted_pos);
        }
        // _plToBeSubstitutedOrd
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl_to_be_substituted_ord);
        }
        // _selectedFormationEntry
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.selected_formation_entry);
        }
        // _benchPlayerIndex
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.bench_player_index);
        }
        // _inSubstitutesMenu
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.in_substitutes_menu);
        }
        // _leavingSubsMenu
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.leaving_subs_menu);
        }
        // _substituteInProgress
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.substitute_in_progress);
        }
        // _substitutedPlDestX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.substituted_pl_dest_x);
        }
        // _substitutedPlDestY
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.substituted_pl_dest_y);
        }
        // _pl1BenchTimeoutCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl1_bench_timeout_counter);
        }
        // _pl2BenchTimeoutCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl2_bench_timeout_counter);
        }
        // _benchColors
        if tiers.contains(Tiers::SIM) {
            for &value in &self.bench.bench_colors {
                out.write_u16_be(value);
            }
        }
        // _benchOff
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.bench_off);
        }
        // _benchTeam
        if tiers.contains(Tiers::SIM) {
            self.bench.bench_team.encode(out);
        }
        // _benchTeamGame
        if tiers.contains(Tiers::SIM) {
            self.bench.bench_team_game.encode(out);
        }
        // _benchXLimit
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.bench_xlimit);
        }
        // _benchY
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.bench_y);
        }
        // _opponentBenchY
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.opponent_bench_y);
        }
        // _formationMenuX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.formation_menu_x);
        }
        // _subsMenuX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_menu_x);
        }
        // _subsMenuBackgroundColor
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_menu_background_color);
        }
        // _subsMenuEntryFrameColor
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_menu_entry_frame_color);
        }
        // _subsMenuHighlightColor
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.subs_menu_highlight_color);
        }
        // _plComingX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl_coming_x);
        }
        // _plComingY
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl_coming_y);
        }
        // _plComingYTmp
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl_coming_ytmp);
        }
        // _plLeavingX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl_leaving_x);
        }
        // _plNamesLengthTableCopy
        if tiers.contains(Tiers::SIM) {
            out.write_bytes(&self.bench.pl_names_length_table_copy);
        }
        // _plOrdinalsTable
        if tiers.contains(Tiers::SIM) {
            out.write_bytes(&self.bench.pl_ordinals_table);
        }
        // g_lbExtra
        if tiers.contains(Tiers::SIM)
            && let Some(long_bench) = &self.long_bench
        {
            out.write_bytes(&long_bench.lb_extra);
        }
        // g_lbOrdinals
        if tiers.contains(Tiers::SIM)
            && let Some(long_bench) = &self.long_bench
        {
            out.write_bytes(&long_bench.lb_ordinals);
        }
        // g_lbNameLenCopy
        if tiers.contains(Tiers::SIM)
            && let Some(long_bench) = &self.long_bench
        {
            out.write_bytes(&long_bench.lb_name_len_copy);
        }
        // _plPositions
        if tiers.contains(Tiers::SIM) {
            self.bench.pl_positions.encode(out);
        }
        // _teamThatSubstitutes
        if tiers.contains(Tiers::SIM) {
            self.bench.team_that_substitutes.encode(out);
        }
        // _plSubstitutedX
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl_substituted_x);
        }
        // _plSubstitutedY
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.pl_substituted_y);
        }
        // _substitutedPlSprite
        if tiers.contains(Tiers::SIM) {
            self.bench.substituted_pl_sprite.encode(out);
        }
        // _initialSubsState
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.initial_subs_state.into());
        }
        // _selectedPlayerInSubs
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.selected_player_in_subs);
        }
        // _showingUserStats
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.showing_user_stats);
        }
        // _team1NumSubs
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.team1_num_subs);
        }
        // _team2NumSubs
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.team2_num_subs);
        }
        // _team1NumAllowedInjuries
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.team1_num_allowed_injuries);
        }
        // _team2NumAllowedInjuries
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.team2_num_allowed_injuries);
        }
        // _team1GoalkeeperReplaced
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.team1_goalkeeper_replaced);
        }
        // _team2GoalkeeperReplaced
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.team2_goalkeeper_replaced);
        }
        // _penalty
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.penalty);
        }
        // _currentKey
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.bench.current_key);
        }
        // _penaltiesTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.penalties_timer);
        }
        // _playingPenalties
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.playing_penalties);
        }
        // _penaltyShooterSprite
        if tiers.contains(Tiers::SIM) {
            self.penalties.penalty_shooter_sprite.encode(out);
        }
        // _team1PenaltyAttempts
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.team1_penalty_attempts);
        }
        // _team1PenaltyGoals
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.team1_penalty_goals);
        }
        // _team1PenaltyShooterIndex
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.team1_penalty_shooter_index);
        }
        // _team2PenaltyAttempts
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.team2_penalty_attempts);
        }
        // _team2PenaltyGoals
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.team2_penalty_goals);
        }
        // _team2PenaltyShooterIndex
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.team2_penalty_shooter_index);
        }
        // _savedTeam1Goals
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.saved_team1_goals);
        }
        // _savedTeam2Goals
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.saved_team2_goals);
        }
        // _dontShowScorers
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.dont_show_scorers);
        }
        // _team1GoalsDigit1
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.team1_goals_digit1);
        }
        // _team1GoalsDigit2
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.team1_goals_digit2);
        }
        // _team2GoalsDigit1
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.team2_goals_digit1);
        }
        // _team2GoalsDigit2
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.penalties.team2_goals_digit2);
        }
        // _instantReplayFlag
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.replay.instant_replay_flag);
        }
        // _saveHighlightScene
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.replay.save_highlight_scene);
        }
        // _fadeAndSaveHighlightScene
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.replay.fade_and_save_highlight_scene);
        }
        // _userRequestedReplay
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.replay.user_requested_replay);
        }
        // _replayState
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.replay.replay_state.into());
        }
        // _spaceReplayTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.replay.space_replay_timer);
        }
        // _gameCanceled
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.replay.game_canceled);
        }
        // _paused
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.replay.paused);
        }
        // _playHighlightFlag
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.replay.play_highlight_flag);
        }
        // _nextChantTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.next_chant_timer);
        }
        // _fadeInChantTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.fade_in_chant_timer);
        }
        // _fadeOutChantTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.fade_out_chant_timer);
        }
        // _crowdChantVolume
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.crowd_chant_volume);
        }
        // _currentCrowdSample
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.current_crowd_sample);
        }
        // _crowdEventFlags
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.crowd_event_flags);
        }
        // _sfxQueueCount
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.sfx_queue_count);
        }
        // _sfxQueueWriteIdx
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.sfx_queue_write_idx);
        }
        // _goalCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.goal_counter);
        }
        // _lastKickSampleTick
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.last_kick_sample_tick);
        }
        // _crowdChantsOn
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.crowd.crowd_chants_on);
        }
        // _advertSlideTimer
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.adverts.advert_slide_timer);
        }
        // _advertIndex
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.adverts.advert_index);
        }
        // _currentAnimatedAdLine
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.adverts.current_animated_ad_line);
        }
        // _advertInGameSprites
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::Advert0].encode(out);
            self.sprites[SpriteId::Advert1].encode(out);
            self.sprites[SpriteId::Advert2].encode(out);
            self.sprites[SpriteId::Advert3].encode(out);
            self.sprites[SpriteId::Advert4].encode(out);
            self.sprites[SpriteId::Advert5].encode(out);
            self.sprites[SpriteId::Advert6].encode(out);
            self.sprites[SpriteId::Advert7].encode(out);
        }
        // _spinBigS
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.adverts.spin_big_s);
        }
        // _bigSIndex
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.adverts.big_sindex);
        }
        // _big_S_Sprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::BigS], true)
                .encode(out);
        }
        // _animPatternsIndex
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.animation.anim_patterns_index);
        }
        // _animPatternsState
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.animation.anim_patterns_state);
        }
        // _animPatternsRandomTable
        if tiers.contains(Tiers::SIM) {
            out.write_bytes(&self.animation.anim_patterns_random_table);
        }
        // _animatedPatterns
        if tiers.contains(Tiers::SIM) {
            for &value in &self.animation.animated_patterns {
                out.write_u16_be(value);
            }
        }
        // _otherTeamScored
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.animation.other_team_scored);
        }
        // _patternStatic
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.animation.pattern_static);
        }
        // _patternsGoalCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.animation.patterns_goal_counter);
        }
        // _showFansCounter
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.animation.show_fans_counter);
        }
        // _pitchDatBuffer:top_fans
        if tiers.contains(Tiers::SIM) {
            for slot in &self.animation.pitch_dat_buffer_top_fans {
                slot.encode(out);
            }
        }
        // _pitchDatBuffer:bottom_fans
        if tiers.contains(Tiers::SIM) {
            for slot in &self.animation.pitch_dat_buffer_bottom_fans {
                slot.encode(out);
            }
        }
        // _sortedSprites
        if tiers.contains(Tiers::SIM) {
            for pointer in &self.draw_list.sorted_sprites {
                pointer.encode(out);
            }
        }
        // _numSpritesToRender
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.draw_list.num_sprites_to_render);
        }
        // g_spriteAnimVisible
        if tiers.contains(Tiers::SIM) {
            for pointer in &self.draw_list.sprite_anim_visible {
                pointer.encode(out);
            }
        }
        // g_spriteAnimVisibleCount
        if tiers.contains(Tiers::SIM) {
            out.write_i16_be(self.draw_list.sprite_anim_visible_count);
        }
        // _goalBase
        if tiers.contains(Tiers::VIEW) {
            out.write_bytes(&*self.highlights.goal_base);
        }
        // _currentHilPtr
        if tiers.contains(Tiers::VIEW) {
            self.highlights.current_hil_ptr.encode(out);
        }
        // _currentGoalPtr
        if tiers.contains(Tiers::VIEW) {
            self.highlights.current_goal_ptr.encode(out);
        }
        // _goalBasePtr
        if tiers.contains(Tiers::VIEW) {
            self.highlights.goal_base_ptr.encode(out);
        }
        // _nextGoalPtr
        if tiers.contains(Tiers::VIEW) {
            self.highlights.next_goal_ptr.encode(out);
        }
        // _numScenesInHilFile
        if tiers.contains(Tiers::VIEW) {
            out.write_u16_be(self.highlights.num_scenes_in_hil_file);
        }
        // _hilSceneNumber
        if tiers.contains(Tiers::VIEW) {
            out.write_u16_be(self.highlights.hil_scene_number);
        }
        // _team1Scorers
        if tiers.contains(Tiers::SIM) {
            for record in &self.result.team1_scorers {
                record.encode(out);
            }
        }
        // _team2Scorers
        if tiers.contains(Tiers::SIM) {
            for record in &self.result.team2_scorers {
                record.encode(out);
            }
        }
        // _team1TotalGoals
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.result.team1_total_goals);
        }
        // _team2TotalGoals
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.result.team2_total_goals);
        }
        // _team1ScorerSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team1Scorer0], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team1Scorer1], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team1Scorer2], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team1Scorer3], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team1Scorer4], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team1Scorer5], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team1Scorer6], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team1Scorer7], true)
                .encode(out);
        }
        // _team2ScorerSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team2Scorer0], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team2Scorer1], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team2Scorer2], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team2Scorer3], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team2Scorer4], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team2Scorer5], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team2Scorer6], true)
                .encode(out);
            encoding
                .sprite(&self.sprites[SpriteId::Team2Scorer7], true)
                .encode(out);
        }
        // _team1ScorerSpritesWidths
        if tiers.contains(Tiers::SIM) {
            for &value in &self.result.team1_scorer_sprites_widths {
                out.write_u16_be(value);
            }
        }
        // _team2ScorerSpritesWidths
        if tiers.contains(Tiers::SIM) {
            for &value in &self.result.team2_scorer_sprites_widths {
                out.write_u16_be(value);
            }
        }
        // _team1GoalsDigit1Sprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team1GoalsDigit1], true)
                .encode(out);
        }
        // _team1GoalsDigit2Sprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team1GoalsDigit2], true)
                .encode(out);
        }
        // _team2GoalsDigit1Sprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team2GoalsDigit1], true)
                .encode(out);
        }
        // _team2GoalsDigit2Sprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team2GoalsDigit2], true)
                .encode(out);
        }
        // _team1TotalGoalsDigit1Sprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team1TotalGoalsDigit1], true)
                .encode(out);
        }
        // _team1TotalGoalsDigit2Sprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team1TotalGoalsDigit2], true)
                .encode(out);
        }
        // _team2TotalGoalsDigit1Sprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team2TotalGoalsDigit1], true)
                .encode(out);
        }
        // _team2TotalGoalsDigit2Sprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team2TotalGoalsDigit2], true)
                .encode(out);
        }
        // _team1NameSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team1Name], true)
                .encode(out);
        }
        // _team2NameSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Team2Name], true)
                .encode(out);
        }
        // _dashSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::Dash], true)
                .encode(out);
        }
        // _gridUpperRowLeftSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::GridUpperRowLeft], true)
                .encode(out);
        }
        // _gridUpperRowRightSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::GridUpperRowRight], true)
                .encode(out);
        }
        // _gridUpperRowExtraSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::GridUpperRowExtra], true)
                .encode(out);
        }
        // _gridMiddleRowLeftSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::GridMiddleRowLeft], true)
                .encode(out);
        }
        // _gridMiddleRowRightSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::GridMiddleRowRight], true)
                .encode(out);
        }
        // _gridMiddleRowExtraSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::GridMiddleRowExtra], true)
                .encode(out);
        }
        // _gridBottomRowLeftSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::GridBottomRowLeft], true)
                .encode(out);
        }
        // _gridBottomRowRightSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::GridBottomRowRight], true)
                .encode(out);
        }
        // _gridBottomRowExtraSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::GridBottomRowExtra], true)
                .encode(out);
        }
        // _resultAfterTheGameSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::ResultAfterTheGame], true)
                .encode(out);
        }
        // _resultOnHalftimeSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::ResultOnHalftime], true)
                .encode(out);
        }
        // _currentTimeSprite
        if tiers.contains(Tiers::SIM) {
            encoding
                .sprite(&self.sprites[SpriteId::CurrentTime], true)
                .encode(out);
        }
        // _cornerFlagSprite2
        if tiers.contains(Tiers::SIM) {
            self.sprites[SpriteId::CornerFlag2].encode(out);
        }
        // _copyTimeSprite
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.result.copy_time_sprite);
        }
        // _overlayFlagBackup
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.result.overlay_flag_backup);
        }
        // _currentPlayerIndicatorPosition
        if tiers.contains(Tiers::SIM) {
            out.write_u16_be(self.result.current_player_indicator_position);
        }
        // g_modKeeperDive
        if tiers.contains(Tiers::SIM) {
            for word in self.result.mod_keeper_dive.words() {
                out.write_i16_be(word);
            }
        }
        // g_modMatchWords
        if tiers.contains(Tiers::SIM)
            && let Some(words) = &self.mod_words
        {
            for &word in words {
                out.write_u32_be(word);
            }
        }
    }

    /// The regions of `tiers` read into `state` (its long bench and mod words read when it has
    /// them).
    pub(super) fn decode_regions(
        state: &mut Self,
        tiers: Tiers,
        input: &mut ByteReader<'_>,
    ) -> Result<(), PortableError> {
        // _seed
        if tiers.contains(Tiers::SIM) {
            state.generators.primary.seed = input.read_u8()?;
        }
        // _randXorIndex
        if tiers.contains(Tiers::SIM) {
            state.generators.primary.xor_index = input.read_u8()?;
        }
        // _randXorKey
        if tiers.contains(Tiers::SIM) {
            state.generators.primary.xor_key = input.read_u8()?;
        }
        // _seed2
        if tiers.contains(Tiers::SIM) {
            state.generators.secondary.seed = input.read_u8()?;
        }
        // _randXorIndex2
        if tiers.contains(Tiers::SIM) {
            state.generators.secondary.xor_index = input.read_u8()?;
        }
        // _randXorKey2
        if tiers.contains(Tiers::SIM) {
            state.generators.secondary.xor_key = input.read_u8()?;
        }
        // _currentGameTick
        if tiers.contains(Tiers::SIM) {
            state.clock.current_game_tick = input.read_u16_be()?;
        }
        // _currentTick
        if tiers.contains(Tiers::SIM) {
            state.clock.current_tick = input.read_u16_be()?;
        }
        // _lastGameTick
        if tiers.contains(Tiers::SIM) {
            state.clock.last_game_tick = input.read_u16_be()?;
        }
        // _lastFrameTicks
        if tiers.contains(Tiers::SIM) {
            state.clock.last_frame_ticks = input.read_u16_be()?;
        }
        // _frameCount
        if tiers.contains(Tiers::SIM) {
            state.clock.frame_count = input.read_u16_be()?;
        }
        // _inGameCounter
        if tiers.contains(Tiers::SIM) {
            state.clock.in_game_counter = input.read_u16_be()?;
        }
        // _gameSeconds
        if tiers.contains(Tiers::SIM) {
            state.clock.game_seconds = input.read_u16_be()?;
        }
        // _secondsSwitchAccumulator
        if tiers.contains(Tiers::SIM) {
            state.clock.seconds_switch_accumulator = input.read_u16_be()?;
        }
        // _gameTime
        if tiers.contains(Tiers::SIM) {
            state.clock.game_time = input.read_array()?;
        }
        // g_stoppageB
        if tiers.contains(Tiers::SIM) {
            state.clock.stoppage_b = input.read_array()?;
        }
        // g_stoppageW
        if tiers.contains(Tiers::SIM) {
            for value in &mut state.clock.stoppage_w {
                *value = input.read_u16_be()?;
            }
        }
        // g_stoppageL
        if tiers.contains(Tiers::SIM) {
            for value in &mut state.clock.stoppage_l {
                *value = input.read_u32_be()?;
            }
        }
        // _playGame
        if tiers.contains(Tiers::SIM) {
            state.clock.play_game = input.read_u16_be()?;
        }
        // g_matchInputLatch
        if tiers.contains(Tiers::SIM) {
            state.input.match_input_latch = input.read_array()?;
        }
        // _gameState
        if tiers.contains(Tiers::SIM) {
            state.flow.game_state = input.read_u16_be()?;
        }
        // _gameStatePl
        if tiers.contains(Tiers::SIM) {
            state.flow.game_state_pl = input.read_u16_be()?;
        }
        // _breakState
        if tiers.contains(Tiers::SIM) {
            state.flow.break_state = input.read_u16_be()?;
        }
        // _breakCameraMode
        if tiers.contains(Tiers::SIM) {
            state.flow.break_camera_mode = input.read_u16_be()?.into();
        }
        // _extraTimeState
        if tiers.contains(Tiers::SIM) {
            state.flow.extra_time_state = input.read_u16_be()?;
        }
        // _penaltiesState
        if tiers.contains(Tiers::SIM) {
            state.flow.penalties_state = input.read_u16_be()?;
        }
        // _fireBlocked
        if tiers.contains(Tiers::SIM) {
            state.flow.fire_blocked = input.read_u16_be()?;
        }
        // _statsTimer
        if tiers.contains(Tiers::SIM) {
            state.flow.stats_timer = input.read_u16_be()?;
        }
        // _resultTimer
        if tiers.contains(Tiers::SIM) {
            state.flow.result_timer = input.read_u16_be()?;
        }
        // _endGameCounter
        if tiers.contains(Tiers::SIM) {
            state.flow.end_game_counter = input.read_u16_be()?;
        }
        // _goalOut
        if tiers.contains(Tiers::SIM) {
            state.flow.goal_out = input.read_u16_be()?;
        }
        // _isGoalAttempt
        if tiers.contains(Tiers::SIM) {
            state.flow.is_goal_attempt = input.read_u16_be()?;
        }
        // _stoppageEventTimer
        if tiers.contains(Tiers::SIM) {
            state.flow.stoppage_event_timer = input.read_u16_be()?;
        }
        // _stoppageTimerActive
        if tiers.contains(Tiers::SIM) {
            state.flow.stoppage_timer_active = input.read_u16_be()?;
        }
        // _stoppageTimerTotal
        if tiers.contains(Tiers::SIM) {
            state.flow.stoppage_timer_total = input.read_u16_be()?;
        }
        // _AI_maxStoppageTime
        if tiers.contains(Tiers::SIM) {
            state.flow.ai_max_stoppage_time = input.read_u16_be()?;
        }
        // _teamPlayingUp
        if tiers.contains(Tiers::SIM) {
            state.flow.team_playing_up = input.read_u16_be()?;
        }
        // _teamStarting
        if tiers.contains(Tiers::SIM) {
            state.flow.team_starting = input.read_u16_be()?;
        }
        // _teamSwitchCounter
        if tiers.contains(Tiers::SIM) {
            state.flow.team_switch_counter = input.read_u16_be()?;
        }
        // _playRefereeWhistle
        if tiers.contains(Tiers::SIM) {
            state.flow.play_referee_whistle = input.read_u16_be()?;
        }
        // _endOfHalfWriteOnly
        if tiers.contains(Tiers::SIM) {
            state.flow.end_of_half_write_only = input.read_u16_be()?;
        }
        // _fadeState
        if tiers.contains(Tiers::SIM) {
            state.flow.fade_state = input.read_u16_be()?;
        }
        // _fadeInitFlag
        if tiers.contains(Tiers::SIM) {
            state.flow.fade_init_flag = input.read_u16_be()?;
        }
        // _foulXCoordinate
        if tiers.contains(Tiers::SIM) {
            state.flow.foul_xcoordinate = input.read_u16_be()?;
        }
        // _foulYCoordinate
        if tiers.contains(Tiers::SIM) {
            state.flow.foul_ycoordinate = input.read_u16_be()?;
        }
        // _strikeDestX
        if tiers.contains(Tiers::SIM) {
            state.flow.strike_dest_x = input.read_u16_be()?;
        }
        // _throwInPassOrKick
        if tiers.contains(Tiers::SIM) {
            state.flow.throw_in_pass_or_kick = input.read_u16_be()?;
        }
        // _waitForPlayerToGoInTimer
        if tiers.contains(Tiers::SIM) {
            state.flow.wait_for_player_to_go_in_timer = input.read_u16_be()?;
        }
        // _nobodysBallTimer
        if tiers.contains(Tiers::SIM) {
            state.flow.nobodys_ball_timer = input.read_u16_be()?;
        }
        // _nobodysBallLastFrame
        if tiers.contains(Tiers::SIM) {
            state.flow.nobodys_ball_last_frame = input.read_u16_be()?;
        }
        // _ballOutOfGameTimer
        if tiers.contains(Tiers::SIM) {
            state.flow.ball_out_of_game_timer = input.read_u16_be()?;
        }
        // _runSlower
        if tiers.contains(Tiers::SIM) {
            state.flow.run_slower = input.read_u16_be()?;
        }
        // _hideBall
        if tiers.contains(Tiers::SIM) {
            state.flow.hide_ball = input.read_u16_be()?;
        }
        // _goalScored
        if tiers.contains(Tiers::SIM) {
            state.flow.goal_scored = input.read_u16_be()?;
        }
        // _showStats
        if tiers.contains(Tiers::SIM) {
            state.flow.show_stats = input.read_u16_be()?;
        }
        // _statsNumber
        if tiers.contains(Tiers::SIM) {
            for value in &mut state.flow.stats_number {
                *value = input.read_i8()?;
            }
        }
        // _statsTeam1Goals
        if tiers.contains(Tiers::SIM) {
            state.flow.stats_team1_goals = input.read_u16_be()?;
        }
        // _statsTeam2Goals
        if tiers.contains(Tiers::SIM) {
            state.flow.stats_team2_goals = input.read_u16_be()?;
        }
        // _statsTeam1GoalsCopy
        if tiers.contains(Tiers::SIM) {
            state.flow.stats_team1_goals_copy = input.read_u16_be()?;
        }
        // _statsTeam2GoalsCopy
        if tiers.contains(Tiers::SIM) {
            state.flow.stats_team2_goals_copy = input.read_u16_be()?;
        }
        // _statsTeam1GoalsCopy2
        if tiers.contains(Tiers::SIM) {
            state.flow.stats_team1_goals_copy2 = input.read_u16_be()?;
        }
        // _statsTeam2GoalsCopy2
        if tiers.contains(Tiers::SIM) {
            state.flow.stats_team2_goals_copy2 = input.read_u16_be()?;
        }
        // _cameraX
        if tiers.contains(Tiers::SIM) {
            state.camera.camera_x = Fixed::from_raw(input.read_i32_be()?);
        }
        // _cameraY
        if tiers.contains(Tiers::SIM) {
            state.camera.camera_y = Fixed::from_raw(input.read_i32_be()?);
        }
        // _cameraXVelocity
        if tiers.contains(Tiers::SIM) {
            state.camera.camera_xvelocity = input.read_u16_be()?;
        }
        // _cameraYVelocity
        if tiers.contains(Tiers::SIM) {
            state.camera.camera_yvelocity = input.read_u16_be()?;
        }
        // _cameraDirection
        if tiers.contains(Tiers::SIM) {
            state.camera.camera_direction = input.read_u16_be()?;
        }
        // _cameraCoordinatesValid
        if tiers.contains(Tiers::SIM) {
            state.camera.camera_coordinates_valid = input.read_u16_be()?;
        }
        // _cameraLeavingSubsTimer
        if tiers.contains(Tiers::SIM) {
            state.camera.camera_leaving_subs_timer = input.read_u16_be()?;
        }
        // _goalCameraMode
        if tiers.contains(Tiers::SIM) {
            state.camera.goal_camera_mode = input.read_u16_be()?;
        }
        // _ballQuadrantIndex
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_quadrant_index = input.read_u16_be()?;
        }
        // _playerXQuadrantOffset
        if tiers.contains(Tiers::SIM) {
            state.ball.player_xquadrant_offset = input.read_u16_be()?;
        }
        // _playerYQuadrantOffset
        if tiers.contains(Tiers::SIM) {
            state.ball.player_yquadrant_offset = input.read_u16_be()?;
        }
        // _ballDefensiveX
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_defensive_x = input.read_u16_be()?;
        }
        // _ballDefensiveY
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_defensive_y = input.read_u16_be()?;
        }
        // _ballDefensiveZ
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_defensive_z = input.read_u16_be()?;
        }
        // _ballInGoalkeeperArea
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_in_goalkeeper_area = input.read_u16_be()?;
        }
        // _ballInLowerPenaltyArea
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_in_lower_penalty_area = input.read_u16_be()?;
        }
        // _ballInUpperPenaltyArea
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_in_upper_penalty_area = input.read_u16_be()?;
        }
        // _ballNextGroundX
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_next_ground_x = input.read_u16_be()?;
        }
        // _ballNextX
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_next_x = input.read_u16_be()?;
        }
        // _ballNextY
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_next_y = input.read_u16_be()?;
        }
        // _ballNextYGroundY
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_next_yground_y = input.read_u16_be()?;
        }
        // _ballNotHighX
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_not_high_x = input.read_u16_be()?;
        }
        // _ballNotHighY
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_not_high_y = input.read_u16_be()?;
        }
        // _ballNotHighZ
        if tiers.contains(Tiers::SIM) {
            state.ball.ball_not_high_z = input.read_u16_be()?;
        }
        // _playerHadBall
        if tiers.contains(Tiers::SIM) {
            state.ball.player_had_ball = input.read_u16_be()?;
        }
        // _playerTurnFlags
        if tiers.contains(Tiers::SIM) {
            state.ball.player_turn_flags = input.read_u8()?;
        }
        // _lastPlayerPlayed
        if tiers.contains(Tiers::SIM) {
            state.ball.last_player_played = Pointer::decode(input)?;
        }
        // _lastPlayerBeforeGoalkeeper
        if tiers.contains(Tiers::SIM) {
            state.ball.last_player_before_goalkeeper = Pointer::decode(input)?;
        }
        // _lastKeeperPlayed
        if tiers.contains(Tiers::SIM) {
            state.ball.last_keeper_played = Pointer::decode(input)?;
        }
        // _lastPlayerScored
        if tiers.contains(Tiers::SIM) {
            state.ball.last_player_scored = Pointer::decode(input)?;
        }
        // _lastTeamPlayed
        if tiers.contains(Tiers::SIM) {
            state.ball.last_team_played = Pointer::decode(input)?;
        }
        // _lastTeamPlayedBeforeBreak
        if tiers.contains(Tiers::SIM) {
            state.ball.last_team_played_before_break = Pointer::decode(input)?;
        }
        // _lastTeamScored
        if tiers.contains(Tiers::SIM) {
            state.ball.last_team_scored = Pointer::decode(input)?;
        }
        // _teamScoredDataPtr
        if tiers.contains(Tiers::SIM) {
            state.ball.team_scored_data_ptr = Pointer::decode(input)?;
        }
        // _teamScoredGamePtr
        if tiers.contains(Tiers::SIM) {
            state.ball.team_scored_game_ptr = Pointer::decode(input)?;
        }
        // _currentScorer
        if tiers.contains(Tiers::SIM) {
            state.ball.current_scorer = Pointer::decode(input)?;
        }
        // _winningTeamPtr
        if tiers.contains(Tiers::SIM) {
            state.ball.winning_team_ptr = Pointer::decode(input)?;
        }
        // _lastTeamScoredNumber
        if tiers.contains(Tiers::SIM) {
            state.ball.last_team_scored_number = input.read_u16_be()?;
        }
        // _aiCounter
        if tiers.contains(Tiers::SIM) {
            state.ai.ai_counter = input.read_u16_be()?;
        }
        // _aiResumePlayTimer
        if tiers.contains(Tiers::SIM) {
            state.ai.ai_resume_play_timer = input.read_u16_be()?;
        }
        // _aiTurnDirection
        if tiers.contains(Tiers::SIM) {
            state.ai.ai_turn_direction = input.read_u16_be()?;
        }
        // _aiRand
        if tiers.contains(Tiers::SIM) {
            state.ai.ai_rand = input.read_u16_be()?;
        }
        // _aiAttackHalf
        if tiers.contains(Tiers::SIM) {
            state.ai.ai_attack_half = input.read_u16_be()?;
        }
        // _totalSkillsFactorSum
        if tiers.contains(Tiers::SIM) {
            state.ai.total_skills_factor_sum = input.read_u16_be()?;
        }
        // _topTeamInGame
        if tiers.contains(Tiers::SIM) {
            state.teams.top_team_in_game = Portable::decode(input)?;
        }
        // _bottomTeamInGame
        if tiers.contains(Tiers::SIM) {
            state.teams.bottom_team_in_game = Portable::decode(input)?;
        }
        // _topTeamData
        if tiers.contains(Tiers::SIM) {
            state.teams.top_team_data = Portable::decode(input)?;
        }
        // _bottomTeamData
        if tiers.contains(Tiers::SIM) {
            state.teams.bottom_team_data = Portable::decode(input)?;
        }
        // _team1StatsData
        if tiers.contains(Tiers::SIM) {
            for value in &mut state.teams.team1_stats_data {
                *value = input.read_u16_be()?;
            }
        }
        // _team2StatsData
        if tiers.contains(Tiers::SIM) {
            for value in &mut state.teams.team2_stats_data {
                *value = input.read_u16_be()?;
            }
        }
        // _pl1Tactics
        if tiers.contains(Tiers::SIM) {
            state.teams.pl1_tactics = input.read_u16_be()?;
        }
        // _pl2Tactics
        if tiers.contains(Tiers::SIM) {
            state.teams.pl2_tactics = input.read_u16_be()?;
        }
        // _ballShadowSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::BallShadow] = Portable::decode(input)?;
        }
        // _ballSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Ball] = Portable::decode(input)?;
        }
        // _goal1TopSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Goal1Top] = Portable::decode(input)?;
        }
        // _goal2BottomSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Goal2Bottom] = Portable::decode(input)?;
        }
        // _goalie1Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Goalie1] = Portable::decode(input)?;
        }
        // _goalie2Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Goalie2] = Portable::decode(input)?;
        }
        // _team1Player2Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Player2] = Portable::decode(input)?;
        }
        // _team1Player3Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Player3] = Portable::decode(input)?;
        }
        // _team1Player4Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Player4] = Portable::decode(input)?;
        }
        // _team1Player5Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Player5] = Portable::decode(input)?;
        }
        // _team1Player6Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Player6] = Portable::decode(input)?;
        }
        // _team1Player7Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Player7] = Portable::decode(input)?;
        }
        // _team1Player8Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Player8] = Portable::decode(input)?;
        }
        // _team1Player9Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Player9] = Portable::decode(input)?;
        }
        // _team1Player10Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Player10] = Portable::decode(input)?;
        }
        // _team1Player11Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Player11] = Portable::decode(input)?;
        }
        // _team2Player2Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Player2] = Portable::decode(input)?;
        }
        // _team2Player3Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Player3] = Portable::decode(input)?;
        }
        // _team2Player4Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Player4] = Portable::decode(input)?;
        }
        // _team2Player5Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Player5] = Portable::decode(input)?;
        }
        // _team2Player6Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Player6] = Portable::decode(input)?;
        }
        // _team2Player7Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Player7] = Portable::decode(input)?;
        }
        // _team2Player8Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Player8] = Portable::decode(input)?;
        }
        // _team2Player9Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Player9] = Portable::decode(input)?;
        }
        // _team2Player10Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Player10] = Portable::decode(input)?;
        }
        // _team2Player11Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Player11] = Portable::decode(input)?;
        }
        // _team1CurPlayerNumSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1CurPlayerNum] = Portable::decode(input)?;
        }
        // _team2CurPlayerNumSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2CurPlayerNum] = Portable::decode(input)?;
        }
        // _playerMarkSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::PlayerMark] = Portable::decode(input)?;
        }
        // _bookedPlayerCardOrNumberSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::BookedPlayerCardOrNumber] = Portable::decode(input)?;
        }
        // _refereeSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Referee] = Portable::decode(input)?;
        }
        // _cornerFlagSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::CornerFlag] = Portable::decode(input)?;
        }
        // _currentPlayerNameSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::CurrentPlayerName] = Portable::decode(input)?;
        }
        // _refState
        if tiers.contains(Tiers::SIM) {
            state.referee.ref_state = input.read_u16_be()?.into();
        }
        // _refTimer
        if tiers.contains(Tiers::SIM) {
            state.referee.ref_timer = input.read_u16_be()?;
        }
        // _whichCard
        if tiers.contains(Tiers::SIM) {
            state.referee.which_card = input.read_u16_be()?.into();
        }
        // _bookedPlayer
        if tiers.contains(Tiers::SIM) {
            state.referee.booked_player = Pointer::decode(input)?;
        }
        // _pl1Direction
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_direction = input.read_u16_be()?;
        }
        // _pl2Direction
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_direction = input.read_u16_be()?;
        }
        // _pl1Fire
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_fire = input.read_u8()?;
        }
        // _pl2Fire
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_fire = input.read_u8()?;
        }
        // _pl1ShortFire
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_short_fire = input.read_u8()?;
        }
        // _pl2ShortFire
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_short_fire = input.read_u8()?;
        }
        // _pl1Up
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_up = input.read_u8()?;
        }
        // _pl1Down
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_down = input.read_u8()?;
        }
        // _pl1Left
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_left = input.read_u8()?;
        }
        // _pl1Right
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_right = input.read_u8()?;
        }
        // _pl2Up
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_up = input.read_u8()?;
        }
        // _pl2Down
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_down = input.read_u8()?;
        }
        // _pl2Left
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_left = input.read_u8()?;
        }
        // _pl2Right
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_right = input.read_u8()?;
        }
        // _pl1UpRight
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_up_right = input.read_u8()?;
        }
        // _pl1UpLeft
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_up_left = input.read_u8()?;
        }
        // _pl1DownLeft
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_down_left = input.read_u8()?;
        }
        // _pl1DownRight
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_down_right = input.read_u8()?;
        }
        // _pl2UpRight
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_up_right = input.read_u8()?;
        }
        // _pl2UpLeft
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_up_left = input.read_u8()?;
        }
        // _pl2DownLeft
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_down_left = input.read_u8()?;
        }
        // _pl2DownRight
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_down_right = input.read_u8()?;
        }
        // _pl1WasUp
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_was_up = input.read_u8()?;
        }
        // _pl1WasDown
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_was_down = input.read_u8()?;
        }
        // _pl1WasLeft
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_was_left = input.read_u8()?;
        }
        // _pl1WasRight
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_was_right = input.read_u8()?;
        }
        // _pl2WasUp
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_was_up = input.read_u8()?;
        }
        // _pl2WasDown
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_was_down = input.read_u8()?;
        }
        // _pl2WasLeft
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_was_left = input.read_u8()?;
        }
        // _pl2WasRight
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_was_right = input.read_u8()?;
        }
        // _pl1UpPress
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_up_press = input.read_u8()?;
        }
        // _pl1DownPress
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_down_press = input.read_u8()?;
        }
        // _pl1LeftPress
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_left_press = input.read_u8()?;
        }
        // _pl1RightPress
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_right_press = input.read_u8()?;
        }
        // _pl2UpPress
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_up_press = input.read_u8()?;
        }
        // _pl2DownPress
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_down_press = input.read_u8()?;
        }
        // _pl2LeftPress
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_left_press = input.read_u8()?;
        }
        // _pl2RightPress
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_right_press = input.read_u8()?;
        }
        // _pl1FireCounter
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_fire_counter = input.read_u16_be()?;
        }
        // _pl2FireCounter
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_fire_counter = input.read_u16_be()?;
        }
        // _pl1LastFired
        if tiers.contains(Tiers::SIM) {
            state.controls.pl1_last_fired = input.read_u8()?;
        }
        // _pl2LastFired
        if tiers.contains(Tiers::SIM) {
            state.controls.pl2_last_fired = input.read_u8()?;
        }
        // _subsFire
        if tiers.contains(Tiers::SIM) {
            state.controls.subs_fire = input.read_u8()?;
        }
        // _bench1Called
        if tiers.contains(Tiers::SIM) {
            state.bench.bench1_called = input.read_u16_be()?;
        }
        // _bench2Called
        if tiers.contains(Tiers::SIM) {
            state.bench.bench2_called = input.read_u16_be()?;
        }
        // _subsPl1TapCount
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_pl1_tap_count = input.read_u16_be()?;
        }
        // _subsPl2TapCount
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_pl2_tap_count = input.read_u16_be()?;
        }
        // _subsPrevPl1Direction
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_prev_pl1_direction = input.read_u16_be()?;
        }
        // _subsPrevPl2Direction
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_prev_pl2_direction = input.read_u16_be()?;
        }
        // _pl1BenchBlockWhileHoldingDirection
        if tiers.contains(Tiers::SIM) {
            state.bench.pl1_bench_block_while_holding_direction = input.read_u16_be()?;
        }
        // _pl2BenchBlockWhileHoldingDirection
        if tiers.contains(Tiers::SIM) {
            state.bench.pl2_bench_block_while_holding_direction = input.read_u16_be()?;
        }
        // _subsDirection
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_direction = input.read_u16_be()?;
        }
        // _subsState
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_state = input.read_u16_be()?.into();
        }
        // _goToSubsTimer
        if tiers.contains(Tiers::SIM) {
            state.bench.go_to_subs_timer = input.read_u16_be()?;
        }
        // _subsBlockDirections
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_block_directions = input.read_u16_be()?;
        }
        // _subsFireTimer
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_fire_timer = input.read_u16_be()?;
        }
        // _subsBlockFire
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_block_fire = input.read_u16_be()?;
        }
        // _subsPrevDirection
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_prev_direction = input.read_u16_be()?;
        }
        // _subsMovementDelayTimer
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_movement_delay_timer = input.read_u16_be()?;
        }
        // _subsTrainingTopTeam
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_training_top_team = input.read_u16_be()?;
        }
        // _subsTeamsSwapped
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_teams_swapped = input.read_u16_be()?;
        }
        // _benchPickTeamCounter
        if tiers.contains(Tiers::SIM) {
            state.bench.bench_pick_team_counter = input.read_u16_be()?;
        }
        // _plToEnterGameIndex
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_to_enter_game_index = input.read_u16_be()?;
        }
        // _plToBeSubstitutedPos
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_to_be_substituted_pos = input.read_u16_be()?;
        }
        // _plToBeSubstitutedOrd
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_to_be_substituted_ord = input.read_u16_be()?;
        }
        // _selectedFormationEntry
        if tiers.contains(Tiers::SIM) {
            state.bench.selected_formation_entry = input.read_u16_be()?;
        }
        // _benchPlayerIndex
        if tiers.contains(Tiers::SIM) {
            state.bench.bench_player_index = input.read_u16_be()?;
        }
        // _inSubstitutesMenu
        if tiers.contains(Tiers::SIM) {
            state.bench.in_substitutes_menu = input.read_u16_be()?;
        }
        // _leavingSubsMenu
        if tiers.contains(Tiers::SIM) {
            state.bench.leaving_subs_menu = input.read_u16_be()?;
        }
        // _substituteInProgress
        if tiers.contains(Tiers::SIM) {
            state.bench.substitute_in_progress = input.read_u16_be()?;
        }
        // _substitutedPlDestX
        if tiers.contains(Tiers::SIM) {
            state.bench.substituted_pl_dest_x = input.read_u16_be()?;
        }
        // _substitutedPlDestY
        if tiers.contains(Tiers::SIM) {
            state.bench.substituted_pl_dest_y = input.read_u16_be()?;
        }
        // _pl1BenchTimeoutCounter
        if tiers.contains(Tiers::SIM) {
            state.bench.pl1_bench_timeout_counter = input.read_u16_be()?;
        }
        // _pl2BenchTimeoutCounter
        if tiers.contains(Tiers::SIM) {
            state.bench.pl2_bench_timeout_counter = input.read_u16_be()?;
        }
        // _benchColors
        if tiers.contains(Tiers::SIM) {
            for value in &mut state.bench.bench_colors {
                *value = input.read_u16_be()?;
            }
        }
        // _benchOff
        if tiers.contains(Tiers::SIM) {
            state.bench.bench_off = input.read_u16_be()?;
        }
        // _benchTeam
        if tiers.contains(Tiers::SIM) {
            state.bench.bench_team = Pointer::decode(input)?;
        }
        // _benchTeamGame
        if tiers.contains(Tiers::SIM) {
            state.bench.bench_team_game = Pointer::decode(input)?;
        }
        // _benchXLimit
        if tiers.contains(Tiers::SIM) {
            state.bench.bench_xlimit = input.read_u16_be()?;
        }
        // _benchY
        if tiers.contains(Tiers::SIM) {
            state.bench.bench_y = input.read_u16_be()?;
        }
        // _opponentBenchY
        if tiers.contains(Tiers::SIM) {
            state.bench.opponent_bench_y = input.read_u16_be()?;
        }
        // _formationMenuX
        if tiers.contains(Tiers::SIM) {
            state.bench.formation_menu_x = input.read_u16_be()?;
        }
        // _subsMenuX
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_menu_x = input.read_u16_be()?;
        }
        // _subsMenuBackgroundColor
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_menu_background_color = input.read_u16_be()?;
        }
        // _subsMenuEntryFrameColor
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_menu_entry_frame_color = input.read_u16_be()?;
        }
        // _subsMenuHighlightColor
        if tiers.contains(Tiers::SIM) {
            state.bench.subs_menu_highlight_color = input.read_u16_be()?;
        }
        // _plComingX
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_coming_x = input.read_u16_be()?;
        }
        // _plComingY
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_coming_y = input.read_u16_be()?;
        }
        // _plComingYTmp
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_coming_ytmp = input.read_u16_be()?;
        }
        // _plLeavingX
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_leaving_x = input.read_u16_be()?;
        }
        // _plNamesLengthTableCopy
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_names_length_table_copy = input.read_array()?;
        }
        // _plOrdinalsTable
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_ordinals_table = input.read_array()?;
        }
        // g_lbExtra
        if tiers.contains(Tiers::SIM)
            && let Some(long_bench) = &mut state.long_bench
        {
            long_bench.lb_extra = input.read_array()?;
        }
        // g_lbOrdinals
        if tiers.contains(Tiers::SIM)
            && let Some(long_bench) = &mut state.long_bench
        {
            long_bench.lb_ordinals = input.read_array()?;
        }
        // g_lbNameLenCopy
        if tiers.contains(Tiers::SIM)
            && let Some(long_bench) = &mut state.long_bench
        {
            long_bench.lb_name_len_copy = input.read_array()?;
        }
        // _plPositions
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_positions = Pointer::decode(input)?;
        }
        // _teamThatSubstitutes
        if tiers.contains(Tiers::SIM) {
            state.bench.team_that_substitutes = Pointer::decode(input)?;
        }
        // _plSubstitutedX
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_substituted_x = input.read_u16_be()?;
        }
        // _plSubstitutedY
        if tiers.contains(Tiers::SIM) {
            state.bench.pl_substituted_y = input.read_u16_be()?;
        }
        // _substitutedPlSprite
        if tiers.contains(Tiers::SIM) {
            state.bench.substituted_pl_sprite = Pointer::decode(input)?;
        }
        // _initialSubsState
        if tiers.contains(Tiers::SIM) {
            state.bench.initial_subs_state = input.read_u16_be()?.into();
        }
        // _selectedPlayerInSubs
        if tiers.contains(Tiers::SIM) {
            state.bench.selected_player_in_subs = input.read_u16_be()?;
        }
        // _showingUserStats
        if tiers.contains(Tiers::SIM) {
            state.bench.showing_user_stats = input.read_u16_be()?;
        }
        // _team1NumSubs
        if tiers.contains(Tiers::SIM) {
            state.bench.team1_num_subs = input.read_u16_be()?;
        }
        // _team2NumSubs
        if tiers.contains(Tiers::SIM) {
            state.bench.team2_num_subs = input.read_u16_be()?;
        }
        // _team1NumAllowedInjuries
        if tiers.contains(Tiers::SIM) {
            state.bench.team1_num_allowed_injuries = input.read_u16_be()?;
        }
        // _team2NumAllowedInjuries
        if tiers.contains(Tiers::SIM) {
            state.bench.team2_num_allowed_injuries = input.read_u16_be()?;
        }
        // _team1GoalkeeperReplaced
        if tiers.contains(Tiers::SIM) {
            state.bench.team1_goalkeeper_replaced = input.read_u16_be()?;
        }
        // _team2GoalkeeperReplaced
        if tiers.contains(Tiers::SIM) {
            state.bench.team2_goalkeeper_replaced = input.read_u16_be()?;
        }
        // _penalty
        if tiers.contains(Tiers::SIM) {
            state.bench.penalty = input.read_u16_be()?;
        }
        // _currentKey
        if tiers.contains(Tiers::SIM) {
            state.bench.current_key = input.read_u16_be()?;
        }
        // _penaltiesTimer
        if tiers.contains(Tiers::SIM) {
            state.penalties.penalties_timer = input.read_u16_be()?;
        }
        // _playingPenalties
        if tiers.contains(Tiers::SIM) {
            state.penalties.playing_penalties = input.read_u16_be()?;
        }
        // _penaltyShooterSprite
        if tiers.contains(Tiers::SIM) {
            state.penalties.penalty_shooter_sprite = Pointer::decode(input)?;
        }
        // _team1PenaltyAttempts
        if tiers.contains(Tiers::SIM) {
            state.penalties.team1_penalty_attempts = input.read_u16_be()?;
        }
        // _team1PenaltyGoals
        if tiers.contains(Tiers::SIM) {
            state.penalties.team1_penalty_goals = input.read_u16_be()?;
        }
        // _team1PenaltyShooterIndex
        if tiers.contains(Tiers::SIM) {
            state.penalties.team1_penalty_shooter_index = input.read_u16_be()?;
        }
        // _team2PenaltyAttempts
        if tiers.contains(Tiers::SIM) {
            state.penalties.team2_penalty_attempts = input.read_u16_be()?;
        }
        // _team2PenaltyGoals
        if tiers.contains(Tiers::SIM) {
            state.penalties.team2_penalty_goals = input.read_u16_be()?;
        }
        // _team2PenaltyShooterIndex
        if tiers.contains(Tiers::SIM) {
            state.penalties.team2_penalty_shooter_index = input.read_u16_be()?;
        }
        // _savedTeam1Goals
        if tiers.contains(Tiers::SIM) {
            state.penalties.saved_team1_goals = input.read_u16_be()?;
        }
        // _savedTeam2Goals
        if tiers.contains(Tiers::SIM) {
            state.penalties.saved_team2_goals = input.read_u16_be()?;
        }
        // _dontShowScorers
        if tiers.contains(Tiers::SIM) {
            state.penalties.dont_show_scorers = input.read_u16_be()?;
        }
        // _team1GoalsDigit1
        if tiers.contains(Tiers::SIM) {
            state.penalties.team1_goals_digit1 = input.read_u16_be()?;
        }
        // _team1GoalsDigit2
        if tiers.contains(Tiers::SIM) {
            state.penalties.team1_goals_digit2 = input.read_u16_be()?;
        }
        // _team2GoalsDigit1
        if tiers.contains(Tiers::SIM) {
            state.penalties.team2_goals_digit1 = input.read_u16_be()?;
        }
        // _team2GoalsDigit2
        if tiers.contains(Tiers::SIM) {
            state.penalties.team2_goals_digit2 = input.read_u16_be()?;
        }
        // _instantReplayFlag
        if tiers.contains(Tiers::SIM) {
            state.replay.instant_replay_flag = input.read_u16_be()?;
        }
        // _saveHighlightScene
        if tiers.contains(Tiers::SIM) {
            state.replay.save_highlight_scene = input.read_u16_be()?;
        }
        // _fadeAndSaveHighlightScene
        if tiers.contains(Tiers::SIM) {
            state.replay.fade_and_save_highlight_scene = input.read_u16_be()?;
        }
        // _userRequestedReplay
        if tiers.contains(Tiers::SIM) {
            state.replay.user_requested_replay = input.read_u16_be()?;
        }
        // _replayState
        if tiers.contains(Tiers::SIM) {
            state.replay.replay_state = input.read_u16_be()?.into();
        }
        // _spaceReplayTimer
        if tiers.contains(Tiers::SIM) {
            state.replay.space_replay_timer = input.read_u16_be()?;
        }
        // _gameCanceled
        if tiers.contains(Tiers::SIM) {
            state.replay.game_canceled = input.read_u16_be()?;
        }
        // _paused
        if tiers.contains(Tiers::SIM) {
            state.replay.paused = input.read_u16_be()?;
        }
        // _playHighlightFlag
        if tiers.contains(Tiers::SIM) {
            state.replay.play_highlight_flag = input.read_u16_be()?;
        }
        // _nextChantTimer
        if tiers.contains(Tiers::SIM) {
            state.crowd.next_chant_timer = input.read_u16_be()?;
        }
        // _fadeInChantTimer
        if tiers.contains(Tiers::SIM) {
            state.crowd.fade_in_chant_timer = input.read_u16_be()?;
        }
        // _fadeOutChantTimer
        if tiers.contains(Tiers::SIM) {
            state.crowd.fade_out_chant_timer = input.read_u16_be()?;
        }
        // _crowdChantVolume
        if tiers.contains(Tiers::SIM) {
            state.crowd.crowd_chant_volume = input.read_u16_be()?;
        }
        // _currentCrowdSample
        if tiers.contains(Tiers::SIM) {
            state.crowd.current_crowd_sample = input.read_u16_be()?;
        }
        // _crowdEventFlags
        if tiers.contains(Tiers::SIM) {
            state.crowd.crowd_event_flags = input.read_u16_be()?;
        }
        // _sfxQueueCount
        if tiers.contains(Tiers::SIM) {
            state.crowd.sfx_queue_count = input.read_u16_be()?;
        }
        // _sfxQueueWriteIdx
        if tiers.contains(Tiers::SIM) {
            state.crowd.sfx_queue_write_idx = input.read_u16_be()?;
        }
        // _goalCounter
        if tiers.contains(Tiers::SIM) {
            state.crowd.goal_counter = input.read_u16_be()?;
        }
        // _lastKickSampleTick
        if tiers.contains(Tiers::SIM) {
            state.crowd.last_kick_sample_tick = input.read_u16_be()?;
        }
        // _crowdChantsOn
        if tiers.contains(Tiers::SIM) {
            state.crowd.crowd_chants_on = input.read_u16_be()?;
        }
        // _advertSlideTimer
        if tiers.contains(Tiers::SIM) {
            state.adverts.advert_slide_timer = input.read_u16_be()?;
        }
        // _advertIndex
        if tiers.contains(Tiers::SIM) {
            state.adverts.advert_index = input.read_u16_be()?;
        }
        // _currentAnimatedAdLine
        if tiers.contains(Tiers::SIM) {
            state.adverts.current_animated_ad_line = input.read_u16_be()?;
        }
        // _advertInGameSprites
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Advert0] = Portable::decode(input)?;
            state.sprites[SpriteId::Advert1] = Portable::decode(input)?;
            state.sprites[SpriteId::Advert2] = Portable::decode(input)?;
            state.sprites[SpriteId::Advert3] = Portable::decode(input)?;
            state.sprites[SpriteId::Advert4] = Portable::decode(input)?;
            state.sprites[SpriteId::Advert5] = Portable::decode(input)?;
            state.sprites[SpriteId::Advert6] = Portable::decode(input)?;
            state.sprites[SpriteId::Advert7] = Portable::decode(input)?;
        }
        // _spinBigS
        if tiers.contains(Tiers::SIM) {
            state.adverts.spin_big_s = input.read_u16_be()?;
        }
        // _bigSIndex
        if tiers.contains(Tiers::SIM) {
            state.adverts.big_sindex = input.read_u16_be()?;
        }
        // _big_S_Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::BigS] = Portable::decode(input)?;
        }
        // _animPatternsIndex
        if tiers.contains(Tiers::SIM) {
            state.animation.anim_patterns_index = input.read_u16_be()?;
        }
        // _animPatternsState
        if tiers.contains(Tiers::SIM) {
            state.animation.anim_patterns_state = input.read_u16_be()?;
        }
        // _animPatternsRandomTable
        if tiers.contains(Tiers::SIM) {
            state.animation.anim_patterns_random_table = input.read_array()?;
        }
        // _animatedPatterns
        if tiers.contains(Tiers::SIM) {
            for value in &mut state.animation.animated_patterns {
                *value = input.read_u16_be()?;
            }
        }
        // _otherTeamScored
        if tiers.contains(Tiers::SIM) {
            state.animation.other_team_scored = input.read_u16_be()?;
        }
        // _patternStatic
        if tiers.contains(Tiers::SIM) {
            state.animation.pattern_static = input.read_u16_be()?;
        }
        // _patternsGoalCounter
        if tiers.contains(Tiers::SIM) {
            state.animation.patterns_goal_counter = input.read_u16_be()?;
        }
        // _showFansCounter
        if tiers.contains(Tiers::SIM) {
            state.animation.show_fans_counter = input.read_u16_be()?;
        }
        // _pitchDatBuffer:top_fans
        if tiers.contains(Tiers::SIM) {
            for slot in &mut state.animation.pitch_dat_buffer_top_fans {
                *slot = TileSlot::decode(input)?;
            }
        }
        // _pitchDatBuffer:bottom_fans
        if tiers.contains(Tiers::SIM) {
            for slot in &mut state.animation.pitch_dat_buffer_bottom_fans {
                *slot = TileSlot::decode(input)?;
            }
        }
        // _sortedSprites
        if tiers.contains(Tiers::SIM) {
            for pointer in &mut state.draw_list.sorted_sprites {
                *pointer = Pointer::decode(input)?;
            }
        }
        // _numSpritesToRender
        if tiers.contains(Tiers::SIM) {
            state.draw_list.num_sprites_to_render = input.read_u16_be()?;
        }
        // g_spriteAnimVisible
        if tiers.contains(Tiers::SIM) {
            for pointer in &mut state.draw_list.sprite_anim_visible {
                *pointer = Pointer::decode(input)?;
            }
        }
        // g_spriteAnimVisibleCount
        if tiers.contains(Tiers::SIM) {
            state.draw_list.sprite_anim_visible_count = input.read_i16_be()?;
        }
        // _goalBase
        if tiers.contains(Tiers::VIEW) {
            state
                .highlights
                .goal_base
                .copy_from_slice(input.read_bytes(GOAL_RING_LEN)?);
        }
        // _currentHilPtr
        if tiers.contains(Tiers::VIEW) {
            state.highlights.current_hil_ptr = Pointer::decode(input)?;
        }
        // _currentGoalPtr
        if tiers.contains(Tiers::VIEW) {
            state.highlights.current_goal_ptr = Pointer::decode(input)?;
        }
        // _goalBasePtr
        if tiers.contains(Tiers::VIEW) {
            state.highlights.goal_base_ptr = Pointer::decode(input)?;
        }
        // _nextGoalPtr
        if tiers.contains(Tiers::VIEW) {
            state.highlights.next_goal_ptr = Pointer::decode(input)?;
        }
        // _numScenesInHilFile
        if tiers.contains(Tiers::VIEW) {
            state.highlights.num_scenes_in_hil_file = input.read_u16_be()?;
        }
        // _hilSceneNumber
        if tiers.contains(Tiers::VIEW) {
            state.highlights.hil_scene_number = input.read_u16_be()?;
        }
        // _team1Scorers
        if tiers.contains(Tiers::SIM) {
            for record in &mut state.result.team1_scorers {
                *record = ScorerInfo::decode(input)?;
            }
        }
        // _team2Scorers
        if tiers.contains(Tiers::SIM) {
            for record in &mut state.result.team2_scorers {
                *record = ScorerInfo::decode(input)?;
            }
        }
        // _team1TotalGoals
        if tiers.contains(Tiers::SIM) {
            state.result.team1_total_goals = input.read_u16_be()?;
        }
        // _team2TotalGoals
        if tiers.contains(Tiers::SIM) {
            state.result.team2_total_goals = input.read_u16_be()?;
        }
        // _team1ScorerSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Scorer0] = Portable::decode(input)?;
            state.sprites[SpriteId::Team1Scorer1] = Portable::decode(input)?;
            state.sprites[SpriteId::Team1Scorer2] = Portable::decode(input)?;
            state.sprites[SpriteId::Team1Scorer3] = Portable::decode(input)?;
            state.sprites[SpriteId::Team1Scorer4] = Portable::decode(input)?;
            state.sprites[SpriteId::Team1Scorer5] = Portable::decode(input)?;
            state.sprites[SpriteId::Team1Scorer6] = Portable::decode(input)?;
            state.sprites[SpriteId::Team1Scorer7] = Portable::decode(input)?;
        }
        // _team2ScorerSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Scorer0] = Portable::decode(input)?;
            state.sprites[SpriteId::Team2Scorer1] = Portable::decode(input)?;
            state.sprites[SpriteId::Team2Scorer2] = Portable::decode(input)?;
            state.sprites[SpriteId::Team2Scorer3] = Portable::decode(input)?;
            state.sprites[SpriteId::Team2Scorer4] = Portable::decode(input)?;
            state.sprites[SpriteId::Team2Scorer5] = Portable::decode(input)?;
            state.sprites[SpriteId::Team2Scorer6] = Portable::decode(input)?;
            state.sprites[SpriteId::Team2Scorer7] = Portable::decode(input)?;
        }
        // _team1ScorerSpritesWidths
        if tiers.contains(Tiers::SIM) {
            for value in &mut state.result.team1_scorer_sprites_widths {
                *value = input.read_u16_be()?;
            }
        }
        // _team2ScorerSpritesWidths
        if tiers.contains(Tiers::SIM) {
            for value in &mut state.result.team2_scorer_sprites_widths {
                *value = input.read_u16_be()?;
            }
        }
        // _team1GoalsDigit1Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1GoalsDigit1] = Portable::decode(input)?;
        }
        // _team1GoalsDigit2Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1GoalsDigit2] = Portable::decode(input)?;
        }
        // _team2GoalsDigit1Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2GoalsDigit1] = Portable::decode(input)?;
        }
        // _team2GoalsDigit2Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2GoalsDigit2] = Portable::decode(input)?;
        }
        // _team1TotalGoalsDigit1Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1TotalGoalsDigit1] = Portable::decode(input)?;
        }
        // _team1TotalGoalsDigit2Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1TotalGoalsDigit2] = Portable::decode(input)?;
        }
        // _team2TotalGoalsDigit1Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2TotalGoalsDigit1] = Portable::decode(input)?;
        }
        // _team2TotalGoalsDigit2Sprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2TotalGoalsDigit2] = Portable::decode(input)?;
        }
        // _team1NameSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team1Name] = Portable::decode(input)?;
        }
        // _team2NameSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Team2Name] = Portable::decode(input)?;
        }
        // _dashSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::Dash] = Portable::decode(input)?;
        }
        // _gridUpperRowLeftSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::GridUpperRowLeft] = Portable::decode(input)?;
        }
        // _gridUpperRowRightSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::GridUpperRowRight] = Portable::decode(input)?;
        }
        // _gridUpperRowExtraSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::GridUpperRowExtra] = Portable::decode(input)?;
        }
        // _gridMiddleRowLeftSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::GridMiddleRowLeft] = Portable::decode(input)?;
        }
        // _gridMiddleRowRightSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::GridMiddleRowRight] = Portable::decode(input)?;
        }
        // _gridMiddleRowExtraSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::GridMiddleRowExtra] = Portable::decode(input)?;
        }
        // _gridBottomRowLeftSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::GridBottomRowLeft] = Portable::decode(input)?;
        }
        // _gridBottomRowRightSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::GridBottomRowRight] = Portable::decode(input)?;
        }
        // _gridBottomRowExtraSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::GridBottomRowExtra] = Portable::decode(input)?;
        }
        // _resultAfterTheGameSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::ResultAfterTheGame] = Portable::decode(input)?;
        }
        // _resultOnHalftimeSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::ResultOnHalftime] = Portable::decode(input)?;
        }
        // _currentTimeSprite
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::CurrentTime] = Portable::decode(input)?;
        }
        // _cornerFlagSprite2
        if tiers.contains(Tiers::SIM) {
            state.sprites[SpriteId::CornerFlag2] = Portable::decode(input)?;
        }
        // _copyTimeSprite
        if tiers.contains(Tiers::SIM) {
            state.result.copy_time_sprite = input.read_u16_be()?;
        }
        // _overlayFlagBackup
        if tiers.contains(Tiers::SIM) {
            state.result.overlay_flag_backup = input.read_u16_be()?;
        }
        // _currentPlayerIndicatorPosition
        if tiers.contains(Tiers::SIM) {
            state.result.current_player_indicator_position = input.read_u16_be()?;
        }
        // g_modKeeperDive
        if tiers.contains(Tiers::SIM) {
            let mut words = [0; 7];
            for word in &mut words {
                *word = input.read_i16_be()?;
            }
            state.result.mod_keeper_dive = KeeperDive::of_words(words);
        }
        // g_modMatchWords
        if tiers.contains(Tiers::SIM)
            && let Some(words) = &mut state.mod_words
        {
            for word in words.iter_mut() {
                *word = input.read_u32_be()?;
            }
        }
        Ok(())
    }
}
