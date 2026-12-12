//! The career's match day (src/career_teams.c `Career_ProcessCurrentCompetitionSlotForMatch`,
//! `Career_ProcessCurrentCompetitionSlotAfterMatch`) on the career's slots, and the calendar's
//! records of a slot's competition (src/diy_competition.c
//! `DIY_RecordLeagueFixtureResultAndAdvanceProgress`, `DIY_PostLoadCompetitionDispatch`'s
//! record and reset of a league stage, `DIY_RecordCupBracketProgress`), the career's held teams
//! its loads.

use std::ffi::CStr;

use super::bindings::career_comp_copies_c as copies;
use super::bindings::career_teams_c as teams;
use super::bindings::diy_competition_c as diy;
use super::bindings::swos_competition_slots_c as slots;
use super::bindings::swos_data_typed_stubs_c as typed;
use super::league::image;
use super::play::run_kept;
use super::running::IMAGE_LEN;
use super::stubs;
use super::tournament::{STATE_LEN, read, write};
use crate::conti_season::RecordBytes;
use crate::level_cup::CupDRecord;
use crate::play::{Advanced, CalendarRecord, DaySequence, MenuCommand};

/// The name pointer's bytes in the competition under way (an address: `namePtr`).
const NAME_POINTER: std::ops::Range<usize> = 40..48;

/// The career's five slots' buffers (`_careerCompetitionSlotPtrTable`'s, as src/career_init.c
/// sets it).
pub(super) fn slot_buffers() -> [*mut u8; 5] {
    [
        (&raw mut slots::_primaryCompetitionBuf).cast::<u8>(),
        (&raw mut slots::_competitionContextBuf).cast::<u8>(),
        (&raw mut slots::_tertiaryCompetitionContextBuf).cast::<u8>(),
        (&raw mut slots::_euroCupsCompetitionContextBuf).cast::<u8>(),
        (&raw mut slots::_diyCompetitionContextBuf).cast::<u8>(),
    ]
}

/// A competition's name's offset in its image (`competitionName`).
const NAME_AT: usize = 4;

/// Each slot's name pointers, its header's and its stage snapshot's, re-pointed at the slot's
/// name when set (src/career_init.c `RebuildPointersAfterLoad`'s, as after a save's load): a
/// career of ours marks a named competition's pointer (1), which is no address of upstream's.
pub(super) fn repoint_slot_names() {
    for buffer in slot_buffers() {
        for at in [NAME_POINTER.start, STATE_LEN + NAME_POINTER.start] {
            // SAFETY: within the slot's buffer (its header's and its snapshot's pointer, a
            // pointer's width each); the lock's holder owns it.
            unsafe {
                let pointer = buffer.add(at).cast::<usize>();
                if pointer.read_unaligned() != 0 {
                    pointer.write_unaligned(buffer.add(NAME_AT).addr());
                }
            }
        }
    }
}

/// The career's game set up for upstream's calls: the career's teams, its matches' records,
/// the slots' table, no play-offs' competition (unless the pointers are kept, [`KEEP_POINTERS`]),
/// the competition under way and the tournament's state cleared.
fn set_up() {
    // SAFETY: plain writes of globals the lock's holder owns, the competition under way cleared
    // within its size.
    unsafe {
        stubs::CAREER_TEAMS = true;
        stubs::CAREER_MATCH = true;
        typed::_careerCompetitionSlotPtrTable = slot_buffers();
        if !KEEP_POINTERS.load(std::sync::atomic::Ordering::SeqCst) {
            typed::_diyCompetitionPtr = std::ptr::null_mut();
        }
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .write_bytes(0, IMAGE_LEN);
    }
    write(&[0; STATE_LEN]);
}

/// The career's game's set-up undone.
fn tear_down() {
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        stubs::CAREER_TEAMS = false;
        stubs::CAREER_MATCH = false;
        typed::_careerCompetitionSlotPtrTable = [std::ptr::null_mut(); 5];
    }
}

