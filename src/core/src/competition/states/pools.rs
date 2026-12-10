//! A country's state pools at the season end (upstream src/state_pool.c `ri_season`,
//! `ri_pool`: the SWOS 96/97 Mod's tools/gplay.c, its 'state' pools, MIT, Davide Lorigliola, as
//! upstream keeps it). A state sends its relegated (the last of its ranking's block, else a draw
//! weighted by weakness among its state-only clubs) to its pool's queue, whose clubs come in in
//! turn: the slots swap identities (a slot's identity + 1 in the map: one below 256 a slot's own
//! record, 256 + k the pool's k-th club), never the manager's club. A league club relegated from
//! its state leaves the contest and waits in the queue as a marker; the club coming in takes a
//! free spare slot, the contest's entry pointing to it (an override). A marker at the queue's
//! head brings its league club back. No spare free: that league club stays.
//!
//! Its generator is its own: the Mod's linear congruential one, seeded by the season's league
//! offsets.

use openswos_world_rules_resource::{PoolClub, PoolSlot, StatePool, StatePoolFile};

use super::simulation::Rankings;
use super::{ENTRIES, FILES, POOLS, PoolsState, QUEUE};
use crate::world::state_championships::POOL_MAP;

/// The generator's multiplier and increment (`ri_rand`).
const RNG_MULTIPLIER: u32 = 1_103_515_245;

/// See [`RNG_MULTIPLIER`].
const RNG_INCREMENT: u32 = 12_345;

/// A draw's low bits dropped (`ri_rand`'s shift).
const DRAW_SHIFT: u32 = 8;

/// The seed before the season's offsets (`0x9E3779B9`).
const SEED: u32 = 0x9E37_79B9;

/// What the seed is multiplied by before each offset.
const BYTE_MIX: u32 = 31;

/// The season's offsets the seed reads (`slt`'s first 2,000).
const SEED_BYTES: usize = 2000;

/// The slots' identities a file's map holds a mark of (`RIS`): a pool club's is this past its
/// index.
pub(super) const SLOTS: u16 = 256;

/// The ordinals a slot's byte names (`pick[RIS / 8]`'s bits).
const ORDINALS: usize = 256;

/// A queue's marker of a league club waiting (`0x8000 | its entry`).
const LEAGUE_MARK: u16 = 0x8000;

/// A marker's entry bits.
const MARK_ENTRY: u16 = 0xFF;

/// A team word's file bits; its ordinal is past them.
const WORD_FILE: u16 = 0xFF;

/// See [`WORD_FILE`].
const ORDINAL_SHIFT: u32 = 8;

/// The relegated a state's block gives at most (`rw[16]`).
const RELEGATED: usize = 16;

/// The clubs a state's pool sends out at most (`out[64]`).
const OUTS: usize = 64;

/// A ranking block's bytes before its words: its key, its clubs, a zero.
const BLOCK_HEADER: usize = 4;

/// What a file's run started: none yet (a new career, an older save), its pools' first order
/// set this season end, run.
const NOT_STARTED: u8 = 0;

/// See [`NOT_STARTED`].
const STARTING: u8 = 1;

/// See [`NOT_STARTED`].
const STARTED: u8 = 2;

/// Each file's slots swapped this season end (`RI_SWAPPED`): a bit a slot.
pub(super) type Swapped = [[u8; SLOTS_BYTES]; FILES];

/// The bytes of a file's swapped bits.
pub(super) const SLOTS_BYTES: usize = 256 / 8;

/// A season end's run of the pools (`ri_season`'s arguments): the pools' files, the season's
/// offsets (the draw's seed), the states' rankings, the states' file's first global number,
/// the manager's club's.
#[derive(Debug, Clone, Copy)]
pub(super) struct Season<'a> {
    /// The pools' files.
    pub(super) files: &'a [StatePoolFile],
    /// The season's league offsets.
    pub(super) offsets: &'a [u8],
    /// The states' rankings.
    pub(super) rankings: &'a Rankings,
    /// The states' file's first global number (`baseOverride`).
    pub(super) base: i32,
    /// The manager's club's global number (`RI_MGR`).
    pub(super) manager: i32,
}

/// The Mod's generator (`ri_rng`, `ri_rand`).
struct Draws(u32);

