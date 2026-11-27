//! A match played a frame at a time (upstream src/game_loop.c `GameLoop`'s body and
//! `GameLoop_Frame`, stepped as src/netplay_match.c's frame step steps it): the match set up and
//! its loop started (`Match::kick_off`), then each frame from the players' inputs
//! (`Match::step`): the inputs applied, the frame (`frame`), the frame's ticks, the camera's
//! frame end and the vertical blank's fade tick. What the match keeps from frame to frame
//! outside its state is the `Match`'s: its rules, its teams' form and faces, the session's
//! formations, the keyboard's queue, the .HIL's scenes, the sprites queued to be drawn.
//!
//! The view's: the drawing, the highlights' and the instant replay's playback (the frames that
//! leave for them, `FrameResult::Highlights` and `FrameResult::InstantReplay`), the match's
//! quit (the window closed), the fades' palettes, the after-match menus.

mod frame;
mod replay;

use thiserror::Error;

use openswos_game_style::GameStyle;

use super::animated_patterns::PatternsError;
use super::ball_physics::UpdateBallError;
use super::bench::BenchError;
use super::camera::{CameraError, set_camera_coordinates, sim_camera_centre_x, sim_camera_max_y};
use super::display::{DisplayError, DrawQueue};
use super::fade::{FadeError, fade_in_tick};
use super::form::FormRoll;
use super::game_state::ClockError;
use super::highlight::{HilScenes, ReplayError, RingError};
use super::hud::HudError;
use super::input::PlayerInput;
use super::keys::{KeyQueue, KeysError, get_key};
use super::match_setup::{KickOff, SetUpError, init_game_restore_teams};
use super::match_step::{advance_clock, apply_input, read_timer_delta};
use super::player_anim::AnimError;
use super::player_positioning::TacticsTable;
use super::player_sprites::Faces;
use super::random::rand;
use super::referee::RefereeError;
use super::rules::MatchRules;
use super::sound::{Cue, DosEvent};
use super::state::MatchState;
use super::statistics::StatisticsError;
use super::team_control::ApplyError;

/// Where a training game's camera starts (x, y), in both releases.
const TRAINING_START: (i16, i16) = (168, 313);

/// The y a match's camera starts at when it starts at the top goal's end.
const TOP_END_Y: i16 = 16;

/// The DOS release's match start's argument: the top team's shirt colour's bits, and a training
/// game's bit (`DOS_EV_MATCH_START`'s).
const SHIRT_COLOUR_BITS: i16 = 0x0F;

/// See [`SHIRT_COLOUR_BITS`].
const TRAINING_BIT: u16 = 0x100;

/// How a frame ended (upstream `GameFrameResult`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameResult {
    /// Played (`GAME_FRAME_DONE`).
    Done,
    /// Held by the user's statistics, up into the next frame (`GAME_FRAME_HELD`).
    Held,
    /// Held paused: the next step goes on inside the pause, its keys read there (upstream's
    /// pause waits for the keyboard inside the frame).
    Paused,
    /// The match is over (`GAME_FRAME_MATCH_OVER`).
    MatchOver,
    /// Left for the highlights' playback, the screen faded out (`GAME_FRAME_DETOUR`).
    Highlights,
    /// Left for an instant replay's playback, the screen faded out (`GAME_FRAME_DETOUR`).
    InstantReplay,
}

/// A frame stepped: how it ended, the cues it sent the audio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameEvents {
    /// How the frame ended.
    pub result: FrameResult,
    /// The cues it sent the audio, in their order.
    pub cues: Vec<Cue>,
}

