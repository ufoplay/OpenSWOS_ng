//! An instant replay played through, inside the frame that leaves for it (upstream
//! src/game_loop.c `PlayInstantReplayLoop`, its input the frame's: a frame at a time): a pass a
//! frame of the replay, each its pause (a vertical blank a pass, its keys read while faded in),
//! its key, its samples, the fire that cuts it short (the scoring team's human's, or either
//! player's when the user asked for it), its frame played back, a fade-in asked for once faded
//! out, a scene kept, its switch, its vertical blank and ticks; the replay's end faded out, the
//! camera put back.

use super::super::fade::{FADE_ASKED, FADE_SENTINEL, fade_in, fade_out_to_black};
use super::super::highlight::{
    SavedCamera, draw_replay_frame, handle_instant_replay_state_switch, restore_camera_position,
    save_highlight_scene,
};
use super::super::input::{Controls, Player, player_status};
use super::super::match_step::read_timer_delta;
use super::super::portable::{Pointer, TeamSide};
use super::super::sound::play_enqueued_samples;
use super::super::state::{GOAL_RING_LEN, MatchState, ReplayState};
use super::{FrameError, Match, frame::run_key};

/// The most passes a replay plays: the ring's frames, each at least its marker's three longs.
const MOST_PASSES: usize = GOAL_RING_LEN / MARKER_BYTES + 1;

/// A frame marker's bytes (its three longs).
const MARKER_BYTES: usize = 12;

/// The instant replay played through (upstream `PlayInstantReplayLoop`).
///
/// # Errors
///
/// [`FrameError::ReplayForEver`] when its pause would wait for ever for a key, or its frames
/// never end; [`FrameError`] when a layer refuses the state.
pub(super) fn play_instant_replay_loop(
    game: &mut Match,
    controls: [Controls; 2],
) -> Result<(), FrameError> {
    let mut saved = SavedCamera::default();
    read_timer_delta(&mut game.state);
    for _ in 0..MOST_PASSES {
        while game.state.replay.paused != 0 {
            game.vertical_blank();
            let key = super::super::keys::get_key(&mut game.state, &mut game.keys);
            if game.state.flow.fade_state == 0 {
                break;
            }
            game.go_into_highlights |= run_key(game, key)?;
            play_enqueued_samples(&mut game.state, &game.set_up.rules);
            if game.state.replay.paused != 0 && game.keys.scancodes().is_empty() {
                return Err(FrameError::ReplayForEver);
            }
        }
        // The last frame's sprites undrawn: the view's.
        let key = super::super::keys::get_key(&mut game.state, &mut game.keys);
        if game.state.flow.fade_state != 0 {
            game.go_into_highlights |= run_key(game, key)?;
        }
        if game.state.replay.replay_state == ReplayState::None {
            return Ok(());
        }
        play_enqueued_samples(&mut game.state, &game.set_up.rules);
        if game.state.flow.fade_state != 0 && fired(game, controls)? {
            game.state.flow.fire_blocked = 1;
            game.state.replay.replay_state = ReplayState::None;
            fade_out_to_black(&mut game.state)?;
            restore_camera_position(&mut game.state, &game.set_up.rules, saved);
            return Ok(());
        }
        let blanks = draw_replay_frame(&mut game.state, &game.set_up.rules, &mut saved)?;
        for _ in 0..blanks {
            game.vertical_blank();
        }
        let flow = &mut game.state.flow;
        if flow.fade_state == 0 && flow.fade_init_flag == FADE_SENTINEL {
            flow.fade_init_flag = FADE_ASKED;
        }
        if game.state.replay.replay_state == ReplayState::None {
            fade_out_to_black(&mut game.state)?;
            restore_camera_position(&mut game.state, &game.set_up.rules, saved);
            return Ok(());
        }
        if game.state.replay.fade_and_save_highlight_scene != 0 {
            fade_out_to_black(&mut game.state)?;
            save_highlight_scene(&mut game.state, &mut game.scenes)?;
            fade_in(&mut game.state)?;
            game.state.replay.fade_and_save_highlight_scene = 0;
        }
        if game.state.replay.instant_replay_flag != 0 {
            handle_instant_replay_state_switch(&mut game.state, &game.set_up.rules)?;
            game.state.replay.instant_replay_flag = 0;
        }
        game.vertical_blank();
        read_timer_delta(&mut game.state);
    }
    Err(FrameError::ReplayForEver)
}

/// Whether fire cuts the replay short: either player's when the user asked for it, else the
/// scoring team's human's (its player's, else its coach's; either player's for none), none
/// without a scoring team. Each stick read only until a fire is found.
///
/// # Errors
///
/// [`FrameError::NoScoringTeam`] when the scoring team is the -1 sentinel (upstream reads
/// through it).
fn fired(game: &mut Match, controls: [Controls; 2]) -> Result<bool, FrameError> {
    let state = &mut game.state;
    let fire = |state: &mut MatchState, player: Player| {
        let at = match player {
            Player::One => 0,
            Player::Two => 1,
        };
        player_status(state, player, controls[at]);
        match player {
            Player::One => state.controls.pl1_fire != 0,
            Player::Two => state.controls.pl2_fire != 0,
        }
    };
    let both = |state: &mut MatchState| fire(state, Player::One) || fire(state, Player::Two);
    if state.replay.user_requested_replay != 0 {
        return Ok(both(state));
    }
    let team = match state.ball.team_scored_data_ptr {
        Pointer::To(TeamSide::Top) => &state.teams.top_team_data,
        Pointer::To(TeamSide::Bottom) => &state.teams.bottom_team_data,
        Pointer::Null => return Ok(false),
        Pointer::Sentinel => return Err(FrameError::NoScoringTeam),
    };
    // Upstream tests the player's number, then the coach's.
    let human = match team.player_number {
        1 | 2 => team.player_number,
        _ => team.player_coach_number,
    };
    Ok(match human {
        1 => fire(state, Player::One),
        2 => fire(state, Player::Two),
        _ => both(state),
    })
}

#[cfg(test)]
mod tests {
    use super::super::fixture::kicked_off;
    use super::*;
    use crate::rules::MatchRules;

    /// Whether fire cuts the replay short, the top team the scoring one of `numbers` (its
    /// player's, its coach's), the sticks `controls`.
    fn fired_by(numbers: (i16, i16), controls: [Controls; 2]) -> bool {
        let mut game = kicked_off(MatchRules::default());
        game.state.ball.team_scored_data_ptr = Pointer::To(TeamSide::Top);
        let team = &mut game.state.teams.top_team_data;
        (team.player_number, team.player_coach_number) = numbers;
        fired(&mut game, controls).expect("a scoring team")
    }

    #[test]
    fn the_scoring_team_s_player_s_fire_is_read_before_its_coach_s() {
        let (idle, fire) = (Controls(0), Controls(Controls::FIRE));
        assert!(fired_by((2, 1), [idle, fire]), "its player's stick");
        assert!(!fired_by((2, 1), [fire, idle]), "not its coach's");
        assert!(fired_by((0, 1), [fire, idle]), "its coach's, of no player");
        assert!(!fired_by((0, 1), [idle, fire]));
        assert!(fired_by((0, 0), [idle, fire]), "either, of neither");
    }
}
