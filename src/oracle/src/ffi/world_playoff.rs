//! src/world_playoff.c, the career club's own play-off (M8 #6i2), compiled with its functions
//! and its state renamed `upstream_*` (the stubs of their names answer the other units). A test
//! writes the state, asks upstream's questions of it ([`queries`]: `World_Current` World
//! 2026-27, its tables answering the play-offs' specs) or restores an early table into a
//! competition it writes ([`restore`]); the zero state put back after. And the static builders
//! of the contests built at the league's end ([`build`], M8 #6i4) called through the accessors
//! to their addresses, an early season the stub of
//! `Career_AutoAdvanceInternationalCompetitionFixtures` writes (renamed for this unit alone),
//! the league cup played early the stub of `WorldCups_PlayLeagueCupEarly`.

use super::bindings::league_playoffs_c as playoffs;
use super::bindings::world_cups_c as cups;
use super::bindings::world_data_c::LeaguePlayoffs;
use super::bindings::world_playoff_c::{self as playoff, WorldPlayoffRow, WorldStageTitle};
use super::{league, play, stubs};
use crate::play::Teams;
use crate::running::IMAGE_LEN;
use crate::world_playoff::{
    Answer, BuildSetup, Builder, Built, EARLY_DIVISIONS, EARLY_ROWS, EarlySeason, EarlySetup,
    Query, QueryState,
};
use std::ffi::c_void;

unsafe extern "C" {
    /// The address of `group_tie` (`static int32_t group_tie(const LeaguePlayoffs *, int32_t,
    /// const uint16_t *, const uint16_t *, int32_t, int32_t)`).
    #[link_name = "oracle_static_world_playoff_group_tie"]
    fn group_tie_address() -> *mut c_void;
    /// The address of `group_placement` (`group_tie`'s signature).
    #[link_name = "oracle_static_world_playoff_group_placement"]
    fn group_placement_address() -> *mut c_void;
    /// The address of `c_playoff` (`static int32_t c_playoff(const LeaguePlayoffs *, const
    /// TableRow *, int32_t, int32_t)`).
    #[link_name = "oracle_static_world_playoff_c_playoff"]
    fn c_playoff_address() -> *mut c_void;
    /// The address of `s_tieName` (`char[24]`).
    #[link_name = "oracle_static_world_playoff_s_tieName"]
    fn tie_name() -> *mut c_void;
    /// The address of `s_pName` (`char[24]`).
    #[link_name = "oracle_static_world_playoff_s_pName"]
    fn placement_name() -> *mut c_void;
}

/// A builder of a group's contest (`group_tie`, `group_placement`).
type GroupBuilder =
    unsafe extern "C" fn(*const LeaguePlayoffs, i32, *const u16, *const u16, i32, i32) -> i32;

/// The lower tier's play-off's builder (`c_playoff`).
type LowerBuilder = unsafe extern "C" fn(*const LeaguePlayoffs, *const TableRow, i32, i32) -> i32;

/// A row of a final table as world_playoff.c reads it (its `TableRow`, a typedef of the file).
#[repr(C)]
#[derive(Clone, Copy)]
struct TableRow {
    /// `team`.
    team: u16,
    /// `glob`.
    glob: u16,
    /// `r`.
    r: WorldPlayoffRow,
}

/// A name's room (`s_tieName`, `s_pName`: `char[24]`).
const NAME_ROOM: usize = 24;

/// The seasons a test's builder simulates early (`simulate_early`), by division.
static mut EARLY_SEASONS: Vec<EarlySeason> = Vec::new();

/// The league cup's winner once played early (`WorldCups_PlayLeagueCupEarly`).
static mut EARLY_CUP_WINNER: u16 = 0;

/// An early season's simulation (src/career_status.c
/// `Career_AutoAdvanceInternationalCompetitionFixtures`, renamed for world_playoff.c alone):
/// division `index`'s competition and teams the test set written, none an empty competition.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_Career_AutoAdvanceInternationalCompetitionFixtures(
    _record: *mut u8,
    index: u16,
) {
    // SAFETY: a plain read of a global the lock's holder owns.
    let seasons = unsafe { (&raw const EARLY_SEASONS).as_ref().expect("a global") };
    match seasons.iter().find(|season| season.division == index) {
        Some(season) => {
            play::set_teams(&season.teams);
            play::set_words(&season.teams, &season.words);
            play::write_competition(&season.image);
        }
        None => play::write_competition(&[0; IMAGE_LEN]),
    }
}

/// The league cup played early (src/world_cups.c `WorldCups_PlayLeagueCupEarly`): its winner the
/// test's when none is known.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldCups_PlayLeagueCupEarly(_country: u8) {
    // SAFETY: plain reads and writes of globals the lock's holder owns.
    unsafe {
        if stubs::LEAGUE_CUP_WINNER == 0 {
            stubs::LEAGUE_CUP_WINNER = EARLY_CUP_WINNER;
        }
    }
}

