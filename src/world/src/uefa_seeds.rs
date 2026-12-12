//! A world's UEFA coefficients' seeds (`rules/uefa_seeds.json`, docs/PLAN.md M5 #9b8a): its
//! associations, each a country of the world once, at most the ranking's 64; its clubs, each of
//! a team file of the world; the cup-only association a country of the world. Optional: a world
//! without the file keeps no coefficients.

use std::collections::BTreeMap;

use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};
use openswos_world_rules_resource::UefaSeeds as SeedsFile;

use super::countries::Countries;
use super::rules::{TeamNumbering, at};
use crate::validation::{Field, Problem, Problems};
use openswos_competition::uefa_coef::{SeedAssociation, SeedClub, UefaSeeds};

/// The associations the ranking holds at most (upstream `s_rankC[64]`).
pub(crate) const RANKED: usize = 64;

/// The seeds of `file` (none without one): `None` (each fault reported) when an association is
/// not a country of the world or listed again, there are more than 64, a club's team file is
/// not the world's, or the cup-only association is not a country of the world.
pub(crate) fn uefa_seeds(
    file: Option<&SeedsFile>,
    (countries, numbering): (&Countries, &TeamNumbering),
    problems: &mut Problems,
) -> Option<Option<UefaSeeds>> {
    let Some(file) = file else {
        return Some(None);
    };
    let mut valid = true;
    let field = Field::key("associations");
    if file.associations.len() > RANKED {
        problems.push(
            at::<SeedsFile>(&field),
            Problem::UefaAssociations(file.associations.len()),
        );
        valid = false;
    }
    let mut listed_at = BTreeMap::new();
    for (index, association) in file.associations.iter().enumerate() {
        let number = TeamFileNumber(association.country);
        let location = at::<SeedsFile>(&field.index(index).then("country"));
        if countries.get(number).is_none() {
            problems.push(location, Problem::UnknownCountry(number));
            valid = false;
        } else if let Some(first) = listed_at.insert(number, location.clone()) {
            problems.push(location, Problem::RepeatedCountry { number, first });
            valid = false;
        }
    }
    for (index, club) in file.clubs.iter().enumerate() {
        let number = TeamFileNumber(club.country);
        if countries.get(numbering.file_country(number)).is_none() {
            let location = at::<SeedsFile>(&Field::key("clubs").index(index).then("country"));
            problems.push(location, Problem::UnknownCountry(number));
            valid = false;
        }
    }
    let cup_only = TeamFileNumber(file.cup_only);
    if countries.get(cup_only).is_none() {
        problems.push(
            at::<SeedsFile>(&Field::key("cup_only")),
            Problem::UnknownCountry(cup_only),
        );
        valid = false;
    }
    valid.then(|| {
        Some(UefaSeeds {
            associations: file
                .associations
                .iter()
                .map(|association| SeedAssociation {
                    country: TeamFileNumber(association.country),
                    seasons: association.seasons,
                })
                .collect(),
            clubs: file
                .clubs
                .iter()
                .map(|club| SeedClub {
                    team: TeamId {
                        file: TeamFileNumber(club.country),
                        ordinal: TeamOrdinal(club.ordinal),
                    },
                    units: club.units,
                })
                .collect(),
            cup_only,
        })
    })
}
