//! A team's control of its players (upstream src/team_control.c): the player it controls, the
//! one it would pass to; the frame's controls of the teams (`apply`).

mod apply;

use thiserror::Error;

pub use apply::*;

use super::game_types::{GameState, PlayState, PlayerState};
use super::portable::{Pointer, TeamSide};
use super::records::TeamInfo;
use super::sprites::SpriteId;
use super::state::MatchState;

/// The goalkeeper's ordinal.
const GOALKEEPER_ORDINAL: i16 = 1;

/// Why a team's players cannot be scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ControlError {
    /// The team's sprites' table holds no 11 sprites (upstream reads through it).
    #[error("the team's sprites' table holds no 11 sprites")]
    NoSprites,
    /// A player the team keeps (controlled, or passed to) is upstream's -1 sentinel (upstream
    /// reads through it).
    #[error("a player the team keeps is the -1 sentinel")]
    SentinelPlayer,
}

/// The match info of `team`.
fn info(state: &MatchState, team: TeamSide) -> &TeamInfo {
    match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    }
}

/// The match info of `team`, to change.
fn info_mut(state: &mut MatchState, team: TeamSide) -> &mut TeamInfo {
    match team {
        TeamSide::Top => &mut state.teams.top_team_data,
        TeamSide::Bottom => &mut state.teams.bottom_team_data,
    }
}

/// A team's 11 sprites, by its sprites' table.
fn players(team: &TeamInfo) -> Result<Vec<SpriteId>, ControlError> {
    let Pointer::To(first) = team.sprites_table else {
        return Err(ControlError::NoSprites);
    };
    first.players().ok_or(ControlError::NoSprites)
}

/// Whether the ball is in play (`_gameStatePl` the game in progress).
fn in_progress(state: &MatchState) -> bool {
    PlayState::of_word(state.flow.game_state_pl) == Some(PlayState::InProgress)
}

/// The player a team stops controlling stopped where he is, when he is in his normal state.
fn stop(state: &mut MatchState, player: Pointer<SpriteId>) -> Result<(), ControlError> {
    match player {
        Pointer::Null => Ok(()),
        Pointer::Sentinel => Err(ControlError::SentinelPlayer),
        Pointer::To(sprite) => {
            let sprite = &mut state.sprites[sprite];
            if PlayerState::try_from(sprite.player_state) == Ok(PlayerState::Normal) {
                sprite.dest_x = sprite.x.whole();
                sprite.dest_y = sprite.y.whole();
            }
            Ok(())
        }
    }
}

/// The nearest of `players` by the ball distance `distance` gives each and the filter `takes`
/// (upstream's unsigned compare, the first of equal ones: the table read upwards).
pub(crate) fn nearest(
    players: &[SpriteId],
    mut distance: impl FnMut(SpriteId) -> i32,
    takes: impl Fn(SpriteId) -> bool,
) -> Option<SpriteId> {
    let mut best: Option<(u32, SpriteId)> = None;
    for &player in players {
        let measured = distance(player).cast_unsigned();
        if !takes(player) {
            continue;
        }
        if best.is_none_or(|(least, _)| measured < least) {
            best = Some((measured, player));
        }
    }
    // Faithful to the original: the least starts at all ones, never beaten by a distance of
    // all ones.
    best.filter(|&(least, _)| least != u32::MAX)
        .map(|(_, player)| player)
}

