//! A world's cups of the play-offs' slot together (M8 #6e4a): upstream's src/world_cupd.c,
//! src/world_supercup.c and src/ic2026.c (each compiled renamed `upstream_*`, [`super::level_cup`],
//! [`super::super_cup`], [`super::first_season_cup`]) run at once in World 2026-27 ([`apply`]).
//! While a test plays ([`together`]), the oracle's stubs of the cups' questions about the slot
//! answer with upstream's own functions, and the recorded slot setter puts the record it sets
//! into its slot ([`set_slot`]), as upstream's `Career_SetCurrentCompetitionSlot`.

use std::sync::atomic::{AtomicBool, Ordering};

use super::bindings::ic2026_c as ic;
use super::bindings::league_playoffs_c as playoffs;
use super::bindings::season_extra_c as extra;
use super::bindings::swos_data_typed_stubs_c as typed;
use super::bindings::world_cupd_c as cupd;
use super::bindings::world_supercup_c as sc;
use super::stubs;
use super::{first_season_cup, level_cup, super_cup};
use crate::level_cup::{CupDRaw, CupDRecord, CupDSession};
use crate::slot_cups::{
    LeagueCupHolder, PlayOffsHolder, SlotCupsAnswer, SlotCupsOp, SlotCupsSetup,
};
use crate::super_cup::WINNERS;

/// A club's career game (`_gameType` 4).
const CAREER_GAME: u16 = 4;

/// The league cup's slot and the play-offs' (`Career_SetCurrentCompetitionSlot`'s).
const LEAGUE_CUP_SLOT: u16 = 2;

/// See [`LEAGUE_CUP_SLOT`].
const PLAY_OFFS_SLOT: u16 = 4;

/// `WorldCups_RoundStringIndex`'s answer for a contest of none of the cups.
const NOT_OURS: i32 = -1;

/// The world's cups play together.
static TOGETHER: AtomicBool = AtomicBool::new(false);

/// Whether the world's cups play together (the stubs then answer with upstream's own).
pub(super) fn together() -> bool {
    TOGETHER.load(Ordering::Relaxed)
}

/// The record `comp` set into slot `slot` (upstream `Career_SetCurrentCompetitionSlot`'s
/// pointer): the league cup's, the play-offs'.
///
/// # Safety
///
/// The lock is held.
pub(super) unsafe fn set_slot(comp: *mut u8, slot: u16) {
    // SAFETY: the caller's: plain writes of globals the lock's holder owns.
    unsafe {
        match slot {
            LEAGUE_CUP_SLOT => typed::_tertiaryCompetitionPtr = comp,
            PLAY_OFFS_SLOT => typed::_diyCompetitionPtr = comp,
            _ => {}
        }
    }
}

/// The cups' records' addresses: the level cup's tie's, its round of 64's, the Super Cups',
/// the first season's cup's.
fn records() -> [*mut u8; 4] {
    // SAFETY: the accessors give the statics' addresses.
    unsafe {
        [
            level_cup::tie_record().cast(),
            level_cup::round_of_64_record().cast(),
            super_cup::tie_record().cast(),
            first_season_cup::tie_record().cast(),
        ]
    }
}

/// The play-offs' slot's pointer of `holder`.
fn play_offs_pointer(holder: PlayOffsHolder) -> *mut u8 {
    let [level, _, super_cups, first] = records();
    match holder {
        PlayOffsHolder::Empty => std::ptr::null_mut(),
        PlayOffsHolder::LevelCup => level,
        PlayOffsHolder::SuperCup => super_cups,
        PlayOffsHolder::FirstSeasonCup => first,
        PlayOffsHolder::Other => level_cup::scratch(),
    }
}

/// The play-offs' slot's holder of `pointer`.
fn play_offs_holder(pointer: *mut u8) -> PlayOffsHolder {
    [
        PlayOffsHolder::Empty,
        PlayOffsHolder::LevelCup,
        PlayOffsHolder::SuperCup,
        PlayOffsHolder::FirstSeasonCup,
        PlayOffsHolder::Other,
    ]
    .into_iter()
    .find(|&holder| play_offs_pointer(holder) == pointer)
    .expect("a holder the test knows")
}

/// The league cup's slot's pointer of `holder`.
fn league_cup_pointer(holder: LeagueCupHolder) -> *mut u8 {
    let [_, round_of_64, _, _] = records();
    match holder {
        LeagueCupHolder::Empty => std::ptr::null_mut(),
        LeagueCupHolder::LevelCup => round_of_64,
        LeagueCupHolder::Other => level_cup::scratch(),
    }
}

/// The league cup's slot's holder of `pointer`.
fn league_cup_holder(pointer: *mut u8) -> LeagueCupHolder {
    [
        LeagueCupHolder::Empty,
        LeagueCupHolder::LevelCup,
        LeagueCupHolder::Other,
    ]
    .into_iter()
    .find(|&holder| league_cup_pointer(holder) == pointer)
    .expect("a holder the test knows")
}

/// The record at `pointer` when it is one of the cups', none for another contest or nothing.
///
/// # Safety
///
/// The cups' records are as they made them.
unsafe fn cups_record(pointer: *mut u8) -> Option<CupDRecord> {
    let ours = !pointer.is_null() && pointer != level_cup::scratch();
    // SAFETY: the caller's: one of the cups' records.
    ours.then(|| unsafe { level_cup::read_record(pointer.cast_const()) })
}

