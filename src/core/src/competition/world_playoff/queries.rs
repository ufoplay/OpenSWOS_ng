//! What the season end and the SEASON WINNERS page read of the contest (upstream
//! src/world_playoff.c `WorldPlayoff_WinnerOf`, `WorldPlayoff_ItalianResult`,
//! `WorldPlayoff_StageTitle`, `WorldPlayoff_PlayedTie`, `WorldPlayoff_PlayedTitle`,
//! `WorldPlayoff_RestoreEarlyTable`; league_playoffs.c's host and `LeaguePlayoffs_Decide`'s
//! played contests): a contest is this season's when built in it, the world's seasons ended + 1.

use super::spec::{first_tie, round_ties, rounds};
use super::state::{
    ContestKind, EARLY_DIVISIONS, NO_ENTRANT, PlayoffState, StageTitle, StageTitles, TIES,
};
use crate::competition::league::PlayError;
use crate::competition::league_playoffs::season_end::PlayedContests;
use crate::competition::rules_library::{KnockoutHost, PlayedTie, spec_at};
use crate::competition::running::{ROW_LEN, RunningCompetition, STANDINGS_ROWS};
use crate::competition::table::TableTeams;
use crate::world::World;
use openswos_common::TeamFileNumber;

/// No runner-up (`0xFFFF`).
pub const NO_TEAM: u16 = 0xFFFF;

/// A contest's winner as the SEASON WINNERS page asks it (`WorldPlayoff_WinnerOf`,
/// `WorldPlayoff_ItalianResult`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContestWinner {
    /// No such contest this season (-1).
    NoContest,
    /// It is being played (0).
    Playing,
    /// Decided: this team word (1).
    Decided(u16),
}

/// The Italian rules' contests the SEASON WINNERS page asks of (`WorldPlayoff_ItalianResult`'s
/// `k`: dplay's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItalianContest {
    /// The upper tier's play-off (1).
    UpperPlayOff = 1,
    /// Its play-out (2): its result the club relegated.
    UpperPlayOut = 2,
    /// The lower tier's play-off (3).
    LowerPlayOff = 3,
}

impl TryFrom<u8> for ItalianContest {
    type Error = u8;

    /// The contest of code `code` (dplay's 1 to 3); another code refused, itself.
    fn try_from(code: u8) -> Result<Self, u8> {
        [Self::UpperPlayOff, Self::UpperPlayOut, Self::LowerPlayOff]
            .into_iter()
            .find(|&contest| contest as u8 == code)
            .ok_or(code)
    }
}

impl ItalianContest {
    /// The contest's kind.
    #[must_use]
    pub fn kind(self) -> ContestKind {
        match self {
            Self::UpperPlayOff => ContestKind::UpperPlayOff,
            Self::UpperPlayOut => ContestKind::UpperPlayOut,
            Self::LowerPlayOff => ContestKind::LowerPlayOff,
        }
    }
}

/// Play-off `play_off` of `country`'s league's spec (`k_spec`: `LeaguePlayoffs_SpecAt`), none
/// for none (or a spec past its bytes before it).
#[must_use]
pub fn spec_of(world: &World, country: u8, play_off: i32) -> Option<&[u8]> {
    let rules = world.league_playoffs(TeamFileNumber(country))?;
    spec_at(rules.league(), play_off).ok().flatten()
}

/// Stage title `stage` (0 to 2) decided this season (`WorldPlayoff_StageTitle`), none for
/// another stage, one not decided or a past season's.
#[must_use]
pub fn stage_title(titles: &StageTitles, stage: i32, seasons: u8) -> Option<&StageTitle> {
    let title = titles.get(usize::try_from(stage).ok()?)?;
    (title.done != 0 && title.season == seasons.wrapping_add(1)).then_some(title)
}

impl PlayoffState {
    /// Whether the contest was built this season, `seasons` the world's seasons ended.
    fn this_season(&self, seasons: u8) -> bool {
        self.season == seasons.wrapping_add(1)
    }

    /// Whether it is this season's play-off `play_off` of kind `kind`.
    fn is(&self, kind: ContestKind, play_off: i32, seasons: u8) -> bool {
        self.kind == Some(kind) && i32::from(self.play_off) == play_off && self.this_season(seasons)
    }

