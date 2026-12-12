//! Upstream's World 1996-97 golden careers (tests/career_golden_careers.txt) on the world
//! assembled from your copy of the game, each played as [`golden::golden_career`] plays it, a
//! national coach's among them. A test a career, so that they run side by side. Skipped without
//! the game.

mod golden;

use std::path::{Path, PathBuf};

use golden::golden;
use openswos_test_utils::data::game_dir;
use openswos_test_utils::skip::Skip;
use openswos_world_extract::commands::assemble_9697;

/// World 1996-97 assembled in a folder of its own, kept while its career is played.
struct Assembled {
    /// The folder.
    _folder: tempfile::TempDir,
    /// The world's package in it.
    world: PathBuf,
}

impl AsRef<Path> for Assembled {
    fn as_ref(&self) -> &Path {
        &self.world
    }
}

/// The world assembled from the game's folder.
fn assembled() -> Result<Assembled, Skip> {
    let game = game_dir()?;
    let folder = tempfile::tempdir().expect("a folder");
    let world = folder.path().join("1996-97");
    assemble_9697(&game, Some(&world)).expect("World 1996-97 assembled");
    Ok(Assembled {
        _folder: folder,
        world,
    })
}

golden! {
    world: assembled, switch: None;
    eng_arsenal: "ENGLAND", "ARSENAL";
    eng1_wolves: "ENGLAND", "WOLVERHAMPTON W.";
    ita_juventus: "ITALY", "JUVENTUS";
    ger_bayern: "GERMANY", "BAYERN";
    esp_barcelona: "SPAIN", "BARCELONA";
    sco_celtic: "SCOTLAND", "CELTIC";
    bra_flamengo: "BRAZIL", "FLAMENGO";
}

golden! {
    world: assembled, switch: NationalJob;
    eng_national: "ENGLAND", "ARSENAL";
}
