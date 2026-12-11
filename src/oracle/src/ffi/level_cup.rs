//! src/world_cupd.c, a world's level cup (M8 #6e1), compiled with its functions renamed
//! `upstream_*` (the stubs of their names answer the other units: 1996-97's game, none). A test
//! runs upstream's ([`apply`]) in World 2026-27: `World_CupD` its baked table while it plays, the
//! career around it the test's; the cup's calls into the career's slots are renamed too, and
//! recorded here (a slot's contest set, its calendar's entries retired) or answered (the season's
//! names a scratch record, the slot's game in the season's list the test's).

use std::ffi::{CStr, c_char, c_void};
use std::sync::Mutex;

use super::bindings::career_season_info_c::{_seasonInformationsArray, SeasonInformations};
use super::bindings::diy_competition_c as diy;
use super::bindings::swos_amiga_data_imports_c as data;
use super::bindings::swos_data_typed_stubs_c as typed;
use super::bindings::team_pool_c as pool;
use super::bindings::world_cupd_c as cupd;
use super::bindings::world_cups_c as cups;
use super::bindings::world_data_c::{self, CompetitionCup};
use super::stubs;
use crate::level_cup::{
    ARRIVAL_BYTES, CupDAnswer, CupDOp, CupDRaw, CupDRecord, CupDSession, CupDSetup, LeagueCupSlot,
    PlayOffsSlot, SIDES, SLOT_CLUBS, SLOTS, TIES,
};

unsafe extern "C" {
    /// The address of `s_rec` (`CompetitionCup`).
    #[link_name = "oracle_static_world_cupd_s_rec"]
    pub(super) fn tie_record() -> *mut c_void;
    /// The address of `s_cup64` (`CompetitionCup`, then 32 more clubs).
    #[link_name = "oracle_static_world_cupd_s_cup64"]
    pub(super) fn round_of_64_record() -> *mut c_void;
    /// The address of `s_end` (`sr_cupd_end`).
    #[link_name = "oracle_static_world_cupd_s_end"]
    fn season_end() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_world_cupd_s_end"]
    fn season_end_size() -> usize;
    /// The address of `s_ranked` (`uint8_t`).
    #[link_name = "oracle_static_world_cupd_s_ranked"]
    fn ranked() -> *mut c_void;
}

/// A record's clubs' first byte: past the header, the round rules and the two names.
const CLUBS_AT: usize = std::mem::offset_of!(CompetitionCup, teamSeedList);

/// A club's bytes in a record's list (`TeamId`).
const CLUB_LEN: usize = 2;

/// The clubs of a cup's list (`CompetitionCup.teamSeedList[32]`).
const CONTEST_CLUBS: usize = 32;

/// The play-offs' slot (`Career_SlotInCalendar`'s slot).
const PLAY_OFFS_SLOT: u8 = 4;

/// A key cache entry's sort key (`TeamSelectionKeyCacheEntry.sortKey`).
const SORT_KEY_AT: usize = 1;

/// The scratch bytes another contest's record and the season's names are (ample for either).
const SCRATCH_LEN: usize = 4096;

/// What a test of upstream's level cup sets the stubs to answer.
#[derive(Debug, Default)]
struct Playing {
    /// A test runs upstream's cup.
    on: bool,
    /// A decided tie of another world's cup gives way in the play-offs' slot.
    giving_way: bool,
    /// The play-offs' slot's game is in the season's list.
    slot_in_calendar: bool,
    /// The slots set, in turn.
    set: Vec<(u16, CupDRecord)>,
    /// The slots retired, in turn.
    retired: Vec<u8>,
    /// The season's record's row (`GetCurrentSeasonPointer`), none a scratch record.
    season_row: Option<i32>,
}

/// The test's settings and the calls recorded.
static PLAYING: Mutex<Playing> = Mutex::new(Playing {
    on: false,
    giving_way: false,
    slot_in_calendar: false,
    set: Vec::new(),
    retired: Vec::new(),
    season_row: None,
});

/// Another contest's record (its pointer only compared) and the season's names' record.
static mut SCRATCH: [u64; SCRATCH_LEN / 8] = [0; SCRATCH_LEN / 8];

/// The settings, locked.
fn playing() -> std::sync::MutexGuard<'static, Playing> {
    PLAYING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// World 2026-27's level cup while a test runs upstream's, else none (`World_CupD`).