    /// Play-off `play_off`'s contest this season: tie `tie`'s winner, a negative tie the last
    /// round's last, a group contest's its champion (`WorldPlayoff_WinnerOf`); `spec` the
    /// play-off's ([`spec_of`]), `seasons` the world's seasons ended.
    #[must_use]
    pub fn winner_of(
        &self,
        play_off: i32,
        tie: i32,
        seasons: u8,
        spec: Option<&[u8]>,
    ) -> ContestWinner {
        let kind = match self.kind {
            Some(kind @ (ContestKind::Spec | ContestKind::Groups)) => kind,
            Some(
                ContestKind::UpperPlayOut
                | ContestKind::UpperPlayOff
                | ContestKind::GroupTie
                | ContestKind::LowerPlayOff
                | ContestKind::Placement,
            )
            | None => return ContestWinner::NoContest,
        };
        if !self.is(kind, play_off, seasons) {
            return ContestWinner::NoContest;
        }
        let champion = self.results[0].winner;
        match kind {
            ContestKind::Groups if tie >= 0 => ContestWinner::NoContest,
            ContestKind::Groups if champion >= self.count => ContestWinner::Playing,
            ContestKind::Groups => self.decided(champion),
            ContestKind::Spec
            | ContestKind::UpperPlayOut
            | ContestKind::UpperPlayOff
            | ContestKind::GroupTie
            | ContestKind::LowerPlayOff
            | ContestKind::Placement => self.spec_winner(tie, spec),
        }
    }

    /// A spec contest's tie `tie`'s winner, a negative tie the last round's last.
    fn spec_winner(&self, tie: i32, spec: Option<&[u8]>) -> ContestWinner {
        let Some(spec) = spec else {
            return ContestWinner::NoContest;
        };
        let last_round = match rounds(spec) {
            None | Some(0) => return ContestWinner::NoContest,
            Some(rounds) => i32::from(rounds) - 1,
        };
        let tie = if tie < 0 {
            let (Some(first), Some(ties)) =
                (first_tie(spec, last_round), round_ties(spec, last_round))
            else {
                return ContestWinner::NoContest;
            };
            first + i32::from(ties) - 1
        } else {
            tie
        };
        let Some(result) = usize::try_from(tie)
            .ok()
            .and_then(|tie| self.results.get(tie))
        else {
            return ContestWinner::NoContest;
        };
        if result.winner == NO_ENTRANT {
            return ContestWinner::Playing;
        }
        self.decided(result.winner)
    }

    /// Decided: the entrant at `index`'s team word; none past the entrants (upstream reads past
    /// them: a result's entrant, as the contest writes it, is one of them).
    fn decided(&self, index: u8) -> ContestWinner {
        self.team(index)
            .map_or(ContestWinner::NoContest, ContestWinner::Decided)
    }

    /// The Italian rules' contest `contest` the career club plays: its winner, the play-out's
    /// the club relegated (`WorldPlayoff_ItalianResult`).
    #[must_use]
    pub fn italian_result(&self, contest: ItalianContest) -> ContestWinner {
        if self.kind != Some(contest.kind()) {
            return ContestWinner::NoContest;
        }
        if self.winner == 0 {
            return ContestWinner::Playing;
        }
        let [first, second] = [self.entrants[0].team, self.entrants[1].team];
        ContestWinner::Decided(match contest {
            ItalianContest::UpperPlayOut if first == self.winner => second,
            ItalianContest::UpperPlayOut => first,
            ItalianContest::UpperPlayOff | ItalianContest::LowerPlayOff => self.winner,
        })
    }

    /// Play-off `play_off`'s tie of `a` v `b` (team words) played this season: its winner
    /// (`WorldPlayoff_PlayedTie`); a tie of an entrant past the entrants is none (upstream reads
    /// past them).
    #[must_use]
    pub fn played_tie(&self, play_off: i32, a: u16, b: u16, seasons: u8) -> Option<u16> {
        if !self.is(ContestKind::Spec, play_off, seasons) {
            return None;
        }
        self.results[..TIES]
            .iter()
            .filter(|result| {
                result.winner != NO_ENTRANT
                    && result.loser != NO_ENTRANT
                    && result.winner != result.loser
            })
            .filter_map(|result| Some((self.team(result.winner)?, self.team(result.loser)?)))
            .find(|&(winner, loser)| (winner, loser) == (a, b) || (winner, loser) == (b, a))
            .map(|(winner, _)| winner)
    }

