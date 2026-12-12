//! What the career asks of the Super Cups about the play-offs' slot and the season's record
//! (upstream `SuperCup_UefaTie`, `SuperCup_InSlot4`, `SuperCup_RestoreSlot`,
//! `SuperCup_RowNames`, `SuperCup_RoundStringIndex`, `SuperCup_RecordLine`,
//! `SuperCup_RecordKind`, `SuperCup_WinnersLine`).

use openswos_world_rules_resource::{SuperCup as SuperCupData, SuperCupLeague};

use super::{NationalRound, SuperCupState, SuperCups, TieKind, UefaRound, this_season};
use crate::slot_cup::{SlotCup, SlotTie};

/// The cup rounds' names' index of a semi-final (`_cupRoundStringTable`).
const SEMI_FINAL_NAME: u8 = 7;

/// The final's (see [`SEMI_FINAL_NAME`]).
const FINAL_NAME: u8 = 8;

/// What the play-offs' slot holds when a career is loaded, before the Super Cups' restore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadedSlot {
    /// Nothing.
    Empty,
    /// The level cup's tie, decided (`CupD_InSlot4` 1): its week, none
    /// (`LevelCup::decided_week`, `CupD_DecidedWeek`).
    LevelCupDecided(Option<u8>),
    /// Another contest (a world play-off's).
    Taken,
}

impl SuperCupState {
    /// The tie in the play-offs' slot is the UEFA Super Cup's (`SuperCup_UefaTie`: a
    /// continental contest's suspensions).
    #[must_use]
    pub fn uefa_tie(&self) -> bool {
        self.built == Some(TieKind::Uefa)
    }

    /// The career club's tie in the play-offs' slot (`SuperCup_InSlot4`), when the slot holds
    /// the Super Cups' record (`holds_record`), else none.
    #[must_use]
    pub fn slot_tie(&self, holds_record: bool) -> Option<SlotTie> {
        SlotTie::of(holds_record, self.built.is_some())
    }
}

impl<'a> SuperCups<'a> {
    /// The tie's round's name's index in the cup rounds' names for the contest `comp_id`
    /// (`SuperCup_RoundStringIndex`): the final's or a semi-final's, none for another contest.
    #[must_use]
    pub fn round_name_index(&self, state: &SuperCupState, comp_id: u8) -> Option<u8> {
        (comp_id == self.data.comp_id).then_some(if state.is_final {
            FINAL_NAME
        } else {
            SEMI_FINAL_NAME
        })
    }

    /// The Super Cup of the tie built (`built_cup`): the UEFA one's, or this season's national
    /// one's; none past the cups.
    fn built_cup(&self, state: &SuperCupState) -> Option<&SuperCupData> {
        let entry = match state.built? {
            TieKind::Uefa => self.entry_of(SuperCupLeague::Uefa)?,
            TieKind::National => usize::from(state.entry),
        };
        self.data.cups.get(entry)
    }

    /// The UEFA Super Cup's index when it is done this season.
    fn uefa_done(&self, state: &SuperCupState, seasons: u8) -> Option<usize> {
        let done = state.uefa_season == this_season(seasons) && state.uefa_round == UefaRound::Done;
        self.entry_of(SuperCupLeague::Uefa).filter(|_| done)
    }

    /// This season's national Super Cup's index.
    fn national_here(&self, state: &SuperCupState, seasons: u8) -> Option<usize> {
        let entry = usize::from(state.entry);
        (state.season == this_season(seasons) && entry < self.data.cups.len()).then_some(entry)
    }

    /// The Super Cup of a tie decided this season (`decided_cup`): the one built last, else the
    /// UEFA one's when its winner is one of the tie's clubs, else the national one's; none
    /// without a tie.
    fn decided_cup(&self, state: &SuperCupState, seasons: u8) -> Option<&SuperCupData> {
        let [home, away] = state.teams;
        if home == 0 || away == 0 {
            return None;
        }
        let uefa = self.uefa_done(state, seasons);
        let national = self.national_here(state, seasons);
        let entry = match (state.last, uefa, national) {
            (Some(TieKind::Uefa), Some(uefa), _) => uefa,
            (Some(TieKind::National), _, Some(national)) => national,
            (_, Some(uefa), _) if state.uefa_winner == home || state.uefa_winner == away => uefa,
            (_, _, national) => national?,
        };
        self.data.cups.get(entry)
    }

    /// The play-offs' slot's record a loaded career gets back (`SuperCup_RestoreSlot`): the tie
    /// under way's; or, with the slot empty or holding the level cup's decided tie of an
    /// earlier week (`slot`), the tie decided this season's (its game in the season's list is
    /// drawn from it). None: the slot as it is.
    #[must_use]
    pub fn restore_slot(
        &self,
        state: &SuperCupState,
        seasons: u8,
        slot: LoadedSlot,
    ) -> Option<SlotCup> {
        let built = self.built_cup(state);
        let cup = match (built, slot) {
            (Some(cup), _) => Some(cup),
            (None, LoadedSlot::Empty) => self.decided_cup(state, seasons),
            (None, LoadedSlot::LevelCupDecided(week)) => self
                .decided_cup(state, seasons)
                .filter(|_| state.week > week.unwrap_or(0)),
            (None, LoadedSlot::Taken) => None,
        };
        cup.map(|cup| self.record(state, cup))
    }

