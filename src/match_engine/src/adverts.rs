//! The pitch-side adverts, the corner flags and the spinning S (upstream src/adverts.c's
//! simulation half): out of play, near the top of the pitch, now and then by a draw an advert
//! slides in line by line, pauses and slides out (which one by the restart's place), its eight
//! sprites placed and shown; the corner flags at the corners the camera is near, waving; the S
//! spinning while the game runs. The adverts' pictures' scroll (`sprData`, `nlines`) and the
//! adverts' data copied at load (`CopyAdvertisementsData`, `Adverts_ApplyStripLine`) are the
//! view's; only a mode of the arcade blocks the adverts (`_blockAdvertisements`, never in a
//! match).

use super::camera::{render_camera_x, sim_draw_camera_x};
use super::display::{DisplayError, init_display_sprites};
use super::game_types::{GameState, PlayState};
use super::random::rand;
use super::rules::MatchRules;
use super::sprites::SpriteId;
use super::state::MatchState;

/// The advert sprites, in their order.
const ADVERT_SPRITES: [SpriteId; 8] = [
    SpriteId::Advert0,
    SpriteId::Advert1,
    SpriteId::Advert2,
    SpriteId::Advert3,
    SpriteId::Advert4,
    SpriteId::Advert5,
    SpriteId::Advert6,
    SpriteId::Advert7,
];

/// The camera's y past which the adverts are out of sight.
const ADVERTS_IN_SIGHT: i16 = 84;

/// The highest draw of 256 that shows an advert.
const ADVERT_CHANCE: u16 = 128;

/// The restart's x from which the advert is the middle or the right one, and up to which the
/// middle one by a draw of the three.
const MIDDLE_FROM: u16 = 326;

/// See [`MIDDLE_FROM`].
const MIDDLE_TO: u16 = 346;

/// The adverts: their first pictures (`SPR_ADVERT_1_PART_1` to `_3`) and their x.
const ADVERTS: [(i16, i16); 3] = [(113, 112), (121, 0x111), (129, 0x1B0)];

/// An advert's sprites' y, and their x's step.
const ADVERT_Y: i16 = 0x5A;

/// See [`ADVERT_Y`].
const ADVERT_STEP: i16 = 0x10;

/// The frames' bits between two lines of an advert's slide.
const LINE_FRAMES: u16 = 7;

/// The line at which the advert pauses, the pause's frames, the line past its slide out.
const PAUSE_LINE: u16 = 6;

/// See [`PAUSE_LINE`].
const PAUSE_FRAMES: u16 = 0x28;

/// See [`PAUSE_LINE`].
const LAST_LINE: u16 = 0x0D;

/// The shift of a draw times a count to its pick of the count.
const DRAW_SHIFT: u32 = 8;

/// No advert until the next break (`_advertIndex` -1).
const NO_ADVERT: u16 = 0xFFFF;

/// The pitch's middle, by the camera's x: across (half the Amiga's view) and along (half its
/// height), and the camera's ends past them.
const CAMERA_MIDDLE: (i16, i16) = (168, 136);

/// See [`CAMERA_MIDDLE`].
const PITCH_MIDDLE: (u16, u16) = (336, 449);

/// The corner flags' x and y: left, right; top, bottom.
const FLAG_X: (i16, i16) = (81, 590);

/// See [`FLAG_X`].
const FLAG_Y: (i16, i16) = (129, 769);

/// The corner flag's frames by the frame count (upstream `_cornerFlagPictureIndices`), from its
/// first picture (`SPR_CORNER_FLAG_FRAME_0`).
const FLAG_FRAMES: [i16; 32] = [
    0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3,
];

/// See [`FLAG_FRAMES`].
const FLAG_PICTURE: i16 = 1070;

/// The frame count's shift and bits of the flag's frame.
const FLAG_FRAME_BITS: u16 = 0x1F;