    /// Group contest `play_off` played this season: its champion and runner-up, [`NO_TEAM`]
    /// none (`WorldPlayoff_PlayedTitle`); none for an entrant past the entrants (upstream reads
    /// past them).
    #[must_use]
    pub fn played_title(&self, play_off: i32, seasons: u8) -> Option<(u16, u16)> {
        let [final_tie, ..] = self.results;
        if !self.is(ContestKind::Groups, play_off, seasons)
            || final_tie.winner == NO_ENTRANT
            || final_tie.winner >= self.count
        {
            return None;
        }
        let runner_up = if final_tie.loser < self.count {
            self.team(final_tie.loser)?
        } else {
            NO_TEAM
        };
        Some((self.team(final_tie.winner)?, runner_up))
    }

    /// The career club's contests' results the season end reads (`LeaguePlayoffs_Decide`):
    /// `league_cup_winner` the league cup's winner for a league of the Italian rules (its
    /// play-offs' and play-out's winners then read), none for another.
    #[must_use]
    pub fn played_contests(&self, league_cup_winner: Option<u16>) -> PlayedContests {
        let winner_if = |kind: ContestKind| {
            if league_cup_winner.is_some() && self.kind == Some(kind) {
                self.winner
            } else {
                0
            }
        };
        PlayedContests {
            cup_winner: league_cup_winner.unwrap_or(0),
            lower_play_off: winner_if(ContestKind::LowerPlayOff),
            upper_play_out: winner_if(ContestKind::UpperPlayOut),
            upper_play_off: winner_if(ContestKind::UpperPlayOff),
            group_tie: (self.kind == Some(ContestKind::GroupTie) && self.winner != 0).then(|| {
                PlayedTie {
                    a: self.entrants[0].team,
                    b: self.entrants[1].team,
                    winner: self.winner,
                }
            }),
        }
    }

    /// The season end has simulated division `division` afresh into `competition`: a division
    /// simulated early gets its early table back, place by place: the row of the club the early
    /// table has there takes its figures and the place (`WorldPlayoff_RestoreEarlyTable`).
    /// Faithful to the original: a table's count past its rows reads the next table's; past
    /// the last table's, and past the standings' 64 rows, it stops (upstream reads on).
    ///
    /// # Errors
    ///
    /// [`PlayError::UnknownTeam`] for a row of a team `teams` has no numbers of.
    pub fn restore_early_table(
        &self,
        division: u16,
        competition: &mut RunningCompetition,
        teams: &(impl TableTeams + ?Sized),
    ) -> Result<(), PlayError> {
        let tables = usize::from(self.early).min(EARLY_DIVISIONS);
        for (index, table) in self.early_tables[..tables].iter().enumerate() {
            if u16::from(table.division) != division {
                continue;
            }
            // Faithful to the original: the clubs read as an unsigned word.
            let clubs = usize::from(competition.num_teams().cast_unsigned()).min(STANDINGS_ROWS);
            let rows = self.early_tables[index..]
                .iter()
                .flat_map(|table| &table.rows)
                .take(usize::from(table.count).min(clubs));
            for (place, early) in rows.enumerate() {
                for row in 0..clubs {
                    let mut standings = competition.row(row);
                    let numbers = teams
                        .numbers(standings.team)
                        .ok_or(PlayError::UnknownTeam(standings.team))?;
                    if numbers.word != early.team {
                        continue;
                    }
                    standings.line.played = early.played;
                    standings.line.won = early.won;
                    standings.line.drawn = early.drawn;
                    standings.line.lost = early.lost;
                    standings.line.goals_for = early.scored;
                    standings.line.goals_against = early.conceded;
                    standings.line.points = early.points;
                    competition.set_row(row, standings);
                    let offset = u16::try_from(row * ROW_LEN).expect("64 rows' offsets");
                    competition.set_team_entry_offset(place, offset);
                    break;
                }
            }
        }
        Ok(())
    }
}

