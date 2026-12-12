//! The match state's records (upstream include/game_types.h), each with its portable layout
//! (src/sim_state.c `k_spriteFields`, `k_teamInfoFields`, `k_teamGameFields`, `k_scorerFields`):
//! a sprite, a team's match info, its game record (the highlights' [`TeamGame`], its words
//! big-endian), a scorer.

use crate::state::{Arrival, TackleState};
use openswos_common::{ByteReader, ByteWriter};
use openswos_hil_resource::{TeamGame, WordOrder};
use openswos_math::Fixed;

use super::ids::AnimTable;
use super::portable::{
    FrameRef, Pointer, Portable, PortableError, ShotChance, SpritesTableSlot, TeamSide,
};
use super::sprites::SpriteId;

/// A sprite's six bytes at offset 0x3E (`field_3E`).
pub(crate) const SPRITE_BYTES_3E: usize = 6;

/// A scorer's goals kept (`goals[10]`).
pub const SCORER_GOALS: usize = 10;

/// A goal's time: four ASCII digits (`GoalInfo.time`).
pub const GOAL_TIME_LEN: usize = 4;

/// A sprite of the match (`Sprite`, 110 bytes in the portable layout).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Sprite {
    /// `teamNumber`.
    pub team_number: i16,
    /// `playerOrdinal`.
    pub player_ordinal: i16,
    /// `frameOffset`.
    pub frame_offset: i16,
    /// `animationTable`.
    pub animation_table: Pointer<AnimTable>,
    /// `startingDirection`.
    pub starting_direction: i16,
    /// `playerState`.
    pub player_state: u8,
    /// `playerDownTimer`.
    pub player_down_timer: i8,
    /// `field_E`.
    pub field_e: i16,
    /// `field_10`.
    pub field_10: i16,
    /// `frameIndicesTable`.
    pub frame_indices_table: Pointer<FrameRef>,
    /// `frameIndex`.
    pub frame_index: i16,
    /// `frameDelay`.
    pub frame_delay: i16,
    /// `cycleFramesTimer`.
    pub cycle_frames_timer: i16,
    /// `frameSwitchCounter`.
    pub frame_switch_counter: i16,
    /// `x`.
    pub x: Fixed,
    /// `y`.
    pub y: Fixed,
    /// `z`.
    pub z: Fixed,
    /// `direction`.
    pub direction: i16,
    /// `speed`.
    pub speed: i16,
    /// `deltaX`.
    pub delta_x: Fixed,
    /// `deltaY`.
    pub delta_y: Fixed,
    /// `deltaZ`.
    pub delta_z: Fixed,
    /// `destX`.
    pub dest_x: i16,
    /// `destY`.
    pub dest_y: i16,
    /// `field_3E`.
    pub field_3e: [u8; SPRITE_BYTES_3E],
    /// `visible`.
    pub visible: i16,
    /// `imageIndex`.
    pub image_index: i16,
    /// `saveSprite`.
    pub save_sprite: i16,
    /// `ballDistance`.
    pub ball_distance: i32,
    /// `field_4E`.
    pub field_4e: i16,
    /// `field_50`.
    pub field_50: i16,
    /// `fullDirection`.
    pub full_direction: i16,
    /// `onScreen`: a HUD sprite's is its display's (its hash's 0).
    pub on_screen: i16,
    /// `field_56`.
    pub field_56: i16,
    /// `field_58`.
    pub field_58: i16,
    /// `field_5A`.
    pub field_5a: i16,
    /// `playerDirection`.
    pub player_direction: i16,
    /// `isMoving`.
    pub is_moving: i16,
    /// `tackleState`.
    pub tackle_state: TackleState,
    /// `heading`.
    pub heading: i16,
    /// `destReachedState`.
    pub dest_reached_state: Arrival,
    /// `cards`.
    pub cards: i16,
    /// `injuryLevel`.
    pub injury_level: i16,
    /// `tacklingTimer`.
    pub tackling_timer: i16,
    /// `sentAway`.
    pub sent_away: i16,
}

