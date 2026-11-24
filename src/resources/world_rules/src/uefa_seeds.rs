//! `rules/uefa_seeds.json`: a world's UEFA coefficients' seeds (upstream include/uefa_coef.h
//! `WorldUefaSeeds`, src/world_data.c `kWorld2627UefaSeeds`; the SWOS 96/97 Mod's pack.json
//! `uefa_coef`). Its UEFA associations in the pack's order (the ranking's order on a tie), each
//! its league's team file and its last 5 seasons' coefficients (thousandths of points, oldest
//! first); its clubs, each a season's units (eighths of a point: its coefficient * 8 / 5); the
//! association with a cup winner and no league. A career starts its coefficients from them.
//! Optional: a world without the file keeps no coefficients.

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// The seasons an association's coefficient sums (`seasons[5]`).
pub const UEFA_SEASONS: usize = 5;

/// `rules/uefa_seeds.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UefaSeeds {
    /// The world's UEFA associations, in the pack's order.
    pub associations: Vec<UefaAssociation>,
    /// The clubs' seeds.
    pub clubs: Vec<UefaClub>,
    /// The association with a cup winner and no league (`cupOnly`).
    pub cup_only: u8,
}

/// A UEFA association's seed (`WorldUefaCountry`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UefaAssociation {
    /// Its league's team file.
    pub country: u8,
    /// Its last 5 seasons' coefficients, thousandths of points, oldest first.
    pub seasons: [u32; UEFA_SEASONS],
}

/// A club's seed (`WorldUefaClub`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UefaClub {
    /// Its team file.
    pub country: u8,
    /// Its place in the file.
    pub ordinal: u8,
    /// A season's units (its coefficient * 8 / 5).
    pub units: u16,
}

impl RulesFile for UefaSeeds {
    const FILE_NAME: &'static str = "uefa_seeds.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    fn seeds() -> UefaSeeds {
        UefaSeeds {
            associations: vec![UefaAssociation {
                country: 0,
                seasons: [1625, 875, 2125, 1250, 2250],
            }],
            clubs: vec![UefaClub {
                country: 0,
                ordinal: 4,
                units: 12,
            }],
            cup_only: 90,
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        assert_eq!(read::<UefaSeeds>(&write(&seeds())).expect("read"), seeds());
    }

    #[test]
    fn an_association_has_5_seasons() {
        let text = String::from_utf8(write(&seeds()))
            .expect("text")
            .replace("2250", "2250, 1");
        assert!(read::<UefaSeeds>(text.as_bytes()).is_err());
    }
}
