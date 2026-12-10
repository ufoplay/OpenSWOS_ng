//! A play-off of the league's spec, played as the career club's contest (upstream
//! src/world_playoff.c `k_games`, `k_end`, `k_flags`, `k_member`, `k_better`, `k_members`,
//! `k_build`, `k_waiting`, `k_club_res`, `k_done`; the Mod's gplay.c `gp_ko`: `ko_build`,
//! `build_game`, `club_res`): its game rounds (a best of three three single-match ones), each
//! game round's real ties from its spec round's members (an entrant, a tie's winner or loser,
//! the round before's best placed loser; paired best v worst or as listed), the better placed
//! hosting the single match or the return; the clubs a later round still needs (its byes); the
//! career club's result; a stage title decided.

use super::StageKnockout;
use super::queries::NO_TEAM;
use super::spec::{first_tie, round_at, rounds};
use super::state::{ENTRANTS, NO_ENTRANT, PlayoffState, RoundTie, StageTitles};
use crate::competition::rules_library::ContestDraw;

/// The game rounds a contest has at most (`K_GAMES`).
pub const GAMES: usize = 12;

/// A round's real ties at most that the contest plays (`2 * 16` members).
const ROUND_TIES: u8 = 16;

/// The bytes of a round's header.
const HEADER: usize = 6;

/// A round's byte of its legs.
const LEGS_AT: usize = 1;

/// Two legs.
const TWO_LEGS: u8 = 2;

/// A best of three.
pub(super) const SERIES: u8 = 3;

/// A group round's legs' bit (played at the season end, not here).
pub(super) const GROUP_ROUND: u8 = 0x80;

/// The host's bits of a round's host byte.
const HOST_MASK: u8 = 0x7F;

/// The better placed hosts (gplay.c `HOST_BETTER`).
const HOST_BETTER: u8 = 1;

/// The better placed hosts every game (no neutral grounds).
const HOST_NEUTRAL: u8 = 3;

/// A pairing's bit: as listed (else best v worst of its first members).
const PAIRING_LISTED: u8 = 0x80;

/// A member code below it: an entrant.
const MEMBER_BEST_LOSER: u8 = 0x3F;

/// A member code from it: a tie's winner or loser (its low bits the tie).
const MEMBER_TIE: u8 = 0x80;

/// A member code's bit: the tie's loser.
const MEMBER_LOSER: u8 = 0x40;

/// A member code's tie bits.
const MEMBER_TIE_MASK: u8 = 0x3F;

/// The rule byte of each level tie's rule (`k_flags`' `lv`: the Mod's `rbyte`): none, extra
/// time and penalties, extra time, penalties, extra time and penalties, none; past them the
/// second's.
const LEVEL_FLAGS: [u8; 6] = [0x00, 0x14, 0x10, 0x04, 0x14, 0x00];

/// A cup record's round flag: two legs.
const FLAG_TWO_LEGS: u8 = 0x80;

/// The career club's result: winners (the season record's code).
pub const RESULT_WINNERS: i8 = 1;

/// Finalist (the last round lost).
pub const RESULT_FINALIST: i8 = -100;

/// Reached the semi-final.
pub const RESULT_SEMI_FINAL: i8 = -101;

/// Reached the quarter-final.
pub const RESULT_QUARTER_FINAL: i8 = -102;

/// Knocked out in round n: this less n.
pub const RESULT_KNOCKED_OUT: i8 = -110;

/// A game round of the contest (`k_games`' `gsr`, `gno`): its spec round and its game in that
/// round's series (0 for a single match or a tie of two legs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GameRound {
    /// Its spec round.
    pub round: u8,
    /// Its game in the series.
    pub game: u8,
}

