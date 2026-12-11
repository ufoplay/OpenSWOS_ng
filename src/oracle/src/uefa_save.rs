//! The career save's UEFA sections (M8 #6k3c; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `uefa_coef`, `uefa_qualifying`): upstream's
//! writer over the oracle's career globals with the coefficients and qualifying state a test
//! writes, and those its loader leaves.

use crate::Oracle;
use crate::ffi;
use crate::uefa_access::QualState;
use crate::uefa_coef::CoefState;

/// The state the sections hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UefaParts {
    /// `g_uefaCoef`.
    pub coef: CoefState,
    /// `g_uqState`.
    pub qualifying: QualState,
}

impl Oracle {
    /// Upstream's career save (`SaveJson_WriteCareer`) of the career's globals with the UEFA
    /// coefficients and qualifying state `parts`: the save's bytes.
    ///
    /// # Errors
    ///
    /// The writer's failure.
    pub fn write_uefa_save(&mut self, parts: &UefaParts) -> Result<Vec<u8>, i16> {
        ffi::uefa_save::write(parts)
    }

    /// Upstream's career loader (`SaveJson_LoadCareer`) of the save `bytes` on the career's
    /// globals, both zero before: its result (0 loaded, 1 refused) and the state it left.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn load_uefa_save(&mut self, bytes: &[u8]) -> Result<(i16, UefaParts), u16> {
        ffi::uefa_save::load(bytes)
    }
}
