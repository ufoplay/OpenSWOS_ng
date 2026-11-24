//! src/league_phase.c's pure part: the pots, the draw (its generator its own, seeded by the
//! call), the draw's rules, the table.

use super::bindings::league_phase_c as phase;
use crate::league_phase::{CLUBS, MATCHES, PhaseRowSetup};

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
