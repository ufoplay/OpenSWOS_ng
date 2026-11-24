//! A match's rules that do not change in play (upstream's settings read by the engine): the
//! competition's suspensions' track, whether the computer's sides are booked, the testers' rule,
//! a world's stoppage time.

/// The rules a match is played by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct MatchRules {
    /// The competition's suspensions' track (`_plgD3Param`, the kick-off's mode): 0 the game's
    /// own cards, else a competition's.
    pub cards_track: u16,
    /// The computer's sides booked too (`[tweaks] cpu_cards`, or a world's CPU RED CARDS:
    /// `Tweaks_On(TWEAK_CPU_CARDS)`, `WorldRules_On(WRULE_CPU_CARDS)`).
    pub cpu_cards: bool,
    /// The testers' rule: no injuries, no cards (`TestRules_NoInjuriesCards`).
    pub no_injuries_cards: bool,
    /// A world's stoppage time and its era, none without (`Stoppage_Wanted`: a world's STOPPAGE
    /// TIME rule, not in a training match; the era by the world, `Stoppage_Reset`).
    pub stoppage: Option<StoppageEra>,
}

/// A stoppage time's era (the SWOS 96/97 Mod's `era(y)`): the most minutes each half may add,
/// the minutes every half adds, and the dead-ball ticks that count as an event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct StoppageEra {
    /// The most minutes added: the first half, the second, each half of extra time.
    pub caps: [u8; 3],
    /// The minutes every half adds.
    pub base: u8,
    /// The dead-ball ticks a 10-second unit of events is worth, 0 none counted.
    pub dead_ball_ticks: u8,
}
