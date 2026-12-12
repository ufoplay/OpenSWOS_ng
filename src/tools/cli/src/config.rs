//! What the command line plays with of the game's settings file (upstream's `SWOS.ini`): whether
//! the original's bugs are fixed (`[gameplay] fix_original_bugs`, and upstream's own settings of
//! three of them: [`Settings::bug_fixes`]). The rest is the command line's options'.

use std::path::Path;

use openswos_common::BugFixes;
use openswos_settings_ini_resource::{IniFile, Settings};

use crate::error::CliError;

/// The original's bugs a game is played without as the settings file `file` says: all of them
/// when it says nothing, or there is none.
///
/// # Errors
///
/// [`CliError::Read`] when the file cannot be read.
pub fn bug_fixes(file: Option<&Path>) -> Result<BugFixes, CliError> {
    let Some(path) = file else {
        return Ok(BugFixes::default());
    };
    let bytes = std::fs::read(path).map_err(|source| CliError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(Settings::read(&IniFile::new(bytes)).bug_fixes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_original_s_bugs_are_fixed_unless_the_settings_file_says_otherwise() {
        assert_eq!(bug_fixes(None).expect("no file"), BugFixes::all());
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("SWOS.ini");
        for (text, fixes) in [
            ("", BugFixes::all()),
            ("[gameplay]\nfix_original_bugs = true\n", BugFixes::all()),
            ("[gameplay]\nfix_original_bugs = false\n", BugFixes::empty()),
        ] {
            std::fs::write(&path, text).expect("written");
            assert_eq!(bug_fixes(Some(&path)).expect("read"), fixes, "{text}");
        }
    }

    #[test]
    fn a_settings_file_that_cannot_be_read_is_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        let missing = folder.path().join("SWOS.ini");
        assert!(matches!(
            bug_fixes(Some(&missing)),
            Err(CliError::Read { path, .. }) if path == missing
        ));
    }
}
