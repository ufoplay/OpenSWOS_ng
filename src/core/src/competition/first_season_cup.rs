//! A world's cup of its first season (upstream src/ic2026.c: World 2026-27's 2026 FIFA
//! Intercontinental Cup). Its rounds still to play after a career's start, in turn: each a tie of
//! a listed club against another or against the previous round's winner. The career club's own
//! tie is played in the play-offs' slot (as a Super Cup's); the others are decided by the clubs'
//! strengths. The career club's results are lines of the season's record, frozen (the career
//! keeps them, `career::season_extra`).

use openswos_rng::Rng;
use openswos_world_rules_resource::{Club, FirstSeasonCup as FirstSeasonCupData};

use crate::competition::slot_cup::{SlotCup, SlotTie};

/// The rounds a first season's cup plays at most (`Ic2026State`'s three winners, the save's).
pub const ROUNDS: usize = 3;

/// The tie's round rule: one match, extra time, then penalties (`0x14`).
const ONE_MATCH_EXTRA_TIME: u8 = 0x14;

/// The career club's line's result code for a round won (upstream `decided`'s 1).
const WON: i8 = 1;

/// The career club's line's result code for a round lost (upstream `decided`'s -100).
const LOST: i8 = -100;

/// The draw deciding a tie by strength: `Rand`'s 0 to 255 times the two strengths, shifted down
/// by 8 bits, against the first's.
const DRAW_SHIFT: u32 = 8;

/// The country before the record's name: none (`teamNumber` -1).
const NO_COUNTRY: i8 = -1;

/// The cup's state, the career's (`Ic2026State`, `g_ic2026`; the save's `ic2026`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct FirstSeasonCupState {
    /// The next round to decide; past the rounds, done (`stage`).
    pub stage: u8,
    /// The career club's tie is built in the play-offs' slot (`built`).
    pub built: bool,
    /// The career club's lines of the rounds before the season are written (`linesDone`).
    pub lines_done: bool,
    /// Running: the world's first season is under way (`season`).
    pub running: bool,
    /// The built tie's clubs, `{file, ordinal}` words, the file high (`teamA`, `teamB`).
    pub teams: [u16; 2],
    /// Each round's winner, 0 none (`winner`).
    pub winners: [u16; ROUNDS],
    /// The built tie's week: its round's, or the week after the day just played (`week`).
    pub week: u8,
}

/// What a step reads of the career.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirstSeasonCareer {
    /// The cup plays: a club's career, not a national team's, in the world's first season
    /// (upstream `on`).
    pub plays: bool,
    /// The career club's team word (`_selTeamNumber`).
    pub club: u16,
    /// The play-offs' slot is free for its tie (`slot4_free`: empty, the cup's own, or another
    /// contest's tie decided and giving way).
    pub slot_free: bool,
}

/// A line of the season's record the career keeps, frozen (`SeasonExtra_Freeze`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResultLine {
    /// The contest's name.
    pub name: String,
    /// The result's code, as the record's lines'.
    pub code: i8,
}

/// A world's first season's cup, on its data.
#[derive(Debug, Clone, Copy)]
pub struct FirstSeasonCup<'a> {
    /// The world's cup.
    pub data: &'a FirstSeasonCupData,
}

/// A club's team word (the file high).
fn word(club: Club) -> u16 {
    u16::from_be_bytes([club.file, club.ordinal])
}

