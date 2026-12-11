//! src/uefa_coef.c's qualifying season end (`UefaQual_KeepTable`, `UefaQual_Country`,
//! `UefaQual_Fill`, `UefaQual_Post`) and the career club's ties (`UefaQual_SeasonTie`, `UefaQual_RestoreTie`,
//! `UefaQual_TieDecided`, `UefaQual_Daily`, `UefaQual_RoundStringIndex`) over the world and the
//! process a test sets: the coefficients' stubs (`ffi::uefa_coef`, `uq_coef` the Mod's own), the
//! leagues' play-off specs (`stubs::set_league_playoffs`), the statics written through the
//! unit's accessors. Its appends to the cups' lists and the pool
//! (`Career_AppendTeamToEuroCupListN`, `Career_AppendTeamToTmdTeamPool`) and the European cups'
//! slot's calls (`Career_SelectEuroCupSlotIfTeamParticipates`; `Career_RetireSlotCalendarEntries`
//! the level cup's recorder's), renamed `upstream_*` in the unit, are recorded.

use std::ffi::c_void;
use std::sync::Mutex;

use super::bindings::career_comp_copies_c as copies;
use super::bindings::diy_competition_c as diy;
use super::bindings::swos_globals_c as globals;
use super::bindings::uefa_access_c as access;
use super::bindings::uefa_coef_c as coef;
use super::{level_cup, stubs};
use crate::uefa_access::{CLUB_SLOTS, LEAGUE_PLACES, QualClub, QualSetup, RANK_SLOTS};
use crate::uefa_qual::{
    QualAfter, QualAnswer, QualCall, QualProcess, QualSelected, QualWorld, RECORD_LEN,
};

/// The tie contests (`s_tie[3]`).
const TIES: usize = 3;

/// The clubs of the input (`nclub` after a fill: the 550 seen, a slot for each holder) but the
/// places past 9th.
const CLUBS: usize = 553;

/// The first league place (from 0) `UefaQual_KeepTable` keeps (`DEEP_FROM`).
const KEPT_FROM: usize = 8;

/// A standings row's bytes: a place's order offset counts in them.
const STANDINGS_ROW: usize = 18;

/// The ranking's room (`s_rankC[64]`).
const RANKED: usize = 64;

unsafe extern "C" {
    /// The address of `s_rankC` (`uint8_t[64]`).
    #[link_name = "oracle_static_uefa_coef_s_rankC"]
    fn rank_countries() -> *mut c_void;
    /// The address of `s_rankN` (`int32_t`).
    #[link_name = "oracle_static_uefa_coef_s_rankN"]
    fn rank_count() -> *mut c_void;
    /// The address of `s_rec` (`TeamFileEx[600]`).
    #[link_name = "oracle_static_uefa_coef_s_rec"]
    fn records() -> *mut c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_uefa_coef_s_rec"]
    fn records_size() -> usize;
    /// The address of `s_on` (`uint8_t`).
    #[link_name = "oracle_static_uefa_coef_s_on"]
    fn on() -> *mut c_void;
    /// The address of `s_keepUecl` (`uint8_t`).
    #[link_name = "oracle_static_uefa_coef_s_keepUecl"]
    fn keep_conference() -> *mut c_void;
    /// The address of `s_pend` (`uint8_t`).
    #[link_name = "oracle_static_uefa_coef_s_pend"]
    fn pending() -> *mut c_void;
    /// The address of `s_listed` (`uint16_t`).
    #[link_name = "oracle_static_uefa_coef_s_listed"]
    fn listed() -> *mut c_void;
    /// The address of `s_tie` (`CompetitionCup[3]`).
    #[link_name = "oracle_static_uefa_coef_s_tie"]
    fn ties() -> *mut c_void;
    /// The address of `s_tieWinner` (`uint16_t`).
    #[link_name = "oracle_static_uefa_coef_s_tieWinner"]
    fn tie_winner() -> *mut c_void;
    /// The address of `s_deep` (`uint16_t`).
    #[link_name = "oracle_static_uefa_coef_s_deep"]
    fn deep() -> *mut c_void;
    /// The address of `s_nBelow` (`int32_t`).
    #[link_name = "oracle_static_uefa_coef_s_nBelow"]
    fn below_count() -> *mut c_void;
}

