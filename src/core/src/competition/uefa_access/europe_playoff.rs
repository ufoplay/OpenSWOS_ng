//! An association's European play-off (upstream src/uefa_access.c `ep_run`, `lpos`, `ebelow`):
//! the first 'europe' play-off of its spec (the Mod's gplay bytes) run over its league clubs,
//! its winner taking the association's last Conference League place. An entrant from a place is
//! the first club from that place on neither qualified nor an entrant already (the places pass
//! down), 'the best without Europe' the first such club, the league cup's winner itself when it
//! finished within the entry's places; ties by the clubs' weights, a level tie by the round's
//! rule. Its own draws (the season's stay the qualifying's). How deep in the league a play-off
//! may reach (upstream src/uefa_coef.c `eplay_depth`): [`play_off_reach`].

use super::rounds::{Lcg, weight};
use super::{Club, Input, LEAGUE_PLACES};

/// A spec's play-off's header's bytes: its kind, its entrants, its rounds, three more.
const SPEC_HEADER: usize = 6;

/// An entrant's bytes: its kind, one more, its first place, its last place.
const ENTRANT_BYTES: usize = 4;

/// A round's header's bytes: its ties, its legs, one more, its level rule, its pairing by
/// place, one more.
const ROUND_HEADER: usize = 6;

/// A play-off's kind: a 'europe' one.
const EUROPE: u8 = 2;

/// A play-off's kind: a 'promedio' one, its header alone (no entrants, no rounds).
const PROMEDIO: u8 = 7;

/// The places past a play-off's entrants' it may reach: as many above them taken already (a
/// taken place passes down).
const PASSED_DOWN: usize = 3;

/// A 'europe' play-off's entrants at most.
const ENTRANTS: usize = 16;

/// An entrant's kind: from a place on.
const FROM_PLACE: u8 = 0;

/// An entrant's kind: the league cup's winner.
const LEAGUE_CUP_WINNER: u8 = 2;

/// A tie's member code from this code on: a winner of an earlier tie.
const WINNER_CODE: u8 = 0x80;

/// A tie's member code from this code on: a loser of an earlier tie (none here).
const LOSER_CODE: u8 = 0xC0;

/// A winner's code's bits of its tie.
const TIE_BITS: u8 = 0x3F;

/// The ties' winners kept (`W[32]`), a round's ties at most.
const WINNERS: usize = 32;

/// A league place past the association's kept (`NLP`): not in its league.
const NOT_PLACED: usize = LEAGUE_PLACES;

/// The play-offs' draws' seed (`'EPLY'`).
const SEED: u32 = 0x4550_4C59;

/// The seed's step by association rank.
const SEED_STEP: u32 = 7919;

/// The seed's step by entrant.
const HASH_STEP: u32 = 31;

/// A round's legs: one match.
const ONE_LEG: u8 = 1;

/// The chance in a hundred a one-match tie is level after its time.
const ONE_LEG_LEVEL: u32 = 22;

/// The chance in a hundred a two-legged tie is level after its time.
const TWO_LEGS_LEVEL: u32 = 12;

/// A round's level rule: the better placed through.
const LEVEL_BETTER: u8 = 0;

/// A round's level rule: extra time, then the better placed through.
const LEVEL_EXTRA_TIME_BETTER: u8 = 2;

/// A level tie's chances' scale.
const PERCENT: u32 = 100;

