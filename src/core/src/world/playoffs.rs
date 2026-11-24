//! The world's leagues' play-off rules (`rules/league_playoffs.json`, docs/PLAN.md M5 #9b5a):
//! each league's counts by division and by play-off checked, its rules made the rules
//! library's (upstream league_playoffs.c `league_of`). Whether the library takes them is its
//! own check, at the season end, as upstream's. Optional: a world without the file plays the
//! original's play-offs.

use openswos_common::{TeamId, TeamOrdinal};
use openswos_world_rules_resource::{LeaguePlayoffs, PlayoffLeague};

use super::rules::{TeamNumbering, at};
use crate::competition::league_playoffs::PlayoffRules;
use crate::competition::rules_library::{
    FixedTiers, League, PromedioSeed, SecondTeam, SecondTeams,
};
use crate::validation::{Field, Problem, Problems};

/// A play-off's game rounds' names (`rounds[][12]`).
const ROUND_NAMES: usize = 12;

/// The lines of a league's combined stage titles (`combined[32]`).
const COMBINED_LINES: usize = 32;

/// The leagues' play-off rules of `file` (none without one): `None` (each fault reported) when a
/// league's counts are not its divisions' or its play-offs'.
pub(crate) fn playoffs(
    file: Option<&LeaguePlayoffs>,
    numbering: &TeamNumbering,
    problems: &mut Problems,
) -> Option<Vec<PlayoffRules>> {
    let Some(file) = file else {
        return Some(Vec::new());
    };
    let mut valid = true;
    let rules = file
        .leagues
        .iter()
        .enumerate()
        .filter_map(|(index, data)| {
            let field = Field::key("leagues").index(index);
            let faults = counts(data);
            for (what, expected, found) in &faults {
                problems.push(
                    at::<LeaguePlayoffs>(&field.then(what)),
                    Problem::PlayoffCount {
                        expected: *expected,
                        found: *found,
                    },
                );
            }
            valid &= faults.is_empty();
            faults
                .is_empty()
                .then(|| PlayoffRules::new(data.clone(), league(data, numbering)))
        })
        .collect();
    valid.then_some(rules)
}

/// Each count of `data` that is not its divisions' or its play-offs': what, the count it
/// should be, the one it is.
fn counts(data: &PlayoffLeague) -> Vec<(&'static str, usize, usize)> {
    let divisions = usize::from(data.divisions);
    let mut faults = Vec::new();
    for (what, count) in [
        ("promoted", data.promoted.len()),
        ("relegated", data.relegated.len()),
    ] {
        if count != divisions {
            faults.push((what, divisions, count));
        }
    }
    if let Some(play_off) = data
        .play_offs
        .iter()
        .find(|play_off| play_off.rounds.len() != ROUND_NAMES)
    {
        faults.push(("rounds", ROUND_NAMES, play_off.rounds.len()));
    }
    if let Some(combined) = &data.combined
        && combined.len() != COMBINED_LINES
    {
        faults.push(("combined", COMBINED_LINES, combined.len()));
    }
    faults
}

/// `data` as the rules library's league (upstream `league_of`): a team word's file in its high
/// byte, the second teams' words none (the rows carry their global numbers), the promedio's
/// clubs by their global numbers.
fn league(data: &PlayoffLeague, numbering: &TeamNumbering) -> League {
    let country = openswos_common::TeamFileNumber(data.country);
    League {
        divisions: data.divisions,
        promoted: data.promoted.clone(),
        relegated: data.relegated.clone(),
        second_teams: SecondTeams {
            teams: data
                .second_teams
                .iter()
                .map(|team| SecondTeam {
                    team: team.ordinal,
                    first: team.first,
                })
                .collect(),
            top: data.second_top,
            play_offs: data.second_play_offs,
            leave_lowest: data.second_leave_lowest,
            words: None,
        },
        fixed_tiers: data.fixed_tiers.map(|tiers| FixedTiers {
            upper: tiers.upper,
            lower_first: tiers.lower_first,
            lower_groups: tiers.lower_groups,
        }),
        spec: data.spec.clone(),
        promedio_seeds: data
            .promedio
            .iter()
            .map(|club| PromedioSeed {
                glob: numbering.global_number(TeamId {
                    file: country,
                    ordinal: TeamOrdinal(club.ordinal),
                }),
                points_two: club.points[0],
                points_one: club.points[1],
                matches_two: club.matches[0],
                matches_one: club.matches[1],
            })
            .collect(),
        team_file_high: true,
    }
}
