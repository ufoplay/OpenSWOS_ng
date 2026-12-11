//! `rules/league_playoffs.json`: a world's play-offs and play-outs at the season end (upstream
//! include/league_playoffs.h `LeaguePlayoffs`, generated from the SWOS 96/97 Mod's pack.json:
//! MIT, Davide Lorigliola; World 2026-27's `kWorld2627Playoffs`, `kWorld2627Promedio43`). Each
//! league's rules the rules library reads (its divisions' counts by place, its fixed tiers'
//! brackets, its knockouts' compiled spec, its second teams' rules, its promedio's history at a
//! new career), and what the game shows of them (each play-off's names, the one its end builds,
//! its rounds' names, its season record line; the stage titles won together; the SEASON
//! WINNERS page's titles); the contests a career club plays of them (their ids and names).
//! Optional: a world without the file plays the original's play-offs.

use openswos_competitions_json_resource::SymbolId;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

mod winners;

pub use self::winners::{WinnersSource, WinnersSourceError};

/// `rules/league_playoffs.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeaguePlayoffs {
    /// The leagues, each its country's.
    pub leagues: Vec<PlayoffLeague>,
    /// The contests a career club plays of its league's play-offs, none in a world whose
    /// career plays none (each decided at the season end).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contests: Option<PlayoffContests>,
}

/// The contests a career club plays of its league's play-offs (upstream src/world_playoff.c):
/// their competition ids and the names the game gives them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayoffContests {
    /// A knockout's id, one no competition has (`COMPID_worldPlayoff`).
    pub knockout_id: u8,
    /// A contest of groups' id (`COMPID_worldGroups`).
    pub groups_id: u8,
    /// The tournament a contest of groups' record is written over (`groups_record`'s
    /// `_euroCup`: its substitutes, its points for a win, its stages' reserved byte, its
    /// header's other bytes).
    pub groups_template: SymbolId,
    /// A play-off's names when its league names none (`k_names`' default; a play-off's built
    /// before, after a load).
    pub default_names: ContestNames,
    /// A group's play-out: the text its level's name follows, its short name (`group_tie`;
    /// the short one its name too after a load).
    pub group_play_out: ContestNames,
    /// A group's placement play-off: likewise (`group_placement`).
    pub group_placement: ContestNames,
    /// The fixed tiers' upper tier's play-out (`s_outName`, `s_outShort`).
    pub upper_play_out: ContestNames,
    /// Its play-off (`s_offName`, `s_offShort`).
    pub upper_play_off: ContestNames,
    /// The lower tier's play-off (`s_cName`, `s_cShort`).
    pub lower_play_off: ContestNames,
    /// The upper tier's play-off's first round's name (`s_prelim`).
    pub preliminary_round: String,
}

/// A contest's names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContestNames {
    /// Its name.
    pub name: String,
    /// Its short name.
    pub short: String,
}

/// A league's play-off rules (`LeaguePlayoffs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayoffLeague {
    /// Its country (its team file).
    pub country: u8,
    /// Its divisions.
    pub divisions: u8,
    /// Each division's clubs promoted by place (the play-offs add the rest).
    pub promoted: Vec<u8>,
    /// Each division's clubs relegated by place (a division of the lowest level: ignored).
    pub relegated: Vec<u8>,
    /// Its fixed tiers' brackets (the Mod's dplay.c: Serie B and its groups), none without.
    pub fixed_tiers: Option<FixedTiers>,
    /// Its knockouts' spec (the Mod's compiled bytes, gplay.c's, their closing 0 included),
    /// none without.
    pub spec: Option<Vec<u8>>,
    /// Its second teams: each one's ordinal in the team file and its first team's.
    pub second_teams: Vec<SecondTeam>,
    /// The highest level a second team may reach, none for any.
    pub second_top: Option<u8>,
    /// A second team may go up through the play-offs.
    pub second_play_offs: bool,
    /// A second team may leave the league from its lowest division (the pool).
    pub second_leave_lowest: bool,
    /// Each play-off of its spec, in its order: what the game shows of it.
    pub play_offs: Vec<PlayOffTexts>,
    /// The stage titles won together: a line for each mask of stages 0 to 2 (bit 3 a
    /// division), none for none.
    pub combined: Option<Vec<Option<String>>>,
    /// The SEASON WINNERS page's titles, in the divisions' order.
    pub winners: Vec<WinnersLine>,
    /// Its promedio's history at a new career (Argentina's): each top-flight club's points and
    /// matches of the two seasons before.
    pub promedio: Vec<PromedioClub>,
}

/// A league's fixed tiers' brackets: an upper tier's play-off and play-out, a lower tier of
/// groups whose play-off sends one club up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixedTiers {
    /// The upper tier's division (`serieB`).
    pub upper: u8,
    /// The lower tier's first group's division (`groupFirst`).
    pub lower_first: u8,
    /// The lower tier's groups (`groups`).
    pub lower_groups: u8,
}

/// A second team: its ordinal in the team file, and its first team's (none outside the
/// league).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecondTeam {
    /// Its ordinal.
    pub ordinal: u8,
    /// Its first team's ordinal, none outside the league.
    pub first: Option<u8>,
}

