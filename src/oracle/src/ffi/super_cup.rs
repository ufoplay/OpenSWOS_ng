//! src/world_supercup.c, a world's Super Cups (M8 #6e3b), compiled with its functions and its
//! state renamed `upstream_*` (the stubs of their names answer the other units: none). A test
//! runs upstream's ([`apply`]) in World 2026-27: `World_SuperCups` its baked table while it
//! plays, the career around it the test's; the cups' calls into the career's slots are recorded
//! as the level cup's ([`super::level_cup`]); the season end's top table is the test's
//! (`LeaguePlayoffs_TopTable`, renamed), and so are the other world cups' answers about the
//! play-offs' slot (`CupD_InSlot4`, `Ic2026_InSlot4`, `CupD_DecidedWeek`: the oracle's stubs).

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::Mutex;

use super::bindings::career_team_buffers_c as buffers;
use super::bindings::diy_competition_c as diy;
use super::bindings::league_playoffs_c as playoffs;
use super::bindings::swos_data_typed_stubs_c as typed;
use super::bindings::world_cups_c as cups;
use super::bindings::world_data_c;
use super::bindings::world_supercup_c as sc;
use super::level_cup;
use super::stubs;
use crate::super_cup::{
    KeptRaw, SUPER_CUPS, SuperCupAnswer, SuperCupOp, SuperCupRaw, SuperCupSetup, SuperCupSlot,
    WINNERS,
};

unsafe extern "C" {
    /// The address of `s_rec` (`CompetitionCup`).
    #[link_name = "oracle_static_world_supercup_s_rec"]
    pub(super) fn tie_record() -> *mut c_void;
}

/// A club's career game (`_gameType` 4).
const CAREER_GAME: u16 = 4;

/// Another world cup's tie in the play-offs' slot, decided (`CupD_InSlot4`, `Ic2026_InSlot4`:
/// 1) or still to play (2).
const IN_SLOT_DECIDED: i32 = 1;

/// See [`IN_SLOT_DECIDED`].
const IN_SLOT_LIVE: i32 = 2;

/// The career club's record's first bytes: its file and ordinal (`TeamFile`'s `countryNumber`,
/// `teamOrdinal`).
const CLUB_ID: usize = 2;

/// A key cache entry's sort key (`TeamSelectionKeyCacheEntry.sortKey`).
const SORT_KEY_AT: usize = 1;

/// What a test of upstream's Super Cups sets the stubs to answer.
#[derive(Debug, Default)]
struct Playing {
    /// A test runs upstream's cups.
    on: bool,
    /// `CupD_InSlot4`'s answer.
    level_cup: i32,
    /// `CupD_DecidedWeek`'s.
    level_cup_week: i32,
    /// `Ic2026_InSlot4`'s.
    first_season_cup: i32,
    /// `LeaguePlayoffs_TopTable`'s table.
    top_table: Vec<u16>,
}

/// The test's settings.
static PLAYING: Mutex<Playing> = Mutex::new(Playing {
    on: false,
    level_cup: 0,
    level_cup_week: 0,
    first_season_cup: 0,
    top_table: Vec::new(),
});

/// The settings, locked.
fn playing() -> std::sync::MutexGuard<'static, Playing> {
    PLAYING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// World 2026-27's Super Cups while a test runs upstream's, else none (`World_SuperCups`).
///
/// # Safety
///
/// `count` is null or the caller's count.
pub(super) unsafe fn world_super_cups(count: *mut i32) -> *const c_void {
    let mut cups = 0;
    let table = if playing().on {
        // SAFETY: plain reads and writes of a global the lock's holder owns, the world put
        // back; the accessor returns its static table and writes its count.
        unsafe {
            let world = stubs::WORLD;
            stubs::WORLD = stubs::WORLD_2627;
            let table = world_data_c::WorldData2627_SuperCups(&raw mut cups);
            stubs::WORLD = world;
            table.cast()
        }
    } else {
        std::ptr::null()
    };
    if !count.is_null() {
        // SAFETY: the caller's count.
        unsafe { count.write(cups) };
    }
    table
}

/// A test of the world's cups together begins: `World_SuperCups` the baked table, no top table.
pub(super) fn begin() {
    *playing() = Playing {
        on: true,
        ..Playing::default()
    };
}

/// The top division's final table `LeaguePlayoffs_TopTable` answers (another unit's test's).
pub(super) fn set_top_table(table: Vec<u16>) {
    playing().top_table = table;
}

/// The test over.
pub(super) fn end() {
    *playing() = Playing::default();
}

/// `CupD_InSlot4`'s answer while a test runs upstream's Super Cups, else none (0).
pub(super) fn level_cup_in_slot() -> i32 {
    playing().level_cup
}

/// `CupD_DecidedWeek`'s.
pub(super) fn level_cup_decided_week() -> i32 {
    playing().level_cup_week
}

/// `Ic2026_InSlot4`'s.
pub(super) fn first_season_cup_in_slot() -> i32 {
    playing().first_season_cup
}