/// Writes `words` big-endian.
fn write_words(out: &mut ByteWriter, words: &[i16]) {
    for &word in words {
        out.write_i16_be(word);
    }
}

/// Reads `N` big-endian words.
fn read_words<const N: usize>(input: &mut ByteReader<'_>) -> Result<[i16; N], PortableError> {
    let mut words = [0; N];
    for word in &mut words {
        *word = input.read_i16_be()?;
    }
    Ok(words)
}

/// Writes `values`' words big-endian.
fn write_fixed(out: &mut ByteWriter, values: &[Fixed]) {
    for value in values {
        out.write_i32_be(value.raw());
    }
}

/// Reads `N` fixed points.
fn read_fixed<const N: usize>(input: &mut ByteReader<'_>) -> Result<[Fixed; N], PortableError> {
    let mut values = [Fixed::default(); N];
    for value in &mut values {
        *value = Fixed::from_raw(input.read_i32_be()?);
    }
    Ok(values)
}

impl Sprite {
    /// The sprite as upstream's display-local fields count it in the checksum: a HUD
    /// sprite's `x` and `onScreen` 0 (`k_hudSpriteFields`).
    #[must_use]
    pub(crate) fn hashed_as_hud(&self) -> Self {
        Self {
            x: Fixed::default(),
            on_screen: 0,
            ..*self
        }
    }
}

impl Portable for Sprite {
    fn encode(&self, out: &mut ByteWriter) {
        let Self {
            team_number,
            player_ordinal,
            frame_offset,
            animation_table,
            starting_direction,
            player_state,
            player_down_timer,
            field_e,
            field_10,
            frame_indices_table,
            frame_index,
            frame_delay,
            cycle_frames_timer,
            frame_switch_counter,
            x,
            y,
            z,
            direction,
            speed,
            delta_x,
            delta_y,
            delta_z,
            dest_x,
            dest_y,
            field_3e,
            visible,
            image_index,
            save_sprite,
            ball_distance,
            field_4e,
            field_50,
            full_direction,
            on_screen,
            field_56,
            field_58,
            field_5a,
            player_direction,
            is_moving,
            tackle_state,
            heading,
            dest_reached_state,
            cards,
            injury_level,
            tackling_timer,
            sent_away,
        } = *self;
        write_words(out, &[team_number, player_ordinal, frame_offset]);
        animation_table.encode(out);
        write_words(out, &[starting_direction]);
        out.write_u8(player_state);
        out.write_i8(player_down_timer);
        write_words(out, &[field_e, field_10]);
        frame_indices_table.encode(out);
        write_words(
            out,
            &[
                frame_index,
                frame_delay,
                cycle_frames_timer,
                frame_switch_counter,
            ],
        );
        write_fixed(out, &[x, y, z]);
        write_words(out, &[direction, speed]);
        write_fixed(out, &[delta_x, delta_y, delta_z]);
        write_words(out, &[dest_x, dest_y]);
        out.write_bytes(&field_3e);
        write_words(out, &[visible, image_index, save_sprite]);
        out.write_i32_be(ball_distance);
        write_words(
            out,
            &[
                field_4e,
                field_50,
                full_direction,
                on_screen,
                field_56,
                field_58,
                field_5a,
                player_direction,
                is_moving,
                tackle_state.into(),
                heading,
                dest_reached_state.into(),
                cards,
                injury_level,
                tackling_timer,
                sent_away,
            ],
        );
    }

