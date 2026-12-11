//! src/conti_season.c, the season end's glue of a world's other confederations' cups (M8
//! #6h4a), compiled with its functions and its state renamed `upstream_*` (the stubs of their
//! names answer the other units). A test runs upstream's ([`run`]) over the engine's state
//! ([`super::conti`]): `World_ContiSpec` the test's spec, `World_ContiCups` World 2026-27's baked
//! table, `Ic2026_Winner` the test's while it runs; the season end's top table the Super Cups'
//! stub's ([`super::super_cup`]); the slot's calendar entries retired recorded as the level
//! cup's ([`super::level_cup`]), the contests set into the slot as the UEFA ties'
//! ([`super::uefa_qual`]); the season's record a scratch one, the leaving contest's line kept
//! over it recorded (`SeasonExtra_Freeze`, [`frozen`]).

use std::ffi::{CStr, c_char, c_void};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::bindings::career_season_info_c::SeasonInformations;
use super::bindings::conti_season_c as glue;
use super::bindings::diy_competition_c as diy;
use super::bindings::world_data_c;
use super::{conti, level_cup, stubs, super_cup, uefa_qual};
use crate::conti::{CUPS, ContiReply, ContiState, GROUP_LIST, LIST_ROOM, RECORD};
use crate::conti_season::{
    COUNTRY_RECORDS, Calendar, RecordBytes, SeasonAfter, SeasonCall, SeasonReply, SeasonStatics,
};

unsafe extern "C" {
    /// The address of `s_on` (`uint8_t`).
    #[link_name = "oracle_static_conti_season_s_on"]
    fn on() -> *mut c_void;
    /// The address of `s_tie` (`CompetitionCup`).
    #[link_name = "oracle_static_conti_season_s_tie"]
    fn tie() -> *mut c_void;
    /// The address of `s_tieWinner` (`uint16_t`).
    #[link_name = "oracle_static_conti_season_s_tieWinner"]
    fn tie_winner() -> *mut c_void;
    /// The address of `s_mainTie` (`uint8_t`).
    #[link_name = "oracle_static_conti_season_s_mainTie"]
    fn main_tie() -> *mut c_void;
    /// The address of `s_final` (`uint8_t`).
    #[link_name = "oracle_static_conti_season_s_final"]
    fn final_tie() -> *mut c_void;
    /// The address of `s_tieRank` (`uint8_t`).
    #[link_name = "oracle_static_conti_season_s_tieRank"]
    fn tie_rank() -> *mut c_void;
    /// The address of `s_tieFifa` (`uint8_t`).
    #[link_name = "oracle_static_conti_season_s_tieFifa"]
    fn tie_fifa() -> *mut c_void;
    /// The address of `s_gplace` (`uint8_t`).
    #[link_name = "oracle_static_conti_season_s_gplace"]
    fn group_place() -> *mut c_void;
    /// The address of `s_list` (`uint8_t[64]`).
    #[link_name = "oracle_static_conti_season_s_list"]
    fn list() -> *mut c_void;
    /// The address of `s_listOk` (`uint8_t`).
    #[link_name = "oracle_static_conti_season_s_listOk"]
    fn list_ok() -> *mut c_void;
    /// The address of `s_lp` (`u16[CT_NCUP][32]`).
    #[link_name = "oracle_static_conti_season_s_lp"]
    fn lists() -> *mut c_void;
    /// The address of `s_groups` (`CompetitionTournament`).
    #[link_name = "oracle_static_conti_season_s_groups"]
    fn groups() -> *mut c_void;
    /// The address of `s_knockout` (`CompetitionCup`).
    #[link_name = "oracle_static_conti_season_s_knockout"]
    fn knockout() -> *mut c_void;
    /// The address of `s_rank` (`uint8_t`).
    #[link_name = "oracle_static_conti_season_s_rank"]
    fn rank() -> *mut c_void;
    /// The address of `s_outCode` (`int8_t`).
    #[link_name = "oracle_static_conti_season_s_outCode"]
    fn out_code() -> *mut c_void;
}

