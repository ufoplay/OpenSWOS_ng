//! A world's team files from its game data's rosters (docs/PLAN.md M8 #1, #6a; upstream
//! src/save_format_json.c `DataJson_LoadTeamFileForCountry`, src/teams.c `LoadTeamFile`'s JSON
//! path): each country's roster (a guest file's, of no country), its teams' records in its
//! order, as the career reads its team files ([`TeamFiles`]; their global numbers the loader's,
//! `setLoadedTeamsGlobalNumbers`); as a file loads, a pooled file's slots of another identity
//! take its record in a career (src/team_pool.c `TeamPool_ApplyToFile`), and the national teams
//! a world of today renamed take their names today.

use openswos_common::{ByteWriter, TeamFileNumber, TeamOrdinal};
use openswos_team_json_resource::{BirthYear, EntryExtras};
use openswos_team_resource::layout::team_at;
use openswos_team_resource::{TEAM_NAME_LEN, Team};
use openswos_world_rules_resource::TodaysNames;

use super::match_stats::Game;
use super::squads::{EXTRAS_MAX, TeamExtras};
use super::team_file::TeamFiles;
use openswos_competition::team_pool::{PoolSources, TeamPools};
use openswos_sim::{PLAYER_LEN, PLAYERS, RECORD_LEN};
use openswos_world::data::GameData;

/// The team files of a world's game data: each country's roster.
#[derive(Debug, Clone, Copy)]
pub struct GameFiles<'a> {
    /// The game data.
    data: &'a GameData,
}

impl<'a> GameFiles<'a> {
    /// The team files of `data`.
    #[must_use]
    pub fn new(data: &'a GameData) -> Self {
        Self { data }
    }

