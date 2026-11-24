//! `rules/team_pools.json`: a world's off-file pools below its leagues' lowest divisions
//! (upstream include/team_pool.h `TeamPool`, src/team_pool.c; World 2026-27's
//! `kWorld2627Pools`): a club relegated out of a full team file's lowest division keeps its
//! slot and takes the identity of the next club of a queue below the league (Italy's
//! Eccellenza; the B teams forced out of Spain's, Germany's, the Netherlands' and Portugal's
//! lowest divisions; Brazil's state clubs). Each pool: the team file it serves, its own file
//! and roster, its clubs' areas at the levels of groups, in the queue's first order.
//! Optional: a world without the file has none.

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/team_pools.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamPools {
    /// The pools.
    pub pools: Vec<TeamPool>,
}

/// A pool (`TeamPool`): the team file (country) it serves, its own team file and the roster
/// that holds it, each club's area bytes at the levels of groups (as `league_groups.json`'s),
/// in the queue's first order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamPool {
    /// The team file it serves.
    pub country: u8,
    /// Its own team file.
    pub file: u8,
    /// Its roster, in `teams/`.
    pub roster: String,
    /// Each club's area bytes at the two levels of groups.
    pub areas: Vec<[u8; 2]>,
}

impl RulesFile for TeamPools {
    const FILE_NAME: &'static str = "team_pools.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    fn pools() -> TeamPools {
        TeamPools {
            pools: vec![TeamPool {
                country: 20,
                file: 194,
                roster: "ITALY_POOL.json".to_owned(),
                areas: vec![[0x21, 0xFF], [0xFF, 0xFF]],
            }],
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        assert_eq!(read::<TeamPools>(&write(&pools())).expect("read"), pools());
    }

    #[test]
    fn an_unknown_field_does_not_read() {
        let text = String::from_utf8(write(&pools()))
            .expect("text")
            .replace("\"roster\"", "\"json\"");
        assert!(read::<TeamPools>(text.as_bytes()).is_err());
    }
}
