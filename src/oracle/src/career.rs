//! The career's state (M7 #1): upstream's career globals set and read by its save's scalar table
//! (src/save_format_json.c `s_career_scalars`), each field as the save writes and loads it.

use crate::Oracle;
use crate::ffi;

/// The career club's record's bytes (`_careerTeam`: a team file's header and 32 players').
pub const CLUB_RECORD: usize = 1292;

/// A career scalar's kind (the table's field type).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarKind {
    /// `FLD_U8`.
    U8,
    /// `FLD_S8`.
    S8,
    /// `FLD_U16`.
    U16,
    /// `FLD_S16`.
    S16,
    /// `FLD_U32`.
    U32,
    /// `FLD_S32`.
    S32,
    /// `FLD_STR`: a string ended within its bytes.
    Text,
    /// `FLD_BYTES`: its bytes.
    Bytes,
    /// `FLD_U16_ARRAY`: words of 16 bits.
    Words16,
    /// `FLD_U32_ARRAY`: words of 32 bits.
    Words32,
}

/// A career scalar's field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScalarField {
    /// Its name (the save's).
    pub name: String,
    /// Its kind.
    pub kind: ScalarKind,
    /// Its bytes: a string's, a buffer's, an array's.
    pub size: usize,
}

/// A career scalar's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScalarValue {
    /// A number's.
    Number(i64),
    /// A string's (to its end) or a buffer's.
    Bytes(Vec<u8>),
    /// An array's words.
    Words(Vec<u32>),
}

impl Oracle {
    /// The career's scalar table's fields, in its order.
    #[must_use]
    pub fn career_scalar_fields(&mut self) -> Vec<ScalarField> {
        ffi::career::fields()
    }

    /// Each named career scalar set (a string, a buffer or an array its bytes past `values`'
    /// none).
    ///
    /// # Errors
    ///
    /// A name the table does not hold, or a value not of its field's kind or past its size.
    pub fn set_career_scalars(&mut self, values: &[(String, ScalarValue)]) -> Result<(), String> {
        ffi::career::set(values)
    }

    /// Every career scalar as upstream has it: a string to its end, a buffer and an array whole.
    #[must_use]
    pub fn career_scalars(&mut self) -> Vec<(String, ScalarValue)> {
        ffi::career::get()
    }

    /// The career club's record set to `club` (`_careerTeam`).
    pub fn set_career_club(&mut self, club: &[u8; CLUB_RECORD]) {
        ffi::career::set_club(club);
    }

    /// The career club's record as upstream has it.
    #[must_use]
    pub fn career_club(&mut self) -> [u8; CLUB_RECORD] {
        ffi::career::club()
    }
}
