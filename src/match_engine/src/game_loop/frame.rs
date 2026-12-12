//! A frame of the match (upstream src/game_loop.c `GameLoop_Frame`, its input a frame at a time:
//! `_gFrameStepInput`): the frame's ticks read; the pause, its keys read a vertical blank at a
//! time; the user's statistics held up; the frame's counters, its key; the match's end; a
//! fade-in asked for once faded out; the detours to the highlights and an instant replay; then
//! the camera, the frame's start in the highlights' ring, the samples, the clock, the teams'
//! controls, the ball, the players, the referee, the corner flags and the S, the adverts, the
//! goalkeepers' sprites, the HUD, the result, the crowd, the sprites, the bench, the statistics,
//! the frame's end in the ring, a scene kept (faded out and in, or not), an instant replay
//! started or stopped.

use super::super::adverts::{manage_advertisements, spin_big_s_sprite, update_corner_flag_sprite};
use super::super::animated_patterns::draw_animated_patterns;
use super::super::ball_physics::{do_goalkeeper_sprites, update_ball};
use super::super::bench::{BenchSetUp, bench_check_controls, draw_bench_and_subs_menu};
use super::super::camera::{move_camera, render_camera_x, render_camera_y};
use super::super::display::draw_sprites;
use super::super::fade::{FADE_ASKED, FADE_SENTINEL, fade_in, fade_out_to_black};
use super::super::game_state::{show_result, update_time};
use super::super::highlight::{
    Record, handle_instant_replay_state_switch, save_coordinates, save_highlight_scene,
};
use super::super::hud::{mark_player, set_current_player_name, update_controlled_player_numbers};
use super::super::input::Controls;
use super::super::keys::{KeyRequest, get_key, main_keys_check};
use super::super::match_step::read_timer_delta;
use super::super::player_anim::move_players;
use super::super::referee::{update_booked_player_number_sprite, update_referee};
use super::super::sound::play_enqueued_samples;
use super::super::statistics::update_statistics;
use super::super::team_control::update_and_apply_team_controls;
use super::replay::play_instant_replay_loop;
use super::{FrameError, FrameResult, Match};
use crate::state::ReplayState;

/// The frame (upstream `GameLoop_Frame`), from the players' controls.
///
/// # Errors
///
/// [`FrameError`] when a layer refuses the state.
pub(super) fn frame(game: &mut Match, controls: [Controls; 2]) -> Result<FrameResult, FrameError> {
    if !game.paused {
        read_timer_delta(&mut game.state);
        // The mouse's cursor hidden over the pitch: the view's.
    }
    while game.state.replay.paused != 0 {
        // A vertical blank waited for, then the keys: input a frame at a time, the frame is
        // held paused once they are read (the next step's keys read here).
        game.vertical_blank();
        game.go_into_highlights |= keys(game)?;
        play_enqueued_samples(&mut game.state, &game.set_up.rules);
        if game.state.replay.paused != 0 && game.keys.scancodes().is_empty() {
            return Ok(FrameResult::Paused);
        }
    }
    if game.state.bench.showing_user_stats != 0 {
        // `KeepStatisticsOnScreen`, a pass at a time: the overlay stays up into the next frame.
        game.vertical_blank();
        game.go_into_highlights |= keys(game)?;
        play_enqueued_samples(&mut game.state, &game.set_up.rules);
        update_statistics(&mut game.state, controls)?;
        if game.state.bench.showing_user_stats != 0 {
            return Ok(FrameResult::Held);
        }
    }
    let state = &mut game.state;
    state.clock.frame_count = state.clock.frame_count.wrapping_add(1);
    if state.replay.space_replay_timer != 0 {
        state.replay.space_replay_timer -= 1;
    }
    // The sprites' undraw and the bench's panel copied back (`_subsWriteOnly`): the view's.
    game.go_into_highlights |= keys(game)?;
    let state = &mut game.state;
    if state.clock.play_game == 0 {
        return Ok(FrameResult::MatchOver);
    }
    if state.flow.fade_state == 0 && state.flow.fade_init_flag == FADE_SENTINEL {
        state.flow.fade_init_flag = FADE_ASKED;
    }
    if game.go_into_highlights {
        fade_out_to_black(state)?;
        // The highlights' playback: the view's, which ends it.
        game.go_into_highlights = false;
        return Ok(FrameResult::Highlights);
    }
    if state.replay.replay_state != ReplayState::None {
        fade_out_to_black(state)?;
        play_instant_replay_loop(game, controls)?;
        return Ok(FrameResult::InstantReplay);
    }
    play(game, controls)?;
    finish(game)?;
    Ok(FrameResult::Done)
}

