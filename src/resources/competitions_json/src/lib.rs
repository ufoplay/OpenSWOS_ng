#![doc = include_str!("../readme.md")]
// Resource crates handle untrusted data: every access is checked.
#![deny(clippy::indexing_slicing)]

pub mod countries;
pub mod cups;
pub mod file;
pub mod leagues;
pub mod shared;
pub mod tables;

use openswos_common::json::{Indent, NonAscii, TrailingNewline, to_text};
use openswos_common::{Exporter, Importer};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use countries::{Berths, Country, CountryCompetitions, CountryList, SeedBucket};
pub use cups::{Cup, CupKind, Playoff, Round, Tournament, TournamentKind};
pub use file::{
    CareerFile, CompetitionsFile, CountriesFile, CountryCompetitionsFile, CupsFile,
    LeagueBlocksFile, LeaguesFile, PlayoffsFile, QualifyingFile, SeedBucketsFile, TournamentsFile,
};
pub use leagues::{Continent, Division, InvalidContinent, League, NewCountry};
pub use shared::{
    CompetitionHeader, CompetitionType, InvalidCompetitionType, InvalidRuleBits, Names, RoundRules,
    RuleBits, SeedCountry, SymbolId, TeamSeed,
};
pub use tables::{
    BlockLeague, CareerContest, CompCupEntry, InvalidMarker, LeagueBlock, Marker, QualifyingGroup,
};

/// How upstream writes these files: characters beyond ASCII as they are
/// (`ensure_ascii=False`, scripts/export_competitions.py and scripts/world_import.py).
pub const NON_ASCII: NonAscii = NonAscii::Raw;

/// A competition JSON file and what about its text the model does not hold: whether it ends
/// with a newline (upstream's do not, World 2026-27's do), and its layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompetitionsDocument {
    /// The file.
    pub file: CompetitionsFile,
    /// Whether its text ends with a newline.
    pub trailing_newline: TrailingNewline,
    /// How its text is laid out.
    pub layout: Layout,
}

/// How a competition file's text is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// As the game's data and World 2026-27's are written: its `type` the file's
    /// ([`CompetitionsFile`]), its `count` before its records.
    #[default]
    Game,
    /// A world package's leagues as Europe 1984-85's are written (scripts/world_import.py):
    /// `"type": "leagues"`, its leagues before their count. Upstream reads the `leagues` key
    /// alone, whatever the type (src/save_format_json.c `dj_graph_parse_file`).
    WorldLeagues,
}

/// The `type` of a world package's leagues ([`Layout::WorldLeagues`]).
const WORLD_LEAGUES_TYPE: &str = "leagues";

/// A file's `type`, alone.
#[derive(Deserialize)]
struct Tagged {
    /// The `type` key.
    #[serde(rename = "type")]
    kind: String,
}

/// A world package's leagues as written ([`Layout::WorldLeagues`]).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorldLeagues {
    /// The `type` key: [`WORLD_LEAGUES_TYPE`].
    #[serde(rename = "type")]
    kind: String,
    /// The leagues.
    leagues: Vec<League>,
    /// The number of leagues.
    count: usize,
}

/// Why a competition JSON file does not decode or encode.
#[derive(Debug, Error)]
pub enum CompetitionsJsonError {
    /// Not valid JSON, or not a competition file.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// A layout written over a file it is not of ([`Layout::WorldLeagues`] is a leagues
    /// file's).
    #[error("a world package's leagues layout over a file of no leagues")]
    Layout,
    /// The `count` key disagrees with the records.
    #[error("count says {count} records, the file has {records}")]
    CountMismatch {
        /// The `count` key.
        count: usize,
        /// The records in the file.
        records: usize,
    },
}

/// The competition JSON format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompetitionsJsonFormat;

impl Importer for CompetitionsJsonFormat {
    type Model = CompetitionsDocument;
    type Error = CompetitionsJsonError;

    fn import(bytes: &[u8]) -> Result<CompetitionsDocument, CompetitionsJsonError> {
        let tagged: Tagged = serde_json::from_slice(bytes)?;
        let (file, layout) = if tagged.kind == WORLD_LEAGUES_TYPE {
            let WorldLeagues {
                kind: _,
                leagues,
                count,
            } = serde_json::from_slice(bytes)?;
            let file = CompetitionsFile::Leagues(LeaguesFile { count, leagues });
            (file, Layout::WorldLeagues)
        } else {
            (serde_json::from_slice(bytes)?, Layout::Game)
        };
        if let Some((count, records)) = file.count()
            && count != records
        {
            return Err(CompetitionsJsonError::CountMismatch { count, records });
        }
        Ok(CompetitionsDocument {
            file,
            trailing_newline: TrailingNewline::of(bytes),
            layout,
        })
    }
}

