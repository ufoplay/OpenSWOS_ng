//! A competition on the CLI (docs/PLAN.md M8 #5d): one of a world's competitions played
//! through on a new career's storage as the career's season update plays one (core's
//! [`session::play_through`]: its teams selected as its record says, every fixture simulated
//! to its end), its table or its winner reported.

use std::fmt::Write as _;

use openswos_competitions_json_resource::SymbolId;
use openswos_core::career::auto_advance::Shown;
use openswos_core::career::european_entries::Entrants;
use openswos_core::career::options::GameOptions;
use openswos_core::career::session::{self, CareerParts, CareerWorld};
use openswos_core::career::state::CareerState;
use openswos_core::career::world_components::CareerSettings;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::table::Line;
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_core::data::CpuTactics;
use openswos_core::sim::{ModRules, RECORD_LEN, formation_orders};
use openswos_core::world::CompetitionRef;
use openswos_game_style::Release;
use openswos_rng::Rng;

use crate::career::{SEVERAL, results};
use crate::error::CliError;
use crate::game::{Game, team_name};

/// No team (a team word's `0xFFFF`): the club's and the menus' current team, so that no
/// competition's team is taken for a career's club (upstream's `_selTeamNumber`,
/// `_currentTeamNumber`; a fresh process's 0 would be team file 0's first club).
const NO_TEAM: u16 = u16::MAX;

/// The columns a team's name takes in a table's line (`teamName[17]`, its end included).
const NAME_COLUMNS: usize = 17;

/// The columns a place takes in a table's line (64 places at most).
const PLACE_COLUMNS: usize = 2;

/// How a competition is played through.
#[derive(Debug, Clone)]
pub struct SeasonOptions {
    /// The competition's id in the world (e.g. `_englishLeague`).
    pub competition: String,
    /// A league's division (0 its top); read for a league only.
    pub division: u8,
    /// The session's seed (`_randomSeed`), which the second generator's reseed by the
    /// competition takes.
    pub seed: u16,
    /// The release whose formations the session's tactics are (the game style's).
    pub formations: Release,
    /// The game's options: the competition plays on its pitch.
    pub game: GameOptions,
    /// The SWOS 96/97 Mod's rules the world plays.
    pub mod_rules: ModRules,
}

/// A team's line of a league's table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// The team's name.
    pub team: String,
    /// Its line.
    pub line: Line,
}

/// A competition played through: a league's table, a knockout's or a tournament's winner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// A league's division's table, from its top.
    Table(Vec<Standing>),
    /// A knockout's or a tournament's winner; none when it did not finish.
    Winner(Option<String>),
}

/// The competition `options` asks for, of `game`'s world, played through.
///
/// # Errors
///
/// A [`CliError`]: a world whose team files change on load, no competition of the id, a
/// competition core does not play through ([`session::ThroughError`]), a table's team not
/// among the selected teams.
pub fn play_season(game: &Game, options: &SeasonOptions) -> Result<Outcome, CliError> {
    let files = game.files();
    let world = CareerWorld {
        world: game.data.world(),
        params: &game.params,
        settings: CareerSettings::of_world(game.data.world()),
        fixes: game.fixes,
        national: &game.national,
        pool: &game.pool,
        files: &files,
        pitch: options.game.pitch,
        several: SEVERAL,
        test_national: None,
    };
    let competition = world
        .world
        .competition(&SymbolId(options.competition.clone()))
        .ok_or_else(|| CliError::NoCompetition(options.competition.clone()))?;
    // The game's own formations: a season played through unattended, as upstream's test rigs
    // and autopilot play it (`TacticsExpert_MatchBegin`).
    let table =
        game.data
            .tactics()
            .session_table(options.formations, CpuTactics::Normal, game.fixes);
    let orders = formation_orders(&table);
    let mut results = results(&table, &orders, options.mod_rules);
    let mut state = CareerState::fresh();
    options.game.apply(&mut state.scalars);
    state.scalars.sel_team_number = NO_TEAM;
    state.scalars.current_team_number = NO_TEAM;
    state.scalars.random_seed = options.seed;
    let mut running = RunningCompetition::from_image(&[0; IMAGE_LEN]);
    let mut tournament = TournamentState::from_image(&[0; STATE_LEN]);
    let mut rng = Rng::default();
    let mut entrants = Entrants::fresh();
    let mut parts = CareerParts {
        state: &mut state,
        competition: &mut running,
        tournament: &mut tournament,
        results: &mut results,
        rng: &mut rng,
        entrants: &mut entrants,
    };
    let mut show = |_: &mut RunningCompetition, _: Shown| {};
    session::play_through(
        &mut parts,
        &world,
        (competition, options.division),
        &mut show,
    )?;
    // The competition's teams: those it selected, in its order (a table's rows name them).
    let counted = usize::from(state.scalars.num_selected_teams_inner);
    let selected = state.teams.selected.get(..counted).unwrap_or_default();
    match competition {
        CompetitionRef::League(_) => Ok(Outcome::Table(standings(&running, selected)?)),
        CompetitionRef::Cup(_) | CompetitionRef::Tournament(_) => {
            Ok(Outcome::Winner(winner(&running, &tournament, selected)))
        }
        CompetitionRef::Playoff(_) => Err(CliError::NoCompetition(options.competition.clone())),
    }
}

