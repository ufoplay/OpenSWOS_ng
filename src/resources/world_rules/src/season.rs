//! `rules/season.json`: how a season ends: the countries it goes through, the continental cups
//! their clubs qualify for (the Copa Libertadores, the European cups and their seed groups), a
//! national coach's finals' qualifiers.

use openswos_common::TeamFileNumber;
use openswos_competitions_json_resource::SymbolId;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/season.json`.
///
/// ```json
/// {
///   "end": {
///     "countries": [0, 1, 76, …],
///     "own_country_first": true
///   }
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Season {
    /// The season's end.
    pub end: SeasonEnd,
}

/// The season's end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeasonEnd {
    /// The countries whose competitions end the season and send clubs to the European cups,
    /// in its order (upstream `_careerCompetitionIdRemapTable`, src/competition_data.c; a
    /// world's `World_SeasonCountries`). The order is the draws' and the places'.
    pub countries: Vec<TeamFileNumber>,
    /// Whether a club coach's own country ends its season first, then the others in their
    /// order (upstream career_season.c `Career_AdvanceToNextSeason_UpdateCompetitions`).
    pub own_country_first: bool,
    /// The Copa Libertadores' qualification, none when the world plays none (upstream
    /// src/career_copa.c).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copa: Option<CopaQualifying>,
    /// The European cups at the season's end, none when the world plays them by its own
    /// components (upstream src/career_eurocups.c, src/career_season.c).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub european: Option<EuropeanEnd>,
    /// The European Championship's qualifiers a national coach's season ends (upstream
    /// `Career_UpdateEuropeanChampionshipCompetitions`), none when the world has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub championship: Option<FinalsQualifying>,
    /// The World Cup's qualifiers a national coach's season ends (upstream
    /// `Career_UpdateWorldCupCompetitions`), none when the world has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world_cup: Option<FinalsQualifying>,
}

/// The European cups at the season's end: the cups, each played in its career contest's copy
/// (upstream `_euroCupCopy`, `_cupWinnersCupCopy`, `_uefaCupCopy`), and each cup's seed groups
/// the countries sending clubs are drawn from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EuropeanEnd {
    /// The champions' cup, the cup winners' cup, the UEFA Cup, by id.
    pub cups: Vec<SymbolId>,
    /// Each cup's seed groups, in the cups' order (upstream `_euroCupQualGroupSeedLists_4_6_11`,
    /// `_euroCupQualGroupSeedListsReduced_4_6_11`, `_euroCupQualGroupSeedBuckets_15_18_22`).
    pub seeds: Vec<Vec<SeedGroup>>,
}

/// A seed group: its countries in their order, how many are taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeedGroup {
    /// The countries (a country again for each place more it is given).
    pub countries: Vec<TeamFileNumber>,
    /// How many are taken.
    pub take: u16,
}

/// A finals' qualifiers: the national teams' file whose coach plays them (none: any national
/// coach), the finals, its qualifiers in their order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinalsQualifying {
    /// The national teams' file whose coach plays them, none for any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<TeamFileNumber>,
    /// The finals, by id: its career copy's list takes the qualified teams.
    pub finals: SymbolId,
    /// Its qualifiers, in their order.
    pub qualifiers: Vec<FinalsQualifier>,
}

/// A qualifier of a finals': the competition, the teams it qualifies, the career's own count of
/// its teams (an index of the save's `comp_copy_dynamic`), when it keeps one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinalsQualifier {
    /// The qualifier, by id.
    pub competition: SymbolId,
    /// The teams it qualifies.
    pub places: u16,
    /// The career's own count of its teams, by its index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted: Option<u8>,
}

/// A continental cup two places each of its countries' leagues qualify for (upstream
/// src/career_copa.c: the Copa Libertadores).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopaQualifying {
    /// The cup, by id: a career contest's (`Comp_ById(COMPID_copaLibertadores)`).
    pub competition: SymbolId,
    /// Its countries, in their order (`s_copaEligibleMaster`).
    pub countries: Vec<TeamFileNumber>,
    /// Its entrants once all are in (`Career_CopaLibertadoresExpectedTeamCount`'s 20).
    pub entrants: u16,
}

impl RulesFile for Season {
    const FILE_NAME: &'static str = "season.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    #[test]
    fn it_reads_and_writes_back() {
        let text = "{\n  \"end\": {\n    \"countries\": [\n      0,\n      1,\n      76\n    ],\n    \
                    \"own_country_first\": true\n  }\n}\n";
        let season: Season = read(text.as_bytes()).expect("a season");
        assert_eq!(
            season.end.countries,
            [TeamFileNumber(0), TeamFileNumber(1), TeamFileNumber(76)]
        );
        assert!(season.end.own_country_first);
        assert_eq!(write(&season), text.as_bytes());
    }

    #[test]
    fn the_cups_and_the_finals_read_and_write_back() {
        let text = br#"{"end": {"countries": [8], "own_country_first": true,
            "european": {"cups": ["_euroCup"], "seeds": [[{"countries": [8, 8], "take": 1}]]},
            "championship": {"file": 80, "finals": "_ec", "qualifiers": [{"competition": "_ec1", "places": 2}]},
            "world_cup": {"finals": "_wc", "qualifiers": [{"competition": "_wc8", "places": 2, "counted": 0}]}}}"#;
        let season: Season = read(text).expect("a season");
        let european = season.end.european.as_ref().expect("the European cups");
        let [cup] = european.seeds.as_slice() else {
            panic!("one cup");
        };
        let [group] = cup.as_slice() else {
            panic!("one group");
        };
        assert_eq!(group.countries, [TeamFileNumber(8); 2]);
        let championship = season.end.championship.as_ref().expect("the championship");
        assert_eq!(championship.file, Some(TeamFileNumber(80)));
        let world_cup = season.end.world_cup.as_ref().expect("the World Cup");
        let [qualifier] = world_cup.qualifiers.as_slice() else {
            panic!("one qualifier");
        };
        assert_eq!((world_cup.file, qualifier.counted), (None, Some(0)));
        let written = write(&season);
        assert_eq!(read::<Season>(&written).expect("written back"), season);
    }

    #[test]
    fn a_country_is_a_byte() {
        assert!(
            read::<Season>(br#"{"end": {"countries": [256], "own_country_first": true}}"#).is_err()
        );
    }
}
