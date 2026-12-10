//! src/uefa_coef.c: a world's UEFA coefficients on a world a test sets. The stubs here answer
//! its seeds (`World_UefaSeeds`), its league phases (`World_LeaguePhaseCups`) and the season's
//! qualifying ties' points (`uq_coef`, src/uefa_access.c's, the career's: M7); a team file's
//! country is [`stubs::World_FileCountry`]'s, the second files set here. `g_uefaCoef` is written
//! from the test's state before an operation and read back after it.

use std::ffi::c_void;

use super::bindings::uefa_access_c as access;
use super::bindings::uefa_coef_c as coef;
use super::bindings::world_data_c::{WorldUefaClub, WorldUefaCountry, WorldUefaSeeds};
use super::stubs;
use crate::uefa_coef::{CUPS, CoefAnswer, CoefOp, CoefSetup, CoefState, SEASONS};

/// The clubs `g_uefaCoef` holds (`UEFA_COEF_CLUBS`).
const CLUBS: usize = 1024;

/// The qualifying ties' points `UQ_CP` holds (`2 * NBR`).
const QUALIFYING: usize = 640;

unsafe extern "C" {
    /// The address of `close_season` (`static void close_season(void)`).
    #[link_name = "oracle_static_uefa_coef_close_season"]
    fn close_season_address() -> *mut c_void;
    /// The address of `s_rankC` (`uint8_t[64]`).
    #[link_name = "oracle_static_uefa_coef_s_rankC"]
    fn rank_countries() -> *mut c_void;
    /// The address of `s_rankN` (`int32_t`).
    #[link_name = "oracle_static_uefa_coef_s_rankN"]
    fn rank_count() -> *mut c_void;
}

/// The seeds `World_UefaSeeds` answers: their arrays and the struct over them.
struct Seeds {
    /// `countries`.
    countries: Vec<WorldUefaCountry>,
    /// `clubs`.
    clubs: Vec<WorldUefaClub>,
    /// The struct, its arrays the two above.
    seeds: WorldUefaSeeds,
}

/// The seeds set, none for none.
static mut SEEDS: Option<Box<Seeds>> = None;

/// Whether the world plays league phases.
static mut PHASES: bool = false;

/// The qualifying ties' points `uq_coef` gives: each club's team word, units, whether counted.
static mut QUALIFYING_POINTS: Vec<(u16, u8, bool)> = Vec::new();

/// A byte `World_LeaguePhaseCups` points at: its callers here only test the pointer.
static mut PHASE_CUPS: u8 = 0;

/// Whether `uq_coef` is the Mod's own over `UQ_S` (a test of the qualifying's season end), not
/// the test's points.
static mut REAL_QUALIFYING_POINTS: bool = false;

/// Whether `uq_coef` is the Mod's own (`upstream_uq_coef`) until [`reset`].
pub(super) fn set_real_qualifying_points(real: bool) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { REAL_QUALIFYING_POINTS = real };
}

/// The world's coefficients' seeds (src/world_baked.c `World_UefaSeeds`): the test's, none
/// for none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_UefaSeeds() -> *const WorldUefaSeeds {
    // SAFETY: a plain read of a global the lock's holder owns, not written while upstream reads
    // it.
    unsafe {
        (&raw const SEEDS)
            .as_ref()
            .expect("a global")
            .as_ref()
            .map_or(std::ptr::null(), |seeds| &raw const seeds.seeds)
    }
}

/// The world's league-phase cups (src/world_baked.c `World_LeaguePhaseCups`): a pointer when
/// the test's world plays them, none otherwise.
///
/// # Safety
///
/// `places` and `count` are a pointer and an integer to write.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn World_LeaguePhaseCups(
    places: *mut *const [u8; 4],
    count: *mut i32,
) -> *mut c_void {
    // SAFETY: the caller's; plain reads of globals the lock's holder owns.
    unsafe {
        *places = std::ptr::null();
        *count = 0;
        if PHASES {
            (&raw mut PHASE_CUPS).cast()
        } else {
            std::ptr::null_mut()
        }
    }
}

