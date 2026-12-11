//! The SEASON WINNERS page's game side (upstream src/world_winners.c; the SWOS 96/97 Mod's
//! winners.py and gplay.c `gp_wn_c`): a title's winner this season from its source
//! ([`ThisSeason::winner`]); last season's from the record the season end writes
//! (`g_leagueWinners`: [`Winners::last_season`]), the division its page lists
//! ([`Winners::last_division`]) and whether it is last season's ([`Winners::last_known`]); the
//! record's season once the season is decided ([`Winners::season_decided`]) and its reset
//! ([`Winners::reset`]). The page itself (the contest viewed, its blocks and pages, the national
//! Super Cup's line, the menu) is the UI's.

use openswos_world_rules_resource::WinnersSource;

use super::league_playoffs::StageBanks;
use super::rules_library::{LAST_TIES, LEADER, PLAYED_IN, STAGE_TABLES, WINNER, Winners};
use super::running::{RunningCompetition, STANDINGS_ROWS};
use super::table::TableTeams;
use super::world_playoff::{ContestWinner, ItalianContest, PlayoffState, StageTitles, stage_title};

/// A state championship's winner not known yet (`winnerTeam`'s `0xFFFF`).
const NO_WINNER: u16 = 0xFFFF;

/// A stage title's days that never make it in progress (`ss`'s `0xFF`).
const NEVER: u8 = 0xFF;

/// The play-off's number's bits a title play-off's last ties' entry type keeps (`0x7F`).
const PLAY_OFF_BITS: u8 = 0x7F;

/// A title seed's rules that crown a club winning both tournaments (`title_double`): the first
/// rule's second tournament is stage table 3.
const RULE_ONE: u8 = 1;
/// The second rule's: its second tournament is stage table 1.
const RULE_TWO: u8 = 2;
/// The first rule's second tournament's stage table.
const RULE_ONE_CLOSING: usize = 3;
/// The second rule's.
const RULE_TWO_CLOSING: usize = 1;

/// A title's winner this season (`this_season`'s line).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SeasonWinner {
    /// The viewed table's 1st: its standings row's team (`teamSelOffset`), named as the table
    /// names it.
    Leader(i32),
    /// The team of this word (named as `GetTeamPointer` names it; a team not known: no line).
    Team(u16),
    /// Being played (`IN PROGRESS`).
    InProgress,
    /// Not begun (`TO BE PLAYED`).
    ToBePlayed,
}

/// What a title's winner this season is read of (`this_season`'s game).
pub struct ThisSeason<'a, T> {
    /// The contest viewed (`_diyCompetitionStart`).
    pub viewed: &'a RunningCompetition,
    /// Its teams (`diy_resolve_team`).
    pub teams: &'a T,
    /// The titles' country (`LeaguePlayoffs.country`): its stage bank's key.
    pub country: u8,
    /// The career club's team word (`_selTeamNumber`).
    pub manager: u16,
    /// The leagues' stage tables (`g_leagueStages`).
    pub banks: &'a StageBanks,
    /// The career club's contest (`g_worldPlayoff`).
    pub contest: &'a PlayoffState,
    /// Its play-off's spec (`k_spec`: [`spec_of`](super::world_playoff::spec_of) its country
    /// and play-off).
    pub spec: Option<&'a [u8]>,
    /// The stage titles (`g_worldStageTitle`).
    pub titles: &'a StageTitles,
    /// The world's seasons ended (`g_worldCups.seasons`).
    pub seasons: u8,
}

