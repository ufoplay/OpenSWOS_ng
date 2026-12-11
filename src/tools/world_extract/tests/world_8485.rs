//! Europe 1984-85's package, downloaded (D8, D10), is the data the upstream pin was built with:
//! its `WORLD.ini` states its files' fingerprint, and that fingerprint is the checkout's.
//! Skipped without the network or the upstream checkout (`just upstream_fetch`).

use openswos_test_utils::cache::{WORLD_8485_PACKAGE, fetch};
use openswos_test_utils::require;
use openswos_test_utils::skip::{Skip, report};
use openswos_world_extract::commands::upstream_checkout;
use openswos_world_extract::fetch::{WORLD_8485, pinned_fingerprint, world};

/// The package's rosters: 32 countries' clubs (East Germany's its own), the six continents'
/// national teams.
const ROSTERS: usize = 38;

#[test]
fn the_download_is_the_pins_data() {
    let checkout = upstream_checkout();
    let Ok(pin) = pinned_fingerprint(&WORLD_8485, &checkout) else {
        report(&Skip::new(format!(
            "{} holds no upstream checkout: just upstream_fetch",
            checkout.display()
        )));
        return;
    };
    let zip = require!(fetch(&WORLD_8485_PACKAGE));
    let fetched = world(&WORLD_8485, &checkout).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(fetched.zip, zip);
    assert_eq!(fetched.opened.fingerprint.stated, pin);
    assert_eq!(fetched.opened.package.identity.name, "Europe 1984-85");
    assert_eq!(fetched.opened.package.teams.len(), ROSTERS);
    assert!(fetched.packed_pool.is_some(), "its foreign players' pool");
}
