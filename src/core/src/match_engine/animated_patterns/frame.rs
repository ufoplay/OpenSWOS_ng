//! The crowd's frame (upstream src/animated_patterns.c `DrawAnimatedPatterns`' simulation half):
//! the crowd's mood by the play (a goal's cheers by the stand of the team that scored, still for
//! the other, the kick-off's wait, in play, out of play; an instant replay's kept), then the
//! patterns of the stand in sight: each one animating drawn once and done, the free ones filled
//! by a draw of the stand's fan tiles, each tile turned from still to animated or back as the
//! mood wants (a wider simulated view's mirror too). Drawing the tiles
//! (`drawPatternFromIndex`, `set_drawn_tile`) is the view's.

use thiserror::Error;

use super::super::camera::sim_draw_camera_x;
use super::super::game_types::{GameState, PlayState};
use super::super::portable::{Pointer, TeamSide, TileSlot};
use super::super::random::rand;
use super::super::rules::MatchRules;
use super::super::state::{MatchState, PITCH_DAT_BUFFER_TOP_FANS_LEN};
use super::{LAST_FAN_TILE, NO_PATTERN};

/// The crowd's moods (`_animPatternsState`): none, out of play, the greatest cheers, the middle
/// cheers, still for the other team's goal, the cheers fading, before the kick-off, in play.
const BALL_OUT_OF_PLAY: u16 = 1;

/// See [`BALL_OUT_OF_PLAY`].
const GREATEST_CHEERS: u16 = 2;

/// See [`BALL_OUT_OF_PLAY`].
const MIDDLE_CHEERS: u16 = 3;

/// See [`BALL_OUT_OF_PLAY`].
const BE_STILL: u16 = 4;

/// See [`BALL_OUT_OF_PLAY`].
const CHEERS_FADING: u16 = 5;

/// See [`BALL_OUT_OF_PLAY`].
const HASNT_STARTED: u16 = 6;

/// See [`BALL_OUT_OF_PLAY`].
const IN_PROGRESS: u16 = 7;

/// A goal's cheers' frames: the greatest's end, the middle's, the fading's, the whole.
const GREATEST_END: u16 = 25;

/// See [`GREATEST_END`].
const MIDDLE_END: u16 = 200;

/// See [`GREATEST_END`].
const FADING_END: u16 = 225;

/// See [`GREATEST_END`].
const CHEERS_END: u16 = 300;

/// The camera's y from which the bottom stand is the one in sight.
const LOWER_HALF: i16 = 440;

/// The camera's y below which the top stand is in sight, and from which the bottom one.
const TOP_STAND_SIGHT: i16 = 64;

/// See [`TOP_STAND_SIGHT`].
const BOTTOM_STAND_SIGHT: i16 = 544;

/// The patterns.
const PATTERNS: u16 = 8;

/// The tick's bits a mood animates by, and above which it does: by a mood's (bits, threshold).
const OUT_OF_PLAY_TICKS: (u16, u16) = (31, 25);

/// See [`OUT_OF_PLAY_TICKS`].
const MIDDLE_TICKS: (u16, u16) = (0xF, 4);

/// See [`OUT_OF_PLAY_TICKS`].
const STILL_TICKS: (u16, u16) = (31, 15);

/// See [`OUT_OF_PLAY_TICKS`].
const WAIT_TICKS: (u16, u16) = (0x1F, 0xF);

/// See [`OUT_OF_PLAY_TICKS`].
const PLAY_TICKS: (u16, u16) = (0x1F, 0x19);

/// The patterns a mood fills each frame: few, some, many (every free one of the [`PATTERNS`]).
const FEW: u16 = 1;

/// See [`FEW`].
const SOME: u16 = 5;

/// See [`FEW`].
const MANY: u16 = 8;

/// The draws' table's entries, and the draw's span of them.
const TABLE: u16 = 64;

/// See [`TABLE`].
const TABLE_SPAN: u16 = 63;

