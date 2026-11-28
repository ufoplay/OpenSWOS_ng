//! The career pool (docs/PLAN.md M7 #6h; upstream src/transfer_market.c `AddCareerPoolPlayer`,
//! `Career_PatchTeamWithForeignMarketPlayers`, `Career_ApplyForeignMarketPlayersToSelectedTeams`,
//! `Career_ApplyPendingForeignMarketPlayersToSelectedTeams`, `DIY_AdvanceFixtureIndex`): the
//! other clubs' players the career changed (bought, sold, replaced: the foreign pool's records,
//! `_careerForeignMarketPlayers`), each kept with his team's number, his place in it and the
//! view's phase he was changed in, and put back on his team's record whenever it is read: a team
//! file's, or the selected teams' (all of them, those settled, or those still pending of a range
//! of phases).
//!
//! A player added marks the team file loaded stale (`_lastLoadedExtNumber = 255`): the next team
//! read from a file loads it again, the pool's players on it (`career::team_file`).

use thiserror::Error;

use super::match_stats::Game;
use super::state::{CareerState, MARKET_PLAYER_LEN};
use crate::sim::{PLAYER_LEN, PLAYERS, RECORD_LEN};

/// A pool record's offsets: his team's number (its country first), his place in it, the view's
/// phase he was added in (`padding`), his player record.
const ORDINAL_AT: usize = 2;

/// See [`ORDINAL_AT`].
const PHASE_AT: usize = 3;

/// See [`ORDINAL_AT`].
const PLAYER_AT: usize = 4;

/// The offset of a team record's first player (`sizeof(TeamFile)`).
const FIRST_PLAYER: usize = RECORD_LEN - PLAYER_LEN * PLAYERS;

/// Why the career pool cannot change a team as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PoolError {
    /// The pool's players counted at its records already (upstream writes past them).
    #[error("the career pool full at {0} players")]
    Full(u16),
    /// The pool's players read past its records (`_numForeignMarketPlayers2`).
    #[error("{0} career pool players past its records")]
    Count(u16),
    /// More players pending than in the pool (`_pendingForeignPlayerCount`: upstream's
    /// settled ones wrap).
    #[error("{pending} pending of {count} career pool players")]
    Pending {
        /// The players pending.
        pending: u16,
        /// The pool's players.
        count: u16,
    },
    /// A player's place past a team record's players (upstream writes past it).
    #[error("a pool player's place {0} past a team's")]
    Ordinal(u8),
    /// The selected teams counted past those held (`_numSelectedTeams`).
    #[error("{0} selected teams past those held")]
    Selected(u16),
}

/// The player `ordinal` of team `team`, his record `player`, into the career pool
/// (`AddCareerPoolPlayer`): the next record, his team's number (its country first), his place,
/// the view's phase (`_viewRandomPhase`); the pool's players counted on, one more pending; the
/// team file loaded marked stale.
///
/// # Errors
///
/// [`PoolError::Full`] when the pool's players fill its records; the state is left.
pub fn add_pool_player(
    state: &mut CareerState,
    (team, ordinal): (u16, u8),
    player: &[u8; PLAYER_LEN],
) -> Result<(), PoolError> {
    let scalars = &mut state.scalars;
    let count = scalars.num_foreign_market_players_2;
    let entry = state
        .markets
        .foreign_pool
        .get_mut(usize::from(count))
        .ok_or(PoolError::Full(count))?;
    entry[..ORDINAL_AT].copy_from_slice(&team.to_be_bytes());
    entry[ORDINAL_AT] = ordinal;
    entry[PHASE_AT] = scalars.view_random_phase;
    entry[PLAYER_AT..].copy_from_slice(player);
    scalars.num_foreign_market_players_2 = count.wrapping_add(1);
    scalars.pending_foreign_player_count = scalars.pending_foreign_player_count.wrapping_add(1);
    state.teams.file = None;
    Ok(())
}

