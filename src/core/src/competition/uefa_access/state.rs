//! The season's qualifying state (upstream `struct uq_state`, `uq_resolve`, `uq_coef`, `phi`,
//! `setphi`): the whole simulated bracket, the lists written at the season's end, the stand-in;
//! the career club's ties played against it one by one, every result unlike the simulated one
//! swapping the club and its opponent for the rest of the bracket (as UEFA's draws made before
//! the results: "the winner of tie X"); its ties' coefficient points at the next season's end.

use super::{ALL_CUPS, CUPS, Cup, LEAGUE_PHASE_CLUBS, Round};
use crate::competition::uefa_coef::QualifyingPoints;

/// The state's mark while valid (`'UQ'`).
pub const MARK: u16 = 0x5155;

/// The swaps a bracket's walk keeps at most (`nm < 15`, of `from[16]`).
const SWAPS: usize = 15;

/// A qualifying tie's winner's units (1.5 points, half a knockout tie's 3).
const WINNER_UNITS: u8 = 12;

/// A qualifying tie's loser's units (0.5 points).
const LOSER_UNITS: u8 = 4;

/// A tie of the bracket (`br`): its round, whether its first club went through, its two clubs'
/// team words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tie {
    /// Its round.
    pub round: Round,
    /// Whether its first club went through (`aw`).
    pub first_through: bool,
    /// Its first club (`a`).
    pub first: u16,
    /// Its second club (`b`).
    pub second: u16,
}

/// The season's qualifying state (`g_uqState`), kept in the save while the career club has
/// ties to play: team words are the Mod's (`file | ordinal << 8`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct QualifyingState {
    /// [`MARK`] while valid.
    pub mark: u16,
    /// The career club (`m`), 0 none.
    pub manager: u16,
    /// The stand-in holding its league-phase place (`s`), 0 none.
    pub stand_in: u16,
    /// The stand-in's list (`sc`).
    pub stand_in_cup: Cup,
    /// The career club's ties played (`k`).
    pub ties_played: u8,
    /// Their results (`res`): bit j, tie j won.
    pub results: u8,
    /// Every tie in playing order (`br`, `nbr` of them).
    pub bracket: Vec<Tie>,
    /// Each list's clubs (`gn`).
    pub list_counts: [u8; CUPS],
    /// The lists written at the season's end (`gl`); past each one's count, as last written.
    pub lists: [[u16; LEAGUE_PHASE_CLUBS]; CUPS],
}

impl Default for QualifyingState {
    fn default() -> Self {
        Self {
            mark: 0,
            manager: 0,
            stand_in: 0,
            stand_in_cup: Cup::Champions,
            ties_played: 0,
            results: 0,
            bracket: Vec::new(),
            list_counts: [0; CUPS],
            lists: [[0; LEAGUE_PHASE_CLUBS]; CUPS],
        }
    }
}

/// The career club's next tie or, none left, the final lists (`uq_resolve`'s `UQ_R`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Resolution {
    /// Its next tie: its round, its opponent's team word.
    Next {
        /// The round.
        round: Round,
        /// The opponent.
        opponent: u16,
    },
    /// No tie left: the league phase it reached, the lists (36 team words each, 0 none).
    Done {
        /// Its league phase, none none (`dest` 3).
        destination: Option<Cup>,
        /// The lists.
        lists: Box<[[u16; LEAGUE_PHASE_CLUBS]; CUPS]>,
    },
}

/// The bracket's clubs swapped so far (`phi`, `setphi`): each bracket club to its real club.
#[derive(Debug, Default)]
struct Swaps(Vec<(u16, u16)>);

impl Swaps {
    /// `club`'s real club.
    fn map(&self, club: u16) -> u16 {
        self.0
            .iter()
            .find(|&&(from, _)| from == club)
            .map_or(club, |&(_, to)| to)
    }

    /// `from` to be `to` from here on.
    fn set(&mut self, from: u16, to: u16) {
        match self.0.iter_mut().find(|(at, _)| *at == from) {
            Some(swap) => swap.1 = to,
            None => self.0.push((from, to)),
        }
    }

