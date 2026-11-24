//! The headers (upstream src/headers.c): a jumping header attempted and hit (flying, lob or
//! straight by the controls' turn), its hit animation set in the air, a static header attempted,
//! aimed and hit; the ball sped by the header's skill. A gameplay mod's header event
//! (`ModMatch_Header`) is the mods'.

use openswos_game_style::{GameStyle, Release};
use openswos_math::Fixed;
use thiserror::Error;

use super::ball_physics::{player_record, reset_both_team_spin_timers};
use super::ball_possession::BallDestTable;
use super::game_types::PlayerState;
use super::ids::AnimTable;
use super::player_anim::{
    AnimError, set_player_animation_table, set_player_animation_table_and_picture,
};
use super::portable::{Pointer, TeamSide};
use super::records::TeamInfo;
use super::sound::{DosEvent, dos_event, play_kick_sample};
use super::sprites::SpriteId;
use super::state::MatchState;

/// A jumping header's lift given the ball (`_kBallJumpHeaderDeltaZ`).
const JUMP_HEADER_DELTA_Z: i32 = 0xA000;

/// A flying header's lift (`_kHeaderLowJumpHeight`).
const FLYING_DELTA_Z: i32 = 0x2_0000;

/// A lob header's lift (`_kHeaderHighJumpHeight`).
const LOB_DELTA_Z: i32 = 0x2_4000;

/// The shift of a speed's quarter: a flying header's loss, a header's gain.
const QUARTER: u32 = 2;

/// The shift of a speed's sixteenth: a lob header's loss.
const SIXTEENTH: u32 = 4;

/// The frames of a jumping header within which its hit animation may still be set.
const HIT_FRAMES: u16 = 2;

/// A jumping header's down timer at which its hit animation is set in the air.
const HIT_DOWN_TIMER: u8 = 40;

/// The tick's bit that sets it (`btst #1`).
const HIT_TICK_BIT: u16 = 0x02;

/// A static header's down timer up to which it aims.
const AIM_DOWN_TIMER: u8 = 18;

/// The direction bits a turn is measured in.
const DIRECTION_MASK: i16 = 7;

/// A turn of half the compass.
const HALF_TURN: i16 = 4;

/// The ball's speed off a static header (`_kStaticHeaderBaseBallSpeed`).
const STATIC_HEADER_BALL_SPEED: i16 = 0x0700;

/// A static header's player speed (`_kStaticHeaderPlayerSpeed`).
const STATIC_HEADER_SPEED: i16 = 0x0100;

/// A jumping header's player speed (`_kJumpHeaderSpeed`).
const JUMP_HEADER_SPEED: i16 = 0x0800;

/// How long a static header lasts.
const STATIC_HEADER_DOWN: i8 = 20;

/// What a header's skill adds to the ball's speed (`_kPlayerHeaderSpeedIncrease`).
const SKILL_SPEED: [i16; 8] = [-336, -288, -240, -192, -144, -96, -48, 0];

/// Why a header cannot be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum HeaderError {
    /// A direction or a heading skill is past its table.
    #[error("{0} is past its table")]
    PastTable(i16),
    /// The header's player has no record.
    #[error("the header's player has no record")]
    NoRecord,
    /// An animation cannot be set.
    #[error(transparent)]
    Anim(#[from] AnimError),
}

/// The match info of `team`, to change.
fn info_mut(state: &mut MatchState, team: TeamSide) -> &mut TeamInfo {
    match team {
        TeamSide::Top => &mut state.teams.top_team_data,
        TeamSide::Bottom => &mut state.teams.bottom_team_data,
    }
}

/// The match info of `team`.
fn info(state: &MatchState, team: TeamSide) -> &TeamInfo {
    match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    }
}

/// The destination of direction `direction` from `(x, y)`.
fn towards((x, y): (i16, i16), direction: i16) -> Result<(i16, i16), HeaderError> {
    let (dx, dy) = usize::try_from(direction)
        .ok()
        .and_then(|index| BallDestTable::Default.deltas().get(index).copied())
        .ok_or(HeaderError::PastTable(direction))?;
    Ok((x.wrapping_add(dx), y.wrapping_add(dy)))
}

