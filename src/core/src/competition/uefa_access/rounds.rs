//! The qualifying rounds played (upstream src/uefa_access.c `below`, `add`, `seed_less`, `sq`,
//! `play`; the Mod's season.py): a round's clubs seeded by coefficient, the seeded half drawn
//! against the other (no two of one association, as far as 200 draws find), each tie won with
//! probability s1² / (s1² + s2²), its winners and losers into their rounds.

use super::state::Tie;
use super::{Club, Input, Losers, MANAGER_TIES, ManagerTie, ROUNDS, Round};

/// The Mod's generator's multiplier (the C library's `rand`'s).
const MULTIPLIER: u32 = 1_103_515_245;

/// The Mod's generator's increment.
const INCREMENT: u32 = 12_345;

/// How far a draw's bits are shifted, the generator's and the product's.
const DRAW_SHIFT: u32 = 16;

/// A round's clubs kept at most (`RL[NR][128]`).
const ROUND_CLUBS: usize = 128;

/// The draws a round's pairing tries for one of no two clubs of one association.
const PAIRING_DRAWS: usize = 200;

/// A tie's chances, in thousandths.
const PER_MILLE: u32 = 1000;

/// A club's strength's scale to its tie's weight (`str / 16`).
const STRENGTH_SCALE: u32 = 16;

/// The bracket's ties kept at most (`NBR`).
pub(super) const BRACKET_TIES: usize = 320;

/// The Mod's generator (`below`, `ebelow`): the C library's linear congruence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Lcg(pub u32);

impl Lcg {
    /// A draw below `n` (`below`).
    pub(super) fn below(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT);
        ((self.0 >> DRAW_SHIFT).wrapping_mul(n)) >> DRAW_SHIFT
    }
}

/// A club's tie weight: its strength's square (`sq`), at least 1.
pub(super) fn weight(input: &Input<'_>, club: Club) -> u32 {
    let scaled = (input.clubs[club.index()].strength / STRENGTH_SCALE).max(1);
    scaled.wrapping_mul(scaled)
}

/// Whether `a` is seeded before `b`: by coefficient, then by team word (`seed_less`).
pub(super) fn seeded_before(input: &Input<'_>, a: Club, b: Club) -> bool {
    let (a, b) = (&input.clubs[a.index()], &input.clubs[b.index()]);
    if a.coefficient != b.coefficient {
        return a.coefficient > b.coefficient;
    }
    a.id < b.id
}

/// The qualifying rounds under way: each round's clubs, the draws, what the rounds record.
pub(super) struct Rounds<'i, 's> {
    /// The input.
    pub input: &'i Input<'i>,
    /// Each round's clubs (`RL`, `RN`).
    pub clubs: [Vec<Club>; ROUNDS],
    /// The draws.
    pub rng: Lcg,
    /// The Champions League's first round's losers into the Conference League's second round's
    /// champions path (`x_split`; the others into its third).
    pub split: i32,
    /// Each club's last round played (`UQ_OUT.last`).
    pub last: Vec<Option<Round>>,
    /// The career club's ties.
    pub manager_ties: Vec<ManagerTie>,
    /// The bracket, every tie in playing order.
    pub bracket: &'s mut Vec<Tie>,
}

impl Rounds<'_, '_> {
    /// `club` into `round` (`add`), none past its 128.
    pub(super) fn add(&mut self, round: Round, club: Club) {
        let clubs = &mut self.clubs[round.index()];
        if clubs.len() < ROUND_CLUBS {
            clubs.push(club);
        }
    }

    /// `round` played (`play`): its clubs seeded; an odd count's best club through (not the
    /// career club, which plays its ties); the seeded half drawn against the other, each tie's
    /// home club drawn, each tie decided by the clubs' weights; its winners and losers into
    /// their rounds, the Champions League's first round's losers split.
    pub(super) fn play(&mut self, round: Round) {
        let entrants = std::mem::take(&mut self.clubs[round.index()]);
        if entrants.is_empty() {
            return;
        }
        let mut seeded: Vec<Club> = Vec::with_capacity(entrants.len());
        for &club in &entrants {
            let at = seeded
                .iter()
                .rposition(|&other| !seeded_before(self.input, club, other))
                .map_or(0, |at| at + 1);
            seeded.insert(at, club);
        }
        let mut first = 0;
        if seeded.len() % 2 == 1 {
            if Some(seeded[0]) == self.input.manager && seeded.len() > 1 {
                seeded.swap(0, 1);
            }
            let bye = seeded[0];
            self.last[bye.index()] = Some(round);
            if let Some(next) = round.winners() {
                self.add(next, bye);
            }
            first = 1;
        }
        let half = (seeded.len() - first) / 2;
        let (top, bottom) = seeded[first..first + 2 * half].split_at_mut(half);
        for _ in 0..PAIRING_DRAWS {
            for i in (1..half).rev() {
                let j = self.rng.below(u32::try_from(i + 1).expect("64 ties"));
                bottom.swap(i, usize::try_from(j).expect("a tie"));
            }
            let apart = top
                .iter()
                .zip(bottom.iter())
                .all(|(a, b)| self.input.clubs[a.index()].rank != self.input.clubs[b.index()].rank);
            if apart {
                break;
            }
        }
        let ties: Vec<(Club, Club)> = top
            .iter()
            .zip(bottom.iter())
            .map(|(&s, &u)| {
                if self.rng.below(2) != 0 {
                    (s, u)
                } else {
                    (u, s)
                }
            })
            .collect();
        for (a, b) in ties {
            self.tie(round, a, b);
        }
    }

