//! A world's league play-offs in the career's season end (upstream src/league_playoffs.c
//! `LeaguePlayoffs_Begin`, `LeaguePlayoffs_KeepTable`, `LeaguePlayoffs_Decide` as
//! src/career_season.c calls them; src/world_playoff.c `WorldPlayoff_RestoreEarlyTable`;
//! src/team_pool.c's `refresh` of the career's records after the swaps): the play-offs' state
//! kept with the career, each division's final table gathered, the country's season end decided
//! with the career club's own contest as its host, and the decision applied (every club's place
//! kept for the next season's cups, the title champions first in the qualifiers' grid, the
//! level cup's arrivals, the career's records of the swapped slots, the career club's
//! animation).

use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};

use super::european_entries::{Entrants, PRIMARY};
use super::state::CareerState;
use openswos_competition::league::PlayError;
use openswos_competition::league_groups::Entering;
use openswos_competition::league_playoffs::StageBanks;
use openswos_competition::league_playoffs::season_end::{
    DecideError, Decision, FinalTables, SeasonEnd, SeasonEndState, decide,
};
use openswos_competition::level_cup::{LevelCup, LevelCupSession};
use openswos_competition::national_cups::{CupsState, keep_place, league_cup_winner};
use openswos_competition::running::RunningCompetition;
use openswos_competition::table::TableTeams;
use openswos_competition::team_pool::{Identities, PoolSources, Refresh};
use openswos_competition::world_playoff::{PlayedHost, PlayoffState, StageTitles};
use openswos_sim::{MatchTeam, RECORD_LEN};
use openswos_world::World;

/// The play-offs' state kept with the career (upstream `s_rules`' knockouts, `g_promedio`,
/// `g_leagueWinners`, `g_leagueStages`, `g_worldPlayoff`, `g_worldStageTitle`): a new career's
/// is its [`Default`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeaguePlayoffs {
    /// The knockouts' last results, the promedio's history, the SEASON WINNERS page.
    pub season_end: SeasonEndState,
    /// Every league's stage tables.
    pub banks: StageBanks,
    /// The career club's own contest.
    pub contest: PlayoffState,
    /// Its division's stage titles.
    pub stage_titles: StageTitles,
}

/// A record's team word (`{countryNumber, teamOrdinal}`).
fn word(record: &[u8; RECORD_LEN]) -> u16 {
    u16::from_be_bytes([record[0], record[1]])
}

/// The title play-offs' champions first in the league's qualified teams (`gp_champ`): each in
/// `champions`' order, found among the grid's records, moved first and the records above it
/// one place down; one outside it from the career's cache (`CareerTeams_FindInCache`, its record
/// of the champion's word), the ninth out; none of the cache's stays where it is.
pub fn champions_first(
    entrants: &mut Entrants,
    champions: &[u16],
    state: &CareerState,
    auto_advance: bool,
) {
    for &champion in champions {
        let found = entrants
            .records
            .iter()
            .take(PRIMARY)
            .position(|record| word(record) == champion);
        let (from, record, number) = match found {
            Some(0) => continue,
            Some(at) => (at, entrants.records[at], entrants.primary[at]),
            None => {
                let Some(record) = state
                    .cached_team(champion, auto_advance)
                    .and_then(|held| state.held_record(held))
                    .filter(|record| word(record) == champion)
                else {
                    continue;
                };
                (PRIMARY - 1, *record, champion)
            }
        };
        let Some(records) = entrants.records.get_mut(..=from) else {
            continue;
        };
        records.rotate_right(1);
        records[0] = record;
        entrants.primary[..=from].rotate_right(1);
        entrants.primary[0] = number;
    }
}

