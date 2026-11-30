//! The team file: the PC game's `DATA/TEAM.nnn` (one file per country, `nnn` being its
//! number), `DATA/TEAM.CUS` (the custom teams it ships), and the edited custom teams
//! `CUSTOMS.EDT` (what the game's EDIT CUSTOM TEAMS saves and loads; upstream `LoadTeamFile`
//! with extension 100) and `SAFE.EDT` (the PC game's spare copy).
//!
//! A big-endian `u16` count, then that many 684-byte team records ([`Team`]), and nothing
//! after them but, in a file SWOS United writes (include/kit_variants.h), the kits' appendix:
//! `KVAR`, the count again, each team's ten kit bytes with their variants (its records' kits
//! their base bytes, which the original reads). The PC game's files are not compressed (D9).

use openswos_common::{ByteReader, ByteWriter, Exporter, Importer, ReadError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::team::{RecordError, TEAM_RECORD_LEN, Team};

/// Bytes of the team count at the start of the file.
const TEAM_COUNT_LEN: usize = size_of::<u16>();

/// The kits' appendix's tag (upstream `KitVariants_TeamFileWrite`'s `"KVAR"`).
const KIT_APPENDIX_TAG: [u8; 4] = *b"KVAR";

/// A team's kit bytes in the appendix: both kits' shirt type and four colours.
pub const KIT_BYTES: usize = 10;

/// A team database file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TeamFile {
    /// The file's teams, in order, as their records hold them.
    pub teams: Vec<Team>,
    /// The kits' appendix: each team's kit bytes with their variants, when the file has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit_appendix: Option<Vec<[u8; KIT_BYTES]>>,
}

impl TeamFile {
    /// A file of `teams`, no appendix.
    #[must_use]
    pub fn of_teams(teams: Vec<Team>) -> Self {
        Self {
            teams,
            kit_appendix: None,
        }
    }

    /// Its teams as the game loads them (upstream `KitVariants_TeamFileRead`): each one's kits
    /// the appendix's, when the file has one.
    ///
    /// # Errors
    ///
    /// A [`TeamFileError::Team`] when an appendix's kit is not one.
    pub fn teams_as_loaded(&self) -> Result<Vec<Team>, TeamFileError> {
        let Some(appendix) = &self.kit_appendix else {
            return Ok(self.teams.clone());
        };
        self.teams
            .iter()
            .zip(appendix)
            .enumerate()
            .map(|(index, (team, kits))| {
                let mut team = team.clone();
                team.set_kits(kits)
                    .map_err(|source| TeamFileError::Team { index, source })?;
                Ok(team)
            })
            .collect()
    }
}

/// Why a team file does not decode or encode.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TeamFileError {
    /// The count is missing, or bytes follow the last team.
    #[error(transparent)]
    Read(#[from] ReadError),
    /// A team record does not decode.
    #[error("team {index}: {source}")]
    Team {
        /// The team's index in the file.
        index: usize,
        /// Why.
        source: RecordError,
    },
    /// More teams than the file's 16-bit count can hold.
    #[error("{count} teams do not fit a team file, which counts them in 16 bits")]
    TooManyTeams {
        /// The teams given.
        count: usize,
    },
}

/// The team-file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamFileFormat;

impl Importer for TeamFileFormat {
    type Model = TeamFile;
    type Error = TeamFileError;

    fn import(bytes: &[u8]) -> Result<TeamFile, TeamFileError> {
        let mut reader = ByteReader::new(bytes);
        let count = reader.read_u16_be()?;
        let teams = (0..usize::from(count))
            .map(|index| {
                Team::read(&mut reader).map_err(|source| TeamFileError::Team { index, source })
            })
            .collect::<Result<_, _>>()?;
        let kit_appendix = if reader.remaining() == 0 {
            None
        } else {
            appendix(&mut reader, count)
        };
        reader.finish()?;
        Ok(TeamFile {
            teams,
            kit_appendix,
        })
    }
}

impl Exporter for TeamFileFormat {
    type Model = TeamFile;
    type Error = TeamFileError;

    fn export(model: &TeamFile) -> Result<Vec<u8>, TeamFileError> {
        let count = team_count(model.teams.len())?;
        let mut writer =
            ByteWriter::with_capacity(TEAM_COUNT_LEN + model.teams.len() * TEAM_RECORD_LEN);
        writer.write_u16_be(count);
        for team in &model.teams {
            team.write(&mut writer);
        }
        if let Some(appendix) = &model.kit_appendix {
            writer.write_bytes(&KIT_APPENDIX_TAG);
            writer.write_u16_be(team_count(appendix.len())?);
            for kits in appendix {
                writer.write_bytes(kits);
            }
        }
        Ok(writer.into_bytes())
    }
}

