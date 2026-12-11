//! A league division's mid-season split (upstream src/league_split.c, include/league_split.h;
//! the SWOS 96/97 Mod's tools/split.py, MIT, Davide Lorigliola): after its first days the table
//! is frozen into groups of places, each playing on among itself, or a fixture list of its own
//! takes over; a division may also carry only its own number of meetings. Its data, checked
//! (`rules/league_splits.json`, docs/PLAN.md M5 #9b1); its start (M5 #9b2a: its cycles, its
//! days and their weeks, its state in the competition); its days, its freeze and its order
//! ([`play`], M5 #9b2b); the career calendar's days a freeze tells again ([`SplitDays`]).

mod calendar;
mod play;
pub mod zones;

use openswos_common::TeamFileNumber;
use openswos_world_rules_resource::{LeagueSplit, PointsRule, SplitPair, SplitStage};
use thiserror::Error;

pub use self::calendar::SplitDays;
pub use self::play::{HEAD_TO_HEAD, SplitState, day_left};
pub(super) use self::play::{after_result, count, pair, sort};

use super::{StartError, season_months};
use crate::competition::rules_library::STAGE_TABLES;
use crate::competition::running::RunningCompetition;

/// A split division's clubs at most (`LEAGUE_SPLIT_MAX_CLUBS`: its state's arrays).
pub const SPLIT_CLUBS: usize = 32;

/// A split division's days at most, before and after the split (`LEAGUE_SPLIT_MAX_DAYS`: the
/// table of their weeks).
pub const SPLIT_DAYS: usize = 48;

/// A stage's groups at most (its record's four).
pub const SPLIT_GROUPS: usize = 4;

/// The mark of a split league's state (`LEAGUE_SPLIT_MAGIC`: its low byte FEh, never a week).
pub const SPLIT_MAGIC: u16 = 0x50FE;

/// The index of the split of `splits` for `country`'s division `division` of `clubs` clubs: the
/// last that matches (upstream `LeagueSplit_Init`'s search).
fn find(splits: &[Split], country: u8, division: usize, clubs: i16) -> Option<usize> {
    splits.iter().rposition(|split| {
        split.country().0 == country
            && usize::from(split.division()) == division
            && i16::from(split.clubs()) == clubs
    })
}

/// A league division's start, before its derived fields (upstream `LeagueSplit_Init`, `after`
/// 0): a previous split league's mark cleared (only it: its weeks may cover the rest), and the
/// division's own cycles when `splits` has a split of it.
pub(super) fn begin(
    competition: &mut RunningCompetition,
    splits: &[Split],
    country: u8,
    division: usize,
) {
    if competition.split_magic() == SPLIT_MAGIC {
        competition.set_split_magic(0);
    }
    if let Some(index) = find(splits, country, division, competition.num_teams()) {
        competition.set_play_each_team(i16::from(splits[index].cycles()));
    }
}

/// A league division's start, after its derived fields (upstream `LeagueSplit_Init`, `after`
/// 1): with a split of its stages, the season's days the split's before and after it, each one's
/// month (its own week when the split has them), the first the view's; the split's state set
/// (its table, its clubs, its league), every other byte of it cleared.
///
/// # Errors
///
/// [`StartError::TooManyMatchDays`] when the split's days are none.
pub(super) fn start(
    competition: &mut RunningCompetition,
    splits: &[Split],
    country: u8,
    division: usize,
) -> Result<(), StartError> {
    let Some(index) = find(splits, country, division, competition.num_teams()) else {
        return Ok(());
    };
    let split = &splits[index];
    if split.stages().is_empty() {
        return Ok(());
    }
    let days = u16::from(split.days_before()) + u16::try_from(split.days().len()).expect("48 days");
    competition.set_league_total_matches(days);
    season_months(competition)?;
    if let Some(weeks) = split.weeks() {
        for (day, &week) in weeks.iter().enumerate() {
            competition.set_phase_start_month(day, week);
        }
    }
    competition.set_view_random_phase(competition.phase_start_month(0));
    competition.set_split_magic(SPLIT_MAGIC);
    // Faithful to the original: the table's number is a byte, wrapping past 255 splits.
    let [entry, ..] = (index + 1).to_le_bytes();
    competition.set_split_entry(entry);
    competition.set_split_frozen(0);
    competition.set_split_clubs(split.clubs());
    competition.set_split_comp_id(competition.comp_id());
    for row in 0..SPLIT_CLUBS {
        competition.set_split_place_row(row, 0);
        competition.set_split_group(row, 0);
        competition.set_split_pre(row, 0);
    }
    Ok(())
}