/// The Amiga's view's width: a wider simulated draw shows the other corner's flag too.
const SCREEN_WIDTH: i32 = 336;

/// No picture.
const NO_PICTURE: i16 = -1;

/// The spinning S's frames (64 steps, two a picture), its first picture
/// (`BIG_S_FRAME_00`).
const S_STEPS: u16 = 0x3F;

/// See [`S_STEPS`].
const S_PICTURE: i16 = 1127;

/// The S's place from the camera, lower with the player indicator at its third place, and its
/// depth.
const S_OFFSET: (i16, i16) = (0x12D, 0x271E);

/// See [`S_OFFSET`].
const S_INDICATOR: (u16, i16) = (3, 0x0A);

/// See [`S_OFFSET`].
const S_DEPTH: i16 = 10_000;

/// The adverts' state cleared, the adverts hidden (upstream `InitAdvertisements`).
///
/// # Errors
///
/// [`DisplayError`] when the draw list cannot be built.
pub fn init_advertisements(state: &mut MatchState) -> Result<(), DisplayError> {
    let adverts = &mut state.adverts;
    adverts.advert_index = 0;
    adverts.advert_slide_timer = 0;
    adverts.current_animated_ad_line = 0;
    set_advertisements_visible(state, false)
}

/// The advert sprites shown or hidden, the draw list rebuilt (upstream
/// `SetAdvertisementsVisible`, `SetAdvertisementsInvisible`).
///
/// # Errors
///
/// [`DisplayError`] when the draw list cannot be built.
pub fn set_advertisements_visible(
    state: &mut MatchState,
    visible: bool,
) -> Result<(), DisplayError> {
    for sprite in ADVERT_SPRITES {
        state.sprites[sprite].visible = i16::from(visible);
    }
    init_display_sprites(state)
}

/// The adverts each frame (upstream `ManageAdvertisements`): none in training; in play or with
/// the camera down the pitch, cleared; else, but after a goal, while the goalkeeper holds the
/// ball or at full time, a new one now and then by a draw (by the restart's place: the left two,
/// the right two, the three in the middle), its lines slid in every eighth frame, a pause, slid
/// out; its sprites placed.
///
/// # Errors
///
/// [`DisplayError`] when the draw list cannot be built.
pub fn manage_advertisements(
    state: &mut MatchState,
    rules: &MatchRules,
) -> Result<(), DisplayError> {
    if rules.training {
        return Ok(());
    }
    let in_play = PlayState::of_word(state.flow.game_state_pl) == Some(PlayState::InProgress);
    if in_play || state.camera.camera_y.whole() > ADVERTS_IN_SIGHT {
        state.adverts.advert_index = 0;
        return clear(state);
    }
    let game = GameState::of_word(state.flow.game_state);
    if state.camera.goal_camera_mode != 0
        || state.adverts.advert_index.cast_signed() < 0
        || matches!(
            game,
            Some(GameState::KeeperHoldsBall | GameState::ResultAfterTheGame)
        )
    {
        return Ok(());
    }
    if state.adverts.advert_index == 0 {
        if rand(state, rules) > ADVERT_CHANCE {
            state.adverts.advert_index = NO_ADVERT;
            return clear(state);
        }
        if state.sprites[ADVERT_SPRITES[0]].visible == 0 {
            set_advertisements_visible(state, true)?;
        }
        let mut advert = (rand(state, rules) & 1) + 1;
        let foul = state.flow.foul_xcoordinate;
        if foul >= MIDDLE_FROM {
            advert += 1;
            if foul <= MIDDLE_TO {
                let three = u16::try_from(ADVERTS.len()).expect("3");
                advert = (rand(state, rules).wrapping_mul(three) >> DRAW_SHIFT) + 1;
            }
        }
        state.adverts.advert_index = advert;
    }
    let (picture, x) = match state.adverts.advert_index {
        2 => ADVERTS[1],
        3 => ADVERTS[2],
        _ => ADVERTS[0],
    };
    let adverts = &mut state.adverts;
    if adverts.advert_slide_timer != 0 {
        adverts.advert_slide_timer -= 1;
    } else if state.clock.frame_count & LINE_FRAMES == 0 {
        adverts.current_animated_ad_line = adverts.current_animated_ad_line.wrapping_add(1);
        if adverts.current_animated_ad_line == PAUSE_LINE {
            adverts.advert_slide_timer = PAUSE_FRAMES;
        } else if adverts.current_animated_ad_line == LAST_LINE {
            adverts.advert_index = NO_ADVERT;
            return clear(state);
        }
    }
    for ((sprite, picture), x) in ADVERT_SPRITES
        .into_iter()
        .zip(picture..)
        .zip((0..).map(|step: i16| x.wrapping_add(step.wrapping_mul(ADVERT_STEP))))
    {
        let sprite = &mut state.sprites[sprite];
        sprite.image_index = picture;
        sprite.x = sprite.x.with_whole(x);
        sprite.y = sprite.y.with_whole(ADVERT_Y);
        sprite.z = sprite.z.with_whole(0);
    }
    Ok(())
}