/// The player `team` controls: its nearest player to the ball who may play it (upstream
/// `UpdateControlledPlayer`). Each player's ball distance is kept; on the pitch in play, not
/// sent away, the goalkeeper only while he plays out, not the one kicking or passed to, not
/// tackling, tackled, heading or injured. Not while a penalty is taken in play, nor while the
/// ball is not out of play for the team; the player it controlled before stopped.
///
/// # Errors
///
/// [`ControlError`] when the team's sprites' table or a player it keeps is not upstream's
/// sprites (nothing changed).
pub fn update_controlled_player(
    state: &mut MatchState,
    team: TeamSide,
) -> Result<(), ControlError> {
    let squad = players(info(state, team))?;
    let held = info(state, team);
    let (controlled, pass_to, kicker) = (
        held.controlled_player,
        held.pass_to_player,
        held.passing_kicking_player,
    );
    let goalie_out = held.goalie_playing_or_out != 0;
    let ball_out = held.ball_out_of_play != 0;
    let ball = &state.sprites[SpriteId::Ball];
    let (ball_x, ball_y) = (ball.x.whole(), ball.y.whole());
    let distances: Vec<(SpriteId, i32)> = squad
        .iter()
        .map(|&player| {
            let sprite = &state.sprites[player];
            let dx = i32::from(sprite.x.whole().wrapping_sub(ball_x));
            let dy = i32::from(sprite.y.whole().wrapping_sub(ball_y));
            // Faithful to the original: the squares' sum wraps as a long.
            (player, (dx * dx).wrapping_add(dy * dy))
        })
        .collect();
    let playing = in_progress(state);
    let sprites = &state.sprites;
    let found = nearest(
        &squad,
        |player| {
            distances
                .iter()
                .find(|&&(listed, _)| listed == player)
                .map_or(0, |&(_, distance)| distance)
        },
        |player| {
            let sprite = &sprites[player];
            !(playing && sprite.on_screen == 0)
                && sprite.sent_away == 0
                && (goalie_out || sprite.player_ordinal != GOALKEEPER_ORDINAL)
                && kicker != Pointer::To(player)
                && !matches!(
                    PlayerState::try_from(sprite.player_state),
                    Ok(PlayerState::Tackling
                        | PlayerState::Tackled
                        | PlayerState::JumpHeading
                        | PlayerState::StaticHeading
                        | PlayerState::RollingInjured)
                )
                && pass_to != Pointer::To(player)
        },
    );
    let switches = !(state.penalties.playing_penalties != 0 && playing) && ball_out;
    let found = found.filter(|_| switches);
    if found.is_some_and(|found| Pointer::To(found) != controlled)
        && controlled == Pointer::Sentinel
    {
        return Err(ControlError::SentinelPlayer);
    }
    for &(player, distance) in &distances {
        state.sprites[player].ball_distance = distance;
    }
    let Some(found) = found else {
        return Ok(());
    };
    if Pointer::To(found) != controlled {
        stop(state, controlled)?;
    }
    info_mut(state, team).controlled_player = Pointer::To(found);
    // Faithful to the original: never the player passed to, who was left out above.
    if Pointer::To(found) == pass_to {
        stop(state, pass_to)?;
        info_mut(state, team).pass_to_player = Pointer::Null;
    }
    Ok(())
}

