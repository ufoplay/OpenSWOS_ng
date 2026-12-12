//! Leagues with parallel groups at the season end (upstream src/league_groups.c, ported from
//! the SWOS 96/97 Mod's tools/gplay.c `pg_one`, `pg_level`: MIT, Copyright (c) 2026 Davide
//! Lorigliola, `LICENSE-MIT` beside the rules library; docs/PLAN.md M5 #9b5c). The game has
//! moved every club one division up or down its chain; each move becomes one level's, placed
//! by the rules library ([`parallel_groups`], `sr_pg_season`): the world's tables, a swapped
//! pool slot's area its new identity's, the slots entering from below the chain, the new
//! offsets back.

use openswos_world_rules_resource::{GroupLeague, TeamPool};
use thiserror::Error;

use super::rules_library::{
    GROUP_LEVELS, GROUPS, GroupClub, GroupLevel, GroupMoves, PARALLEL, RulesError, parallel_groups,
};
use super::team_pool::{POOL_SLOTS, TeamPools};

/// The slots a season end lets enter from below (`s_enter[64]`).
pub(crate) const ENTERING: usize = 64;

/// No area at a level (`LEAGUE_GROUPS_NO_AREA`).
const NO_AREA: u8 = 0xFF;

/// The levels of groups a slot carries an area for.
const AREA_LEVELS: usize = 2;

/// This season end's slots entering the lowest level from below the chain, by global number
/// (`s_enter`, `LeagueGroups_Enter`): kept until [`apply`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entering(Vec<u16>);

impl Entering {
    /// None yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The slot of global number `global` enters from below (upstream `LeagueGroups_Enter`),
    /// while there is room.
    pub fn enter(&mut self, global: u16) {
        if self.0.len() < ENTERING {
            self.0.push(global);
        }
    }

    /// The slots entering, by global number, in their order.
    #[must_use]
    pub fn slots(&self) -> &[u16] {
        &self.0
    }

    /// Whether the slot of global number `global` enters.
    fn has(&self, global: u16) -> bool {
        self.0.contains(&global)
    }
}

/// Why a season end's groups cannot be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GroupsError {
    /// A club's global number past the season's tables (upstream reads past them).
    #[error("global number {0} is past the season's tables")]
    GlobalPastTables(u16),
}

/// Every league with groups of `leagues` at the season end (upstream `LeagueGroups_Apply`): its
/// clubs' moves from `table` (the season's offsets, by global number) to `scratch` (the game's
/// new ones) made levels' in `scratch`, a club's global number its country's first (`bases`,
/// upstream `_teamsCountryNumbers`) plus its slot, a swapped slot placed by its identity's area
/// (`pools`, `state`), `entering`'s slots from below; `entering` cleared. A league the rules
/// library refuses keeps the game's moves (its refusal returned).
///
/// # Errors
///
/// [`GroupsError`] when a club's global number is past the tables.
pub fn apply(
    leagues: &[GroupLeague],
    bases: &impl Fn(u8) -> u16,
    (pools, state): (&[TeamPool], &TeamPools),
    entering: &mut Entering,
    table: &[i8],
    scratch: &mut [i8],
) -> Result<Vec<(u8, RulesError)>, GroupsError> {
    let mut refused = Vec::new();
    for league in leagues {
        if let Err(error) = apply_one(league, bases, (pools, state), entering, table, scratch)? {
            refused.push((league.country, error));
        }
    }
    *entering = Entering::new();
    Ok(refused)
}

