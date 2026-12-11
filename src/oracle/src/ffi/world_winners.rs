//! src/world_winners.c, the SEASON WINNERS page's game side (M8 #6j2): its sources' readers
//! (`this_season`, `last_season`, `last_known`: static, called through the accessors to their
//! addresses) of a game the test writes; the record's season and reset (renamed `upstream_*`).
//! The career club's
//! play-off answers as upstream's ([`stubs::PLAYOFF_ANSWERS`] while a test asks), a test's
//! clubs' records `GetTeamPointer`'s ([`stubs::set_bench_clubs`]); what a line's text points
//! at read back as its team.

use super::bindings::diy_competition_c::{self as diy, TeamFileEx};
use super::bindings::league_playoffs_c as playoffs;
use super::bindings::world_cups_c as cups;
use super::bindings::world_winners_c as winners;
use super::draw::loaded;
use super::stubs::{self, TEAM_RECORD};
use super::{play, world_playoff};
use crate::knockouts::{BankSetup, WinnersSetup};
use crate::world_winners::{SeasonAfter, ThisSeasonSetup, WinnerLine};
use std::ffi::{CStr, CString, c_char, c_void};

unsafe extern "C" {
    /// The address of `this_season` (`static const char *this_season(uint8_t, const char *)`).
    #[link_name = "oracle_static_world_winners_this_season"]
    fn this_season_address() -> *mut c_void;
    /// The address of `last_season` (`static const char *last_season(const char *)`).
    #[link_name = "oracle_static_world_winners_last_season"]
    fn last_season_address() -> *mut c_void;
    /// The address of `last_known` (`static int32_t last_known(void)`).
    #[link_name = "oracle_static_world_winners_last_known"]
    fn last_known_address() -> *mut c_void;
}

/// `this_season`'s signature.
type ThisSeason = unsafe extern "C" fn(u8, *const c_char) -> *const c_char;

/// `last_season`'s.
type LastSeason = unsafe extern "C" fn(*const c_char) -> *const c_char;

/// `last_known`'s.
type LastKnown = unsafe extern "C" fn() -> i32;

/// A title being played (`kInc`).
const IN_PROGRESS: &[u8] = b"IN PROGRESS";

/// A title not begun (`kTbp`).
const TO_BE_PLAYED: &[u8] = b"TO BE PLAYED";

/// `sources` as C strings.
fn texts(sources: &[String]) -> Vec<CString> {
    sources
        .iter()
        .map(|source| CString::new(source.as_str()).expect("a source without a 0"))
        .collect()
}

/// `clubs`' records held for `GetTeamPointer`, each its team word and nothing else.
fn hold_clubs(clubs: &[u16]) {
    stubs::set_bench_clubs(
        clubs
            .iter()
            .map(|&word| {
                let mut record = Box::new([0; TEAM_RECORD]);
                record[..2].copy_from_slice(&word.to_be_bytes());
                (record, Vec::new())
            })
            .collect(),
    );
}

/// Whether `address` is within the `len` bytes at `start`.
fn within(address: *const c_char, start: *const c_void, len: usize) -> bool {
    (start.addr()..start.addr() + len).contains(&address.addr())
}

/// The club of `clubs` whose record holds `address`.
fn club_at(address: *const c_char, clubs: &[u16]) -> Option<u16> {
    clubs.iter().copied().find(|&word| {
        stubs::bench_club_record(word)
            .is_some_and(|record| !record.is_null() && within(address, record, TEAM_RECORD))
    })
}

/// The line `text` (upstream's answer): none, a team's name read back as its team, or the text.
///
/// # Safety
///
/// `text` is none or a C string; the teams' records are held.
unsafe fn line(text: *const c_char, selected: usize, clubs: &[u16]) -> WinnerLine {
    if text.is_null() {
        return WinnerLine::None;
    }
    if let Some(word) = club_at(text, clubs) {
        return WinnerLine::Club(word);
    }
    let record = size_of::<TeamFileEx>();
    let first = loaded(0).cast_const().cast::<c_void>();
    if within(text, first, record * selected) {
        let ordinal = (text.addr() - first.addr()) / record;
        return WinnerLine::Selected(i32::try_from(ordinal).expect("a selected team"));
    }
    if within(text, (&raw const diy::_careerTeam).cast(), record) {
        return WinnerLine::Selected(-1);
    }
    // SAFETY: the caller's: a C string.
    match unsafe { CStr::from_ptr(text) }.to_bytes() {
        IN_PROGRESS => WinnerLine::InProgress,
        TO_BE_PLAYED => WinnerLine::ToBePlayed,
        other => panic!("an unexpected line: {other:?}"),
    }
}

/// `bank` written as the first stage bank, the others free.
fn write_bank(bank: &BankSetup) {
    // SAFETY: plain writes of a global the lock's holder owns.
    let banks = unsafe { (&raw mut playoffs::g_leagueStages).as_mut() }.expect("a global");
    // SAFETY: plain integers, zero a valid value of each.
    *banks = unsafe { std::mem::zeroed() };
    let [first, ..] = banks;
    first.used = bank.used;
    first.key = bank.key;
    first.fresh = bank.fresh;
    first.n = bank.counts;
    for (table, rows) in first.r.iter_mut().zip(bank.tables.iter()) {
        for (row, &[team, glob, won, gf, ga, pts]) in table.iter_mut().zip(rows) {
            *row = playoffs::sr_row {
                team,
                glob,
                won,
                gf,
                ga,
                pts,
            };
        }
    }
    first.kept_div = bank.kept_division;
    first.n_kept = bank.kept_count;
}

