//! The match clock (upstream src/game_state.c `UpdateTime`): the in-game seconds and minutes by
//! the game's length, a world's added minutes, the halves' and the game's ends (half time, full
//! time with a second leg's away goals, extra time, a shoot-out), the last minute played on
//! while an attack is under way; the clock's picture and height. Its digits' graphics
//! (`CopySprite`, the blits) are the view's, as is its x (the display's own); its picture's
//! choice, the "+N" clock while a world's added minutes show, assumes the view's clock fits it
//! (`Stoppage_ClockSprite`). What upstream writes outside the match state (`_timeVar`) nothing
//! reads; a mod's hidden clock (`ModMatch_HideClock`) is a mod's.

use openswos_game_style::GameStyle;
use thiserror::Error;

use super::super::camera::render_camera_x;
use super::super::display::{DisplayError, init_display_sprites};
use super::super::game_types::PlayState;
use super::super::match_setup::{
    ShootOutError, TransitionError, end_first_extra_time, end_first_half, end_of_game,
    start_first_extra_time, start_penalties,
};
use super::super::portable::{Pointer, TeamSide};
use super::super::rules::{CLOCK_STEPS, MatchRules};
use super::super::sound::play_end_game_whistle_sample;
use super::super::sprites::SpriteId;
use super::super::state::MatchState;
use super::super::stoppage;
use super::{bump_players_at_half_end, bump_players_at_half_start};

/// The seconds of a minute.
const MINUTE: u16 = 60;

/// A digit's base.
const DIGIT_BASE: u8 = 10;

/// The clock's minutes' bytes (`_gameTime`, big-endian BCD): hundreds, tens, ones.
const HUNDREDS: usize = 1;

/// See [`HUNDREDS`].
const TENS: usize = 2;

/// See [`HUNDREDS`].
const ONES: usize = 3;

/// The minutes the clock acts at, as its bytes: the first, the second half's first, half
/// time, full time, extra time's half, its end.
const MINUTE_1: [u8; 4] = [0, 0, 0, 1];

/// See [`MINUTE_1`].
const MINUTE_46: [u8; 4] = [0, 0, 4, 6];

/// See [`MINUTE_1`].
const MINUTE_45: [u8; 4] = [0, 0, 4, 5];

/// See [`MINUTE_1`].
const MINUTE_90: [u8; 4] = [0, 0, 9, 0];

/// See [`MINUTE_1`].
const MINUTE_105: [u8; 4] = [0, 1, 0, 5];

/// See [`MINUTE_1`].
const MINUTE_120: [u8; 4] = [0, 1, 2, 0];

/// The last minute being played on (`_gameSeconds` -1).
const LAST_MINUTE: u16 = 0xFFFF;

/// Extra time or a shoot-out under way (`-1`).
const UNDER_WAY: u16 = 0xFFFF;

/// The ball's y within which an attack keeps the last minute going: between the penalty areas.
const BETWEEN_THE_BOXES: std::ops::RangeInclusive<i16> = 217..=681;

/// The pitch's middle's y.
const MIDDLE_Y: i16 = 449;

/// The clock's pictures: one digit's, two digits', three digits' (`SPR_LITTLE_PLAYER_GENERIC`,
/// `SPR_PREMIERE_DIVISION_WINNER`, `SPR_INVITATION_TOURNAMENT`).
const CLOCK_PICTURES: [i16; 3] = [214, 215, 216];

/// The "+N" clock's picture while a world's added minutes show (`STOPPAGE_CLOCK_SPRITE`).
const ADDED_CLOCK: i16 = 1304;

/// The clock's height from the camera's top (`0x2721`): drawn over everything.
const CLOCK_Y: i16 = 0x2721;

/// The clock's columns from the HUD box's left (`0x14`).
const CLOCK_X: i16 = 0x14;

/// The DOS release's view's clock: this many rows up, this many columns left.
const DOS_CLOCK_UP: i16 = 16;

/// See [`DOS_CLOCK_UP`].
const DOS_CLOCK_LEFT: i16 = 6;

/// The name indicator's place that moves the clock down, and by how much.
const INDICATOR_BELOW: u16 = 4;

/// See [`INDICATOR_BELOW`].
const INDICATOR_SHIFT: i16 = 8;

/// The clock's depth.
const CLOCK_Z: i16 = 10_000;