/// The table of the league `competition`, from its top: each of its teams' places by
/// standing, the team its row names among the `selected` teams.
fn standings(
    competition: &RunningCompetition,
    selected: &[[u8; RECORD_LEN]],
) -> Result<Vec<Standing>, CliError> {
    let teams = usize::try_from(competition.num_teams()).unwrap_or_default();
    (0..teams)
        .map(|place| {
            let row = competition
                .standing(place)
                .ok_or(CliError::NoStanding(place))?;
            let record = usize::try_from(row.team)
                .ok()
                .and_then(|team| selected.get(team))
                .ok_or(CliError::NoStanding(place))?;
            Ok(Standing {
                team: name_of(record),
                line: row.line,
            })
        })
        .collect()
}

/// The winner of a knockout or a tournament played through, among the `selected` teams: the
/// competition under way's result when it finished (a tournament's, its last stage's), else the
/// tournament's when it finished, as the career's season end reads a winner
/// (`careerCompetitionFinished`); none unfinished or of no team selected.
fn winner(
    competition: &RunningCompetition,
    tournament: &TournamentState,
    selected: &[[u8; RECORD_LEN]],
) -> Option<String> {
    let result = if competition.competition_finished() != 0 {
        competition.result_code()
    } else if tournament.competition_finished() != 0 {
        tournament.result_code()
    } else {
        return None;
    };
    let number = result.cast_unsigned().to_be_bytes();
    selected
        .iter()
        .find(|record| record[..number.len()] == number)
        .map(name_of)
}

/// A team record's name.
fn name_of(record: &[u8; RECORD_LEN]) -> String {
    String::from_utf8_lossy(&team_name(record)).into_owned()
}

