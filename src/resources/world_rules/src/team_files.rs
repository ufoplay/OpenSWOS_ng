//! `rules/team_files.json`: how the world's clubs are numbered across its team files.

use openswos_common::TeamFileNumber;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/team_files.json`.
///
/// ```json
/// {
///   "bases": [0, 16, 26, …],
///   "second_files": [],
///   "squad_numbers": false
/// }
/// ```
///
/// (written one number a line; `todays_names` only for a world that has them).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamFiles {
    /// Each team file's first global team number, by file number (256 of them, never going
    /// down): a club's global number is its file's base plus its place in the file (upstream
    /// `_teamsCountryNumbers`, src/swos_amiga_data_imports.c; `SetTeamGlobalNumbers`). The
    /// league tables of a career are kept by global number.
    pub bases: Vec<u16>,
    /// The countries whose clubs run over two team files (upstream src/world.c
    /// `World_SecondFile`): none in 96/97.
    pub second_files: Vec<SecondFile>,
    /// Whether careers and matches keep the players' own squad numbers (upstream
    /// `World_SquadNumbers`): not in 96/97.
    pub squad_numbers: bool,
    /// Whether a career's save names the national teams' files' sizes, and one made with others
    /// is refused (upstream src/save_format_json.c `national_file_sizes`, `save_national_ok`):
    /// not in 96/97 (written only when true).
    #[serde(default, skip_serializing_if = "is_false")]
    pub national_files: bool,
    /// The national teams renamed as their files load, in a world of today: none in 96/97.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub todays_names: Option<TodaysNames>,
    /// The team files of numbers no country has, each its roster (upstream src/world_baked.c
    /// `World_CountryTeamFile` for a number `countries.json` does not list: a confederation's
    /// guest clubs, who play its cups): none in 96/97 (written only when some).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guest_files: Vec<GuestFile>,
}

/// A team file of no country.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuestFile {
    /// Its number.
    pub number: TeamFileNumber,
    /// Its roster's file name in `teams/` (`GUESTS_AFC.json`).
    pub roster: String,
}

/// The national teams a world of today renames as their team files load (upstream src/teams.c
/// `LoadTeamFile`: the SWOS 96/97 Mod 4.1's `NAT_TEAM_TODAY`, its renamed copies of the
/// national teams' files).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TodaysNames {
    /// The team files whose teams are renamed.
    pub files: Vec<TeamFileNumber>,
    /// Each name renamed, and its name today.
    pub names: Vec<TodaysName>,
}

/// A national team's name, and its name today.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TodaysName {
    /// The name a team's record holds.
    pub name: String,
    /// Its name today.
    pub today: String,
}

/// A country's second team file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecondFile {
    /// The country.
    pub country: TeamFileNumber,
    /// Its second file's number: its clubs play for the country.
    pub file: TeamFileNumber,
}

/// Whether `value` is false (a flag not written).
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if"
)]
fn is_false(value: &bool) -> bool {
    !value
}

impl RulesFile for TeamFiles {
    const FILE_NAME: &'static str = "team_files.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    #[test]
    fn it_reads_and_writes_back() {
        let text = "{\n  \"bases\": [\n    0,\n    16\n  ],\n  \"second_files\": [\n    {\n      \
                    \"country\": 20,\n      \"file\": 197\n    }\n  ],\n  \"squad_numbers\": \
                    true\n}\n";
        let files: TeamFiles = read(text.as_bytes()).expect("team files");
        assert_eq!(
            files,
            TeamFiles {
                bases: vec![0, 16],
                second_files: vec![SecondFile {
                    country: TeamFileNumber(20),
                    file: TeamFileNumber(197)
                }],
                squad_numbers: true,
                national_files: false,
                todays_names: None,
                guest_files: Vec::new(),
            }
        );
        assert_eq!(write(&files), text.as_bytes());
    }

    #[test]
    fn the_guest_files_are_written_when_some() {
        let text = "{\n  \"bases\": [],\n  \"second_files\": [],\n  \"squad_numbers\": false,\n  \
                    \"guest_files\": [\n    {\n      \"number\": 187,\n      \"roster\": \
                    \"GUESTS_AFC.json\"\n    }\n  ]\n}\n";
        let files: TeamFiles = read(text.as_bytes()).expect("team files");
        assert_eq!(
            files.guest_files,
            vec![GuestFile {
                number: TeamFileNumber(187),
                roster: "GUESTS_AFC.json".to_owned(),
            }]
        );
        assert_eq!(write(&files), text.as_bytes());
    }

    #[test]
    fn the_national_files_flag_is_written_when_on() {
        let text = "{\n  \"bases\": [],\n  \"second_files\": [],\n  \"squad_numbers\": false,\n  \
                    \"national_files\": true\n}\n";
        let files: TeamFiles = read(text.as_bytes()).expect("team files");
        assert!(files.national_files);
        assert_eq!(write(&files), text.as_bytes());
    }

    #[test]
    fn today_s_names_read_and_write_back() {
        let text = "{\n  \"bases\": [],\n  \"second_files\": [],\n  \"squad_numbers\": false,\n  \
                    \"todays_names\": {\n    \"files\": [\n      80\n    ],\n    \"names\": [\n      \
                    {\n        \"name\": \"SWAZILAND\",\n        \"today\": \"ESWATINI\"\n      }\n    \
                    ]\n  }\n}\n";
        let files: TeamFiles = read(text.as_bytes()).expect("team files");
        assert_eq!(
            files.todays_names,
            Some(TodaysNames {
                files: vec![TeamFileNumber(80)],
                names: vec![TodaysName {
                    name: "SWAZILAND".to_owned(),
                    today: "ESWATINI".to_owned(),
                }],
            })
        );
        assert_eq!(write(&files), text.as_bytes());
    }

    #[test]
    fn a_base_is_a_word() {
        assert!(
            read::<TeamFiles>(br#"{"bases": [65536], "second_files": [], "squad_numbers": false}"#)
                .is_err()
        );
    }
}
