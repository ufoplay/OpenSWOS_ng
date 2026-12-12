//! `rules/national_seasons.json`: a national coach's seasons: the national teams the job offers
//! count and the friendlies are drawn among, the seasons they hire in, each region's season
//! kinds and competitions, the World Cup's qualifying, the friendlies, each cycle's qualifying
//! teams (upstream src/competition_data.c's tables, src/career_season.c's and src/career_init.c's
//! readings of them).

use openswos_common::TeamFileNumber;
use openswos_competitions_json_resource::SymbolId;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// The entries of a season's competitions' list (upstream's `_cupPick…[5]`).
pub const PICKS: usize = 5;

/// A season's competitions' list.
pub type PickList = [Pick; PICKS];

/// `rules/national_seasons.json`.
///
/// ```json
/// {
///   "counted": 63,
///   "drawn": 142,
///   "hiring": [174762, 192238],
///   "regions": [{"file": 80, "season_kinds": [64, 128], "competitions": {"grouped": {…}}}],
///   "world_cup": {"file": 80, "groups": ["_worldCupQualifyingGroup1Copy"], "regions": []},
///   "friendlies": {"friendly": "_friendlyCopy", "invitation": "_invitationTournamentCopy",
///                  "tour": "_tourCopy", "tours": [{"file": 80, "name": "EUROPEAN TOUR"}]},
///   "cycles": [{"world_cup": null, "championship": 20485}]
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationalSeasons {
    /// The national teams the job offers count (upstream `_numNationalTeams`), none: all the
    /// records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted: Option<u16>,
    /// The national teams the friendlies' teams are drawn among (`_natTeamsRandLimit2`), none:
    /// all the records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<u16>,
    /// The seasons national teams hire in, a bit a season: the first region's file's
    /// (`_nationalSelectorSeasonMaskA`), the others' (`…B`).
    pub hiring: [u32; 2],
    /// The regions, the grouped one first.
    pub regions: Vec<NationalRegion>,
    /// The World Cup's qualifying.
    pub world_cup: WorldCupQualifying,
    /// The friendlies.
    pub friendlies: NationalFriendlies,
    /// Each cycle's qualifying teams (`_seasonCycleNationalFlagsA`, `…B`).
    pub cycles: Vec<NationalCycle>,
}

/// A region of national teams: their file, its seasons' kinds, its seasons' competitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationalRegion {
    /// Its national teams' file.
    pub file: TeamFileNumber,
    /// Its seasons' kinds (`_someTeamFlags`) by the season (`_careerTeamFlagsByRegionTable`).
    pub season_kinds: Vec<u8>,
    /// Its seasons' competitions.
    pub competitions: RegionCompetitions,
}

/// A region's seasons' competitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionCompetitions {
    /// The grouped region's (`setCupPickList_Europe`).
    Grouped(Box<GroupedCompetitions>),
    /// Another region's (`setCupPickListCommon`).
    Continental(Box<ContinentalCompetitions>),
}

/// The grouped region's seasons' competitions and its championship's qualifying groups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupedCompetitions {
    /// A World Cup's season, its first stage played.
    pub world_cup: PickList,
    /// A World Cup's season, its first stage pending.
    pub world_cup_invite: PickList,
    /// A championship's season, its first stage played.
    pub championship: PickList,
    /// A championship's season, its first stage pending.
    pub championship_invite: PickList,
    /// A World Cup's qualifying, the team its holder or host.
    pub world_qualifying_host: PickList,
    /// A World Cup's qualifying.
    pub world_qualifying: PickList,
    /// A championship's qualifying, the team its host.
    pub qualifying_host: PickList,
    /// A championship's qualifying.
    pub qualifying: PickList,
    /// Its championship's qualifying groups (`_ecQualifyingGroupsTable`), the last the short
    /// one: their career contests' copies.
    pub groups: Vec<SymbolId>,
}

/// Another region's seasons' competitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContinentalCompetitions {
    /// A World Cup's season, its first stage played.
    pub world_cup: PickList,
    /// A World Cup's season, its first stage pending.
    pub world_cup_invite: PickList,
    /// A World Cup's qualifying, the team its holder or host.
    pub cup_finalist: PickList,
    /// A World Cup's qualifying.
    pub cup_non_finalist: PickList,
    /// The region's cup's.
    pub cup: PickList,
    /// A season of none.
    pub invite: PickList,
}

/// An entry of a season's competitions' list: a mark, or a career contest's copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Pick {
    /// A mark.
    Mark(PickMark),
    /// A career contest's copy.
    Contest(SymbolId),
}

/// A mark of a season's competitions' list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickMark {
    /// The primary's division's mark (`-2`).
    Division,
    /// The list's end (`-1`).
    End,
    /// None (a null pointer).
    None,
}

/// The World Cup's qualifying: the grouped region's file and groups, the other regions'
/// qualifications in the order they are filled (`setupWorldCupQualifyingGroups`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldCupQualifying {
    /// The grouped region's national teams' file.
    pub file: TeamFileNumber,
    /// Its groups (`_worldCupQualifyingGroupsTable`), the last the short one: their career
    /// contests' copies.
    pub groups: Vec<SymbolId>,
    /// The other regions' qualifications.
    pub regions: Vec<RegionQualifying>,
}

/// A region's qualification of the World Cup: its file, its contest's copy, how its teams are
/// counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionQualifying {
    /// The region's national teams' file.
    pub file: TeamFileNumber,
    /// Its career contest's copy.
    pub contest: SymbolId,
    /// How its teams are counted.
    pub teams: QualifyingCount,
}