impl Draws {
    /// A draw below `n` (0 for 0), the generator stepped either way.
    fn below(&mut self, n: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(RNG_MULTIPLIER)
            .wrapping_add(RNG_INCREMENT);
        (self.0 >> DRAW_SHIFT).checked_rem(n).unwrap_or_default()
    }
}

/// The season end's run of `season`'s pools over `state` (`ri_season`): each file's slots
/// swapped.
pub(super) fn season(state: &mut PoolsState, season: &Season<'_>) -> Swapped {
    let mut swapped = [[0; SLOTS_BYTES]; FILES];
    let seed = (0..SEED_BYTES).fold(SEED, |seed, at| {
        let byte = season.offsets.get(at).copied().unwrap_or_default();
        seed.wrapping_mul(BYTE_MIX).wrapping_add(u32::from(byte))
    });
    let mut draws = Draws(seed);
    let (mut queue_at, mut pool_at) = (0, 0);
    for (file_at, file) in season.files.iter().enumerate() {
        let started = file_at.min(FILES - 1);
        let map_at = usize::from(file.map_at);
        let map_len = usize::from(file.map_len);
        let runs = file.runs && file_at < FILES && map_at + map_len <= POOL_MAP;
        if runs && state.started[started] == NOT_STARTED {
            if let Some(map) = state.identities.get_mut(map_at..map_at + map_len) {
                map.fill(0);
            }
            state.started[started] = STARTING;
        }
        let pools = Pools {
            file,
            file_at,
            first_pool: pool_at,
        };
        for pool in &file.pools {
            match pool {
                StatePool::League { queue } => queue_at += usize::from(*queue),
                StatePool::State {
                    key,
                    relegated,
                    slots,
                    entries,
                    clubs,
                } => {
                    let run = runs && pool_at < POOLS && queue_at + clubs.len() <= QUEUE;
                    PoolRun {
                        state: &mut *state,
                        swapped: &mut swapped,
                        draws: &mut draws,
                        pools: &pools,
                        season,
                        pool_at,
                        queue_at,
                    }
                    .run(
                        run,
                        (*key, usize::from(*relegated)),
                        (slots, entries, clubs),
                        started,
                    );
                    queue_at += clubs.len();
                }
            }
            pool_at += 1;
        }
        if runs {
            state.started[started] = STARTED;
        }
    }
    swapped
}

/// A file's view of the pools under way: the file, its index, its first pool's.
struct Pools<'a> {
    /// The file.
    file: &'a StatePoolFile,
    /// Its index.
    file_at: usize,
    /// Its first pool's index.
    first_pool: usize,
}

/// A state pool's run (`ri_pool`).
struct PoolRun<'a, 'b> {
    /// The pools' state.
    state: &'a mut PoolsState,
    /// The slots swapped.
    swapped: &'a mut Swapped,
    /// The generator.
    draws: &'a mut Draws,
    /// Its file's view.
    pools: &'a Pools<'b>,
    /// The season end's run.
    season: &'a Season<'b>,
    /// Its index among the pools.
    pool_at: usize,
    /// Its queue's first entry.
    queue_at: usize,
}