/// A contest's type byte of a cup's record (`Competition.type`).
const CUP_TYPE: i8 = 1;

/// The European cups' slot's index of a tie (`CONTI_TIE_INDEX`).
const TIE_INDEX: u16 = 7;

/// A calendar entry's bytes here: its header alone (`TeamSelectionKeyCacheEntry`, no match
/// slots).
const ENTRY_LEN: usize = 10;

/// An entry's sort key (`sortKey`).
const SORT_KEY_AT: usize = 1;

/// An entry's stride (`entryStride`, host-native).
const STRIDE_AT: usize = 2;

/// A standings row's bytes (`DIYTeamStats`, the glue's `/ 18`).
const STANDINGS_ROW: u16 = 18;

/// The European cups' slot's place in the career's slots' table.
const EURO_SLOT: usize = 3;

/// The leaving contest's line in the scratch season's record (`strPtr3`): a name no cup has.
const LEAVING_LINE: &CStr = c"THE LEAVING CONTEST";

/// What a test of upstream's glue sets the stubs to answer, and what they record.
#[derive(Debug)]
struct Playing {
    /// A test runs upstream's glue.
    on: bool,
    /// The spec's address (`World_ContiSpec`).
    spec: usize,
    /// `Ic2026_Winner`'s answer.
    first_season_winner: u16,
    /// The codes `SeasonExtra_Freeze` was given.
    frozen: Vec<i8>,
}

/// The test's settings.
static PLAYING: Mutex<Playing> = Mutex::new(Playing {
    on: false,
    spec: 0,
    first_season_winner: 0,
    frozen: Vec::new(),
});

/// The settings, locked.
fn playing() -> MutexGuard<'static, Playing> {
    PLAYING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The other confederations' cups' spec (src/world_baked.c `World_ContiSpec`): the test's while
/// it runs upstream's glue, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_ContiSpec() -> *const u8 {
    let playing = playing();
    if playing.on {
        std::ptr::with_exposed_provenance(playing.spec)
    } else {
        std::ptr::null()
    }
}

/// The other confederations' cups' names and rounds (src/world_baked.c `World_ContiCups`): World
/// 2026-27's baked table while a test runs upstream's glue, else none.
///
/// # Safety
///
/// `count` is null or the caller's count.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn World_ContiCups(count: *mut i32) -> *const c_void {
    let mut cups = 0;
    let table = if playing().on {
        // SAFETY: plain reads and writes of a global the lock's holder owns, the world put
        // back; the accessor returns its static table and writes its count.
        unsafe {
            let world = stubs::WORLD;
            stubs::WORLD = stubs::WORLD_2627;
            let table = world_data_c::WorldData2627_ContiCups(&raw mut cups);
            stubs::WORLD = world;
            table.cast()
        }
    } else {
        std::ptr::null()
    };
    if !count.is_null() {
        // SAFETY: the caller's.
        unsafe { count.write(cups) };
    }
    table
}

/// The world's first season's cup's winner (src/ic2026.c `Ic2026_Winner`, the glue's call): the
/// test's while it runs upstream's glue, else none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Ic2026_Winner() -> u16 {
    let playing = playing();
    if playing.on {
        playing.first_season_winner
    } else {
        0
    }
}

/// A contest's line kept with `code` (`SeasonExtra_Freeze`'s call): recorded while a test runs
/// upstream's glue.
pub(super) fn frozen(code: i8) {
    let mut playing = playing();
    if playing.on {
        playing.frozen.push(code);
    }
}

/// The European cups' slot's contest in the career's slots' table
/// (`_careerCompetitionSlotPtrTable[3]`; the unit declares the table of no size).
fn euro_slot() -> *mut *mut u8 {
    (&raw mut glue::_careerCompetitionSlotPtrTable)
        .cast::<*mut u8>()
        .wrapping_add(EURO_SLOT)
}

