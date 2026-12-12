//! The game's logic on the command line (docs/PLAN.md M8 #5): a world package opened with the
//! built-in tactics, a club's career played under the autopilot from hub to hub, its seasons
//! reported, its save written as upstream's writer writes it; a world's competition played
//! through, its table or winner reported; a friendly played by the match engine, its result
//! reported, its highlights written.

pub mod career;
pub mod config;
pub mod error;
pub mod friendly;
pub mod game;
pub mod manager;
pub mod report;
pub mod save;
pub mod season;
