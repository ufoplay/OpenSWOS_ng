//! A world's state championships (upstream src/states.c over src/state_sim.c and
//! src/state_pool.c; World 2026-27's Brazilian estaduais, as the SWOS 96/97 Mod's statesim and
//! ripool glue runs them). At the season end ([`StatesState::season_end`], `States_SeasonEnd`):
//! the simulation's table with the contests' overrides (a club that came in through a spare in
//! the place of a league club relegated from its state), every state's first stage and
//! knockouts simulated (the career club's own until it plays it: its played ranking), then the
//! state pools' swaps, the identities of the state-only clubs' slots into the country's team
//! pool.

mod contest;
mod pools;
mod simulation;
mod stages;

pub use stages::{ContestError, ContestHost, ContestLists, ContestWorld, MERIT, ROUND_LIST};

use crate::codes::FileRun;
use openswos_world_rules_resource::{StateCountry, TeamPool};

use crate::team_pool::{POOL_SLOTS, Refresh, TeamPools};

/// The states a country's season end keeps (include/state_sim.h `STATE_SIM_STATES`).
pub const STATES: usize = 13;

/// A simulated state's clubs at most (`STATE_SIM_CLUBS`, state_sim.c `MAXN`).
pub const CLUBS: usize = 16;

/// The bytes of the simulation table upstream copies at most (src/states.c `s_tab`).
pub const SIMULATION_BYTES: usize = 4096;

/// The pools' identities (include/state_pool.h `STATE_POOL_MAP`).
pub const POOL_MAP: usize = 640;

/// The state pools' files (include/state_pool.h `STATE_POOL_FILES`).
pub const FILES: usize = 8;

/// The state pools (`STATE_POOL_POOLS`).
pub const POOLS: usize = 20;

/// The state pools' queues' entries, one after another (`STATE_POOL_QUEUE`).
pub const QUEUE: usize = 192;

/// A state's contest's overrides (`STATE_POOL_ENTRIES`).
pub const ENTRIES: usize = 16;

/// The played ranking's bytes (`g_stateRank0`): its key, clubs, a zero, its clubs' words.
pub const RANKING_BYTES: usize = 4 + 2 * CLUBS;

/// A team word's ordinal past its file's (or country's) byte.
pub(crate) const ORDINAL_SHIFT: u32 = 8;

/// A team word's file bits.
pub(crate) const WORD_FILE: u16 = 0xFF;

/// The state pools' state (upstream `StatePoolState`, `RI_STATE`): each file's start, each
/// pool's queue's length and its contest's overrides, the queues one after another, the slots'
/// identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolsState {
    /// Each file's start: 0 none yet, 1 its pools' first order set, 2 run (`init`).
    pub started: [FileRun; FILES],
    /// Each pool's queue's length (`qn`).
    pub queued: [u8; POOLS],
    /// The queues (`q`): a pool club's entry 256 + its index, a league club waiting
    /// 8000h + its contest's entry.
    pub queues: [u16; QUEUE],
    /// Each pool's contest's overrides: an entry's team word, the Mod's, 0 its own (`ovr`).
    pub overrides: [[u16; ENTRIES]; POOLS],
    /// The slots' identities + 1, 0 a slot's own (`maps`).
    pub identities: [u16; POOL_MAP],
}

impl Default for PoolsState {
    fn default() -> Self {
        Self {
            started: [FileRun::None; FILES],
            queued: [0; POOLS],
            queues: [0; QUEUE],
            overrides: [[0; ENTRIES]; POOLS],
            identities: [0; POOL_MAP],
        }
    }
}

/// A career's state championships (upstream src/states.c's saved globals: `RI_STATE`,
/// `g_stateChampions`, `g_stateSeasons`, `g_stateCup`, `g_stateRank0`). Its default is a new
/// career's (`States_Reset`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatesState {
    /// The state pools.
    pub pools: PoolsState,
    /// Last season's champion of each state, our team word (0: none).
    pub champions: [u16; STATES],
    /// The season ends simulated (the draws' season word past the first year).
    pub seasons: u16,
    /// The state whose contest the career club plays (`g_stateCup`; 255 none, read so).
    pub played: Option<u8>,
    /// Its played ranking, its block of the season end's rankings (0 clubs: none).
    pub played_ranking: [u8; RANKING_BYTES],
    /// Its contest's knockout lists, the session's: not saved.
    pub lists: ContestLists,
}

impl Default for StatesState {
    fn default() -> Self {
        Self {
            pools: PoolsState::default(),
            champions: [0; STATES],
            seasons: 0,
            played: None,
            played_ranking: [0; RANKING_BYTES],
            lists: ContestLists::default(),
        }
    }
}

