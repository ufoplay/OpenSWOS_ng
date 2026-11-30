//! `openswos_core::match_engine::bench` against upstream's src/bench_subs.c `BenchCheckControls`,
//! run on a random match state on both sides, a focus a case: the bench closed (the waits, play
//! on or stopped, a human's double tap of either team by the Amiga's frame count or the DOS
//! release's counter, the taps' timeout, the bench called, the computer's injured players
//! substituted), or open on its menu (the camera's wait, a held direction's repeat, the fire's
//! hold; the bench's cursor, its fire, leaving; whom to take off, the substitution confirmed and
//! made; the formation; the marking, its holds and swaps; a world's opponent's squad); the game's
//! bench or a long bench; both releases, a training game. The teams' records are rolled again
//! as upstream rolls them. The bench's drawing pass (`DrawBenchAndSubsMenu`) first on the same
//! state: the menu leaving or not, the camera about the bench, views of the original's width and
//! wider. The states and the cues alike; cases ours refuses are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, tactics};
use openswos_core::match_engine::bench::{
    BenchSetUp, bench_check_controls, draw_bench_and_subs_menu,
};
use openswos_core::match_engine::form::{FormRoll, GameTeam};
use openswos_core::match_engine::game_types::{GameState, PlayState};
use openswos_core::match_engine::input::Controls;
use openswos_core::match_engine::player_sprites::Faces;
use openswos_core::match_engine::portable::{Pointer, RingByte, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::records::TeamInfo;
use openswos_core::match_engine::rules::{BenchPlaces, MatchRules, SimView};
use openswos_core::match_engine::sound::Cue;
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_core::sim::{Day, MatchTeam};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{AudioCall, FacesSetup, FormSetup, MatchFn, TEAM_RECORD};
use proptest::prelude::*;

/// The bench's menu open (`_inSubstitutesMenu`'s 30).
const MENU_OPEN: u16 = 30;

/// The stick's bits (`MATCH_*`): up, down, left, right, fire.
const STICK: [u8; 6] = [0, 0x01, 0x02, 0x04, 0x08, 0x20];

/// A team record's players: their first byte, their bytes, a price's byte.
const PLAYERS: std::ops::Range<usize> = 76..TEAM_RECORD;

/// See [`PLAYERS`].
const PLAYER_BYTES: usize = 38;

/// See [`PLAYERS`].
const PRICE: usize = 32;

/// The price steps (`0` to `49`).
const PRICE_STEPS: u8 = 50;

/// The menu's states: the bench, substituting, the formation, a sending off's, the marking, the
/// opponent's squad; one past them.
const SUBS_STATES: [u16; 7] = [0, 1, 2, 3, 4, 5, 6];

/// The views' widths the bench's drawing pass is run in: the original's and wider.
const VIEW_WIDTHS: [i16; 4] = [336, 400, 480, 672];

/// A long bench's last place the drawing's cursor reaches.
const LAST_PLACE: u16 = 16;

/// The session's formations.
const TACTICS: i16 = 18;

/// What a case looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    /// The bench closed.
    Closed,
    /// The bench's menu open in a state.
    Menu(u16),
    /// A substitution under way.
    Substituting,
}

