//! src/world_playoff.c, the career club's own play-off (M8 #6i2), compiled with its functions
//! and its state renamed `upstream_*` (the stubs of their names answer the other units). A test
//! writes the state, asks upstream's questions of it ([`queries`]: `World_Current` World
//! 2026-27, its tables answering the play-offs' specs) or restores an early table into a
//! competition it writes ([`restore`]); the zero state put back after. And the static builders
//! of the contests built at the league's end ([`build`], M8 #6i4) called through the accessors
//! to their addresses, an early season the stub of
//! `Career_AutoAdvanceInternationalCompetitionFixtures` writes (renamed for this unit alone),
//! the league cup played early the stub of `WorldCups_PlayLeagueCupEarly`. The pack's knockouts
//! (M8 #6i5a: [`knockout`]) and their build (M8 #6i5b: [`make`]) likewise, World 2026-27's
//! leagues answering; the contest's play's hooks (M8 #6i6a: [`hooks`]).

use super::bindings::league_playoffs_c as playoffs;
use super::bindings::world_cups_c as cups;
use super::bindings::world_data_c::LeaguePlayoffs;
use super::bindings::world_playoff_c::{self as playoff, WorldPlayoffRow, WorldStageTitle};
use super::{league, league_playoffs, play, stubs};
use crate::play::Teams;
use crate::running::IMAGE_LEN;
use crate::world_playoff::{
    Answer, BuildSetup, Builder, Built, EARLY_DIVISIONS, EARLY_ROWS, EarlySeason, EarlySetup,
    KnockoutAfter, KnockoutOp, KnockoutSetup, Made, MakeOp, MakeSetup, Query, QueryState,
    TableRowSetup, TitleAfter,
};
use std::ffi::c_void;

pub(crate) mod hooks;
pub(crate) mod record;
pub(crate) mod saved;
pub(crate) mod slot;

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
    /// The address of `k_games` (`static int32_t k_games(const uint8_t *, uint8_t *, uint8_t
    /// *)`).
    #[link_name = "oracle_static_world_playoff_k_games"]
    fn k_games_address() -> *mut c_void;
    /// The address of `k_members` (`static int32_t k_members(const uint8_t *, int32_t, int32_t
    /// *)`).
    #[link_name = "oracle_static_world_playoff_k_members"]
    fn k_members_address() -> *mut c_void;
    /// The address of `k_build` (`static int32_t k_build(const uint8_t *, int32_t, int32_t)`).
    #[link_name = "oracle_static_world_playoff_k_build"]
    fn k_build_address() -> *mut c_void;
    /// The address of `k_waiting` (`static int32_t k_waiting(const uint8_t *, int32_t, uint8_t
    /// *)`).
    #[link_name = "oracle_static_world_playoff_k_waiting"]
    fn k_waiting_address() -> *mut c_void;
    /// The address of `k_club_res` (`static int32_t k_club_res(void)`).
    #[link_name = "oracle_static_world_playoff_k_club_res"]
    fn k_club_res_address() -> *mut c_void;
    /// The address of `k_done` (`static void k_done(void)`).
    #[link_name = "oracle_static_world_playoff_k_done"]
    fn k_done_address() -> *mut c_void;
    /// The address of `s_pendStage` (its `on`, `country`, `division`, `pidx`, `week`, `n`
    /// bytes first).
    #[link_name = "oracle_static_world_playoff_s_pendStage"]
    fn pending_stage() -> *mut c_void;
    /// The address of `k_make_ex` (`static int32_t k_make_ex(uint8_t, int32_t, const int32_t *,
    /// const LeagueStageRow *const *, const int32_t *, int32_t, int32_t)`).
    #[link_name = "oracle_static_world_playoff_k_make_ex"]
    fn k_make_ex_address() -> *mut c_void;
    /// The address of `spec_playoff` (`static int32_t spec_playoff(const LeaguePlayoffs *,
    /// int32_t, const TableRow *, int32_t)`).
    #[link_name = "oracle_static_world_playoff_spec_playoff"]
    fn spec_playoff_address() -> *mut c_void;
    /// The address of `s_kName` (`char[24]`).
    #[link_name = "oracle_static_world_playoff_s_kName"]
    fn contest_name() -> *mut c_void;
    /// The address of `s_kShort` (`char[16]`).
    #[link_name = "oracle_static_world_playoff_s_kShort"]
    fn contest_short() -> *mut c_void;
}

