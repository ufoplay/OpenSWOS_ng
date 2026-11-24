//! The match state's records (upstream include/game_types.h), each with its portable layout
//! (src/sim_state.c `k_spriteFields`, `k_teamInfoFields`, `k_teamGameFields`, `k_scorerFields`):
//! a sprite, a team's match info, its game record (the highlights' [`TeamGame`], its words
//! big-endian), a scorer.

use openswos_common::{ByteReader, ByteWriter};
use openswos_hil_resource::{TeamGame, WordOrder};
use openswos_math::Fixed;

use super::ids::AnimTable;
use super::portable::{
    FrameRef, Pointer, Portable, PortableError, ShotChance, SpritesTableSlot, TeamSide,
};
use super::sprites::SpriteId;

/// A sprite's six bytes at offset 0x3E (`field_3E`).
pub const SPRITE_BYTES_3E: usize = 6;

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
    pub tackle_state: i16,
    /// `heading`.
    pub heading: i16,
    /// `destReachedState`.
    pub dest_reached_state: i16,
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
    pub fn hashed_as_hud(&self) -> Self {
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
                tackle_state,
                heading,
                dest_reached_state,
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
            tackle_state,
            heading,
            dest_reached_state,
            cards,
            injury_level,
            tackling_timer,
            sent_away,
        })
    }
}

/// A team's bytes at offsets 0x3C to 0x45 (`field_3C` .. `prevPlVeryCloseToBall`).
pub const TEAM_INFO_DISTANCES: usize = 10;

/// A team's fire bytes (`quickFire` .. `fireThisFrame`).
pub const TEAM_INFO_FIRE: usize = 4;

/// A team's words from `goalkeeperSavedCommentTimer` to `passKickTimer`.
pub const TEAM_INFO_PLAY: usize = 14;

/// A team's words from `ballControlTurnTimer` to `resetControls`.
pub const TEAM_INFO_CONTROL: usize = 18;

/// A team's match info (`TeamGeneralInfo`, 144 bytes in the portable layout). Its fields
/// stay grouped as the layout runs them until the engine's units name them.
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
    /// `quickFire`, `normalFire`, `firePressed`, `fireThisFrame`.
    pub fire: [i8; TEAM_INFO_FIRE],
    /// `headerOrTackle`.
    pub header_or_tackle: i16,
    /// `fireCounter`.
    pub fire_counter: i16,
    /// `controlledPlDirection`.
    pub controlled_pl_direction: i16,
    /// `shooting`.
    pub shooting: i16,
    /// `field_3C`, `plVeryCloseToBall` .. `ballAbove17`, `prevPlVeryCloseToBall`.
    pub distances: [i8; TEAM_INFO_DISTANCES],
    /// `field_46`.
    pub field_46: i16,
    /// `lastHeadingTacklingPlayer`.
    pub last_heading_tackling_player: Pointer<SpriteId>,
    /// `goalkeeperSavedCommentTimer` .. `passKickTimer`.
    pub play: [i16; TEAM_INFO_PLAY],
    /// `passingKickingPlayer`.
    pub passing_kicking_player: Pointer<SpriteId>,
    /// `ballControlTurnTimer` .. `resetControls`.
    pub control: [i16; TEAM_INFO_CONTROL],
}

/// Writes bytes of signed values.
fn write_signed(out: &mut ByteWriter, values: &[i8]) {
    for &value in values {
        out.write_i8(value);
    }
}

/// Reads `N` signed bytes.
fn read_signed<const N: usize>(input: &mut ByteReader<'_>) -> Result<[i8; N], PortableError> {
    let mut values = [0; N];
    for value in &mut values {
        *value = input.read_i8()?;
    }
    Ok(values)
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
            fire,
            header_or_tackle,
            fire_counter,
            controlled_pl_direction,
            shooting,
            distances,
            field_46,
            last_heading_tackling_player,
            play,
            passing_kicking_player,
            control,
        } = *self;
        opponents_team.encode(out);
        write_words(out, &[player_number, player_coach_number, is_pl_coach]);
        in_game_team.encode(out);
        team_stats.encode(out);
        write_words(out, &[team_number]);
        sprites_table.encode(out);
        shot_chance_table.encode(out);
        write_words(out, &[tactics, update_player_index]);
        controlled_player.encode(out);
        pass_to_player.encode(out);
        write_words(
            out,
            &[
                player_has_ball,
                allowed_directions,
                current_allowed_direction,
                direction,
            ],
        );
        write_signed(out, &fire);
        write_words(
            out,
            &[
                header_or_tackle,
                fire_counter,
                controlled_pl_direction,
                shooting,
            ],
        );
        write_signed(out, &distances);
        write_words(out, &[field_46]);
        last_heading_tackling_player.encode(out);
        write_words(out, &play);
        passing_kicking_player.encode(out);
        write_words(out, &control);
    }

    fn decode(input: &mut ByteReader<'_>) -> Result<Self, PortableError> {
        let opponents_team = Pointer::decode(input)?;
        let [player_number, player_coach_number, is_pl_coach] = read_words(input)?;
        let in_game_team = Pointer::decode(input)?;
        let team_stats = Pointer::decode(input)?;
        let [team_number] = read_words(input)?;
        let sprites_table = Pointer::decode(input)?;
        let shot_chance_table = Pointer::decode(input)?;
        let [tactics, update_player_index] = read_words(input)?;
        let controlled_player = Pointer::decode(input)?;
        let pass_to_player = Pointer::decode(input)?;
        let [
            player_has_ball,
            allowed_directions,
            current_allowed_direction,
            direction,
        ] = read_words(input)?;
        let fire = read_signed(input)?;
        let [
            header_or_tackle,
            fire_counter,
            controlled_pl_direction,
            shooting,
        ] = read_words(input)?;
        let distances = read_signed(input)?;
        let [field_46] = read_words(input)?;
        let last_heading_tackling_player = Pointer::decode(input)?;
        let play = read_words(input)?;
        let passing_kicking_player = Pointer::decode(input)?;
        let control = read_words(input)?;
        Ok(Self {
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
            fire,
            header_or_tackle,
            fire_counter,
            controlled_pl_direction,
            shooting,
            distances,
            field_46,
            last_heading_tackling_player,
            play,
            passing_kicking_player,
            control,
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
    use crate::match_engine::ids::FrameArray;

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
            fire: [1, -1, 0, 1],
            distances: [-2; TEAM_INFO_DISTANCES],
            play: [3; TEAM_INFO_PLAY],
            passing_kicking_player: Pointer::Sentinel,
            control: [-4; TEAM_INFO_CONTROL],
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
