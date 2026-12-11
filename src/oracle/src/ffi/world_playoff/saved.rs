//! src/save_format_json.c's play-off sections (M8 #6k1: `world_playoff`, `stage_titles`,
//! `season_winners`, `league_stages`, `promedio`): upstream's career save writer over the
//! oracle's career globals with the parts a test writes (the stub's `g_worldPlayoff`, the
//! oracle's `g_worldStageTitle`, src/league_playoffs.c's `g_leagueStages`, `g_promedio`,
//! `g_leagueWinners`), and its loader's parts read back; the parts zero before and after (the
//! loader's resets, stubbed but for `LeaguePlayoffs_ResetStages`, as they leave them).

use super::super::bindings::league_playoffs_c as playoffs;
use super::super::bindings::world_playoff_c::{WorldPlayoffState, WorldStageTitle};
use super::super::{league_playoffs, save, stubs, world_winners};
use super::hooks::{read_state, write_state};
use super::{early_of, write_early};
use crate::knockouts::PromedioSetup;
use crate::play_off_save::PlayOffParts;

/// The parts zero.
fn clear() {
    // SAFETY: plain writes of globals the lock's holder owns; integers-only records, all 0 a
    // valid value of each.
    unsafe {
        stubs::g_worldPlayoff = std::mem::zeroed();
        save::g_worldStageTitle = std::mem::zeroed();
        playoffs::g_leagueStages = std::mem::zeroed();
        playoffs::g_promedio = std::mem::zeroed();
        playoffs::g_leagueWinners = std::mem::zeroed();
    }
}

/// `parts` written.
fn set(parts: &PlayOffParts) {
    // SAFETY: an integers-only record: all 0 is its none.
    let mut state: WorldPlayoffState = unsafe { std::mem::zeroed() };
    write_state(&mut state, &parts.state);
    write_early(&mut state, &parts.early);
    // SAFETY: the same header's record as both units' bindings declare it (`transmute` checks
    // their sizes); a plain write of a global the lock's holder owns.
    unsafe {
        stubs::g_worldPlayoff =
            std::mem::transmute::<WorldPlayoffState, playoffs::WorldPlayoffState>(state);
    }
    // SAFETY: plain writes of globals the lock's holder owns.
    let titles = unsafe { (&raw mut save::g_worldStageTitle).as_mut() }.expect("a global");
    for (title, &(season, done, teams, globals, club_result, play_off)) in
        titles.iter_mut().zip(&parts.titles)
    {
        *title = WorldStageTitle {
            season,
            done,
            team: teams,
            glob: globals,
            clubResult: club_result,
            pidx1: play_off,
        };
    }
    // SAFETY: as above.
    let banks = unsafe { (&raw mut playoffs::g_leagueStages).as_mut() }.expect("a global");
    let row = |&[team, glob, won, gf, ga, pts]: &[u16; 6]| playoffs::sr_row {
        team,
        glob,
        won,
        gf,
        ga,
        pts,
    };
    for (bank, setup) in banks.iter_mut().zip(&parts.banks) {
        bank.used = setup.used;
        bank.key = setup.key;
        bank.fresh = setup.fresh;
        bank.n = setup.counts;
        for (table, rows) in bank.r.iter_mut().zip(setup.tables.iter()) {
            for (kept, saved) in table.iter_mut().zip(rows) {
                *kept = row(saved);
            }
        }
        bank.kept_div = setup.kept_division;
        bank.n_kept = setup.kept_count;
        for (kept, saved) in bank.kept.iter_mut().zip(setup.kept.iter()) {
            *kept = row(saved);
        }
    }
    // SAFETY: as above.
    let promedio = unsafe { (&raw mut playoffs::g_promedio).as_mut() }.expect("a global");
    promedio.init = parts.promedio.init;
    promedio.n = parts.promedio.count;
    for (club, &(glob, points, matches)) in promedio.c.iter_mut().zip(parts.promedio.clubs.iter()) {
        club.glob = glob;
        club.p = points;
        club.m = matches;
    }
    world_winners::write_record(&parts.winners);
}

/// The parts now.
fn read() -> PlayOffParts {
    // SAFETY: as in `set`; a plain read of a global the lock's holder owns.
    let state = unsafe {
        std::mem::transmute::<playoffs::WorldPlayoffState, WorldPlayoffState>(stubs::g_worldPlayoff)
    };
    // SAFETY: plain reads of globals the lock's holder owns.
    let titles = unsafe { (&raw const save::g_worldStageTitle).as_ref() }.expect("a global");
    // SAFETY: as above.
    let promedio = unsafe { (&raw const playoffs::g_promedio).as_ref() }.expect("a global");
    PlayOffParts {
        state: read_state(&state),
        early: early_of(&state),
        titles: titles.map(|title| {
            (
                title.season,
                title.done,
                title.team,
                title.glob,
                title.clubResult,
                title.pidx1,
            )
        }),
        banks: league_playoffs::stage_banks(),
        promedio: PromedioSetup {
            init: promedio.init,
            count: promedio.n,
            clubs: Box::new(promedio.c.map(|club| (club.glob, club.p, club.m))),
        },
        winners: world_winners::read_record(),
    }
}

/// See [`crate::Oracle::write_play_off_save`].
pub(crate) fn write(parts: &PlayOffParts) -> Result<Vec<u8>, i16> {
    clear();
    set(parts);
    let bytes = save::write_career();
    clear();
    bytes
}

/// See [`crate::Oracle::load_play_off_save`].
pub(crate) fn load(bytes: &[u8]) -> Result<(i16, PlayOffParts), u16> {
    clear();
    let result = save::load_career(bytes);
    let parts = read();
    clear();
    result.map(|result| (result, parts))
}