fn focus() -> impl Strategy<Value = Focus> {
    prop_oneof![
        3 => Just(Focus::Closed),
        6 => prop::sample::select(SUBS_STATES.to_vec()).prop_map(Focus::Menu),
        1 => Just(Focus::Substituting),
    ]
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

/// The match info of `team`, to change.
fn info(state: &mut MatchState, team: TeamSide) -> &mut TeamInfo {
    match team {
        TeamSide::Top => &mut state.teams.top_team_data,
        TeamSide::Bottom => &mut state.teams.bottom_team_data,
    }
}

/// A team's record: random bytes, its prices within the steps.
fn record() -> impl Strategy<Value = [u8; TEAM_RECORD]> {
    prop::collection::vec(any::<u8>(), TEAM_RECORD).prop_map(|bytes| {
        let mut record = [0; TEAM_RECORD];
        record.copy_from_slice(&bytes);
        for at in PLAYERS.step_by(PLAYER_BYTES) {
            record[at + PRICE] %= PRICE_STEPS;
        }
        record
    })
}

/// A player of a game record as drawn: skipped, his position, injured, his cards, his flags.
type Player = (bool, i8, bool, i8, i8);

fn player() -> impl Strategy<Value = Player> {
    (
        prop::bool::weighted(0.1),
        prop_oneof![8 => 0i8..8, 1 => Just(-1i8), 1 => any::<i8>()],
        prop::bool::weighted(0.2),
        prop_oneof![6 => Just(0i8), 2 => Just(1i8), 2 => Just(2i8), 1 => any::<i8>()],
        prop_oneof![4 => Just(0i8), 1 => any::<i8>()],
    )
}

/// The menu as drawn: its player's controls, the cursor, the index of whom to take off and his
/// place, the substitute coming on, the one selected, the formation's entry, the opponent's
/// squad's page; the fire's hold, the direction held before, the directions blocked, fire
/// blocked, the repeat's frames.
type Menu = (
    (u16, u16, u16, u16, u16, u16, u16),
    (u16, u16, bool, bool, u16),
);

fn menu() -> impl Strategy<Value = Menu> {
    (
        (
            prop_oneof![4 => 0u16..=6, 1 => 7u16..=16, 1 => Just(0xFFFF)],
            prop_oneof![4 => 0u16..=10, 1 => Just(0xFFFF), 1 => 11u16..=16],
            prop_oneof![4 => 0u16..=10, 1 => Just(0xFFFF), 1 => Just(16u16)],
            prop_oneof![4 => 11u16..=15, 1 => 16u16..=26],
            prop_oneof![2 => 0u16..=10, 1 => Just(0xFFFF), 1 => Just(16u16)],
            prop_oneof![4 => 0u16..=17, 1 => Just(0xFFFF), 1 => 18u16..=20],
            0u16..=3,
        ),
        (
            prop_oneof![2 => Just(1u16), 2 => Just(8u16), 2 => 0u16..=10, 1 => any::<u16>()],
            prop_oneof![2 => Just(0xFFFFu16), 2 => prop::sample::select(vec![0u16, 2, 4, 6]), 1 => any::<u16>()],
            any::<bool>(),
            prop::bool::weighted(0.3),
            0u16..=5,
        ),
    )
}

/// The bench closed as drawn: the waits (the substitute's, the camera's), the play's state, the
/// game's state, a card, the benches' calls, each player's taps (the previous direction, the
/// taps, the timeout, the block), a substitution under way, the referee's state, the
/// statistics' timer.
type Closed = (
    (u16, u16, bool, u16, bool),
    (bool, bool),
    [(u16, u16, u16, u16); 2],
    (bool, bool, bool),
);

fn closed() -> impl Strategy<Value = Closed> {
    let taps = (
        prop_oneof![2 => Just(0xFFFFu16), 2 => prop::sample::select(vec![0u16, 2, 4, 6]), 1 => any::<u16>()],
        prop_oneof![2 => 0u16..=1, 1 => any::<u16>()],
        prop_oneof![2 => 13u16..=15, 2 => 0u16..=3, 1 => any::<u16>()],
        0u16..=1,
    );
    (
        (
            prop_oneof![4 => Just(0u16), 1 => 1u16..=3],
            prop_oneof![4 => Just(0u16), 1 => 1u16..=3],
            prop::bool::weighted(0.2),
            prop_oneof![3 => prop::sample::select(vec![21u16, 23, 25, 28, 30, 31]), 1 => 0u16..=40],
            prop::bool::weighted(0.1),
        ),
        (prop::bool::weighted(0.2), prop::bool::weighted(0.2)),
        [taps.clone(), taps],
        (
            prop::bool::weighted(0.05),
            prop::bool::weighted(0.05),
            prop::bool::weighted(0.05),
        ),
    )
}

/// The rules as drawn: the places, the substitutes allowed and made, the bench's size, extra
/// time's, the taps off, the opponent's squad, the computer's substitutions, a training game.
type Rules = (
    (Option<u16>, u16, (u16, u16), u16, bool),
    ([bool; 2], bool, [bool; 2], bool),
);

fn rules() -> impl Strategy<Value = Rules> {
    (
        (
            prop_oneof![3 => Just(None), 1 => (17u16..=26).prop_map(Some)],
            prop_oneof![3 => 2u16..=5, 1 => 0u16..=1, 1 => Just(15u16)],
            (0u16..=5, 0u16..=5),
            prop_oneof![4 => 3u16..=5, 1 => prop::sample::select(vec![127u16, 128, 200])],
            any::<bool>(),
        ),
        (
            [prop::bool::weighted(0.1), prop::bool::weighted(0.1)],
            prop::bool::weighted(0.5),
            [prop::bool::weighted(0.3), prop::bool::weighted(0.3)],
            prop::bool::weighted(0.3),
        ),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_bench_is_upstream_s(
        seed in 1..u64::MAX,
        (focus, dos, bench_team, coaches, inputs) in (
            focus(),
            any::<bool>(),
            any::<bool>(),
            ((0i16..=2, 0i16..=2), (0i16..=2, 0i16..=2)),
            (prop::sample::select(STICK.to_vec()), prop::sample::select(STICK.to_vec())),
        ),
        (players, records) in (
            (prop::collection::vec(player(), 26), prop::collection::vec(player(), 26)),
            (record(), record()),
        ),
        (menu, closed, rules) in (menu(), closed(), rules()),
        ((marked, meets), keeper_holds, (frames, counter), camera_valid) in (
            (prop_oneof![2 => -1i16..=10, 1 => any::<i16>()], 0u8..=4),
            prop::bool::weighted(0.1),
            (any::<u16>(), any::<u16>()),
            prop::bool::weighted(0.9),
        ),
        (leaving, camera, width) in (
            any::<bool>(),
            prop_oneof![3 => 0i16..=60, 1 => any::<i16>()],
            prop::sample::select(VIEW_WIDTHS.to_vec()),
        ),
    ) {
        let (
            (places, max_subs, made, bench_size, extra_time_sub),
            (taps_off, opponent_squad, ai_injury_subs, training),
        ) = rules;
        let shape = Shape { long_bench: places.is_some(), mod_words: false };
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, shape);
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        // The game's teams, their records, the ring the match's own.
        for (team, other, first, number) in [
            (TeamSide::Top, TeamSide::Bottom, 0, 1),
            (TeamSide::Bottom, TeamSide::Top, TEAM_PLAYERS, 2),
        ] {
            let held = info(&mut state, team);
            held.sprites_table = Pointer::To(SpritesTableSlot(first));
            held.opponents_team = Pointer::To(other);
            held.team_number = number;
        }
        let ((top_player, top_coach), (bottom_player, bottom_coach)) = coaches;
        info(&mut state, TeamSide::Top).player_number = top_player;
        info(&mut state, TeamSide::Top).player_coach_number = top_coach;
        info(&mut state, TeamSide::Bottom).player_number = bottom_player;
        info(&mut state, TeamSide::Bottom).player_coach_number = bottom_coach;
        state.highlights.goal_base_ptr = Pointer::To(RingByte(0));
        state.ball.last_team_played_before_break = Pointer::To(TeamSide::Top);
        state.teams.pl1_tactics %= 18;
        state.teams.pl2_tactics %= 18;
        for (team, drawn) in [(TeamSide::Top, &players.0), (TeamSide::Bottom, &players.1)] {
            let game = match team {
                TeamSide::Top => &mut state.teams.top_team_in_game,
                TeamSide::Bottom => &mut state.teams.bottom_team_in_game,
            };
            game.marked_player = marked;
            for (index, (player, &(skip, position, injured, cards, flags))) in
                (0i8..).zip(game.players.iter_mut().zip(drawn.iter()))
            {
                player.skip = i8::from(skip);
                player.position = position;
                player.is_injured = i8::from(injured);
                player.num_yellow_cards = cards;
                player.field_b = flags;
                player.player_index = index;
                player.face = player.face.rem_euclid(3);
            }
        }
        state.flow.game_state_pl = PlayState::Stopped.word();
        if keeper_holds {
            state.flow.game_state = u16::from(u8::from(GameState::KeeperHoldsBall));
        }
        state.clock.frame_count = frames;
        state.bench.bench_pick_team_counter = counter;
        state.camera.camera_coordinates_valid = u16::from(camera_valid);
        let team = if bench_team { TeamSide::Bottom } else { TeamSide::Top };
        state.bench.team1_num_subs = made.0;
        state.bench.team2_num_subs = made.1;
        state.bench.subs_teams_swapped = u16::from(training && bench_team);
        let ((direction_index, cursor, ordinal, entering, selected, formation, page),
            (fire_timer, previous, block_directions, block_fire, repeat)) = menu;
        match focus {
            Focus::Closed => {
                let ((waiting, camera_leaving, in_play, game_state, card), (called1, called2), taps, (substituting, referee, stats)) = closed;
                state.bench.in_substitutes_menu = 0;
                state.flow.wait_for_player_to_go_in_timer = waiting;
                state.camera.camera_leaving_subs_timer = camera_leaving;
                state.bench.substitute_in_progress = u16::from(substituting);
                state.referee.ref_state = u16::from(referee);
                state.flow.stats_timer = u16::from(stats);
                if in_play {
                    state.flow.game_state_pl = PlayState::InProgress.word();
                }
                if !keeper_holds {
                    state.flow.game_state = game_state;
                }
                state.referee.which_card = u16::from(card);
                state.penalties.playing_penalties = 0;
                state.bench.bench1_called = u16::from(called1);
                state.bench.bench2_called = u16::from(called2);
                let bench = &mut state.bench;
                (bench.subs_prev_pl1_direction, bench.subs_pl1_tap_count, bench.pl1_bench_timeout_counter, bench.pl1_bench_block_while_holding_direction) = taps[0];
                (bench.subs_prev_pl2_direction, bench.subs_pl2_tap_count, bench.pl2_bench_timeout_counter, bench.pl2_bench_block_while_holding_direction) = taps[1];
            }
            Focus::Menu(_) | Focus::Substituting => {
                let bench = &mut state.bench;
                bench.in_substitutes_menu = MENU_OPEN;
                bench.go_to_subs_timer = u16::from(repeat == 5);
                bench.bench_team = Pointer::To(team);
                bench.bench_team_game = Pointer::To(team);
                bench.subs_state = match focus {
                    Focus::Menu(state) => state,
                    Focus::Closed | Focus::Substituting => 0,
                };
                bench.substitute_in_progress = if focus == Focus::Substituting { 0xFFFF } else { 0 };
                bench.bench_player_index = direction_index;
                bench.pl_to_be_substituted_ord = cursor;
                bench.pl_to_be_substituted_pos = ordinal;
                bench.pl_to_enter_game_index = entering;
                bench.selected_player_in_subs = selected;
                bench.selected_formation_entry = formation;
                bench.subs_fire_timer = fire_timer;
                bench.subs_prev_direction = previous;
                bench.subs_block_directions = u16::from(block_directions);
                bench.subs_block_fire = u16::from(block_fire);
                bench.subs_movement_delay_timer = repeat;
                bench.substituted_pl_sprite = if focus == Focus::Substituting {
                    Pointer::To(
                        SpritesTableSlot(if bench_team { TEAM_PLAYERS } else { 0 })
                            .players()
                            .expect("11 sprites")[usize::from(ordinal.min(10))],
                    )
                } else {
                    Pointer::To(SpriteId::Ball)
                };
                bench.bench1_called = u16::from(meets == 4);
                bench.bench2_called = u16::from(meets == 4);
                // The mark and the selection now and then the cursor's or the substitute's.
                match meets {
                    1 => bench.selected_player_in_subs = ordinal,
                    2 => {
                        let mark = ordinal.cast_signed();
                        state.teams.top_team_in_game.marked_player = mark;
                        state.teams.bottom_team_in_game.marked_player = mark;
                    }
                    3 => {
                        let mark = entering.cast_signed();
                        state.teams.top_team_in_game.marked_player = mark;
                        state.teams.bottom_team_in_game.marked_player = mark;
                    }
                    _ => {}
                }
                state.unregistered.opponent_page = page;
            }
        }
        let (table, tactics_records) = tactics(seed);
        let mut records = [records.0, records.1];
        records[1][0] = records[0][0];
        records[1][1] = records[0][1] ^ 1;
        let form = FormRoll {
            teams: [0, 1].map(|at| GameTeam {
                record: MatchTeam::selected(&records[at]),
                price_rank: 0,
                appearance: 100,
            }),
            game_draw: u16::from(dos),
            friendly: true,
            random_pitch: false,
            day: Day { season: 0, seed: 0, phase: 0 },
            random_seed: 0,
        };
        let faces = Faces { individual: true, goalkeepers: [0, 1, 2, 0, 1, 2, 0, 0, 0, 0], face3: [3, 4] };
        let match_rules = MatchRules {
            training,
            bench_places: places.map_or(BenchPlaces::default(), BenchPlaces),
            max_subs,
            bench_size,
            extra_time_sub,
            bench_taps_off: taps_off,
            opponent_squad,
            ai_injury_subs,
            ..MatchRules::default()
        };
        // The bench's drawing pass first, as the frame runs it: the menu leaving or not, the
        // camera about the bench, the view's widths; the cursor and the teams' formations within
        // what its drawing reads.
        let mut drawn = state.clone();
        drawn.bench.leaving_subs_menu = u16::from(leaving);
        drawn.camera.camera_x = drawn.camera.camera_x.with_whole(camera);
        drawn.bench.bench_player_index = drawn.bench.bench_player_index.min(LAST_PLACE);
        for team in [TeamSide::Top, TeamSide::Bottom] {
            let held = info(&mut drawn, team);
            held.tactics = held.tactics.rem_euclid(TACTICS);
        }
        let draw_rules = MatchRules {
            view: SimView { width, ..SimView::default() },
            ..match_rules
        };
        if draw_bench_and_subs_menu(&mut drawn.clone(), &draw_rules).is_ok() {
            let setting = Setting { style, rules: draw_rules, ..Setting::default() };
            alike_answer(&mut oracle, (&drawn, &setting), MatchFn::DrawBenchAndSubsMenu, |state| {
                draw_bench_and_subs_menu(state, &draw_rules).expect("accepted");
                0
            })?;
        }
        let set_up = BenchSetUp { form: &form, faces: &faces, tactics: &table };
        let controls = [Controls(inputs.0), Controls(inputs.1)];
        if bench_check_controls(&mut state.clone(), (style, &match_rules), set_up, controls).is_err() {
            return Ok(());
        }
        let setting = Setting {
            style,
            rules: match_rules,
            tactics: Some(tactics_records),
            form: Some(FormSetup {
                teams: records,
                appearances: [100, 100],
                game_draw: form.game_draw,
                friendly: true,
                random_pitch: false,
                day: (0, 0),
                random_seed: 0,
            }),
            faces: Some(FacesSetup { individual: true, goalkeepers: faces.goalkeepers, face3: faces.face3 }),
            ..Setting::default()
        };
        let mut after = alike_answer(&mut oracle, (&state, &setting), MatchFn::BenchCheckControls([inputs.0, inputs.1]), |state| {
            bench_check_controls(state, (style, &match_rules), set_up, controls).expect("accepted");
            0
        })?;
        let cues: Vec<AudioCall> = after.cues.take().into_iter().map(call).collect();
        prop_assert_eq!(cues, oracle.audio_calls(), "the cues");
    }
}
