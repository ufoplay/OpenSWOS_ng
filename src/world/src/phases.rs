//! The contests a world plays as league phases (`rules/league_phases.json`, docs/PLAN.md M5
//! #9b6b): each its competition id and its pots, 4 or 6. Optional: a world without the file
//! plays none. With them, the contests of the career club's qualifying ties (M8 #6g2b): none,
//! or one a cup's.

use openswos_world_rules_resource::{LeaguePhases, TieContest};

use super::rules::at;
use crate::validation::{Field, Problem, Problems};
use openswos_competition::league_phase::{Format, PhaseContests};
use openswos_competition::uefa_access::CUPS;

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

/// The contests of the career club's qualifying ties of `file` (none without one, or of none):
/// `None` (the fault reported) when they are not one a cup's.
pub(crate) fn qualifying_ties(
    file: Option<&LeaguePhases>,
    problems: &mut Problems,
) -> Option<Option<[TieContest; CUPS]>> {
    let Some(file) = file else {
        return Some(None);
    };
    if file.qualifying_ties.is_empty() {
        return Some(None);
    }
    match <[TieContest; CUPS]>::try_from(file.qualifying_ties.clone()) {
        Ok(ties) => Some(Some(ties)),
        Err(ties) => {
            let field = Field::key("qualifying_ties");
            problems.push(
                at::<LeaguePhases>(&field),
                Problem::QualifyingTies(ties.len()),
            );
            None
        }
    }
}
