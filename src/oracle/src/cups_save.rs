//! The career save's cups' sections (M8 #6k2; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `world_cups`, `world_cupd`, `world_supercup`,
//! `cup_record`, `euro_title_holders`, `ic2026`): upstream's writer over the oracle's career
//! globals with the cups' parts a test writes, in World 2026-27, and the parts its loader leaves.

use crate::Oracle;
use crate::cup_record::CupRecordState;
use crate::ffi;
use crate::first_season_cup::Ic2026Raw;
use crate::level_cup::CupDRaw;
use crate::national_cups::CupsStateBytes;
use crate::super_cup::SuperCupRaw;

/// The state the sections hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CupsParts {
    /// `g_worldCups`.
    pub cups: CupsStateBytes,
    /// `g_worldCupD`.
    pub level_cup: CupDRaw,
    /// `g_worldSuperCup`.
    pub super_cups: SuperCupRaw,
    /// `g_cupRecord`.
    pub summary: CupRecordState,
    /// `_euroCupTitleHolderTeamId`, `_cupWinnersCupTitleHolderTeamId`,
    /// `_uefaCupTitleHolderTeamId`.
    pub holders: [u16; 3],
    /// `g_ic2026`.
    pub first_season_cup: Ic2026Raw,
}

impl Oracle {
    /// Upstream's career save (`SaveJson_WriteCareer`) of the career's globals with the cups'
    /// parts `parts`, in World 2026-27 of `super_cups` Super Cups and a level's cup when `level`:
    /// the save's bytes.
    ///
    /// # Errors
    ///
    /// The writer's failure.
    pub fn write_cups_save(
        &mut self,
        parts: &CupsParts,
        super_cups: i32,
        level: bool,
    ) -> Result<Vec<u8>, i16> {
        ffi::cups_save::write(parts, super_cups, level)
    }

    /// Upstream's career loader (`SaveJson_LoadCareer`) of the save `bytes` on the career's
    /// globals, the cups' parts zero before: its result (0 loaded, 1 refused) and the parts it
    /// left.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn load_cups_save(&mut self, bytes: &[u8]) -> Result<(i16, CupsParts), u16> {
        ffi::cups_save::load(bytes)
    }
}
