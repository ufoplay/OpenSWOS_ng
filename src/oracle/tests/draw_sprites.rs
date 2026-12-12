//! `openswos_core::match_engine::display::draw_sprites` against upstream's src/sprites.c
//! `DrawSprites`, run on a random match state on both sides: a draw list of any length up to
//! the list's, its sprites placed about the game camera's window's and the view's edges (a
//! picture's width and height from them, its hotspot anywhere in it), no picture or one past the
//! table, HUD depths; the Amiga's view, the DOS release's, wider draws of both (the animation
//! gate) and a wider screen (the render camera scaled); the highlight ring at its next place;
//! a second frame with an empty list (the first's queue drawn again).
//! The drawing is the view's (the oracle's blits draw nothing). Cases ours refuses are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::display::{DisplayError, DrawQueue, draw_sprites};
use openswos_core::match_engine::portable::{Pointer, RingByte};
use openswos_core::match_engine::rules::{MatchRules, PICTURES, Picture, SimView};
use openswos_core::match_engine::sprites::SpriteId;
use openswos_core::match_engine::state::{GOAL_RING_LEN, MatchState, Shape};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The draw list's entries.
const LIST: usize = 78;

/// The pictures the listed sprites show (their slots in the table spread over it).
const SHOWN: [i16; 6] = [0, 7, 341, 1219, 1700, 2930];

/// A HUD sprite's depth (the name's).
const HUD_Z: i16 = 8000;

/// A listed sprite as drawn: it, its picture (an index of [`SHOWN`], none), its place from the
/// camera, its height, its team.
type Listed = (SpriteId, Option<usize>, (i16, i16), i16, bool);

fn sprite() -> impl Strategy<Value = SpriteId> {
    prop::sample::select(SpriteId::ALL.to_vec())
}

fn listed() -> impl Strategy<Value = Listed> {
    (
        sprite(),
        prop_oneof![8 => (0..SHOWN.len()).prop_map(Some), 1 => Just(None)],
        (-80i16..420, -80i16..320),
        prop_oneof![4 => Just(0i16), 2 => 0i16..40, 1 => Just(HUD_Z)],
        prop::bool::weighted(0.8),
    )
}

/// A picture's geometry: sides at the window's scale, the hotspot within them.
fn picture() -> impl Strategy<Value = Picture> {
    (1i16..64, 1i16..64, any::<u16>(), any::<u16>()).prop_map(|(width, height, x, y)| Picture {
        width,
        height,
        center_x: (x % width.cast_unsigned()).cast_signed(),
        center_y: (y % height.cast_unsigned()).cast_signed(),
    })
}

/// The views: the Amiga's, the DOS release's, wider draws of both, a wider screen.
fn view() -> impl Strategy<Value = SimView> {
    prop_oneof![
        2 => Just(SimView::default()),
        2 => Just(SimView { width: 320, height: 200, draw_width: 320 }),
        1 => Just(SimView { width: 336, height: 272, draw_width: 480 }),
        1 => Just(SimView { width: 320, height: 200, draw_width: 480 }),
        1 => Just(SimView { width: 400, height: 272, draw_width: 400 }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_sprites_frame_is_upstream_s(
        seed in 1..u64::MAX,
        (count, list) in (0u16..=78, prop::collection::vec(listed(), LIST)),
        pictures in prop::collection::vec(picture(), SHOWN.len()),
        (camera, view, current, again) in (
            (0i16..=336, 0i16..=700),
            view(),
            0u16..9000,
            prop::bool::weighted(0.2),
        ),
        past in prop_oneof![9 => Just(None), 1 => (0..LIST).prop_map(Some)],
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.camera.camera_x = Fixed::from_parts(camera.0, 0);
        state.camera.camera_y = Fixed::from_parts(camera.1, 0);
        state.draw_list.num_sprites_to_render = count;
        for (entry, &(sprite, picture, (x, y), z, team)) in state.draw_list.sorted_sprites.iter_mut().zip(&list) {
            *entry = Pointer::To(sprite);
            let drawn = &mut state.sprites[sprite];
            drawn.image_index = picture.map_or(-1, |at| SHOWN[at]);
            drawn.x = drawn.x.with_whole(camera.0 + x);
            drawn.y = drawn.y.with_whole(camera.1 + y + z);
            drawn.z = drawn.z.with_whole(z);
            if !team {
                drawn.team_number = 0;
            }
        }
        if let Some(Pointer::To(sprite)) = past.map(|at| state.draw_list.sorted_sprites[at]) {
            state.sprites[sprite].image_index = i16::try_from(PICTURES).expect("a word's");
        }
        let end = u16::try_from(GOAL_RING_LEN).expect("38000");
        state.highlights.goal_base_ptr = Pointer::To(RingByte(0));
        state.highlights.next_goal_ptr = Pointer::To(RingByte(end));
        state.highlights.current_hil_ptr = Pointer::To(RingByte(current * 4));
        let mut rules = MatchRules { view, ..upstream_rules() };
        for (&slot, &picture) in SHOWN.iter().zip(&pictures) {
            rules.pictures.0[usize::try_from(slot).expect("a slot")] = picture;
        }
        let frames = |state: &mut MatchState| {
            let mut queue = DrawQueue::default();
            draw_sprites(state, &rules, &mut queue)?;
            if again {
                state.draw_list.num_sprites_to_render = 0;
                draw_sprites(state, &rules, &mut queue)?;
            }
            Ok::<(), DisplayError>(())
        };
        if frames(&mut state.clone()).is_err() {
            return Ok(());
        }
        let setting = Setting { rules: rules.clone(), ..Setting::default() };
        alike_answer(&mut oracle, (&state, &setting), MatchFn::DrawSprites(again), |state| {
            frames(state).expect("accepted");
            0
        })?;
    }
}
