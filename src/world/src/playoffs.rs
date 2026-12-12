//! The world's leagues' play-off rules (`rules/league_playoffs.json`, docs/PLAN.md M5 #9b5a):
//! each league's counts by division and by play-off checked, its rules made the rules
//! library's (upstream league_playoffs.c `league_of`). Whether the library takes them is its
//! own check, at the season end, as upstream's. Optional: a world without the file plays the
//! original's play-offs.

use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};
use openswos_world_rules_resource::{LeaguePlayoffs, PlayoffLeague};

use super::competitions::{Resolver, TournamentRef};
use super::rules::{TeamNumbering, at};
use crate::validation::{Field, Problem, Problems};
use openswos_competition::league_playoffs::PlayoffRules;

/// A play-off's game rounds' names (`rounds[][12]`).
const ROUND_NAMES: usize = 12;

/// The lines of a league's combined stage titles (`combined[32]`).
const COMBINED_LINES: usize = 32;

/// The tournament a career club's contest of groups is written over (the file's `contests`'
/// `groups_template`), resolved: none for no file or no contests; `None` when it names no
/// tournament (reported).
pub(crate) fn groups_template(
    file: Option<&LeaguePlayoffs>,
    resolver: &mut Resolver<'_>,
) -> Option<Option<TournamentRef>> {
    let Some(contests) = file.and_then(|file| file.contests.as_ref()) else {
        return Some(None);
    };
    resolver
        .tournament(&contests.groups_template, || {
            at::<LeaguePlayoffs>(&Field::key("contests").then("groups_template"))
        })
        .map(Some)
}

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
            let base = numbering.global_number(TeamId {
                file: TeamFileNumber(data.country),
                ordinal: TeamOrdinal(0),
            });
            faults
                .is_empty()
                .then(|| PlayoffRules::of(data.clone(), base))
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
