//! The screen's fades' simulation half (upstream src/fade.c): the fade-in's tick each vertical
//! blank (`FadeInTick`), and the fades the match waits for (`FadeOutToBlack`, `FadeIn`,
//! `FadeOutAndIn`), run as upstream's waits run them: the vertical blank's fade ticks
//! (`_Int3TimerHandler`'s `FadeOutTick`, `FadeInTick`) until the fade is done. The match reads
//! whether the screen is faded in (`_fadeState`), and a fade-in asked for runs on over the
//! frames (`_fadeInitFlag`). The palettes at each level (`ApplyFadeStep`) are the view's.
//!
//! Faithful to upstream's replay rig, whose clocks the waits' vertical blanks leave as they are:
//! a fade costs the match no tick.

use thiserror::Error;

use super::state::MatchState;

/// No fade under way (`FADE_SENTINEL`).
pub const FADE_SENTINEL: u16 = 0x03E7;

/// A fade asked for: it starts at its next tick (`0xFFFF`, any negative level).
pub const FADE_ASKED: u16 = 0xFFFF;

/// A fade's step each vertical blank (`FADE_STEP`).
const FADE_STEP: u16 = 0x0020;

/// A fade's full level (`FADE_MAX`).
const FADE_MAX: u16 = 0x0080;

/// The most vertical blanks a fade takes: its levels from none to full (past them, the fades
/// done, nothing changes).
const FADE_TICKS: u16 = FADE_MAX / FADE_STEP + 1;

/// The screen faded in (`_fadeState`'s 1; 0 faded out).
const FADED_IN: u16 = 1;

/// Why a fade cannot be waited for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FadeError {
    /// A fade-out waited for ends on the tick a fade-in under way ends: the screen is faded in
    /// again and nothing will fade it out (upstream waits for ever).
    #[error("the fade-out ends with a fade-in, and is waited for ever")]
    WaitsForEver,
}

/// The fade-in's tick of a vertical blank (upstream `FadeInTick`): from a fade asked for at no
/// level, a step up each tick, the screen faded in past the full level.
pub fn fade_in_tick(state: &mut MatchState) {
    let flow = &mut state.flow;
    if flow.fade_init_flag == FADE_SENTINEL {
        return;
    }
    // A fade asked for starts at no level (a level of none is set to none alike).
    if flow.fade_init_flag.cast_signed() < 0 {
        flow.fade_init_flag = 0;
    }
    flow.fade_init_flag = flow.fade_init_flag.wrapping_add(FADE_STEP);
    if flow.fade_init_flag > FADE_MAX {
        flow.fade_init_flag = FADE_SENTINEL;
        flow.fade_state = FADED_IN;
    }
}

/// The fade-out's tick of a vertical blank (upstream `FadeOutTick`): from a fade asked for at the
/// full level, a step down each tick, the screen faded out below none. `command`
/// (`_fadeCommand`) is the fade-out's level: none under way between frames, as the match waits
/// for every fade-out it asks for.
fn fade_out_tick(state: &mut MatchState, command: &mut u16) {
    if *command == FADE_SENTINEL {
        return;
    }
    if command.cast_signed() < 0 {
        *command = FADE_MAX;
    }
    *command = command.wrapping_sub(FADE_STEP);
    if command.cast_signed() < 0 {
        // None under way again: the wait's own, read no more once the screen is faded out.
        *command = FADE_SENTINEL;
        state.flow.fade_state = 0;
    }
}

/// The vertical blank's fade ticks (`_Int3TimerHandler`'s), until `done`.
///
/// # Errors
///
/// [`FadeError::WaitsForEver`] when not done after a fade's ticks (the state as they left it).
fn wait(
    state: &mut MatchState,
    command: &mut u16,
    done: fn(&MatchState) -> bool,
) -> Result<(), FadeError> {
    for _ in 0..FADE_TICKS {
        if done(state) {
            return Ok(());
        }
        fade_out_tick(state, command);
        fade_in_tick(state);
    }
    if done(state) {
        Ok(())
    } else {
        Err(FadeError::WaitsForEver)
    }
}

/// Whether the screen is faded in.
fn faded_in(state: &MatchState) -> bool {
    state.flow.fade_state != 0
}

/// Whether the screen is faded out.
fn faded_out(state: &MatchState) -> bool {
    state.flow.fade_state == 0
}

/// The screen faded out, waited for (upstream `FadeOutToBlack`): a fade-in under way waited for
/// first; then, unless faded out already, a fade-out.
///
/// # Errors
///
/// [`FadeError::WaitsForEver`] when the fade-out ends on the tick a fade-in under way ends
/// (upstream waits for ever).
pub fn fade_out_to_black(state: &mut MatchState) -> Result<(), FadeError> {
    let mut command = FADE_SENTINEL;
    if state.flow.fade_init_flag != FADE_SENTINEL {
        wait(state, &mut command, faded_in)?;
    }
    if faded_out(state) {
        return Ok(());
    }
    command = FADE_ASKED;
    wait(state, &mut command, faded_out)
}

