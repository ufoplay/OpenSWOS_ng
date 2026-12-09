//! A team's places (upstream `piFromOffset`, `LongBench_Player`, `_ingameTeamPlayerOffsets`): the
//! game's 16 in the team's game record, a long bench's from place 17 in its own; the places'
//! names' ordinals and widths swapped (`swapPlayerNameData`, `LongBench_SwapNames`); the
//! formation's place of a line-up's (`getBenchPlayerPointer`).

use openswos_common::{ByteReader, ByteWriter};
use openswos_hil_resource::{DosPlayerGame, PLAYER_GAME_LEN};

use super::super::portable::TeamSide;
use super::super::state::MatchState;
use super::{BenchError, info, side};
use crate::sim::tables::LINE_UP_ORDERS;

/// The places the places' table holds (`_ingameTeamPlayerOffsets[26]`: a long bench's too).
const PLACES: u16 = 26;

/// The game's places of a team, in its game record (`LB_GAME_PLACES`).
const GAME_PLACES: u16 = 16;

/// A long bench's places past the game's, each team's (`LB_EXTRA_PLACES`).
const LONG_BENCH_PLACES: usize = 10;

/// The name tables' entries of a team: the game's places (`_plOrdinalsTable`'s 16 a team).
const NAME_ENTRIES: i32 = 16;

/// The name tables' entries of both teams.
const BOTH_NAME_ENTRIES: i32 = 32;

/// A team's index among the two (the bottom's 1).
fn team_index(team: TeamSide) -> usize {
    match team {
        TeamSide::Top => 0,
        TeamSide::Bottom => 1,
    }
}

/// The byte a long bench's place's record starts at in its region.
fn long_bench_at(team: TeamSide, place: u16) -> usize {
    (team_index(team) * LONG_BENCH_PLACES + usize::from(place - GAME_PLACES)) * PLAYER_GAME_LEN
}

/// The record of `team`'s game record's place `place`.
///
/// # Errors
///
/// [`BenchError`] when the place is past the places' table, or a long bench's without one.
pub(crate) fn player(
    state: &MatchState,
    team: TeamSide,
    place: u16,
) -> Result<DosPlayerGame, BenchError> {
    if place >= PLACES {
        return Err(BenchError::PastPlaces(i32::from(place)));
    }
    if place < GAME_PLACES {
        let game = match team {
            TeamSide::Top => &state.teams.top_team_in_game,
            TeamSide::Bottom => &state.teams.bottom_team_in_game,
        };
        return Ok(game.players[usize::from(place)].clone());
    }
    let long = state
        .long_bench
        .as_ref()
        .ok_or(BenchError::NoLongBench(place))?;
    let at = long_bench_at(team, place);
    Ok(DosPlayerGame::read(&mut ByteReader::new(
        &long.lb_extra[at..at + PLAYER_GAME_LEN],
    ))
    .expect("a record's bytes"))
}

/// `team`'s place `place`'s record set to `player`.
///
/// # Errors
///
/// As [`player`].
pub(crate) fn set_player(
    state: &mut MatchState,
    team: TeamSide,
    place: u16,
    player: DosPlayerGame,
) -> Result<(), BenchError> {
    if place >= PLACES {
        return Err(BenchError::PastPlaces(i32::from(place)));
    }
    if place < GAME_PLACES {
        let game = match team {
            TeamSide::Top => &mut state.teams.top_team_in_game,
            TeamSide::Bottom => &mut state.teams.bottom_team_in_game,
        };
        game.players[usize::from(place)] = player;
        return Ok(());
    }
    let long = state
        .long_bench
        .as_mut()
        .ok_or(BenchError::NoLongBench(place))?;
    let at = long_bench_at(team, place);
    let mut writer = ByteWriter::new();
    player.write(&mut writer);
    long.lb_extra[at..at + PLAYER_GAME_LEN].copy_from_slice(&writer.into_bytes());
    Ok(())
}

