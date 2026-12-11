//! Europe 1984-85's package (downloaded into `target/cache/`, D8, D10): it opens (its rosters,
//! its leagues in a world package's layout, its `mod.json` with the world's settings), its files
//! give the fingerprint its `WORLD.ini` states (the one upstream's build is pinned to), and it
//! writes back with every file it reads byte for byte. Skipped when the package can be neither
//! found in the cache nor downloaded.

use std::path::PathBuf;

use openswos_competitions_json_resource::Layout;
use openswos_test_utils::cache::{WORLD_8485_PACKAGE, fetch};
use openswos_world_package_resource::{
    COMPETITIONS_FOLDER, OpenedPackage, PackageFiles, TEAMS_FOLDER, WorldPackage, WorldTag,
};

/// The extension of the files a package reads in `teams/` and `competitions/`.
const JSON_EXTENSION: &str = ".json";

/// The fingerprint upstream's build is made with (`WorldData8485_DataFingerprint`,
/// src/world_data_8485.c at the pinned commit).
const UPSTREAM_FINGERPRINT: &str = "5f85ebe6385891f0";

/// The rosters of the package: 32 countries' clubs, the six continents' national teams.
const ROSTERS: usize = 38;

/// The world's settings in its `mod.json`: the match's six.
const SETTINGS: usize = 6;

/// The Amiga's team files and pool in `data/`, not read (D9).
const AMIGA_FILES: usize = 39;

/// The world's foreign players' pool, RNC-packed: not read (D9).
const POOL: &str = "teams/POOLPLYR.DAT";

/// The cached package's path.
fn package_path() -> Option<PathBuf> {
    match fetch(&WORLD_8485_PACKAGE) {
        Ok(path) => Some(path),
        Err(skip) => {
            openswos_test_utils::skip::report(&skip);
            None
        }
    }
}

fn open() -> Option<(PathBuf, OpenedPackage)> {
    let path = package_path()?;
    let opened = WorldPackage::open_zip(&path).expect("Europe 1984-85's package opens");
    Some((path, opened))
}

#[test]
fn the_package_is_the_one_upstream_is_built_with() {
    let Some((_, opened)) = open() else { return };
    assert!(opened.fingerprint.is_match(), "{:?}", opened.fingerprint);
    assert_eq!(opened.fingerprint.stated.as_str(), UPSTREAM_FINGERPRINT);
    let package = &opened.package;
    assert_eq!(package.identity.tag, WorldTag("8485".to_owned()));
    assert_eq!(package.identity.name, "Europe 1984-85");
    assert_eq!(package.teams.len(), ROSTERS);
    assert_eq!(
        package.competitions.keys().collect::<Vec<_>>(),
        vec!["leagues.json"]
    );
    assert_eq!(
        package
            .competitions
            .get("leagues.json")
            .map(|document| document.layout),
        Some(Layout::WorldLeagues)
    );
    let manifest = &package.manifest.as_ref().expect("a mod.json").manifest;
    assert_eq!(manifest.version, UPSTREAM_FINGERPRINT);
    assert_eq!(manifest.settings.as_ref().map(Vec::len), Some(SETTINGS));
    assert!(package.national_teams.is_none());
    assert!(package.bteams.is_none());
    assert!(package.stadiums.is_none());
    assert_eq!(opened.ignored.len(), AMIGA_FILES + 1, "data/ and the pool");
    assert!(
        opened
            .ignored
            .iter()
            .all(|path| path.starts_with("data/") || path == POOL)
    );
}

#[test]
fn the_package_writes_back_its_files_byte_for_byte() {
    let Some((path, opened)) = open() else { return };
    let original = PackageFiles::read_zip(std::io::BufReader::new(
        std::fs::File::open(&path).expect("the cached package"),
    ))
    .expect("a zip");
    let dir = tempfile::tempdir().expect("a temporary folder");
    let target = dir.path().join("8485");
    opened.package.write_dir(&target).expect("written");
    let written = PackageFiles::read_dir(&target).expect("read back");
    let mut compared = 0;
    for folder in [TEAMS_FOLDER, COMPETITIONS_FOLDER] {
        for (file, bytes) in original.in_folder(folder) {
            if file.ends_with(JSON_EXTENSION) {
                assert!(written.get(file) == Some(bytes), "{file} differs");
                compared += 1;
            }
        }
    }
    assert_eq!(compared, ROSTERS + 1, "the rosters and the leagues");
    let manifest = original.get("mod.json").expect("a mod.json");
    assert!(
        written.get("mod.json") == Some(manifest),
        "mod.json differs"
    );
    let reopened = WorldPackage::open_dir(&target).expect("reopens");
    assert!(reopened.fingerprint.is_match());
    assert!(reopened.ignored.is_empty());
    assert_eq!(reopened.package, opened.package);
}
