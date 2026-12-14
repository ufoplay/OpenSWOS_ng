//! The career club's contest in the cup engine (upstream src/diy_competition.c's calls into
//! src/world_playoff.c: `ProcessDIYKnockoutMatchResultAndCareerUpdates`'
//! `WorldPlayoff_LevelWinner` and `WorldPlayoff_TieDecided`, `DIY_UpdateCompetitionProgress`'
//! `WorldPlayoff_ArrangeNextRound` and `WorldPlayoff_RoundSize`): the engine's hooks answered by
//! the contest's play, the round laid out's places kept from its arrangement to its size, the
//! calendar's changes the arrangements make kept for the career to apply
//! (`calendar::change_later`: the calendar is not the engine's to borrow, and its change can
//! fail).

use super::play::{EntriesChanged, PlayOff, TitleDecided};
use super::state::PlayoffState;
use crate::cup::{CupHooks, DecidedTie, TieSide};
use crate::running::RunningCompetition;
use openswos_common::BugFixes;

/// The career club's contest in the cup engine ([`CupHooks`]).
#[derive(Debug)]
pub struct ContestHooks<'a> {
    /// The contest.
    pub state: &'a mut PlayoffState,
    /// What its play reads.
    pub play_off: PlayOff<'a>,
    /// What a decided stage title writes.
    pub title: TitleDecided<'a>,
    /// The tournament's copy's competition id (`_diyFileBufferCopy.header.field_2E`).
    pub copy_id: u8,
    /// The round laid out's places (`s_pairs`): the contest's first round's, each next round's
    /// arrangement's, read by its size.
    pub pairs: &'a mut i32,
    /// The calendar's changes the arrangements made, in turn, for the career to apply.
    pub changed: Vec<EntriesChanged>,
    /// Which of the original's bugs are fixed.
    pub fixes: BugFixes,
}

impl CupHooks for ContestHooks<'_> {
    /// Upstream `WorldPlayoff_LevelWinner`: the contest's own ties by its rounds' rules.
    fn level_winner(
        &mut self,
        competition: &RunningCompetition,
        sides: (u16, u16),
    ) -> Option<TieSide> {
        self.state.level_winner(competition, &self.play_off, sides)
    }

    /// Upstream `WorldPlayoff_TieDecided`.
    fn tie_decided(&mut self, competition: &RunningCompetition, tie: DecidedTie) {
        let DecidedTie {
            first,
            second,
            second_won,
        } = tie;
        self.state.tie_decided(
            (competition, self.copy_id),
            &self.play_off,
            &mut self.title,
            (first, second, second_won),
        );
    }

    /// Upstream `WorldPlayoff_ArrangeNextRound`, its calendar's changes kept when it makes any.
    fn round_arranged(&mut self, competition: &mut RunningCompetition) {
        let changed = self.state.arrange_next_round(
            competition,
            &self.play_off,
            &mut self.title,
            self.pairs,
            self.fixes,
        );
        if changed.retire.is_some() || !changed.labels.is_empty() {
            self.changed.push(changed);
        }
    }

    /// Upstream `WorldPlayoff_RoundSize`.
    fn round_sized(&mut self, competition: &mut RunningCompetition) {
        self.state
            .round_size(competition, &self.play_off, *self.pairs);
    }
}

#[cfg(test)]
mod tests {
    use super::super::knockout::tests::contest;
    use super::super::play::tests::{
        KNOCKOUT, SLOT, gathered, grid, play_off, running, semi_finals, series, team, titles,
    };
    use super::super::play::{EntryLabel, ROUND_NAMES};
    use super::super::state::RoundTie;
    use super::*;

    #[test]
    fn the_engine_asks_the_contest_its_level_ties() {
        let spec = semi_finals(0);
        let mut state = contest(4);
        let mut held = titles();
        let mut pairs = 0;
        let mut hooks = ContestHooks {
            state: &mut state,
            play_off: play_off(Some(&spec), None),
            title: TitleDecided {
                club: 0,
                titles: &mut held,
                pending: None,
            },
            copy_id: 0,
            pairs: &mut pairs,
            changed: Vec::new(),
            fixes: BugFixes::default(),
        };
        let competition = running(KNOCKOUT, 2, 0);
        assert_eq!(
            hooks.level_winner(&competition, (team(0), team(3))),
            Some(TieSide::First),
            "the better placed at home"
        );
        assert_eq!(
            hooks.level_winner(&competition, (team(2), team(1))),
            Some(TieSide::Second),
            "the better placed away"
        );
        assert_eq!(hooks.level_winner(&competition, (team(0), team(9))), None);
    }

