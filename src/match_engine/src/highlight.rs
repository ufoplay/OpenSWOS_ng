//! The highlights' recording (upstream src/highlight.c's simulation half): each frame written
//! into the goal ring (`SaveCoordinatesForHighlights`: its camera, the score and the crowd's
//! mood, then a long for each sprite drawn), a scene of it kept for the .HIL file
//! (`SaveHighlightScene`, the oldest dropped from ten), the instant replay started at the
//! ring's oldest frame, as long as a 4:3 view's (`HandleInstantReplayStateSwitch`), its frames
//! played back (`replay`: the camera, the crowd). Drawing the frames, the .HIL's header and the
//! fades' palettes are the view's.

mod replay;

use thiserror::Error;

pub(crate) use replay::*;

use super::portable::{GOAL_SCENE_BYTES, Pointer, RingByte};
use super::rules::MatchRules;
use super::state::{GOAL_RING_LEN, MatchState, ReplayState};

/// A scene's bytes, as a length (`HIL_SCENE_BYTES`).
pub const SCENE_LEN: usize = GOAL_SCENE_BYTES as usize;

/// The .HIL file's scenes (`HIL_MAX_SCENES`).
pub const MAX_SCENES: usize = 10;

/// A ring entry's bytes (a long).
const LONG: u16 = 4;

/// See [`LONG`], as a length.
const LONG_LEN: usize = 4;

/// A frame's start in the ring: its long's top bit (the first byte's).
const FRAME_BIT: u8 = 0x80;

/// See [`FRAME_BIT`], of the camera's x word.
const FRAME_WORD_BIT: u16 = 0x8000;

/// See [`FRAME_BIT`], of a long.
const FRAME_LONG_BIT: u32 = 0x8000_0000;

/// The frame's end in the ring (`-1`).
const END_OF_FRAME: u32 = 0xFFFF_FFFF;

/// The bits a sprite's coordinate keeps in its long (10).
const COORDINATE_BITS: u32 = 10;

/// See [`COORDINATE_BITS`]: their mask.
const COORDINATE_MASK: u32 = 0x3FF;

/// A frame marker's longs past its first (the score, the crowd's mood) a replay's measure skips.
const MARKER_TAIL: u32 = 2;

/// A frame marker's bytes (its three longs).
const MARKER_BYTES: u32 = 12;

/// The original's view's width, the Amiga's (pixels): what a replay is measured in, and past which
/// a wider simulated draw shows the other side's pictures too.
pub(crate) const SCREEN_WIDTH: i32 = 336;

/// A sprite's span left of its x a replay counts (pixels).
const SPRITE_SPAN: i32 = 16;

/// The most frames a replay's measure keeps (`GOAL_RING_BYTES / 12 + 1`).
const MAX_FRAMES: usize = GOAL_RING_LEN / 12 + 1;

/// The .HIL file's scenes (`_hilStartOfGoalsBuffer`, `_inGameHilBuffer`): kept with the match's
/// highlights, outside its state. Their count is the state's (`_numScenesInHilFile`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HilScenes(pub Box<[[u8; SCENE_LEN]; MAX_SCENES]>);

impl Default for HilScenes {
    fn default() -> Self {
        Self(Box::new([[0; SCENE_LEN]; MAX_SCENES]))
    }
}

/// What a frame writes into the goal ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Record {
    /// The frame's start: the camera's place, then the score and the crowd's mood (marker -1).
    FrameStart {
        /// The camera's x.
        x: u16,
        /// The camera's y.
        y: u16,
    },
    /// A sprite drawn: its picture, its place on the view.
    Sprite {
        /// The picture's number.
        picture: u16,
        /// Its x on the view.
        x: u16,
        /// Its y on the view.
        y: u16,
    },
    /// The frame's end, written past its last long (marker -2).
    FrameEnd,
}

/// Why the ring cannot be written or read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RingError {
    /// A ring pointer upstream reads through points nowhere.
    #[error("a highlight ring pointer points nowhere")]
    NoPointer,
    /// The ring is read or written past its end at a byte (upstream reads or writes past it).
    #[error("the highlight ring is read or written past its end at byte {0}")]
    PastRing(u32),
    /// The ring is empty (upstream divides by its size).
    #[error("the highlight ring is empty")]
    EmptyRing,
    /// A scene would be written past the .HIL's scenes (upstream writes past them).
    #[error("scene {0} is past the .HIL's {MAX_SCENES}")]
    PastScenes(u16),
}