/// The spec's game rounds (`k_games`): a best-of-three round's three, every other round's one;
/// [`GAMES`] at most; none past the bytes.
#[must_use]
pub fn games(spec: &[u8]) -> Option<Vec<GameRound>> {
    let mut games = Vec::new();
    for round in 0..rounds(spec)? {
        let at = round_at(spec, i32::from(round))?;
        let count = if *spec.get(at + LEGS_AT)? == SERIES {
            SERIES
        } else {
            1
        };
        for game in 0..count {
            if games.len() < GAMES {
                games.push(GameRound { round, game });
            }
        }
    }
    Some(games)
}

/// A round's rule byte for the cup record (`k_flags`, the Mod's `rbyte`): its legs, its level
/// tie's rule.
#[must_use]
pub fn round_rule(legs: u8, level: u8) -> u8 {
    let level = LEVEL_FLAGS
        .get(usize::from(level))
        .copied()
        .unwrap_or(LEVEL_FLAGS[1]);
    if legs == TWO_LEGS {
        FLAG_TWO_LEGS | level
    } else {
        level
    }
}

/// Round `round`'s header: its ties, legs, host, level tie's rule, pairing (best v worst of its
/// first members, bit 7 as listed) and points gap (the better placed through at it, 0 none);
/// none past the bytes.
pub(super) fn header(spec: &[u8], round: i32) -> Option<[u8; HEADER]> {
    let at = round_at(spec, round)?;
    spec.get(at..)?.first_chunk::<HEADER>().copied()
}

/// Round `round`'s members' codes, none past the bytes.
pub(super) fn codes(spec: &[u8], round: i32) -> Option<&[u8]> {
    let at = round_at(spec, round)? + HEADER;
    let ties = usize::from(*spec.get(at - HEADER)?);
    spec.get(at..at + 2 * ties)
}

impl PlayoffState {
    /// The game round a contest played in parts ends this part at (`k_end`): its part's end
    /// when before `games`, else `games`.
    #[must_use]
    pub fn part_end_of(&self, games: u8) -> u8 {
        if self.part_end != 0 && self.part_end < games {
            self.part_end
        } else {
            games
        }
    }

    /// Whether entrant `a` is better placed than `b` (`k_better`: the lower priority).
    pub(super) fn better(&self, a: u8, b: u8) -> bool {
        self.priority(a) < self.priority(b)
    }

    /// Entrant `index`'s priority, 0 past the entrants.
    fn priority(&self, index: u8) -> u8 {
        self.entrant(index).map_or(0, |entrant| entrant.priority)
    }

    /// Entrant `index`'s team word, 0 past the entrants.
    pub(super) fn team_of(&self, index: u8) -> u16 {
        self.team(index).unwrap_or(0)
    }

    /// Tie `tie`'s winner or loser, none for a tie past the results or not decided.
    fn tie_result(&self, tie: usize, loser: bool) -> Option<u8> {
        let result = self.results.get(tie)?;
        let entrant = if loser { result.loser } else { result.winner };
        (entrant != NO_ENTRANT).then_some(entrant)
    }

    /// The entrant of member code `code` (`k_member`): an entrant below the count, a decided
    /// tie's winner or loser; none else (the best placed loser: [`PlayoffState::members`]).
    fn member(&self, code: u8) -> Option<u8> {
        if code < MEMBER_BEST_LOSER {
            return (code < self.count).then_some(code);
        }
        if code < MEMBER_TIE {
            return None;
        }
        self.tie_result(
            usize::from(code & MEMBER_TIE_MASK),
            code & MEMBER_LOSER != 0,
        )
    }

