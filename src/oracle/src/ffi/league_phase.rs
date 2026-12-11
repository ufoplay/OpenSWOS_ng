//! src/league_phase.c's pure part: the pots, the draw (its generator its own, seeded by the
//! call), the draw's rules, the table.

use super::bindings::league_phase_c as phase;
use super::bindings::world_finance_c as finance;
use crate::league_phase::{CLUBS, MATCHES, PhaseCall, PhaseRowSetup, PhaseWorld};

/// `LeaguePhase_Pots`: each position's club.
pub(crate) fn pots(keys: &[u32; CLUBS], countries: &[u8; CLUBS], six: bool) -> [u8; CLUBS] {
    let mut order = [0u8; CLUBS];
    // SAFETY: arrays of the 36 the function reads and writes; the lock's holder calls.
    unsafe {
        phase::LeaguePhase_Pots(
            keys.as_ptr(),
            countries.as_ptr(),
            i32::from(six),
            order.as_mut_ptr(),
        );
    }
    order
}

/// `LeaguePhase_Draw`, then `LeaguePhase_Relaxed`: its return, its matches (all 144 slots, as
/// the call left them), how far it relaxed.
pub(crate) fn draw(countries: &[u8; CLUBS], six: bool, seed: u32) -> (i32, Vec<[u8; 2]>, i32) {
    let mut calendar = [[0u8; 2]; MATCHES];
    // SAFETY: the countries of the 36 and a calendar of the 144 matches the function writes at
    // most; the lock's holder calls.
    unsafe {
        let drawn = phase::LeaguePhase_Draw(
            countries.as_ptr(),
            i32::from(six),
            seed,
            calendar.as_mut_ptr(),
        );
        (drawn, calendar.to_vec(), phase::LeaguePhase_Relaxed())
    }
}

/// `LeaguePhase_Check`.
///
/// # Panics
///
/// When `calendar` is shorter than the format's matches, or holds a club past the 36 (upstream
/// reads past its arrays then).
pub(crate) fn check(countries: &[u8; CLUBS], six: bool, calendar: &[[u8; 2]]) -> i32 {
    let matches = if six { MATCHES * 3 / 4 } else { MATCHES };
    assert!(calendar.len() >= matches, "a full calendar");
    assert!(
        calendar
            .iter()
            .flatten()
            .all(|&club| usize::from(club) < CLUBS),
        "clubs of the 36"
    );
    // SAFETY: a calendar of the format's matches at least, of clubs of the 36; the lock's
    // holder calls.
    unsafe { phase::LeaguePhase_Check(countries.as_ptr(), i32::from(six), calendar.as_ptr()) }
}

/// `LeaguePhase_Rank`: each place's row.
///
/// # Panics
///
/// When `calendar` holds a club past the 36, or more than 144 matches.
pub(crate) fn rank(
    rows: &[PhaseRowSetup; CLUBS],
    calendar: &[[u8; 2]],
    finished: bool,
) -> [u8; CLUBS] {
    assert!(calendar.len() <= MATCHES, "144 matches at most");
    assert!(
        calendar
            .iter()
            .flatten()
            .all(|&club| usize::from(club) < CLUBS),
        "clubs of the 36"
    );
    let rows: Vec<phase::LeaguePhaseRow> = rows
        .iter()
        .map(|row| phase::LeaguePhaseRow {
            points: row.points,
            goalsFor: row.goals_for,
            goalsAgainst: row.goals_against,
            wins: row.wins,
            awayGoals: row.away_goals,
            awayWins: row.away_wins,
            discipline: row.discipline,
            nameRank: row.name_rank,
            coef: row.coefficient,
        })
        .collect();
    let mut order = [0u8; CLUBS];
    // SAFETY: the 36 rows, a calendar of `matches` matches of clubs of the 36, the order of the
    // 36 written; the lock's holder calls.
    unsafe {
        phase::LeaguePhase_Rank(
            rows.as_ptr(),
            calendar.as_ptr(),
            i32::try_from(calendar.len()).expect("144 at most"),
            i32::from(finished),
            order.as_mut_ptr(),
        );
    }
    order
}

