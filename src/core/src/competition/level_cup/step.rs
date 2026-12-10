//! The cup stepped as the calendar advances (upstream `CupD_Step`, `CupD_SeasonStart`, `step`,
//! `cd_make`, `begin_round`, `host_of`, `cd_sim`, `build_tie`, `build_cup64`).

use openswos_common::TeamFileNumber;
use openswos_world_rules_resource::{RoundHost, TieWinner};

use super::{
    DRAWN, DRAWN_TIES, LevelCup, LevelCupBuild, LevelCupCareer, LevelCupError, LevelCupSession,
    LevelCupState, OUTSIDE, Side, TIE_REF, plays,
};
use crate::competition::rules_library::{SIDES, below, below_wide, grouped_cup_rounds};
use crate::competition::team_pool::POOL_SLOTS;

/// A round's generator's seed: the season's multiplier (`gp_seas() * 7919u + r * 131u +
/// first`).
const SEASON_SEED: u32 = 7919;

/// A round's generator's seed: the round's multiplier (see [`SEASON_SEED`]).
const ROUND_SEED: u32 = 131;

/// A host's strength, per cent of its own (`* 121 / 100`).
const HOME_PERCENT: u32 = 121;

/// The hundred of a per cent.
const PERCENT: u32 = 100;

/// A leg drawn: 26 in 100.
const DRAW_CHANCE: u32 = 26;

/// A leg's goals are drawn below this (`cd_below(3)`).
const GOALS: u32 = 3;

/// A level tie's draw: the first side through by `2 sa + sb` in `3 (sa + sb)`.
const LEVEL_DRAW: u32 = 3;

/// The first side's weight in a level tie's draw (see [`LEVEL_DRAW`]).
const FIRST_WEIGHT: u32 = 2;

/// The ties of the round of 64.
pub(super) const ROUND_OF_64: usize = 32;

/// The rounds the league cup's slot plays at most (`roundRuleFlags[6]`).
pub(super) const SLOT_ROUNDS: usize = 6;

/// The legs of a two-legged round.
pub(super) const TWO_LEGS: u8 = 2;

/// A slot of no division.
const NO_DIVISION: u8 = 0xFF;

/// The two outcomes of a drawn host.
const HOSTS: u32 = 2;