/// The shift of a draw times a span to its pick.
const DRAW_SHIFT: u32 = 8;

/// The stands' first fan sprites' offsets from a draw: the top's, the bottom's.
const TOP_FANS: i16 = 21;

/// See [`TOP_FANS`].
const BOTTOM_FANS: i16 = 1071;

/// The top stand's draws the other team's fans make: still when the other team scored.
const OTHER_FANS: std::ops::Range<i16> = 21..42;

/// A stand's row's columns, the pitch's row's, and the shift of the camera's x to a column.
const STAND_COLUMNS: i16 = 21;

/// See [`STAND_COLUMNS`].
const PITCH_COLUMNS: i16 = 42;

/// See [`STAND_COLUMNS`].
const COLUMN_SHIFT: u32 = 4;

/// The pitch's tile slots.
const PITCH_TILES: i16 = 2310;

/// The pitch's slots of the stands' fans (upstream src/sim_state.c's regions): the top's first,
/// the bottom's.
const TOP_FANS_FIRST: i16 = 42;

/// See [`TOP_FANS_FIRST`].
const BOTTOM_FANS_FIRST: i16 = 2142;

/// The Amiga's view's width: a wider simulated draw mirrors the stands' right half.
const SCREEN_WIDTH: i32 = 336;

/// Why the crowd's frame cannot be run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PatternsError {
    /// The restart's team is the -1 sentinel (upstream reads through it).
    #[error("the restart's team is the -1 sentinel")]
    SentinelTeam,
    /// A pattern's slot is past the pitch's (upstream panics, reason 0x2772).
    #[error("pattern slot {0} is past the pitch's (upstream panic 0x2772)")]
    PastPitch(i16),
}

/// The fan tile slot of the pitch's slot `slot`, none for a slot not the stands'. Faithful to the
/// original: the pitch's other slots hold no fan tile.
fn fan_slot(state: &mut MatchState, slot: i16) -> Option<&mut TileSlot> {
    let animation = &mut state.animation;
    let fans = PITCH_DAT_BUFFER_TOP_FANS_LEN;
    let from = |first: i16| {
        usize::try_from(slot.wrapping_sub(first))
            .ok()
            .filter(|&at| at < fans)
    };
    if let Some(at) = from(TOP_FANS_FIRST) {
        return animation.pitch_dat_buffer_top_fans.get_mut(at);
    }
    from(BOTTOM_FANS_FIRST).and_then(|at| animation.pitch_dat_buffer_bottom_fans.get_mut(at))
}

/// The fan tile of `slot` turned as `animate` wants: a still (odd) tile to its animated one, an
/// animated (even) one to its still one; whether it turned.
fn turn(slot: &mut TileSlot, animate: bool) -> bool {
    let Some(tile) = slot.0 else {
        return false;
    };
    if tile == 0 || tile > LAST_FAN_TILE {
        return false;
    }
    let still = tile % 2 != 0;
    if still != animate {
        return false;
    }
    slot.0 = Some(if still { tile + 1 } else { tile - 1 });
    true
}

/// Two of the draws' table's entries swapped by two draws (upstream
/// `swapTwoRandomIndicesFromAnimPatternsTable`).
fn swap_two(state: &mut MatchState, rules: &MatchRules) {
    let first = usize::from(rand(state, rules).wrapping_mul(TABLE_SPAN) >> DRAW_SHIFT);
    let second = usize::from(rand(state, rules).wrapping_mul(TABLE_SPAN) >> DRAW_SHIFT);
    state
        .animation
        .anim_patterns_random_table
        .swap(first, second);
}