/// What `player`'s heading skill adds to the ball's speed.
fn skill_speed(state: &MatchState, player: SpriteId, team: TeamSide) -> Result<i16, HeaderError> {
    let (record, place) = player_record(state, player, team).map_err(|_| HeaderError::NoRecord)?;
    let game = match record {
        TeamSide::Top => &state.teams.top_team_in_game,
        TeamSide::Bottom => &state.teams.bottom_team_in_game,
    };
    let skill = game.players[place].heading;
    usize::try_from(skill)
        .ok()
        .and_then(|skill| SKILL_SPEED.get(skill))
        .copied()
        .ok_or(HeaderError::PastTable(i16::from(skill)))
}

/// A speed less its fraction of `shift`.
fn less(speed: i16, shift: u32) -> i16 {
    let speed = speed.cast_unsigned();
    speed.wrapping_sub(speed >> shift).cast_signed()
}

/// The jumping header's hit animation set on `player` while within its first frames (upstream
/// `setPlayerJumpHeaderHitAnimationTable`).
fn hit_in_the_air(state: &mut MatchState, player: SpriteId) -> Result<(), HeaderError> {
    if state.sprites[player].frame_switch_counter.cast_unsigned() > HIT_FRAMES {
        return Ok(());
    }
    set_player_animation_table_and_picture(state, AnimTable::JumpHeaderHit, player)?;
    Ok(())
}

/// A flying header (upstream `doFlyingHeader`): low, a quarter slower, the hit in the air.
fn flying_header(state: &mut MatchState, player: SpriteId) -> Result<(), HeaderError> {
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.delta_z = Fixed::from_raw(FLYING_DELTA_Z);
    ball.speed = less(ball.speed, QUARTER);
    hit_in_the_air(state, player)
}

/// A lob header (upstream `doLobHeader`): high, a sixteenth slower, the hit in the air.
fn lob_header(state: &mut MatchState, player: SpriteId) -> Result<(), HeaderError> {
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.delta_z = Fixed::from_raw(LOB_DELTA_Z);
    ball.speed = less(ball.speed, SIXTEENTH);
    hit_in_the_air(state, player)
}

/// A jumping header's hit animation set in the air (upstream `SetJumpHeaderHitAnimTable`): not
/// set yet, not headed yet, at its down timer's moment, within its first frames, on the tick's
/// bit; the player halved.
///
/// # Errors
///
/// [`HeaderError::Anim`] when the hit has no frames.
pub fn set_jump_header_hit_anim_table(
    state: &mut MatchState,
    player: SpriteId,
) -> Result<(), HeaderError> {
    let sprite = &state.sprites[player];
    if sprite.animation_table == Pointer::To(AnimTable::JumpHeaderHit)
        || sprite.heading != 0
        || sprite.player_down_timer.cast_unsigned() != HIT_DOWN_TIMER
        || sprite.frame_switch_counter.cast_unsigned() > HIT_FRAMES
        || state.clock.current_game_tick & HIT_TICK_BIT == 0
    {
        return Ok(());
    }
    set_player_animation_table_and_picture(state, AnimTable::JumpHeaderHit, player)?;
    let sprite = &mut state.sprites[player];
    sprite.speed = (sprite.speed.cast_unsigned() >> 1).cast_signed();
    Ok(())
}