/// The career's records of `refresh`'s slots (its country's, swapped) each its identity's
/// (src/team_pool.c `refresh`, `TeamPool_SwapsDone`'s): the selected teams counted, the
/// transfer market's, the selection parked; read from `sources` (none read: none refreshed). The
/// team file loaded is read again.
pub fn refresh_records(
    state: &mut CareerState,
    world: &World,
    refresh: &Refresh,
    sources: &impl PoolSources,
) {
    let numbering = world.team_numbering();
    let country = TeamFileNumber(refresh.country);
    let pool = world
        .team_pools()
        .iter()
        .find(|pool| pool.country == refresh.country);
    let map = state
        .world
        .pools
        .state(refresh.country)
        .map(|pool| pool.map.clone());
    let second = numbering.second_file(country).map(|file| file.0);
    if let (Some(pool), Some(map)) = (pool, map)
        && let Some(identities) = Identities::load(pool, second, sources)
    {
        let refreshed = |records: &mut [[u8; RECORD_LEN]]| {
            for record in records {
                let [file, ordinal] = [record[0], record[1]];
                let slot = numbering.slot(TeamId {
                    file: TeamFileNumber(file),
                    ordinal: TeamOrdinal(ordinal),
                });
                if numbering.file_country(TeamFileNumber(file)) != country
                    || !refresh.slots.contains(&slot)
                {
                    continue;
                }
                let identity = map.get(usize::from(slot)).copied().flatten();
                identities.copy(record, identity.unwrap_or(slot));
            }
        };
        let teams = &mut state.teams;
        let scalars = &state.scalars;
        let counted = |records: &mut Vec<[u8; RECORD_LEN]>, count: u16| {
            let count = usize::from(count).min(records.len());
            refreshed(&mut records[..count]);
        };
        counted(&mut teams.selected, scalars.num_selected_teams_inner);
        counted(&mut teams.tmd, scalars.tmd_team_count);
        counted(&mut teams.parked.records, teams.parked.count);
    }
    state.teams.file = None;
}

/// A country's season end's play-offs: the world, the career's play-offs, the final tables this
/// season end gathers, the slots entering the groups, the world's cups' and level cup's states,
/// the pools' sources, every play-off held whatever the points (a test's).
pub struct PlayoffsEnd<'a, P> {
    /// The world.
    pub world: &'a World,
    /// The play-offs' state.
    pub playoffs: &'a mut LeaguePlayoffs,
    /// The final tables (`s_in`).
    pub finals: &'a mut FinalTables,
    /// The slots entering the lowest level from below.
    pub entering: &'a mut Entering,
    /// The world's cups' state.
    pub cups: &'a mut CupsState,
    /// The level cup's season end.
    pub level_cup: &'a mut LevelCupSession,
    /// The pools' identities' sources.
    pub sources: &'a P,
    /// Every play-off held whatever the points (`LeaguePlayoffs_TestHeld`).
    pub test_held: bool,
}

