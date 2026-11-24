//! `openswos_core::match_engine::player_anim` against upstream's src/player_anim.c, each function
//! run on a random match state on both sides: an animation table set for a player (every table,
//! random teams, ordinals and directions), with its picture (random frames), and both teams'
//! players animated and moved (random frame-index words of the game's arrays, frames, delays and
//! timers; on the pitch, animated or neither; steps towards their destinations; a goal's
//! celebration; a break's walk to the players' places). Cases ours refuses (upstream halts,
//! reads past its tables or loops forever) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{alike, random_state};
use openswos_core::match_engine::game_types::{PlayState, PlayerState};
use openswos_core::match_engine::ids::{AnimTable, FrameArray};
use openswos_core::match_engine::player_anim::{
    move_players, set_player_animation_table, set_player_animation_table_and_picture,
};
use openswos_core::match_engine::portable::{FrameRef, Pointer};
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::Shape;
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The directions a sprite faces.
const DIRECTIONS: i16 = 8;

/// The players of both teams.
const PLAYERS: u16 = 2 * TEAM_PLAYERS;

/// `_breakCameraMode` while the players walk to their places.
const WALKING_TO_PLACES: u16 = 3;

/// The ticks at the celebrations' edges: the scorer's 100th of 128, a team-mate's 31st of 64.
const CELEBRATION_EDGES: [u16; 6] = [100, 101, 31, 32, 0x80 + 100, 63];

/// A player on his way to his place in a break.
const ON_HIS_WAY: i16 = 2;

/// A step a frame at most, 16.16: 3 pixels.
const STEP: i32 = 3 << 16;

fn table() -> impl Strategy<Value = AnimTable> {
    prop::sample::select(AnimTable::ALL.to_vec())
}

/// The frame-index arrays the game's tables use.
fn arrays() -> Vec<FrameArray> {
    let mut arrays: Vec<FrameArray> = AnimTable::ALL
        .iter()
        .flat_map(|table| table.data().1.iter().flatten().copied())
        .collect();
    arrays.sort_by_key(|&array| array as usize);
    arrays.dedup();
    arrays
}

/// The index of `table` of the 33.
fn index(table: AnimTable) -> u8 {
    let index = AnimTable::ALL
        .iter()
        .position(|&listed| listed == table)
        .expect("listed");
    u8::try_from(index).expect("33")
}

/// A player of the game's: his team, ordinal, direction.
fn player_of_the_game() -> impl Strategy<Value = (i16, i16, i16)> {
    (
        1i16..=2,
        prop_oneof![Just(1i16), 2i16..=16],
        prop_oneof![Just(0i16), Just(4i16), 0..DIRECTIONS],
    )
}

/// A player's random fields: team, ordinal, direction.
fn who() -> impl Strategy<Value = (i16, i16, i16)> {
    (
        prop_oneof![1i16..=2, any::<i16>()],
        prop_oneof![Just(1i16), 2i16..=16],
        prop_oneof![0..DIRECTIONS, any::<i16>()],
    )
}

/// A player's random animation: his frames (an array, a frame), delay and timer, picture offset,
/// state, the table he plays, on the pitch or animated, his step and destination.
type Animated = (
    (FrameArray, u16, i16, i16, i16),
    (bool, Option<AnimTable>, (bool, bool)),
    ((i32, i16), (i32, i16)),
);