    fn decode(input: &mut ByteReader<'_>) -> Result<Self, PortableError> {
        let [team_number, player_ordinal, frame_offset] = read_words(input)?;
        let animation_table = Pointer::decode(input)?;
        let [starting_direction] = read_words(input)?;
        let player_state = input.read_u8()?;
        let player_down_timer = input.read_i8()?;
        let [field_e, field_10] = read_words(input)?;
        let frame_indices_table = Pointer::decode(input)?;
        let [
            frame_index,
            frame_delay,
            cycle_frames_timer,
            frame_switch_counter,
        ] = read_words(input)?;
        let [x, y, z] = read_fixed(input)?;
        let [direction, speed] = read_words(input)?;
        let [delta_x, delta_y, delta_z] = read_fixed(input)?;
        let [dest_x, dest_y] = read_words(input)?;
        let field_3e = input.read_array()?;
        let [visible, image_index, save_sprite] = read_words(input)?;
        let ball_distance = input.read_i32_be()?;
        let [
            field_4e,
            field_50,
            full_direction,
            on_screen,
            field_56,
            field_58,
            field_5a,
            player_direction,
            is_moving,
            tackle_state,
            heading,
            dest_reached_state,
            cards,
            injury_level,
            tackling_timer,
            sent_away,
        ] = read_words(input)?;
        Ok(Self {
            team_number,
            player_ordinal,
            frame_offset,
            animation_table,
            starting_direction,
            player_state,
            player_down_timer,
            field_e,
            field_10,
            frame_indices_table,
            frame_index,
            frame_delay,
            cycle_frames_timer,
            frame_switch_counter,
            x,
            y,
            z,
            direction,
            speed,
            delta_x,
            delta_y,
            delta_z,
            dest_x,
            dest_y,
            field_3e,
            visible,
            image_index,
            save_sprite,
            ball_distance,
            field_4e,
            field_50,
            full_direction,
            on_screen,
            field_56,
            field_58,
            field_5a,
            player_direction,
            is_moving,
            tackle_state: tackle_state.into(),
            heading,
            dest_reached_state: dest_reached_state.into(),
            cards,
            injury_level,
            tackling_timer,
            sent_away,
        })
    }
}