/// Upstream's match day on the calendar's current slot: its matches up to the club's
/// (`Career_ProcessCurrentCompetitionSlotForMatch`), or with `after` on after it
/// (`Career_ProcessCurrentCompetitionSlotAfterMatch`), its matches simulated: the competition,
/// the tournament's state and the menus after; or its halt.
pub(crate) fn match_day(
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    after: bool,
) -> Result<Advanced, u16> {
    set_up();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { stubs::_pitchType = pitch_type };
    // SAFETY: a plain read of a global the lock's holder owns.
    let selected = usize::from(unsafe { stubs::_numSelectedTeams });
    super::sim_play::arm();
    let outcome = run_kept(running, selected, || {
        // SAFETY: upstream's functions on the globals set.
        unsafe {
            if after {
                teams::Career_ProcessCurrentCompetitionSlotAfterMatch();
            } else {
                teams::Career_ProcessCurrentCompetitionSlotForMatch();
            }
        }
    });
    super::sim_play::disarm();
    tear_down();
    outcome.map(|menus| (image(), read(), menus))
}

/// Upstream's season's flow (src/career_status.c `Career_HandleRetirement`,
/// `Career_PostMatchUpdate`; src/menus.c `SeasonFinished`) on the career's globals, the slots'
/// table the career's buffers, the competitions' pointers none (the league's slot the one played
/// on), its matches simulated: the competition, the tournament's state and the menus after; or
/// its halt.
pub(crate) fn season_flow(
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    call: crate::play::SeasonFlowCall,
) -> Result<Advanced, u16> {
    use super::bindings::career_status_c as status;
    use super::bindings::menus_c as menus;
    set_up();
    clear_pointers();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { stubs::_pitchType = pitch_type };
    // SAFETY: a plain read of a global the lock's holder owns.
    let selected = usize::from(unsafe { stubs::_numSelectedTeams });
    super::sim_play::arm();
    let outcome = run_kept(running, selected, || {
        // SAFETY: upstream's functions on the globals set.
        unsafe {
            match call {
                crate::play::SeasonFlowCall::Retirement => status::Career_HandleRetirement(),
                crate::play::SeasonFlowCall::PostMatch => status::Career_PostMatchUpdate(),
                crate::play::SeasonFlowCall::Finished => menus::SeasonFinished(),
            }
        }
    });
    super::sim_play::disarm();
    clear_pointers();
    tear_down();
    outcome.map(|menus| (image(), read(), menus))
}

/// Upstream's calendar record `record` of slot `slot` loaded
/// (`Career_LoadCompetitionSlotStateFromBuffer`; a league reset after its walk the tournament's
/// first stage a league's, its record and reset `DIY_PostLoadCompetitionDispatch`'s): the
/// competition and the tournament's state after, no menus; or its halt.
pub(crate) fn record(slot: usize, record: CalendarRecord) -> Result<Advanced, u16> {
    set_up();
    let buffer = slot_buffers()[slot];
    // SAFETY: upstream's slot load on its own slot's buffer.
    unsafe {
        teams::Career_LoadCompetitionSlotStateFromBuffer(buffer);
    }
    let halt = super::halting(|| {
        // SAFETY: upstream's functions on the globals set, the tournament's first stage written
        // within it.
        unsafe {
            match record {
                CalendarRecord::League { reset: false } => {
                    diy::DIY_RecordLeagueFixtureResultAndAdvanceProgress();
                }
                CalendarRecord::League { reset: true } => {
                    diy::_diyFileBufferCopy.slots[0].isLeagueFormat = 1;
                    diy::DIY_PostLoadCompetitionDispatch();
                }
                CalendarRecord::Bracket => diy::DIY_RecordCupBracketProgress(),
            }
        }
    });
    tear_down();
    halt.map(|()| (image(), read(), Vec::new()))
}

