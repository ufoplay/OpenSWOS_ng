//! A world's off-file pools at the season end (upstream src/team_pool.c, docs/PLAN.md M5 #9b5c):
//! a full team file's slot relegated out of its lowest division keeps its place and takes the
//! identity of the next club of a queue below the league, the club going down joining the
//! queue's end (`TeamPool_Swap`, `TeamPool_SwapsDone`); a state pool assigns an identity of its
//! own (`TeamPool_Assign`); a swapped slot plays at a level of groups in its new identity's
//! area (`TeamPool_Area`). The identities' records are copied into the team files a career
//! loads (`TeamPool_ApplyToFile`, [`TeamPools::apply_to_file`]) and, at the swaps' end, which
//! names the slots, into the career's records of them (the refresh, [`Identities::copy`]).

use openswos_common::Shared;
use openswos_world_rules_resource::{GroupLeague, TeamPool};

mod identities;
pub use identities::{Identities, PoolSources};

/// The pooled countries a career keeps (`TEAM_POOL_FILES`).
pub const POOL_COUNTRIES: usize = 8;

/// A pool's queue at most (`TEAM_POOL_QUEUE`).
pub const POOL_QUEUE: usize = 64;

/// A country's slots: its two team files' (`TEAM_POOL_SLOTS`, `WORLD_SLOTS`). A pool club's
/// identity is this past its index.
pub const POOL_SLOTS: usize = 512;

/// The levels of groups a slot carries an area for.
const AREA_LEVELS: usize = 2;

/// A pooled country's identities (`TeamPoolState`): each slot's identity (none its own), the
/// queue of identities waiting below the league.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolState {
    /// The country.
    pub country: u8,
    /// The queue, its first next.
    pub queue: Vec<u16>,
    /// Each slot's identity, none its own (`POOL_SLOTS` of them).
    pub map: Vec<Option<u16>>,
}

/// This season end's swaps of one country (`s_cur`, `s_taken`, `s_out`, `s_outs`, `s_swapped`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Swaps {
    /// The country's state's index.
    index: usize,
    /// The identities taken from the queue.
    taken: usize,
    /// The identities that went down, in order; none for a state pool's assignments (its queue
    /// its own).
    outs: Option<Vec<u16>>,
    /// The slots swapped.
    swapped: Vec<u16>,
}

/// The slots of a country whose records the career refreshes after its swaps (each its new
/// identity's, from the slot's or the pool's record), and the loaded team file read again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refresh {
    /// The country.
    pub country: u8,
    /// Its slots swapped.
    pub slots: Vec<u16>,
}

/// A career's pools (`g_teamPool`: a state a pooled country, made as its first swap comes) and
/// this season end's swaps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TeamPools {
    /// The states, in their order (`POOL_COUNTRIES` at most).
    states: Shared<Vec<PoolState>>,
    /// This season end's swaps, while a country's are under way.
    swaps: Option<Swaps>,
}

impl TeamPools {
    /// A new career's: no state (upstream `TeamPool_Reset`).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A career's pools of `states`, in their order (as a save holds them), no swaps under way;
    /// none for more than [`POOL_COUNTRIES`], a country's again, a queue past [`POOL_QUEUE`] or
    /// a map not of [`POOL_SLOTS`].
    #[must_use]
    pub fn from_states(states: Vec<PoolState>) -> Option<Self> {
        let valid = states.len() <= POOL_COUNTRIES
            && states.iter().enumerate().all(|(index, state)| {
                state.queue.len() <= POOL_QUEUE
                    && state.map.len() == POOL_SLOTS
                    && states[..index]
                        .iter()
                        .all(|earlier| earlier.country != state.country)
            });
        valid.then_some(Self {
            states: states.into(),
            swaps: None,
        })
    }

    /// The states, in their order (saved with the career).
    #[must_use]
    pub fn states(&self) -> &[PoolState] {
        &self.states
    }