/// The zero state put back (`WorldPlayoff_Reset`, `WorldPlayoff_ResetStageTitles`).
///
/// # Safety
///
/// The lock's holder owns the renamed globals.
unsafe fn zero() {
    // SAFETY: the caller's; plain integers, zero a valid value of each.
    unsafe {
        playoff::upstream_g_worldPlayoff = std::mem::zeroed();
        playoff::upstream_g_worldStageTitle = std::mem::zeroed();
    }
}

/// See [`crate::Oracle::world_playoff_queries`].
pub(crate) fn queries(state: &QueryState, queries: &[Query]) -> Vec<Answer> {
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's functions on them, their outputs live for each call.
    unsafe {
        let held = (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            cups::g_worldCups.seasons,
        );
        stubs::WORLD = stubs::WORLD_2627;
        stubs::WORLD_2627_TABLES = true;
        cups::g_worldCups.seasons = state.seasons;
        zero();
        let kept = (&raw mut playoff::upstream_g_worldPlayoff)
            .as_mut()
            .expect("a global");
        kept.kind = state.kind;
        kept.n = state.count;
        kept.country = state.country;
        kept.pidx = state.play_off;
        kept.season = state.season;
        kept.winner = state.winner;
        kept.team = state.teams;
        kept.tw = state.winners;
        kept.tl = state.losers;
        let titles = (&raw mut playoff::upstream_g_worldStageTitle)
            .as_mut()
            .expect("a global");
        for (title, setup) in titles.iter_mut().zip(&state.titles) {
            *title = WorldStageTitle {
                season: setup.season,
                done: setup.done,
                team: setup.teams,
                glob: setup.globals,
                clubResult: 0,
                pidx1: 0,
            };
        }
        let answers = queries.iter().map(|&query| ask(query)).collect();
        zero();
        (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            cups::g_worldCups.seasons,
        ) = held;
        answers
    }
}

/// Upstream's answer to `query`.
///
/// # Safety
///
/// The lock's holder owns the renamed globals.
unsafe fn ask(query: Query) -> Answer {
    let mut words = [0u16; 4];
    let [first, second, third, fourth] = &mut words;
    // SAFETY: the caller's; each output lives for the call.
    let result = unsafe {
        match query {
            Query::WinnerOf { play_off, tie } => {
                playoff::upstream_WorldPlayoff_WinnerOf(play_off, tie, first)
            }
            Query::Italian(k) => playoff::upstream_WorldPlayoff_ItalianResult(k, first),
            Query::StageTitle(stage) => {
                match playoff::upstream_WorldPlayoff_StageTitle(stage).as_ref() {
                    None => 0,
                    Some(title) => {
                        [*first, *second] = title.team;
                        [*third, *fourth] = title.glob;
                        1
                    }
                }
            }
            Query::PlayedTie { play_off, a, b } => {
                playoff::upstream_WorldPlayoff_PlayedTie(play_off, a, b, first)
            }
            Query::PlayedTitle(play_off) => {
                playoff::upstream_WorldPlayoff_PlayedTitle(play_off, first, second)
            }
        }
    };
    Answer { result, words }
}

/// See [`crate::Oracle::world_playoff_restore`].
pub(crate) fn restore(
    early: &EarlySetup,
    image: &[u8; IMAGE_LEN],
    teams: &Teams,
    words: &[u16],
    division: u16,
) -> Box<[u8; IMAGE_LEN]> {
    play::set_teams(teams);
    play::set_words(teams, words);
    play::write_competition(image);
    // SAFETY: plain writes of globals the lock's holder owns, put back after; upstream's
    // function on them and the competition just written.
    unsafe {
        zero();
        let kept = (&raw mut playoff::upstream_g_worldPlayoff)
            .as_mut()
            .expect("a global");
        kept.early = early.early;
        kept.earlyDiv = early.divisions;
        kept.earlyN = early.counts;
        for (table, rows) in kept.earlyRow.iter_mut().zip(early.rows.iter()) {
            for (row, setup) in table.iter_mut().zip(rows) {
                let [team, played, won, drawn, lost, gf, ga, pts] = *setup;
                *row = WorldPlayoffRow {
                    team,
                    played,
                    won,
                    drawn,
                    lost,
                    gf,
                    ga,
                    pts,
                };
            }
        }
        playoff::upstream_WorldPlayoff_RestoreEarlyTable(division);
        zero();
    }
    league::image()
}

/// The bytes of the name at `name` to its 0.
///
/// # Safety
///
/// `name` is a static `char[24]` of the unit.
unsafe fn name_at(name: *mut c_void) -> Vec<u8> {
    // SAFETY: the caller's: the room's bytes.
    let room = unsafe { std::slice::from_raw_parts(name.cast::<u8>(), NAME_ROOM) };
    room.iter().copied().take_while(|&byte| byte != 0).collect()
}