/// A league's table set for `UefaQual_KeepTable`: its places from the 9th `table`'s teams (each
/// its record), the first 8 none; each place its own row; each team's record the one
/// `VerifyTeamLoaded` gives (a selected team's, assigned its number).
///
/// # Safety
///
/// The lock's holder owns the globals; `table` holds a few places (the competition's order
/// and team words, the selected teams).
unsafe fn set_kept_table(table: &[Box<[u8; RECORD_LEN]>]) {
    let teams = KEPT_FROM + table.len();
    let mut assigned = [None; stubs::SELECTED_TEAMS];
    // SAFETY: the caller's; the order's and team words' writes stay within the competition's
    // league view, as upstream's reads.
    unsafe {
        let competition = (&raw mut diy::_diyCompetitionStart)
            .as_mut()
            .expect("a global");
        competition.base.numTeams = i16::try_from(teams).expect("a few places");
        let offsets = (&raw mut competition.matchData.league.teamEntryOffsets).cast::<u16>();
        let words = (&raw mut competition.matchData.league.leagueTeamIds).cast::<[u8; 2]>();
        for place in 0..teams {
            offsets
                .add(place)
                .write_unaligned(u16::try_from(place * STANDINGS_ROW).expect("a few rows"));
        }
        let selected = (&raw mut diy::_selectedTeams).cast::<diy::TeamFileEx>();
        for (at, record) in table.iter().enumerate() {
            words
                .add(KEPT_FROM + at)
                .write_unaligned([record[0], record[1]]);
            selected
                .add(at)
                .cast::<u8>()
                .copy_from_nonoverlapping(record.as_ptr(), RECORD_LEN);
            assigned[at] = Some(u16::from_be_bytes([record[0], record[1]]));
        }
        stubs::ASSIGNED = assigned;
    }
}

/// The contests the European cups' slot was asked to take since the last call's.
static SELECTED: Mutex<Vec<(QualSelected, u16)>> = Mutex::new(Vec::new());

/// The contests the European cups' slot was asked to take since the last call's, taken
/// (another unit's test's).
pub(super) fn take_selected() -> Vec<(QualSelected, u16)> {
    std::mem::take(&mut *SELECTED.lock().expect("the selections"))
}

/// The European cups' copies, in their order.
fn cup_copies() -> [*mut u8; TIES] {
    [
        (&raw mut copies::_euroCupCopy).cast(),
        (&raw mut copies::_cupWinnersCupCopy).cast(),
        (&raw mut copies::_uefaCupCopy).cast(),
    ]
}

/// The tie contest `record` is, none for another record.
fn tie_of(record: *const u8) -> Option<usize> {
    // SAFETY: the accessor gives the static's address.
    let first = unsafe { ties() }.cast::<coef::CompetitionCup>();
    (0..TIES).find(|&at| std::ptr::eq(first.wrapping_add(at).cast::<u8>(), record))
}

/// A contest set into the European cups' slot when the career club is among its clubs
/// (src/career_init.c `Career_SelectEuroCupSlotIfTeamParticipates`, the ties' call): recorded,
/// the club taken as among them.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_Career_SelectEuroCupSlotIfTeamParticipates(
    record: *mut u8,
    index: u16,
) -> u16 {
    let selected = match tie_of(record) {
        Some(tie) => QualSelected::Tie(tie),
        None => cup_copies()
            .iter()
            .position(|&copy| std::ptr::eq(copy, record))
            .map_or(QualSelected::Other, QualSelected::Copy),
    };
    SELECTED
        .lock()
        .expect("the selections")
        .push((selected, index));
    0
}

/// The bytes of the array at `_array`.
const fn len<const N: usize>(_array: *const [u8; N]) -> usize {
    N
}

/// The European cups' copies' lists, read as their league phases' (`CompetitionLeaguePhase`).
fn copies_lists() -> [[u16; 36]; TIES] {
    cup_copies().map(|copy| {
        // SAFETY: each copy holds a league phase's record (`SWOS_WORLDS`' size, checked by the
        // run).
        let phase = unsafe { copy.cast::<coef::CompetitionLeaguePhase>().read_unaligned() };
        let seeds = phase.teamSeedList;
        seeds.map(|seed| u16::from_be_bytes([seed.countryNumber, seed.teamOrdinal]))
    })
}