impl<T: TableTeams> ThisSeason<'_, T> {
    /// The winner of a title of source `source` this season, none for no line
    /// (`this_season`): a table's 1st once it has played its matches, else in progress or to be
    /// played; the state championship's winner, in progress once a row has played; the Italian
    /// rules' contest's; a stage table's 1st once the league has played its days (in progress
    /// before, from the first day); a stage title decided mid-season, or a play-off's (a title
    /// seed's: the club that won both tournaments without it; a tie's). A play-off not this
    /// season's is a line only in the career club's league (to be played, or in progress as the
    /// source's days say).
    #[must_use]
    pub fn winner(&self, source: WinnersSource) -> Option<SeasonWinner> {
        let progress = self.viewed.league_match_progress();
        let mut none = SeasonWinner::ToBePlayed;
        let contest = match source {
            WinnersSource::Table { matches, .. } => return self.table(matches),
            WinnersSource::StateChampionship => return Some(self.state_championship()),
            WinnersSource::Italian { contest } => {
                let result = ItalianContest::try_from(contest)
                    .map_or(ContestWinner::NoContest, |contest| {
                        self.contest.italian_result(contest)
                    });
                return match result {
                    ContestWinner::Decided(team) => Some(SeasonWinner::Team(team)),
                    ContestWinner::Playing => Some(SeasonWinner::InProgress),
                    ContestWinner::NoContest => None,
                };
            }
            WinnersSource::StageTable { table, days, .. } => {
                if progress >= u16::from(days) {
                    if let Some(team) = self.stage_leader(table) {
                        return Some(SeasonWinner::Team(team));
                    }
                } else if progress != 0 {
                    none = SeasonWinner::InProgress;
                }
                ContestWinner::NoContest
            }
            WinnersSource::StageTitle {
                stage,
                play_off,
                days,
            } => {
                if let Some(title) = stage_title(self.titles, i32::from(stage), self.seasons)
                    .filter(|title| u16::from(title.play_off) == u16::from(play_off) + 1)
                {
                    let [champion, _] = title.teams;
                    return Some(SeasonWinner::Team(champion));
                }
                let winner = self.winner_of(play_off, -1);
                if winner == ContestWinner::NoContest && days != NEVER && progress > u16::from(days)
                {
                    none = SeasonWinner::InProgress;
                }
                winner
            }
            WinnersSource::PlayOff { play_off } => self.winner_of(play_off, -1),
            WinnersSource::TitleSeed { rule, play_off } => match self.winner_of(play_off, -1) {
                ContestWinner::NoContest => self
                    .title_double(rule)
                    .map_or(ContestWinner::NoContest, ContestWinner::Decided),
                winner @ (ContestWinner::Playing | ContestWinner::Decided(_)) => winner,
            },
            WinnersSource::Tie { play_off, tie } => self.winner_of(play_off, i32::from(tie)),
        };
        match contest {
            ContestWinner::Decided(team) => Some(SeasonWinner::Team(team)),
            ContestWinner::Playing => Some(SeasonWinner::InProgress),
            ContestWinner::NoContest => self.is_row(self.manager).then_some(none),
        }
    }

    /// The table's 1st once it has played `matches` (its order's first entry's row), else in
    /// progress or to be played; none for a first entry that is no row's (upstream reads the
    /// bytes there as one).
    fn table(&self, matches: u8) -> Option<SeasonWinner> {
        // An entry past the image reads as none played (upstream reads past the competition).
        let played = self
            .viewed
            .played_at(usize::from(self.viewed.team_entry_offset(0)))
            .unwrap_or(0);
        if played >= u16::from(matches) {
            return self
                .viewed
                .standing(0)
                .map(|row| SeasonWinner::Leader(row.team));
        }
        Some(if played != 0 {
            SeasonWinner::InProgress
        } else {
            SeasonWinner::ToBePlayed
        })
    }

    /// The state championship's winner, else in progress once a row has played.
    fn state_championship(&self) -> SeasonWinner {
        let winner = self.viewed.winner_team();
        if winner != NO_WINNER {
            return SeasonWinner::Team(winner);
        }
        if (0..self.rows()).any(|index| self.viewed.row(index).line.played != 0) {
            SeasonWinner::InProgress
        } else {
            SeasonWinner::ToBePlayed
        }
    }

    /// The viewed contest's rows (`numTeams`, at most the 64).
    fn rows(&self) -> usize {
        usize::try_from(self.viewed.num_teams())
            .unwrap_or(0)
            .min(STANDINGS_ROWS)
    }

    /// Whether team word `team` is the viewed contest's (`is_row`: its rows in the table's
    /// order; an entry that is no row's none).
    fn is_row(&self, team: u16) -> bool {
        (0..self.rows()).any(|place| {
            self.viewed
                .standing(place)
                .and_then(|row| self.teams.numbers(row.team))
                .is_some_and(|numbers| numbers.word == team)
        })
    }

    /// Stage table `table`'s 1st, written this season, of the titles' country's bank.
    fn stage_leader(&self, table: u8) -> Option<u16> {
        let bank = self.banks.bank(self.country)?;
        let table = usize::from(table);
        (table < STAGE_TABLES && bank.fresh >> table & 1 != 0 && bank.counts[table] != 0)
            .then(|| bank.tables[table][0].team)
    }

    /// A title seed's champion without its play-off (`title_double`): the club 1st of both
    /// tournaments' stage tables under rule `rule`, both written this season; none under
    /// another rule.
    fn title_double(&self, rule: u8) -> Option<u16> {
        let closing = match rule {
            RULE_ONE => RULE_ONE_CLOSING,
            RULE_TWO => RULE_TWO_CLOSING,
            _ => return None,
        };
        let bank = self.banks.bank(self.country)?;
        let opening = bank.tables[0][0].team;
        (bank.fresh & 1 != 0
            && bank.fresh >> closing & 1 != 0
            && bank.counts[0] != 0
            && bank.counts[closing] != 0
            && opening == bank.tables[closing][0].team)
            .then_some(opening)
    }

    /// Tie `tie`'s winner of play-off `play_off`'s contest, a negative tie the last round's
    /// last (`WorldPlayoff_WinnerOf`).
    fn winner_of(&self, play_off: u8, tie: i32) -> ContestWinner {
        self.contest
            .winner_of(i32::from(play_off), tie, self.seasons, self.spec)
    }
}