/// Why the clock cannot run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ClockError {
    /// The game's length is none of the four (upstream reads past its steps).
    #[error("game length {0} is none of the four")]
    NoGameLength(u16),
    /// The draw list cannot be built.
    #[error(transparent)]
    Display(#[from] DisplayError),
    /// A half's or the game's transition cannot be made.
    #[error(transparent)]
    Transition(#[from] TransitionError),
    /// The shoot-out cannot begin.
    #[error(transparent)]
    ShootOut(#[from] ShootOutError),
}

/// What the clock does after its step.
enum After {
    /// Its picture rebuilt only when asked.
    Kept,
    /// Its picture rebuilt.
    Rebuilt,
}

/// The game won by the game's first team (`first`) or its second: its record the winner's.
fn won(state: &mut MatchState, first: bool) {
    let winner = if first {
        TeamSide::Top
    } else {
        TeamSide::Bottom
    };
    state.ball.winning_team_ptr = Pointer::To(winner);
    end_of_game(state);
}

/// A draw at full time or after extra time decided: away goals in a second leg (at full time
/// only when playing the tie's second game), else extra time (at full time), a shoot-out, or a
/// draw.
fn decide_draw(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
    extra_time: bool,
) -> Result<(), ClockError> {
    if let Some(leg) = rules.second_leg
        && leg.playing_second_game
    {
        let flow = &state.flow;
        let (first1, first2) = leg.first_leg_goals;
        let team2 = flow.stats_team2_goals.wrapping_mul(2).wrapping_add(first2);
        let team1 = first1.wrapping_mul(2).wrapping_add(flow.stats_team1_goals);
        if team1 != team2 {
            won(state, team1 > team2);
            return Ok(());
        }
    }
    if extra_time && state.flow.extra_time_state != 0 {
        state.flow.extra_time_state = UNDER_WAY;
        start_first_extra_time(state, style, rules)?;
        return Ok(());
    }
    if state.flow.penalties_state != 0 {
        state.flow.penalties_state = UNDER_WAY;
        start_penalties(state, style, rules)?;
        return Ok(());
    }
    state.ball.winning_team_ptr = Pointer::Null;
    end_of_game(state);
    Ok(())
}

/// The end of the game at full time (`extra_time` still possible) or after extra time: the
/// winner by the total goals, else the draw decided.
fn game_end(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
    extra_time: bool,
) -> Result<(), ClockError> {
    let (team1, team2) = (
        state.result.team1_total_goals,
        state.result.team2_total_goals,
    );
    if team1 == team2 {
        decide_draw(state, style, rules, extra_time)
    } else {
        won(state, team1 > team2);
        Ok(())
    }
}

/// The minute just played checked (upstream `check_game_end`): a world's added minutes first;
/// the halves' starts counted; at half time, full time, extra time's half and its end, the last
/// minute played on (while seconds still count), else the whistle and the transition.
fn check_game_end(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<After, ClockError> {
    if stoppage::check(state) {
        return Ok(After::Kept);
    }
    let time = state.clock.game_time;
    if time == MINUTE_1 || time == MINUTE_46 {
        bump_players_at_half_start(state);
    }
    let ends = [MINUTE_45, MINUTE_90, MINUTE_105, MINUTE_120];
    let Some(end) = ends.iter().position(|&end| end == time) else {
        return Ok(After::Rebuilt);
    };
    if state.clock.game_seconds.cast_signed() >= 0 {
        last_cycle(state, style);
        return Ok(After::Kept);
    }
    state.clock.game_seconds = 0;
    play_end_game_whistle_sample(state);
    stoppage::whistle(state);
    match end {
        0 => {
            end_first_half(state);
            bump_players_at_half_end(state);
        }
        1 => {
            bump_players_at_half_end(state);
            let flow = &mut state.flow;
            flow.stats_team1_goals_copy = flow.stats_team1_goals;
            flow.stats_team2_goals_copy = flow.stats_team2_goals;
            game_end(state, style, rules, true)?;
        }
        2 => end_first_extra_time(state, style, rules)?,
        _ => game_end(state, style, rules, false)?,
    }
    Ok(After::Rebuilt)
}

/// The last minute played on (upstream `last_cycle`): its counter reloaded.
fn last_cycle(state: &mut MatchState, style: &dyn GameStyle) {
    state.clock.game_seconds = LAST_MINUTE;
    state.flow.end_game_counter = style.timers().end_game_counter.cast_unsigned();
}

/// The clock's frame (upstream `UpdateTime`): shown; in the last minute its counter run down
/// (played on while the play is stopped, or the ball between the boxes with the attacking team
/// on it), then the minute checked; else in play (not in a shoot-out) the seconds counted by
/// the game's length's step (a world's added minutes' pace), a minute rolled (or an added one)
/// and checked. The picture rebuilt when asked or after a transition (its digits and its "+N"),
/// the clock at its height.
///
/// # Errors
///
/// [`ClockError`] when the game's length is none of the four, the draw list cannot be built, or
/// a transition cannot be made.
pub fn update_time(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<(), ClockError> {
    if state.sprites[SpriteId::CurrentTime].visible == 0 {
        state.sprites[SpriteId::CurrentTime].visible = 1;
        init_display_sprites(state)?;
    }
    let after = if state.clock.game_seconds.cast_signed() < 0 {
        last_minute(state, style, rules)?
    } else if PlayState::of_word(state.flow.game_state_pl) != Some(PlayState::InProgress)
        || state.penalties.playing_penalties != 0
    {
        After::Kept
    } else {
        let step = usize::from(rules.game_length);
        let step = *CLOCK_STEPS
            .get(step)
            .ok_or(ClockError::NoGameLength(rules.game_length))?;
        let step = stoppage::delta(state, step);
        let clock = &mut state.clock;
        clock.seconds_switch_accumulator = clock.seconds_switch_accumulator.wrapping_sub(step);
        if clock.seconds_switch_accumulator.cast_signed() >= 0 {
            After::Kept
        } else {
            clock.seconds_switch_accumulator = clock
                .seconds_switch_accumulator
                .wrapping_add(style.timers().frames_per_game_second.cast_unsigned());
            clock.game_seconds = clock.game_seconds.wrapping_add(1);
            if clock.game_seconds != MINUTE {
                After::Kept
            } else {
                clock.game_seconds = 0;
                if !stoppage::minute_roll(state) {
                    let time = &mut state.clock.game_time;
                    time[ONES] = time[ONES].wrapping_add(1);
                    if time[ONES] >= DIGIT_BASE {
                        time[ONES] = 0;
                        time[TENS] = time[TENS].wrapping_add(1);
                        if time[TENS] >= DIGIT_BASE {
                            time[TENS] = 0;
                            time[HUNDREDS] = time[HUNDREDS].wrapping_add(1);
                        }
                    }
                }
                check_game_end(state, style, rules)?
            }
        }
    };
    if matches!(after, After::Rebuilt) || state.result.copy_time_sprite != 0 {
        let time = state.clock.game_time;
        let picture = if time[HUNDREDS] != 0 {
            CLOCK_PICTURES[2]
        } else if time[TENS] != 0 {
            CLOCK_PICTURES[1]
        } else {
            CLOCK_PICTURES[0]
        };
        state.sprites[SpriteId::CurrentTime].image_index = if stoppage::clock_plus(state) != 0 {
            ADDED_CLOCK
        } else {
            picture
        };
        state.result.copy_time_sprite = 0;
    }
    let (margin, _) = rules.view.hud_box();
    let mut x = render_camera_x(state, rules.view)
        .wrapping_add(margin)
        .wrapping_add(CLOCK_X);
    // Against the game camera: y is match state, and the picture's origin may differ.
    let mut y = state.camera.camera_y.whole().wrapping_add(CLOCK_Y);
    if rules.dos_view {
        y = y.wrapping_sub(DOS_CLOCK_UP);
        x = x.wrapping_sub(DOS_CLOCK_LEFT);
    }
    if state.result.current_player_indicator_position == INDICATOR_BELOW {
        y = y.wrapping_add(INDICATOR_SHIFT);
    }
    let clock = &mut state.sprites[SpriteId::CurrentTime];
    clock.x = clock.x.with_whole(x);
    clock.y = clock.y.with_whole(y);
    clock.z = clock.z.with_whole(CLOCK_Z);
    Ok(())
}

/// The last minute (upstream `last_minute_in_progress`): its counter run down by the frame's
/// ticks, then the minute checked; played on while play is stopped, or the ball between the
/// boxes with the team attacking its half on it.
fn last_minute(
    state: &mut MatchState,
    style: &dyn GameStyle,
    rules: &MatchRules,
) -> Result<After, ClockError> {
    let flow = &mut state.flow;
    flow.end_game_counter = flow
        .end_game_counter
        .wrapping_sub(state.clock.last_frame_ticks);
    if flow.end_game_counter.cast_signed() < 0 {
        return check_game_end(state, style, rules);
    }
    if PlayState::of_word(state.flow.game_state_pl) != Some(PlayState::InProgress) {
        last_cycle(state, style);
        return Ok(After::Kept);
    }
    let y = state.sprites[SpriteId::Ball].y.whole();
    let attacking = if y <= MIDDLE_Y {
        TeamSide::Bottom
    } else {
        TeamSide::Top
    };
    if !BETWEEN_THE_BOXES.contains(&y) || state.ball.last_team_played == Pointer::To(attacking) {
        last_cycle(state, style);
    }
    Ok(After::Kept)
}

#[cfg(test)]
mod tests {
    use openswos_game_style::Amiga50Hz;
    use openswos_math::Fixed;

    use super::*;
    use crate::match_engine::game_types::GameState;
    use crate::match_engine::rules::SecondLeg;

    /// A state in play, the clock at `time`'s minute with `seconds` played.
    fn at(time: [u8; 4], seconds: u16) -> MatchState {
        let mut state = MatchState::default();
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.clock.game_time = time;
        state.clock.game_seconds = seconds;
        state.sprites[SpriteId::CurrentTime].visible = 1;
        state
    }

    fn update(state: &mut MatchState, rules: &MatchRules) -> Result<(), ClockError> {
        update_time(state, &Amiga50Hz, rules)
    }

    #[test]
    fn the_seconds_run_by_the_game_s_length() {
        let mut state = at([0, 0, 1, 2], 59);
        assert_eq!(update(&mut state, &MatchRules::default()), Ok(()));
        let frames = Amiga50Hz.timers().frames_per_game_second.cast_unsigned();
        assert_eq!(
            state.clock.seconds_switch_accumulator,
            frames - CLOCK_STEPS[0]
        );
        assert_eq!(
            (state.clock.game_seconds, state.clock.game_time),
            (0, [0, 0, 1, 3])
        );
        assert_eq!(
            state.sprites[SpriteId::CurrentTime].image_index,
            CLOCK_PICTURES[1]
        );
        let rules = MatchRules {
            game_length: 4,
            ..MatchRules::default()
        };
        assert_eq!(update(&mut state, &rules), Err(ClockError::NoGameLength(4)));
    }

    #[test]
    fn half_time_comes_after_the_last_minute() {
        let mut state = at([0, 0, 4, 4], 59);
        state.ball.last_team_played = Pointer::To(TeamSide::Top);
        assert_eq!(update(&mut state, &MatchRules::default()), Ok(()));
        assert_eq!(
            state.clock.game_seconds, LAST_MINUTE,
            "the last minute played on"
        );
        state.flow.end_game_counter = 0;
        state.clock.last_frame_ticks = 1;
        assert_eq!(update(&mut state, &MatchRules::default()), Ok(()));
        assert_eq!(
            state.flow.game_state,
            u16::from(u8::from(GameState::FirstHalfEnded))
        );
    }

    #[test]
    fn an_attack_keeps_the_last_minute_going() {
        let mut state = at([0, 0, 4, 5], LAST_MINUTE);
        state.flow.end_game_counter = 5;
        state.clock.last_frame_ticks = 1;
        state.sprites[SpriteId::Ball].y = Fixed::from_parts(300, 0);
        state.ball.last_team_played = Pointer::To(TeamSide::Bottom);
        assert_eq!(update(&mut state, &MatchRules::default()), Ok(()));
        assert_eq!(
            state.flow.end_game_counter,
            Amiga50Hz.timers().end_game_counter.cast_unsigned(),
            "reloaded"
        );
    }

    #[test]
    fn away_goals_decide_a_second_leg_s_draw() {
        let mut state = at(MINUTE_90, LAST_MINUTE);
        state.flow.end_game_counter = 0;
        state.clock.last_frame_ticks = 1;
        state.flow.stats_team2_goals = 1;
        let rules = MatchRules {
            second_leg: Some(SecondLeg {
                playing_second_game: true,
                first_leg_goals: (0, 0),
            }),
            ..MatchRules::default()
        };
        assert_eq!(update(&mut state, &rules), Ok(()));
        assert_eq!(state.ball.winning_team_ptr, Pointer::To(TeamSide::Bottom));
        assert_eq!(
            state.flow.game_state,
            u16::from(u8::from(GameState::GameEnded))
        );
    }

    #[test]
    fn the_dos_view_s_clock_sits_higher() {
        let mut state = at([0, 0, 0, 0], 0);
        state.flow.game_state_pl = PlayState::Stopped.word();
        let rules = MatchRules {
            dos_view: true,
            ..MatchRules::default()
        };
        assert_eq!(update(&mut state, &rules), Ok(()));
        let clock = &state.sprites[SpriteId::CurrentTime];
        assert_eq!(
            (clock.y.whole(), clock.z.whole()),
            (CLOCK_Y - DOS_CLOCK_UP, CLOCK_Z)
        );
    }
}
