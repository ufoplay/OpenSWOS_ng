//! What a cup's play tells the world's components and lets them change (docs/PLAN.md M5 #9b7):
//! upstream's engine calls each world's knockout components at a few points, in a fixed order,
//! and each one acts only on the cup it plays. A world of none passes [`NoComponents`].

use openswos_rng::Rng;

use crate::competition::running::RunningCompetition;

/// A tie decided: its two sides' team words (each record's `{country, ordinal}`), whether the
/// second won.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DecidedTie {
    /// The first side's team word.
    pub first: u16,
    /// The second side's.
    pub second: u16,
    /// Whether the second won.
    pub second_won: bool,
}

/// A tie's side: its first (its match's home side) or its second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TieSide {
    /// The first side.
    First,
    /// The second.
    Second,
}

/// The world's knockout components, as a cup's play reaches them.
pub trait CupHooks {
    /// A cup just started from its record (upstream `InitDIYCupFromRecord`'s end:
    /// `WorldCups_CupMade`, `WorldEurope_DrawMade`).
    fn cup_made(&mut self, _competition: &mut RunningCompetition, _rng: &mut Rng) {}

    /// The side that wins a tie still level after all the round plays, its rules playing no
    /// penalties (upstream `ProcessDIYKnockoutMatchResultAndCareerUpdates`' `roundPenalties` 0:
    /// `WorldPlayoff_LevelWinner`), of its sides' team words (`sides`, the first's first); none
    /// a draw, to be replayed.
    fn level_winner(
        &mut self,
        _competition: &RunningCompetition,
        _sides: (u16, u16),
    ) -> Option<TieSide> {
        None
    }

    /// A tie decided, a two-legged one by its return leg (upstream
    /// `ProcessDIYKnockoutMatchResultAndCareerUpdates`: `WorldPlayoff_TieDecided`,
    /// `WorldCups_TieDecided`, `CupD_TieDecided`, `SuperCup_TieDecided`, `UefaQual_TieDecided`,
    /// `Conti_TieDecided`).
    fn tie_decided(&mut self, _competition: &RunningCompetition, _tie: DecidedTie) {}

    /// The next round's winners put in the draw's order (upstream's next round after
    /// `DIY_ReorderTeamGridByOrderList`: `WorldPlayoff_ArrangeNextRound`,
    /// `WorldCups_ArrangeNextRound`, `CupD_ArrangeNextRound`, `WorldEurope_RoundPlayed`).
    fn round_arranged(&mut self, _competition: &mut RunningCompetition) {}

    /// The next round's size halved (upstream `WorldPlayoff_RoundSize`).
    fn round_sized(&mut self, _competition: &mut RunningCompetition) {}

    /// The cup won by the club of team word `winner`, its result code just set (upstream
    /// `DIY_PlayCupMatchAndAdvance`'s winner: `UefaPrize_CupWon`).
    fn cup_won(&mut self, _competition: &RunningCompetition, _winner: u16) {}
}

/// A world of no knockout components: the engine's play alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoComponents;

impl CupHooks for NoComponents {}

/// A recorder of what the components hear, for the engine's tests.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// Each call heard, in order, with the competition's pairs a round (and round) then.
    #[derive(Debug, Default)]
    pub(crate) struct Heard {
        /// The calls.
        pub(crate) calls: Vec<String>,
    }

    impl CupHooks for Heard {
        fn cup_made(&mut self, competition: &mut RunningCompetition, _rng: &mut Rng) {
            self.calls
                .push(format!("made {}", competition.match_pairs_per_round()));
        }

        fn tie_decided(&mut self, competition: &RunningCompetition, tie: DecidedTie) {
            self.calls.push(format!(
                "round {}: {:04x} v {:04x}, second won {}",
                competition.current_round_index(),
                tie.first,
                tie.second,
                tie.second_won
            ));
        }

        fn round_arranged(&mut self, competition: &mut RunningCompetition) {
            self.calls
                .push(format!("arranged {}", competition.match_pairs_per_round()));
        }

        fn round_sized(&mut self, competition: &mut RunningCompetition) {
            self.calls
                .push(format!("sized {}", competition.match_pairs_per_round()));
        }

        fn cup_won(&mut self, _: &RunningCompetition, winner: u16) {
            self.calls.push(format!("won {winner:04x}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_components_change_nothing() {
        let mut competition = RunningCompetition::default();
        competition.set_match_pairs_per_round(2);
        let (before, mut rng) = (competition.clone(), Rng::default());
        let mut hooks = NoComponents;
        hooks.cup_made(&mut competition, &mut rng);
        hooks.tie_decided(
            &competition,
            DecidedTie {
                first: 1,
                second: 2,
                second_won: true,
            },
        );
        hooks.round_arranged(&mut competition);
        hooks.round_sized(&mut competition);
        hooks.cup_won(&competition, 1);
        assert_eq!(competition, before);
        assert_eq!(rng, Rng::default());
    }
}