impl Winners {
    /// The record's season set once the season end wrote it, `seasons` the world's seasons
    /// ended (`WorldWinners_SeasonDecided`).
    pub fn season_decided(&mut self, seasons: u8) {
        if self.fresh != 0 {
            self.season = seasons.wrapping_add(1);
            self.fresh = 0;
        }
    }

    /// Every entry and the season cleared (`WorldWinners_Reset`: a new career, a save loaded).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Whether the record is last season's, `seasons` the world's seasons ended (`last_known`).
    #[must_use]
    pub fn last_known(&self, seasons: u8) -> bool {
        self.season != 0 && self.season.wrapping_add(1) == seasons.wrapping_add(1)
    }

    /// The division the last season's page lists: the one the career club played in, its last
    /// entry's, else `viewed` (the division viewed). Upstream reads the count's entries past the
    /// 40 too: none past them here (the season end writes at most 40).
    #[must_use]
    pub fn last_division(&self, viewed: u8) -> u8 {
        self.entries
            .iter()
            .take(usize::from(self.count))
            .rev()
            .find(|entry| entry.kind == PLAYED_IN)
            .map_or(viewed, |entry| entry.index)
    }

    /// Last season's winner of a title of source `source` (`last_season`): a division's 1st
    /// for a table's, a play-off's winner for a play-off's, a stage title's or a title seed's,
    /// a title play-off's tie's for a tie's; none for another source or none recorded.
    #[must_use]
    pub fn last_season(&self, source: WinnersSource) -> Option<u16> {
        let (kind, index) = match source {
            WinnersSource::PlayOff { play_off }
            | WinnersSource::StageTitle { play_off, .. }
            | WinnersSource::TitleSeed { play_off, .. } => (WINNER, play_off),
            WinnersSource::Tie { play_off, tie } => (LAST_TIES | play_off & PLAY_OFF_BITS, tie),
            WinnersSource::Table { index, .. } | WinnersSource::StageTable { index, .. } => {
                (LEADER, index)
            }
            WinnersSource::Italian { .. } | WinnersSource::StateChampionship => return None,
        };
        self.entries
            .iter()
            .take(usize::from(self.count))
            .find(|entry| entry.kind == kind && entry.index == index)
            .map(|entry| entry.team)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::competition::rules_library::{Row, WinnersEntry};
    use crate::competition::running::{ROW_LEN, StandingsRow};
    use crate::competition::table::{Line, TeamNumbers};
    use crate::competition::world_playoff::{ContestKind, StageTitle};

    /// The titles' country.
    const COUNTRY: u8 = 8;

    /// The career club's word.
    const MANAGER: u16 = 0x0801;

    /// The teams, by identity: identity `k`'s word `0x0801 + k`.
    fn teams(identity: i32) -> Option<TeamNumbers> {
        let index = u16::try_from(identity).ok()?;
        Some(TeamNumbers {
            word: MANAGER + index,
            global: index,
        })
    }

    /// The teams as a table reads them.
    struct Teams;

    impl TableTeams for Teams {
        fn name(&self, _identity: i32) -> Option<Vec<u8>> {
            None
        }

        fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
            teams(identity)
        }
    }

