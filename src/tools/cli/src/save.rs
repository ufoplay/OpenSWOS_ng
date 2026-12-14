//! A career's save, as upstream's writer writes it (`SaveJson_WriteCareer`): the world's tag,
//! the career's length, the country of the competition its primary slot plays; and read back,
//! checked against the world (`save_world_ok`, `save_national_ok`).

use std::path::Path;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_career_save_resource::{CareerSave, CareerSaveFormat, NATIONAL_FILES};
use openswos_common::{Exporter, Importer};
use openswos_core::career::save::world_check::{UnnamedWorld, check_world, saved_national_files};
use openswos_core::career::save::{SaveWorld, to_save};
use openswos_core::sim::ModRules;

use crate::career::{Career, Saving};
use crate::error::CliError;
use crate::game::Game;

/// A career's save of `saving`, of `game`'s world, as bytes. Faithful to the original: writing it
/// clears the career's strings' tails ([`to_save`]). It names the world's national teams' files'
/// sizes where the world's saves name them ([`saved_national_files`]) and the match rules the
/// career played.
///
/// # Errors
///
/// [`CliError::Save`] or [`CliError::SaveFormat`].
pub fn save_bytes(saving: Saving<'_>, game: &Game) -> Result<Vec<u8>, CliError> {
    let Saving {
        state,
        country,
        rules,
        exact,
    } = saving;
    let world = SaveWorld {
        exact: exact.as_ref(),
        ..save_world(game, country, rules)
    };
    let save = to_save(state, &world)?;
    Ok(CareerSaveFormat::export(&save)?)
}

/// What a save of `game`'s world holds of it, the current competition's country `country` and
/// the match rules `rules` the career played.
fn save_world(game: &Game, country: Option<u8>, rules: ModRules) -> SaveWorld<'_> {
    let world = game.data.world();
    SaveWorld {
        tag: world.tag().0.as_bytes(),
        national_files: saved_national_files(world.team_numbering()),
        country,
        seasons: game.params.unsigned(UnsignedKnob::NumSeasons),
        super_cups: world.super_cups().map_or(0, |cups| cups.cups.len()),
        level_cup: world
            .simulated_cups()
            .is_some_and(|cups| cups.level_cup.is_some()),
        splits: world.splits(),
        rules,
        exact: None,
    }
}

/// The career save at `path`, checked against `game`'s world ([`check_world`]): a save of
/// another world, or of other national teams' files' sizes where the world's saves name them,
/// is refused; so is one naming no world (the command line knows no world before worlds).
///
/// # Errors
///
/// [`CliError::Read`], [`CliError::SaveFormat`], [`CliError::Load`].
pub fn read_save(game: &Game, path: &Path) -> Result<CareerSave, CliError> {
    let bytes = std::fs::read(path).map_err(|source| CliError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let save = CareerSaveFormat::import(&bytes)?;
    let unnamed = UnnamedWorld {
        tag: &[],
        national_files: [0; NATIONAL_FILES],
    };
    check_world(
        (save.world.as_ref(), save.national_files),
        &save_world(game, None, ModRules::NONE),
        &unnamed,
    )?;
    Ok(save)
}

/// Career `career`'s save written to `path`.
///
/// # Errors
///
/// As [`save_bytes`]; [`CliError::Write`].
pub fn write_save(career: &mut Career, game: &Game, path: &Path) -> Result<(), CliError> {
    write_saving(career.saving(), game, path)
}

/// A career's save of `saving` written to `path`.
///
/// # Errors
///
/// As [`write_save`].
pub fn write_saving(saving: Saving<'_>, game: &Game, path: &Path) -> Result<(), CliError> {
    let bytes = save_bytes(saving, game)?;
    std::fs::write(path, bytes).map_err(|source| CliError::Write {
        path: path.to_path_buf(),
        source,
    })
}
