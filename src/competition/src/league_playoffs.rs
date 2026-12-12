//! A world's play-offs and play-outs at the season end (upstream src/league_playoffs.c, the
//! game's side of the rules library): a league's stage tables, kept through the season
//! (docs/PLAN.md M5 #9b3: `LeaguePlayoffs_StageTable`, `LeaguePlayoffs_KeepStage`,
//! `LeaguePlayoffs_ResetStages`: the Mod's `GP_SS` banks, gplay.c `gp_stage`, `gp_keep`), which
//! a split league's stages write ([`league::split`](super::league::split)) and the season end
//! reads; each league's rules (M5 #9b5a: `rules/league_playoffs.json`, upstream
//! `LeaguePlayoffs`, as the rules library's [`League`], `league_of`); the season end itself
//! comes with M5 #9b5.

pub mod season_end;

use openswos_common::{Shared, TeamFileNumber};
use openswos_world_rules_resource::PlayoffLeague;

use super::league::{PlayError, place_row};
use super::rules_library::{
    CLUBS, FixedTiers, League, PromedioSeed, Row, STAGE_TABLES, SecondTeam, SecondTeams, StageBank,
};
use super::running::RunningCompetition;
use super::table::TableTeams;

/// The banks of stage tables (`LEAGUE_STAGE_BANKS`): one a league that keeps them.
pub const STAGE_BANKS: usize = 24;

/// The clubs a kept table holds at most (the Mod's keep block holds 21).
const KEPT_CLUBS: usize = 21;

/// The clubs a kept table holds at least.
const KEPT_FEWEST: usize = 2;

/// The annual table's index among a bank's (`r[2]`): the season's stage tables summed.
const ANNUAL: usize = 2;

/// A league's play-off rules (`rules/league_playoffs.json`, upstream `LeaguePlayoffs`): as the
/// rules library reads them (upstream `league_of`), and as its file states them (what the game
/// shows of them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayoffRules {
    /// Its country.
    country: TeamFileNumber,
    /// Its rules, the library's.
    league: League,
    /// Its file's.
    data: PlayoffLeague,
}

/// The play-off rules of `country`'s league among `leagues`', none for none. Faithful to the
/// original: of two of one country the last (upstream `playoffs_of`).
#[must_use]
pub fn rules_of(leagues: &[PlayoffRules], country: TeamFileNumber) -> Option<&PlayoffRules> {
    leagues
        .iter()
        .rev()
        .find(|rules| rules.country() == country)
}

impl PlayoffRules {
    /// The rules of `data`, its league's first global number `base` (upstream
    /// `_teamsCountryNumbers[country]`), made the rules library's as upstream's `league_of`
    /// makes them: a team word's file in its high byte, the second teams' words none (the rows
    /// carry their global numbers), the promedio's clubs by their global numbers.
    #[must_use]
    pub fn of(data: PlayoffLeague, base: u16) -> Self {
        let league = League {
            divisions: data.divisions,
            promoted: data.promoted.clone(),
            relegated: data.relegated.clone(),
            second_teams: SecondTeams {
                teams: data
                    .second_teams
                    .iter()
                    .map(|team| SecondTeam {
                        team: team.ordinal,
                        first: team.first,
                    })
                    .collect(),
                top: data.second_top,
                play_offs: data.second_play_offs,
                leave_lowest: data.second_leave_lowest,
                words: None,
            },
            fixed_tiers: data.fixed_tiers.map(|tiers| FixedTiers {
                upper: tiers.upper,
                lower_first: tiers.lower_first,
                lower_groups: tiers.lower_groups,
            }),
            spec: data.spec.clone(),
            promedio_seeds: data
                .promedio
                .iter()
                .map(|club| PromedioSeed {
                    glob: base.wrapping_add(u16::from(club.ordinal)),
                    points_two: club.points[0],
                    points_one: club.points[1],
                    matches_two: club.matches[0],
                    matches_one: club.matches[1],
                })
                .collect(),
            team_file_high: true,
        };
        Self {
            country: TeamFileNumber(data.country),
            league,
            data,
        }
    }

    /// Its country.
    #[must_use]
    pub fn country(&self) -> TeamFileNumber {
        self.country
    }