    /// The tie of `a` and `b` in `round` decided and recorded.
    fn tie(&mut self, round: Round, a: Club, b: Club) {
        let (pa, pb) = (weight(self.input, a), weight(self.input, b));
        let chance = pa.wrapping_mul(PER_MILLE) / pa.wrapping_add(pb);
        let winner = if self.rng.below(PER_MILLE) < chance {
            a
        } else {
            b
        };
        let loser = if winner == a { b } else { a };
        self.last[a.index()] = Some(round);
        self.last[b.index()] = Some(round);
        if self.bracket.len() < BRACKET_TIES {
            self.bracket.push(Tie {
                round,
                first_through: winner == a,
                first: self.input.clubs[a.index()].id,
                second: self.input.clubs[b.index()].id,
            });
        }
        let manager = self.input.manager;
        if (Some(a) == manager || Some(b) == manager) && self.manager_ties.len() < MANAGER_TIES {
            self.manager_ties.push(ManagerTie {
                round,
                opponent: if Some(a) == manager { b } else { a },
                won: Some(winner) == manager,
            });
        }
        if let Some(next) = round.winners() {
            self.add(next, winner);
        }
        match round.losers() {
            Losers::Out => {}
            Losers::To(next) => self.add(next, loser),
            Losers::Split => {
                let champions_path = self.clubs[Round::CoQ2Ch.index()].len();
                let next = if i32::try_from(champions_path).expect("128 clubs") < self.split {
                    Round::CoQ2Ch
                } else {
                    Round::CoQ3Ch
                };
                self.add(next, loser);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Association, RANK_SLOTS, SeenClub};
    use super::*;

    /// An input of `clubs`.
    fn input(clubs: Vec<SeenClub>) -> Input<'static> {
        Input {
            seed: 0,
            associations: [Association::default(); RANK_SLOTS],
            performance_spots: [0; 2],
            holders: [None; 3],
            clubs,
            manager: None,
            force: None,
            cup_only_file: 0,
        }
    }

    /// A club of `rank`, `coefficient` and `strength`.
    fn club(id: u16, rank: u8, coefficient: u32, strength: u32) -> SeenClub {
        SeenClub {
            id,
            rank,
            coefficient,
            strength,
        }
    }

    #[test]
    fn the_generator_is_the_c_library_s() {
        let mut rng = Lcg(1);
        let draw = rng.below(1000);
        assert_eq!(rng.0, 1_103_527_590);
        assert_eq!(draw, ((1_103_527_590 >> 16) * 1000) >> 16);
    }

    #[test]
    fn a_weight_is_a_scaled_strength_squared_at_least_one() {
        let world = input(vec![club(1, 1, 0, 0), club(2, 1, 0, 4080)]);
        assert_eq!(weight(&world, Club(0)), 1);
        assert_eq!(weight(&world, Club(1)), 255 * 255);
    }

    #[test]
    fn seeding_is_by_coefficient_then_word() {
        let world = input(vec![club(5, 1, 10, 0), club(3, 1, 10, 0), club(1, 1, 9, 0)]);
        assert!(seeded_before(&world, Club(1), Club(0)));
        assert!(seeded_before(&world, Club(0), Club(2)));
        assert!(!seeded_before(&world, Club(0), Club(0)));
    }

    #[test]
    fn a_round_s_winners_and_losers_go_on() {
        let world = input(vec![
            club(1, 1, 30, 4080),
            club(2, 2, 20, 0),
            club(3, 3, 10, 0),
        ]);
        let mut bracket = Vec::new();
        let mut rounds = Rounds {
            input: &world,
            clubs: Default::default(),
            rng: Lcg(7),
            split: 0,
            last: vec![None; 3],
            manager_ties: Vec::new(),
            bracket: &mut bracket,
        };
        for index in 0..3 {
            rounds.add(Round::ClQ2Nc, Club(index));
        }
        rounds.play(Round::ClQ2Nc);
        assert_eq!(rounds.last, [Some(Round::ClQ2Nc); 3]);
        let through = &rounds.clubs[Round::ClQ3Nc.index()];
        let down = &rounds.clubs[Round::ElQ3.index()];
        assert_eq!(through.len(), 2);
        assert_eq!(down.len(), 1);
        assert_eq!(through[0], Club(0));
        assert_eq!(bracket.len(), 1);
    }

    #[test]
    fn the_first_round_s_losers_split() {
        let world = input(vec![club(1, 1, 0, 0), club(2, 2, 0, 0)]);
        let mut bracket = Vec::new();
        let mut rounds = Rounds {
            input: &world,
            clubs: Default::default(),
            rng: Lcg(0),
            split: 1,
            last: vec![None; 2],
            manager_ties: Vec::new(),
            bracket: &mut bracket,
        };
        rounds.tie(Round::ClQ1, Club(0), Club(1));
        rounds.tie(Round::ClQ1, Club(0), Club(1));
        assert_eq!(rounds.clubs[Round::CoQ2Ch.index()].len(), 1);
        assert_eq!(rounds.clubs[Round::CoQ3Ch.index()].len(), 1);
    }
}