/// The season's qualifying ties' points (src/uefa_access.c `uq_coef`): the test's, each club's
/// team word the Mod's (its bytes swapped).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn uq_coef() {
    // SAFETY: plain writes of globals the lock's holder owns; the points fit `UQ_CP`. The Mod's
    // own reads `UQ_S`, which its caller set.
    unsafe {
        if REAL_QUALIFYING_POINTS {
            access::upstream_uq_coef();
            return;
        }
        let points = (&raw const QUALIFYING_POINTS).as_ref().expect("a global");
        let all = (&raw mut access::UQ_CP).as_mut().expect("a global");
        for (slot, &(team, units, counted)) in all.iter_mut().zip(points.iter().take(QUALIFYING)) {
            slot.team = team.swap_bytes();
            slot.units = units;
            slot.count = u8::from(counted);
        }
        access::UQ_NCP = u32::try_from(points.len().min(QUALIFYING)).expect("640 points");
    }
}

/// Nothing set: no seeds, no league phases, no qualifying points (the test's).
pub(crate) fn reset() {
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        SEEDS = None;
        PHASES = false;
        REAL_QUALIFYING_POINTS = false;
        (&raw mut QUALIFYING_POINTS)
            .as_mut()
            .expect("a global")
            .clear();
    }
}

/// `setup` as the stubs answer it.
pub(super) fn set_world(setup: &CoefSetup) {
    let seeds = setup.seeds.as_ref().map(|setup| {
        let mut seeds = Box::new(Seeds {
            countries: setup
                .associations
                .iter()
                .map(|&(country, seasons)| WorldUefaCountry { country, seasons })
                .collect(),
            clubs: setup
                .clubs
                .iter()
                .map(|&(team, units)| {
                    let [country, ordinal] = team.to_be_bytes();
                    WorldUefaClub {
                        country,
                        ordinal,
                        units,
                    }
                })
                .collect(),
            seeds: WorldUefaSeeds {
                countries: std::ptr::null(),
                nCountries: 0,
                clubs: std::ptr::null(),
                nClubs: 0,
                cupOnly: setup.cup_only,
            },
        });
        seeds.seeds.countries = seeds.countries.as_ptr();
        seeds.seeds.nCountries = i32::try_from(seeds.countries.len()).expect("a few");
        seeds.seeds.clubs = seeds.clubs.as_ptr();
        seeds.seeds.nClubs = i32::try_from(seeds.clubs.len()).expect("a few hundred");
        seeds
    });
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        SEEDS = seeds;
        PHASES = setup.phases;
        stubs::set_second_files(&setup.second_files);
    }
}

/// `state` written as `g_uefaCoef`.
pub(super) fn write_state(state: &CoefState) {
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe {
        let c = (&raw mut coef::g_uefaCoef).as_mut().expect("a global");
        c.init = state.init;
        c.ring = state.ring;
        c.done = state.done;
        c.teams = state.teams;
        c.pts = state.points;
        c.hist = state.seasons;
        c.nClubs = u16::try_from(state.clubs.len().min(CLUBS)).expect("1024 clubs");
        for (index, club) in c.club.iter_mut().enumerate() {
            let &(team, pts, hist) = state.clubs.get(index).unwrap_or(&(0, 0, [0; SEASONS]));
            *club = coef::UefaClubCoef { team, pts, hist };
        }
        c.prevN = state.previous_counts;
        c.prev = state.previous;
        c.fin = state.finals;
        c.phaseEnded = state.phase_ended;
    }
}

