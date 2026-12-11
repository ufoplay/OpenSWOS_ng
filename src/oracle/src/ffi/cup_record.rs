//! src/cup_record.c, a world's cups' summary (M8 #6j1), compiled with its functions and its
//! state renamed `upstream_*` (the stubs of their names answer the other units, the save's
//! `g_cupRecord` the zero state of [`super::save`]). A test runs upstream's ([`run`]) from the
//! summary it writes, in its world: `World_Current` its world, `LeaguePhase_IsCup` its answer
//! ([`super::season_record::with_league_phases`]), the career club, the world's seasons, the
//! other confederations' engine's edition and next game.

use super::bindings::cup_record_c::{self as record, CupRecGame, TeamFileEx};
use super::bindings::diy_competition_c as diy;
use super::bindings::world_conti_c as conti;
use super::bindings::world_cups_c as cups;
use super::{season_record, stubs};
use crate::cup_record::{CupGame, CupRecordAfter, CupRecordCall, CupRecordState, CupRecordWorld};

/// A kept match as upstream's.
fn game_of(game: &CupGame) -> CupRecGame {
    CupRecGame {
        round: game.round,
        flags: game.flags,
        g1: game.goals[0],
        g2: game.goals[1],
        p1: game.penalties[0],
        p2: game.penalties[1],
        t1: game.teams[0],
        t2: game.teams[1],
    }
}

/// Upstream's kept match as ours.
fn game_from(game: &CupRecGame) -> CupGame {
    CupGame {
        round: game.round,
        flags: game.flags,
        goals: [game.g1, game.g2],
        penalties: [game.p1, game.p2],
        teams: [game.t1, game.t2],
    }
}

/// A count as upstream's byte.
fn count(len: usize) -> u8 {
    u8::try_from(len).expect("a summary's counts are bytes")
}

/// `state` written as `g_cupRecord`, past each count zero.
///
/// # Safety
///
/// The lock's holder owns `upstream_g_cupRecord`.
pub(super) unsafe fn write(state: &CupRecordState) {
    // SAFETY: the caller's; the struct is plain integers.
    let kept = unsafe { (&raw mut record::upstream_g_cupRecord).as_mut() }.expect("a global");
    // SAFETY: plain integers, zero a valid value of each.
    *kept = unsafe { std::mem::zeroed() };
    kept.euroSeason = state.euro_season;
    kept.euroComp = state.euro_comp;
    kept.nTable = count(state.table.len());
    for (i, &(team, points)) in state.table.iter().enumerate() {
        kept.table[i] = team;
        kept.points[i] = points;
    }
    kept.nGames = count(state.games.len());
    for (slot, game) in kept.games.iter_mut().zip(&state.games) {
        *slot = game_of(game);
    }
    kept.contiEdition = state.conti_edition;
    kept.nConti = count(state.conti.len());
    for (slot, game) in kept.conti.iter_mut().zip(&state.conti) {
        *slot = game_of(game);
    }
}

/// `g_cupRecord` read, each list its count's.
///
/// # Safety
///
/// The lock's holder owns `upstream_g_cupRecord`.
pub(super) unsafe fn read() -> CupRecordState {
    // SAFETY: the caller's.
    let kept = unsafe { (&raw const record::upstream_g_cupRecord).as_ref() }.expect("a global");
    let table = usize::from(kept.nTable).min(kept.table.len());
    CupRecordState {
        euro_season: kept.euroSeason,
        euro_comp: kept.euroComp,
        table: kept.table[..table]
            .iter()
            .copied()
            .zip(kept.points[..table].iter().copied())
            .collect(),
        games: kept.games[..usize::from(kept.nGames).min(kept.games.len())]
            .iter()
            .map(game_from)
            .collect(),
        conti_edition: kept.contiEdition,
        conti: kept.conti[..usize::from(kept.nConti).min(kept.conti.len())]
            .iter()
            .map(game_from)
            .collect(),
    }
}

/// A team file of team word `team` (its `countryNumber`, `teamOrdinal`), the rest zero.
fn team_file(team: u16) -> TeamFileEx {
    // SAFETY: plain integers and arrays, zero a valid value of each.
    let mut file: TeamFileEx = unsafe { std::mem::zeroed() };
    let [country, ordinal] = team.to_be_bytes();
    file.team.countryNumber = country;
    file.team.teamOrdinal = ordinal;
    file
}

/// See [`crate::Oracle::cup_record`].
pub(crate) fn run(
    world: &CupRecordWorld,
    state: &CupRecordState,
    calls: &[CupRecordCall],
) -> Vec<CupRecordAfter> {
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's functions on them, their team files live for the call.
    unsafe {
        let held = (
            stubs::WORLD,
            stubs::_selTeamNumber,
            stubs::_isNationalSelector,
            cups::g_worldCups.seasons,
            diy::_diyCompetitionStart.base.field_2E,
        );
        stubs::WORLD = if world.world_2627 {
            stubs::WORLD_2627
        } else {
            stubs::WORLD_9697
        };
        stubs::_selTeamNumber = world.club;
        stubs::_isNationalSelector = u16::from(world.national);
        cups::g_worldCups.seasons = world.seasons;
        conti::CT_ST.season = world.conti_season;
        conti::CT_ED.mark = world.mark;
        (conti::CT_SEG.kind, conti::CT_SEG.cup, conti::CT_SEG.round) = world.segment;
        write(state);
        let after = season_record::with_league_phases(world.phases, || {
            calls
                .iter()
                .map(|call| {
                    match call {
                        CupRecordCall::Reset => record::upstream_CupRecord_Reset(),
                        CupRecordCall::SeasonStart => record::upstream_CupRecord_SeasonStart(),
                        CupRecordCall::PhaseEnd {
                            comp_id,
                            teams,
                            points,
                        } => record::upstream_CupRecord_LeaguePhaseEnd(
                            *comp_id,
                            teams.as_ptr(),
                            points.as_ptr(),
                            i32::try_from(teams.len().min(points.len())).expect("a table"),
                        ),
                        CupRecordCall::Match {
                            comp_id,
                            teams,
                            goals,
                            flags,
                            penalties,
                            league,
                        } => {
                            diy::_diyCompetitionStart.base.field_2E = *comp_id;
                            let sides = teams.map(team_file);
                            record::upstream_CupRecord_Match(
                                &raw const sides[0],
                                &raw const sides[1],
                                goals[0],
                                goals[1],
                                *flags,
                                penalties[0],
                                penalties[1],
                                i32::from(*league),
                            );
                        }
                    }
                    CupRecordAfter {
                        state: read(),
                        euro: !record::upstream_CupRecord_Euro().is_null(),
                        conti: !record::upstream_CupRecord_Conti().is_null(),
                    }
                })
                .collect()
        });
        (
            stubs::WORLD,
            stubs::_selTeamNumber,
            stubs::_isNationalSelector,
            cups::g_worldCups.seasons,
            diy::_diyCompetitionStart.base.field_2E,
        ) = held;
        write(&CupRecordState::default());
        after
    }
}