    /// A league of `rows` clubs, row `k` at place `k`, each having played `played`, its
    /// progress `progress`.
    fn league(rows: u8, played: u16, progress: u16) -> RunningCompetition {
        let mut league = RunningCompetition::default();
        league.set_num_teams(i16::from(rows));
        league.set_league_match_progress(progress);
        league.set_winner_team(NO_WINNER);
        for index in 0..usize::from(rows) {
            league.set_row(
                index,
                StandingsRow {
                    team: i32::try_from(index).expect("a row"),
                    line: Line {
                        played,
                        ..Line::default()
                    },
                },
            );
            league.set_team_entry_offset(index, u16::try_from(index * ROW_LEN).expect("an offset"));
        }
        league
    }

    /// The game around `viewed`: no bank, no contest, no stage title, three seasons ended.
    struct Game {
        viewed: RunningCompetition,
        banks: StageBanks,
        contest: PlayoffState,
        titles: StageTitles,
    }

    impl Game {
        fn of(viewed: RunningCompetition) -> Self {
            Self {
                viewed,
                banks: StageBanks::default(),
                contest: PlayoffState::default(),
                titles: StageTitles::default(),
            }
        }

        fn winner(&self, source: &str) -> Option<SeasonWinner> {
            ThisSeason {
                viewed: &self.viewed,
                teams: &Teams,
                country: COUNTRY,
                manager: MANAGER,
                banks: &self.banks,
                contest: &self.contest,
                spec: None,
                titles: &self.titles,
                seasons: 3,
            }
            .winner(WinnersSource::try_from(source).expect("a source"))
        }
    }

    #[test]
    fn a_table_s_1st_once_it_has_played_its_matches() {
        assert_eq!(
            Game::of(league(4, 0, 0)).winner("L0201"),
            Some(SeasonWinner::ToBePlayed)
        );
        assert_eq!(
            Game::of(league(4, 1, 1)).winner("L0201"),
            Some(SeasonWinner::InProgress)
        );
        let mut viewed = league(4, 2, 2);
        viewed.set_team_entry_offset(0, u16::try_from(2 * ROW_LEN).expect("an offset"));
        assert_eq!(
            Game::of(viewed).winner("L0201"),
            Some(SeasonWinner::Leader(2))
        );
    }

    #[test]
    fn the_state_championship_s_winner_or_its_progress() {
        let mut viewed = league(4, 0, 0);
        assert_eq!(
            Game::of(viewed.clone()).winner("C"),
            Some(SeasonWinner::ToBePlayed)
        );
        let mut row = viewed.row(3);
        row.line.played = 1;
        viewed.set_row(3, row);
        assert_eq!(
            Game::of(viewed.clone()).winner("C"),
            Some(SeasonWinner::InProgress)
        );
        viewed.set_winner_team(0x2001);
        assert_eq!(
            Game::of(viewed).winner("C"),
            Some(SeasonWinner::Team(0x2001))
        );
    }

    #[test]
    fn a_play_off_not_this_season_s_is_a_line_only_in_the_career_club_s_league() {
        assert_eq!(
            Game::of(league(4, 0, 0)).winner("K00"),
            Some(SeasonWinner::ToBePlayed)
        );
        let mut viewed = league(4, 0, 0);
        viewed.set_row(
            0,
            StandingsRow {
                team: 7,
                line: Line::default(),
            },
        );
        assert_eq!(Game::of(viewed).winner("K00"), None, "no row the manager's");
        assert_eq!(Game::of(league(4, 0, 0)).winner("P2"), None);
    }

    #[test]
    fn a_stage_table_s_1st_once_the_league_has_played_its_days() {
        let mut game = Game::of(league(4, 1, 3));
        assert_eq!(game.winner("S20400"), Some(SeasonWinner::InProgress));
        assert_eq!(game.winner("S20300"), Some(SeasonWinner::ToBePlayed));
        let bank = game.banks.bank_mut(0);
        bank.used = 1;
        bank.key = COUNTRY;
        bank.fresh = 0b100;
        bank.counts[2] = 2;
        bank.tables[2][0] = Row {
            team: 0x0805,
            ..Row::default()
        };
        assert_eq!(game.winner("S20300"), Some(SeasonWinner::Team(0x0805)));
        assert_eq!(game.winner("S10300"), Some(SeasonWinner::ToBePlayed));
    }

