//! The players' animation and movement (upstream src/player_anim.c): an animation table set, a
//! frame advanced through its frame-index words (their commands: back to the start, hold, jump,
//! a new delay; a goal's celebration), a player moved towards his destination and stood still
//! once there, both teams' players each frame.

use openswos_math::Fixed;
use thiserror::Error;

use super::display::sprite_anim_visible;
use super::game_types::{PlayState, PlayerState};
use super::ids::AnimTable;
use super::portable::{FrameRef, Pointer};
use super::sprites::{SpriteId, TEAM_PLAYERS};
use super::state::MatchState;

/// A frame-index word that sends the animation back to its first frame (`-999`).
const RESTART: i16 = -999;

/// A word that holds the animation on the frame before (`-101`).
const HOLD: i16 = -101;

/// The words up to which a word is a jump by itself plus 100 (`<= -100`).
const JUMP_FROM: i16 = -100;

/// The celebration's pictures after a player's own (`+24`).
const CELEBRATION: i16 = 24;

/// The tick's bits a scorer celebrates by (`& 0x7F`), on up to the 100th.
const SCORER_TICKS: u16 = 0x7F;

/// See [`SCORER_TICKS`]: the last tick he celebrates on.
const SCORER_CELEBRATES_TO: u16 = 100;

/// The tick's bits his team-mates celebrate by, staggered by their ordinals (`& 63`).
const TEAM_MATE_TICKS: u16 = 63;

/// See [`TEAM_MATE_TICKS`]: the last tick they celebrate on.
const TEAM_MATE_CELEBRATES_TO: u16 = 31;

/// The shift of a team-mate's ordinal in his stagger (`<< 2`).
const STAGGER_SHIFT: u32 = 2;

/// The directions a player celebrates facing: up and down the pitch.
const CELEBRATING_DIRECTIONS: [u16; 2] = [0, 4];

/// The goalkeeper's ordinal.
const GOALKEEPER_ORDINAL: u16 = 1;

/// An animation table's slots per team or goalkeeper: one a direction.
const SLOT_SHIFT: u32 = 3;

/// The goalkeepers' slots after the two teams'.
const GOALKEEPER_SLOTS: u16 = 2;

/// The slot's bits upstream keeps: it passes it as a word's byte offset (`<< 2`, then `>> 2`).
const SLOT_MASK: u16 = u16::MAX >> 2;

/// A frame index or counter before the first frame (`0xFFFF`).
const BEFORE_FIRST_FRAME: i16 = -1;

/// `_breakCameraMode` while the players walk to their places in a break.
const WALKING_TO_PLACES: u16 = 3;

/// A player's arrival at his place in a break: on his way, arrived.
const ON_HIS_WAY: i16 = 2;

/// See [`ON_HIS_WAY`].
const ARRIVED: i16 = 3;

/// Why a player cannot be animated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AnimError {
    /// The animation table has no frames for the player's team and direction (upstream halts
    /// or reads past it).
    #[error("the animation table has no frames for slot {0}")]
    NoFrames(u16),
    /// The player's frame index reads past his frame-index words, or he has none.
    #[error("frame index {0} is past the frame-index words")]
    FramePastWords(i16),
    /// The frame-index words loop without a picture (upstream never returns).
    #[error("the frame-index words loop without a picture")]
    FrameLoop,
}

/// The slot of an animation table for `player`'s team, goalkeeper or not, and direction
/// (upstream `computeAnimSlot`). Faithful to the original: its top two bits are lost to the
/// byte offset it is passed as.
fn slot(state: &MatchState, player: SpriteId) -> u16 {
    let sprite = &state.sprites[player];
    let mut slot = sprite.team_number.cast_unsigned().wrapping_sub(1);
    if sprite.player_ordinal.cast_unsigned() == GOALKEEPER_ORDINAL {
        slot = slot.wrapping_add(GOALKEEPER_SLOTS);
    }
    slot.wrapping_shl(SLOT_SHIFT)
        .wrapping_add(sprite.direction.cast_unsigned())
        & SLOT_MASK
}

/// `table`'s delay and frame-index words for `player`.
fn frames(
    state: &MatchState,
    table: AnimTable,
    player: SpriteId,
) -> Result<(i16, FrameRef), AnimError> {
    let slot = slot(state, player);
    let (delay, arrays) = table.data();
    let array = arrays
        .get(usize::from(slot))
        .copied()
        .flatten()
        .ok_or(AnimError::NoFrames(slot))?;
    Ok((delay, FrameRef { array, element: 0 }))
}