/// A static's bytes zeroed.
///
/// # Safety
///
/// `address` is a static of `T`, the lock's holder's.
unsafe fn zero<T>(address: *mut c_void) {
    // SAFETY: the caller's.
    unsafe { address.cast::<u8>().write_bytes(0, size_of::<T>()) };
}

/// The glue's statics read.
fn statics() -> SeasonStatics {
    // SAFETY: plain reads of statics the lock's holder owns, each of its type.
    unsafe {
        SeasonStatics {
            on: on().cast::<u8>().read(),
            tie_winner: tie_winner().cast::<u16>().read(),
            main_tie: main_tie().cast::<u8>().read(),
            final_tie: final_tie().cast::<u8>().read(),
            tie_rank: tie_rank().cast::<u8>().read(),
            tie_fifa: tie_fifa().cast::<u8>().read(),
            group_place: group_place().cast::<u8>().read(),
            list: list().cast::<[u8; GROUP_LIST]>().read().to_vec(),
            list_ok: list_ok().cast::<u8>().read(),
            rank: rank().cast::<u8>().read(),
            out_code: out_code().cast::<i8>().read(),
            main_cup: glue::upstream_g_contiMainCup,
        }
    }
}

/// A text of a record's names, empty for none.
///
/// # Safety
///
/// `text` is null or a string.
unsafe fn text(text: *mut c_char) -> Vec<u8> {
    if text.is_null() {
        Vec::new()
    } else {
        // SAFETY: the caller's.
        unsafe { CStr::from_ptr(text) }.to_bytes().to_vec()
    }
}

/// The record at `record`, a cup's or a tournament's by its type byte.
///
/// # Safety
///
/// `record` is a cup's or a tournament's record, its names null or strings.
pub(crate) unsafe fn record_bytes(record: *const u8) -> RecordBytes {
    // SAFETY: the caller's; both records are plain-old-data, their header the first bytes.
    unsafe {
        let competition = record.cast::<glue::Competition>().read_unaligned();
        if competition.type_ == CUP_TYPE {
            let cup = record.cast::<glue::CompetitionCup>().read_unaligned();
            RecordBytes {
                header: std::slice::from_raw_parts(record, size_of::<glue::CompCupHeader>())
                    .to_vec(),
                round_rules: cup.roundRuleFlags.map(i8::cast_unsigned),
                names: [text(cup.name[0]), text(cup.name[1])],
                seeds: cup
                    .teamSeedList
                    .iter()
                    .map(|seed| [seed.countryNumber, seed.teamOrdinal])
                    .collect(),
            }
        } else {
            let tournament = record
                .cast::<glue::CompetitionTournament>()
                .read_unaligned();
            RecordBytes {
                header: std::slice::from_raw_parts(record, size_of::<glue::CompTournamentHeader>())
                    .to_vec(),
                round_rules: tournament.roundRuleFlags.map(i8::cast_unsigned),
                names: [text(tournament.name[0]), text(tournament.name[1])],
                seeds: tournament
                    .teamSeedList
                    .iter()
                    .map(|seed| [seed.countryNumber, seed.teamOrdinal])
                    .collect(),
            }
        }
    }
}

/// See [`crate::Oracle::conti_templates`].
pub(crate) fn templates() -> (RecordBytes, RecordBytes) {
    // SAFETY: upstream's compiled records, their names compiled strings.
    unsafe {
        (
            record_bytes((&raw const glue::_euroCup).cast()),
            record_bytes((&raw const glue::_cupWinnersCup).cast()),
        )
    }
}

/// The career club set (`_selTeamNumber`), none a national coach's career
/// (`_isNationalSelector`).
///
/// # Safety
///
/// The lock's holder owns the globals.
unsafe fn set_club(club: Option<u16>) {
    // SAFETY: the caller's.
    unsafe {
        stubs::_isNationalSelector = u16::from(club.is_none());
        stubs::_selTeamNumber = club.unwrap_or(0);
    }
}

