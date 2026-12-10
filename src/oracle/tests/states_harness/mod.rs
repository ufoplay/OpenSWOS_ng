//! World 2026-27's state championships as the state tests read them: a baked country's
//! (`WorldData2627_States`, the oracle's `BakedStates`) read as the extractor reads it
//! (`world_rules`' `state_championships::tables`).
#![allow(dead_code)]

use openswos_oracle::tables::{BakedStateContest, BakedStates};
use openswos_world_rules_resource::state_championships::tables;
use openswos_world_rules_resource::{
    ContestCalendar, ContestStage, State, StateContest, StateCountry,
};

/// Brazil's country (and team file) number.
pub const BRAZIL: u8 = 46;

/// A baked country's state championships, as the extractor reads them.
pub fn country(baked: &BakedStates) -> StateCountry {
    let simulations = tables::simulations(&baked.sim).expect("World 2026-27's table");
    StateCountry {
        country: baked.country,
        states_file: baked.states_file,
        first_state: baked.first_state,
        states: simulations
            .into_iter()
            .zip(&baked.contests)
            .map(|(state, contest)| State {
                key: state.key,
                contest: contest_of(contest),
                simulation: state.simulation,
            })
            .collect(),
        pool_files: tables::pool_files(&baked.pools, baked.world).expect("World 2026-27's pools"),
    }
}

/// Brazil's state championships, of World 2026-27's baked ones.
pub fn brazil(baked: &[BakedStates]) -> StateCountry {
    country(
        baked
            .iter()
            .find(|states| states.country == BRAZIL)
            .expect("Brazil's states"),
    )
}

/// A baked contest, as the extractor reads it.
fn contest_of(baked: &BakedStateContest) -> StateContest {
    StateContest {
        names: baked.names.clone(),
        begin_month: baked.begin_month,
        end_month: baked.end_month,
        win_points: baked.win_points,
        meetings: baked.meetings,
        stages: baked
            .stage
            .iter()
            .zip(baked.stage_bytes)
            .take(usize::from(baked.stages))
            .map(|(&[groups, clubs, qualifiers], round)| ContestStage {
                groups,
                clubs,
                qualifiers,
                round,
            })
            .collect(),
        teams: baked.teams.clone(),
        calendar: baked.cal.as_ref().map(|matches| ContestCalendar {
            days: baked.cal_days,
            matches: matches.clone(),
        }),
        draws: tables::draws(&baked.draw, baked.draws).expect("World 2026-27's draws"),
    }
}
