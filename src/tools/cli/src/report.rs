//! A career's report: each season's row of the manager's record (the club, its league, its
//! games, goals and best scorer), the chairman's messages, how the career ended.

use std::fmt::Write as _;

use openswos_career_save_resource::SeasonInformation;

use crate::career::{Career, Ending};

/// The career `career` of a world whose first season starts in year `first_year`, as text: a
/// line for each season played, then the chairman's messages, then how it ended.
#[must_use]
pub fn report(career: &Career, first_year: u16) -> String {
    let mut text = String::new();
    let showing = usize::from(career.state.scalars.current_season_showing);
    for (season, row) in career.state.seasons.iter().enumerate().take(showing + 1) {
        let _ = writeln!(text, "{}", season_line(first_year, season, row));
    }
    for said in &career.said {
        let _ = writeln!(
            text,
            "{}: the chairman: {:?}",
            season_name(first_year, usize::from(said.season)),
            said.message
        );
    }
    let ending = match career.ending {
        Ending::Seasons => "the seasons asked played",
        Ending::Retired => "the manager retired",
        Ending::Over => "the career over",
    };
    let _ = writeln!(
        text,
        "{} season(s) ended, {} sacking(s): {ending}",
        career.seasons, career.sackings
    );
    text
}

/// Season `season`'s name of a world whose first starts in `first_year` (`1996-97`).
fn season_name(first_year: u16, season: usize) -> String {
    let year = usize::from(first_year) + season;
    format!("{year}-{:02}", (year + 1) % CENTURY)
}

/// A century's years: a season's second year is written by its last two digits.
const CENTURY: usize = 100;

/// Season `season`'s line of the manager's record `row`.
fn season_line(first_year: u16, season: usize, row: &SeasonInformation) -> String {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    format!(
        "{}  {}  {}  P{} W{} D{} L{}  goals {}-{}  best scorer {} ({})",
        season_name(first_year, season),
        text(&row.club_name.0),
        text(&row.league.0),
        row.total_games,
        row.total_wins,
        row.total_drawn,
        row.total_lost,
        row.total_goals_scored,
        row.total_goals_taken,
        text(&row.best_scorer_name.0),
        row.best_scorer_goals,
    )
}

#[cfg(test)]
mod tests {
    use openswos_save_json_resource::SaveString;

    use super::*;

    /// World 1996-97's first year.
    const FIRST_YEAR: u16 = 1996;

    /// The seasons whose years cross a century's end: its last (1999-00), the next's first
    /// (2000-01).
    const CENTURY_TURN: [usize; 2] = [3, 4];

    /// An example row's games: played, won, drawn, lost.
    const GAMES: [u8; 4] = [38, 20, 10, 8];

    /// Its goals: scored, conceded, its best scorer's.
    const GOALS: [u16; 3] = [61, 32, 23];

    #[test]
    fn a_season_is_named_by_its_two_years() {
        assert_eq!(season_name(FIRST_YEAR, 0), "1996-97");
        assert_eq!(season_name(FIRST_YEAR, CENTURY_TURN[0]), "1999-00");
        assert_eq!(season_name(FIRST_YEAR, CENTURY_TURN[1]), "2000-01");
    }

    #[test]
    fn a_season_s_line_gives_its_club_league_games_and_scorer() {
        let [total_games, total_wins, total_drawn, total_lost] = GAMES;
        let [total_goals_scored, total_goals_taken, best_scorer_goals] = GOALS;
        let row = SeasonInformation {
            club_name: SaveString(b"ARSENAL".to_vec()),
            league: SaveString(b"PREMIER LEAGUE".to_vec()),
            total_games,
            total_wins,
            total_drawn,
            total_lost,
            total_goals_scored,
            total_goals_taken,
            best_scorer_name: SaveString(b"WRIGHT".to_vec()),
            best_scorer_goals,
            ..SeasonInformation::default()
        };
        assert_eq!(
            season_line(FIRST_YEAR, 1, &row),
            "1997-98  ARSENAL  PREMIER LEAGUE  P38 W20 D10 L8  goals 61-32  best scorer WRIGHT (23)"
        );
    }
}
