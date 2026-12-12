//! A player without the ball to his place (upstream src/player_positioning.c
//! `SetPlayerWithNoBallDestination`): an outfield player to his tactics' cell for the ball's
//! area (the bottom team's mirrored), a goalkeeper across his goal and along his area in
//! proportion to the ball's place. While the keeper holds the ball and for a goal kick the
//! team takes its tactics' ball-out-of-play tactics.

use openswos_common::Tactics;
use openswos_tac_resource::{BALL_AREA_COLUMNS, BALL_AREA_ROWS, OUTFIELD_PLAYERS, TeamTactics};
use thiserror::Error;

use super::game_types::GameState;
use super::portable::TeamSide;
use super::sprites::SpriteId;
use super::state::MatchState;

/// The engine's tactic slots (upstream `_teamTacticsTable`'s first 18; its 19th is the tactics
/// editor's, the menus').
pub const TACTICS_SLOTS: usize = 18;

/// The ball's areas, each a byte of an outfield player's cells.
const BALL_AREAS: u16 = 35;

/// The last ball area: the bottom team's areas count from it, mirrored.
const LAST_AREA: u16 = BALL_AREAS - 1;

/// The bottom team's cells' mirror: the cell's byte from it (`0xEF -`), the x column and the
/// y row each the other end's.
const MIRROR: u8 = 0xEF;

/// The bytes of a tactic's cells, its 10 outfield players' 35.
const CELLS: usize = OUTFIELD_PLAYERS * BALL_AREA_ROWS * BALL_AREA_COLUMNS;

/// The shift of a cell's x column, in its high nibble.
const COLUMN_SHIFT: u32 = 4;

/// A cell's y row, its low nibble.
const ROW_MASK: u8 = 0xF;

/// The pitch's x of each column of the cells (upstream `_playerXQuadrantsCoordinates`).
const COLUMNS: [i16; 15] = [
    0x62, 0x84, 0xA6, 0xC8, 0xEA, 0x10C, 0x12E, 0x150, 0x172, 0x194, 0x1B6, 0x1D8, 0x1FA, 0x21C,
    0x23E,
];

/// The pitch's y of each row of the cells (`_playerYQuadrantCoordinates`).
const ROWS: [i16; 16] = [
    0x95, 0xBD, 0xE5, 0x10D, 0x135, 0x15D, 0x185, 0x1AD, 0x1D5, 0x1FD, 0x225, 0x24D, 0x275, 0x29D,
    0x2C5, 0x2ED,
];

/// The top team's shift of a player's x, and the bottom's.
const TOP_SHIFT_X: i16 = -4;

/// See [`TOP_SHIFT_X`].
const BOTTOM_SHIFT_X: i16 = 4;

/// The pitch's x and y a player's place keeps within.
const PITCH_X: (i16, i16) = (81, 590);

/// See [`PITCH_X`].
const PITCH_Y: (i16, i16) = (129, 769);

/// The pitch's width less one and its length less one, which a goalkeeper's place is in
/// proportion to.
const PITCH_SPAN: (u32, u32) = (510, 641);

/// The goalkeeper's x across his goal: its left and right ends.
const KEEPER_X: (i16, i16) = (285, 387);

/// His y along his area, the top team's ends and the bottom's.
const TOP_KEEPER_Y: (i16, i16) = (135, 161);

/// See [`TOP_KEEPER_Y`].
const BOTTOM_KEEPER_Y: (i16, i16) = (737, 763);

/// The first outfield player's ordinal.
const FIRST_OUTFIELD: i16 = 2;

/// The match's tactics, by slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TacticsTable(pub [TeamTactics; TACTICS_SLOTS]);

impl TacticsTable {
    /// The tactics of `slot`.
    #[must_use]
    pub fn get(&self, slot: Tactics) -> &TeamTactics {
        &self.0[usize::from(u8::from(slot))]
    }
}

/// Why a player cannot be placed by his tactics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PositioningError {
    /// The team's tactics are no slot of the match's (upstream reads past them).
    #[error("tactics {0} are no slot")]
    NoTactics(i16),
    /// The cell's byte is past the tactic's cells.
    #[error("cell {0} is past the tactic's")]
    PastCells(u16),
    /// The cell's column is past the pitch's 15.
    #[error("column {0} is past the pitch's")]
    PastColumn(u8),
}