/// A jumping header hit by `player` of `team` (upstream `PlayerHittingJumpHeader`): the ball
/// lifted at a quarter more than his speed; by the controls' turn from his direction a straight
/// header, a flying one or a lob, an eighth either way (no controls: a flying header ahead);
/// the ball sent that way, sped by his heading skill; he halved, headed; a kick's sample.
///
/// # Errors
///
/// [`HeaderError`] when his record or skill is not upstream's, or the hit has no frames.
pub fn player_hitting_jump_header(
    state: &mut MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), HeaderError> {
    let bonus = skill_speed(state, player, team)?;
    info_mut(state, team).pass_in_progress = 0;
    let allowed = info(state, team).current_allowed_direction;
    let facing = state.sprites[player].direction;
    let held = if allowed < 0 { facing } else { allowed };
    let speed = state.sprites[player].speed.cast_unsigned();
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.delta_z = Fixed::from_raw(JUMP_HEADER_DELTA_Z);
    ball.speed = speed.wrapping_add(speed >> QUARTER).cast_signed();
    /// An eighth's turn of the header.
    #[derive(Clone, Copy)]
    enum Turn {
        Keep,
        Up,
        Down,
    }
    let turn = if allowed < 0 {
        flying_header(state, player)?;
        Turn::Keep
    } else {
        match facing.wrapping_sub(held) & DIRECTION_MASK {
            0 => Turn::Keep,
            1 => Turn::Down,
            2 => {
                flying_header(state, player)?;
                Turn::Down
            }
            3 => {
                lob_header(state, player)?;
                Turn::Down
            }
            4 => {
                lob_header(state, player)?;
                Turn::Keep
            }
            5 => {
                lob_header(state, player)?;
                Turn::Up
            }
            6 => {
                flying_header(state, player)?;
                Turn::Up
            }
            _ => Turn::Up,
        }
    };
    let facing = state.sprites[player].direction;
    let direction = match turn {
        Turn::Keep => facing,
        Turn::Up => facing.wrapping_add(1),
        Turn::Down => facing.wrapping_sub(1),
    } & DIRECTION_MASK;
    info_mut(state, team).controlled_pl_direction = direction;
    let ball = &state.sprites[SpriteId::Ball];
    let (dest_x, dest_y) = towards((ball.x.whole(), ball.y.whole()), direction)?;
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.dest_x = dest_x;
    ball.dest_y = dest_y;
    ball.speed = ball.speed.wrapping_add(bonus);
    let sprite = &mut state.sprites[player];
    sprite.speed = (sprite.speed.cast_unsigned() >> 1).cast_signed();
    sprite.heading = 1;
    let human = info(state, team).player_number != 0;
    dos_event(state, DosEvent::Header, human);
    play_kick_sample(state);
    reset_both_team_spin_timers(state);
    Ok(())
}

/// A static header aimed by `player` of `team` (upstream `SetStaticHeaderDirection`): while the
/// controls are held and its aim's moment has come in its attempt, his direction turned an
/// eighth towards them (not a half turn); the Amiga's then aims, the DOS release's keeps its
/// attempt.
///
/// # Errors
///
/// [`HeaderError::Anim`] when the aim has no frames.
pub fn set_static_header_direction(
    state: &mut MatchState,
    style: &dyn GameStyle,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), HeaderError> {
    let allowed = info(state, team).current_allowed_direction;
    let sprite = &mut state.sprites[player];
    if allowed < 0
        || sprite.player_down_timer.cast_unsigned() > AIM_DOWN_TIMER
        || sprite.animation_table != Pointer::To(AnimTable::StaticHeaderAttempt)
    {
        return Ok(());
    }
    let turn = allowed.wrapping_sub(sprite.direction);
    if turn != 0 && turn & DIRECTION_MASK != HALF_TURN {
        let step = if turn & DIRECTION_MASK < HALF_TURN {
            1
        } else {
            -1
        };
        sprite.direction = sprite.direction.wrapping_add(step) & DIRECTION_MASK;
    }
    match style.release() {
        Release::Amiga => {
            set_player_animation_table_and_picture(state, AnimTable::StaticHeaderAim, player)?;
        }
        Release::Dos => {}
    }
    Ok(())
}

