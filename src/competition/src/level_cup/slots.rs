//! The cup's contests in the career's slots and what the career asks of it (upstream
//! `make_record`, `make_cup64`, `CupD_ArrangeNextRound`, `CupD_TieDecided`, `CupD_DecidedWeek`,
//! `CupD_InSlot4`, `CupD_RestoreSlot`, `CupD_RoundStringIndex`, `CupD_Member`,
//! `CupD_KeepPlace`, `CupD_NoteArrival`).

use openswos_common::{TeamFileNumber, TeamId};

use super::step::{ROUND_OF_64, SLOT_ROUNDS};
use super::{LevelCup, LevelCupSession, LevelCupState, Side, known, team_of};
use crate::codes::TWO_LEGS;
use crate::round_rules::{ONE_MATCH_PENALTIES, TWO_LEGS_PENALTIES};
use crate::rules_library::GroupedCupEnd;
use crate::slot_cup::{SlotCup, SlotTie};

/// A round's name's index in the cup rounds' names by its ties (`_cupRoundStringTable`): the
/// final, a semi-final, a quarter-final, the rounds of 16, 32 and 64.
const ROUND_NAMES: [(usize, u8); 6] = [(1, 8), (2, 7), (4, 6), (8, 12), (16, 13), (32, 14)];

/// The preliminary round's name's index (see [`ROUND_NAMES`]).
const PRELIMINARY_NAME: u8 = 15;

/// Another round's: the first round (see [`ROUND_NAMES`]).
const FIRST_ROUND_NAME: u8 = 0;

/// The clubs of the league cup's slot's list a club's place is looked for in.
const SLOT_CLUBS: usize = 2 * ROUND_OF_64;

/// Which of the career club's decided ties of the play-offs' slot count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TieWeek {
    /// Only while the cup has not gone on in the league cup's slot (upstream `cup64` 0).
    BeforeCupOf64,
    /// Also once it has: the tie's game is still in the season's list (`cup64` 1).
    Ever,
}

/// The contests a loaded career's slots hold back (upstream `CupD_RestoreSlot`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelCupRestore {
    /// The rest of the cup in the league cup's slot, none.
    pub league_cup: Option<SlotCup>,
    /// The career club's tie in the play-offs' slot, none.
    pub play_offs: Option<SlotCup>,
}

impl LevelCupState {
    /// The career club's tie in the play-offs' slot (`CupD_InSlot4`), when the slot holds its
    /// record (`holds_record`), else none (0).
    #[must_use]
    pub fn slot_tie(&self, holds_record: bool) -> Option<SlotTie> {
        SlotTie::of(holds_record, self.built)
    }
}