/// The word at frame `index` of `frames`.
pub(crate) fn word(frames: Pointer<FrameRef>, index: i16) -> Result<i16, AnimError> {
    let Pointer::To(FrameRef { array, element }) = frames else {
        return Err(AnimError::FramePastWords(index));
    };
    i32::from(element)
        .checked_add(i32::from(index))
        .and_then(|at| usize::try_from(at).ok())
        .and_then(|at| array.words().get(at))
        .copied()
        .ok_or(AnimError::FramePastWords(index))
}

/// `table` set as `player`'s animation, from before its first frame (upstream
/// `SetPlayerAnimationTable`).
///
/// # Errors
///
/// [`AnimError::NoFrames`] when the table has none for his team and direction (nothing
/// changed).
pub fn set_player_animation_table(
    state: &mut MatchState,
    table: AnimTable,
    player: SpriteId,
) -> Result<(), AnimError> {
    let (delay, frames) = frames(state, table, player)?;
    let sprite = &mut state.sprites[player];
    sprite.animation_table = Pointer::To(table);
    sprite.frame_delay = delay;
    sprite.frame_indices_table = Pointer::To(frames);
    sprite.frame_switch_counter = BEFORE_FIRST_FRAME;
    sprite.frame_index = BEFORE_FIRST_FRAME;
    sprite.cycle_frames_timer = 1;
    sprite.starting_direction = sprite.direction;
    Ok(())
}

/// `table` set as `player`'s animation at his frame, its picture shown when the frame is one
/// (upstream `SetPlayerAnimationTableAndPictureIndex`).
///
/// # Errors
///
/// [`AnimError`] when the table has no frames for his team and direction, or his frame index is
/// past them (nothing changed).
pub fn set_player_animation_table_and_picture(
    state: &mut MatchState,
    table: AnimTable,
    player: SpriteId,
) -> Result<(), AnimError> {
    let (delay, frames) = frames(state, table, player)?;
    let sprite = &mut state.sprites[player];
    let word = word(Pointer::To(frames), sprite.frame_index)?;
    sprite.animation_table = Pointer::To(table);
    sprite.frame_delay = delay;
    sprite.frame_indices_table = Pointer::To(frames);
    sprite.starting_direction = sprite.direction;
    if word >= 0 {
        sprite.image_index = word.wrapping_add(sprite.frame_offset);
    }
    Ok(())
}

/// Whether `player` celebrates a goal this frame: a goal scored, he in his normal state facing up
/// or down the pitch, of the scoring team and not its goalkeeper; the scorer most of each 128
/// ticks, his team-mates half of each 64, staggered by ordinal.
fn celebrates(state: &MatchState, player: SpriteId) -> bool {
    let sprite = &state.sprites[player];
    let tick = state.clock.current_game_tick;
    if state.flow.goal_scored == 0
        || PlayerState::try_from(sprite.player_state) != Ok(PlayerState::Normal)
        || !CELEBRATING_DIRECTIONS.contains(&sprite.direction.cast_unsigned())
        || state.ball.last_team_scored_number != sprite.team_number.cast_unsigned()
        || sprite.player_ordinal.cast_unsigned() == GOALKEEPER_ORDINAL
    {
        return false;
    }
    if state.ball.last_player_scored == Pointer::To(player) {
        tick & SCORER_TICKS <= SCORER_CELEBRATES_TO
    } else {
        let stagger = sprite
            .player_ordinal
            .cast_unsigned()
            .wrapping_shl(STAGGER_SHIFT)
            .wrapping_add(tick);
        stagger & TEAM_MATE_TICKS <= TEAM_MATE_CELEBRATES_TO
    }
}

/// `player`'s next frame, while he is on the pitch or animated (upstream `setNextPlayerFrame`):
/// each time his frame's delay runs out, the next picture of his frame-index words (+24 while
/// he celebrates), its commands followed.
fn set_next_player_frame(state: &mut MatchState, player: SpriteId) -> Result<(), AnimError> {
    let sprite = &state.sprites[player];
    if sprite.on_screen == 0 && !sprite_anim_visible(state, player) {
        return Ok(());
    }
    let timer = sprite.cycle_frames_timer.wrapping_sub(1);
    if timer != 0 {
        state.sprites[player].cycle_frames_timer = timer;
        return Ok(());
    }
    let frames = sprite.frame_indices_table;
    let words = match frames {
        Pointer::To(FrameRef { array, .. }) => array.words().len(),
        Pointer::Null | Pointer::Sentinel => 0,
    };
    let (mut index, mut delay, mut timer) = (
        sprite.frame_index.wrapping_add(1),
        sprite.frame_delay,
        sprite.frame_delay,
    );
    // Upstream loops forever on words that never reach a picture; each word read at most
    // twice is a loop.
    for _ in 0..=2 * words {
        let word = word(frames, index)?;
        if word >= 0 {
            let mut picture = word.wrapping_add(sprite.frame_offset);
            if celebrates(state, player) {
                picture = picture.wrapping_add(CELEBRATION);
            }
            let sprite = &mut state.sprites[player];
            sprite.frame_index = index;
            sprite.frame_delay = delay;
            sprite.cycle_frames_timer = timer;
            sprite.frame_switch_counter = sprite.frame_switch_counter.wrapping_add(1);
            sprite.image_index = picture;
            return Ok(());
        }
        match word {
            RESTART => index = 0,
            HOLD => {
                let sprite = &mut state.sprites[player];
                sprite.frame_index = index.wrapping_sub(1);
                sprite.frame_delay = delay;
                sprite.cycle_frames_timer = timer;
                return Ok(());
            }
            ..=JUMP_FROM => index = index.wrapping_add(word.wrapping_sub(JUMP_FROM)),
            _ => {
                delay = word.wrapping_neg();
                timer = delay;
                index = index.wrapping_add(1);
            }
        }
    }
    Err(AnimError::FrameLoop)
}

