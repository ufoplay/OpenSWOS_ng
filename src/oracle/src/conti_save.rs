//! The career save's continental cups' sections (M8 #6k3b; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `conti_holders`, `conti_edition`): upstream's
//! writer over the oracle's career globals with the cups' holders and edition a test writes,
//! and those its loader leaves.

use crate::Oracle;
use crate::conti::{ContiClub, ContiEdition};
use crate::ffi;

/// The state the sections hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContiParts {
    /// `CT_ST.mark`.
    pub holders_mark: u16,
    /// `CT_ST.season`.
    pub season: u16,
    /// `CT_ST.hold`, all 16.
    pub hold: Vec<ContiClub>,
    /// `CT_ED`.
    pub edition: ContiEdition,
    /// `g_contiMainCup`.
    pub main_cup: u8,
}

impl Oracle {
    /// Upstream's career save (`SaveJson_WriteCareer`) of the career's globals with the
    /// continental cups' holders and edition `parts`: the save's bytes.
    ///
    /// # Errors
    ///
    /// The writer's failure.
    pub fn write_conti_save(&mut self, parts: &ContiParts) -> Result<Vec<u8>, i16> {
        ffi::conti_save::write(parts)
    }

    /// Upstream's career loader (`SaveJson_LoadCareer`) of the save `bytes` on the career's
    /// globals, the engine as a process starts before: its result (0 loaded, 1 refused) and the
    /// state it left.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn load_conti_save(&mut self, bytes: &[u8]) -> Result<(i16, ContiParts), u16> {
        ffi::conti_save::load(bytes)
    }
}