impl FirstSeasonCup<'_> {
    /// A club's strength for a tie decided by strength (upstream `strength`).
    fn strength(&self, team: u16) -> u32 {
        let strength = self
            .data
            .strengths
            .iter()
            .find(|listed| word(listed.club) == team)
            .map_or(self.data.other_strength, |listed| listed.strength);
        u32::from(strength)
    }

    /// Round `round`'s two clubs: its listed first, else the previous round's winner, and its
    /// second (upstream `pair`).
    fn pair(&self, state: &FirstSeasonCupState, round: usize) -> (u16, u16) {
        let listed = &self.data.rounds[round];
        let first = listed.first.map_or_else(
            || {
                round
                    .checked_sub(1)
                    .and_then(|previous| state.winners.get(previous))
                    .copied()
                    .unwrap_or(0)
            },
            word,
        );
        (first, word(listed.second))
    }

    /// The slot's record of the built tie (upstream `make_record`): one match at its week.
    #[must_use]
    pub fn record(&self, state: &FirstSeasonCupState) -> SlotCup {
        SlotCup {
            comp_id: self.data.comp_id,
            team_number: NO_COUNTRY,
            weeks: [state.week; 2],
            round_rules: vec![ONE_MATCH_EXTRA_TIME],
            names: self.data.names.clone(),
            teams: state.teams.to_vec(),
            continental: self.data.continental,
        }
    }

    /// The calendar at week `week` (`Ic2026_Step`): while the cup plays and its tie is not
    /// waiting, the career club's lines of the rounds before the season (once), then each round
    /// due by next week: the career club's tie built in the play-offs' slot when the slot is free
    /// (else it waits), another tie decided by the clubs' strengths (a draw of `rng`'s first
    /// generator). The tie built for the slot, the lines for the season's record in `lines`.
    pub fn step(
        &self,
        state: &mut FirstSeasonCupState,
        career: &FirstSeasonCareer,
        week: u16,
        (rng, lines): (&mut Rng, &mut Vec<ResultLine>),
    ) -> Option<SlotCup> {
        if !career.plays || state.built {
            return None;
        }
        state.running = true;
        self.lines_before(state, career.club, lines);
        while let Some(listed) = self.data.rounds.get(usize::from(state.stage)) {
            if u32::from(week) + 1 < u32::from(listed.week) {
                break;
            }
            let round = usize::from(state.stage);
            let (a, b) = self.pair(state, round);
            if career.club == a || career.club == b {
                return career
                    .slot_free
                    .then(|| self.build(state, round, (a, b), week.wrapping_add(1)));
            }
            let (strength_a, strength_b) = (self.strength(a), self.strength(b));
            let draw = u32::from(rng.rand()).wrapping_mul(strength_a.wrapping_add(strength_b))
                >> DRAW_SHIFT;
            let winner = if draw < strength_a { a } else { b };
            self.decided(state, round, (a, b, winner), career.club, lines);
        }
        None
    }

    /// The career club's lines of the rounds played before the season, once (upstream
    /// `lines_before`): its own, the first listed.
    fn lines_before(
        &self,
        state: &mut FirstSeasonCupState,
        club: u16,
        lines: &mut Vec<ResultLine>,
    ) {
        if state.lines_done {
            return;
        }
        state.lines_done = true;
        if let Some(before) = self
            .data
            .before
            .iter()
            .find(|before| word(before.club) == club)
        {
            lines.push(ResultLine {
                name: before.line.clone(),
                code: before.code,
            });
        }
    }

    /// The career club's tie of round `round` built (upstream `build`): its week the round's,
    /// but never before `floor`, the week after the day just played.
    fn build(
        &self,
        state: &mut FirstSeasonCupState,
        round: usize,
        (a, b): (u16, u16),
        floor: u16,
    ) -> SlotCup {
        state.teams = [a, b];
        state.built = true;
        let week = self.data.rounds[round].week;
        // Faithful to the original: the floor is cut to its low byte.
        let [floor_low, _] = floor.to_le_bytes();
        state.week = if u16::from(week) >= floor {
            week
        } else {
            floor_low
        };
        self.record(state)
    }

    /// Round `round` decided (upstream `decided`): its winner, the next round's turn, the career
    /// club's line when it played. A round past the cup's (a save's) keeps no winner nor line.
    fn decided(
        &self,
        state: &mut FirstSeasonCupState,
        round: usize,
        (a, b, winner): (u16, u16, u16),
        club: u16,
        lines: &mut Vec<ResultLine>,
    ) {
        if let Some(kept) = state.winners.get_mut(round) {
            *kept = winner;
        }
        state.stage = u8::try_from(round + 1).unwrap_or(u8::MAX);
        if club != a && club != b {
            return;
        }
        if let Some(listed) = self.data.rounds.get(round) {
            lines.push(ResultLine {
                name: listed.line.clone(),
                code: if winner == club { WON } else { LOST },
            });
        }
    }

    /// The career club's tie decided (`Ic2026_TieDecided`): `team1` against `team2` in contest
    /// `comp_id`, the second winning or not; nothing unless it is the cup's built tie.
    pub fn tie_decided(
        &self,
        state: &mut FirstSeasonCupState,
        comp_id: u8,
        (team1, team2, second_won): (u16, u16, bool),
        club: u16,
        lines: &mut Vec<ResultLine>,
    ) {
        let [a, b] = state.teams;
        if !state.built
            || comp_id != self.data.comp_id
            || !((team1 == a && team2 == b) || (team1 == b && team2 == a))
        {
            return;
        }
        state.built = false;
        let winner = if second_won { team2 } else { team1 };
        self.decided(state, usize::from(state.stage), (a, b, winner), club, lines);
    }

    /// The built tie a loaded career's play-offs' slot holds back (`Ic2026_RestoreSlot`): the
    /// tie under way, none.
    #[must_use]
    pub fn restore_slot(&self, state: &FirstSeasonCupState) -> Option<SlotCup> {
        (state.built && usize::from(state.stage) < self.data.rounds.len())
            .then(|| self.record(state))
    }

    /// The name's index of contest `comp_id`'s round (`Ic2026_RoundStringIndex`): the round to
    /// decide's, the last once done; none for another contest.
    #[must_use]
    pub fn round_name_index(&self, state: &FirstSeasonCupState, comp_id: u8) -> Option<u8> {
        if comp_id != self.data.comp_id {
            return None;
        }
        let last = self.data.rounds.len().checked_sub(1)?;
        self.data
            .rounds
            .get(usize::from(state.stage).min(last))
            .map(|listed| listed.round_name)
    }

    /// The cup's winner, the next holder: its last round's (`Ic2026_Winner`), none undecided.
    #[must_use]
    pub fn winner(&self, state: &FirstSeasonCupState) -> Option<u16> {
        let last = self.data.rounds.len().checked_sub(1)?;
        state
            .winners
            .get(last)
            .copied()
            .filter(|&winner| winner != 0)
    }
}