/// A position's axis moved by its step towards `dest`: stopped there once reached or passed (its
/// whole part set, the fraction kept).
pub(crate) fn step_axis(position: &mut Fixed, delta: &mut Fixed, dest: i16) {
    let step = delta.raw();
    if step == 0 {
        return;
    }
    *position = Fixed::from_raw(position.raw().wrapping_add(step));
    let now = position.whole();
    if (step < 0 && now <= dest) || (step > 0 && now >= dest) {
        *position = position.with_whole(dest);
        *delta = Fixed::default();
    }
}

/// `player` moved towards his destination (upstream `movePlayer`): off the pitch and not animated
/// only while in play; once a normal player stops, arrived at his place in a break, his standing
/// animation set.
fn move_player(state: &mut MatchState, player: SpriteId) -> Result<(), AnimError> {
    let shown = state.sprites[player].on_screen != 0 || sprite_anim_visible(state, player);
    let in_play = PlayState::of_word(state.flow.game_state_pl) == Some(PlayState::InProgress);
    let walking = state.flow.break_camera_mode == WALKING_TO_PLACES;
    let sprite = &mut state.sprites[player];
    step_axis(&mut sprite.x, &mut sprite.delta_x, sprite.dest_x);
    step_axis(&mut sprite.y, &mut sprite.delta_y, sprite.dest_y);
    if (!shown && in_play)
        || PlayerState::try_from(sprite.player_state) != Ok(PlayerState::Normal)
        || sprite.delta_x.raw() != 0
        || sprite.delta_y.raw() != 0
    {
        return Ok(());
    }
    if !in_play && walking && sprite.dest_reached_state == ON_HIS_WAY {
        sprite.dest_reached_state = ARRIVED;
    }
    if sprite.animation_table != Pointer::To(AnimTable::PlayerNormalStanding) {
        set_player_animation_table(state, AnimTable::PlayerNormalStanding, player)?;
    }
    Ok(())
}

