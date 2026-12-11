//! A career's save, as upstream's writer writes it (`SaveJson_WriteCareer`): the world's tag,
//! the career's length, the country of the competition its primary slot plays.

use std::path::Path;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_career_save_resource::CareerSaveFormat;
use openswos_common::Exporter;
use openswos_core::career::save::{SaveWorld, to_save};
use openswos_core::sim::ModRules;

use crate::career::Career;
use crate::error::CliError;
use crate::game::Game;

/// Career `career`'s save, of `game`'s world, as bytes. Faithful to the original: writing it
/// clears the career's strings' tails ([`to_save`]). A world's national teams' files' sizes
/// (upstream writes them in a world other than the original's) are World 2026-27's (M8 #6),
/// its match rules none yet (the session's, M8 #6l).
///
/// # Errors
///
/// [`CliError::Save`] or [`CliError::SaveFormat`].
pub fn save_bytes(career: &mut Career, game: &Game) -> Result<Vec<u8>, CliError> {
    let world = game.data.world();
    let world = SaveWorld {
        tag: world.tag().0.as_bytes(),
        national_files: None,
        country: career.country,
        seasons: game.params.unsigned(UnsignedKnob::NumSeasons),
        super_cups: world.super_cups().map_or(0, |cups| cups.cups.len()),
        level_cup: world
            .simulated_cups()
            .is_some_and(|cups| cups.level_cup.is_some()),
        rules: ModRules::NONE,
    };
    let save = to_save(&mut career.state, &world)?;
    Ok(CareerSaveFormat::export(&save)?)
}

/// Career `career`'s save written to `path`.
///
/// # Errors
///
/// As [`save_bytes`]; [`CliError::Write`].
pub fn write_save(career: &mut Career, game: &Game, path: &Path) -> Result<(), CliError> {
    let bytes = save_bytes(career, game)?;
    std::fs::write(path, bytes).map_err(|source| CliError::Write {
        path: path.to_path_buf(),
        source,
    })
}