impl LevelCup<'_> {
    /// The league cup's slot's record from round `round` (`make_cup64`): its 64 clubs, each tie's
    /// host first; its rounds' rules (6 at most), the weeks from the round's first to the
    /// final's; none when a club is outside the files or not known.
    #[must_use]
    pub fn round_of_64_record(&self, state: &LevelCupState, round: usize) -> Option<SlotCup> {
        let first = self.first_of(state, round);
        let mut teams = Vec::with_capacity(SLOT_CLUBS);
        for tie in first..first + ROUND_OF_64 {
            let (a, b) = self.sides(state, tie);
            if !known(a) || !known(b) {
                return None;
            }
            let (home, away) = match state.hosts.get(tie)? {
                Side::First => (a, b),
                Side::Second => (b, a),
            };
            teams.extend([home.swap_bytes(), away.swap_bytes()]);
        }
        let last = self.data.rounds.last()?;
        let end = if last.legs == TWO_LEGS {
            last.second_week
        } else {
            last.week
        };
        let round_rules = self.data.rounds[round..]
            .iter()
            .take(SLOT_ROUNDS)
            .map(|data| round_rule(data.legs))
            .collect();
        Some(SlotCup {
            comp_id: self.data.round_of_64_comp_id,
            team_number: self.data.country.cast_signed(),
            weeks: [self.data.rounds[round].week, end],
            round_rules,
            names: self.data.names.clone(),
            teams,
            continental: false,
        })
    }

    /// The career club's tie's record (`make_record`): one tie, its weeks, its legs; level, to
    /// penalties.
    #[must_use]
    pub fn tie_record(&self, state: &LevelCupState) -> SlotCup {
        let end = if state.legs == TWO_LEGS {
            state.weeks[1]
        } else {
            state.weeks[0]
        };
        SlotCup {
            comp_id: self.data.tie_comp_id,
            team_number: self.data.country.cast_signed(),
            weeks: [state.weeks[0], end],
            round_rules: vec![round_rule(state.legs)],
            names: self.data.names.clone(),
            teams: state.teams.to_vec(),
            continental: false,
        }
    }

    /// Whether the contest under way (`comp_id`) is the rest of the cup in the league cup's
    /// slot (`ours64`).
    fn ours_64(&self, state: &LevelCupState, comp_id: u8) -> bool {
        state.slot2 != 0 && comp_id == self.data.round_of_64_comp_id
    }

    /// The league cup's slot's next round laid out by the table, right after the engine drew it
    /// (`CupD_ArrangeNextRound`): for the contest under way `comp_id`, its round under way
    /// `current`, the round after it; its hosts drawn, each tie's clubs' places in the slot's list
    /// (`teams`, `{file, ordinal}` words) written into `pairings`, the host first. Nothing for
    /// another contest or past the final; a club not in the list leaves its place as it was.
    pub fn arrange_next_round(
        &self,
        state: &mut LevelCupState,
        (comp_id, current): (u8, u16),
        teams: &[u16],
        pairings: &mut [u8],
    ) {
        if !self.ours_64(state, comp_id) {
            return;
        }
        let round = usize::from(state.slot2) - 1 + usize::from(current) + 1;
        if round >= self.rounds() {
            return;
        }
        let Ok(mark) = u8::try_from(round) else {
            return;
        };
        state.round = mark;
        let mut rng = self.begin_round(state, round);
        let host = self.data.rounds[round].host;
        let first = self.first_of(state, round);
        for at in 0..self.ties_of(state, round) {
            let tie = first + at;
            let sides = self.sides(state, tie);
            let hosted_by = self.host_of(state, (tie, host), sides, &mut rng);
            state.hosts[tie] = hosted_by;
            let (home, away) = match hosted_by {
                Side::First => sides,
                Side::Second => (sides.1, sides.0),
            };
            for (side, word) in [home, away].into_iter().enumerate() {
                let found = teams
                    .iter()
                    .take(SLOT_CLUBS)
                    .position(|&team| team == word.swap_bytes());
                if let (Some(place), Some(pairing)) = (found, pairings.get_mut(2 * at + side)) {
                    [*pairing, ..] = place.to_le_bytes();
                }
            }
        }
    }

    /// A tie decided in the contest under way `comp_id`, between `team1` and `team2`
    /// (`{file, ordinal}` words), the second the winner or not (`CupD_TieDecided`): in the league
    /// cup's slot, the table's tie of these two clubs in its round (the final's: the cup over);
    /// the career club's tie in the play-offs' slot, its result.
    pub fn tie_decided(
        &self,
        state: &mut LevelCupState,
        comp_id: u8,
        (team1, team2, second_won): (u16, u16, bool),
    ) {
        if self.ours_64(state, comp_id) && usize::from(state.round) < self.rounds() {
            let round = usize::from(state.round);
            let (first, count) = (self.first_of(state, round), self.ties_of(state, round));
            let (word1, word2) = (team1.swap_bytes(), team2.swap_bytes());
            for tie in first..first + count {
                let (a, b) = self.sides(state, tie);
                if (a == word1 && b == word2) || (a == word2 && b == word1) {
                    let winner = if second_won { word2 } else { word1 };
                    state.results[tie] = Some(Side::of(winner != a));
                    break;
                }
            }
            if round == self.rounds() - 1 && state.results[first].is_some() {
                state.round = u8::try_from(self.rounds()).unwrap_or(u8::MAX);
            }
            return;
        }
        let [home, away] = state.teams;
        let ours = (team1 == home && team2 == away) || (team1 == away && team2 == home);
        if !state.built || comp_id != self.data.tie_comp_id || !ours {
            return;
        }
        let winner = if second_won { team2 } else { team1 };
        let tie = usize::from(state.built_tie);
        let first = self.side(state, tie, Side::First);
        state.results[tie] = Some(Side::of(first != winner.swap_bytes()));
        state.built = false;
    }

    /// The week of the career club's tie decided this season, its record still in the
    /// play-offs' slot (`CupD_DecidedWeek`), none (a week of 0 none as upstream's).
    #[must_use]
    pub fn decided_week(&self, state: &LevelCupState) -> Option<u8> {
        self.tie_week(state, TieWeek::BeforeCupOf64)
    }

    /// The week of the career club's last tie of the play-offs' slot decided this season
    /// (upstream `decided_week`), none: before the cup went on in the league cup's slot, or
    /// (`TieWeek::Ever`) after it too.
    fn tie_week(&self, state: &LevelCupState, when: TieWeek) -> Option<u8> {
        let [home, away] = state.teams;
        if state.built
            || (state.slot2 != 0 && when == TieWeek::BeforeCupOf64)
            || home == 0
            || away == 0
            || state.season != self.this_season()
        {
            return None;
        }
        let week = if state.legs == TWO_LEGS {
            state.weeks[1]
        } else {
            state.weeks[0]
        };
        (week != 0).then_some(week)
    }

    /// The contests a loaded career's slots hold back (upstream `CupD_RestoreSlot`): the rest of
    /// the cup in the league cup's slot when it plays there; the career club's tie in the
    /// play-offs' slot when it is under way, or decided this season (before the cup went on in
    /// the league cup's slot or after) with the slot free
    /// (`play_offs_slot_taken` false: no world play-off took it) and its game in the season's
    /// list (`tie_in_calendar`).
    #[must_use]
    pub fn restore_slots(
        &self,
        state: &LevelCupState,
        play_offs_slot_taken: bool,
        tie_in_calendar: bool,
    ) -> LevelCupRestore {
        let league_cup = (state.slot2 != 0)
            .then(|| self.round_of_64_record(state, usize::from(state.slot2) - 1))
            .flatten();
        // Also once the cup has gone on in the league cup's slot: the tie before it is still
        // in the season's list.
        let decided = !play_offs_slot_taken
            && self.tie_week(state, TieWeek::Ever).is_some()
            && tie_in_calendar;
        let play_offs = (state.built || decided).then(|| self.tie_record(state));
        LevelCupRestore {
            league_cup,
            play_offs,
        }
    }

    /// A round's name's index in the cup rounds' names for the contest `comp_id`'s round
    /// `round` (`CupD_RoundStringIndex`): by the ties of the round under way (the league cup's
    /// slot's: its round `round`); none for another contest.
    #[must_use]
    pub fn round_name_index(&self, state: &LevelCupState, comp_id: u8, round: u16) -> Option<u8> {
        if comp_id != self.data.tie_comp_id && comp_id != self.data.round_of_64_comp_id {
            return None;
        }
        let last = self.rounds().checked_sub(1)?;
        let mut at = usize::from(state.round).min(last);
        if comp_id == self.data.round_of_64_comp_id && state.slot2 != 0 {
            at = (usize::from(state.slot2) - 1 + usize::from(round)).min(last);
        }
        let ties = self.ties_of(state, at);
        let other = if at == 0 {
            PRELIMINARY_NAME
        } else {
            FIRST_ROUND_NAME
        };
        Some(
            ROUND_NAMES
                .iter()
                .find(|&&(count, _)| count == ties)
                .map_or(other, |&(_, name)| name),
        )
    }

    /// Whether club `team` plays the cup's level this season (`CupD_Member`): a club of the cup's
    /// country whose slot's division (its base moved by the season's offset, `offsets`: none
    /// past them) is the level's.
    #[must_use]
    pub fn member(&self, team: TeamId, offsets: &[i8]) -> bool {
        let country = TeamFileNumber(self.data.country);
        if self.numbering.file_country(team.file) != country {
            return false;
        }
        let slot = self.numbering.slot(team);
        let Some(&Some(base)) = self.data.base.get(usize::from(slot)) else {
            return false;
        };
        let global = self.numbering.base(country).wrapping_add(slot);
        let Some(&offset) = offsets.get(usize::from(global)) else {
            return false;
        };
        let division = i32::from(base) + i32::from(offset);
        let first = i32::from(self.data.first_division);
        division >= first && division < first + i32::from(self.data.groups)
    }

    /// A club's final place kept at the season's end (`CupD_KeepPlace`): a club `team`
    /// (`{file, ordinal}` word) of the cup's country `country`, its division `division`, its
    /// place `place` (0 the top) of `clubs`; the session's end started again for a new season.
    pub fn keep_place(
        &self,
        session: &mut LevelCupSession,
        (country, division): (u8, u16),
        team: u16,
        (place, clubs): (i32, i32),
    ) {
        let team = team_of(team.swap_bytes());
        if country != self.data.country || self.numbering.file_country(team.file).0 != country {
            return;
        }
        if session.ranked != self.this_season() {
            session.end = GroupedCupEnd::default();
            session.ranked = self.this_season();
        }
        let slot = self.numbering.slot(team);
        session
            .end
            .keep_place(self.level(), division, slot, place, clubs);
    }

    /// A slot `slot` of country `country` that took a pool club's identity at the season's end
    /// (`CupD_NoteArrival`): a new arrival next season, once this season's places are kept.
    pub fn note_arrival(&self, session: &mut LevelCupSession, country: u8, slot: u16) {
        if country == self.data.country && session.ranked == self.this_season() {
            session.end.note_arrival(slot);
        }
    }
}