    /// The tie `tie`'s clubs swapped when the career club `manager`'s result there is not the
    /// simulated one: its bracket club becomes `opponent`, its bracket opponent the career
    /// club; none past [`SWAPS`].
    fn swap(&mut self, tie: &Tie, manager_first: bool, (manager, opponent): (u16, u16)) {
        if self.0.len() >= SWAPS {
            return;
        }
        let (bracket_manager, bracket_opponent) = if manager_first {
            (tie.first, tie.second)
        } else {
            (tie.second, tie.first)
        };
        self.set(bracket_manager, opponent);
        self.set(bracket_opponent, manager);
    }
}

/// Whether the tie of index `index` of the career club's was won, by `results`.
fn won(results: u8, index: usize) -> bool {
    u32::try_from(index)
        .ok()
        .and_then(|shift| u32::from(results).checked_shr(shift))
        .is_some_and(|bits| bits & 1 == 1)
}

impl QualifyingState {
    /// The career club's next tie, or its final lists (`uq_resolve`).
    #[must_use]
    pub fn resolve(&self) -> Resolution {
        self.resolve_with(self.ties_played, self.results)
    }

    /// [`Self::resolve`] after `played` ties of `results` (upstream's `k` and `res` set before
    /// `uq_resolve`).
    #[must_use]
    pub fn resolve_with(&self, played: u8, results: u8) -> Resolution {
        let manager = self.manager;
        let mut swaps = Swaps::default();
        let mut index = 0usize;
        for tie in &self.bracket {
            let (a, b) = (swaps.map(tie.first), swaps.map(tie.second));
            if a != manager && b != manager {
                continue;
            }
            let opponent = if a == manager { b } else { a };
            if index == usize::from(played) {
                return Resolution::Next {
                    round: tie.round,
                    opponent,
                };
            }
            let simulated = (a == manager) == tie.first_through;
            if simulated != won(results, index) {
                swaps.swap(tie, a == manager, (manager, opponent));
            }
            index += 1;
        }
        // Faithful to the original: with no career club (0), the last list of an empty place
        // is its destination.
        let mut destination = None;
        let mut lists = [[0; LEAGUE_PHASE_CLUBS]; CUPS];
        for cup in ALL_CUPS {
            let count = usize::from(self.list_counts[cup.index()]);
            let written = &self.lists[cup.index()];
            for (place, slot) in lists[cup.index()].iter_mut().enumerate() {
                let mut word = if place < count { written[place] } else { 0 };
                if word != 0
                    && self.stand_in != 0
                    && word == self.stand_in
                    && cup == self.stand_in_cup
                {
                    word = manager;
                }
                let word = if word != 0 { swaps.map(word) } else { 0 };
                *slot = word;
                if word == manager {
                    destination = Some(cup);
                }
            }
        }
        Resolution::Done {
            destination,
            lists: Box::new(lists),
        }
    }