/// The deepest league place, from 1, a European play-off of `spec` may reach (upstream
/// `eplay_depth`): its 'europe' play-offs' entrants' first places (those from a place), and
/// [`PASSED_DOWN`] more; 0 none.
#[must_use]
pub fn play_off_reach(spec: &[u8]) -> usize {
    let at = |offset: usize| spec.get(offset).copied().unwrap_or(0);
    let mut deepest = 0;
    let mut start = 0;
    while at(start) != 0 {
        let (kind, entrants, rounds) = (at(start), usize::from(at(start + 1)), at(start + 2));
        let entrants_at = start + SPEC_HEADER;
        if kind == EUROPE {
            for index in 0..entrants {
                let entrant = entrants_at + ENTRANT_BYTES * index;
                if at(entrant) == FROM_PLACE {
                    deepest = deepest.max(usize::from(at(entrant + 2)));
                }
            }
        }
        if kind == PROMEDIO {
            start += SPEC_HEADER;
            continue;
        }
        let mut round = entrants_at + ENTRANT_BYTES * entrants;
        for _ in 0..rounds {
            round += ROUND_HEADER + 2 * usize::from(at(round));
        }
        start = round;
    }
    if deepest == 0 {
        0
    } else {
        deepest + PASSED_DOWN
    }
}

/// The winner of rank `rank`'s European play-off, none when it has none or no club won it.
pub(super) fn europe_playoff(input: &Input<'_>, rank: usize, taken: &[bool]) -> Option<Club> {
    let association = &input.associations[rank];
    let spec = association.europe_playoffs?;
    let at = |offset: usize| spec.get(offset).copied().unwrap_or(0);
    let mut start = 0;
    while at(start) != 0 {
        let (kind, entrants, rounds) = (at(start), usize::from(at(start + 1)), at(start + 2));
        let mut round = start + SPEC_HEADER + ENTRANT_BYTES * entrants;
        if kind == EUROPE && entrants <= ENTRANTS {
            return Playoff {
                input,
                rank,
                spec,
                taken,
            }
            .run(start + SPEC_HEADER, entrants, (round, rounds));
        }
        for _ in 0..rounds {
            round += ROUND_HEADER + 2 * usize::from(at(round));
        }
        start = round;
    }
    None
}

/// A 'europe' play-off under way.
struct Playoff<'a> {
    /// The input.
    input: &'a Input<'a>,
    /// The association's rank.
    rank: usize,
    /// Its spec.
    spec: &'a [u8],
    /// The clubs qualified already.
    taken: &'a [bool],
}