    /// Its rules, as the rules library reads them.
    #[must_use]
    pub fn league(&self) -> &League {
        &self.league
    }

    /// Its rules as its file states them.
    #[must_use]
    pub fn data(&self) -> &PlayoffLeague {
        &self.data
    }
}

/// Every league's stage tables (`g_leagueStages`), kept through the seasons and saved with the
/// career: a bank a country, made as its first table is kept, while one is free.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StageBanks {
    /// The banks made so far, at most [`STAGE_BANKS`]: those after them free.
    banks: Shared<Vec<StageBank>>,
}

impl StageBanks {
    /// The banks made so far, in their order: those after them, to [`STAGE_BANKS`], free.
    #[must_use]
    pub fn banks(&self) -> &[StageBank] {
        &self.banks
    }

    /// Bank `index`, to restore a saved one.
    ///
    /// # Panics
    ///
    /// When `index` is past the [`STAGE_BANKS`].
    pub fn bank_mut(&mut self, index: usize) -> &mut StageBank {
        assert!(index < STAGE_BANKS, "a bank past the table");
        if self.banks.len() <= index {
            self.banks.resize(index + 1, StageBank::default());
        }
        &mut self.banks[index]
    }

    /// Every bank free again (upstream `LeaguePlayoffs_ResetStages`, a new career's; its
    /// promedio's history is the season end's).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The bank of `country`'s league, if it has one (upstream `bank_of`, not made).
    #[must_use]
    pub fn bank(&self, country: u8) -> Option<&StageBank> {
        self.banks
            .iter()
            .find(|bank| bank.used != 0 && bank.key == country)
    }

    /// The bank of `country`'s league, if it has one, to change (upstream `bank_of`, not made).
    pub fn found_mut(&mut self, country: u8) -> Option<&mut StageBank> {
        self.banks
            .iter_mut()
            .find(|bank| bank.used != 0 && bank.key == country)
    }

    /// The bank of `country`'s league, made in the first free one (cleared) when it has none
    /// (upstream `bank_of`, made); none when every bank is taken.
    fn made(&mut self, country: u8) -> Option<&mut StageBank> {
        let index = self
            .banks
            .iter()
            .position(|bank| bank.used != 0 && bank.key == country)
            .or_else(|| self.banks.iter().position(|bank| bank.used == 0))
            .or_else(|| Some(self.banks.len()).filter(|&made| made < STAGE_BANKS))?;
        let bank = self.bank_mut(index);
        if bank.used == 0 {
            *bank = StageBank::default();
            bank.used = 1;
            bank.key = country;
        }
        Some(bank)
    }

    /// Stage table `stage` of `country`'s league kept from the table of `competition`, place by
    /// place (upstream `LeaguePlayoffs_StageTable`, gplay.c `gp_stage`): its bank made first,
    /// nothing kept for a table past the bank's or a league of no clubs or of more than a table
    /// holds. An `annual` stage after the first also makes the annual table (table 2): the
    /// first stage's rows, each club's figures of every other table of this season of as many
    /// clubs added, by points, goal difference, goals (the earlier order on a tie).
    ///
    /// # Errors
    ///
    /// [`PlayError`] when a place is past the order, its entry no row's, or its team has no
    /// numbers in `teams`.
    pub(crate) fn stage_table(
        &mut self,
        competition: &RunningCompetition,
        teams: &(impl TableTeams + ?Sized),
        country: u8,
        stage: usize,
        annual: bool,
    ) -> Result<(), PlayError> {
        let clubs = competition.num_teams();
        let Some(bank) = self.made(country) else {
            return Ok(());
        };
        let Ok(count) = usize::try_from(clubs) else {
            return Ok(());
        };
        if stage >= STAGE_TABLES || count == 0 || count > CLUBS {
            return Ok(());
        }
        let rows = table_rows(competition, teams, count)?;
        bank.tables[stage][..count].copy_from_slice(&rows);
        let [counted, ..] = count.to_le_bytes();
        bank.counts[stage] = counted;
        bank.fresh |= 1 << stage;
        if !annual || stage == 0 || usize::from(bank.counts[0]) != count {
            return Ok(());
        }
        let mut sum: Vec<Row> = bank.tables[0][..count].to_vec();
        for table in 1..STAGE_TABLES {
            if table == ANNUAL
                || bank.fresh & (1 << table) == 0
                || usize::from(bank.counts[table]) != count
            {
                continue;
            }
            for row in &mut sum {
                for other in bank.tables[table][..count]
                    .iter()
                    .filter(|other| other.glob == row.glob)
                {
                    row.won = row.won.wrapping_add(other.won);
                    row.goals_for = row.goals_for.wrapping_add(other.goals_for);
                    row.goals_against = row.goals_against.wrapping_add(other.goals_against);
                    row.points = row.points.wrapping_add(other.points);
                }
            }
        }
        for place in 1..count {
            for at in (1..=place).rev() {
                if !above(&sum[at], &sum[at - 1]) {
                    break;
                }
                sum.swap(at, at - 1);
            }
        }
        bank.tables[ANNUAL][..count].copy_from_slice(&sum);
        bank.counts[ANNUAL] = counted;
        bank.fresh |= 1 << ANNUAL;
        Ok(())
    }

