//! A world's B teams' call-ups (upstream src/bteam.c, M8 #6d3), compiled with the functions the
//! other units call renamed `upstream_*`: the oracle's stubs of their names answer them (1996-97's
//! game: nobody called up); a test runs upstream's call-up and returns in World 2026-27, the
//! game a career's, on the career's globals: the world's B teams its `bteams.json` (read by
//! upstream's own `load`), its players' years and its squads of 30 its own.

use std::path::Path;

use crate::Oracle;
use crate::ffi;
use crate::squad_extras::{DepartedRaw, NAME_BYTES, PLAYER_BYTES};

/// A call-up as upstream's list holds it (`BTeamCall`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallRaw {
    /// `kind`: bits 0-1 the kind, bit 3 over age, bits 4.. the window.
    pub kind: u8,
    /// `index`: his place in the B team.
    pub index: u8,
    /// `team`: the B team.
    pub team: u16,
    /// `name`.
    pub name: [u8; NAME_BYTES],
}

/// The world around the call-ups.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BTeamSetup {
    /// Each club's players past its 16 (`DataJson_LoadTeamExtras`'s answers).
    pub extras: Vec<(u16, Vec<[u8; PLAYER_BYTES]>)>,
    /// Each club's players' years of birth (`DataJson_LoadTeamBorn`'s answers): its 16's, then
    /// its players' past them.
    pub born: Vec<(u16, Vec<u16>)>,
    /// The world's `competitions/bteams.json`, none for none.
    pub b_teams: Option<Vec<u8>>,
    /// The world's first season's year (`World_FirstYear`).
    pub first_year: u16,
    /// The call-ups (`g_bteam`).
    pub calls: Vec<CallRaw>,
    /// The departed list (`g_sqx`).
    pub departed: DepartedRaw,
    /// The computer clubs' replacements' players used (`g_cpuRepl.used`).
    pub used: Vec<(u16, u16)>,
}

/// What upstream's call did: its code (`BTEAM_*`; 0 for the returns), the call-ups and the
/// departed list after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalledUp {
    /// The code.
    pub code: i32,
    /// The call-ups.
    pub calls: Vec<CallRaw>,
    /// The departed list.
    pub departed: DepartedRaw,
}

impl Oracle {
    /// Upstream's `BTeam_Add(kind, index)` on the career's globals, in the world `setup` (its
    /// `bteams.json` in the data folder `folder`), a career's game (a season's when `season`):
    /// what it did, or its halt.
    pub fn call_up(
        &mut self,
        setup: &BTeamSetup,
        folder: &Path,
        call: (i32, u16),
        season: bool,
    ) -> Result<CalledUp, u16> {
        ffi::b_team::call_up(setup, folder, call, season)
    }

    /// Upstream's `BTeam_ReturnAll` (`all`) or `BTeam_ReturnMatch` on the career's globals, in
    /// the world `setup` (its `bteams.json` in the data folder `folder`), a career's game: what
    /// it did, or its halt.
    pub fn return_call_ups(
        &mut self,
        setup: &BTeamSetup,
        folder: &Path,
        all: bool,
    ) -> Result<CalledUp, u16> {
        ffi::b_team::return_call_ups(setup, folder, all)
    }
}
