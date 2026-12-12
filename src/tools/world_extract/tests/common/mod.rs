//! What the completed worlds' tests share: a completion, or its skip.

use openswos_oracle::tables::InstallError;
use openswos_test_utils::skip::{Skip, report};
use std::path::Path;

use openswos_world_extract::commands::Completed;
use openswos_world_extract::error::ExtractError;

/// A world's completion (`openswos_world_extract::commands::complete_2627`, `complete_8485`)
/// into a folder.
pub(crate) type Complete = fn(Option<&Path>) -> Result<Completed, ExtractError>;

/// The world `complete` completes, written into the new folder `dir`, or `None` (the skip
/// reported) without the oracle or the network. Once a process: the baked install writes the
/// oracle's 96/97 tables for good.
pub(crate) fn completed(complete: Complete, dir: &Path) -> Option<Completed> {
    match complete(Some(dir)) {
        Ok(completed) => Some(completed),
        Err(ExtractError::Oracle(unavailable)) => {
            report(&Skip::new(unavailable.to_string()));
            None
        }
        Err(ExtractError::Install(InstallError::Unavailable(unavailable))) => {
            report(&Skip::new(unavailable.to_string()));
            None
        }
        Err(ExtractError::Download(reason)) => {
            report(&Skip::new(reason));
            None
        }
        Err(error) => panic!("{error}"),
    }
}
