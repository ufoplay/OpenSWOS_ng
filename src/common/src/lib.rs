#![doc = include_str!("../readme.md")]
// This crate parses untrusted bytes: every access is checked.
#![deny(clippy::indexing_slicing)]

pub mod bug_fixes;
pub mod byte_enum;
pub mod bytes;
pub mod code_enum;
pub mod format;
pub mod image;
pub mod json;
pub mod name;
pub mod nationality;
pub mod nibble;
pub mod position;
pub mod shared;
pub mod tactics;
pub mod team_id;

pub use bug_fixes::BugFixes;
pub use bytes::{ByteReader, ByteWriter, ReadError};
pub use format::{Exporter, Importer};
pub use name::{FixedName, NameError, until_nul};
pub use nationality::Nationality;
pub use nibble::{InvalidNibble, Nibble};
pub use position::{InvalidPosition, Position};
pub use shared::Shared;
pub use tactics::{InvalidTactics, Tactics};
pub use team_id::{TeamFileNumber, TeamId, TeamOrdinal};
