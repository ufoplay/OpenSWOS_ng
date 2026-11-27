//! `openswos_core::match_engine::game_loop`'s frame against upstream's src/game_loop.c
//! `GameLoop_Frame`, stepped as src/netplay_match.c's step steps it (`MatchStep_ApplyInput`, the
//! frame; a frame played or held, `MatchStep_AdvanceClock`, the camera's frame end, the vertical
//! blank's fade ticks): a match kicked off on a random state from random teams (their players'
//! record indices and faces as the set-up's test draws them, a long bench or not, any game's
//! length, a training game or not, both releases), then frames of random inputs (the sticks,
//! the fire and the bench's button, keys now and then; at one of them the pause, the user's
//! statistics, an instant replay asked for or the game's end set), each frame run from our state
//! on both sides: the state (the HUD sprites' places too), the frame's result, the cues, the
//! keyboard's queue and the .HIL's scenes alike. A case stops at a frame ours refuses, one that
//! ends the match, leaves for a playback or is held paused (upstream's pause waits inside the
//! frame), or once a sprite has left the span upstream's deltas are defined in.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, bound_sprites, bounded, random_state, tactics};
use openswos_core::match_engine::form::{FormRoll, GameTeam};
use openswos_core::match_engine::game_loop::{FrameResult, Match, MatchSetUp};
use openswos_core::match_engine::highlight::HilScenes;
use openswos_core::match_engine::input::{Controls, PlayerInput};
use openswos_core::match_engine::keys::{KEYCODES, KeyQueue};
use openswos_core::match_engine::match_setup::KickOff;
use openswos_core::match_engine::player_sprites::Faces;
use openswos_core::match_engine::portable::{Pointer, RingByte, SpritesTableSlot};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::sound::Cue;
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{GOAL_RING_LEN, MatchState, Shape};
use openswos_core::sim::{Day, MatchTeam};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{
    AudioCall, FacesSetup, FormSetup, KeyQueueSetup, MatchFn, STEP_PAUSED, TEAM_RECORD,
};
use proptest::prelude::*;

/// A team record's byte of its country, of its place in the file, of its controls.
const COUNTRY: usize = 0;

/// See [`COUNTRY`].
const ORDINAL: usize = 1;

/// See [`COUNTRY`].
const CONTROLS: usize = 4;

/// A team's record's players: their records' first byte, its bytes, a player's price's byte.
const PLAYERS: std::ops::Range<usize> = 76..TEAM_RECORD;

/// See [`PLAYERS`].
const PLAYER_BYTES: usize = 38;

/// See [`PLAYERS`].
const PRICE: usize = 32;

/// The price steps a player's file price is within (`0` to `49`).
const PRICE_STEPS: u8 = 50;

/// The game's lengths (3, 5, 7, 10 minutes).
const GAME_LENGTHS: u16 = 4;

/// The seed's bits the kick-off's random state is drawn from instead.
const KICK_OFF_SEED: u64 = 0x5EED_0FF5;

/// The most frames a case steps.
const FRAMES: usize = 24;

/// The keyboard's queue's bytes upstream keeps (`_keyBuffer`'s 12).
const BUFFER: usize = 12;

/// The controls' bits (`MATCH_*`): up, down, left, right, fire, the bench's button.
const STICK: [u8; 7] = [0, 0x01, 0x02, 0x04, 0x08, 0x20, 0x40];

/// The crowd's draws within the stands, and its table's entries.
const CROWD_DRAWS: u8 = 63;

/// See [`CROWD_DRAWS`].
const CROWD_TABLE: u16 = 64;

/// Face 3's frames' offsets drawn up to (its frames past the players' pictures' first).
const FACE3_OFFSETS: i16 = 64;

/// The pictures a sprite shows one of.
const PICTURE_COUNT: i16 = 2931;

