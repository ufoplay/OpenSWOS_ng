//! `rules/simulated_cups.json`: a world's cups the game simulates but for the career club's ties
//! (the SWOS 96/97 Mod's, Davide Lorigliola's, MIT; upstream src/world_data.c
//! `WorldData2627_CupD`, read by src/world_cupd.c; src/ic2026.c's tables). Optional: a world
//! without the file has none.
//!
//! A level cup is a cup of a level of grouped divisions too big for the game's cups (the Coppa
//! Italia Serie D): a table of rounds and ties (the first season's real draw and its results),
//! from the second season its first two rounds drawn from the level's clubs (the rules library's
//! grouped cup), each tie decided by strength unless the career club plays it. A first season's
//! cup is a cup of a few rounds played in the world's first season only (the 2026 FIFA
//! Intercontinental Cup): each round's clubs, the others decided by strength.
//!
//! These cups and the Super Cups (`rules/super_cups.json`) write the career club's tie over the
//! header of one play-off's record (upstream's `make_record`s copy `_div1Playoffs`' and keep its
//! cup type and substitutes): the file names it.

use openswos_competitions_json_resource::SymbolId;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/simulated_cups.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulatedCups {
    /// The level cup, none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level_cup: Option<LevelCup>,
    /// The first season's cup, none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_season_cup: Option<FirstSeasonCup>,
    /// The play-off whose record's header a slot's cup's record is written over (its cup type,
    /// its substitutes), none for a world of no such cup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_header: Option<SymbolId>,
}

/// A cup of a level of grouped divisions (upstream `WorldCupD`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelCup {
    /// Its country's team file number.
    pub country: u8,
    /// The competition id of the career club's tie's contest (a free one, upstream
    /// include/comp_identity.h's 162 to 255).
    pub tie_comp_id: u8,
    /// The competition id of its rest from the round of 64 in the league cup's slot.
    pub round_of_64_comp_id: u8,
    /// Its names: long, short.
    pub names: [String; 2],
    /// Its rounds, the first season's table.
    pub rounds: Vec<LevelCupRound>,
    /// The first season's ties, every round's in turn.
    pub ties: Vec<LevelCupTie>,
    /// The level's first division.
    pub first_division: u8,
    /// Its groups (one division each).
    pub groups: u8,
    /// Each slot's division at the world's start, none for a slot of no league (the country's
    /// 512 slots: its two team files').
    pub base: Vec<Option<u8>>,
    /// Each slot's club's strength (its own record's), the country's 512.
    pub strength: Vec<u16>,
    /// The pool's clubs' strengths, by their identity past the 512.
    pub pool_strength: Vec<u16>,
}

/// A level cup's round (upstream `WorldCupD`'s `round` row).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelCupRound {
    /// Its first match's week.
    pub week: u8,
    /// A second leg's week (0 for one match).
    pub second_week: u8,
    /// Its legs (1 or 2).
    pub legs: u8,
    /// Who hosts each tie.
    pub host: RoundHost,
    /// Its ties (the first season's).
    pub ties: u8,
    /// Its pairs drawn from the previous round's ties (the semi-finals).
    pub drawn_pairs: bool,
    /// A level tie goes to penalties.
    pub penalties: bool,
    /// Its first tie's index (the first season's).
    pub first_tie: u16,
}

/// Who hosts a level cup round's ties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundHost {
    /// The tie's first side (upstream's 0).
    Listed,
    /// Drawn (2).
    Drawn,
    /// The side away in its previous tie; both or neither: drawn (4).
    Alternate,
}

/// A level cup's tie (upstream `WorldCupD`'s `tie` row).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelCupTie {
    /// Its two sides.
    pub sides: [TieSide; 2],
    /// The real winner, none not known (the first season decides it by strength).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<TieWinner>,
}

/// A side of a level cup's tie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TieSide {
    /// A club: its team file and ordinal.
    Club {
        /// Its team file's number.
        file: u8,
        /// Its ordinal in the file.
        ordinal: u8,
    },
    /// The winner of an earlier tie, by its index.
    WinnerOf(u8),
    /// A winner of the previous round drawn (the semi-finals').
    Drawn,
    /// A club outside the team files: it loses.
    Outside,
}

/// A tie's winner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TieWinner {
    /// The first side.
    First,
    /// The second.
    Second,
}

/// A cup the world's first season plays from its rounds still to come (src/ic2026.c).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirstSeasonCup {
    /// The competition id of the career club's tie's contest.
    pub comp_id: u8,
    /// Its names: long, short.
    pub names: [String; 2],
    /// Its rounds still to play, in turn.
    pub rounds: Vec<FirstSeasonRound>,
    /// The clubs' strengths for a tie decided by strength.
    pub strengths: Vec<ClubStrength>,
    /// Any other club's.
    pub other_strength: u16,
    /// The career club's lines of the rounds played before the season.
    pub before: Vec<BeforeLine>,
    /// Whether its ties' suspensions are the continental track's (upstream
    /// src/diy_competition.c `continental_record`: `COMPID_ic2026`).
    pub continental: bool,
}

/// A first season's cup's round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirstSeasonRound {
    /// Its week.
    pub week: u8,
    /// Its name's index in the cup rounds' names (`_cupRoundStringTable`).
    pub round_name: u8,
    /// The season record's line of the career club's tie.
    pub line: String,
    /// Its first club, none: the previous round's winner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<Club>,
    /// Its second club.
    pub second: Club,
}