impl PoolRun<'_, '_> {
    /// The run of a state's pool of key `key` and `relegated` relegated, its `slots`, contest's
    /// `entries` and `clubs`; `run`: its queue and overrides kept (a running file's pool with
    /// room); `started` its file's start's index.
    fn run(
        &mut self,
        run: bool,
        (key, relegated): (u16, usize),
        (slots, entries, clubs): (&[PoolSlot], &[u16], &[PoolClub]),
        started: usize,
    ) {
        let n = clubs.len();
        let row = self.pool_at.min(POOLS - 1);
        if run && self.state.started[started] == STARTING {
            for (at, club) in clubs.iter().enumerate() {
                self.set_queue(at, SLOTS + u16::from(club.club));
            }
            self.state.queued[self.pool_at] = u8::try_from(n).expect("a pool's clubs");
            self.state.overrides[row] = [0; ENTRIES];
        }
        let relegated_words = if run {
            self.relegated(key, relegated, (slots, clubs))
        } else {
            Vec::new()
        };
        let queued = if run {
            usize::from(self.state.queued[self.pool_at])
        } else {
            0
        };
        let file = u16::from(self.pools.file.file);
        let mut outs: Vec<u16> = Vec::new();
        let mut taken = 0;
        for &word in &relegated_words {
            if taken >= queued || outs.len() >= OUTS {
                break;
            }
            let current = |state: &PoolsState, entry: usize| {
                let over = state.overrides[row][entry];
                if over != 0 {
                    over
                } else {
                    entries.get(entry).copied().unwrap_or_default()
                }
            };
            let Some(entry) = (0..entries.len().min(ENTRIES))
                .rev()
                .find(|&entry| current(self.state, entry) == word)
            else {
                continue;
            };
            let now = current(self.state, entry);
            let league = now & WORD_FILE != file;
            let ordinal = now >> ORDINAL_SHIFT;
            if !league && self.season.base + i32::from(ordinal) == self.season.manager {
                continue;
            }
            let coming = self.queue(taken);
            let going = if league {
                LEAGUE_MARK | u16::try_from(entry).expect("16 entries")
            } else {
                self.identity(ordinal)
            };
            if coming & LEAGUE_MARK != 0 {
                let back = usize::from(coming & MARK_ENTRY);
                let Some(&spare) = self.state.overrides[row].get(back) else {
                    continue;
                };
                if spare == 0 {
                    continue;
                }
                self.state.overrides[row][back] = 0;
                if league {
                    self.state.overrides[row][entry] = spare;
                } else {
                    let identity = self.identity(spare >> ORDINAL_SHIFT);
                    self.set(ordinal, identity);
                }
            } else if league {
                let Some(spare) = self.free_spare(file) else {
                    continue;
                };
                self.set(u16::from(spare), coming);
                self.state.overrides[row][entry] = file | u16::from(spare) << ORDINAL_SHIFT;
            } else {
                self.set(ordinal, coming);
            }
            outs.push(going);
            taken += 1;
        }
        if run && taken > 0 {
            // Faithful to the original: the clubs still waiting move up whatever the pool's
            // size; the outs join while it has room.
            let mut at = 0;
            for waiting in taken..queued {
                let entry = self.queue(waiting);
                self.set_queue(at, entry);
                at += 1;
            }
            for &out in &outs {
                if at >= n {
                    break;
                }
                self.set_queue(at, out);
                at += 1;
            }
        }
        if run {
            self.state.queued[self.pool_at] = u8::try_from(n).expect("a pool's clubs");
        }
    }

    /// The relegated, as the contest's current words: the last `relegated` of the state's
    /// ranking block of `key`; without one, a draw weighted by weakness among its state-only
    /// `slots` (the pool's `clubs` for an identity of theirs).
    fn relegated(
        &mut self,
        key: u16,
        relegated: usize,
        (slots, clubs): (&[PoolSlot], &[PoolClub]),
    ) -> Vec<u16> {
        let rankings = self.season.rankings;
        let mut at = 0;
        loop {
            let block_key = rankings.word(at);
            if block_key == 0 {
                break;
            }
            let clubs_in = usize::from(rankings.byte(at + 2));
            if block_key == key {
                return (clubs_in.saturating_sub(relegated)..clubs_in)
                    .take(RELEGATED)
                    .map(|place| rankings.word(at + BLOCK_HEADER + 2 * place))
                    .collect();
            }
            at += BLOCK_HEADER + 2 * clubs_in;
        }
        self.weakest_drawn(relegated, (slots, clubs))
    }

    /// `relegated` of the state-only `slots` drawn, each by its weakness squared (the Mod's
    /// `RI_RULE` 2, its only one: `RI_RULE` is never changed).
    fn weakest_drawn(
        &mut self,
        relegated: usize,
        (slots, clubs): (&[PoolSlot], &[PoolClub]),
    ) -> Vec<u16> {
        let strengths: Vec<u32> = slots
            .iter()
            .map(|slot| {
                let identity = self.identity(u16::from(slot.ordinal));
                let strength = if identity < SLOTS {
                    slots
                        .iter()
                        .rev()
                        .find(|other| u16::from(other.ordinal) == identity)
                        .map(|other| other.strength)
                } else {
                    clubs
                        .iter()
                        .rev()
                        .find(|club| u16::from(club.club) == identity - SLOTS)
                        .map(|club| club.strength)
                };
                u32::from(strength.unwrap_or_default())
            })
            .collect();
        let most = strengths.iter().copied().max().unwrap_or_default();
        let weight = |strength: u32| {
            let weight = most + 1 - strength;
            weight * weight
        };
        let mut picked = [false; ORDINALS];
        let mut relegated_words = Vec::new();
        for _ in 0..relegated {
            if relegated_words.len() >= RELEGATED {
                break;
            }
            let open = |at: usize| !picked[usize::from(slots[at].ordinal)];
            let total: u32 = (0..slots.len())
                .filter(|&at| open(at))
                .map(|at| weight(strengths[at]))
                .sum();
            if total == 0 {
                break;
            }
            let mut draw = self.draws.below(total);
            let mut best = None;
            for at in (0..slots.len()).filter(|&at| open(at)) {
                let weight = weight(strengths[at]);
                if draw < weight {
                    best = Some(at);
                    break;
                }
                draw -= weight;
            }
            let Some(best) = best else {
                break;
            };
            let ordinal = slots[best].ordinal;
            picked[usize::from(ordinal)] = true;
            relegated_words
                .push(u16::from(self.pools.file.file) | u16::from(ordinal) << ORDINAL_SHIFT);
        }
        relegated_words
    }