    /// Spec round `round`'s members, its ties' clubs in order, the pairing applied
    /// (`k_members`): best v worst, the worst first, among the pairing's first members; none
    /// when one is not known yet (or past the bytes).
    #[must_use]
    pub fn members(&self, spec: &[u8], round: i32) -> Option<Vec<u8>> {
        let [_, _, _, _, pairing, _] = header(spec, round)?;
        let mut members = Vec::new();
        for &code in codes(spec, round)? {
            let member = if code == MEMBER_BEST_LOSER && round > 0 {
                self.best_loser(spec, round - 1)?
            } else {
                self.member(code)
            };
            members.push(member?);
        }
        if pairing != 0 && pairing & PAIRING_LISTED == 0 {
            let paired = usize::from(pairing).min(members.len());
            for at in 1..paired {
                let member = members[at];
                let mut slot = at;
                while slot > 0 && self.better(member, members[slot - 1]) {
                    members[slot] = members[slot - 1];
                    slot -= 1;
                }
                members[slot] = member;
            }
            // Faithful to the original: best v worst; an odd pairing's middle member stays
            // where the sort left it (upstream copies an unset slot: none a pack compiles).
            let sorted = members[..paired].to_vec();
            for pair in 0..paired / 2 {
                members[2 * pair] = sorted[paired - 1 - pair];
                members[2 * pair + 1] = sorted[pair];
            }
        }
        Some(members)
    }

    /// The best placed loser of spec round `round`'s decided ties (member code `0x3F`), none
    /// for none decided; none past the bytes (the outer none).
    fn best_loser(&self, spec: &[u8], round: i32) -> Option<Option<u8>> {
        let first = usize::try_from(first_tie(spec, round)?).ok()?;
        let ties = usize::from(header(spec, round)?[0]);
        let mut best: Option<u8> = None;
        for tie in first..first + ties {
            if let Some(loser) = self.tie_result(tie, true)
                && best.is_none_or(|best| self.better(loser, best))
            {
                best = Some(loser);
            }
        }
        Some(best)
    }

    /// Game round `game`'s real ties into the round under way (`k_build`, the Mod's
    /// `build_game`): its spec round's undecided ties, each one's host first (a series' game 2
    /// at the worse placed's, its game 3 at the better placed's); a tie of one club twice
    /// decided without a match, one of the first game round whose points are the round's gap
    /// or more apart the better placed's. With `draw` (the career club waits in round 1) the
    /// first game round's ties are simulated now instead (`LeaguePlayoffs_ContestTie`). Its
    /// real ties' count; none past the game rounds, for a group round, a round of more than 16
    /// ties or a member not known yet (the round under way unchanged).
    pub fn build_game(
        &mut self,
        spec: &[u8],
        game: u8,
        mut draw: Option<&mut ContestDraw<'_>>,
    ) -> Option<u8> {
        let games = games(spec)?;
        let GameRound {
            round,
            game: in_series,
        } = *games.get(usize::from(game))?;
        let round = i32::from(round);
        let [ties, legs, host, level, _, gap] = header(spec, round)?;
        let host = host & HOST_MASK;
        let first = usize::try_from(first_tie(spec, round)?).ok()?;
        if legs & GROUP_ROUND != 0 || ties > ROUND_TIES {
            return None;
        }
        let members = self.members(spec, round)?;
        let mut real = 0;
        for (at, pair) in members.as_chunks::<2>().0.iter().enumerate() {
            let [mut a, mut b] = *pair;
            let tie = first + at;
            if tie >= ENTRANTS || self.results[tie].winner != NO_ENTRANT {
                continue;
            }
            let (better, worse) = if self.better(a, b) { (a, b) } else { (b, a) };
            if in_series != 0 {
                (a, b) = if in_series == 1 {
                    (worse, better)
                } else {
                    (better, worse)
                };
            } else {
                let one_club = self.team_of(a) == self.team_of(b);
                if let Some(draw) = draw.as_deref_mut()
                    && !one_club
                {
                    let won = draw.tie(i32::from(a), i32::from(b), legs, host, level);
                    let winner = if won == i32::from(a) { a } else { b };
                    self.decide(tie, winner, if winner == a { b } else { a });
                    continue;
                }
                if one_club {
                    self.decide(tie, a, a);
                    continue;
                }
                if game == 0 && gap != 0 {
                    let apart = i32::from(self.points_of(a)) - i32::from(self.points_of(b));
                    if apart >= i32::from(gap) || -apart >= i32::from(gap) {
                        self.decide(tie, better, worse);
                        continue;
                    }
                }
                if legs == SERIES || host == HOST_NEUTRAL {
                    (a, b) = (better, worse);
                } else if host == HOST_BETTER {
                    (a, b) = if legs == TWO_LEGS {
                        (worse, better)
                    } else {
                        (better, worse)
                    };
                }
            }
            self.round[usize::from(real)] = RoundTie {
                first: a,
                second: b,
                tie: u8::try_from(tie).expect("32 ties"),
            };
            real += 1;
        }
        self.ties = real;
        Some(real)
    }