/// Why the match cannot be set up or stepped: a layer refuses what upstream reads past.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FrameError {
    /// The match's set-up.
    #[error("the set-up: {0}")]
    SetUp(#[from] SetUpError),
    /// The keys.
    #[error("the keys: {0}")]
    Keys(#[from] KeysError),
    /// The statistics.
    #[error("the statistics: {0}")]
    Statistics(#[from] StatisticsError),
    /// A fade.
    #[error("a fade: {0}")]
    Fade(#[from] FadeError),
    /// The camera.
    #[error("the camera: {0}")]
    Camera(#[from] CameraError),
    /// The highlights' ring.
    #[error("the highlights' ring: {0}")]
    Ring(#[from] RingError),
    /// The clock.
    #[error("the clock: {0}")]
    Clock(#[from] ClockError),
    /// The teams' controls.
    #[error("the teams' controls: {0}")]
    Controls(#[from] ApplyError),
    /// The ball or the goalkeepers' sprites.
    #[error("the ball: {0}")]
    Ball(#[from] UpdateBallError),
    /// The players' animation.
    #[error("the players' animation: {0}")]
    Anim(#[from] AnimError),
    /// The referee.
    #[error("the referee: {0}")]
    Referee(#[from] RefereeError),
    /// The draw list (the adverts, the result, the sprites).
    #[error("the draw list: {0}")]
    Display(#[from] DisplayError),
    /// The HUD's numbers and names.
    #[error("the HUD: {0}")]
    Hud(#[from] HudError),
    /// The crowd's patterns.
    #[error("the crowd's patterns: {0}")]
    Patterns(#[from] PatternsError),
    /// The bench.
    #[error("the bench: {0}")]
    Bench(#[from] BenchError),
    /// An instant replay's frame.
    #[error("the replay: {0}")]
    Replay(#[from] ReplayError),
    /// An instant replay waits for ever: paused with no key to go on, or its frames never end.
    #[error("the instant replay waits for ever")]
    ReplayForEver,
    /// The scoring team is the -1 sentinel (upstream reads through it).
    #[error("the scoring team is the -1 sentinel")]
    NoScoringTeam,
}

/// What the match is set up with: its rules, its teams' form and faces, the session's
/// formations.
#[derive(Debug, Clone)]
pub struct MatchSetUp {
    /// The match's rules (its card chance the set-up's draw).
    pub rules: MatchRules,
    /// The players' form (its game's draw the set-up's).
    pub form: FormRoll,
    /// The faces the players' pictures are drawn with.
    pub faces: Faces,
    /// The session's formations.
    pub tactics: TacticsTable,
}

/// A match: its state and what it keeps from frame to frame outside it.
#[derive(Debug, Clone)]
pub struct Match {
    /// The match's state.
    pub state: MatchState,
    /// The game style.
    pub style: &'static dyn GameStyle,
    /// What it is set up with.
    pub set_up: MatchSetUp,
    /// The keyboard's queue.
    pub keys: KeyQueue,
    /// The .HIL's scenes kept.
    pub scenes: HilScenes,
    /// The sprites queued to be drawn.
    pub draw: DrawQueue,
    /// The audio's gate of the ball's sounds, set at each vertical blank (`_audioDbgFlagA`:
    /// `AudioIRQUpdateChannels`' answer; 0 without an audio).
    pub audio_flag: u8,
    /// Whether the last frame was held paused, the next going on inside the pause.
    paused: bool,
    /// Whether the highlights are asked for, a frame leaving for them (`_goIntoHighlightsLoop`).
    go_into_highlights: bool,
}

impl Match {
    /// The match set up from its teams at the kick-off (upstream `InitGameRestoreTeams`) and its
    /// loop started (`GameLoop`'s body before its frames): the frame's flags cleared, the DOS
    /// release's match start, the camera at its start (a training game's place, else either
    /// goal's end by a draw, centred across), the frame's ticks read, the keyboard's queue
    /// emptied, the first frame's end.
    ///
    /// # Errors
    ///
    /// [`FrameError::SetUp`] when the match cannot be set up.
    pub fn kick_off(
        mut state: MatchState,
        style: &'static dyn GameStyle,
        mut set_up: MatchSetUp,
        (kick_off, keys): (&KickOff, KeyQueue),
    ) -> Result<Self, FrameError> {
        let draws = init_game_restore_teams(
            &mut state,
            (style, &set_up.rules),
            (&set_up.form, &set_up.faces, &set_up.tactics),
            kick_off,
        )?;
        set_up.rules.card_chance = draws.card_chance;
        set_up.form.game_draw = draws.game_draw;
        let mut game = Self {
            state,
            style,
            set_up,
            keys,
            scenes: HilScenes::default(),
            draw: DrawQueue::default(),
            audio_flag: 0,
            paused: false,
            go_into_highlights: false,
        };
        game.start_loop();
        Ok(game)
    }

    /// The loop's start (`GameLoop`'s body before its frames).
    fn start_loop(&mut self) {
        let rules = &self.set_up.rules;
        let state = &mut self.state;
        let replay = &mut state.replay;
        replay.game_canceled = 0;
        replay.instant_replay_flag = 0;
        replay.save_highlight_scene = 0;
        replay.fade_and_save_highlight_scene = 0;
        replay.space_replay_timer = 0;
        let shirt = state.teams.top_team_in_game.primary_kit.shirt_colour & SHIRT_COLOUR_BITS;
        let training = if rules.training { TRAINING_BIT } else { 0 };
        state.cues.push(Cue::Dos(
            DosEvent::MatchStart,
            shirt.cast_unsigned() | training,
        ));
        let (x, y) = if rules.training {
            TRAINING_START
        } else {
            let y = if (rand(state, rules) & 1) != 0 {
                sim_camera_max_y(rules.view)
            } else {
                TOP_END_Y
            };
            (sim_camera_centre_x(rules.view), y)
        };
        // The camera moved there and the pitch scrolled to it (`ReplayUpdateCameraAndSwapBuffers`).
        set_camera_coordinates(state, x, y);
        state.camera.camera_coordinates_valid = 1;
        read_timer_delta(state);
        while get_key(state, &mut self.keys) != 0 {}
        self.end_frame();
    }

    /// One frame from the players' inputs (src/netplay_match.c's frame step): the inputs
    /// applied (`MatchStep_ApplyInput`), the frame (`GameLoop_Frame`); a frame played or held,
    /// its ticks (`MatchStep_AdvanceClock`) and its end. The frame's cues taken.
    ///
    /// # Errors
    ///
    /// [`FrameError`] when a layer refuses the state (upstream reads past its tables or through
    /// a pointer to nothing, or waits for ever).
    pub fn step(&mut self, inputs: [PlayerInput; 2]) -> Result<FrameEvents, FrameError> {
        apply_input(&mut self.state, inputs, &mut self.keys);
        let controls = inputs.map(|input| input.controls);
        let result = frame::frame(self, controls)?;
        self.paused = result == FrameResult::Paused;
        match result {
            FrameResult::Done | FrameResult::Held => {
                advance_clock(&mut self.state, self.style);
                self.end_frame();
            }
            FrameResult::Paused
            | FrameResult::MatchOver
            | FrameResult::Highlights
            | FrameResult::InstantReplay => {}
        }
        Ok(FrameEvents {
            result,
            cues: self.state.cues.take(),
        })
    }

    /// A frame's end (`GameLoop_EndFrame`, without the showing): the buffers swapped, the camera
    /// set again where it is (`SetCameraCoordinates`: kept within the pan), then the vertical
    /// blank's work (`_Int3TimerHandler`): its fade ticks (no fade-out under way between frames)
    /// and the audio's flag. The clocks are the frame step's.
    fn end_frame(&mut self) {
        let camera = &self.state.camera;
        let (x, y) = (camera.camera_x.whole(), camera.camera_y.whole());
        set_camera_coordinates(&mut self.state, x, y);
        self.vertical_blank();
    }

    /// Whether the highlights are asked for, the next frame leaving for them.
    #[must_use]
    pub const fn highlights_asked(&self) -> bool {
        self.go_into_highlights
    }

    /// The vertical blank's work the match reads: the fade-in's tick, the audio's flag.
    fn vertical_blank(&mut self) {
        fade_in_tick(&mut self.state);
        self.state.unregistered.audio_flag = self.audio_flag;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_engine::fade::FADE_SENTINEL;
    use crate::match_engine::form::GameTeam;
    use crate::match_engine::input::Controls;
    use crate::match_engine::portable::{Pointer, RingByte, SpritesTableSlot};
    use crate::match_engine::sprites::TEAM_PLAYERS;
    use crate::match_engine::state::{GOAL_RING_LEN, LB_EXTRA_LEN};
    use crate::sim::{Day, MatchTeam, RECORD_LEN};
    use openswos_common::ByteReader;
    use openswos_game_style::Amiga50Hz;
    use openswos_tac_resource::{TACTICS_RECORD_LEN, TeamTactics};

    /// No player's input.
    const IDLE: [PlayerInput; 2] = [PlayerInput {
        controls: Controls(0),
        key: 0,
    }; 2];

    /// The pause's key (`P`).
    const PAUSE: u8 = b'P';

    /// A match kicked off from blank records and formations, its teams' tables the game's, the
    /// game played.
    fn kicked_off(rules: MatchRules) -> Match {
        kicked_off_in(rules, 0)
    }

    /// As [`kicked_off`], the top team's shirt of colour `shirt`.
    fn kicked_off_in(rules: MatchRules, shirt: i16) -> Match {
        kicked_off_from(rules, |state| {
            state.teams.top_team_in_game.primary_kit.shirt_colour = shirt;
        })
    }

    /// As [`kicked_off`], the state first `prepared`.
    fn kicked_off_from(rules: MatchRules, prepared: impl FnOnce(&mut MatchState)) -> Match {
        let mut state = MatchState::default();
        prepared(&mut state);
        state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        for (first, number) in [(0, 1), (TEAM_PLAYERS, 2)] {
            for (ordinal, player) in
                (1..).zip(SpritesTableSlot(first).players().expect("11 sprites"))
            {
                state.sprites[player].team_number = number;
                state.sprites[player].player_ordinal = ordinal;
            }
        }
        state.highlights.goal_base_ptr = Pointer::To(RingByte(0));
        state.highlights.next_goal_ptr = Pointer::To(RingByte(
            u16::try_from(GOAL_RING_LEN).expect("a ring's byte"),
        ));
        // The game played, as the menus set it before the set-up.
        state.clock.play_game = 1;
        let kick_off = KickOff {
            top: state.teams.top_team_in_game.clone(),
            bottom: state.teams.bottom_team_in_game.clone(),
            long_bench: [0; LB_EXTRA_LEN],
        };
        let team = GameTeam {
            record: MatchTeam::selected(&[0; RECORD_LEN]),
            price_rank: 0,
            appearance: 0,
        };
        let blank = [0; TACTICS_RECORD_LEN];
        let set_up = MatchSetUp {
            rules,
            form: FormRoll {
                teams: [team.clone(), team],
                game_draw: 0,
                friendly: false,
                random_pitch: false,
                day: Day {
                    season: 0,
                    seed: 0,
                    phase: 0,
                },
                random_seed: 0,
            },
            faces: Faces::default(),
            tactics: TacticsTable(std::array::from_fn(|_| {
                TeamTactics::read(&mut ByteReader::new(&blank)).expect("a tactics record")
            })),
        };
        let keys = KeyQueue::of_scancodes(&[1, 2]).expect("two keys");
        Match::kick_off(state, &Amiga50Hz, set_up, (&kick_off, keys)).expect("kicked off")
    }

    #[test]
    fn the_loop_starts_at_a_goal_s_end_its_keys_read() {
        for (draw, end) in [(0, 16), (1, 592)] {
            let game = kicked_off(MatchRules {
                fixed_random: Some(draw),
                ..MatchRules::default()
            });
            let camera = &game.state.camera;
            assert_eq!(
                (camera.camera_x.whole(), camera.camera_y.whole()),
                (168, end)
            );
            assert_eq!(camera.camera_coordinates_valid, 1);
            assert!(game.keys.scancodes().is_empty());
        }
        let training = kicked_off(MatchRules {
            training: true,
            ..MatchRules::default()
        });
        let camera = &training.state.camera;
        assert_eq!(
            (camera.camera_x.whole(), camera.camera_y.whole()),
            (168, 313)
        );
    }

    #[test]
    fn the_dos_release_is_told_the_top_team_s_shirt_and_a_training_game() {
        let start = |training: bool| {
            let game = kicked_off_in(
                MatchRules {
                    training,
                    ..MatchRules::default()
                },
                0x1E,
            );
            game.state.cues.clone().take()
        };
        assert!(start(false).contains(&Cue::Dos(DosEvent::MatchStart, 0x0E)));
        assert!(start(true).contains(&Cue::Dos(DosEvent::MatchStart, 0x10E)));
    }

    #[test]
    fn the_set_up_s_draws_are_kept_and_the_frame_s_flags_cleared() {
        let game = kicked_off_from(
            MatchRules {
                fixed_random: Some(5),
                ..MatchRules::default()
            },
            |state| {
                let replay = &mut state.replay;
                replay.game_canceled = 1;
                replay.instant_replay_flag = 1;
                replay.save_highlight_scene = 1;
                replay.fade_and_save_highlight_scene = 1;
                replay.space_replay_timer = 1;
            },
        );
        // The draw 5: the card chances' third of a 3 minutes' game, 4.
        assert_eq!(
            (game.set_up.rules.card_chance, game.set_up.form.game_draw),
            (4, 5)
        );
        let replay = &game.state.replay;
        assert_eq!(
            (
                replay.game_canceled,
                replay.instant_replay_flag,
                replay.save_highlight_scene,
                replay.fade_and_save_highlight_scene,
                replay.space_replay_timer
            ),
            (0, 0, 0, 0, 0)
        );
    }

    #[test]
    fn a_frame_is_played_and_ticks() {
        let mut game = kicked_off(MatchRules::default());
        let (frames, ticks) = (game.state.clock.frame_count, game.state.clock.current_tick);
        let events = game.step(IDLE).expect("stepped");
        assert_eq!(events.result, FrameResult::Done);
        assert_eq!(game.state.clock.frame_count, frames + 1);
        assert_eq!(game.state.clock.current_tick, ticks + 1);
        assert!(
            game.state.cues.clone().take().is_empty(),
            "the frame's cues taken"
        );
    }

    #[test]
    fn a_paused_frame_goes_on_inside_the_pause() {
        let mut game = kicked_off(MatchRules::default());
        game.state.replay.paused = 1;
        game.state.clock.current_game_tick = 7;
        game.state.clock.last_game_tick = 5;
        let ticks = game.state.clock.current_tick;
        assert_eq!(
            game.step(IDLE).expect("stepped").result,
            FrameResult::Paused
        );
        assert_eq!(game.state.clock.last_frame_ticks, 2);
        assert_eq!(game.state.clock.current_tick, ticks, "no ticks while held");
        game.state.clock.current_game_tick = 9;
        assert_eq!(
            game.step(IDLE).expect("stepped").result,
            FrameResult::Paused
        );
        assert_eq!(
            game.state.clock.last_frame_ticks, 2,
            "the frame's ticks read once"
        );
        let pause = PlayerInput {
            controls: Controls(0),
            key: PAUSE,
        };
        assert_eq!(
            game.step([pause, IDLE[1]]).expect("stepped").result,
            FrameResult::Done
        );
        assert_eq!(game.state.replay.paused, 0);
    }

    #[test]
    fn the_statistics_hold_the_frame_and_the_match_s_end_ends_it() {
        let mut game = kicked_off(MatchRules::default());
        game.state.bench.showing_user_stats = 1;
        let frames = game.state.clock.frame_count;
        assert_eq!(game.step(IDLE).expect("stepped").result, FrameResult::Held);
        assert_eq!(
            game.state.clock.frame_count, frames,
            "held before its counters"
        );
        game.state.bench.showing_user_stats = 0;
        game.state.clock.play_game = 0;
        assert_eq!(
            game.step(IDLE).expect("stepped").result,
            FrameResult::MatchOver
        );
    }

    /// A match kicked off, twelve frames played (recorded in the ring), an instant replay started
    /// at the first, the screen faded in: the frame fades it out, the replay's passes fade it in
    /// over five, and only then is fire read.
    fn recorded() -> Match {
        let mut game = kicked_off(MatchRules::default());
        for _ in 0..12 {
            game.step(IDLE).expect("stepped");
        }
        game.state.highlights.current_goal_ptr = Pointer::To(RingByte(0));
        game.state.replay.replay_state = 1;
        game.state.flow.fade_state = 1;
        game
    }

    #[test]
    fn the_user_s_fire_cuts_an_instant_replay_short() {
        let mut game = recorded();
        game.state.replay.user_requested_replay = 1;
        let fire = PlayerInput {
            controls: Controls(Controls::FIRE),
            key: 0,
        };
        assert_eq!(
            game.step([IDLE[0], fire]).expect("stepped").result,
            FrameResult::InstantReplay
        );
        assert_eq!(game.state.flow.fire_blocked, 1);
        assert_eq!(game.state.replay.replay_state, 0);
    }

    #[test]
    fn an_instant_replay_leaves_the_frame_faded_out_a_fade_in_asked_once_faded_out() {
        let mut game = recorded();
        let camera = (
            game.state.camera.camera_x.whole(),
            game.state.camera.camera_y.whole(),
        );
        assert_eq!(
            game.step(IDLE).expect("stepped").result,
            FrameResult::InstantReplay
        );
        assert_eq!(game.state.flow.fade_state, 0);
        assert_eq!(
            game.state.replay.replay_state, 0,
            "played to the ring's end"
        );
        assert_eq!(
            (
                game.state.camera.camera_x.whole(),
                game.state.camera.camera_y.whole()
            ),
            camera,
            "the camera put back"
        );
        assert_eq!(game.state.flow.fire_blocked, 0);
        let mut faded = kicked_off(MatchRules::default());
        faded.state.flow.fade_state = 0;
        faded.state.flow.fade_init_flag = FADE_SENTINEL;
        faded.step(IDLE).expect("stepped");
        assert_eq!(
            faded.state.flow.fade_init_flag, 0x20,
            "asked, then its first tick"
        );
    }
}