/// The screen faded in, waited for (upstream `FadeIn`): unless faded in already, a fade-in (one
/// under way run on).
///
/// Faithful to the original: a fade-out under way is waited for first; the match has none
/// between frames.
///
/// # Errors
///
/// [`FadeError::WaitsForEver`] never: a fade-in alone ends within a fade's ticks.
pub fn fade_in(state: &mut MatchState) -> Result<(), FadeError> {
    if faded_in(state) {
        return Ok(());
    }
    if state.flow.fade_init_flag == FADE_SENTINEL {
        state.flow.fade_init_flag = FADE_ASKED;
    }
    let mut command = FADE_SENTINEL;
    wait(state, &mut command, faded_in)
}

/// The screen faded out and in, waited for (upstream `FadeOutAndIn`).
///
/// # Errors
///
/// As [`fade_out_to_black`].
pub fn fade_out_and_in(state: &mut MatchState) -> Result<(), FadeError> {
    fade_out_to_black(state)?;
    fade_in(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state faded in or out, its fade-in at `flag`.
    fn faded(state: u16, flag: u16) -> MatchState {
        let mut faded = MatchState::default();
        faded.flow.fade_state = state;
        faded.flow.fade_init_flag = flag;
        faded
    }

    #[test]
    fn a_fade_in_asked_for_ends_after_its_five_ticks() {
        let mut state = faded(0, FADE_ASKED);
        for level in [0x20, 0x40, 0x60, 0x80] {
            fade_in_tick(&mut state);
            assert_eq!(
                (state.flow.fade_init_flag, state.flow.fade_state),
                (level, 0)
            );
        }
        fade_in_tick(&mut state);
        assert_eq!(
            (state.flow.fade_init_flag, state.flow.fade_state),
            (FADE_SENTINEL, 1)
        );
        fade_in_tick(&mut state);
        assert_eq!(state.flow.fade_init_flag, FADE_SENTINEL, "none under way");
        let mut past = faded(0, 0x100);
        fade_in_tick(&mut past);
        assert_eq!(
            (past.flow.fade_init_flag, past.flow.fade_state),
            (FADE_SENTINEL, 1)
        );
        let mut between = faded(0, 0x61);
        fade_in_tick(&mut between);
        assert_eq!(
            between.flow.fade_state, 1,
            "a level between the steps past the full one"
        );
        let mut wrapping = faded(0, 0x7FF0);
        fade_in_tick(&mut wrapping);
        assert_eq!(
            wrapping.flow.fade_state, 1,
            "past the full level as an unsigned word"
        );
    }

    #[test]
    fn a_fade_out_waits_for_a_fade_in_under_way() {
        let mut state = faded(1, FADE_SENTINEL);
        assert_eq!(fade_out_to_black(&mut state), Ok(()));
        assert_eq!(
            (state.flow.fade_state, state.flow.fade_init_flag),
            (0, FADE_SENTINEL)
        );
        assert_eq!(fade_out_to_black(&mut state), Ok(()), "faded out already");
        let mut fading_in = faded(0, 0x40);
        assert_eq!(fade_out_to_black(&mut fading_in), Ok(()));
        assert_eq!(
            (fading_in.flow.fade_state, fading_in.flow.fade_init_flag),
            (0, FADE_SENTINEL)
        );
    }

    #[test]
    fn a_fade_out_ending_with_a_fade_in_waits_for_ever() {
        // Faded in, a fade-in asked for: both end on the fifth tick, the fade-in last.
        let mut state = faded(1, FADE_ASKED);
        assert_eq!(fade_out_to_black(&mut state), Err(FadeError::WaitsForEver));
        // One a tick ahead ends first: the fade-out is the last.
        let mut ahead = faded(1, 0x20);
        assert_eq!(fade_out_to_black(&mut ahead), Ok(()));
        assert_eq!(ahead.flow.fade_state, 0);
    }

    #[test]
    fn a_fade_in_runs_on_one_under_way() {
        let mut state = faded(0, FADE_SENTINEL);
        assert_eq!(fade_in(&mut state), Ok(()));
        assert_eq!(
            (state.flow.fade_state, state.flow.fade_init_flag),
            (1, FADE_SENTINEL)
        );
        let mut under_way = faded(1, 0x40);
        assert_eq!(fade_in(&mut under_way), Ok(()));
        assert_eq!(under_way.flow.fade_init_flag, 0x40, "faded in already");
        let mut asked = faded(0, 0x60);
        assert_eq!(fade_in(&mut asked), Ok(()));
        assert_eq!(
            (asked.flow.fade_state, asked.flow.fade_init_flag),
            (1, FADE_SENTINEL)
        );
        let mut round = faded(1, FADE_SENTINEL);
        assert_eq!(fade_out_and_in(&mut round), Ok(()));
        assert_eq!(
            (round.flow.fade_state, round.flow.fade_init_flag),
            (1, FADE_SENTINEL)
        );
    }
}