    /// The state of `country`'s pool, none before its first swap (upstream `TeamPool_State`).
    #[must_use]
    pub fn state(&self, country: u8) -> Option<&PoolState> {
        self.states.iter().find(|state| state.country == country)
    }

    /// The index of `pool`'s country's state, made (its queue the pool's first order) if new;
    /// none when the career keeps no more (upstream `start`).
    fn start(&mut self, pool: &TeamPool) -> Option<usize> {
        if let Some(index) = self
            .states
            .iter()
            .position(|state| state.country == pool.country)
        {
            return Some(index);
        }
        if self.states.len() >= POOL_COUNTRIES {
            return None;
        }
        let queued = pool.areas.len().min(POOL_QUEUE);
        self.states.push(PoolState {
            country: pool.country,
            queue: (0..queued)
                .map(|club| u16::try_from(POOL_SLOTS + club).expect("a pool's identity"))
                .collect(),
            map: vec![None; POOL_SLOTS],
        });
        Some(self.states.len() - 1)
    }

    /// The swaps of the state `index`, the earlier country's done first.
    fn swaps_of(&mut self, index: usize, pools: &[TeamPool]) -> (&mut Swaps, Option<Refresh>) {
        let mut refresh = None;
        if self
            .swaps
            .as_ref()
            .is_some_and(|swaps| swaps.index != index)
        {
            refresh = self.swaps_done(pools);
        }
        let swaps = self.swaps.get_or_insert(Swaps {
            index,
            taken: 0,
            outs: Some(Vec::new()),
            swapped: Vec::new(),
        });
        (swaps, refresh)
    }

    /// `country`'s slot `slot`, relegated out of its lowest division, takes the queue's next
    /// identity, the identity it had joining the queue at the swaps' end (upstream
    /// `TeamPool_Swap`): the identity taken (a slot's own below [`POOL_SLOTS`], else the pool's
    /// club past it), none without a pool of `pools` serving the country, room for its state,
    /// or a queue's next; and the earlier country's refresh when its swaps were under way.
    ///
    /// # Panics
    ///
    /// When `slot` is past the [`POOL_SLOTS`].
    pub fn swap(
        &mut self,
        pools: &[TeamPool],
        country: u8,
        slot: u16,
    ) -> (Option<u16>, Option<Refresh>) {
        let Some(pool) = pools.iter().find(|pool| pool.country == country) else {
            return (None, None);
        };
        let Some(index) = self.start(pool) else {
            return (None, None);
        };
        let (swaps, refresh) = self.swaps_of(index, pools);
        let (taken, outs) = (swaps.taken, swaps.outs.as_ref().map_or(0, Vec::len));
        let state = &mut self.states[index];
        if taken >= state.queue.len() || outs >= POOL_QUEUE {
            return (None, refresh);
        }
        let at = usize::from(slot);
        let was = state.map[at].unwrap_or(slot);
        let identity = state.queue[taken];
        state.map[at] = (identity != slot).then_some(identity);
        let swaps = self.swaps.as_mut().expect("under way");
        swaps.taken += 1;
        match &mut swaps.outs {
            Some(outs) => outs.push(was),
            // Faithful to the original: after an assignment its count is -1, so the identity
            // going down is written before its outs (`s_out[-1]`) and never joins the queue.
            None => swaps.outs = Some(Vec::new()),
        }
        swaps.swapped.push(slot);
        (Some(identity), refresh)
    }

    /// `country`'s slot `slot` takes `identity` (a state pool's swap, its queue its own:
    /// upstream `TeamPool_Assign`); nothing without a pool of `pools` serving the country, or
    /// room for its state. The earlier country's refresh when its swaps were under way.
    ///
    /// # Panics
    ///
    /// When `slot` is past the [`POOL_SLOTS`].
    pub fn assign(
        &mut self,
        pools: &[TeamPool],
        country: u8,
        slot: u16,
        identity: u16,
    ) -> Option<Refresh> {
        let pool = pools.iter().find(|pool| pool.country == country)?;
        let index = self.start(pool)?;
        let (swaps, refresh) = self.swaps_of(index, pools);
        swaps.swapped.push(slot);
        // Faithful to the original: an assignment marks the swaps its own, unless some went down.
        if swaps.outs.as_ref().is_some_and(Vec::is_empty) {
            swaps.outs = None;
        }
        self.states[index].map[usize::from(slot)] = (identity != slot).then_some(identity);
        refresh
    }

