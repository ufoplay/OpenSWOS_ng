//! A world's team files from its game data's rosters (docs/PLAN.md M8 #1; upstream
//! src/save_format_json.c `DataJson_LoadTeamFileForCountry`, src/teams.c `LoadTeamFile`'s JSON
//! path): each country's roster, its teams' records in its order, as the career reads its team
//! files ([`TeamFiles`]; their global numbers the loader's, `setLoadedTeamsGlobalNumbers`).
//!
//! A world's own changes to a file loaded, a pooled file's swapped identities
//! (`TeamPool_ApplyToFile`) and today's names of the national teams whose nation changed it (a
//! world from 2019 on), are World 2026-27's components: a world of either is refused until
//! they come.

use thiserror::Error;

use openswos_common::{ByteWriter, TeamFileNumber};
use openswos_team_resource::Team;

use super::match_stats::Game;
use super::team_file::TeamFiles;
use crate::data::GameData;
use crate::sim::RECORD_LEN;

/// The first year of a world of today, whose national teams' files carry today's names
/// (upstream `LoadTeamFile`'s `World_FirstYear() >= 2019`).
const TODAY: u16 = 2019;

/// Why a world's game data gives no team files of ours yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GameFilesError {
    /// The world pools team files (`TeamPool_ApplyToFile`: World 2026-27's, not ported).
    #[error("the world pools team files (TeamPool_ApplyToFile, not ported)")]
    Pools,
    /// The world is of today, its national teams renamed on load (not ported).
    #[error("the world is of today, its national teams renamed (not ported)")]
    TodaysNames,
}

/// The team files of a world's game data: each country's roster.
#[derive(Debug, Clone, Copy)]
pub struct GameFiles<'a> {
    /// The game data.
    data: &'a GameData,
}

impl<'a> GameFiles<'a> {
    /// The team files of `data`.
    ///
    /// # Errors
    ///
    /// A [`GameFilesError`] for a world whose loads change its files.
    pub fn new(data: &'a GameData) -> Result<Self, GameFilesError> {
        let world = data.world();
        if !world.team_pools().is_empty() {
            return Err(GameFilesError::Pools);
        }
        if world.first_year() >= TODAY {
            return Err(GameFilesError::TodaysNames);
        }
        Ok(Self { data })
    }
}

/// Team `team`'s record as its team file holds it.
fn record_of(team: &Team) -> [u8; RECORD_LEN] {
    let mut writer = ByteWriter::with_capacity(RECORD_LEN);
    team.write(&mut writer);
    writer
        .into_bytes()
        .try_into()
        .expect("a team record's bytes")
}

impl TeamFiles for GameFiles<'_> {
    /// Country `number`'s roster's teams' records, in its order; none for a country of no
    /// roster, or no country.
    fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        let country = self.data.world().countries().get(TeamFileNumber(number))?;
        let roster = self.data.rosters().roster(country.roster.as_deref()?)?;
        Some(
            roster
                .teams
                .iter()
                .map(|team| record_of(&team.team))
                .collect(),
        )
    }

    /// None: a world of no pooled files nor today's names ([`GameFiles::new`]).
    fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game) {}
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource as rules_file;

    use super::*;
    use crate::fixture::{ALBANIA, ENGLAND, package, pool, tactics, teams};
    use crate::world::World;

    /// A country the fixture's world does not have.
    const NO_COUNTRY: u8 = 99;

    /// The fixture's game data of `world`.
    fn data_of(world: World) -> GameData {
        GameData::new(world, &teams(), pool(), tactics()).expect("valid game data")
    }

    #[test]
    fn the_team_files_are_the_rosters_records() {
        let data = data_of(World::from_package(&package()).expect("a valid world"));
        let files = GameFiles::new(&data).expect("a world of no changes on load");
        for country in [ENGLAND, ALBANIA] {
            let roster = data
                .rosters()
                .roster(
                    data.world()
                        .countries()
                        .get(country)
                        .and_then(|country| country.roster.as_deref())
                        .expect("a roster"),
                )
                .expect("its teams");
            let records = files.records(country.0).expect("its file");
            assert_eq!(records.len(), roster.teams.len());
            for (record, team) in records.iter().zip(&roster.teams) {
                let mut writer = ByteWriter::with_capacity(RECORD_LEN);
                team.team.write(&mut writer);
                assert_eq!(record.as_slice(), writer.into_bytes().as_slice());
            }
            let mut amended = records.clone();
            files.amend(country.0, &mut amended, Game::Career);
            assert_eq!(amended, records, "no change on load");
        }
        assert_eq!(files.records(NO_COUNTRY), None);
    }

    #[test]
    fn a_world_whose_loads_change_its_files_is_refused() {
        let mut today = package();
        if let Some(calendar) = today.rules.calendar.as_mut() {
            calendar.first_year = TODAY;
        }
        let data = data_of(World::from_package(&today).expect("a valid world"));
        assert_eq!(
            GameFiles::new(&data).map(|_| ()),
            Err(GameFilesError::TodaysNames)
        );
        let mut pooled = package();
        pooled.teams = teams();
        let roster = pooled.teams.keys().next().expect("a roster").clone();
        pooled.rules.team_pools = Some(rules_file::TeamPools {
            pools: vec![rules_file::TeamPool {
                country: ALBANIA.0,
                file: 190,
                roster,
                areas: Vec::new(),
            }],
        });
        let data = data_of(World::from_package(&pooled).expect("a valid world"));
        assert_eq!(
            GameFiles::new(&data).map(|_| ()),
            Err(GameFilesError::Pools)
        );
    }
}