    /// The coefficient points of the season's qualifying ties (`uq_coef`: the season's end,
    /// before the next season replaces the bracket, emptied here; none once counted): each tie's
    /// winner 1.5 points, its loser 0.5, the career club's ties by its real results; a club its
    /// association's divisor counts when it played qualifying and reached no league phase, once
    /// (its first tie), the career club's ties all decided. Team words ours.
    pub fn coefficient_points(&mut self) -> Vec<QualifyingPoints> {
        if self.bracket.is_empty() {
            return Vec::new();
        }
        let resolution = self.resolve();
        let manager = self.manager;
        let mut swaps = Swaps::default();
        let mut index = 0usize;
        let mut points: Vec<(u16, u8, bool)> = Vec::with_capacity(2 * self.bracket.len());
        for tie in &self.bracket {
            let (a, b) = (swaps.map(tie.first), swaps.map(tie.second));
            let mut winner = if tie.first_through { a } else { b };
            if a == manager || b == manager {
                let opponent = if a == manager { b } else { a };
                let simulated = (a == manager) == tie.first_through;
                let real = if index < usize::from(self.ties_played) {
                    won(self.results, index)
                } else {
                    simulated
                };
                winner = if real { manager } else { opponent };
                if simulated != real {
                    swaps.swap(tie, a == manager, (manager, opponent));
                }
                index += 1;
            }
            for club in [a, b] {
                let counted = match &resolution {
                    Resolution::Done { lists, .. } => {
                        !points.iter().any(|&(team, _, _)| team == club)
                            && !lists.iter().any(|list| list.contains(&club))
                    }
                    Resolution::Next { .. } => false,
                };
                let units = if club == winner {
                    WINNER_UNITS
                } else {
                    LOSER_UNITS
                };
                points.push((club, units, counted));
            }
        }
        self.bracket.clear();
        points
            .into_iter()
            .map(|(team, units, counted)| QualifyingPoints {
                team: team.swap_bytes(),
                units,
                counted,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The career club's word.
    const ME: u16 = 0x0105;

    /// A tie of `round` between `first` and `second`.
    fn tie(round: Round, first: u16, second: u16, first_through: bool) -> Tie {
        Tie {
            round,
            first_through,
            first,
            second,
        }
    }

    /// A state of the career club in a bracket: it beats 0x0201 in the first round then loses
    /// to 0x0302 in the second; 0x0404 beats 0x0201's conqueror of no tie of its own.
    fn state() -> QualifyingState {
        let mut lists = [[0; LEAGUE_PHASE_CLUBS]; CUPS];
        lists[0][0] = 0x0302;
        lists[1][0] = 0x0909;
        QualifyingState {
            mark: MARK,
            manager: ME,
            stand_in: 0x0909,
            stand_in_cup: Cup::Europa,
            ties_played: 0,
            results: 0,
            bracket: vec![
                tie(Round::ClQ1, ME, 0x0201, true),
                tie(Round::ClQ1, 0x0404, 0x0505, true),
                tie(Round::ClQ2, 0x0302, ME, true),
            ],
            list_counts: [1, 1, 0],
            lists,
        }
    }

    #[test]
    fn the_next_tie_is_the_career_club_s_first_unplayed() {
        let mut state = state();
        assert_eq!(
            state.resolve(),
            Resolution::Next {
                round: Round::ClQ1,
                opponent: 0x0201
            }
        );
        state.ties_played = 1;
        state.results = 1;
        assert_eq!(
            state.resolve(),
            Resolution::Next {
                round: Round::ClQ2,
                opponent: 0x0302
            }
        );
    }

    #[test]
    fn a_result_unlike_the_simulation_swaps_the_clubs() {
        let mut state = state();
        state.ties_played = 1;
        state.results = 0;
        let Resolution::Done { destination, lists } = state.resolve() else {
            panic!("out of Europe");
        };
        assert_eq!(destination, None);
        assert_eq!(lists[1][0], 0x0201, "its conqueror in its place");
        state.ties_played = 2;
        state.results = 0b11;
        let Resolution::Done { destination, lists } = state.resolve() else {
            panic!("no tie left");
        };
        assert_eq!(destination, Some(Cup::Champions));
        assert_eq!(lists[0][0], ME);
        assert_eq!(lists[1][0], 0x0302, "its place its opponent's");
    }

    #[test]
    fn the_simulated_results_keep_the_lists() {
        let mut state = state();
        state.ties_played = 2;
        state.results = 0b01;
        let Resolution::Done { destination, lists } = state.resolve() else {
            panic!("no tie left");
        };
        assert_eq!(destination, Some(Cup::Europa));
        assert_eq!(lists[0][0], 0x0302);
        assert_eq!(lists[1][0], ME, "the stand-in back to the club");
    }

    #[test]
    fn the_ties_points_are_counted_once() {
        let mut state = state();
        state.ties_played = 2;
        state.results = 0b01;
        let points = state.coefficient_points();
        assert!(state.bracket.is_empty());
        assert_eq!(points.len(), 6);
        assert_eq!(
            points[0],
            QualifyingPoints {
                team: ME.swap_bytes(),
                units: 12,
                counted: false
            }
        );
        assert_eq!(
            points[1],
            QualifyingPoints {
                team: 0x0102,
                units: 4,
                counted: true
            }
        );
        assert_eq!(points[5].units, 4);
        assert!(state.coefficient_points().is_empty());
    }

    #[test]
    fn a_tie_s_result_bit_past_the_byte_is_lost() {
        assert!(won(0b100, 2));
        assert!(!won(0xFF, 8));
        assert!(!won(0xFF, 40));
    }
}
