//! The contest's play's hooks (M8 #6i6a: `WorldPlayoff_LevelWinner`, `WorldPlayoff_TieDecided`,
//! `WorldPlayoff_RoundStringIndex`, `WorldPlayoff_ArrangeNextRound`, `WorldPlayoff_RoundName`,
//! `WorldPlayoff_RoundSize`; the static `first_round` and `s_pairs` through the oracle's
//! accessors) over the globals a test writes, read back and put back after.

use std::ffi::{CStr, c_void};

use super::super::bindings::career_key_cache_c as key_cache;
use super::super::bindings::diy_competition_c as diy;
use super::super::bindings::world_playoff_c::{
    self as playoff, WorldPlayoffState, WorldStageTitle,
};
use super::super::{calendar, league, play, stubs};
use super::{KEPT_ROWS, PENDING_COUNT, PENDING_ON, PENDING_PLAY_OFF, pending_stage, titles, zero};
use crate::world_playoff::TitleAfter;
use crate::world_playoff_hooks::{PlayAfter, PlayOp, PlaySetup, PlayState};

unsafe extern "C" {
    /// The address of `first_round` (`static void first_round(void)`).
    #[link_name = "oracle_static_world_playoff_first_round"]
    fn first_round_address() -> *mut c_void;
    /// The address of `s_pairs` (`static int32_t`).
    #[link_name = "oracle_static_world_playoff_s_pairs"]
    fn pairs_address() -> *mut c_void;
}

/// `state` written into `kept` (its early tables left).
pub(super) fn write_state(kept: &mut WorldPlayoffState, state: &PlayState) {
    let PlayState {
        kind,
        count,
        penalties,
        rules,
        final_rules,
        teams,
        priorities,
        points,
        won,
        scored,
        places,
        groups,
        cup,
        ties,
        round,
        winner,
        country,
        play_off,
        stage,
        season,
        week,
        winners,
        losers,
        globals,
        first_game,
        skipped,
        part_end,
        more,
        series,
    } = state.clone();
    kept.kind = kind;
    kept.n = count;
    kept.etp = penalties;
    kept.rules = rules;
    kept.rules2 = final_rules;
    kept.team = teams;
    kept.prio = priorities;
    kept.pts = points;
    kept.won = won;
    kept.gf = scored;
    kept.place = places;
    kept.group = groups;
    kept.cup = cup;
    kept.ties = ties;
    for (index, [first, second, tie]) in round.into_iter().enumerate() {
        kept.tieA[index] = first;
        kept.tieB[index] = second;
        kept.tieT[index] = tie;
    }
    kept.winner = winner;
    kept.country = country;
    kept.pidx = play_off;
    kept.stage = stage;
    kept.season = season;
    kept.week = week;
    kept.tw = winners;
    kept.tl = losers;
    kept.glob = globals;
    kept.g0 = first_game;
    kept.skip = skipped;
    kept.gend = part_end;
    kept.more = more;
    kept.sw = series;
}

/// `titles` written into `g_worldStageTitle`.
pub(super) fn write_titles(titles: &[TitleAfter; 3]) {
    // SAFETY: plain writes of a global the lock's holder owns.
    let now = unsafe { (&raw mut playoff::upstream_g_worldStageTitle).as_mut() }.expect("a global");
    for (title, &(season, done, teams, globals, club_result, play_off)) in
        now.iter_mut().zip(titles)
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
}

/// `kept` read (its early tables left).
pub(super) fn read_state(kept: &WorldPlayoffState) -> PlayState {
    let mut round = [[0; 3]; crate::world_playoff_hooks::ROUND_TIES];
    for (index, slot) in round.iter_mut().enumerate() {
        *slot = [kept.tieA[index], kept.tieB[index], kept.tieT[index]];
    }
    PlayState {
        kind: kept.kind,
        count: kept.n,
        penalties: kept.etp,
        rules: kept.rules,
        final_rules: kept.rules2,
        teams: kept.team,
        priorities: kept.prio,
        points: kept.pts,
        won: kept.won,
        scored: kept.gf,
        places: kept.place,
        groups: kept.group,
        cup: kept.cup,
        ties: kept.ties,
        round,
        winner: kept.winner,
        country: kept.country,
        play_off: kept.pidx,
        stage: kept.stage,
        season: kept.season,
        week: kept.week,
        winners: kept.tw,
        losers: kept.tl,
        globals: kept.glob,
        first_game: kept.g0,
        skipped: kept.skip,
        part_end: kept.gend,
        more: kept.more,
        series: kept.sw,
    }
}

