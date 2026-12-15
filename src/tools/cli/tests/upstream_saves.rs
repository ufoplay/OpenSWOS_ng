//! Upstream's golden careers' saves recorded (`just upstream_saves_record <folder>`): the digests
//! of [`digests`] written from the saves upstream itself wrote.
//!
//! To write those saves, in a copy of the upstream checkout at the pinned commit: apply
//! `assets/UPSTREAM_SAVES/pins.patch` (the clock no career reproduces pinned: the autopilot's
//! tick, the manager's default name, the chairman's warning's chance, under `SWOS_PIN_TICK`);
//! put over its `src/<file>.c` each `<file>_corrected.c` the oracle's build writes in its
//! `OUT_DIR` (`target/debug/build/openswos_oracle/*/out`, the newest: upstream's file with
//! `src/oracle/units.toml`'s corrections made, docs/PLAN.md §5.5); build it, then for each career of tests/career_golden_careers.txt, its saves in a folder of
//! its name:
//!
//! ```sh
//! SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy SWOS_HARNESS_TURBO=1 SWOS_PIN_TICK=1 \
//!   ./SWOS.x86_64 --world=2627 "--career-golden=new:EUROPE/ENGLAND/PREMIER LEAGUE/ARSENAL" \
//!   --golden-seasons=5 --golden-out=<folder>/ENG2627-ARSENAL
//! ```

#[path = "golden/digests.rs"]
mod digests;

use std::path::PathBuf;

use digests::{Digests, digest, digests, digests_path};

/// The folder of upstream's saves.
const SAVES_ENV: &str = "OPENSWOS_UPSTREAM_SAVES";

#[test]
fn each_golden_career_s_seasons_are_known() {
    let known = digests();
    assert!(!known.is_empty());
    for (name, saves) in known {
        assert!(!saves.is_empty(), "{name}");
        for save in saves {
            assert!(
                save.len() == 64 && save.bytes().all(|byte| byte.is_ascii_hexdigit()),
                "{name}: {save}"
            );
        }
    }
}

#[test]
#[ignore = "writes the digests: just upstream_saves_record <folder>"]
fn record_upstream_s_saves() {
    let folder = std::env::var_os(SAVES_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("{SAVES_ENV} is upstream's saves' folder"));
    let recorded: Digests = digests()
        .into_keys()
        .map(|name| {
            let saves = (0..)
                .map(|season| folder.join(&name).join(format!("SEASON{season:02}.CAR")))
                .map_while(|path| std::fs::read(path).ok())
                .map(|bytes| digest(&bytes))
                .collect::<Vec<_>>();
            assert!(
                !saves.is_empty(),
                "{name}: no saves in {}",
                folder.display()
            );
            (name, saves)
        })
        .collect();
    let mut text = serde_json::to_string_pretty(&recorded).expect("the digests");
    text.push('\n');
    std::fs::write(digests_path(), text).expect("the digests written");
}