/// Both teams' players animated and moved, the top team's first (upstream `MovePlayers`).
///
/// # Errors
///
/// [`AnimError`] when a player's frames cannot be read (upstream halts, loops or reads past
/// them); the players before him animated and moved.
pub fn move_players(state: &mut MatchState) -> Result<(), AnimError> {
    for slot in 0..2 * TEAM_PLAYERS {
        let player = SpriteId::at_slot(slot).expect("the teams' 22 players");
        set_next_player_frame(state, player)?;
        move_player(state, player)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state with `player` of the top team facing `direction`, on the pitch.
    fn facing(player: SpriteId, direction: i16) -> MatchState {
        let mut state = MatchState::default();
        let sprite = &mut state.sprites[player];
        sprite.team_number = 1;
        sprite.player_ordinal = 5;
        sprite.direction = direction;
        sprite.on_screen = 1;
        state
    }

    #[test]
    fn a_table_s_slot_is_the_team_s_or_the_goalkeepers_and_the_direction() {
        let mut state = facing(SpriteId::Team1Player5, 2);
        assert_eq!(slot(&state, SpriteId::Team1Player5), 2);
        state.sprites[SpriteId::Team1Player5].team_number = 2;
        assert_eq!(slot(&state, SpriteId::Team1Player5), 10);
        state.sprites[SpriteId::Team1Player5].player_ordinal = 1;
        assert_eq!(
            slot(&state, SpriteId::Team1Player5),
            26,
            "the bottom goalkeeper's"
        );
        state.sprites[SpriteId::Team1Player5].team_number = 0;
        assert_eq!(
            slot(&state, SpriteId::Team1Player5),
            (0xFFFFu16.wrapping_add(2).wrapping_shl(3) + 2) & SLOT_MASK,
            "its top bits lost"
        );
    }

    #[test]
    fn a_table_starts_before_its_first_frame() {
        let mut state = facing(SpriteId::Team1Player5, 2);
        state.sprites[SpriteId::Team1Player5].frame_index = 3;
        assert_eq!(
            set_player_animation_table(
                &mut state,
                AnimTable::PlayerRunning,
                SpriteId::Team1Player5
            ),
            Ok(())
        );
        let sprite = &state.sprites[SpriteId::Team1Player5];
        assert_eq!(
            sprite.animation_table,
            Pointer::To(AnimTable::PlayerRunning)
        );
        assert_eq!((sprite.frame_index, sprite.cycle_frames_timer), (-1, 1));
        assert_eq!(sprite.starting_direction, 2);
        state.sprites[SpriteId::Team1Player5].direction = 40;
        let before = state.clone();
        assert_eq!(
            set_player_animation_table(
                &mut state,
                AnimTable::PlayerRunning,
                SpriteId::Team1Player5
            ),
            Err(AnimError::NoFrames(40))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn a_player_s_frame_advances_when_its_delay_runs_out() {
        let mut state = facing(SpriteId::Team1Player5, 0);
        assert_eq!(
            set_player_animation_table(
                &mut state,
                AnimTable::PlayerRunning,
                SpriteId::Team1Player5
            ),
            Ok(())
        );
        assert_eq!(
            set_next_player_frame(&mut state, SpriteId::Team1Player5),
            Ok(())
        );
        let sprite = &state.sprites[SpriteId::Team1Player5];
        let Pointer::To(FrameRef { array, .. }) = sprite.frame_indices_table else {
            panic!("its frames");
        };
        assert_eq!(sprite.frame_index, 0);
        assert_eq!(sprite.image_index, array.words()[0]);
        assert_eq!(sprite.cycle_frames_timer, sprite.frame_delay);
        assert_eq!(
            set_next_player_frame(&mut state, SpriteId::Team1Player5),
            Ok(())
        );
        assert_eq!(
            state.sprites[SpriteId::Team1Player5].frame_index,
            0,
            "its delay"
        );
        state.sprites[SpriteId::Team1Player5].on_screen = 0;
        state.sprites[SpriteId::Team1Player5].cycle_frames_timer = 1;
        assert_eq!(
            set_next_player_frame(&mut state, SpriteId::Team1Player5),
            Ok(())
        );
        assert_eq!(
            state.sprites[SpriteId::Team1Player5].cycle_frames_timer,
            1,
            "off the pitch, not animated"
        );
    }

    #[test]
    fn a_scorer_s_team_mates_celebrate_facing_up_or_down() {
        let mut state = facing(SpriteId::Team1Player5, 4);
        state.flow.goal_scored = 1;
        state.ball.last_team_scored_number = 1;
        state.ball.last_player_scored = Pointer::To(SpriteId::Team1Player9);
        state.clock.current_game_tick = 11;
        assert!(
            celebrates(&state, SpriteId::Team1Player5),
            "(5 << 2) + 11 = 31"
        );
        state.clock.current_game_tick = 12;
        assert!(!celebrates(&state, SpriteId::Team1Player5));
        state.ball.last_player_scored = Pointer::To(SpriteId::Team1Player5);
        state.clock.current_game_tick = 0x80 + 100;
        assert!(celebrates(&state, SpriteId::Team1Player5), "the scorer");
        state.sprites[SpriteId::Team1Player5].direction = 2;
        assert!(!celebrates(&state, SpriteId::Team1Player5));
    }

    #[test]
    fn a_player_stops_at_his_destination_and_stands() {
        let mut state = facing(SpriteId::Team1Player5, 0);
        state.flow.game_state_pl = PlayState::Stopped.word();
        state.flow.break_camera_mode = WALKING_TO_PLACES;
        let sprite = &mut state.sprites[SpriteId::Team1Player5];
        sprite.x = Fixed::from_parts(10, 0x8000);
        sprite.delta_x = Fixed::from_parts(2, 0);
        sprite.dest_x = 11;
        sprite.dest_reached_state = ON_HIS_WAY;
        assert_eq!(move_player(&mut state, SpriteId::Team1Player5), Ok(()));
        let sprite = &state.sprites[SpriteId::Team1Player5];
        assert_eq!(sprite.x, Fixed::from_parts(11, 0x8000), "its fraction kept");
        assert_eq!(sprite.delta_x, Fixed::default());
        assert_eq!(sprite.dest_reached_state, ARRIVED);
        assert_eq!(
            sprite.animation_table,
            Pointer::To(AnimTable::PlayerNormalStanding)
        );
    }
}