/// The appends a call made: to the cups' lists (each its cup and record), to the pool.
type Appended = (
    Vec<(i32, Box<[u8; RECORD_LEN]>)>,
    Vec<Box<[u8; RECORD_LEN]>>,
);

/// The appends since the last call's.
static APPENDED: Mutex<Appended> = Mutex::new((Vec::new(), Vec::new()));

/// The record at `record`, copied.
///
/// # Safety
///
/// `record` points at a team's record.
unsafe fn copied(record: *const u8) -> Box<[u8; RECORD_LEN]> {
    let mut copy = Box::new([0; RECORD_LEN]);
    // SAFETY: the caller's.
    unsafe { record.copy_to_nonoverlapping(copy.as_mut_ptr(), RECORD_LEN) };
    copy
}

/// A club appended to cup `cup`'s list and the pool (src/career_eurocups.c
/// `Career_AppendTeamToEuroCupListN`): recorded.
///
/// # Safety
///
/// `record` points at a team's record.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn upstream_Career_AppendTeamToEuroCupListN(
    cup: i32,
    record: *const u8,
) {
    // SAFETY: the caller's.
    let record = unsafe { copied(record) };
    APPENDED.lock().expect("the appends").0.push((cup, record));
}

/// A club appended to the pool (src/career_teams.c `Career_AppendTeamToTmdTeamPool`):
/// recorded.
///
/// # Safety
///
/// `record` points at a team's record.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn upstream_Career_AppendTeamToTmdTeamPool(record: *const u8) {
    // SAFETY: the caller's.
    let record = unsafe { copied(record) };
    APPENDED.lock().expect("the appends").1.push(record);
}

/// `UQ_IN` read: its clubs [`CLUBS`] and the places past 9th seen, each play-offs' spec the
/// world's of its pointer.
fn input(world: &QualWorld) -> QualSetup {
    let mut count = 0;
    // SAFETY: the stub answers the test's rules, `count` of them.
    let rules = unsafe { stubs::World_LeaguePlayoffs(&raw mut count) };
    let rules: Vec<*const u8> = (0..usize::try_from(count).expect("a few leagues"))
        // SAFETY: within the rules answered.
        .map(|at| unsafe { (*rules.add(at)).spec })
        .collect();
    // SAFETY: a plain read of a global the lock's holder owns.
    let input = unsafe { (&raw const access::UQ_IN).as_ref() }.expect("a global");
    let eplay = input
        .eplay
        .iter()
        .enumerate()
        .filter(|(_, spec)| !spec.is_null())
        .map(|(rank, spec)| {
            let at = rules
                .iter()
                .position(|rule| rule == spec)
                .expect("a spec of the world's");
            (rank, world.play_offs[at].1.clone())
        })
        .collect();
    let league: [[u16; LEAGUE_PLACES]; RANK_SLOTS] = input.league;
    // SAFETY: the accessor gives the static's address.
    let deep = usize::from(unsafe { deep().cast::<u16>().read() });
    QualSetup {
        seed: input.seed,
        present: input.present,
        eps: input.eps,
        hold: input.hold,
        clubs: input
            .club
            .iter()
            .take(CLUBS + deep)
            .map(|club| QualClub {
                id: club.id,
                rank: club.rank,
                coef: club.coef,
                strength: club.str_,
            })
            .collect(),
        league,
        cup: input.cup,
        manager: input.manager,
        force: input.force,
        lcup: input.lcup,
        eplay,
        // SAFETY: a plain read of a global the lock's holder owns.
        cup_only_file: unsafe { access::UQ_CUPONLY_FILE[0] },
    }
}

/// The ranking (`s_rankC`, `s_rankN` of them).
fn ranking() -> Vec<u8> {
    // SAFETY: the accessors give the statics' addresses.
    unsafe {
        let count = rank_count().cast::<i32>().read();
        let countries = rank_countries().cast::<[u8; RANKED]>().read();
        countries
            .iter()
            .take(usize::try_from(count).unwrap_or_default())
            .copied()
            .collect()
    }
}