/// Why a split is not one its play can read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SplitError {
    /// More clubs than its state holds.
    #[error("{0} clubs: at most 32")]
    Clubs(u8),
    /// More days than the table of their weeks holds.
    #[error("{0} days before and after the split: at most 48")]
    Days(usize),
    /// A match's side past the clubs.
    #[error("day {day}, match {pair}: a side past the {clubs} clubs")]
    PairPastClubs {
        /// The day after the split.
        day: usize,
        /// The match.
        pair: usize,
        /// The clubs.
        clubs: u8,
    },
    /// More groups than a stage holds.
    #[error("stage {stage}: {groups} groups, at most 4")]
    Groups {
        /// The stage.
        stage: usize,
        /// Its groups.
        groups: usize,
    },
    /// A group's places past the clubs.
    #[error("stage {stage}, group {group}: places past the {clubs} clubs")]
    GroupPastClubs {
        /// The stage.
        stage: usize,
        /// The group.
        group: usize,
        /// The clubs.
        clubs: u8,
    },
    /// A host matrix not of the clubs by the clubs.
    #[error("stage {stage}: its host matrix is not {clubs} by {clubs}")]
    Hosts {
        /// The stage.
        stage: usize,
        /// The clubs.
        clubs: u8,
    },
    /// Places that are not the table's places, each once.
    #[error("stage {stage}: its places are not the {clubs} places of the table, each once")]
    Places {
        /// The stage.
        stage: usize,
        /// The clubs.
        clubs: u8,
    },
    /// Members that are not a group of the stage for each row.
    #[error("stage {stage}: its members are not one of its groups for each of the {clubs} rows")]
    Members {
        /// The stage.
        stage: usize,
        /// The clubs.
        clubs: u8,
    },
    /// A stage title of 255 (its table's byte is the title + 1: 0, none).
    #[error("stage {stage}: a stage title of 255")]
    StageTitle {
        /// The stage.
        stage: usize,
    },
    /// A stage table past the bank's.
    #[error("stage {stage}: stage table {table}, past the bank's 4")]
    StageTable {
        /// The stage.
        stage: usize,
        /// The table.
        table: u8,
    },
    /// Weeks of other days than the split's.
    #[error("{weeks} weeks for {days} days")]
    Weeks {
        /// The weeks.
        weeks: usize,
        /// The days before and after the split.
        days: usize,
    },
    /// A day of more matches than its table counts (a byte).
    #[error("day {day} after the split: {pairs} matches, at most 255")]
    DayPairs {
        /// The day after the split.
        day: usize,
        /// Its matches.
        pairs: usize,
    },
    /// Head-to-head points in a split of more clubs than they are kept for (upstream reads
    /// past its 64 bytes of them).
    #[error(
        "stage {stage}, group {group}: head-to-head points in a split of {clubs} clubs, at most 8"
    )]
    HeadToHead {
        /// The stage.
        stage: usize,
        /// The group.
        group: usize,
        /// The clubs.
        clubs: u8,
    },
}

/// A split division, checked: every match, group, place, member, matrix and week within its
/// clubs and days.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split(LeagueSplit);