/// Two places' records swapped.
///
/// # Errors
///
/// As [`player`].
pub(super) fn swap_players(
    state: &mut MatchState,
    team: TeamSide,
    (one, other): (u16, u16),
) -> Result<(), BenchError> {
    let first = player(state, team, one)?;
    let second = player(state, team, other)?;
    set_player(state, team, one, second)?;
    set_player(state, team, other, first)
}

/// Where a place's name's ordinal and width are: the game's tables (both teams' 32, a place
/// before the team's reaching the other's), a long bench's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NameAt {
    /// `_plOrdinalsTable`, `_plNamesLengthTableCopy`.
    Game(usize),
    /// `g_lbOrdinals`, `g_lbNameLenCopy`.
    LongBench(usize),
}

/// Where `team`'s place `place`'s name is (upstream `ord_at`, `len_at`).
fn name_at(team: TeamSide, place: i16) -> Result<NameAt, BenchError> {
    let index = i32::try_from(team_index(team)).expect("two teams");
    if i32::from(place) >= NAME_ENTRIES {
        let past = usize::try_from(i32::from(place) - NAME_ENTRIES).expect("a long bench's");
        if past >= LONG_BENCH_PLACES {
            return Err(BenchError::PastPlaces(i32::from(place)));
        }
        return Ok(NameAt::LongBench(
            team_index(team) * LONG_BENCH_PLACES + past,
        ));
    }
    let flat = index * NAME_ENTRIES + i32::from(place);
    if !(0..BOTH_NAME_ENTRIES).contains(&flat) {
        return Err(BenchError::PastPlaces(i32::from(place)));
    }
    Ok(NameAt::Game(
        usize::try_from(flat).expect("within the tables"),
    ))
}

/// The names' ordinals and widths of `team`'s places `enter` and `leave` swapped (upstream
/// `swapPlayerNameData`, a long bench's `LongBench_SwapNames`).
///
/// # Errors
///
/// [`BenchError`] when a place is past the name tables, or a long bench's without one.
pub(super) fn swap_names(
    state: &mut MatchState,
    team: TeamSide,
    (enter, leave): (i16, i16),
) -> Result<(), BenchError> {
    let (one, other) = (name_at(team, enter)?, name_at(team, leave)?);
    for table in [Table::Ordinals, Table::Widths] {
        let first = name(state, table, one)?;
        let second = name(state, table, other)?;
        *name_mut(state, table, one)? = second;
        *name_mut(state, table, other)? = first;
    }
    Ok(())
}

/// The name tables: the ordinals, the widths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Table {
    /// `_plOrdinalsTable`, `g_lbOrdinals`.
    Ordinals,
    /// `_plNamesLengthTableCopy`, `g_lbNameLenCopy`.
    Widths,
}

/// An entry of a name table.
fn name(state: &MatchState, table: Table, at: NameAt) -> Result<u8, BenchError> {
    let bench = &state.bench;
    Ok(match (table, at) {
        (Table::Ordinals, NameAt::Game(at)) => bench.pl_ordinals_table[at],
        (Table::Widths, NameAt::Game(at)) => bench.pl_names_length_table_copy[at],
        (Table::Ordinals, NameAt::LongBench(at)) => long_bench(state)?.lb_ordinals[at],
        (Table::Widths, NameAt::LongBench(at)) => long_bench(state)?.lb_name_len_copy[at],
    })
}

/// As [`name`].
fn name_mut(state: &mut MatchState, table: Table, at: NameAt) -> Result<&mut u8, BenchError> {
    match (table, at) {
        (Table::Ordinals, NameAt::Game(at)) => Ok(&mut state.bench.pl_ordinals_table[at]),
        (Table::Widths, NameAt::Game(at)) => Ok(&mut state.bench.pl_names_length_table_copy[at]),
        (Table::Ordinals, NameAt::LongBench(at)) => Ok(&mut long_bench_mut(state)?.lb_ordinals[at]),
        (Table::Widths, NameAt::LongBench(at)) => {
            Ok(&mut long_bench_mut(state)?.lb_name_len_copy[at])
        }
    }
}