/// The count field for `len` teams.
/// The kits' appendix after `count` records, when the bytes left are one (its tag, the count
/// again, a team's kit bytes each); none, the reader where it was, otherwise.
fn appendix(reader: &mut ByteReader<'_>, count: u16) -> Option<Vec<[u8; KIT_BYTES]>> {
    let mut ahead = reader.clone();
    if ahead.read_array::<4>().ok()? != KIT_APPENDIX_TAG || ahead.read_u16_be().ok()? != count {
        return None;
    }
    let kits = (0..count)
        .map(|_| ahead.read_array::<KIT_BYTES>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    *reader = ahead;
    Some(kits)
}

fn team_count(len: usize) -> Result<u16, TeamFileError> {
    u16::try_from(len).map_err(|_| TeamFileError::TooManyTeams { count: len })
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // fixed offsets into fixed-size test records
mod tests {
    use super::*;
    use crate::team::InvalidShirtType;
    use proptest::prelude::*;

    /// A file of `count` teams named TEAM 0, TEAM 1...
    fn file(count: u8) -> Vec<u8> {
        let mut bytes = vec![0, count];
        for index in 0..count {
            let mut record = vec![0u8; TEAM_RECORD_LEN];
            record[1] = index;
            record[5..10].copy_from_slice(b"TEAM ");
            record[10] = b'0' + index;
            bytes.extend(record);
        }
        bytes
    }

    #[test]
    fn decodes_the_teams_in_order() {
        let teams = TeamFileFormat::import(&file(3))
            .expect("a valid file")
            .teams;
        let names: Vec<String> = teams.iter().map(|team| team.name.text()).collect();
        assert_eq!(names, vec!["TEAM 0", "TEAM 1", "TEAM 2"]);
    }

    #[test]
    fn round_trips() {
        let bytes = file(2);
        let model = TeamFileFormat::import(&bytes).expect("a valid file");
        assert_eq!(TeamFileFormat::export(&model), Ok(bytes));
    }

    #[test]
    fn an_empty_file_has_no_teams() {
        let model = TeamFileFormat::import(&[0, 0]).expect("a valid file");
        assert_eq!(model, TeamFile::default());
        assert_eq!(TeamFileFormat::export(&model), Ok(vec![0, 0]));
    }

    #[test]
    fn a_missing_count_fails() {
        assert!(matches!(
            TeamFileFormat::import(&[1]),
            Err(TeamFileError::Read(ReadError::UnexpectedEnd { .. }))
        ));
    }

    #[test]
    fn a_count_beyond_the_data_names_the_team() {
        let mut bytes = file(2);
        bytes[1] = 3;
        let error = TeamFileFormat::import(&bytes).expect_err("one team short");
        assert!(
            matches!(error, TeamFileError::Team { index: 2, .. }),
            "{error}"
        );
        assert!(
            error
                .to_string()
                .starts_with("team 2: unexpected end of data"),
            "{error}"
        );
    }

    #[test]
    fn a_kits_appendix_is_kept_and_puts_the_variants_on() {
        let mut bytes = file(1);
        bytes.extend_from_slice(&KIT_APPENDIX_TAG);
        bytes.extend_from_slice(&1u16.to_be_bytes());
        // Copper (orange's second variant) stripes on a plain shirt, the second kit plain.
        let kits = [0, 0x23, 0x23, 1, 1, 0, 2, 2, 2, 2];
        bytes.extend_from_slice(&kits);
        let decoded = TeamFileFormat::import(&bytes).expect("decodes");
        assert_eq!(decoded.kit_appendix, Some(vec![kits]));
        assert_eq!(TeamFileFormat::export(&decoded).expect("encodes"), bytes);
        let loaded = decoded.teams_as_loaded().expect("loaded");
        assert_eq!(loaded[0].primary_kit.variants.stripes, 2);
        assert_eq!(
            decoded.teams[0].primary_kit.variants.stripes, 0,
            "the record's base bytes"
        );
        // Of another count, it is not an appendix.
        let mut wrong = file(1);
        wrong.extend_from_slice(&KIT_APPENDIX_TAG);
        wrong.extend_from_slice(&2u16.to_be_bytes());
        assert!(TeamFileFormat::import(&wrong).is_err());
    }

    #[test]
    fn bytes_after_the_last_team_fail() {
        let mut bytes = file(1);
        bytes.push(0);
        assert!(matches!(
            TeamFileFormat::import(&bytes),
            Err(TeamFileError::Read(ReadError::TrailingBytes {
                remaining: 1,
                ..
            }))
        ));
    }

    #[test]
    fn an_invalid_team_names_its_index() {
        let mut bytes = file(2);
        bytes[2 + TEAM_RECORD_LEN + 26] = 9;
        assert_eq!(
            TeamFileFormat::import(&bytes),
            Err(TeamFileError::Team {
                index: 1,
                source: RecordError::ShirtType(InvalidShirtType(9)),
            })
        );
    }

    #[test]
    fn the_count_holds_16_bits() {
        assert_eq!(team_count(usize::from(u16::MAX)), Ok(u16::MAX));
        assert_eq!(
            team_count(usize::from(u16::MAX) + 1),
            Err(TeamFileError::TooManyTeams {
                count: usize::from(u16::MAX) + 1
            })
        );
    }

    proptest! {
        #[test]
        fn importing_any_bytes_never_panics(bytes: Vec<u8>) {
            let _ = TeamFileFormat::import(&bytes);
        }
    }
}
