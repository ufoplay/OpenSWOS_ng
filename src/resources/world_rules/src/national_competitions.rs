//! `rules/national_competitions.json`: a world's own national competitions, as a national
//! coach's career plays them (upstream include/world_nationals.h `WorldNationals`,
//! src/world_nationals.c; the SWOS 96/97 Mod 3.1's Europe 1984-85, `kWorld8485Nationals`): the
//! World Cup's holder at a career's start, a win's points, the World Cup's teams, and each
//! 4-season cycle's hosts, qualifying groups and non-European qualifiers, which take the places
//! of the game's draws and hosts' table. Its formats and national teams are the world's
//! competition files'. Optional: a world without it plays the game's own.

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/national_competitions.json`.
///
/// ```json
/// {
///   "holder": 20994, "points_for_win": 2, "world_cup_teams": 24,
///   "cycles": [{"world_cup_host": 21016, "championship_host": 20997,
///     "world_cup_groups": [{"places": 2, "teams": [20480, 20481]}],
///     "championship_groups": [], "direct": [20992]}]
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationalCompetitions {
    /// The World Cup's holder at a career's start (a team word, file << 8 | ordinal).
    pub holder: u16,
    /// A win's points in the qualifying groups.
    pub points_for_win: u8,
    /// The World Cup's teams.
    pub world_cup_teams: u8,
    /// Its cycles, a season's the season / 4, the last one after.
    pub cycles: Vec<CompetitionCycle>,
}

/// A 4-season cycle (`WorldNatCycle`): its hosts, its qualifying groups, the non-European
/// qualifiers in their order (until the World Cup is full).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompetitionCycle {
    /// The World Cup's host.
    pub world_cup_host: u16,
    /// The European Championship's host.
    pub championship_host: u16,
    /// The World Cup's qualifying groups, the eight records' in their order.
    pub world_cup_groups: Vec<CycleGroup>,
    /// The European Championship's qualifying groups, the eight records' in their order.
    pub championship_groups: Vec<CycleGroup>,
    /// The non-European qualifiers, in their order.
    pub direct: Vec<u16>,
}

/// A qualifying group (`WorldNatGroup`): how many go through, its teams.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CycleGroup {
    /// How many go through.
    pub places: u8,
    /// Its teams (team words).
    pub teams: Vec<u16>,
}

impl RulesFile for NationalCompetitions {
    const FILE_NAME: &'static str = "national_competitions.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    fn competitions() -> NationalCompetitions {
        NationalCompetitions {
            holder: 0x5202,
            points_for_win: 2,
            world_cup_teams: 24,
            cycles: vec![CompetitionCycle {
                world_cup_host: 0x5218,
                championship_host: 0x5005,
                world_cup_groups: vec![CycleGroup {
                    places: 2,
                    teams: vec![0x5000, 0x5001],
                }],
                championship_groups: Vec::new(),
                direct: vec![0x5200],
            }],
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        assert_eq!(
            read::<NationalCompetitions>(&write(&competitions())).expect("read"),
            competitions()
        );
    }

    #[test]
    fn an_unknown_field_does_not_read() {
        let text = String::from_utf8(write(&competitions()))
            .expect("text")
            .replace("\"direct\"", "\"directs\"");
        assert!(read::<NationalCompetitions>(text.as_bytes()).is_err());
    }
}
