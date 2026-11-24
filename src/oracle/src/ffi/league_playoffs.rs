//! src/league_playoffs.c: a league's stage tables (`g_leagueStages`), read; reset as upstream
//! resets them (`LeaguePlayoffs_ResetStages`).

use super::bindings::diy_competition_c as diy;
use super::bindings::league_groups_c as groups;
use super::bindings::league_playoffs_c as playoffs;
use super::bindings::swos_amiga_data_imports_c as data;
use super::bindings::swos_globals_c as globals;
use super::bindings::team_pool_c as pool;
use super::{stubs, tables};
use crate::knockouts::{BankSetup, PromedioSetup, RowSetup, WinnersSetup};
use crate::season_end::{DecideSetup, Decided, PoolSetup, SeasonTables};

/// A row of the setup's.
fn row_setup(row: &playoffs::sr_row) -> RowSetup {
    [row.team, row.glob, row.won, row.gf, row.ga, row.pts]
}

/// Every league's stage tables now, bank by bank.
pub(crate) fn stage_banks() -> Vec<BankSetup> {
    // SAFETY: a plain read of a global the lock's holder owns.
    let banks = unsafe { (&raw const playoffs::g_leagueStages).as_ref() }.expect("a global");
    banks
        .iter()
        .map(|bank| BankSetup {
            used: bank.used,
            key: bank.key,
            fresh: bank.fresh,
            counts: bank.n,
            tables: Box::new(bank.r.map(|table| table.map(|kept| row_setup(&kept)))),
            kept_division: bank.kept_div,
            kept_count: bank.n_kept,
            kept: Box::new(bank.kept.map(|kept| row_setup(&kept))),
        })
        .collect()
}

/// Every bank free, the promedio's history cleared (upstream's at a new career).
pub(super) fn reset() {
    // SAFETY: the functions clear globals the lock's holder owns; plain writes to others.
    unsafe {
        playoffs::LeaguePlayoffs_ResetStages();
        pool::TeamPool_Reset();
        playoffs::g_leagueWinners = std::mem::zeroed();
        playoffs::LeaguePlayoffs_TestHeld = 0;
    }
    statics::reset();
}

/// `tables`' readers' answers with `World_Current` answering World 2026-27 for the reads alone.
pub(crate) fn world_2627_season_tables() -> SeasonTables {
    // SAFETY: a plain read and write of a global the lock's holder owns, put back after.
    let world = unsafe { stubs::WORLD };
    // SAFETY: as above.
    unsafe { stubs::WORLD = stubs::WORLD_2627 };
    let tables = SeasonTables {
        playoffs: tables::league_playoffs(),
        promedio: tables::promedio(),
        groups: tables::league_groups(),
        pools: tables::team_pools(),
        cups: tables::world_cups(),
    };
    // SAFETY: the world it had put back.
    unsafe { stubs::WORLD = world };
    tables
}

/// Team file `country`'s first global number.
pub(crate) fn team_file_base(country: u8) -> u16 {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { data::_teamsCountryNumbers[usize::from(country)] }
}

/// The top division's places the top table is read for (a table's 32).
const TOP: usize = 32;

/// The bytes of a team record (`TeamFileEx`).
const RECORD: usize = 684;

