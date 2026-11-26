//! A match played a frame at a time (upstream src/match_step.c): the players' inputs turned into
//! the game's events (`MatchStep_ApplyInput`: a team's bench called on its owner's bench
//! button's press, deferred a frame while the play's state is set; a key pressed into the
//! keyboard's queue the frame it is first held), the frame's ticks (`MatchStep_AdvanceClock`),
//! and the ticks since the last frame (src/game_utils.c `ReadTimerDelta`). The sticks are read
//! from the controls by the frame's own reads ([`super::input::player_status`]).

use openswos_game_style::{GameStyle, Release};

use super::input::{Controls, PlayerInput};
use super::keys::KeyQueue;
use super::records::TeamInfo;
use super::state::MatchState;

/// The input latch's bytes (`MatchInputLatch`): each team's bench button last frame, each team's
/// bench call deferred, each player's key last frame.
const BENCH_HELD: usize = 0;

/// See [`BENCH_HELD`].
const BENCH_PENDING: usize = 2;

/// See [`BENCH_HELD`].
const KEY_HELD: usize = 4;

/// The players.
const PLAYERS: i16 = 2;

/// The player (1 or 2) whose bench button reaches `team` (upstream `MatchStep_TeamOwner`): its
/// coach's, else its player's; none (0) for no human.
#[must_use]
pub fn team_owner(team: &TeamInfo) -> i16 {
    let owner = if team.player_coach_number != 0 {
        team.player_coach_number
    } else {
        team.player_number
    };
    if (1..=PLAYERS).contains(&owner) {
        owner
    } else {
        0
    }
}

/// Both players' inputs applied (upstream `MatchStep_ApplyInput`): each team's bench called on
/// its owner's bench button's press (a call deferred last frame called first; a press while the
/// play's state is set deferred to the next frame), each player's key queued the frame it is
/// first held.
pub fn apply_input(state: &mut MatchState, inputs: [PlayerInput; 2], keys: &mut KeyQueue) {
    for team in 0..2 {
        let info = if team == 0 {
            &state.teams.top_team_data
        } else {
            &state.teams.bottom_team_data
        };
        let owner = team_owner(info);
        let held = usize::try_from(owner - 1)
            .ok()
            .is_some_and(|player| inputs[player].controls.held(Controls::BENCH));
        let latch = &mut state.input.match_input_latch;
        if latch[BENCH_PENDING + team] != 0 {
            call_bench(state, team);
            state.input.match_input_latch[BENCH_PENDING + team] = 0;
        }
        let latch = &mut state.input.match_input_latch;
        if held && latch[BENCH_HELD + team] == 0 {
            // Faithful to the original (an estimate fitted to the recordings): deferred unless
            // the play's state is 0.
            if state.flow.game_state_pl != 0 {
                latch[BENCH_PENDING + team] = 1;
            } else {
                call_bench(state, team);
            }
        }
        state.input.match_input_latch[BENCH_HELD + team] = u8::from(held);
    }
    for (player, input) in inputs.iter().enumerate() {
        let key = input.key;
        if key != 0 && key != state.input.match_input_latch[KEY_HELD + player] {
            keys.press(key);
        }
        state.input.match_input_latch[KEY_HELD + player] = key;
    }
}

/// `team`'s bench called (upstream `callBench`): the top's or the bottom's.
fn call_bench(state: &mut MatchState, team: usize) {
    if team == 0 {
        state.bench.bench1_called = 1;
    } else {
        state.bench.bench2_called = 1;
    }
}

/// A frame's ticks (upstream `MatchStep_AdvanceClock`): the tick; the game's tick unless paused,
/// or while the user's statistics show on the Amiga.
pub fn advance_clock(state: &mut MatchState, style: &dyn GameStyle) {
    let clock = &mut state.clock;
    clock.current_tick = clock.current_tick.wrapping_add(1);
    let shown = state.bench.showing_user_stats != 0;
    let counts = match style.release() {
        Release::Dos => true,
        Release::Amiga => !shown,
    };
    if state.replay.paused == 0 && counts {
        clock.current_game_tick = clock.current_game_tick.wrapping_add(1);
    }
}