/// What a case sets before one of its frames: nothing, the pause, the user's statistics up, an
/// instant replay under way, the game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    /// Nothing.
    None,
    /// The pause.
    Pause,
    /// The user's statistics up.
    Statistics,
    /// An instant replay asked for (its key's flag: the frame's end starts it, the next frame
    /// plays it through).
    Replay,
    /// The game ended.
    Over,
}

fn event() -> impl Strategy<Value = (Event, usize)> {
    (
        prop_oneof![
            4 => Just(Event::None),
            1 => Just(Event::Pause),
            1 => Just(Event::Statistics),
            1 => Just(Event::Replay),
            1 => Just(Event::Over),
        ],
        0..FRAMES,
    )
}

/// `event` set on `state`.
fn set(state: &mut MatchState, event: Event) {
    match event {
        Event::None => {}
        Event::Pause => state.replay.paused = 1,
        Event::Statistics => state.bench.showing_user_stats = 1,
        Event::Replay => state.replay.instant_replay_flag = 1,
        Event::Over => state.clock.play_game = 0,
    }
}

/// The span the places are drawn in ([`bounded`]'s), within which no difference overflows.
const SPAN: std::ops::Range<i16> = -1000..2000;

/// Whether the players', the ball's and the referee's places are within [`SPAN`], where
/// upstream's deltas between them are defined: past it a difference may overflow (upstream's
/// undefined behaviour).
fn within_span(state: &MatchState) -> bool {
    let players = [0, TEAM_PLAYERS]
        .into_iter()
        .flat_map(|first| SpritesTableSlot(first).players().expect("11 sprites"));
    players
        .chain([SpriteId::Ball, SpriteId::Referee])
        .all(|sprite| {
            let placed = &state.sprites[sprite];
            [placed.x.whole(), placed.y.whole()]
                .into_iter()
                .all(|at| SPAN.contains(&at))
        })
}

/// The answer upstream's step gives for a frame's result.
fn answer(result: FrameResult) -> i64 {
    match result {
        FrameResult::Done => 0,
        FrameResult::Held => 1,
        FrameResult::Highlights | FrameResult::InstantReplay => 2,
        FrameResult::MatchOver => 3,
        FrameResult::Paused => STEP_PAUSED,
    }
}

/// The audio's call of a cue.
fn call(cue: Cue) -> AudioCall {
    match cue {
        Cue::Wave { channel, wave } => AudioCall::Wave { channel, wave },
        Cue::Preset(preset) => AudioCall::Preset(preset),
        Cue::Volume { channel, volume } => AudioCall::Volume { channel, volume },
        Cue::Dos(event, arg) => AudioCall::Dos {
            event: event as u8,
            arg,
        },
    }
}

/// The oracle's keyboard queue of `queue`'s scancodes.
fn queue_setup(queue: &KeyQueue) -> KeyQueueSetup {
    let mut buffer = [0; BUFFER];
    buffer[..queue.scancodes().len()].copy_from_slice(queue.scancodes());
    KeyQueueSetup {
        buffer,
        count: u16::try_from(queue.scancodes().len()).expect("ten keys"),
    }
}

/// `scenes`' bytes, one after another.
fn bytes(scenes: &HilScenes) -> Vec<u8> {
    scenes
        .0
        .iter()
        .flat_map(|scene| scene.iter().copied())
        .collect()
}

/// A team's record: random bytes, its controls drawn, its players' prices within the steps.
fn record() -> impl Strategy<Value = [u8; TEAM_RECORD]> {
    (
        prop::collection::vec(any::<u8>(), TEAM_RECORD),
        prop_oneof![3 => 0u8..=2, 1 => any::<u8>()],
    )
        .prop_map(|(bytes, controls)| {
            let mut record = [0; TEAM_RECORD];
            record.copy_from_slice(&bytes);
            record[CONTROLS] = controls;
            for at in PLAYERS.step_by(PLAYER_BYTES) {
                record[at + PRICE] %= PRICE_STEPS;
            }
            record
        })
}