    /// The identity of the file's slot `slot` (`ri_id`): its map's, else its own.
    fn identity(&self, slot: u16) -> u16 {
        let at = usize::from(self.pools.file.map_at) + usize::from(slot);
        match self.state.identities.get(at) {
            Some(&identity) if identity != 0 => identity - 1,
            Some(_) | None => slot,
        }
    }

    /// The file's slot `slot` given `identity` (`ri_set`), marked swapped.
    fn set(&mut self, slot: u16, identity: u16) {
        let at = usize::from(self.pools.file.map_at) + usize::from(slot);
        if let Some(entry) = self.state.identities.get_mut(at) {
            *entry = if identity == slot { 0 } else { identity + 1 };
        }
        let slot = usize::from(slot);
        if let Some(byte) = self
            .swapped
            .get_mut(self.pools.file_at)
            .and_then(|bits| bits.get_mut(slot >> 3))
        {
            *byte |= 1 << (slot & 7);
        }
    }

    /// A free spare slot of the file (`ri_spare`): one no override of its pools names.
    fn free_spare(&self, file: u16) -> Option<u8> {
        let first = self.pools.first_pool;
        let rows = first..(first + self.pools.file.pools.len()).min(POOLS);
        self.pools.file.spares.iter().copied().find(|&spare| {
            let word = file | u16::from(spare) << ORDINAL_SHIFT;
            !rows
                .clone()
                .any(|row| self.state.overrides[row].contains(&word))
        })
    }

    /// The pool's queue's entry `at` (0 past the queues).
    fn queue(&self, at: usize) -> u16 {
        self.state
            .queues
            .get(self.queue_at + at)
            .copied()
            .unwrap_or_default()
    }