/// The contest as the season end's host (league_playoffs.c `host_played_tie`,
/// `host_played_title`, `host_stage_title`): the contest, the stage titles, the world's seasons
/// ended.
#[derive(Debug, Clone, Copy)]
pub struct PlayedHost<'a> {
    /// The contest.
    pub state: &'a PlayoffState,
    /// The stage titles.
    pub titles: &'a StageTitles,
    /// The world's seasons ended.
    pub seasons: u8,
}

impl KnockoutHost for PlayedHost<'_> {
    fn played_tie(&mut self, play_off: i32, a: u16, b: u16) -> Option<u16> {
        self.state.played_tie(play_off, a, b, self.seasons)
    }

    fn played_title(&mut self, play_off: i32) -> Option<(u16, u16)> {
        self.state.played_title(play_off, self.seasons)
    }

    fn stage_title(&mut self, stage: i32) -> Option<([u16; 2], [u16; 2])> {
        stage_title(self.titles, stage, self.seasons).map(|title| (title.teams, title.globals))
    }
}

#[cfg(test)]
mod tests {
    use super::super::state::{EarlyRow, EarlyTable, TieResult};
    use super::*;
    use crate::competition::running::StandingsRow;
    use crate::competition::table::{Line, TeamNumbers};

    /// Entrants 0x0101, 0x0102, … in a contest of kind `kind`, play-off 2, this season 5.
    fn state(kind: ContestKind, count: u8) -> PlayoffState {
        let mut state = PlayoffState {
            kind: Some(kind),
            count,
            play_off: 2,
            season: 5,
            ..PlayoffState::default()
        };
        for (index, entrant) in state.entrants.iter_mut().enumerate() {
            entrant.team = 0x0101 + u16::try_from(index).expect("32");
        }
        state.results.fill(TieResult {
            winner: NO_ENTRANT,
            loser: NO_ENTRANT,
            series: 0,
        });
        state
    }