/// The crowd's mood this frame, none for no update: its state's code, the patterns it fills,
/// whether it animates.
fn mood(state: &mut MatchState, rules: &MatchRules) -> Result<Option<u16>, PatternsError> {
    let animation = &mut state.animation;
    if state.replay.replay_state != 0 {
        if animation.anim_patterns_state == 0 {
            return Ok(None);
        }
        animation.other_team_scored = 0;
        if !(BALL_OUT_OF_PLAY..=IN_PROGRESS).contains(&animation.anim_patterns_state) {
            animation.anim_patterns_state = 0;
            return Ok(None);
        }
        return Ok(Some(animation.anim_patterns_state));
    }
    animation.anim_patterns_state = 0;
    if rules.training {
        return Ok(None);
    }
    if animation.patterns_goal_counter != 0 {
        animation.patterns_goal_counter = animation.patterns_goal_counter.wrapping_add(1);
        if animation.patterns_goal_counter >= CHEERS_END {
            animation.patterns_goal_counter = 0;
        }
    } else if state.crowd.goal_counter != 0 {
        animation.patterns_goal_counter = 1;
    }
    if animation.show_fans_counter != 0 {
        animation.show_fans_counter -= 1;
    }
    animation.other_team_scored = 0;
    if animation.show_fans_counter != 0 {
        return Ok(Some(HASNT_STARTED));
    }
    if PlayState::of_word(state.flow.game_state_pl) == Some(PlayState::InProgress) {
        return Ok(Some(IN_PROGRESS));
    }
    if GameState::of_word(state.flow.game_state) == Some(GameState::KeeperHoldsBall) {
        // Faithful to the original: the restart's team's controlled player is read, then
        // ignored.
        if state.ball.last_team_played_before_break == Pointer::Sentinel {
            return Err(PatternsError::SentinelTeam);
        }
        return Ok(Some(IN_PROGRESS));
    }
    let counter = animation.patterns_goal_counter;
    if counter == 0 {
        return Ok(Some(BALL_OUT_OF_PLAY));
    }
    // The stand at the camera's half cheers when its fans' team scored. The top stand is fan
    // group A, coloured with the bottom team unless the sides are swapped: the top half asks
    // for the bottom team, the bottom half for the top one, a swap turns both round (SWOS2
    // sub_12F720, swos.asm DrawAnimatedPatterns).
    let lower = state.camera.camera_y.whole() > LOWER_HALF;
    let fans = if lower != rules.fans_sides_swapped {
        TeamSide::Top
    } else {
        TeamSide::Bottom
    };
    if state.ball.team_scored_game_ptr != Pointer::To(fans) {
        return Ok(Some(BE_STILL));
    }
    Ok(Some(if counter < GREATEST_END {
        GREATEST_CHEERS
    } else if counter < MIDDLE_END {
        MIDDLE_CHEERS
    } else if counter < FADING_END {
        CHEERS_FADING
    } else {
        BALL_OUT_OF_PLAY
    }))
}

/// Whether the tick animates by `(bits, threshold)`: its bits above the threshold.
fn animates(state: &MatchState, (bits, threshold): (u16, u16)) -> u16 {
    let ticks = state.clock.current_game_tick & bits;
    if ticks <= threshold { 0 } else { ticks }
}

/// The crowd's frame (upstream `DrawAnimatedPatterns`).
///
/// # Errors
///
/// [`PatternsError`] when upstream reads through the restart's team's sentinel or a pattern's
/// slot past the pitch's.
pub fn draw_animated_patterns(
    state: &mut MatchState,
    rules: &MatchRules,
) -> Result<(), PatternsError> {
    let Some(mood) = mood(state, rules)? else {
        return Ok(());
    };
    let (fills, animate) = match mood {
        BALL_OUT_OF_PLAY => (SOME, animates(state, OUT_OF_PLAY_TICKS)),
        GREATEST_CHEERS => (MANY, 1),
        MIDDLE_CHEERS => (MANY, animates(state, MIDDLE_TICKS)),
        BE_STILL => {
            state.animation.other_team_scored = 1;
            (FEW, animates(state, STILL_TICKS))
        }
        CHEERS_FADING => (MANY, 0),
        HASNT_STARTED => (MANY, animates(state, WAIT_TICKS)),
        _ => (FEW, animates(state, PLAY_TICKS)),
    };
    let animation = &mut state.animation;
    animation.anim_patterns_state = mood;
    animation.pattern_static = animate;
    let mirrored = rules.view.draw_width > SCREEN_WIDTH;
    for (pattern, countdown) in (0..PATTERNS).zip((0..PATTERNS).rev()) {
        let at = usize::from(pattern);
        if state.animation.animated_patterns[at].cast_signed() >= 0 {
            state.animation.animated_patterns[at] = NO_PATTERN;
            continue;
        }
        if fills <= countdown {
            continue;
        }
        fill(state, rules, (at, animate != 0), mirrored)?;
    }
    Ok(())
}

