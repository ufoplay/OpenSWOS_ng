//! `world_extract`: builds the world packages (docs/PLAN.md §5.2, M4 #5).
//!
//! - [`assemble`]: World 1996-97, the committed package (`data/worlds/1996-97/`) with the
//!   rosters and the pool of your copy of the PC game ([`game`]);
//! - [`extract`]: World 1996-97's committed package, extracted from the upstream checkout and
//!   its compiled tables (the oracle);
//! - [`fetch`]: World 2026-27, downloaded and checked against the upstream pin;
//! - [`complete`]: World 2026-27 completed: its download over World 1996-97, its rules from
//!   its baked install (the oracle);
//! - [`check`]: every package a valid world with valid game data (`openswos_core`) before it
//!   is written;
//! - [`diff`]: how a package's files differ from the ones kept for it (the committed files,
//!   the completion's committed digests), for the re-extraction tests;
//! - [`output`]: where packages go (`target/cache/worlds/`), and writing them;
//! - [`expert_tactics`]: SWOS 2020's improved tactics, from upstream's source (`data/tactics/`);
//! - [`commands`]: the commands, whole.

pub mod assemble;
pub mod check;
pub mod commands;
pub mod complete;
pub mod diff;
pub(crate) mod draws;
pub mod error;
pub mod expert_tactics;
pub mod extract;
pub mod fetch;
pub mod game;
pub(crate) mod national;
pub mod output;
pub(crate) mod schedules;
pub(crate) mod season;
pub(crate) mod texts;
