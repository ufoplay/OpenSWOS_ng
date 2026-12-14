//! Upstream's career save writer (src/save_format_json.c `SaveJson_WriteCareer`) on the oracle's
//! career globals: the save it writes reads into `openswos_career_save_resource`'s model and is
//! written back byte for byte.
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::CareerSaveFormat;
use openswos_common::{Exporter, Importer};
use openswos_core::competition::league::split::HEAD_TO_HEAD;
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

#[test]
fn upstream_s_loader_passes_over_our_own_member() {
    let mut oracle = Oracle::lock();
    let bytes = oracle.write_career_save().expect("written");
    assert_eq!(oracle.load_career_save(&bytes), Ok(0), "its own save");
    let without = oracle.write_career_save().expect("written");
    let mut save = CareerSaveFormat::import(&bytes).expect("a career save");
    save.split_head_to_head = Some(vec![3; HEAD_TO_HEAD]);
    let ours = CareerSaveFormat::export(&save).expect("ours");
    assert!(ours != bytes, "the member written");
    assert_eq!(oracle.load_career_save(&ours), Ok(0), "ours loaded");
    let with = oracle.write_career_save().expect("written");
    assert!(with == without, "the same career");
}
