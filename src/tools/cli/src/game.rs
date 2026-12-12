//! A world's game as the CLI plays it: its package opened (`WORLD.ini`, its rosters, its pool,
//! its competitions and rules), its game data checked with the built-in tactics, and what a
//! career reads of it: the career's params (the package's, upstream's defaults for those it
//! leaves), its national teams' data, the career's opening, the pool's records.

use std::path::Path;

use openswos_common::{BugFixes, Exporter, TeamFileNumber};
use openswos_core::GameData;
use openswos_core::World;
use openswos_core::career::game_files::GameFiles;
use openswos_core::career::national_data::NationalData;
use openswos_core::career::opening::OpeningData;
use openswos_core::career::params::CareerParams;
use openswos_core::career::state::POOL_RECORD_LEN;
use openswos_core::sim::RECORD_LEN;
use openswos_poolplyr_resource::{PoolFile, PoolFileFormat};
use openswos_tactics_json_resource::read_folder;
use openswos_world_package_resource::WorldPackage;

use crate::error::CliError;

/// A team record's name (`teamName[17]` at 5), its number (its first two bytes, big-endian).
const TEAM_NAME: std::ops::Range<usize> = 5..22;

/// What a world plays with, as the CLI opened it.
pub struct Game {
    /// The game data: the world, its rosters, the pool, the built-in tactics.
    pub data: GameData,
    /// The career's params.
    pub params: CareerParams,
    /// The national teams' data.
    pub national: NationalData,
    /// The career's opening.
    pub opening: OpeningData,
    /// The pool's records, as the career holds them.
    pub pool: Vec<[u8; POOL_RECORD_LEN]>,
    /// The original's bugs the game is played without.
    pub fixes: BugFixes,
}

impl Game {
    /// The game of the world package in folder `world`, with the built-in tactics of folder
    /// `tactics`, without the original's bugs `fixes`.
    ///
    /// # Errors
    ///
    /// A [`CliError`]: a package that does not open, a world or game data not valid, a world
    /// of no pool, a world whose national teams' data or career opening does not hold.
    pub fn open(world: &Path, tactics: &Path, fixes: BugFixes) -> Result<Self, CliError> {
        Self::of_package(&WorldPackage::open_dir(world)?.package, tactics, fixes)
    }

    /// The game of the world package `package`, with the built-in tactics of folder `tactics`,
    /// without the original's bugs `fixes`.
    ///
    /// # Errors
    ///
    /// As [`Game::open`], but for the package, which is open.
    pub fn of_package(
        package: &WorldPackage,
        tactics: &Path,
        fixes: BugFixes,
    ) -> Result<Self, CliError> {
        let pool = package.pool.clone().ok_or(CliError::NoPool)?;
        let records = pool_records(&pool)?;
        let params = CareerParams::of(package.career_params.as_ref());
        let world = World::with_fixes(package, fixes)?;
        let data = GameData::new(world, &package.teams, pool, read_folder(tactics)?)?;
        let national = NationalData::of_world(data.world())?;
        let opening = OpeningData::of_world(data.world())?;
        Ok(Self {
            data,
            params,
            national,
            opening,
            pool: records,
            fixes,
        })
    }

    /// The team files a career reads.
    #[must_use]
    pub fn files(&self) -> GameFiles<'_> {
        GameFiles::new(&self.data)
    }

    /// The number of country `country`'s club `name` (its name, or the first starting so; case
    /// ignored), as its team file holds it.
    ///
    /// # Errors
    ///
    /// As [`Game::team`].
    pub fn club(&self, country: &str, name: &str) -> Result<u16, CliError> {
        let record = self.team(country, name)?;
        Ok(u16::from_be_bytes([record[0], record[1]]))
    }

    /// The record of country `country`'s club `name` (its name, or the first starting so; case
    /// ignored), as a friendly loads its team file (the world's names of today).
    ///
    /// # Errors
    ///
    /// [`CliError::NoCountry`] or [`CliError::NoClub`].
    pub fn team(&self, country: &str, name: &str) -> Result<[u8; RECORD_LEN], CliError> {
        let number = self.country(country)?;
        let records = self.files().loaded(number).unwrap_or_default();
        let wanted = name.to_ascii_uppercase().into_bytes();
        let named = |record: &&[u8; RECORD_LEN]| team_name(record) == wanted;
        let starting = |record: &&[u8; RECORD_LEN]| team_name(record).starts_with(&wanted);
        records
            .iter()
            .find(named)
            .or_else(|| records.iter().find(starting))
            .copied()
            .ok_or_else(|| CliError::NoClub {
                country: country.to_owned(),
                name: name.to_owned(),
            })
    }

    /// The number of the country named `name` (case ignored).
    ///
    /// # Errors
    ///
    /// [`CliError::NoCountry`].
    pub fn country(&self, name: &str) -> Result<u8, CliError> {
        self.data
            .world()
            .countries()
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
            .map(|entry| entry.number.0)
            .ok_or_else(|| CliError::NoCountry(name.to_owned()))
    }

    /// Country `number`'s name; none for no country.
    #[must_use]
    pub fn country_name(&self, number: u8) -> Option<&str> {
        self.data
            .world()
            .countries()
            .get(TeamFileNumber(number))
            .map(|country| country.name.as_str())
    }
}

/// A team record's name, to its end.
pub(crate) fn team_name(record: &[u8; RECORD_LEN]) -> Vec<u8> {
    let field = &record[TEAM_NAME];
    let end = field
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(field.len());
    field[..end].to_vec()
}

/// The records of `pool`, as its file holds them.
fn pool_records(pool: &PoolFile) -> Result<Vec<[u8; POOL_RECORD_LEN]>, CliError> {
    let bytes = PoolFileFormat::export(pool)?;
    let (records, rest) = bytes.as_chunks::<POOL_RECORD_LEN>();
    if !rest.is_empty() {
        return Err(CliError::PoolRecords(bytes.len()));
    }
    Ok(records.to_vec())
}

#[cfg(test)]
mod tests {
    use openswos_common::Importer;
    use openswos_test_utils::assets_path;

    use super::*;

    /// The pool's asset (assets/README.md).
    const POOL_FILE: &str = "POOLPLYR/POOLPLYR.DAT";

    /// A team record named `name`, of number `number`.
    fn record(number: u16, name: &[u8]) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[..2].copy_from_slice(&number.to_be_bytes());
        record[TEAM_NAME.start..TEAM_NAME.start + name.len()].copy_from_slice(name);
        record
    }

    #[test]
    fn a_team_s_name_ends_at_its_first_zero() {
        assert_eq!(team_name(&record(1, b"ARSENAL")), b"ARSENAL".to_vec());
        let mut full = record(1, b"");
        full[TEAM_NAME].fill(b'A');
        assert_eq!(team_name(&full).len(), TEAM_NAME.len());
    }

    #[test]
    fn a_pool_s_records_are_its_file_s() {
        let bytes = std::fs::read(assets_path().join(POOL_FILE)).expect("the pool's asset");
        let pool = PoolFileFormat::import(&bytes).expect("a pool");
        let records = pool_records(&pool).expect("whole records");
        assert_eq!(records.len(), pool.players.len());
        assert_eq!(records.concat(), bytes);
    }

    #[test]
    fn a_folder_of_no_package_is_refused() {
        let dir = tempfile::tempdir().expect("a folder");
        assert!(matches!(
            Game::open(dir.path(), &assets_path(), BugFixes::default()),
            Err(CliError::Package(_))
        ));
    }
}
