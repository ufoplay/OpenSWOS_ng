//! The teams' controls each frame (upstream src/team_control.c `UpdateAndApplyTeamControls`,
//! `processInputForPlayer`): the frame's timers; while fire is blocked, nothing until both
//! sticks are released; else one team a frame (the Amiga's by the frame count, the DOS
//! release's by a counter of its own): its controlled player and its receiver chosen, a
//! human's stick read into its direction and fire (a tap a quick pass, a hold a kick), the
//! bench's menu clearing them, its players' frame; a header or a tackle spending the fire's hold.

use openswos_common::BugFixes;
use openswos_game_style::{GameStyle, Release};
use thiserror::Error;

use super::super::game_timers::{TimersError, update_game_timers_and_camera_break_mode};
use super::super::input::{Controls, Player, player_status};
use super::super::portable::TeamSide;
use super::super::rules::MatchRules;
use super::super::state::MatchState;
use super::super::update_players::{PlayersError, Tactics, update_players};
use super::{ControlError, update_controlled_player, update_player_being_passed_to};
use crate::directions::NO_DIRECTION;

/// A flag held (`-1`, upstream's `sne`).
const HELD: i8 = -1;

/// The fire counter's polls up to which a press is a tap, a quick pass; past it, a hold, a
/// kick (`fc <= 4`, `fc < -4`).
const TAP_POLLS: i16 = 4;

