//! A match's highlights kept as upstream saves them (docs/PLAN.md M8 #3e; upstream
//! src/highlight.c `SetHilFileHeader` at the match's end, src/save_format_json.c
//! `SaveJson_WriteHighlights` and `emit_scene`): the file's header (its signature and size, both
//! in-game teams, the game's name and round, the goals kept, the match's goals, its pitch, its
//! bench, the rate it was played at) and each kept scene's frames read from its slot, as the
//! highlights' JSON (`hil_resource::JsonHilFile`). Their replay is the view's.

use openswos_common::FixedName;
use openswos_game_style::GameStyle;
use openswos_hil_resource::{JSON_GAME_NAME_LEN, JsonFrame, JsonHilFile, JsonScene, JsonSprite};
use openswos_save_json_resource::SchemaVersion;

use super::super::match_engine::highlight::{HilScenes, SCENE_LEN};
use super::super::match_engine::start::Pitch;
use super::super::match_engine::state::MatchState;

/// The highlights file's first long word (`K_HIL_FILE_SIG`).
pub const HIL_SIGNATURE: u32 = 0x0000_000C;

/// The highlights file's most bytes (`K_HIL_FILE_MAXSZ`: its header's 2254 and ten scenes of
/// 19000).
pub const HIL_MAX_SIZE: u32 = 192_254;

/// The bytes of the game's name and round the header copies (`SetHilFileHeader`'s 40).
pub const GAME_NAME_COPIED: usize = 40;

/// A slot's entry's bytes (a big-endian long).
const ENTRY: usize = 4;

/// A frame's start's bytes: its camera, its score, its crowd's mood.
const FRAME_START: usize = 12;

/// A frame's start's flag (an entry's top bit), its camera's x's bits.
const FRAME_FLAG: u32 = 0x8000_0000;

/// See [`FRAME_FLAG`].
const CAMERA_X_BITS: u32 = 0x7FFF;

/// A scene's end (`0xFFFFFFFF`).
const SCENE_END: u32 = u32::MAX;

/// A word's bits, a sprite's picture's, a coordinate's.
const WORD_BITS: u32 = 16;

/// See [`WORD_BITS`].
const PICTURE_SHIFT: u32 = 20;

/// See [`WORD_BITS`].
const PICTURE_BITS: u32 = 0xFFF;

/// See [`WORD_BITS`].
const X_SHIFT: u32 = 10;

/// See [`WORD_BITS`].
const COORDINATE_BITS: u32 = 0x3FF;

/// A pitch's picture's shift in its word (`_pitchNumberAndType`'s high byte).
const PICTURE_BYTE: u16 = 8;

/// The highlights of the match `state` ended with (`SetHilFileHeader`, then
/// `SaveJson_WriteHighlights`): its kept scenes `scenes` (the state's count of them), both
/// in-game teams, the game's name and round (`_gameName`, `_gameRound`: the view's text, its
/// first 40 bytes each), the match's goals, its `pitch`, its bench (`_gameMaxSubstitutes`), the
/// rate `style` plays at.
#[must_use]
pub fn highlights(
    state: &MatchState,
    (scenes, style): (&HilScenes, &dyn GameStyle),
    (game_name, game_round): (&[u8], &[u8]),
    (pitch, max_substitutes): (Pitch, u16),
) -> JsonHilFile {
    let kept = state.highlights.num_scenes_in_hil_file;
    let name = |text: &[u8]| {
        let mut bytes = [0; JSON_GAME_NAME_LEN];
        let copied = text.len().min(GAME_NAME_COPIED);
        bytes[..copied].copy_from_slice(&text[..copied]);
        FixedName::from_bytes(bytes)
    };
    let surface = u16::try_from(pitch.surface.index()).expect("seven surfaces");
    JsonHilFile {
        schema_version: SchemaVersion,
        file_kind: openswos_hil_resource::HighlightsKind,
        signature: HIL_SIGNATURE,
        max_size: HIL_MAX_SIZE,
        top_team: state.teams.top_team_in_game.clone(),
        bottom_team: state.teams.bottom_team_in_game.clone(),
        game_name: name(game_name),
        game_round: name(game_round),
        num_goals: kept,
        team_1_goals: state.flow.stats_team1_goals,
        team_2_goals: state.flow.stats_team2_goals,
        pitch_number: u16::from(pitch.picture) << PICTURE_BYTE | surface,
        max_substitutes,
        replay_fps: Some(u32::from(style.frames_per_second())),
        scenes: scenes
            .0
            .iter()
            .take(usize::from(kept))
            .map(json_scene)
            .collect(),
    }
}

