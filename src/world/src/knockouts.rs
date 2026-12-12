//! A classic world's European knockouts' places (`rules/european_knockouts.json`, docs/PLAN.md
//! M8 #7c; upstream `World_EuropeKnockouts`' places table): each entry a country of the world.
//! Optional: a world without the file plays the original qualification, or its league phases.

use openswos_world_rules_resource::EuropeanKnockouts;

use super::countries::Countries;
use super::rules::at;
use crate::validation::{Field, Problem, Problems};

/// The knockouts' places of `file` (none without one): `None` (each fault reported) when an
/// entry's country is not a country of the world.
pub(crate) fn european_knockouts(
    file: Option<&EuropeanKnockouts>,
    countries: &Countries,
    problems: &mut Problems,
) -> Option<Option<EuropeanKnockouts>> {
    let Some(file) = file else {
        return Some(None);
    };
    let mut valid = true;
    for (index, entry) in file.places.iter().enumerate() {
        if countries.get(entry.country).is_none() {
            problems.push(
                at::<EuropeanKnockouts>(&Field::key("places").index(index).then("country")),
                Problem::UnknownCountry(entry.country),
            );
            valid = false;
        }
    }
    valid.then(|| Some(file.clone()))
}
