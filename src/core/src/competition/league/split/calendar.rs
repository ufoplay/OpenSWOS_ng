//! The career calendar's days after a stage's freeze (upstream src/league_split.c `calendar`,
//! the SWOS 96/97 Mod's `sp_calendar`; MIT, Davide Lorigliola): the career walked its league's
//! season with the places as the rows, so once the table is frozen into a stage's groups each
//! day from the stage's first is told again, its matches' sides as the frozen table has them.
//! The career writes them into its calendar
//! ([`PhaseHost::split_days`](crate::competition::league_phase::PhaseHost::split_days)).

use super::Split;
use super::play::rows;
use crate::competition::league::PlayError;
use crate::competition::running::{RunningCompetition, STANDINGS_ROWS};

/// The career calendar's days a career league's stage rewrites as it starts: its league's key
/// in the calendar, the days before the split (its first entries of the league's), the stage's
/// first day after the split, and each day after the split from it on with its matches' sides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitDays {
    /// The league's key in the calendar (its competition slot's byte, `compSlot`).
    pub slot: u8,
    /// The days before the split: the league's first entries in the calendar.
    pub before: u8,
    /// The stage's first day after the split: the calendar's days before it are left alone.
    pub from: u8,
    /// Each day after the split from [`from`](Self::from) on, its matches in their order, each
    /// its home side's identity and its away side's (a standings row's `team`).
    pub days: Vec<Vec<[i32; 2]>>,
}

/// The days of `split` from day `from` after the split on, as `competition`'s frozen table
/// has them now (upstream `calendar`'s matches: [`rows`]).
///
/// # Errors
///
/// [`PlayError`] when a match is past the split's pairs or one of its rows past the table.
pub(super) fn days(
    competition: &RunningCompetition,
    split: &Split,
    from: u8,
) -> Result<SplitDays, PlayError> {
    let side = |row: usize| -> Result<i32, PlayError> {
        if row >= STANDINGS_ROWS {
            return Err(PlayError::RowPastTable(row));
        }
        Ok(competition.row(row).team)
    };
    let days = split
        .days()
        .iter()
        .enumerate()
        .skip(usize::from(from))
        .map(|(day, pairs)| {
            (0..pairs.len())
                .map(|number| {
                    let (home, away) = rows(competition, split, day, number)?;
                    Ok([side(home)?, side(away)?])
                })
                .collect()
        })
        .collect::<Result<_, PlayError>>()?;
    Ok(SplitDays {
        slot: competition.comp_slot(),
        before: split.days_before(),
        from,
        days,
    })
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{
        LeagueSplit, PointsRule, SplitGroup, SplitPair, SplitStage,
    };

    use super::*;

    /// A split of 4 clubs, 1 day before it and 2 after, its second day a stage's first: one
    /// group of the 4.
    fn split() -> Split {
        let pair = |home, away| SplitPair {
            home,
            away,
            matrix: false,
        };
        let stage = |first_day| SplitStage {
            first_day,
            groups: vec![SplitGroup {
                first: 0,
                size: 4,
                points: PointsRule::Kept,
            }],
            reset: false,
            keep: false,
            rows: false,
            wins: false,
            hosts: None,
            places: None,
            members: None,
            stage_title: None,
            table: None,
            annual: false,
        };
        Split::new(LeagueSplit {
            country: 0,
            division: 0,
            clubs: 4,
            cycles: 1,
            days_before: 1,
            days: vec![vec![pair(0, 1)], vec![pair(2, 3), pair(3, 0)]],
            weeks: None,
            stages: vec![stage(0), stage(1)],
        })
        .expect("a split")
    }

    /// A league of 4 rows, row `r`'s team `10 + r`, in slot 7, its second stage frozen with
    /// the places the rows backwards.
    fn league() -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_comp_slot(7);
        for row in 0..4 {
            let mut standings = competition.row(row);
            standings.team = 10 + i32::try_from(row).expect("4 rows");
            competition.set_row(row, standings);
            let [place_row, ..] = (3 - row).to_le_bytes();
            competition.set_split_place_row(row, place_row);
        }
        competition.set_split_frozen(2);
        competition
    }

    /// [`days`] of the league from day `from`.
    fn days_from(from: u8) -> SplitDays {
        days(&league(), &split(), from).expect("the days")
    }

    #[test]
    fn the_days_from_the_stage_s_first_are_the_frozen_table_s() {
        assert_eq!(
            days_from(1),
            SplitDays {
                slot: 7,
                before: 1,
                from: 1,
                days: vec![vec![[11, 10], [10, 13]]],
            }
        );
        let all = days_from(0);
        assert_eq!(all.days.len(), 2, "every day from the first");
        assert_eq!(
            all.days[0],
            [[10, 11]],
            "a day of a stage not frozen: its places the rows"
        );
    }

    #[test]
    fn a_frozen_place_past_the_table_is_refused() {
        let mut competition = league();
        competition.set_split_place_row(2, 200);
        assert_eq!(
            days(&competition, &split(), 1),
            Err(PlayError::RowPastTable(200))
        );
    }

    #[test]
    fn a_stage_past_the_days_has_none() {
        assert!(days_from(2).days.is_empty());
    }
}