/// The ring's pointers: its base, its end and the next frame's place.
#[derive(Debug, Clone, Copy)]
struct Ring {
    /// `_goalBasePtr`.
    base: u16,
    /// `_nextGoalPtr`.
    next: u16,
}

/// The byte a ring pointer points at.
fn byte(pointer: Pointer<RingByte>) -> Result<u16, RingError> {
    match pointer {
        Pointer::To(RingByte(at)) => Ok(at),
        Pointer::Null | Pointer::Sentinel => Err(RingError::NoPointer),
    }
}

impl Ring {
    /// The ring of `state`.
    fn of(state: &MatchState) -> Result<Self, RingError> {
        let highlights = &state.highlights;
        Ok(Self {
            base: byte(highlights.goal_base_ptr)?,
            next: byte(highlights.next_goal_ptr)?,
        })
    }

    /// `at` a long on, back at the base from the end.
    const fn step(self, at: u16) -> u16 {
        let at = at.wrapping_add(LONG);
        if at == self.next { self.base } else { at }
    }

    /// The ring's bytes from its base to its end (`_nextGoalPtr - _goalBasePtr`).
    const fn size(self) -> u32 {
        (self.next as u32).wrapping_sub(self.base as u32)
    }
}

/// The long at `at` of `state`'s ring, its bytes.
fn read(state: &MatchState, at: u16) -> Result<[u8; LONG_LEN], RingError> {
    let from = usize::from(at);
    state
        .highlights
        .goal_base
        .get(from..from + LONG_LEN)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(RingError::PastRing(u32::from(at)))
}

/// The byte at `at` of `state`'s ring.
fn first_byte(state: &MatchState, at: u16) -> Result<u8, RingError> {
    state
        .highlights
        .goal_base
        .get(usize::from(at))
        .copied()
        .ok_or(RingError::PastRing(u32::from(at)))
}

/// `long` written big-endian at `at` of `state`'s ring.
fn write(state: &mut MatchState, at: u16, long: u32) -> Result<(), RingError> {
    let from = usize::from(at);
    state
        .highlights
        .goal_base
        .get_mut(from..from + LONG_LEN)
        .ok_or(RingError::PastRing(u32::from(at)))?
        .copy_from_slice(&long.to_be_bytes());
    Ok(())
}

/// Two words written big-endian as a long.
fn words(high: u16, low: u16) -> u32 {
    (u32::from(high) << u16::BITS) | u32::from(low)
}

/// `record` written into the goal ring (upstream `SaveCoordinatesForHighlights`): a sprite's
/// long (its picture, x and y, the top bit clear) and the place moved on; a frame's start (the
/// camera's place with the top bit set, the score, the crowd's mood twice) and the frame's end
/// after it; the frame's end alone, the place kept.
///
/// # Errors
///
/// [`RingError`] when the ring's pointers point nowhere or a long is written past the ring.
pub fn save_coordinates(state: &mut MatchState, record: Record) -> Result<(), RingError> {
    let at = byte(state.highlights.current_hil_ptr)?;
    match record {
        Record::Sprite { picture, x, y } => {
            let ring = Ring::of(state)?;
            let packed = (((u32::from(picture) << COORDINATE_BITS)
                | (u32::from(x) & COORDINATE_MASK))
                << COORDINATE_BITS)
                | (u32::from(y) & COORDINATE_MASK);
            write(state, at, packed & !FRAME_LONG_BIT)?;
            state.highlights.current_hil_ptr = Pointer::To(RingByte(ring.step(at)));
        }
        Record::FrameEnd => write(state, at, END_OF_FRAME)?,
        Record::FrameStart { x, y } => {
            let ring = Ring::of(state)?;
            write(state, at, words(x | FRAME_WORD_BIT, y))?;
            let at = ring.step(at);
            state.highlights.current_hil_ptr = Pointer::To(RingByte(at));
            let result = &state.result;
            let goals = words(result.team1_total_goals, result.team2_total_goals);
            write(state, at, goals)?;
            let at = ring.step(at);
            let mood = state.animation.anim_patterns_state;
            write(state, at, words(mood, mood))?;
            let at = ring.step(at);
            state.highlights.current_hil_ptr = Pointer::To(RingByte(at));
            write(state, at, END_OF_FRAME)?;
        }
    }
    Ok(())
}