impl<P: PoolSources> PlayoffsEnd<'_, P> {
    /// The country's season end starts (`LeaguePlayoffs_Begin`): no table gathered.
    pub fn begin(&mut self) {
        self.finals.begin();
    }

    /// Division `division`'s table settled (`LeaguePlayoffs_KeepTable`).
    ///
    /// # Errors
    ///
    /// [`PlayError`] for a place past the order or a team of no numbers in `teams`.
    pub fn keep_table(
        &mut self,
        competition: &RunningCompetition,
        teams: &dyn TableTeams,
        division: u16,
    ) -> Result<(), PlayError> {
        self.finals.keep_table(competition, teams, division)
    }

    /// Division `division` of the career's league advanced, not the career's: its early table
    /// put back (`WorldPlayoff_RestoreEarlyTable`).
    ///
    /// # Errors
    ///
    /// [`PlayError::UnknownTeam`] for a row of a team of no numbers in `teams`.
    pub fn restore_early_table(
        &self,
        competition: &mut RunningCompetition,
        teams: &dyn TableTeams,
        division: u16,
    ) -> Result<(), PlayError> {
        self.playoffs
            .contest
            .restore_early_table(division, competition, teams)
    }

    /// `country`'s moves decided (`LeaguePlayoffs_Decide`): its season end of the final tables
    /// with the career club's own contest as its host, the career's season offsets and `scratch`
    /// (the moves, rewritten); its decision applied (`Self::apply`). Nothing for a country of
    /// no play-off rules, or one whose divisions were not all gathered.
    ///
    /// # Errors
    ///
    /// [`DecideError`] for a club past the season's tables, or moves past the library's state.
    pub fn decide(
        &mut self,
        country: TeamFileNumber,
        (state, entrants): (&mut CareerState, &mut Entrants),
        scratch: &mut [u8],
        auto_advance: bool,
    ) -> Result<(), DecideError> {
        let world = self.world;
        let Some(rules) = world.league_playoffs(country) else {
            return Ok(());
        };
        let italy = rules.league().fixed_tiers.is_some();
        let cup_winner =
            italy.then(|| league_cup_winner(world.national_cups(), self.cups, country));
        let playoffs = &mut *self.playoffs;
        let played = playoffs.contest.played_contests(cup_winner);
        let mut host = PlayedHost {
            state: &playoffs.contest,
            titles: &playoffs.stage_titles,
            seasons: self.cups.seasons,
        };
        let career_global = state
            .held_record(super::state::HeldTeam::Club)
            .map_or(0, |club| {
                MatchTeam::selected(club).global_number().cast_unsigned()
            });
        let table: Vec<i8> = state
            .scalars
            .diy_league_season_state_table
            .iter()
            .map(|offset| offset.cast_signed())
            .collect();
        let mut moves: Vec<i8> = scratch.iter().map(|moved| moved.cast_signed()).collect();
        let decided = decide(
            SeasonEnd {
                rules,
                groups: world.league_groups(country),
                pools: world.team_pools(),
                base: world.team_numbering().base(country),
                manager: state.scalars.sel_team_number,
                career_global,
                test_held: self.test_held,
                played,
                host: Some(&mut host),
            },
            self.finals,
            (&mut playoffs.season_end, &mut playoffs.banks),
            (&mut state.world.pools, self.entering),
            &table,
            &mut moves,
        )?;
        for (to, moved) in scratch.iter_mut().zip(moves) {
            *to = moved.cast_unsigned();
        }
        if let Some(decision) = decided {
            self.apply(country, &decision, (state, entrants), auto_advance);
        }
        Ok(())
    }

    /// `country`'s `decision` applied: every club's place kept for the next season's cups
    /// (`WorldCups_KeepPlace`, `CupD_KeepPlace`), the title champions first in the grid
    /// ([`champions_first`]), each slot that took a pool's identity a level cup arrival
    /// (`CupD_NoteArrival`), the career's records of the swapped slots refreshed
    /// ([`refresh_records`]), the career club's promotion or relegation animation.
    fn apply(
        &mut self,
        country: TeamFileNumber,
        decision: &Decision,
        (state, entrants): (&mut CareerState, &mut Entrants),
        auto_advance: bool,
    ) {
        let world = self.world;
        let numbering = world.team_numbering();
        let groups = world.league_groups(country);
        let level_cup = world
            .simulated_cups()
            .and_then(|cups| cups.level_cup.as_ref());
        for kept in &decision.places {
            let place = u8::try_from(kept.place + 1).unwrap_or(u8::MAX);
            keep_place(
                (world.national_cups(), self.cups),
                (numbering, groups),
                (country, u16::from(kept.division)),
                kept.team,
                place,
            );
            if let Some(data) = level_cup {
                let cup = LevelCup {
                    data,
                    numbering,
                    pools: &state.world.pools,
                    seasons: self.cups.seasons,
                    first_year: world.first_year(),
                };
                cup.keep_place(
                    self.level_cup,
                    (country.0, u16::from(kept.division)),
                    kept.team,
                    (
                        i32::try_from(kept.place).unwrap_or(i32::MAX),
                        i32::from(kept.clubs),
                    ),
                );
            }
        }
        champions_first(entrants, &decision.champions, state, auto_advance);
        if let Some(data) = level_cup {
            let cup = LevelCup {
                data,
                numbering,
                pools: &state.world.pools,
                seasons: self.cups.seasons,
                first_year: world.first_year(),
            };
            for &(slot, _) in &decision.swaps {
                cup.note_arrival(self.level_cup, country.0, slot);
            }
        }
        for refresh in &decision.refresh {
            refresh_records(state, world, refresh, self.sources);
        }
        if let Some(career) = decision.career {
            state.scalars.play_promoted_animation = u16::from(career < 0);
            state.scalars.play_relegated_animation = u16::from(career > 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::european_entries::GRIDS;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_sim::CAREER_RECORD_LEN;

    /// A career of no teams held.
    fn blank() -> CareerState {
        CareerState {
            scalars: CareerScalars::default(),
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        }
    }

    /// A record of team word `team`, its byte past the word `fill`.
    fn record(team: u16, fill: u8) -> [u8; RECORD_LEN] {
        let mut record = [fill; RECORD_LEN];
        record[..2].copy_from_slice(&team.to_be_bytes());
        record
    }

    /// A grid of teams 0x0101.. (each record's fill its place), their numbers the words.
    fn entrants() -> Entrants {
        let mut entrants = Entrants::fresh();
        entrants.records = (0..GRIDS)
            .map(|place| {
                let place = u8::try_from(place).expect("16");
                record(0x0101 + u16::from(place), place)
            })
            .collect();
        for (place, number) in entrants.primary.iter_mut().enumerate() {
            *number = 0x0101 + u16::try_from(place).expect("9");
        }
        entrants
    }

    #[test]
    fn a_champion_in_the_grid_moves_first() {
        let mut entrants = entrants();
        let state = blank();
        champions_first(&mut entrants, &[0x0104], &state, false);
        let words: Vec<u16> = entrants.records[..4].iter().map(word).collect();
        assert_eq!(words, [0x0104, 0x0101, 0x0102, 0x0103]);
        assert_eq!(entrants.primary[..4], [0x0104, 0x0101, 0x0102, 0x0103]);
        assert_eq!(word(&entrants.records[4]), 0x0105, "below it unmoved");
        let before = entrants.clone();
        champions_first(&mut entrants, &[0x0104], &state, false);
        assert_eq!(entrants, before, "the first stays");
    }

    #[test]
    fn a_champion_outside_the_grid_comes_from_the_cache_the_ninth_out() {
        let mut entrants = entrants();
        let mut state = blank();
        state.teams.selected = vec![record(0x0202, 0x77)].into();
        state.scalars.num_selected_teams_inner = 1;
        champions_first(&mut entrants, &[0x0202], &state, false);
        assert_eq!(entrants.records[0], record(0x0202, 0x77));
        assert_eq!(entrants.primary[0], 0x0202);
        assert_eq!(word(&entrants.records[8]), 0x0108, "the ninth out");
        assert_eq!(word(&entrants.records[9]), 0x010A, "past the nine unmoved");
        let before = entrants.clone();
        champions_first(&mut entrants, &[0x0303], &state, false);
        assert_eq!(entrants, before, "none of the cache's");
    }

    #[test]
    fn a_cached_record_of_another_word_is_none() {
        let mut entrants = entrants();
        let mut state = blank();
        state.scalars.current_team_number = 0x0505;
        let before = entrants.clone();
        champions_first(&mut entrants, &[0x0505], &state, false);
        assert_eq!(entrants, before, "the current team's record is another's");
    }

    /// No pool's sources.
    struct NoSources;

    impl PoolSources for NoSources {
        fn file(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn roster(&self, _: &str) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }
    }

    /// Team file 0's ordinal `n` the identity `n`, its global number 10 past it.
    struct Clubs;

    impl TableTeams for Clubs {
        fn name(&self, identity: i32) -> Option<Vec<u8>> {
            Some(identity.to_string().into_bytes())
        }

        fn numbers(&self, identity: i32) -> Option<openswos_competition::table::TeamNumbers> {
            let ordinal = u8::try_from(identity).ok()?;
            Some(openswos_competition::table::TeamNumbers {
                word: u16::from(ordinal),
                global: 10 + u16::from(ordinal),
            })
        }
    }

    /// A division of the identities `first..first + 4`, the first best.
    fn division(first: i32) -> RunningCompetition {
        use openswos_competition::running::{ROW_LEN, StandingsRow};
        use openswos_competition::table::Line;
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(4);
        for row in 0..4 {
            competition.set_row(
                row,
                StandingsRow {
                    team: first + i32::try_from(row).expect("4"),
                    line: Line {
                        points: 9 - u16::try_from(row).expect("4"),
                        ..Line::default()
                    },
                },
            );
            competition.set_team_entry_offset(row, u16::try_from(row * ROW_LEN).expect("4"));
        }
        competition
    }

    /// The small world, team file 0's league of two divisions of play-off rules: one relegated
    /// from the top, one promoted from the second, no play-off.
    fn world() -> World {
        use openswos_world_rules_resource as rules_file;
        let mut package = openswos_world::fixture::package();
        package.rules.league_playoffs = Some(rules_file::LeaguePlayoffs {
            leagues: vec![rules_file::PlayoffLeague {
                country: 0,
                divisions: 2,
                promoted: vec![0, 1],
                relegated: vec![1, 0],
                fixed_tiers: None,
                spec: Some(vec![0]),
                second_teams: Vec::new(),
                second_top: None,
                second_play_offs: false,
                second_leave_lowest: false,
                play_offs: Vec::new(),
                combined: None,
                winners: Vec::new(),
                promedio: Vec::new(),
            }],
            contests: None,
        });
        World::from_package(&package).expect("a valid world")
    }

    #[test]
    fn a_season_end_s_moves_are_the_rules_and_the_career_club_s_animation_its_own() {
        let world = world();
        let mut playoffs = LeaguePlayoffs::default();
        let mut finals = FinalTables::default();
        let mut entering = Entering::new();
        let mut cups = CupsState::default();
        let mut level_cup = LevelCupSession::default();
        let mut end = PlayoffsEnd {
            world: &world,
            playoffs: &mut playoffs,
            finals: &mut finals,
            entering: &mut entering,
            cups: &mut cups,
            level_cup: &mut level_cup,
            sources: &NoSources,
            test_held: false,
        };
        let mut state = blank();
        state.scalars.diy_league_season_state_table = vec![0; 32];
        state.club[2..4].copy_from_slice(&14u16.to_le_bytes());
        let mut entrants = Entrants::fresh();
        let mut scratch = vec![0u8; 32];
        end.begin();
        end.keep_table(&division(0), &Clubs, 0).expect("a table");
        end.decide(
            TeamFileNumber(0),
            (&mut state, &mut entrants),
            &mut scratch,
            false,
        )
        .expect("decided");
        assert_eq!(scratch, vec![0u8; 32], "a division not kept: nothing");
        end.keep_table(&division(4), &Clubs, 1).expect("a table");
        let mut restored = division(4);
        end.restore_early_table(&mut restored, &Clubs, 1)
            .expect("no early table");
        assert_eq!(restored, division(4));
        end.decide(
            TeamFileNumber(0),
            (&mut state, &mut entrants),
            &mut scratch,
            false,
        )
        .expect("decided");
        let mut expected = vec![0u8; 32];
        expected[13] = 1;
        expected[14] = 0xFF;
        assert_eq!(
            scratch, expected,
            "the top's last down, the second's first up"
        );
        assert_eq!(
            (
                state.scalars.play_promoted_animation,
                state.scalars.play_relegated_animation
            ),
            (1, 0),
            "the career club promoted"
        );
        end.decide(
            TeamFileNumber(1),
            (&mut state, &mut entrants),
            &mut scratch,
            false,
        )
        .expect("no rules: nothing");
        assert_eq!(scratch, expected);
    }

    /// Team files of two records each (`[number, place]`, filled with the number), a roster of
    /// two (`[0x80 + place, …]`).
    struct Files;

    impl PoolSources for Files {
        fn file(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            Some(
                (0..2)
                    .map(|place| record(u16::from_be_bytes([number, place]), number))
                    .collect(),
            )
        }

        fn roster(&self, _: &str) -> Option<Vec<[u8; RECORD_LEN]>> {
            Some(
                (0..2)
                    .map(|place| record(u16::from_be_bytes([0x80 + place, 0]), 0x80))
                    .collect(),
            )
        }
    }

    #[test]
    fn the_career_s_records_of_the_swapped_slots_take_their_identities() {
        use openswos_competition::team_pool::{POOL_SLOTS, PoolState, TeamPools};
        use openswos_world_rules_resource as rules_file;
        let mut package = openswos_world::fixture::package();
        package.teams = openswos_world::fixture::teams();
        let roster = package.teams.keys().next().expect("a roster").clone();
        package.rules.team_pools = Some(rules_file::TeamPools {
            pools: vec![rules_file::TeamPool {
                country: 0,
                file: 190,
                roster,
                areas: vec![[0, 0]; 2],
            }],
        });
        let world = World::from_package(&package).expect("a valid world");
        let pool_club = u16::try_from(POOL_SLOTS).expect("512") + 1;
        let mut map = vec![None; POOL_SLOTS];
        map[1] = Some(pool_club);
        let mut state = blank();
        state.world.pools = TeamPools::from_states(vec![PoolState {
            country: 0,
            queue: Vec::new(),
            map,
        }])
        .expect("a state");
        let held = [record(0x0001, 1), record(0x0002, 2), record(0x0003, 3)];
        state.teams.selected = held.to_vec().into();
        state.scalars.num_selected_teams_inner = 3;
        state.teams.tmd = vec![held[0]].into();
        state.teams.parked.records = vec![held[1], held[0]].into();
        state.teams.parked.count = 1;
        state.teams.file = Some(crate::state::TeamFile {
            number: 0,
            records: Vec::new().into(),
        });
        let refresh = Refresh {
            country: 0,
            slots: vec![1, 2],
        };
        refresh_records(&mut state, &world, &refresh, &Files);
        let identities = Identities::load(&world.team_pools()[0], None, &Files).expect("loaded");
        let took = |mut record: [u8; RECORD_LEN], identity: u16| {
            identities.copy(&mut record, identity);
            record
        };
        assert_ne!(took(held[0], pool_club), held[0], "a record changed");
        assert_eq!(
            *state.teams.selected,
            [took(held[0], pool_club), took(held[1], 2), held[2]],
            "slot 1 the pool's club, slot 2 its own, slot 3 not swapped"
        );
        assert_eq!(*state.teams.tmd, [held[0]], "none counted");
        assert_eq!(
            *state.teams.parked.records,
            [took(held[1], 2), held[0]],
            "the parked counted"
        );
        assert_eq!(state.teams.file, None, "the team file read again");
    }
}
