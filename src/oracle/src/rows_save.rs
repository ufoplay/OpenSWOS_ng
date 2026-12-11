//! The career save's calendar and record rows (M8 #6k3e; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `retired_rows`, `season_extra_lines`):
//! upstream's writer over the rows a test adds (src/career_teams.c `RetiredRows_Add`,
//! src/season_extra.c `SeasonExtra_Add`, `SeasonExtra_Freeze`), and the rows its loader leaves.

use crate::Oracle;
use crate::ffi;
use crate::first_season_cup::{EXTRA_LINES, ExtraLineRaw};

/// A retired row added (`RetiredRows_Add`'s arguments): its slot, season and key, its long name
/// and its short one (none: the long one's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetiredAdd {
    /// `slot`.
    pub slot: u8,
    /// `season`.
    pub season: u8,
    /// `key`.
    pub key: u8,
    /// `longName`, to its first zero byte.
    pub long: Vec<u8>,
    /// `shortName`, to its first zero byte; none a null one.
    pub short: Option<Vec<u8>>,
}

/// A retired row read (`RetiredRows_At`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetiredRaw {
    /// Its slot.
    pub slot: u8,
    /// Its season.
    pub season: u8,
    /// Its key.
    pub key: u8,
    /// Its long name.
    pub long: Vec<u8>,
    /// Its short name.
    pub short: Vec<u8>,
}

/// A season's line added (`SeasonExtra_Add`), or added and frozen (`SeasonExtra_Freeze`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraAdd {
    /// The season.
    pub season: i32,
    /// The name, to its first zero byte.
    pub name: Vec<u8>,
    /// The code.
    pub code: i8,
    /// Frozen (`SeasonExtra_Freeze`).
    pub freeze: bool,
}

/// The rows a test adds in turn, from none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RowsParts {
    /// The retired rows added.
    pub retired: Vec<RetiredAdd>,
    /// The seasons' lines added.
    pub extras: Vec<ExtraAdd>,
}

/// The rows upstream's loader leaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowsLoaded {
    /// The retired rows, oldest first.
    pub retired: Vec<RetiredRaw>,
    /// The seasons' lines (`s_extra`), every season's.
    pub lines: Vec<[ExtraLineRaw; EXTRA_LINES]>,
}

impl Oracle {
    /// Upstream's career save written over the oracle's career with `parts`' rows added.
    ///
    /// # Errors
    ///
    /// Upstream's writer's failure code.
    pub fn write_rows_save(&mut self, parts: &RowsParts) -> Result<Vec<u8>, i16> {
        ffi::rows_save::write(parts)
    }

    /// Upstream's career save `bytes` loaded: its result and the rows it leaves.
    ///
    /// # Errors
    ///
    /// The harness's failure code.
    pub fn load_rows_save(&mut self, bytes: &[u8]) -> Result<(i16, RowsLoaded), u16> {
        ffi::rows_save::load(bytes)
    }
}