/// `at` moved `bytes` back in the ring (upstream `ring_back`).
fn ring_back(ring: Ring, at: u16, bytes: u32) -> Result<u16, RingError> {
    let size = ring.size();
    if size == 0 {
        return Err(RingError::EmptyRing);
    }
    let offset = u32::from(at).wrapping_sub(u32::from(ring.base)) % size;
    let bytes = bytes % size;
    // Faithful to the original: a ring whose end is before its base is a word's wrapped size.
    let offset = if offset >= bytes {
        offset - bytes
    } else {
        offset.wrapping_add(size).wrapping_sub(bytes)
    };
    let place = u32::from(ring.base).saturating_add(offset);
    u16::try_from(place)
        .ok()
        .filter(|&place| usize::from(place) <= GOAL_RING_LEN)
        .ok_or(RingError::PastRing(place))
}

/// The ring's newest scene kept for the .HIL file (upstream `SaveHighlightScene`): ten kept, the
/// oldest dropped; from a scene's bytes back from the next frame's place, the first frame's
/// start, a scene's bytes from it; none when no frame starts in them.
///
/// # Errors
///
/// [`RingError`] when the ring's pointers point nowhere, it is empty, it is read past its end,
/// or the scene would be past the .HIL's ten.
pub fn save_highlight_scene(
    state: &mut MatchState,
    scenes: &mut HilScenes,
) -> Result<(), RingError> {
    let count = usize::from(state.highlights.num_scenes_in_hil_file);
    // Faithful to the original: a full .HIL drops its oldest scene even when no frame is found
    // to keep.
    if count == MAX_SCENES {
        scenes.0.copy_within(1.., 0);
        state.highlights.num_scenes_in_hil_file -= 1;
    }
    let ring = Ring::of(state)?;
    let current = byte(state.highlights.current_hil_ptr)?;
    let mut at = ring_back(ring, current, GOAL_SCENE_BYTES)?;
    let mut scanned = 0;
    loop {
        if scanned == GOAL_SCENE_BYTES {
            return Ok(());
        }
        scanned += u32::from(LONG);
        at = ring.step(at);
        if first_byte(state, at)? & FRAME_BIT != 0 {
            break;
        }
    }
    let slot = state.highlights.num_scenes_in_hil_file;
    let scene = scenes
        .0
        .get_mut(usize::from(slot))
        .ok_or(RingError::PastScenes(slot))?;
    for long in scene.as_chunks_mut::<LONG_LEN>().0 {
        *long = read(state, at)?;
        at = ring.step(at);
    }
    state.highlights.num_scenes_in_hil_file = slot + 1;
    Ok(())
}

/// The instant replay's switch (upstream `HandleInstantReplayStateSwitch`): with none under way,
/// started at the first frame after the next frame's place (the match's own ring's as long as
/// a 4:3 view's); a running one paused, a paused one run.
///
/// # Errors
///
/// [`RingError`] when the ring's pointers point nowhere or it is read past its end.
pub fn handle_instant_replay_state_switch(
    state: &mut MatchState,
    rules: &MatchRules,
) -> Result<(), RingError> {
    match state.replay.replay_state {
        ReplayState::None => {}
        ReplayState::Running => {
            state.replay.replay_state = ReplayState::Paused;
            return Ok(());
        }
        ReplayState::Paused => {
            state.replay.replay_state = ReplayState::Running;
            return Ok(());
        }
        ReplayState::Started | ReplayState::Other(_) => return Ok(()),
    }
    let ring = Ring::of(state)?;
    let size = ring.size();
    let mut at = byte(state.highlights.current_hil_ptr)?;
    let mut scanned = 0;
    loop {
        if scanned == size {
            return Ok(());
        }
        scanned = scanned.wrapping_add(u32::from(LONG));
        at = ring.step(at);
        if first_byte(state, at)? & FRAME_BIT != 0 {
            break;
        }
    }
    if ring.base == 0 {
        at = start_as_4_3(state, rules, ring, at)?;
    }
    state.highlights.current_goal_ptr = Pointer::To(RingByte(at));
    state.replay.replay_state = ReplayState::Started;
    Ok(())
}

