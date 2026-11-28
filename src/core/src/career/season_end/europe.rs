//! The European cups' slots at the season's end, none of them the career's own (docs/PLAN.md M7
//! #8h3a; upstream src/career_eurocups.c `Career_UpdateEuroCupCompetitionSlot`,
//! `Career_UpdateCupWinnersCupCompetitionSlot`, `Career_UpdateUefaCupCompetitionSlot`, their
//! automatic branches): each cup's career copy advanced from its record (a knockout's as a cup,
//! a tournament's, a league phase's among them, as a tournament), its teams its copy's list; its
//! title holder copied into the qualified teams' caches.

use openswos_competitions_json_resource::CompetitionType;
use openswos_rng::Rng;

use super::country::{Advancing, SeasonEndError, load_own};
use super::menus::{edit_slot, show_cup};
use crate::career::auto_advance::{Running, Show};
use crate::career::european_entries::Entrants;
use crate::career::from_record::{
    CareerLoads, FromRecord, FromRecordError, RecordPlay, RecordStart,
};
use crate::career::match_stats::Game;
use crate::career::selection::{Selecting, Spec, select_teams};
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
    /// Whether it is the career's own (upstream's `_quaternaryCompetitionPtr` its copy), played
    /// in the European cups' slot.
    pub own: bool,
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
    if slot.own {
        return own_european_cup(state, &mut advancing, (slot, entrants), header.kind);
    }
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

/// The career's own European cup at the season's end (its slot updates' own branches): the
/// parked selection back, the European cups' slot loaded; a knockout its teams selected anew from
/// its own (`reloadEuroCupTeamSelectionFromRestoredField`), its cup's menu shown; a tournament its
/// teams selected anew from its own in a world of league phases (`reloadLeaguePhaseSelection`),
/// its slot's menu ([`edit_slot`]); its title holder copied; a knockout, or a tournament of a world
/// of league phases, the parked selection back again (the parked kept the league's); the selection
/// parked.
fn own_european_cup<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    (slot, entrants): (&EuropeanSlot<'_>, &mut Entrants),
    kind: CompetitionType,
) -> Result<(), SeasonEndError> {
    load_own(state, advancing, |state| {
        &state.scalars.euro_cups_competition_context
    })?;
    let phases = advancing.play.phases.plays_any();
    let restore_again = match kind {
        CompetitionType::Cup => {
            let teams = cup_teams(advancing.competition);
            reselect(state, advancing, &teams)?;
            show_cup(advancing);
            true
        }
        CompetitionType::Tournament => {
            if phases {
                let teams = tournament_teams(advancing.tournament);
                reselect(state, advancing, &teams)?;
            }
            edit_slot(state, advancing)?;
            phases
        }
        CompetitionType::League => return Err(SeasonEndError::Record),
    };
    entrants.copy_holder(
        state,
        (&mut *advancing.competition, slot.cup),
        advancing.running.career,
    )?;
    if restore_again {
        state.restore_selected()?;
    }
    state.park_selected();
    Ok(())
}

/// A cup's teams (`cupTeamIds`, as many as it counts: none below 0; those within the image).
fn cup_teams(competition: &RunningCompetition) -> Vec<u16> {
    (0..competition.num_teams().max(0))
        .map_while(|index| competition.cup_team_signed(index).map(u16::from_be_bytes))
        .collect()
}

/// A tournament's teams (`teamIds`, as many as it counts: none below 0; those within the
/// image).
fn tournament_teams(tournament: &TournamentState) -> Vec<u16> {
    (0..tournament.num_teams().max(0))
        .map_while(|index| tournament.team_signed(index).map(u16::from_be_bytes))
        .collect()
}

/// The selection made anew of `teams` (`AppendTeamsToSelectionFromTmdOrTeamFile`, none counted
/// first): the career's held, the transfer market's or their files'.
fn reselect<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    advancing: &mut Advancing<'_, '_, F, S, R>,
    teams: &[u16],
) -> Result<(), SeasonEndError> {
    state.scalars.num_selected_teams_inner = 0;
    let selecting = Selecting {
        game: advancing.game,
        loaded: state.scalars.career_loaded_flag != 0,
        auto_advance: advancing.running.career,
    };
    select_teams(
        state,
        (advancing.play.reader, advancing.play.selection),
        Spec::Listed(teams),
        selecting,
        advancing.rng,
    )
    .map_err(FromRecordError::from)?;
    Ok(())
}