    /// `country`'s league's table kept as its 'keep' stage starts (upstream
    /// `LeaguePlayoffs_KeepStage`, gplay.c `gp_keep`: Malta's Opening Round, its title
    /// play-off's seeds), division `division`'s: its bank made first, its places and points
    /// alone (the Mod's keep block holds no more), a league of 2 to 21 clubs.
    ///
    /// # Errors
    ///
    /// [`PlayError`] when a place is past the order, its entry no row's, or its team has no
    /// numbers in `teams`.
    pub(crate) fn keep_stage(
        &mut self,
        competition: &RunningCompetition,
        teams: &(impl TableTeams + ?Sized),
        country: u8,
        division: u8,
    ) -> Result<(), PlayError> {
        let clubs = competition.num_teams();
        let Some(bank) = self.made(country) else {
            return Ok(());
        };
        let Ok(count) = usize::try_from(clubs) else {
            return Ok(());
        };
        if !(KEPT_FEWEST..=KEPT_CLUBS).contains(&count) {
            return Ok(());
        }
        let rows = table_rows(competition, teams, count)?;
        for (kept, row) in bank.kept.iter_mut().zip(rows) {
            *kept = Row {
                team: row.team,
                glob: row.glob,
                won: 0,
                goals_for: 0,
                goals_against: 0,
                points: row.points,
            };
        }
        bank.kept_division = division;
        let [counted, ..] = count.to_le_bytes();
        bank.kept_count = counted;
        Ok(())
    }
}

/// Whether `row` goes above `before` in the annual table: more points, else a better goal
/// difference, else more goals.
fn above(row: &Row, before: &Row) -> bool {
    let points = i32::from(row.points) - i32::from(before.points);
    let difference = |row: &Row| i32::from(row.goals_for) - i32::from(row.goals_against);
    let goals = difference(row) - difference(before);
    points > 0 || (points == 0 && (goals > 0 || (goals == 0 && row.goals_for > before.goals_for)))
}

