//! Upstream's career save writer (src/save_format_json.c `SaveJson_WriteCareer`) on the oracle's
//! career globals: the save it writes reads into `openswos_career_save_resource`'s model and is
//! written back byte for byte.
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::CareerSaveFormat;
use openswos_common::{Exporter, Importer};
use openswos_oracle::Oracle;

/// The World 1996-97 tag a save of its career states.
const WORLD_1996_97: &str = "9697";

#[test]
fn upstream_s_career_save_round_trips() {
    let mut oracle = Oracle::lock();
    let bytes = oracle.write_career_save().expect("written");
    let save = CareerSaveFormat::import(&bytes).expect("a career save");
    assert_eq!(
        save.world.as_ref().map(|world| world.0.as_slice()),
        Some(WORLD_1996_97.as_bytes()),
        "its world"
    );
    let written = CareerSaveFormat::export(&save).expect("written back");
    assert!(written == bytes, "written back byte for byte");
}