fn animated() -> impl Strategy<Value = Animated> {
    (
        (
            prop::sample::select(arrays()),
            any::<u16>(),
            1i16..=4,
            prop_oneof![Just(1i16), -1i16..=4],
            any::<i16>(),
        ),
        (
            prop::bool::weighted(0.8),
            prop_oneof![Just(None), table().prop_map(Some)],
            (any::<bool>(), prop::bool::weighted(0.2)),
        ),
        (
            (prop_oneof![Just(0i32), -STEP..=STEP], -4i16..=4),
            (prop_oneof![Just(0i32), -STEP..=STEP], -4i16..=4),
        ),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn an_animation_table_is_set_as_upstream_sets_it(
        seed in 1..u64::MAX,
        table in table(),
        player in prop::sample::select(SpriteId::ALL.to_vec()),
        (team, ordinal, direction) in who(),
        frame in -2i16..=20,
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let sprite = &mut state.sprites[player];
        sprite.team_number = team;
        sprite.player_ordinal = ordinal;
        sprite.direction = direction;
        sprite.frame_index = frame;
        let slot = player.slot();
        let mut ours = state.clone();
        if set_player_animation_table(&mut ours, table, player).is_ok() {
            alike(&mut oracle, &state, MatchFn::SetPlayerAnimationTable(index(table), slot), |state| {
                set_player_animation_table(state, table, player).expect("its frames");
            })?;
        }
        let mut ours = state.clone();
        if set_player_animation_table_and_picture(&mut ours, table, player).is_ok() {
            let call = MatchFn::SetPlayerAnimationTableAndPicture(index(table), slot);
            alike(&mut oracle, &state, call, |state| {
                set_player_animation_table_and_picture(state, table, player).expect("its frames");
            })?;
        }
    }

    #[test]
    fn the_players_are_animated_and_moved_as_upstream_moves_them(
        seed in 1..u64::MAX,
        players in prop::collection::vec((animated(), player_of_the_game()), usize::from(PLAYERS)),
        (play, walking) in (
            prop_oneof![Just(PlayState::InProgress.word()), Just(PlayState::Stopped.word())],
            prop::bool::weighted(0.3),
        ),
        (goal, scoring_team, scorer, tick) in (
            prop::bool::weighted(0.5),
            1u16..=2,
            (0..PLAYERS).prop_map(|slot| SpriteId::at_slot(slot).expect("a player")),
            prop_oneof![prop::sample::select(CELEBRATION_EDGES.to_vec()), any::<u16>()],
        ),
        arrived in prop::bool::weighted(0.5),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let mut visible = Vec::new();
        for (slot, &(animation, (team, ordinal, direction))) in (0..PLAYERS).zip(&players) {
            let player = SpriteId::at_slot(slot).expect("a player");
            let ((array, frame, delay, timer, offset), (normal, table, (on_screen, animated)), ((dx, dest_x), (dy, dest_y))) = animation;
            let sprite = &mut state.sprites[player];
            sprite.frame_indices_table = Pointer::To(FrameRef { array, element: 0 });
            let words = u16::try_from(array.words().len()).expect("a short array");
            sprite.frame_index = i16::try_from(frame % words).expect("a short array") - 1;
            sprite.frame_delay = delay;
            sprite.cycle_frames_timer = timer;
            sprite.frame_offset = offset;
            if normal {
                sprite.player_state = u8::from(PlayerState::Normal);
            }
            sprite.animation_table = table.map_or(Pointer::Null, Pointer::To);
            sprite.on_screen = i16::from(on_screen);
            sprite.team_number = team;
            sprite.player_ordinal = ordinal;
            sprite.direction = direction;
            sprite.delta_x = Fixed::from_raw(dx);
            sprite.delta_y = Fixed::from_raw(dy);
            sprite.dest_x = sprite.x.whole().wrapping_add(dest_x);
            sprite.dest_y = sprite.y.whole().wrapping_add(dest_y);
            if arrived {
                sprite.dest_reached_state = ON_HIS_WAY;
            }
            if animated {
                visible.push(Pointer::To(player));
            }
        }
        let list = &mut state.draw_list;
        list.sprite_anim_visible.iter_mut().for_each(|entry| *entry = Pointer::Null);
        for (entry, sprite) in list.sprite_anim_visible.iter_mut().zip(&visible) {
            *entry = *sprite;
        }
        list.sprite_anim_visible_count = i16::try_from(visible.len().min(list.sprite_anim_visible.len())).expect("a count");
        state.flow.game_state_pl = play;
        if walking {
            state.flow.break_camera_mode = WALKING_TO_PLACES;
        }
        state.flow.goal_scored = u16::from(goal);
        state.ball.last_team_scored_number = scoring_team;
        state.ball.last_player_scored = Pointer::To(scorer);
        state.clock.current_game_tick = tick;
        let mut ours = state.clone();
        prop_assume!(move_players(&mut ours).is_ok());
        alike(&mut oracle, &state, MatchFn::MovePlayers, |state| {
            move_players(state).expect("their frames");
        })?;
    }
}
