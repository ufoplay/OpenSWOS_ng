//! The built-in tactics' folder (upstream `bin/data_json/tactics/`, our `data/tactics/`): every
//! file a preset's, each read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use openswos_common::Importer;
use openswos_tac_resource::TeamTactics;
use thiserror::Error;

use crate::{PresetFile, TacticsJsonFormat};

/// Why a tactics folder cannot be read.
#[derive(Debug, Error)]
pub enum FolderError {
    /// The folder or a file cannot be read.
    #[error("cannot read {path}: {source}")]
    Read {
        /// The folder or the file.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
    /// A file that is no preset's (its name none of [`PresetFile::parse`]'s).
    #[error("{0}: not a built-in tactics file")]
    NotPreset(PathBuf),
    /// A preset's file that is not tactics.
    #[error("{path}: {reason}")]
    Tactics {
        /// The file.
        path: PathBuf,
        /// Why.
        reason: String,
    },
}

/// The tactics of folder `dir`, by preset file.
///
/// # Errors
///
/// A [`FolderError`]: a file not a preset's refused, as one that does not read.
pub fn read_folder(dir: &Path) -> Result<BTreeMap<PresetFile, TeamTactics>, FolderError> {
    let read_error = |path: &Path| {
        let path = path.to_path_buf();
        move |source| FolderError::Read { path, source }
    };
    let mut tactics = BTreeMap::new();
    for entry in std::fs::read_dir(dir).map_err(read_error(dir))? {
        let path = entry.map_err(read_error(dir))?.path();
        let file = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(PresetFile::parse)
            .ok_or_else(|| FolderError::NotPreset(path.clone()))?;
        let bytes = std::fs::read(&path).map_err(read_error(&path))?;
        let json = TacticsJsonFormat::import(&bytes).map_err(|error| FolderError::Tactics {
            path: path.clone(),
            reason: error.to_string(),
        })?;
        tactics.insert(file, json.tactics);
    }
    Ok(tactics)
}

#[cfg(test)]
mod tests {
    use openswos_test_utils::tactics_path;

    use super::*;
    use crate::{Preset, Release};

    /// The built-in tactics' files: the twelve presets, the Amiga original's and the DOS
    /// release's four re-tuned formations (upstream's twenty), SWOS 2020's improved twelve.
    const BUILT_IN: usize = 32;

    #[test]
    fn the_built_in_tactics_are_upstream_s_twenty_files_and_the_expert_set() {
        let tactics = read_folder(&tactics_path()).expect("the tactics");
        assert_eq!(tactics.len(), BUILT_IN);
        for preset in Preset::ALL {
            let file = PresetFile {
                preset,
                release: Release::Shipped,
            };
            assert!(tactics.contains_key(&file), "{preset:?}");
        }
    }

    #[test]
    fn a_file_not_a_preset_s_is_named() {
        let dir = tempfile::tempdir().expect("a temp dir");
        std::fs::write(dir.path().join("notes.txt"), "hello").expect("a stray file");
        let error = read_folder(dir.path()).expect_err("not a preset");
        assert!(
            matches!(&error, FolderError::NotPreset(path) if path.ends_with("notes.txt")),
            "{error}"
        );
    }

    #[test]
    fn a_preset_s_file_not_tactics_is_refused() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let file = PresetFile {
            preset: Preset::FourFourTwo,
            release: Release::Shipped,
        };
        std::fs::write(dir.path().join(file.file_name()), "{}").expect("a broken preset");
        let error = read_folder(dir.path()).expect_err("not tactics");
        assert!(matches!(error, FolderError::Tactics { .. }), "{error}");
    }

    #[test]
    fn a_missing_folder_is_named() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let missing = dir.path().join("none");
        let error = read_folder(&missing).expect_err("no folder");
        assert!(
            matches!(&error, FolderError::Read { path, .. } if *path == missing),
            "{error}"
        );
    }
}
