//! A pooled country's identities' records (upstream src/team_pool.c `load_records`,
//! `copy_identity`, `TeamPool_ApplyToFile`): in a career, a slot whose identity is not its own
//! carries that identity's record, all but the slot's own bytes, in the team files loaded.

use openswos_world_rules_resource::TeamPool;

use super::{POOL_QUEUE, POOL_SLOTS, TeamPools};
use crate::team_numbering::SECOND_FILE_SLOTS;
use openswos_team_resource::TEAM_RECORD_LEN as RECORD_LEN;

/// The records of a second file held (`SECOND_MAX`: Italy's 6).
const SECOND_RECORDS: usize = 16;

/// A record's bytes a slot keeps of its own: its country, ordinal, global number and controls
/// (`copy_identity`'s `b > 4`).
const OWN_HEAD: usize = 5;

/// A record's flags byte, the slot's own (`copy_identity`'s 23).
const FLAGS_AT: usize = 23;

/// A record's division byte, the slot's own (`copy_identity`'s 25).
const DIVISION_AT: usize = 25;

/// The world's team files and rosters a pool's identities are read from (upstream's JSON loads:
/// `DataJson_LoadTeamFileForCountry`, `DataJson_LoadWorldTeamFile`).
pub trait PoolSources {
    /// Team file `number`'s records as the world holds them; none without it.
    fn file(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>>;

    /// The records of the world's roster `name` (a pool's, in `teams/`); none without it.
    fn roster(&self, name: &str) -> Option<Vec<[u8; RECORD_LEN]>>;
}

/// A pooled country's identities' records (upstream `load_records`' buffers): its file's, its
/// second file's if it has one, its pool's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identities {
    /// The country's file's records.
    own: Vec<[u8; RECORD_LEN]>,
    /// Its second file's.
    second: Option<Vec<[u8; RECORD_LEN]>>,
    /// The pool's roster's.
    pool: Vec<[u8; RECORD_LEN]>,
}

impl Identities {
    /// The records of `pool`'s country's identities from `sources` (upstream `load_records`):
    /// its file's first [`SECOND_FILE_SLOTS`], its second file's (`second`) first 16, the
    /// pool's roster's first [`POOL_QUEUE`]; none when one is missing or holds none (upstream's
    /// load fails).
    #[must_use]
    pub fn load(pool: &TeamPool, second: Option<u8>, sources: &impl PoolSources) -> Option<Self> {
        let held = |records: Option<Vec<[u8; RECORD_LEN]>>, most: usize| {
            records
                .filter(|records| !records.is_empty())
                .map(|mut records| {
                    records.truncate(most);
                    records
                })
        };
        let own = held(sources.file(pool.country), usize::from(SECOND_FILE_SLOTS))?;
        let pooled = held(sources.roster(&pool.roster), POOL_QUEUE)?;
        let second = match second {
            Some(file) => Some(held(sources.file(file), SECOND_RECORDS)?),
            None => None,
        };
        Some(Self {
            own,
            second,
            pool: pooled,
        })
    }

    /// `record` given identity `identity`'s record but its own bytes (upstream
    /// `copy_identity`): below [`SECOND_FILE_SLOTS`] the country's file's, below
    /// [`POOL_SLOTS`] its second file's, past them the pool's club's; unchanged for one not held.
    pub fn copy(&self, record: &mut [u8; RECORD_LEN], identity: u16) {
        let at = usize::from(identity);
        let second_first = usize::from(SECOND_FILE_SLOTS);
        let source = if (second_first..POOL_SLOTS).contains(&at) {
            self.second
                .as_ref()
                .and_then(|second| second.get(at - second_first))
        } else if at < POOL_SLOTS {
            self.own.get(at)
        } else {
            self.pool.get(at - POOL_SLOTS)
        };
        let Some(source) = source else {
            return;
        };
        for (byte, (to, from)) in record.iter_mut().zip(source).enumerate() {
            if byte >= OWN_HEAD && byte != FLAGS_AT && byte != DIVISION_AT {
                *to = *from;
            }
        }
    }
}