/// The top division's final table's team words, `cap` at most (src/league_playoffs.c
/// `LeaguePlayoffs_TopTable`, the cups' call): the test's.
///
/// # Safety
///
/// `teams` holds `cap` words.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn upstream_LeaguePlayoffs_TopTable(
    teams: *mut u16,
    cap: i32,
) -> i32 {
    let playing = playing();
    let count = playing
        .top_table
        .len()
        .min(usize::try_from(cap).unwrap_or(0));
    // SAFETY: the caller's room, `count` within it.
    unsafe { teams.copy_from_nonoverlapping(playing.top_table.as_ptr(), count) };
    i32::try_from(count).expect("a few")
}

/// The state read.
pub(super) fn read_state() -> SuperCupRaw {
    // SAFETY: a plain read of a global the lock's holder owns.
    let state = unsafe { sc::upstream_g_worldSuperCup };
    SuperCupRaw {
        kept: state
            .kept
            .iter()
            .map(|kept| KeptRaw {
                season: kept.season,
                clubs: kept.n,
                table: kept.table,
                cup_season: kept.cupSeason,
                cup: kept.cup,
            })
            .collect(),
        hold_season: state.holdSeason,
        hold: state.hold,
        season: state.season,
        entry: state.entry,
        round: state.round,
        won: state.won,
        other: state.other,
        winner: state.winner,
        u_season: state.uSeason,
        u_state: state.uState,
        u_won: state.uWon,
        u_winner: state.uWinner,
        built: state.built,
        is_final: state.final_,
        week: state.week,
        teams: [state.teamA, state.teamB],
        last: state.last,
    }
}

/// The state written.
pub(super) fn write_state(raw: &SuperCupRaw) {
    assert_eq!(raw.kept.len(), SUPER_CUPS, "the kept clubs");
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe {
        let state = &raw mut sc::upstream_g_worldSuperCup;
        let state = &mut *state;
        for (kept, raw) in state.kept.iter_mut().zip(&raw.kept) {
            kept.season = raw.season;
            kept.n = raw.clubs;
            kept.table = raw.table;
            kept.cupSeason = raw.cup_season;
            kept.cup = raw.cup;
        }
        state.holdSeason = raw.hold_season;
        state.hold = raw.hold;
        state.season = raw.season;
        state.entry = raw.entry;
        state.round = raw.round;
        state.won = raw.won;
        state.other = raw.other;
        state.winner = raw.winner;
        state.uSeason = raw.u_season;
        state.uState = raw.u_state;
        state.uWon = raw.u_won;
        state.uWinner = raw.u_winner;
        state.built = raw.built;
        state.final_ = raw.is_final;
        state.week = raw.week;
        [state.teamA, state.teamB] = raw.teams;
        state.last = raw.last;
    }
}

/// A C string's bytes, none for null.
///
/// # Safety
///
/// `text` is null or a C string.
unsafe fn text(text: *const c_char) -> Option<Vec<u8>> {
    // SAFETY: the caller's.
    (!text.is_null()).then(|| unsafe { CStr::from_ptr(text) }.to_bytes().to_vec())
}

/// What a call answered besides its number.
#[derive(Default)]
struct Answered {
    /// A text.
    text: Option<Vec<u8>>,
    /// Two names.
    names: Option<[Vec<u8>; 2]>,
    /// A winner written.
    winner: Option<u16>,
}

/// Upstream's `op`.
///
/// # Safety
///
/// The career is set.
unsafe fn call(op: &SuperCupOp) -> (i32, Answered) {
    let mut answered = Answered::default();
    // SAFETY: the caller's; the texts live through their calls, the answers are the cups'
    // compiled strings.
    let number = unsafe {
        match op {
            SuperCupOp::Reset => {
                sc::upstream_SuperCup_Reset();
                0
            }
            &SuperCupOp::TableEnded(country) => {
                sc::upstream_SuperCup_TableEnded(country);
                0
            }
            &SuperCupOp::CupEnded(country, winner, finalist) => {
                sc::upstream_SuperCup_CupEnded(country, winner, finalist);
                0
            }
            &SuperCupOp::HoldersEnded(cl, el, ecl) => {
                sc::upstream_SuperCup_HoldersEnded(cl, el, ecl);
                0
            }
            SuperCupOp::SeasonStart => {
                sc::upstream_SuperCup_SeasonStart();
                0
            }
            &SuperCupOp::Step(week) => {
                sc::upstream_SuperCup_Step(week);
                0
            }
            &SuperCupOp::TieDecided(team1, team2, second_won) => {
                sc::upstream_SuperCup_TieDecided(team1, team2, second_won);
                0
            }
            SuperCupOp::UefaTie => sc::upstream_SuperCup_UefaTie(),
            SuperCupOp::InSlot4 => sc::upstream_SuperCup_InSlot4(),
            SuperCupOp::RestoreSlot => {
                sc::upstream_SuperCup_RestoreSlot();
                0
            }
            &SuperCupOp::RowNames(top, bottom) => {
                let names = sc::upstream_SuperCup_RowNames(top, bottom);
                if !names.is_null() {
                    let [long, short] = names.cast::<[*mut c_char; 2]>().read();
                    answered.names = Some([
                        text(long).unwrap_or_default(),
                        text(short).unwrap_or_default(),
                    ]);
                }
                0
            }
            &SuperCupOp::RoundStringIndex(comp_id) => {
                sc::upstream_SuperCup_RoundStringIndex(comp_id)
            }
            &SuperCupOp::RecordLine(uefa) => {
                answered.text = text(sc::upstream_SuperCup_RecordLine(uefa));
                0
            }
            SuperCupOp::RecordKind(line) => {
                let line = CString::new(line.clone()).expect("no zero byte");
                sc::upstream_SuperCup_RecordKind(line.as_ptr())
            }
            SuperCupOp::WinnersLine => {
                let mut winner = 0;
                let line = sc::upstream_SuperCup_WinnersLine(&raw mut winner);
                answered.text = text(line);
                answered.winner = (!line.is_null()).then_some(winner);
                0
            }
            SuperCupOp::Load(raw) => {
                write_state(raw);
                0
            }
        }
    };
    (number, answered)
}

