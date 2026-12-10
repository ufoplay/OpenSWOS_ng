#![doc = include_str!("../readme.md")]
// The original game has no floating point: every decision is integer arithmetic, and
// results must be bit-exact on every platform.
#![deny(clippy::float_arithmetic)]

pub mod career;
pub mod competition;
pub mod data;
pub mod match_engine;
pub mod played;
pub mod sim;
pub mod validation;
pub mod world;

#[cfg(test)]
mod fixture;

pub use data::GameData;
pub use validation::{Invalid, Location, Problem, StateLimit, ValidationError};
pub use world::World;