/// A round's rule by its legs.
fn round_rule(legs: u8) -> u8 {
    if legs == TWO_LEGS {
        TWO_LEGS_PENALTIES
    } else {
        ONE_MATCH_PENALTIES
    }
}

#[cfg(test)]
mod tests {
    use openswos_common::TeamOrdinal;
    use openswos_world_rules_resource::TieSide;

    use super::super::tests::{COUNTRY, club, cup, data, numbering, round, tie, word};
    use super::*;
    use crate::team_pool::TeamPools;

    /// A cup of 64 clubs from its round of 64: then 16 ties, 8, 4, 2 and the final.
    fn cup_64() -> openswos_world_rules_resource::LevelCup {
        let mut data = data();
        let counts = [32u8, 16, 8, 4, 2, 1];
        let mut first = 0u16;
        data.rounds = counts
            .iter()
            .enumerate()
            .map(|(index, &count)| {
                let week = u8::try_from(10 + 10 * index).unwrap_or(u8::MAX);
                let made = round(week, count, first);
                first += u16::from(count);
                made
            })
            .collect();
        data.rounds[5].legs = TWO_LEGS;
        data.rounds[5].second_week = 70;
        data.ties = (0..32u8)
            .map(|at| tie([club(2 * at + 1), club(2 * at + 2)], None))
            .chain((0..31u8).map(|at| {
                tie(
                    [TieSide::WinnerOf(2 * at), TieSide::WinnerOf(2 * at + 1)],
                    None,
                )
            }))
            .collect();
        data
    }