    /// A spec of rounds of 2 and 1 ties.
    fn spec() -> Vec<u8> {
        let mut spec = vec![1, 0, 2, 0, 0, 0];
        spec.extend([2, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        spec.extend([1, 0, 0, 0, 0, 0, 0, 0]);
        spec
    }

    #[test]
    fn a_spec_contest_s_last_tie_is_its_final() {
        let mut state = state(ContestKind::Spec, 4);
        let spec = spec();
        assert_eq!(
            state.winner_of(2, -1, 4, Some(&spec)),
            ContestWinner::Playing
        );
        state.results[2].winner = 3;
        assert_eq!(
            state.winner_of(2, -1, 4, Some(&spec)),
            ContestWinner::Decided(0x0104)
        );
        assert_eq!(
            state.winner_of(2, 0, 4, Some(&spec)),
            ContestWinner::Playing
        );
        assert_eq!(
            state.winner_of(2, 32, 4, Some(&spec)),
            ContestWinner::NoContest
        );
        assert_eq!(state.winner_of(2, -1, 4, None), ContestWinner::NoContest);
        assert_eq!(
            state.winner_of(3, -1, 4, Some(&spec)),
            ContestWinner::NoContest,
            "another play-off"
        );
        assert_eq!(
            state.winner_of(2, -1, 5, Some(&spec)),
            ContestWinner::NoContest,
            "a past season's"
        );
        assert_eq!(
            state.winner_of(2, -1, 4, Some(&[1, 0, 0])),
            ContestWinner::NoContest,
            "no rounds"
        );
    }

    #[test]
    fn a_group_contest_s_winner_is_its_champion() {
        let mut state = state(ContestKind::Groups, 4);
        assert_eq!(state.winner_of(2, -1, 4, None), ContestWinner::Playing);
        state.results[0].winner = 1;
        assert_eq!(
            state.winner_of(2, -1, 4, None),
            ContestWinner::Decided(0x0102)
        );
        assert_eq!(state.winner_of(2, 0, 4, None), ContestWinner::NoContest);
        state.count = 40;
        state.results[0].winner = 33;
        assert_eq!(
            state.winner_of(2, -1, 4, None),
            ContestWinner::NoContest,
            "past the entrants"
        );
    }

    #[test]
    fn a_title_s_runner_up_is_none_past_the_entrants() {
        let mut state = state(ContestKind::Groups, 4);
        state.results[0].winner = 2;
        assert_eq!(state.played_title(2, 4), Some((0x0103, NO_TEAM)));
        state.results[0].loser = 0;
        assert_eq!(state.played_title(2, 4), Some((0x0103, 0x0101)));
        state.results[0].winner = 4;
        assert_eq!(state.played_title(2, 4), None, "past the entrants");
    }

    #[test]
    fn a_played_tie_is_found_either_way_round() {
        let mut state = state(ContestKind::Spec, 4);
        state.results[5] = TieResult {
            winner: 1,
            loser: 2,
            series: 0,
        };
        assert_eq!(state.played_tie(2, 0x0102, 0x0103, 4), Some(0x0102));
        assert_eq!(state.played_tie(2, 0x0103, 0x0102, 4), Some(0x0102));
        assert_eq!(state.played_tie(2, 0x0101, 0x0103, 4), None);
        assert_eq!(state.played_tie(1, 0x0102, 0x0103, 4), None);
        state.results[5].loser = 1;
        assert_eq!(state.played_tie(2, 0x0102, 0x0102, 4), None, "a bye");
    }

    #[test]
    fn the_play_out_s_result_is_the_club_relegated() {
        let mut state = state(ContestKind::UpperPlayOut, 2);
        assert_eq!(
            state.italian_result(ItalianContest::UpperPlayOut),
            ContestWinner::Playing
        );
        state.winner = 0x0101;
        assert_eq!(
            state.italian_result(ItalianContest::UpperPlayOut),
            ContestWinner::Decided(0x0102)
        );
        state.winner = 0x0102;
        assert_eq!(
            state.italian_result(ItalianContest::UpperPlayOut),
            ContestWinner::Decided(0x0101)
        );
        assert_eq!(
            state.italian_result(ItalianContest::UpperPlayOff),
            ContestWinner::NoContest
        );
        state.kind = Some(ContestKind::LowerPlayOff);
        assert_eq!(
            state.italian_result(ItalianContest::LowerPlayOff),
            ContestWinner::Decided(0x0102)
        );
    }

    #[test]
    fn the_season_end_reads_the_italian_winners_only_for_the_italian_rules() {
        let mut state = state(ContestKind::UpperPlayOff, 6);
        state.winner = 0x0103;
        assert_eq!(
            state.played_contests(Some(0x0909)),
            PlayedContests {
                cup_winner: 0x0909,
                upper_play_off: 0x0103,
                ..PlayedContests::default()
            }
        );
        assert_eq!(state.played_contests(None), PlayedContests::default());
        state.kind = Some(ContestKind::GroupTie);
        assert_eq!(
            state.played_contests(None).group_tie,
            Some(PlayedTie {
                a: 0x0101,
                b: 0x0102,
                winner: 0x0103,
            })
        );
        state.winner = 0;
        assert_eq!(state.played_contests(None).group_tie, None);
    }

    #[test]
    fn a_stage_title_is_this_season_s_decided_one() {
        let mut titles = StageTitles::default();
        titles[1] = StageTitle {
            season: 5,
            done: 1,
            teams: [7, 8],
            globals: [70, 80],
            club_result: 0,
            play_off: 1,
        };
        assert_eq!(stage_title(&titles, 1, 4), Some(&titles[1]));
        assert_eq!(stage_title(&titles, 1, 5), None);
        assert_eq!(stage_title(&titles, 0, 4), None);
        assert_eq!(stage_title(&titles, 3, 4), None);
        assert_eq!(stage_title(&titles, -1, 4), None);
        let state = PlayoffState::default();
        let mut host = PlayedHost {
            state: &state,
            titles: &titles,
            seasons: 4,
        };
        assert_eq!(host.stage_title(1), Some(([7, 8], [70, 80])));
        assert_eq!(host.played_title(0), None);
        assert_eq!(host.played_tie(0, 1, 2), None);
    }

    /// Row `n`'s team word `0x1F00 + n`.
    struct Numbered;

    impl TableTeams for Numbered {
        fn name(&self, identity: i32) -> Option<Vec<u8>> {
            Some(identity.to_string().into_bytes())
        }

        fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
            let ordinal = u8::try_from(identity).ok()?;
            Some(TeamNumbers {
                word: u16::from_be_bytes([0x1F, ordinal]),
                global: 0,
            })
        }
    }

    /// A league of `clubs` rows, row `n` team `n`, its places by row.
    fn league(clubs: i16) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(clubs);
        for row in 0..usize::try_from(clubs).expect("a few") {
            competition.set_row(
                row,
                StandingsRow {
                    team: i32::try_from(row).expect("a few"),
                    line: Line::default(),
                },
            );
            competition.set_team_entry_offset(row, u16::try_from(row * ROW_LEN).expect("a few"));
        }
        competition
    }