pub(super) fn world_cupd() -> *const c_void {
    if !playing().on {
        return std::ptr::null();
    }
    // SAFETY: plain reads and writes of a global the lock's holder owns, the world put back; the
    // accessor returns its static table.
    unsafe {
        let world = stubs::WORLD;
        stubs::WORLD = stubs::WORLD_2627;
        let cup = world_data_c::WorldData2627_CupD();
        stubs::WORLD = world;
        cup.cast()
    }
}

/// Whether a decided tie of another world's cup gives way in the play-offs' slot.
pub(super) fn giving_way() -> bool {
    let playing = playing();
    playing.on && playing.giving_way
}

/// A test of another world's cup begins: a decided tie of another cup giving way or not, the
/// season's record the career's row `season_row`, the career's slot calls recorded.
pub(super) fn start(giving_way: bool, season_row: i32) {
    *playing() = Playing {
        on: true,
        giving_way,
        slot_in_calendar: false,
        set: Vec::new(),
        retired: Vec::new(),
        season_row: Some(season_row),
    };
}

/// The season's record the career's row `season_row` while a test plays.
pub(super) fn set_season_row(season_row: i32) {
    playing().season_row = Some(season_row);
}

/// The slots set and retired so far, in turn, taken.
pub(super) fn take_calls() -> (Vec<(u16, CupDRecord)>, Vec<u8>) {
    let mut playing = playing();
    (
        std::mem::take(&mut playing.set),
        std::mem::take(&mut playing.retired),
    )
}

/// The test over: the slots set and retired, in turn.
pub(super) fn finish() -> (Vec<(u16, CupDRecord)>, Vec<u8>) {
    let mut playing = playing();
    let calls = (
        std::mem::take(&mut playing.set),
        std::mem::take(&mut playing.retired),
    );
    *playing = Playing::default();
    calls
}

/// Another contest's record (its address only compared).
pub(super) fn scratch() -> *mut u8 {
    (&raw mut SCRATCH).cast()
}

/// The cup's record at `comp`, its clubs as many as it states.
///
/// # Safety
///
/// `comp` is a cup's record, its list holding as many clubs as its header states.
pub(super) unsafe fn read_record(comp: *const u8) -> CupDRecord {
    // SAFETY: the caller's.
    unsafe { read_record_within(comp, usize::MAX) }
}

/// The clubs a record at `comp` holds at most: a cup's list's for the career club's contest's
/// record, else as many as any record states.
fn contest_room(comp: *mut u8) -> usize {
    if comp == super::world_playoff::slot::contest_record() {
        CONTEST_CLUBS
    } else {
        usize::MAX
    }
}

/// [`read_record`], its clubs `room` at most.
///
/// # Safety
///
/// `comp` is a cup's record, its list holding as many clubs as its header states, or `room`.
unsafe fn read_record_within(comp: *const u8, room: usize) -> CupDRecord {
    // SAFETY: the caller's; the names are compiled strings.
    unsafe {
        let record = comp.cast::<CompetitionCup>().read_unaligned();
        let header = record.header;
        let competition = header.comp;
        let names = record.name;
        let name = |text: *mut c_char| {
            if text.is_null() {
                Vec::new()
            } else {
                CStr::from_ptr(text).to_bytes().to_vec()
            }
        };
        let teams = usize::try_from(header.teams).unwrap_or(0).min(room);
        let clubs = (0..teams)
            .map(|at| {
                let club = comp
                    .add(CLUBS_AT + at * CLUB_LEN)
                    .cast::<[u8; CLUB_LEN]>()
                    .read();
                u16::from_be_bytes(club)
            })
            .collect();
        CupDRecord {
            comp_id: competition.compId,
            team_number: competition.teamNumber,
            weeks: [competition.beginMonth, competition.endMonth],
            flags: [
                competition.isPlayoff,
                competition.reserved1,
                competition.reserved2,
                competition.seedReorderFlag,
            ],
            header: [header.teams, header.awayGoalsMode, header.roundStringBase],
            round_rules: record.roundRuleFlags,
            names: [name(names[0]), name(names[1])],
            clubs,
        }
    }
}

/// A slot's calendar entries retired (src/career_teams.c `Career_RetireSlotCalendarEntries`, the
/// cup's call): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_Career_RetireSlotCalendarEntries(slot: u8) {
    playing().retired.push(slot);
}