/// The frame's key read and run (`GetKey`, `MainKeysCheck`): whether it asks for the
/// highlights.
fn keys(game: &mut Match) -> Result<bool, FrameError> {
    let key = get_key(&mut game.state, &mut game.keys);
    run_key(game, key)
}

/// `key` run (`MainKeysCheck`): whether it asks for the highlights. A fade it asks for is waited
/// for by the keys.
pub(super) fn run_key(game: &mut Match, key: u16) -> Result<bool, FrameError> {
    let request = main_keys_check(
        &mut game.state,
        (&game.set_up.rules, &game.set_up.tactics),
        key,
    )?;
    Ok(match request {
        KeyRequest::Highlights => true,
        KeyRequest::None | KeyRequest::Fade => false,
    })
}

/// The frame's play: the camera to the bench's controls and the statistics.
fn play(game: &mut Match, controls: [Controls; 2]) -> Result<(), FrameError> {
    let Match {
        state,
        style,
        set_up,
        draw,
        ..
    } = game;
    let (style, rules) = (*style, &set_up.rules);
    move_camera(state, rules, style)?;
    // The pitch scrolled to the camera (`ScrollToCurrent`), which leaves its coordinates valid.
    state.camera.camera_coordinates_valid = 1;
    // The frame's start in the ring, the camera as the screen sees it (the SDL build's).
    let start = Record::FrameStart {
        x: render_camera_x(state, rules.view).cast_unsigned(),
        y: render_camera_y(state, rules.view).cast_unsigned(),
    };
    save_coordinates(state, start)?;
    play_enqueued_samples(state, rules);
    update_time(state, style, rules)?;
    update_and_apply_team_controls(state, (style, rules), &set_up.tactics, controls)?;
    update_ball(state, style, rules)?;
    move_players(state)?;
    update_referee(state, style)?;
    // `InjuryUpdateTickGuard`: nothing in the C.
    update_corner_flag_sprite(state, rules);
    spin_big_s_sprite(state, rules);
    manage_advertisements(state, rules)?;
    do_goalkeeper_sprites(state, style)?;
    update_controlled_player_numbers(state, rules)?;
    mark_player(state)?;
    set_current_player_name(state, rules)?;
    update_booked_player_number_sprite(state, rules, style)?;
    show_result(state, rules, style)?;
    draw_animated_patterns(state, rules)?;
    draw_sprites(state, rules, draw)?;
    draw_bench_and_subs_menu(state, rules)?;
    let bench = BenchSetUp {
        form: &set_up.form,
        faces: &set_up.faces,
        tactics: &set_up.tactics,
    };
    bench_check_controls(state, (style, rules), bench, controls)?;
    update_statistics(state, controls)?;
    Ok(())
}

/// The frame's end: its end in the ring, a scene kept (faded out and in for its key), an instant
/// replay started or stopped.
fn finish(game: &mut Match) -> Result<(), FrameError> {
    let Match {
        state,
        set_up,
        scenes,
        ..
    } = game;
    save_coordinates(state, Record::FrameEnd)?;
    if state.replay.save_highlight_scene != 0 {
        save_highlight_scene(state, scenes)?;
        state.replay.save_highlight_scene = 0;
    }
    if state.replay.fade_and_save_highlight_scene != 0 {
        // `FadeAndSaveHighlightScene`.
        fade_out_to_black(state)?;
        save_highlight_scene(state, scenes)?;
        fade_in(state)?;
        state.replay.fade_and_save_highlight_scene = 0;
    }
    if state.replay.instant_replay_flag != 0 {
        handle_instant_replay_state_switch(state, &set_up.rules)?;
        state.replay.instant_replay_flag = 0;
        state.camera.goal_camera_mode = 0;
    }
    Ok(())
}
