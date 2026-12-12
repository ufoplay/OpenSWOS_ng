//! The generic competition engine (docs/PLAN.md M5): leagues, cups and tournaments as the
//! loaded world states them. It grows unit by unit; today the round robins, the league
//! tables, the teams' values, the draws, a competition under way's state, a league and a cup
//! started, and a tournament's state.
// The original game has no floating point: every decision is integer arithmetic, and
// results must be bit-exact on every platform.
#![deny(clippy::float_arithmetic)]

pub mod codes;
pub mod conti;
pub mod cup;
pub mod draw;
pub mod european_knockouts;
pub mod first_season_cup;
pub mod league;
pub mod league_groups;
pub mod league_phase;
pub mod league_playoffs;
pub mod level_cup;
pub mod national_cups;
pub mod place;
pub mod refs;
pub mod results;
pub mod round_rules;
pub mod rules_library;
pub mod running;
pub mod schedule;
pub mod season_winners;
pub mod slot;
pub mod slot_cup;
pub mod slot_cups;
pub mod start;
pub mod states;
pub mod super_cup;
pub mod table;
pub mod team_numbering;
pub mod team_pool;
pub mod tournament;
pub mod uefa_access;
pub mod uefa_coef;
pub mod value;
pub mod world_playoff;