/// What a country's season end reads (`States_SeasonEnd`'s globals): the country's state
/// championships, the world's team pools, the country's team file's first global number, the
/// world's first year, the career club's country and global number, the season's league
/// offsets.
#[derive(Debug, Clone, Copy)]
pub struct SeasonEnd<'a> {
    /// The country's state championships (`World_States`).
    pub states: &'a StateCountry,
    /// The world's team pools (`World_TeamPools`).
    pub team_pools: &'a [TeamPool],
    /// The country's team file's first global number (`_teamsCountryNumbers`).
    pub base: u16,
    /// The world's first year: the first season end's season word (upstream's 2026, World
    /// 2026-27's).
    pub first_year: u16,
    /// The career club's team file's country (`World_FileCountry(_selTeamNumber >> 8)`).
    pub career_country: u8,
    /// The career club's global number (`_careerTeam`'s, read as a signed word).
    pub career_global: u16,
    /// The season's league offsets (`_diyLeagueSeasonStateTable`): the pools' draws' seed.
    pub offsets: &'a [u8],
}

impl StatesState {
    /// The country's season end (`States_SeasonEnd`): its states simulated (the career club's
    /// played state by its played ranking, which is spent), their champions kept, the state
    /// pools run and each slot they swapped given its identity in `pools`. The refreshes of
    /// the team pools' swaps done.
    pub fn season_end(&mut self, pools: &mut TeamPools, end: &SeasonEnd<'_>) -> Vec<Refresh> {
        let states = end.states;
        let mut played = [0; RANKING_BYTES];
        if self.played_ranking[2] != 0 && states.country == end.career_country {
            played = self.played_ranking;
        }
        self.played_ranking = [0; RANKING_BYTES];
        let season = end.first_year.wrapping_add(self.seasons);
        self.seasons = self.seasons.wrapping_add(1);
        let simulated = simulation::season(&states.states, &self.pools.overrides, &played, season);
        for (champion, &word) in self
            .champions
            .iter_mut()
            .zip(&simulated.champions)
            .take(states.states.len())
        {
            *champion = ours(states, word);
        }
        let swapped = pools::season(
            &mut self.pools,
            &pools::Season {
                files: &states.pool_files,
                offsets: end.offsets,
                rankings: &simulated.rankings,
                base: i32::from(end.base) + i32::from(states.first_state),
                manager: i32::from(i16::from_le_bytes(end.career_global.to_le_bytes())),
            },
        );
        let first = u16::from(states.first_state);
        let map_len = states
            .pool_files
            .first()
            .map_or(0, |file| usize::from(file.map_len));
        let mut refreshes = Vec::new();
        let mut assigned = false;
        for slot in (0..map_len).take(usize::from(u8::MAX) + 1 - usize::from(first)) {
            if swapped[0][slot >> 3] & (1 << (slot & 7)) == 0 {
                continue;
            }
            let own = u16::try_from(slot).expect("a slot below 256");
            let identity = match self.pools.identities[slot] {
                0 => own,
                mapped => mapped - 1,
            };
            let identity = pool_slot(first, identity);
            refreshes.extend(pools.assign(end.team_pools, states.country, first + own, identity));
            assigned = true;
        }
        if assigned {
            refreshes.extend(pools.swaps_done(end.team_pools));
        }
        refreshes
    }
}

/// A table's team word, ours (`ours`): a state-only club's ordinal the first state's + its own,
/// over the country's number; 0 stays none.
fn ours(states: &StateCountry, word: u16) -> u16 {
    if word == 0 {
        return 0;
    }
    let (file, ordinal) = (word & WORD_FILE, word >> ORDINAL_SHIFT);
    let ordinal = if file == u16::from(states.states_file) {
        u16::from(states.first_state) + ordinal
    } else {
        ordinal
    };
    u16::from(states.country) << ORDINAL_SHIFT | ordinal
}

/// Our team word as the tables have it (`mod_word`, [`ours`]' inverse): a state-only club's the
/// states' file then its ordinal past the first state's, any other's its file then its ordinal.
fn mod_word(states: &StateCountry, team: u16) -> u16 {
    let [file, ordinal] = team.to_be_bytes();
    let (file, ordinal) = match ordinal.checked_sub(states.first_state) {
        Some(state_only) => (states.states_file, state_only),
        None => (file, ordinal),
    };
    u16::from(file) | u16::from(ordinal) << ORDINAL_SHIFT
}

