//! An instant replay's frame played back (upstream src/highlight.c `DrawReplayFrame`'s
//! simulation half, the match's own ring's: `_playHighlightFlag` clear): at its start the
//! camera kept and moved to the first frame's, the crowd's patterns reset; then a frame from the
//! ring's next place: the camera moved to its recorded place (the screen's back to the
//! simulation's), the crowd's mood read and its patterns drawn (their draws), its sprites passed
//! over, the place kept at the next frame's start; the ring's end ends the replay. The camera
//! put back as the replay ends (`RestoreCameraPosition`). The sprites' drawing, the score's
//! overlay and the replay's sign are the view's.

use thiserror::Error;

use super::super::animated_patterns::{
    PatternsError, draw_animated_patterns, reset_animated_patterns_for_both_teams,
};
use super::super::camera::{PITCH_HEIGHT, PITCH_WIDTH, SCREEN_PAN, set_camera_coordinates};
use super::super::portable::{Pointer, RingByte};
use super::super::rules::{MatchRules, SimView};
use super::super::state::{GOAL_RING_LEN, MatchState, ReplayState};
use super::{END_OF_FRAME, FRAME_LONG_BIT, LONG, LONG_LEN, Ring, RingError, byte, read};

/// The vertical blanks a running replay waits more each frame (its slow motion).
const SLOWED_BLANKS: u8 = 2;