/// The league-phase world a test sets (`Oracle::set_phase_world`), none: the stubs answer none.
pub(crate) static mut WORLD: Option<PhaseWorld> = None;

/// The calls out of the league phase's hooks, in their order.
pub(crate) static mut CALLS: Vec<PhaseCall> = Vec::new();

/// A byte `s_installed` points at while a league-phase world is set (upstream: the world's cups'
/// records; only its being set is read).
static INSTALLED: u8 = 0;

unsafe extern "C" {
    /// The address of `s_installed` (`const CompetitionLeaguePhase *`).
    #[link_name = "oracle_static_league_phase_s_installed"]
    fn installed() -> *mut std::ffi::c_void;
}

/// Sets the league-phase world `world` (upstream's hooks run; `s_installed` set), its calls
/// forgotten.
pub(crate) fn set_world(world: &PhaseWorld) {
    // SAFETY: plain writes to globals the lock's holder owns, `s_installed` a pointer.
    unsafe {
        WORLD = Some(world.clone());
        CALLS = Vec::new();
        super::stubs::_seasonPlaying = world.season;
        if let Some(club) = world.prized_club {
            super::stubs::_selTeamNumber = club;
        }
        installed().cast::<*const u8>().write(&raw const INSTALLED);
    }
}

/// No league-phase world (the lock's reset).
pub(crate) fn reset() {
    // SAFETY: plain writes to globals the lock's holder owns, `s_installed` a pointer.
    unsafe {
        WORLD = None;
        CALLS = Vec::new();
        super::stubs::_seasonPlaying = 0;
        installed().cast::<*const u8>().write(std::ptr::null());
    }
}

/// Whether a league-phase world is set.
pub(crate) fn on() -> bool {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { (&raw const WORLD).as_ref().expect("a global").is_some() }
}

/// The calls so far, taken.
pub(crate) fn calls() -> Vec<PhaseCall> {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { std::mem::take((&raw mut CALLS).as_mut().expect("a global")) }
}

/// The world set, read.
fn world() -> Option<&'static PhaseWorld> {
    // SAFETY: a plain read of a global the lock's holder owns, not written while read.
    unsafe { (&raw const WORLD).as_ref().expect("a global").as_ref() }
}

/// `call` recorded.
fn record(call: PhaseCall) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { (&raw mut CALLS).as_mut().expect("a global").push(call) };
}

/// `count` words at `words`.
fn words(words: *const u16, count: i32) -> Vec<u16> {
    let count = usize::try_from(count).unwrap_or_default();
    if count == 0 {
        return Vec::new();
    }
    // SAFETY: upstream passes `count` words.
    unsafe { std::slice::from_raw_parts(words, count).to_vec() }
}

/// Whether the world keeps coefficients (src/uefa_coef.c `UefaCoef_On`): upstream's while a test
/// runs a world's money.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaCoef_On() -> i32 {
    if super::world_finance::playing() {
        // SAFETY: upstream's over the coefficients' world the test set.
        return unsafe { super::bindings::uefa_coef_c::upstream_UefaCoef_On() };
    }
    i32::from(world().is_some_and(|world| world.coefficients.is_some()))
}

/// A club's coefficient (src/uefa_coef.c `UefaCoef_Club`): the world's table's, 0 for none;
/// upstream's while a test runs a world's money.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaCoef_Club(team: u16) -> u32 {
    if super::world_finance::playing() {
        // SAFETY: upstream's over the coefficients' world and state the test set.
        return unsafe { super::bindings::uefa_coef_c::upstream_UefaCoef_Club(team) };
    }
    world()
        .and_then(|world| world.coefficients.as_ref())
        .and_then(|table| table.iter().find(|&&(word, _)| word == team))
        .map_or(0, |&(_, coefficient)| coefficient)
}

