//! A season end's knockouts at play (upstream src/rules/sr_gplay.c's file statics, the caller's
//! state): the tables, the league, the season, the moves so far, the generator; a club's row,
//! the tie model's ties over them (`ties`), the career club's played ties, the results.
//!
//! Copyright (c) 2026 Davide Lorigliola, Ben Baker. MIT licence (`LICENSE-MIT` beside this
//! module).

use super::Knockouts;
use super::ties::{Ties, index};
use crate::rules_library::codes::{TieHost, TieLegs, TieLevel};
use crate::rules_library::generator::below;
use crate::rules_library::league::League;
use crate::rules_library::moves::{MOVES, Move, MoveRule};
use crate::rules_library::season::{
    KnockoutResult, KnockoutSeason, NO_CLUB, ResultKind, StageBank,
};
use crate::rules_library::table::{Row, Tables};

/// A club of the tables: its division times 32 plus its place; below 0, none.
pub(super) type Club = i32;

/// No club.
pub(super) const NONE: Club = -1;

/// A club by team word not in the tables (`ABSENT`): a group round goes on without it.
pub(super) const ABSENT: Club = -2;

/// The clubs of a division in a club's number (`GT`).
const ROW_CLUBS: i32 = 32;

/// The results a season end keeps (`res[4]`).
pub(super) const RESULTS: usize = 4;

/// A season end's knockouts at play.
pub(super) struct Play<'p, 'a> {
    /// The league's final tables.
    pub(super) tables: &'p Tables,
    /// The league's rules.
    pub(super) league: &'p League,
    /// The season.
    pub(super) season: &'p mut KnockoutSeason<'a>,
    /// The state the season ends keep.
    pub(super) state: &'p mut Knockouts,
    /// The moves so far.
    pub(super) moves: &'p mut Vec<Move>,
    /// The bank when the season has none (`no_bank`).
    pub(super) no_bank: StageBank,
    /// A 'keep' stage's frozen table (`st[0]`).
    pub(super) kept: Vec<Row>,
    /// The generator.
    pub(super) rng: u32,
    /// The better record hosts within a division (spec flag 2).
    pub(super) by_record: bool,
    /// The play-off at play.
    pub(super) play_off: i32,
    /// The stage tables used this season end.
    pub(super) stages_used: bool,
    /// The SEASON WINNERS page written.
    pub(super) winners_on: bool,
    /// A round not played was read.
    pub(super) read_unplayed: bool,
}