/// The calendar set: an entry of each week, the current one's offset.
///
/// # Safety
///
/// The lock's holder owns the globals.
unsafe fn set_calendar(calendar: &Calendar) {
    let stride = u16::try_from(ENTRY_LEN).expect("an entry");
    // SAFETY: the caller's; the entries within the cache.
    unsafe {
        let cache = (&raw mut stubs::_teamSelectionKeyCache)
            .as_mut()
            .expect("a global");
        let (entries, _) = cache.as_chunks_mut::<ENTRY_LEN>();
        for (entry, &week) in entries.iter_mut().zip(&calendar.weeks) {
            entry.fill(0);
            entry[SORT_KEY_AT] = week;
            entry[STRIDE_AT..STRIDE_AT + 2].copy_from_slice(&stride.to_ne_bytes());
        }
        stubs::_teamSelectionKeyCacheCount =
            u16::try_from(calendar.weeks.len()).expect("a calendar");
        glue::_teamSelectionKeyCacheOffset =
            u16::try_from(calendar.current * ENTRY_LEN).expect("within the cache");
    }
}

/// The group stage under way written (`_diyCompetitionStart`): its id, shape, each place's row,
/// its standings row's team (a selected team's), matches played and points.
///
/// # Safety
///
/// The lock's holder owns the globals; a place's row is below 64.
unsafe fn set_groups(comp_id: u8, (groups, size): (u8, u8), places: &GroupPlaces<'_>) {
    // SAFETY: the caller's.
    unsafe {
        let contest = (&raw mut diy::_diyCompetitionStart)
            .as_mut()
            .expect("a global");
        contest.base.field_2E = comp_id;
        contest.base.matchPairsPerRound = i16::from(groups);
        contest.base.totalMatchesInRound = i16::from(size);
        let offsets = (&raw mut contest.matchData.league.teamEntryOffsets).cast::<u16>();
        let standings =
            (&raw mut contest.__bindgen_anon_2.leagueStandings).cast::<diy::DIYTeamStats>();
        let teams = (&raw mut diy::_selectedTeams).as_mut().expect("a global");
        for (place, &row) in places.rows.iter().enumerate() {
            offsets
                .add(place)
                .write_unaligned(u16::from(row) * STANDINGS_ROW);
            standings
                .add(usize::from(row))
                .write_unaligned(diy::DIYTeamStats {
                    teamSelOffset: i32::try_from(place).expect("a place"),
                    gamesPlayed: places.played[place],
                    wins: 0,
                    draws: 0,
                    losses: 0,
                    goalsFor: 0,
                    goalsAgainst: 0,
                    points: places.points[place],
                });
            let [country, ordinal] = places.teams[place].to_be_bytes();
            teams[place].team.countryNumber = country;
            teams[place].team.teamOrdinal = ordinal;
        }
    }
}

/// A group stage's places, as [`SeasonCall::GroupsEnding`]'s.
struct GroupPlaces<'a> {
    /// Each place's standings row.
    rows: &'a [u8],
    /// Each place's team.
    teams: &'a [u16],
    /// Each place's matches played.
    played: &'a [u16],
    /// Each place's points.
    points: &'a [u16],
}

/// The contest set into the slot by the call just made: the tie's, or the main round's (the
/// one written: both zeroed before the call).
///
/// # Safety
///
/// The lock's holder owns the statics.
unsafe fn selected(index: u16) -> RecordBytes {
    // SAFETY: the caller's; the statics are records, their names null or the table's strings.
    unsafe {
        if index == TIE_INDEX {
            return record_bytes(tie().cast());
        }
        let built = groups().cast::<glue::Competition>().read_unaligned();
        if built.compId == 0 {
            record_bytes(knockout().cast())
        } else {
            record_bytes(groups().cast())
        }
    }
}

