//! src/world_cups.c: a world's national and league cups, World 2026-27's tables answering
//! (`World_Cups`, `World_LeagueGroups`: its install's, `World_Current` answering it for each call
//! alone), each cup's record its install's static one. `WorldCups_Entrants` writes a season's
//! clubs into the record: each call here puts the record's list back after it.

use std::ffi::c_void;

use super::bindings::diy_competition_c as diy;
use super::bindings::world_cups_c as cups;
use super::bindings::world_data_c;
use super::play::write_competition;
use super::{league, stubs};
use crate::national_cups::{CupsSetup, CupsStateBytes};
use crate::running::IMAGE_LEN;

/// The cups' real lists' clubs at most (`WORLD_CUP_CLUBS`), and the cups (`WORLD_CUPS_MAX`).
const CUP_CLUBS: usize = 64;

/// See [`CUP_CLUBS`].
const CUPS: usize = 128;

unsafe extern "C" {
    /// The address of `s_real` (`TeamId[128][64]`).
    #[link_name = "oracle_static_world_cups_s_real"]
    fn real() -> *mut c_void;
}

/// The world's cups (`World_Cups`, the tables answering: [`stubs::WORLD_2627_TABLES`] on), each
/// its record and its clubs.
fn world_cups() -> Vec<(*mut u8, usize)> {
    let mut count = 0;
    // SAFETY: the stub writes its count and returns the static array of that many cups.
    unsafe {
        let all = stubs::World_Cups(&raw mut count);
        if all.is_null() {
            return Vec::new();
        }
        (0..usize::try_from(count).unwrap_or_default())
            .map(|index| {
                let cup = all.add(index).read();
                (cup.record.cast::<u8>(), usize::from(cup.n))
            })
            .collect()
    }
}

/// The seed list of the record at `record`: its `count` clubs' words.
///
/// # Safety
///
/// `record` is a cup's record whose list holds `count` clubs.
unsafe fn listed(record: *mut u8, count: usize) -> Vec<u16> {
    // SAFETY: the caller's; the list is read unaligned (the record is packed).
    unsafe {
        let seeds = (&raw mut (*record.cast::<world_data_c::CompetitionCup>()).teamSeedList)
            .cast::<[u8; 2]>();
        (0..count)
            .map(|club| u16::from_be_bytes(seeds.add(club).read_unaligned()))
            .collect()
    }
}

/// `list` written as the record at `record`'s seed list.
///
/// # Safety
///
/// As [`listed`], `list` its `count` or fewer.
unsafe fn set_listed(record: *mut u8, list: &[u16]) {
    // SAFETY: the caller's.
    unsafe {
        let seeds = (&raw mut (*record.cast::<world_data_c::CompetitionCup>()).teamSeedList)
            .cast::<[u8; 2]>();
        for (club, &team) in list.iter().enumerate() {
            seeds.add(club).write_unaligned(team.to_be_bytes());
        }
    }
}

/// `call` in the world of `setup`: World 2026-27's tables answering, the cups' state, their real
/// lists, the season's table, the career club; the cups' state after; each record's list put
/// back (its listed one given for the call).
fn with_setup<T>(
    setup: &CupsSetup,
    call: impl FnOnce(&[(*mut u8, usize)]) -> T,
) -> (T, CupsStateBytes) {
    // SAFETY: plain writes to globals the lock's holder owns; each record's list read and put
    // back as it was.
    unsafe {
        stubs::WORLD_2627_TABLES = true;
        let all = world_cups();
        let saved: Vec<Vec<u16>> = all
            .iter()
            .map(|&(record, count)| listed(record, count))
            .collect();
        for (index, list) in setup.listed.iter().enumerate() {
            if let (Some(list), Some(&(record, _))) = (list, all.get(index)) {
                set_listed(record, list);
            }
        }
        let real = real().cast::<[[u8; 2]; CUP_CLUBS]>();
        for (index, list) in setup.real.iter().enumerate().take(CUPS) {
            let mut row = [[0u8; 2]; CUP_CLUBS];
            for (slot, &team) in row.iter_mut().zip(list) {
                *slot = team.to_be_bytes();
            }
            real.add(index).write(row);
        }
        write_state(&setup.state);
        let table = (&raw mut stubs::_diyLeagueSeasonStateTable).cast::<u8>();
        table.write_bytes(0, stubs::GLOBAL_TEAM_NUMBERS);
        for (global, &offset) in setup
            .table
            .iter()
            .enumerate()
            .take(stubs::GLOBAL_TEAM_NUMBERS)
        {
            table.add(global).write(offset.cast_unsigned());
        }
        let [country, ordinal] = setup.career.0.to_be_bytes();
        diy::_careerTeam.team.countryNumber = country;
        diy::_careerTeam.team.teamOrdinal = ordinal;
        stubs::_currentDivisionIndex = setup.career.1;
        stubs::_gameType = setup.career.2;
        let result = call(&all);
        let state = read_state();
        for (&(record, _), list) in all.iter().zip(&saved) {
            set_listed(record, list);
        }
        stubs::WORLD_2627_TABLES = false;
        (result, state)
    }
}