/// A team's match info (`TeamGeneralInfo`, 144 bytes in the portable layout).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TeamInfo {
    /// `opponentsTeam`.
    pub opponents_team: Pointer<TeamSide>,
    /// `playerNumber`.
    pub player_number: i16,
    /// `playerCoachNumber`.
    pub player_coach_number: i16,
    /// `isPlCoach`.
    pub is_pl_coach: i16,
    /// `inGameTeamPtr`.
    pub in_game_team: Pointer<TeamSide>,
    /// `teamStatsPtr`.
    pub team_stats: Pointer<TeamSide>,
    /// `teamNumber`.
    pub team_number: i16,
    /// `spritesTable`.
    pub sprites_table: Pointer<SpritesTableSlot>,
    /// `shotChanceTable`.
    pub shot_chance_table: Pointer<ShotChance>,
    /// `tactics`.
    pub tactics: i16,
    /// `updatePlayerIndex`.
    pub update_player_index: i16,
    /// `controlledPlayer`.
    pub controlled_player: Pointer<SpriteId>,
    /// `passToPlayerPtr`.
    pub pass_to_player: Pointer<SpriteId>,
    /// `playerHasBall`.
    pub player_has_ball: i16,
    /// `allowedDirections`.
    pub allowed_directions: i16,
    /// `currentAllowedDirection`.
    pub current_allowed_direction: i16,
    /// `direction`.
    pub direction: i16,
    /// `quickFire`.
    pub quick_fire: i8,
    /// `normalFire`.
    pub normal_fire: i8,
    /// `firePressed`.
    pub fire_pressed: i8,
    /// `fireThisFrame`.
    pub fire_this_frame: i8,
    /// `headerOrTackle`.
    pub header_or_tackle: i16,
    /// `fireCounter`.
    pub fire_counter: i16,
    /// `controlledPlDirection`.
    pub controlled_pl_direction: i16,
    /// `shooting`.
    pub shooting: i16,
    /// `field_3C`.
    pub field_3_c: i8,
    /// `plVeryCloseToBall`.
    pub pl_very_close_to_ball: i8,
    /// `plCloseToBall`.
    pub pl_close_to_ball: i8,
    /// `plNotFarFromBall`.
    pub pl_not_far_from_ball: i8,
    /// `ballLessEqual4`.
    pub ball_less_equal4: i8,
    /// `ball4To8`.
    pub ball4_to8: i8,
    /// `ball8To12`.
    pub ball8_to12: i8,
    /// `ball12To17`.
    pub ball12_to17: i8,
    /// `ballAbove17`.
    pub ball_above17: i8,
    /// `prevPlVeryCloseToBall`.
    pub prev_pl_very_close_to_ball: i8,
    /// `field_46`.
    pub field_46: i16,
    /// `lastHeadingTacklingPlayer`.
    pub last_heading_tackling_player: Pointer<SpriteId>,
    /// `goalkeeperSavedCommentTimer`.
    pub goalkeeper_saved_comment_timer: i16,
    /// `field_4E`.
    pub field_4_e: i16,
    /// `goalkeeperDivingRight`.
    pub goalkeeper_diving_right: i16,
    /// `goalkeeperDivingLeft`.
    pub goalkeeper_diving_left: i16,
    /// `ballOutOfPlayOrKeeper`.
    pub ball_out_of_play_or_keeper: i16,
    /// `goaliePlayingOrOut`.
    pub goalie_playing_or_out: i16,
    /// `passingBall`.
    pub passing_ball: i16,
    /// `passingToPlayer`.
    pub passing_to_player: i16,
    /// `playerSwitchTimer`.
    pub player_switch_timer: i16,
    /// `ballInPlay`.
    pub ball_in_play: i16,
    /// `ballOutOfPlay`.
    pub ball_out_of_play: i16,
    /// `ballX`.
    pub ball_x: i16,
    /// `ballY`.
    pub ball_y: i16,
    /// `passKickTimer`.
    pub pass_kick_timer: i16,
    /// `passingKickingPlayer`.
    pub passing_kicking_player: Pointer<SpriteId>,
    /// `ballControlTurnTimer`.
    pub ball_control_turn_timer: i16,
    /// `ballCanBeControlled`.
    pub ball_can_be_controlled: i16,
    /// `ballControllingPlayerDirection`.
    pub ball_controlling_player_direction: i16,
    /// `field_72`.
    pub field_72: i16,
    /// `field_74`.
    pub field_74: i16,
    /// `spinTimer`.
    pub spin_timer: i16,
    /// `leftSpin`.
    pub left_spin: i16,
    /// `rightSpin`.
    pub right_spin: i16,
    /// `longPass`.
    pub long_pass: i16,
    /// `longSpinPass`.
    pub long_spin_pass: i16,
    /// `passInProgress`.
    pub pass_in_progress: i16,
    /// `AI_timer`.
    pub ai_timer: i16,
    /// `field_84`.
    pub field_84: i16,
    /// `AI_afterTouchStrength`.
    pub ai_after_touch_strength: i16,
    /// `AI_ballSpinDirection`.
    pub ai_ball_spin_direction: i16,
    /// `wonTheBallTimer`.
    pub won_the_ball_timer: i16,
    /// `goalkeeperPlaying`.
    pub goalkeeper_playing: i16,
    /// `resetControls`.
    pub reset_controls: i16,
}