/// `s_pendStage`'s `on` byte.
const PENDING_ON: usize = 0;

/// Its `pidx` byte.
const PENDING_PLAY_OFF: usize = 3;

/// Its `n` byte.
const PENDING_COUNT: usize = 5;

/// The table rows a kept stage knockout's `n` claims (any not 0).
const KEPT_ROWS: u8 = 2;

/// A spec contest's kind (`WORLD_PLAYOFF_SPEC`).
const SPEC_KIND: u8 = 6;

/// The game rounds `k_games` writes at most (`K_GAMES`).
const GAMES: usize = 12;

/// The members `k_members` writes at most (two of 32 ties).
const MEMBERS: usize = 64;

/// The byes `k_waiting` writes at most.
const BYES: usize = 16;

/// No spec: the op not called.
const NO_SPEC: i32 = i32::MIN;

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

/// A name's room (`s_tieName`, `s_pName`, `s_kName`: `char[24]`).
const NAME_ROOM: usize = 24;

/// A short name's room (`s_kShort`: `char[16]`).
const SHORT_ROOM: usize = 16;

/// The contest's build (`k_make_ex`).
type MakeBuilder = unsafe extern "C" fn(
    u8,
    i32,
    *const i32,
    *const *const playoffs::sr_row,
    *const i32,
    i32,
    i32,
) -> i32;

/// The career club's play-off at its league's end (`spec_playoff`).
type ClubBuilder = unsafe extern "C" fn(*const LeaguePlayoffs, i32, *const TableRow, i32) -> i32;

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

/// The league cup played early (src/world_cups.c `WorldCups_PlayLeagueCupEarly`): upstream's while
/// Europe 1984-85 is the world played (its cups upstream's), else its winner the test's when none
/// is known.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldCups_PlayLeagueCupEarly(country: u8) {
    if stubs::World_Current() == stubs::WORLD_8485 {
        // SAFETY: upstream's on the career's globals; the lock's holder calls.
        unsafe { cups::upstream_WorldCups_PlayLeagueCupEarly(country) };
        return;
    }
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
    with_state(state, || {
        let answer = |&query: &Query| {
            // SAFETY: upstream's functions on the state written, their outputs live for each
            // call.
            unsafe { ask(query) }
        };
        queries.iter().map(answer).collect()
    })
}

/// `call`'s result with `state` written (`g_worldPlayoff`, `g_worldStageTitle`, the world's
/// seasons; `World_Current` World 2026-27, its tables answering the play-offs' specs), the zero
/// state and the globals put back after.
pub(crate) fn with_state<R>(state: &QueryState, call: impl FnOnce() -> R) -> R {
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after.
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
                pidx1: setup.play_off,
            };
        }
        let answers = call();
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

/// `early` written as `kept`'s early tables.
fn write_early(kept: &mut playoff::WorldPlayoffState, early: &EarlySetup) {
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
        write_early(kept, early);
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
    // SAFETY: the caller's.
    unsafe { text_at(name, NAME_ROOM) }
}

/// The text in the room at `text`, `room` bytes.
///
/// # Safety
///
/// `text` is a static `char[room]` of the unit.
unsafe fn text_at(text: *mut c_void, room: usize) -> Vec<u8> {
    // SAFETY: the caller's: the room's bytes.
    let room = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), room) };
    room.iter().copied().take_while(|&byte| byte != 0).collect()
}

