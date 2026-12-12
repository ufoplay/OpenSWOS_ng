//! The career's teams a test draws (shared by the career's tests): their players' names one to
//! three words, now and then long, a removed player's or led by a space; their countries mostly
//! the club's; World 1996-97 from its committed package.
#![allow(dead_code)]

use openswos_common::BugFixes;
use openswos_core::sim::{PLAYER_LEN, RECORD_LEN};
use openswos_core::world::World;
use openswos_test_utils::world_1996_97_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use proptest::prelude::*;
use std::sync::LazyLock;

/// The club's country, and another.
pub const COUNTRY: u8 = 0x0A;

/// See [`COUNTRY`].
pub const OTHER: u8 = 0x0B;

/// A player record's offsets: his name, its bytes (its end's 0 among them), his price.
pub const NAME_AT: usize = 3;

/// See [`NAME_AT`].
pub const NAME_LEN: usize = 23;

/// See [`NAME_AT`].
pub const PRICE_AT: usize = 32;

/// The first player's record in a team's.
pub const FIRST: usize = 76;

/// A `WORLD.ini` for the committed package (its fingerprint not read here).
const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

/// World 1996-97, from its committed package.
pub static WORLD: LazyLock<World> = LazyLock::new(|| {
    let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    files
        .insert("WORLD.ini", WORLD_INI.as_bytes().to_vec())
        .expect("a safe path");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    World::with_fixes(&opened.package, BugFixes::UPSTREAM_RIGS).expect("a valid world")
});

/// A name: one to three words of two to six capitals (now and then of up to eleven, or past a
/// name's bytes), now and then a removed player's mark or a leading space; its bytes at most a
/// name's.
pub fn name() -> impl Strategy<Value = Vec<u8>> {
    let word = prop_oneof![8 => 2..=6usize, 2 => 7..=11usize, 1 => 21..=26usize]
        .prop_flat_map(|letters| prop::collection::vec(b'A'..=b'Z', letters));
    (
        prop::collection::vec(word, 1..=3),
        prop_oneof![18 => Just(None), 1 => Just(Some(b'*')), 1 => Just(Some(b' '))],
    )
        .prop_map(|(words, lead)| {
            let mut name = words.join(&b' ');
            if let Some(lead) = lead {
                name.insert(0, lead);
            }
            name.truncate(NAME_LEN - 1);
            name
        })
}

/// A team's record: its country, its players' names.
pub fn team(country: impl Strategy<Value = u8>) -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (
        prop::collection::vec(any::<u8>(), RECORD_LEN),
        country,
        any::<u8>(),
        prop::collection::vec(name(), 16),
    )
        .prop_map(|(bytes, country, ordinal, names)| {
            let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
            record[0] = country;
            record[1] = ordinal;
            for (slot, name) in names.iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN + NAME_AT;
                record[at..at + NAME_LEN].fill(0);
                record[at..at + name.len()].copy_from_slice(name);
            }
            record
        })
}

/// A country: mostly the club's.
pub fn country() -> impl Strategy<Value = u8> {
    prop_oneof![4 => Just(COUNTRY), 1 => Just(OTHER)]
}