/// The first `count` places of `competition`'s table as kept rows (upstream `table_row`): each
/// place's team (its numbers from `teams`), its wins, goals and points.
///
/// # Errors
///
/// [`PlayError`] when a place is past the order, its entry no row's, or its team has no
/// numbers in `teams`.
pub(crate) fn table_rows(
    competition: &RunningCompetition,
    teams: &(impl TableTeams + ?Sized),
    count: usize,
) -> Result<Vec<Row>, PlayError> {
    (0..count)
        .map(|place| {
            let standings = competition.row(place_row(competition, place)?);
            let numbers = teams
                .numbers(standings.team)
                .ok_or(PlayError::UnknownTeam(standings.team))?;
            Ok(Row {
                team: numbers.word,
                glob: numbers.global,
                won: standings.line.won,
                goals_for: standings.line.goals_for,
                goals_against: standings.line.goals_against,
                points: standings.line.points,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::running::StandingsRow;
    use crate::table::{Line, TeamNumbers};

    /// Row `n`'s team `n` of team file 31, its global number 100 past it.
    pub(super) struct Numbered;

    impl TableTeams for Numbered {
        fn name(&self, identity: i32) -> Option<Vec<u8>> {
            Some(identity.to_string().into_bytes())
        }

        fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
            let ordinal = u8::try_from(identity).ok()?;
            Some(TeamNumbers {
                word: u16::from_be_bytes([31, ordinal]),
                global: 100 + u16::from(ordinal),
            })
        }
    }

    /// A league of `lines.len()` clubs, row `n` the team `n` with its line `lines[n]`, the
    /// places in `order`.
    pub(super) fn league(lines: &[(u16, u16, u16, u16)], order: &[u16]) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(i16::try_from(lines.len()).expect("a few"));
        for (row, &(won, goals_for, goals_against, points)) in lines.iter().enumerate() {
            competition.set_row(
                row,
                StandingsRow {
                    team: i32::try_from(row).expect("a few"),
                    line: Line {
                        played: 0,
                        won,
                        drawn: 0,
                        lost: 0,
                        goals_for,
                        goals_against,
                        points,
                    },
                },
            );
        }
        for (place, &row) in order.iter().enumerate() {
            competition.set_team_entry_offset(place, row * 18);
        }
        competition
    }

    /// The global numbers of a bank's table `table`, place by place.
    fn globs(bank: &StageBank, table: usize) -> Vec<u16> {
        bank.tables[table][..usize::from(bank.counts[table])]
            .iter()
            .map(|row| row.glob)
            .collect()
    }

    #[test]
    fn a_league_s_rules_are_its_data_s_its_promedio_by_global_number() {
        let data = PlayoffLeague {
            country: 31,
            divisions: 2,
            promoted: vec![0, 2],
            relegated: vec![3, 0],
            fixed_tiers: Some(openswos_world_rules_resource::FixedTiers {
                upper: 1,
                lower_first: 2,
                lower_groups: 3,
            }),
            spec: Some(vec![1, 2, 0]),
            second_teams: vec![openswos_world_rules_resource::SecondTeam {
                ordinal: 40,
                first: Some(4),
            }],
            second_top: Some(1),
            second_play_offs: true,
            second_leave_lowest: true,
            play_offs: Vec::new(),
            combined: None,
            winners: Vec::new(),
            promedio: vec![openswos_world_rules_resource::PromedioClub {
                ordinal: 7,
                points: [50, 60],
                matches: [38, 27],
            }],
        };
        let rules = PlayoffRules::of(data, 1000);
        assert_eq!(rules.country(), TeamFileNumber(31));
        let league = rules.league();
        assert_eq!(
            (
                league.divisions,
                &league.promoted[..],
                &league.relegated[..]
            ),
            (2, &[0, 2][..], &[3, 0][..])
        );
        assert_eq!(
            league.fixed_tiers,
            Some(FixedTiers {
                upper: 1,
                lower_first: 2,
                lower_groups: 3
            })
        );
        assert_eq!(league.spec.as_deref(), Some(&[1, 2, 0][..]));
        let seconds = &league.second_teams;
        assert_eq!(
            seconds.teams,
            [SecondTeam {
                team: 40,
                first: Some(4)
            }]
        );
        assert_eq!(
            (
                seconds.top,
                seconds.play_offs,
                seconds.leave_lowest,
                seconds.words.as_deref()
            ),
            (Some(1), true, true, None)
        );
        assert_eq!(
            league.promedio_seeds,
            [PromedioSeed {
                glob: 1007,
                points_two: 50,
                points_one: 60,
                matches_two: 38,
                matches_one: 27,
            }]
        );
        assert!(league.team_file_high);
    }

    #[test]
    fn a_stage_table_is_kept_place_by_place_in_its_country_s_bank() {
        let competition = league(&[(1, 2, 3, 4), (5, 6, 7, 8), (0, 0, 0, 0)], &[1, 2, 0]);
        let mut banks = StageBanks::default();
        banks
            .stage_table(&competition, &Numbered, 31, 1, false)
            .expect("kept");
        let bank = banks.bank(31).expect("made");
        assert_eq!((bank.used, bank.key, bank.fresh), (1, 31, 0b10));
        assert_eq!(globs(bank, 1), [101, 102, 100]);
        assert_eq!(
            bank.tables[1][0],
            Row {
                team: 0x1F01,
                glob: 101,
                won: 5,
                goals_for: 6,
                goals_against: 7,
                points: 8
            }
        );
        assert_eq!(banks.banks()[0].key, 31, "the first free bank");
        assert!(banks.bank(32).is_none());
        // The same country's bank again; another's in the next.
        banks
            .stage_table(&competition, &Numbered, 31, 0, false)
            .expect("kept");
        banks
            .stage_table(&competition, &Numbered, 7, 0, false)
            .expect("kept");
        assert_eq!(banks.bank(31).map(|bank| bank.fresh), Some(0b11));
        assert_eq!(banks.banks()[1].key, 7);
        banks.reset();
        assert_eq!(banks, StageBanks::default());
    }

    #[test]
    fn no_table_past_the_bank_s_or_of_no_or_too_many_clubs_is_kept() {
        let competition = league(&[(1, 2, 3, 4), (5, 6, 7, 8)], &[0, 1]);
        let mut banks = StageBanks::default();
        banks
            .stage_table(&competition, &Numbered, 31, STAGE_TABLES, false)
            .expect("none");
        // Made, empty.
        let bank = banks.bank(31).expect("made");
        assert_eq!((bank.fresh, bank.counts), (0, [0; STAGE_TABLES]));
        for clubs in [0, -2, 33] {
            let mut competition = competition.clone();
            competition.set_num_teams(clubs);
            banks
                .stage_table(&competition, &Numbered, 31, 0, false)
                .expect("none");
            assert_eq!(
                banks.bank(31).map(|bank| bank.fresh),
                Some(0),
                "{clubs} clubs"
            );
        }
        // Every bank taken: none kept.
        for country in 0..u8::try_from(STAGE_BANKS).expect("24") {
            banks
                .stage_table(&competition, &Numbered, country + 40, 0, false)
                .expect("kept");
        }
        banks
            .stage_table(&competition, &Numbered, 99, 0, false)
            .expect("no room");
        assert!(banks.bank(99).is_none());
        // A bank freed (country 40's, its table 0 kept) and made again is cleared.
        banks.bank_mut(1).used = 0;
        banks
            .stage_table(&competition, &Numbered, 99, 1, false)
            .expect("kept");
        let bank = banks.bank(99).expect("made");
        assert_eq!((bank.fresh, bank.counts[0]), (0b10, 0));
        assert_eq!(banks.banks()[1].key, 99);
    }

    #[test]
    fn a_free_bank_is_none_s_whatever_its_key() {
        let competition = league(&[(1, 2, 3, 4), (5, 6, 7, 8)], &[0, 1]);
        let mut banks = StageBanks::default();
        for country in [5, 31] {
            banks
                .stage_table(&competition, &Numbered, country, 0, false)
                .expect("kept");
        }
        // Both freed: 31's key left in bank 1; 31's next table in the first free bank.
        banks.bank_mut(0).used = 0;
        banks.bank_mut(1).used = 0;
        assert!(banks.bank(31).is_none());
        banks
            .stage_table(&competition, &Numbered, 31, 2, false)
            .expect("kept");
        assert_eq!((banks.banks()[0].key, banks.banks()[0].fresh), (31, 0b100));
        assert_eq!(banks.banks()[1].used, 0);
    }

    #[test]
    fn the_annual_table_sums_the_season_s_stage_tables_of_as_many_clubs() {
        let mut banks = StageBanks::default();
        // Stage 0: row 0 6 points, row 1 3, row 2 3 (a better difference), row 3 0.
        let first = league(
            &[(2, 4, 0, 6), (1, 1, 1, 3), (1, 2, 0, 3), (0, 0, 5, 0)],
            &[0, 2, 1, 3],
        );
        banks
            .stage_table(&first, &Numbered, 31, 0, false)
            .expect("kept");
        // Table 3 this season, of three clubs: not summed; table 2 never.
        let three = league(&[(9, 9, 0, 27), (0, 0, 0, 0), (0, 0, 0, 0)], &[0, 1, 2]);
        banks
            .stage_table(&three, &Numbered, 31, 3, false)
            .expect("kept");
        // Stage 1: row 3 9 points, row 1 1.
        let second = league(
            &[(0, 0, 3, 0), (0, 1, 1, 1), (0, 0, 2, 0), (3, 6, 0, 9)],
            &[3, 1, 0, 2],
        );
        banks
            .stage_table(&second, &Numbered, 31, 1, true)
            .expect("kept");
        let bank = banks.bank(31).expect("made");
        assert_eq!(bank.fresh, 0b1111);
        // Row 3 9 points; row 0 6; rows 1 and 2 4 and 3, then 2 by its difference.
        assert_eq!(globs(bank, ANNUAL), [103, 100, 101, 102]);
        assert_eq!(
            (
                bank.tables[ANNUAL][0].won,
                bank.tables[ANNUAL][0].goals_against
            ),
            (3, 5)
        );
        // Made again: the annual table not summed into itself.
        let before = bank.tables[ANNUAL];
        banks
            .stage_table(&second, &Numbered, 31, 1, true)
            .expect("kept");
        assert_eq!(banks.bank(31).map(|bank| bank.tables[ANNUAL]), Some(before));
        // Not annual, the first stage, or its first table of other clubs: none made.
        let mut fresh = StageBanks::default();
        fresh
            .stage_table(&first, &Numbered, 31, 0, true)
            .expect("kept");
        fresh
            .stage_table(&three, &Numbered, 31, 1, true)
            .expect("kept");
        fresh
            .stage_table(&second, &Numbered, 31, 3, false)
            .expect("kept");
        assert_eq!(fresh.bank(31).map(|bank| bank.fresh), Some(0b1011));
    }

    #[test]
    fn a_tie_in_the_annual_table_keeps_the_earlier_order() {
        // Equal points, difference and goals: the first stage's order kept; more goals first.
        let lines = [(0, 1, 1, 1), (0, 1, 1, 1), (0, 2, 2, 1)];
        let mut banks = StageBanks::default();
        banks
            .stage_table(&league(&lines, &[1, 0, 2]), &Numbered, 31, 0, false)
            .expect("kept");
        banks
            .stage_table(&league(&lines, &[0, 1, 2]), &Numbered, 31, 1, true)
            .expect("kept");
        let bank = banks.bank(31).expect("made");
        assert_eq!(globs(bank, ANNUAL), [102, 101, 100]);
    }

    #[test]
    fn a_keep_stage_keeps_its_places_and_points_of_2_to_21_clubs() {
        let competition = league(&[(1, 2, 3, 4), (5, 6, 7, 8)], &[1, 0]);
        let mut banks = StageBanks::default();
        banks
            .keep_stage(&competition, &Numbered, 31, 3)
            .expect("kept");
        let bank = banks.bank(31).expect("made");
        assert_eq!((bank.kept_division, bank.kept_count), (3, 2));
        assert_eq!(
            bank.kept[0],
            Row {
                team: 0x1F01,
                glob: 101,
                won: 0,
                goals_for: 0,
                goals_against: 0,
                points: 8
            }
        );
        for clubs in [1, 22] {
            let mut competition = competition.clone();
            competition.set_num_teams(clubs);
            let mut banks = StageBanks::default();
            banks
                .keep_stage(&competition, &Numbered, 31, 3)
                .expect("none");
            assert_eq!(
                banks.bank(31).map(|bank| bank.kept_count),
                Some(0),
                "{clubs}"
            );
        }
        let mut most = league(&[(0, 0, 0, 0); 21], &(0..21).collect::<Vec<_>>());
        banks.keep_stage(&most, &Numbered, 31, 0).expect("kept");
        assert_eq!(banks.bank(31).map(|bank| bank.kept_count), Some(21));
        most.set_num_teams(2);
        banks.keep_stage(&most, &Numbered, 31, 0).expect("kept");
        assert_eq!(banks.bank(31).map(|bank| bank.kept_count), Some(2));
    }

    #[test]
    fn a_kept_table_s_team_needs_its_numbers_and_a_place_its_row() {
        let competition = league(&[(1, 2, 3, 4), (5, 6, 7, 8)], &[1, 0]);
        let mut banks = StageBanks::default();
        assert_eq!(
            banks.stage_table(&competition, &|_: i32| None, 31, 0, false),
            Err(PlayError::UnknownTeam(1))
        );
        let mut broken = competition.clone();
        broken.set_team_entry_offset(1, 19);
        assert_eq!(
            banks.keep_stage(&broken, &Numbered, 31, 0),
            Err(PlayError::EntryNotRow(19))
        );
    }
}
