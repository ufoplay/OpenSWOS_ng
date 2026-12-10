//! `rules/super_cups.json`: a world's Super Cups (the SWOS 96/97 Mod's `GP_SCT`, Davide
//! Lorigliola's, MIT; upstream src/world_data.c `WorldData2627_SuperCups`, read by
//! src/world_supercup.c). Optional: a world without the file has none.
//!
//! A national Super Cup is one match on neutral ground or a final four (two semi-finals and a
//! final) between last season's clubs its rules name: its league's champion, its cup's winner and
//! the others; the UEFA Super Cup is the European cups' holders'. Only the career club's tie is
//! played: a Super Cup it is not in is neither played nor simulated. The world's first season is
//! played by its real entrants.

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;
use crate::simulated_cups::Club;

/// `rules/super_cups.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuperCups {
    /// The competition id of the career club's tie's contest (a free one, upstream
    /// include/comp_identity.h's 162 to 255).
    pub comp_id: u8,
    /// The Super Cups, each league's once.
    pub cups: Vec<SuperCup>,
}

/// A Super Cup (upstream `WorldSuperCup`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuperCup {
    /// Its league's.
    pub league: SuperCupLeague,
    /// Its generator's seed (the Mod's competition id of the national cup).
    pub seed: u8,
    /// Not played in the world's first season (a summer one: played before it).
    pub from_second_season: bool,
    /// The career club's tie built at the season start.
    pub early: bool,
    /// Its first match's week (a final four's semi-finals').
    pub week: u8,
    /// Its final's week (one match's: its match's).
    pub final_week: u8,
    /// A level match goes to extra time before its penalties.
    pub extra_time: bool,
    /// Its entrants: 2 for one match, 4 for a final four (its semi-finals the first v the
    /// second, the third v the fourth).
    pub entrants: Vec<SuperCupEntrant>,
    /// The knockout play-offs whose winners its stage titles are (indices of the league's
    /// play-offs): the first title's, the second's.
    pub titles: [u8; 2],
    /// Its names: long, short.
    pub names: [String; 2],
    /// The season record's line of an edition the career club won.
    pub record: String,
}

/// The league a Super Cup is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuperCupLeague {
    /// A country's: its team file's number.
    Country(u8),
    /// The UEFA Super Cup's: the European cups' holders.
    Uefa,
}

/// A Super Cup's entrant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuperCupEntrant {
    /// Who it is.
    pub rule: EntrantRule,
    /// Who it is when that club is an earlier entrant already (a double), none for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<EntrantRule>,
    /// The world's first season's (the real edition's).
    pub first_season: Club,
}

/// Last season's club an entrant is (upstream `SC_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntrantRule {
    /// The league's champion.
    Champion,
    /// Its second.
    Second,
    /// The national cup's winner.
    CupWinner,
    /// Its finalist.
    CupFinalist,
    /// The league's third.
    Third,
    /// Its fourth.
    Fourth,
    /// The first stage title's winner.
    FirstTitle,
    /// The second's.
    SecondTitle,
    /// The Champions League's holder.
    ChampionsLeague,
    /// The Europa League's.
    EuropaLeague,
    /// The Conference League's.
    ConferenceLeague,
}

impl RulesFile for SuperCups {
    const FILE_NAME: &'static str = "super_cups.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    /// A club of file `file`.
    fn club(file: u8, ordinal: u8) -> Club {
        Club { file, ordinal }
    }

    fn cups() -> SuperCups {
        SuperCups {
            comp_id: 249,
            cups: vec![
                SuperCup {
                    league: SuperCupLeague::Country(35),
                    seed: 132,
                    from_second_season: false,
                    early: true,
                    week: 104,
                    final_week: 105,
                    extra_time: false,
                    entrants: vec![
                        SuperCupEntrant {
                            rule: EntrantRule::Champion,
                            fallback: None,
                            first_season: club(35, 0),
                        },
                        SuperCupEntrant {
                            rule: EntrantRule::CupFinalist,
                            fallback: Some(EntrantRule::Third),
                            first_season: club(35, 3),
                        },
                    ],
                    titles: [0, 0],
                    names: ["SPANISH SUPER CUP".to_owned(), "SUPER CUP".to_owned()],
                    record: "SPANISH SUPER CUP".to_owned(),
                },
                SuperCup {
                    league: SuperCupLeague::Uefa,
                    seed: 0,
                    from_second_season: true,
                    early: true,
                    week: 58,
                    final_week: 58,
                    extra_time: false,
                    entrants: vec![
                        SuperCupEntrant {
                            rule: EntrantRule::ChampionsLeague,
                            fallback: None,
                            first_season: club(13, 0),
                        },
                        SuperCupEntrant {
                            rule: EntrantRule::EuropaLeague,
                            fallback: Some(EntrantRule::ConferenceLeague),
                            first_season: club(8, 3),
                        },
                    ],
                    titles: [0, 1],
                    names: ["UEFA SUPER CUP".to_owned(), "UEFA S. CUP".to_owned()],
                    record: "UEFA SUPER CUP".to_owned(),
                },
            ],
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        let text = write(&cups());
        assert_eq!(read::<SuperCups>(&text).expect("read"), cups());
        assert_eq!(write(&read::<SuperCups>(&text).expect("read")), text);
    }

    #[test]
    fn a_league_and_a_rule_are_named() {
        let text = String::from_utf8(write(&cups())).expect("text");
        for name in [
            "\"country\": 35",
            "\"uefa\"",
            "\"cup_finalist\"",
            "\"conference_league\"",
        ] {
            assert!(text.contains(name), "{name}");
        }
        assert_eq!(
            text.matches("\"fallback\"").count(),
            2,
            "a missing fallback left out"
        );
    }

    #[test]
    fn a_key_it_does_not_know_is_an_error() {
        let text = String::from_utf8(write(&cups())).expect("text").replacen(
            "\"seed\"",
            "\"legs\": 2, \"seed\"",
            1,
        );
        assert!(read::<SuperCups>(text.as_bytes()).is_err());
    }
}
