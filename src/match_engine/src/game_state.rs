//! The match's flow (upstream src/game_state.c): the goal attempt, the statistics' overlay, the
//! goals' save flags, the players' halves played, the highlight ring's start; the result panel
//! (`result`) and the clock (`clock`). The throw-in's dead variable upstream writes nothing
//! reads.

use thiserror::Error;

mod clock;
mod result;

pub use clock::*;
pub use result::*;

use super::portable::{GOAL_SCENE_BYTES, Pointer, RingByte};
use super::sprites::SpriteId;
use super::state::{GOAL_RING_LEN, MatchState, ReplayState};

/// The statistics' timer while they are shown (`AllowStatistics`: 32000 frames).
pub(crate) const STATS_SHOWN: u16 = 32_000;

/// The players of a team that play: the first 11 of its 16.
const ON_PITCH: usize = 11;

/// A player's yellow cards that send him off (2: a red).
const SENT_OFF_YELLOWS: u8 = 2;

/// A player's halves played: the first.
const FIRST_HALF: i8 = 1;

/// A player's halves played: both.
const BOTH_HALVES: i8 = 2;

/// A highlights scene's bytes, as a length.
const SCENE_LEN: usize = GOAL_SCENE_BYTES as usize;

/// Why the highlight ring cannot be started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum HighlightError {
    /// The ring's base is not the ring (upstream writes through a null or the -1 sentinel).
    #[error("the highlight ring's base points nowhere")]
    NoBase,
    /// A scene from the base runs past the ring (upstream writes past it).
    #[error("a scene from byte {0} runs past the highlight ring")]
    ScenePastRing(u16),
}

/// No goal attempt under way (upstream `ResetGoalAttempt`).
pub fn reset_goal_attempt(state: &mut MatchState) {
    state.flow.is_goal_attempt = 0;
}

/// The statistics' overlay allowed (upstream `AllowStatistics`): shown, the overlay on, its
/// timer at 32000, a result shown hidden (its timer negated).
pub fn allow_statistics(state: &mut MatchState) {
    state.flow.show_stats = 1;
    state.unregistered.overlay_active = 1;
    state.flow.stats_timer = STATS_SHOWN;
    state.flow.result_timer = state.flow.result_timer.wrapping_neg();
}

/// The statistics' overlay off (upstream `StatisticsOff`).
pub fn statistics_off(state: &mut MatchState) {
    state.flow.stats_timer = 0;
    state.bench.showing_user_stats = 0;
    state.unregistered.overlay_active = 0;
}

/// Both goals' sprites saved (upstream `ClearSaveFlagForGoalSprites`).
pub fn clear_save_flag_for_goal_sprites(state: &mut MatchState) {
    state.sprites[SpriteId::Goal1Top].save_sprite = 1;
    state.sprites[SpriteId::Goal2Bottom].save_sprite = 1;
}

/// Each team's 11 not sent off counted as playing the half (upstream
/// `BumpPlayersLastPlayedHalfAtHalfStart`): none played yet, the first now.
pub fn bump_players_at_half_start(state: &mut MatchState) {
    bump(state, |half| (half != BOTH_HALVES).then_some(FIRST_HALF));
}

/// Each team's 11 not sent off who played the first half counted as playing both (upstream
/// `BumpPlayersLastPlayedHalfAtHalfEnd`).
pub fn bump_players_at_half_end(state: &mut MatchState) {
    bump(state, |half| (half == FIRST_HALF).then_some(BOTH_HALVES));
}

/// Each team's 11 not sent off, their halves played moved by `next` (none: kept).
fn bump(state: &mut MatchState, next: impl Fn(i8) -> Option<i8>) {
    let teams = &mut state.teams;
    for team in [&mut teams.top_team_in_game, &mut teams.bottom_team_in_game] {
        for player in team.players.iter_mut().take(ON_PITCH) {
            if player.num_yellow_cards.cast_unsigned() >= SENT_OFF_YELLOWS {
                continue;
            }
            if let Some(half) = next(player.half_played) {
                player.half_played = half;
            }
        }
    }
}