/// `record` written as the SEASON WINNERS page's record (`g_leagueWinners`).
pub(crate) fn write_record(record: &WinnersSetup) {
    // SAFETY: plain writes of a global the lock's holder owns.
    let kept = unsafe { (&raw mut playoffs::g_leagueWinners).as_mut() }.expect("a global");
    kept.season = record.season;
    kept.n = record.count;
    kept.fresh = record.fresh;
    for (entry, &(kind, index, team)) in kept.e.iter_mut().zip(&record.entries) {
        entry.type_ = kind;
        entry.idx = index;
        entry.team = team;
    }
}

/// The SEASON WINNERS page's record now.
pub(crate) fn read_record() -> WinnersSetup {
    // SAFETY: a plain read of a global the lock's holder owns.
    let kept = unsafe { (&raw const playoffs::g_leagueWinners).as_ref() }.expect("a global");
    WinnersSetup {
        season: kept.season,
        count: kept.n,
        fresh: kept.fresh,
        entries: kept.e.map(|entry| (entry.type_, entry.idx, entry.team)),
    }
}

/// The record and the stage banks cleared, no club held.
fn clear() {
    // SAFETY: plain writes of globals the lock's holder owns; plain integers, zero a valid
    // value of each.
    unsafe {
        playoffs::g_leagueWinners = std::mem::zeroed();
        playoffs::g_leagueStages = std::mem::zeroed();
    }
    stubs::set_bench_clubs(Vec::new());
}

/// See [`crate::Oracle::world_winners_this_season`].
pub(crate) fn this_season(
    setup: &ThisSeasonSetup,
    country: u8,
    sources: &[String],
) -> Vec<WinnerLine> {
    let texts = texts(sources);
    play::set_teams(&setup.teams);
    play::set_words(&setup.teams, &setup.words);
    let [country_byte, ordinal] = setup.career_word.to_be_bytes();
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after.
    let held = unsafe {
        let career = &raw mut diy::_careerTeam;
        (*career).team.countryNumber = country_byte;
        (*career).team.teamOrdinal = ordinal;
        let held = stubs::_selTeamNumber;
        stubs::_selTeamNumber = setup.manager;
        stubs::PLAYOFF_ANSWERS = true;
        held
    };
    play::write_competition(&setup.viewed);
    write_bank(&setup.bank);
    hold_clubs(&setup.clubs);
    let lines = world_playoff::with_state(&setup.contest, || {
        texts
            .iter()
            .map(|text| {
                // SAFETY: the static's address is `this_season`'s, of its signature; its text
                // lives for the call, its answer read while the teams are held.
                unsafe {
                    let call: ThisSeason = std::mem::transmute(this_season_address());
                    line(
                        call(country, text.as_ptr()),
                        setup.teams.selected.len(),
                        &setup.clubs,
                    )
                }
            })
            .collect()
    });
    clear();
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        stubs::_selTeamNumber = held;
        stubs::PLAYOFF_ANSWERS = false;
    }
    lines
}

/// See [`crate::Oracle::world_winners_last_season`].
pub(crate) fn last_season(
    record: &WinnersSetup,
    clubs: &[u16],
    sources: &[String],
) -> Vec<Option<u16>> {
    let texts = texts(sources);
    write_record(record);
    hold_clubs(clubs);
    let lines = texts
        .iter()
        .map(|text| {
            // SAFETY: the static's address is `last_season`'s, of its signature; its text lives
            // for the call, its answer read while the clubs are held.
            unsafe {
                let call: LastSeason = std::mem::transmute(last_season_address());
                let answer = call(text.as_ptr());
                match line(answer, 0, clubs) {
                    WinnerLine::None => None,
                    WinnerLine::Club(word) => Some(word),
                    other @ (WinnerLine::Selected(_)
                    | WinnerLine::InProgress
                    | WinnerLine::ToBePlayed) => panic!("last season's line {other:?}"),
                }
            }
        })
        .collect();
    clear();
    lines
}

/// `last_known()` now.
fn last_known() -> bool {
    // SAFETY: the static's address is `last_known`'s, of its signature.
    unsafe {
        let call: LastKnown = std::mem::transmute(last_known_address());
        call() != 0
    }
}

/// See [`crate::Oracle::world_winners_season`].
pub(crate) fn season(record: &WinnersSetup, seasons: u8, reset: bool) -> SeasonAfter {
    write_record(record);
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's functions on them.
    unsafe {
        let held = cups::g_worldCups.seasons;
        cups::g_worldCups.seasons = seasons;
        let known_before = last_known();
        if reset {
            winners::upstream_WorldWinners_Reset();
        } else {
            winners::upstream_WorldWinners_SeasonDecided();
        }
        let after = SeasonAfter {
            record: read_record(),
            known_before,
            known_after: last_known(),
        };
        cups::g_worldCups.seasons = held;
        clear();
        after
    }
}
