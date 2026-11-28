//! The European cups' slots at the season's end, none of them the career's own (docs/PLAN.md M7
//! #8h3a; upstream src/career_eurocups.c `Career_UpdateEuroCupCompetitionSlot`,
//! `Career_UpdateCupWinnersCupCompetitionSlot`, `Career_UpdateUefaCupCompetitionSlot`, their
//! automatic branches): each cup's career copy advanced from its record (a knockout's as a cup,
//! a tournament's, a league phase's among them, as a tournament), its teams its copy's list; its
//! title holder copied into the qualified teams' caches.

use openswos_competitions_json_resource::CompetitionType;
use openswos_rng::Rng;

use super::country::{Advancing, SeasonEndError};
use crate::career::auto_advance::{Running, Show};
use crate::career::european_entries::Entrants;
use crate::career::from_record::{CareerLoads, FromRecord, RecordPlay, RecordStart};
use crate::career::match_stats::Game;
use crate::career::selection::Spec;
use crate::career::state::CareerState;
use crate::career::team_file::TeamFiles;
use crate::competition::cup::WorldKnockout;
use crate::competition::running::RunningCompetition;
use crate::competition::start::Pitch;
use crate::competition::tournament::{TournamentState, WorldTournament};
use crate::world::{CompetitionRef, Source, World};

/// A European cup's slot: the career contest it is played in (its index in the career index),
/// its place among the cups (the Champions', the Cup Winners', the UEFA Cup).
#[derive(Debug, Clone, Copy)]
pub struct EuropeanSlot<'a> {
    /// The world.
    pub world: &'a World,
    /// The career contest.
    pub contest: usize,
    /// Its place among the cups.
    pub cup: usize,
    /// The pitch.
    pub pitch: Pitch,
}

/// The numbers of the first `count` teams of a copy's list (`{country, ordinal}` pairs), a
/// signed byte's count (none below 1).
fn listed(list: &[u8], count: i8) -> Vec<u16> {
    let (pairs, _) = list.as_chunks::<2>();
    pairs
        .iter()
        .map(|&pair| u16::from_be_bytes(pair))
        .take(usize::try_from(count).unwrap_or_default())
        .collect()
}

/// A European cup's slot at the season's end, not the career's own: its copy advanced from
/// its record, its teams its list's ([`listed`]); its title holder copied
/// ([`Entrants::copy_holder`]).
///
/// # Errors
///
/// [`SeasonEndError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn update_european_cup<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (slot, entrants): (&EuropeanSlot<'_>, &mut Entrants),
    (play, results): (&mut RecordPlay<'_, F, S>, &mut R),
    (running, game): (Running, Game),
    show: Show<'_>,
    rng: &mut Rng,
) -> Result<(), SeasonEndError> {
    let world = slot.world;
    let contest = world
        .career()
        .get(slot.contest)
        .and_then(|contest| contest.competition)
        .ok_or(SeasonEndError::Record)?;
    let list = state
        .contests
        .team_lists
        .get(slot.contest)
        .cloned()
        .unwrap_or_default();
    let header = world.header(contest);
    let comp_id = header.comp_id.byte();
    let by_list = header.team_list_offset.byte() != 0;
    let mut advancing = Advancing {
        competition,
        tournament,
        play,
        results,
        running,
        game,
        show,
        rng,
    };
    match (header.kind, contest) {
        (CompetitionType::Cup, _) => {
            let resolved = WorldKnockout::resolve(world, contest, Source::CareerCopy)
                .map_err(|_| SeasonEndError::Record)?;
            let start = resolved.start(slot.pitch);
            let teams = start.record.teams;
            let listed = listed(&list, teams);
            let spec = if by_list {
                Spec::Listed(&listed)
            } else {
                Spec::Cup {
                    file: header.team_number.byte(),
                    teams: i16::from(teams),
                }
            };
            advancing.advance(
                state,
                &FromRecord {
                    start: RecordStart::Cup(&start),
                    spec,
                    comp_id,
                },
            )?;
        }
        (CompetitionType::Tournament, CompetitionRef::Tournament(tournament_ref)) => {
            // Its first stage ordered by its copy's list (the copy's seeds).
            let (seeds, _) = list.as_chunks::<2>();
            let resolved = WorldTournament::resolve(world, contest, Source::CareerCopy)
                .map_err(|_| SeasonEndError::Record)?
                .with_seeds(seeds);
            let start = resolved.start(slot.pitch);
            let teams = world
                .tournament(tournament_ref)
                .record
                .rounds
                .first()
                .map_or(0, |round| round.team_count.byte().cast_signed());
            let listed = listed(&list, teams);
            let spec = if by_list {
                Spec::Listed(&listed)
            } else {
                Spec::Tournament {
                    file: header.team_number.byte(),
                    teams: i16::from(teams),
                }
            };
            advancing.advance(
                state,
                &FromRecord {
                    start: RecordStart::Tournament(&start),
                    spec,
                    comp_id,
                },
            )?;
        }
        (CompetitionType::Tournament | CompetitionType::League, _) => {
            return Err(SeasonEndError::Record);
        }
    }
    entrants.copy_holder(
        state,
        (&mut *advancing.competition, slot.cup),
        running.career,
    )?;
    Ok(())
}