/// Upstream's play-offs' caches rebuilt at the league's end
/// (`DIY_RebuildCompetitionAndTeamSelectionCaches`) of England's division `division` (its
/// play-off and its block the slot 4 link's, as src/career_init.c's `slot4_link` gives them; the
/// current competition England's league), the career's slots, its matches simulated: the
/// competition, the tournament's state and the menus after; or its halt.
pub(crate) fn play_offs(
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    division: u16,
) -> Result<Advanced, u16> {
    use super::bindings::competition_data_c as data;
    /// England's team file.
    const ENGLAND: u8 = 8;
    let (playoff, block) = match division {
        1 => (
            (&raw mut data::_div1Playoffs).cast::<u8>(),
            (&raw mut data::_englishLeagues1).cast::<u32>(),
        ),
        2 => (
            (&raw mut data::_div2Playoffs).cast::<u8>(),
            (&raw mut data::_englishLeagues2).cast::<u32>(),
        ),
        _ => (
            (&raw mut data::_div3Playoffs).cast::<u8>(),
            (&raw mut data::_englishLeagues3).cast::<u32>(),
        ),
    };
    let league = super::league::with_compiled(
        crate::league::CompiledRecord::CountryLeague(ENGLAND),
        |record| record,
    )
    .expect("England's league");
    set_up();
    // SAFETY: plain writes of globals the lock's holder owns, the pointers upstream's own data.
    unsafe {
        stubs::_pitchType = pitch_type;
        typed::_diyCompetitionPtr = playoff;
        typed::_diyCompetitionTablePtr = block;
        typed::_currentCompetitionPtr = league;
    }
    // SAFETY: a plain read of a global the lock's holder owns.
    let selected = usize::from(unsafe { stubs::_numSelectedTeams });
    super::sim_play::arm();
    let outcome = run_kept(running, selected, || {
        // SAFETY: upstream's function on the globals set.
        unsafe { diy::DIY_RebuildCompetitionAndTeamSelectionCaches() }
    });
    super::sim_play::disarm();
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        typed::_diyCompetitionPtr = std::ptr::null_mut();
        typed::_diyCompetitionTablePtr = std::ptr::null_mut();
        typed::_currentCompetitionPtr = std::ptr::null_mut();
    }
    tear_down();
    outcome.map(|menus| (image(), read(), menus))
}

/// Upstream's match day's sequence `sequence` (src/career_teams.c), its menus' entries chosen by
/// `script` in turn (the oracle's menus' stubs: upstream's handlers), its matches simulated:
/// the competition, the tournament's state and the menus after, the entries left; or its halt.
pub(crate) fn sequence(
    (running, pitch_type): ((bool, bool, bool, bool), u16),
    sequence: DaySequence,
    script: Vec<MenuCommand>,
) -> Result<(Advanced, Vec<MenuCommand>), u16> {
    set_up();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { stubs::_pitchType = pitch_type };
    *stubs::MENU_SCRIPT.lock().expect("the script") = Some(script.into());
    // SAFETY: a plain read of a global the lock's holder owns.
    let selected = usize::from(unsafe { stubs::_numSelectedTeams });
    super::sim_play::arm();
    let outcome = run_kept(running, selected, || {
        // SAFETY: upstream's functions on the globals set.
        unsafe {
            match sequence {
                DaySequence::PlayMatchMenuLoop => teams::Career_PlayMatchMenuLoop(),
                DaySequence::NextMatch => teams::Career_NextMatch(),
                DaySequence::CareerPlayMatch => teams::CareerPlayMatch(),
            }
        }
    });
    super::sim_play::disarm();
    let left: Vec<MenuCommand> = stubs::MENU_SCRIPT
        .lock()
        .expect("the script")
        .take()
        .map_or_else(Vec::new, Vec::from);
    tear_down();
    outcome.map(|menus| ((image(), read(), menus), left))
}

/// Upstream's competition of record `record` set into the career's slot `slot`
/// (src/career_status.c `Career_SetCurrentCompetitionSlot`, of division `division`, its teams the
/// selection's when `selected`), the slots' table the career's buffers: the competition, the
/// tournament's state and the menus after; or its halt.
pub(crate) fn set_slot(
    record: crate::league::CompiledRecord,
    (slot, division, selected): (u16, u16, bool),
) -> Result<Advanced, u16> {
    use super::bindings::career_status_c as status;
    let comp = super::league::with_compiled(record, |record| record).expect("the record");
    set_up();
    let outcome = super::halting(|| {
        // SAFETY: upstream's function on the globals set, the record upstream's own.
        unsafe {
            status::Career_SetCurrentCompetitionSlot(comp, slot, division, u16::from(selected))
        }
    });
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        typed::_currentCompetitionPtr = std::ptr::null_mut();
        typed::_secondaryCompetitionPtr = std::ptr::null_mut();
        typed::_tertiaryCompetitionPtr = std::ptr::null_mut();
        typed::_quaternaryCompetitionPtr = std::ptr::null_mut();
        typed::_diyCompetitionPtr = std::ptr::null_mut();
    }
    tear_down();
    outcome.map(|()| (image(), read(), Vec::new()))
}

