//! A match's set pieces of setup (upstream src/match_setup.c): the ball placed, the teams'
//! passing and kicking reset, the players stopped, the referee removed, the crowd's animation
//! reset; the match's transitions (`transitions`). What upstream writes outside the match state
//! there (the last camera direction and turn flags) nothing reads.

use openswos_game_style::{GameStyle, Release};
use openswos_math::Fixed;
use thiserror::Error;

mod restore;
mod transitions;

pub use restore::*;
pub use transitions::*;

use super::game_types::PlayerState;
use super::ids::AnimTable;
use super::portable::Pointer;
use super::records::TeamInfo;
use super::referee::{RefereeError, init_referee_animation_table};
use super::sprites::SpriteId;
use super::state::{ANIMATED_PATTERNS_LEN, MatchState, RefereeState};

/// Where the referee waits off the pitch (`RemoveReferee`): x.
const REFEREE_AWAY_X: i16 = 276;

/// See [`REFEREE_AWAY_X`]: y.
const REFEREE_AWAY_Y: i16 = 439;

/// A sprite's frame and image before its first (`-1`).
const NO_FRAME: i16 = -1;

/// A crowd animation's slot unused (`0xFFFF`).
const NO_PATTERN: u16 = 0xFFFF;

/// Why the players cannot be stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StopError {
    /// A team's sprites' table is not the table, or runs past its sprites (upstream reads
    /// through it).
    #[error("a team's sprites' table holds no 11 sprites")]
    NoSprites,
}

/// The ball stopped at (`x`, `y`) on the ground (upstream `SetBallPosition`). Faithful to the
/// original: only the whole part of its height is cleared, its fraction kept, while its
/// vertical step is cleared whole.
pub fn set_ball_position(state: &mut MatchState, x: i16, y: i16) {
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.speed = 0;
    ball.x = Fixed::from_parts(x, 0);
    ball.y = Fixed::from_parts(y, 0);
    ball.dest_x = x;
    ball.dest_y = y;
    ball.z = ball.z.with_whole(0);
    ball.delta_z = Fixed::default();
}

/// A team's passing and kicking reset (upstream `resetPlayerPassingKicking`).
fn reset_passing_kicking(team: &mut TeamInfo) {
    team.ball_in_play = 0;
    team.ball_out_of_play = 0;
    team.controlled_player = Pointer::Null;
    team.pass_to_player = Pointer::Null;
    team.passing_ball = 0;
    team.passing_to_player = 0;
    team.player_switch_timer = 0;
    team.passing_kicking_player = Pointer::Null;
}

/// Both teams' passing and kicking reset, the bottom team's goalkeeper not playing (upstream
/// `ResetBothTeamsPlayerPassingKicking`).
pub fn reset_both_teams_passing_kicking(state: &mut MatchState) {
    reset_passing_kicking(&mut state.teams.top_team_data);
    reset_passing_kicking(&mut state.teams.bottom_team_data);
    state.teams.bottom_team_data.goalkeeper_playing = 0;
}

/// A team's 11 sprites, by its sprites' table.
fn team_sprites(team: &TeamInfo) -> Result<Vec<SpriteId>, StopError> {
    let Pointer::To(first) = team.sprites_table else {
        return Err(StopError::NoSprites);
    };
    first.players().ok_or(StopError::NoSprites)
}

/// Whether a player of state `state` stops where he is (upstream `stopPlayers`): the Amiga's
/// release stops the celebrating, the dejected and the normal ones, the DOS game's the normal
/// ones alone (a hand edit of its code: at the final whistle its players walk on).
fn stops(release: Release, state: u8) -> bool {
    let state = PlayerState::try_from(state).ok();
    match release {
        Release::Amiga => matches!(
            state,
            Some(PlayerState::Happy | PlayerState::Sad | PlayerState::Normal)
        ),
        Release::Dos => state == Some(PlayerState::Normal),
    }
}

/// A team's players stopped where they are (upstream `stopPlayers`): those of a state that
/// stops and not sent away, their destination their position's whole part.
fn stop_players(state: &mut MatchState, sprites: &[SpriteId], release: Release) {
    for &sprite in sprites.iter().rev() {
        let player = &mut state.sprites[sprite];
        if stops(release, player.player_state) && player.sent_away == 0 {
            player.dest_x = player.x.whole();
            player.dest_y = player.y.whole();
        }
    }
}

/// Both teams' players stopped and their passing and kicking reset, the bottom team's
/// goalkeeper not playing (upstream `StopAllPlayers`).
///
/// # Errors
///
/// [`StopError`] when a team's sprites' table holds no 11 sprites (nothing changed).
pub fn stop_all_players(state: &mut MatchState, style: &dyn GameStyle) -> Result<(), StopError> {
    let top = team_sprites(&state.teams.top_team_data)?;
    let bottom = team_sprites(&state.teams.bottom_team_data)?;
    let release = style.release();
    stop_players(state, &top, release);
    reset_passing_kicking(&mut state.teams.top_team_data);
    stop_players(state, &bottom, release);
    reset_passing_kicking(&mut state.teams.bottom_team_data);
    state.teams.bottom_team_data.goalkeeper_playing = 0;
    Ok(())
}