impl FirstSeasonCupState {
    /// The career club's tie in the play-offs' slot (`Ic2026_InSlot4`), when the slot holds the
    /// cup's record (`holds_record`).
    #[must_use]
    pub fn slot_tie(&self, holds_record: bool) -> Option<SlotTie> {
        SlotTie::of(holds_record, self.built)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use openswos_rng::Generator;
    use openswos_world_rules_resource::{BeforeLine, ClubStrength, FirstSeasonRound};

    use super::*;

    /// The cup's competition id in the tests.
    pub(crate) const COMP_ID: u8 = 250;

    /// A club of the tests: file 40, its ordinal.
    pub(crate) fn club(ordinal: u8) -> Club {
        Club { file: 40, ordinal }
    }

    /// A round of the tests.
    fn round(week: u8, round_name: u8, first: Option<Club>, second: Club) -> FirstSeasonRound {
        FirstSeasonRound {
            week,
            round_name,
            line: format!("ROUND {round_name}"),
            first,
            second,
        }
    }

    /// The tests' cup: clubs 1 v 2 at week 10, the winner v 3 at 11, the winner v 4 at 12.
    pub(crate) fn data() -> FirstSeasonCupData {
        FirstSeasonCupData {
            comp_id: COMP_ID,
            names: ["LONG CUP".to_owned(), "CUP".to_owned()],
            rounds: vec![
                round(10, 25, Some(club(1)), club(2)),
                round(11, 26, None, club(3)),
                round(12, 8, None, club(4)),
            ],
            strengths: vec![
                ClubStrength {
                    club: club(1),
                    strength: 200,
                },
                ClubStrength {
                    club: club(2),
                    strength: 0,
                },
            ],
            other_strength: 70,
            continental: true,
            before: vec![BeforeLine {
                club: club(9),
                line: "BEFORE".to_owned(),
                code: -111,
            }],
        }
    }

    /// A career of club `ordinal`, the slot free.
    fn career(ordinal: u8) -> FirstSeasonCareer {
        FirstSeasonCareer {
            plays: true,
            club: word(club(ordinal)),
            slot_free: true,
        }
    }

    #[test]
    fn rounds_not_the_career_club_s_are_decided_by_strength() {
        let data = data();
        let cup = FirstSeasonCup { data: &data };
        let mut state = FirstSeasonCupState::default();
        let mut rng = Rng::default();
        let mut lines = Vec::new();
        assert_eq!(
            cup.step(&mut state, &career(9), 8, (&mut rng, &mut lines)),
            None
        );
        assert_eq!(state.stage, 0, "not due before the week before");
        assert!(state.running && state.lines_done);
        assert_eq!(
            lines,
            [ResultLine {
                name: "BEFORE".to_owned(),
                code: -111
            }]
        );
        assert_eq!(
            cup.step(&mut state, &career(9), 9, (&mut rng, &mut lines)),
            None
        );
        assert_eq!(state.winners[0], word(club(1)), "200 against 0 always wins");
        assert_eq!(state.stage, 1);
        assert_eq!(lines.len(), 1, "the lines before once");
        assert_eq!(
            cup.step(&mut state, &career(9), 20, (&mut rng, &mut lines)),
            None
        );
        assert_eq!(state.stage, 3);
        assert!(cup.winner(&state).is_some());
        assert_eq!(cup.round_name_index(&state, COMP_ID), Some(8));
        assert_eq!(cup.round_name_index(&state, COMP_ID + 1), None);
    }

    #[test]
    fn a_strength_draw_is_rand_s_over_the_two() {
        let data = data();
        let cup = FirstSeasonCup { data: &data };
        let mut state = FirstSeasonCupState {
            stage: 1,
            winners: [word(club(5)), 0, 0],
            ..FirstSeasonCupState::default()
        };
        let generator = Generator {
            seed: 3,
            xor_index: 7,
            xor_key: 0x5A,
        };
        let mut rng = Rng::default();
        rng.primary = generator;
        let mut expected = generator;
        let draw = (u32::from(expected.next_value()) * (70 + 70)) >> DRAW_SHIFT;
        cup.step(&mut state, &career(9), 10, (&mut rng, &mut Vec::new()));
        let winner = if draw < 70 { club(5) } else { club(3) };
        assert_eq!(state.winners[1], word(winner));
        assert_eq!(state.stage, 2);
    }

    #[test]
    fn a_draw_of_the_first_s_strength_is_the_second_s() {
        let data = data();
        let cup = FirstSeasonCup { data: &data };
        // Rand's 128 of two strengths of 70: 128 * 140 >> 8 is 70, not below the first's.
        let generator = (0..=u8::MAX)
            .map(|seed| Generator {
                seed,
                xor_index: 0,
                xor_key: 0,
            })
            .find(|&generator| {
                let mut drawn = generator;
                drawn.next_value() == 128
            })
            .expect("a counter drawing 128");
        let mut state = FirstSeasonCupState {
            stage: 1,
            winners: [word(club(5)), 0, 0],
            ..FirstSeasonCupState::default()
        };
        let mut rng = Rng::default();
        rng.primary = generator;
        cup.step(&mut state, &career(9), 10, (&mut rng, &mut Vec::new()));
        assert_eq!(state.winners[1], word(club(3)));
    }

    #[test]
    fn the_career_club_s_tie_is_built_when_the_slot_is_free() {
        let data = data();
        let cup = FirstSeasonCup { data: &data };
        let mut state = FirstSeasonCupState::default();
        let mut rng = Rng::default();
        let mut lines = Vec::new();
        let mut waiting = career(2);
        waiting.slot_free = false;
        assert_eq!(
            cup.step(&mut state, &waiting, 9, (&mut rng, &mut lines)),
            None
        );
        assert!(!state.built, "waiting for the slot");
        let built = cup.step(&mut state, &career(2), 9, (&mut rng, &mut lines));
        let [a, b] = [word(club(1)), word(club(2))];
        assert_eq!(
            built,
            Some(SlotCup {
                comp_id: COMP_ID,
                team_number: NO_COUNTRY,
                weeks: [10, 10],
                round_rules: vec![ONE_MATCH_EXTRA_TIME],
                names: data.names.clone(),
                teams: vec![a, b],
                continental: true,
            })
        );
        assert_eq!(state.slot_tie(true), Some(SlotTie::Live));
        assert_eq!(
            cup.step(&mut state, &career(2), 30, (&mut rng, &mut lines)),
            None
        );
        assert_eq!(cup.restore_slot(&state), built);
        cup.tie_decided(&mut state, COMP_ID + 1, (a, b, true), b, &mut lines);
        assert!(state.built, "another contest's");
        cup.tie_decided(&mut state, COMP_ID, (b, a, false), b, &mut lines);
        assert!(!state.built);
        assert_eq!(state.slot_tie(true), Some(SlotTie::Decided));
        assert_eq!(state.slot_tie(false), None);
        assert_eq!(cup.restore_slot(&state), None);
        assert_eq!(state.winners[0], b);
        assert_eq!(
            lines,
            [ResultLine {
                name: "ROUND 25".to_owned(),
                code: WON
            }]
        );
    }

    #[test]
    fn a_late_tie_is_played_the_week_after_the_day() {
        let data = data();
        let cup = FirstSeasonCup { data: &data };
        let mut state = FirstSeasonCupState::default();
        let built = cup.step(
            &mut state,
            &career(1),
            300,
            (&mut Rng::default(), &mut Vec::new()),
        );
        assert_eq!(
            built.map(|record| record.weeks),
            Some([45, 45]),
            "301's low byte"
        );
    }

    #[test]
    fn a_cup_not_played_does_nothing() {
        let data = data();
        let cup = FirstSeasonCup { data: &data };
        let mut state = FirstSeasonCupState::default();
        let mut off = career(9);
        off.plays = false;
        let mut lines = Vec::new();
        assert_eq!(
            cup.step(&mut state, &off, 50, (&mut Rng::default(), &mut lines)),
            None
        );
        assert_eq!(state, FirstSeasonCupState::default());
        assert!(lines.is_empty());
        assert_eq!(cup.winner(&state), None);
        assert_eq!(cup.round_name_index(&state, COMP_ID), Some(25));
    }
}
