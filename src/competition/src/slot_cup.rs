//! A contest a world's own cup builds into one of the career's slots (upstream
//! src/world_cupd.c `make_record`, `make_cup64`; src/world_supercup.c, src/ic2026.c
//! `make_record`): a knockout record written over the world's first-division play-off's header
//! (`_div1Playoffs`), its clubs as listed.

/// A round's rule of one match, a level match straight to penalties (`0x04`).
pub const ONE_MATCH_PENALTIES: u8 = 0x04;

/// A round's rule of two legs, level after the second straight to penalties (`0x84`).
pub const TWO_LEGS_PENALTIES: u8 = 0x84;

/// A world's cup's tie the play-offs' slot holds, the career club's (upstream `CupD_InSlot4`,
/// `SuperCup_InSlot4`, `Ic2026_InSlot4`: 2 and 1, 0 another contest's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotTie {
    /// Still to play (2).
    Live,
    /// Decided: the slot gives way to another contest's tie (1).
    Decided,
}

impl SlotTie {
    /// The tie when the slot holds the cup's record (`holds_record`): live while `built`.
    #[must_use]
    pub fn of(holds_record: bool, built: bool) -> Option<Self> {
        holds_record.then_some(if built { Self::Live } else { Self::Decided })
    }
}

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
    /// Whether its suspensions are the continental track's (upstream src/diy_competition.c
    /// `continental_record`'s ids: the UEFA Super Cup's tie, `SuperCup_UefaTie`; the first
    /// season's cup's, `COMPID_ic2026`; a UEFA qualifying tie's).
    pub continental: bool,
}

/// A world's contest a component builds from nothing (upstream src/uefa_coef.c `make_tie`): a
/// [`SlotCup`] of its own substitutes, no play-off's header under it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BuiltCup {
    /// The cup.
    pub cup: SlotCup,
    /// Its substitutes and a win's points (`subsAndPointsForWin`).
    pub substitutes: u8,
    /// Whether its ties are decided on away goals (`awayGoalsMode`: a world's other
    /// confederation's tie, upstream src/conti_season.c `make_tie`).
    pub away_goals: bool,
}