/// The adverts hidden and their slide reset (upstream `teardown_ads_and_reset_counters`).
fn clear(state: &mut MatchState) -> Result<(), DisplayError> {
    if state.sprites[ADVERT_SPRITES[0]].visible != 0 {
        set_advertisements_visible(state, false)?;
    }
    state.adverts.advert_slide_timer = 0;
    state.adverts.current_animated_ad_line = 0;
    Ok(())
}

/// The corner flags each frame (upstream `UpdateCornerFlagSprite`): at the corner the simulated
/// view is nearer, waving by the frame count; a wider view's other flag at the other side.
pub fn update_corner_flag_sprite(state: &mut MatchState, rules: &MatchRules) {
    let across = sim_draw_camera_x(state, rules.view).wrapping_add(CAMERA_MIDDLE.0);
    let along = state.camera.camera_y.whole().wrapping_add(CAMERA_MIDDLE.1);
    let x = if across.cast_unsigned() >= PITCH_MIDDLE.0 {
        FLAG_X.1
    } else {
        FLAG_X.0
    };
    let y = if along.cast_unsigned() >= PITCH_MIDDLE.1 {
        FLAG_Y.1
    } else {
        FLAG_Y.0
    };
    let frame = usize::from((state.clock.frame_count >> 1) & FLAG_FRAME_BITS);
    let picture = FLAG_FRAMES[frame] + FLAG_PICTURE;
    let flag = &mut state.sprites[SpriteId::CornerFlag];
    flag.x = flag.x.with_whole(x);
    flag.y = flag.y.with_whole(y);
    flag.image_index = picture;
    let other = &mut state.sprites[SpriteId::CornerFlag2];
    if rules.view.draw_width > SCREEN_WIDTH {
        let other_x = if x == FLAG_X.0 { FLAG_X.1 } else { FLAG_X.0 };
        other.x = other.x.with_whole(other_x);
        other.y = other.y.with_whole(y);
        other.image_index = picture;
    } else {
        other.image_index = NO_PICTURE;
    }
}