/// See [`crate::Oracle::super_cup`].
pub(crate) fn apply(setup: &SuperCupSetup, op: &SuperCupOp) -> SuperCupAnswer {
    level_cup::start(false, 0);
    let (level_cup, level_cup_week, first_season_cup) = match setup.slot {
        SuperCupSlot::LevelCup { decided, week } => (
            if decided {
                IN_SLOT_DECIDED
            } else {
                IN_SLOT_LIVE
            },
            week,
            0,
        ),
        SuperCupSlot::FirstSeasonCup { decided } => (
            0,
            0,
            if decided {
                IN_SLOT_DECIDED
            } else {
                IN_SLOT_LIVE
            },
        ),
        SuperCupSlot::Empty | SuperCupSlot::Own | SuperCupSlot::Held => (0, 0, 0),
    };
    *playing() = Playing {
        on: true,
        level_cup,
        level_cup_week,
        first_season_cup,
        top_table: setup.top_table.clone(),
    };
    assert!(setup.winners.entries.len() <= WINNERS, "the page's entries");
    // SAFETY: the oracle's lock is held by the caller (`Oracle`); plain writes and reads of
    // globals it owns, each put back; the records are the cups'.
    let answer = unsafe {
        let before = (
            stubs::WORLD,
            stubs::_gameType,
            stubs::_isNationalSelector,
            cups::g_worldCups.seasons,
            stubs::_teamSelectionKeyCacheCount,
            stubs::_teamSelectionKeyCache[SORT_KEY_AT],
            playoffs::g_leagueWinners,
        );
        let career = (&raw mut buffers::_careerTeam).cast::<[u8; CLUB_ID]>();
        let club = career.read();
        stubs::WORLD = stubs::WORLD_2627;
        stubs::_gameType = if setup.career_game { CAREER_GAME } else { 0 };
        stubs::_isNationalSelector = u16::from(setup.national_selector);
        cups::g_worldCups.seasons = setup.seasons;
        career.write(setup.club.to_be_bytes());
        stubs::g_worldPlayoff.kind = u8::from(setup.world_playoff);
        stubs::_teamSelectionKeyCacheCount = u16::from(setup.first_key.is_some());
        stubs::_teamSelectionKeyCache[SORT_KEY_AT] = setup.first_key.unwrap_or(0);
        let winners = &raw mut playoffs::g_leagueWinners;
        (*winners).season = setup.winners.season;
        (*winners).n = u8::try_from(setup.winners.entries.len()).expect("40 at most");
        for (entry, &(kind, index, team)) in (*winners).e.iter_mut().zip(&setup.winners.entries) {
            entry.type_ = kind;
            entry.idx = index;
            entry.team = team;
        }
        typed::_diyCompetitionPtr = match setup.slot {
            SuperCupSlot::Empty => std::ptr::null_mut(),
            SuperCupSlot::Own => tie_record().cast(),
            SuperCupSlot::LevelCup { .. }
            | SuperCupSlot::FirstSeasonCup { .. }
            | SuperCupSlot::Held => level_cup::scratch(),
        };
        let contest = &raw mut diy::_diyCompetitionStart;
        (*contest).base.field_2E = setup.comp_id;
        let (number, answered) = call(op);
        let restored = (*op == SuperCupOp::RestoreSlot
            && typed::_diyCompetitionPtr == tie_record().cast())
        .then(|| level_cup::read_record(tie_record().cast_const().cast()));
        let (set, retired) = level_cup::finish();
        typed::_diyCompetitionPtr = std::ptr::null_mut();
        stubs::g_worldPlayoff.kind = 0;
        career.write(club);
        (
            stubs::WORLD,
            stubs::_gameType,
            stubs::_isNationalSelector,
            cups::g_worldCups.seasons,
            stubs::_teamSelectionKeyCacheCount,
            stubs::_teamSelectionKeyCache[SORT_KEY_AT],
            playoffs::g_leagueWinners,
        ) = before;
        SuperCupAnswer {
            number,
            text: answered.text,
            names: answered.names,
            winner: answered.winner,
            set,
            retired,
            restored,
            state: read_state(),
        }
    };
    *playing() = Playing::default();
    answer
}