/// What upstream holds after a call that answered `answer`.
fn after(world: &QualWorld, answer: QualAnswer) -> QualAfter {
    let (listed_records, pooled) = std::mem::take(&mut *APPENDED.lock().expect("the appends"));
    let selected = std::mem::take(&mut *SELECTED.lock().expect("the selections"));
    let (_, retired) = level_cup::take_calls();
    // SAFETY: the accessors give the statics' addresses; `g_uqState` is the uefa_access unit's
    // `uq_state`; upstream's functions read their statics.
    unsafe {
        let state = (&raw const coef::g_uqState).cast::<access::uq_state>();
        let first = ties().cast::<coef::CompetitionCup>().cast_const();
        QualAfter {
            coef: super::uefa_coef::read_state(),
            state: super::uefa_access::read_state(&*state),
            ranking: ranking(),
            input: input(world),
            listed: coef::UefaQual_Listed(),
            keeps_conference_holder: coef::UefaQual_KeepsUeclHolder(),
            on_pending: (on().cast::<u8>().read(), pending().cast::<u8>().read()),
            listed_records,
            pooled,
            ties: std::array::from_fn(|at| level_cup::read_record(first.add(at).cast())),
            tie_substitutes: std::array::from_fn(|at| {
                let header = first.add(at).read_unaligned().header;
                header.subsAndPointsForWin.cast_unsigned()
            }),
            answer,
            tie_winner: tie_winner().cast::<u16>().read(),
            retired,
            selected,
            copies: copies_lists(),
        }
    }
}