impl TeamPools {
    /// Team file `file`'s records as a career loads it (upstream `TeamPool_ApplyToFile`, its
    /// game a career's): of `country`'s own file or its second (`second`, the country's), each
    /// slot whose identity is not its own its identity's record but its own bytes, read from
    /// `sources` ([`Identities::load`]; none read when every slot of the file has its own, or
    /// a source is missing). Nothing without a pool of `pools` serving the country, or room
    /// for its state; its state made (the queue the pool's first order) if new, as upstream's.
    pub fn apply_to_file(
        &mut self,
        pools: &[TeamPool],
        file: u8,
        (country, second): (u8, Option<u8>),
        records: &mut [[u8; RECORD_LEN]],
        sources: &impl PoolSources,
    ) {
        let Some(pool) = pools.iter().find(|pool| pool.country == country) else {
            return;
        };
        let Some(index) = self.start(pool) else {
            return;
        };
        let slots = usize::from(SECOND_FILE_SLOTS);
        let first = if file == country { 0 } else { slots };
        let held = records.len().min(slots);
        let identities = &self.states[index].map[first..first + held];
        if identities.iter().all(Option::is_none) {
            return;
        }
        let Some(loaded) = Identities::load(pool, second, sources) else {
            return;
        };
        for (record, identity) in records.iter_mut().zip(identities) {
            if let Some(identity) = *identity {
                loaded.copy(record, identity);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Italy's file.
    const ITALY: u8 = 20;

    /// Italy's second file.
    const ITALY_TWO: u8 = 197;

    /// Italy's pool's roster.
    const ROSTER: &str = "ITALY_POOL.json";

    /// The first file number the test world has none of.
    const NO_FILES_FROM: u8 = 200;

    /// A world's files of `clubs` records each (none from [`NO_FILES_FROM`]), a record's bytes
    /// its file's number plus its place, the pool's roster's 0x80 plus its place.
    struct Sources {
        /// The clubs of each file.
        clubs: usize,
        /// The pool's roster's clubs, none without it.
        pooled: Option<usize>,
    }

    /// A record of `fill` past its head, the head and the slot's own bytes `own`.
    fn record(fill: u8, own: u8) -> [u8; RECORD_LEN] {
        let mut record = [fill; RECORD_LEN];
        record[..OWN_HEAD].fill(own);
        record[FLAGS_AT] = own;
        record[DIVISION_AT] = own;
        record
    }

    /// The record of place `place` of a file of `number` (its fill the number plus the place's
    /// low byte).
    fn filed(number: u8, place: usize) -> [u8; RECORD_LEN] {
        let place = place.to_le_bytes()[0];
        record(number.wrapping_add(place), 0xC0)
    }

    impl PoolSources for Sources {
        fn file(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            (number < NO_FILES_FROM)
                .then(|| (0..self.clubs).map(|place| filed(number, place)).collect())
        }

        fn roster(&self, name: &str) -> Option<Vec<[u8; RECORD_LEN]>> {
            let clubs = self.pooled.filter(|_| name == ROSTER)?;
            Some((0..clubs).map(|place| filed(0x80, place)).collect())
        }
    }

    /// Italy's pool of `clubs` clubs.
    fn pool(clubs: u8) -> TeamPool {
        TeamPool {
            country: ITALY,
            file: 194,
            roster: ROSTER.to_owned(),
            areas: (0..clubs).map(|_| [0, 0]).collect(),
        }
    }

    /// The identity of the pool's club `club`.
    fn club(club: u16) -> u16 {
        u16::try_from(POOL_SLOTS).expect("512") + club
    }

    /// A loaded file's `count` records.
    fn loaded(count: usize) -> Vec<[u8; RECORD_LEN]> {
        (0..count).map(|_| record(0x11, 0x0A)).collect()
    }

    #[test]
    fn a_slot_of_another_identity_takes_its_record_but_its_own_bytes() {
        let sources = Sources {
            clubs: 4,
            pooled: Some(3),
        };
        let identities =
            Identities::load(&pool(3), Some(ITALY_TWO), &sources).expect("every source");
        let mut slot = record(0x11, 0x0A);
        identities.copy(&mut slot, club(2));
        assert_eq!(slot, record(0x82, 0x0A), "the pool's club 2");
        identities.copy(&mut slot, 3);
        assert_eq!(slot, record(ITALY + 3, 0x0A), "the country's slot 3");
        identities.copy(&mut slot, SECOND_FILE_SLOTS + 1);
        assert_eq!(
            slot,
            record(ITALY_TWO + 1, 0x0A),
            "the second file's slot 1"
        );
        let before = slot;
        for missing in [4, SECOND_FILE_SLOTS + 4, club(3)] {
            identities.copy(&mut slot, missing);
            assert_eq!(slot, before, "{missing}: not held");
        }
        let alone = Identities::load(&pool(3), None, &sources).expect("its sources");
        alone.copy(&mut slot, SECOND_FILE_SLOTS);
        assert_eq!(slot, before, "no second file");
    }

    #[test]
    fn identities_hold_a_file_s_first_256_a_second_s_16_and_a_pool_s_64() {
        let sources = Sources {
            clubs: 300,
            pooled: Some(70),
        };
        let identities =
            Identities::load(&pool(3), Some(ITALY_TWO), &sources).expect("every source");
        let mut slot = record(0x11, 0x0A);
        identities.copy(&mut slot, SECOND_FILE_SLOTS - 1);
        assert_eq!(slot, record(ITALY.wrapping_add(255), 0x0A));
        identities.copy(&mut slot, SECOND_FILE_SLOTS + 15);
        assert_eq!(slot, record(ITALY_TWO + 15, 0x0A));
        identities.copy(&mut slot, club(63));
        assert_eq!(slot, record(0x80 + 63, 0x0A));
        let before = slot;
        for missing in [SECOND_FILE_SLOTS + 16, club(64)] {
            identities.copy(&mut slot, missing);
            assert_eq!(slot, before, "{missing}: not held");
        }
    }

    #[test]
    fn identities_need_every_source_of_some_records() {
        let some = Sources {
            clubs: 2,
            pooled: Some(2),
        };
        assert!(Identities::load(&pool(2), Some(ITALY_TWO), &some).is_some());
        assert_eq!(
            Identities::load(&pool(2), Some(201), &some),
            None,
            "no second"
        );
        let mut other = pool(2);
        other.roster = "OTHER.json".to_owned();
        assert_eq!(Identities::load(&other, None, &some), None, "no roster");
        other.country = 210;
        other.roster = ROSTER.to_owned();
        assert_eq!(Identities::load(&other, None, &some), None, "no file");
        let empty = Sources {
            clubs: 0,
            pooled: Some(2),
        };
        assert_eq!(
            Identities::load(&pool(2), None, &empty),
            None,
            "a file of none"
        );
        let unpooled = Sources {
            clubs: 2,
            pooled: Some(0),
        };
        assert_eq!(
            Identities::load(&pool(2), None, &unpooled),
            None,
            "a pool of none"
        );
    }

    #[test]
    fn a_loaded_file_s_swapped_slots_take_their_identities() {
        let pools = [pool(3)];
        let sources = Sources {
            clubs: 4,
            pooled: Some(3),
        };
        let mut state = TeamPools::new();
        let mut records = loaded(4);
        state.apply_to_file(&pools, 21, (21, None), &mut records, &sources);
        assert!(state.states().is_empty(), "no pool: no state");
        state.apply_to_file(&pools, ITALY, (ITALY, None), &mut records, &sources);
        assert_eq!(records, loaded(4), "every slot its own");
        assert_eq!(
            state.state(ITALY).map(|italy| italy.queue.len()),
            Some(3),
            "its state made"
        );
        state.swap(&pools, ITALY, 1);
        state.swaps_done(&pools);
        state.assign(&pools, ITALY, 3, 0);
        state.swaps_done(&pools);
        state.apply_to_file(&pools, ITALY, (ITALY, None), &mut records, &sources);
        let mut expected = loaded(4);
        expected[1] = record(0x80, 0x0A);
        expected[3] = record(ITALY, 0x0A);
        assert_eq!(records, expected);
        // Its second file's slots are past 256: none swapped there.
        let mut second = loaded(2);
        state.apply_to_file(
            &pools,
            ITALY_TWO,
            (ITALY, Some(ITALY_TWO)),
            &mut second,
            &sources,
        );
        assert_eq!(second, loaded(2));
        state.assign(&pools, ITALY, SECOND_FILE_SLOTS + 1, club(2));
        state.swaps_done(&pools);
        state.apply_to_file(
            &pools,
            ITALY_TWO,
            (ITALY, Some(ITALY_TWO)),
            &mut second,
            &sources,
        );
        assert_eq!(second[1], record(0x82, 0x0A));
        assert_eq!(second[0], loaded(1)[0]);
    }

    #[test]
    fn a_file_s_slots_past_256_and_a_missing_source_leave_it() {
        let pools = [pool(3)];
        let mut state = TeamPools::new();
        state.assign(&pools, ITALY, SECOND_FILE_SLOTS, club(0));
        state.swaps_done(&pools);
        let sources = Sources {
            clubs: 4,
            pooled: Some(3),
        };
        // A file of 257 records: its slot 256 is past a file's slots.
        let mut records = loaded(257);
        state.apply_to_file(&pools, ITALY, (ITALY, None), &mut records, &sources);
        assert_eq!(records, loaded(257));
        state.assign(&pools, ITALY, 0, club(0));
        state.swaps_done(&pools);
        let unpooled = Sources {
            clubs: 4,
            pooled: None,
        };
        state.apply_to_file(&pools, ITALY, (ITALY, None), &mut records, &unpooled);
        assert_eq!(records, loaded(257), "no roster: none read");
    }
}
