//! `rules/european_knockouts.json`: a world's European cups played as knockouts, each country
//! sending its places (upstream include/world_europe.h `WorldEuropeKO`, src/world_europe.c; the
//! SWOS 96/97 Mod's classic worlds, Europe 1984-85's `kWorld8485EuropeKO`). The cups are the
//! season end's European cups (`rules/season.json`), the career index's first three: from the
//! second season each country sends its places (the Champions' Cup its champion, the Cup
//! Winners' Cup its cup winner, else the cup's runner-up, else the league's next, the UEFA Cup
//! the league's next clubs), each cup's holder plays it as holder, and no tie of the first two
//! rounds is between two clubs of one country. Their records' lists are the first season's
//! clubs. Optional: a world without it plays the original's qualification.

use openswos_common::TeamFileNumber;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// The cups a country has places in: the Champions', Cup Winners' and UEFA Cup's.
pub const KNOCKOUT_CUPS: usize = 3;

/// `rules/european_knockouts.json`.
///
/// ```json
/// {"places": [{"country": 8, "places": [1, 1, 4]}]}
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EuropeanKnockouts {
    /// Each country's places, in the world's order.
    pub places: Vec<KnockoutPlaces>,
}

/// A country's places in the cups (`WorldEuropeKO.places`' row).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnockoutPlaces {
    /// The country (its team file).
    pub country: TeamFileNumber,
    /// Its places in the Champions', Cup Winners' and UEFA Cup.
    pub places: [u8; KNOCKOUT_CUPS],
}

impl RulesFile for EuropeanKnockouts {
    const FILE_NAME: &'static str = "european_knockouts.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    #[test]
    fn it_reads_back_what_it_writes() {
        let knockouts: EuropeanKnockouts =
            read(br#"{"places": [{"country": 8, "places": [1, 1, 4]}]}"#).expect("read");
        assert_eq!(
            knockouts.places,
            [KnockoutPlaces {
                country: TeamFileNumber(8),
                places: [1, 1, 4],
            }]
        );
        assert_eq!(
            read::<EuropeanKnockouts>(&write(&knockouts)).expect("read"),
            knockouts
        );
    }

    #[test]
    fn a_country_has_three_cups_places() {
        assert!(
            read::<EuropeanKnockouts>(br#"{"places": [{"country": 8, "places": [1, 4]}]}"#)
                .is_err()
        );
    }
}
