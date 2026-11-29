//! `rules/europe.json`: the European cups' first season's clubs, each cup's file (upstream
//! src/career_teams.c `LoadSomeEuroCup`: `data/eurocup.tmd`, `eurocwc.tmd`, `uefacup.tmd`), in
//! the order a new career loads them (src/career_init.c `InitCareer`). The files are your copy
//! of the game's, which the assembled package holds (`teams/*.TMD`).

use openswos_competitions_json_resource::SymbolId;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

/// `rules/europe.json`.
///
/// ```json
/// {
///   "first_season": [
///     {"cup": "_euroCup", "file": "EUROCUP.TMD"}
///   ]
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Europe {
    /// The first season's clubs' files, in their loading order.
    pub first_season: Vec<FirstSeasonFile>,
}

/// A European cup's first season's clubs: the cup, its file in the package's `teams/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirstSeasonFile {
    /// The cup, by id.
    pub cup: SymbolId,
    /// Its clubs' file.
    pub file: String,
}

impl RulesFile for Europe {
    const FILE_NAME: &'static str = "europe.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    #[test]
    fn it_reads_and_writes_back() {
        let text = br#"{"first_season": [{"cup": "_euroCup", "file": "EUROCUP.TMD"},
            {"cup": "_uefaCup", "file": "UEFACUP.TMD"}]}"#;
        let europe: Europe = read(text).expect("the file");
        let [first, second] = europe.first_season.as_slice() else {
            panic!("two files");
        };
        assert_eq!(first.cup.as_str(), "_euroCup");
        assert_eq!(second.file, "UEFACUP.TMD");
        let written = write(&europe);
        assert_eq!(read::<Europe>(&written).expect("written back"), europe);
        assert!(read::<Europe>(br#"{"first_season": [], "seeds": []}"#).is_err());
    }
}