impl Portable for TeamInfo {
    fn encode(&self, out: &mut ByteWriter) {
        let Self {
            opponents_team,
            player_number,
            player_coach_number,
            is_pl_coach,
            in_game_team,
            team_stats,
            team_number,
            sprites_table,
            shot_chance_table,
            tactics,
            update_player_index,
            controlled_player,
            pass_to_player,
            player_has_ball,
            allowed_directions,
            current_allowed_direction,
            direction,
            quick_fire,
            normal_fire,
            fire_pressed,
            fire_this_frame,
            header_or_tackle,
            fire_counter,
            controlled_pl_direction,
            shooting,
            field_3_c,
            pl_very_close_to_ball,
            pl_close_to_ball,
            pl_not_far_from_ball,
            ball_less_equal4,
            ball4_to8,
            ball8_to12,
            ball12_to17,
            ball_above17,
            prev_pl_very_close_to_ball,
            field_46,
            last_heading_tackling_player,
            goalkeeper_saved_comment_timer,
            field_4_e,
            goalkeeper_diving_right,
            goalkeeper_diving_left,
            ball_out_of_play_or_keeper,
            goalie_playing_or_out,
            passing_ball,
            passing_to_player,
            player_switch_timer,
            ball_in_play,
            ball_out_of_play,
            ball_x,
            ball_y,
            pass_kick_timer,
            passing_kicking_player,
            ball_control_turn_timer,
            ball_can_be_controlled,
            ball_controlling_player_direction,
            field_72,
            field_74,
            spin_timer,
            left_spin,
            right_spin,
            long_pass,
            long_spin_pass,
            pass_in_progress,
            ai_timer,
            field_84,
            ai_after_touch_strength,
            ai_ball_spin_direction,
            won_the_ball_timer,
            goalkeeper_playing,
            reset_controls,
        } = *self;
        opponents_team.encode(out);
        out.write_i16_be(player_number);
        out.write_i16_be(player_coach_number);
        out.write_i16_be(is_pl_coach);
        in_game_team.encode(out);
        team_stats.encode(out);
        out.write_i16_be(team_number);
        sprites_table.encode(out);
        shot_chance_table.encode(out);
        out.write_i16_be(tactics);
        out.write_i16_be(update_player_index);
        controlled_player.encode(out);
        pass_to_player.encode(out);
        out.write_i16_be(player_has_ball);
        out.write_i16_be(allowed_directions);
        out.write_i16_be(current_allowed_direction);
        out.write_i16_be(direction);
        out.write_i8(quick_fire);
        out.write_i8(normal_fire);
        out.write_i8(fire_pressed);
        out.write_i8(fire_this_frame);
        out.write_i16_be(header_or_tackle);
        out.write_i16_be(fire_counter);
        out.write_i16_be(controlled_pl_direction);
        out.write_i16_be(shooting);
        out.write_i8(field_3_c);
        out.write_i8(pl_very_close_to_ball);
        out.write_i8(pl_close_to_ball);
        out.write_i8(pl_not_far_from_ball);
        out.write_i8(ball_less_equal4);
        out.write_i8(ball4_to8);
        out.write_i8(ball8_to12);
        out.write_i8(ball12_to17);
        out.write_i8(ball_above17);
        out.write_i8(prev_pl_very_close_to_ball);
        out.write_i16_be(field_46);
        last_heading_tackling_player.encode(out);
        out.write_i16_be(goalkeeper_saved_comment_timer);
        out.write_i16_be(field_4_e);
        out.write_i16_be(goalkeeper_diving_right);
        out.write_i16_be(goalkeeper_diving_left);
        out.write_i16_be(ball_out_of_play_or_keeper);
        out.write_i16_be(goalie_playing_or_out);
        out.write_i16_be(passing_ball);
        out.write_i16_be(passing_to_player);
        out.write_i16_be(player_switch_timer);
        out.write_i16_be(ball_in_play);
        out.write_i16_be(ball_out_of_play);
        out.write_i16_be(ball_x);
        out.write_i16_be(ball_y);
        out.write_i16_be(pass_kick_timer);
        passing_kicking_player.encode(out);
        out.write_i16_be(ball_control_turn_timer);
        out.write_i16_be(ball_can_be_controlled);
        out.write_i16_be(ball_controlling_player_direction);
        out.write_i16_be(field_72);
        out.write_i16_be(field_74);
        out.write_i16_be(spin_timer);
        out.write_i16_be(left_spin);
        out.write_i16_be(right_spin);
        out.write_i16_be(long_pass);
        out.write_i16_be(long_spin_pass);
        out.write_i16_be(pass_in_progress);
        out.write_i16_be(ai_timer);
        out.write_i16_be(field_84);
        out.write_i16_be(ai_after_touch_strength);
        out.write_i16_be(ai_ball_spin_direction);
        out.write_i16_be(won_the_ball_timer);
        out.write_i16_be(goalkeeper_playing);
        out.write_i16_be(reset_controls);
    }