/// The play-offs' slot's index and the league cup's (`_careerCompetitionSlotPtrTable`'s).
const PLAY_OFFS_SLOT: u16 = 4;

/// See [`PLAY_OFFS_SLOT`].
const LEAGUE_CUP_SLOT: u16 = 2;

/// A slot's cup's clubs at most (`s_cup64`: a record's 32, then 32 more).
const SLOT_CUP_CLUBS: usize = 64;

/// A club's bytes in a record's list (`TeamId`).
const CLUB_LEN: usize = 2;

/// The record [`slot_cup`] writes, and its names, alive while upstream's slots point at them.
static SLOT_CUP_RECORD: std::sync::Mutex<(Vec<u8>, [Vec<u8>; 2])> =
    std::sync::Mutex::new((Vec::new(), [Vec::new(), Vec::new()]));

/// Upstream's world's cup's record `record` written into the career's slot `slot` as
/// src/world_cupd.c writes it: the play-offs' slot's tie as `build_tie` (its link cleared, the
/// slot's entries retired, the record set, its two clubs selected into the slot's cup, the slot
/// loaded, its teams' cache, its progress, the slot stored, marked updated, its menu states the
/// league's), the league cup's slot's rest of the cup as `build_cup64` (the slot's entries
/// retired, the record set, its menu states the league's, marked updated, the season's row's
/// league cup its name). The record as `make_record` and `make_cup64` build it: zeroed,
/// `_div1Playoffs`' header, then `record`'s fields, its substitutes `_div1Playoffs`'. The
/// competition, the tournament's state and no menus after; or its halt.
///
/// # Panics
///
/// For another slot, or more clubs than `s_cup64` holds.
pub(crate) fn slot_cup(record: &CupDRecord, slot: u16) -> Result<Advanced, u16> {
    use super::bindings::career_season_info_c::SeasonInformations;
    use super::bindings::career_status_c as status;
    use super::bindings::career_status_flags_c as flags;
    use super::bindings::competition_data_c as data;
    use super::bindings::statistics_c as statistics;
    assert!(
        slot == PLAY_OFFS_SLOT || slot == LEAGUE_CUP_SLOT,
        "slot {slot}"
    );
    let mut kept = SLOT_CUP_RECORD.lock().expect("the record");
    // SAFETY: a plain read of upstream's record, its header a `Competition` as the record's.
    let playoff = unsafe { (&raw const data::_div1Playoffs).read_unaligned() };
    let comp = keep_record(
        &mut kept,
        record,
        (playoff.comp.type_, playoff.subsAndMaxSubs),
    );
    set_up();
    let buffers = slot_buffers();
    let outcome = super::halting(|| {
        // SAFETY: upstream's functions on the globals set, the record the kept one, the slots'
        // buffers upstream's.
        unsafe {
            if slot == PLAY_OFFS_SLOT {
                typed::_diyCompetitionTablePtr = std::ptr::null_mut();
            }
            let byte = u8::try_from(slot).expect("a slot's byte");
            teams::Career_RetireSlotCalendarEntries(byte);
            status::Career_SetCurrentCompetitionSlot(comp, slot, 0, 0);
            let context = buffers[usize::from(slot)];
            if slot == PLAY_OFFS_SLOT {
                let mut ids = record
                    .clubs
                    .iter()
                    .map(|club| u16::from_ne_bytes(club.to_be_bytes()))
                    .collect::<Vec<_>>();
                let count = u16::try_from(ids.len()).expect("two clubs");
                teams::AppendTeamsToSelectionFromTmdOrTeamFile(
                    context
                        .add(std::mem::offset_of!(diy::DIYCompetitionEx, cupTeamIds))
                        .cast(),
                    ids.as_mut_ptr(),
                    count,
                );
                teams::Career_LoadCompetitionSlotStateFromBuffer(context);
                diy::DIY_BuildTeamSelectionPointerCache();
                diy::DIY_UpdateCompetitionProgressOrAdvanceSlot(
                    (&raw mut diy::_diyCompetitionStart).cast(),
                );
                teams::Career_StoreCompetitionSlotStateToBuffer(context);
                flags::_competitionSlotUpdatedFlag = 1;
            }
            // The C buffers' addresses keep no alignment of the bound type's: unaligned.
            let league = (&raw const slots::_primaryCompetitionBuf.tourn.header).read_unaligned();
            let header = &raw mut (*context.cast::<slots::CompetitionSlotBuffer>())
                .tourn
                .header;
            (&raw mut (*header).slotStateA).write_unaligned(league.slotStateA);
            (&raw mut (*header).slotStateB).write_unaligned(league.slotStateB);
            (&raw mut (*header).slotStateC).write_unaligned(league.slotStateC);
            if slot == LEAGUE_CUP_SLOT {
                flags::_competitionSlotUpdatedFlag = 1;
                let name = context
                    .add(NAME_POINTER.start)
                    .cast::<*mut u8>()
                    .read_unaligned();
                let row = statistics::GetCurrentSeasonPointer().cast::<SeasonInformations>();
                (&raw mut (*row).strPtr2).write_unaligned(name);
            }
        }
    });
    clear_pointers();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { typed::_diyCompetitionTablePtr = std::ptr::null_mut() };
    tear_down();
    outcome.map(|()| (image(), read(), Vec::new()))
}

