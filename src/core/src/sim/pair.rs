//! A match's two sides' squads (docs/PLAN.md M5 #8d; upstream src/match_sim.c, src/career_status.c
//! and src/diy_competition.c's `team1`/`team2` pointers): two records, or one record both sides
//! resolve to. Faithful to the original: upstream plays a fixture whose sides name one team (a
//! competition's rows that all name it: a national coach's World Cup of no qualified teams) with
//! that team's record as both, each side's step on it in turn.

use super::team::MatchTeam;

/// A match's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchSide {
    /// The home side (upstream's `team1`).
    Home,
    /// The away side (upstream's `team2`).
    Away,
}

/// A match's sides' records.
#[derive(Debug)]
pub enum Pair<'s> {
    /// Each side its record, the home side's first.
    Two([&'s mut MatchTeam; 2]),
    /// One record, both sides'.
    One(&'s mut MatchTeam),
}

impl Pair<'_> {
    /// Side `side`'s record.
    pub fn side(&mut self, side: MatchSide) -> &mut MatchTeam {
        match (self, side) {
            (Self::Two([home, _]), MatchSide::Home) | (Self::Two([_, home]), MatchSide::Away) => {
                home
            }
            (Self::One(team), MatchSide::Home | MatchSide::Away) => team,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::team::RECORD_LEN;

    /// A selected team of ordinal `ordinal`.
    fn team(ordinal: u8) -> MatchTeam {
        let mut team = MatchTeam::selected(&[0; RECORD_LEN]);
        team.set_ordinal(ordinal);
        team
    }

    #[test]
    fn two_records_are_each_side_s_and_one_is_both() {
        let (mut home, mut away) = (team(1), team(2));
        let mut two = Pair::Two([&mut home, &mut away]);
        assert_eq!(two.side(MatchSide::Home).ordinal(), 1);
        assert_eq!(two.side(MatchSide::Away).ordinal(), 2);
        let mut both = team(3);
        let mut one = Pair::One(&mut both);
        one.side(MatchSide::Home).set_ordinal(4);
        assert_eq!(
            one.side(MatchSide::Away).ordinal(),
            4,
            "the home side's change"
        );
    }
}