/// The career pool's players of `record`'s team put on it (`Career_PatchTeamWithForeignMarketPlayers`,
/// a career's game only): each of its number, in his place, a later one over an earlier one.
///
/// # Errors
///
/// [`PoolError::Count`] when the pool's players are counted past its records,
/// [`PoolError::Ordinal`] when one of the team's is placed past its players; the record is left.
pub fn patch_team(
    state: &CareerState,
    record: &mut [u8; RECORD_LEN],
    game: Game,
) -> Result<(), PoolError> {
    if !in_career(game) {
        return Ok(());
    }
    let count = state.scalars.num_foreign_market_players_2;
    let entries = entries(state, 0..count)?;
    let mut patched = *record;
    for entry in entries
        .iter()
        .filter(|entry| entry[..ORDINAL_AT] == record[..ORDINAL_AT])
    {
        put(&mut patched, entry)?;
    }
    *record = patched;
    Ok(())
}

/// Every career pool player put on the first selected team of his number
/// (`Career_ApplyForeignMarketPlayersToSelectedTeams`, a career's game only).
///
/// # Errors
///
/// As [`apply_settled`]'s.
pub fn apply_all(state: &mut CareerState, game: Game) -> Result<(), PoolError> {
    let count = state.scalars.num_foreign_market_players_2;
    apply(state, game, 0..count, |_| true)
}

/// The career pool's settled players (those before the pending ones) put on the first selected
/// team of each's number (`Career_ApplyPendingForeignMarketPlayersToSelectedTeams`, a career's
/// game only).
///
/// # Errors
///
/// [`PoolError::Pending`] when more are pending than in the pool, [`PoolError::Count`] when
/// those read lie past the pool's records, [`PoolError::Selected`] when the selected teams are
/// counted past those held, [`PoolError::Ordinal`] when one is placed past his team's players;
/// the state is left.
pub fn apply_settled(state: &mut CareerState, game: Game) -> Result<(), PoolError> {
    if !in_career(game) {
        return Ok(());
    }
    let settled = settled(state)?;
    apply(state, game, 0..settled, |_| true)
}

/// The career pool's pending players of the view's phases `lo` to `hi` (each its low byte, as
/// upstream's) put on the first selected team of each's number (`DIY_AdvanceFixtureIndex`, a
/// career's game only, none when none is pending).
///
/// # Errors
///
/// As [`apply_settled`]'s.
pub fn apply_pending(
    state: &mut CareerState,
    game: Game,
    (lo, hi): (u16, u16),
) -> Result<(), PoolError> {
    if !in_career(game) || state.scalars.pending_foreign_player_count == 0 {
        return Ok(());
    }
    let ([lo, _], [hi, _]) = (lo.to_le_bytes(), hi.to_le_bytes());
    let settled = settled(state)?;
    let count = state.scalars.num_foreign_market_players_2;
    let phases = lo..=hi;
    apply(state, game, settled..count, |entry| {
        phases.contains(&entry[PHASE_AT])
    })
}

/// Whether `game` is a career's (upstream's `_gameType == GAME_TYPE_CAREER`).
fn in_career(game: Game) -> bool {
    match game {
        Game::Career => true,
        Game::Season => false,
    }
}

/// The pool's settled players: those counted less those pending.
fn settled(state: &CareerState) -> Result<u16, PoolError> {
    let scalars = &state.scalars;
    let (count, pending) = (
        scalars.num_foreign_market_players_2,
        scalars.pending_foreign_player_count,
    );
    count
        .checked_sub(pending)
        .ok_or(PoolError::Pending { pending, count })
}

/// The pool's players `range` that are `wanted`, each put on the first of the counted selected
/// teams of his number (a career's game only, none for an empty range).
fn apply(
    state: &mut CareerState,
    game: Game,
    range: std::ops::Range<u16>,
    wanted: impl Fn(&[u8; MARKET_PLAYER_LEN]) -> bool,
) -> Result<(), PoolError> {
    if !in_career(game) || range.is_empty() {
        return Ok(());
    }
    let counted = state.scalars.num_selected_teams_inner;
    let mut selected = state
        .teams
        .selected
        .get(..usize::from(counted))
        .ok_or(PoolError::Selected(counted))?
        .to_vec();
    for entry in entries(state, range)?.iter().filter(|entry| wanted(entry)) {
        if let Some(team) = selected
            .iter_mut()
            .find(|team| team[..ORDINAL_AT] == entry[..ORDINAL_AT])
        {
            put(team, entry)?;
        }
    }
    state.teams.selected[..selected.len()].copy_from_slice(&selected);
    Ok(())
}