    fn decode(input: &mut ByteReader<'_>) -> Result<Self, PortableError> {
        Ok(Self {
            opponents_team: Pointer::decode(input)?,
            player_number: input.read_i16_be()?,
            player_coach_number: input.read_i16_be()?,
            is_pl_coach: input.read_i16_be()?,
            in_game_team: Pointer::decode(input)?,
            team_stats: Pointer::decode(input)?,
            team_number: input.read_i16_be()?,
            sprites_table: Pointer::decode(input)?,
            shot_chance_table: Pointer::decode(input)?,
            tactics: input.read_i16_be()?,
            update_player_index: input.read_i16_be()?,
            controlled_player: Pointer::decode(input)?,
            pass_to_player: Pointer::decode(input)?,
            player_has_ball: input.read_i16_be()?,
            allowed_directions: input.read_i16_be()?,
            current_allowed_direction: input.read_i16_be()?,
            direction: input.read_i16_be()?,
            quick_fire: input.read_i8()?,
            normal_fire: input.read_i8()?,
            fire_pressed: input.read_i8()?,
            fire_this_frame: input.read_i8()?,
            header_or_tackle: input.read_i16_be()?,
            fire_counter: input.read_i16_be()?,
            controlled_pl_direction: input.read_i16_be()?,
            shooting: input.read_i16_be()?,
            field_3_c: input.read_i8()?,
            pl_very_close_to_ball: input.read_i8()?,
            pl_close_to_ball: input.read_i8()?,
            pl_not_far_from_ball: input.read_i8()?,
            ball_less_equal4: input.read_i8()?,
            ball4_to8: input.read_i8()?,
            ball8_to12: input.read_i8()?,
            ball12_to17: input.read_i8()?,
            ball_above17: input.read_i8()?,
            prev_pl_very_close_to_ball: input.read_i8()?,
            field_46: input.read_i16_be()?,
            last_heading_tackling_player: Pointer::decode(input)?,
            goalkeeper_saved_comment_timer: input.read_i16_be()?,
            field_4_e: input.read_i16_be()?,
            goalkeeper_diving_right: input.read_i16_be()?,
            goalkeeper_diving_left: input.read_i16_be()?,
            ball_out_of_play_or_keeper: input.read_i16_be()?,
            goalie_playing_or_out: input.read_i16_be()?,
            passing_ball: input.read_i16_be()?,
            passing_to_player: input.read_i16_be()?,
            player_switch_timer: input.read_i16_be()?,
            ball_in_play: input.read_i16_be()?,
            ball_out_of_play: input.read_i16_be()?,
            ball_x: input.read_i16_be()?,
            ball_y: input.read_i16_be()?,
            pass_kick_timer: input.read_i16_be()?,
            passing_kicking_player: Pointer::decode(input)?,
            ball_control_turn_timer: input.read_i16_be()?,
            ball_can_be_controlled: input.read_i16_be()?,
            ball_controlling_player_direction: input.read_i16_be()?,
            field_72: input.read_i16_be()?,
            field_74: input.read_i16_be()?,
            spin_timer: input.read_i16_be()?,
            left_spin: input.read_i16_be()?,
            right_spin: input.read_i16_be()?,
            long_pass: input.read_i16_be()?,
            long_spin_pass: input.read_i16_be()?,
            pass_in_progress: input.read_i16_be()?,
            ai_timer: input.read_i16_be()?,
            field_84: input.read_i16_be()?,
            ai_after_touch_strength: input.read_i16_be()?,
            ai_ball_spin_direction: input.read_i16_be()?,
            won_the_ball_timer: input.read_i16_be()?,
            goalkeeper_playing: input.read_i16_be()?,
            reset_controls: input.read_i16_be()?,
        })
    }
}

