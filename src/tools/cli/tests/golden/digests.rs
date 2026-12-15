//! What is known of upstream's golden careers' saves (`assets/UPSTREAM_SAVES/digests.json`): the
//! SHA-256 of each season's end's, its coefficients' block left out while untouched
//! ([`digest`]). Upstream's own recorded hashes (tests/career_golden.txt) are of runs whose clock
//! ticks a menu frame, which no port reproduces: these are of runs with the clock pinned
//! (`assets/UPSTREAM_SAVES/pins.patch`), the program's C corrected as the oracle's
//! (docs/PLAN.md §5.5).

use std::collections::BTreeMap;
use std::path::PathBuf;

use openswos_career_save_resource::{CareerSaveFormat, UefaCoef};
use openswos_common::{Exporter, Importer};
use openswos_test_utils::assets_path;
use sha2::{Digest, Sha256};

/// Each golden career's saves' digests, by its name (tests/career_golden_careers.txt), its
/// seasons' ends in turn.
pub(crate) type Digests = BTreeMap<String, Vec<String>>;

/// Where the digests are.
pub(crate) fn digests_path() -> PathBuf {
    assets_path().join("UPSTREAM_SAVES/digests.json")
}

/// The digests known.
pub(crate) fn digests() -> Digests {
    let path = digests_path();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The digest of the save `bytes`, without its UEFA coefficients while no club is counted in
/// them: upstream makes the block when it first draws a league's table (src/league_zones.c
/// `LeagueZones_Begin`, which asks for the association's rank), which is the view's.
pub(crate) fn digest(bytes: &[u8]) -> String {
    let mut save = CareerSaveFormat::import(bytes).expect("a career's save");
    if save.uefa_coef.as_ref().is_some_and(untouched) {
        save.uefa_coef = None;
    }
    let bytes = CareerSaveFormat::export(&save).expect("the save again");
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether the coefficients `coef` are their seeds alone.
fn untouched(coef: &UefaCoef) -> bool {
    coef.season_closed == 0
        && coef.association_clubs.iter().all(|&clubs| clubs == 0)
        && coef.association_points.iter().all(|&points| points == 0)
}