impl LevelCup<'_> {
    /// The calendar has played the entry of `week` (its key): the rounds that have come decided,
    /// the career club's tie built when its clubs are known (upstream `CupD_Step`: its tie no
    /// earlier than the week after). A new season starts the cup again, drawing its first rounds
    /// after the world's first (`cd_make`: from last season's end when the session kept it, by
    /// the season's league offsets `offsets`).
    ///
    /// # Errors
    ///
    /// [`LevelCupError`]'s, the state started again but not drawn.
    pub fn step(
        &self,
        state: &mut LevelCupState,
        (session, offsets): (&LevelCupSession, &[i8]),
        career: &LevelCupCareer,
        week: u16,
    ) -> Result<Option<LevelCupBuild>, LevelCupError> {
        self.advance(
            state,
            (session, offsets),
            career,
            (week, week.wrapping_add(1)),
        )
    }

    /// The season's calendar is made (upstream `CupD_SeasonStart`, its first entry's key
    /// `first_key`): the rounds before it, a tie built now kept at its round's weeks.
    ///
    /// # Errors
    ///
    /// [`LevelCup::step`]'s.
    pub fn season_start(
        &self,
        state: &mut LevelCupState,
        (session, offsets): (&LevelCupSession, &[i8]),
        career: &LevelCupCareer,
        first_key: u8,
    ) -> Result<Option<LevelCupBuild>, LevelCupError> {
        let week = u16::from(first_key.saturating_sub(1));
        self.advance(state, (session, offsets), career, (week, 0))
    }

    /// The rounds come by week `week` decided (upstream `step`), a tie built no earlier than
    /// `floor`.
    fn advance(
        &self,
        state: &mut LevelCupState,
        (session, offsets): (&LevelCupSession, &[i8]),
        career: &LevelCupCareer,
        (week, floor): (u16, u16),
    ) -> Result<Option<LevelCupBuild>, LevelCupError> {
        if state.season != self.this_season() {
            *state = LevelCupState::default();
            state.season = self.this_season();
            if !self.first_season() {
                self.make(state, session, offsets)?;
            }
        }
        if state.built || state.slot2 != 0 {
            return Ok(None);
        }
        while usize::from(state.round) < self.rounds() {
            let round = usize::from(state.round);
            let data = self.data.rounds[round];
            let (count, first) = (self.ties_of(state, round), self.first_of(state, round));
            let opens_64 = count == ROUND_OF_64
                && (round == 0 || self.ties_of(state, round - 1) != ROUND_OF_64);
            if opens_64
                && (first..first + count).any(|tie| {
                    let (a, b) = self.sides(state, tie);
                    a == career.club || b == career.club
                })
                && let Some(build) = self.build_round_of_64(state, round, career)
            {
                return Ok(Some(build));
            }
            if i32::from(week) + 1 < i32::from(data.week) {
                return Ok(self.build_ahead(state, round, career, floor));
            }
            let mut rng = self.begin_round(state, round);
            for tie in first..first + count {
                if state.results[tie].is_some() {
                    continue;
                }
                let sides = self.sides(state, tie);
                let host = self.host_of(state, (tie, data.host), sides, &mut rng);
                state.hosts[tie] = host;
                if plays(career.club, sides) && career.play_offs_slot_free {
                    return Ok(Some(self.build_tie(state, tie, sides, floor)));
                }
                let real = if self.first_season() {
                    self.data.ties[tie].winner
                } else {
                    None
                };
                let won = match (real, sides) {
                    (Some(TieWinner::First), _) => Side::First,
                    (Some(TieWinner::Second), _) | (None, (OUTSIDE, _)) => Side::Second,
                    (None, (_, OUTSIDE)) => Side::First,
                    (None, sides) => self.simulate(sides, data.legs, host, &mut rng),
                };
                state.results[tie] = Some(won);
            }
            state.round = state.round.wrapping_add(1);
        }
        if usize::from(state.round) == self.rounds() {
            // (upstream logs the winner once)
            state.round = state.round.wrapping_add(1);
        }
        Ok(None)
    }

    /// A round not come yet: the career club's tie built ahead when its clubs are known and the
    /// play-offs' slot is free, but in a round of drawn pairs; its host drawn from a generator of
    /// its own (seeded from the tie).
    fn build_ahead(
        &self,
        state: &mut LevelCupState,
        round: usize,
        career: &LevelCupCareer,
        floor: u16,
    ) -> Option<LevelCupBuild> {
        if !career.play_offs_slot_free {
            return None;
        }
        let data = self.data.rounds[round];
        let first = self.first_of(state, round);
        for tie in first..first + self.ties_of(state, round) {
            let sides = self.sides(state, tie);
            if state.results[tie].is_none() && plays(career.club, sides) && !data.drawn_pairs {
                let mut rng = self.round_seed(round, tie);
                state.hosts[tie] = self.host_of(state, (tie, data.host), sides, &mut rng);
                return Some(self.build_tie(state, tie, sides, floor));
            }
        }
        None
    }

    /// The career club's tie `tie` into the play-offs' slot (`build_tie`): the round to come's
    /// weeks, the first none before `floor`, the second after it; the host first.
    fn build_tie(
        &self,
        state: &mut LevelCupState,
        tie: usize,
        (first, second): (u16, u16),
        floor: u16,
    ) -> LevelCupBuild {
        let data = self.data.rounds[usize::from(state.round)];
        let (home, away) = match state.hosts[tie] {
            Side::First => (first, second),
            Side::Second => (second, first),
        };
        state.built = true;
        [state.built_tie, ..] = tie.to_le_bytes();
        state.legs = data.legs;
        // Faithful to the original: the weeks are bytes.
        let [first_week, _] = u16::from(data.week).max(floor).to_le_bytes();
        let second_week = if state.legs != TWO_LEGS {
            first_week
        } else if data.second_week > first_week {
            data.second_week
        } else {
            first_week.wrapping_add(1)
        };
        state.weeks = [first_week, second_week];
        state.teams = [home.swap_bytes(), away.swap_bytes()];
        LevelCupBuild::Tie(self.tie_record(state))
    }

    /// The rest of the cup into the league cup's slot from round `round` (`build_cup64`): its
    /// round of 64's hosts drawn; none when the slot holds a contest, the round is not of 64, more
    /// than 6 rounds are left, or a club of its 64 is outside the files or not known (the hosts
    /// drawn all the same).
    fn build_round_of_64(
        &self,
        state: &mut LevelCupState,
        round: usize,
        career: &LevelCupCareer,
    ) -> Option<LevelCupBuild> {
        if career.league_cup_slot_taken
            || self.ties_of(state, round) != ROUND_OF_64
            || self.rounds() - round > SLOT_ROUNDS
        {
            return None;
        }
        let mut rng = self.begin_round(state, round);
        let host = self.data.rounds[round].host;
        let first = self.first_of(state, round);
        for tie in first..first + ROUND_OF_64 {
            let sides = self.sides(state, tie);
            state.hosts[tie] = self.host_of(state, (tie, host), sides, &mut rng);
        }
        let record = self.round_of_64_record(state, round)?;
        state.slot2 = u8::try_from(round + 1).ok()?;
        state.round = u8::try_from(round).ok()?;
        Some(LevelCupBuild::RoundOf64(record))
    }

    /// A tie nobody plays, decided by strength (`cd_sim`, the Mod's `statesim`): over `legs`
    /// legs, the host (`host`'s side the first leg's) stronger by a fifth; a leg drawn 26 times
    /// in 100, else won by the strengths' odds, the winner's goals 1 to 3, the loser's fewer;
    /// level after them, the first side through by its share of the strengths. Faithful to the
    /// original: the strengths' sums wrap at 32 bits.
    fn simulate(&self, (first, second): (u16, u16), legs: u8, host: Side, rng: &mut u32) -> Side {
        let (strength_a, strength_b) = (self.strength(first), self.strength(second));
        let home = |strength: u32| strength.wrapping_mul(HOME_PERCENT) / PERCENT;
        let (mut goals_a, mut goals_b) = (0u32, 0u32);
        for leg in 0..legs {
            let (x, y) = if (leg == 0) == (host == Side::First) {
                (home(strength_a), strength_b)
            } else {
                (strength_a, home(strength_b))
            };
            let (p, q) = if below_wide(rng, PERCENT) < DRAW_CHANCE {
                let goals = below_wide(rng, GOALS);
                (goals, goals)
            } else {
                let win = below_wide(rng, x.wrapping_add(y)) < x;
                let winner = 1 + below_wide(rng, GOALS);
                let loser = below_wide(rng, winner);
                if win {
                    (winner, loser)
                } else {
                    (loser, winner)
                }
            };
            goals_a += p;
            goals_b += q;
        }
        if goals_a != goals_b {
            return Side::of(goals_a < goals_b);
        }
        let draw = below_wide(
            rng,
            LEVEL_DRAW.wrapping_mul(strength_a.wrapping_add(strength_b)),
        );
        Side::of(
            draw >= FIRST_WEIGHT
                .wrapping_mul(strength_a)
                .wrapping_add(strength_b),
        )
    }

    /// Tie `tie`'s host (`host_of`): listed, drawn, or alternate (the side away in its previous
    /// tie hosts; both or neither home: drawn).
    pub(super) fn host_of(
        &self,
        state: &LevelCupState,
        (tie, host): (usize, RoundHost),
        (first, second): (u16, u16),
        rng: &mut u32,
    ) -> Side {
        match host {
            RoundHost::Listed => Side::First,
            RoundHost::Drawn => Side::of(below(rng, HOSTS) != 0),
            RoundHost::Alternate => {
                let hosted_before = |side: Side, club: u16| {
                    let value = self.raw(state, tie, side);
                    let previous = usize::from(value >> u8::BITS);
                    value & TIE_REF == TIE_REF
                        && value != DRAWN
                        && previous < self.ties(state)
                        && self.hosted(state, previous, club)
                };
                match (
                    hosted_before(Side::First, first),
                    hosted_before(Side::Second, second),
                ) {
                    (true, false) => Side::Second,
                    (false, true) => Side::First,
                    (true, true) | (false, false) => Side::of(below(rng, HOSTS) != 0),
                }
            }
        }
    }

    /// Round `round`'s generator, seeded from its first tie, and a drawn round's pairs drawn from
    /// the previous round's ties, once (`begin_round`).
    pub(super) fn begin_round(&self, state: &mut LevelCupState, round: usize) -> u32 {
        let mut rng = self.round_seed(round, self.first_of(state, round));
        let mark = u8::try_from(round + 1).unwrap_or(u8::MAX);
        if self.data.rounds[round].drawn_pairs && state.drawn != mark {
            let previous = self.first_of(state, round - 1);
            let count = self.ties_of(state, round - 1).min(DRAWN_TIES);
            for (at, tie) in state.drawn_ties.iter_mut().take(count).enumerate() {
                [*tie, ..] = (previous + at).to_le_bytes();
            }
            for at in (1..count).rev() {
                let bound = u32::try_from(at + 1).unwrap_or(u32::MAX);
                let other = usize::try_from(below(&mut rng, bound)).unwrap_or(0);
                state.drawn_ties.swap(at, other);
            }
            state.drawn = mark;
        }
        rng
    }

    /// A round's generator's seed from tie `tie`.
    fn round_seed(&self, round: usize, tie: usize) -> u32 {
        let round = u32::try_from(round).unwrap_or(u32::MAX);
        let tie = u32::try_from(tie).unwrap_or(u32::MAX);
        self.mod_season()
            .wrapping_mul(SEASON_SEED)
            .wrapping_add(round.wrapping_mul(ROUND_SEED))
            .wrapping_add(tie)
    }

    /// A later season's first two rounds drawn (`cd_make`): each slot's division this season
    /// (its base moved by the season's offset), its club's team word, from last season's end
    /// when the session kept it (else a random entry order).
    fn make(
        &self,
        state: &mut LevelCupState,
        session: &LevelCupSession,
        offsets: &[i8],
    ) -> Result<(), LevelCupError> {
        let country = TeamFileNumber(self.data.country);
        let base = usize::from(self.numbering.base(country));
        let mut divisions = [NO_DIVISION; POOL_SLOTS];
        let mut words = [0u16; POOL_SLOTS];
        for (slot, (division, word)) in divisions.iter_mut().zip(&mut words).enumerate() {
            if let Some(Some(division_base)) = self.data.base.get(slot) {
                let offset = offsets
                    .get(base + slot)
                    .copied()
                    .ok_or(LevelCupError::OffsetPast(base + slot))?;
                *division = division_base.wrapping_add_signed(offset);
            }
            let slot = u16::try_from(slot).unwrap_or(u16::MAX);
            *word = self.numbering.slot_team(country, slot).swap_bytes();
        }
        let fresh = session.ranked == self.seasons;
        let made = grouped_cup_rounds(
            fresh.then_some(&session.end),
            self.mod_season(),
            self.level(),
            &divisions,
            &words,
        )?;
        state.preliminary = made.preliminary;
        // Faithful to the original in what is read: upstream copies its whole static buffer,
        // whose sides past those written are an earlier draw's, never read.
        state.sides = [0; SIDES];
        for (side, &word) in state.sides.iter_mut().zip(&made.sides) {
            *side = word;
        }
        state.generated = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{TieSide, TieWinner};

    use super::super::tests::{club, cup, data, numbering, round, tie, word};
    use super::*;
    use crate::competition::slot_cup::{ONE_MATCH_PENALTIES, SlotCup, TWO_LEGS_PENALTIES};
    use crate::competition::team_pool::TeamPools;

    /// The career club `club`, both slots free.
    fn career(club: u16) -> LevelCupCareer {
        LevelCupCareer {
            club,
            play_offs_slot_free: true,
            league_cup_slot_taken: false,
        }
    }

    /// Offsets of 0 for every club.
    fn offsets() -> Vec<i8> {
        vec![0; 2000]
    }

    #[test]
    fn a_round_come_is_decided_by_its_real_results_and_by_strength() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let session = LevelCupSession::default();
        let mut state = LevelCupState::default();
        let none = career(word(99));
        // Before round 0's week: nothing decided.
        let built = cup.step(&mut state, (&session, &offsets()), &none, 5);
        assert_eq!(built, Ok(None));
        assert_eq!((state.season, state.round), (1, 0));
        assert!(state.results.iter().all(Option::is_none));
        // Its week come (the entry before it): the real result, the outside club's loss.
        assert_eq!(
            cup.step(&mut state, (&session, &offsets()), &none, 9),
            Ok(None)
        );
        assert_eq!(state.round, 1);
        assert_eq!(state.results[0], Some(Side::Second));
        assert_eq!(state.results[3], Some(Side::First));
        assert!(state.results[1].is_some() && state.results[2].is_some());
        // Every round decided: the round past the last, once.
        assert_eq!(
            cup.step(&mut state, (&session, &offsets()), &none, 200),
            Ok(None)
        );
        assert_eq!(state.round, 4);
        assert!(state.results[..7].iter().all(Option::is_some));
        assert_ne!(state.drawn_ties[0], state.drawn_ties[1]);
        assert_eq!(state.drawn, 3);
        assert_eq!(
            cup.step(&mut state, (&session, &offsets()), &none, 201),
            Ok(None)
        );
        assert_eq!(state.round, 4);
    }

    #[test]
    fn the_career_club_s_tie_is_built_when_its_clubs_are_known() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let session = LevelCupSession::default();
        let mut state = LevelCupState::default();
        // Club 3's tie, before its week: built ahead, at its round's week.
        let built = cup.step(&mut state, (&session, &offsets()), &career(word(3)), 2);
        let Ok(Some(LevelCupBuild::Tie(record))) = built else {
            panic!("a tie built: {built:?}");
        };
        assert_eq!(
            record,
            SlotCup {
                comp_id: 201,
                team_number: 20,
                weeks: [10, 10],
                round_rules: vec![ONE_MATCH_PENALTIES],
                names: data.names.clone(),
                teams: vec![word(3).swap_bytes(), word(4).swap_bytes()],
                continental: false,
            }
        );
        assert!(state.built);
        assert_eq!((state.built_tie, state.legs), (1, 1));
        // Built: nothing more until it is decided.
        let again = cup.step(&mut state, (&session, &offsets()), &career(word(3)), 50);
        assert_eq!(again, Ok(None));
        assert_eq!(state.round, 0);
        // The slot taken: its tie decided by strength.
        let mut state = LevelCupState::default();
        let mut busy = career(word(3));
        busy.play_offs_slot_free = false;
        assert_eq!(
            cup.step(&mut state, (&session, &offsets()), &busy, 9),
            Ok(None)
        );
        assert!(state.results[1].is_some() && !state.built);
    }

    #[test]
    fn a_tie_built_late_is_played_no_earlier_than_the_next_entry() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let session = LevelCupSession::default();
        let mut state = LevelCupState::default();
        // The week come: club 5's tie built in the round, a week after the entry.
        let built = cup.step(&mut state, (&session, &offsets()), &career(word(5)), 20);
        let Ok(Some(LevelCupBuild::Tie(record))) = built else {
            panic!("a tie built: {built:?}");
        };
        assert_eq!(record.weeks, [21, 21]);
        assert_eq!(state.results[0], Some(Side::Second));
        assert!(state.results[1].is_some(), "the ties before it decided");
        assert!(state.results[2].is_none());
        // At the season's start: the round's own week.
        let mut state = LevelCupState::default();
        let built = cup.season_start(&mut state, (&session, &offsets()), &career(word(5)), 30);
        let Ok(Some(LevelCupBuild::Tie(record))) = built else {
            panic!("a tie built: {built:?}");
        };
        assert_eq!(record.weeks, [10, 10]);
    }

    #[test]
    fn a_two_legged_tie_s_second_week_follows_its_first() {
        let mut data = data();
        data.rounds[0].legs = TWO_LEGS;
        data.rounds[0].second_week = 12;
        let (numbering, pools) = (numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let session = LevelCupSession::default();
        for (week, weeks) in [(2, [10, 12]), (11, [12, 13]), (255, [0, 12])] {
            let mut state = LevelCupState::default();
            let built = cup.step(&mut state, (&session, &offsets()), &career(word(3)), week);
            let Ok(Some(LevelCupBuild::Tie(record))) = built else {
                panic!("a tie built: {built:?}");
            };
            assert_eq!(record.weeks, weeks, "week {week}");
            assert_eq!(record.round_rules, [TWO_LEGS_PENALTIES]);
        }
    }

    #[test]
    fn a_drawn_round_s_tie_is_not_built_ahead() {
        let (mut data, numbering, pools) = (data(), numbering(), TeamPools::new());
        data.ties[0].winner = Some(TieWinner::First);
        let cup = cup(&data, &numbering, &pools);
        let session = LevelCupSession::default();
        let mut state = LevelCupState::default();
        let none = career(word(99));
        assert_eq!(
            cup.step(&mut state, (&session, &offsets()), &none, 50),
            Ok(None)
        );
        assert_eq!(state.round, 2);
        let (winner_4, winner_5) = (
            cup.side(&state, 4, state.results[4].unwrap_or_default()),
            cup.side(&state, 5, state.results[5].unwrap_or_default()),
        );
        // The final's pairs are not drawn before its week: nothing built ahead. Faithful to the
        // original: its sides read the drawn ties as they are, tie 0's winner.
        assert_eq!(
            cup.step(&mut state, (&session, &offsets()), &career(winner_4), 60),
            Ok(None)
        );
        assert_eq!(cup.side(&state, 6, Side::First), word(1));
        // Its week come: drawn, then built with its host alternate.
        let built = cup.step(&mut state, (&session, &offsets()), &career(winner_5), 99);
        assert!(
            matches!(built, Ok(Some(LevelCupBuild::Tie(_)))),
            "{built:?}"
        );
        assert_eq!(state.drawn, 3);
        assert_eq!(state.weeks, [100, 104]);
    }

    #[test]
    fn a_strong_side_wins_most_ties_and_a_host_is_stronger() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let wins = (0..200u32)
            .filter(|&seed| {
                let mut rng = seed.wrapping_mul(7919);
                cup.simulate((word(1), word(8)), 1, Side::First, &mut rng) == Side::Second
            })
            .count();
        assert!(wins > 120, "{wins}");
        // Equal clubs: hosting helps.
        let hosted = (0..4000u32)
            .filter(|&seed| {
                let mut rng = seed.wrapping_mul(131);
                cup.simulate((word(5), word(5)), 1, Side::Second, &mut rng) == Side::Second
            })
            .count();
        assert!(hosted > 2000, "{hosted}");
        // Two legs: each side hosts one.
        let mut rng = 1;
        let side = cup.simulate((word(1), word(2)), 2, Side::First, &mut rng);
        assert!(matches!(side, Side::First | Side::Second));
    }

    #[test]
    fn a_level_tie_goes_to_the_strengths_share() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        // A first leg drawn (a draw below 26) and no legs: straight to the share.
        let mut rng = 0;
        let mut expected = 0;
        let sa = cup.strength(word(1));
        let sb = cup.strength(word(7));
        let draw = below_wide(&mut expected, 3 * (sa + sb));
        let side = cup.simulate((word(1), word(7)), 0, Side::First, &mut rng);
        assert_eq!(side, Side::of(draw >= 2 * sa + sb));
        assert_eq!(rng, expected);
    }

    #[test]
    fn a_host_is_listed_drawn_or_the_side_away_before() {
        let (mut data, numbering, pools) = (data(), numbering(), TeamPools::new());
        data.rounds[1].host = RoundHost::Alternate;
        let cup = cup(&data, &numbering, &pools);
        let mut state = LevelCupState::default();
        let mut rng = 5;
        let sides = (word(1), word(3));
        assert_eq!(
            cup.host_of(&state, (4, RoundHost::Listed), sides, &mut rng),
            Side::First
        );
        assert_eq!(rng, 5);
        let mut expected = rng;
        let drawn = cup.host_of(&state, (4, RoundHost::Drawn), sides, &mut rng);
        assert_eq!(drawn, Side::of(below(&mut expected, 2) != 0));
        // Tie 4: tie 0's winner (club 1, at home) against tie 1's (club 3, away): club 3 hosts.
        state.results[0] = Some(Side::First);
        state.results[1] = Some(Side::First);
        state.hosts[1] = Side::Second;
        let before = rng;
        assert_eq!(
            cup.host_of(&state, (4, RoundHost::Alternate), sides, &mut rng),
            Side::Second
        );
        state.hosts[1] = Side::First;
        state.hosts[0] = Side::Second;
        assert_eq!(
            cup.host_of(&state, (4, RoundHost::Alternate), sides, &mut rng),
            Side::First
        );
        assert_eq!(rng, before, "no draw");
        // Both home: drawn.
        state.hosts[0] = Side::First;
        let mut expected = rng;
        assert_eq!(
            cup.host_of(&state, (4, RoundHost::Alternate), sides, &mut rng),
            Side::of(below(&mut expected, 2) != 0)
        );
        assert_eq!(rng, expected);
    }

    #[test]
    fn a_round_s_seed_is_the_season_s_the_round_s_and_its_first_tie_s() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let mut state = LevelCupState::default();
        assert_eq!(cup.round_seed(1, 4), 126 * 7919 + 131 + 4);
        assert_eq!(cup.begin_round(&mut state, 1), 126 * 7919 + 131 + 4);
        assert_eq!(state.drawn, 0);
        // A drawn round: the previous round's ties shuffled, once.
        let rng = cup.begin_round(&mut state, 2);
        assert_ne!(rng, 126 * 7919 + 2 * 131 + 6);
        let drawn = state.drawn_ties;
        assert_eq!((state.drawn, drawn[2..].to_vec()), (3, vec![0, 0]));
        assert!(drawn[..2] == [4, 5] || drawn[..2] == [5, 4]);
        assert_eq!(cup.begin_round(&mut state, 2), 126 * 7919 + 2 * 131 + 6);
        assert_eq!(state.drawn_ties, drawn);
    }

    #[test]
    fn a_later_season_draws_its_first_rounds() {
        // 8 rounds of a level: the career club's first rounds drawn from its clubs.
        let mut data = data();
        data.rounds = (0..8u16)
            .map(|index| round(u8::try_from(10 + index * 10).unwrap_or(0), 1, index))
            .collect();
        data.ties = (0..8).map(|_| tie([club(1), club(2)], None)).collect();
        data.base = (0..POOL_SLOTS)
            .map(|slot| (slot < 150).then_some(5 + u8::from(slot % 2 == 1)))
            .collect();
        let (numbering, pools) = (numbering(), TeamPools::new());
        let mut cup = cup(&data, &numbering, &pools);
        cup.seasons = 1;
        let session = LevelCupSession::default();
        let mut state = LevelCupState::default();
        let none = career(word(250));
        assert_eq!(
            cup.step(&mut state, (&session, &offsets()), &none, 0),
            Ok(None)
        );
        // 150 clubs: 22 past the first round's 128, 22 preliminary ties.
        assert!(state.generated);
        assert_eq!(state.preliminary, 22);
        assert_eq!(cup.ties(&state), 22 + 127);
        assert!(state.sides[..2 * (22 + 64)].iter().all(|&side| side != 0));
        // Offsets past the season's table: refused.
        let mut state = LevelCupState::default();
        assert_eq!(
            cup.step(&mut state, (&session, &[0; 100]), &none, 0),
            Err(LevelCupError::OffsetPast(100))
        );
        // A club moved out of the level by its offset.
        let mut moved = offsets();
        moved[..100].fill(-3);
        let mut state = LevelCupState::default();
        assert_eq!(cup.step(&mut state, (&session, &moved), &none, 0), Ok(None));
        assert_eq!(state.preliminary, 0);
    }

    #[test]
    fn the_round_of_64_goes_to_the_league_cup_s_slot() {
        let mut data = data();
        data.rounds = vec![round(10, 32, 0), round(20, 16, 32), round(30, 8, 48)];
        data.rounds[0].host = RoundHost::Drawn;
        data.ties = (0..32u8)
            .map(|at| tie([club(2 * at + 1), club(2 * at + 2)], None))
            .chain((0..24u8).map(|at| {
                tie(
                    [TieSide::WinnerOf(2 * at), TieSide::WinnerOf(2 * at + 1)],
                    None,
                )
            }))
            .collect();
        let (numbering, pools) = (numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let session = LevelCupSession::default();
        let mut state = LevelCupState::default();
        let built = cup.step(&mut state, (&session, &offsets()), &career(word(9)), 0);
        let Ok(Some(LevelCupBuild::RoundOf64(record))) = built else {
            panic!("the round of 64 built: {built:?}");
        };
        assert_eq!((state.slot2, state.round), (1, 0));
        assert_eq!(record.comp_id, 202);
        assert_eq!(record.weeks, [10, 30]);
        assert_eq!(record.round_rules, [ONE_MATCH_PENALTIES; 3]);
        assert_eq!(record.teams.len(), 64);
        let (home, away) = match state.hosts[4] {
            Side::First => (word(9), word(10)),
            Side::Second => (word(10), word(9)),
        };
        assert_eq!(record.teams[8..10], [home.swap_bytes(), away.swap_bytes()]);
        // In the slot: the cup is the game's.
        assert_eq!(
            cup.step(&mut state, (&session, &offsets()), &career(word(9)), 50),
            Ok(None)
        );
        // The slot taken: its ties as any other's.
        let mut state = LevelCupState::default();
        let mut taken = career(word(9));
        taken.league_cup_slot_taken = true;
        let built = cup.step(&mut state, (&session, &offsets()), &taken, 0);
        assert!(
            matches!(built, Ok(Some(LevelCupBuild::Tie(_)))),
            "{built:?}"
        );
        // A club not known: none, its hosts drawn.
        let mut state = LevelCupState::default();
        let mut unknown = data.clone();
        unknown.ties[31].sides[1] = TieSide::Outside;
        let cup = LevelCup {
            data: &unknown,
            ..cup
        };
        let built = cup.step(&mut state, (&session, &offsets()), &career(word(9)), 0);
        assert!(
            matches!(built, Ok(Some(LevelCupBuild::Tie(_)))),
            "{built:?}"
        );
        assert_eq!(state.slot2, 0);
    }
}