/// A scene's frames read from its slot (`emit_scene`): its big-endian entries in turn, a
/// frame's start (the top bit: its camera, then its score and its crowd's mood, the mood's word
/// the high half of its long) a new frame, a sprite (its picture, x and y) the current frame's
/// (before any start, a made-up frame's), up to the scene's end; the slot's bytes past the end
/// kept as they are.
#[must_use]
pub fn json_scene(slot: &[u8; SCENE_LEN]) -> JsonScene {
    let long = |at: usize| {
        slot.get(at..at + ENTRY)
            .and_then(|bytes| <[u8; ENTRY]>::try_from(bytes).ok())
            .map_or(0, u32::from_be_bytes)
    };
    let mut frames: Vec<JsonFrame> = Vec::new();
    let mut end = SCENE_LEN;
    let mut at = 0;
    while at + ENTRY <= SCENE_LEN {
        let entry = long(at);
        if entry == SCENE_END {
            end = at + ENTRY;
            break;
        }
        if entry & FRAME_FLAG != 0 {
            let score = long(at + ENTRY);
            let mood = long(at + 2 * ENTRY);
            frames.push(JsonFrame {
                cam_x: low_word((entry >> WORD_BITS) & CAMERA_X_BITS),
                cam_y: low_word(entry),
                team_1_goals: low_word(score >> WORD_BITS),
                team_2_goals: low_word(score),
                anim_patterns_state: low_word(mood >> WORD_BITS),
                synthetic_no_frame_marker: None,
                sprites: Vec::new(),
            });
            at += FRAME_START;
        } else {
            if frames.is_empty() {
                frames.push(JsonFrame {
                    synthetic_no_frame_marker: Some(true),
                    ..JsonFrame::default()
                });
            }
            let field = |shift: u32, bits: u32| low_word((entry >> shift) & bits);
            if let Some(frame) = frames.last_mut() {
                frame.sprites.push(JsonSprite {
                    index: field(PICTURE_SHIFT, PICTURE_BITS),
                    x: field(X_SHIFT, COORDINATE_BITS),
                    y: field(0, COORDINATE_BITS),
                });
            }
            at += ENTRY;
        }
    }
    JsonScene {
        frames,
        eos_offset: u32::try_from(end).expect("a slot's offset"),
        trailing: slot.get(end..).unwrap_or_default().to_vec(),
    }
}

/// A long's low word.
const fn low_word(long: u32) -> u16 {
    let [_, _, high, low] = long.to_be_bytes();
    u16::from_be_bytes([high, low])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slot of `entries` from its start, the rest `fill`.
    fn slot_of(entries: &[u32], fill: u8) -> [u8; SCENE_LEN] {
        let mut slot = [fill; SCENE_LEN];
        for (at, entry) in entries.iter().enumerate() {
            slot[at * ENTRY..(at + 1) * ENTRY].copy_from_slice(&entry.to_be_bytes());
        }
        slot
    }

    #[test]
    fn a_scene_s_frames_are_read_to_its_end() {
        // A sprite before any start, a frame (camera 0x1234 flagged, y 0x56; 2-1; mood 7 in
        // the high half) of two sprites, the end, the slot's bytes past it.
        let sprite = (5 << PICTURE_SHIFT) | (300 << X_SHIFT) | 200;
        let entries = [
            sprite,
            FRAME_FLAG | (0x1234 << WORD_BITS) | 0x56,
            (2 << WORD_BITS) | 1,
            (7 << WORD_BITS) | 7,
            sprite,
            0x7FF_FFFF,
            SCENE_END,
        ];
        let scene = json_scene(&slot_of(&entries, 9));
        assert_eq!(scene.frames.len(), 2);
        let made_up = &scene.frames[0];
        assert_eq!(made_up.synthetic_no_frame_marker, Some(true));
        assert_eq!(
            made_up.sprites,
            [JsonSprite {
                index: 5,
                x: 300,
                y: 200
            }]
        );
        let frame = &scene.frames[1];
        assert_eq!(
            (
                frame.cam_x,
                frame.cam_y,
                frame.team_1_goals,
                frame.team_2_goals
            ),
            (0x1234, 0x56, 2, 1)
        );
        assert_eq!(frame.anim_patterns_state, 7);
        assert_eq!(frame.synthetic_no_frame_marker, None);
        assert_eq!(frame.sprites.len(), 2);
        assert_eq!(
            frame.sprites[1],
            JsonSprite {
                index: 0x7F,
                x: 0x3FF,
                y: 0x3FF
            }
        );
        let end = entries.len() * ENTRY;
        assert_eq!(scene.eos_offset, u32::try_from(end).expect("an offset"));
        assert_eq!(scene.trailing, vec![9; SCENE_LEN - end]);
    }

    #[test]
    fn a_scene_of_no_end_is_read_to_its_slot_s_end() {
        let scene = json_scene(&slot_of(&[], 0));
        assert_eq!(
            scene.eos_offset,
            u32::try_from(SCENE_LEN).expect("an offset")
        );
        assert!(scene.trailing.is_empty());
        assert_eq!(
            scene.frames.len(),
            1,
            "zero entries: sprites of a made-up frame"
        );
        assert_eq!(scene.frames[0].sprites.len(), SCENE_LEN / ENTRY);
    }
}