/// Why a frame's controls cannot be applied.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ApplyError {
    /// The frame's timers cannot be run.
    #[error(transparent)]
    Timers(#[from] TimersError),
    /// The team's players cannot be scanned.
    #[error(transparent)]
    Control(#[from] ControlError),
    /// The team's players cannot be updated.
    #[error(transparent)]
    Players(#[from] PlayersError),
}

/// The teams' controls applied for a frame (upstream `UpdateAndApplyTeamControls`) from the
/// two players' `inputs`.
///
/// # Errors
///
/// [`ApplyError`] when the frame's timers, the team's players' scan or their frame cannot be
/// run.
pub fn update_and_apply_team_controls(
    state: &mut MatchState,
    (style, rules): (&dyn GameStyle, &MatchRules),
    tactics: Tactics<'_>,
    inputs: [Controls; 2],
) -> Result<(), ApplyError> {
    update_game_timers_and_camera_break_mode(state, (style, rules), inputs)?;
    if state.flow.fire_blocked != 0 {
        for (player, input) in [(Player::One, inputs[0]), (Player::Two, inputs[1])] {
            player_status(state, player, input);
            let fire = match player {
                Player::One => state.controls.pl1_fire,
                Player::Two => state.controls.pl2_fire,
            };
            if fire != 0 {
                return Ok(());
            }
        }
        state.flow.fire_blocked = 0;
        state.controls.pl1_fire_counter = 0;
        state.controls.pl2_fire_counter = 0;
        return Ok(());
    }
    // Faithful to the original: the DOS release alternates by a counter of its own, which a
    // fire's block holds back; the Amiga's by the frame count.
    let pick = match style.release() {
        Release::Dos => {
            let flow = &mut state.flow;
            flow.team_switch_counter = flow.team_switch_counter.wrapping_add(1);
            flow.team_switch_counter
        }
        Release::Amiga => state.clock.frame_count,
    };
    let team = if pick & 1 != 0 {
        TeamSide::Top
    } else {
        TeamSide::Bottom
    };
    update_controlled_player(state, team)?;
    update_player_being_passed_to(state, team)?;
    let (player, input) = match state.teams.info(team).player_number {
        0 => return computer(state, (style, rules), tactics, team),
        2 => (Player::Two, inputs[1]),
        _ => (Player::One, inputs[0]),
    };
    player_status(state, player, input);
    human(state, (style, rules), tactics, (team, player))
}

/// The bench's menu up: the team's controls cleared.
fn controls_cleared(state: &mut MatchState, team: TeamSide) {
    if state.bench.in_substitutes_menu == 0 {
        return;
    }
    let held = state.teams.info_mut(team);
    held.current_allowed_direction = NO_DIRECTION;
    held.quick_fire = 0;
    held.normal_fire = 0;
    held.fire_pressed = 0;
    held.fire_this_frame = 0;
    held.fire_counter = 0;
}

/// The computer's team: but with its controls reset, its players' frame; its header or tackle
/// spent. The original spends the first player's hold too, the computer's tail being his
/// (`_gOriginalFireHoldLockout`, [`BugFixes::FIRE_HOLD`]).
fn computer(
    state: &mut MatchState,
    (style, rules): (&dyn GameStyle, &MatchRules),
    tactics: Tactics<'_>,
    team: TeamSide,
) -> Result<(), ApplyError> {
    if state.teams.info(team).reset_controls != 0 {
        return Ok(());
    }
    controls_cleared(state, team);
    update_players(state, (style, rules), tactics, team)?;
    let held = state.teams.info_mut(team);
    if held.header_or_tackle != 0 {
        held.header_or_tackle = 0;
        if !rules.fixes.contains(BugFixes::FIRE_HOLD) {
            state.controls.pl1_fire_counter = 0;
        }
    }
    Ok(())
}

/// A human's team (upstream `processInputForPlayer`): `player`'s stick its direction and its
/// fire, a tap a quick pass and a hold a kick by the fire counter (a hold's counter spent once
/// it kicks); but with its controls reset, the bench's menu clearing them, its players' frame,
/// a header or a tackle spending the hold.
fn human(
    state: &mut MatchState,
    (style, rules): (&dyn GameStyle, &MatchRules),
    tactics: Tactics<'_>,
    (team, player): (TeamSide, Player),
) -> Result<(), ApplyError> {
    let c = &state.controls;
    let (direction, tapped, fire, counter) = match player {
        Player::One => (
            c.pl1_direction,
            c.pl1_short_fire,
            c.pl1_fire,
            c.pl1_fire_counter,
        ),
        Player::Two => (
            c.pl2_direction,
            c.pl2_short_fire,
            c.pl2_fire,
            c.pl2_fire_counter,
        ),
    };
    let held = state.teams.info_mut(team);
    held.current_allowed_direction = direction.cast_signed();
    held.direction = direction.cast_signed();
    held.fire_this_frame = tapped.cast_signed();
    held.fire_pressed = fire.cast_signed();
    held.fire_counter = if fire != 0 {
        held.fire_counter.wrapping_add(1)
    } else {
        0
    };
    let (quick, normal, spent) = fire_kind(counter.cast_signed());
    held.quick_fire = quick;
    held.normal_fire = normal;
    if spent {
        spend_hold(state, player);
    }
    if state.teams.info(team).reset_controls != 0 {
        return Ok(());
    }
    controls_cleared(state, team);
    update_players(state, (style, rules), tactics, team)?;
    let held = state.teams.info_mut(team);
    if held.header_or_tackle != 0 {
        held.header_or_tackle = 0;
        spend_hold(state, player);
    }
    Ok(())
}

/// The fire of a stick's counter `polls`: its quick pass, its kick, whether its hold is spent.
/// A press counts up (a tap, a quick pass, up to [`TAP_POLLS`]; a kick past them); a hold counts
/// down from -1, a kick once past `-TAP_POLLS`.
const fn fire_kind(polls: i16) -> (i8, i8, bool) {
    if polls == 0 {
        (0, 0, false)
    } else if polls < 0 {
        let kick = polls < -TAP_POLLS;
        (0, if kick { HELD } else { 0 }, kick)
    } else if polls <= TAP_POLLS {
        (HELD, 0, true)
    } else {
        (0, HELD, true)
    }
}

/// `player`'s fire hold spent: his fire counter zeroed.
fn spend_hold(state: &mut MatchState, player: Player) {
    match player {
        Player::One => state.controls.pl1_fire_counter = 0,
        Player::Two => state.controls.pl2_fire_counter = 0,
    }
}

#[cfg(test)]
mod tests {
    use openswos_game_style::Amiga50Hz;

    use super::*;
    use crate::game_types::PlayState;
    use crate::player_positioning::tests::tactics_of;
    use crate::portable::{Pointer, SpritesTableSlot};
    use crate::sprites::{SpriteId, TEAM_PLAYERS};

    #[test]
    fn a_tap_passes_and_a_hold_kicks() {
        assert_eq!(fire_kind(0), (0, 0, false));
        assert_eq!(fire_kind(1), (HELD, 0, true));
        assert_eq!(fire_kind(TAP_POLLS), (HELD, 0, true));
        assert_eq!(fire_kind(TAP_POLLS + 1), (0, HELD, true));
        assert_eq!(fire_kind(-TAP_POLLS), (0, 0, false));
        assert_eq!(fire_kind(-TAP_POLLS - 1), (0, HELD, true));
    }

    #[test]
    fn the_computer_s_tackle_leaves_the_first_player_s_fire_alone() {
        /// The frames the first player has held his fire.
        const HOLD: u16 = 7;
        // The first player's hold after the computer's tackle, under `fixes`.
        let hold = |fixes: BugFixes| {
            let mut state = MatchState::default();
            for (team, slot, other) in [
                (TeamSide::Top, 0, TeamSide::Bottom),
                (TeamSide::Bottom, TEAM_PLAYERS, TeamSide::Top),
            ] {
                let held = state.teams.info_mut(team);
                held.in_game_team = Pointer::To(team);
                held.sprites_table = Pointer::To(SpritesTableSlot(slot));
                held.opponents_team = Pointer::To(other);
            }
            for slot in 0..2 * TEAM_PLAYERS {
                let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
                sprite.player_ordinal = i16::try_from(slot % TEAM_PLAYERS + 1).expect("11");
                sprite.team_number = i16::try_from(slot / TEAM_PLAYERS + 1).expect("2");
                sprite.ball_distance = i32::MAX;
            }
            state.flow.game_state_pl = PlayState::InProgress.word();
            state.teams.bottom_team_data.header_or_tackle = 1;
            state.controls.pl1_fire_counter = HOLD;
            let rules = MatchRules {
                fixes,
                ..MatchRules::default()
            };
            let tactics = tactics_of(|_, _| 0);
            assert_eq!(
                computer(&mut state, (&Amiga50Hz, &rules), &tactics, TeamSide::Bottom),
                Ok(())
            );
            assert_eq!(state.teams.bottom_team_data.header_or_tackle, 0, "spent");
            state.controls.pl1_fire_counter
        };
        assert_eq!(hold(BugFixes::default()), HOLD);
        assert_eq!(hold(BugFixes::all() - BugFixes::FIRE_HOLD), 0, "spent too");
    }
}
