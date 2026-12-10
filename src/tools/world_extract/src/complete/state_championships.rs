//! A completed world's state championships (`rules/state_championships.json`): its baked
//! states (src/world_data.c `WorldData2627_States`), each contest field for field, and its
//! simulation and pools tables (the Mod's statespec sim_table and ripool table_bytes) read as
//! src/state_sim.c `ss_season` and src/state_pool.c `ri_season` walk them
//! (`world_rules`' `state_championships::tables`).

use openswos_competitions_json_resource::SymbolId;
use openswos_oracle::tables::{BakedStateContest, BakedStates};
use openswos_world_rules_resource::state_championships::tables::{self, TableError, TableState};
use openswos_world_rules_resource::{
    ContestCalendar, ContestStage, State, StateChampionships, StateContest, StateCountry,
};

use crate::error::ExtractError;

/// The competition id of the career club's state contest (upstream include/comp_identity.h
/// `COMPID_stateContest`: an enumerator the oracle cannot read).
const COMP_ID: u8 = 247;

/// The tournament whose record a contest's is written over (upstream src/states.c
/// `make_contest`'s `_euroCup`).
const TEMPLATE: &str = "_euroCup";

/// The stages a contest has room for (include/world.h `WorldStateContest.stage[5]`).
const CONTEST_STAGES: usize = 5;

/// The world's state championships, none for none.
///
/// # Errors
///
/// [`ExtractError::StateChampionship`] for a table that does not read as the Mod's.
pub(super) fn state_championships(
    baked: &[BakedStates],
) -> Result<Option<StateChampionships>, ExtractError> {
    if baked.is_empty() {
        return Ok(None);
    }
    Ok(Some(StateChampionships {
        comp_id: COMP_ID,
        template: SymbolId(TEMPLATE.to_owned()),
        countries: baked.iter().map(country).collect::<Result<_, _>>()?,
    }))
}

/// A country's state championships.
fn country(baked: &BakedStates) -> Result<StateCountry, ExtractError> {
    let simulations = tables::simulations(&baked.sim).map_err(table)?;
    if simulations.len() != baked.contests.len() || baked.words_at.len() != simulations.len() {
        return Err(error(format!(
            "country {}: {} simulated states, {} contests",
            baked.country,
            simulations.len(),
            baked.contests.len()
        )));
    }
    let states = simulations
        .into_iter()
        .zip(&baked.contests)
        .zip(&baked.words_at)
        .enumerate()
        .map(|(index, ((state, contest), &stated))| {
            let TableState {
                words_at,
                key,
                simulation,
            } = state;
            if usize::from(stated) != words_at || contest.key != key {
                return Err(error(format!(
                    "country {}: state {index}'s words or key out of step",
                    baked.country
                )));
            }
            Ok(State {
                key,
                contest: state_contest(contest)?,
                simulation,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(StateCountry {
        country: baked.country,
        states_file: baked.states_file,
        first_state: baked.first_state,
        states,
        pool_files: tables::pool_files(&baked.pools, baked.world).map_err(table)?,
    })
}

/// A state's contest.
fn state_contest(baked: &BakedStateContest) -> Result<StateContest, ExtractError> {
    let stages = usize::from(baked.stages);
    if stages > CONTEST_STAGES {
        return Err(error(format!("{}: {stages} stages", baked.names[0])));
    }
    let stages: Vec<ContestStage> = baked
        .stage
        .iter()
        .zip(baked.stage_bytes)
        .take(stages)
        .map(|(&[groups, clubs, qualifiers], round)| ContestStage {
            groups,
            clubs,
            qualifiers,
            round,
        })
        .collect();
    let calendar = match &baked.cal {
        None => None,
        Some(matches) => {
            let first = stages.first();
            if first.map(|stage| [stage.groups, stage.clubs])
                != Some([baked.cal_groups, baked.cal_size])
            {
                return Err(error(format!(
                    "{}: its calendar is not its first stage's",
                    baked.names[0]
                )));
            }
            Some(ContestCalendar {
                days: baked.cal_days,
                matches: matches.clone(),
            })
        }
    };
    let draws = tables::draws(&baked.draw, baked.draws).map_err(table)?;
    Ok(StateContest {
        names: baked.names.clone(),
        begin_month: baked.begin_month,
        end_month: baked.end_month,
        win_points: baked.win_points,
        meetings: baked.meetings,
        stages,
        teams: baked.teams.clone(),
        calendar,
        draws,
    })
}

/// A table's error.
fn error(what: String) -> ExtractError {
    ExtractError::StateChampionship(what)
}

/// A table's error, as the extractor's.
fn table(error: TableError) -> ExtractError {
    ExtractError::StateChampionship(error.to_string())
}
