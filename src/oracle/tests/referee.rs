//! `openswos_core::match_engine::referee` and `hud` against upstream's src/referee.c and
//! src/game_hud.c (and the oracle's stub of `ShirtNumber_Sprite`, upstream's mapping), each run
//! on a random match state on both sides: the referee coming to a foul (its place at the
//! pitch's middles, the camera, the view) and leaving, his frame (his states, frames, walk, on
//! the pitch or not), the card or number over the booked player (each card's table, both
//! releases' second yellow, shirt numbers to 99 with or without their sprites), the numbers
//! over the controlled players and the player mark. Cases ours refuses (upstream halts or reads
//! past its tables) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::game_types::{PlayState, PlayerState};
use openswos_core::match_engine::hud::{mark_player, update_controlled_player_numbers};
use openswos_core::match_engine::ids::AnimTable;
use openswos_core::match_engine::portable::{FrameRef, Pointer, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::referee::{
    activate_referee, set_referee_to_leaving_state, update_booked_player_number_sprite,
    update_referee,
};
use openswos_core::match_engine::rules::{MatchRules, SimView};
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, RefereeState, Shape};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The directions a sprite faces.
const DIRECTIONS: i16 = 8;

/// The foul's places at the pitch's middles (336 across, 449 along).
const FOUL_EDGES: [u16; 4] = [335, 336, 449, 450];

/// The referee's states: off, coming, waiting, about to book, booking, leaving.
const REF_STATES: std::ops::RangeInclusive<u16> = 0..=5;

/// The cards: yellow, red, a second yellow.
const CARDS: std::ops::RangeInclusive<u16> = 0..=3;

/// The booking timer's steps the longest table lasts, in frames (46 steps of 8).
const LONGEST_BOOKING: u16 = 46 * 8;

/// A team's game record's players.
const RECORD_PLAYERS: i16 = 16;

