//! The match state (upstream src/sim_state.c): its registry's regions and their portable
//! encoding, upstream's load and save of it, its checksums.

use crate::Oracle;
use crate::ffi;

/// A region of the registry as this build holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimRegion {
    /// Its name.
    pub name: String,
    /// Its bytes in this build.
    pub size: u32,
    /// Its flags (`SIM_VIEW` 2, `SIM_PART` 4, `SIM_OPTIONAL` 8, `SIM_LONGBENCH` 16).
    pub flags: u32,
    /// Its bytes in the portable encoding.
    pub portable: u32,
    /// Its layout's error, none for a layout that tiles it.
    pub error: Option<String>,
    /// Its layout's runs: each one's type (`SimFieldType`), count, pointer kind (`SIM_PTR_*`).
    pub runs: Vec<(u8, u16, u8)>,
    /// The elements of its layout it holds.
    pub elements: u32,
}

impl Oracle {
    /// The registry's regions, in order.
    #[must_use]
    pub fn sim_regions(&mut self) -> Vec<SimRegion> {
        ffi::sim_state::regions()
    }

    /// `bytes` loaded as the match state's regions of `tiers` (1 SIM, 2 VIEW, 3 both), the match
    /// having a long bench and a mod's words or not, then saved back: the bytes upstream saves
    /// and its checksum, none when upstream refuses them.
    #[must_use]
    pub fn sim_load_save(
        &mut self,
        bytes: &[u8],
        tiers: u32,
        shape: (bool, bool),
    ) -> Option<(Vec<u8>, u64)> {
        ffi::sim_state::load_save(bytes, tiers, shape)
    }

    /// The registry's layout hash, a mod's words in the state or not.
    #[must_use]
    pub fn sim_layout_hash(&mut self, mod_words: bool) -> u64 {
        ffi::sim_state::layout_hash(mod_words)
    }
}
