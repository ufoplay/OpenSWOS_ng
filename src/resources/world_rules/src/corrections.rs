//! `rules/corrections.json`: the world's corrections of its competitions: what the game plays
//! unless the original's bugs are asked for (upstream src/teamdb.c `TeamDb_ApplyLeagueTweaks`,
//! `[tweaks] league_rules_2020`, on by default: SWOS 2020's rules of World 1996-97's leagues).
//! Optional: in a world without the file the competitions are played as their files give them.

use openswos_common::json::JsonByte;
use openswos_competitions_json_resource::SymbolId;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/corrections.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Corrections {
    /// The leagues corrected, each once.
    pub leagues: Vec<LeagueCorrection>,
}

/// A league's corrections: what each key gives replaces the league's own, the rest kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeagueCorrection {
    /// The league (`leagues.json`).
    pub league: SymbolId,
    /// How many times each team meets each other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounds: Option<JsonByte>,
    /// Its divisions corrected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub divisions: Vec<DivisionCorrection>,
}

/// A division's corrections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DivisionCorrection {
    /// The division, 0 the top one.
    pub division: u8,
    /// The teams promoted directly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub promoted: Option<JsonByte>,
    /// The teams relegated directly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relegated: Option<JsonByte>,
}

impl RulesFile for Corrections {
    const FILE_NAME: &'static str = "corrections.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    #[test]
    fn it_reads_back_what_it_writes() {
        let corrections = Corrections {
            leagues: vec![
                LeagueCorrection {
                    league: SymbolId("_israeliLeague".to_owned()),
                    rounds: Some(JsonByte::from(2)),
                    divisions: Vec::new(),
                },
                LeagueCorrection {
                    league: SymbolId("_italianLeague".to_owned()),
                    rounds: None,
                    divisions: vec![DivisionCorrection {
                        division: 1,
                        promoted: Some(JsonByte::from(3)),
                        relegated: None,
                    }],
                },
            ],
        };
        let text = write(&corrections);
        assert_eq!(read::<Corrections>(&text).expect("read"), corrections);
        let text = String::from_utf8(text).expect("text");
        assert!(!text.contains("null"), "{text}");
        assert!(!text.contains("relegated"), "{text}");
    }

    #[test]
    fn an_unknown_correction_is_refused() {
        let text = r#"{"leagues": [{"league": "_x", "points": 3}]}"#;
        assert!(read::<Corrections>(text.as_bytes()).is_err());
    }
}