impl<'p> Play<'p, '_> {
    /// The stage tables: the season's, else none.
    pub(super) fn bank(&self) -> &StageBank {
        self.season.bank.as_deref().unwrap_or(&self.no_bank)
    }

    /// A draw below `bound`.
    pub(super) fn below(&mut self, bound: u32) -> u32 {
        below(&mut self.rng, bound)
    }

    /// The tables' divisions in use (`nd`).
    pub(super) fn divisions(&self) -> i32 {
        i32::try_from(self.tables.divisions()).expect("16 divisions")
    }

    /// Division `division`'s clubs (any of the 16).
    pub(super) fn count(&self, division: i32) -> i32 {
        i32::try_from(self.tables.count(index(division))).expect("32 clubs")
    }

    /// The row of division `division`, place `place` (from 0).
    pub(super) fn row_at(&self, division: i32, place: i32) -> Row {
        self.tables.row(index(division), index(place))
    }

    /// Club `club`'s row.
    pub(super) fn row(&self, club: Club) -> Row {
        self.row_at(tier(club), place(club))
    }

    /// The tie model over the tables, by record as the play-off says.
    fn ties(&self) -> Ties<'p> {
        Ties {
            tables: self.tables,
            by_record: self.by_record,
        }
    }

    /// Whether club `a` is better placed than club `b` ([`Ties::better`]).
    pub(super) fn better(&self, a: Club, b: Club) -> bool {
        self.ties().better(a, b)
    }

    /// Club `club`'s strength ([`Ties::strength`]).
    pub(super) fn strength(&self, club: Club, home: bool) -> u32 {
        self.ties().strength(club, home)
    }

    /// A tie between `a` and `b` from the generator ([`Ties::tie`]).
    pub(super) fn tie(
        &mut self,
        a: Club,
        b: Club,
        legs: TieLegs,
        host: TieHost,
        level: TieLevel,
    ) -> Club {
        let ties = self.ties();
        ties.tie(&mut self.rng, (a, b), legs, host, level)
    }

    /// A best of three from the generator ([`Ties::series`]).
    pub(super) fn series(&mut self, a: Club, b: Club, level: TieLevel) -> Club {
        let ties = self.ties();
        ties.series(&mut self.rng, (a, b), level)
    }

    /// A tie the career club played (upstream `gp_played`), applied after the tie is simulated
    /// so the draws are the same either way: the host's play-off, played, else the season's
    /// played tie when it is this one; else `winner`.
    pub(super) fn played(&mut self, a: Club, b: Club, winner: Club) -> Club {
        let (team_a, team_b) = (self.row(a).team, self.row(b).team);
        let play_off = self.play_off;
        if let Some(host) = self.season.host.as_deref_mut()
            && let Some(played) = host.played_tie(play_off, team_a, team_b)
        {
            return if played == team_a {
                a
            } else if played == team_b {
                b
            } else {
                winner
            };
        }
        let tie = self.season.played;
        if tie.winner == 0
            || !((team_a == tie.a && team_b == tie.b) || (team_a == tie.b && team_b == tie.a))
        {
            return winner;
        }
        if tie.winner == team_a {
            a
        } else if tie.winner == team_b {
            b
        } else {
            winner
        }
    }

    /// The career club's division in the tables (upstream `gp_mgr_div`), none for none.
    pub(super) fn manager_division(&self) -> i32 {
        let manager = self.season.manager;
        (0..self.divisions().min(DIVISIONS_I32))
            .find(|&division| {
                (0..self.count(division))
                    .any(|at| manager != 0 && self.row_at(division, at).team == manager)
            })
            .unwrap_or(NONE)
    }

    /// A result decided beside the moves (upstream `gp_result`): of kind `kind`, the winner
    /// `winner`'s, the loser `loser`'s (none for none); at most four.
    pub(super) fn result(&mut self, kind: ResultKind, winner: Club, loser: Club) {
        if self.state.result_count >= RESULTS {
            return;
        }
        let won = self.row(winner);
        let (team, glob) = if loser >= 0 {
            let lost = self.row(loser);
            (lost.team, lost.glob)
        } else {
            (NO_CLUB, NO_CLUB)
        };
        self.state.results[self.state.result_count] = KnockoutResult {
            kind: Some(kind),
            division: u8::try_from(tier(winner)).expect("16 divisions"),
            team: [won.team, team],
            glob: [won.glob, glob],
        };
        self.state.result_count += 1;
    }

    /// Club `club`'s move of `delta` divisions (upstream `gp_move`, `add_move`): none for 0, at
    /// most 48 in all. Faithful to the original: the delta wraps to a signed byte.
    pub(super) fn move_club(&mut self, club: Club, delta: i32) {
        let glob = self.row(club).glob;
        if delta != 0 && self.moves.len() < MOVES {
            let [low, ..] = delta.to_le_bytes();
            self.moves.push(Move {
                glob,
                delta: low.cast_signed(),
                rule: MoveRule::Knockouts,
            });
        }
    }
}

/// The divisions the tables hold, as a count.
pub(super) const DIVISIONS_I32: i32 = 16;

/// A club's division (upstream `DV`).
pub(super) fn tier(club: Club) -> i32 {
    club / ROW_CLUBS
}

/// A club's place (upstream `PL`).
pub(super) fn place(club: Club) -> i32 {
    club % ROW_CLUBS
}