/// Upstream's `op`: the round's name's index (else 0).
///
/// # Safety
///
/// The cups and the career are set.
unsafe fn call(op: &SlotCupsOp) -> i32 {
    // SAFETY: the caller's.
    unsafe {
        match op {
            SlotCupsOp::Reset => {
                sc::upstream_SuperCup_Reset();
                ic::upstream_Ic2026_Reset();
                extra::upstream_SeasonExtra_Reset();
            }
            &SlotCupsOp::Day(key) => {
                let week = u16::from(key);
                cupd::upstream_CupD_Step(week);
                sc::upstream_SuperCup_Step(week);
                ic::upstream_Ic2026_Step(week);
            }
            SlotCupsOp::SeasonStart => {
                cupd::upstream_CupD_SeasonStart();
                sc::upstream_SuperCup_SeasonStart();
            }
            SlotCupsOp::Restore => {
                cupd::upstream_CupD_RestoreSlot();
                sc::upstream_SuperCup_RestoreSlot();
                ic::upstream_Ic2026_RestoreSlot();
            }
            &SlotCupsOp::TieDecided(team1, team2, second_won) => {
                cupd::upstream_CupD_TieDecided(team1, team2, second_won);
                sc::upstream_SuperCup_TieDecided(team1, team2, second_won);
                ic::upstream_Ic2026_TieDecided(team1, team2, second_won);
            }
            &SlotCupsOp::RoundName(comp_id, round) => {
                return [
                    cupd::upstream_CupD_RoundStringIndex(comp_id, round),
                    sc::upstream_SuperCup_RoundStringIndex(comp_id),
                    ic::upstream_Ic2026_RoundStringIndex(comp_id),
                ]
                .into_iter()
                .find(|&index| index >= 0)
                .unwrap_or(NOT_OURS);
            }
            SlotCupsOp::Load(super_cups, first) => {
                super_cup::write_state(super_cups);
                first_season_cup::write_state(first);
            }
        }
    }
    0
}

/// See [`crate::Oracle::slot_cups`].
pub(crate) fn apply(
    setup: &SlotCupsSetup,
    (state, session): (&CupDRaw, &CupDSession),
    op: &SlotCupsOp,
) -> SlotCupsAnswer {
    assert!(setup.winners.entries.len() <= WINNERS, "the page's entries");
    level_cup::write_state(state, session);
    super_cup::begin();
    // SAFETY: the oracle's lock is held by the caller (`Oracle`); plain writes and reads of
    // globals it owns, each put back; the records are the cups'.
    let answer = unsafe {
        level_cup::write_setup(&setup.level_cup);
        level_cup::set_season_row(setup.season_row);
        let before = (
            stubs::WORLD,
            stubs::_gameType,
            stubs::_isNationalSelector,
            stubs::_selTeamNumber,
            playoffs::g_leagueWinners,
        );
        stubs::WORLD = stubs::WORLD_2627;
        stubs::_gameType = if setup.career_game { CAREER_GAME } else { 0 };
        stubs::_isNationalSelector = u16::from(setup.national_selector);
        stubs::_selTeamNumber = setup.level_cup.career;
        let winners = &raw mut playoffs::g_leagueWinners;
        (*winners).season = setup.winners.season;
        (*winners).n = u8::try_from(setup.winners.entries.len()).expect("40 at most");
        for (entry, &(kind, index, team)) in (*winners).e.iter_mut().zip(&setup.winners.entries) {
            entry.type_ = kind;
            entry.idx = index;
            entry.team = team;
        }
        typed::_diyCompetitionPtr = play_offs_pointer(setup.play_offs);
        typed::_tertiaryCompetitionPtr = league_cup_pointer(setup.league_cup);
        TOGETHER.store(true, Ordering::Relaxed);
        let number = call(op);
        let in_slot = [
            cupd::upstream_CupD_InSlot4(),
            sc::upstream_SuperCup_InSlot4(),
            ic::upstream_Ic2026_InSlot4(),
        ];
        TOGETHER.store(false, Ordering::Relaxed);
        let (play_offs, league_cup) = (typed::_diyCompetitionPtr, typed::_tertiaryCompetitionPtr);
        let answer = SlotCupsAnswer {
            number,
            in_slot,
            set: Vec::new(),
            retired: Vec::new(),
            play_offs: play_offs_holder(play_offs),
            league_cup: league_cup_holder(league_cup),
            play_offs_record: cups_record(play_offs),
            league_cup_record: cups_record(league_cup),
            level_cup: level_cup::read_state(),
            super_cup: super_cup::read_state(),
            first_season_cup: first_season_cup::read_state(),
            lines: first_season_cup::read_lines(),
        };
        let (set, retired) = level_cup::take_calls();
        level_cup::clear_setup();
        (
            stubs::WORLD,
            stubs::_gameType,
            stubs::_isNationalSelector,
            stubs::_selTeamNumber,
            playoffs::g_leagueWinners,
        ) = before;
        SlotCupsAnswer {
            set,
            retired,
            ..answer
        }
    };
    super_cup::end();
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The holders are read back from the records' addresses: distinct.
    #[test]
    fn the_cups_records_are_distinct() {
        let [level, round_of_64, super_cups, first] = records();
        let all = [level, round_of_64, super_cups, first, level_cup::scratch()];
        for (at, pointer) in all.iter().enumerate() {
            assert!(!pointer.is_null());
            assert!(all[at + 1..].iter().all(|other| other != pointer));
        }
    }
}