    #[test]
    fn a_tie_the_engine_decides_decides_the_contest_and_its_title() {
        let spec = semi_finals(0);
        let mut state = contest(4);
        state.stage = 1;
        state.ties = 1;
        state.round[0] = RoundTie {
            first: 0,
            second: 2,
            tie: 2,
        };
        let mut held = titles();
        let mut pairs = 0;
        let mut hooks = ContestHooks {
            state: &mut state,
            play_off: play_off(Some(&spec), None),
            title: TitleDecided {
                club: team(2),
                titles: &mut held,
                pending: None,
            },
            copy_id: 0,
            pairs: &mut pairs,
            changed: Vec::new(),
            fixes: BugFixes::default(),
        };
        hooks.tie_decided(
            &running(KNOCKOUT, 2, 1),
            DecidedTie {
                first: team(0),
                second: team(2),
                second_won: true,
            },
        );
        assert_eq!(state.winner, team(2));
        assert_eq!(held[1].teams, [team(2), team(0)]);
        assert_eq!(held[1].club_result, 1, "the career club won it");
    }

    #[test]
    fn the_engines_next_round_is_the_contests_its_size_its_places() {
        let spec = semi_finals(1);
        let mut state = contest(4);
        assert_eq!(state.build_game(&spec, 0, None), Some(2));
        let mut competition = running(KNOCKOUT, 2, 0);
        competition.set_match_pairs_per_round(2);
        gathered(&mut competition, &[3, 1]);
        let mut held = titles();
        let mut pairs = 0;
        let mut hooks = ContestHooks {
            state: &mut state,
            play_off: play_off(Some(&spec), None),
            title: TitleDecided {
                club: 0,
                titles: &mut held,
                pending: None,
            },
            copy_id: 0,
            pairs: &mut pairs,
            changed: Vec::new(),
            fixes: BugFixes::default(),
        };
        hooks.round_arranged(&mut competition);
        assert_eq!(grid(&competition, 1), [1, 3], "at the better placed's");
        // The engine halves the round, the contest sizes it.
        competition.set_match_pairs_per_round(0);
        competition.set_total_matches_in_round(0);
        hooks.round_sized(&mut competition);
        assert_eq!(competition.match_pairs_per_round(), 1, "its places");
        assert_eq!(competition.total_matches_in_round(), 1, "its real ties");
        assert_eq!(hooks.changed, [], "no calendar change");
        assert_eq!(pairs, 1);
    }

    #[test]
    fn a_skipped_games_calendar_changes_are_kept_for_the_career() {
        let spec = series();
        let mut names = [None; ROUND_NAMES];
        names[3] = Some(9);
        let mut state = contest(3);
        assert_eq!(state.build_game(&spec, 0, None), Some(1));
        let mut competition = running(KNOCKOUT, 4, 0);
        competition.set_match_pairs_per_round(1);
        let mut held = titles();
        let mut pairs = 0;
        let mut hooks = ContestHooks {
            state: &mut state,
            play_off: play_off(Some(&spec), Some(&names)),
            title: TitleDecided {
                club: 0,
                titles: &mut held,
                pending: None,
            },
            copy_id: 0,
            pairs: &mut pairs,
            changed: Vec::new(),
            fixes: BugFixes::default(),
        };
        // Game 1 won by the better placed, then game 2: the series won, its third game skipped.
        gathered(&mut competition, &[1]);
        hooks.round_arranged(&mut competition);
        competition.set_current_round_index(1);
        gathered(&mut competition, &[1]);
        hooks.round_arranged(&mut competition);
        assert_eq!(
            hooks.changed,
            [EntriesChanged {
                slot: SLOT,
                retire: Some(1),
                labels: vec![EntryLabel { name: 9, round: 2 }],
            }]
        );
    }
}