/// `record` into the kept buffer `kept` as a world's cup's record (a `CompetitionCup` and 32
/// more clubs, zeroed first): its competition's type `kind`, then `record`'s fields, its
/// substitutes `substitutes`, its names the kept ones. Its address.
///
/// # Panics
///
/// For more clubs than `s_cup64` holds.
fn keep_record(
    kept: &mut (Vec<u8>, [Vec<u8>; 2]),
    record: &CupDRecord,
    (kind, substitutes): (i8, i8),
) -> *mut u8 {
    use super::bindings::world_data_c::CompetitionCup;
    assert!(
        record.clubs.len() <= SLOT_CUP_CLUBS,
        "{} clubs",
        record.clubs.len()
    );
    let clubs_at = std::mem::offset_of!(CompetitionCup, teamSeedList);
    kept.1 = record.names.clone().map(|mut name| {
        name.push(0);
        name
    });
    kept.0 = vec![0; clubs_at + SLOT_CUP_CLUBS * CLUB_LEN];
    let at = kept.0.as_mut_ptr();
    // SAFETY: the record's bytes are the kept buffer's, a `CompetitionCup` and 32 more clubs;
    // the names' pointers at the kept names, NUL-ended.
    unsafe {
        let mut cup = at.cast::<CompetitionCup>().read_unaligned();
        cup.header.comp.type_ = kind;
        cup.header.comp.compId = record.comp_id;
        cup.header.comp.teamNumber = record.team_number;
        [cup.header.comp.beginMonth, cup.header.comp.endMonth] = record.weeks;
        [
            cup.header.comp.isPlayoff,
            cup.header.comp.reserved1,
            cup.header.comp.reserved2,
            cup.header.comp.seedReorderFlag,
        ] = record.flags;
        [
            cup.header.teams,
            cup.header.awayGoalsMode,
            cup.header.roundStringBase,
        ] = record.header;
        cup.header.subsAndPointsForWin = substitutes;
        cup.roundRuleFlags = record.round_rules;
        cup.name = [kept.1[0].as_mut_ptr().cast(), kept.1[1].as_mut_ptr().cast()];
        at.cast::<CompetitionCup>().write_unaligned(cup);
        for (place, club) in record.clubs.iter().enumerate() {
            at.add(clubs_at + place * CLUB_LEN)
                .cast::<[u8; CLUB_LEN]>()
                .write(club.to_be_bytes());
        }
    }
    at
}

/// The European cups' slot's index in the slots' table (`_careerCompetitionSlotPtrTable`'s).
const EURO_CUPS_SLOT: u8 = 3;