    /// Team file `number`'s records as a game outside a career loads them (a friendly's,
    /// `LoadTeamFile`: no pool's identities), the world's names of today theirs; none for a
    /// country of no roster, or no country.
    #[must_use]
    pub fn loaded(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        let mut records = self.records(number)?;
        if let Some(names) = self.data.world().todays_names() {
            rename(names, number, &mut records);
        }
        Some(records)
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

/// Team file `number`'s `records` with the names of today `names` gives (upstream
/// `LoadTeamFile`'s `kToday`): in a file it renames, each record whose name (a C string, read
/// on past its field as upstream's) is one renamed takes its name today, its first 16
/// characters, the rest of the name cleared; each name in turn, a name renamed matched again.
fn rename(names: &TodaysNames, number: u8, records: &mut [[u8; RECORD_LEN]]) {
    if !names.files.contains(&TeamFileNumber(number)) {
        return;
    }
    for record in records {
        for todays in &names.names {
            let name = &record[team_at::NAME..];
            let held = name
                .iter()
                .position(|&byte| byte == 0)
                .unwrap_or(name.len());
            if name[..held] != *todays.name.as_bytes() {
                continue;
            }
            let field = &mut record[team_at::NAME..team_at::NAME + TEAM_NAME_LEN];
            field.fill(0);
            for (to, &from) in field[..TEAM_NAME_LEN - 1].iter_mut().zip(
                todays
                    .today
                    .as_bytes()
                    .iter()
                    .take_while(|&&byte| byte != 0),
            ) {
                *to = from;
            }
        }
    }
}

impl<'a> GameFiles<'a> {
    /// Country `number`'s roster's first team of ordinal `ordinal`'s extras (upstream reads its
    /// JSON's first entry of the ordinal), none for none.
    fn entry_extras(&self, number: u8, ordinal: u8) -> Option<&'a EntryExtras> {
        let data = self.data;
        let country = data.world().countries().get(TeamFileNumber(number))?;
        let roster = data.rosters().roster(country.roster.as_deref()?)?;
        roster
            .teams
            .iter()
            .find(|team| team.team.id.ordinal == TeamOrdinal(ordinal))
            .map(|team| &team.extras)
    }
}

impl TeamExtras for GameFiles<'_> {
    /// The players from place 17 on of country `number`'s roster's first team of ordinal
    /// `ordinal`, their records.
    fn extras(&self, number: u8, ordinal: u8) -> Vec<[u8; PLAYER_LEN]> {
        self.entry_extras(number, ordinal)
            .and_then(|extras| extras.extra_players.as_ref())
            .map(|players| {
                players
                    .iter()
                    .map(|extra| {
                        let mut writer = ByteWriter::with_capacity(PLAYER_LEN);
                        extra.player.write(&mut writer);
                        writer
                            .into_bytes()
                            .try_into()
                            .expect("a player record's bytes")
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The years of birth of country `number`'s roster's first team of ordinal `ordinal`'s
    /// players: its 16's, then its players' from place 17 on, at most 30; 0 for a year the game
    /// does not take ([`BirthYear::known`]).
    fn born(&self, number: u8, ordinal: u8) -> Vec<u16> {
        let Some(extras) = self.entry_extras(number, ordinal) else {
            return Vec::new();
        };
        let known = |born: Option<BirthYear>| born.and_then(BirthYear::known).unwrap_or(0);
        let mut born: Vec<u16> = extras.born.iter().map(|&year| known(year)).collect();
        if let Some(players) = &extras.extra_players {
            born.extend(players.iter().map(|player| known(player.born)));
        }
        born.truncate(PLAYERS + EXTRAS_MAX);
        born
    }
}

impl TeamFiles for GameFiles<'_> {
    /// Team file `number`'s roster's teams' records, in its order: its country's roster, else
    /// the world's guest file's of the number (upstream `World_CountryTeamFile`); none for a
    /// country of no roster, or a number of neither.
    fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        let world = self.data.world();
        let file = TeamFileNumber(number);
        let name = match world.countries().get(file) {
            Some(country) => country.roster.as_deref()?,
            None => world.team_numbering().guest_roster(file)?,
        };
        let roster = self.data.rosters().roster(name)?;
        Some(
            roster
                .teams
                .iter()
                .map(|team| record_of(&team.team))
                .collect(),
        )
    }

    /// In a career, a pooled file's slots of another identity its record
    /// ([`TeamPools::apply_to_file`]: of the file's country, by the world's second files);
    /// then the world's names of today ([`World::todays_names`](openswos_world::World)).
    fn amend(
        &self,
        number: u8,
        records: &mut [[u8; RECORD_LEN]],
        game: Game,
        pools: &mut TeamPools,
    ) {
        let world = self.data.world();
        match game {
            Game::Career => {
                let numbering = world.team_numbering();
                let country = numbering.file_country(TeamFileNumber(number));
                let second = numbering.second_file(country).map(|file| file.0);
                pools.apply_to_file(
                    world.team_pools(),
                    number,
                    (country.0, second),
                    records,
                    self,
                );
            }
            Game::Season => {}
        }
        if let Some(names) = world.todays_names() {
            rename(names, number, records);
        }
    }
}

impl PoolSources for GameFiles<'_> {
    /// Its team file `number`'s records ([`TeamFiles::records`]).
    fn file(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        self.records(number)
    }

    /// The records of the roster `name`, in its order.
    fn roster(&self, name: &str) -> Option<Vec<[u8; RECORD_LEN]>> {
        let roster = self.data.rosters().roster(name)?;
        Some(
            roster
                .teams
                .iter()
                .map(|team| record_of(&team.team))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use openswos_team_json_resource::{EntryExtras, ExtraPlayer};
    use openswos_world_rules_resource as rules_file;
    use uuid::Uuid;

    use super::*;
    use crate::state::CareerState;
    use crate::team_file::{TeamReader, load_team_file_as_is};
    use openswos_competition::team_pool::POOL_SLOTS;
    use openswos_world::World;
    use openswos_world::fixture::{
        ALBANIA, ENGLAND, package, pool, roster, tactics, teams, teams_of,
    };

    /// A country the fixture's world does not have.
    const NO_COUNTRY: u8 = 99;

    /// A record's bytes a slot keeps of its own: its country, ordinal, global number and
    /// controls.
    const OWN_HEAD: usize = 5;

    /// A record's flags byte and its division byte: a slot's own.
    const OWN_BYTES: [usize; 2] = [23, 25];

    /// The fixture's game data of `world`.
    fn data_of(world: World) -> GameData {
        GameData::new(world, &teams(), pool(), tactics()).expect("valid game data")
    }

    /// The name a record holds, to its terminator.
    fn name_of(record: &[u8; RECORD_LEN]) -> &[u8] {
        let field = &record[team_at::NAME..team_at::NAME + TEAM_NAME_LEN];
        let held = field
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(TEAM_NAME_LEN);
        &field[..held]
    }

    #[test]
    fn the_team_files_are_the_rosters_records() {
        let data = data_of(World::from_package(&package()).expect("a valid world"));
        let files = GameFiles::new(&data);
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
            assert_eq!(files.file(country.0), Some(records.clone()));
            let mut amended = records.clone();
            let mut pools = TeamPools::new();
            files.amend(country.0, &mut amended, Game::Career, &mut pools);
            assert_eq!(amended, records, "no change on load");
            assert_eq!(pools, TeamPools::new(), "no pool");
        }
        assert_eq!(files.records(NO_COUNTRY), None);
        assert_eq!(files.roster("ENGLAND.json"), files.records(ENGLAND.0));
        assert_eq!(files.roster("NONE.json"), None);
    }

    #[test]
    fn a_guest_file_s_records_are_its_roster_s() {
        let guests = TeamFileNumber(187);
        let mut with_guests = package();
        with_guests
            .rules
            .team_files
            .as_mut()
            .expect("its team files")
            .guest_files = vec![rules_file::GuestFile {
            number: guests,
            roster: "GUESTS.json".to_owned(),
        }];
        let mut documents = teams();
        documents.insert(
            "GUESTS.json".to_owned(),
            roster(&teams_of(guests, 2), "GUESTS"),
        );
        let world = World::from_package(&with_guests).expect("a valid world");
        let data = GameData::new(world, &documents, pool(), tactics()).expect("valid game data");
        let files = GameFiles::new(&data);
        let records = files.records(guests.0).expect("the guests' file");
        assert_eq!(records.len(), 2);
        assert!(records.iter().all(|record| record[0] == guests.0));
        assert_eq!(files.records(guests.0 + 1), None, "no file of the number");
    }

    #[test]
    fn a_club_s_players_past_16_are_its_roster_s_extra_players() {
        let mut documents = teams();
        let albania = documents.get_mut("ALBANIA.json").expect("Albania's roster");
        let entry = albania.file.teams[1].clone();
        let team = entry.to_team().expect("a team");
        let player = team.players[3];
        let extras = EntryExtras {
            born: Default::default(),
            extra_players: Some(vec![ExtraPlayer {
                uuid: Uuid::nil(),
                player,
                born: None,
            }]),
        };
        albania.file.teams[1] = entry.with_extras(&extras);
        let world = World::from_package(&package()).expect("a valid world");
        let data = GameData::new(world, &documents, pool(), tactics()).expect("valid game data");
        let files = GameFiles::new(&data);
        let mut writer = ByteWriter::with_capacity(PLAYER_LEN);
        player.write(&mut writer);
        let record: [u8; PLAYER_LEN] = writer.into_bytes().try_into().expect("a record");
        assert_eq!(files.extras(ALBANIA.0, team.id.ordinal.0), vec![record]);
        let first = albania_first_ordinal(&data);
        assert_ne!(first, team.id.ordinal.0);
        assert!(files.extras(ALBANIA.0, first).is_empty(), "none of its own");
        assert!(files.extras(ALBANIA.0, u8::MAX).is_empty(), "no such team");
        assert!(files.extras(NO_COUNTRY, 0).is_empty(), "no such country");
    }

    #[test]
    fn a_club_s_years_of_birth_are_its_roster_s_known_ones() {
        let mut documents = teams();
        let albania = documents.get_mut("ALBANIA.json").expect("Albania's roster");
        let entry = albania.file.teams[1].clone();
        let team = entry.to_team().expect("a team");
        let mut born: [Option<BirthYear>; PLAYERS] = Default::default();
        born[0] = Some(BirthYear(1990));
        born[1] = Some(BirthYear(1800));
        born[2] = Some(BirthYear(2199));
        let extra = |year: u16| ExtraPlayer {
            uuid: Uuid::nil(),
            player: team.players[3],
            born: Some(BirthYear(year)),
        };
        let extras = EntryExtras {
            born,
            extra_players: Some(
                (0..=EXTRAS_MAX)
                    .map(|at| extra(2000 + u16::try_from(at).expect("a few")))
                    .collect(),
            ),
        };
        albania.file.teams[1] = entry.with_extras(&extras);
        let world = World::from_package(&package()).expect("a valid world");
        let data = GameData::new(world, &documents, pool(), tactics()).expect("valid game data");
        let files = GameFiles::new(&data);
        let years = files.born(ALBANIA.0, team.id.ordinal.0);
        assert_eq!(years.len(), PLAYERS + EXTRAS_MAX, "at most 30");
        assert_eq!(years[..4], [1990, 0, 2199, 0], "the known");
        assert_eq!(years[PLAYERS], 2000);
        assert_eq!(years[PLAYERS + EXTRAS_MAX - 1], 2013);
        assert!(files.born(ALBANIA.0, u8::MAX).is_empty(), "no such team");
        assert!(files.born(NO_COUNTRY, 0).is_empty(), "no such country");
    }

    /// The ordinal of Albania's roster's first team.
    fn albania_first_ordinal(data: &GameData) -> u8 {
        data.rosters()
            .roster("ALBANIA.json")
            .and_then(|roster| roster.teams.first())
            .expect("a team")
            .team
            .id
            .ordinal
            .0
    }

    #[test]
    fn a_world_of_today_renames_its_national_teams_as_their_files_load() {
        let data = data_of(World::from_package(&package()).expect("a valid world"));
        let records = GameFiles::new(&data)
            .records(ALBANIA.0)
            .expect("Albania's file");
        let first = String::from_utf8(name_of(&records[0]).to_vec()).expect("a name");
        let mut today = package();
        if let Some(files) = today.rules.team_files.as_mut() {
            files.todays_names = Some(TodaysNames {
                files: vec![ALBANIA],
                names: vec![
                    rules_file::TodaysName {
                        name: first.clone(),
                        today: "A NAME OF TODAY, LONG".to_owned(),
                    },
                    rules_file::TodaysName {
                        name: "NONE OF THEM".to_owned(),
                        today: "X".to_owned(),
                    },
                ],
            });
        }
        let data = data_of(World::from_package(&today).expect("a valid world"));
        let files = GameFiles::new(&data);
        for game in [Game::Career, Game::Season] {
            let mut amended = records.clone();
            files.amend(ALBANIA.0, &mut amended, game, &mut TeamPools::new());
            assert_eq!(name_of(&amended[0]), b"A NAME OF TODAY,", "its first 16");
            assert_eq!(
                amended[0][team_at::NAME + TEAM_NAME_LEN - 1],
                0,
                "terminated"
            );
            assert_eq!(amended[0][..team_at::NAME], records[0][..team_at::NAME]);
            assert_eq!(
                amended[0][team_at::NAME + TEAM_NAME_LEN..],
                records[0][team_at::NAME + TEAM_NAME_LEN..]
            );
            assert_eq!(amended[1], records[1], "another name");
        }
        assert_eq!(
            files.loaded(ALBANIA.0).map(|loaded| loaded[0]),
            Some({
                let mut amended = records.clone();
                files.amend(ALBANIA.0, &mut amended, Game::Season, &mut TeamPools::new());
                amended[0]
            }),
            "a friendly's names"
        );
        assert_eq!(files.loaded(NO_COUNTRY), None);
        let england = files.records(ENGLAND.0).expect("England's file");
        let mut amended = england.clone();
        files.amend(ENGLAND.0, &mut amended, Game::Career, &mut TeamPools::new());
        assert_eq!(amended, england, "a file it does not rename");
    }

    #[test]
    fn rename_takes_a_name_whole_its_tail_cleared() {
        let names = TodaysNames {
            files: vec![ALBANIA],
            names: vec![rules_file::TodaysName {
                name: "CZECH REPUBLIC".to_owned(),
                today: "CZECHIA".to_owned(),
            }],
        };
        let mut record = [0xAA; RECORD_LEN];
        record[team_at::NAME..team_at::NAME + TEAM_NAME_LEN].fill(0);
        record[team_at::NAME..team_at::NAME + "CZECH REPUBLIC".len()]
            .copy_from_slice(b"CZECH REPUBLIC");
        let mut prefix = record;
        prefix[team_at::NAME + "CZECH".len()] = 0;
        let mut renamed = [record, prefix];
        rename(&names, ALBANIA.0, &mut renamed);
        assert_eq!(name_of(&renamed[0]), b"CZECHIA");
        assert!(
            renamed[0][team_at::NAME + "CZECHIA".len()..team_at::NAME + TEAM_NAME_LEN]
                .iter()
                .all(|&byte| byte == 0),
            "the old name's tail cleared"
        );
        assert_eq!(renamed[1], prefix, "a name its prefix");
        // A name renamed is matched by the names after it.
        let chained = TodaysNames {
            files: vec![ALBANIA],
            names: vec![
                names.names[0].clone(),
                rules_file::TodaysName {
                    name: "CZECHIA".to_owned(),
                    today: "BOHEMIA".to_owned(),
                },
            ],
        };
        let mut again = [record];
        rename(&chained, ALBANIA.0, &mut again);
        assert_eq!(name_of(&again[0]), b"BOHEMIA");
    }

    #[test]
    fn a_pooled_file_s_slots_take_their_identities_in_a_career() {
        let mut pooled = package();
        pooled.teams = teams();
        pooled.rules.team_pools = Some(rules_file::TeamPools {
            pools: vec![rules_file::TeamPool {
                country: ALBANIA.0,
                file: 190,
                roster: "ENGLAND.json".to_owned(),
                areas: vec![[0, 0]],
            }],
        });
        let data = data_of(World::from_package(&pooled).expect("a valid world"));
        let files = GameFiles::new(&data);
        let records = files.records(ALBANIA.0).expect("Albania's file");
        let mut pools = TeamPools::new();
        let mut amended = records.clone();
        files.amend(ALBANIA.0, &mut amended, Game::Season, &mut pools);
        assert_eq!(
            (amended.as_slice(), pools.states()),
            (records.as_slice(), [].as_slice()),
            "a season's: none"
        );
        files.amend(ALBANIA.0, &mut amended, Game::Career, &mut pools);
        assert_eq!(amended, records, "every slot its own");
        assert!(pools.state(ALBANIA.0).is_some(), "its state made");
        let identity = u16::try_from(POOL_SLOTS).expect("512");
        pools.assign(data.world().team_pools(), ALBANIA.0, 1, identity);
        pools.swaps_done(data.world().team_pools());
        files.amend(ALBANIA.0, &mut amended, Game::Career, &mut pools);
        assert_eq!(amended[0], records[0]);
        // A career's load: the state's pools.
        let mut state = CareerState::fresh();
        state.world.pools = pools.clone();
        let reader = TeamReader {
            files: &files,
            numbering: data.world().team_numbering(),
            game: Game::Career,
            auto_advance: false,
        };
        load_team_file_as_is(&mut state, &reader, ALBANIA.0).expect("Albania's file");
        let loaded = state.teams.file.expect("loaded").records;
        assert_eq!(
            loaded[1][OWN_HEAD..],
            amended[1][OWN_HEAD..],
            "its identity's"
        );
        let mut fresh = CareerState::fresh();
        load_team_file_as_is(&mut fresh, &reader, ALBANIA.0).expect("Albania's file");
        assert!(
            fresh.world.pools.state(ALBANIA.0).is_some(),
            "the state's pools: its state made"
        );
        let club = &files.records(ENGLAND.0).expect("the pool's")[0];
        for (byte, (&value, (&own, &pooled))) in amended[1]
            .iter()
            .zip(records[1].iter().zip(club))
            .enumerate()
        {
            let kept = byte < OWN_HEAD || OWN_BYTES.contains(&byte);
            assert_eq!(value, if kept { own } else { pooled }, "byte {byte}");
        }
    }
}
