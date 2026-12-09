//! A contest a world's own cup builds into one of the career's slots (upstream
//! src/world_cupd.c `make_record`, `make_cup64`; src/world_supercup.c, src/ic2026.c
//! `make_record`): a knockout record written over the world's first-division play-off's header
//! (`_div1Playoffs`), its clubs as listed.

/// A round's rule of one match, a level match straight to penalties (`0x04`).
pub const ONE_MATCH_PENALTIES: u8 = 0x04;

/// A round's rule of two legs, level after the second straight to penalties (`0x84`).
pub const TWO_LEGS_PENALTIES: u8 = 0x84;

/// A world's contest for one of the career's slots: what its record states beyond the world's
/// play-off's header (whose substitutes it keeps; not a play-off, its clubs paired as listed, no
/// away goals, its rounds named from 1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SlotCup {
    /// Its competition id (`compId`).
    pub comp_id: u8,
    /// The country before its name (`teamNumber`), -1 none.
    pub team_number: i8,
    /// Its first and last weeks (`beginMonth`, `endMonth`).
    pub weeks: [u8; 2],
    /// Each round's rules (`roundRuleFlags`: legs, extra time and penalties in bits 7-6, 5-4
    /// and 3-2).
    pub round_rules: Vec<u8>,
    /// Its names: long, short.
    pub names: [String; 2],
    /// Its clubs (`{file, ordinal}` words, the file high), each tie's host first.
    pub teams: Vec<u16>,
}