impl Split {
    /// `split`, checked.
    ///
    /// # Errors
    ///
    /// [`SplitError`]: the first part of the split its play cannot read (clubs or days past
    /// its state's, a day of more matches than a byte counts, a match, group, place, member or
    /// matrix past its clubs, a stage table past the bank's, weeks of other days, head-to-head
    /// points past their 64 bytes).
    pub fn new(split: LeagueSplit) -> Result<Self, SplitError> {
        let clubs = split.clubs;
        let n = usize::from(clubs);
        if n > SPLIT_CLUBS {
            return Err(SplitError::Clubs(clubs));
        }
        let days = usize::from(split.days_before) + split.days.len();
        if days > SPLIT_DAYS {
            return Err(SplitError::Days(days));
        }
        if let Some(weeks) = &split.weeks
            && weeks.len() != days
        {
            return Err(SplitError::Weeks {
                weeks: weeks.len(),
                days,
            });
        }
        for (day, pairs) in split.days.iter().enumerate() {
            if u8::try_from(pairs.len()).is_err() {
                return Err(SplitError::DayPairs {
                    day,
                    pairs: pairs.len(),
                });
            }
            if let Some(pair) = pairs
                .iter()
                .position(|pair| pair.home >= clubs || pair.away >= clubs)
            {
                return Err(SplitError::PairPastClubs { day, pair, clubs });
            }
        }
        for (stage, record) in split.stages.iter().enumerate() {
            check_stage(stage, record, clubs)?;
        }
        Ok(Self(split))
    }

    /// The country.
    #[must_use]
    pub fn country(&self) -> TeamFileNumber {
        TeamFileNumber(self.0.country)
    }

    /// The division of its league record.
    #[must_use]
    pub fn division(&self) -> u8 {
        self.0.division
    }

    /// Its clubs.
    #[must_use]
    pub fn clubs(&self) -> u8 {
        self.0.clubs
    }

    /// Its cycles (one more than the meetings before a split).
    #[must_use]
    pub fn cycles(&self) -> u8 {
        self.0.cycles
    }

    /// The days before the split.
    #[must_use]
    pub fn days_before(&self) -> u8 {
        self.0.days_before
    }

    /// Each day after the split, its matches.
    #[must_use]
    pub fn days(&self) -> &[Vec<SplitPair>] {
        &self.0.days
    }

    /// Each day's week, before and after the split.
    #[must_use]
    pub fn weeks(&self) -> Option<&[u8]> {
        self.0.weeks.as_deref()
    }

    /// Its stages: none, it only plays its own cycles.
    #[must_use]
    pub fn stages(&self) -> &[SplitStage] {
        &self.0.stages
    }

    /// The split as its file holds it.
    #[must_use]
    pub fn data(&self) -> &LeagueSplit {
        &self.0
    }
}

