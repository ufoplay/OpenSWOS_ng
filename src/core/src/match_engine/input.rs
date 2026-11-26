//! The players' input (upstream include/match_step.h `MatchPlayerInput`, src/input.c
//! `Player1StatusProc`, `Player2StatusProc`): a frame's controls of each of the two players,
//! read into the match's state of each stick (its directions and diagonals, a press of each, the
//! fire held, tapped or counted, the compass direction). Upstream reads the sticks' registers,
//! which its frame step writes from the controls (`MatchStep_ApplyInput`); their encoding is
//! undone exactly by the reading, so the controls are read here as they are. A mod's fire
//! (`ModMatch_ForcedFire`) is a mod's.

use super::state::MatchState;

/// A frame's controls of a player (`MatchPlayerInput.controls`, `MATCH_*` bits).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Controls(pub u8);

impl Controls {
    /// Up held (`MATCH_UP`).
    pub const UP: u8 = 0x01;
    /// Down held (`MATCH_DOWN`).
    pub const DOWN: u8 = 0x02;
    /// Left held (`MATCH_LEFT`).
    pub const LEFT: u8 = 0x04;
    /// Right held (`MATCH_RIGHT`).
    pub const RIGHT: u8 = 0x08;
    /// Fire held (`MATCH_FIRE`).
    pub const FIRE: u8 = 0x20;
    /// The bench called (`MATCH_BENCH`).
    pub const BENCH: u8 = 0x40;

    /// Whether `bit` is held.
    #[must_use]
    pub const fn held(self, bit: u8) -> bool {
        self.0 & bit != 0
    }
}

/// A frame's input of a player: the controls and the key held (`MatchPlayerInput`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PlayerInput {
    /// The controls.
    pub controls: Controls,
    /// The key held this frame, as the game's key code; 0 for none.
    pub key: u8,
}

/// One of the two players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Player {
    /// The first (`Player1StatusProc`: the Amiga's port 1).
    One,
    /// The second (`Player2StatusProc`: port 0).
    Two,
}

/// A held state's byte (upstream `sne`: all ones).
const HELD: u8 = 0xFF;

/// The fire counter when fire is first held.
const FIRE_COUNTER_START: u16 = 0xFFFF;

/// No direction.
const NO_DIRECTION: u16 = 0xFFFF;

/// The compass directions: up right, down right, down left, up left, up, right, down, left.
const DIRECTIONS: [u16; 8] = [1, 3, 5, 7, 0, 2, 4, 6];

/// A stick's state in the match (each of upstream's `_pl1*` and `_pl2*`).
struct Stick<'a> {
    /// `_plNRight`, `_plNLeft`, `_plNDown`, `_plNUp`.
    sides: [&'a mut u8; 4],
    /// `_plNUpRight`, `_plNDownRight`, `_plNDownLeft`, `_plNUpLeft`.
    diagonals: [&'a mut u8; 4],
    /// `_plNFire`.
    fire: &'a mut u8,
    /// `_plNLastFired`.
    last_fired: &'a mut u8,
    /// `_plNShortFire`.
    short_fire: &'a mut u8,
    /// `_plNFireCounter`.
    fire_counter: &'a mut u16,
    /// Each side's press and whether it was held, in [`Stick::sides`]' order.
    presses: [(&'a mut u8, &'a mut u8); 4],
    /// `_plNDirection`.
    direction: &'a mut u16,
}

/// The stick of `player` in `state`.
fn stick(state: &mut MatchState, player: Player) -> Stick<'_> {
    let c = &mut state.controls;
    match player {
        Player::One => Stick {
            sides: [
                &mut c.pl1_right,
                &mut c.pl1_left,
                &mut c.pl1_down,
                &mut c.pl1_up,
            ],
            diagonals: [
                &mut c.pl1_up_right,
                &mut c.pl1_down_right,
                &mut c.pl1_down_left,
                &mut c.pl1_up_left,
            ],
            fire: &mut c.pl1_fire,
            last_fired: &mut c.pl1_last_fired,
            short_fire: &mut c.pl1_short_fire,
            fire_counter: &mut c.pl1_fire_counter,
            presses: [
                (&mut c.pl1_right_press, &mut c.pl1_was_right),
                (&mut c.pl1_left_press, &mut c.pl1_was_left),
                (&mut c.pl1_down_press, &mut c.pl1_was_down),
                (&mut c.pl1_up_press, &mut c.pl1_was_up),
            ],
            direction: &mut c.pl1_direction,
        },
        Player::Two => Stick {
            sides: [
                &mut c.pl2_right,
                &mut c.pl2_left,
                &mut c.pl2_down,
                &mut c.pl2_up,
            ],
            diagonals: [
                &mut c.pl2_up_right,
                &mut c.pl2_down_right,
                &mut c.pl2_down_left,
                &mut c.pl2_up_left,
            ],
            fire: &mut c.pl2_fire,
            last_fired: &mut c.pl2_last_fired,
            short_fire: &mut c.pl2_short_fire,
            fire_counter: &mut c.pl2_fire_counter,
            presses: [
                (&mut c.pl2_right_press, &mut c.pl2_was_right),
                (&mut c.pl2_left_press, &mut c.pl2_was_left),
                (&mut c.pl2_down_press, &mut c.pl2_was_down),
                (&mut c.pl2_up_press, &mut c.pl2_was_up),
            ],
            direction: &mut c.pl2_direction,
        },
    }
}

