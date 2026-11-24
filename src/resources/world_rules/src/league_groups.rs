//! `rules/league_groups.json`: a world's leagues with parallel groups (upstream
//! include/league_groups.h `LeagueGroups`, src/league_groups.c; World 2026-27's
//! `kWorld2627Groups`): each league's chain of levels, a level a single division or groups
//! side by side (Italy's Serie C of three, Serie D of nine), and each club that can play at a
//! level of groups with its area there. Optional: a world without the file moves every club a
//! division up or down its league's chain.

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/league_groups.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeagueGroups {
    /// The leagues with groups, each its country's.
    pub leagues: Vec<GroupLeague>,
}

/// A league with parallel groups (`LeagueGroups`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupLeague {
    /// Its country (its team file).
    pub country: u8,
    /// Its levels, top-down.
    pub levels: Vec<GroupLevel>,
    /// Its clubs that can play at a level of groups.
    pub clubs: Vec<GroupClub>,
}

/// A level of a league's chain (`LeagueLevel`): its first division, its groups' clubs (one
/// group: a single division), its name (a level of groups', the team picker's row for it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupLevel {
    /// Its first division.
    pub first: u8,
    /// Each group's clubs, divisions `first` on.
    pub sizes: Vec<u8>,
    /// Its name, none for none.
    pub name: Option<String>,
}

/// A club that can play at a level of groups (`LeagueGroupClub`): its slot in the country (its
/// ordinal in the country's team file, 256 past it in a second file), its division in that
/// file, its area byte at each level of groups, top-down (the Mod's 4.0.5 `area_byte`: the low
/// nibble its first choice of group, the high its second + 1, + 8 never another group, 14 any
/// group, 15 or 0 no second; 255 no area at all).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupClub {
    /// Its slot.
    pub slot: u16,
    /// Its division in its team file.
    pub division: u8,
    /// Its area byte at each of the two levels of groups.
    pub areas: [u8; 2],
}

impl RulesFile for LeagueGroups {
    const FILE_NAME: &'static str = "league_groups.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    fn groups() -> LeagueGroups {
        LeagueGroups {
            leagues: vec![GroupLeague {
                country: 20,
                levels: vec![
                    GroupLevel {
                        first: 0,
                        sizes: vec![20],
                        name: None,
                    },
                    GroupLevel {
                        first: 1,
                        sizes: vec![20, 20, 20],
                        name: Some("SERIE C".to_owned()),
                    },
                ],
                clubs: vec![GroupClub {
                    slot: 300,
                    division: 2,
                    areas: [0x21, 0xFF],
                }],
            }],
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        assert_eq!(
            read::<LeagueGroups>(&write(&groups())).expect("read"),
            groups()
        );
    }

    #[test]
    fn an_unknown_field_does_not_read() {
        let text = String::from_utf8(write(&groups()))
            .expect("text")
            .replace("\"areas\"", "\"area\"");
        assert!(read::<LeagueGroups>(text.as_bytes()).is_err());
    }
}