    /// Entrant `index`'s points, 0 past the entrants.
    fn points_of(&self, index: u8) -> u16 {
        self.entrant(index).map_or(0, |entrant| entrant.points)
    }

    /// Tie `tie` decided: its winner and loser.
    fn decide(&mut self, tie: usize, winner: u8, loser: u8) {
        self.results[tie].winner = winner;
        self.results[tie].loser = loser;
    }

    /// The entrants a spec round after `round` still needs, not in the round under way's real
    /// ties: its byes (`k_waiting`), in entrant order, 16 at most; none past the bytes.
    #[must_use]
    pub fn waiting(&self, spec: &[u8], round: i32) -> Option<Vec<u8>> {
        let mut needed = [false; ENTRANTS];
        for later in round + 1..i32::from(rounds(spec)?) {
            for &code in codes(spec, later)? {
                let member = if code < MEMBER_BEST_LOSER {
                    (code < self.count).then_some(code)
                } else if code >= MEMBER_TIE {
                    self.tie_result(
                        usize::from(code & MEMBER_TIE_MASK),
                        code & MEMBER_LOSER != 0,
                    )
                } else {
                    None
                };
                if let Some(slot) = member.and_then(|member| needed.get_mut(usize::from(member))) {
                    *slot = true;
                }
            }
        }
        for tie in &self.round[..usize::from(self.ties).min(self.round.len())] {
            for member in [tie.first, tie.second] {
                if let Some(slot) = needed.get_mut(usize::from(member)) {
                    *slot = false;
                }
            }
        }
        Some(
            (0..self.count.min(u8::try_from(ENTRANTS).expect("32")))
                .filter(|&entrant| needed[usize::from(entrant)])
                .take(usize::from(ROUND_TIES))
                .collect(),
        )
    }

    /// The career club `club`'s result in the contest of `spec`, the season record's code
    /// (`k_club_res`, the Mod's `club_res`): [`RESULT_WINNERS`] for the last tie won, the round
    /// it lost a tie in (by the club: one club can be two entrants) as [`RESULT_FINALIST`],
    /// [`RESULT_SEMI_FINAL`], [`RESULT_QUARTER_FINAL`] or [`RESULT_KNOCKED_OUT`] less the
    /// round's number; 0 for a club not in it or not decided.
    #[must_use]
    pub fn club_result(&self, spec: &[u8], club: u16) -> i8 {
        let entrants = &self.entrants[..usize::from(self.count).min(ENTRANTS)];
        if entrants.iter().all(|entrant| entrant.team != club) {
            return 0;
        }
        let Some(rounds) = rounds(spec) else {
            return 0;
        };
        let Some(all) = first_tie(spec, i32::from(rounds)) else {
            return 0;
        };
        let Some(last) = usize::try_from(all)
            .ok()
            .filter(|&all| (1..=ENTRANTS).contains(&all))
        else {
            return 0;
        };
        let is_club = |entrant: u8| {
            entrant != NO_ENTRANT && entrant < self.count && self.team_of(entrant) == club
        };
        if is_club(self.results[last - 1].winner) {
            return RESULT_WINNERS;
        }
        for (tie, result) in self.results[..last].iter().enumerate() {
            if !is_club(result.loser) || is_club(result.winner) {
                continue;
            }
            let mut round = 0;
            while round + 1 < rounds
                && first_tie(spec, i32::from(round + 1))
                    .is_some_and(|first| i32::try_from(tie).expect("32 ties") >= first)
            {
                round += 1;
            }
            return match rounds - 1 - round {
                0 => RESULT_FINALIST,
                1 => RESULT_SEMI_FINAL,
                2 => RESULT_QUARTER_FINAL,
                _ => RESULT_KNOCKED_OUT - i8::try_from(round + 1).expect("8 rounds"),
            };
        }
        0
    }

