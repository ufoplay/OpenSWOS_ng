//! `rules/national_cups.json`: the draws of a world's national and league cups as the SWOS 96/97
//! Mod's packs have them (upstream include/world_cups.h `WorldCup`, src/world_cups.c; World
//! 2026-27's `kWorld2627Cups`). Each cup by its record's id (in `cups.json`): its country and
//! slot (1 its national cup, 2 its league cup), its clubs and round 1's real ties (the byes
//! after them), whether its winner takes the country's league-cup European place, the first
//! season's real bracket (its rounds, each later round's ties played the other way round,
//! where round 1's winners go), and from the second season each division's quota of the real
//! list (its clubs, how many of them have a bye), its rounds' names by number from a round.
//! Optional: a world without the file has none.

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/national_cups.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationalCups {
    /// The cups, in the world's order.
    pub cups: Vec<NationalCup>,
}

/// A cup's draw (`WorldCup`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationalCup {
    /// Its record's id (`cups.json`).
    pub id: String,
    /// Its country.
    pub country: u8,
    /// Its slot in its country's table: 1 the national cup, 2 the league cup.
    pub slot: u8,
    /// Its clubs, listed in its record.
    pub clubs: u8,
    /// Round 1's real ties (the byes after them).
    pub ties: u8,
    /// Its winner takes the country's league-cup European place.
    pub europe: bool,
    /// The rounds of the first season's real bracket.
    pub rounds: u8,
    /// Each later round's ties played the other way round (bit `k` tie `k`), round by round.
    pub flips: Vec<u16>,
    /// Each division's quota of the real list from the second season: its division, its clubs,
    /// how many of them have a bye.
    pub quotas: Vec<[u8; 3]>,
    /// Round 1's ties as played (the real ties first): each one's place in the bracket, where its
    /// winner goes; none for the bracket's own.
    pub order1: Option<Vec<u8>>,
    /// The round its rounds are named by number from (the EFL Cup: its 4th), none for the
    /// engine's names.
    pub numbered_from: Option<u8>,
}

impl RulesFile for NationalCups {
    const FILE_NAME: &'static str = "national_cups.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    fn cups() -> NationalCups {
        NationalCups {
            cups: vec![NationalCup {
                id: "_italianLeagueCup".to_owned(),
                country: 20,
                slot: 2,
                clubs: 17,
                ties: 1,
                europe: false,
                rounds: 5,
                flips: vec![0, 1, 0, 0],
                quotas: vec![[2, 5, 5], [3, 7, 7], [4, 5, 3]],
                order1: Some(vec![7, 0, 1, 2]),
                numbered_from: None,
            }],
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        assert_eq!(read::<NationalCups>(&write(&cups())).expect("read"), cups());
    }

    #[test]
    fn an_unknown_field_does_not_read() {
        let text = String::from_utf8(write(&cups()))
            .expect("text")
            .replace("\"quotas\"", "\"quota\"");
        assert!(read::<NationalCups>(text.as_bytes()).is_err());
    }
}