impl Portable for TeamGame {
    fn encode(&self, out: &mut ByteWriter) {
        self.write(out, WordOrder::Big);
    }

    fn decode(input: &mut ByteReader<'_>) -> Result<Self, PortableError> {
        Ok(Self::read(input, WordOrder::Big)?)
    }
}

/// A goal of a scorer's (`GoalInfo`): its type (0 normal, 1 a penalty, 2 an own goal), its
/// time's four ASCII digits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct GoalInfo {
    /// `goalType`.
    pub goal_type: i16,
    /// `time`.
    pub time: [u8; GOAL_TIME_LEN],
}

/// A scorer of the result's panel (`ScorerInfo`, 66 bytes).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ScorerInfo {
    /// `shirtNum` (an own goal's 100 more).
    pub shirt_num: i16,
    /// `numSpritesTaken`.
    pub num_sprites_taken: i16,
    /// `numGoals`.
    pub num_goals: i16,
    /// `goals`.
    pub goals: [GoalInfo; SCORER_GOALS],
}

impl Portable for ScorerInfo {
    fn encode(&self, out: &mut ByteWriter) {
        let Self {
            shirt_num,
            num_sprites_taken,
            num_goals,
            goals,
        } = *self;
        write_words(out, &[shirt_num, num_sprites_taken, num_goals]);
        for GoalInfo { goal_type, time } in goals {
            out.write_i16_be(goal_type);
            out.write_bytes(&time);
        }
    }

    fn decode(input: &mut ByteReader<'_>) -> Result<Self, PortableError> {
        let [shirt_num, num_sprites_taken, num_goals] = read_words(input)?;
        let mut goals = [GoalInfo::default(); SCORER_GOALS];
        for goal in &mut goals {
            *goal = GoalInfo {
                goal_type: input.read_i16_be()?,
                time: input.read_array()?,
            };
        }
        Ok(Self {
            shirt_num,
            num_sprites_taken,
            num_goals,
            goals,
        })
    }
}

#[cfg(test)]
mod tests {
    use openswos_common::ReadError;

    use super::*;
    use crate::ids::FrameArray;

    /// A sprite's bytes in the portable layout.
    const SPRITE_LEN: usize = 110;

    /// A team's match info's bytes.
    const TEAM_INFO_LEN: usize = 144;

    /// A scorer's bytes.
    const SCORER_LEN: usize = 66;

    /// A team's game record's bytes.
    const TEAM_GAME_LEN: usize = 1018;

    fn encoded(record: &impl Portable) -> Vec<u8> {
        let mut out = ByteWriter::new();
        record.encode(&mut out);
        out.into_bytes()
    }

    fn decoded<T: Portable>(bytes: &[u8]) -> Result<T, PortableError> {
        let mut input = ByteReader::new(bytes);
        let record = T::decode(&mut input)?;
        input.finish()?;
        Ok(record)
    }

    fn sprite() -> Sprite {
        Sprite {
            team_number: 1,
            player_ordinal: 7,
            animation_table: Pointer::To(AnimTable::PlayerRunning),
            player_state: 0x81,
            player_down_timer: -3,
            frame_indices_table: Pointer::To(FrameRef {
                array: FrameArray::BallMovingFrameIndices,
                element: 2,
            }),
            x: Fixed::from_parts(300, 0x8000),
            delta_z: Fixed::from_raw(-1),
            field_3e: [1, 2, 3, 4, 5, 6],
            ball_distance: -70_000,
            on_screen: 1,
            sent_away: -1,
            ..Sprite::default()
        }
    }

