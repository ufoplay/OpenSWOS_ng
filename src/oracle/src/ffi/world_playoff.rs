//! src/world_playoff.c, the career club's own play-off (M8 #6i2), compiled with its functions
//! and its state renamed `upstream_*` (the stubs of their names answer the other units). A test
//! writes the state, asks upstream's questions of it ([`queries`]: `World_Current` World
//! 2026-27, its tables answering the play-offs' specs) or restores an early table into a
//! competition it writes ([`restore`]); the zero state put back after.

use super::bindings::world_cups_c as cups;
use super::bindings::world_playoff_c::{self as playoff, WorldPlayoffRow, WorldStageTitle};
use super::{league, play, stubs};
use crate::play::Teams;
use crate::running::IMAGE_LEN;
use crate::world_playoff::{Answer, EarlySetup, Query, QueryState};

/// The zero state put back (`WorldPlayoff_Reset`, `WorldPlayoff_ResetStageTitles`).
///
/// # Safety
///
/// The lock's holder owns the renamed globals.
unsafe fn zero() {
    // SAFETY: the caller's; plain integers, zero a valid value of each.
    unsafe {
        playoff::upstream_g_worldPlayoff = std::mem::zeroed();
        playoff::upstream_g_worldStageTitle = std::mem::zeroed();
    }
}

/// See [`crate::Oracle::world_playoff_queries`].
pub(crate) fn queries(state: &QueryState, queries: &[Query]) -> Vec<Answer> {
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's functions on them, their outputs live for each call.
    unsafe {
        let held = (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            cups::g_worldCups.seasons,
        );
        stubs::WORLD = stubs::WORLD_2627;
        stubs::WORLD_2627_TABLES = true;
        cups::g_worldCups.seasons = state.seasons;
        zero();
        let kept = (&raw mut playoff::upstream_g_worldPlayoff)
            .as_mut()
            .expect("a global");
        kept.kind = state.kind;
        kept.n = state.count;
        kept.country = state.country;
        kept.pidx = state.play_off;
        kept.season = state.season;
        kept.winner = state.winner;
        kept.team = state.teams;
        kept.tw = state.winners;
        kept.tl = state.losers;
        let titles = (&raw mut playoff::upstream_g_worldStageTitle)
            .as_mut()
            .expect("a global");
        for (title, setup) in titles.iter_mut().zip(&state.titles) {
            *title = WorldStageTitle {
                season: setup.season,
                done: setup.done,
                team: setup.teams,
                glob: setup.globals,
                clubResult: 0,
                pidx1: 0,
            };
        }
        let answers = queries.iter().map(|&query| ask(query)).collect();
        zero();
        (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            cups::g_worldCups.seasons,
        ) = held;
        answers
    }
}

/// Upstream's answer to `query`.
///
/// # Safety
///
/// The lock's holder owns the renamed globals.
unsafe fn ask(query: Query) -> Answer {
    let mut words = [0u16; 4];
    let [first, second, third, fourth] = &mut words;
    // SAFETY: the caller's; each output lives for the call.
    let result = unsafe {
        match query {
            Query::WinnerOf { play_off, tie } => {
                playoff::upstream_WorldPlayoff_WinnerOf(play_off, tie, first)
            }
            Query::Italian(k) => playoff::upstream_WorldPlayoff_ItalianResult(k, first),
            Query::StageTitle(stage) => {
                match playoff::upstream_WorldPlayoff_StageTitle(stage).as_ref() {
                    None => 0,
                    Some(title) => {
                        [*first, *second] = title.team;
                        [*third, *fourth] = title.glob;
                        1
                    }
                }
            }
            Query::PlayedTie { play_off, a, b } => {
                playoff::upstream_WorldPlayoff_PlayedTie(play_off, a, b, first)
            }
            Query::PlayedTitle(play_off) => {
                playoff::upstream_WorldPlayoff_PlayedTitle(play_off, first, second)
            }
        }
    };
    Answer { result, words }
}

/// See [`crate::Oracle::world_playoff_restore`].
pub(crate) fn restore(
    early: &EarlySetup,
    image: &[u8; IMAGE_LEN],
    teams: &Teams,
    words: &[u16],
    division: u16,
) -> Box<[u8; IMAGE_LEN]> {
    play::set_teams(teams);
    play::set_words(teams, words);
    play::write_competition(image);
    // SAFETY: plain writes of globals the lock's holder owns, put back after; upstream's
    // function on them and the competition just written.
    unsafe {
        zero();
        let kept = (&raw mut playoff::upstream_g_worldPlayoff)
            .as_mut()
            .expect("a global");
        kept.early = early.early;
        kept.earlyDiv = early.divisions;
        kept.earlyN = early.counts;
        for (table, rows) in kept.earlyRow.iter_mut().zip(early.rows.iter()) {
            for (row, setup) in table.iter_mut().zip(rows) {
                let [team, played, won, drawn, lost, gf, ga, pts] = *setup;
                *row = WorldPlayoffRow {
                    team,
                    played,
                    won,
                    drawn,
                    lost,
                    gf,
                    ga,
                    pts,
                };
            }
        }
        playoff::upstream_WorldPlayoff_RestoreEarlyTable(division);
        zero();
    }
    league::image()
}