/// The spinning S each frame (upstream `SpinBig_S_Sprite`): none unless spinning; turned by the
/// frame's ticks but in the bench's menu's other states, the statistics or their timer; above
/// the camera's view, lower with the player indicator at its third place.
pub fn spin_big_s_sprite(state: &mut MatchState, rules: &MatchRules) {
    state.sprites[SpriteId::BigS].image_index = NO_PICTURE;
    if state.adverts.spin_big_s == 0 {
        return;
    }
    let bench = &state.bench;
    let held = (bench.in_substitutes_menu != 0 && bench.subs_state != 0)
        || bench.showing_user_stats != 0
        || state.flow.stats_timer != 0;
    if !held {
        let adverts = &mut state.adverts;
        adverts.big_sindex = adverts
            .big_sindex
            .wrapping_add(state.clock.last_frame_ticks)
            & S_STEPS;
    }
    let picture = (state.adverts.big_sindex >> 1)
        .cast_signed()
        .wrapping_add(S_PICTURE);
    // The y against the game camera: match state, whatever the picture's origin.
    let camera = (
        render_camera_x(state, rules.view),
        state.camera.camera_y.whole(),
    );
    let lower = state.result.current_player_indicator_position == S_INDICATOR.0;
    let sprite = &mut state.sprites[SpriteId::BigS];
    sprite.image_index = picture;
    sprite.x = sprite.x.with_whole(camera.0.wrapping_add(S_OFFSET.0));
    let mut y = camera.1.wrapping_add(S_OFFSET.1);
    if lower {
        y = y.wrapping_add(S_INDICATOR.1);
    }
    sprite.y = sprite.y.with_whole(y);
    sprite.z = sprite.z.with_whole(S_DEPTH);
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_math::Fixed;

    #[test]
    fn the_corner_flag_is_at_the_nearer_corner() {
        let mut state = MatchState::default();
        let rules = MatchRules::default();
        state.camera.camera_y = Fixed::from_parts(400, 0);
        update_corner_flag_sprite(&mut state, &rules);
        let flag = &state.sprites[SpriteId::CornerFlag];
        assert_eq!((flag.x.whole(), flag.y.whole()), (FLAG_X.0, FLAG_Y.1));
        assert_eq!(flag.image_index, FLAG_PICTURE);
        assert_eq!(state.sprites[SpriteId::CornerFlag2].image_index, NO_PICTURE);
    }

    #[test]
    fn the_s_spins_only_when_asked() {
        let mut state = MatchState::default();
        spin_big_s_sprite(&mut state, &MatchRules::default());
        assert_eq!(state.sprites[SpriteId::BigS].image_index, NO_PICTURE);
        state.adverts.spin_big_s = 1;
        state.adverts.big_sindex = S_STEPS;
        state.clock.last_frame_ticks = 2;
        spin_big_s_sprite(&mut state, &MatchRules::default());
        assert_eq!(state.adverts.big_sindex, 1);
        assert_eq!(state.sprites[SpriteId::BigS].image_index, S_PICTURE);
    }

    #[test]
    fn the_s_is_placed_by_the_camera_and_the_indicator() {
        const CAMERA: (i16, i16) = (10, 20);
        let mut state = MatchState::default();
        state.adverts.spin_big_s = 1;
        state.camera.camera_x = Fixed::from_parts(CAMERA.0, 0);
        state.camera.camera_y = Fixed::from_parts(CAMERA.1, 0);
        spin_big_s_sprite(&mut state, &MatchRules::default());
        let sprite = state.sprites[SpriteId::BigS];
        assert_eq!(sprite.x.whole(), CAMERA.0 + S_OFFSET.0);
        assert_eq!(sprite.y.whole(), CAMERA.1 + S_OFFSET.1);
        assert_eq!(sprite.z.whole(), S_DEPTH);
        state.result.current_player_indicator_position = S_INDICATOR.0;
        spin_big_s_sprite(&mut state, &MatchRules::default());
        let lower = state.sprites[SpriteId::BigS];
        assert_eq!(lower.y.whole(), CAMERA.1 + S_OFFSET.1 + S_INDICATOR.1);
    }

    #[test]
    fn in_play_the_adverts_are_cleared() {
        let mut state = MatchState::default();
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.adverts.advert_index = 2;
        state.adverts.current_animated_ad_line = 3;
        manage_advertisements(&mut state, &MatchRules::default()).expect("a draw list");
        assert_eq!(state.adverts.advert_index, 0);
        assert_eq!(state.adverts.current_animated_ad_line, 0);
    }
}
