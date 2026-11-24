//! `rules/league_splits.json`: the league divisions that split mid-season (upstream
//! src/league_split.c, the SWOS 96/97 Mod's tools/split.py; MIT, Davide Lorigliola). After its
//! first days the table is frozen into groups of places, each playing on among itself, its
//! points kept, halved or counted again; or a fixture list of its own takes over. A division may
//! also carry only its own number of meetings. Optional: a world without the file splits none.
//!
//! The Mod's tables (`SP_TAB` entries, upstream's `kWorld2627Splits`) hold the same as bytes:
//! [`table`] reads and writes them.

pub mod table;

use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/league_splits.json`.
///
/// ```json
/// {
///   "splits": [
///     {
///       "country": 37, "division": 0, "clubs": 12, "cycles": 4, "days_before": 33,
///       "days": [[{"home": 5, "away": 1, "matrix": true}, …], …],
///       "weeks": null,
///       "stages": [
///         {
///           "first_day": 0,
///           "groups": [{"first": 0, "size": 6, "points": "kept"}, …],
///           "reset": false, "keep": false, "rows": false, "wins": false,
///           "hosts": [[0, 1, …], …], "places": null, "members": null,
///           "stage_title": null, "table": null, "annual": false
///         }
///       ]
///     }
///   ]
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeagueSplits {
    /// The split divisions.
    pub splits: Vec<LeagueSplit>,
}

/// A division's split (an `SP_TAB` entry): the division by its country, its league record's
/// division and its clubs; its own cycles; the days before the split; each day after it; the
/// days' weeks; its stages. No stage: the division only plays its own cycles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeagueSplit {
    /// The country (its team file).
    pub country: u8,
    /// The division of its league record.
    pub division: u8,
    /// Its clubs: a league of another size does not split.
    pub clubs: u8,
    /// Its cycles: the meetings before the split, one more with a split (the engine's league
    /// must not end at it).
    pub cycles: u8,
    /// The days before the split.
    pub days_before: u8,
    /// Each day after the split, its matches in order.
    pub days: Vec<Vec<SplitPair>>,
    /// Each day's week, before and after the split (their real dates), none: the engine's.
    pub weeks: Option<Vec<u8>>,
    /// Its stages, the first from the split's first day.
    pub stages: Vec<SplitStage>,
}

/// A match of a day after the split: its two places (rows in a fixture list), and whether its
/// host comes from the stage's matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitPair {
    /// The home side.
    pub home: u8,
    /// The away side.
    pub away: u8,
    /// Its host from the stage's matrix, the meetings before the split ("balance": the club
    /// that hosted the other fewer times).
    pub matrix: bool,
}

/// A stage of the split: from its first day, its groups, how it starts and how its table ties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitStage {
    /// Its first day after the split.
    pub first_day: u8,
    /// Its groups (at most 4): each its places and its points rule.
    pub groups: Vec<SplitGroup>,
    /// Every figure from 0 at its start.
    pub reset: bool,
    /// The table before it kept (Malta's Opening Round, its title play-off's seeds).
    pub keep: bool,
    /// Its days' pairs are rows (a fixture list), not places in the frozen table.
    pub rows: bool,
    /// More wins break a tie on points (the MLS), not more points before rounding.
    pub wins: bool,
    /// Its host matrix, by the clubs' slots before the split: 0, the second club hosts.
    pub hosts: Option<Vec<Vec<u8>>>,
    /// Its places: the new place `p`, the frozen table's place `places[p]`.
    pub places: Option<Vec<u8>>,
    /// Its groups by membership (zones): each row's group.
    pub members: Option<Vec<u8>>,
    /// The play-off its end builds (the stage-title knockout), by its number.
    pub stage_title: Option<u8>,
    /// The stage table its end keeps (the league's bank, `league_playoffs.json`).
    pub table: Option<u8>,
    /// That table is the annual one.
    pub annual: bool,
}

/// A group of places and its points rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitGroup {
    /// Its first place (from 0).
    pub first: u8,
    /// Its places.
    pub size: u8,
    /// Its points at the split.
    pub points: PointsRule,
}

/// A group's points at the split (the points before it are the first tie-break).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointsRule {
    /// Kept.
    Kept,
    /// Halved, rounded up.
    HalfUp,
    /// Halved, rounded down.
    HalfDown,
    /// From 0.
    FromZero,
    /// Half those won against the group's clubs.
    HeadToHeadHalf,
}

impl RulesFile for LeagueSplits {
    const FILE_NAME: &'static str = "league_splits.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    /// A file of one split, as this crate writes it.
    const TEXT: &str = "{\n  \"splits\": [\n    {\n      \"country\": 31,\n      \"division\": 0,\n      \
        \"clubs\": 4,\n      \"cycles\": 3,\n      \"days_before\": 6,\n      \"days\": [\n        [\n          \
        {\n            \"home\": 0,\n            \"away\": 1,\n            \"matrix\": true\n          }\n        \
        ]\n      ],\n      \"weeks\": null,\n      \"stages\": [\n        {\n          \"first_day\": 0,\n          \
        \"groups\": [\n            {\n              \"first\": 0,\n              \"size\": 2,\n              \
        \"points\": \"half_up\"\n            }\n          ],\n          \"reset\": false,\n          \
        \"keep\": true,\n          \"rows\": false,\n          \"wins\": false,\n          \"hosts\": null,\n          \
        \"places\": [\n            1,\n            0\n          ],\n          \"members\": null,\n          \
        \"stage_title\": 2,\n          \"table\": null,\n          \"annual\": false\n        }\n      ]\n    \
        }\n  ]\n}\n";

    #[test]
    fn it_reads_and_writes_back() {
        let splits: LeagueSplits = read(TEXT.as_bytes()).expect("splits");
        assert_eq!(
            splits.splits,
            [LeagueSplit {
                country: 31,
                division: 0,
                clubs: 4,
                cycles: 3,
                days_before: 6,
                days: vec![vec![SplitPair {
                    home: 0,
                    away: 1,
                    matrix: true,
                }]],
                weeks: None,
                stages: vec![SplitStage {
                    first_day: 0,
                    groups: vec![SplitGroup {
                        first: 0,
                        size: 2,
                        points: PointsRule::HalfUp,
                    }],
                    reset: false,
                    keep: true,
                    rows: false,
                    wins: false,
                    hosts: None,
                    places: Some(vec![1, 0]),
                    members: None,
                    stage_title: Some(2),
                    table: None,
                    annual: false,
                }],
            }]
        );
        assert_eq!(String::from_utf8(write(&splits)).expect("text"), TEXT);
    }

    #[test]
    fn an_unknown_points_rule_or_field_does_not_read() {
        let text = TEXT.replace("half_up", "doubled");
        let error = read::<LeagueSplits>(text.as_bytes()).expect_err("no such rule");
        assert!(error.to_string().contains("doubled"), "{error}");
        let text = TEXT.replace("\"annual\"", "\"yearly\"");
        let error = read::<LeagueSplits>(text.as_bytes()).expect_err("no such field");
        assert!(error.to_string().contains("yearly"), "{error}");
    }
}
