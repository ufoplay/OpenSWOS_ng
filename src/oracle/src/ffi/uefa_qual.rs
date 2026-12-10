//! src/uefa_coef.c's qualifying season end (`UefaQual_Country`, `UefaQual_Fill`,
//! `UefaQual_Post`) over the world and the process a test sets: the coefficients' stubs
//! (`ffi::uefa_coef`, `uq_coef` the Mod's own), the leagues' play-off specs
//! (`stubs::set_league_playoffs`), the statics written through the unit's accessors. Its appends
//! to the cups' lists and the pool (`Career_AppendTeamToEuroCupListN`,
//! `Career_AppendTeamToTmdTeamPool`, renamed `upstream_*` in the unit) are recorded here.

use std::ffi::c_void;
use std::sync::Mutex;

use super::bindings::swos_globals_c as globals;
use super::bindings::uefa_access_c as access;
use super::bindings::uefa_coef_c as coef;
use super::stubs;
use crate::uefa_access::{LEAGUE_PLACES, QualClub, QualSetup, RANK_SLOTS};
use crate::uefa_qual::{QualAfter, QualCall, QualProcess, QualWorld, RECORD_LEN};

/// The clubs of the input (`nclub` after a fill: the 550 seen, a slot for each holder).
const CLUBS: usize = 553;

/// The ranking's room (`s_rankC[64]`).
const RANKED: usize = 64;

unsafe extern "C" {
    /// The address of `s_rankC` (`uint8_t[64]`).
    #[link_name = "oracle_static_uefa_coef_s_rankC"]
    fn rank_countries() -> *mut c_void;
    /// The address of `s_rankN` (`int32_t`).
    #[link_name = "oracle_static_uefa_coef_s_rankN"]
    fn rank_count() -> *mut c_void;
    /// The address of `s_rec` (`TeamFileEx[550]`).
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

/// `UQ_IN` read: its clubs all [`CLUBS`], each play-offs' spec the world's of its pointer.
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
    QualSetup {
        seed: input.seed,
        present: input.present,
        eps: input.eps,
        hold: input.hold,
        clubs: input
            .club
            .iter()
            .take(CLUBS)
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

/// What upstream holds after a call.
fn after(world: &QualWorld) -> QualAfter {
    let (listed_records, pooled) = std::mem::take(&mut *APPENDED.lock().expect("the appends"));
    // SAFETY: the accessors give the statics' addresses; `g_uqState` is the uefa_access unit's
    // `uq_state`; upstream's functions read their statics.
    unsafe {
        let state = (&raw const coef::g_uqState).cast::<access::uq_state>();
        let ties = ties().cast::<[coef::CompetitionCup; 3]>().read();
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
            ties: ties.map(|tie| {
                let seeds = tie.teamSeedList;
                let header = tie.header;
                let comp = header.comp;
                (
                    header.teams,
                    comp.compId,
                    comp.beginMonth,
                    u16::from_be_bytes([seeds[1].countryNumber, seeds[1].teamOrdinal]),
                )
            }),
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
        assert_eq!(records_size(), RECORD_LEN * 550, "the records' size");
        records().cast::<u8>().write_bytes(0, records_size());
        on().cast::<u8>().write(0);
        keep_conference().cast::<u8>().write(0);
        pending().cast::<u8>().write(0);
        listed().cast::<u16>().write(0);
        ties()
            .cast::<[coef::CompetitionCup; 3]>()
            .write(std::mem::zeroed());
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
            unsafe {
                match call {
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
                    }
                    &QualCall::Fill([champions, winners, uefa], club, national) => {
                        coef::_euroCupTitleHolderTeamId = champions;
                        coef::_cupWinnersCupTitleHolderTeamId = winners;
                        coef::_uefaCupTitleHolderTeamId = uefa;
                        stubs::_selTeamNumber = club;
                        stubs::_isNationalSelector = u16::from(national);
                        coef::UefaQual_Fill();
                    }
                    QualCall::Post => coef::UefaQual_Post(),
                    &QualCall::Season(played, results, drawn) => {
                        coef::g_uqState.k = played;
                        coef::g_uqState.res = results;
                        if drawn {
                            coef::g_uefaCoef.done = 0;
                        }
                    }
                }
            }
            after(world)
        })
        .collect();
    super::uefa_coef::reset();
    stubs::set_league_playoffs(None);
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { access::UQ_S = std::ptr::null_mut() };
    afters
}