    /// The pool's queue's entry `at` set to `entry`.
    fn set_queue(&mut self, at: usize, entry: u16) {
        if let Some(place) = self.state.queues.get_mut(self.queue_at + at) {
            *place = entry;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test's states' file.
    const FILE: u8 = 0xC8;

    /// A league club's word.
    const LEAGUE_WORD: u16 = 0x0533;

    /// The state pool's key.
    const KEY: u16 = 0x0707;

    /// The states' file's first global number.
    const BASE: i32 = 1000;

    /// Slot `slot`'s word.
    fn word(slot: u8) -> u16 {
        u16::from(FILE) | u16::from(slot) << ORDINAL_SHIFT
    }

    /// A file of 8 slots (6 and 7 spares) running a league pool of a queue of 2, then the
    /// state pool: its 4 state-only slots (0 the weakest), its contest's entries the slots'
    /// words and a league club's, its 2 pool clubs, `relegated` relegated.
    fn file(relegated: u8) -> StatePoolFile {
        StatePoolFile {
            runs: true,
            file: FILE,
            map_at: 0,
            map_len: 8,
            spares: vec![6, 7],
            pools: vec![
                StatePool::League { queue: 2 },
                StatePool::State {
                    key: KEY,
                    relegated,
                    slots: (0..4)
                        .map(|ordinal| PoolSlot {
                            ordinal,
                            strength: 10 * (ordinal + 1),
                        })
                        .collect(),
                    entries: vec![word(0), word(1), word(2), word(3), LEAGUE_WORD],
                    clubs: vec![
                        PoolClub {
                            club: 0,
                            strength: 15,
                        },
                        PoolClub {
                            club: 1,
                            strength: 25,
                        },
                    ],
                },
            ],
        }
    }

    /// Rankings of one block of `key` and `words`, then the end.
    fn rankings(key: u16, words: &[u16]) -> Rankings {
        let mut bytes = key.to_le_bytes().to_vec();
        bytes.extend([u8::try_from(words.len()).expect("a block"), 0]);
        for word in words {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend([0, 0]);
        Rankings(bytes)
    }

    /// `state`'s season end over `files` with `rankings` and the manager `manager`.
    fn run(
        state: &mut PoolsState,
        files: &[StatePoolFile],
        rankings: &Rankings,
        manager: i32,
    ) -> Swapped {
        season(
            state,
            &Season {
                files,
                offsets: &[1, 2, 3],
                rankings,
                base: BASE,
                manager,
            },
        )
    }

    /// The pool club `club`'s identity mark.
    fn club(club: u16) -> u16 {
        SLOTS + club
    }

    /// The slots of `swapped`'s first file.
    fn swapped_slots(swapped: &Swapped) -> Vec<usize> {
        (0..ORDINALS)
            .filter(|&slot| swapped[0][slot >> 3] & (1 << (slot & 7)) != 0)
            .collect()
    }

    #[test]
    fn a_draw_falls_below_its_bound_and_steps_for_none() {
        let (mut none, mut some) = (Draws(7), Draws(7));
        assert_eq!(none.below(0), 0);
        assert!(some.below(5) < 5);
        assert_eq!(none.0, some.0);
    }

    #[test]
    fn the_relegated_are_drawn_by_their_identitys_weakness_squared() {
        // Slot 0 of strength 1; slot 1 the pool club 0's identity, of strength 0 (its own 9
        // unread): weights (1 + 1 - 1)² = 1 and (1 + 1 - 0)² = 4.
        let slots = [
            PoolSlot {
                ordinal: 0,
                strength: 1,
            },
            PoolSlot {
                ordinal: 1,
                strength: 9,
            },
        ];
        let clubs = [PoolClub {
            club: 0,
            strength: 0,
        }];
        let files = [file(1)];
        let ranked = rankings(0, &[]);
        let season = Season {
            files: &files,
            offsets: &[],
            rankings: &ranked,
            base: BASE,
            manager: -1,
        };
        let pools = Pools {
            file: &files[0],
            file_at: 0,
            first_pool: 0,
        };
        let mut drawn = [0; 2];
        for seed in 0..200 {
            let mut state = PoolsState::default();
            state.identities[1] = club(0) + 1;
            let mut swapped = [[0; SLOTS_BYTES]; FILES];
            let mut draws = Draws(seed);
            let expected = if Draws(seed).below(5) < 1 { 0 } else { 1 };
            let mut run = PoolRun {
                state: &mut state,
                swapped: &mut swapped,
                draws: &mut draws,
                pools: &pools,
                season: &season,
                pool_at: 1,
                queue_at: 2,
            };
            assert_eq!(run.weakest_drawn(1, (&slots, &clubs)), vec![word(expected)]);
            drawn[usize::from(expected)] += 1;
            assert_eq!(
                run.weakest_drawn(3, (&slots, &clubs)).len(),
                2,
                "each slot once"
            );
        }
        assert!(drawn[0] > 0 && drawn[1] > drawn[0]);
    }

    #[test]
    fn a_new_files_ranked_relegated_swap_with_its_pools_clubs() {
        let mut state = PoolsState::default();
        let ranked = rankings(KEY, &[word(3), word(1), word(0), word(2)]);
        let swapped = run(&mut state, &[file(2)], &ranked, -1);
        assert_eq!(state.started[0], STARTED);
        assert_eq!(state.queued[1], 2);
        // The league pool's queue of 2 before the state pool's.
        assert_eq!(&state.queues[2..4], &[0, 2]);
        assert_eq!(state.identities[0], club(0) + 1);
        assert_eq!(state.identities[2], club(1) + 1);
        assert_eq!(swapped_slots(&swapped), vec![0, 2]);
        assert_eq!(state.overrides[1], [0; ENTRIES]);
    }

    #[test]
    fn the_managers_club_stays_and_the_queue_moves_up() {
        let mut state = PoolsState::default();
        let ranked = rankings(KEY, &[word(3), word(1), word(0), word(2)]);
        let swapped = run(&mut state, &[file(2)], &ranked, BASE);
        assert_eq!(swapped_slots(&swapped), vec![2]);
        assert_eq!(state.identities[2], club(0) + 1);
        assert_eq!(&state.queues[2..4], &[club(1), 2]);
    }

    #[test]
    fn an_unranked_states_relegated_are_drawn_among_its_slots() {
        let mut state = PoolsState::default();
        let swapped = run(&mut state, &[file(3)], &rankings(0x0101, &[]), -1);
        let slots = swapped_slots(&swapped);
        assert_eq!(slots.len(), 2, "two pool clubs come in");
        assert!(slots.iter().all(|&slot| slot < 4));
    }

    #[test]
    fn a_relegated_league_club_leaves_for_a_spare_and_waits_in_the_queue() {
        let mut state = PoolsState::default();
        let ranked = rankings(KEY, &[word(0), word(1), word(2), LEAGUE_WORD]);
        let swapped = run(&mut state, &[file(1)], &ranked, -1);
        assert_eq!(state.identities[6], club(0) + 1);
        assert_eq!(state.overrides[1][4], word(6));
        assert_eq!(&state.queues[2..4], &[club(1), LEAGUE_MARK | 4]);
        assert_eq!(swapped_slots(&swapped), vec![6]);
    }

    #[test]
    fn a_waiting_league_club_comes_back_for_a_relegated_one() {
        let mut state = PoolsState::default();
        let league_down = rankings(KEY, &[word(0), word(1), word(2), LEAGUE_WORD]);
        run(&mut state, &[file(1)], &league_down, -1);
        state.queues.swap(2, 3);
        let ranked = rankings(KEY, &[word(0), word(1), word(2), word(3)]);
        let swapped = run(&mut state, &[file(1)], &ranked, -1);
        assert_eq!(
            state.overrides[1][4], 0,
            "the league club back in its entry"
        );
        assert_eq!(state.identities[3], club(0) + 1, "the spare's identity");
        assert_eq!(&state.queues[2..4], &[club(1), 3]);
        assert_eq!(swapped_slots(&swapped), vec![3]);
    }

    #[test]
    fn a_league_club_stays_without_a_free_spare() {
        let mut state = PoolsState::default();
        let ranked = rankings(KEY, &[word(0), word(1), word(2), LEAGUE_WORD]);
        let mut files = [file(1)];
        files[0].spares.clear();
        let swapped = run(&mut state, &files, &ranked, -1);
        assert_eq!(swapped_slots(&swapped), Vec::<usize>::new());
        assert_eq!(state.overrides[1][4], 0);
        assert_eq!(&state.queues[2..4], &[club(0), club(1)]);
    }

    #[test]
    fn a_file_that_does_not_run_keeps_its_state() {
        let mut state = PoolsState::default();
        let mut files = [file(2)];
        files[0].runs = false;
        let ranked = rankings(KEY, &[word(3), word(1), word(0), word(2)]);
        let swapped = run(&mut state, &files, &ranked, -1);
        assert_eq!(state, PoolsState::default());
        assert_eq!(swapped, [[0; SLOTS_BYTES]; FILES]);
    }

    #[test]
    fn a_slots_identity_is_its_own_unless_mapped() {
        let mut state = PoolsState::default();
        let files = [file(2)];
        let ranked = rankings(0, &[]);
        let season = Season {
            files: &files,
            offsets: &[],
            rankings: &ranked,
            base: BASE,
            manager: -1,
        };
        let pools = Pools {
            file: &files[0],
            file_at: 0,
            first_pool: 0,
        };
        let mut swapped = [[0; SLOTS_BYTES]; FILES];
        let mut draws = Draws(0);
        let mut run = PoolRun {
            state: &mut state,
            swapped: &mut swapped,
            draws: &mut draws,
            pools: &pools,
            season: &season,
            pool_at: 1,
            queue_at: 2,
        };
        assert_eq!(run.identity(3), 3);
        run.set(3, club(1));
        assert_eq!(run.identity(3), club(1));
        run.set(3, 3);
        assert_eq!(run.identity(3), 3);
        assert_eq!(run.state.identities[3], 0);
        assert_eq!(run.free_spare(u16::from(FILE)), Some(6));
        run.state.overrides[1][0] = word(6);
        assert_eq!(run.free_spare(u16::from(FILE)), Some(7));
        run.set_queue(1, 9);
        assert_eq!(run.queue(1), 9);
        assert_eq!(run.state.queues[3], 9);
        assert_eq!(swapped[0][0], 1 << 3);
    }
}