/// `text` written into the room at `at`, `room` bytes (its end cut).
///
/// # Safety
///
/// `at` is a static `char[room]` of the unit.
unsafe fn write_text(at: *mut c_void, room: usize, text: &[u8]) {
    // SAFETY: the caller's: the room's bytes.
    unsafe {
        let at = at.cast::<u8>();
        at.write_bytes(0, room);
        at.copy_from_nonoverlapping(text.as_ptr(), text.len().min(room - 1));
    }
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
    let own: Vec<TableRow> = setup.table.iter().map(table_row).collect();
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
        write_text(tie_name(), NAME_ROOM, &names.0);
        write_text(placement_name(), NAME_ROOM, &names.1);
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
    Built {
        result,
        kind: state.kind,
        count: state.n,
        penalties: state.etp,
        rules: state.rules,
        final_rules: state.rules2,
        cup: state.cup,
        entrants,
        early: early_of(state),
        tie_name: Vec::new(),
        placement_name: Vec::new(),
    }
}

/// The state's early tables.
fn early_of(state: &playoff::WorldPlayoffState) -> EarlySetup {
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
    EarlySetup {
        early: state.early,
        divisions: state.earlyDiv,
        counts: state.earlyN,
        rows,
    }
}

/// See [`crate::Oracle::world_playoff_make`].
pub(crate) fn make(setup: &MakeSetup) -> Made {
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's builders through their addresses, with their signatures, on the tables, rows
    // and rules just made (World 2026-27's, a static table), which outlive the call; the names'
    // rooms read and written within their room.
    unsafe {
        let held = (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            stubs::_selTeamNumber,
            cups::g_worldCups.seasons,
        );
        let names = (
            text_at(contest_name(), NAME_ROOM),
            text_at(contest_short(), SHORT_ROOM),
        );
        stubs::WORLD = stubs::WORLD_2627;
        stubs::WORLD_2627_TABLES = true;
        stubs::_selTeamNumber = setup.club;
        cups::g_worldCups.seasons = setup.seasons;
        league_playoffs::reset();
        playoffs::g_promedio = std::mem::zeroed();
        write_text(contest_name(), NAME_ROOM, &[]);
        write_text(contest_short(), SHORT_ROOM, &[]);
        zero();
        let result = match &setup.op {
            MakeOp::Make {
                tables,
                play_off,
                stage,
            } => {
                let rows: Vec<Vec<playoffs::sr_row>> = tables
                    .iter()
                    .map(|(_, rows)| {
                        rows.iter()
                            .map(|&[team, glob, won, gf, ga, pts]| playoffs::sr_row {
                                team,
                                glob,
                                won,
                                gf,
                                ga,
                                pts,
                            })
                            .collect()
                    })
                    .collect();
                let pointers: Vec<*const playoffs::sr_row> =
                    rows.iter().map(|rows| rows.as_ptr()).collect();
                let divisions: Vec<i32> = tables.iter().map(|&(division, _)| division).collect();
                let counts: Vec<i32> = rows
                    .iter()
                    .map(|rows| i32::try_from(rows.len()).expect("32 rows"))
                    .collect();
                let call: MakeBuilder = std::mem::transmute(k_make_ex_address());
                call(
                    setup.country,
                    i32::try_from(tables.len()).expect("a few tables"),
                    divisions.as_ptr(),
                    pointers.as_ptr(),
                    counts.as_ptr(),
                    *play_off,
                    *stage,
                )
            }
            MakeOp::Club {
                division,
                own,
                seasons,
            } => {
                EARLY_SEASONS = seasons.clone();
                let own: Vec<TableRow> = own.iter().map(table_row).collect();
                let mut count = 0;
                let all = stubs::World_LeaguePlayoffs(&raw mut count);
                let rules = (0..usize::try_from(count).unwrap_or(0))
                    .map(|index| all.add(index))
                    .find(|&rules| (*rules).country == setup.country)
                    .expect("the league's rules");
                let call: ClubBuilder = std::mem::transmute(spec_playoff_address());
                call(
                    rules,
                    *division,
                    own.as_ptr(),
                    i32::try_from(own.len()).expect("32 rows"),
                )
            }
        };
        let state = (&raw const playoff::upstream_g_worldPlayoff)
            .as_ref()
            .expect("a global");
        let count = usize::from(state.n).min(crate::world_playoff::ENTRANTS);
        let mut round = [[0u8; 3]; 16];
        for (index, slot) in round.iter_mut().enumerate() {
            *slot = [state.tieA[index], state.tieB[index], state.tieT[index]];
        }
        let made = Made {
            result,
            kind: state.kind,
            count: state.n,
            contest: [state.country, state.pidx, state.stage, state.season],
            entrants: (0..count)
                .map(|index| {
                    (
                        state.team[index],
                        state.glob[index],
                        state.prio[index],
                        state.pts[index],
                    )
                })
                .collect(),
            winners: state.tw,
            losers: state.tl,
            ties: state.ties,
            round,
            parts: [state.g0, state.skip, state.gend, state.more, state.week],
            early: early_of(state),
            names: (
                text_at(contest_name(), NAME_ROOM),
                text_at(contest_short(), SHORT_ROOM),
            ),
        };
        write_text(contest_name(), NAME_ROOM, &names.0);
        write_text(contest_short(), SHORT_ROOM, &names.1);
        zero();
        EARLY_SEASONS = Vec::new();
        league_playoffs::reset();
        (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            stubs::_selTeamNumber,
            cups::g_worldCups.seasons,
        ) = held;
        made
    }
}

