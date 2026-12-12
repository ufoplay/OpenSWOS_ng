//! The world's leagues with parallel groups (`rules/league_groups.json`) and its off-file pools
//! (`rules/team_pools.json`), docs/PLAN.md M5 #9b5b: each league's levels within the rules
//! library's limits (8 levels, 9 groups a level), each pool's roster one of the package's.
//! Optional: a world without the files moves every club a division and has no pool.

use std::collections::BTreeMap;

use openswos_team_json_resource::TeamJsonDocument;
use openswos_world_rules_resource::{GroupLeague, LeagueGroups, TeamPool, TeamPools};

use super::rules::at;
use crate::validation::{Field, Problem, Problems};
use openswos_competition::rules_library::{GROUP_LEVELS, GROUPS};

/// The leagues with groups of `file` (none without one): `None` (each fault reported) when a
/// league's levels or a level's groups are past the rules library's.
pub(crate) fn league_groups(
    file: Option<&LeagueGroups>,
    problems: &mut Problems,
) -> Option<Vec<GroupLeague>> {
    let Some(file) = file else {
        return Some(Vec::new());
    };
    let mut valid = true;
    for (index, league) in file.leagues.iter().enumerate() {
        let field = Field::key("leagues").index(index);
        if !(1..=GROUP_LEVELS).contains(&league.levels.len()) {
            problems.push(
                at::<LeagueGroups>(&field.then("levels")),
                Problem::GroupLevels(league.levels.len()),
            );
            valid = false;
        }
        for (level, groups) in league.levels.iter().enumerate() {
            if !(1..=GROUPS).contains(&groups.sizes.len()) {
                problems.push(
                    at::<LeagueGroups>(&field.then("levels").index(level).then("sizes")),
                    Problem::LevelGroups(groups.sizes.len()),
                );
                valid = false;
            }
        }
    }
    valid.then(|| file.leagues.clone())
}

/// The pools of `file` (none without one): `None` (each fault reported) when a pool's roster is
/// not one of `rosters` (the package's `teams/`).
pub(crate) fn team_pools(
    file: Option<&TeamPools>,
    rosters: &BTreeMap<String, TeamJsonDocument>,
    problems: &mut Problems,
) -> Option<Vec<TeamPool>> {
    let Some(file) = file else {
        return Some(Vec::new());
    };
    let mut valid = true;
    for (index, pool) in file.pools.iter().enumerate() {
        if !rosters.contains_key(&pool.roster) {
            let field = Field::key("pools").index(index).then("roster");
            problems.push(
                at::<TeamPools>(&field),
                Problem::PoolRoster(pool.roster.clone()),
            );
            valid = false;
        }
    }
    valid.then(|| file.pools.clone())
}