/// The country's team pool's slot of a state pool's identity `identity`, its states' first slot
/// `first` (states.c's `id < 256 ? firstState + id : id - 256 + TEAM_POOL_SLOTS`): a state's own
/// slot, else the Mod's pool's.
fn pool_slot(first: u16, identity: u16) -> u16 {
    if identity < pools::SLOTS {
        first + identity
    } else {
        // Faithful to the original: a word (`(uint16_t)`), which a save's identity past the
        // pools' wraps.
        identity
            .wrapping_sub(pools::SLOTS)
            .wrapping_add(u16::try_from(POOL_SLOTS).expect("512 slots"))
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{
        PoolClub, PoolSlot, Relegation, RoundSides, SimulatedClub, SimulatedStage, State,
        StateContest, StatePool, StatePoolFile, StateSimulation,
    };

    use super::*;

    /// The test's country.
    const COUNTRY: u8 = 30;

    /// Its states' file.
    const FILE: u8 = 0xC8;

    /// Its first state-only club's slot.
    const FIRST: u8 = 100;

    /// The state's key.
    const KEY: u16 = 0x0707;

    /// The country's team file's first global number.
    const BASE: u16 = 2000;

    /// Slot `slot`'s word in the states' file.
    fn word(slot: u8) -> u16 {
        u16::from(FILE) | u16::from(slot) << ORDINAL_SHIFT
    }

    /// The country's states: one of 4 state-only clubs, its last 2 down, a final of its first
    /// two; its pool of 2 clubs.
    fn country() -> StateCountry {
        let n: u8 = 4;
        StateCountry {
            country: COUNTRY,
            states_file: FILE,
            first_state: FIRST,
            states: vec![State {
                key: KEY,
                contest: StateContest {
                    names: [String::new(), String::new()],
                    begin_month: 0,
                    end_month: 0,
                    win_points: 0,
                    meetings: 0,
                    stages: Vec::new(),
                    teams: Vec::new(),
                    calendar: None,
                    draws: Vec::new(),
                },
                simulation: StateSimulation {
                    groups: 1,
                    group_size: n,
                    relegated: 2,
                    qualifiers: 0,
                    clubs: (0..n)
                        .map(|slot| SimulatedClub {
                            word: word(slot),
                            strength: 100 * u16::from(slot + 1),
                        })
                        .collect(),
                    matches: (0..n)
                        .flat_map(|home| (0..n).map(move |away| [home, away]))
                        .filter(|[home, away]| home != away)
                        .collect(),
                    relegation: Relegation::Bottom,
                    knockouts: vec![SimulatedStage::Round {
                        byes: 0,
                        legs: 1,
                        sides: RoundSides::Merit,
                        host: false,
                        codes: vec![0, 1],
                    }],
                },
            }],
            pool_files: vec![StatePoolFile {
                runs: true,
                file: FILE,
                map_at: 0,
                map_len: 8,
                spares: vec![6, 7],
                pools: vec![StatePool::State {
                    key: KEY,
                    relegated: 2,
                    slots: (0..n)
                        .map(|ordinal| PoolSlot {
                            ordinal,
                            strength: 10,
                        })
                        .collect(),
                    entries: (0..n).map(word).collect(),
                    clubs: (0..2).map(|club| PoolClub { club, strength: 10 }).collect(),
                }],
            }],
        }
    }

    /// The country's team pool.
    fn team_pools() -> Vec<TeamPool> {
        vec![TeamPool {
            country: COUNTRY,
            file: 194,
            roster: "POOL.json".to_owned(),
            areas: vec![[0x10, 0xFF]; 3],
        }]
    }

    /// The country's season end of `state`, the career club's country `career_country`.
    fn end(
        state: &mut StatesState,
        pools: &mut TeamPools,
        country: &StateCountry,
        career_country: u8,
    ) -> Vec<Refresh> {
        state.season_end(
            pools,
            &SeasonEnd {
                states: country,
                team_pools: &team_pools(),
                base: BASE,
                first_year: 2026,
                career_country,
                career_global: 0xFFFF,
                offsets: &[9, 8, 7],
            },
        )
    }

    /// The played ranking of `words`.
    fn played(words: &[u16]) -> [u8; RANKING_BYTES] {
        let mut ranking = [0; RANKING_BYTES];
        ranking[..2].copy_from_slice(&KEY.to_le_bytes());
        ranking[2] = u8::try_from(words.len()).expect("16 clubs");
        for (place, word) in ranking[4..].as_chunks_mut::<2>().0.iter_mut().zip(words) {
            place.copy_from_slice(&word.to_le_bytes());
        }
        ranking
    }

    #[test]
    fn a_states_only_club_is_ours_past_the_first_state() {
        let country = country();
        assert_eq!(ours(&country, 0), 0);
        assert_eq!(ours(&country, word(3)), u16::from(COUNTRY) << 8 | 103);
        assert_eq!(ours(&country, 0x0533), u16::from(COUNTRY) << 8 | 5);
    }

    #[test]
    fn our_word_is_the_tables_again() {
        let country = country();
        assert_eq!(mod_word(&country, u16::from(COUNTRY) << 8 | 103), word(3));
        assert_eq!(mod_word(&country, u16::from(COUNTRY) << 8 | 100), word(0));
        assert_eq!(mod_word(&country, u16::from(COUNTRY) << 8 | 99), 0x631E);
        assert_eq!(mod_word(&country, 0x0533), 0x3305);
        for table in [word(0), word(7), 0x051E, 0x631E] {
            assert_eq!(mod_word(&country, ours(&country, table)), table);
        }
    }

    #[test]
    fn a_new_careers_states_are_none() {
        let state = StatesState::default();
        assert_eq!(state.seasons, 0);
        assert_eq!(state.played, None);
        assert_eq!(state.champions, [0; STATES]);
        assert_eq!(state.pools, PoolsState::default());
        assert_eq!(state.lists.round, [0xFF; ROUND_LIST]);
        assert_eq!(state.lists.merit_count, 0);
    }

    #[test]
    fn a_season_end_counts_its_season_keeps_its_champion_and_spends_the_ranking() {
        let country = country();
        let mut state = StatesState {
            played_ranking: played(&[word(0)]),
            ..StatesState::default()
        };
        let mut pools = TeamPools::new();
        end(&mut state, &mut pools, &country, COUNTRY + 1);
        assert_eq!(state.seasons, 1);
        assert_eq!(state.played_ranking, [0; RANKING_BYTES]);
        let champion = state.champions[0];
        assert_eq!(champion >> 8, u16::from(COUNTRY));
        assert!((u16::from(FIRST)..u16::from(FIRST) + 4).contains(&(champion & 0xFF)));
        assert_eq!(state.champions[1..], [0; STATES - 1]);
    }

    #[test]
    fn the_career_clubs_own_state_is_played_and_crowns_none() {
        let country = country();
        let ranking = played(&[word(1), word(0), word(3), word(2)]);
        let mut state = StatesState {
            played_ranking: ranking,
            ..StatesState::default()
        };
        let mut pools = TeamPools::new();
        end(&mut state, &mut pools, &country, COUNTRY);
        assert_eq!(state.champions[0], 0);
        // Its real order: the last two, 3 and 2, went down to the pool.
        let swapped: Vec<usize> = (0..4)
            .filter(|&slot| state.pools.identities[slot] != 0)
            .collect();
        assert_eq!(swapped, vec![2, 3]);
    }

    #[test]
    fn the_swapped_slots_take_their_identities_in_the_countrys_team_pool() {
        let country = country();
        let mut state = StatesState::default();
        let mut pools = TeamPools::new();
        let refreshes = end(&mut state, &mut pools, &country, COUNTRY + 1);
        let map = &pools.state(COUNTRY).expect("its pool started").map;
        let mut slots = Vec::new();
        for slot in 0..8 {
            let identity = state.pools.identities[slot];
            let Some(identity) = identity.checked_sub(1) else {
                continue;
            };
            let first = usize::from(FIRST);
            assert_eq!(
                map[first + slot],
                Some(pool_slot(u16::from(FIRST), identity))
            );
            slots.push(u16::try_from(first + slot).expect("a slot"));
        }
        assert_eq!(slots.len(), 2, "the pool's two clubs came in");
        assert_eq!(
            refreshes,
            vec![Refresh {
                country: COUNTRY,
                slots
            }]
        );
    }

    #[test]
    fn a_pool_identity_is_a_state_s_slot_else_the_mod_s_pool_s_a_word() {
        let first = u16::from(FIRST);
        let pool = u16::try_from(POOL_SLOTS).expect("512 slots");
        assert_eq!(pool_slot(first, 3), first + 3);
        assert_eq!(pool_slot(first, super::pools::SLOTS), pool);
        assert_eq!(
            pool_slot(first, u16::MAX),
            u16::MAX
                .wrapping_sub(super::pools::SLOTS)
                .wrapping_add(pool),
            "a save's identity past the pools' wraps"
        );
    }

    #[test]
    fn a_country_of_no_team_pool_swaps_none_of_its_slots() {
        let mut country = country();
        country.country = COUNTRY + 1;
        let mut state = StatesState::default();
        let mut pools = TeamPools::new();
        let refreshes = end(&mut state, &mut pools, &country, COUNTRY);
        assert!(refreshes.is_empty());
        assert!(pools.states().is_empty());
        assert_ne!(state.pools.identities, [0; POOL_MAP], "its state pools ran");
    }
}