/// The referee off the pitch, hidden, waiting (upstream `RemoveReferee`). Faithful to the
/// original: his position's whole parts set, their fractions kept.
///
/// # Errors
///
/// As [`init_referee_animation_table`], his direction now 0: none.
pub fn remove_referee(state: &mut MatchState) -> Result<(), RefereeError> {
    state.referee.ref_state = RefereeState::Off;
    let referee = &mut state.sprites[SpriteId::Referee];
    referee.visible = 0;
    referee.x = referee.x.with_whole(REFEREE_AWAY_X);
    referee.y = referee.y.with_whole(REFEREE_AWAY_Y);
    referee.dest_x = REFEREE_AWAY_X;
    referee.dest_y = REFEREE_AWAY_Y;
    referee.z = referee.z.with_whole(0);
    referee.speed = 0;
    referee.player_down_timer = 0;
    referee.frame_index = NO_FRAME;
    referee.cycle_frames_timer = 1;
    referee.image_index = NO_FRAME;
    referee.direction = 0;
    referee.on_screen = 1;
    init_referee_animation_table(state, AnimTable::RefWaiting)
}

/// The crowd's animation reset (upstream `InitAnimatedPatterns`): no pattern, no goal.
pub fn init_animated_patterns(state: &mut MatchState) {
    state.animation.animated_patterns = [NO_PATTERN; ANIMATED_PATTERNS_LEN];
    state.animation.patterns_goal_counter = 0;
    state.animation.anim_patterns_index = 0;
}

#[cfg(test)]
mod tests {
    use openswos_game_style::{Amiga50Hz, Dos70Hz};

    use super::*;
    use crate::portable::SpritesTableSlot;
    use crate::sprites::TEAM_PLAYERS;

    #[test]
    fn the_ball_is_placed_its_height_s_fraction_kept() {
        let mut state = MatchState::default();
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.speed = 9;
        ball.z = Fixed::from_parts(7, 0x1234);
        ball.delta_z = Fixed::from_raw(-1);
        set_ball_position(&mut state, 336, -4);
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!(
            (ball.speed, ball.x, ball.y),
            (0, Fixed::from_parts(336, 0), Fixed::from_parts(-4, 0))
        );
        assert_eq!((ball.dest_x, ball.dest_y), (336, -4));
        assert_eq!(
            (ball.z, ball.delta_z),
            (Fixed::from_parts(0, 0x1234), Fixed::default())
        );
    }

    #[test]
    fn the_teams_passing_and_kicking_is_reset() {
        let mut state = MatchState::default();
        let team = &mut state.teams.top_team_data;
        team.controlled_player = Pointer::To(SpriteId::Goalie1);
        team.passing_ball = 3;
        team.goalkeeper_playing = 1;
        state.teams.bottom_team_data.goalkeeper_playing = 1;
        state.teams.bottom_team_data.ball_out_of_play = 4;
        reset_both_teams_passing_kicking(&mut state);
        let (top, bottom) = (&state.teams.top_team_data, &state.teams.bottom_team_data);
        assert_eq!(
            (top.controlled_player, top.passing_ball),
            (Pointer::Null, 0)
        );
        assert_eq!(top.goalkeeper_playing, 1, "the top team's kept");
        assert_eq!((bottom.goalkeeper_playing, bottom.ball_out_of_play), (0, 0));
    }

    #[test]
    fn the_releases_stop_different_players() {
        let mut state = MatchState::default();
        state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        assert_eq!(
            stop_all_players(&mut state, &Amiga50Hz),
            Err(StopError::NoSprites)
        );
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        let place = |state: &mut MatchState, sprite: SpriteId, player: PlayerState, away: i16| {
            let target = &mut state.sprites[sprite];
            target.player_state = u8::from(player);
            target.sent_away = away;
            target.x = Fixed::from_parts(10, 5);
            target.dest_x = 99;
        };
        place(&mut state, SpriteId::Goalie1, PlayerState::Happy, 0);
        place(&mut state, SpriteId::Goalie2, PlayerState::Normal, 0);
        place(&mut state, SpriteId::Team2Player11, PlayerState::Normal, 1);
        let mut dos = state.clone();
        assert_eq!(stop_all_players(&mut state, &Amiga50Hz), Ok(()));
        let dest = |state: &MatchState, sprite| state.sprites[sprite].dest_x;
        assert_eq!(
            dest(&state, SpriteId::Goalie1),
            10,
            "the Amiga stops the celebrating"
        );
        assert_eq!(dest(&state, SpriteId::Goalie2), 10);
        assert_eq!(dest(&state, SpriteId::Team2Player11), 99, "sent away");
        assert_eq!(stop_all_players(&mut dos, &Dos70Hz), Ok(()));
        assert_eq!(
            dest(&dos, SpriteId::Goalie1),
            99,
            "the DOS game lets him walk on"
        );
        assert_eq!(dest(&dos, SpriteId::Goalie2), 10);
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(100));
        assert_eq!(
            stop_all_players(&mut state, &Amiga50Hz),
            Err(StopError::NoSprites)
        );
    }

    #[test]
    fn the_referee_waits_off_the_pitch() {
        let mut state = MatchState::default();
        state.referee.ref_state = RefereeState::Booking;
        let referee = &mut state.sprites[SpriteId::Referee];
        referee.visible = 1;
        referee.direction = 5;
        referee.x = Fixed::from_parts(1, 77);
        assert_eq!(remove_referee(&mut state), Ok(()));
        let referee = &state.sprites[SpriteId::Referee];
        assert_eq!(
            (state.referee.ref_state, referee.visible, referee.direction),
            (RefereeState::Off, 0, 0)
        );
        assert_eq!(
            referee.x,
            Fixed::from_parts(REFEREE_AWAY_X, 77),
            "its fraction kept"
        );
        assert_eq!(
            (referee.dest_x, referee.dest_y, referee.on_screen),
            (276, 439, 1)
        );
        assert_eq!(referee.frame_delay, AnimTable::RefWaiting.data().0);
        init_animated_patterns(&mut state);
        assert_eq!(
            state.animation.animated_patterns,
            [NO_PATTERN; ANIMATED_PATTERNS_LEN]
        );
    }
}
