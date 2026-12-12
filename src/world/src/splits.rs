//! The world's split divisions (`rules/league_splits.json`, docs/PLAN.md M5 #9b1): each one
//! checked ([`Split::new`]). Optional: a world without the file splits none.

use openswos_world_rules_resource::LeagueSplits;

use super::rules::at;
use crate::validation::{Field, Problem, Problems};
use openswos_competition::league::split::Split;

/// The splits of `file` (none without one): `None` (each reported) when one is not valid.
pub(crate) fn splits(file: Option<&LeagueSplits>, problems: &mut Problems) -> Option<Vec<Split>> {
    let Some(file) = file else {
        return Some(Vec::new());
    };
    let mut valid = true;
    let splits = file
        .splits
        .iter()
        .enumerate()
        .filter_map(|(index, split)| match Split::new(split.clone()) {
            Ok(split) => Some(split),
            Err(error) => {
                let field = Field::key("splits").index(index);
                problems.push(at::<LeagueSplits>(&field), Problem::Split(error));
                valid = false;
                None
            }
        })
        .collect();
    valid.then_some(splits)
}