/// `call` made, its answer.
///
/// # Safety
///
/// The lock's holder owns the globals and the statics; `slot` outlives the run.
unsafe fn make(
    call: &SeasonCall,
    slot: &mut diy::DIYCompetition,
) -> (SeasonReply, Option<ContiReply>) {
    let mut reply = SeasonReply::default();
    let mut engine = None;
    // SAFETY: the caller's; upstream's calls over the globals set, each buffer of the size the
    // call reads or writes.
    unsafe {
        zero::<glue::CompetitionTournament>(groups());
        zero::<glue::CompetitionCup>(knockout());
        let euro_slot = euro_slot();
        match call {
            SeasonCall::Engine(call) => engine = Some(conti::make(call)),
            SeasonCall::Reset => glue::upstream_Conti_Reset(),
            SeasonCall::Country { table, records } => {
                assert_eq!(
                    records.len(),
                    COUNTRY_RECORDS * RECORD,
                    "a country's records"
                );
                super_cup::set_top_table(table.clone());
                (&raw mut glue::_primaryQualifiedTeamGrids)
                    .cast::<u8>()
                    .copy_from_nonoverlapping(records.as_ptr(), records.len());
                glue::upstream_Conti_Country();
            }
            SeasonCall::SeasonEnd {
                club,
                seed,
                uefa_holder,
                first_season_winner,
            } => {
                set_club(*club);
                let seed = seed.to_le_bytes();
                (&raw mut glue::_primaryQualifiedTeamGrids)
                    .cast::<u8>()
                    .copy_from_nonoverlapping(seed.as_ptr(), seed.len());
                glue::_euroCupTitleHolderTeamId = *uefa_holder;
                playing().first_season_winner = *first_season_winner;
                glue::upstream_Conti_SeasonEnd();
            }
            SeasonCall::SeasonTie { club } => {
                set_club(*club);
                let mut index = 0;
                let record = glue::upstream_Conti_SeasonTie(&raw mut index);
                reply.contest = (!record.is_null()).then(|| (index, record_bytes(record)));
            }
            SeasonCall::RestoreTie {
                index,
                club,
                slot_comp_id,
                calendar,
            } => {
                set_club(*club);
                set_calendar(calendar);
                slot.field_2E = *slot_comp_id;
                euro_slot.write(std::ptr::from_mut(slot).cast());
                let record = glue::upstream_Conti_RestoreTie(*index);
                reply.contest = (!record.is_null()).then(|| (*index, record_bytes(record)));
            }
            SeasonCall::TieDecided {
                teams: (first, second, second_won),
                ids: (comp_id, copy_id),
                club,
            } => {
                stubs::_selTeamNumber = *club;
                diy::_diyCompetitionStart.base.field_2E = *comp_id;
                diy::_diyFileBufferCopy.header.field_2E = *copy_id;
                glue::upstream_Conti_TieDecided(*first, *second, i32::from(*second_won));
            }
            SeasonCall::GroupsEnding {
                club,
                comp_id,
                shape,
                rows,
                teams,
                played,
                points,
            } => {
                set_club(*club);
                set_groups(
                    *comp_id,
                    *shape,
                    &GroupPlaces {
                        rows,
                        teams,
                        played,
                        points,
                    },
                );
                let mut state = Box::new(std::mem::zeroed::<diy::DIYTournamentState>());
                glue::upstream_Conti_GroupsEnd(std::ptr::from_mut(&mut *state).cast(), 0);
            }
            SeasonCall::GroupsEnded { comp_id, order } => {
                diy::_diyCompetitionStart.base.field_2E = *comp_id;
                let mut state = Box::new(std::mem::zeroed::<diy::DIYTournamentState>());
                state.teamIndexOrder.copy_from_slice(&order[..GROUP_LIST]);
                glue::upstream_Conti_GroupsEnd(std::ptr::from_mut(&mut *state).cast(), 1);
                reply.order = state.teamIndexOrder.to_vec();
            }
            SeasonCall::Daily {
                club,
                slot: contest,
                calendar,
            } => {
                set_club(*club);
                set_calendar(calendar);
                euro_slot.write(match contest {
                    Some((comp_id, winner)) => {
                        slot.field_2E = *comp_id;
                        slot.__bindgen_anon_3.winnerTeam = *winner;
                        std::ptr::from_mut(slot).cast()
                    }
                    None => std::ptr::null_mut(),
                });
                glue::upstream_Conti_Daily();
                reply.contest = uefa_qual::take_selected()
                    .last()
                    .map(|&(_, index)| (index, selected(index)));
            }
            SeasonCall::RoundName(comp_id) => {
                reply.value = glue::upstream_Conti_RoundStringIndex(*comp_id);
            }
            SeasonCall::Trophy(index) => {
                glue::_euroCupSlotIndex = *index;
                reply.trophy = [
                    glue::upstream_Conti_TieIsFinal(),
                    glue::upstream_Conti_TrophyTier(),
                    glue::upstream_Conti_TrophyBit(),
                ];
            }
        }
    }
    let (_, retired) = level_cup::take_calls();
    reply.retired = retired;
    reply.frozen = std::mem::take(&mut playing().frozen);
    (reply, engine)
}