/// Places `player` of `team` by his tactics for the ball at `ball`.
///
/// # Errors
///
/// [`PositioningError`] when the team's tactics, the ball's area or the cell's column reach
/// past their tables.
pub fn set_player_with_no_ball_destination(
    state: &mut MatchState,
    tactics: &TacticsTable,
    (player, team): (SpriteId, TeamSide),
    (ball_x, ball_y): (i16, i16),
) -> Result<(), PositioningError> {
    let mut tactic = tactics.get(team_tactics(state, team)?);
    if matches!(
        GameState::of_word(state.flow.game_state),
        Some(GameState::KeeperHoldsBall | GameState::GoalOutLeft | GameState::GoalOutRight)
    ) {
        tactic = tactics.get(tactic.ball_out_of_play);
    }
    let ordinal = state.sprites[player].player_ordinal;
    let outfield = ordinal.wrapping_sub(FIRST_OUTFIELD);
    let (x, y) = if outfield < 0 {
        keeper_place(team, (ball_x, ball_y))
    } else {
        outfield_place(state, tactic, outfield.cast_unsigned(), team)?
    };
    let sprite = &mut state.sprites[player];
    sprite.dest_x = x;
    sprite.dest_y = y;
    Ok(())
}

/// The slot of `team`'s tactics. Faithful to the original: read for every player, a
/// goalkeeper's too.
fn team_tactics(state: &MatchState, team: TeamSide) -> Result<Tactics, PositioningError> {
    let held = match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    };
    u8::try_from(held.tactics)
        .ok()
        .and_then(|code| Tactics::try_from(code).ok())
        .ok_or(PositioningError::NoTactics(held.tactics))
}

/// A goalkeeper's place: across his goal and along his area as the ball across and along the
/// pitch. Faithful to the original: the ball's offsets are taken unsigned.
fn keeper_place(team: TeamSide, (ball_x, ball_y): (i16, i16)) -> (i16, i16) {
    let across = ball_x.wrapping_sub(PITCH_X.0).cast_unsigned();
    let width = u32::from((KEEPER_X.1 - KEEPER_X.0 + 1).cast_unsigned());
    let x = KEEPER_X
        .0
        .wrapping_add(proportion(across, width, PITCH_SPAN.0));
    let (top, bottom) = match team {
        TeamSide::Top => TOP_KEEPER_Y,
        TeamSide::Bottom => BOTTOM_KEEPER_Y,
    };
    let along = ball_y.wrapping_sub(PITCH_Y.0).cast_unsigned();
    let depth = u32::from((bottom - top + 1).cast_unsigned());
    (x, top.wrapping_add(proportion(along, depth, PITCH_SPAN.1)))
}

/// `offset` of `span` scaled to `width`, its word.
fn proportion(offset: u16, width: u32, span: u32) -> i16 {
    let scaled = u32::from(offset) * width / span;
    u16::try_from(scaled)
        .expect("a word times a width under a span")
        .cast_signed()
}

/// Outfield player `outfield` (his ordinal less 2)'s place by `tactic`: his cell for the
/// ball's area (the bottom team's area and cell mirrored) shifted by the ball's place in its
/// area, kept on the pitch. Faithful to the original: the cell is read from the tactic's cells
/// as one table, a player past the 10 or an area past the 35 reaching the next player's.
fn outfield_place(
    state: &MatchState,
    tactic: &TeamTactics,
    outfield: u16,
    team: TeamSide,
) -> Result<(i16, i16), PositioningError> {
    let area = state.ball.ball_quadrant_index;
    let first = outfield.wrapping_mul(BALL_AREAS);
    let (cell, shift) = match team {
        TeamSide::Top => (cell_byte(tactic, first.wrapping_add(area))?, TOP_SHIFT_X),
        TeamSide::Bottom => {
            let mirrored = first.wrapping_add(LAST_AREA.wrapping_sub(area));
            (
                MIRROR.wrapping_sub(cell_byte(tactic, mirrored)?),
                BOTTOM_SHIFT_X,
            )
        }
    };
    let column = cell >> COLUMN_SHIFT;
    let row = cell & ROW_MASK;
    let column_x = *COLUMNS
        .get(usize::from(column))
        .ok_or(PositioningError::PastColumn(column))?;
    let row_y = ROWS[usize::from(row)];
    let x = state
        .ball
        .player_xquadrant_offset
        .cast_signed()
        .wrapping_add(column_x)
        .wrapping_add(shift);
    let y = state
        .ball
        .player_yquadrant_offset
        .cast_signed()
        .wrapping_add(row_y);
    Ok((x.clamp(PITCH_X.0, PITCH_X.1), y.clamp(PITCH_Y.0, PITCH_Y.1)))
}