/// A world's built cup's record `record` (src/uefa_coef.c `make_tie`'s: zeroed, a cup's type
/// `kind`, `record`'s fields, its substitutes `substitutes`) into the European cups' slot
/// mid-season as src/uefa_coef.c `slot3` sets it ([`slot3`]). The competition, the
/// tournament's state and no menus after; or its halt.
///
/// # Panics
///
/// For more clubs than `s_cup64` holds.
pub(crate) fn euro_slot(
    record: &CupDRecord,
    (kind, substitutes): (i8, i8),
    index: u16,
) -> Result<Advanced, u16> {
    let mut kept = SLOT_CUP_RECORD.lock().expect("the record");
    let rec = keep_record(&mut kept, record, (kind, substitutes));
    slot3(rec, index)
}

/// A record laid out as upstream's (a cup's or a tournament's by its header's type: its
/// header's bytes, round rules, names, seeds; src/conti_season.c `make_main`'s `s_groups`,
/// `s_knockout`) into the European cups' slot mid-season ([`slot3`]). The competition, the
/// tournament's state and no menus after; or its halt.
///
/// # Panics
///
/// For a header not of its type's length.
pub(crate) fn euro_slot_bytes(record: &RecordBytes, index: u16) -> Result<Advanced, u16> {
    let mut kept = SLOT_BYTES_RECORD.lock().expect("the record");
    let rec = keep_bytes(&mut kept, record);
    slot3(rec, index)
}

/// The record a byte record's call sets into the slot, kept past the call (the slot's table
/// points at it), and its names.
static SLOT_BYTES_RECORD: std::sync::Mutex<(Vec<u8>, [Vec<u8>; 2])> =
    std::sync::Mutex::new((Vec::new(), [Vec::new(), Vec::new()]));

/// A record's type byte's offset (`Competition.type`).
const TYPE_AT: usize = 1;

/// A cup's record's type (`Competition.type`).
const CUP_TYPE: u8 = 1;

/// `record` into the kept buffer `kept` as upstream lays a cup's or a tournament's record (by
/// its header's type), zeroed first: its header's bytes, round rules and seeds, its names'
/// pointers at the kept names. Its address.
///
/// # Panics
///
/// For a header not of its type's length.
fn keep_bytes(kept: &mut (Vec<u8>, [Vec<u8>; 2]), record: &RecordBytes) -> *mut u8 {
    use super::bindings::conti_season_c::{CompetitionCup, CompetitionTournament};
    use std::mem::{offset_of, size_of};
    let (size, rules_at, names_at, seeds_at) = if record.header[TYPE_AT] == CUP_TYPE {
        (
            size_of::<CompetitionCup>(),
            offset_of!(CompetitionCup, roundRuleFlags),
            offset_of!(CompetitionCup, name),
            offset_of!(CompetitionCup, teamSeedList),
        )
    } else {
        (
            size_of::<CompetitionTournament>(),
            offset_of!(CompetitionTournament, roundRuleFlags),
            offset_of!(CompetitionTournament, name),
            offset_of!(CompetitionTournament, teamSeedList),
        )
    };
    assert_eq!(
        record.header.len(),
        rules_at,
        "a header of its type's length"
    );
    kept.1 = record.names.clone().map(|mut name| {
        name.push(0);
        name
    });
    let seeds_end = seeds_at + record.seeds.len() * CLUB_LEN;
    kept.0 = vec![0; size.max(seeds_end)];
    kept.0[..rules_at].copy_from_slice(&record.header);
    kept.0[rules_at..rules_at + record.round_rules.len()].copy_from_slice(&record.round_rules);
    let (seeds, _) = kept.0[seeds_at..seeds_end].as_chunks_mut::<CLUB_LEN>();
    for (seed, &ours) in seeds.iter_mut().zip(&record.seeds) {
        *seed = ours;
    }
    let at = kept.0.as_mut_ptr();
    // SAFETY: the names' pointers within the kept buffer (a record's), each at the kept names,
    // NUL-ended.
    unsafe {
        let names = at.add(names_at).cast::<*mut std::ffi::c_char>();
        names.write_unaligned(kept.1[0].as_mut_ptr().cast());
        names.add(1).write_unaligned(kept.1[1].as_mut_ptr().cast());
    }
    at
}