/// One league's season end (upstream `apply_one`): nothing for a league past the levels or
/// slots the rules library takes.
fn apply_one(
    league: &GroupLeague,
    bases: &impl Fn(u8) -> u16,
    (pools, state): (&[TeamPool], &TeamPools),
    entering: &Entering,
    table: &[i8],
    scratch: &mut [i8],
) -> Result<Result<(), RulesError>, GroupsError> {
    if league.levels.len() > GROUP_LEVELS || league.clubs.len() > POOL_SLOTS {
        return Ok(Ok(()));
    }
    let levels: Vec<GroupLevel> = league
        .levels
        .iter()
        .map(|level| {
            let mut size = [0; GROUPS];
            for (to, &from) in size.iter_mut().zip(&level.sizes) {
                *to = from;
            }
            GroupLevel {
                first: level.first,
                groups: u8::try_from(level.sizes.len()).expect("9 groups"),
                size,
            }
        })
        .collect();
    // Faithful to the original: the country's base plus the slot, a word.
    let base = bases(league.country);
    let global = |slot: u16| base.wrapping_add(slot);
    let figures = |global: u16, of: &[i8]| {
        of.get(usize::from(global))
            .copied()
            .ok_or(GroupsError::GlobalPastTables(global))
    };
    let mut clubs = Vec::with_capacity(league.clubs.len());
    let (mut old, mut new, mut enter) = (Vec::new(), Vec::new(), Vec::new());
    let groups = Some(league);
    for club in &league.clubs {
        let mut area = [NO_AREA; PARALLEL];
        for (level, to) in area.iter_mut().enumerate().take(AREA_LEVELS) {
            *to = state.area(
                pools,
                groups,
                league.country,
                club.slot,
                level,
                club.areas[level],
            );
        }
        clubs.push(GroupClub {
            base: club.division,
            area,
        });
        let global = global(club.slot);
        old.push(figures(global, table)?);
        new.push(figures(global, scratch)?);
        enter.push(u8::from(entering.has(global)));
    }
    let placed = parallel_groups(
        &levels,
        &clubs,
        GroupMoves {
            old: &old,
            new: &mut new,
            entering: Some(&enter),
        },
    );
    if placed.is_ok() {
        for (club, &offset) in league.clubs.iter().zip(&new) {
            scratch[usize::from(global(club.slot))] = offset;
        }
    }
    Ok(placed)
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{GroupClub as DataClub, GroupLevel as DataLevel};

    use super::*;

    /// The country of the leagues here.
    const COUNTRY: u8 = 3;

    /// Its first global number.
    const BASE: u16 = 100;

    /// The global numbers the tables hold.
    const GLOBALS: usize = 200;

    /// Every country's first global number: [`BASE`] for [`COUNTRY`].
    fn bases(country: u8) -> u16 {
        if country == COUNTRY { BASE } else { 0 }
    }

    /// A level of `groups` groups of `size` clubs from division `first`.
    fn level(first: u8, groups: usize, size: u8) -> DataLevel {
        DataLevel {
            first,
            sizes: vec![size; groups],
            name: None,
        }
    }

    /// The league of [`COUNTRY`]: a single division of 4 over two groups of 2, its clubs slot
    /// `n` of `areas[n]` (division 0).
    fn league(areas: &[u8]) -> GroupLeague {
        GroupLeague {
            country: COUNTRY,
            levels: vec![level(0, 1, 4), level(1, 2, 2)],
            clubs: areas
                .iter()
                .enumerate()
                .map(|(slot, &area)| DataClub {
                    slot: u16::try_from(slot).expect("a few"),
                    division: 0,
                    areas: [area, NO_AREA],
                })
                .collect(),
        }
    }

    /// The tables of `offsets` from [`BASE`] on, 0 elsewhere.
    fn tables(offsets: &[i8]) -> Vec<i8> {
        let mut table = vec![0; GLOBALS];
        let at = usize::from(BASE);
        table[at..at + offsets.len()].copy_from_slice(offsets);
        table
    }

    /// The offsets from [`BASE`] of `table`'s `count`.
    fn from_base(table: &[i8], count: usize) -> &[i8] {
        let at = usize::from(BASE);
        &table[at..at + count]
    }

    #[test]
    fn a_slot_enters_once_up_to_64() {
        let mut entering = Entering::new();
        for global in 0..u16::try_from(ENTERING + 1).expect("65") {
            entering.enter(global);
        }
        assert_eq!(entering.slots().len(), ENTERING);
        assert_eq!(entering.slots()[ENTERING - 1], 63);
        assert!(entering.has(5));
        assert!(!entering.has(64));
    }

    #[test]
    fn a_league_s_moves_become_its_levels_by_its_clubs_choices() {
        // Clubs 0 and 1 stay in group 0; club 2 comes down choosing group 0 then 1; club 3
        // only group 0: both to group 1 (division 2).
        let leagues = [league(&[0x00, 0x00, 0x20, 0xF0])];
        let table = tables(&[1, 1, 0, 0]);
        let mut scratch = tables(&[1, 1, 1, 1]);
        scratch[0] = 7;
        let mut entering = Entering::new();
        let refused = apply(
            &leagues,
            &bases,
            (&[], &TeamPools::new()),
            &mut entering,
            &table,
            &mut scratch,
        );
        assert_eq!(refused, Ok(Vec::new()));
        assert_eq!(from_base(&scratch, 4), [1, 1, 2, 2]);
        assert_eq!(scratch[0], 7, "another country's kept");
    }

    #[test]
    fn a_slot_entering_takes_the_lowest_level_and_entering_is_cleared() {
        let leagues = [league(&[0x01])];
        let table = tables(&[3]);
        let mut scratch = tables(&[5]);
        let mut entering = Entering::new();
        entering.enter(BASE);
        apply(
            &leagues,
            &bases,
            (&[], &TeamPools::new()),
            &mut entering,
            &table,
            &mut scratch,
        )
        .expect("within the tables");
        assert_eq!(from_base(&scratch, 1), [2], "its first choice, group 1");
        assert!(entering.slots().is_empty());
    }

    #[test]
    fn a_swapped_slot_is_placed_by_its_identity_s_area() {
        // Slot 1 comes down choosing only group 0, where there is room; swapped, it takes the
        // pool's club 0, whose only choice is group 1.
        let pools = [TeamPool {
            country: COUNTRY,
            file: 194,
            roster: "POOL.json".to_owned(),
            areas: vec![[0xF1, NO_AREA]],
        }];
        let leagues = [league(&[0x00, 0xF0])];
        let table = tables(&[1, 0]);
        let mut swapped = TeamPools::new();
        assert!(swapped.swap(&pools, COUNTRY, 1).0.is_some());
        for (state, expected) in [(TeamPools::new(), [1, 1]), (swapped, [1, 2])] {
            let mut scratch = tables(&[1, 1]);
            apply(
                &leagues,
                &bases,
                (&pools, &state),
                &mut Entering::new(),
                &table,
                &mut scratch,
            )
            .expect("within the tables");
            assert_eq!(from_base(&scratch, 2), expected);
        }
    }

    #[test]
    fn a_refused_league_keeps_the_game_s_moves_and_is_named() {
        let mut too_wide = league(&[0x00]);
        too_wide.levels[1] = level(1, GROUPS + 1, 1);
        let table = tables(&[0]);
        let mut scratch = tables(&[1]);
        let refused = apply(
            &[too_wide],
            &bases,
            (&[], &TeamPools::new()),
            &mut Entering::new(),
            &table,
            &mut scratch,
        );
        assert_eq!(refused, Ok(vec![(COUNTRY, RulesError::GroupsPastLimits)]));
        assert_eq!(from_base(&scratch, 1), [1]);
        // Refused past a club already placed: club 0, up from group 1 to the single division
        // above (the game's one division up is group 0), then club 1 above the chain.
        let mut above = league(&[0x00, 0x00]);
        above.levels = vec![level(1, 1, 4), level(2, 2, 2)];
        let table = tables(&[3, 0]);
        let mut scratch = tables(&[2, 0]);
        let refused = apply(
            &[above],
            &bases,
            (&[], &TeamPools::new()),
            &mut Entering::new(),
            &table,
            &mut scratch,
        );
        assert_eq!(refused, Ok(vec![(COUNTRY, RulesError::ClubAboveChain(1))]));
        assert_eq!(from_base(&scratch, 2), [2, 0]);
    }

    #[test]
    fn a_league_of_8_levels_or_512_clubs_is_applied() {
        // Seven single divisions, then two groups of 2: a club coming down from division 6
        // choosing group 1 goes to division 8.
        let mut deep = league(&[0x01]);
        deep.levels = (0..GROUP_LEVELS - 1)
            .map(|first| level(u8::try_from(first).expect("7"), 1, 4))
            .collect();
        let lowest = u8::try_from(GROUP_LEVELS - 1).expect("7");
        deep.levels.push(level(lowest, 2, 2));
        let mut table = tables(&[6]);
        let mut scratch = tables(&[7]);
        apply(
            &[deep],
            &bases,
            (&[], &TeamPools::new()),
            &mut Entering::new(),
            &table,
            &mut scratch,
        )
        .expect("within the tables");
        assert_eq!(from_base(&scratch, 1), [8]);
        // 512 clubs staying, the last coming down choosing group 1.
        let mut wide = league(&[0x00; POOL_SLOTS]);
        wide.clubs[POOL_SLOTS - 1].areas[0] = 0x01;
        table = vec![0; usize::from(BASE) + POOL_SLOTS];
        scratch = table.clone();
        scratch[usize::from(BASE) + POOL_SLOTS - 1] = 1;
        apply(
            &[wide],
            &bases,
            (&[], &TeamPools::new()),
            &mut Entering::new(),
            &table,
            &mut scratch,
        )
        .expect("within the tables");
        assert_eq!(scratch[usize::from(BASE) + POOL_SLOTS - 1], 2);
    }

    #[test]
    fn a_league_past_the_levels_or_slots_is_left_alone() {
        let mut deep = league(&[0x00]);
        deep.levels = (0..=GROUP_LEVELS)
            .map(|first| level(u8::try_from(first).expect("9"), 1, 4))
            .collect();
        let mut wide = league(&[0x00]);
        wide.clubs = vec![wide.clubs[0]; POOL_SLOTS + 1];
        for leagues in [[deep], [wide]] {
            let table = tables(&[0]);
            let mut scratch = tables(&[1]);
            let refused = apply(
                &leagues,
                &bases,
                (&[], &TeamPools::new()),
                &mut Entering::new(),
                &table,
                &mut scratch,
            );
            assert_eq!(refused, Ok(Vec::new()));
            assert_eq!(from_base(&scratch, 1), [1]);
        }
    }

    #[test]
    fn a_club_past_the_tables_cannot_be_applied() {
        // Slot 50's global number, 150, past either table cut short there.
        let mut leagues = [league(&[0x00, 0x00])];
        let slot = 50;
        leagues[0].clubs[1].slot = slot;
        let past = BASE + slot;
        let short = |mut table: Vec<i8>| {
            table.truncate(usize::from(past));
            table
        };
        for (old, mut new) in [
            (short(tables(&[0])), tables(&[0])),
            (tables(&[0]), short(tables(&[0]))),
        ] {
            assert_eq!(
                apply(
                    &leagues,
                    &bases,
                    (&[], &TeamPools::new()),
                    &mut Entering::new(),
                    &old,
                    &mut new,
                ),
                Err(GroupsError::GlobalPastTables(past))
            );
        }
    }
}
