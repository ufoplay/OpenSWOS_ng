//! Your own copy of the PC game (`just test_real_assets <game_dir>`): World 1996-97 assembled
//! from it is a valid package, written as stated, every team its derived ids and checksum.
//! Skipped without `OPENSWOS_GAME_DIR`.

use openswos_core::career::opening::{FirstSeason, OpeningData};
use openswos_core::sim::RECORD_LEN;
use openswos_core::world::World;
use openswos_test_utils::data::{find_ignoring_case, game_dir};
use openswos_test_utils::{require, tactics_path};
use openswos_world_extract::check::{builtin_tactics, game_data};
use openswos_world_extract::commands::assemble_9697;
use openswos_world_package_resource::WorldPackage;

/// The European cups' first season's clubs: the champions' cup's 16, the cup winners' 32, the
/// UEFA Cup's 32.
const FIRST_SEASON_CLUBS: usize = 80;

#[test]
fn world_1996_97_assembles_from_the_pc_game() {
    let game = require!(game_dir());
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("1996-97");
    let written = assemble_9697(&game, Some(&out)).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(written.rosters, 71);
    assert!(written.teams > 1_500, "{} teams", written.teams);
    assert_eq!(written.pool, 900);

    let opened = WorldPackage::open_dir(&out).expect("the package opens");
    assert!(opened.fingerprint.is_match());
    assert_eq!(opened.fingerprint.stated, written.fingerprint);
    assert!(opened.ignored.is_empty(), "{:?}", opened.ignored);
    let tactics = builtin_tactics(&tactics_path()).expect("the tactics");
    let data = game_data(&opened.package, tactics).unwrap_or_else(|error| panic!("{error}"));
    assert!(
        data.rosters()
            .rosters()
            .iter()
            .flat_map(|roster| &roster.teams)
            .all(|team| team.canonical),
        "derived checksums are the teams'"
    );
    // The career's first season's clubs: the game's `.TMD`s' records as they are, in the
    // world's files' order.
    let world = World::from_package(&opened.package).expect("a valid world");
    let opening = OpeningData::of_world(&world).expect("the career's opening");
    let mut expected = Vec::new();
    for file in world
        .first_season_files()
        .expect("its first season's files")
    {
        let path = find_ignoring_case(
            &find_ignoring_case(&game, "DATA").expect("DATA"),
            &file.file,
        )
        .expect("the game's file");
        expected.extend(std::fs::read(path).expect("the game's file"));
    }
    let FirstSeason::Records(records) = opening.opening(0, 0).first_season else {
        panic!("the European cups' files' records");
    };
    let first_season = records.concat();
    assert_eq!(first_season.len(), FIRST_SEASON_CLUBS * RECORD_LEN);
    assert_eq!(first_season, expected, "the game's records");
}

#[test]
fn assembling_twice_gives_the_same_package() {
    let game = require!(game_dir());
    let dir = tempfile::tempdir().expect("a temp dir");
    let first = assemble_9697(&game, Some(&dir.path().join("a"))).expect("assembled");
    let second = assemble_9697(&game, Some(&dir.path().join("b"))).expect("assembled");
    assert_eq!(first.fingerprint, second.fingerprint);
}