/// Why a replay's frame cannot be played back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ReplayError {
    /// The ring's pointers point nowhere or it is read past its end.
    #[error(transparent)]
    Ring(#[from] RingError),
    /// The crowd's patterns cannot be drawn.
    #[error(transparent)]
    Patterns(#[from] PatternsError),
    /// The highlights' flag set: their camera's, the view's reconstruction of it.
    #[error("an instant replay with the highlights' flag set")]
    HighlightsFlag,
    /// The ring's sprites loop without a frame's marker or its end (upstream never returns).
    #[error("the replay's sprites loop without a frame's end")]
    SpriteLoop,
}

/// The camera's place before a replay (`_savedCameraX`, `_savedCameraY`): kept by its start,
/// put back at its end, within the replay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SavedCamera(pub i16, pub i16);

/// A frame of the instant replay played back (upstream `DrawReplayFrame`): the vertical blanks
/// it waits after (a running replay's two, unless paused). The replay ended at the ring's end.
///
/// # Errors
///
/// [`ReplayError`] when the ring's pointers point nowhere, the ring is read past its end, the
/// crowd's patterns cannot be drawn, the highlights' flag is set (their camera the view's), or
/// the ring's sprites loop without a frame's end.
pub(crate) fn draw_replay_frame(
    state: &mut MatchState,
    rules: &MatchRules,
    saved: &mut SavedCamera,
) -> Result<u8, ReplayError> {
    if state.replay.play_highlight_flag != 0 {
        return Err(ReplayError::HighlightsFlag);
    }
    let mut at = byte(state.highlights.current_goal_ptr)?;
    if state.replay.replay_state == ReplayState::Started {
        state.replay.replay_state = ReplayState::Paused;
        let camera = &state.camera;
        *saved = SavedCamera(camera.camera_x.whole(), camera.camera_y.whole());
        let first = long(state, at)? & !FRAME_LONG_BIT;
        reset_animated_patterns_for_both_teams(state, rules);
        // Faithful to the original: the camera set at the first frame's place, which the frame
        // below moves it to again (within the pan already).
        let (x, y) = replay_camera(rules.view, first);
        update_camera(state, x, y);
    }
    let ring = Ring::of(state)?;
    let forward = |at: u16| if at == ring.next { ring.base } else { at };
    let mut entry = long(state, at)?;
    at = at.wrapping_add(LONG);
    let mut sprite = entry & FRAME_LONG_BIT == 0;
    if !sprite {
        at = forward(at);
        let (x, y) = replay_camera(rules.view, entry & !FRAME_LONG_BIT);
        move_view(state, x, y);
        // The score's words: the view's overlay.
        at = forward(at.wrapping_add(LONG));
        let [_, _, high, low] = read(state, at)?;
        state.animation.anim_patterns_state = u16::from_be_bytes([high, low]);
        at = forward(at.wrapping_add(LONG));
        draw_animated_patterns(state, rules)?;
        entry = long(state, at)?;
        at = at.wrapping_add(LONG);
        if entry == END_OF_FRAME {
            state.replay.replay_state = ReplayState::None;
            return Ok(0);
        }
        sprite = entry & FRAME_LONG_BIT == 0;
    }
    // Upstream loops forever on a ring of sprites alone: more steps than the ring's longs is a
    // loop.
    let mut steps = 0;
    while sprite {
        if steps > GOAL_RING_LEN / LONG_LEN {
            return Err(ReplayError::SpriteLoop);
        }
        steps += 1;
        // The sprite drawn at its recorded place: the view's.
        at = forward(at);
        entry = long(state, at)?;
        at = at.wrapping_add(LONG);
        if entry == END_OF_FRAME {
            state.replay.replay_state = ReplayState::None;
            return Ok(0);
        }
        sprite = entry & FRAME_LONG_BIT == 0;
    }
    let back = at.wrapping_sub(LONG);
    // Faithful to the original: before the base is the ring's end, read past.
    let back = if back < ring.base { ring.next } else { back };
    state.highlights.current_goal_ptr = Pointer::To(RingByte(back));
    Ok(
        if state.replay.replay_state == ReplayState::Running && state.replay.paused == 0 {
            SLOWED_BLANKS
        } else {
            0
        },
    )
}

/// The camera put back where it was before the replay, the replay over (upstream
/// `RestoreCameraPosition`): the crowd's patterns reset.
pub(crate) fn restore_camera_position(
    state: &mut MatchState,
    rules: &MatchRules,
    saved: SavedCamera,
) {
    state.replay.replay_state = ReplayState::None;
    reset_animated_patterns_for_both_teams(state, rules);
    update_camera(state, saved.0, saved.1);
}

/// The ring's long at `at`, big-endian.
fn long(state: &MatchState, at: u16) -> Result<u32, RingError> {
    Ok(u32::from_be_bytes(read(state, at)?))
}

/// The camera set at (`x`, `y`) and the pitch scrolled to it (upstream
/// `ReplayUpdateCameraAndSwapBuffers`): x kept within the pan; its coordinates valid.
fn update_camera(state: &mut MatchState, x: i16, y: i16) {
    set_camera_coordinates(state, x, y);
    state.camera.camera_coordinates_valid = 1;
}

/// The camera moved to (`x`, `y`) a pixel at a time, the pitch scrolled at each (upstream
/// `MoveView`, an instant replay's: unclamped); its coordinates valid.
fn move_view(state: &mut MatchState, x: i16, y: i16) {
    let camera = &mut state.camera;
    camera.camera_x = camera.camera_x.with_whole(x);
    camera.camera_y = camera.camera_y.with_whole(y);
    camera.camera_coordinates_valid = 1;
}

/// The simulation's camera of a frame's recorded place, the screen's (upstream `ReplayCameraX`'s
/// and `ReplayCameraY`'s in-match replay: `ReplaySimCameraX`, `Render_SimCameraYFromRender`),
/// the screen the view the match is simulated in: x scaled back from a wider view's pan.
fn replay_camera(view: SimView, recorded: u32) -> (i16, i16) {
    let [x_high, x_low, y_high, y_low] = recorded.to_be_bytes();
    let (x, y) = (
        i32::from(i16::from_be_bytes([x_high, x_low])),
        i32::from(i16::from_be_bytes([y_high, y_low])),
    );
    let pan = i32::from(SCREEN_PAN);
    let x = scaled_back(x, i32::from(PITCH_WIDTH) - i32::from(view.width), pan).clamp(0, pan);
    let pan = PITCH_HEIGHT - i32::from(view.height);
    let y = scaled_back(y, pan, pan);
    // Kept within the pan (its ends kept alike either way); a view taller than the pitch, at the
    // pan's own end below 0.
    let y = if y < 0 {
        0
    } else if y > pan {
        pan
    } else {
        y
    };
    (word(x), word(y))
}

/// `value`'s low word (upstream's `(int16_t)` cast).
fn word(value: i32) -> i16 {
    let [_, _, high, low] = value.to_be_bytes();
    i16::from_be_bytes([high, low])
}

/// `value` of a screen's `max` pan back onto the simulation's `pan`, rounded.
fn scaled_back(value: i32, max: i32, pan: i32) -> i32 {
    if max <= 0 {
        0
    } else if max >= pan {
        // The simulation's own pan, or a narrower view's: as it is (scaled by a pan of its own
        // alike, within the pan).
        value
    } else {
        (value * pan + max / 2) / max
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight::{Record, save_coordinates};
    use crate::state::GOAL_RING_LEN;

    /// A state whose ring holds two frames (their camera, a mood, a sprite each), a replay
    /// started at the first, the camera at (5, 6).
    fn recorded() -> MatchState {
        let mut state = MatchState::default();
        let highlights = &mut state.highlights;
        highlights.goal_base_ptr = Pointer::To(RingByte(0));
        highlights.next_goal_ptr = Pointer::To(RingByte(
            u16::try_from(GOAL_RING_LEN).expect("a ring's byte"),
        ));
        highlights.current_hil_ptr = Pointer::To(RingByte(0));
        for (x, y, mood) in [(100, 200, 1), (110, 210, 2)] {
            state.animation.anim_patterns_state = mood;
            save_coordinates(&mut state, Record::FrameStart { x, y }).expect("recorded");
            let sprite = Record::Sprite {
                picture: 5,
                x: 10,
                y: 20,
            };
            save_coordinates(&mut state, sprite).expect("recorded");
        }
        save_coordinates(&mut state, Record::FrameEnd).expect("recorded");
        state.animation.anim_patterns_state = 0;
        state.highlights.current_goal_ptr = Pointer::To(RingByte(0));
        state.replay.replay_state = ReplayState::Started;
        state.camera.camera_x = state.camera.camera_x.with_whole(5);
        state.camera.camera_y = state.camera.camera_y.with_whole(6);
        state
    }

    fn camera(state: &MatchState) -> (i16, i16) {
        (state.camera.camera_x.whole(), state.camera.camera_y.whole())
    }

    #[test]
    fn the_frames_are_played_back_to_the_ring_s_end_the_camera_put_back() {
        let mut state = recorded();
        let rules = MatchRules::default();
        let mut saved = SavedCamera::default();
        assert_eq!(draw_replay_frame(&mut state, &rules, &mut saved), Ok(0));
        assert_eq!(saved, SavedCamera(5, 6));
        assert_eq!(camera(&state), (100, 200));
        assert_eq!(state.animation.anim_patterns_state, 1);
        assert_eq!(state.replay.replay_state, ReplayState::Paused);
        assert_eq!(state.highlights.current_goal_ptr, Pointer::To(RingByte(16)));
        state.replay.replay_state = ReplayState::Running;
        assert_eq!(
            draw_replay_frame(&mut state, &rules, &mut saved),
            Ok(0),
            "the end: no wait"
        );
        assert_eq!(camera(&state), (110, 210));
        assert_eq!(state.animation.anim_patterns_state, 2);
        assert_eq!(state.replay.replay_state, ReplayState::None);
        restore_camera_position(&mut state, &rules, saved);
        assert_eq!(camera(&state), (5, 6));
        assert_eq!(state.camera.camera_coordinates_valid, 1);
    }

    #[test]
    fn the_ring_wraps_past_a_marker_at_its_end() {
        // A ring of 24 bytes, a frame's marker its last long: the score and the mood wrap to its
        // base, then the ring's end.
        let mut state = MatchState::default();
        let highlights = &mut state.highlights;
        highlights.goal_base_ptr = Pointer::To(RingByte(0));
        highlights.next_goal_ptr = Pointer::To(RingByte(24));
        highlights.current_goal_ptr = Pointer::To(RingByte(20));
        let longs: [(usize, u32); 4] = [
            (20, FRAME_LONG_BIT | 100 << 16 | 200),
            (0, 0),
            (4, 7),
            (8, END_OF_FRAME),
        ];
        for (at, long) in longs {
            highlights.goal_base[at..at + 4].copy_from_slice(&long.to_be_bytes());
        }
        state.replay.replay_state = ReplayState::Paused;
        let mut saved = SavedCamera::default();
        assert_eq!(
            draw_replay_frame(&mut state, &MatchRules::default(), &mut saved),
            Ok(0)
        );
        assert_eq!(camera(&state), (100, 200));
        assert_eq!(state.animation.anim_patterns_state, 7);
        assert_eq!(
            state.replay.replay_state,
            ReplayState::None,
            "the ring's end"
        );
        // Sprites to the ring's last long: the next frame's marker found at its base.
        let longs: [(usize, u32); 6] = [
            (0, FRAME_LONG_BIT | 100 << 16 | 200),
            (4, 0),
            (8, 7),
            (12, 1),
            (16, 2),
            (20, 3),
        ];
        for (at, long) in longs {
            state.highlights.goal_base[at..at + 4].copy_from_slice(&long.to_be_bytes());
        }
        state.highlights.current_goal_ptr = Pointer::To(RingByte(0));
        state.replay.replay_state = ReplayState::Paused;
        assert_eq!(
            draw_replay_frame(&mut state, &MatchRules::default(), &mut saved),
            Ok(0)
        );
        assert_eq!(state.highlights.current_goal_ptr, Pointer::To(RingByte(0)));
        assert_eq!(state.replay.replay_state, ReplayState::Paused, "not ended");
    }

    #[test]
    fn a_ring_of_sprites_alone_is_a_loop() {
        let mut state = MatchState::default();
        let highlights = &mut state.highlights;
        highlights.goal_base_ptr = Pointer::To(RingByte(0));
        highlights.next_goal_ptr = Pointer::To(RingByte(24));
        highlights.current_goal_ptr = Pointer::To(RingByte(0));
        for at in (0..24).step_by(LONG_LEN) {
            highlights.goal_base[at..at + LONG_LEN].copy_from_slice(&1_u32.to_be_bytes());
        }
        state.replay.replay_state = ReplayState::Paused;
        assert_eq!(
            draw_replay_frame(
                &mut state,
                &MatchRules::default(),
                &mut SavedCamera::default()
            ),
            Err(ReplayError::SpriteLoop)
        );
    }

    #[test]
    fn the_camera_put_back_ends_the_replay_and_calms_the_crowd() {
        let mut state = recorded();
        let rules = MatchRules::default();
        let mut saved = SavedCamera::default();
        draw_replay_frame(&mut state, &rules, &mut saved).expect("played");
        state.camera.camera_coordinates_valid = 0;
        draw_replay_frame(&mut state, &rules, &mut saved).expect("played");
        assert_eq!(
            state.camera.camera_coordinates_valid, 1,
            "the view moved to the frame's"
        );
        state.replay.replay_state = ReplayState::Running;
        state.camera.camera_coordinates_valid = 0;
        state.animation.animated_patterns = [0; crate::state::ANIMATED_PATTERNS_LEN];
        restore_camera_position(&mut state, &rules, saved);
        assert_eq!(state.replay.replay_state, ReplayState::None);
        assert_eq!(camera(&state), (5, 6));
        assert_eq!(state.camera.camera_coordinates_valid, 1);
        assert!(
            state
                .animation
                .animated_patterns
                .iter()
                .all(|&pattern| pattern == u16::MAX),
            "no pattern animated"
        );
    }

    #[test]
    fn a_running_replay_waits_two_blanks_unless_paused() {
        let mut state = recorded();
        let rules = MatchRules::default();
        let mut saved = SavedCamera::default();
        draw_replay_frame(&mut state, &rules, &mut saved).expect("played");
        state.highlights.current_goal_ptr = Pointer::To(RingByte(0));
        state.replay.replay_state = ReplayState::Running;
        assert_eq!(draw_replay_frame(&mut state, &rules, &mut saved), Ok(2));
        state.highlights.current_goal_ptr = Pointer::To(RingByte(0));
        state.replay.paused = 1;
        assert_eq!(draw_replay_frame(&mut state, &rules, &mut saved), Ok(0));
    }

    #[test]
    fn a_wide_view_s_camera_is_scaled_back_onto_the_original_s_pan() {
        let at = |x: u16, y: u16| u32::from(x) << 16 | u32::from(y);
        assert_eq!(replay_camera(SimView::default(), at(200, 300)), (200, 300));
        let wide = SimView {
            width: 480,
            ..SimView::default()
        };
        // 96 of the wide view's 192 back onto the original's 336.
        assert_eq!(replay_camera(wide, at(96, 300)), (168, 300));
        assert_eq!(
            replay_camera(wide, at(192, 700)),
            (336, 608),
            "within the pans"
        );
        let whole = SimView {
            width: 700,
            ..SimView::default()
        };
        assert_eq!(replay_camera(whole, at(40, 0)), (0, 0), "no pan at all");
        let pitch = SimView {
            width: PITCH_WIDTH,
            ..SimView::default()
        };
        assert_eq!(
            replay_camera(pitch, at(40, 0)),
            (0, 0),
            "as wide as the pitch"
        );
    }
}