    /// The swaps under way done (upstream `TeamPool_SwapsDone`): the queue without the
    /// identities taken, those that went down at its end (its length kept; a state pool's
    /// assignments leave it); the slots swapped, for the career to refresh. None when none were
    /// under way, or nothing was swapped.
    pub fn swaps_done(&mut self, pools: &[TeamPool]) -> Option<Refresh> {
        let swaps = self.swaps.take()?;
        let state = &mut self.states[swaps.index];
        pools.iter().find(|pool| pool.country == state.country)?;
        let swapped = swaps.taken > 0 || swaps.outs.as_ref().is_none_or(|outs| !outs.is_empty());
        if !swapped {
            return None;
        }
        if let Some(outs) = &swaps.outs {
            let length = state.queue.len();
            let mut queue: Vec<u16> = state.queue[swaps.taken..].to_vec();
            queue.extend(outs.iter().take(length.saturating_sub(queue.len())));
            state.queue = queue;
        }
        Some(Refresh {
            country: state.country,
            slots: swaps.swapped,
        })
    }

    /// The area byte of `country`'s slot `slot` at level of groups `level` (0 or 1), by its
    /// identity (upstream `TeamPool_Area`): a pool club's its area in `pools`; another slot's
    /// own its area in `groups` (the country's league); `own` (the slot's) when it has its own
    /// identity, or none is found.
    #[must_use]
    pub fn area(
        &self,
        pools: &[TeamPool],
        groups: Option<&GroupLeague>,
        country: u8,
        slot: u16,
        level: usize,
        own: u8,
    ) -> u8 {
        let identity = self
            .state(country)
            .and_then(|state| state.map.get(usize::from(slot)).copied().flatten());
        let pool = pools.iter().find(|pool| pool.country == country);
        let (Some(identity), Some(pool)) = (identity, pool) else {
            return own;
        };
        if level >= AREA_LEVELS {
            return own;
        }
        match usize::from(identity).checked_sub(POOL_SLOTS) {
            Some(club) => pool.areas.get(club).map_or(own, |areas| areas[level]),
            None => groups
                .and_then(|league| league.clubs.iter().find(|club| club.slot == identity))
                .map_or(own, |club| club.areas[level]),
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{GroupClub, GroupLevel};

    use super::*;

    /// Country 20's pool of `clubs` clubs, club `k` its area `0x10 + k` at level 0.
    fn pool(country: u8, clubs: u8) -> TeamPool {
        TeamPool {
            country,
            file: 194,
            roster: "ITALY_POOL.json".to_owned(),
            areas: (0..clubs).map(|club| [0x10 + club, 0xFF]).collect(),
        }
    }

    /// The identity of the pool's club `club`.
    fn club(club: u16) -> u16 {
        u16::try_from(POOL_SLOTS).expect("512") + club
    }

    #[test]
    fn a_slot_takes_the_queue_s_next_and_its_own_identity_joins_the_queue_s_end() {
        let pools = [pool(20, 3)];
        let mut state = TeamPools::new();
        assert_eq!(state.swap(&pools, 21, 5), (None, None), "no pool");
        assert_eq!(state.swap(&pools, 20, 5), (Some(club(0)), None));
        assert_eq!(state.swap(&pools, 20, 9), (Some(club(1)), None));
        let italy = state.state(20).expect("started");
        assert_eq!((italy.map[5], italy.map[9]), (Some(club(0)), Some(club(1))));
        assert_eq!(
            state.swaps_done(&pools),
            Some(Refresh {
                country: 20,
                slots: vec![5, 9],
            })
        );
        assert_eq!(state.state(20).expect("kept").queue, [club(2), 5, 9]);
        // Next season: slot 5 (the pool's club 0) goes down: club 0 joins the queue's end.
        assert_eq!(state.swap(&pools, 20, 5), (Some(club(2)), None));
        state.swaps_done(&pools);
        let italy = state.state(20).expect("kept");
        assert_eq!(italy.queue, [5, 9, club(0)]);
        // Slot 9 takes slot 5's own identity, slot 2 slot 9's; club 1 and slot 2's own go down.
        assert_eq!(state.swap(&pools, 20, 9), (Some(5), None));
        assert_eq!(state.swap(&pools, 20, 2), (Some(9), None));
        assert_eq!(state.state(20).expect("kept").map[2], Some(9));
        state.swaps_done(&pools);
        assert_eq!(state.state(20).expect("kept").queue, [club(0), club(1), 2]);
        assert_eq!(state.swap(&pools, 20, 9), (Some(club(0)), None));
        assert_eq!(state.swap(&pools, 20, 3), (Some(club(1)), None));
        // Slot 4 takes slot 2's own identity.
        assert_eq!(state.swap(&pools, 20, 4), (Some(2), None));
        assert_eq!(
            state.swap(&pools, 20, 6),
            (None, None),
            "the queue's three taken"
        );
    }

    #[test]
    fn a_slot_taking_its_own_identity_back_has_its_own() {
        let pools = [pool(20, 1)];
        let mut state = TeamPools::new();
        assert_eq!(state.swap(&pools, 20, 5).0, Some(club(0)));
        state.swaps_done(&pools);
        // Next season slot 5 goes down again: the queue's next is its own identity.
        assert_eq!(state.swap(&pools, 20, 5).0, Some(5));
        state.swaps_done(&pools);
        let italy = state.state(20).expect("kept");
        assert_eq!(italy.map[5], None, "its own");
        assert_eq!(italy.queue, [club(0)]);
    }

    #[test]
    fn an_assignment_after_swaps_keeps_their_identities_going_down() {
        let pools = [pool(20, 2)];
        let mut state = TeamPools::new();
        state.swap(&pools, 20, 5);
        state.assign(&pools, 20, 9, club(1));
        state.swaps_done(&pools);
        assert_eq!(state.state(20).expect("kept").queue, [club(1), 5]);
    }

    #[test]
    fn another_country_s_swap_ends_the_first_s() {
        let pools = [pool(20, 2), pool(46, 2)];
        let mut state = TeamPools::new();
        assert_eq!(state.swap(&pools, 20, 1), (Some(club(0)), None));
        assert_eq!(
            state.swap(&pools, 46, 7),
            (
                Some(club(0)),
                Some(Refresh {
                    country: 20,
                    slots: vec![1],
                })
            )
        );
        assert_eq!(state.states().len(), 2);
        assert_eq!(
            state.swaps_done(&pools).map(|refresh| refresh.country),
            Some(46)
        );
        assert_eq!(state.swaps_done(&pools), None, "none under way");
    }

    #[test]
    fn a_career_keeps_eight_pooled_countries_and_a_queue_of_64() {
        let pools: Vec<TeamPool> = (0..9).map(|country| pool(country, 70)).collect();
        let mut state = TeamPools::new();
        for country in 0..8 {
            assert!(state.swap(&pools, country, 1).0.is_some());
        }
        assert_eq!(state.swap(&pools, 8, 1).0, None, "no room");
        state.swaps_done(&pools);
        // 64 of the pool's 70; one taken, its slot's own appended: still 64.
        let queue = &state.state(7).expect("started").queue;
        assert_eq!((queue.len(), queue[0], queue[63]), (64, club(1), 1));
    }

    #[test]
    fn an_assignment_leaves_the_queue_and_a_swap_after_it_loses_its_identity() {
        let pools = [pool(46, 2)];
        let mut state = TeamPools::new();
        assert_eq!(state.assign(&pools, 47, 3, 9), None, "no pool");
        assert_eq!(state.assign(&pools, 46, 3, club(1)), None);
        assert_eq!(state.assign(&pools, 46, 4, 4), None, "its own: none");
        assert_eq!(state.state(46).expect("started").map[4], None);
        assert_eq!(state.swap(&pools, 46, 8), (Some(club(0)), None));
        assert_eq!(
            state.swaps_done(&pools).map(|refresh| refresh.slots),
            Some(vec![3, 4, 8])
        );
        // The swap's identity (slot 8's own) lost: the queue only drops what was taken.
        assert_eq!(state.state(46).expect("kept").queue, [club(1)]);
        // Assignments alone: the queue untouched.
        let mut alone = TeamPools::new();
        alone.assign(&pools, 46, 3, club(1));
        assert!(alone.swaps_done(&pools).is_some());
        assert_eq!(alone.state(46).expect("kept").queue, [club(0), club(1)]);
    }

    #[test]
    fn pools_are_made_of_valid_states_alone() {
        let state = |country| PoolState {
            country,
            queue: vec![club(0)],
            map: vec![None; POOL_SLOTS],
        };
        let made = TeamPools::from_states(vec![state(20), state(46)]).expect("valid states");
        assert_eq!(made.states(), [state(20), state(46)]);
        assert_eq!(TeamPools::from_states(Vec::new()), Some(TeamPools::new()));
        let many = (0..=8).map(state).collect();
        assert_eq!(TeamPools::from_states(many), None, "nine");
        assert_eq!(TeamPools::from_states(vec![state(20), state(20)]), None);
        let mut long = state(20);
        long.queue = vec![0; POOL_QUEUE + 1];
        assert_eq!(TeamPools::from_states(vec![long]), None, "a queue past 64");
        let mut short = state(20);
        short.map.pop();
        assert_eq!(TeamPools::from_states(vec![short]), None, "a map of 511");
    }

    #[test]
    fn a_swapped_slot_s_area_is_its_identity_s() {
        let pools = [pool(20, 2)];
        let groups = GroupLeague {
            country: 20,
            levels: vec![GroupLevel {
                first: 0,
                sizes: vec![4],
                name: None,
            }],
            clubs: vec![GroupClub {
                slot: 7,
                division: 1,
                areas: [0x33, 0x44],
            }],
        };
        let mut state = TeamPools::new();
        let area = |state: &TeamPools, slot, level| {
            state.area(&pools, Some(&groups), 20, slot, level, 0xEE)
        };
        assert_eq!(area(&state, 5, 0), 0xEE, "no state: its own");
        state.swap(&pools, 20, 5);
        state.swap(&pools, 20, 6);
        state.swaps_done(&pools);
        assert_eq!((area(&state, 5, 0), area(&state, 6, 0)), (0x10, 0x11));
        assert_eq!(area(&state, 5, 1), 0xFF);
        assert_eq!(area(&state, 5, 2), 0xEE, "a third level: its own");
        assert_eq!(area(&state, 9, 0), 0xEE, "its own identity");
        // Another slot's own identity: that slot's area in the league's groups.
        state.swap(&pools, 20, 8);
        state.swap(&pools, 20, 9);
        state.swaps_done(&pools);
        state.assign(&pools, 20, 9, 7);
        assert_eq!(area(&state, 9, 1), 0x44);
        state.assign(&pools, 20, 9, 3);
        assert_eq!(area(&state, 9, 0), 0xEE, "a slot of no groups: its own");
        assert_eq!(state.area(&pools, None, 20, 9, 0, 0xEE), 0xEE);
        assert_eq!(
            state.area(&[], Some(&groups), 20, 5, 0, 0xEE),
            0xEE,
            "no pool"
        );
    }
}