/// The player `team` would pass to (upstream `UpdatePlayerBeingPassedTo`): the ball's position
/// kept; while the ball is in play for the team and no switch or pass is under way, its nearest
/// player in his normal state other than the one it controls or kicking (on the pitch while in
/// play, the goalkeeper only while he plays out); in a penalty shoot-out the shooter. While in
/// play the player it would pass to before is stopped.
///
/// # Errors
///
/// As [`update_controlled_player`].
pub fn update_player_being_passed_to(
    state: &mut MatchState,
    team: TeamSide,
) -> Result<(), ControlError> {
    let ball = &state.sprites[SpriteId::Ball];
    let (ball_x, ball_y) = (ball.x.whole(), ball.y.whole());
    let playing = in_progress(state);
    let held = info_mut(state, team);
    held.ball_x = ball_x;
    held.ball_y = ball_y;
    if held.ball_in_play == 0
        || held.player_switch_timer != 0
        || (held.passing_to_player != 0 && held.pass_to_player != Pointer::Null)
    {
        return Ok(());
    }
    if state.penalties.playing_penalties != 0 {
        if state.flow.game_state_pl != u16::from(u8::from(GameState::Penalties)) {
            return Ok(());
        }
        let shooter = state.penalties.penalty_shooter_sprite;
        let held = info_mut(state, team);
        held.ball_in_play = 0;
        held.pass_to_player = shooter;
        return Ok(());
    }
    let squad = players(info(state, team))?;
    let held = info(state, team);
    let (controlled, kicker, pass_to) = (
        held.controlled_player,
        held.passing_kicking_player,
        held.pass_to_player,
    );
    let keeper_out = held.ball_out_of_play_or_keeper != 0;
    let sprites = &state.sprites;
    let found = nearest(
        &squad,
        |player| sprites[player].ball_distance,
        |player| {
            let sprite = &sprites[player];
            !(playing && sprite.on_screen == 0)
                && sprite.sent_away == 0
                && (keeper_out || sprite.player_ordinal != GOALKEEPER_ORDINAL)
                && controlled != Pointer::To(player)
                && kicker != Pointer::To(player)
                && PlayerState::try_from(sprite.player_state) == Ok(PlayerState::Normal)
        },
    );
    let Some(found) = found else {
        return Ok(());
    };
    if playing && Pointer::To(found) != pass_to {
        stop(state, pass_to)?;
    }
    info_mut(state, team).pass_to_player = Pointer::To(found);
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_math::Fixed;

    use super::*;
    use crate::match_engine::portable::SpritesTableSlot;
    use crate::match_engine::sprites::TEAM_PLAYERS;

    /// A state of both teams' tables the game's, each player at (`x`, `y`) of its slot's
    /// position in `places`, normal, on the pitch, not a goalkeeper, the ball at the centre.
    fn placed(places: &[(u16, i16, i16)]) -> MatchState {
        let mut state = MatchState::default();
        state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        for slot in 0..TEAM_PLAYERS * 2 {
            let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
            sprite.on_screen = 1;
            sprite.player_ordinal = GOALKEEPER_ORDINAL + 1;
            sprite.x = Fixed::from_parts(i16::MAX, 0);
            sprite.y = Fixed::from_parts(i16::MAX, 0);
            sprite.ball_distance = i32::MAX;
        }
        for &(slot, x, y) in places {
            let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
            sprite.x = Fixed::from_parts(x, 0);
            sprite.y = Fixed::from_parts(y, 0);
        }
        state.flow.game_state_pl = PlayState::InProgress.word();
        state
    }

    #[test]
    fn the_nearest_is_the_first_of_the_least_unsigned() {
        let players = [
            SpriteId::Goalie1,
            SpriteId::Team1Player2,
            SpriteId::Team1Player3,
        ];
        let by = |distances: [i32; 3]| {
            move |player: SpriteId| {
                players
                    .iter()
                    .position(|&listed| listed == player)
                    .map_or(0, |index| distances[index])
            }
        };
        assert_eq!(
            nearest(&players, by([5, 3, 3]), |_| true),
            Some(SpriteId::Team1Player2),
            "the first of equal ones"
        );
        assert_eq!(
            nearest(&players, by([-5, 3, 4]), |_| true),
            Some(SpriteId::Team1Player2),
            "a negative distance is far"
        );
        assert_eq!(
            nearest(&players, by([7, 3, 4]), |player| player
                == SpriteId::Goalie1),
            Some(SpriteId::Goalie1)
        );
        assert_eq!(nearest(&players, by([-1, -1, -1]), |_| true), None);
        assert_eq!(nearest(&players, by([1, 1, 1]), |_| false), None);
    }

    #[test]
    fn the_team_controls_its_nearest_player_who_may_play() {
        let mut state = placed(&[(0, 1, 0), (1, 3, 0), (2, 4, 0), (3, 2, 0)]);
        let team = &mut state.teams.top_team_data;
        team.ball_out_of_play = 1;
        team.controlled_player = Pointer::To(SpriteId::Team1Player3);
        team.passing_kicking_player = Pointer::To(SpriteId::Team1Player4);
        state.sprites[SpriteId::Goalie1].player_ordinal = GOALKEEPER_ORDINAL;
        state.sprites[SpriteId::Team1Player3].dest_x = 99;
        assert_eq!(update_controlled_player(&mut state, TeamSide::Top), Ok(()));
        assert_eq!(
            state.teams.top_team_data.controlled_player,
            Pointer::To(SpriteId::Team1Player2),
            "not the goalkeeper, not the kicker"
        );
        assert_eq!(state.sprites[SpriteId::Team1Player3].dest_x, 4, "stopped");
        assert_eq!(state.sprites[SpriteId::Goalie1].ball_distance, 1);
        assert_eq!(state.sprites[SpriteId::Team1Player4].ball_distance, 4);
        assert_eq!(
            state.sprites[SpriteId::Goalie2].ball_distance,
            i32::MAX,
            "the other team's kept"
        );
        state.teams.top_team_data.goalie_playing_or_out = 1;
        assert_eq!(update_controlled_player(&mut state, TeamSide::Top), Ok(()));
        assert_eq!(
            state.teams.top_team_data.controlled_player,
            Pointer::To(SpriteId::Goalie1),
            "the goalkeeper playing out"
        );
    }

    #[test]
    fn the_team_keeps_its_player_while_the_ball_is_not_out_or_a_penalty_is_taken() {
        let mut state = placed(&[(TEAM_PLAYERS, 5, 0), (TEAM_PLAYERS + 1, 1, 0)]);
        let controlled = Pointer::To(SpriteId::Goalie2);
        state.teams.bottom_team_data.controlled_player = controlled;
        assert_eq!(
            update_controlled_player(&mut state, TeamSide::Bottom),
            Ok(())
        );
        assert_eq!(state.teams.bottom_team_data.controlled_player, controlled);
        assert_eq!(
            state.sprites[SpriteId::Team2Player2].ball_distance,
            1,
            "the distances kept all the same"
        );
        state.teams.bottom_team_data.ball_out_of_play = 1;
        state.penalties.playing_penalties = 1;
        assert_eq!(
            update_controlled_player(&mut state, TeamSide::Bottom),
            Ok(())
        );
        assert_eq!(state.teams.bottom_team_data.controlled_player, controlled);
        state.flow.game_state_pl = PlayState::Stopped.word();
        assert_eq!(
            update_controlled_player(&mut state, TeamSide::Bottom),
            Ok(())
        );
        assert_eq!(
            state.teams.bottom_team_data.controlled_player,
            Pointer::To(SpriteId::Team2Player2),
            "a shoot-out's player chosen while stopped"
        );
    }

    #[test]
    fn the_squares_sum_wraps() {
        let mut state = placed(&[(0, i16::MIN, i16::MIN)]);
        state.teams.top_team_data.ball_out_of_play = 1;
        assert_eq!(update_controlled_player(&mut state, TeamSide::Top), Ok(()));
        assert_eq!(state.sprites[SpriteId::Goalie1].ball_distance, i32::MIN);
    }

    #[test]
    fn players_not_upstream_s_change_nothing() {
        let mut state = placed(&[(0, 1, 0)]);
        state.teams.top_team_data.ball_out_of_play = 1;
        state.teams.top_team_data.controlled_player = Pointer::Sentinel;
        let before = state.clone();
        assert_eq!(
            update_controlled_player(&mut state, TeamSide::Top),
            Err(ControlError::SentinelPlayer)
        );
        assert_eq!(state, before);
        state.teams.top_team_data.sprites_table = Pointer::Null;
        assert_eq!(
            update_controlled_player(&mut state, TeamSide::Top),
            Err(ControlError::NoSprites)
        );
        state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(u16::MAX));
        state.teams.top_team_data.ball_in_play = 1;
        assert_eq!(
            update_player_being_passed_to(&mut state, TeamSide::Top),
            Err(ControlError::NoSprites)
        );
    }

    #[test]
    fn the_team_would_pass_to_its_nearest_normal_player() {
        let mut state = placed(&[]);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.x = Fixed::from_parts(7, 0);
        ball.y = Fixed::from_parts(-3, 0);
        let distances = [(0, 1), (1, 2), (2, 3), (3, 3), (4, 5)];
        for (slot, distance) in distances {
            state.sprites[SpriteId::at_slot(slot).expect("a player")].ball_distance = distance;
        }
        state.sprites[SpriteId::Team1Player3].player_state = u8::from(PlayerState::Down);
        let team = &mut state.teams.top_team_data;
        team.controlled_player = Pointer::To(SpriteId::Goalie1);
        team.pass_to_player = Pointer::To(SpriteId::Team1Player5);
        assert_eq!(
            update_player_being_passed_to(&mut state, TeamSide::Top),
            Ok(())
        );
        let team = &state.teams.top_team_data;
        assert_eq!((team.ball_x, team.ball_y), (7, -3));
        assert_eq!(
            team.pass_to_player,
            Pointer::To(SpriteId::Team1Player5),
            "the ball not in play"
        );
        state.teams.top_team_data.ball_in_play = 1;
        state.sprites[SpriteId::Team1Player5].dest_x = 99;
        assert_eq!(
            update_player_being_passed_to(&mut state, TeamSide::Top),
            Ok(())
        );
        assert_eq!(
            state.teams.top_team_data.pass_to_player,
            Pointer::To(SpriteId::Team1Player2),
            "not the controlled one"
        );
        assert_eq!(
            state.sprites[SpriteId::Team1Player5].dest_x,
            i16::MAX,
            "stopped"
        );
        state.sprites[SpriteId::Team1Player2].player_state = u8::from(PlayerState::Down);
        state.sprites[SpriteId::Team1Player4].dest_x = 99;
        state.flow.game_state_pl = PlayState::Stopped.word();
        assert_eq!(
            update_player_being_passed_to(&mut state, TeamSide::Top),
            Ok(())
        );
        assert_eq!(
            state.teams.top_team_data.pass_to_player,
            Pointer::To(SpriteId::Team1Player4),
            "not tackled"
        );
        assert_eq!(
            state.sprites[SpriteId::Team1Player2].dest_x,
            0,
            "not stopped while the game is stopped"
        );
    }

    #[test]
    fn a_shoot_out_s_kick_passes_to_its_shooter() {
        let mut state = placed(&[]);
        state.penalties.playing_penalties = 1;
        state.penalties.penalty_shooter_sprite = Pointer::To(SpriteId::Team2Player9);
        state.teams.bottom_team_data.ball_in_play = 1;
        assert_eq!(
            update_player_being_passed_to(&mut state, TeamSide::Bottom),
            Ok(())
        );
        assert_eq!(
            state.teams.bottom_team_data.pass_to_player,
            Pointer::Null,
            "not its kick"
        );
        state.flow.game_state_pl = u16::from(u8::from(GameState::Penalties));
        assert_eq!(
            update_player_being_passed_to(&mut state, TeamSide::Bottom),
            Ok(())
        );
        let team = &state.teams.bottom_team_data;
        assert_eq!(
            (team.pass_to_player, team.ball_in_play),
            (Pointer::To(SpriteId::Team2Player9), 0)
        );
    }
}