/// The byte of a held state.
const fn byte(held: bool) -> u8 {
    if held { HELD } else { 0 }
}

/// `player`'s stick read from `controls` (upstream `Player1StatusProc`, `Player2StatusProc`):
/// its sides and diagonals; fire tapped the frame it is first held, counted down while held,
/// the counter negated when released; each side's press the frame it is first held; the
/// compass direction, a diagonal before a side.
pub fn player_status(state: &mut MatchState, player: Player, controls: Controls) {
    let stick = stick(state, player);
    let [right, left, down, up] = [
        Controls::RIGHT,
        Controls::LEFT,
        Controls::DOWN,
        Controls::UP,
    ]
    .map(|bit| byte(controls.held(bit)));
    for (side, value) in stick.sides.into_iter().zip([right, left, down, up]) {
        *side = value;
    }
    let fire = byte(controls.held(Controls::FIRE));
    *stick.fire = fire;
    let diagonals = [up & right, down & right, down & left, up & left];
    for (diagonal, value) in stick.diagonals.into_iter().zip(diagonals) {
        *diagonal = value;
    }
    if *stick.last_fired != 0 {
        *stick.short_fire = 0;
        if fire == 0 {
            *stick.last_fired = 0;
            *stick.fire_counter = stick.fire_counter.wrapping_neg();
        } else if *stick.fire_counter != 0 {
            *stick.fire_counter -= 1;
        }
    } else {
        *stick.short_fire = fire;
        *stick.last_fired = fire;
        if fire != 0 {
            *stick.fire_counter = FIRE_COUNTER_START;
        }
    }
    for ((press, was), side) in stick.presses.into_iter().zip([right, left, down, up]) {
        if *was != 0 {
            *press = 0;
            if side == 0 {
                *was = 0;
            }
        }
        if *was == 0 {
            *press = side;
            *was = side;
        }
    }
    let held = [
        diagonals[0],
        diagonals[1],
        diagonals[2],
        diagonals[3],
        up,
        right,
        down,
        left,
    ];
    *stick.direction = held
        .iter()
        .zip(DIRECTIONS)
        .find(|&(&held, _)| held != 0)
        .map_or(NO_DIRECTION, |(_, direction)| direction);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diagonal_comes_before_a_side() {
        let mut state = MatchState::default();
        player_status(
            &mut state,
            Player::One,
            Controls(Controls::DOWN | Controls::LEFT),
        );
        assert_eq!(state.controls.pl1_direction, 5);
        assert_eq!(state.controls.pl1_down_left, HELD);
        player_status(&mut state, Player::Two, Controls(Controls::UP));
        assert_eq!(state.controls.pl2_direction, 0);
        player_status(&mut state, Player::Two, Controls::default());
        assert_eq!(state.controls.pl2_direction, NO_DIRECTION);
    }

    #[test]
    fn fire_is_tapped_counted_and_released() {
        let mut state = MatchState::default();
        let fire = Controls(Controls::FIRE);
        player_status(&mut state, Player::One, fire);
        assert_eq!(
            (
                state.controls.pl1_short_fire,
                state.controls.pl1_fire_counter
            ),
            (HELD, FIRE_COUNTER_START)
        );
        player_status(&mut state, Player::One, fire);
        assert_eq!(
            (
                state.controls.pl1_short_fire,
                state.controls.pl1_fire_counter
            ),
            (0, FIRE_COUNTER_START - 1)
        );
        player_status(&mut state, Player::One, Controls::default());
        assert_eq!(state.controls.pl1_fire_counter, 2);
        assert_eq!(state.controls.pl1_last_fired, 0);
    }

    #[test]
    fn a_press_is_its_first_frame() {
        let mut state = MatchState::default();
        let right = Controls(Controls::RIGHT);
        player_status(&mut state, Player::One, right);
        assert_eq!(state.controls.pl1_right_press, HELD);
        player_status(&mut state, Player::One, right);
        assert_eq!(state.controls.pl1_right_press, 0);
    }
}