    #[test]
    fn the_rest_of_the_cup_is_the_slot_s_knockout() {
        let (data, numbering, pools) = (cup_64(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let mut state = LevelCupState::default();
        state.hosts[1] = Side::Second;
        let record = cup.round_of_64_record(&state, 0).expect("a record");
        assert_eq!(record.weeks, [10, 70]);
        assert_eq!(
            record.round_rules,
            [
                ONE_MATCH_PENALTIES,
                ONE_MATCH_PENALTIES,
                ONE_MATCH_PENALTIES,
                ONE_MATCH_PENALTIES,
                ONE_MATCH_PENALTIES,
                TWO_LEGS_PENALTIES
            ]
        );
        assert_eq!(
            record.teams[..4],
            [
                word(1).swap_bytes(),
                word(2).swap_bytes(),
                word(4).swap_bytes(),
                word(3).swap_bytes()
            ]
        );
        assert_eq!(record.team_number, 20);
        // A side not known: none.
        assert_eq!(cup.round_of_64_record(&state, 1), None);
    }

    #[test]
    fn a_tie_s_record_is_its_weeks_and_its_legs() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let mut state = LevelCupState {
            weeks: [20, 24],
            legs: 1,
            teams: [0x1401, 0x1402],
            ..LevelCupState::default()
        };
        let record = cup.tie_record(&state);
        assert_eq!((record.weeks, record.comp_id), ([20, 20], 201));
        assert_eq!(record.teams, [0x1401, 0x1402]);
        state.legs = TWO_LEGS;
        assert_eq!(cup.tie_record(&state).weeks, [20, 24]);
        assert_eq!(cup.tie_record(&state).round_rules, [TWO_LEGS_PENALTIES]);
    }

    #[test]
    fn the_next_round_is_laid_out_by_the_table() {
        let (data, numbering, pools) = (cup_64(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let mut state = LevelCupState {
            slot2: 1,
            ..LevelCupState::default()
        };
        for (at, result) in state.results.iter_mut().enumerate().take(32) {
            *result = Some(Side::of(at % 2 == 1));
        }
        // The list: clubs 1 to 64 in turn.
        let teams: Vec<u16> = (1..=64u8)
            .map(|ordinal| word(ordinal).swap_bytes())
            .collect();
        let mut pairings = vec![0xEE; 64];
        cup.arrange_next_round(&mut state, (202, 0), &teams, &mut pairings);
        assert_eq!(state.round, 1);
        // Tie 32: tie 0's winner (club 1) and tie 1's (club 4), hosted as listed.
        assert_eq!(pairings[..2], [0, 3]);
        assert_eq!(pairings[32], 0xEE, "past the round's ties: as it was");
        // Another contest, or past the final: nothing.
        let mut other = state.clone();
        cup.arrange_next_round(&mut other, (201, 0), &teams, &mut pairings);
        cup.arrange_next_round(&mut other, (202, 5), &teams, &mut pairings);
        assert_eq!(other, state);
        // A club not in the list: its place as it was.
        let mut pairings = vec![0xEE; 64];
        cup.arrange_next_round(&mut state, (202, 0), &teams[1..], &mut pairings);
        assert_eq!(pairings[..2], [0xEE, 2]);
    }

    #[test]
    fn a_tie_decided_is_the_table_s_or_the_career_club_s() {
        let (data, numbering, pools) = (cup_64(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let mut state = LevelCupState {
            slot2: 1,
            ..LevelCupState::default()
        };
        // In the slot: the round's tie of the two clubs, either way round.
        let (one, two) = (word(1).swap_bytes(), word(2).swap_bytes());
        cup.tie_decided(&mut state, 202, (two, one, false));
        assert_eq!(state.results[0], Some(Side::Second));
        cup.tie_decided(
            &mut state,
            202,
            (word(3).swap_bytes(), word(5).swap_bytes(), true),
        );
        assert_eq!(state.results[1], None, "no tie of these clubs");
        // The final decided: the cup over.
        state.round = 5;
        state.results[61] = Some(Side::First);
        state.results[60] = Some(Side::First);
        state.results[..60].fill(Some(Side::First));
        let (a, b) = cup.sides(&state, 62);
        cup.tie_decided(&mut state, 202, (a.swap_bytes(), b.swap_bytes(), true));
        assert_eq!((state.results[62], state.round), (Some(Side::Second), 6));
        // The career club's tie: its result, the tie let go.
        let mut state = LevelCupState {
            built: true,
            built_tie: 1,
            teams: [word(4).swap_bytes(), word(3).swap_bytes()],
            ..LevelCupState::default()
        };
        let teams = state.teams;
        cup.tie_decided(&mut state, 202, (teams[0], teams[1], false));
        cup.tie_decided(&mut state, 201, (teams[0], word(9).swap_bytes(), false));
        assert!(state.built);
        cup.tie_decided(&mut state, 201, (teams[1], teams[0], true));
        assert_eq!(state.results[1], Some(Side::Second));
        assert!(!state.built);
    }

    #[test]
    fn the_play_offs_slot_s_tie_is_live_until_decided() {
        let mut state = LevelCupState {
            built: true,
            ..LevelCupState::default()
        };
        assert_eq!(state.slot_tie(true), Some(SlotTie::Live));
        assert_eq!(state.slot_tie(false), None);
        state.built = false;
        assert_eq!(state.slot_tie(true), Some(SlotTie::Decided));
        assert_eq!(state.slot_tie(false), None);
    }

    #[test]
    fn a_decided_tie_s_week_is_its_last_leg_s_this_season() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let mut state = LevelCupState {
            season: 1,
            weeks: [20, 24],
            legs: TWO_LEGS,
            teams: [0x1401, 0x1402],
            ..LevelCupState::default()
        };
        assert_eq!(cup.decided_week(&state), Some(24));
        state.legs = 1;
        assert_eq!(cup.decided_week(&state), Some(20));
        let changes: [fn(&mut LevelCupState); 5] = [
            |state: &mut LevelCupState| state.built = true,
            |state: &mut LevelCupState| state.slot2 = 1,
            |state: &mut LevelCupState| state.teams[1] = 0,
            |state: &mut LevelCupState| state.season = 2,
            |state: &mut LevelCupState| state.weeks[0] = 0,
        ];
        for change in changes {
            let mut changed = state.clone();
            change(&mut changed);
            assert_eq!(cup.decided_week(&changed), None);
        }
    }

    #[test]
    fn a_loaded_career_s_slots_hold_the_cup_back() {
        let (data, numbering, pools) = (cup_64(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let decided = LevelCupState {
            season: 1,
            weeks: [20, 20],
            legs: 1,
            teams: [0x1401, 0x1402],
            ..LevelCupState::default()
        };
        let restored = cup.restore_slots(&decided, false, true);
        assert_eq!(restored.play_offs, Some(cup.tie_record(&decided)));
        assert_eq!(restored.league_cup, None);
        assert_eq!(cup.restore_slots(&decided, true, true).play_offs, None);
        assert_eq!(cup.restore_slots(&decided, false, false).play_offs, None);
        let built = LevelCupState {
            built: true,
            ..decided.clone()
        };
        assert!(cup.restore_slots(&built, true, false).play_offs.is_some());
        let in_slot = LevelCupState {
            slot2: 1,
            ..LevelCupState::default()
        };
        let restored = cup.restore_slots(&in_slot, false, true);
        assert_eq!(restored.league_cup, cup.round_of_64_record(&in_slot, 0));
        assert!(restored.league_cup.is_some() && restored.play_offs.is_none());
        // Decided before the cup went on in the league cup's slot: its tie still listed.
        let gone_on = LevelCupState {
            slot2: 1,
            ..decided.clone()
        };
        assert_eq!(cup.decided_week(&gone_on), None, "the Super Cup's: none");
        let restored = cup.restore_slots(&gone_on, false, true);
        assert_eq!(restored.play_offs, Some(cup.tie_record(&gone_on)));
        assert!(restored.league_cup.is_some());
    }

    #[test]
    fn a_round_is_named_by_its_ties() {
        let (data, numbering, pools) = (cup_64(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let mut state = LevelCupState::default();
        assert_eq!(cup.round_name_index(&state, 201, 0), Some(14));
        assert_eq!(cup.round_name_index(&state, 7, 0), None);
        state.round = 9;
        assert_eq!(cup.round_name_index(&state, 201, 0), Some(8));
        state.slot2 = 1;
        let names: Vec<_> = (0..7)
            .map(|round| cup.round_name_index(&state, 202, round))
            .collect();
        assert_eq!(names, [14, 13, 12, 6, 7, 8, 8].map(Some));
        // Ties of no name: the preliminary round first, else the first round.
        let mut odd = data.clone();
        odd.rounds[0].ties = 30;
        odd.rounds[1].ties = 3;
        let cup = LevelCup { data: &odd, ..cup };
        let state = LevelCupState::default();
        assert_eq!(cup.round_name_index(&state, 201, 0), Some(15));
        let state = LevelCupState { round: 1, ..state };
        assert_eq!(cup.round_name_index(&state, 201, 0), Some(0));
    }

    #[test]
    fn a_member_is_a_club_of_the_level_this_season() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let team = |file: u8, ordinal: u8| TeamId {
            file: TeamFileNumber(file),
            ordinal: TeamOrdinal(ordinal),
        };
        let mut offsets = vec![0i8; 600];
        assert!(cup.member(team(COUNTRY, 3), &offsets));
        assert!(!cup.member(team(COUNTRY, 9), &offsets), "no league");
        assert!(!cup.member(team(21, 3), &offsets), "another country");
        offsets[3] = 2;
        assert!(!cup.member(team(COUNTRY, 3), &offsets), "past the level");
        offsets[3] = 1;
        assert!(cup.member(team(COUNTRY, 3), &offsets));
        offsets[3] = -1;
        assert!(!cup.member(team(COUNTRY, 3), &offsets), "above it");
        assert!(
            !cup.member(team(COUNTRY, 3), &offsets[..2]),
            "past the offsets"
        );
    }

    #[test]
    fn a_season_end_keeps_the_level_s_places_and_arrivals() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let mut session = LevelCupSession::default();
        let team = u16::from_be_bytes([COUNTRY, 3]);
        cup.note_arrival(&mut session, COUNTRY, 5);
        assert_eq!(session, LevelCupSession::default(), "no places kept yet");
        cup.keep_place(&mut session, (COUNTRY, 5), team, (0, 18));
        assert_eq!(session.ranked, 1);
        assert_eq!(session.end.last_division[3], 5);
        assert_eq!(session.end.place[3], 2 + 17);
        cup.note_arrival(&mut session, COUNTRY, 5);
        cup.note_arrival(&mut session, 21, 6);
        assert_eq!(session.end.arrival[0], 1 << 5);
        // Another country's club, or a club of another file: nothing.
        let before = session.clone();
        cup.keep_place(&mut session, (21, 5), team, (0, 18));
        cup.keep_place(
            &mut session,
            (COUNTRY, 5),
            u16::from_be_bytes([21, 3]),
            (0, 18),
        );
        assert_eq!(session, before);
        // A new season's: started again.
        let next = LevelCup { seasons: 1, ..cup };
        cup.keep_place(&mut session, (COUNTRY, 6), team, (1, 18));
        next.keep_place(
            &mut session,
            (COUNTRY, 6),
            u16::from_be_bytes([COUNTRY, 4]),
            (1, 18),
        );
        assert_eq!((session.ranked, session.end.arrival[0]), (2, 0));
        assert_eq!(session.end.last_division[3], 0xFF);
    }
}