/// The pool's records `range`.
fn entries(
    state: &CareerState,
    range: std::ops::Range<u16>,
) -> Result<&[[u8; MARKET_PLAYER_LEN]], PoolError> {
    let end = range.end;
    state
        .markets
        .foreign_pool
        .get(usize::from(range.start)..usize::from(end))
        .ok_or(PoolError::Count(end))
}

/// The pool's `entry` put on `team`'s record, in his place.
fn put(team: &mut [u8; RECORD_LEN], entry: &[u8; MARKET_PLAYER_LEN]) -> Result<(), PoolError> {
    let ordinal = entry[ORDINAL_AT];
    let at = FIRST_PLAYER + usize::from(ordinal) * PLAYER_LEN;
    team.get_mut(at..at + PLAYER_LEN)
        .ok_or(PoolError::Ordinal(ordinal))?
        .copy_from_slice(&entry[PLAYER_AT..]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::{COUNTRY, career};

    /// Another club of the club's country, a third.
    const OTHER: u16 = 0x0A02;

    /// See [`OTHER`].
    const THIRD: u16 = 0x0A03;

    /// A player's record, its bytes all `byte`.
    fn player(byte: u8) -> [u8; PLAYER_LEN] {
        [byte; PLAYER_LEN]
    }

    /// A selected team's record of number `team`.
    fn team(team: u16) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[..ORDINAL_AT].copy_from_slice(&team.to_be_bytes());
        record
    }

    /// The player in place `ordinal` of `record`.
    fn at(record: &[u8; RECORD_LEN], ordinal: usize) -> &[u8] {
        let start = FIRST_PLAYER + ordinal * PLAYER_LEN;
        &record[start..start + PLAYER_LEN]
    }

    /// The career with `selected` its selected teams and a pool of `added` (each's team, place,
    /// phase and record's byte), the last `pending` of them pending.
    fn pooled(selected: &[u16], added: &[(u16, u8, u8, u8)], pending: u16) -> CareerState {
        let mut state = career();
        state.teams.selected = selected.iter().copied().map(team).collect();
        state.scalars.num_selected_teams_inner = u16::try_from(selected.len()).expect("few");
        for &(number, ordinal, phase, byte) in added {
            state.scalars.view_random_phase = phase;
            add_pool_player(&mut state, (number, ordinal), &player(byte)).expect("added");
        }
        state.scalars.pending_foreign_player_count = pending;
        state
    }

    #[test]
    fn a_player_added_keeps_his_team_s_number_country_first_and_the_view_s_phase() {
        let mut state = career();
        state.scalars.view_random_phase = 7;
        state.scalars.pending_foreign_player_count = 2;
        add_pool_player(&mut state, (OTHER, 5), &player(9)).expect("added");
        let entry = state.markets.foreign_pool[0];
        assert_eq!(entry[..PLAYER_AT], [COUNTRY, 0x02, 5, 7]);
        assert_eq!(entry[PLAYER_AT..], player(9));
        assert_eq!(state.scalars.num_foreign_market_players_2, 1);
        assert_eq!(state.scalars.pending_foreign_player_count, 3);
    }

    #[test]
    fn a_full_pool_refuses_a_player() {
        let mut state = career();
        let full = u16::try_from(state.markets.foreign_pool.len()).expect("a word");
        state.scalars.num_foreign_market_players_2 = full;
        let before = state.clone();
        assert_eq!(
            add_pool_player(&mut state, (OTHER, 5), &player(9)),
            Err(PoolError::Full(full))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn a_team_is_patched_with_its_pool_players_the_later_over_the_earlier() {
        let state = pooled(
            &[],
            &[(OTHER, 3, 0, 1), (THIRD, 3, 0, 2), (OTHER, 3, 0, 4)],
            0,
        );
        let mut record = team(OTHER);
        patch_team(&state, &mut record, Game::Career).expect("patched");
        assert_eq!(at(&record, 3), player(4));
        assert_eq!(at(&record, 2), player(0), "the others left");
        let mut season = team(OTHER);
        patch_team(&state, &mut season, Game::Season).expect("none");
        assert_eq!(season, team(OTHER), "a season's game patches none");
    }

    #[test]
    fn a_place_past_a_team_s_players_is_refused_its_record_left() {
        let state = pooled(&[], &[(OTHER, 3, 0, 1), (OTHER, 16, 0, 2)], 0);
        let mut record = team(OTHER);
        let placed = u8::try_from(PLAYERS).expect("a byte");
        assert_eq!(
            patch_team(&state, &mut record, Game::Career),
            Err(PoolError::Ordinal(placed))
        );
        assert_eq!(record, team(OTHER));
        // Another team's place past its players is not this one's.
        let mut third = team(THIRD);
        assert_eq!(patch_team(&state, &mut third, Game::Career), Ok(()));
    }

    #[test]
    fn every_pool_player_goes_to_the_first_selected_team_of_his_number() {
        let mut state = pooled(
            &[OTHER, THIRD, OTHER],
            &[(OTHER, 1, 0, 5), (THIRD, 2, 0, 6)],
            1,
        );
        apply_all(&mut state, Game::Career).expect("applied");
        assert_eq!(at(&state.teams.selected[0], 1), player(5));
        assert_eq!(
            at(&state.teams.selected[1], 2),
            player(6),
            "the pending too"
        );
        assert_eq!(state.teams.selected[2], team(OTHER), "only the first");
    }

    #[test]
    fn the_settled_players_go_the_pending_wait() {
        let mut state = pooled(&[OTHER], &[(OTHER, 1, 0, 5), (OTHER, 2, 0, 6)], 1);
        apply_settled(&mut state, Game::Career).expect("applied");
        assert_eq!(at(&state.teams.selected[0], 1), player(5));
        assert_eq!(at(&state.teams.selected[0], 2), player(0), "pending");
        state.scalars.pending_foreign_player_count = 3;
        let before = state.clone();
        assert_eq!(
            apply_settled(&mut state, Game::Career),
            Err(PoolError::Pending {
                pending: 3,
                count: 2
            })
        );
        assert_eq!(apply_settled(&mut state, Game::Season), Ok(()));
        assert_eq!(state, before);
    }

    #[test]
    fn the_pending_players_of_the_phases_go() {
        let added = [
            (OTHER, 1, 4, 5),
            (OTHER, 2, 3, 6),
            (OTHER, 3, 7, 7),
            (OTHER, 4, 9, 8),
        ];
        let mut state = pooled(&[OTHER], &added, 3);
        apply_pending(&mut state, Game::Career, (3, 7)).expect("applied");
        let record = state.teams.selected[0];
        assert_eq!(at(&record, 1), player(0), "settled, not pending");
        assert_eq!(
            (at(&record, 2), at(&record, 3)),
            (&player(6)[..], &player(7)[..])
        );
        assert_eq!(at(&record, 4), player(0), "past the phases");
        // A low phase past 255 is its byte's: 0, every phase.
        let mut wrapped = pooled(&[OTHER], &added, 3);
        apply_pending(&mut wrapped, Game::Career, (0x100, 0xFF)).expect("applied");
        assert_eq!(at(&wrapped.teams.selected[0], 4), player(8));
        let none = pooled(&[OTHER], &added, 0);
        let mut untouched = none.clone();
        apply_pending(&mut untouched, Game::Career, (0, 0xFF)).expect("none pending");
        assert_eq!(untouched, none);
    }

    #[test]
    fn players_read_past_the_pool_or_teams_counted_past_those_held_are_refused() {
        let mut state = pooled(&[OTHER], &[(OTHER, 1, 0, 5)], 0);
        let past = u16::try_from(state.markets.foreign_pool.len() + 1).expect("a word");
        state.scalars.num_foreign_market_players_2 = past;
        assert_eq!(
            apply_all(&mut state, Game::Career),
            Err(PoolError::Count(past))
        );
        let mut teams = pooled(&[OTHER], &[(OTHER, 1, 0, 5)], 0);
        teams.scalars.num_selected_teams_inner = 2;
        assert_eq!(
            apply_all(&mut teams, Game::Career),
            Err(PoolError::Selected(2))
        );
        let mut empty = pooled(&[], &[], 0);
        empty.scalars.num_selected_teams_inner = 2;
        assert_eq!(apply_all(&mut empty, Game::Career), Ok(()), "none to apply");
        let before = teams.clone();
        assert_eq!(apply_all(&mut teams, Game::Season), Ok(()));
        assert_eq!(teams, before);
    }
}