/// The byte of `tactic`'s cells at `index`, its players' cells one after another.
fn cell_byte(tactic: &TeamTactics, index: u16) -> Result<u8, PositioningError> {
    let at = usize::from(index);
    if at >= CELLS {
        return Err(PositioningError::PastCells(index));
    }
    let areas = BALL_AREA_ROWS * BALL_AREA_COLUMNS;
    let (player, area) = (at / areas, at % areas);
    let spots = &tactic.players[player].0;
    Ok(u8::from(
        spots[area / BALL_AREA_COLUMNS][area % BALL_AREA_COLUMNS],
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use openswos_common::ByteReader;
    use openswos_tac_resource::TACTICS_RECORD_LEN;

    /// The tactics of every slot, each of `cells`' bytes, its ball-out-of-play slot the next.
    pub(crate) fn tactics_of(cells: impl Fn(Tactics, usize) -> u8) -> TacticsTable {
        TacticsTable(std::array::from_fn(|slot| {
            let code = Tactics::ALL[slot];
            let mut bytes = [0; TACTICS_RECORD_LEN];
            for (at, byte) in bytes[TACTICS_NAME_LEN..TACTICS_NAME_LEN + CELLS]
                .iter_mut()
                .enumerate()
            {
                *byte = cells(code, at);
            }
            bytes[TACTICS_RECORD_LEN - 1] = u8::try_from((slot + 1) % TACTICS_SLOTS).expect("18");
            TeamTactics::read(&mut ByteReader::new(&bytes)).expect("a record")
        }))
    }

    use openswos_tac_resource::TACTICS_NAME_LEN;

    #[test]
    fn the_slots_are_the_engine_s() {
        assert_eq!(TACTICS_SLOTS, Tactics::ALL.len());
    }

    #[test]
    fn a_keeper_follows_the_ball_in_proportion() {
        assert_eq!(keeper_place(TeamSide::Top, (81, 129)), (285, 135));
        assert_eq!(keeper_place(TeamSide::Top, (591, 770)), (388, 162));
        assert_eq!(keeper_place(TeamSide::Bottom, (336, 449)), (336, 750));
        // Faithful to the original: a ball before the pitch's start wraps far along it.
        assert_eq!(keeper_place(TeamSide::Top, (80, 129)).0, 285 + 13_235);
    }

    #[test]
    fn an_outfield_player_takes_his_cell() {
        let tactics = tactics_of(|_, at| u8::try_from(at % 0xEF).expect("a byte"));
        let mut state = MatchState::default();
        let player = SpriteId::Team1Player3;
        state.sprites[player].player_ordinal = 3;
        state.ball.ball_quadrant_index = 2;
        set_player_with_no_ball_destination(&mut state, &tactics, (player, TeamSide::Top), (0, 0))
            .expect("a place");
        // Cell 37: column 2, row 5.
        assert_eq!(
            (state.sprites[player].dest_x, state.sprites[player].dest_y),
            (COLUMNS[2] - 4, ROWS[5])
        );
        set_player_with_no_ball_destination(
            &mut state,
            &tactics,
            (player, TeamSide::Bottom),
            (0, 0),
        )
        .expect("a place");
        // Cell 35 + 32 = 67 mirrored: 0xEF - 0x43 = 0xAC.
        assert_eq!(
            (state.sprites[player].dest_x, state.sprites[player].dest_y),
            (COLUMNS[0xA] + 4, ROWS[0xC])
        );
    }

    #[test]
    fn the_keeper_s_restart_takes_the_ball_out_of_play_tactics() {
        let tactics = tactics_of(|code, _| u8::from(code));
        let mut state = MatchState::default();
        let player = SpriteId::Team1Player2;
        state.sprites[player].player_ordinal = 2;
        state.flow.game_state = u16::from(u8::from(GameState::KeeperHoldsBall));
        set_player_with_no_ball_destination(&mut state, &tactics, (player, TeamSide::Top), (0, 0))
            .expect("a place");
        // 4-4-2's ball-out-of-play tactics are 5-4-1's: its cells are 1 (column 0, row 1).
        assert_eq!(state.sprites[player].dest_y, ROWS[1]);
    }

    #[test]
    fn what_reaches_past_the_tables_is_refused() {
        let tactics = tactics_of(|_, _| 0xF0);
        let mut state = MatchState::default();
        let player = SpriteId::Team1Player2;
        state.sprites[player].player_ordinal = 2;
        let place = |state: &mut MatchState| {
            set_player_with_no_ball_destination(state, &tactics, (player, TeamSide::Top), (0, 0))
        };
        assert_eq!(place(&mut state), Err(PositioningError::PastColumn(15)));
        state.ball.ball_quadrant_index = 350;
        assert_eq!(place(&mut state), Err(PositioningError::PastCells(350)));
        state.teams.top_team_data.tactics = 18;
        assert_eq!(place(&mut state), Err(PositioningError::NoTactics(18)));
    }
}