impl Playoff<'_> {
    /// The spec's byte at `offset`, 0 past it.
    fn at(&self, offset: usize) -> u8 {
        self.spec.get(offset).copied().unwrap_or(0)
    }

    /// `club`'s league place (`lpos`: 0 the champion; [`NOT_PLACED`] none).
    fn place(&self, club: Option<Club>) -> usize {
        self.input.associations[self.rank]
            .league
            .iter()
            .position(|&placed| placed == club)
            .unwrap_or(NOT_PLACED)
    }

    /// The play-off run: its `count` entrants from `entrants_at`, its `rounds` from `round_at`;
    /// the last tie's winner.
    fn run(
        &self,
        entrants_at: usize,
        count: usize,
        (round_at, rounds): (usize, u8),
    ) -> Option<Club> {
        let association = &self.input.associations[self.rank];
        let league = &association.league;
        let rank = u32::try_from(self.rank).expect("55 ranks");
        let mut rng = Lcg(SEED.wrapping_add(rank.wrapping_mul(SEED_STEP)));
        let mut clubs = [None; ENTRANTS];
        let mut used = [false; LEAGUE_PLACES];
        for (index, entrant) in clubs.iter_mut().take(count).enumerate() {
            let at = entrants_at + ENTRANT_BYTES * index;
            let (kind, first, last) = (
                self.at(at),
                usize::from(self.at(at + 2)),
                usize::from(self.at(at + 3)),
            );
            let mut club = None;
            if kind == LEAGUE_CUP_WINNER
                && let Some(winner) = association.league_cup
            {
                for (place, &placed) in league.iter().enumerate() {
                    if placed == Some(winner)
                        && place + 1 >= first
                        && place < last
                        && !self.taken[winner.index()]
                    {
                        club = Some(winner);
                        used[place] = true;
                    }
                }
            }
            let from = if kind == FROM_PLACE {
                first.saturating_sub(1)
            } else {
                0
            };
            if club.is_none() {
                for place in from..LEAGUE_PLACES {
                    if let Some(placed) = league[place]
                        && !self.taken[placed.index()]
                        && !used[place]
                    {
                        club = Some(placed);
                        used[place] = true;
                        break;
                    }
                }
            }
            *entrant = club;
            rng.0 = rng
                .0
                .wrapping_mul(HASH_STEP)
                .wrapping_add(Club::number(club));
        }
        let mut winners = [None; WINNERS];
        let mut decided = 0usize;
        let mut last = None;
        let mut round = round_at;
        for _ in 0..rounds {
            let declared = usize::from(self.at(round));
            let ties = declared.min(WINNERS);
            let (legs, level) = (self.at(round + 1), self.at(round + 3));
            let paired = usize::from(self.at(round + 4)).min(2 * ties);
            let members = round + ROUND_HEADER;
            let mut drawn: Vec<Option<Club>> = (0..2 * ties)
                .map(|index| {
                    let code = self.at(members + index);
                    let tie = usize::from(code & TIE_BITS);
                    if code < WINNER_CODE {
                        clubs
                            .get(usize::from(code))
                            .copied()
                            .flatten()
                            .filter(|_| usize::from(code) < count)
                    } else if code < LOSER_CODE && tie < decided {
                        winners.get(tie).copied().flatten()
                    } else {
                        None
                    }
                })
                .collect();
            if paired != 0 {
                self.pair(&mut drawn[..paired]);
            }
            for &[first, second] in drawn.as_chunks::<2>().0 {
                let winner = match (first, second) {
                    (Some(a), Some(b)) => Some(self.tie((a, b), (legs, level), &mut rng)),
                    (Some(a), None) => Some(a),
                    (None, b) => b,
                };
                if let Some(slot) = winners.get_mut(decided) {
                    *slot = winner;
                    last = Some(decided);
                }
                decided += 1;
            }
            round = members + 2 * declared;
        }
        last.and_then(|at| winners[at])
    }

    /// The clubs of `paired` by league place, best against worst: first against last, second
    /// against last but one… (the home club the worse placed). Faithful to the original: an odd
    /// count's last place is left unset (upstream's uninitialised; none in a world's data).
    fn pair(&self, paired: &mut [Option<Club>]) {
        for i in 1..paired.len() {
            let club = paired[i];
            let mut j = i;
            while j > 0 && self.place(club) < self.place(paired[j - 1]) {
                paired[j] = paired[j - 1];
                j -= 1;
            }
            paired[j] = club;
        }
        let count = paired.len();
        let mut ordered = vec![None; count];
        for i in 0..count / 2 {
            ordered[2 * i] = paired[count - 1 - i];
            ordered[2 * i + 1] = paired[i];
        }
        paired.copy_from_slice(&ordered);
    }

    /// The tie of `a` and `b` of `legs` and `level` rule decided: level after its time (22 in a
    /// hundred a match, 12 two legs) and decided by place, the better placed; otherwise by the
    /// clubs' weights.
    fn tie(&self, (a, b): (Club, Club), (legs, level): (u8, u8), rng: &mut Lcg) -> Club {
        let (wa, wb) = (weight(self.input, a), weight(self.input, b));
        let better = if self.place(Some(a)) < self.place(Some(b)) {
            a
        } else {
            b
        };
        let level_chance = if legs == ONE_LEG {
            ONE_LEG_LEVEL
        } else {
            TWO_LEGS_LEVEL
        };
        if rng.below(PERCENT) < level_chance
            && (level == LEVEL_BETTER || level == LEVEL_EXTRA_TIME_BETTER)
        {
            better
        } else if rng.below(wa.wrapping_add(wb)) < wa {
            a
        } else {
            b
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Association, RANK_SLOTS, SeenClub};
    use super::*;

    /// A world whose rank 7 has `league` clubs (club i of strength `strengths[i]`) and `spec`.
    fn world(strengths: &[u32], spec: &'static [u8]) -> Input<'static> {
        let mut associations = [Association::default(); RANK_SLOTS];
        associations[7].present = true;
        for (place, slot) in associations[7]
            .league
            .iter_mut()
            .take(strengths.len())
            .enumerate()
        {
            *slot = Some(Club(u16::try_from(place).expect("9 places")));
        }
        associations[7].europe_playoffs = Some(spec);
        Input {
            seed: 0,
            associations,
            performance_spots: [0; 2],
            holders: [None; 3],
            clubs: strengths
                .iter()
                .enumerate()
                .map(|(index, &strength)| SeenClub {
                    id: u16::try_from(index + 1).expect("a few"),
                    rank: 7,
                    coefficient: 0,
                    strength,
                })
                .collect(),
            manager: None,
            force: None,
            cup_only_file: 0,
        }
    }

    /// A 'europe' play-off of two entrants from places 2 and 3, one tie between them.
    const ONE_TIE: &[u8] = &[
        EUROPE, 2, 1, 0, 0, 0, 0, 0, 2, 9, 0, 0, 3, 9, 1, 2, 0, 3, 0, 0, 0, 1, 0,
    ];

    #[test]
    fn a_tie_of_one_entrant_is_its_own() {
        let world = world(&[16, 16, 16], ONE_TIE);
        let taken = [false, false, true];
        assert_eq!(europe_playoff(&world, 7, &taken), Some(Club(1)));
    }

    #[test]
    fn a_tie_is_won_by_one_of_its_entrants() {
        let world = world(&[16, 16, 16, 16], ONE_TIE);
        let taken = [true, false, false, false];
        let winner = europe_playoff(&world, 7, &taken).expect("a winner");
        assert!(winner == Club(1) || winner == Club(2));
    }

    #[test]
    fn no_spec_or_no_europe_one_has_none() {
        let mut world = world(&[16, 16, 16], ONE_TIE);
        assert_eq!(europe_playoff(&world, 6, &[false; 3]), None);
        world.associations[7].europe_playoffs = Some(&[1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(europe_playoff(&world, 7, &[false; 3]), None);
    }

    #[test]
    fn an_entrant_from_a_place_past_the_ninth_is_the_league_s() {
        const FROM_TENTH: &[u8] = &[
            EUROPE, 2, 1, 0, 0, 0, 0, 0, 9, 16, 0, 0, 10, 16, 1, 2, 0, 3, 0, 0, 0, 1, 0,
        ];
        let world = world(&[16; 11], FROM_TENTH);
        let mut taken = [false; 11];
        taken[8] = true;
        let winner = europe_playoff(&world, 7, &taken).expect("a winner");
        assert!(winner == Club(9) || winner == Club(10), "{winner:?}");
    }

    #[test]
    fn a_play_off_reaches_its_entrants_places_and_three_more() {
        assert_eq!(play_off_reach(ONE_TIE), 3 + PASSED_DOWN);
        assert_eq!(play_off_reach(&[]), 0);
        assert_eq!(
            play_off_reach(&[1, 1, 0, 0, 0, 0, 0, 0, 12, 12, 0]),
            0,
            "not 'europe'"
        );
        let mut after_promedio = vec![PROMEDIO, 9, 9, 0, 0, 0];
        after_promedio.extend_from_slice(ONE_TIE);
        assert_eq!(play_off_reach(&after_promedio), 3 + PASSED_DOWN);
        let league_cup = &[EUROPE, 1, 0, 0, 0, 0, LEAGUE_CUP_WINNER, 0, 12, 12, 0];
        assert_eq!(play_off_reach(league_cup), 0, "no entrant from a place");
    }

    #[test]
    fn pairing_puts_the_best_against_the_worst() {
        let world = world(&[16, 16, 16, 16], ONE_TIE);
        let playoff = Playoff {
            input: &world,
            rank: 7,
            spec: ONE_TIE,
            taken: &[false; 4],
        };
        let mut paired = [Some(Club(2)), Some(Club(0)), Some(Club(3)), Some(Club(1))];
        playoff.pair(&mut paired);
        assert_eq!(
            paired,
            [Some(Club(3)), Some(Club(0)), Some(Club(2)), Some(Club(1))]
        );
    }
}