fn style() -> impl Strategy<Value = &'static dyn GameStyle> {
    prop_oneof![
        Just(&Amiga50Hz as &'static dyn GameStyle),
        Just(&Dos70Hz as &'static dyn GameStyle),
    ]
}

fn team() -> impl Strategy<Value = TeamSide> {
    prop_oneof![Just(TeamSide::Top), Just(TeamSide::Bottom)]
}

fn sprite() -> impl Strategy<Value = SpriteId> {
    prop::sample::select(SpriteId::ALL.to_vec())
}

/// `state`'s team records and tables the game's, every record's shirt numbers `numbers`.
fn teams_of_the_game(state: &mut MatchState, numbers: &[i8]) {
    let teams = &mut state.teams;
    teams.top_team_data.in_game_team = Pointer::To(TeamSide::Top);
    teams.bottom_team_data.in_game_team = Pointer::To(TeamSide::Bottom);
    teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
    teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
    for game in [&mut teams.top_team_in_game, &mut teams.bottom_team_in_game] {
        for (player, &number) in game.players.iter_mut().zip(numbers) {
            player.shirt_number = number;
        }
    }
}

/// A shirt number: the game's, made, or none.
fn shirt_number() -> impl Strategy<Value = i8> {
    prop_oneof![
        1i8..=16,
        17i8..=99,
        prop::sample::select(vec![0i8, 16, 17, 99, 100]),
        any::<i8>()
    ]
}

/// About half the sprites shown, so the draw list holds them.
fn shown(state: &mut MatchState, shown: &[bool]) {
    for (&sprite, &shown) in SpriteId::ALL.iter().zip(shown) {
        state.sprites[sprite].visible = i16::from(shown);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_referee_comes_and_goes_as_upstream_s(
        seed in 1..u64::MAX,
        (foul_x, foul_y) in (
            prop_oneof![prop::sample::select(FOUL_EDGES.to_vec()), any::<u16>()],
            prop_oneof![prop::sample::select(FOUL_EDGES.to_vec()), any::<u16>()],
        ),
        (camera_y, height, direction, fixed) in (
            any::<i16>(),
            prop::sample::select(vec![200i16, 272]),
            0..DIRECTIONS,
            prop_oneof![Just(None), any::<u8>().prop_map(Some)],
        ),
        visible in prop::collection::vec(any::<bool>(), SpriteId::ALL.len()),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        shown(&mut state, &visible);
        state.flow.foul_xcoordinate = foul_x;
        state.flow.foul_ycoordinate = foul_y;
        state.camera.camera_y = state.camera.camera_y.with_whole(camera_y);
        state.sprites[SpriteId::Referee].direction = direction;
        let rules = MatchRules { view: SimView { height, ..SimView::default() }, fixed_random: fixed, ..upstream_rules() };
        let setting = Setting { rules: rules.clone(), ..Setting::default() };
        if activate_referee(&mut state.clone(), &rules).is_ok() {
            alike_answer(&mut oracle, (&state, &setting), MatchFn::ActivateReferee, |state| {
                activate_referee(state, &rules).expect("his animation");
                0
            })?;
        }
        alike_answer(&mut oracle, (&state, &setting), MatchFn::SetRefereeToLeavingState, |state| {
            set_referee_to_leaving_state(state, &rules).expect("his animation");
            0
        })?;
    }

    #[test]
    fn the_referee_s_frame_is_upstream_s(
        seed in 1..u64::MAX,
        (ref_state, which_card, style) in (
            // Leaving as well: in view where he leaves to, he is gone (a correction of ours).
            prop_oneof![REF_STATES, any::<u16>(), Just(u16::from(RefereeState::Leaving))],
            CARDS,
            style(),
        ),
        (referee_shown, on_screen, play) in (
            prop::bool::weighted(0.9),
            prop::bool::weighted(0.7),
            prop_oneof![Just(PlayState::InProgress.word()), Just(PlayState::Stopped.word())],
        ),
        (table, frame, timer, direction) in (
            prop::sample::select(vec![AnimTable::RefComing, AnimTable::RefWaiting, AnimTable::RefYellowCard]),
            any::<u16>(),
            prop_oneof![Just(1i16), 1i16..=4],
            0..DIRECTIONS,
        ),
        (walk, dest) in (
            (prop_oneof![Just(0i32), -0x30000i32..=0x30000], prop_oneof![Just(0i32), -0x30000i32..=0x30000]),
            prop_oneof![
                (-40i16..=40, -40i16..=40),
                (-4i16..=4, -4i16..=4),
                // A step away at the most.
                (-1i16..=1, -1i16..=1),
            ],
        ),
        visible in prop::collection::vec(any::<bool>(), SpriteId::ALL.len()),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        shown(&mut state, &visible);
        state.referee.ref_state = ref_state.into();
        state.referee.which_card = which_card.into();
        state.flow.game_state_pl = play;
        let referee = &mut state.sprites[SpriteId::Referee];
        referee.visible = i16::from(referee_shown);
        referee.on_screen = i16::from(on_screen);
        referee.direction = direction;
        let arrays = table.data().1;
        let array = arrays[usize::try_from(direction).expect("a direction") % arrays.len()].expect("frames");
        referee.frame_indices_table = Pointer::To(FrameRef { array, element: 0 });
        let words = u16::try_from(array.words().len()).expect("short");
        referee.frame_index = i16::try_from(frame % words).expect("short") - 1;
        referee.cycle_frames_timer = timer;
        referee.delta_x = Fixed::from_raw(walk.0);
        referee.delta_y = Fixed::from_raw(walk.1);
        referee.dest_x = referee.x.whole().wrapping_add(dest.0);
        referee.dest_y = referee.y.whole().wrapping_add(dest.1);
        let setting = Setting { style, ..Setting::default() };
        prop_assume!(update_referee(&mut state.clone(), style).is_ok());
        alike_answer(&mut oracle, (&state, &setting), MatchFn::UpdateReferee, |state| {
            update_referee(state, style).expect("his frames");
            0
        })?;
    }

    #[test]
    fn the_booking_s_card_or_number_is_upstream_s(
        seed in 1..u64::MAX,
        (which_card, booking, style) in (CARDS, prop::bool::weighted(0.9), style()),
        (booked, booked_state, ordinal, team) in (
            sprite(),
            prop::bool::weighted(0.9),
            1..=RECORD_PLAYERS,
            team(),
        ),
        (timer, ticks) in (0..LONGEST_BOOKING, 0u16..=3),
        (numbers, made, direction) in (
            prop::collection::vec(shirt_number(), usize::try_from(RECORD_PLAYERS).expect("16")),
            any::<bool>(),
            0..DIRECTIONS,
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        teams_of_the_game(&mut state, &numbers);
        state.referee.which_card = which_card.into();
        state.referee.ref_state = if booking { RefereeState::Booking } else { RefereeState::Incoming };
        state.referee.booked_player = Pointer::To(booked);
        state.referee.ref_timer = timer;
        state.clock.last_frame_ticks = ticks;
        state.unregistered.last_team_booked = Pointer::To(team);
        state.sprites[SpriteId::Referee].direction = direction;
        let player = &mut state.sprites[booked];
        player.player_ordinal = ordinal;
        if booked_state {
            player.player_state = u8::from(PlayerState::Booked);
        }
        let rules = MatchRules { shirt_numbers_made: made, ..upstream_rules() };
        let setting = Setting { style, rules: rules.clone(), ..Setting::default() };
        prop_assume!(update_booked_player_number_sprite(&mut state.clone(), &rules, style).is_ok());
        alike_answer(&mut oracle, (&state, &setting), MatchFn::UpdateBookedPlayerNumberSprite, |state| {
            update_booked_player_number_sprite(state, &rules, style).expect("the booking");
            0
        })?;
    }

    #[test]
    fn the_hud_s_numbers_and_mark_are_upstream_s(
        seed in 1..u64::MAX,
        (coaches, players, training) in (
            (prop::bool::weighted(0.3), prop::bool::weighted(0.3)),
            (prop::bool::weighted(0.5), prop::bool::weighted(0.5)),
            prop::bool::weighted(0.2),
        ),
        (controlled, ordinals, marked) in (
            (prop_oneof![Just(None), sprite().prop_map(Some)], prop_oneof![Just(None), sprite().prop_map(Some)]),
            (1..=RECORD_PLAYERS, 1..=RECORD_PLAYERS),
            (prop_oneof![-1i16..=12, any::<i16>()], prop_oneof![-1i16..=12, any::<i16>()]),
        ),
        (tick, numbers, made, normal) in (
            any::<u16>(),
            prop::collection::vec(shirt_number(), usize::try_from(RECORD_PLAYERS).expect("16")),
            any::<bool>(),
            prop::bool::weighted(0.8),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        teams_of_the_game(&mut state, &numbers);
        state.clock.current_game_tick = tick;
        let teams = &mut state.teams;
        teams.top_team_data.is_pl_coach = i16::from(coaches.0);
        teams.bottom_team_data.is_pl_coach = i16::from(coaches.1);
        teams.top_team_data.player_number = i16::from(players.0);
        teams.bottom_team_data.player_number = i16::from(players.1);
        teams.top_team_data.controlled_player = controlled.0.map_or(Pointer::Null, Pointer::To);
        teams.bottom_team_data.controlled_player = controlled.1.map_or(Pointer::Null, Pointer::To);
        teams.top_team_in_game.marked_player = marked.0;
        teams.bottom_team_in_game.marked_player = marked.1;
        for (sprite, ordinal) in [(controlled.0, ordinals.0), (controlled.1, ordinals.1)] {
            if let Some(sprite) = sprite {
                state.sprites[sprite].player_ordinal = ordinal;
            }
        }
        if normal {
            for slot in 0..2 * TEAM_PLAYERS {
                state.sprites[SpriteId::at_slot(slot).expect("a player")].player_state = u8::from(PlayerState::Normal);
            }
        }
        let rules = MatchRules { training, shirt_numbers_made: made, ..upstream_rules() };
        let setting = Setting { rules: rules.clone(), ..Setting::default() };
        alike_answer(&mut oracle, (&state, &setting), MatchFn::UpdateControlledPlayerNumbers, |state| {
            update_controlled_player_numbers(state, &rules).expect("the records");
            0
        })?;
        alike_answer(&mut oracle, (&state, &setting), MatchFn::MarkPlayer, |state| {
            mark_player(state).expect("the records");
            0
        })?;
    }
}