/// The game's ticks since the last frame (upstream `ReadTimerDelta`), kept as the frame's.
pub fn read_timer_delta(state: &mut MatchState) -> u16 {
    let clock = &mut state.clock;
    let delta = clock.current_game_tick.wrapping_sub(clock.last_game_tick);
    clock.last_frame_ticks = delta;
    clock.last_game_tick = clock.current_game_tick;
    delta
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_engine::keys::get_key;
    use openswos_game_style::{Amiga50Hz, Dos70Hz};

    /// The controls of the bench button.
    const BENCH: PlayerInput = PlayerInput {
        controls: Controls(Controls::BENCH),
        key: 0,
    };

    #[test]
    fn a_coach_owns_his_team_s_bench() {
        let mut info = TeamInfo::default();
        assert_eq!(team_owner(&info), 0);
        info.player_number = 1;
        assert_eq!(team_owner(&info), 1);
        info.player_coach_number = 2;
        assert_eq!(team_owner(&info), 2);
        info.player_coach_number = 3;
        assert_eq!(team_owner(&info), 0);
    }

    #[test]
    fn the_bench_is_called_on_the_press_deferred_while_the_play_s_state_is_set() {
        let mut state = MatchState::default();
        state.teams.bottom_team_data.player_number = 2;
        let mut keys = KeyQueue::default();
        apply_input(&mut state, [PlayerInput::default(), BENCH], &mut keys);
        assert_eq!(state.bench.bench2_called, 1);
        state.bench.bench2_called = 0;
        apply_input(&mut state, [PlayerInput::default(), BENCH], &mut keys);
        assert_eq!(state.bench.bench2_called, 0);
        state.flow.game_state_pl = 1;
        apply_input(&mut state, [PlayerInput::default(); 2], &mut keys);
        apply_input(&mut state, [PlayerInput::default(), BENCH], &mut keys);
        assert_eq!(state.bench.bench2_called, 0);
        assert_eq!(state.input.match_input_latch[BENCH_PENDING + 1], 1);
        apply_input(&mut state, [PlayerInput::default(); 2], &mut keys);
        assert_eq!(state.bench.bench2_called, 1);
    }

    #[test]
    fn a_key_is_queued_the_frame_it_is_first_held() {
        let mut state = MatchState::default();
        let mut keys = KeyQueue::default();
        let pause = PlayerInput {
            controls: Controls(0),
            key: b'P',
        };
        apply_input(&mut state, [pause, PlayerInput::default()], &mut keys);
        apply_input(&mut state, [pause, PlayerInput::default()], &mut keys);
        assert_eq!(keys.scancodes().len(), 1);
        assert_eq!(get_key(&mut state, &mut keys), u16::from(b'P'));
        assert_eq!(get_key(&mut state, &mut keys), 0);
    }

    #[test]
    fn the_game_s_tick_stops_while_paused_and_on_the_amiga_under_the_statistics() {
        let mut state = MatchState::default();
        advance_clock(&mut state, &Amiga50Hz);
        assert_eq!(
            (state.clock.current_tick, state.clock.current_game_tick),
            (1, 1)
        );
        state.bench.showing_user_stats = 1;
        advance_clock(&mut state, &Amiga50Hz);
        assert_eq!(state.clock.current_game_tick, 1);
        advance_clock(&mut state, &Dos70Hz);
        assert_eq!(state.clock.current_game_tick, 2);
        state.replay.paused = 1;
        advance_clock(&mut state, &Dos70Hz);
        assert_eq!(
            (state.clock.current_tick, state.clock.current_game_tick),
            (4, 2)
        );
    }

    #[test]
    fn the_frame_s_ticks_are_those_since_the_last() {
        let mut state = MatchState::default();
        state.clock.current_game_tick = 5;
        state.clock.last_game_tick = 2;
        assert_eq!(read_timer_delta(&mut state), 3);
        assert_eq!(state.clock.last_frame_ticks, 3);
        assert_eq!(read_timer_delta(&mut state), 0);
    }
}