/// The replay's first frame from `oldest`, as long as a 4:3 view's (upstream
/// `replay_start_as_4_3`): each frame costs its marker's three longs and a long for each sprite
/// drawn in the view's middle 336 pixels; the oldest frames go until the rest fits a scene.
fn start_as_4_3(
    state: &MatchState,
    rules: &MatchRules,
    ring: Ring,
    oldest: u16,
) -> Result<u16, RingError> {
    let low = (i32::from(rules.view.width) - SCREEN_WIDTH) / 2;
    let high = low + SCREEN_WIDTH;
    let current = byte(state.highlights.current_hil_ptr)?;
    let longs = ring.size() / u32::from(LONG);
    let mut frames: Vec<(u16, u32)> = Vec::new();
    let mut total = 0u32;
    let mut skip = 0;
    let mut at = oldest;
    let mut steps = 0;
    while at != current && steps < longs {
        let long = u32::from_be_bytes(read(state, at)?);
        if skip != 0 {
            skip -= 1;
        } else if long & FRAME_LONG_BIT != 0 && long != END_OF_FRAME {
            if frames.len() == MAX_FRAMES {
                break;
            }
            frames.push((at, MARKER_BYTES));
            total += MARKER_BYTES;
            skip = MARKER_TAIL;
        } else if long & FRAME_LONG_BIT == 0
            && let Some((_, cost)) = frames.last_mut()
        {
            let x = i32::try_from((long >> COORDINATE_BITS) & COORDINATE_MASK).expect("10 bits");
            if x + SPRITE_SPAN > low && x < high {
                *cost += u32::from(LONG);
                total += u32::from(LONG);
            }
        }
        at = ring.step(at);
        steps += 1;
    }
    let mut first = 0;
    while first + 1 < frames.len() && total > GOAL_SCENE_BYTES {
        total -= frames[first].1;
        first += 1;
    }
    Ok(frames.get(first).map_or(oldest, |&(at, _)| at))
}

#[cfg(test)]
mod tests {
    use super::super::rules::SimView;
    use super::*;

    /// A ring of the match's own: its base the ring's start, its end the ring's.
    fn ring_state() -> MatchState {
        let mut state = MatchState::default();
        let end = u16::try_from(GOAL_RING_LEN).expect("38000");
        state.highlights.goal_base_ptr = Pointer::To(RingByte(0));
        state.highlights.next_goal_ptr = Pointer::To(RingByte(end));
        state.highlights.current_hil_ptr = Pointer::To(RingByte(0));
        state
    }

    fn long(state: &MatchState, at: u16) -> u32 {
        u32::from_be_bytes(read(state, at).expect("in the ring"))
    }

    #[test]
    fn a_frame_starts_with_the_camera_the_score_and_the_mood() {
        let mut state = ring_state();
        state.result.team1_total_goals = 2;
        state.result.team2_total_goals = 3;
        state.animation.anim_patterns_state = 7;
        save_coordinates(&mut state, Record::FrameStart { x: 10, y: 20 }).expect("written");
        assert_eq!(long(&state, 0), 0x800A_0014);
        assert_eq!(long(&state, 4), 0x0002_0003);
        assert_eq!(long(&state, 8), 0x0007_0007);
        assert_eq!(long(&state, 12), END_OF_FRAME);
        assert_eq!(state.highlights.current_hil_ptr, Pointer::To(RingByte(12)));
    }

    #[test]
    fn a_sprite_s_long_packs_its_picture_and_place() {
        let mut state = ring_state();
        let sprite = Record::Sprite {
            picture: 0x7FF,
            x: 0x401,
            y: 0x7FF,
        };
        save_coordinates(&mut state, sprite).expect("written");
        assert_eq!(long(&state, 0), 0x7FF0_07FF);
        assert_eq!(state.highlights.current_hil_ptr, Pointer::To(RingByte(4)));
        save_coordinates(&mut state, Record::FrameEnd).expect("written");
        assert_eq!(long(&state, 4), END_OF_FRAME);
        assert_eq!(state.highlights.current_hil_ptr, Pointer::To(RingByte(4)));
    }

