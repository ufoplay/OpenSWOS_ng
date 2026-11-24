//! `openswos_core::match_engine::display` against upstream's src/sprites.c, each function run on
//! a random match state on both sides: the draw list sorted (any count of it, its entries
//! sprites, depths often equal), built from the visible sprites (at most the list's 78), the
//! animation gate's sprites, a player walked off (the leaving states and others, near his exit
//! point or not).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{alike, alike_answer, random_state};
use openswos_core::match_engine::display::{
    init_display_sprites, sort_sprites, sprite_anim_visible, sprite_walked_off,
};
use openswos_core::match_engine::portable::Pointer;
use openswos_core::match_engine::sprites::SpriteId;
use openswos_core::match_engine::state::Shape;
use openswos_game_style::Amiga50Hz;
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The draw list's entries.
const LIST: usize = 78;

/// The animation gate's entries.
const GATE: i16 = 128;

/// The sprites drawn (`_allSpritesArray`), more than the list holds.
const DRAWN: usize = 82;

fn sprite() -> impl Strategy<Value = SpriteId> {
    prop::sample::select(SpriteId::ALL.to_vec())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_draw_list_sorts_as_upstream_s(
        seed in 1..u64::MAX,
        count in prop_oneof![0u16..=78, 0x8002u16..],
        listed in prop::collection::vec(sprite(), LIST),
        depths in prop::collection::vec(-3i16..3, SpriteId::ALL.len()),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.draw_list.num_sprites_to_render = count;
        for (entry, &sprite) in state.draw_list.sorted_sprites.iter_mut().zip(&listed) {
            *entry = Pointer::To(sprite);
        }
        for (&sprite, &depth) in SpriteId::ALL.iter().zip(&depths) {
            let y = state.sprites[sprite].y;
            state.sprites[sprite].y = y.with_whole(depth);
        }
        alike(&mut oracle, &state, MatchFn::SortSprites, |state| {
            sort_sprites(state).expect("a list of sprites");
        })?;
    }

    #[test]
    fn the_draw_list_is_built_as_upstream_s(
        seed in 1..u64::MAX,
        hidden in prop::collection::btree_set(0..DRAWN, DRAWN - LIST..=DRAWN),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        for (index, slot) in (22u16..104).enumerate() {
            let sprite = SpriteId::at_slot(slot).expect("a drawn sprite");
            if hidden.contains(&index) {
                state.sprites[sprite].visible = 0;
            }
        }
        alike(&mut oracle, &state, MatchFn::InitDisplaySprites, |state| {
            init_display_sprites(state).expect("at most the list's sprites visible");
        })?;
    }

    #[test]
    fn the_animation_gate_and_the_walk_off_are_upstream_s(
        seed in 1..u64::MAX,
        sprite in sprite(),
        count in -2i16..=GATE,
        game_state in prop_oneof![22u16..=27, any::<u16>()],
        near in any::<bool>(),
        offset in (-14i16..=14, -14i16..=14),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.draw_list.sprite_anim_visible_count = count;
        state.flow.game_state = game_state;
        if near {
            let target = &mut state.sprites[sprite];
            target.dest_x = 600;
            target.dest_y = 100;
            target.x = Fixed::from_parts(600 + offset.0, 0);
            target.y = Fixed::from_parts(100 + offset.1, 0);
            target.z = Fixed::from_parts(offset.0, 0);
        }
        let slot = sprite.slot();
        alike_answer(&mut oracle, (&state, &Amiga50Hz), MatchFn::SpriteAnimVisible(slot), |state| {
            i64::from(sprite_anim_visible(state, sprite))
        })?;
        alike_answer(&mut oracle, (&state, &Amiga50Hz), MatchFn::SpriteWalkedOff(slot), |state| {
            i64::from(sprite_walked_off(state, &state.sprites[sprite]))
        })?;
    }
}
