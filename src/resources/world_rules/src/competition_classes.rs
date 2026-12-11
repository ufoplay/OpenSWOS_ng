//! `rules/competition_classes.json`: the classes of competition the engine treats apart, each
//! a list of the competitions in it (upstream's lists of records, src/swos_amiga_ptr_imports.c,
//! and the ids upstream names in code).

use openswos_competitions_json_resource::SymbolId;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/competition_classes.json`. Each list names competitions by id, or the copy a career
/// plays one in by the copy's name (`career.json`'s `competition_copy`): upstream's lists name
/// a record and its copy apart.
///
/// ```json
/// {
///   "national_teams": ["_worldCup", "_worldCup2Copy"],
///   "continental": ["_worldCup", "_euroCup", "_euroCupCopy", "_copaLibertadores"],
///   "promotion_play_offs": ["_englishLeague"],
///   "advanced_from": [{ "cup": "_englishCup", "record": "_englishCup_1" }],
///   "trophies": {
///     "friendly": "_friendly",
///     "world_cup": "_worldCup2",
///     "continental_cups": ["_europeanChampionships2"],
///     "world_cup_qualifiers": [{ "competition": "_worldCupQualifyingGroup1", "places": 2 }]
///   }
/// }
/// ```
///
/// `promotion_play_offs`, `advanced_from` and `trophies` (each of its classes) may be absent:
/// none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompetitionClasses {
    /// The national teams' competitions: their names take no country before them (upstream
    /// diy_competition.c `IsNationalTeamCompetitionOrQualification`,
    /// `_nationalTeamCompetitionsAndQualifications1`).
    pub national_teams: Vec<SymbolId>,
    /// The contests whose suspensions are the continental track's, apart from the domestic
    /// one's (upstream diy_competition.c `continental_record`:
    /// `_europeanCupsandNationalTeamCompetitionsAndQualifications`, and the ids it names).
    pub continental: Vec<SymbolId>,
    /// The leagues whose divisions play their promotion play-offs at the season's end, as
    /// their links lead (upstream career_season.c `processDiyLeagueQualificationEntry`: the
    /// English league's, `COMPID_englishLeague`, alone). Leagues by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub promotion_play_offs: Vec<SymbolId>,
    /// The cups advanced from another record in their stead (upstream career_status.c
    /// `Career_AutoAdvanceCupCompetitionFromRecord`: the English cups from their second
    /// records, `COMPID_englishCup` and `COMPID_englishLeagueCup`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub advanced_from: Vec<AdvancedFrom>,
    /// The tournaments the game's loader adds to the career index, each played in a copy of
    /// its own (`<id>Copy`), before its end (upstream save_format_json.c
    /// `DataJson_InstallCompetitionGraph`'s dynamic tournaments, `Comp_AppendCareerContest`:
    /// those no compiled record shares an id with, the Copa Libertadores). Tournaments by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub appended_contests: Vec<SymbolId>,
    /// The national teams' competitions a career's trophies, season records and reviews tell
    /// apart ([`TrophyClasses`]).
    #[serde(default, skip_serializing_if = "TrophyClasses::is_empty")]
    pub trophies: TrophyClasses,
}

/// The national teams' competitions a career tells apart by its record's id (upstream
/// include/comp_identity.h's ids and sets, which code compares a competition's `compId` with:
/// career_status.c `UpdateBoardConfidenceModifiers`, statistics.c, career_season.c), each
/// competition by id. A class absent: none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrophyClasses {
    /// The friendly (`COMPID_friendly`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friendly: Option<SymbolId>,
    /// The tour (`COMPID_tour`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tour: Option<SymbolId>,
    /// The invitation tournament (`COMPID_invitationTournament`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invitation: Option<SymbolId>,
    /// The World Cup's finals (`COMPID_worldCup2`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world_cup: Option<SymbolId>,
    /// The continental national teams' cups (`comp_is_continental_cup`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub continental_cups: Vec<SymbolId>,
    /// The World Cup's qualifiers (`comp_is_wc_qualifier`), each with the places its national
    /// coach's board counts as qualifying.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub world_cup_qualifiers: Vec<JudgedQualifier>,
    /// The European Championship's qualifiers (`comp_is_ec_qualifier`), likewise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub championship_qualifiers: Vec<JudgedQualifier>,
}