/// A team's players drawn: their record indices, their faces, face 3's or not.
fn players() -> impl Strategy<Value = Vec<(i8, i8, bool)>> {
    prop::collection::vec((0i8..16, 0i8..4, prop::bool::weighted(0.2)), 11)
}

/// A frame's inputs: each player's controls and key.
fn inputs() -> impl Strategy<Value = [(u8, u8); 2]> {
    let player = (
        prop_oneof![4 => prop::sample::select(STICK.to_vec()), 1 => any::<u8>()],
        prop_oneof![30 => Just(0u8), 1 => prop::sample::select(KEYCODES.to_vec())],
    );
    [player.clone(), player]
}

/// `state` made a match's to kick off from: the game's sprites' tables, its players numbered as
/// the set-up numbers them, the highlights' ring whole, the game played, nothing paused, held or
/// replayed, no highlights played back, the bench closed, its places within a span.
fn base(state: &mut MatchState) {
    state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
    state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
    for (first, number) in [(0, 1), (TEAM_PLAYERS, 2)] {
        for (ordinal, player) in (1..).zip(SpritesTableSlot(first).players().expect("11 sprites")) {
            state.sprites[player].team_number = number;
            state.sprites[player].player_ordinal = ordinal;
        }
    }
    state.highlights.goal_base_ptr = Pointer::To(RingByte(0));
    state.highlights.next_goal_ptr = Pointer::To(RingByte(
        u16::try_from(GOAL_RING_LEN).expect("a ring's byte"),
    ));
    state.clock.play_game = 1;
    // Not paused, no statistics up, no replay under way: a match's start.
    state.replay.paused = 0;
    state.bench.showing_user_stats = 0;
    state.replay.replay_state = 0;
    state.replay.play_highlight_flag = 0;
    // The bench closed, nobody coming on or going off.
    let bench = &mut state.bench;
    bench.in_substitutes_menu = 0;
    bench.bench1_called = 0;
    bench.bench2_called = 0;
    bench.substitute_in_progress = 0;
    // Upstream's 64-bit build clears only this pointer's low half (see `init_teams_data`).
    state.ball.last_keeper_played = Pointer::Null;
    // The places within a span upstream's deltas do not overflow in (see `bounded`).
    bound_sprites(state);
    let flow = &mut state.flow;
    flow.foul_xcoordinate = bounded(flow.foul_xcoordinate.cast_signed()).cast_unsigned();
    flow.foul_ycoordinate = bounded(flow.foul_ycoordinate.cast_signed()).cast_unsigned();
    // The crowd's draws within the stands (as its own test draws them), each sprite's picture
    // one of the pictures (as its animation sets it).
    let animation = &mut state.animation;
    for drawn in &mut animation.anim_patterns_random_table {
        *drawn %= CROWD_DRAWS;
    }
    animation.anim_patterns_index %= CROWD_TABLE;
    for sprite in SpriteId::ALL {
        let picture = &mut state.sprites[sprite].image_index;
        *picture = picture.rem_euclid(PICTURE_COUNT);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn the_frames_are_upstream_s(
        seed in 1..u64::MAX,
        (long_bench, dos, training, game_length, top, bottom) in (
            prop::bool::weighted(0.3),
            any::<bool>(),
            prop::bool::weighted(0.1),
            0..GAME_LENGTHS,
            players(),
            players(),
        ),
        (records, appearances, (individual, face3)) in (
            (record(), record()),
            (50u16..150, 50u16..150),
            (prop::bool::weighted(0.8), (0i16..=FACE3_OFFSETS, 0i16..=FACE3_OFFSETS)),
        ),
        (frames, (event, at)) in (prop::collection::vec(inputs(), 1..=FRAMES), event()),
    ) {
        let mut oracle = Oracle::lock();
        let shape = Shape { long_bench, ..Shape::default() };
        let mut state = random_state(&mut oracle, seed, shape);
        base(&mut state);
        let kicked_off = random_state(&mut oracle, seed ^ KICK_OFF_SEED, shape);
        let mut kick_off = KickOff {
            top: kicked_off.teams.top_team_in_game.clone(),
            bottom: kicked_off.teams.bottom_team_in_game.clone(),
            long_bench: kicked_off.long_bench.as_ref().map_or([0; _], |long| long.lb_extra),
        };
        for (team, drawn) in [(&mut kick_off.top, &top), (&mut kick_off.bottom, &bottom)] {
            for (player, &(index, face, blond)) in team.players.iter_mut().zip(drawn) {
                player.player_index = index;
                player.face = face;
                player.field_7 = i8::from(blond);
            }
        }
        let mut records = [records.0, records.1];
        // Distinct teams: `GetPlayer` finds each by its number.
        records[1][COUNTRY] = records[0][COUNTRY];
        records[1][ORDINAL] = records[0][ORDINAL] ^ 1;
        let form = FormRoll {
            teams: [0, 1].map(|at| GameTeam {
                record: MatchTeam::selected(&records[at]),
                price_rank: 0,
                appearance: [appearances.0, appearances.1][at],
            }),
            game_draw: 0,
            friendly: true,
            random_pitch: false,
            day: Day { season: 0, seed: 0, phase: 0 },
            random_seed: 0,
        };
        let faces = Faces { individual, goalkeepers: [0, 1, 2, 0, 1, 2, 0, 0, 0, 0], face3: [face3.0, face3.1] };
        let (table, tactics_records) = tactics(seed);
        state.teams.pl1_tactics %= 18;
        state.teams.pl2_tactics %= 18;
        let rules = MatchRules { game_length, training, ..MatchRules::default() };
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        let set_up = MatchSetUp { rules, form: form.clone(), faces, tactics: table };
        let Ok(mut game) = Match::kick_off(state, style, set_up, (&kick_off, KeyQueue::default())) else {
            return Ok(());
        };
        game.state.cues.take();
        for (frame, drawn) in frames.into_iter().enumerate() {
            if frame == at {
                set(&mut game.state, event);
            }
            let players = drawn.map(|(controls, key)| PlayerInput { controls: Controls(controls), key });
            if game.clone().step(players).is_err() || !within_span(&game.state) {
                break;
            }
            let setting = Setting {
                style,
                rules: game.set_up.rules,
                tactics: Some(tactics_records),
                form: Some(FormSetup {
                    teams: records,
                    appearances: [appearances.0, appearances.1],
                    game_draw: game.set_up.form.game_draw,
                    friendly: true,
                    random_pitch: false,
                    day: (0, 0),
                    random_seed: 0,
                }),
                faces: Some(FacesSetup { individual, goalkeepers: faces.goalkeepers, face3: faces.face3 }),
                keys: Some(queue_setup(&game.keys)),
                go_into_highlights: game.highlights_asked(),
                ..Setting::default()
            };
            oracle.set_hil_scenes(&bytes(&game.scenes));
            let mut stepped = game.clone();
            let mut events = None;
            alike_answer(&mut oracle, (&game.state, &setting), MatchFn::Step(drawn), |state| {
                stepped.state = state.clone();
                let frame = stepped.step(players).expect("accepted");
                *state = stepped.state.clone();
                let result = frame.result;
                events = Some(frame);
                answer(result)
            })?;
            let events = events.expect("stepped");
            let cues: Vec<AudioCall> = events.cues.into_iter().map(call).collect();
            prop_assert_eq!(cues, oracle.audio_calls(), "the cues");
            let theirs = oracle.key_queue();
            prop_assert_eq!(&theirs.buffer[..usize::from(theirs.count)], stepped.keys.scancodes(), "the queue");
            prop_assert!(oracle.hil_scenes() == bytes(&stepped.scenes), "the scenes");
            game = stepped;
            if events.result != FrameResult::Done && events.result != FrameResult::Held {
                break;
            }
        }
    }
}