/// The match's long bench.
fn long_bench(state: &MatchState) -> Result<&super::super::state::LongBench, BenchError> {
    state
        .long_bench
        .as_ref()
        .ok_or(BenchError::NoLongBench(GAME_PLACES))
}

/// As [`long_bench`].
fn long_bench_mut(
    state: &mut MatchState,
) -> Result<&mut super::super::state::LongBench, BenchError> {
    state
        .long_bench
        .as_mut()
        .ok_or(BenchError::NoLongBench(GAME_PLACES))
}

/// The bench's team's game record's place of its formation's line-up place `index` (upstream
/// `getBenchPlayerPointer`): its record and the place (the line-up's order is the bench team's
/// side's chosen tactics', from 1).
///
/// # Errors
///
/// [`BenchError`] when the bench's team points nowhere, its tactics or the index are past the
/// orders, or the place past the places.
pub(super) fn bench_player(
    state: &MatchState,
    index: u16,
) -> Result<(DosPlayerGame, u16), BenchError> {
    let team = side(state.bench.bench_team)?;
    let tactics = if info(state, team).team_number == 1 {
        state.teams.pl1_tactics
    } else {
        state.teams.pl2_tactics
    };
    let order = LINE_UP_ORDERS
        .get(usize::from(tactics))
        .and_then(|order| order.get(usize::from(index)))
        .ok_or(BenchError::PastLineUpOrders(tactics, index))?;
    let place = u16::from(order.wrapping_sub(1));
    let game = side(state.bench.bench_team_game)?;
    Ok((player(state, game, place)?, place))
}

#[cfg(test)]
mod tests {
    use super::super::super::state::Shape;
    use super::*;

    #[test]
    fn a_long_bench_s_place_is_its_own_record() {
        let mut state = MatchState::of_shape(Shape {
            long_bench: true,
            mod_words: false,
        });
        let mut substitute = player(&state, TeamSide::Bottom, 17).expect("a long bench");
        substitute.passing = 6;
        set_player(&mut state, TeamSide::Bottom, 17, substitute).expect("a long bench");
        let at = long_bench_at(TeamSide::Bottom, 17);
        assert_eq!(at, (10 + 1) * PLAYER_GAME_LEN);
        assert_eq!(
            player(&state, TeamSide::Bottom, 17).expect("set").passing,
            6
        );
        assert_eq!(
            player(&MatchState::default(), TeamSide::Top, GAME_PLACES),
            Err(BenchError::NoLongBench(GAME_PLACES))
        );
        assert_eq!(
            player(&state, TeamSide::Top, PLACES),
            Err(BenchError::PastPlaces(i32::from(PLACES)))
        );
        assert_eq!(
            set_player(&mut state, TeamSide::Top, PLACES, DosPlayerGame::default()),
            Err(BenchError::PastPlaces(i32::from(PLACES)))
        );
    }

    #[test]
    fn a_place_before_the_bottom_team_s_names_is_the_top_s_last() {
        assert_eq!(name_at(TeamSide::Bottom, -1), Ok(NameAt::Game(15)));
        assert_eq!(name_at(TeamSide::Top, -1), Err(BenchError::PastPlaces(-1)));
        assert_eq!(name_at(TeamSide::Top, 16), Ok(NameAt::LongBench(0)));
        assert_eq!(name_at(TeamSide::Bottom, 25), Ok(NameAt::LongBench(19)));
        assert_eq!(
            name_at(TeamSide::Bottom, 26),
            Err(BenchError::PastPlaces(26))
        );
    }

    #[test]
    fn names_swap_by_their_places() {
        let mut state = MatchState::default();
        state.bench.pl_ordinals_table[16 + 2] = 7;
        state.bench.pl_names_length_table_copy[16 + 3] = 9;
        swap_names(&mut state, TeamSide::Bottom, (2, 3)).expect("swapped");
        assert_eq!(state.bench.pl_ordinals_table[16 + 3], 7);
        assert_eq!(state.bench.pl_names_length_table_copy[16 + 2], 9);
    }
}
