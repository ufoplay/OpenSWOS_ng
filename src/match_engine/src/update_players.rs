//! The players' frame (upstream src/update_players.c `UpdatePlayers`), each frame for each team:
//! its timers, the ball's aftertouch, where the ball is (the penalty areas, the goalkeeper's),
//! then each of its 11 players by his state and his role (the goalkeeper, the controlled
//! player, the pass's receiver, the others), his speed, his step, his facing and his animation;
//! last who played the ball before a goalkeeper took it.
//!
//! Upstream is one function of labels and jumps between them: each section a function here,
//! each jump across sections a `Label`. Upstream's write-only counters and variables
//! (`_turnDirCopiedFromCameraCount`, `_deadThrowInDirectionVar`, `_disallowedTurnFlagsCounter`,
//! `_cameraSnapToPlayerCount`, `_gameNotInProgressCounterWriteOnly`, `_timeVar`, `_ballSpeed`,
//! `_ballSpeedAfterSave`, `ThrowInDeadProc`'s `_throwInDeadVar`) nothing reads; the contest log
//! (`CONTEST_LOG`) only reads; a mod's keeper (`ModMatch_ManualKeeper`, `ModMatch_KeeperDive*`,
//! `GoalkeeperForceDiveAnim`) is a mod's. The constants upstream never sets are left out:
//! `_injuriesForever` and `_goalkeeperSkipFlag` are 0, `_forceLeftTeam` is 2 (never
//! `ST_GOAL_OUT_LEFT`).

mod controlled;
mod finish;
mod idle;
mod keeper;
mod moves;
mod receiver;
mod restarts;
mod throw_in;
mod waiting;

use openswos_game_style::GameStyle;
use thiserror::Error;

use super::ai::AiError;
use super::ball_physics::{BallError, apply_ball_after_touch};
use super::ball_possession::PossessionError;
use super::game_types::{GameState, PlayState, PlayerState};
use super::goalkeeper::KeeperError;
use super::headers::HeaderError;
use super::ids::AnimTable;
use super::player_anim::{AnimError, set_player_animation_table};
use super::player_positioning::{PositioningError, TacticsTable};
use super::portable::{Pointer, TeamSide};
use super::records::TeamInfo;
use super::rules::MatchRules;
use super::shot_chance::SHOT_CHANCE_WORDS;
use super::sprites::SpriteId;
use super::state::MatchState;
use super::tackle_foul::TackleError;
use crate::ball_physics::SPIN_OFF;
use crate::pitch::{BOX_X, PITCH_Y};

/// The ball's y up to which it is in the upper penalty area.
const UPPER_BOX_END: i16 = 216;

/// The ball's y from which it is in the lower penalty area.
const LOWER_BOX_START: i16 = 682;

/// The ball's x within which it is in a goalkeeper's area.
const KEEPER_AREA_X: std::ops::RangeInclusive<i16> = 273..=398;

/// The ball's y up to which it is in the upper goalkeeper's area.
const UPPER_KEEPER_AREA_END: i16 = 158;

/// The ball's y from which it is in the lower goalkeeper's area.
const LOWER_KEEPER_AREA_START: i16 = 740;

/// The players a team updates.
const PLAYERS: i16 = 11;

/// The goalkeeper's ordinal.
const KEEPER_ORDINAL: i16 = 1;

/// The ball distances (squared) within which a player is very close to the ball, close, not
/// far.
const VERY_CLOSE: i32 = 32;

/// See [`VERY_CLOSE`].
const CLOSE: i32 = 72;

/// See [`VERY_CLOSE`].
const NOT_FAR: i32 = 2450;

/// The ball's heights above which it is above 17, 12 to 17, 8 to 12, 4 to 8.
const ABOVE_17: i16 = 17;

/// See [`ABOVE_17`].
const ABOVE_12: i16 = 12;

/// See [`ABOVE_17`].
const ABOVE_8: i16 = 8;

/// See [`ABOVE_17`].
const ABOVE_4: i16 = 4;

/// The frames nobody's ball lasts once a goalkeeper takes it from another player.
const NOBODYS_BALL_FRAMES: u16 = 50;

/// The match's tactics: each slot's (upstream `_teamTacticsTable`).
pub type Tactics<'a> = &'a TacticsTable;

