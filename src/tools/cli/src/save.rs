//! A career's save, as upstream's writer writes it (`SaveJson_WriteCareer`): the world's tag,
//! the career's length, the country of the competition its primary slot plays.

use std::path::Path;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_career_save_resource::CareerSaveFormat;
use openswos_common::Exporter;
use openswos_core::career::save::world_check::saved_national_files;
use openswos_core::career::save::{SaveWorld, to_save};

use crate::career::Career;
use crate::error::CliError;
use crate::game::Game;

/// Career `career`'s save, of `game`'s world, as bytes. Faithful to the original: writing it
/// clears the career's strings' tails ([`to_save`]). It names the world's national teams' files'
/// sizes where the world's saves name them ([`saved_national_files`]) and the match rules the
/// career played.
///
/// # Errors
///
/// [`CliError::Save`] or [`CliError::SaveFormat`].
pub fn save_bytes(career: &mut Career, game: &Game) -> Result<Vec<u8>, CliError> {
    let world = game.data.world();
    let world = SaveWorld {
        tag: world.tag().0.as_bytes(),
        national_files: saved_national_files(world.team_numbering()),
        country: career.country,
        seasons: game.params.unsigned(UnsignedKnob::NumSeasons),
        super_cups: world.super_cups().map_or(0, |cups| cups.cups.len()),
        level_cup: world
            .simulated_cups()
            .is_some_and(|cups| cups.level_cup.is_some()),
        rules: career.rules,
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