/// A club's pot key (src/uefa_coef.c `UefaCoef_PotKey`): the world's table's, else `value`.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaCoef_PotKey(comp_id: u8, team: u16, value: u32) -> u32 {
    record(PhaseCall::PotKey(comp_id, team, value));
    world()
        .and_then(|world| world.pot_keys.iter().find(|&&(word, _)| word == team))
        .map_or(value, |&(_, key)| key)
}

/// The league phase's clubs drawn (src/uefa_coef.c `UefaCoef_StageStart`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaCoef_StageStart(comp_id: u8, teams: *const u16, count: i32) {
    record(PhaseCall::StageStarted(comp_id, words(teams, count)));
}

/// A result (src/uefa_coef.c `UefaCoef_Result`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaCoef_Result(
    comp_id: u8,
    home: u16,
    away: u16,
    goals1: u16,
    goals2: u16,
) {
    record(PhaseCall::Result(comp_id, home, away, goals1, goals2));
}

/// The phase's end (src/uefa_coef.c `UefaCoef_PhaseEnd`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaCoef_PhaseEnd(comp_id: u8, order: *const u16) {
    record(PhaseCall::CoefficientsPhaseEnd(comp_id, words(order, 36)));
}

/// A knockout round drawn (src/uefa_coef.c `UefaCoef_Draw`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaCoef_Draw(
    comp_id: u8,
    stage: i32,
    teams: *const u16,
    count: i32,
) {
    record(PhaseCall::CoefficientsDraw(
        comp_id,
        stage,
        words(teams, count),
    ));
}

/// Whether the prizes are paid (src/world_finance.c `UefaPrize_On`): upstream's while Europe
/// 1984-85 is the world played, else the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaPrize_On() -> i32 {
    // SAFETY: upstream's on the career's globals.
    super::stubs::world_8485(
        || unsafe { finance::upstream_UefaPrize_On() },
        i32::from(world().is_some_and(|world| world.prized_club.is_some())),
    )
}

/// The career club's result (src/world_finance.c `UefaPrize_Result`): recorded.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments, reason = "upstream's signature")]
pub(crate) extern "C-unwind" fn UefaPrize_Result(
    comp_id: u8,
    row: i32,
    played: u16,
    wins: u16,
    draws: u16,
    won: i32,
    drawn: i32,
    teams: *const u16,
) {
    if super::stubs::world_8485(|| true, false) {
        // SAFETY: upstream's on its own state; the caller's teams.
        unsafe {
            finance::upstream_UefaPrize_Result(
                comp_id, row, played, wins, draws, won, drawn, teams,
            );
        };
        return;
    }
    record(PhaseCall::PrizeResult {
        comp_id,
        row,
        line: [played, wins, draws],
        outcome: [won, drawn],
        teams: words(teams, 36),
    });
}

/// The phase's end's prizes (src/world_finance.c `UefaPrize_PhaseEnd`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaPrize_PhaseEnd(comp_id: u8, order: *const u16) {
    if super::stubs::world_8485(|| true, false) {
        // SAFETY: upstream's on its own state; the caller's order.
        unsafe { finance::upstream_UefaPrize_PhaseEnd(comp_id, order) };
        return;
    }
    record(PhaseCall::PrizesPhaseEnd(comp_id, words(order, 36)));
}

/// A stage reached's prizes (src/world_finance.c `UefaPrize_Stage`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UefaPrize_Stage(
    comp_id: u8,
    stage: i32,
    count: i32,
    teams: *const u16,
) {
    if super::stubs::world_8485(|| true, false) {
        // SAFETY: upstream's on its own state; the caller's teams.
        unsafe { finance::upstream_UefaPrize_Stage(comp_id, stage, count, teams) };
        return;
    }
    record(PhaseCall::PrizesStage(comp_id, stage, words(teams, count)));
}

/// The phase's final table for the cups' records (src/cup_record.c
/// `CupRecord_LeaguePhaseEnd`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CupRecord_LeaguePhaseEnd(
    comp_id: u8,
    teams: *const u16,
    points: *const u16,
    count: i32,
) {
    record(PhaseCall::RecordPhaseEnd(
        comp_id,
        words(teams, count),
        words(points, count),
    ));
}