impl TrophyClasses {
    /// Whether it names no competition.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let Self {
            friendly,
            tour,
            invitation,
            world_cup,
            continental_cups,
            world_cup_qualifiers,
            championship_qualifiers,
        } = self;
        [friendly, tour, invitation, world_cup]
            .iter()
            .all(|one| one.is_none())
            && continental_cups.is_empty()
            && world_cup_qualifiers.is_empty()
            && championship_qualifiers.is_empty()
    }
}

/// A qualifier and the places its national coach's board counts as qualifying (upstream
/// career_status.c `UpdateBoardConfidenceModifiers`'s `qualSlots`: not always the teams it puts
/// in the finals, which a season's end reads from `season.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JudgedQualifier {
    /// The qualifier, by id.
    pub competition: SymbolId,
    /// Its qualifying places.
    pub places: u16,
}

/// A cup advanced from another record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdvancedFrom {
    /// The cup, by id.
    pub cup: SymbolId,
    /// The record it is advanced from, a cup's id.
    pub record: SymbolId,
}

impl RulesFile for CompetitionClasses {
    const FILE_NAME: &'static str = "competition_classes.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    /// A file of a class each, as this crate writes it.
    const TEXT: &str = "{\n  \"national_teams\": [\n    \"_worldCup2Copy\"\n  ],\n  \
        \"continental\": [\n    \"_euroCup\",\n    \"_copaLibertadores\"\n  ]\n}\n";

    #[test]
    fn it_reads_and_writes_back() {
        let classes: CompetitionClasses = read(TEXT.as_bytes()).expect("classes");
        let id = |text: &str| SymbolId(text.to_owned());
        assert_eq!(classes.national_teams, [id("_worldCup2Copy")]);
        assert_eq!(
            classes.continental,
            [id("_euroCup"), id("_copaLibertadores")]
        );
        assert_eq!(write(&classes), TEXT.as_bytes());
    }

    #[test]
    fn the_season_ends_classes_read_and_write_back() {
        let text = "{\n  \"national_teams\": [],\n  \"continental\": [],\n  \
            \"promotion_play_offs\": [\n    \"_englishLeague\"\n  ],\n  \"advanced_from\": [\n    \
            {\n      \"cup\": \"_englishCup\",\n      \"record\": \"_englishCup_1\"\n    }\n  ]\n}\n";
        let classes: CompetitionClasses = read(text.as_bytes()).expect("classes");
        let id = |text: &str| SymbolId(text.to_owned());
        assert_eq!(classes.promotion_play_offs, [id("_englishLeague")]);
        assert_eq!(
            classes.advanced_from,
            [AdvancedFrom {
                cup: id("_englishCup"),
                record: id("_englishCup_1")
            }]
        );
        assert_eq!(write(&classes), text.as_bytes());
        let none: CompetitionClasses = read(TEXT.as_bytes()).expect("classes");
        assert!(none.promotion_play_offs.is_empty() && none.advanced_from.is_empty());
    }

    #[test]
    fn the_trophies_classes_read_and_write_back() {
        let text = "{\n  \"national_teams\": [],\n  \"continental\": [],\n  \
            \"trophies\": {\n    \"friendly\": \"_friendly\",\n    \"world_cup\": \"_worldCup2\",\n    \
            \"continental_cups\": [\n      \"_copaAmerica\"\n    ],\n    \
            \"championship_qualifiers\": [\n      {\n        \"competition\": \"_ecQualifyingGroup8\",\n        \
            \"places\": 1\n      }\n    ]\n  }\n}\n";
        let classes: CompetitionClasses = read(text.as_bytes()).expect("classes");
        let id = |text: &str| SymbolId(text.to_owned());
        let trophies = &classes.trophies;
        assert_eq!(trophies.friendly, Some(id("_friendly")));
        assert_eq!((&trophies.tour, &trophies.invitation), (&None, &None));
        assert_eq!(trophies.world_cup, Some(id("_worldCup2")));
        assert_eq!(trophies.continental_cups, [id("_copaAmerica")]);
        assert!(trophies.world_cup_qualifiers.is_empty());
        assert_eq!(
            trophies.championship_qualifiers,
            [JudgedQualifier {
                competition: id("_ecQualifyingGroup8"),
                places: 1
            }]
        );
        assert_eq!(write(&classes), text.as_bytes());
        let none: CompetitionClasses = read(TEXT.as_bytes()).expect("classes");
        assert!(none.trophies.is_empty(), "none absent");
    }

    #[test]
    fn an_unknown_class_does_not_read() {
        let error = read::<CompetitionClasses>(
            br#"{"national_teams": [], "continental": [], "domestic": []}"#,
        )
        .expect_err("no such class");
        assert!(error.to_string().contains("domestic"), "{error}");
    }
}