    /// The names of the Super Cup a row of the season's list drawn from the slot was, the row of
    /// `top` and `bottom` (`SuperCup_RowNames`): both Super Cups are played through the one
    /// record, so a row whose clubs are not the record's is this season's other one (the UEFA
    /// one when its winner is one of them, else the national one). None: the record's own
    /// names, or the slot not holding it (`holds_record`).
    #[must_use]
    pub fn row_names(
        &self,
        state: &SuperCupState,
        seasons: u8,
        (holds_record, top, bottom): (bool, u16, u16),
    ) -> Option<&[String; 2]> {
        let [home, away] = state.teams;
        if !holds_record || (top == home && bottom == away) || (top == away && bottom == home) {
            return None;
        }
        let uefa = self.uefa_done(state, seasons);
        if let Some(uefa) = uefa
            && (state.uefa_winner == top || state.uefa_winner == bottom)
        {
            return Some(&self.data.cups[uefa].names);
        }
        self.national_here(state, seasons)
            .filter(|&national| Some(national) != self.entry_of(SuperCupLeague::Uefa))
            .map(|national| &self.data.cups[national].names)
    }

    /// The season record's line of the Super Cup the career club won this season, the UEFA one
    /// (`uefa`) or its league's, none (`SuperCup_RecordLine`).
    #[must_use]
    pub fn record_line(&self, state: &SuperCupState, seasons: u8, cup: TieKind) -> Option<&'a str> {
        let entry = match cup {
            TieKind::Uefa => self.uefa_done(state, seasons).filter(|_| state.uefa_won)?,
            TieKind::National => self.national_here(state, seasons).filter(|_| state.won)?,
        };
        let data = self.data;
        Some(&data.cups[entry].record)
    }

    /// Which Super Cup a season record's line `line` (its bytes up to the first zero) is the
    /// line of, none (`SuperCup_RecordKind`: the management record's trophies of seasons saved
    /// before they had them).
    #[must_use]
    pub fn record_kind(&self, line: &[u8]) -> Option<TieKind> {
        let line = line.split(|&byte| byte == 0).next().unwrap_or_default();
        if line.is_empty() {
            return None;
        }
        let entry = self
            .data
            .cups
            .iter()
            .position(|cup| cup.record.as_bytes() == line)?;
        Some(if Some(entry) == self.entry_of(SuperCupLeague::Uefa) {
            TieKind::Uefa
        } else {
            TieKind::National
        })
    }

    /// The SEASON WINNERS page's line of the career club's league's Super Cup this season (its
    /// country `country`): its record's line and its winner, 0 to be played (while the career
    /// club's tie waits); none (`SuperCup_WinnersLine`).
    #[must_use]
    pub fn winners_line(
        &self,
        state: &SuperCupState,
        seasons: u8,
        country: u8,
    ) -> Option<(&str, u16)> {
        let entry = self.entry_of(SuperCupLeague::Country(country))?;
        if state.season != this_season(seasons) || usize::from(state.entry) != entry {
            return None;
        }
        let waits =
            state.built == Some(TieKind::National) || state.round == NationalRound::FinalDue;
        if state.winner == 0 && !waits {
            return None;
        }
        Some((&self.data.cups[entry].record, state.winner))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{NONE, test_cups};
    use super::*;

    /// Season 3's state after Italy's final (0x1400 v 0x1405, week 93, won) and the UEFA
    /// Super Cup's (0x0D00 v 0x1400 at week 58, won by 0x1400), the national one built last.
    fn both_won() -> SuperCupState {
        SuperCupState {
            season: 4,
            entry: 0,
            round: NationalRound::Done,
            won: true,
            winner: 0x1400,
            uefa_season: 4,
            uefa_round: UefaRound::Done,
            uefa_won: true,
            uefa_winner: 0x1400,
            is_final: true,
            week: 93,
            teams: [0x1400, 0x1405],
            last: Some(TieKind::National),
            ..SuperCupState::default()
        }
    }

    #[test]
    fn the_slot_s_tie_and_its_round_s_name() {
        let mut state = SuperCupState::default();
        assert_eq!(state.slot_tie(false), None);
        assert_eq!(state.slot_tie(true), Some(SlotTie::Decided));
        state.built = Some(TieKind::Uefa);
        assert_eq!(state.slot_tie(true), Some(SlotTie::Live));
        assert!(state.uefa_tie());
        state.built = Some(TieKind::National);
        assert!(!state.uefa_tie());
        let data = test_cups();
        let cups = SuperCups { data: &data };
        assert_eq!(cups.round_name_index(&state, 249), Some(7));
        state.is_final = true;
        assert_eq!(cups.round_name_index(&state, 249), Some(8));
        assert_eq!(cups.round_name_index(&state, 201), None);
    }

    #[test]
    fn a_load_restores_the_tie_under_way_or_the_last_decided_when_the_slot_is_free() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let mut state = both_won();
        let decided = cups
            .restore_slot(&state, 3, LoadedSlot::Empty)
            .expect("decided");
        assert_eq!(decided.names[0], "ITALIAN SUPER CUP", "the one built last");
        assert_eq!(decided.teams, vec![0x1400, 0x1405]);
        assert_eq!(cups.restore_slot(&state, 3, LoadedSlot::Taken), None);
        let earlier = LoadedSlot::LevelCupDecided(Some(92));
        assert!(
            cups.restore_slot(&state, 3, earlier).is_some(),
            "a later tie took the slot"
        );
        let later = LoadedSlot::LevelCupDecided(Some(93));
        assert_eq!(cups.restore_slot(&state, 3, later), None);
        assert!(
            cups.restore_slot(&state, 3, LoadedSlot::LevelCupDecided(None))
                .is_some()
        );
        assert_eq!(
            cups.restore_slot(&state, 4, LoadedSlot::Empty),
            None,
            "another season's"
        );
        state.last = None;
        state.teams = [0x0D00, 0x1400];
        let guessed = cups
            .restore_slot(&state, 3, LoadedSlot::Empty)
            .expect("decided");
        assert_eq!(
            guessed.names[0], "UEFA SUPER CUP",
            "an older save: by the winner"
        );
        state.built = Some(TieKind::Uefa);
        let live = cups
            .restore_slot(&state, 3, LoadedSlot::Taken)
            .expect("under way");
        assert_eq!(live.names[0], "UEFA SUPER CUP");
        state.teams = [0, 0x1400];
        state.built = None;
        assert_eq!(
            cups.restore_slot(&state, 3, LoadedSlot::Empty),
            None,
            "no tie"
        );
    }

    #[test]
    fn a_row_not_of_the_record_s_tie_is_the_other_super_cup_s() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let state = both_won();
        let names = |row| {
            cups.row_names(&state, 3, row)
                .map(|names| names[0].as_str())
        };
        assert_eq!(names((true, 0x1405, 0x1400)), None, "the record's own");
        assert_eq!(names((true, 0x0D00, 0x1400)), Some("UEFA SUPER CUP"));
        assert_eq!(
            names((true, 0x1400, 0x1406)),
            Some("UEFA SUPER CUP"),
            "its winner's"
        );
        assert_eq!(names((true, 0x1401, 0x1406)), Some("ITALIAN SUPER CUP"));
        assert_eq!(names((false, 0x0D00, 0x1400)), None, "not the record");
        let older = cups.row_names(&state, 4, (true, 0x1401, 0x1406));
        assert_eq!(older, None);
    }

    #[test]
    fn the_record_s_lines_are_the_cups_won_this_season() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let mut state = both_won();
        assert_eq!(
            cups.record_line(&state, 3, TieKind::National),
            Some("ITALIAN SUPER CUP")
        );
        assert_eq!(
            cups.record_line(&state, 3, TieKind::Uefa),
            Some("UEFA SUPER CUP")
        );
        assert_eq!(cups.record_line(&state, 4, TieKind::Uefa), None);
        state.won = false;
        state.uefa_won = false;
        assert_eq!(cups.record_line(&state, 3, TieKind::National), None);
        assert_eq!(cups.record_line(&state, 3, TieKind::Uefa), None);
        assert_eq!(
            cups.record_kind(b"UEFA SUPER CUP\0junk"),
            Some(TieKind::Uefa)
        );
        assert_eq!(
            cups.record_kind(b"SPANISH SUPER CUP"),
            Some(TieKind::National)
        );
        assert_eq!(cups.record_kind(b"SPANISH SUPER"), None);
        assert_eq!(cups.record_kind(b""), None);
    }

    #[test]
    fn the_season_winners_line_names_the_winner_or_a_tie_to_play() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let mut state = both_won();
        assert_eq!(
            cups.winners_line(&state, 3, 20),
            Some(("ITALIAN SUPER CUP", 0x1400))
        );
        assert_eq!(cups.winners_line(&state, 3, 35), None, "another league's");
        assert_eq!(cups.winners_line(&state, 4, 20), None, "another season's");
        state.winner = 0;
        assert_eq!(
            cups.winners_line(&state, 3, 20),
            None,
            "not the career club's"
        );
        state.built = Some(TieKind::National);
        assert_eq!(
            cups.winners_line(&state, 3, 20),
            Some(("ITALIAN SUPER CUP", 0))
        );
        state.built = Some(TieKind::Uefa);
        assert_eq!(cups.winners_line(&state, 3, 20), None);
        state.round = NationalRound::FinalDue;
        assert_eq!(
            cups.winners_line(&state, 3, 20),
            Some(("ITALIAN SUPER CUP", 0))
        );
        state.winner = NONE;
        assert_eq!(
            cups.winners_line(&state, 3, 20).map(|line| line.1),
            Some(NONE)
        );
    }
}