    #[test]
    fn a_stage_title_decided_mid_season_or_in_progress_after_its_days() {
        let mut game = Game::of(league(4, 1, 5));
        assert_eq!(game.winner("D00104"), Some(SeasonWinner::InProgress));
        assert_eq!(game.winner("D00105"), Some(SeasonWinner::ToBePlayed));
        assert_eq!(game.winner("D001FF"), Some(SeasonWinner::ToBePlayed));
        game.titles[0] = StageTitle {
            season: 4,
            done: 1,
            teams: [0x0806, 0x0807],
            play_off: 2,
            ..StageTitle::default()
        };
        assert_eq!(game.winner("D00105"), Some(SeasonWinner::Team(0x0806)));
        assert_eq!(game.winner("D00205"), Some(SeasonWinner::ToBePlayed));
    }

    #[test]
    fn a_title_seed_crowns_the_club_that_won_both_tournaments() {
        let mut game = Game::of(league(4, 1, 5));
        let bank = game.banks.bank_mut(0);
        bank.used = 1;
        bank.key = COUNTRY;
        bank.fresh = 0b1011;
        bank.counts = [2, 2, 0, 2];
        bank.tables[0][0].team = 0x0803;
        bank.tables[1][0].team = 0x0803;
        bank.tables[3][0].team = 0x0804;
        assert_eq!(game.winner("Q200"), Some(SeasonWinner::Team(0x0803)));
        assert_eq!(game.winner("Q100"), Some(SeasonWinner::ToBePlayed));
        assert_eq!(game.winner("Q300"), Some(SeasonWinner::ToBePlayed));
    }

    #[test]
    fn the_italian_rules_contest_s_winner() {
        let mut game = Game::of(league(4, 0, 0));
        game.contest.kind = Some(ContestKind::UpperPlayOut);
        game.contest.entrants[0].team = 0x0802;
        game.contest.entrants[1].team = 0x0803;
        assert_eq!(game.winner("P2"), Some(SeasonWinner::InProgress));
        game.contest.winner = 0x0802;
        assert_eq!(game.winner("P2"), Some(SeasonWinner::Team(0x0803)));
        assert_eq!(game.winner("P1"), None);
        assert_eq!(game.winner("P0"), None);
    }

    /// A record of `entries`, last season's of three seasons ended.
    fn record(entries: &[(u8, u8, u16)]) -> Winners {
        let mut winners = Winners {
            season: 3,
            count: u8::try_from(entries.len()).expect("a few"),
            ..Winners::default()
        };
        for (entry, &(kind, index, team)) in winners.entries.iter_mut().zip(entries) {
            *entry = WinnersEntry { kind, index, team };
        }
        winners
    }

    #[test]
    fn last_season_s_winners_by_their_entries() {
        let winners = record(&[
            (PLAYED_IN, 1, MANAGER),
            (LEADER, 1, 0x0802),
            (WINNER, 0, 0x0803),
            (LAST_TIES, 0x0E, 0x0804),
            (WINNER, 0, 0x0805),
            (PLAYED_IN, 2, MANAGER),
        ]);
        let last =
            |source: &str| winners.last_season(WinnersSource::try_from(source).expect("a source"));
        assert_eq!(last("L2E01"), Some(0x0802));
        assert_eq!(last("S22C01"), Some(0x0802));
        assert_eq!(last("K00"), Some(0x0803), "the first entry");
        assert_eq!(last("D20005"), Some(0x0803));
        assert_eq!(last("Q100"), Some(0x0803));
        assert_eq!(last("T800E"), Some(0x0804), "the play-off's low bits");
        assert_eq!(last("K01"), None);
        assert_eq!(last("P1"), None);
        assert_eq!(last("C"), None);
        assert_eq!(winners.last_division(0), 2, "the last entry's");
        assert_eq!(record(&[]).last_division(4), 4);
        let mut short = winners.clone();
        short.count = 1;
        assert_eq!(
            short.last_season(WinnersSource::PlayOff { play_off: 0 }),
            None
        );
    }

    #[test]
    fn the_record_is_last_season_s_once_decided() {
        let mut winners = record(&[(WINNER, 0, 0x0803)]);
        assert!(winners.last_known(3));
        assert!(!winners.last_known(2));
        winners.season_decided(7);
        assert_eq!(winners.season, 3, "not written this season");
        winners.fresh = 1;
        winners.season_decided(u8::MAX);
        assert_eq!((winners.season, winners.fresh), (0, 0), "wrapped");
        assert!(!winners.last_known(u8::MAX), "season 0: none");
        winners.reset();
        assert_eq!(winners, Winners::default());
    }
}