/// `setup`'s season end, World 2026-27's tables answering.
pub(crate) fn decide(setup: &DecideSetup) -> Decided {
    // SAFETY: plain writes to globals the lock's holder owns, then the functions over them: the
    // images written as `_diyCompetitionStart`, each division's teams named and numbered, the
    // grid's numbers within its records, the tables as large as every global number they read
    // (the test's).
    unsafe {
        stubs::WORLD_2627_TABLES = true;
        playoffs::LeaguePlayoffs_Begin();
        for (division, (image, teams, words)) in setup.divisions.iter().enumerate() {
            super::play::set_teams(teams);
            super::play::set_words(teams, words);
            super::play::write_competition(image);
            playoffs::LeaguePlayoffs_KeepTable(
                (&raw const diy::_diyCompetitionStart).cast(),
                u16::try_from(division).expect("16 divisions"),
            );
        }
        let grids = (&raw mut globals::_primaryQualifiedTeamGrids).cast::<u8>();
        for (place, &team) in setup.grid.iter().enumerate() {
            data::_cachedPrimaryQualifiedTeamIds[place] = team;
            grids
                .add(place * RECORD)
                .copy_from_nonoverlapping(team.to_be_bytes().as_ptr(), 2);
        }
        stubs::_selTeamNumber = setup.manager;
        diy::_careerTeam.team.globalTeamNumber = setup.career_global.cast_signed();
        playoffs::LeaguePlayoffs_TestHeld = i32::from(setup.test_held);
        let (kind, winner, [first, second]) = setup.played;
        stubs::g_worldPlayoff.kind = kind;
        stubs::g_worldPlayoff.winner = winner;
        stubs::g_worldPlayoff.team[0] = first;
        stubs::g_worldPlayoff.team[1] = second;
        stubs::LEAGUE_CUP_WINNER = setup.cup_winner;
        stubs::_playPromotedAnimation = 0;
        stubs::_playRelegatedAnimation = 0;
        let mut scratch = setup.scratch.clone();
        playoffs::LeaguePlayoffs_Decide(
            u16::from(setup.country),
            setup.table.as_ptr(),
            scratch.as_mut_ptr(),
        );
        let mut top = [0u16; TOP];
        let count = playoffs::LeaguePlayoffs_TopTable(
            top.as_mut_ptr(),
            i32::try_from(top.len()).expect("a few"),
        );
        let entering = statics::entering();
        let mut applied = scratch.clone();
        groups::LeagueGroups_Apply(setup.table.as_ptr(), applied.as_mut_ptr());
        stubs::WORLD_2627_TABLES = false;
        let promedio = (&raw const playoffs::g_promedio)
            .as_ref()
            .expect("a global");
        let winners = (&raw const playoffs::g_leagueWinners)
            .as_ref()
            .expect("a global");
        let pools = (&raw const pool::g_teamPool).as_ref().expect("a global");
        Decided {
            scratch,
            places: (&raw const stubs::PLACES_KEPT)
                .as_ref()
                .expect("a global")
                .clone(),
            grid: data::_cachedPrimaryQualifiedTeamIds,
            arrivals: (&raw const stubs::ARRIVALS)
                .as_ref()
                .expect("a global")
                .clone(),
            animations: (
                stubs::_playPromotedAnimation != 0,
                stubs::_playRelegatedAnimation != 0,
            ),
            promedio: PromedioSetup {
                init: promedio.init,
                count: promedio.n,
                clubs: Box::new(promedio.c.map(|club| (club.glob, club.p, club.m))),
            },
            winners: WinnersSetup {
                season: winners.season,
                count: winners.n,
                fresh: winners.fresh,
                entries: winners.e.map(|entry| (entry.type_, entry.idx, entry.team)),
            },
            pools: pools
                .iter()
                .filter(|state| state.init != 0)
                .map(|state| PoolSetup {
                    country: state.country,
                    queue: state.queue[..usize::from(state.queued)].to_vec(),
                    map: state.map.to_vec(),
                })
                .collect(),
            entering,
            top: top[..usize::try_from(count).unwrap_or_default()].to_vec(),
            applied,
        }
    }
}

/// league_groups.c's statics, through the oracle's accessors of them.
mod statics {
    use std::ffi::c_void;

    /// The slots it holds at most (`s_enter[64]`).
    const ENTER: usize = 64;

    unsafe extern "C" {
        /// The address of `s_enter` (`uint16_t[64]`).
        #[link_name = "oracle_static_league_groups_s_enter"]
        fn enter() -> *mut c_void;
        /// The address of `s_entering` (`int32_t`).
        #[link_name = "oracle_static_league_groups_s_entering"]
        fn entering_count() -> *mut c_void;
    }

    /// The slots entering, in their order.
    pub(super) fn entering() -> Vec<u16> {
        // SAFETY: plain reads of globals the lock's holder owns, of their types.
        unsafe {
            let count = entering_count().cast::<i32>().read();
            let slots = enter().cast::<[u16; ENTER]>().read();
            slots[..usize::try_from(count).unwrap_or_default().min(ENTER)].to_vec()
        }
    }

    /// None entering.
    pub(super) fn reset() {
        // SAFETY: a plain write of a global the lock's holder owns, of its type.
        unsafe { entering_count().cast::<i32>().write(0) };
    }
}
