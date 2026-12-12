//! World 1996-97's committed package (`data/worlds/1996-97/`) is what `world_extract` extracts
//! from the pinned upstream checkout and its compiled tables: every file, byte for byte (M4
//! #5e). After an upstream bump that changes them, the failure names each file that differs
//! and its first line that does; `just world_extract_9697_data` writes them again. Skipped
//! without the oracle (no checkout, `just upstream_fetch`). SWOS 2020's improved tactics
//! (`data/tactics/<id>_expert.json`) are what it reads from the checkout's source, byte for
//! byte (`just tactics_extract_expert`); skipped without the checkout.

use openswos_test_utils::skip::{Skip, report};
use openswos_test_utils::{tactics_path, world_1996_97_path};
use openswos_world_extract::commands::{extract_9697, extract_expert_tactics, upstream_checkout};
use openswos_world_extract::diff::FilesDiff;
use openswos_world_extract::error::ExtractError;
use openswos_world_extract::expert_tactics::{SOURCE, expert_tactics};
use openswos_world_extract::extract::{committed_files, world_1996_97};
use openswos_world_package_resource::PackageFiles;

/// The committed package's files: eleven competition files (upstream's ten, the national
/// teams), the career params, eleven rules (upstream's ten, the leagues' corrections).
const COMMITTED_FILES: usize = 23;

#[test]
fn the_committed_package_is_the_extraction() {
    let package = match world_1996_97(&upstream_checkout()) {
        Ok(package) => package,
        Err(ExtractError::Oracle(unavailable)) => {
            report(&Skip::new(unavailable.to_string()));
            return;
        }
        Err(error) => panic!("{error}"),
    };
    let extracted = committed_files(&package).expect("the files");
    let committed = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    let diff = FilesDiff::between(&committed, &extracted);
    assert!(
        diff.is_empty(),
        "data/worlds/1996-97 is not the extraction ({diff}): review, then just \
         world_extract_9697_data"
    );
}

#[test]
fn the_extraction_writes_a_new_folder() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("1996-97");
    match extract_9697(Some(&out)) {
        Ok(extracted) => {
            assert_eq!(extracted.files, COMMITTED_FILES);
            assert!(out.join("rules/season.json").is_file());
            assert!(!out.join("WORLD.ini").exists());
        }
        Err(ExtractError::Oracle(unavailable)) => report(&Skip::new(unavailable.to_string())),
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn the_committed_expert_tactics_are_the_extraction() {
    let checkout = upstream_checkout();
    if !checkout.join(SOURCE).is_file() {
        report(&Skip::new(format!("no {SOURCE} in the upstream checkout")));
        return;
    }
    let files = expert_tactics(&checkout).expect("the set");
    assert_eq!(files.len(), 12);
    for (file, bytes) in &files {
        let committed = std::fs::read(tactics_path().join(file.file_name()))
            .unwrap_or_else(|error| panic!("{}: {error}", file.file_name()));
        assert!(
            &committed == bytes,
            "data/tactics/{} is not the extraction: review, then just tactics_extract_expert",
            file.file_name()
        );
    }
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("tactics");
    let extracted = extract_expert_tactics(Some(&out)).expect("written");
    assert_eq!(extracted.files, 12);
    assert!(out.join("Sweep_expert.json").is_file());
}