/// A slot's contest set (src/career_status.c `Career_SetCurrentCompetitionSlot`, the cup's call):
/// recorded with its record.
///
/// # Safety
///
/// `comp` is one of the cup's records.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn upstream_Career_SetCurrentCompetitionSlot(
    comp: *mut u8,
    slot: u16,
    _division: u16,
    _selected: u16,
) {
    // SAFETY: the caller's; the career club's contest's record (src/world_playoff.c's `s_rec`)
    // holds the 32 clubs of a cup's list, its places a bracket's (64 at most): its list read.
    let record = unsafe { read_record_within(comp, contest_room(comp)) };
    playing().set.push((slot, record));
    if super::slot_cups::together() {
        // SAFETY: plain writes of globals the lock's holder owns, as upstream's setter's.
        unsafe { super::slot_cups::set_slot(comp, slot) };
    }
}

/// A slot's state loaded from its buffer (src/career_teams.c, the cup's call): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_Career_LoadCompetitionSlotStateFromBuffer(_slot: *mut u8) {
}

/// A slot's state stored into its buffer (src/career_teams.c, the cup's call): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_Career_StoreCompetitionSlotStateToBuffer(_slot: *mut u8) {}

/// The teams' selection's pointers (src/diy_competition.c, the cup's call): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_DIY_BuildTeamSelectionPointerCache() {}

/// A contest's progress (src/diy_competition.c, the cup's call): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_DIY_UpdateCompetitionProgressOrAdvanceSlot(
    _block: *mut u8,
) {
}

/// A tie's teams appended to the selection (src/career_teams.c, the cup's call): none here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_AppendTeamsToSelectionFromTmdOrTeamFile(
    _out: *mut u16,
    _teams: *mut u16,
    _count: u16,
) {
}

/// The season's record (src/statistics.c `GetCurrentSeasonPointer`, a cup's call): the career's
/// row a test sets (its address only, past the rows either way), else a scratch one, its names
/// written and not read.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_GetCurrentSeasonPointer() -> *mut u8 {
    match playing().season_row {
        Some(row) => (&raw mut _seasonInformationsArray)
            .cast::<SeasonInformations>()
            .wrapping_offset(isize::try_from(row).expect("a row"))
            .cast(),
        None => scratch(),
    }
}

/// Whether a slot's game is in the season's list (src/career_teams.c `Career_SlotInCalendar`, the
/// cup's call): the play-offs' slot's as the test sets it.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_Career_SlotInCalendar(slot: u8) -> i32 {
    i32::from(slot == PLAY_OFFS_SLOT && playing().slot_in_calendar)
}

/// `state` written as upstream's `g_worldCupD`.
pub(super) fn write_cup(state: &CupDRaw) {
    assert_eq!(state.results.len(), TIES, "the ties' results");
    assert_eq!(state.hosts.len(), TIES, "the ties' hosts");
    assert_eq!(state.sides.len(), SIDES, "the drawn rounds' sides");
    // SAFETY: plain writes to a global the lock's holder owns.
    let cup = unsafe { (&raw mut cupd::g_worldCupD).as_mut() }.expect("a global");
    cup.season = state.season;
    cup.round = state.round;
    cup.drawn = state.drawn;
    cup.res.copy_from_slice(&state.results);
    cup.home.copy_from_slice(&state.hosts);
    cup.sd = state.drawn_ties;
    cup.built = state.built;
    cup.bt = state.built_tie;
    [cup.d1, cup.d2] = state.weeks;
    cup.legs = state.legs;
    [cup.teamA, cup.teamB] = state.teams;
    cup.gen_ = state.generated;
    cup.np = state.preliminary;
    cup.side.copy_from_slice(&state.sides);
    cup.slot2 = state.slot2;
}

/// Upstream's `g_worldCupD` read.
pub(super) fn read_cup() -> CupDRaw {
    // SAFETY: a plain read of a global the lock's holder owns.
    let cup = unsafe { (&raw const cupd::g_worldCupD).read() };
    CupDRaw {
        season: cup.season,
        round: cup.round,
        drawn: cup.drawn,
        results: cup.res.to_vec(),
        hosts: cup.home.to_vec(),
        drawn_ties: cup.sd,
        built: cup.built,
        built_tie: cup.bt,
        weeks: [cup.d1, cup.d2],
        legs: cup.legs,
        teams: [cup.teamA, cup.teamB],
        generated: cup.gen_,
        preliminary: cup.np,
        sides: cup.side.to_vec(),
        slot2: cup.slot2,
    }
}

