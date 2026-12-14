//! The referee (upstream src/referee.c): his animation table set, his coming to a foul, his
//! leaving, each frame his animation, his walk and his booking, and the card or the shirt
//! number shown over the booked player.

use openswos_common::BugFixes;
use openswos_game_style::{GameStyle, Release};
use openswos_math::Fixed;
use openswos_math::{Point, calculate_delta};
use thiserror::Error;

use super::display::{DisplayError, init_display_sprites};
use super::game_types::PlayerState;
use super::hud::shirt_number_sprite;
use super::ids::AnimTable;
use super::player_anim::{AnimError, step_axis, word};
use super::portable::{FrameRef, Pointer, TeamSide};
use super::random::rand;
use super::rules::MatchRules;
use super::sound::{Cue, DosEvent};
use super::sprites::SpriteId;
use super::state::{CardShown, MatchState, RefereeState};
use super::tackle_foul::{CardError, send_player_away};
use crate::directions::nearest_eighth;
use crate::pitch::MIDDLE_X;
use crate::player_anim::{BEFORE_FIRST_FRAME, HOLD, JUMP_FROM, RESTART};
use crate::sprites::NO_PICTURE;

/// A frame-index array's first word, where an animation starts.
const FIRST_WORD: u16 = 0;

/// Why the referee's animation cannot be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RefereeError {
    /// His direction past the table's (upstream reads past it).
    #[error("direction {0} is past the animation table's")]
    DirectionPastTable(u16),
    /// The table has no frames for his direction: upstream halts (`PanicHaltLoop`).
    #[error("the animation table has no frames for direction {0}: upstream halts")]
    NoFrames(u16),
    /// His frames cannot be read: past their words, or looping without a picture.
    #[error(transparent)]
    Frames(#[from] AnimError),
    /// The draw list cannot be built.
    #[error(transparent)]
    Display(#[from] DisplayError),
    /// The booked player cannot be sent away.
    #[error(transparent)]
    Card(#[from] CardError),
    /// The booked player, or the team last booked, points nowhere (upstream reads through it).
    #[error("the booked player or his team points nowhere")]
    NoBooked,
    /// The booking's timer is past its card's table (upstream reads past it).
    #[error("the booking's step {0} is past its card's table")]
    CardPastTable(u16),
}

/// The referee playing animation table `table` from its start in his direction (upstream
/// `InitRefereeAnimationTable`): its frame delay, its frames for his direction.
///
/// # Errors
///
/// [`RefereeError`] when his direction is past the table or the table has no frames for it
/// (nothing changed).
pub fn init_referee_animation_table(
    state: &mut MatchState,
    table: AnimTable,
) -> Result<(), RefereeError> {
    let referee = &mut state.sprites[SpriteId::Referee];
    let direction = referee.direction.cast_unsigned();
    if direction >= u16::from(table.frames()) {
        return Err(RefereeError::DirectionPastTable(direction));
    }
    let (delay, arrays) = table.data();
    let array = arrays
        .get(usize::from(direction))
        .copied()
        .flatten()
        .ok_or(RefereeError::NoFrames(direction))?;
    referee.frame_delay = delay;
    referee.frame_indices_table = Pointer::To(FrameRef {
        array,
        element: FIRST_WORD,
    });
    referee.frame_switch_counter = BEFORE_FIRST_FRAME;
    referee.frame_index = BEFORE_FIRST_FRAME;
    referee.cycle_frames_timer = 1;
    Ok(())
}

/// A card's bit that sends the player off (`whichCard & 2`).
const SENDS_OFF: u16 = 2;

/// The referee's speed (`_kRefereeSpeed`).
const REFEREE_SPEED: i16 = 0x0400;

/// Where the referee stands from the foul: x.
const FROM_FOUL_X: i16 = 28;

/// See [`FROM_FOUL_X`]: y.
const FROM_FOUL_Y: i16 = 5;

/// The shift of a draw to the referee's sideways start (`>> 3`).
const START_SHIFT: u32 = 3;

/// The foul's y from which he comes from the top (the pitch's middle, 449).
const PITCH_MIDDLE_Y: u16 = 449;

/// How far below the view he starts (`SIM_REFEREE_ENTRY_BELOW`: the view's height plus 15).
const BELOW_VIEW: i16 = 15;

/// How far above the view he starts.
const ABOVE_VIEW: i16 = 20;

/// The shift of a draw to his sideways exit (`>> 2`), less 32.
const EXIT_SHIFT: u32 = 2;

/// See [`EXIT_SHIFT`].
const EXIT_SPREAD: i16 = 32;

/// Where he leaves to: below the pitch.
const EXIT_BOTTOM: i16 = 770;

/// Where he leaves to: above it.
const EXIT_TOP: i16 = 129;

/// His direction while he waits.
const WAITING_DIRECTION: i16 = 6;

/// The shift of the booking's timer to its card table's step (`>> 3`).
const CARD_STEP_SHIFT: u32 = 3;

/// The card tables' entries: hide, a yellow card, a red one; past the last, the end.
const CARD_HIDE: i8 = 0;

/// See [`CARD_HIDE`].
const CARD_SHOW_YELLOW: i8 = 1;

/// See [`CARD_HIDE`].
const CARD_SHOW_RED: i8 = 2;

/// The yellow card's picture (`SPR_YELLOW_CARD`).
const YELLOW_CARD_PICTURE: i16 = 1178;

/// The red card's picture (`SPR_RED_CARD`).
const RED_CARD_PICTURE: i16 = 1177;

/// How high over the booked player the card or number is drawn.
const ABOVE_BOOKED: i16 = 20;

/// What shows over a yellow-carded player by the booking's step: 0 nothing, a number his shirt
/// number, a negative number the end (`_yellowCardTable`).
const YELLOW_TABLE: [i8; 30] = [
    0, 9, 0, 9, 0, 9, 0, 9, 0, 9, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -1,
];

/// The same over a red-carded player (`_redCardTable`).
const RED_TABLE: [i8; 30] = YELLOW_TABLE;

/// The same over a player booked a second time (`_secondYellowTable`).
const SECOND_YELLOW_TABLE: [i8; 46] = [
    0, 9, 0, 9, 0, 9, 0, 9, 0, 9, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -1, 0,
];

/// The DOS release's second yellow table: its 27 bytes with no end, then the palette bytes that
/// sit behind them (swos.asm's `unusedPalTable01`, read as signed bytes), which end it sooner.
const DOS_SECOND_YELLOW_TABLE: [i8; 46] = [
    0, 9, 0, 9, 0, 9, 0, 9, 0, 9, 0, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 96, 3, -103,
    9, -1, 15, 0, 0, 33, 7, 64, 10, 113, 15, 80, 2, 48, 0, 112,
];

/// The referee coming to the foul (upstream `ActivateReferee`): his destination by the foul's
/// place, his start a drawn way to its side and from below the view (a foul in the upper half)
/// or above it, at his speed, shown; the draw list rebuilt, his coming animation set.
///
/// # Errors
///
/// [`RefereeError`] when the draw list or his animation cannot be set.
pub fn activate_referee(state: &mut MatchState, rules: &MatchRules) -> Result<(), RefereeError> {
    let foul_x = state.flow.foul_xcoordinate;
    let foul_y = state.flow.foul_ycoordinate;
    let dest_x = foul_x.cast_signed().wrapping_add(FROM_FOUL_X);
    let dest_y = foul_y.cast_signed().wrapping_add(FROM_FOUL_Y);
    let mut aside = (rand(state, rules) >> START_SHIFT).cast_signed();
    if foul_x >= MIDDLE_X.cast_unsigned() {
        aside = aside.wrapping_neg();
    }
    let camera_y = state.camera.camera_y.whole();
    let start_y = if foul_y <= PITCH_MIDDLE_Y {
        camera_y
            .wrapping_add(rules.view.height)
            .wrapping_add(BELOW_VIEW)
    } else {
        camera_y.wrapping_sub(ABOVE_VIEW)
    };
    let referee = &mut state.sprites[SpriteId::Referee];
    referee.dest_x = dest_x;
    referee.dest_y = dest_y;
    referee.x = Fixed::from_parts(dest_x.wrapping_add(aside), 0);
    referee.y = Fixed::from_parts(start_y, 0);
    referee.speed = REFEREE_SPEED;
    referee.visible = 1;
    init_display_sprites(state)?;
    init_referee_animation_table(state, AnimTable::RefComing)?;
    state.referee.ref_state = RefereeState::Incoming;
    Ok(())
}

/// The referee leaving (upstream `SetRefereeToLeavingState`): off the pitch on the side away from
/// the foul, a drawn way to his side, his coming animation set.
///
/// # Errors
///
/// As [`init_referee_animation_table`].
pub fn set_referee_to_leaving_state(
    state: &mut MatchState,
    rules: &MatchRules,
) -> Result<(), RefereeError> {
    let aside = (rand(state, rules) >> EXIT_SHIFT)
        .cast_signed()
        .wrapping_sub(EXIT_SPREAD);
    let exit_y = if state.flow.foul_ycoordinate <= PITCH_MIDDLE_Y {
        EXIT_BOTTOM
    } else {
        EXIT_TOP
    };
    let referee = &mut state.sprites[SpriteId::Referee];
    referee.dest_x = aside.wrapping_add(referee.x.whole());
    referee.dest_y = exit_y;
    init_referee_animation_table(state, AnimTable::RefComing)?;
    state.referee.ref_state = RefereeState::Leaving;
    Ok(())
}

/// The referee's next frame, each time its delay runs out: the next picture of his frame-index
/// words, their commands followed (no frame offset).
fn next_referee_frame(state: &mut MatchState) -> Result<(), RefereeError> {
    let referee = &state.sprites[SpriteId::Referee];
    let timer = referee.cycle_frames_timer.wrapping_sub(1);
    if timer != 0 {
        state.sprites[SpriteId::Referee].cycle_frames_timer = timer;
        return Ok(());
    }
    let frames = referee.frame_indices_table;
    let words = match frames {
        Pointer::To(FrameRef { array, .. }) => array.words().len(),
        Pointer::Null | Pointer::Sentinel => 0,
    };
    let (mut index, mut delay) = (referee.frame_index.wrapping_add(1), referee.frame_delay);
    let mut timer = delay;
    // Upstream loops forever on words that never reach a picture or a hold.
    for _ in 0..=2 * words {
        let word = word(frames, index)?;
        let referee = &mut state.sprites[SpriteId::Referee];
        if word >= 0 || word == HOLD {
            if word >= 0 {
                referee.frame_switch_counter = referee.frame_switch_counter.wrapping_add(1);
                referee.image_index = word;
                referee.frame_index = index;
            } else {
                referee.frame_index = index.wrapping_sub(1);
            }
            referee.frame_delay = delay;
            referee.cycle_frames_timer = timer;
            return Ok(());
        }
        match word {
            RESTART => index = 0,
            ..=JUMP_FROM => index = index.wrapping_add(word.wrapping_sub(JUMP_FROM)),
            _ => {
                delay = word.wrapping_neg();
                timer = delay;
                index = index.wrapping_add(1);
            }
        }
    }
    Err(AnimError::FrameLoop.into())
}

/// The referee off the pitch, hidden.
fn referee_gone(state: &mut MatchState) -> Result<(), RefereeError> {
    state.referee.ref_state = RefereeState::Off;
    state.sprites[SpriteId::Referee].visible = 0;
    init_display_sprites(state)?;
    Ok(())
}

/// The referee walked towards his destination at his speed, his coming animation set again
/// when his direction changes; once arrived waiting there, or gone when he was leaving.
///
/// Not the original's: its referee leaving waits there too when he is in view, for a player
/// nobody booked, the next break waits for him to leave, and the match never ends
/// (docs/PLAN.md §5.5; the oracle's C is corrected alike).
fn walk_referee(state: &mut MatchState, style: &dyn GameStyle) -> Result<(), RefereeError> {
    let referee = &mut state.sprites[SpriteId::Referee];
    referee.speed = REFEREE_SPEED;
    let before = referee.direction;
    let here = Point {
        x: referee.x.whole(),
        y: referee.y.whole(),
    };
    let there = Point {
        x: referee.dest_x,
        y: referee.dest_y,
    };
    let delta = calculate_delta(here, there, referee.speed, style.delta_scale());
    referee.delta_x = Fixed::from_raw(delta.x);
    referee.delta_y = Fixed::from_raw(delta.y);
    referee.direction = nearest_eighth(delta.raw_direction());
    if referee.direction != before {
        init_referee_animation_table(state, AnimTable::RefComing)?;
    }
    let referee = &mut state.sprites[SpriteId::Referee];
    step_axis(&mut referee.x, &mut referee.delta_x, there.x);
    step_axis(&mut referee.y, &mut referee.delta_y, there.y);
    if referee.delta_x.raw() != 0 || referee.delta_y.raw() != 0 {
        return Ok(());
    }
    if state.referee.ref_state == RefereeState::Leaving {
        return referee_gone(state);
    }
    state.sprites[SpriteId::Referee].direction = WAITING_DIRECTION;
    state.referee.ref_state = RefereeState::WaitingPlayer;
    init_referee_animation_table(state, AnimTable::RefWaiting)
}

/// The referee's frame (upstream `UpdateReferee`), while he is on duty and shown: on the pitch his
/// animation; off it, while in play, only his walk; then by his state, the card's animation as
/// he books, his walk as he comes or leaves (gone, hidden, once off the pitch as he leaves),
/// waiting once arrived.
///
/// # Errors
///
/// [`RefereeError`] when his frames, his animation or the draw list cannot be set.
pub fn update_referee(state: &mut MatchState, style: &dyn GameStyle) -> Result<(), RefereeError> {
    if state.referee.ref_state == RefereeState::Off || state.sprites[SpriteId::Referee].visible == 0
    {
        return Ok(());
    }
    if state.sprites[SpriteId::Referee].on_screen == 0 {
        if state.in_play() {
            let referee = &mut state.sprites[SpriteId::Referee];
            let (dest_x, dest_y) = (referee.dest_x, referee.dest_y);
            step_axis(&mut referee.x, &mut referee.delta_x, dest_x);
            step_axis(&mut referee.y, &mut referee.delta_y, dest_y);
            return Ok(());
        }
    } else {
        next_referee_frame(state)?;
    }
    match state.referee.ref_state {
        RefereeState::AboutToGiveCard => {
            state.referee.ref_state = RefereeState::Booking;
            let (table, event) = match state.referee.which_card {
                CardShown::Red => (AnimTable::RefRedCard, DosEvent::RedCard),
                CardShown::SecondYellow => (AnimTable::RefSecondYellow, DosEvent::RedCard),
                CardShown::None | CardShown::Yellow | CardShown::Other(_) => {
                    (AnimTable::RefYellowCard, DosEvent::YellowCard)
                }
            };
            init_referee_animation_table(state, table)?;
            state.cues.push(Cue::Dos(event, 0));
            Ok(())
        }
        RefereeState::Leaving if state.sprites[SpriteId::Referee].on_screen == 0 => {
            referee_gone(state)
        }
        RefereeState::Incoming | RefereeState::Leaving => walk_referee(state, style),
        RefereeState::Off
        | RefereeState::WaitingPlayer
        | RefereeState::Booking
        | RefereeState::Other(_) => Ok(()),
    }
}

/// The card or the shirt number over the booked player as the referee books him (upstream
/// `UpdateBookedPlayerNumberSprite`), by the booking's timer through its card's table: hidden
/// otherwise; at the table's end the referee leaves, a red card sends the player away, the
/// booking ends. The DOS original's second yellow ends sooner, its table running past its end
/// ([`BugFixes::SECOND_YELLOW`]).
///
/// # Errors
///
/// [`RefereeError`] when the booked player or his team points nowhere, the timer runs past the
/// table, or the referee's leaving or the sending-away fails.
pub fn update_booked_player_number_sprite(
    state: &mut MatchState,
    rules: &MatchRules,
    style: &dyn GameStyle,
) -> Result<(), RefereeError> {
    state.sprites[SpriteId::BookedPlayerCardOrNumber].image_index = NO_PICTURE;
    let which = state.referee.which_card;
    if which == CardShown::None || state.referee.ref_state != RefereeState::Booking {
        return Ok(());
    }
    let Pointer::To(booked) = state.referee.booked_player else {
        return Err(RefereeError::NoBooked);
    };
    if PlayerState::try_from(state.sprites[booked].player_state) != Ok(PlayerState::Booked) {
        return Ok(());
    }
    let timer = state
        .referee
        .ref_timer
        .wrapping_add(state.clock.last_frame_ticks);
    state.referee.ref_timer = timer;
    let step = timer >> CARD_STEP_SHIFT;
    let table: &[i8] = match which {
        CardShown::Yellow => &YELLOW_TABLE,
        CardShown::Red => &RED_TABLE,
        CardShown::None | CardShown::SecondYellow | CardShown::Other(_) => {
            if rules.fixes.contains(BugFixes::SECOND_YELLOW) {
                &SECOND_YELLOW_TABLE
            } else {
                match style.release() {
                    Release::Dos => &DOS_SECOND_YELLOW_TABLE,
                    Release::Amiga => &SECOND_YELLOW_TABLE,
                }
            }
        }
    };
    let entry = *table
        .get(usize::from(step))
        .ok_or(RefereeError::CardPastTable(step))?;
    let picture = match entry {
        CARD_SHOW_YELLOW => YELLOW_CARD_PICTURE,
        CARD_SHOW_RED => RED_CARD_PICTURE,
        CARD_HIDE => return Ok(()),
        ..CARD_HIDE => {
            set_referee_to_leaving_state(state, rules)?;
            if u16::from(which) & SENDS_OFF != 0 {
                let Pointer::To(team) = state.unregistered.last_team_booked else {
                    return Err(RefereeError::NoBooked);
                };
                send_player_away(state, (booked, team))?;
            }
            state.referee.which_card = CardShown::None;
            state.referee.booked_player = Pointer::Null;
            return Ok(());
        }
        _ => {
            let Pointer::To(team) = state.unregistered.last_team_booked else {
                return Err(RefereeError::NoBooked);
            };
            let info = state.teams.info(team);
            let game = match info.in_game_team {
                Pointer::To(TeamSide::Top) => &state.teams.top_team_in_game,
                Pointer::To(TeamSide::Bottom) => &state.teams.bottom_team_in_game,
                Pointer::Null | Pointer::Sentinel => return Err(RefereeError::NoBooked),
            };
            let place = usize::from(
                state.sprites[booked]
                    .player_ordinal
                    .cast_unsigned()
                    .wrapping_sub(1),
            );
            let number = game
                .players
                .get(place)
                .ok_or(RefereeError::NoBooked)?
                .shirt_number;
            shirt_number_sprite(rules, number)
        }
    };
    let (x, y) = (
        state.sprites[booked].x.whole(),
        state.sprites[booked].y.whole(),
    );
    let hud = &mut state.sprites[SpriteId::BookedPlayerCardOrNumber];
    hud.image_index = picture;
    hud.x = hud.x.with_whole(x);
    hud.z = hud.z.with_whole(ABOVE_BOOKED);
    hud.y = hud.y.with_whole(y);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::FrameArray;
    use openswos_math::Fixed;

    #[test]
    fn the_table_s_frames_for_the_referee_s_direction_are_set() {
        let mut state = MatchState::default();
        state.sprites[SpriteId::Referee].direction = 8;
        assert_eq!(
            init_referee_animation_table(&mut state, AnimTable::RefWaiting),
            Ok(())
        );
        let referee = &state.sprites[SpriteId::Referee];
        assert_eq!(
            referee.frame_indices_table,
            Pointer::To(FrameRef {
                array: FrameArray::RefStandingFacingDown,
                element: 0
            })
        );
        assert_eq!(
            (
                referee.frame_delay,
                referee.frame_index,
                referee.cycle_frames_timer
            ),
            (5, -1, 1)
        );
        state.sprites[SpriteId::Referee].direction = 12;
        assert_eq!(
            init_referee_animation_table(&mut state, AnimTable::RefWaiting),
            Err(RefereeError::DirectionPastTable(12))
        );
        state.sprites[SpriteId::Referee].direction = -1;
        assert_eq!(
            init_referee_animation_table(&mut state, AnimTable::RefWaiting),
            Err(RefereeError::DirectionPastTable(0xFFFF))
        );
    }

    #[test]
    fn a_direction_of_no_frames_is_upstream_s_halt() {
        let mut state = MatchState::default();
        let (_, arrays) = AnimTable::JumpHeaderHit.data();
        let empty = arrays
            .iter()
            .position(Option::is_none)
            .expect("a null entry");
        let direction = u16::try_from(empty).expect("32");
        state.sprites[SpriteId::Referee].direction = direction.cast_signed();
        assert_eq!(
            init_referee_animation_table(&mut state, AnimTable::JumpHeaderHit),
            Err(RefereeError::NoFrames(direction))
        );
    }

    #[test]
    fn the_referee_comes_to_a_foul_from_below_the_view_and_waits_there() {
        let mut state = MatchState::default();
        state.flow.foul_xcoordinate = 100;
        state.flow.foul_ycoordinate = 300;
        state.camera.camera_y = Fixed::from_parts(150, 0);
        let rules = MatchRules {
            fixed_random: Some(8),
            ..MatchRules::default()
        };
        assert_eq!(activate_referee(&mut state, &rules), Ok(()));
        let referee = &state.sprites[SpriteId::Referee];
        assert_eq!((referee.dest_x, referee.dest_y), (128, 305));
        assert_eq!(
            (referee.x.whole(), referee.y.whole()),
            (129, 150 + 272 + 15)
        );
        assert_eq!(state.referee.ref_state, RefereeState::Incoming);
        let referee = &mut state.sprites[SpriteId::Referee];
        referee.x = Fixed::from_parts(128, 0);
        referee.y = Fixed::from_parts(306, 0);
        referee.on_screen = 1;
        assert_eq!(
            update_referee(&mut state, &openswos_game_style::Amiga50Hz),
            Ok(())
        );
        assert_eq!(
            state.referee.ref_state,
            RefereeState::WaitingPlayer,
            "arrived"
        );
        assert_eq!(
            state.sprites[SpriteId::Referee].direction,
            WAITING_DIRECTION
        );
        assert_eq!(set_referee_to_leaving_state(&mut state, &rules), Ok(()));
        let referee = &state.sprites[SpriteId::Referee];
        assert_eq!(
            (referee.dest_x, referee.dest_y),
            (128 + 2 - 32, EXIT_BOTTOM)
        );
        assert_eq!(state.referee.ref_state, RefereeState::Leaving);
    }

    #[test]
    fn a_leaving_referee_is_gone_where_he_leaves_to() {
        // In view, a step from where he leaves to.
        let mut state = MatchState::default();
        let rules = MatchRules::default();
        assert_eq!(set_referee_to_leaving_state(&mut state, &rules), Ok(()));
        let referee = &mut state.sprites[SpriteId::Referee];
        referee.x = Fixed::from_parts(referee.dest_x, 0);
        referee.y = Fixed::from_parts(referee.dest_y - 1, 0);
        referee.visible = 1;
        referee.on_screen = 1;
        assert_eq!(
            update_referee(&mut state, &openswos_game_style::Amiga50Hz),
            Ok(())
        );
        assert_eq!(state.referee.ref_state, RefereeState::Off);
        assert_eq!(state.sprites[SpriteId::Referee].visible, 0);
    }

    #[test]
    fn the_booking_shows_the_number_then_the_referee_leaves() {
        let mut state = MatchState::default();
        state.referee.which_card = CardShown::Red;
        state.referee.ref_state = RefereeState::Booking;
        assert_eq!(
            update_booked_player_number_sprite(
                &mut state,
                &MatchRules::default(),
                &openswos_game_style::Amiga50Hz
            ),
            Err(RefereeError::NoBooked)
        );
        state.referee.booked_player = Pointer::To(SpriteId::Team2Player4);
        state.unregistered.last_team_booked = Pointer::To(TeamSide::Bottom);
        state.teams.bottom_team_data.in_game_team = Pointer::To(TeamSide::Bottom);
        state.teams.bottom_team_in_game.players[3].shirt_number = 4;
        let player = &mut state.sprites[SpriteId::Team2Player4];
        player.player_state = u8::from(PlayerState::Booked);
        player.player_ordinal = 4;
        state.referee.ref_timer = 8;
        let amiga = openswos_game_style::Amiga50Hz;
        assert_eq!(
            update_booked_player_number_sprite(&mut state, &MatchRules::default(), &amiga),
            Ok(())
        );
        assert_eq!(
            state.sprites[SpriteId::BookedPlayerCardOrNumber].image_index,
            1077
        );
        state.referee.ref_timer = 29 * 8;
        assert_eq!(
            update_booked_player_number_sprite(&mut state, &MatchRules::default(), &amiga),
            Ok(())
        );
        assert_eq!(state.referee.ref_state, RefereeState::Leaving);
        assert_eq!(
            (state.referee.which_card, state.referee.booked_player),
            (CardShown::None, Pointer::Null)
        );
    }

    #[test]
    fn dos_shows_a_second_yellow_as_long_as_the_amiga() {
        // Whether the booking goes on at `step` in `style`, `fixes` fixed.
        let goes_on = |step: u16, style: &dyn GameStyle, fixes: BugFixes| {
            let mut state = MatchState::default();
            state.referee.which_card = CardShown::SecondYellow;
            state.referee.ref_state = RefereeState::Booking;
            state.referee.booked_player = Pointer::To(SpriteId::Team2Player4);
            state.unregistered.last_team_booked = Pointer::To(TeamSide::Bottom);
            let team = &mut state.teams.bottom_team_data;
            team.in_game_team = Pointer::To(TeamSide::Bottom);
            let player = &mut state.sprites[SpriteId::Team2Player4];
            player.player_state = u8::from(PlayerState::Booked);
            player.player_ordinal = 4;
            state.referee.ref_timer = step << CARD_STEP_SHIFT;
            let rules = MatchRules {
                fixes,
                ..MatchRules::default()
            };
            assert_eq!(
                update_booked_player_number_sprite(&mut state, &rules, style),
                Ok(())
            );
            state.referee.ref_state == RefereeState::Booking
        };
        let step_of = |ends: fn(&i8) -> bool, table: &[i8]| {
            let step = table.iter().position(ends).expect("an end");
            u16::try_from(step).expect("46 steps")
        };
        let end = step_of(|&entry| entry < 0, &SECOND_YELLOW_TABLE);
        let dos_end = step_of(|&entry| entry < 0, &DOS_SECOND_YELLOW_TABLE);
        assert!(dos_end < end);
        let (amiga, dos) = (openswos_game_style::Amiga50Hz, openswos_game_style::Dos70Hz);
        let original = BugFixes::all() - BugFixes::SECOND_YELLOW;
        assert!(goes_on(dos_end, &dos, BugFixes::default()));
        assert!(!goes_on(end, &dos, BugFixes::default()));
        assert!(!goes_on(dos_end, &dos, original), "the bytes behind it");
        for fixes in [BugFixes::default(), original] {
            assert!(goes_on(dos_end, &amiga, fixes));
            assert!(!goes_on(end, &amiga, fixes));
        }
    }
}
