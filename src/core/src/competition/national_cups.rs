//! A world's national and league cups' draws (upstream src/world_cups.c, include/world_cups.h
//! `WorldCup`; docs/PLAN.md M5 #9b7), as the SWOS 96/97 Mod's packs have them: each cup its
//! country's national cup (slot 1) or league cup (slot 2), its clubs and round 1's real ties
//! (the byes after them), whether its winner takes the country's league-cup European place, the
//! first season's real bracket (its rounds, each later round's ties played the other way round,
//! where round 1's winners go), from the second season each division's quota of the real list,
//! its rounds' names by number from a round (`rules/national_cups.json`).

use openswos_common::TeamFileNumber;

use crate::world::CupRef;

/// A cup's slot in its country's table (`WorldCup.slot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CupSlot {
    /// Slot 1: the national cup.
    National = 1,
    /// Slot 2: the league cup.
    League = 2,
}

/// A slot that is neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidCupSlot(pub u8);

openswos_common::byte_enum!(CupSlot, InvalidCupSlot, [National, League]);

/// A division's quota of a cup's real list from the second season (`WorldCup.quota`): its
/// clubs, how many of them have a bye.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Quota {
    /// The division.
    pub division: u8,
    /// Its clubs.
    pub clubs: u8,
    /// How many of them have a bye.
    pub byes: u8,
}

/// A world's national or league cup's draw.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NationalCup {
    /// Its record.
    pub cup: CupRef,
    /// Its country.
    pub country: TeamFileNumber,
    /// Its slot.
    pub slot: CupSlot,
    /// Its clubs, listed in its record.
    pub clubs: u8,
    /// Round 1's real ties (the byes after them).
    pub ties: u8,
    /// Its winner takes the country's league-cup European place.
    pub europe: bool,
    /// The rounds of the first season's real bracket.
    pub rounds: u8,
    /// Each later round's ties played the other way round (bit `k` tie `k`).
    pub flips: Vec<u16>,
    /// Each division's quota of the real list, from the second season.
    pub quotas: Vec<Quota>,
    /// Round 1's ties' places in the bracket, where each winner goes; none for the bracket's.
    pub order1: Option<Vec<u8>>,
    /// The round its rounds are named by number from, none for the engine's names.
    pub numbered_from: Option<u8>,
}