/// See [`crate::Oracle::uefa_qual`].
pub(crate) fn run(world: &QualWorld, process: &QualProcess, calls: &[QualCall]) -> Vec<QualAfter> {
    super::uefa_coef::set_world(&world.coef);
    super::uefa_coef::write_state(&process.coef);
    super::uefa_coef::set_real_qualifying_points(true);
    stubs::set_league_playoffs(Some(&world.play_offs));
    let state = super::uefa_access::write_state(&process.state);
    assert!(process.ranking.len() <= RANKED, "64 associations ranked");
    APPENDED.lock().expect("the appends").0.clear();
    APPENDED.lock().expect("the appends").1.clear();
    SELECTED.lock().expect("the selections").clear();
    let _ = level_cup::take_calls();
    let phase_size = std::mem::size_of::<coef::CompetitionLeaguePhase>();
    assert!(
        len(&raw const copies::_euroCupCopy) >= phase_size
            && len(&raw const copies::_cupWinnersCupCopy) >= phase_size
            && len(&raw const copies::_uefaCupCopy) >= phase_size,
        "the European cups' copies hold a league phase"
    );
    // SAFETY: plain reads of globals the lock's holder owns, each its size.
    let saved_copies = unsafe {
        (
            copies::_euroCupCopy,
            copies::_cupWinnersCupCopy,
            copies::_uefaCupCopy,
        )
    };
    // SAFETY: plain writes of globals the lock's holder owns and of the statics through their
    // accessors, each within its size; the structs are plain integers and null pointers.
    unsafe {
        (&raw mut coef::g_uqState)
            .cast::<access::uq_state>()
            .write(*state);
        let mut countries = [0; RANKED];
        countries[..process.ranking.len()].copy_from_slice(&process.ranking);
        rank_countries().cast::<[u8; RANKED]>().write(countries);
        rank_count()
            .cast::<i32>()
            .write(i32::try_from(process.ranking.len()).expect("64"));
        assert_eq!(records_size(), RECORD_LEN * CLUB_SLOTS, "the records' size");
        deep().cast::<u16>().write(0);
        below_count().cast::<i32>().write(0);
        records().cast::<u8>().write_bytes(0, records_size());
        on().cast::<u8>().write(0);
        keep_conference().cast::<u8>().write(0);
        pending().cast::<u8>().write(0);
        listed().cast::<u16>().write(0);
        ties()
            .cast::<[coef::CompetitionCup; TIES]>()
            .write(std::mem::zeroed());
        tie_winner().cast::<u16>().write(0);
        for copy in cup_copies() {
            copy.write_bytes(0, phase_size);
        }
        access::UQ_IN = std::mem::zeroed();
        access::UQ_OUT = std::mem::zeroed();
        access::UQ_R = std::mem::zeroed();
        access::UQ_NCP = 0;
        access::UQ_CUPONLY_FILE = [0; 4];
        access::UQ_S = std::ptr::null_mut();
    }
    let afters = calls
        .iter()
        .map(|call| {
            // SAFETY: the globals upstream reads written first; the grids' run holds a country's
            // records.
            let answer = unsafe {
                match call {
                    QualCall::KeepTable(table) => {
                        let assigned = stubs::ASSIGNED;
                        set_kept_table(table);
                        coef::UefaQual_KeepTable();
                        stubs::ASSIGNED = assigned;
                        QualAnswer::None
                    }
                    QualCall::Country(records, [champions, winners, uefa]) => {
                        coef::_euroCupTitleHolderTeamId = *champions;
                        coef::_cupWinnersCupTitleHolderTeamId = *winners;
                        coef::_uefaCupTitleHolderTeamId = *uefa;
                        let grids = (&raw mut globals::_primaryQualifiedTeamGrids).cast::<u8>();
                        for (at, record) in records.iter().enumerate() {
                            grids
                                .add(at * RECORD_LEN)
                                .copy_from_nonoverlapping(record.as_ptr(), RECORD_LEN);
                        }
                        coef::UefaQual_Country();
                        QualAnswer::None
                    }
                    &QualCall::Fill([champions, winners, uefa], club, national) => {
                        coef::_euroCupTitleHolderTeamId = champions;
                        coef::_cupWinnersCupTitleHolderTeamId = winners;
                        coef::_uefaCupTitleHolderTeamId = uefa;
                        stubs::_selTeamNumber = club;
                        stubs::_isNationalSelector = u16::from(national);
                        coef::UefaQual_Fill();
                        QualAnswer::None
                    }
                    QualCall::Post => {
                        coef::UefaQual_Post();
                        QualAnswer::None
                    }
                    &QualCall::Season(played, results, drawn) => {
                        coef::g_uqState.k = played;
                        coef::g_uqState.res = results;
                        if drawn {
                            coef::g_uefaCoef.done = 0;
                        }
                        QualAnswer::None
                    }
                    &QualCall::SeasonTie(club) => {
                        stubs::_selTeamNumber = club;
                        let mut index = 0;
                        let record = coef::UefaQual_SeasonTie(&raw mut index);
                        QualAnswer::Tie(tie_of(record), index)
                    }
                    &QualCall::RestoreTie(index, club) => {
                        stubs::_selTeamNumber = club;
                        let record = coef::UefaQual_RestoreTie(index);
                        QualAnswer::Tie(tie_of(record), 0)
                    }
                    &QualCall::TieDecided(comp_id, (first, second, second_won), club) => {
                        stubs::_selTeamNumber = club;
                        diy::_diyCompetitionStart.base.field_2E = comp_id;
                        coef::upstream_UefaQual_TieDecided(first, second, i32::from(second_won));
                        QualAnswer::None
                    }
                    &QualCall::Daily(club, national) => {
                        stubs::_selTeamNumber = club;
                        stubs::_isNationalSelector = u16::from(national);
                        coef::UefaQual_Daily();
                        QualAnswer::None
                    }
                    &QualCall::RoundName(comp_id) => {
                        QualAnswer::Number(coef::upstream_UefaQual_RoundStringIndex(comp_id))
                    }
                }
            };
            after(world, answer)
        })
        .collect();
    // SAFETY: plain writes of globals the lock's holder owns, as they were.
    unsafe {
        (
            copies::_euroCupCopy,
            copies::_cupWinnersCupCopy,
            copies::_uefaCupCopy,
        ) = saved_copies;
    }
    let _ = level_cup::take_calls();
    super::uefa_coef::reset();
    stubs::set_league_playoffs(None);
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { access::UQ_S = std::ptr::null_mut() };
    afters
}