/// The record at `rec` into the European cups' slot mid-season as src/uefa_coef.c `slot3` (and
/// src/conti_season.c `into_slot3`, but its season record's line) sets it: the slot's entries
/// retired, the record selected when the career club is among its clubs
/// (`Career_SelectEuroCupSlotIfTeamParticipates`, its index `index`), the calendar's position
/// kept, the slots marked updated. The competition, the tournament's state and no menus after;
/// or its halt.
fn slot3(rec: *mut u8, index: u16) -> Result<Advanced, u16> {
    use super::bindings::career_init_c as init;
    use super::bindings::career_key_cache_c as cache;
    use super::bindings::career_status_flags_c as flags;
    set_up();
    let outcome = super::halting(|| {
        // SAFETY: upstream's functions on the globals set, the record a kept one; plain
        // writes of globals the lock's holder owns.
        unsafe {
            teams::Career_RetireSlotCalendarEntries(EURO_CUPS_SLOT);
            let position = (
                cache::_teamSelectionKeyCacheIndex,
                cache::_teamSelectionKeyCacheOffset,
            );
            init::Career_SelectEuroCupSlotIfTeamParticipates(rec, index);
            (
                cache::_teamSelectionKeyCacheIndex,
                cache::_teamSelectionKeyCacheOffset,
            ) = position;
            flags::_competitionSlotUpdatedFlag = 1;
        }
    });
    clear_pointers();
    tear_down();
    outcome.map(|()| (image(), read(), Vec::new()))
}

/// The friendly's name, as the game's data files give it (src/save_format_json.c
/// `dj_intern_names`: a text of its own, not upstream's `_aFriendly`, which its C compares the
/// name's pointer with).
static FRIENDLY: &CStr = c"FRIENDLY";

/// The friendly's career copy named by its data files ([`FRIENDLY`]).
pub(super) fn name_friendly() {
    // SAFETY: a write of a global the lock's holder owns, where its record holds the name,
    // unaligned; upstream only reads the name.
    unsafe {
        (&raw mut copies::_friendlyCopy)
            .cast::<u8>()
            .add(std::mem::offset_of!(diy::CompetitionCup, name))
            .cast::<*const std::ffi::c_char>()
            .write_unaligned(FRIENDLY.as_ptr());
    }
}

/// Upstream's new season (`InitializeNewSeason`) on the career's globals, the friendly named as
/// in the game ([`name_friendly`]), the divisions' scratch `scratch` (`_diyLeagueScratchBuffer`,
/// the season update's): the competition, the tournament's state and no menus after, the
/// chairman's messages shown; or its halt.
pub(crate) fn new_season(scratch: &[u8]) -> Result<(Advanced, crate::play::Messages), u16> {
    use super::bindings::swos_data_bulk_imports_c as bulk;
    set_up();
    name_friendly();
    super::career::clear_shown();
    // SAFETY: a plain write of a global the lock's holder owns, within its array.
    unsafe {
        let buffer = (&raw mut bulk::_diyLeagueScratchBuffer).cast::<u8>();
        let len = super::play::len_of(&raw const bulk::_diyLeagueScratchBuffer);
        buffer.copy_from_nonoverlapping(scratch.as_ptr(), scratch.len().min(len));
    }
    // SAFETY: upstream's function on the globals set.
    let outcome =
        super::halting(|| unsafe { super::bindings::career_init_c::InitializeNewSeason() });
    clear_pointers();
    tear_down();
    let shown = super::career::take_shown();
    outcome.map(|()| ((image(), read(), Vec::new()), shown))
}

/// Upstream's loaded career's rebuild (`RebuildPointersAfterLoad`) on the career's globals, the
/// competitions' pointers none first (as a fresh load finds them), a club's career (the save's
/// country and pick list upstream's loader's, unread): the competition, the tournament's state
/// and no menus after, and the competitions' pointers after (`_currentCompetitionPtr`, `_secondaryCompetitionPtr`,
/// `_tertiaryCompetitionPtr`, `_quaternaryCompetitionPtr`, `_diyCompetitionPtr`: addresses);
/// or its halt.
pub(crate) fn rebuild_after_load() -> Result<(Advanced, [usize; 5]), u16> {
    set_up();
    clear_pointers();
    // SAFETY: upstream's function on the globals set.
    let outcome = super::halting(|| unsafe {
        super::bindings::career_init_c::upstream_RebuildPointersAfterLoad();
    });
    // SAFETY: plain reads of globals the lock's holder owns.
    let pointers = unsafe {
        [
            typed::_currentCompetitionPtr.addr(),
            typed::_secondaryCompetitionPtr.addr(),
            typed::_tertiaryCompetitionPtr.addr(),
            typed::_quaternaryCompetitionPtr.addr(),
            typed::_diyCompetitionPtr.addr(),
        ]
    };
    clear_pointers();
    tear_down();
    outcome.map(|()| ((image(), read(), Vec::new()), pointers))
}