/// A static header hit by `player` of `team` (upstream `PlayerHittingStaticHeader`): unless
/// already hitting, his direction turned up to two eighths towards the controls; the hit
/// animated; the ball sent the controls' way (else his) at the static header's speed sped by
/// his skill, its lift turned and halved; he headed; a kick's sample.
///
/// # Errors
///
/// [`HeaderError`] when his record, skill or the direction is not upstream's, or the hit has no
/// frames.
pub fn player_hitting_static_header(
    state: &mut MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), HeaderError> {
    let bonus = skill_speed(state, player, team)?;
    info_mut(state, team).pass_in_progress = 0;
    let allowed = info(state, team).current_allowed_direction;
    let sprite = &mut state.sprites[player];
    if sprite.animation_table != Pointer::To(AnimTable::StaticHeaderHit) {
        let turn = allowed.wrapping_sub(sprite.direction);
        if turn != 0 && turn & DIRECTION_MASK != HALF_TURN {
            let step: i16 = if turn & DIRECTION_MASK < HALF_TURN {
                1
            } else {
                -1
            };
            sprite.direction = sprite.direction.wrapping_add(step) & DIRECTION_MASK;
            if sprite.direction != allowed {
                sprite.direction = sprite.direction.wrapping_add(step);
            }
            sprite.direction &= DIRECTION_MASK;
        }
    }
    set_player_animation_table_and_picture(state, AnimTable::StaticHeaderHit, player)?;
    let shot = if allowed < 0 {
        state.sprites[player].direction
    } else {
        allowed
    };
    info_mut(state, team).controlled_pl_direction = shot;
    let ball = &state.sprites[SpriteId::Ball];
    let (dest_x, dest_y) = towards((ball.x.whole(), ball.y.whole()), shot)?;
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.dest_x = dest_x;
    ball.dest_y = dest_y;
    ball.speed = STATIC_HEADER_BALL_SPEED.wrapping_add(bonus);
    ball.delta_z = Fixed::from_raw(ball.delta_z.raw().wrapping_neg() >> 1);
    state.sprites[player].heading = 1;
    let human = info(state, team).player_number != 0;
    dos_event(state, DosEvent::Header, human);
    play_kick_sample(state);
    reset_both_team_spin_timers(state);
    Ok(())
}

/// `player` set facing `direction` for an animation, set back when it has no frames.
fn facing_for(
    state: &mut MatchState,
    player: SpriteId,
    direction: i16,
    table: AnimTable,
) -> Result<(), HeaderError> {
    let before = state.sprites[player].direction;
    state.sprites[player].direction = direction;
    set_player_animation_table(state, table, player).map_err(|error| {
        state.sprites[player].direction = before;
        HeaderError::Anim(error)
    })
}

/// A static header attempted by `player` facing `direction` (upstream `AttemptStaticHeader`):
/// not headed yet, at the static header's speed towards that way, its attempt animated, down a
/// while.
///
/// # Errors
///
/// [`HeaderError`] when the direction is none of the 8 or the attempt has no frames (nothing
/// changed).
pub fn attempt_static_header(
    state: &mut MatchState,
    player: SpriteId,
    direction: u16,
) -> Result<(), HeaderError> {
    let direction = direction.cast_signed();
    let sprite = &state.sprites[player];
    let dest = towards((sprite.x.whole(), sprite.y.whole()), direction)?;
    facing_for(state, player, direction, AnimTable::StaticHeaderAttempt)?;
    let sprite = &mut state.sprites[player];
    sprite.heading = 0;
    (sprite.dest_x, sprite.dest_y) = dest;
    sprite.speed = STATIC_HEADER_SPEED;
    sprite.player_state = u8::from(PlayerState::StaticHeading);
    sprite.player_down_timer = STATIC_HEADER_DOWN;
    Ok(())
}