/// `state` and `session` written as upstream's.
pub(super) fn write_state(state: &CupDRaw, session: &CupDSession) {
    assert_eq!(session.last_division.len(), SLOTS, "the slots' divisions");
    assert_eq!(session.place.len(), SLOTS, "the slots' places");
    assert_eq!(session.arrival.len(), ARRIVAL_BYTES, "the arrivals");
    write_cup(state);
    // SAFETY: plain writes to globals the lock's holder owns; the accessors give the statics'
    // addresses, `s_end` its three arrays in turn (its size checked).
    unsafe {
        assert_eq!(season_end_size(), 2 * SLOTS + ARRIVAL_BYTES, "sr_cupd_end");
        let end = season_end().cast::<u8>();
        let bytes = [&session.last_division, &session.place, &session.arrival];
        let mut at = 0;
        for part in bytes {
            std::ptr::copy_nonoverlapping(part.as_ptr(), end.add(at), part.len());
            at += part.len();
        }
        ranked().cast::<u8>().write(session.ranked);
    }
}

/// Upstream's state and session read.
pub(super) fn read_state() -> (CupDRaw, CupDSession) {
    // SAFETY: plain reads of globals the lock's holder owns; the accessors give the statics'
    // addresses, `s_end` its three arrays in turn.
    let session = unsafe {
        let end = std::slice::from_raw_parts(season_end().cast::<u8>(), 2 * SLOTS + ARRIVAL_BYTES);
        CupDSession {
            last_division: end[..SLOTS].to_vec(),
            place: end[SLOTS..2 * SLOTS].to_vec(),
            arrival: end[2 * SLOTS..].to_vec(),
            ranked: ranked().cast::<u8>().read(),
        }
    };
    (read_cup(), session)
}

/// The career around the cup written as `setup` states.
///
/// # Safety
///
/// The lock is held.
pub(super) unsafe fn write_setup(setup: &CupDSetup) {
    stubs::set_second_files(&setup.second_files);
    let mut playing = playing();
    playing.on = true;
    playing.giving_way = setup.play_offs_slot == PlayOffsSlot::GivingWay;
    playing.slot_in_calendar = setup.slot_in_calendar;
    playing.set.clear();
    playing.retired.clear();
    drop(playing);
    // SAFETY: the caller's: plain writes to globals the lock's holder owns, within their sizes.
    unsafe {
        let country = usize::from(
            world_cupd()
                .cast::<world_data_c::WorldCupD>()
                .as_ref()
                .expect("World 2026-27's level cup")
                .country,
        );
        cups::g_worldCups.seasons = setup.seasons;
        data::_teamsCountryNumbers[country] = setup.country_base;
        let table = (&raw mut stubs::_diyLeagueSeasonStateTable).cast::<u8>();
        table.write_bytes(0, stubs::GLOBAL_TEAM_NUMBERS);
        for (global, &offset) in setup
            .offsets
            .iter()
            .enumerate()
            .take(stubs::GLOBAL_TEAM_NUMBERS)
        {
            table.add(global).write(offset.cast_unsigned());
        }
        pool::TeamPool_Reset();
        if let Some(map) = &setup.pool_map {
            let pools = &raw mut pool::g_teamPool;
            let state = &mut (*pools)[0];
            state.init = 1;
            state.country = u8::try_from(country).expect("a team file");
            state.queued = 0;
            state.map.copy_from_slice(map);
        }
        let [file, ordinal] = setup.career.to_be_bytes();
        diy::_careerTeam.team.countryNumber = file;
        diy::_careerTeam.team.teamOrdinal = ordinal;
        stubs::g_worldPlayoff.kind = u8::from(setup.world_playoff);
        let scratch = scratch();
        typed::_diyCompetitionPtr = match setup.play_offs_slot {
            PlayOffsSlot::Empty => std::ptr::null_mut(),
            PlayOffsSlot::Own => tie_record().cast(),
            PlayOffsSlot::GivingWay | PlayOffsSlot::Held => scratch,
        };
        typed::_tertiaryCompetitionPtr = match setup.league_cup_slot {
            LeagueCupSlot::Empty => std::ptr::null_mut(),
            LeagueCupSlot::Own => round_of_64_record().cast(),
            LeagueCupSlot::Held => scratch,
        };
        let contest = &raw mut diy::_diyCompetitionStart;
        let contest = &mut *contest;
        contest.base.field_2E = setup.comp_id;
        contest.base.__bindgen_anon_8.currentRoundIndex = setup.current_round;
        contest.cupTeamIds = [0; SLOT_CLUBS];
        for (slot, &team) in contest.cupTeamIds.iter_mut().zip(&setup.cup_teams) {
            *slot = u16::from_ne_bytes(team.to_be_bytes());
        }
        contest.teamGridPairings = [0; SLOT_CLUBS];
        for (slot, &pairing) in contest.teamGridPairings.iter_mut().zip(&setup.pairings) {
            *slot = pairing;
        }
        let cache = (&raw mut stubs::_teamSelectionKeyCache).cast::<u8>();
        stubs::_teamSelectionKeyCacheCount = u16::from(setup.first_key.is_some());
        cache.add(SORT_KEY_AT).write(setup.first_key.unwrap_or(0));
    }
}