/// What the game shows of a play-off: its names, the play-off its end builds, its game
/// rounds' names, its season record line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayOffTexts {
    /// Its name.
    pub name: String,
    /// Its short name.
    pub short: String,
    /// The play-off its end builds (the pack's `then_build`), by its index, none for none.
    pub then: Option<u8>,
    /// Each game round's name, by its index among the cup rounds' names, none for the game's
    /// (12 of them).
    pub rounds: Vec<Option<u8>>,
    /// Its season record line, won (the pack's `record`), none for none.
    pub record: Option<String>,
}

/// A title of the SEASON WINNERS page: its division (254 a state championship), its title (none:
/// the contest's own name), its source as the Mod's `fmtgame.win_lines` writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WinnersLine {
    /// Its division.
    pub division: u8,
    /// Its title, none for the contest's own name.
    pub title: Option<String>,
    /// Its source.
    #[serde(with = "source_text")]
    pub source: WinnersSource,
}

/// A source as its text (`WinnersSource`'s codes).
mod source_text {
    use serde::{Deserialize, Deserializer, Serializer, de};

    use super::WinnersSource;

    /// Writes `source`'s text.
    pub(super) fn serialize<S: Serializer>(
        source: &WinnersSource,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_str(source)
    }

    /// Reads a source's text, refused when it is not one.
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<WinnersSource, D::Error> {
        let text = String::deserialize(deserializer)?;
        WinnersSource::try_from(text.as_str()).map_err(de::Error::custom)
    }
}

/// A club's promedio history at a new career: its ordinal in the league's team file, its
/// points and matches two seasons ago and last season.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromedioClub {
    /// Its ordinal.
    pub ordinal: u8,
    /// Its points, two seasons ago and last season.
    pub points: [u16; 2],
    /// Its matches, likewise.
    pub matches: [u8; 2],
}

impl RulesFile for LeaguePlayoffs {
    const FILE_NAME: &'static str = "league_playoffs.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    /// A file of one league, as this crate writes it.
    fn league() -> LeaguePlayoffs {
        LeaguePlayoffs {
            leagues: vec![PlayoffLeague {
                country: 43,
                divisions: 2,
                promoted: vec![0, 1],
                relegated: vec![2, 0],
                fixed_tiers: Some(FixedTiers {
                    upper: 1,
                    lower_first: 2,
                    lower_groups: 3,
                }),
                spec: Some(vec![1, 0]),
                second_teams: vec![SecondTeam {
                    ordinal: 30,
                    first: Some(2),
                }],
                second_top: None,
                second_play_offs: true,
                second_leave_lowest: false,
                play_offs: vec![PlayOffTexts {
                    name: "TORNEO APERTURA".to_owned(),
                    short: "APERTURA".to_owned(),
                    then: Some(5),
                    rounds: vec![Some(12), None],
                    record: None,
                }],
                combined: Some(vec![None, Some("CAMPEON".to_owned())]),
                winners: vec![WinnersLine {
                    division: 0,
                    title: None,
                    source: WinnersSource::StageTable {
                        table: 2,
                        days: 0x20,
                        index: 0,
                    },
                }],
                promedio: vec![PromedioClub {
                    ordinal: 4,
                    points: [60, 55],
                    matches: [27, 27],
                }],
            }],
            contests: Some(PlayoffContests {
                knockout_id: 200,
                groups_id: 248,
                groups_template: SymbolId("_euroCup".to_owned()),
                default_names: names("PLAY-OFF", "PLAY-OFF"),
                group_play_out: names("PLAY-OUT ", "PLAY-OUT"),
                group_placement: names("PLAY-OFF ", "PLAY-OFF"),
                upper_play_out: names("PLAY-OUT SERIE B", "PLAY-OUT"),
                upper_play_off: names("PLAY-OFF SERIE B", "PLAY-OFF"),
                lower_play_off: names("PLAY-OFF SERIE C", "PLAY-OFF"),
                preliminary_round: "PRELIMINARY ROUND".to_owned(),
            }),
        }
    }

    /// Names `name`, `short`.
    fn names(name: &str, short: &str) -> ContestNames {
        ContestNames {
            name: name.to_owned(),
            short: short.to_owned(),
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        let text = write(&league());
        assert_eq!(read::<LeaguePlayoffs>(&text).expect("read"), league());
        let text = String::from_utf8(text).expect("text");
        assert!(text.contains("\"then\": 5"), "{text}");
        let none = LeaguePlayoffs {
            contests: None,
            ..league()
        };
        let text = String::from_utf8(write(&none)).expect("text");
        assert!(!text.contains("contests"), "{text}");
        assert_eq!(read::<LeaguePlayoffs>(text.as_bytes()).expect("read"), none);
    }

    #[test]
    fn an_unknown_field_does_not_read() {
        let text = String::from_utf8(write(&league()))
            .expect("text")
            .replace("\"second_top\"", "\"second_highest\"");
        let error = read::<LeaguePlayoffs>(text.as_bytes()).expect_err("no such field");
        assert!(error.to_string().contains("second_highest"), "{error}");
    }
}