    #[test]
    fn the_ring_wraps_at_its_end() {
        let mut state = ring_state();
        state.highlights.next_goal_ptr = Pointer::To(RingByte(8));
        state.highlights.current_hil_ptr = Pointer::To(RingByte(4));
        save_coordinates(&mut state, Record::FrameStart { x: 0, y: 0 }).expect("written");
        assert_eq!(state.highlights.current_hil_ptr, Pointer::To(RingByte(0)));
        assert_eq!(long(&state, 0), END_OF_FRAME);
        assert_eq!(long(&state, 4), 0);
        state.highlights.current_hil_ptr =
            Pointer::To(RingByte(u16::try_from(GOAL_RING_LEN - 2).expect("in")));
        assert!(matches!(
            save_coordinates(&mut state, Record::FrameEnd),
            Err(RingError::PastRing(_))
        ));
        state.highlights.current_hil_ptr = Pointer::Null;
        assert_eq!(
            save_coordinates(&mut state, Record::FrameEnd),
            Err(RingError::NoPointer)
        );
    }

    #[test]
    fn ring_back_wraps_from_the_base() {
        let ring = Ring {
            base: 100,
            next: 200,
        };
        assert_eq!(ring_back(ring, 150, 30), Ok(120));
        assert_eq!(ring_back(ring, 110, 30), Ok(180));
        assert_eq!(ring_back(ring, 110, 130), Ok(180));
        assert_eq!(
            ring_back(Ring { base: 5, next: 5 }, 5, 1),
            Err(RingError::EmptyRing)
        );
    }

    #[test]
    fn a_scene_starts_at_its_first_frame() {
        let mut state = ring_state();
        let mut scenes = HilScenes::default();
        save_highlight_scene(&mut state, &mut scenes).expect("no frame");
        assert_eq!(state.highlights.num_scenes_in_hil_file, 0);
        state.highlights.goal_base[8] = FRAME_BIT;
        state.highlights.goal_base[9] = 1;
        let back = u16::try_from(SCENE_LEN).expect("19000");
        state.highlights.current_hil_ptr = Pointer::To(RingByte(back));
        save_highlight_scene(&mut state, &mut scenes).expect("a scene");
        assert_eq!(state.highlights.num_scenes_in_hil_file, 1);
        assert_eq!(scenes.0[0][..2], [FRAME_BIT, 1]);
    }

    #[test]
    fn ten_scenes_drop_the_oldest() {
        let mut state = ring_state();
        let mut scenes = HilScenes::default();
        for (at, scene) in scenes.0.iter_mut().enumerate() {
            scene[0] = u8::try_from(at).expect("10");
        }
        state.highlights.num_scenes_in_hil_file = u16::try_from(MAX_SCENES).expect("10");
        save_highlight_scene(&mut state, &mut scenes).expect("no frame");
        assert_eq!(
            usize::from(state.highlights.num_scenes_in_hil_file),
            MAX_SCENES - 1
        );
        state.highlights.num_scenes_in_hil_file = u16::try_from(MAX_SCENES).expect("10");
        for (at, scene) in scenes.0.iter_mut().enumerate() {
            scene[0] = u8::try_from(at).expect("10");
        }
        state.highlights.goal_base[SCENE_LEN + LONG_LEN] = FRAME_BIT;
        save_highlight_scene(&mut state, &mut scenes).expect("a scene");
        assert_eq!(scenes.0[0][0], 1);
        assert_eq!(scenes.0[8][0], 9);
        assert_eq!(scenes.0[MAX_SCENES - 1][0], FRAME_BIT);
        assert_eq!(
            usize::from(state.highlights.num_scenes_in_hil_file),
            MAX_SCENES
        );
        state.highlights.num_scenes_in_hil_file = 11;
        assert_eq!(
            save_highlight_scene(&mut state, &mut scenes),
            Err(RingError::PastScenes(11))
        );
    }