impl Exporter for CompetitionsJsonFormat {
    type Model = CompetitionsDocument;
    type Error = CompetitionsJsonError;

    fn export(model: &CompetitionsDocument) -> Result<Vec<u8>, CompetitionsJsonError> {
        let text = match (model.layout, &model.file) {
            (Layout::Game, file) => to_text(file, Indent::Two, NON_ASCII, model.trailing_newline)?,
            (Layout::WorldLeagues, CompetitionsFile::Leagues(file)) => {
                let written = WorldLeagues {
                    kind: WORLD_LEAGUES_TYPE.to_owned(),
                    leagues: file.leagues.clone(),
                    count: file.count,
                };
                to_text(&written, Indent::Two, NON_ASCII, model.trailing_newline)?
            }
            (
                Layout::WorldLeagues,
                CompetitionsFile::Cups(_)
                | CompetitionsFile::Tournaments(_)
                | CompetitionsFile::Playoffs(_)
                | CompetitionsFile::Qualifying(_)
                | CompetitionsFile::LeagueBlocks(_)
                | CompetitionsFile::Career(_)
                | CompetitionsFile::CountryCompetitions(_)
                | CompetitionsFile::Countries(_)
                | CompetitionsFile::SeedBuckets(_),
            ) => return Err(CompetitionsJsonError::Layout),
        };
        Ok(text.into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_count_is_reported() {
        let text = br#"{"type":"career_index","count":2,"contests":[]}"#;
        let error = CompetitionsJsonFormat::import(text).expect_err("a wrong count");
        assert!(matches!(
            error,
            CompetitionsJsonError::CountMismatch {
                count: 2,
                records: 0
            }
        ));
        assert_eq!(error.to_string(), "count says 2 records, the file has 0");
    }

    #[test]
    fn writes_upstreams_layout() {
        let text = "{\n  \"type\": \"career_index\",\n  \"count\": 0,\n  \"contests\": []\n}";
        let document = CompetitionsJsonFormat::import(text.as_bytes()).expect("valid");
        assert_eq!(document.trailing_newline, TrailingNewline::Absent);
        assert_eq!(
            CompetitionsJsonFormat::export(&document).ok(),
            Some(text.as_bytes().to_vec())
        );
    }

    #[test]
    fn a_world_package_s_leagues_are_read_and_written_in_their_own_layout() {
        let text = "{\n  \"type\": \"leagues\",\n  \"leagues\": [],\n  \"count\": 0\n}\n";
        let document = CompetitionsJsonFormat::import(text.as_bytes()).expect("valid");
        assert_eq!(document.layout, Layout::WorldLeagues);
        assert!(matches!(document.file, CompetitionsFile::Leagues(_)));
        assert_eq!(
            CompetitionsJsonFormat::export(&document).ok(),
            Some(text.as_bytes().to_vec())
        );
        let wrong = br#"{"type":"leagues","leagues":[],"count":1}"#;
        assert!(matches!(
            CompetitionsJsonFormat::import(wrong),
            Err(CompetitionsJsonError::CountMismatch { .. })
        ));
        let other = CompetitionsDocument {
            layout: Layout::WorldLeagues,
            ..CompetitionsJsonFormat::import(br#"{"type":"career_index","count":0,"contests":[]}"#)
                .expect("valid")
        };
        assert!(matches!(
            CompetitionsJsonFormat::export(&other),
            Err(CompetitionsJsonError::Layout)
        ));
    }

    #[test]
    fn writes_names_beyond_ascii_as_they_are() {
        let text = "{\n  \"type\": \"countries\",\n  \"count\": 1,\n  \"countries\": [\n    {\n      \"number\": 66,\n      \"name\": \"TÜRKIYE\",\n      \"define\": \"CN_TURKEY\",\n      \"team_file\": null\n    }\n  ]\n}\n";
        let document = CompetitionsJsonFormat::import(text.as_bytes()).expect("valid");
        assert_eq!(document.trailing_newline, TrailingNewline::Present);
        assert_eq!(
            CompetitionsJsonFormat::export(&document).ok(),
            Some(text.as_bytes().to_vec())
        );
    }
}