/// Pattern `at` filled by a draw of the stand in sight's fan tiles, turned as `animate` wants
/// (and its mirror in a wider view): none from the pitch's middle.
fn fill(
    state: &mut MatchState,
    rules: &MatchRules,
    (at, animate): (usize, bool),
    mirrored: bool,
) -> Result<(), PatternsError> {
    let animation = &mut state.animation;
    animation.anim_patterns_index = animation.anim_patterns_index.wrapping_add(1);
    if animation.anim_patterns_index >= TABLE {
        animation.anim_patterns_index = 0;
    }
    let camera_y = state.camera.camera_y.whole();
    let top = camera_y < TOP_STAND_SIGHT;
    if !top && camera_y < BOTTOM_STAND_SIGHT {
        return Ok(());
    }
    swap_two(state, rules);
    let animation = &state.animation;
    let drawn = i16::from(
        animation.anim_patterns_random_table[usize::from(animation.anim_patterns_index)]
            .cast_signed(),
    );
    let mut animate = animate;
    let fan = if top {
        if animation.other_team_scored != 0 && OTHER_FANS.contains(&drawn) {
            animate = false;
        }
        drawn.wrapping_add(TOP_FANS)
    } else {
        drawn.wrapping_add(BOTTOM_FANS)
    };
    let (row, column) = (fan / STAND_COLUMNS, fan % STAND_COLUMNS);
    let offset = sim_draw_camera_x(state, rules.view) >> COLUMN_SHIFT;
    let slot = row
        .wrapping_mul(PITCH_COLUMNS)
        .wrapping_add(column)
        .wrapping_add(offset);
    if !(0..PITCH_TILES).contains(&slot) {
        return Err(PatternsError::PastPitch(slot));
    }
    let Some(tile) = fan_slot(state, slot) else {
        return Ok(());
    };
    if !turn(tile, animate) {
        return Ok(());
    }
    state.animation.animated_patterns[at] = slot.cast_unsigned();
    if mirrored {
        let column = slot % PITCH_COLUMNS + STAND_COLUMNS;
        if column < PITCH_COLUMNS
            && let Some(mirror) = fan_slot(state, (slot / PITCH_COLUMNS) * PITCH_COLUMNS + column)
        {
            turn(mirror, animate);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::super::state::ANIMATED_PATTERNS_LEN;
    use super::*;
    use openswos_math::Fixed;

    /// A drawn entry the bottom stand's fan 84 makes: the pitch's first row past its last.
    const PAST_THE_PITCH: u8 = 84;

    /// A state in play in sight of the bottom stand, its last pattern free and the draws' next
    /// entry `drawn`.
    fn in_sight_of_the_bottom(drawn: u8) -> MatchState {
        let mut state = MatchState::default();
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.camera.camera_y = Fixed::from_parts(BOTTOM_STAND_SIGHT, 0);
        state.animation.animated_patterns = [NO_PATTERN; ANIMATED_PATTERNS_LEN];
        state.animation.anim_patterns_random_table[1] = drawn;
        state
    }

    #[test]
    fn a_slot_past_the_pitch_is_refused() {
        let rules = MatchRules {
            fixed_random: Some(0),
            ..MatchRules::default()
        };
        let mut state = in_sight_of_the_bottom(PAST_THE_PITCH);
        assert_eq!(
            draw_animated_patterns(&mut state, &rules),
            Err(PatternsError::PastPitch(PITCH_TILES))
        );
        let mut state = in_sight_of_the_bottom(PAST_THE_PITCH - 1);
        assert_eq!(draw_animated_patterns(&mut state, &rules), Ok(()));
        assert_eq!(state.animation.anim_patterns_index, 1);
        assert_eq!(state.animation.anim_patterns_state, IN_PROGRESS);
    }

    #[test]
    fn the_stands_slots_are_their_fans() {
        let mut state = MatchState::default();
        let last = PITCH_DAT_BUFFER_TOP_FANS_LEN - 1;
        state.animation.pitch_dat_buffer_top_fans[0] = TileSlot(Some(3));
        state.animation.pitch_dat_buffer_top_fans[last] = TileSlot(Some(5));
        state.animation.pitch_dat_buffer_bottom_fans[0] = TileSlot(Some(7));
        state.animation.pitch_dat_buffer_bottom_fans[last] = TileSlot(Some(9));
        let span = i16::try_from(PITCH_DAT_BUFFER_TOP_FANS_LEN).expect("126");
        let tile = |state: &mut MatchState, slot: i16| fan_slot(state, slot).map(|tile| tile.0);
        assert_eq!(tile(&mut state, TOP_FANS_FIRST - 1), None);
        assert_eq!(tile(&mut state, TOP_FANS_FIRST), Some(Some(3)));
        assert_eq!(tile(&mut state, TOP_FANS_FIRST + span - 1), Some(Some(5)));
        assert_eq!(tile(&mut state, TOP_FANS_FIRST + span), None);
        assert_eq!(tile(&mut state, BOTTOM_FANS_FIRST - 1), None);
        assert_eq!(tile(&mut state, BOTTOM_FANS_FIRST), Some(Some(7)));
        assert_eq!(
            tile(&mut state, BOTTOM_FANS_FIRST + span - 1),
            Some(Some(9))
        );
        assert_eq!(tile(&mut state, BOTTOM_FANS_FIRST + span), None);
    }

    #[test]
    fn a_fan_tile_turns_as_the_mood_wants() {
        let turned = |tile: Option<u16>, animate: bool| {
            let mut slot = TileSlot(tile);
            (turn(&mut slot, animate), slot.0)
        };
        assert_eq!(turned(Some(3), true), (true, Some(4)));
        assert_eq!(turned(Some(4), false), (true, Some(3)));
        assert_eq!(turned(Some(3), false), (false, Some(3)));
        assert_eq!(turned(Some(4), true), (false, Some(4)));
        assert_eq!(
            turned(Some(LAST_FAN_TILE), false),
            (true, Some(LAST_FAN_TILE - 1))
        );
        assert_eq!(
            turned(Some(LAST_FAN_TILE + 1), true),
            (false, Some(LAST_FAN_TILE + 1))
        );
        assert_eq!(turned(Some(0), true), (false, Some(0)));
        assert_eq!(turned(None, true), (false, None));
    }

    #[test]
    fn a_replay_keeps_the_mood_it_knows() {
        let mut state = MatchState::default();
        state.replay.replay_state = 1;
        state.animation.other_team_scored = 1;
        state.animation.anim_patterns_state = MIDDLE_CHEERS;
        assert_eq!(
            mood(&mut state, &MatchRules::default()),
            Ok(Some(MIDDLE_CHEERS))
        );
        assert_eq!(state.animation.other_team_scored, 0);
        state.animation.anim_patterns_state = IN_PROGRESS + 1;
        assert_eq!(mood(&mut state, &MatchRules::default()), Ok(None));
        assert_eq!(state.animation.anim_patterns_state, 0);
        assert_eq!(mood(&mut state, &MatchRules::default()), Ok(None));
    }

    #[test]
    fn the_keeper_holding_the_ball_is_play_but_for_the_sentinel() {
        let mut state = MatchState::default();
        state.flow.game_state = u16::from(u8::from(GameState::KeeperHoldsBall));
        state.ball.last_team_played_before_break = Pointer::To(TeamSide::Top);
        assert_eq!(
            mood(&mut state, &MatchRules::default()),
            Ok(Some(IN_PROGRESS))
        );
        state.ball.last_team_played_before_break = Pointer::Sentinel;
        assert_eq!(
            mood(&mut state, &MatchRules::default()),
            Err(PatternsError::SentinelTeam)
        );
    }

    #[test]
    fn a_pattern_at_the_first_slot_is_animating() {
        let mut state = in_sight_of_the_bottom(0);
        state.animation.animated_patterns = [0; ANIMATED_PATTERNS_LEN];
        assert_eq!(
            draw_animated_patterns(&mut state, &MatchRules::default()),
            Ok(())
        );
        assert_eq!(
            state.animation.animated_patterns,
            [NO_PATTERN; ANIMATED_PATTERNS_LEN]
        );
        assert_eq!(state.animation.anim_patterns_index, 0);
    }

    #[test]
    fn the_stand_in_sight_cheers_its_fans_team_s_goal() {
        let cheering = |camera_y: i16, swapped: bool, scored: TeamSide| {
            let rules = MatchRules {
                fans_sides_swapped: swapped,
                ..MatchRules::default()
            };
            let mut state = MatchState::default();
            state.camera.camera_y = Fixed::from_parts(camera_y, 0);
            state.animation.patterns_goal_counter = 1;
            state.ball.team_scored_game_ptr = Pointer::To(scored);
            mood(&mut state, &rules)
        };
        let below = LOWER_HALF + 1;
        assert_eq!(
            cheering(below, false, TeamSide::Top),
            Ok(Some(GREATEST_CHEERS))
        );
        assert_eq!(cheering(below, false, TeamSide::Bottom), Ok(Some(BE_STILL)));
        assert_eq!(
            cheering(LOWER_HALF, false, TeamSide::Bottom),
            Ok(Some(GREATEST_CHEERS))
        );
        assert_eq!(
            cheering(LOWER_HALF, false, TeamSide::Top),
            Ok(Some(BE_STILL))
        );
        assert_eq!(
            cheering(below, true, TeamSide::Bottom),
            Ok(Some(GREATEST_CHEERS))
        );
        assert_eq!(
            cheering(LOWER_HALF, true, TeamSide::Top),
            Ok(Some(GREATEST_CHEERS))
        );
    }

    #[test]
    fn training_has_no_crowd() {
        let mut state = MatchState::default();
        state.animation.anim_patterns_state = IN_PROGRESS;
        state.animation.animated_patterns = [NO_PATTERN; ANIMATED_PATTERNS_LEN];
        let training = MatchRules {
            training: true,
            ..MatchRules::default()
        };
        assert_eq!(draw_animated_patterns(&mut state, &training), Ok(()));
        assert_eq!(state.animation.anim_patterns_state, 0);
        assert_eq!(state.animation.anim_patterns_index, 0);
    }

    #[test]
    fn the_tick_animates_above_its_threshold() {
        let mut state = MatchState::default();
        let (bits, threshold) = PLAY_TICKS;
        state.clock.current_game_tick = threshold;
        assert_eq!(animates(&state, PLAY_TICKS), 0);
        state.clock.current_game_tick = threshold + 1;
        assert_eq!(animates(&state, PLAY_TICKS), threshold + 1);
        state.clock.current_game_tick = (bits + 1) | (threshold + 1);
        assert_eq!(animates(&state, PLAY_TICKS), threshold + 1);
    }
}