/// Why a team's players cannot be updated.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PlayersError {
    /// The team's sprites' table holds no 11 sprites (upstream reads through it).
    #[error("the team's sprites' table holds no 11 sprites")]
    NoSprites,
    /// A team pointer upstream reads through (the opponents, a record, the statistics, a
    /// shot-chance table) is no team's.
    #[error("a team pointer is no team")]
    NoTeam,
    /// A player pointer upstream reads through is the -1 sentinel.
    #[error("a player pointer is the -1 sentinel")]
    SentinelPlayer,
    /// A player is none of the roles the update knows (upstream panics, reason 2).
    #[error("a player in no role (upstream panic 2)")]
    NoRole,
    /// A value upstream indexes a table by is past it.
    #[error("{0} is past its table")]
    PastTable(i32),
    /// A picture whose width the match does not know.
    #[error("picture {0} has no width")]
    NoPicture(i16),
    /// The ball cannot be placed.
    #[error(transparent)]
    Ball(#[from] BallError),
    /// A pass, a kick or a possession cannot be played.
    #[error(transparent)]
    Possession(#[from] PossessionError),
    /// A goalkeeper cannot be played.
    #[error(transparent)]
    Keeper(#[from] KeeperError),
    /// A tackle cannot be played.
    #[error(transparent)]
    Tackle(#[from] TackleError),
    /// A header cannot be played.
    #[error(transparent)]
    Header(#[from] HeaderError),
    /// An animation cannot be set.
    #[error(transparent)]
    Anim(#[from] AnimError),
    /// The computer cannot play.
    #[error(transparent)]
    Ai(#[from] AiError),
    /// A player cannot be placed by his tactics.
    #[error(transparent)]
    Positioning(#[from] PositioningError),
}

/// Where a section jumps to (upstream's labels reached from other sections).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Label {
    /// The ball's distance and height classified, then the player's state (upstream
    /// `this_is_controlled_player`).
    ThisIsControlledPlayer,
    /// A player of no role (`not_controlled_player`).
    NotControlledPlayer,
    /// The goalkeeper (`player_goalkeeper`).
    Goalkeeper,
    /// The controlled player (`its_controlled_player`).
    ItsControlledPlayer,
    /// The pass's receiver (`receiver_expect_pass_tick`).
    ReceiverExpectPass,
    /// A player to his place (`idle_player_common_path`).
    IdleCommonPath,
    /// The player stopped where he is, then finalized (`snap_dest`).
    SnapDest,
    /// His speed, step, facing and animation (`finalize`).
    Finalize,
    /// The next player (`next_player`).
    NextPlayer,
}

/// A player's update: the match, the team, the player.
struct Frame<'a> {
    /// The match.
    state: &'a mut MatchState,
    /// The game style.
    style: &'a dyn GameStyle,
    /// The match's rules.
    rules: &'a MatchRules,
    /// The match's tactics.
    tactics: Tactics<'a>,
    /// The team updated.
    team: TeamSide,
    /// The player updated.
    player: SpriteId,
    /// The team's players, in its table's order.
    table: &'a [SpriteId],
    /// The player's countdown in the team's table, 10 the first (upstream `i`).
    countdown: i16,
}

impl Frame<'_> {
    /// The player standing again.
    fn stand(&mut self) -> Result<(), PlayersError> {
        self.state.sprites[self.player].player_state = u8::from(PlayerState::Normal);
        set_player_animation_table(self.state, AnimTable::PlayerNormalStanding, self.player)?;
        Ok(())
    }

    /// The player's down timer, counted: whether it ran out.
    fn count_down(&mut self) -> bool {
        let sprite = &mut self.state.sprites[self.player];
        sprite.player_down_timer = sprite.player_down_timer.wrapping_sub(1);
        sprite.player_down_timer == 0
    }

    /// The player's ball distance, unsigned.
    fn distance(&self) -> u32 {
        self.state.sprites[self.player]
            .ball_distance
            .cast_unsigned()
    }

    /// The player's whole place.
    fn place(&self) -> (i16, i16) {
        let sprite = &self.state.sprites[self.player];
        (sprite.x.whole(), sprite.y.whole())
    }

    /// The team's match info.
    fn info(&self) -> &TeamInfo {
        self.state.teams.info(self.team)
    }

    /// The team's match info, to change.
    fn info_mut(&mut self) -> &mut TeamInfo {
        self.state.teams.info_mut(self.team)
    }

    /// The opponents (upstream `team->opponentsTeam`).
    fn opponents(&self) -> Result<TeamSide, PlayersError> {
        side(self.info().opponents_team)
    }

    /// Whether the player is the team's `pointer`.
    fn is(&self, pointer: Pointer<SpriteId>) -> bool {
        pointer == Pointer::To(self.player)
    }

    /// Whether the player is the goalkeeper (his ordinal 1).
    fn is_keeper(&self) -> bool {
        self.state.sprites[self.player].player_ordinal == KEEPER_ORDINAL
    }

    /// Word `word` of the team's shot-chance table.
    fn skill_word(&self, word: usize) -> Result<i16, PlayersError> {
        Ok(shot_chance(self.state, self.team)?[word])
    }
}

/// The team `pointer` points at.
fn side(pointer: Pointer<TeamSide>) -> Result<TeamSide, PlayersError> {
    match pointer {
        Pointer::To(team) => Ok(team),
        Pointer::Null | Pointer::Sentinel => Err(PlayersError::NoTeam),
    }
}

/// The words of `team`'s shot-chance table.
fn shot_chance(
    state: &MatchState,
    team: TeamSide,
) -> Result<&'static [i16; SHOT_CHANCE_WORDS], PlayersError> {
    match state.teams.info(team).shot_chance_table {
        Pointer::To(table) => table.words().ok_or(PlayersError::NoTeam),
        Pointer::Null | Pointer::Sentinel => Err(PlayersError::NoTeam),
    }
}

/// The word of the game's state `state`.
fn state_word(state: GameState) -> u16 {
    u16::from(u8::from(state))
}

/// Whether the game's state is a throw-in's.
fn throw_in_state(state: &MatchState) -> bool {
    (state_word(GameState::ThrowInForwardRight)..=state_word(GameState::ThrowInBackLeft))
        .contains(&state.flow.game_state)
}

/// The ball played by `player` of `team` (upstream `_lastTeamPlayed = team; _lastPlayerPlayed
/// = player;`).
fn played_by(state: &mut MatchState, team: TeamSide, player: SpriteId) {
    state.ball.last_team_played = Pointer::To(team);
    state.ball.last_player_played = Pointer::To(player);
}

/// The directions a turn can be to.
const DIRECTIONS: i16 = 8;

/// The frames the pass's kick timer runs after a pass or a kick.
const KICK_FRAMES: i16 = 25;

/// Whether `flags` allow a turn to `direction` (upstream `(1 << direction) & flags`). Faithful
/// to the original: the shift's count is its 5 low bits, as the x86 build shifts.
fn turn_allowed(flags: u8, direction: i16) -> bool {
    1_i32.wrapping_shl(u32::from(direction.cast_unsigned())) & i32::from(flags) != 0
}

/// The player turned, out of play, to a direction the turn flags allow: the camera's, else the
/// last one allowed (the camera's too), 0 when none is.
fn face_allowed(frame: &mut Frame<'_>) {
    let flags = frame.state.ball.player_turn_flags;
    let camera = frame.state.camera.camera_direction.cast_signed();
    let sprite = &mut frame.state.sprites[frame.player];
    if !turn_allowed(flags, sprite.direction) {
        sprite.direction = camera;
    }
    if !turn_allowed(flags, sprite.direction) {
        let last = (0..DIRECTIONS)
            .rev()
            .find(|&direction| turn_allowed(flags, direction))
            .unwrap_or(0);
        sprite.direction = last;
        frame.state.camera.camera_direction = last.cast_unsigned();
    }
}

/// The break's fire: a human's held direction or fire, or the computer's once the restart has
/// waited long enough, blocks fire while the statistics are shown and flips the result's
/// timer. Faithful to the original: the stoppage timer is compared signed.
fn break_fire_gate(frame: &mut Frame<'_>) {
    let held = frame.info();
    let fired = held.fire_pressed != 0 || held.quick_fire != 0 || held.normal_fire != 0;
    let (block, flip) = if held.player_number == 0 {
        let waited = frame.state.flow.stoppage_timer_active.cast_signed()
            > frame.style.timers().throw_in_hide_result;
        if waited {
            (false, true)
        } else {
            (fired, fired)
        }
    } else if held.current_allowed_direction >= 0 {
        (true, true)
    } else {
        (fired, fired)
    };
    let flow = &mut frame.state.flow;
    if block && flow.stats_timer != 0 {
        flow.fire_blocked = 1;
    }
    if flip {
        flow.result_timer = flow.result_timer.wrapping_neg();
    }
}

/// The restart taken by the player's pass or kick: the ball in play for both teams, the
/// controls free, the pass's clock started, the opponents' pass forgotten.
fn restart_taken(frame: &mut Frame<'_>) -> Result<(), PlayersError> {
    let opponents = frame.opponents()?;
    frame.state.flow.game_state_pl = PlayState::InProgress.word();
    frame.state.flow.game_state = PlayState::InProgress.word();
    let player = frame.player;
    let held = frame.info_mut();
    held.ball_in_play = 1;
    held.ball_out_of_play = 1;
    let them = frame.state.teams.info_mut(opponents);
    them.ball_in_play = 1;
    them.ball_out_of_play = 1;
    them.spin_timer = SPIN_OFF;
    let held = frame.info_mut();
    held.controlled_player = Pointer::Null;
    held.passing_kicking_player = Pointer::To(player);
    held.pass_kick_timer = KICK_FRAMES;
    held.ball_can_be_controlled = 0;
    let them = frame.state.teams.info_mut(opponents);
    them.passing_to_player = 0;
    them.passing_kicking_player = Pointer::Null;
    Ok(())
}

/// Updates the 11 players of `team` for a frame (upstream `UpdatePlayers`).
///
/// # Errors
///
/// [`PlayersError`] when the match's state reaches what upstream reads through or past: a
/// team or player pointer that points nowhere, a table indexed past its end, a player in no
/// role; and the callees' errors.
pub fn update_players(
    state: &mut MatchState,
    (style, rules): (&dyn GameStyle, &MatchRules),
    tactics: Tactics<'_>,
    team: TeamSide,
) -> Result<(), PlayersError> {
    let prev_last_player = state.ball.last_player_played;
    let prev_last_team = state.ball.last_team_played;
    preamble(state, team)?;
    let players = match state.teams.info(team).sprites_table {
        Pointer::To(slot) => slot.players().ok_or(PlayersError::NoSprites)?,
        Pointer::Null | Pointer::Sentinel => return Err(PlayersError::NoSprites),
    };
    for (countdown, &player) in (0..PLAYERS).rev().zip(&players) {
        let mut frame = Frame {
            state: &mut *state,
            style,
            rules,
            tactics,
            team,
            player,
            table: &players,
            countdown,
        };
        update_player(&mut frame)?;
    }
    after_the_players(state, prev_last_player, prev_last_team);
    Ok(())
}

/// The team's timers, the ball's aftertouch, where the ball is, the next player of the round
/// robin.
fn preamble(state: &mut MatchState, team: TeamSide) -> Result<(), PlayersError> {
    let keepers = [
        Pointer::To(SpriteId::Goalie1),
        Pointer::To(SpriteId::Goalie2),
    ];
    if state.ball.last_keeper_played != Pointer::Null
        && !keepers.contains(&state.ball.last_player_played)
    {
        state.ball.last_keeper_played = Pointer::Null;
    }
    let held = state.teams.info_mut(team);
    let comment = held.goalkeeper_saved_comment_timer;
    if comment > 0 {
        held.goalkeeper_saved_comment_timer = comment.wrapping_sub(1);
    } else if comment < 0 {
        held.goalkeeper_saved_comment_timer = comment.wrapping_add(1);
    }
    if held.pass_kick_timer != 0 {
        held.pass_kick_timer = held.pass_kick_timer.wrapping_sub(1);
        if held.pass_kick_timer == 0 {
            held.passing_kicking_player = Pointer::Null;
        }
    }
    if held.won_the_ball_timer != 0 {
        held.won_the_ball_timer = held.won_the_ball_timer.wrapping_sub(1);
    }
    if held.player_switch_timer != 0 {
        held.player_switch_timer = held.player_switch_timer.wrapping_sub(1);
    }
    apply_ball_after_touch(state, team)?;
    let ball = &state.sprites[SpriteId::Ball];
    let (x, y) = (ball.x.whole(), ball.y.whole());
    let book = &mut state.ball;
    book.ball_in_upper_penalty_area = 0;
    book.ball_in_lower_penalty_area = 0;
    book.ball_in_goalkeeper_area = 0;
    if BOX_X.contains(&x) && PITCH_Y.contains(&y) {
        let in_box = if y <= UPPER_BOX_END {
            book.ball_in_upper_penalty_area = 1;
            true
        } else if y >= LOWER_BOX_START {
            book.ball_in_lower_penalty_area = 1;
            true
        } else {
            false
        };
        if in_box
            && KEEPER_AREA_X.contains(&x)
            && (y <= UPPER_KEEPER_AREA_END || y >= LOWER_KEEPER_AREA_START)
        {
            book.ball_in_goalkeeper_area = 1;
        }
    }
    if state.in_play()
        && state.flow.goal_out != 0
        && state.ball.ball_in_upper_penalty_area == 0
        && state.ball.ball_in_lower_penalty_area == 0
    {
        state.flow.goal_out = 0;
    }
    let held = state.teams.info_mut(team);
    held.update_player_index = held.update_player_index.wrapping_add(1);
    if held.update_player_index >= PLAYERS {
        held.update_player_index = 0;
    }
    Ok(())
}

/// One player's update: his state's or his role's section, then the jumps between sections
/// until he is finalized or left.
fn update_player(frame: &mut Frame<'_>) -> Result<(), PlayersError> {
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.player_direction = sprite.direction;
    sprite.is_moving = if (sprite.delta_x.raw() | sprite.delta_y.raw()) != 0 {
        -1
    } else {
        0
    };
    let mut label = first_label(frame)?;
    loop {
        label = match label {
            Label::ThisIsControlledPlayer => this_is_controlled_player(frame)?,
            Label::NotControlledPlayer => idle::not_controlled_player(frame)?,
            Label::Goalkeeper => keeper::goalkeeper(frame)?,
            Label::ItsControlledPlayer => controlled::its_controlled_player(frame)?,
            Label::ReceiverExpectPass => receiver::receiver_expect_pass(frame)?,
            Label::IdleCommonPath => idle::idle_player_common_path(frame)?,
            Label::SnapDest => {
                finish::snap_dest(frame);
                Label::Finalize
            }
            Label::Finalize => {
                finish::finalize(frame)?;
                return Ok(());
            }
            Label::NextPlayer => return Ok(()),
        };
    }
}

/// The player's first section: tackled, rolling injured, one the update watches (the
/// controlled player, the goalkeeper, the receiver, one in a state of his own), or the others.
fn first_label(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let code = frame.state.sprites[frame.player].player_state;
    match PlayerState::try_from(code).ok() {
        Some(PlayerState::Tackled) => return moves::tackled(frame),
        Some(PlayerState::RollingInjured) => return moves::rolling_injured(frame),
        Some(
            PlayerState::Normal
            | PlayerState::Tackling
            | PlayerState::GoalieCatchingBall
            | PlayerState::ThrowIn
            | PlayerState::GoalieDivingHigh
            | PlayerState::GoalieDivingLow
            | PlayerState::StaticHeading
            | PlayerState::JumpHeading
            | PlayerState::Down
            | PlayerState::GoalieClaimed
            | PlayerState::Booked
            | PlayerState::Sad
            | PlayerState::Happy,
        )
        | None => {}
    }
    let held = frame.info();
    let watched = frame.is(held.controlled_player)
        || frame.is_keeper()
        || frame.is(held.pass_to_player)
        || code != u8::from(PlayerState::Normal);
    Ok(if watched {
        Label::ThisIsControlledPlayer
    } else {
        Label::NotControlledPlayer
    })
}

/// The ball's distance and height classified for the team, then the player's state's section
/// or his role's (upstream `this_is_controlled_player`).
fn this_is_controlled_player(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let distance = frame.state.sprites[frame.player].ball_distance;
    let height = frame.state.sprites[SpriteId::Ball].z.whole();
    let held = frame.info_mut();
    held.prev_pl_very_close_to_ball = held.pl_very_close_to_ball;
    held.pl_very_close_to_ball = 0;
    held.pl_close_to_ball = 0;
    held.pl_not_far_from_ball = 0;
    if distance <= VERY_CLOSE {
        held.pl_very_close_to_ball = 1;
    } else if distance <= CLOSE {
        held.pl_close_to_ball = 1;
    } else if distance <= NOT_FAR {
        held.pl_not_far_from_ball = 1;
    }
    held.ball_less_equal4 = 0;
    held.ball4_to8 = 0;
    held.ball8_to12 = 0;
    held.ball12_to17 = 0;
    held.ball_above17 = 0;
    if height > ABOVE_17 {
        held.ball_above17 = 1;
    } else if height > ABOVE_12 {
        held.ball12_to17 = 1;
    } else if height > ABOVE_8 {
        held.ball8_to12 = 1;
    } else if height > ABOVE_4 {
        held.ball4_to8 = 1;
    } else {
        held.ball_less_equal4 = 1;
    }
    let code = frame.state.sprites[frame.player].player_state;
    match PlayerState::try_from(code).ok() {
        Some(PlayerState::Tackling) => return moves::tackling(frame),
        Some(PlayerState::JumpHeading) => return moves::jump_heading(frame),
        Some(PlayerState::StaticHeading) => return moves::static_heading(frame),
        Some(PlayerState::ThrowIn) => return throw_in::throw_in(frame),
        Some(PlayerState::GoalieDivingHigh | PlayerState::GoalieDivingLow) => {
            return waiting::goalie_diving(frame);
        }
        Some(PlayerState::GoalieCatchingBall) => return waiting::goalie_catching_ball(frame),
        Some(PlayerState::Down) => return waiting::down(frame),
        Some(PlayerState::Booked) => return waiting::booked(frame),
        Some(PlayerState::Sad | PlayerState::Happy) => return waiting::sad_or_happy(frame),
        Some(PlayerState::GoalieClaimed) => return waiting::goalie_claimed(frame),
        Some(PlayerState::Normal | PlayerState::Tackled | PlayerState::RollingInjured) | None => {}
    }
    let held = frame.info();
    if frame.is_keeper() {
        Ok(Label::Goalkeeper)
    } else if frame.is(held.controlled_player) {
        Ok(Label::ItsControlledPlayer)
    } else if frame.is(held.pass_to_player) {
        Ok(Label::ReceiverExpectPass)
    } else {
        Err(PlayersError::NoRole)
    }
}

/// After the players, in play or while a goalkeeper holds the ball: a goalkeeper who has just
/// taken the ball from another player keeps who that was, and his team, and nobody's ball
/// starts.
fn after_the_players(
    state: &mut MatchState,
    prev_last_player: Pointer<SpriteId>,
    prev_last_team: Pointer<TeamSide>,
) {
    if !state.in_play() && state.game_state() != Some(GameState::KeeperHoldsBall) {
        return;
    }
    let last = state.ball.last_player_played;
    let keeper_now = [SpriteId::Goalie1, SpriteId::Goalie2]
        .into_iter()
        .any(|keeper| last == Pointer::To(keeper));
    if keeper_now && prev_last_player != last {
        state.ball.last_player_before_goalkeeper = prev_last_player;
        state.ball.last_team_scored = prev_last_team;
        state.flow.nobodys_ball_timer = NOBODYS_BALL_FRAMES;
    }
}

/// The frames the controls stay with him after he takes the ball.
pub(crate) const SWITCH_FRAMES: i16 = 25;

/// The tick's bits of a skill's chance, and their shift.
pub(crate) const SKILL_TICK_BITS: u16 = 0xF0;

/// See [`SKILL_TICK_BITS`].
pub(crate) const SKILL_TICK_SHIFT: u32 = 4;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_positioning::tests::tactics_of;
    use crate::portable::SpritesTableSlot;
    use crate::records::Sprite;
    use crate::sprites::TEAM_PLAYERS;
    use openswos_math::Fixed;

    /// A match of two teams with their tables and opponents.
    fn the_game() -> MatchState {
        let mut state = MatchState::default();
        for (held, (slot, other)) in [
            &mut state.teams.top_team_data,
            &mut state.teams.bottom_team_data,
        ]
        .into_iter()
        .zip([(0, TeamSide::Bottom), (TEAM_PLAYERS, TeamSide::Top)])
        {
            held.sprites_table = Pointer::To(SpritesTableSlot(slot));
            held.opponents_team = Pointer::To(other);
        }
        state
    }

    #[test]
    fn the_ball_s_place_is_classified() {
        let mut state = the_game();
        for ((x, y), (upper, lower, area)) in [
            ((300, 150), (1, 0, 1)),
            ((300, 216), (1, 0, 0)),
            ((300, 217), (0, 0, 0)),
            ((300, 682), (0, 1, 0)),
            ((398, 740), (0, 1, 1)),
            ((399, 740), (0, 1, 0)),
            ((192, 150), (0, 0, 0)),
            ((300, 128), (0, 0, 0)),
            ((478, 150), (1, 0, 0)),
            ((479, 150), (0, 0, 0)),
            ((193, 769), (0, 1, 0)),
            ((300, 770), (0, 0, 0)),
            ((273, 158), (1, 0, 1)),
            ((272, 158), (1, 0, 0)),
            ((300, 159), (1, 0, 0)),
            ((300, 739), (0, 1, 0)),
        ] {
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.x = Fixed::from_parts(x, 0);
            ball.y = Fixed::from_parts(y, 0);
            preamble(&mut state, TeamSide::Top).expect("a team");
            let book = &state.ball;
            assert_eq!(
                (
                    book.ball_in_upper_penalty_area,
                    book.ball_in_lower_penalty_area,
                    book.ball_in_goalkeeper_area
                ),
                (upper, lower, area),
                "{x}, {y}"
            );
        }
    }

    #[test]
    fn the_timers_count_to_0() {
        let mut state = the_game();
        let held = &mut state.teams.top_team_data;
        held.goalkeeper_saved_comment_timer = -2;
        held.pass_kick_timer = 1;
        held.passing_kicking_player = Pointer::To(SpriteId::Team1Player2);
        held.won_the_ball_timer = 3;
        held.update_player_index = 10;
        preamble(&mut state, TeamSide::Top).expect("a team");
        let held = &state.teams.top_team_data;
        assert_eq!(held.goalkeeper_saved_comment_timer, -1);
        assert_eq!(held.pass_kick_timer, 0);
        assert_eq!(held.passing_kicking_player, Pointer::Null);
        assert_eq!(held.won_the_ball_timer, 2);
        assert_eq!(held.update_player_index, 0);
    }

    #[test]
    fn a_keeper_who_took_the_ball_keeps_who_had_it() {
        let mut state = the_game();
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.ball.last_player_played = Pointer::To(SpriteId::Goalie2);
        after_the_players(
            &mut state,
            Pointer::To(SpriteId::Team1Player2),
            Pointer::To(TeamSide::Top),
        );
        assert_eq!(
            state.ball.last_player_before_goalkeeper,
            Pointer::To(SpriteId::Team1Player2)
        );
        assert_eq!(state.ball.last_team_scored, Pointer::To(TeamSide::Top));
        assert_eq!(state.flow.nobodys_ball_timer, NOBODYS_BALL_FRAMES);
    }

    #[test]
    fn a_player_in_no_role_is_refused() {
        let mut state = the_game();
        let player = SpriteId::Team1Player2;
        state.sprites[player] = Sprite {
            player_ordinal: 2,
            ..Sprite::default()
        };
        let rules = MatchRules::default();
        let tactics = tactics_of(|_, _| 0);
        let table = [player];
        let mut frame = Frame {
            state: &mut state,
            style: &openswos_game_style::Amiga50Hz,
            rules: &rules,
            tactics: &tactics,
            team: TeamSide::Top,
            player,
            table: &table,
            countdown: 0,
        };
        assert_eq!(
            this_is_controlled_player(&mut frame),
            Err(PlayersError::NoRole)
        );
    }
}