/// See [`crate::Oracle::world_playoff_build`].
pub(crate) fn build(builder: Builder, setup: &BuildSetup) -> Built {
    let [upper, lower_first, lower_groups] = setup.tiers;
    // SAFETY: the rules are integers and pointers: all zeros is a value of them (none of the
    // pointers read: the builders read the spec only, which outlives the call).
    let mut rules: LeaguePlayoffs = unsafe { std::mem::zeroed() };
    rules.country = setup.country;
    rules.italy = 1;
    rules.serieB = upper;
    rules.groupFirst = lower_first;
    rules.groups = lower_groups;
    rules.spec = setup.spec.as_ptr();
    let teams: Vec<u16> = setup.table.iter().map(|row| row.row[0]).collect();
    let points: Vec<u16> = setup.table.iter().map(|row| row.row[7]).collect();
    let own: Vec<TableRow> = setup
        .table
        .iter()
        .map(|setup| {
            let [team, played, won, drawn, lost, gf, ga, pts] = setup.row;
            TableRow {
                team,
                glob: setup.global,
                r: WorldPlayoffRow {
                    team,
                    played,
                    won,
                    drawn,
                    lost,
                    gf,
                    ga,
                    pts,
                },
            }
        })
        .collect();
    let count = i32::try_from(setup.table.len()).expect("32 places at most");
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's builders through their addresses, with their signatures, on the rules, the
    // tables and the globals just written, which outlive the call; the names' rooms read.
    unsafe {
        let held = (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            stubs::LEAGUE_CUP_WINNER,
            stubs::_currentDivisionIndex,
            playoffs::LeaguePlayoffs_TestHeld,
        );
        let names = (name_at(tie_name()), name_at(placement_name()));
        stubs::WORLD = stubs::WORLD_2627;
        stubs::WORLD_2627_TABLES = true;
        stubs::LEAGUE_CUP_WINNER = setup.cup_winner;
        stubs::_currentDivisionIndex = setup.division;
        playoffs::LeaguePlayoffs_TestHeld = i32::from(setup.test_held);
        EARLY_SEASONS = setup.seasons.clone();
        EARLY_CUP_WINNER = setup.early_cup_winner;
        zero();
        let division = i32::from(setup.division);
        let result = match builder {
            Builder::GroupTie | Builder::Placement => {
                let address = if builder == Builder::GroupTie {
                    group_tie_address()
                } else {
                    group_placement_address()
                };
                let call: GroupBuilder = std::mem::transmute(address);
                call(
                    &raw const rules,
                    division,
                    teams.as_ptr(),
                    points.as_ptr(),
                    count,
                    setup.mine,
                )
            }
            Builder::LowerPlayOff => {
                let call: LowerBuilder = std::mem::transmute(c_playoff_address());
                call(&raw const rules, own.as_ptr(), count, setup.mine)
            }
        };
        let built = read_built(result);
        let after = (name_at(tie_name()), name_at(placement_name()));
        for (room, name) in [(tie_name(), &names.0), (placement_name(), &names.1)] {
            let room = room.cast::<u8>();
            room.write_bytes(0, NAME_ROOM);
            room.copy_from_nonoverlapping(name.as_ptr(), name.len().min(NAME_ROOM - 1));
        }
        zero();
        EARLY_SEASONS = Vec::new();
        EARLY_CUP_WINNER = 0;
        (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            stubs::LEAGUE_CUP_WINNER,
            stubs::_currentDivisionIndex,
            playoffs::LeaguePlayoffs_TestHeld,
        ) = held;
        Built {
            tie_name: after.0,
            placement_name: after.1,
            ..built
        }
    }
}

/// The state a builder left, `result` its return (the names none).
///
/// # Safety
///
/// The lock's holder owns the renamed globals.
unsafe fn read_built(result: i32) -> Built {
    // SAFETY: the caller's; a plain read.
    let state = unsafe {
        (&raw const playoff::upstream_g_worldPlayoff)
            .as_ref()
            .expect("a global")
    };
    let entrants = (0..usize::from(state.n).min(crate::world_playoff::ENTRANTS))
        .map(|index| {
            (
                state.team[index],
                state.prio[index],
                state.pts[index],
                state.won[index],
                state.gf[index],
                state.place[index],
                state.group[index],
            )
        })
        .collect();
    let mut rows = Box::new([[[0u16; 8]; EARLY_ROWS]; EARLY_DIVISIONS]);
    for (table, kept) in rows.iter_mut().zip(&state.earlyRow) {
        for (row, kept) in table.iter_mut().zip(kept) {
            *row = [
                kept.team,
                kept.played,
                kept.won,
                kept.drawn,
                kept.lost,
                kept.gf,
                kept.ga,
                kept.pts,
            ];
        }
    }
    Built {
        result,
        kind: state.kind,
        count: state.n,
        penalties: state.etp,
        rules: state.rules,
        final_rules: state.rules2,
        cup: state.cup,
        entrants,
        early: EarlySetup {
            early: state.early,
            divisions: state.earlyDiv,
            counts: state.earlyN,
            rows,
        },
        tie_name: Vec::new(),
        placement_name: Vec::new(),
    }
}