/// The club of division `division`, place `place`.
pub(super) fn club_at(division: i32, place: i32) -> Club {
    division * ROW_CLUBS + place
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{Host, league, season, tables, team, with_play};
    use super::*;
    use crate::rules_library::generator::below as draw;
    use crate::rules_library::season::PlayedTie;

    #[test]
    fn a_club_is_its_division_and_place() {
        let club = club_at(2, 5);
        assert_eq!((tier(club), place(club)), (2, 5));
        // Faithful to the original: an absent club's division is 0 (C's division truncates).
        assert_eq!((tier(ABSENT), place(ABSENT)), (0, -2));
    }

    #[test]
    fn a_play_reads_the_tables_and_the_bank() {
        let tables = tables(&[4, 3]);
        let league = league(2, None);
        let mut bank = StageBank {
            fresh: 1,
            ..StageBank::default()
        };
        let mut with_bank = season();
        with_bank.bank = Some(&mut bank);
        with_play(
            &tables,
            &league,
            &mut with_bank,
            &mut Knockouts::default(),
            |play| {
                assert_eq!((play.divisions(), play.count(1), play.count(2)), (2, 3, 0));
                assert_eq!(play.row(club_at(1, 2)).team, team(1, 2));
                assert_eq!(play.row_at(0, 1), play.row(1));
                assert_eq!(play.bank().fresh, 1);
                let mut state = play.rng;
                assert_eq!(play.below(10), draw(&mut state, 10));
                assert_eq!(play.rng, state);
            },
        );
        with_play(
            &tables,
            &league,
            &mut season(),
            &mut Knockouts::default(),
            |play| {
                assert_eq!(play.bank().fresh, 0);
            },
        );
    }

    #[test]
    fn the_career_club_s_tie_is_as_played() {
        let tables = tables(&[4]);
        let league = league(1, None);
        let (a, b) = (club_at(0, 0), club_at(0, 1));
        let mut played = season();
        played.played = PlayedTie {
            a: team(0, 1),
            b: team(0, 0),
            winner: team(0, 1),
        };
        with_play(
            &tables,
            &league,
            &mut played,
            &mut Knockouts::default(),
            |play| {
                assert_eq!(play.played(a, b, a), b, "either order");
                assert_eq!(play.played(a, club_at(0, 2), a), a, "another tie");
            },
        );
        let mut host = Host {
            tie: Some((0, team(0, 0), team(0, 1), team(0, 0))),
            ..Host::default()
        };
        let mut hosted = season();
        hosted.host = Some(&mut host);
        hosted.played.winner = team(0, 1);
        with_play(
            &tables,
            &league,
            &mut hosted,
            &mut Knockouts::default(),
            |play| {
                assert_eq!(play.played(a, b, b), a, "the host's first");
                play.play_off = 1;
                assert_eq!(play.played(a, b, a), a, "not the host's play-off");
            },
        );
        let mut none = season();
        none.played = PlayedTie {
            a: team(0, 0),
            b: team(0, 1),
            winner: 0,
        };
        with_play(
            &tables,
            &league,
            &mut none,
            &mut Knockouts::default(),
            |play| {
                assert_eq!(play.played(a, b, b), b, "no winner: simulated");
            },
        );
    }

    #[test]
    fn the_career_club_s_division_is_where_its_team_is() {
        let tables = tables(&[4, 4]);
        let league = league(2, None);
        for (manager, division) in [(team(1, 2), 1), (0, NONE), (team(5, 0), NONE)] {
            let mut played = season();
            played.manager = manager;
            with_play(
                &tables,
                &league,
                &mut played,
                &mut Knockouts::default(),
                |play| {
                    assert_eq!(play.manager_division(), division);
                },
            );
        }
    }

    #[test]
    fn four_results_are_kept_a_loser_none_or_its_club() {
        let tables = tables(&[4, 4]);
        let league = league(2, None);
        let mut state = Knockouts::default();
        with_play(&tables, &league, &mut season(), &mut state, |play| {
            play.result(ResultKind::Title, club_at(1, 0), NONE);
            for _ in 0..RESULTS {
                play.result(ResultKind::Continental, club_at(0, 0), club_at(0, 1));
            }
        });
        let results = state.results();
        assert_eq!(results.len(), RESULTS);
        assert_eq!(
            results[0],
            KnockoutResult {
                kind: Some(ResultKind::Title),
                division: 1,
                team: [team(1, 0), NO_CLUB],
                glob: [32, NO_CLUB],
            }
        );
        assert_eq!(results[1].team, [team(0, 0), team(0, 1)]);
    }

    #[test]
    fn a_move_wraps_to_a_byte_none_for_0_at_most_48() {
        let tables = tables(&[4]);
        let league = league(1, None);
        with_play(
            &tables,
            &league,
            &mut season(),
            &mut Knockouts::default(),
            |play| {
                play.move_club(club_at(0, 1), 0);
                assert!(play.moves.is_empty());
                // Faithful to the original: 300 wraps to 44.
                play.move_club(club_at(0, 1), 300);
                assert_eq!(
                    play.moves[0],
                    Move {
                        glob: 1,
                        delta: 44,
                        rule: MoveRule::Knockouts
                    }
                );
                for _ in 0..MOVES {
                    play.move_club(club_at(0, 2), -1);
                }
                assert_eq!(play.moves.len(), MOVES);
            },
        );
    }
}