/// A row of the setup's as world_playoff.c's `TableRow`.
fn table_row(setup: &TableRowSetup) -> TableRow {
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
}

/// `g_worldStageTitle` now.
fn titles() -> [TitleAfter; 3] {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { (&raw const playoff::upstream_g_worldStageTitle).as_ref() }
        .expect("a global")
        .map(|title| -> TitleAfter {
            (
                title.season,
                title.done,
                title.team,
                title.glob,
                title.clubResult,
                title.pidx1,
            )
        })
}

/// See [`crate::Oracle::world_playoff_knockout`].
pub(crate) fn knockout(setup: &KnockoutSetup, op: KnockoutOp) -> KnockoutAfter {
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's functions through their addresses, with their signatures, on the state just
    // written and the spec its accessor answers (a static table), their outputs within the
    // buffers' room; `s_pendStage`'s bytes within its struct.
    unsafe {
        let held = (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            stubs::_selTeamNumber,
        );
        stubs::WORLD = stubs::WORLD_2627;
        stubs::WORLD_2627_TABLES = true;
        stubs::_selTeamNumber = setup.club;
        zero();
        let kept = (&raw mut playoff::upstream_g_worldPlayoff)
            .as_mut()
            .expect("a global");
        kept.kind = SPEC_KIND;
        kept.n = setup.count;
        kept.country = setup.country;
        kept.pidx = setup.play_off;
        kept.stage = setup.stage;
        kept.season = setup.season;
        kept.team = setup.teams;
        kept.glob = setup.globals;
        kept.prio = setup.priorities;
        kept.pts = setup.points;
        kept.tw = setup.winners;
        kept.tl = setup.losers;
        kept.ties = setup.ties;
        for (index, [first, second, tie]) in setup.round.iter().copied().enumerate() {
            kept.tieA[index] = first;
            kept.tieB[index] = second;
            kept.tieT[index] = tie;
        }
        let pending = pending_stage().cast::<u8>();
        let held_pending = (
            pending.add(PENDING_ON).read(),
            pending.add(PENDING_PLAY_OFF).read(),
            pending.add(PENDING_COUNT).read(),
        );
        pending.add(PENDING_ON).write(0);
        pending.add(PENDING_PLAY_OFF).write(setup.kept.unwrap_or(0));
        pending
            .add(PENDING_COUNT)
            .write(if setup.kept.is_some() { KEPT_ROWS } else { 0 });
        if let Some(spec) = &setup.spec {
            stubs::set_league_playoffs(Some(&[(setup.country, spec.clone())]));
        }
        let spec = playoffs::LeaguePlayoffs_SpecAt(setup.country, i32::from(setup.play_off));
        let (result, list) = if spec.is_null() {
            (NO_SPEC, Vec::new())
        } else {
            call(spec, op)
        };
        let state = (&raw const playoff::upstream_g_worldPlayoff)
            .as_ref()
            .expect("a global");
        let mut round = [[0u8; 3]; 16];
        for (index, slot) in round.iter_mut().enumerate() {
            *slot = [state.tieA[index], state.tieB[index], state.tieT[index]];
        }
        let titles = titles();
        let after = KnockoutAfter {
            result,
            list,
            winners: state.tw,
            losers: state.tl,
            ties: state.ties,
            round,
            titles,
            pending: (
                pending.add(PENDING_ON).read(),
                pending.add(PENDING_PLAY_OFF).read(),
            ),
        };
        pending.add(PENDING_ON).write(held_pending.0);
        pending.add(PENDING_PLAY_OFF).write(held_pending.1);
        pending.add(PENDING_COUNT).write(held_pending.2);
        stubs::set_league_playoffs(None);
        zero();
        (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            stubs::_selTeamNumber,
        ) = held;
        after
    }
}