    /// The decided contest's stage title for the season end (`k_done`): of a stage title's
    /// contest whose last tie is decided, its winner the champion, its loser the runner-up
    /// (none for one club twice), the career club `club`'s result, the play-off's number + 1;
    /// the play-off its end builds (`then`, the data's `then_build`) then due from the stage's
    /// kept table (`pending`, none when none was kept). Whether it was decided.
    pub fn stage_done(
        &self,
        spec: &[u8],
        club: u16,
        titles: &mut StageTitles,
        then: Option<u8>,
        pending: Option<&mut StageKnockout>,
    ) -> bool {
        let Some(title) = titles.get_mut(usize::from(self.stage)) else {
            return false;
        };
        let Some(last_round) = rounds(spec).map(|rounds| i32::from(rounds) - 1) else {
            return false;
        };
        let (Some(first), Some(ties)) = (first_tie(spec, last_round), header(spec, last_round))
        else {
            return false;
        };
        let Some(last) = usize::try_from(first + i32::from(ties[0]) - 1)
            .ok()
            .filter(|&last| last < ENTRANTS)
        else {
            return false;
        };
        let (winner, loser) = (self.results[last].winner, self.results[last].loser);
        if winner == NO_ENTRANT {
            return false;
        }
        let entrant = |index: u8| self.entrant(index).copied().unwrap_or_default();
        let runner_up = (loser != NO_ENTRANT && loser != winner).then(|| entrant(loser));
        title.season = self.season;
        title.done = 1;
        title.teams = [
            entrant(winner).team,
            runner_up.map_or(NO_TEAM, |entrant| entrant.team),
        ];
        title.globals = [
            entrant(winner).global,
            runner_up.map_or(NO_TEAM, |entrant| entrant.global),
        ];
        title.club_result = self.club_result(spec, club);
        title.play_off = self.play_off.wrapping_add(1);
        if let (Some(then), Some(pending)) = (then, pending) {
            pending.due = true;
            pending.play_off = then;
        }
        true
    }
}

