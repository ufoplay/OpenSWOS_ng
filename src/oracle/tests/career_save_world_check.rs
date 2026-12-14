//! The career loader's checks of a save's world (M8 #6k4; upstream src/save_format_json.c
//! `save_world_ok`, `save_national_ok`): ours against upstream's over the same save, in the same
//! world, with the same national teams' files.
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::{CareerSaveFormat, NATIONAL_FILES};
use openswos_common::{Exporter, Importer};
use openswos_core::career::save::world_check::{UnnamedWorld, check_world};
use openswos_core::career::save::{LoadError, SaveWorld};
use openswos_core::sim::ModRules;
use openswos_oracle::Oracle;
use openswos_oracle::world_check::NATIONAL_BASES;
use openswos_save_json_resource::SaveString;
use proptest::collection::vec;
use proptest::prelude::*;

/// The cases the property runs: each a save checked.
const CASES: u32 = 64;

/// Upstream's worlds' tags, by their numbers (src/world.c `kTags`).
const TAGS: [&[u8]; 3] = [b"9697", b"2627", b"8485"];

/// The world a save naming none was made in, and its national teams' files' sizes
/// (`save_national_ok`'s `saved` without the save's).
const UNNAMED: UnnamedWorld<'static> = UnnamedWorld {
    tag: b"9697",
    national_files: [49, 34, 10, 15, 31, 4],
};

/// The worlds upstream's checks run in: World 1996-97 and World 2026-27.
const WORLDS: u32 = 2;

/// A national teams' file's most clubs in a case.
const MOST_CLUBS: u16 = 60;

/// The tag a save names: none, a world's, an empty one, another (past upstream's buffer now and
/// then).
fn tag() -> impl Strategy<Value = Option<Vec<u8>>> {
    prop_oneof![
        Just(None),
        (0..TAGS.len()).prop_map(|world| Some(TAGS[world].to_vec())),
        Just(Some(Vec::new())),
        vec(0x20..=0x7Eu8, 1..=20).prop_map(Some),
    ]
}

/// What the save's national teams' files' sizes are: none, the game's, the game's but one
/// changed, the unnamed world's, anything.
#[derive(Debug, Clone)]
enum Files {
    /// None.
    None,
    /// The game's.
    Game,
    /// The game's, file `0`'s changed by `1`.
    Changed(usize, i32),
    /// The unnamed world's.
    Unnamed,
    /// These.
    These([i32; NATIONAL_FILES]),
}

/// The save's files, any of [`Files`].
fn files() -> impl Strategy<Value = Files> {
    prop_oneof![
        Just(Files::None),
        Just(Files::Game),
        (0..NATIONAL_FILES, -3..=3i32).prop_map(|(file, by)| Files::Changed(file, by)),
        Just(Files::Unnamed),
        any::<[i8; NATIONAL_FILES]>().prop_map(|sizes| Files::These(sizes.map(i32::from))),
    ]
}

/// A case: the save's tag and files, the world's number, its national teams' files' first
/// number and sizes.
fn case() -> impl Strategy<Value = (Option<Vec<u8>>, Files, u32, u16, [u16; NATIONAL_FILES])> {
    (
        tag(),
        files(),
        0..WORLDS,
        0..2000u16,
        proptest::array::uniform6(0..=MOST_CLUBS),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    #[test]
    fn ours_checks_a_save_s_world_as_upstream(
        (tag, files, world, first, sizes) in case()
    ) {
        let mut bases = [first; NATIONAL_BASES];
        for (at, size) in sizes.iter().enumerate() {
            bases[at + 1] = bases[at] + size;
        }
        let game = sizes.map(i32::from);
        let saved = match files {
            Files::None => None,
            Files::Game => Some(game),
            Files::Changed(file, by) => {
                let mut changed = game;
                changed[file] += by;
                Some(changed)
            }
            Files::Unnamed => Some(UNNAMED.national_files),
            Files::These(these) => Some(these),
        };
        let mut oracle = Oracle::lock();
        let written = oracle.write_career_save().expect("written");
        let mut save = CareerSaveFormat::import(&written).expect("a career save");
        save.world = tag.map(SaveString);
        save.national_files = saved;
        let bytes = CareerSaveFormat::export(&save).expect("written back");
        let (world_ok, national_ok) = oracle.check_save_world(&bytes, world, bases);
        let ours = check_world(
            (save.world.as_ref(), save.national_files),
            &SaveWorld {
                tag: TAGS[usize::try_from(world).expect("a world")],
                national_files: (world != 0).then_some(game),
                country: None,
                seasons: 1,
                super_cups: 0,
                level_cup: false,
                splits: &[],
                rules: ModRules::NONE,
                exact: None,
            },
            &UNNAMED,
        );
        prop_assert_eq!(!matches!(ours, Err(LoadError::OtherWorld)), world_ok);
        if world_ok {
            prop_assert_eq!(ours.is_ok(), national_ok, "{:?}", ours);
        }
    }
}