/// The address of compiled record `record` (none of no such record), of career contest
/// `contest`'s copy (null past the contests).
pub(crate) fn addresses(
    record: Option<crate::league::CompiledRecord>,
    contest: usize,
) -> (Option<usize>, usize) {
    let record = record.and_then(|record| super::league::with_compiled(record, <*mut u8>::addr));
    (record, super::play::contest_copy(contest).addr())
}

/// Upstream's new career of club `team` at tick `tick` (`InitCareer`) on the career's globals:
/// the competition, the tournament's state and no menus after, the chairman's messages shown;
/// or its halt.
pub(crate) fn init_career(team: u16, tick: u16) -> Result<(Advanced, crate::play::Messages), u16> {
    set_up();
    super::career::clear_shown();
    // SAFETY: a plain write of a global the lock's holder owns, then upstream's function.
    let outcome = super::halting(|| unsafe {
        super::bindings::swos_amiga_data_imports_c::_currentTick = [tick];
        super::bindings::career_init_c::InitCareer(team);
    });
    clear_pointers();
    tear_down();
    let shown = super::career::take_shown();
    outcome.map(|()| ((image(), read(), Vec::new()), shown))
}

/// Upstream's season game's start of compiled record `record`'s country, of division
/// `division` (`InitNewSeason`): the competition, the tournament's state and no menus after;
/// or its halt.
pub(crate) fn season_game(
    record: crate::league::CompiledRecord,
    division: u16,
) -> Result<Advanced, u16> {
    let comp = super::league::with_compiled(record, |record| record).expect("the record");
    set_up();
    // SAFETY: upstream's function on the globals set, the record upstream's own.
    let outcome =
        super::halting(|| unsafe { super::bindings::career_init_c::InitNewSeason(comp, division) });
    clear_pointers();
    tear_down();
    outcome.map(|()| (image(), read(), Vec::new()))
}

/// Whether the career's competitions' pointers are kept between the calls (a career played in
/// lockstep: upstream's as its own calls leave them), else cleared before and after each.
static KEEP_POINTERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The career's competitions' pointers kept between the calls, or cleared ([`KEEP_POINTERS`]).
pub(crate) fn keep_pointers(keep: bool) {
    KEEP_POINTERS.store(keep, std::sync::atomic::Ordering::SeqCst);
}

/// The country of upstream's current competition (`_currentCompetitionPtr`'s
/// `Competition.teamNumber`, as the career's writer takes it: its byte); none without one.
pub(crate) fn current_competition_country() -> Option<u8> {
    use super::bindings::competition_data_c::Competition;
    // SAFETY: a plain read of a global the lock's holder owns; a pointer set points at a
    // competition's record.
    unsafe {
        let pointer = typed::_currentCompetitionPtr;
        (!pointer.is_null()).then(|| {
            let record = pointer.cast::<Competition>().read_unaligned();
            record.teamNumber.cast_unsigned()
        })
    }
}

/// Whether the career's competitions' pointers are kept between the calls ([`KEEP_POINTERS`]).
pub(crate) fn pointers_kept() -> bool {
    KEEP_POINTERS.load(std::sync::atomic::Ordering::SeqCst)
}

/// The career's competitions' pointers cleared, unless they are kept ([`KEEP_POINTERS`]).
fn clear_pointers() {
    if KEEP_POINTERS.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        typed::_currentCompetitionPtr = std::ptr::null_mut();
        typed::_secondaryCompetitionPtr = std::ptr::null_mut();
        typed::_tertiaryCompetitionPtr = std::ptr::null_mut();
        typed::_quaternaryCompetitionPtr = std::ptr::null_mut();
        typed::_diyCompetitionPtr = std::ptr::null_mut();
    }
}