/// A club by its team file and ordinal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Club {
    /// Its team file's number.
    pub file: u8,
    /// Its ordinal in the file.
    pub ordinal: u8,
}

impl Club {
    /// Its team word: the file high, the ordinal low.
    #[must_use]
    pub fn word(self) -> u16 {
        u16::from_be_bytes([self.file, self.ordinal])
    }
}

/// A club's strength.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClubStrength {
    /// The club.
    pub club: Club,
    /// Its strength.
    pub strength: u16,
}

/// The career club's line of a round played before the season.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeforeLine {
    /// The club.
    pub club: Club,
    /// The line.
    pub line: String,
    /// Its result's code in the season's record.
    pub code: i8,
}

impl RulesFile for SimulatedCups {
    const FILE_NAME: &'static str = "simulated_cups.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    /// A club of file 20.
    fn club(ordinal: u8) -> TieSide {
        TieSide::Club { file: 20, ordinal }
    }

    #[test]
    fn a_club_s_word_is_its_file_then_its_ordinal() {
        let club = Club {
            file: 20,
            ordinal: 7,
        };
        assert_eq!(club.word(), 0x1407);
    }

    fn cups() -> SimulatedCups {
        SimulatedCups {
            level_cup: Some(LevelCup {
                country: 20,
                tie_comp_id: 201,
                round_of_64_comp_id: 202,
                names: [
                    "COPPA ITALIA SERIE D".to_owned(),
                    "COPPA SERIE D".to_owned(),
                ],
                rounds: vec![
                    LevelCupRound {
                        week: 61,
                        second_week: 0,
                        legs: 1,
                        host: RoundHost::Drawn,
                        ties: 2,
                        drawn_pairs: false,
                        penalties: true,
                        first_tie: 0,
                    },
                    LevelCupRound {
                        week: 100,
                        second_week: 104,
                        legs: 2,
                        host: RoundHost::Alternate,
                        ties: 1,
                        drawn_pairs: true,
                        penalties: true,
                        first_tie: 2,
                    },
                ],
                ties: vec![
                    LevelCupTie {
                        sides: [club(133), TieSide::Outside],
                        winner: Some(TieWinner::First),
                    },
                    LevelCupTie {
                        sides: [club(197), club(198)],
                        winner: None,
                    },
                    LevelCupTie {
                        sides: [TieSide::WinnerOf(0), TieSide::Drawn],
                        winner: None,
                    },
                ],
                first_division: 5,
                groups: 9,
                base: vec![Some(5), None],
                strength: vec![37, 8],
                pool_strength: vec![10],
            }),
            first_season_cup: Some(FirstSeasonCup {
                comp_id: 250,
                names: ["INTERCONTINENTAL CUP".to_owned(), "INTERC. CUP".to_owned()],
                rounds: vec![
                    FirstSeasonRound {
                        week: 89,
                        round_name: 25,
                        line: "DERBY OF THE AMERICAS".to_owned(),
                        first: Some(Club {
                            file: 46,
                            ordinal: 0,
                        }),
                        second: Club {
                            file: 60,
                            ordinal: 4,
                        },
                    },
                    FirstSeasonRound {
                        week: 90,
                        round_name: 26,
                        line: "CHALLENGER CUP".to_owned(),
                        first: None,
                        second: Club {
                            file: 69,
                            ordinal: 1,
                        },
                    },
                ],
                strengths: vec![ClubStrength {
                    club: Club {
                        file: 13,
                        ordinal: 0,
                    },
                    strength: 92,
                }],
                other_strength: 70,
                continental: true,
                before: vec![BeforeLine {
                    club: Club {
                        file: 69,
                        ordinal: 1,
                    },
                    line: "AFR.-ASIA-PAC. CUP".to_owned(),
                    code: 1,
                }],
            }),
            slot_header: Some(SymbolId("_div1Playoffs".to_owned())),
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        let text = write(&cups());
        assert_eq!(read::<SimulatedCups>(&text).expect("read"), cups());
        assert_eq!(write(&read::<SimulatedCups>(&text).expect("read")), text);
    }

    #[test]
    fn a_tie_s_sides_and_a_round_s_host_are_named() {
        let text = String::from_utf8(write(&cups())).expect("text");
        for name in [
            "\"outside\"",
            "\"winner_of\": 0",
            "\"drawn\"",
            "\"alternate\"",
            "\"slot_header\": \"_div1Playoffs\"",
        ] {
            assert!(text.contains(name), "{name}");
        }
        assert_eq!(
            text.matches("\"winner\"").count(),
            1,
            "an unknown winner left out"
        );
    }

    #[test]
    fn a_world_without_one_leaves_it_out_and_a_key_it_does_not_know_is_an_error() {
        let none = SimulatedCups {
            level_cup: None,
            first_season_cup: None,
            slot_header: None,
        };
        assert_eq!(write(&none), b"{}\n");
        let text = String::from_utf8(write(&cups())).expect("text").replacen(
            "\"groups\"",
            "\"zones\": 3, \"groups\"",
            1,
        );
        assert!(read::<SimulatedCups>(text.as_bytes()).is_err());
    }
}