/// The career put back: no test playing, the slots empty, the pools reset.
///
/// # Safety
///
/// The lock is held.
pub(super) unsafe fn clear_setup() {
    stubs::set_second_files(&[]);
    *playing() = Playing::default();
    // SAFETY: the caller's: plain writes to globals the lock's holder owns.
    unsafe {
        pool::TeamPool_Reset();
        stubs::g_worldPlayoff.kind = 0;
        typed::_diyCompetitionPtr = std::ptr::null_mut();
        typed::_tertiaryCompetitionPtr = std::ptr::null_mut();
        stubs::_teamSelectionKeyCacheCount = 0;
    }
}

/// Upstream's `op`.
///
/// # Safety
///
/// The cup, the career and the state are set.
unsafe fn call(op: CupDOp) -> i32 {
    // SAFETY: the caller's.
    unsafe {
        match op {
            CupDOp::Reset => {
                cupd::upstream_CupD_Reset();
                0
            }
            CupDOp::Step(week) => {
                cupd::upstream_CupD_Step(week);
                0
            }
            CupDOp::SeasonStart => {
                cupd::upstream_CupD_SeasonStart();
                0
            }
            CupDOp::TieDecided(team1, team2, second_won) => {
                cupd::upstream_CupD_TieDecided(team1, team2, second_won);
                0
            }
            CupDOp::InSlot4 => cupd::upstream_CupD_InSlot4(),
            CupDOp::RestoreSlot => {
                cupd::upstream_CupD_RestoreSlot();
                0
            }
            CupDOp::DecidedWeek => cupd::upstream_CupD_DecidedWeek(),
            CupDOp::RoundStringIndex(comp_id, round) => {
                cupd::upstream_CupD_RoundStringIndex(comp_id, round)
            }
            CupDOp::ArrangeNextRound => {
                cupd::upstream_CupD_ArrangeNextRound();
                0
            }
            CupDOp::KeepPlace(country, division, team, place, clubs) => {
                cupd::upstream_CupD_KeepPlace(country, division, team, place, clubs);
                0
            }
            CupDOp::NoteArrival(country, slot) => {
                cupd::upstream_CupD_NoteArrival(country, slot);
                0
            }
            CupDOp::Member(file, ordinal) => cupd::upstream_CupD_Member(file, ordinal),
        }
    }
}

/// See [`crate::Oracle::level_cup`].
pub(crate) fn apply(
    setup: &CupDSetup,
    (state, session): (&CupDRaw, &CupDSession),
    op: CupDOp,
) -> (CupDAnswer, CupDRaw, CupDSession) {
    write_state(state, session);
    // SAFETY: the oracle's lock is held by the caller (`Oracle`); the setup and the state are
    // written within their sizes, the cup World 2026-27's table.
    unsafe {
        write_setup(setup);
        let number = call(op);
        let (state, session) = read_state();
        let league_cup = (typed::_tertiaryCompetitionPtr == round_of_64_record().cast())
            .then(|| read_record(round_of_64_record().cast_const().cast()));
        let play_offs = (typed::_diyCompetitionPtr == tie_record().cast())
            .then(|| read_record(tie_record().cast_const().cast()));
        let contest = &raw const diy::_diyCompetitionStart;
        let pairings = (*contest).teamGridPairings.to_vec();
        let (set, retired) = {
            let mut playing = playing();
            (
                std::mem::take(&mut playing.set),
                std::mem::take(&mut playing.retired),
            )
        };
        clear_setup();
        (
            CupDAnswer {
                number,
                set,
                retired,
                pairings,
                league_cup,
                play_offs,
            },
            state,
            session,
        )
    }
}
