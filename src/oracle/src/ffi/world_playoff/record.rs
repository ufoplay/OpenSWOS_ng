//! The contest's titles in the season record (M8 #6i7: `WorldPlayoff_StageWins`,
//! `WorldPlayoff_RecordLines`, `WorldPlayoff_TitleWon`, `WorldPlayoff_IsTitleLine`) over the
//! globals a test writes, the rows and the extra lines read back, the globals put back after.

use std::ffi::CString;

use super::super::bindings::diy_competition_c as diy;
use super::super::bindings::season_extra_c as extra;
use super::super::bindings::world_cups_c as cups;
use super::super::bindings::world_playoff_c as playoff;
use super::super::{first_season_cup, season_record, stubs};
use super::hooks::{write_state, write_titles};
use super::zero;
use crate::world_playoff_record::{RecordAfter, RecordOp, RecordSetup};

/// A club's career game (`_gameType` 4).
const CAREER_GAME: u16 = 4;

/// See [`crate::Oracle::world_playoff_record`].
pub(crate) fn record(setup: &RecordSetup, op: &RecordOp) -> RecordAfter {
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's functions on them, the names written C strings kept while they run.
    unsafe {
        let held = (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            stubs::_selTeamNumber,
            stubs::_gameType,
            stubs::_currentSeasonShowing,
            cups::g_worldCups.seasons,
            diy::_careerTeam.team.countryNumber,
        );
        stubs::WORLD = stubs::WORLD_2627;
        stubs::WORLD_2627_TABLES = true;
        stubs::_selTeamNumber = setup.club;
        stubs::_gameType = CAREER_GAME;
        stubs::_currentSeasonShowing = setup.showing;
        cups::g_worldCups.seasons = setup.seasons;
        diy::_careerTeam.team.countryNumber = setup.club_file;
        zero();
        write_state(
            (&raw mut playoff::upstream_g_worldPlayoff)
                .as_mut()
                .expect("a global"),
            &setup.state,
        );
        write_titles(&setup.titles);
        season_record::set_seasons(&setup.rows);
        extra::upstream_SeasonExtra_Reset();
        for (season, name, code, frozen) in &setup.extras {
            let name = CString::new(name.clone()).expect("a name of no zero byte");
            if *frozen {
                extra::upstream_SeasonExtra_Freeze(*season, name.as_ptr(), *code);
            } else {
                extra::upstream_SeasonExtra_Add(*season, name.as_ptr(), *code);
            }
        }
        let result = season_record::with_super_cups(setup.super_cups, || call(op));
        let after = RecordAfter {
            result,
            rows: season_record::seasons(),
            extras: first_season_cup::read_lines(),
        };
        season_record::set_seasons(&[]);
        extra::upstream_SeasonExtra_Reset();
        zero();
        (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            stubs::_selTeamNumber,
            stubs::_gameType,
            stubs::_currentSeasonShowing,
            cups::g_worldCups.seasons,
            diy::_careerTeam.team.countryNumber,
        ) = held;
        after
    }
}

/// Upstream's `op` over the globals written: its return.
///
/// # Safety
///
/// The lock's holder owns the renamed globals.
unsafe fn call(op: &RecordOp) -> i32 {
    // SAFETY: the caller's; a line a C string kept while it runs.
    unsafe {
        match op {
            RecordOp::StageWins => playoff::upstream_WorldPlayoff_StageWins(),
            RecordOp::RecordLines => {
                playoff::upstream_WorldPlayoff_RecordLines();
                0
            }
            RecordOp::TitleWon => playoff::upstream_WorldPlayoff_TitleWon(),
            RecordOp::IsTitleLine(country, line) => {
                let line = CString::new(line.clone()).expect("a line of no zero byte");
                playoff::upstream_WorldPlayoff_IsTitleLine(*country, line.as_ptr())
            }
        }
    }
}