/// The outcome `outcome` of competition `id`, as text: a table's lines, or its winner.
#[must_use]
pub fn season_report(id: &str, outcome: &Outcome) -> String {
    let mut text = String::new();
    match outcome {
        Outcome::Table(table) => {
            let _ = writeln!(text, "{id}: the table");
            for (place, standing) in table.iter().enumerate() {
                let line = &standing.line;
                let _ = writeln!(
                    text,
                    "{:>PLACE_COLUMNS$}. {:<NAME_COLUMNS$} P{} W{} D{} L{}  {}-{}  {} pts",
                    place + 1,
                    standing.team,
                    line.played,
                    line.won,
                    line.drawn,
                    line.lost,
                    line.goals_for,
                    line.goals_against,
                    line.points,
                );
            }
        }
        Outcome::Winner(Some(team)) => {
            let _ = writeln!(text, "{id}: won by {team}");
        }
        Outcome::Winner(None) => {
            let _ = writeln!(text, "{id}: not finished");
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A team record's name's offset (`teamName` at 5).
    const NAME_AT: usize = 5;

    /// A standings row's bytes: a place's entry offset counts in them.
    const ROW_BYTES: u16 = 18;

    /// England's team file and two of its clubs' ordinals.
    const ENGLAND: u8 = 8;

    /// See [`ENGLAND`].
    const FIRST: u8 = 3;

    /// See [`ENGLAND`].
    const SECOND: u8 = 9;

    /// A team's line: two games, a win and a draw, three goals for one, four points.
    const LINE: Line = Line {
        played: 2,
        won: 1,
        drawn: 1,
        lost: 0,
        goals_for: 3,
        goals_against: 1,
        points: 4,
    };

    /// A record of team `number` named `name`.
    fn record(number: [u8; 2], name: &[u8]) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[..number.len()].copy_from_slice(&number);
        record[NAME_AT..NAME_AT + name.len()].copy_from_slice(name);
        record
    }

    /// Two of England's clubs, as a competition selects them.
    fn selected() -> [[u8; RECORD_LEN]; 2] {
        [
            record([ENGLAND, FIRST], b"ARSENAL"),
            record([ENGLAND, SECOND], b"CHELSEA"),
        ]
    }

    #[test]
    fn a_finished_competition_s_winner_is_its_result_s_team() {
        let selected = selected();
        let team = |ordinal: u8| u16::from_be_bytes([ENGLAND, ordinal]).cast_signed();
        let mut competition = RunningCompetition::default();
        let mut tournament = TournamentState::default();
        competition.set_result_code(team(SECOND));
        tournament.set_result_code(team(FIRST));
        assert_eq!(
            winner(&competition, &tournament, &selected),
            None,
            "not finished"
        );
        tournament.set_competition_finished(1);
        assert_eq!(
            winner(&competition, &tournament, &selected),
            Some("ARSENAL".to_owned()),
            "the tournament's"
        );
        competition.set_competition_finished(1);
        assert_eq!(
            winner(&competition, &tournament, &selected),
            Some("CHELSEA".to_owned()),
            "the competition under way's first"
        );
        competition.set_result_code(-1);
        assert_eq!(
            winner(&competition, &tournament, &selected),
            None,
            "no team selected"
        );
    }

    #[test]
    fn a_table_is_its_places_rows_teams() {
        let selected = selected();
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(i16::try_from(selected.len()).expect("few teams"));
        let mut leader = competition.row(1);
        leader.team = 1;
        leader.line = LINE;
        competition.set_row(1, leader);
        // Row 0 is the first team's, second.
        competition.set_team_entry_offset(0, ROW_BYTES);
        competition.set_team_entry_offset(1, 0);
        let table = standings(&competition, &selected).expect("a table");
        let teams: Vec<&str> = table
            .iter()
            .map(|standing| standing.team.as_str())
            .collect();
        assert_eq!(teams, ["CHELSEA", "ARSENAL"]);
        assert_eq!(table.first().map(|standing| standing.line), Some(LINE));
        leader.team = i32::try_from(selected.len()).expect("few teams");
        competition.set_row(1, leader);
        assert!(matches!(
            standings(&competition, &selected),
            Err(CliError::NoStanding(0))
        ));
    }

    #[test]
    fn a_report_is_the_table_s_lines_or_the_winner() {
        let table = Outcome::Table(vec![Standing {
            team: "ARSENAL".to_owned(),
            line: LINE,
        }]);
        assert_eq!(
            season_report("_englishLeague", &table),
            "_englishLeague: the table\n 1. ARSENAL           P2 W1 D1 L0  3-1  4 pts\n"
        );
        let won = Outcome::Winner(Some("CHELSEA".to_owned()));
        assert_eq!(
            season_report("_englishCup", &won),
            "_englishCup: won by CHELSEA\n"
        );
        assert_eq!(
            season_report("_englishCup", &Outcome::Winner(None)),
            "_englishCup: not finished\n"
        );
    }
}