/// A jumping header attempted by `player` facing `direction` (upstream
/// `PlayerAttemptingJumpHeader`): not headed yet, its attempt animated, down for the style's
/// while, at the jumping header's speed towards that way.
///
/// # Errors
///
/// As [`attempt_static_header`].
pub fn player_attempting_jump_header(
    state: &mut MatchState,
    style: &dyn GameStyle,
    direction: u16,
    player: SpriteId,
) -> Result<(), HeaderError> {
    let direction = direction.cast_signed();
    let sprite = &state.sprites[player];
    let dest = towards((sprite.x.whole(), sprite.y.whole()), direction)?;
    facing_for(state, player, direction, AnimTable::JumpHeaderAttempt)?;
    let [down, _] = style.timers().player_down_timer.to_le_bytes();
    let sprite = &mut state.sprites[player];
    sprite.heading = 0;
    sprite.player_down_timer = down.cast_signed();
    sprite.player_state = u8::from(PlayerState::JumpHeading);
    (sprite.dest_x, sprite.dest_y) = dest;
    sprite.speed = JUMP_HEADER_SPEED;
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_game_style::{Amiga50Hz, Dos70Hz};

    use super::*;

    /// A state of the top team's fifth player facing `direction`, the controls held `allowed`.
    fn heading_player(direction: i16, allowed: i16) -> MatchState {
        let mut state = MatchState::default();
        let team = &mut state.teams.top_team_data;
        team.in_game_team = Pointer::To(TeamSide::Top);
        team.current_allowed_direction = allowed;
        state.teams.top_team_in_game.players[4].heading = 7;
        let sprite = &mut state.sprites[SpriteId::Team1Player5];
        sprite.team_number = 1;
        sprite.player_ordinal = 5;
        sprite.direction = direction;
        sprite.speed = 0x400;
        state
    }

    #[test]
    fn a_jumping_header_turned_back_is_a_lob() {
        let mut state = heading_player(0, 4);
        assert_eq!(
            player_hitting_jump_header(&mut state, SpriteId::Team1Player5, TeamSide::Top),
            Ok(())
        );
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!(ball.delta_z, Fixed::from_raw(LOB_DELTA_Z));
        assert_eq!(
            ball.speed,
            less(0x500, SIXTEENTH),
            "a quarter more, a sixteenth less, skill 7"
        );
        assert_eq!((ball.dest_x, ball.dest_y), (0, -1000));
        assert_eq!(state.sprites[SpriteId::Team1Player5].heading, 1);
    }

    #[test]
    fn a_static_header_aims_on_the_amiga_only() {
        for (style, aimed) in [(&Amiga50Hz as &dyn GameStyle, true), (&Dos70Hz, false)] {
            let mut state = heading_player(0, 2);
            let sprite = &mut state.sprites[SpriteId::Team1Player5];
            sprite.animation_table = Pointer::To(AnimTable::StaticHeaderAttempt);
            sprite.player_down_timer = 18;
            assert_eq!(
                set_static_header_direction(
                    &mut state,
                    style,
                    SpriteId::Team1Player5,
                    TeamSide::Top
                ),
                Ok(())
            );
            let sprite = &state.sprites[SpriteId::Team1Player5];
            assert_eq!(sprite.direction, 1, "an eighth towards the controls");
            assert_eq!(
                sprite.animation_table == Pointer::To(AnimTable::StaticHeaderAim),
                aimed
            );
        }
    }

    #[test]
    fn a_header_attempted_faces_its_way() {
        let mut state = heading_player(0, -1);
        assert_eq!(
            attempt_static_header(&mut state, SpriteId::Team1Player5, 2),
            Ok(())
        );
        let sprite = &state.sprites[SpriteId::Team1Player5];
        assert_eq!(
            (sprite.direction, sprite.dest_x, sprite.speed),
            (2, 1000, STATIC_HEADER_SPEED)
        );
        assert_eq!(
            player_attempting_jump_header(&mut state, &Dos70Hz, 8, SpriteId::Team1Player5),
            Err(HeaderError::PastTable(8))
        );
        assert_eq!(
            player_attempting_jump_header(&mut state, &Dos70Hz, 4, SpriteId::Team1Player5),
            Ok(())
        );
        assert_eq!(state.sprites[SpriteId::Team1Player5].player_down_timer, 55);
    }
}