/// The highlight ring started at its base (upstream `InitCurrentGoalHighlight`): the whole ring
/// cleared when the base is its start, a scene's bytes from it otherwise; the frame written next
/// there, no replay under way.
///
/// # Errors
///
/// [`HighlightError`] when the base is not the ring, or a scene from it runs past the ring
/// (nothing changed).
pub fn init_current_goal_highlight(state: &mut MatchState) -> Result<(), HighlightError> {
    let highlights = &mut state.highlights;
    let Pointer::To(RingByte(base)) = highlights.goal_base_ptr else {
        return Err(HighlightError::NoBase);
    };
    let start = usize::from(base);
    let end = if start == 0 {
        GOAL_RING_LEN
    } else {
        start + SCENE_LEN
    };
    highlights
        .goal_base
        .get_mut(start..end)
        .ok_or(HighlightError::ScenePastRing(base))?
        .fill(0);
    highlights.current_hil_ptr = highlights.goal_base_ptr;
    state.replay.replay_state = ReplayState::None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_statistics_are_allowed_and_turned_off() {
        let mut state = MatchState::default();
        state.flow.result_timer = 7;
        state.flow.is_goal_attempt = 1;
        allow_statistics(&mut state);
        assert_eq!(
            (
                state.flow.show_stats,
                state.flow.stats_timer,
                state.flow.result_timer
            ),
            (1, STATS_SHOWN, 7u16.wrapping_neg())
        );
        state.bench.showing_user_stats = 1;
        statistics_off(&mut state);
        assert_eq!(
            (state.flow.stats_timer, state.bench.showing_user_stats),
            (0, 0)
        );
        assert_eq!(state.flow.show_stats, 1, "still allowed");
        reset_goal_attempt(&mut state);
        assert_eq!(state.flow.is_goal_attempt, 0);
        clear_save_flag_for_goal_sprites(&mut state);
        assert_eq!(state.sprites[SpriteId::Goal1Top].save_sprite, 1);
        assert_eq!(state.sprites[SpriteId::Goal2Bottom].save_sprite, 1);
    }

    #[test]
    fn a_player_not_sent_off_plays_the_first_half_then_both() {
        let mut state = MatchState::default();
        let players = &mut state.teams.top_team_in_game.players;
        players[0].num_yellow_cards = 2;
        players[1].half_played = BOTH_HALVES;
        players[11].half_played = 0;
        bump_players_at_half_start(&mut state);
        let halves = |state: &MatchState| {
            let players = &state.teams.top_team_in_game.players;
            [0, 1, 2, 10, 11].map(|index| players[index].half_played)
        };
        assert_eq!(halves(&state), [0, BOTH_HALVES, FIRST_HALF, FIRST_HALF, 0]);
        assert_eq!(
            state.teams.bottom_team_in_game.players[5].half_played,
            FIRST_HALF
        );
        state.teams.top_team_in_game.players[2].num_yellow_cards = -1;
        bump_players_at_half_end(&mut state);
        assert_eq!(
            halves(&state),
            [0, BOTH_HALVES, FIRST_HALF, BOTH_HALVES, 0],
            "a byte of 255 yellow cards: sent off"
        );
    }

    #[test]
    fn the_highlight_ring_is_cleared_from_its_base() {
        let mut state = MatchState::default();
        state.highlights.goal_base.fill(9);
        state.replay.replay_state = ReplayState::Other(4);
        assert_eq!(
            init_current_goal_highlight(&mut state),
            Err(HighlightError::NoBase)
        );
        state.highlights.goal_base_ptr = Pointer::To(RingByte(0));
        assert_eq!(init_current_goal_highlight(&mut state), Ok(()));
        assert!(state.highlights.goal_base.iter().all(|&byte| byte == 0));
        assert_eq!(state.highlights.current_hil_ptr, Pointer::To(RingByte(0)));
        assert_eq!(state.replay.replay_state, ReplayState::None);
        state.highlights.goal_base.fill(9);
        state.highlights.goal_base_ptr = Pointer::To(RingByte(100));
        assert_eq!(init_current_goal_highlight(&mut state), Ok(()));
        let ring = &state.highlights.goal_base;
        assert_eq!(
            (
                ring[99],
                ring[100],
                ring[100 + SCENE_LEN - 1],
                ring[100 + SCENE_LEN]
            ),
            (9, 0, 0, 9)
        );
        let past = u16::try_from(GOAL_RING_LEN - SCENE_LEN + 1).expect("19001");
        state.highlights.goal_base_ptr = Pointer::To(RingByte(past));
        assert_eq!(
            init_current_goal_highlight(&mut state),
            Err(HighlightError::ScenePastRing(past))
        );
    }
}