/// See [`crate::Oracle::world_playoff_play`].
pub(crate) fn play(setup: &PlaySetup, op: PlayOp) -> PlayAfter {
    // SAFETY: plain writes and reads of globals the lock's holder owns, put back after;
    // upstream's functions on them (the static ones through their addresses, with their
    // signatures), the names they answer static strings; `s_pendStage`'s bytes within its
    // struct.
    unsafe {
        let held = (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            stubs::_selTeamNumber,
            diy::_diyFileBufferCopy.header.field_2E,
            stubs::_teamSelectionKeyCacheCount,
            key_cache::_teamSelectionKeyCacheIndex,
            key_cache::_teamSelectionKeyCacheOffset,
        );
        stubs::WORLD = stubs::WORLD_2627;
        stubs::WORLD_2627_TABLES = true;
        stubs::_selTeamNumber = setup.club;
        diy::_diyFileBufferCopy.header.field_2E = setup.copy_id;
        (
            stubs::_teamSelectionKeyCacheCount,
            key_cache::_teamSelectionKeyCacheIndex,
            key_cache::_teamSelectionKeyCacheOffset,
        ) = setup.cache_position;
        calendar::set_cache(&setup.cache);
        play::write_competition(&setup.image);
        zero();
        write_state(
            (&raw mut playoff::upstream_g_worldPlayoff)
                .as_mut()
                .expect("a global"),
            &setup.state,
        );
        write_titles(&setup.titles);
        let pending = pending_stage().cast::<u8>();
        let held_pending = (
            pending.add(PENDING_ON).read(),
            pending.add(PENDING_PLAY_OFF).read(),
            pending.add(PENDING_COUNT).read(),
        );
        let (on, kept) = setup.kept.unwrap_or_default();
        pending.add(PENDING_ON).write(on);
        pending.add(PENDING_PLAY_OFF).write(kept);
        pending
            .add(PENDING_COUNT)
            .write(if setup.kept.is_some() { KEPT_ROWS } else { 0 });
        let pairs = pairs_address().cast::<i32>();
        let held_pairs = pairs.read();
        pairs.write(setup.pairs);
        let (result, name) = call(op);
        let after = PlayAfter {
            result,
            name,
            state: read_state(
                (&raw const playoff::upstream_g_worldPlayoff)
                    .as_ref()
                    .expect("a global"),
            ),
            image: league::image(),
            pairs: pairs.read(),
            titles: titles(),
            pending: (
                pending.add(PENDING_ON).read(),
                pending.add(PENDING_PLAY_OFF).read(),
            ),
            cache: calendar::cache()[..setup.cache.len()].to_vec(),
        };
        pairs.write(held_pairs);
        pending.add(PENDING_ON).write(held_pending.0);
        pending.add(PENDING_PLAY_OFF).write(held_pending.1);
        pending.add(PENDING_COUNT).write(held_pending.2);
        calendar::set_cache(&[]);
        zero();
        (
            stubs::WORLD,
            stubs::WORLD_2627_TABLES,
            stubs::_selTeamNumber,
            diy::_diyFileBufferCopy.header.field_2E,
            stubs::_teamSelectionKeyCacheCount,
            key_cache::_teamSelectionKeyCacheIndex,
            key_cache::_teamSelectionKeyCacheOffset,
        ) = held;
        after
    }
}

/// Upstream's `op` over the globals written: its return, the name it answered.
///
/// # Safety
///
/// The lock's holder owns the renamed globals.
unsafe fn call(op: PlayOp) -> (i32, Option<Vec<u8>>) {
    // SAFETY: the caller's; `first_round` through its address with its signature; a name
    // answered a static string.
    unsafe {
        match op {
            PlayOp::LevelWinner(team1, team2) => (
                playoff::upstream_WorldPlayoff_LevelWinner(team1, team2),
                None,
            ),
            PlayOp::TieDecided(team1, team2, second_won) => {
                playoff::upstream_WorldPlayoff_TieDecided(team1, team2, i32::from(second_won));
                (0, None)
            }
            PlayOp::RoundStringIndex(comp_id, round) => (
                playoff::upstream_WorldPlayoff_RoundStringIndex(comp_id, round),
                None,
            ),
            PlayOp::RoundName(round, rounds) => {
                let name = playoff::upstream_WorldPlayoff_RoundName(round, rounds);
                if name.is_null() {
                    (0, None)
                } else {
                    (1, Some(CStr::from_ptr(name).to_bytes().to_vec()))
                }
            }
            PlayOp::RoundSize => {
                playoff::upstream_WorldPlayoff_RoundSize();
                (0, None)
            }
            PlayOp::FirstRound => {
                let first_round: unsafe extern "C" fn() =
                    std::mem::transmute(first_round_address());
                first_round();
                (0, None)
            }
            PlayOp::ArrangeNextRound => {
                playoff::upstream_WorldPlayoff_ArrangeNextRound();
                (0, None)
            }
        }
    }
}
