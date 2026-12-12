//! A world's competition played through outside a career (docs/PLAN.md M8 #5d): as the career
//! advances a competition from its record (src/career_status.c
//! `Career_AutoAdvanceCupCompetitionFromRecord`, `…LeagueCompetitionFromRecord`, the season's
//! update's), its teams selected as its record says, started on the session's pitch, every
//! fixture simulated, to its end.

use openswos_common::TeamId;
use thiserror::Error;

use super::{CareerParts, CareerWorld, with_record_play};
use crate::career::auto_advance::{Running, Show};
use crate::career::from_record::{FromRecord, FromRecordError, RecordStart, advance_from_record};
use crate::career::match_stats::Game;
use crate::career::selection::Spec;
use crate::career::squads::extras::TeamExtras;
use crate::career::team_file::TeamFiles;
use crate::career::world_contest::enter_world_cup;
use crate::competition::cup::{RecordError as KnockoutError, WorldKnockout};
use crate::competition::league::{ResolveError, WorldDivision};
use crate::competition::national_cups::CupsError;
use crate::competition::tournament::{RecordError as TournamentError, WorldTournament};
use crate::world::{CompetitionRef, Source};

/// Why a world's competition cannot be played through as upstream's career advances it.
#[derive(Debug, Error)]
pub enum ThroughError {
    /// A play-off's: its teams are the season's leagues' (no record of its own lists them).
    #[error("{0}: a play-off's teams are its leagues' finishers")]
    PlayOff(String),
    /// A knockout's record.
    #[error(transparent)]
    Knockout(#[from] KnockoutError),
    /// A league's division.
    #[error(transparent)]
    Division(#[from] ResolveError),
    /// A tournament's record.
    #[error(transparent)]
    Tournament(#[from] TournamentError),
    /// Its advance.
    #[error(transparent)]
    Advance(#[from] FromRecordError),
    /// A world's cup's clubs.
    #[error(transparent)]
    Cups(#[from] CupsError),
}

/// The world's competition `competition` (a league's division `division`) played through from
/// its record, as the career advances one in the season's update: its teams selected as the
/// record says (a listed cup's or tournament's its seeds, else its team file's clubs, drawn for a
/// knockout or a tournament; a league's division its file's clubs of the division), the second
/// generator reseeded by its id and the season (with the session's seed) and put back after,
/// started on the world's pitch, every fixture simulated to its end (no calendar's phase stops
/// it); its menus shown by `show`. The competition and its tournament's state are `parts`', its
/// teams the selection's.
///
/// # Errors
///
/// [`ThroughError`]: a play-off, a record or division the world does not resolve, the advance's
/// errors (the state left part changed, as upstream's halts leave it).
pub fn play_through<F: TeamFiles + TeamExtras>(
    parts: &mut CareerParts<'_, '_>,
    world: &CareerWorld<'_, F>,
    (competition, division): (CompetitionRef, u8),
    show: Show<'_>,
) -> Result<(), ThroughError> {
    let header = world.world.header(competition);
    let listed = header.team_list_offset.byte() != 0;
    let file = header.team_number.byte();
    let comp_id = header.comp_id.byte();
    let seeds: &[TeamId] = match competition {
        CompetitionRef::Cup(cup) => &world.world.cup(cup).seeds,
        CompetitionRef::Tournament(tournament) => &world.world.tournament(tournament).seeds,
        CompetitionRef::League(_) | CompetitionRef::Playoff(_) => &[],
    };
    let seeds: Vec<u16> = seeds
        .iter()
        .map(|team| u16::from_be_bytes(team.to_bytes()))
        .collect();
    let listed_of = |count: i16| -> Vec<u16> {
        seeds
            .iter()
            .copied()
            .take(usize::try_from(count).unwrap_or(0))
            .collect()
    };
    // A world's cup's record lists this season's clubs (`WorldCups_Entrants`).
    let entered = match competition {
        CompetitionRef::Cup(cup) if listed => enter_world_cup(world.world, parts.state, cup)?,
        CompetitionRef::Cup(_)
        | CompetitionRef::Tournament(_)
        | CompetitionRef::League(_)
        | CompetitionRef::Playoff(_) => None,
    };
    let mut advance = |record: &FromRecord<'_>| -> Result<(), ThroughError> {
        let running = Running {
            season_update: true,
            ..Running::default()
        };
        with_record_play(world, |play| {
            advance_from_record(
                parts.state,
                (&mut *parts.competition, &mut *parts.tournament),
                (record, play),
                (&mut *parts.results, running, Game::Career),
                &mut *show,
                parts.rng,
            )
        })?;
        Ok(())
    };
    match competition {
        CompetitionRef::Cup(_) => {
            let resolved = WorldKnockout::resolve(world.world, competition, Source::Record)?;
            let start = resolved.start(world.pitch);
            let teams = i16::from(start.record.teams);
            let listed_teams = listed_of(teams);
            let spec = match &entered {
                Some((cup, clubs)) => Spec::WorldCup { clubs, cup },
                None if listed => Spec::Listed(&listed_teams),
                None => Spec::Cup { file, teams },
            };
            advance(&FromRecord {
                start: RecordStart::Cup(&start),
                spec,
                comp_id,
            })
        }
        CompetitionRef::Tournament(tournament) => {
            let resolved = WorldTournament::resolve(world.world, competition, Source::Record)?;
            let start = resolved.start(world.pitch);
            let teams = world
                .world
                .tournament(tournament)
                .record
                .rounds
                .first()
                .map_or(0, |round| i16::from(round.team_count.byte().cast_signed()));
            let listed_teams = listed_of(teams);
            let spec = if listed {
                Spec::Listed(&listed_teams)
            } else {
                Spec::Tournament { file, teams }
            };
            advance(&FromRecord {
                start: RecordStart::Tournament(&start),
                spec,
                comp_id,
            })
        }
        CompetitionRef::League(_) => {
            let at = usize::from(division);
            let resolved = WorldDivision::resolve(world.world, competition, Source::Record, at)?;
            let start = resolved.start(world.pitch);
            let [teams, ..] = start.record.divisions.get(at).copied().unwrap_or_default();
            let spec = Spec::Division {
                file,
                division,
                teams: i16::from(teams),
            };
            advance(&FromRecord {
                start: RecordStart::Division(&start),
                spec,
                comp_id,
            })
        }
        CompetitionRef::Playoff(_) => {
            let id = world.world.competition_id(competition).as_str().to_owned();
            Err(ThroughError::PlayOff(id))
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_competitions_json_resource::SymbolId;

    use super::*;
    use crate::career::european_entries::Entrants;
    use crate::career::from_record::FromRecordError;
    use crate::career::selection::SelectionError;
    use crate::career::session::tests::{NoFiles, results, with_world};
    use crate::career::state::CareerState;
    use crate::competition::running::{IMAGE_LEN, RunningCompetition};
    use crate::competition::tournament::{STATE_LEN, TournamentState};
    use openswos_rng::Rng;

    /// England's league's divisions in World 1996-97 (src/competition_data.c `_englishLeague`).
    const ENGLISH_DIVISIONS: u8 = 4;

    /// World 1996-97's competition `id` played through from a fresh career's storage, with the
    /// team files `files`: its error, if any.
    fn played<F: TeamFiles + TeamExtras>(
        files: &F,
        id: &str,
        division: u8,
    ) -> Result<(), ThroughError> {
        with_world(files, |world| {
            let competition = world
                .world
                .competition(&SymbolId(id.to_owned()))
                .expect("a competition of the world");
            let mut state = CareerState::fresh();
            let mut running = RunningCompetition::from_image(&[0; IMAGE_LEN]);
            let mut tournament = TournamentState::from_image(&[0; STATE_LEN]);
            let mut results = results();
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
            play_through(&mut parts, world, (competition, division), &mut |_, _| {})
        })
    }

    #[test]
    fn a_play_off_is_refused_naming_it() {
        let refused = played(&NoFiles, "_div1Playoffs", 0);
        assert!(
            matches!(&refused, Err(ThroughError::PlayOff(id)) if id == "_div1Playoffs"),
            "{refused:?}"
        );
    }

    #[test]
    fn a_division_its_league_lacks_is_refused() {
        let refused = played(&NoFiles, "_englishLeague", ENGLISH_DIVISIONS);
        assert!(
            matches!(refused, Err(ThroughError::Division(_))),
            "{refused:?}"
        );
    }

    #[test]
    fn a_cup_of_no_team_file_is_refused_by_its_selection() {
        let refused = played(&NoFiles, "_englishCup", 0);
        assert!(
            matches!(
                refused,
                Err(ThroughError::Advance(FromRecordError::Selection(
                    SelectionError::TeamFile(_)
                )))
            ),
            "{refused:?}"
        );
    }
}
