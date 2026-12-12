//! A play-off's record in a world's rules, byte by byte (the Mod's gplay.c specs): its header,
//! its entrants, its rounds and their members.
//!
//! Copyright (c) 2026 Davide Lorigliola, Ben Baker. MIT licence (`LICENSE-MIT` beside this
//! module).

/// The bytes of a play-off's header, and of a round's.
pub(crate) const HEADER: usize = 6;

/// The header's byte of the play-off's entrants' count, its kind's byte past it.
pub(crate) const ENTRANTS_AT: usize = 1;

/// The header's byte of its rounds.
pub(crate) const ROUNDS_AT: usize = 2;

/// The bytes of an entrant: its kind, its division, two more.
pub(crate) const ENTRANT: usize = 4;

/// A round's byte of its legs.
pub(crate) const LEGS_AT: usize = 1;

/// A round's byte of its level tie's rule.
pub(crate) const LEVEL_AT: usize = 3;

/// A round's byte of its pairing.
pub(crate) const PAIRING_AT: usize = 4;

/// An entrant's byte of its stage's table.
pub(crate) const TABLE_AT: usize = 3;

/// The host's bits of a round's host byte (bit 7 another flag).
pub(crate) const HOST_MASK: u8 = 0x7F;

/// A round's legs' flag of a group (its meetings in the low bits).
pub(crate) const GROUP: u8 = 0x80;

/// The bits under a flag's high bit (a round's host, a group's meetings, a draw's count).
pub(crate) const LOW_BITS: u8 = 0x7F;

/// A member code: the best placed loser of the rounds so far; below it an entrant.
pub(crate) const BEST_LOSER: u8 = 0x3F;

/// The bits of a member code's index.
pub(crate) const MEMBER_INDEX: u8 = 0x3F;
