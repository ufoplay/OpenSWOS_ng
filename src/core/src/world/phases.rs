//! The contests a world plays as league phases (`rules/league_phases.json`, docs/PLAN.md M5
//! #9b6b): each its competition id and its pots, 4 or 6. Optional: a world without the file
//! plays none.

use openswos_world_rules_resource::LeaguePhases;

use super::rules::at;
use crate::competition::league_phase::{Format, PhaseContests};
use crate::validation::{Field, Problem, Problems};

/// The pots of the four-pot format.
const FOUR_POTS: u8 = 4;

/// The pots of the six-pot format.
const SIX_POTS: u8 = 6;

/// The league phases of `file` (none without one): `None` (each fault reported) when a
/// contest's pots are neither 4 nor 6.
pub(crate) fn league_phases(
    file: Option<&LeaguePhases>,
    problems: &mut Problems,
) -> Option<PhaseContests> {
    let Some(file) = file else {
        return Some(PhaseContests::none());
    };
    let mut contests = Vec::with_capacity(file.contests.len());
    let mut valid = true;
    for (index, contest) in file.contests.iter().enumerate() {
        let format = match contest.pots {
            FOUR_POTS => Format::FourPots,
            SIX_POTS => Format::SixPots,
            pots => {
                let field = Field::key("contests").index(index).then("pots");
                problems.push(at::<LeaguePhases>(&field), Problem::PhasePots(pots));
                valid = false;
                continue;
            }
        };
        contests.push((contest.competition, format));
    }
    valid.then(|| PhaseContests::new(contests))
}