/// `state` written as `g_worldCups`.
pub(super) fn write_state(state: &CupsStateBytes) {
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe {
        let cups = (&raw mut cups::g_worldCups).as_mut().expect("a global");
        cups.seasons = state.seasons;
        cups.leagueCupSeason = state.league_cup_season;
        cups.leagueCupWinner = state.league_cup_winner;
        cups.placesSeason = state.places_season;
        cups.placesCountry = state.places_country;
        cups.place.fill(0);
        for (kept, &place) in cups.place.iter_mut().zip(&state.places) {
            *kept = place;
        }
    }
}

/// `g_worldCups` read.
pub(super) fn read_state() -> CupsStateBytes {
    // SAFETY: a plain read of a global the lock's holder owns.
    let cups = unsafe { (&raw const cups::g_worldCups).as_ref() }.expect("a global");
    CupsStateBytes {
        seasons: cups.seasons,
        league_cup_season: cups.leagueCupSeason,
        league_cup_winner: cups.leagueCupWinner,
        places_season: cups.placesSeason,
        places_country: cups.placesCountry,
        places: cups.place.to_vec(),
    }
}

/// `WorldCups_Entrants` of cup `index` (its listed count): the clubs it writes, the count.
pub(crate) fn entrants(setup: &CupsSetup, index: usize) -> ((u16, Vec<u16>), CupsStateBytes) {
    with_setup(setup, |all| {
        let (record, count) = all[index];
        // SAFETY: the cup's record and its list of `count` clubs; the lock's holder calls.
        unsafe {
            let entered = cups::WorldCups_Entrants(record, u16::try_from(count).expect("64"));
            (entered, listed(record, usize::from(entered).min(CUP_CLUBS)))
        }
    })
}

/// `WorldCups_Plays` of cup `index`.
pub(crate) fn plays(setup: &CupsSetup, index: usize) -> bool {
    // SAFETY: the cup's record; the lock's holder calls.
    with_setup(setup, |all| unsafe {
        cups::WorldCups_Plays(all[index].0) != 0
    })
    .0
}

/// `WorldCups_KeepPlace`: the cups' state after.
pub(crate) fn keep_place(
    setup: &CupsSetup,
    (country, division, team, place): (u8, u16, u16, u8),
) -> CupsStateBytes {
    // SAFETY: plain arguments; the lock's holder calls.
    with_setup(setup, |_| unsafe {
        cups::upstream_WorldCups_KeepPlace(country, division, team, place);
    })
    .1
}

/// `WorldCups_LeagueCupWinner`, `WorldCups_RoundStringIndex` of `(comp, round, rounds)`, and
/// `WorldCups_LeagueCupEurope` of each cup.
pub(crate) fn answers(
    setup: &CupsSetup,
    country: u8,
    (comp, round, rounds): (u8, u16, u16),
) -> (u16, i32, Vec<bool>) {
    with_setup(setup, |all| {
        // SAFETY: plain arguments and the cups' records; the lock's holder calls.
        unsafe {
            (
                cups::upstream_WorldCups_LeagueCupWinner(country),
                cups::upstream_WorldCups_RoundStringIndex(comp, round, rounds),
                all.iter()
                    .map(|&(record, _)| cups::WorldCups_LeagueCupEurope(record) != 0)
                    .collect(),
            )
        }
    })
    .0
}

/// In `image`: `WorldCups_Padded` then `WorldCups_CupMade` of cup `index`, or
/// `WorldCups_ArrangeNextRound` (none), then `WorldCups_TieDecided` of `tie` when given: the
/// image after and the cups' state.
pub(crate) fn in_cup(
    setup: &CupsSetup,
    image: &[u8; IMAGE_LEN],
    made: Option<usize>,
    tie: Option<(u16, u16, bool)>,
) -> (Box<[u8; IMAGE_LEN]>, CupsStateBytes) {
    with_setup(setup, |all| {
        write_competition(image);
        // SAFETY: the cups' records and the competition just written; the lock's holder calls.
        unsafe {
            match made {
                Some(index) => {
                    cups::WorldCups_Padded(all[index].0);
                    cups::upstream_WorldCups_CupMade(all[index].0);
                }
                None => cups::upstream_WorldCups_ArrangeNextRound(),
            }
            if let Some((first, second, second_won)) = tie {
                cups::upstream_WorldCups_TieDecided(first, second, i32::from(second_won));
            }
        }
        league::image()
    })
}