/// See [`crate::Oracle::conti_season`].
pub(crate) fn run(spec: &[u8], state: &ContiState, calls: &[SeasonCall]) -> Vec<SeasonAfter> {
    // SAFETY: plain writes of the glue's statics and globals the lock's holder owns, each of its
    // type; the spec outlives the run (its pointer nulled after it); the lists are the glue's
    // own; the slot's contest outlives the calls (the table's pointer put back after them).
    unsafe {
        for (address, size) in [
            (on(), 1),
            (tie_winner(), 2),
            (main_tie(), 1),
            (final_tie(), 1),
            (tie_rank(), 1),
            (tie_fifa(), 1),
            (group_place(), 1),
            (list(), GROUP_LIST),
            (list_ok(), 1),
            (rank(), 1),
            (out_code(), 1),
        ] {
            address.cast::<u8>().write_bytes(0, size);
        }
        zero::<glue::CompetitionCup>(tie());
        zero::<[[u16; LIST_ROOM]; CUPS]>(lists());
        glue::upstream_g_contiMainCup = 0;
        let kept = lists().cast::<[u16; LIST_ROOM]>();
        let mut pointers = vec![std::ptr::null_mut(); CUPS];
        for (cup, list) in state.lists.iter().enumerate().take(CUPS) {
            if let Some(list) = list {
                let at = kept.add(cup);
                at.write(*list);
                pointers[cup] = at.cast::<u16>();
            }
        }
        conti::write(spec, state, &pointers);
        *playing() = Playing {
            on: true,
            spec: spec.as_ptr().expose_provenance(),
            first_season_winner: 0,
            frozen: Vec::new(),
        };
        let _ = level_cup::take_calls();
        let _ = uefa_qual::take_selected();
        let season = level_cup::scratch().cast::<SeasonInformations>();
        (*season).strPtr3 = LEAVING_LINE.as_ptr().cast_mut().cast();
        let before = (
            stubs::_selTeamNumber,
            stubs::_isNationalSelector,
            stubs::_teamSelectionKeyCacheCount,
            glue::_teamSelectionKeyCacheOffset,
            euro_slot().read(),
            glue::_euroCupSlotIndex,
            glue::_euroCupTitleHolderTeamId,
        );
        let mut slot = Box::new(std::mem::zeroed::<diy::DIYCompetition>());
        let mut afters = Vec::with_capacity(calls.len());
        for call in calls {
            let (reply, engine) = make(call, &mut slot);
            let mut state = conti::read();
            state.reply = engine.unwrap_or_default();
            afters.push(SeasonAfter {
                engine: state,
                statics: statics(),
                reply,
            });
        }
        let slot_before;
        (
            stubs::_selTeamNumber,
            stubs::_isNationalSelector,
            stubs::_teamSelectionKeyCacheCount,
            glue::_teamSelectionKeyCacheOffset,
            slot_before,
            glue::_euroCupSlotIndex,
            glue::_euroCupTitleHolderTeamId,
        ) = before;
        euro_slot().write(slot_before);
        (*season).strPtr3 = std::ptr::null_mut();
        *playing() = Playing {
            on: false,
            spec: 0,
            first_season_winner: 0,
            frozen: Vec::new(),
        };
        super_cup::end();
        conti::clear();
        afters
    }
}