/// The rounds' level and legs bytes of `spec`'s round `round` (`k_round(s, r)[1]`, `[3]`):
/// its legs (a best of three's games single) and its rule byte (`k_flags`), none past the
/// bytes.
#[must_use]
pub fn game_rule(spec: &[u8], round: u8) -> Option<(u8, u8)> {
    let [_, legs, _, level, _, _] = header(spec, i32::from(round))?;
    let single = if legs == SERIES { 1 } else { legs };
    Some((legs, round_rule(single, level)))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::competition::world_playoff::{ContestKind, Entrant, StageTitle, TieResult};

    /// A round: its ties' members, legs, host, level, pairing, gap.
    pub(in crate::competition::world_playoff) type Round<'a> = (&'a [u8], u8, u8, u8, u8, u8);

    /// A play-off of `entrants` entrants, its rounds.
    pub(in crate::competition::world_playoff) fn spec(
        entrants: u8,
        rounds: &[Round<'_>],
    ) -> Vec<u8> {
        let mut bytes = vec![
            1,
            entrants,
            u8::try_from(rounds.len()).expect("a few"),
            0,
            0,
            0,
        ];
        bytes.extend(vec![0; 4 * usize::from(entrants)]);
        for &(members, legs, host, level, pairing, gap) in rounds {
            let ties = u8::try_from(members.len() / 2).expect("a few");
            bytes.extend([ties, legs, host, level, pairing, gap]);
            bytes.extend(members);
        }
        bytes.push(0);
        bytes
    }

    /// A contest of `count` entrants: entrant `n`'s team word `0x0100 + n`, priority `n`,
    /// points `100 - 3n`, global number `200 + n`; no tie decided.
    pub(in crate::competition::world_playoff) fn contest(count: u8) -> PlayoffState {
        let mut state = PlayoffState {
            kind: Some(ContestKind::Spec),
            count,
            ..PlayoffState::default()
        };
        for (index, entrant) in state
            .entrants
            .iter_mut()
            .enumerate()
            .take(usize::from(count))
        {
            let index = u16::try_from(index).expect("32");
            *entrant = Entrant {
                team: 0x0100 + index,
                priority: u8::try_from(index).expect("32"),
                points: 100 - 3 * index,
                global: 200 + index,
                ..Entrant::default()
            };
        }
        state.results = [TieResult {
            winner: NO_ENTRANT,
            loser: NO_ENTRANT,
            series: 0,
        }; 32];
        state
    }

    #[test]
    fn a_best_of_three_is_three_game_rounds() {
        let spec = spec(
            4,
            &[
                (&[0, 3, 1, 2], 3, 1, 0, 0, 0),
                (&[0x80, 0x81], 2, 1, 0, 0, 0),
            ],
        );
        let found = games(&spec).expect("sound");
        assert_eq!(
            found,
            [
                GameRound { round: 0, game: 0 },
                GameRound { round: 0, game: 1 },
                GameRound { round: 0, game: 2 },
                GameRound { round: 1, game: 0 },
            ]
        );
        assert_eq!(games(&spec[..20]), None, "past the bytes");
        let long: Vec<Round<'_>> = vec![(&[0, 1], 3, 0, 0, 0, 0); 5];
        assert_eq!(
            games(&super::tests::spec(2, &long)).expect("sound").len(),
            GAMES
        );
    }

    #[test]
    fn a_round_s_rule_is_its_legs_and_level() {
        assert_eq!(round_rule(2, 0), 0x80);
        assert_eq!(round_rule(1, 1), 0x14);
        assert_eq!(round_rule(1, 2), 0x10);
        assert_eq!(round_rule(2, 3), 0x84);
        assert_eq!(round_rule(1, 4), 0x14);
        assert_eq!(round_rule(1, 5), 0);
        assert_eq!(round_rule(1, 9), 0x14, "past them the second's");
        let spec = spec(2, &[(&[0, 1], 3, 1, 3, 0, 0)]);
        assert_eq!(
            game_rule(&spec, 0),
            Some((3, 0x04)),
            "a series' games single"
        );
    }

    #[test]
    fn a_part_ends_before_the_games() {
        let mut state = contest(2);
        assert_eq!(state.part_end_of(7), 7);
        state.part_end = 1;
        assert_eq!(state.part_end_of(7), 1);
        state.part_end = 7;
        assert_eq!(state.part_end_of(7), 7);
    }

    #[test]
    fn members_are_entrants_ties_results_and_the_best_loser() {
        let spec = spec(
            6,
            &[
                (&[0, 5, 1, 4, 2, 3], 1, 0, 0, 0, 0),
                (&[0x80, 0x3F, 0xC1, 0x82], 1, 0, 0, 0x80, 0),
            ],
        );
        let mut state = contest(6);
        assert_eq!(state.members(&spec, 0), Some(vec![0, 5, 1, 4, 2, 3]));
        assert_eq!(state.members(&spec, 1), None, "not decided yet");
        state.decide(0, 0, 5);
        state.decide(1, 4, 1);
        state.decide(2, 2, 3);
        assert_eq!(
            state.members(&spec, 1),
            Some(vec![0, 1, 1, 2]),
            "the best placed loser 1, tie 1's loser, tie 2's winner"
        );
        let paired = super::tests::spec(4, &[(&[3, 0, 2, 1], 1, 0, 0, 4, 0)]);
        assert_eq!(
            contest(4).members(&paired, 0),
            Some(vec![3, 0, 2, 1]),
            "best v worst, the worst first"
        );
        let mut reversed = contest(4);
        for entrant in &mut reversed.entrants[..4] {
            entrant.priority = 9 - entrant.priority;
        }
        assert_eq!(reversed.members(&paired, 0), Some(vec![0, 3, 1, 2]));
        assert_eq!(
            contest(3).members(&paired, 0),
            None,
            "entrant 3 past the count"
        );
    }

    #[test]
    fn a_game_round_s_ties_are_hosted_by_its_rule() {
        let spec = spec(
            6,
            &[
                (&[5, 0, 1, 4, 2, 2], 2, 1, 0, 0, 0),
                (&[0x80, 0x81], 1, 0, 0, 0, 0),
                (&[0x82, 0x83], 3, 0, 0, 0, 0),
            ],
        );
        let mut state = contest(6);
        assert_eq!(state.build_game(&spec, 0, None), Some(2));
        let ties: Vec<(u8, u8, u8)> = state.round[..2]
            .iter()
            .map(|tie| (tie.first, tie.second, tie.tie))
            .collect();
        assert_eq!(
            ties,
            [(5, 0, 0), (4, 1, 1)],
            "two legs: the first at the worse's"
        );
        assert_eq!(
            (state.results[2].winner, state.results[2].loser),
            (2, 2),
            "one club twice: no tie"
        );
        assert_eq!(state.build_game(&spec, 1, None), None, "tie 0 not decided");
        state.decide(0, 5, 0);
        state.decide(1, 1, 4);
        assert_eq!(state.build_game(&spec, 1, None), Some(1));
        assert_eq!(
            (state.round[0].first, state.round[0].second),
            (5, 1),
            "as listed"
        );
        state.decide(3, 1, 5);
        assert_eq!(
            state.build_game(&spec, 2, None),
            Some(1),
            "the series' first game"
        );
        assert_eq!((state.round[0].first, state.round[0].second), (1, 2));
        assert_eq!(state.build_game(&spec, 3, None), Some(1));
        assert_eq!(
            (state.round[0].first, state.round[0].second),
            (2, 1),
            "game 2 at the worse placed's"
        );
        assert_eq!(state.build_game(&spec, 4, None), Some(1));
        assert_eq!((state.round[0].first, state.round[0].second), (1, 2));
        assert_eq!(state.build_game(&spec, 5, None), None, "past the games");
        state.decide(4, 2, 1);
        assert_eq!(state.build_game(&spec, 2, None), Some(0), "decided");
        assert_eq!(state.ties, 0);
    }

    #[test]
    fn a_first_round_s_gap_sends_the_better_placed_through() {
        let spec = spec(4, &[(&[0, 3, 1, 2], 1, 1, 0, 0, 9)]);
        let mut state = contest(4);
        assert_eq!(
            state.build_game(&spec, 0, None),
            Some(1),
            "9 points apart: through"
        );
        assert_eq!((state.results[0].winner, state.results[0].loser), (0, 3));
        assert_eq!(state.round[0].tie, 1, "3 points apart: played");
        let group = super::tests::spec(4, &[(&[0, 3, 1, 2], 0x81, 1, 0, 0, 0)]);
        assert_eq!(
            contest(4).build_game(&group, 0, None),
            None,
            "a group round"
        );
    }

    #[test]
    fn the_later_rounds_need_their_members_as_byes() {
        let spec = spec(
            6,
            &[
                (&[2, 5, 3, 4], 1, 0, 0, 0, 0),
                (&[0, 0x80, 1, 0x81], 1, 0, 0, 0, 0),
            ],
        );
        let mut state = contest(6);
        assert_eq!(state.build_game(&spec, 0, None), Some(2));
        assert_eq!(state.waiting(&spec, 0), Some(vec![0, 1]));
        state.decide(0, 2, 5);
        state.ties = 0;
        assert_eq!(
            state.waiting(&spec, 0),
            Some(vec![0, 1, 2]),
            "a winner known"
        );
        assert_eq!(state.waiting(&spec, 1), Some(Vec::new()), "no round after");
    }

    #[test]
    fn the_club_s_result_is_the_round_it_lost_in() {
        let spec = spec(
            8,
            &[
                (&[0, 7, 1, 6, 2, 5, 3, 4], 1, 0, 0, 0, 0),
                (&[0x80, 0x83, 0x81, 0x82], 1, 0, 0, 0, 0),
                (&[0x84, 0x85], 1, 0, 0, 0, 0),
            ],
        );
        let mut state = contest(8);
        assert_eq!(state.club_result(&spec, 0x0107), 0, "undecided");
        assert_eq!(state.club_result(&spec, 0x0999), 0, "not in it");
        state.decide(0, 0, 7);
        assert_eq!(
            state.club_result(&spec, 0x0107),
            RESULT_QUARTER_FINAL,
            "out in round 1 of 3"
        );
        state.decide(1, 1, 6);
        state.decide(2, 2, 5);
        state.decide(3, 3, 4);
        state.decide(4, 0, 3);
        state.decide(5, 1, 2);
        assert_eq!(state.club_result(&spec, 0x0103), RESULT_SEMI_FINAL);
        state.decide(6, 1, 0);
        assert_eq!(state.club_result(&spec, 0x0100), RESULT_FINALIST);
        assert_eq!(state.club_result(&spec, 0x0101), RESULT_WINNERS);
        let quarters = super::tests::spec(
            2,
            &[
                (&[0, 1], 1, 0, 0, 0, 0),
                (&[0x80, 0x80], 1, 0, 0, 0, 0),
                (&[0x81, 0x81], 1, 0, 0, 0, 0),
                (&[0x82, 0x82], 1, 0, 0, 0, 0),
            ],
        );
        let mut lost = contest(2);
        lost.decide(0, 0, 1);
        assert_eq!(
            lost.club_result(&quarters, 0x0101),
            -111,
            "knocked out in round 1 of 4"
        );
    }

    #[test]
    fn a_stage_title_is_its_final_s_result() {
        let spec = spec(
            4,
            &[
                (&[0, 3, 1, 2], 1, 0, 0, 0, 0),
                (&[0x80, 0x81], 1, 0, 0, 0, 0),
            ],
        );
        let mut state = contest(4);
        state.stage = 1;
        state.season = 3;
        state.play_off = 4;
        let mut titles = StageTitles::default();
        assert!(
            !state.stage_done(&spec, 0x0101, &mut titles, None, None),
            "undecided"
        );
        state.decide(0, 0, 3);
        state.decide(1, 1, 2);
        state.decide(2, 1, 0);
        assert!(state.stage_done(&spec, 0x0101, &mut titles, None, None));
        assert_eq!(
            titles[1],
            StageTitle {
                season: 3,
                done: 1,
                teams: [0x0101, 0x0100],
                globals: [201, 200],
                club_result: RESULT_WINNERS,
                play_off: 5,
            }
        );
        state.decide(2, 1, 1);
        assert!(state.stage_done(&spec, 0x0109, &mut titles, None, None));
        assert_eq!(titles[1].teams[1], NO_TEAM, "one club twice: no runner-up");
        let mut pending = StageKnockout {
            due: false,
            country: 31,
            division: 0,
            play_off: 4,
            week: 9,
            table: Vec::new(),
        };
        assert!(state.stage_done(&spec, 0x0101, &mut titles, Some(6), Some(&mut pending)));
        assert_eq!(
            (pending.due, pending.play_off),
            (true, 6),
            "its then_build due"
        );
        state.stage = 3;
        assert!(
            !state.stage_done(&spec, 0x0101, &mut titles, None, None),
            "a season-end play-off"
        );
    }
}
