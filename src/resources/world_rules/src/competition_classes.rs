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
///   "advanced_from": [{ "cup": "_englishCup", "record": "_englishCup_1" }]
/// }
/// ```
///
/// `promotion_play_offs` and `advanced_from` may be absent: none.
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
    fn an_unknown_class_does_not_read() {
        let error = read::<CompetitionClasses>(
            br#"{"national_teams": [], "continental": [], "domestic": []}"#,
        )
        .expect_err("no such class");
        assert!(error.to_string().contains("domestic"), "{error}");
    }
}