/// `g_uefaCoef` read.
pub(super) fn read_state() -> CoefState {
    // SAFETY: a plain read of a global the lock's holder owns.
    let c = unsafe { (&raw const coef::g_uefaCoef).as_ref() }.expect("a global");
    CoefState {
        init: c.init,
        ring: c.ring,
        done: c.done,
        teams: c.teams,
        points: c.pts,
        seasons: c.hist,
        clubs: c
            .club
            .iter()
            .take(usize::from(c.nClubs))
            .map(|club| (club.team, club.pts, club.hist))
            .collect(),
        previous_counts: c.prevN,
        previous: c.prev,
        finals: c.fin,
        phase_ended: c.phaseEnded,
    }
}

/// `s_rankN` before a close: no ranking taken (`close_season` ranks whenever it closes).
const NOT_RANKED: i32 = -1;

/// The ranking `close_season` took (`s_rankC`, `s_rankN` of them), none when it did not close
/// (`s_rankN` still [`NOT_RANKED`]).
fn ranking() -> Option<Vec<u8>> {
    // SAFETY: the accessors give the statics' addresses; the count is at most the array's 64.
    unsafe {
        let count = rank_count().cast::<i32>().read();
        let countries = rank_countries().cast::<[u8; 64]>().read();
        (count != NOT_RANKED).then(|| {
            countries
                .iter()
                .take(usize::try_from(count).unwrap_or_default())
                .copied()
                .collect()
        })
    }
}

/// `count` of `teams`, as upstream takes a count of words.
fn count(teams: &[u16]) -> i32 {
    i32::try_from(teams.len()).expect("a few clubs")
}

/// `op` on `state` in the world `setup`: its answer, the state after.
pub(crate) fn apply(setup: &CoefSetup, state: &CoefState, op: &CoefOp) -> (CoefAnswer, CoefState) {
    set_world(setup);
    write_state(state);
    // SAFETY: upstream's functions over the globals just written; the words passed are as many
    // as each count states.
    let answer = unsafe {
        match op {
            CoefOp::Reset => {
                coef::UefaCoef_Reset();
                CoefAnswer::None
            }
            CoefOp::StageStart(comp, teams) => {
                coef::upstream_UefaCoef_StageStart(*comp, teams.as_ptr(), count(teams));
                CoefAnswer::None
            }
            &CoefOp::Result(comp, home, away, goals1, goals2) => {
                coef::upstream_UefaCoef_Result(comp, home, away, goals1, goals2);
                CoefAnswer::None
            }
            CoefOp::PhaseEnd(comp, order) => {
                coef::upstream_UefaCoef_PhaseEnd(*comp, order.as_ptr());
                CoefAnswer::None
            }
            CoefOp::Draw(comp, stage, teams) => {
                coef::upstream_UefaCoef_Draw(*comp, *stage, teams.as_ptr(), count(teams));
                CoefAnswer::None
            }
            &CoefOp::PotKey(comp, team, value, holder) => {
                coef::_euroCupTitleHolderTeamId = holder;
                CoefAnswer::Number(coef::upstream_UefaCoef_PotKey(comp, team, value))
            }
            &CoefOp::Club(team) => CoefAnswer::Number(coef::upstream_UefaCoef_Club(team)),
            &CoefOp::AssociationRank(country) => {
                CoefAnswer::Rank(coef::UefaCoef_AssociationRank(country))
            }
            CoefOp::Close(holders, points) => {
                let [champions, winners, uefa]: [u16; CUPS] = *holders;
                coef::_euroCupTitleHolderTeamId = champions;
                coef::_cupWinnersCupTitleHolderTeamId = winners;
                coef::_uefaCupTitleHolderTeamId = uefa;
                *(&raw mut QUALIFYING_POINTS).as_mut().expect("a global") = points.clone();
                rank_count().cast::<i32>().write(NOT_RANKED);
                let close: unsafe extern "C" fn() = std::mem::transmute(close_season_address());
                close();
                CoefAnswer::Closed(ranking())
            }
        }
    };
    let after = read_state();
    reset();
    (answer, after)
}