/// Stage `stage` of a split of `clubs` clubs, checked.
fn check_stage(stage: usize, record: &SplitStage, clubs: u8) -> Result<(), SplitError> {
    let n = usize::from(clubs);
    let groups = record.groups.len();
    if groups > SPLIT_GROUPS {
        return Err(SplitError::Groups { stage, groups });
    }
    if let Some(group) = record
        .groups
        .iter()
        .position(|group| usize::from(group.first) + usize::from(group.size) > n)
    {
        return Err(SplitError::GroupPastClubs {
            stage,
            group,
            clubs,
        });
    }
    if let Some(hosts) = &record.hosts
        && (hosts.len() != n || hosts.iter().any(|row| row.len() != n))
    {
        return Err(SplitError::Hosts { stage, clubs });
    }
    if let Some(places) = &record.places {
        let mut sorted = places.clone();
        sorted.sort_unstable();
        if !sorted.iter().copied().eq(0..clubs) {
            return Err(SplitError::Places { stage, clubs });
        }
    }
    if let Some(members) = &record.members
        && (members.len() != n || members.iter().any(|&group| usize::from(group) >= groups))
    {
        return Err(SplitError::Members { stage, clubs });
    }
    if let Some(table) = record.table
        && usize::from(table) >= STAGE_TABLES
    {
        return Err(SplitError::StageTable { stage, table });
    }
    if record.stage_title == Some(u8::MAX) {
        return Err(SplitError::StageTitle { stage });
    }
    if n * n > HEAD_TO_HEAD
        && let Some(group) = record
            .groups
            .iter()
            .position(|group| group.points == PointsRule::HeadToHeadHalf)
    {
        return Err(SplitError::HeadToHead {
            stage,
            group,
            clubs,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_world_rules_resource::{PointsRule, SplitGroup};

    /// Four clubs, three meetings, a split into two groups of two playing once.
    fn split() -> LeagueSplit {
        let pair = |home, away| SplitPair {
            home,
            away,
            matrix: true,
        };
        LeagueSplit {
            country: 31,
            division: 1,
            clubs: 4,
            cycles: 4,
            days_before: 9,
            days: vec![vec![pair(0, 1), pair(2, 3)]],
            weeks: Some((0..10).collect()),
            stages: vec![SplitStage {
                first_day: 0,
                groups: vec![
                    SplitGroup {
                        first: 0,
                        size: 2,
                        points: PointsRule::HalfUp,
                    },
                    SplitGroup {
                        first: 2,
                        size: 2,
                        points: PointsRule::Kept,
                    },
                ],
                reset: false,
                keep: false,
                rows: false,
                wins: false,
                hosts: Some(vec![vec![0, 1, 1, 0]; 4]),
                places: Some(vec![1, 0, 3, 2]),
                members: Some(vec![0, 1, 1, 0]),
                stage_title: Some(0),
                table: Some(3),
                annual: true,
            }],
        }
    }

    #[test]
    fn a_split_within_its_clubs_and_days_is_one() {
        let checked = Split::new(split()).expect("a split");
        assert_eq!(
            (
                checked.country(),
                checked.division(),
                checked.clubs(),
                checked.cycles(),
                checked.days_before()
            ),
            (TeamFileNumber(31), 1, 4, 4, 9)
        );
        assert_eq!(checked.days().len(), 1);
        assert_eq!(checked.weeks().map(<[u8]>::len), Some(10));
        assert_eq!(checked.stages().len(), 1);
        assert_eq!(checked.data(), &split());
    }

    #[test]
    fn a_split_past_its_clubs_days_or_groups_is_not() {
        fn changed(change: impl FnOnce(&mut LeagueSplit)) -> Result<Split, SplitError> {
            let mut split = split();
            change(&mut split);
            Split::new(split)
        }
        fn stage(split: &mut LeagueSplit) -> &mut SplitStage {
            &mut split.stages[0]
        }
        assert_eq!(
            changed(|split| split.clubs = 33),
            Err(SplitError::Clubs(33))
        );
        assert_eq!(
            changed(|split| split.days_before = 48),
            Err(SplitError::Days(49))
        );
        assert_eq!(
            changed(|split| split.weeks = Some(vec![0; 9])),
            Err(SplitError::Weeks { weeks: 9, days: 10 })
        );
        assert_eq!(
            changed(|split| split.days[0][1].away = 4),
            Err(SplitError::PairPastClubs {
                day: 0,
                pair: 1,
                clubs: 4
            })
        );
        assert_eq!(
            changed(|split| {
                let group = stage(split).groups[0];
                stage(split).groups = vec![group; 5];
            }),
            Err(SplitError::Groups {
                stage: 0,
                groups: 5
            })
        );
        assert_eq!(
            changed(|split| stage(split).groups[1].size = 3),
            Err(SplitError::GroupPastClubs {
                stage: 0,
                group: 1,
                clubs: 4
            })
        );
        assert_eq!(
            changed(|split| stage(split).hosts = Some(vec![vec![0; 4]; 3])),
            Err(SplitError::Hosts { stage: 0, clubs: 4 })
        );
        assert_eq!(
            changed(|split| stage(split).places = Some(vec![0, 0, 1, 2])),
            Err(SplitError::Places { stage: 0, clubs: 4 })
        );
        assert_eq!(
            changed(|split| stage(split).places = Some(vec![0, 1, 2])),
            Err(SplitError::Places { stage: 0, clubs: 4 })
        );
        assert_eq!(
            changed(|split| stage(split).members = Some(vec![0, 1, 2, 0])),
            Err(SplitError::Members { stage: 0, clubs: 4 })
        );
        assert_eq!(
            changed(|split| stage(split).table = Some(4)),
            Err(SplitError::StageTable { stage: 0, table: 4 })
        );
        assert_eq!(
            changed(|split| stage(split).stage_title = Some(u8::MAX)),
            Err(SplitError::StageTitle { stage: 0 })
        );
        assert!(changed(|split| stage(split).stage_title = Some(u8::MAX - 1)).is_ok());
        assert_eq!(
            changed(|split| split.days[0] = vec![split.days[0][0]; 256]),
            Err(SplitError::DayPairs { day: 0, pairs: 256 })
        );
        assert!(changed(|split| split.days[0] = vec![split.days[0][0]; 255]).is_ok());
        // Head-to-head points: 8 clubs at most (64 bytes of them).
        let head_to_head = |clubs: u8| {
            changed(move |split| {
                split.clubs = clubs;
                split.stages[0].hosts = None;
                split.stages[0].places = None;
                split.stages[0].members = None;
                split.stages[0].groups[1].points = PointsRule::HeadToHeadHalf;
            })
        };
        assert!(head_to_head(8).is_ok());
        assert_eq!(
            head_to_head(9),
            Err(SplitError::HeadToHead {
                stage: 0,
                group: 1,
                clubs: 9
            })
        );
        assert!(
            changed(|split| {
                split.weeks = None;
                split.stages.clear();
            })
            .is_ok()
        );
        // At the limits: 32 clubs, 48 days.
        assert!(
            changed(|split| {
                split.weeks = None;
                split.stages.clear();
                split.clubs = 32;
            })
            .is_ok()
        );
        assert!(
            changed(|split| {
                split.weeks = None;
                split.days_before = 47;
            })
            .is_ok()
        );
    }

    /// `split()` with `change`, checked.
    fn checked(change: impl FnOnce(&mut LeagueSplit)) -> Split {
        let mut split = split();
        change(&mut split);
        Split::new(split).expect("a split")
    }

    /// A league of `clubs` clubs, league 40, from month 40h to 20h, twice; its split state any
    /// bytes left by a league before.
    fn competition(clubs: i16) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(clubs);
        competition.set_comp_id(40);
        competition.set_start_month(0x40);
        competition.set_end_month(0x20);
        competition.set_play_each_team(2);
        competition.set_split_entry(9);
        competition.set_split_frozen(2);
        competition.set_split_clubs(7);
        competition.set_split_comp_id(5);
        for row in 0..SPLIT_CLUBS {
            competition.set_split_place_row(row, 3);
            competition.set_split_group(row, 2);
            competition.set_split_pre(row, 8);
        }
        competition
    }

    #[test]
    fn a_split_division_begins_with_its_own_cycles_and_no_split_league_s_mark() {
        let splits = [checked(|split| split.cycles = 3)];
        let mut ours = competition(4);
        ours.set_split_magic(SPLIT_MAGIC);
        begin(&mut ours, &splits, 31, 1);
        assert_eq!((ours.split_magic(), ours.play_each_team()), (0, 3));
        // Only the mark: the rest of a split league's state is the next one's start's.
        let mut expected = competition(4);
        expected.set_play_each_team(3);
        assert_eq!(ours, expected);
        // Any other word is not the mark: it stays.
        let mut ours = competition(4);
        ours.set_split_magic(SPLIT_MAGIC + 1);
        begin(&mut ours, &splits, 31, 1);
        assert_eq!(ours.split_magic(), SPLIT_MAGIC + 1);
    }

    #[test]
    fn a_division_of_another_country_division_or_size_keeps_its_cycles() {
        let splits = [checked(|split| split.cycles = 3)];
        for (country, division, clubs) in [(30, 1, 4), (31, 0, 4), (31, 1, 5)] {
            let mut ours = competition(clubs);
            ours.set_split_magic(SPLIT_MAGIC);
            begin(&mut ours, &splits, country, division);
            let mut expected = competition(clubs);
            expected.set_split_magic(0);
            assert_eq!(ours, expected, "{country} {division} {clubs}");
            let mut ours = competition(clubs);
            assert_eq!(start(&mut ours, &splits, country, division), Ok(()));
            assert_eq!(ours, competition(clubs), "{country} {division} {clubs}");
        }
    }

    #[test]
    fn the_last_split_of_a_division_is_its_split() {
        let splits = [
            checked(|split| split.cycles = 3),
            checked(|split| split.division = 0),
            checked(|split| split.cycles = 5),
        ];
        let mut ours = competition(4);
        begin(&mut ours, &splits, 31, 1);
        assert_eq!(ours.play_each_team(), 5);
        start(&mut ours, &splits, 31, 1).expect("started");
        assert_eq!(ours.split_entry(), 3);
    }

    #[test]
    fn a_split_starts_its_days_their_weeks_and_its_state() {
        let splits = [checked(|split| split.weeks = Some((5..15).collect()))];
        let mut ours = competition(4);
        start(&mut ours, &splits, 31, 1).expect("started");
        assert_eq!(ours.league_total_matches(), 10);
        let weeks: Vec<u8> = (0..10).map(|day| ours.phase_start_month(day)).collect();
        assert_eq!(weeks, (5..15).collect::<Vec<u8>>());
        assert_eq!(ours.view_random_phase(), 5);
        assert_eq!(
            (
                ours.split_magic(),
                ours.split_entry(),
                ours.split_frozen(),
                ours.split_clubs(),
                ours.split_comp_id()
            ),
            (SPLIT_MAGIC, 1, 0, 4, 40)
        );
        for row in 0..SPLIT_CLUBS {
            assert_eq!(
                (
                    ours.split_place_row(row),
                    ours.split_group(row),
                    ours.split_pre(row)
                ),
                (0, 0, 0),
                "row {row}"
            );
        }
        // Its cycles are `begin`'s: the start leaves them.
        assert_eq!(ours.play_each_team(), 2);
    }

    #[test]
    fn a_split_without_weeks_plays_its_days_through_the_season_s_months() {
        let splits = [checked(|split| split.weeks = None)];
        let mut ours = competition(4);
        start(&mut ours, &splits, 31, 1).expect("started");
        let mut expected = competition(4);
        expected.set_league_total_matches(10);
        season_months(&mut expected).expect("months");
        for day in 0..10 {
            assert_eq!(
                ours.phase_start_month(day),
                expected.phase_start_month(day),
                "day {day}"
            );
        }
        assert_eq!(ours.view_random_phase(), expected.phase_start_month(0));
        assert_ne!(ours.phase_start_month(0), ours.phase_start_month(9));
    }

    #[test]
    fn a_division_of_only_its_cycles_starts_no_split() {
        let splits = [checked(|split| {
            split.weeks = None;
            split.stages.clear();
        })];
        let mut ours = competition(4);
        start(&mut ours, &splits, 31, 1).expect("started");
        assert_eq!(ours, competition(4));
    }

    #[test]
    fn a_split_of_no_days_does_not_start() {
        let splits = [checked(|split| {
            split.weeks = None;
            split.days_before = 0;
            split.days.clear();
        })];
        let mut ours = competition(4);
        assert_eq!(
            start(&mut ours, &splits, 31, 1),
            Err(StartError::TooManyMatchDays(0))
        );
    }

    #[test]
    fn a_split_past_the_255th_wraps_its_number() {
        let mut splits = vec![checked(|split| split.division = 0); 255];
        splits.push(checked(|_| ()));
        let mut ours = competition(4);
        start(&mut ours, &splits, 31, 1).expect("started");
        assert_eq!(ours.split_entry(), 0);
        let mut ours = competition(4);
        start(&mut ours, &splits[1..], 31, 1).expect("started");
        assert_eq!(ours.split_entry(), 255);
    }
}
