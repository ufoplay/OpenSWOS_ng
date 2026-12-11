//! `rules/cup_clubs.json`: a world's countries without groups whose cups draw their clubs by
//! their divisions from the second season (upstream src/world_cups.c `build`'s
//! `World_CupClubs`; the SWOS 96/97 Mod's classic worlds, Europe 1984-85's
//! `kWorld8485CupClubs`): each country's league clubs, with their slot and division in the
//! team file, its levels none (a division its own level). A country with groups
//! (`rules/league_groups.json`) is drawn by them. Optional: a world without it plays such a
//! country's cups with their records' lists.

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;
use crate::league_groups::GroupLeague;

/// `rules/cup_clubs.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CupClubs {
    /// The countries' clubs, each its country's (`LeagueGroups`, no levels).
    pub countries: Vec<GroupLeague>,
}

impl RulesFile for CupClubs {
    const FILE_NAME: &'static str = "cup_clubs.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};
    use crate::league_groups::GroupClub;

    #[test]
    fn it_reads_back_what_it_writes() {
        let clubs = CupClubs {
            countries: vec![GroupLeague {
                country: 8,
                levels: Vec::new(),
                clubs: vec![GroupClub {
                    slot: 3,
                    division: 1,
                    areas: [0, 0],
                }],
            }],
        };
        assert_eq!(read::<CupClubs>(&write(&clubs)).expect("read"), clubs);
    }
}
