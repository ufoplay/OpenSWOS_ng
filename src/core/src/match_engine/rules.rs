//! A match's rules that do not change in play (upstream's settings read by the engine): the
//! competition's suspensions' track, whether the computer's sides are booked, the testers' rule.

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
}