    #[test]
    fn a_sprite_is_its_110_bytes_words_big_endian() {
        let bytes = encoded(&sprite());
        assert_eq!(bytes.len(), SPRITE_LEN);
        assert_eq!(&bytes[..4], [0, 1, 0, 7]);
        // The animation table's identity: the running table, index 18, in the high half.
        assert_eq!(&bytes[6..10], [0, 18, 0, 1]);
        assert_eq!(&bytes[12..14], [0x81, 0xFD]);
        assert_eq!(
            &bytes[26..30],
            [0, 0, 0, 0],
            "the words after the frame's table"
        );
        assert_eq!(&bytes[30..34], [0x01, 0x2C, 0x80, 0x00], "x");
        assert_eq!(&bytes[62..68], [1, 2, 3, 4, 5, 6]);
        assert_eq!(&bytes[108..110], [0xFF, 0xFF], "sentAway");
        assert_eq!(decoded::<Sprite>(&bytes), Ok(sprite()));
    }

    #[test]
    fn a_sprite_of_an_unknown_table_or_short_does_not_decode() {
        let mut bytes = encoded(&sprite());
        assert!(matches!(
            decoded::<Sprite>(&bytes[..SPRITE_LEN - 1]),
            Err(PortableError::Bytes(ReadError::UnexpectedEnd { .. }))
        ));
        bytes[6..10].copy_from_slice(&34u32.to_be_bytes());
        assert!(matches!(
            decoded::<Sprite>(&bytes),
            Err(PortableError::Unresolved { .. })
        ));
    }

    #[test]
    fn a_hud_sprite_s_display_fields_hash_as_0() {
        let hud = sprite().hashed_as_hud();
        assert_eq!((hud.x, hud.on_screen), (Fixed::default(), 0));
        assert_eq!(hud.y, sprite().y);
        assert_eq!(hud.sent_away, sprite().sent_away);
    }

    #[test]
    fn a_team_s_info_is_its_144_bytes() {
        let info = TeamInfo {
            opponents_team: Pointer::To(TeamSide::Bottom),
            in_game_team: Pointer::To(TeamSide::Top),
            team_stats: Pointer::To(TeamSide::Top),
            sprites_table: Pointer::To(SpritesTableSlot(11)),
            shot_chance_table: Pointer::To(ShotChance::Goalie(3)),
            controlled_player: Pointer::To(SpriteId::Team1Player9),
            quick_fire: 1,
            normal_fire: -1,
            fire_this_frame: 1,
            pl_very_close_to_ball: -2,
            prev_pl_very_close_to_ball: -2,
            goalkeeper_saved_comment_timer: 3,
            pass_kick_timer: 3,
            passing_kicking_player: Pointer::Sentinel,
            ball_control_turn_timer: -4,
            reset_controls: -4,
            ..TeamInfo::default()
        };
        let bytes = encoded(&info);
        assert_eq!(bytes.len(), TEAM_INFO_LEN);
        assert_eq!(&bytes[..4], (1u32 << 16).wrapping_add(1).to_be_bytes());
        assert_eq!(&bytes[20..24], 12u32.to_be_bytes(), "the bottom team's 11");
        assert_eq!(decoded::<TeamInfo>(&bytes), Ok(info));
    }

    #[test]
    fn a_scorer_is_its_66_bytes() {
        let mut scorer = ScorerInfo {
            shirt_num: 109,
            num_goals: 2,
            ..ScorerInfo::default()
        };
        scorer.goals[9] = GoalInfo {
            goal_type: 2,
            time: *b"0901",
        };
        let bytes = encoded(&scorer);
        assert_eq!(bytes.len(), SCORER_LEN);
        assert_eq!(&bytes[60..66], [0, 2, b'0', b'9', b'0', b'1']);
        assert_eq!(decoded::<ScorerInfo>(&bytes), Ok(scorer));
    }

    #[test]
    fn a_team_s_game_record_is_its_1018_bytes_words_big_endian() {
        let mut bytes = vec![0u8; TEAM_GAME_LEN];
        bytes[20..22].copy_from_slice(&[0x01, 0x02]);
        bytes[40] = 0xFE;
        let team = decoded::<TeamGame>(&bytes).expect("a record");
        assert_eq!((team.marked_player, team.num_own_goals), (0x0102, -2));
        assert_eq!(encoded(&team), bytes);
    }
}
