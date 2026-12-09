//! A world's SWOS 96/97 Mod rules a test plays (upstream src/world_rules.c, M8 #6b): the
//! oracle's world and the core's rules of it. Each check uses a part of it.
#![allow(dead_code, reason = "each check uses a part of it")]

use openswos_core::sim::ModRules;
use openswos_oracle::world_rules::{
    CPU_CARDS, CPU_INJURIES, KEEPER_INJURIES, KeeperWorld, STOPPAGE,
};
use proptest::prelude::*;

/// The keepers' generator's states that injure a keeper at its next draw: out of one match (18),
/// out of two (36).
const INJURING: [u32; 2] = [18, 36];

/// Every rule on: a world's default.
pub const ALL_RULES: u32 = STOPPAGE | CPU_CARDS | CPU_INJURIES | KEEPER_INJURIES;

/// A world's rules: any of the four on, its keepers' generator unseeded, at a state that
/// injures, or any.
pub fn world() -> impl Strategy<Value = KeeperWorld> {
    (
        0..=ALL_RULES,
        prop_oneof![
            2 => Just(0u32),
            1 => proptest::sample::select(&INJURING[..]),
            2 => any::<u32>(),
        ],
    )
        .prop_map(|(rules, seed)| KeeperWorld { rules, seed })
}

/// The core's rules of `world`, none for 1996-97's game.
pub fn mod_rules(world: Option<KeeperWorld>) -> ModRules {
    world.map_or(ModRules::NONE, |world| ModRules {
        stoppage: world.rules & STOPPAGE != 0,
        cpu_cards: world.rules & CPU_CARDS != 0,
        cpu_injuries: world.rules & CPU_INJURIES != 0,
        keeper_injuries: world.rules & KEEPER_INJURIES != 0,
    })
}