/// How a qualification's teams are counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualifyingCount {
    /// Its record's (a tournament's first stage's, a cup's round captions' base).
    Record,
    /// Its record's, its hosts of the region taken away, made even (Oceania's).
    Hosts,
}

/// The friendlies: the friendly's, the invitation tournament's and the tour's career contests'
/// copies, the tours one is drawn among (`_tourStringTable`'s order).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationalFriendlies {
    /// The friendly's copy.
    pub friendly: SymbolId,
    /// The invitation tournament's copy.
    pub invitation: SymbolId,
    /// The tour's copy.
    pub tour: SymbolId,
    /// The tours one is drawn among.
    pub tours: Vec<RegionTour>,
}

/// A region's tour: its national teams' file, the name the tour's copy is given for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionTour {
    /// The region's national teams' file.
    pub file: TeamFileNumber,
    /// Its name (upstream `_tourStringTable`'s).
    pub name: String,
}

/// A cycle's qualifying teams: the World Cup's (none: upstream's -1) and the championship's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NationalCycle {
    /// The World Cup's qualifying team.
    pub world_cup: Option<u16>,
    /// The championship's qualifying team.
    pub championship: u16,
}

impl RulesFile for NationalSeasons {
    const FILE_NAME: &'static str = "national_seasons.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    /// A list of the friendly, the division's mark, the end, none.
    const LIST: &str = r#"["_friendlyCopy", "division", "end", "none", "none"]"#;

    #[test]
    fn the_file_reads_and_writes_back() {
        let text = format!(
            r#"{{"counted": 63, "drawn": 142, "hiring": [1, 2],
            "regions": [
              {{"file": 80, "season_kinds": [64, 128], "competitions": {{"grouped": {{
                "world_cup": {LIST}, "world_cup_invite": {LIST}, "championship": {LIST},
                "championship_invite": {LIST}, "world_qualifying_host": {LIST},
                "world_qualifying": {LIST}, "qualifying_host": {LIST}, "qualifying": {LIST},
                "groups": ["_g1"]}}}}}},
              {{"file": 82, "season_kinds": [66], "competitions": {{"continental": {{
                "world_cup": {LIST}, "world_cup_invite": {LIST}, "cup_finalist": {LIST},
                "cup_non_finalist": {LIST}, "cup": {LIST}, "invite": {LIST}}}}}}}],
            "world_cup": {{"file": 80, "groups": ["_w1"], "regions": [
              {{"file": 85, "contest": "_oceaniaCopy", "teams": "hosts"}},
              {{"file": 82, "contest": "_southCopy", "teams": "record"}}]}},
            "friendlies": {{"friendly": "_friendlyCopy", "invitation": "_inviteCopy",
              "tour": "_tourCopy", "tours": [{{"file": 80, "name": "EUROPEAN TOUR"}},
                {{"file": 81, "name": "AFRICAN TOUR"}}]}},
            "cycles": [{{"world_cup": null, "championship": 20485}},
              {{"world_cup": 20480, "championship": 1}}]}}"#
        );
        let seasons: NationalSeasons = read(text.as_bytes()).expect("the file");
        assert_eq!(seasons.counted, Some(63));
        let [europe, south] = seasons.regions.as_slice() else {
            panic!("two regions");
        };
        let RegionCompetitions::Grouped(grouped) = &europe.competitions else {
            panic!("the grouped region first");
        };
        assert_eq!(
            grouped.world_cup,
            [
                Pick::Contest(SymbolId("_friendlyCopy".to_owned())),
                Pick::Mark(PickMark::Division),
                Pick::Mark(PickMark::End),
                Pick::Mark(PickMark::None),
                Pick::Mark(PickMark::None),
            ]
        );
        assert!(matches!(
            south.competitions,
            RegionCompetitions::Continental(_)
        ));
        let [oceania, _] = seasons.world_cup.regions.as_slice() else {
            panic!("two qualifications");
        };
        assert_eq!(oceania.teams, QualifyingCount::Hosts);
        let [first, _] = seasons.cycles.as_slice() else {
            panic!("two cycles");
        };
        assert_eq!(first.world_cup, None);
        let [_, africa] = seasons.friendlies.tours.as_slice() else {
            panic!("two tours");
        };
        assert_eq!(
            (africa.file, africa.name.as_str()),
            (TeamFileNumber(81), "AFRICAN TOUR")
        );
        let written = write(&seasons);
        let again: NationalSeasons = read(&written).expect("written");
        assert_eq!(again, seasons);
        assert_eq!(write(&again), written, "byte for byte");
    }

    #[test]
    fn a_world_may_leave_the_counts_to_its_records() {
        let text = br#"{"hiring": [0, 0], "regions": [],
            "world_cup": {"file": 80, "groups": [], "regions": []},
            "friendlies": {"friendly": "_f", "invitation": "_i", "tour": "_t", "tours": []},
            "cycles": []}"#;
        let seasons: NationalSeasons = read(text).expect("the file");
        assert_eq!((seasons.counted, seasons.drawn), (None, None));
        assert!(
            !String::from_utf8(write(&seasons))
                .expect("text")
                .contains("counted")
        );
    }

    #[test]
    fn an_unknown_key_or_mark_is_refused() {
        let unknown = br#"{"hiring": [0, 0], "regions": [], "extra": 1,
            "world_cup": {"file": 80, "groups": [], "regions": []},
            "friendlies": {"friendly": "_f", "invitation": "_i", "tour": "_t", "tours": []},
            "cycles": []}"#;
        assert!(read::<NationalSeasons>(unknown).is_err());
        assert!(serde_json::from_str::<QualifyingCount>(r#""both""#).is_err());
    }
}