    /// An early row of team `ordinal`'s, `points` points.
    fn early(ordinal: u8, points: u16) -> EarlyRow {
        EarlyRow {
            team: u16::from_be_bytes([0x1F, ordinal]),
            played: 2,
            won: 1,
            drawn: 0,
            lost: 1,
            scored: 3,
            conceded: 2,
            points,
        }
    }

    #[test]
    fn an_early_table_comes_back_place_by_place() {
        let mut state = PlayoffState {
            early: 2,
            ..PlayoffState::default()
        };
        state.early_tables[1] = EarlyTable {
            division: 3,
            count: 2,
            rows: [EarlyRow::default(); super::super::state::EARLY_ROWS],
        };
        state.early_tables[1].rows[0] = early(2, 9);
        state.early_tables[1].rows[1] = early(0, 6);
        let mut competition = league(3);
        state
            .restore_early_table(3, &mut competition, &Numbered)
            .expect("known teams");
        assert_eq!(competition.row(2).line.points, 9);
        assert_eq!(competition.row(0).line.points, 6);
        assert_eq!(competition.row(0).line.goals_against, 2);
        assert_eq!(competition.row(1).line, Line::default());
        assert_eq!(
            competition.team_entry_offset(0),
            u16::try_from(2 * ROW_LEN).expect("small")
        );
        assert_eq!(competition.team_entry_offset(1), 0);
        let before = competition.clone();
        state
            .restore_early_table(4, &mut competition, &Numbered)
            .expect("another division");
        assert_eq!(competition, before);
    }

    #[test]
    fn a_count_past_its_rows_reads_the_next_table_s() {
        let mut state = PlayoffState {
            early: 1,
            ..PlayoffState::default()
        };
        state.early_tables[0].division = 1;
        state.early_tables[0].count = 25;
        state.early_tables[1].rows[0] = early(24, 4);
        let mut competition = league(25);
        state
            .restore_early_table(1, &mut competition, &Numbered)
            .expect("known teams");
        assert_eq!(competition.row(24).line.points, 4);
        assert_eq!(
            competition.team_entry_offset(24),
            u16::try_from(24 * ROW_LEN).expect("small")
        );
    }

    #[test]
    fn an_unknown_team_is_an_error() {
        let mut state = PlayoffState {
            early: 1,
            ..PlayoffState::default()
        };
        state.early_tables[0].count = 1;
        state.early_tables[0].rows[0] = early(9, 1);
        let mut competition = league(1);
        competition.set_row(
            0,
            StandingsRow {
                team: -1,
                line: Line::default(),
            },
        );
        assert_eq!(
            state.restore_early_table(0, &mut competition, &Numbered),
            Err(PlayError::UnknownTeam(-1))
        );
    }

    #[test]
    fn an_italian_contest_is_its_kind() {
        assert_eq!(
            ItalianContest::UpperPlayOff.kind(),
            ContestKind::UpperPlayOff
        );
        assert_eq!(
            ItalianContest::UpperPlayOut.kind(),
            ContestKind::UpperPlayOut
        );
        assert_eq!(
            ItalianContest::LowerPlayOff.kind(),
            ContestKind::LowerPlayOff
        );
    }
}