/// `op` called over the state written, `spec` the contest's: its return and the list it wrote.
///
/// # Safety
///
/// The lock's holder owns the renamed globals; `spec` is a play-off's bytes.
unsafe fn call(spec: *const u8, op: KnockoutOp) -> (i32, Vec<i32>) {
    // SAFETY: the caller's; each function through its address with its signature, its outputs
    // within the buffers' room.
    unsafe {
        match op {
            KnockoutOp::Games => {
                let games: unsafe extern "C" fn(*const u8, *mut u8, *mut u8) -> i32 =
                    std::mem::transmute(k_games_address());
                let (mut rounds, mut numbers) = ([0u8; GAMES], [0u8; GAMES]);
                let count = games(spec, rounds.as_mut_ptr(), numbers.as_mut_ptr());
                let written = usize::try_from(count).unwrap_or(0).min(GAMES);
                let list = rounds[..written]
                    .iter()
                    .chain(&numbers[..written])
                    .map(|&byte| i32::from(byte))
                    .collect();
                (count, list)
            }
            KnockoutOp::Members(round) => {
                let members: unsafe extern "C" fn(*const u8, i32, *mut i32) -> i32 =
                    std::mem::transmute(k_members_address());
                let mut written = [NO_SPEC; MEMBERS];
                let result = members(spec, round, written.as_mut_ptr());
                let list = written
                    .iter()
                    .copied()
                    .take_while(|&member| member != NO_SPEC)
                    .collect();
                (result, list)
            }
            KnockoutOp::Build(game) => {
                let build: unsafe extern "C" fn(*const u8, i32, i32) -> i32 =
                    std::mem::transmute(k_build_address());
                (build(spec, game, 0), Vec::new())
            }
            KnockoutOp::Waiting(round) => {
                let waiting: unsafe extern "C" fn(*const u8, i32, *mut u8) -> i32 =
                    std::mem::transmute(k_waiting_address());
                let mut byes = [0u8; BYES];
                let count = waiting(spec, round, byes.as_mut_ptr());
                let written = usize::try_from(count).unwrap_or(0).min(BYES);
                (
                    count,
                    byes[..written].iter().map(|&bye| i32::from(bye)).collect(),
                )
            }
            KnockoutOp::ClubResult => {
                let result: unsafe extern "C" fn() -> i32 =
                    std::mem::transmute(k_club_res_address());
                (result(), Vec::new())
            }
            KnockoutOp::Done => {
                let done: unsafe extern "C" fn() = std::mem::transmute(k_done_address());
                done();
                (0, Vec::new())
            }
        }
    }
}
