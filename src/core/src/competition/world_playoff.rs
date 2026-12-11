//! The career club's own play-off (upstream src/world_playoff.c, after the SWOS 96/97 Mod's
//! dplay.py / dplay.c: MIT, Davide Lorigliola): docs/PLAN.md M5 #9b3 brings a stage's knockout
//! due as a split league's stage ends (`WorldPlayoff_StageEnded`); its build into the career's
//! slot (`WorldPlayoff_Advance`) and the play-off itself come with the career (M7). M8 #6i2:
//! the contest's state kept with the career and what the season end reads of it; #6i4: the
//! contests built at the league's end, a group's and the fixed tiers'; #6i5: the pack's
//! knockouts, round by round, and their build (a play-off made the club's contest, at the
//! league's end or as a stage ends, and its next part); #6i6: the contest played as the game's
//! cup (a level tie's winner, its decided ties, its next round arranged and sized, its rounds'
//! names); #7: its titles in the season record; #8: the contest at the league's end, its record
//! for slot 4 (and a loaded career's); #9: a contest of groups, its record for the European
//! cups' slot (and a loaded career's).

mod build;
mod cup_hooks;
mod fixed_tiers;
mod group_contests;
mod groups;
mod knockout;
mod league_end;
mod play;
mod queries;
mod record;
mod slot_record;
mod spec;
mod state;

pub use self::build::{ClubContest, ContestCareer, SHORT_BYTES, career_season, contest_names};
pub use self::cup_hooks::ContestHooks;
pub use self::fixed_tiers::{EarlySeasons, lower_play_off, upper_play_off, upper_play_out};
pub use self::group_contests::{
    FinalPlaces, NAME_BYTES, group_placement, group_tie, level_name, round_flags,
};
pub use self::groups::{GroupsAt, GroupsRecord};
pub use self::knockout::{
    GAMES, GameRound, RESULT_FINALIST, RESULT_KNOCKED_OUT, RESULT_QUARTER_FINAL, RESULT_SEMI_FINAL,
    RESULT_WINNERS, game_rule, games, round_rule,
};
pub use self::league_end::{LeagueEnd, LeagueEnded, LevelNames, final_table};
pub use self::play::{EntriesChanged, EntryLabel, PlayOff, TitleDecided};
pub use self::queries::{ContestWinner, ItalianContest, NO_TEAM, PlayedHost, spec_of, stage_title};
pub use self::record::{RecordLine, TitlesRead, is_title_line};
pub use self::slot_record::{ContestRecord, RecordFacts};
pub use self::spec::{first_tie, round_at, round_ties, rounds};
pub use self::state::{
    ContestKind, EARLY_DIVISIONS, EARLY_ROWS, ENTRANTS, EarlyRow, EarlyTable, Entrant, NO_ENTRANT,
    PlayoffState, ROUND_TIES, RoundTie, SEASON_END, STAGES, StageTitle, StageTitles, TIES,
    TableRow, TieResult, UnknownKind,
};

use super::league::PlayError;
use super::league_playoffs::table_rows;
use super::rules_library::Row;
use super::running::RunningCompetition;
use super::table::TableTeams;

/// The clubs a stage's table holds for its knockout at most.
const STAGE_CLUBS: usize = 32;

/// The clubs a stage's table holds for its knockout at least.
const FEWEST_CLUBS: usize = 2;

/// A stage's knockout (`s_pendStage`): due or built, its league's country and division, its
/// play-off (by its number among the league's), the week of the stage's last day, the stage's
/// table (kept once built: a decided title's `then_build` due from it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageKnockout {
    /// Due, to build at the calendar's advance (`on`).
    pub due: bool,
    /// The league's country.
    pub country: u8,
    /// Its division.
    pub division: u8,
    /// The play-off, by its number among the league's.
    pub play_off: u8,
    /// The week of the stage's last day.
    pub week: u8,
    /// The stage's table, place by place.
    pub table: Vec<Row>,
}

/// The knockout due as a stage of `country`'s league (its division `division`) ends, its
/// play-off `play_off`, in week `week` (upstream `WorldPlayoff_StageEnded`): the league's
/// table kept, its teams' numbers from `teams`; none for a league of fewer than 2 or more than
/// 32 clubs (upstream keeps the knockout due before).
///
/// # Errors
///
/// [`PlayError`] when a place is past the order, its entry no row's, or its team has no
/// numbers in `teams`.
pub fn stage_ended(
    competition: &RunningCompetition,
    teams: &(impl TableTeams + ?Sized),
    country: u8,
    division: u8,
    play_off: u8,
    week: u8,
) -> Result<Option<StageKnockout>, PlayError> {
    // Faithful to the original: the clubs read as an unsigned word.
    let clubs = usize::from(competition.num_teams().cast_unsigned());
    if !(FEWEST_CLUBS..=STAGE_CLUBS).contains(&clubs) {
        return Ok(None);
    }
    Ok(Some(StageKnockout {
        due: true,
        country,
        division,
        play_off,
        week,
        table: table_rows(competition, teams, clubs)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::competition::running::StandingsRow;
    use crate::competition::table::{Line, TeamNumbers};

    /// Row `n`'s team `n` of team file 31, its global number 100 past it.
    struct Numbered;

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

    /// A league of `clubs` clubs in row order, row `n` the team `n` with `n` points.
    fn league(clubs: i16) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(clubs);
        for row in 0..usize::try_from(clubs.max(0)).expect("a few").min(64) {
            let line = Line {
                played: 0,
                won: 0,
                drawn: 0,
                lost: 0,
                goals_for: 0,
                goals_against: 0,
                points: u16::try_from(row).expect("64"),
            };
            competition.set_row(
                row,
                StandingsRow {
                    team: i32::try_from(row).expect("64"),
                    line,
                },
            );
            competition.set_team_entry_offset(row, u16::try_from(row * 18).expect("a row"));
        }
        competition
    }

    #[test]
    fn a_stage_s_knockout_is_due_with_its_table() {
        let due = stage_ended(&league(3), &Numbered, 31, 1, 4, 0x45)
            .expect("kept")
            .expect("due");
        assert_eq!(
            (due.country, due.division, due.play_off, due.week),
            (31, 1, 4, 0x45)
        );
        let globs: Vec<u16> = due.table.iter().map(|row| row.glob).collect();
        assert_eq!(globs, [100, 101, 102]);
        assert_eq!(due.table[2].points, 2);
        for clubs in [2, 32] {
            assert!(
                stage_ended(&league(clubs), &Numbered, 31, 1, 4, 0)
                    .expect("kept")
                    .is_some(),
                "{clubs} clubs"
            );
        }
        for clubs in [1, 33, -1] {
            assert_eq!(
                stage_ended(&league(clubs), &Numbered, 31, 1, 4, 0),
                Ok(None),
                "{clubs} clubs"
            );
        }
        assert_eq!(
            stage_ended(&league(2), &|_: i32| None, 31, 1, 4, 0),
            Err(PlayError::UnknownTeam(0))
        );
    }
}