    #[test]
    fn the_replay_switch_starts_pauses_and_runs() {
        let mut state = ring_state();
        handle_instant_replay_state_switch(&mut state, &MatchRules::default()).expect("none");
        assert_eq!(state.replay.replay_state, ReplayState::None);
        state.highlights.goal_base[16] = FRAME_BIT;
        handle_instant_replay_state_switch(&mut state, &MatchRules::default()).expect("started");
        assert_eq!(state.replay.replay_state, ReplayState::Started);
        assert_eq!(state.highlights.current_goal_ptr, Pointer::To(RingByte(16)));
        state.replay.replay_state = ReplayState::Running;
        handle_instant_replay_state_switch(&mut state, &MatchRules::default()).expect("paused");
        assert_eq!(state.replay.replay_state, ReplayState::Paused);
        handle_instant_replay_state_switch(&mut state, &MatchRules::default()).expect("run");
        assert_eq!(state.replay.replay_state, ReplayState::Running);
        state.replay.replay_state = ReplayState::Started;
        handle_instant_replay_state_switch(&mut state, &MatchRules::default()).expect("kept");
        assert_eq!(state.replay.replay_state, ReplayState::Started);
    }

    #[test]
    fn a_replay_s_measure_keeps_every_frame_the_ring_holds() {
        // A marker every three longs: the most frames the ring holds, the newest kept.
        let mut state = ring_state();
        let frame = u16::try_from(MARKER_BYTES).expect("12");
        let end = u16::try_from(GOAL_RING_LEN).expect("38000");
        for at in (0..end - LONG).step_by(usize::from(frame)) {
            write(&mut state, at, FRAME_LONG_BIT).expect("in the ring");
        }
        state.highlights.current_hil_ptr = Pointer::To(RingByte(end - LONG));
        let ring = Ring::of(&state).expect("a ring");
        let kept = GOAL_SCENE_BYTES / MARKER_BYTES;
        let frames = u32::from(end - LONG).div_ceil(MARKER_BYTES);
        let first = u16::try_from((frames - kept) * MARKER_BYTES).expect("in the ring");
        assert_eq!(
            start_as_4_3(&state, &MatchRules::default(), ring, 0),
            Ok(first)
        );
    }

    #[test]
    fn a_replay_s_measure_stops_after_the_ring_s_longs() {
        // The next frame's place never met (unaligned): the measure stops after the ring's
        // longs, one short of the frame's sprite that would make it past a scene's bytes.
        let mut state = ring_state();
        let uncounted = 0x000F_FC00u32.to_be_bytes();
        for long in state.highlights.goal_base.as_chunks_mut::<LONG_LEN>().0 {
            *long = uncounted;
        }
        write(&mut state, 0, 0).expect("in the ring");
        write(&mut state, LONG, FRAME_LONG_BIT).expect("in the ring");
        let counted = (GOAL_SCENE_BYTES - 2 * MARKER_BYTES) / u32::from(LONG);
        for sprite in 0..u16::try_from(counted).expect("4744") {
            write(&mut state, 4 * LONG + sprite * LONG, 0).expect("in the ring");
        }
        let second = 36_000;
        write(&mut state, second, FRAME_LONG_BIT).expect("in the ring");
        state.highlights.current_hil_ptr = Pointer::To(RingByte(2));
        let ring = Ring::of(&state).expect("a ring");
        assert_eq!(
            start_as_4_3(&state, &MatchRules::default(), ring, 0),
            Ok(LONG)
        );
    }

    #[test]
    fn a_replay_is_as_long_as_a_4_3_view_s() {
        // Two frames: the first's marker and a scene's worth of sprites at the view's left
        // (the ring's zero longs), then the second's marker.
        let mut state = ring_state();
        let second = u16::try_from(SCENE_LEN + 2 * LONG_LEN + 4).expect("in the ring");
        for at in [0, second] {
            write(&mut state, at, FRAME_LONG_BIT).expect("in the ring");
        }
        state.highlights.current_hil_ptr = Pointer::To(RingByte(second + 3 * LONG));
        let ring = Ring::of(&state).expect("a ring");
        assert_eq!(
            start_as_4_3(&state, &MatchRules::default(), ring, 0),
            Ok(second)
        );
        let wide = MatchRules {
            view: SimView {
                width: 1136,
                height: 272,
                draw_width: 1136,
            },
            ..MatchRules::default()
        };
        assert_eq!(start_as_4_3(&state, &wide, ring, 0), Ok(0));
        assert_eq!(
            start_as_4_3(&state, &MatchRules::default(), ring, 2),
            Err(RingError::PastRing(
                u32::try_from(GOAL_RING_LEN - 2).expect("in")
            ))
        );
    }
}
