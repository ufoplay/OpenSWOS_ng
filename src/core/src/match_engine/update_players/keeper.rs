//! The goalkeeper (upstream `UpdatePlayers`' goalkeeper section, `player_goalkeeper` to
//! `clear_keeper_hold_flags_then_return`): free in a shoot-out once the kick is taken; as a
//! player while he plays the ball; in his half with the ball in his box, to where it lands, to
//! the ball, between it and his goal or to where he meets it; at a shot his dive (the finisher
//! beating him by his skill against the keeper's, a penalty's guess), else his chase; his catch
//! and his claim, or the ball his to play.

use super::super::ball_physics::{
    calculate_ball_next_ground, player_record, update_ball_variables,
    update_ball_with_controlling_goalkeeper,
};
use super::super::ball_possession::update_player_shot_chance_table;
use super::super::game_types::PlayerState;
use super::super::goalkeeper::{
    goalkeeper_claimed_the_ball, goalkeeper_jumping, should_goalkeeper_dive,
};
use super::super::portable::{Pointer, TeamSide};
use super::super::sprites::SpriteId;
use super::super::tackle_foul::goalkeeper_caught_the_ball;
use super::{Frame, Label, PlayersError, in_play, info, info_mut, played_by};

/// His speed in a match, stopped or in play (upstream `_kGoalkeeperSpeedWhenGameStopped`,
/// `_kGoalkeeperGameSpeed`: both 1024).
const GAME_SPEED: i16 = 0x400;

/// His speed to where the ball lands (`_kGoalkeeperMoveToBallSpeed`).
const MOVE_TO_BALL_SPEED: i16 = 0x400;

/// His burst at his own team's loose ball (`_kGoalkeeperBurstSpeed`'s first word).
const BURST_SPEED: i16 = 512;

/// The ball's speed above which a shot from far is his dive's (`_kShotAtGoalMinumumSpeed`).
const SHOT_MINIMUM_SPEED: i16 = 0x200;

/// The pitch's middle: x across, y along.
const MIDDLE: (i16, i16) = (336, 449);

/// The goal lines' y, the upper and the lower.
const GOAL_LINES: (i16, i16) = (129, 769);

/// The ball's next landing's x within which it is his box's, and each box's y.
const BOX_X: std::ops::RangeInclusive<i16> = 193..=478;

/// See [`BOX_X`]: the upper box.
const UPPER_BOX_Y: std::ops::RangeInclusive<i16> = 137..=216;

/// See [`BOX_X`]: the lower box.
const LOWER_BOX_Y: std::ops::RangeInclusive<i16> = 682..=761;

/// The shot's line's x within which it is at his goal (`_strikeDestX`).
const AT_GOAL: std::ops::RangeInclusive<i16> = 295..=376;

/// The ball distances (squared) within which he goes for the ball, he steps between it and his
/// goal, he goes for a loose ball, a shot is close, he catches, he takes it.
const NEAR: u32 = 512;

/// See [`NEAR`].
const MIDRANGE: u32 = 2048;

/// See [`NEAR`].
const LOOSE: u32 = 5000;

/// See [`NEAR`].
const CLOSE_SHOT: u32 = 128;

/// See [`NEAR`].
const CATCH_REACH: u32 = 2116;

/// See [`NEAR`].
const TAKE_REACH: u32 = 72;

/// The ball's height above which he leaves it, a shot or where he meets it.
const TOO_HIGH: i16 = 16;

/// The ball's height above which a loose ball is no longer low.
const LOOSE_HIGH: i16 = 12;

/// A loose ball's highest vertical speed (16.16).
const LOOSE_RISE: i32 = 0x8000;

/// The ball's catching height, where it meets him (`_ballDefensiveZ`), above which he catches.
const CATCH_LOW: i16 = 12;

/// How far from him, each way, he catches the ball where it meets him.
const CATCH_SLACK: i16 = 12;

/// The opponents' pass or kick timer from which a loose ball is still their shot.
const SHOT_TIMER: i16 = 22;

/// The offset of the finisher's skill less the keeper's into the goal chances.
const SKILL_OFFSET: i16 = 7;

/// A shot's chance to beat him in 16, by the finisher's skill less his from -7 (upstream
/// src/swos_data_bulk_imports.c `_goalScoredChances`).
const GOAL_CHANCES: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0];

/// The tick's shift to a shot's chance, and its bits.
const GOAL_TICK_SHIFT: u32 = 1;

/// See [`GOAL_TICK_SHIFT`].
const GOAL_TICK_BITS: u16 = 0xF;

/// The saved comment's timer, beaten and saved.
const BEATEN: i16 = -5;

/// See [`BEATEN`].
const SAVED: i16 = 5;

/// A beaten keeper's dive's speed variant.
const BEATEN_VARIANT: i16 = 2;

/// The ball's speed a beaten keeper's dive caps.
const BEATEN_BALL_SPEED: i16 = 1536;

/// The spin timer off.
const SPIN_OFF: i16 = -1;

/// A dive's directions: right, left.
const DIVE_RIGHT: i16 = 2;

/// See [`DIVE_RIGHT`].
const DIVE_LEFT: i16 = 6;

/// A penalty's guess: the tick's bits that keep a dive to the ball's side, right and left.
const GUESS_RIGHT: u16 = 6;

/// See [`GUESS_RIGHT`].
const GUESS_LEFT: u16 = 0xC;

/// The tick's bits of a skill's chance, and their shift.
const SKILL_TICK_BITS: u16 = 0xF0;

/// See [`SKILL_TICK_BITS`].
const SKILL_TICK_SHIFT: u32 = 4;

/// The frame count's bits that keep him where he is (`& 0xE`).
const STAY_FRAMES: u16 = 0xE;

/// The frames the controls stay with him after he takes the ball.
const SWITCH_FRAMES: i16 = 25;

/// The shot-chance table's words: his step's speed, his run's, his catch's chance.
const STEP_SPEED_WORD: usize = 3;

/// See [`STEP_SPEED_WORD`].
const RUN_SPEED_WORD: usize = 4;

/// See [`STEP_SPEED_WORD`].
const CATCH_WORD: usize = 29;

/// Where the goalkeeper's section goes next (its labels).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keeper {
    /// The ball's next landing in his box (`ball_in_lower_goalkeeper_area`).
    LandingInBox,
    /// The ball not landing in his box (`ball_standing_in_goalkeeper_area`).
    NotLanding,
    /// The ball near him (`shot_on_goal_or_close`).
    Close,
    /// Between the ball and his goal (`goalkeeper_dont_throw`).
    DontThrow,
    /// To where he meets the ball (`evaluate_catchability_and_nearest_owner`).
    Meet,
    /// A shot at his goal (`goal_attempt`).
    GoalAttempt,
    /// A shot from far or with someone on the ball (`far_or_unfavorable_shot_branch`).
    FarShot,
    /// His dive or not (`shot_at_goal`).
    ShotAtGoal,
    /// Whether he dives (`goalie_save_attempt_entry`).
    SaveAttempt,
    /// His burst to the ball (`save_attempted_set_burst_speed`).
    Burst,
    /// His run to the ball (`save_not_attempted_set_run_speed`).
    Run,
    /// To the ball (`mark_opponent_and_chase`).
    Chase,
    /// His catch (`goalie_can_catch_checks`).
    CanCatch,
    /// The ball taken or claimed (`cannot_catch_exit`).
    Take,
    /// His destination kept between the goal lines (`clamp_keeper_y_min`).
    Clamp,
    /// Out of play to the others' place; in play now and then to his (`return_last_player_block`).
    Stay,
    /// The ball out of his box (`clear_keeper_hold_flags_then_return`).
    OutOfBox,
}

/// A step of the section: to its next label, or out of it.
enum Step {
    /// To its label.
    To(Keeper),
    /// Out to the update's.
    Out(Label),
}

impl From<Keeper> for Step {
    fn from(keeper: Keeper) -> Self {
        Self::To(keeper)
    }
}

impl From<Label> for Step {
    fn from(label: Label) -> Self {
        Self::Out(label)
    }
}

/// The goalkeeper's section (upstream `player_goalkeeper`).
pub(super) fn goalkeeper(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let mut step = start(frame)?;
    loop {
        let keeper = match step {
            Step::To(keeper) => keeper,
            Step::Out(label) => return Ok(label),
        };
        step = match keeper {
            Keeper::LandingInBox => landing_in_box(frame),
            Keeper::NotLanding => Ok(not_landing(frame)),
            Keeper::Close => Ok(close(frame)),
            Keeper::DontThrow => dont_throw(frame),
            Keeper::Meet => meet(frame),
            Keeper::GoalAttempt => goal_attempt(frame),
            Keeper::FarShot => far_shot(frame),
            Keeper::ShotAtGoal => shot_at_goal(frame),
            Keeper::SaveAttempt => save_attempt(frame),
            Keeper::Burst => {
                frame.state.sprites[frame.player].speed = BURST_SPEED;
                Ok(chase_landing(frame))
            }
            Keeper::Run => {
                frame.state.sprites[frame.player].speed = frame.skill_word(RUN_SPEED_WORD)?;
                Ok(chase_landing(frame))
            }
            Keeper::Chase => chase(frame),
            Keeper::CanCatch => can_catch(frame),
            Keeper::Take => take(frame),
            Keeper::Clamp => Ok(clamp(frame)),
            Keeper::Stay => Ok(stay(frame)),
            Keeper::OutOfBox => Ok(out_of_box(frame)),
        }?;
    }
}

/// Whether the ball was last played by his own team, nobody having had it (upstream `team ==
/// _lastTeamPlayed && !_playerHadBall`).
fn own_loose_ball(frame: &Frame<'_>) -> bool {
    frame.state.ball.last_team_played == Pointer::To(frame.team)
        && frame.state.ball.player_had_ball == 0
}

/// Whether the tick misses his catch's chance.
fn misses_catch(frame: &Frame<'_>) -> Result<bool, PlayersError> {
    let tick = (frame.state.clock.current_game_tick & SKILL_TICK_BITS) >> SKILL_TICK_SHIFT;
    Ok(tick >= frame.skill_word(CATCH_WORD)?.cast_unsigned())
}

/// The player's ball distance, unsigned.
fn distance(frame: &Frame<'_>) -> u32 {
    frame.state.sprites[frame.player]
        .ball_distance
        .cast_unsigned()
}

/// Whether the ball is above 17.
fn high(frame: &Frame<'_>) -> bool {
    frame.info().ball_above17 != 0
}

/// The ball's whole place.
fn ball_place(frame: &Frame<'_>) -> (i16, i16) {
    let ball = &frame.state.sprites[SpriteId::Ball];
    (ball.x.whole(), ball.y.whole())
}

/// The keeper's whole place.
fn keeper_place(frame: &Frame<'_>) -> (i16, i16) {
    let keeper = &frame.state.sprites[frame.player];
    (keeper.x.whole(), keeper.y.whole())
}

/// Sends him to `(x, y)`.
fn to(frame: &mut Frame<'_>, (x, y): (i16, i16)) {
    let keeper = &mut frame.state.sprites[frame.player];
    keeper.dest_x = x;
    keeper.dest_y = y;
}

/// Free in a shoot-out once the kick is taken; his shot chance; as a player while his team
/// plays him; in his own half, the ball in his box, by where it lands.
fn start(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    let penalties = &frame.state.penalties;
    if penalties.playing_penalties != 0
        && penalties.penalties_timer.cast_signed() > frame.style.timers().penalties_keeper_free
    {
        return Ok(Label::Finalize.into());
    }
    update_player_shot_chance_table(frame.state, frame.player, frame.team)?;
    frame.state.ball.ball_next_ground_x = u16::MAX;
    let controlled = frame.is(frame.info().controlled_player);
    let held = frame.info_mut();
    if held.goalkeeper_playing != 0 {
        held.goalie_playing_or_out = 1;
        held.ball_out_of_play_or_keeper = 0;
        if controlled {
            return Ok(Label::ItsControlledPlayer.into());
        }
        held.goalkeeper_playing = 0;
    }
    let playing = in_play(frame.state);
    let held = frame.info_mut();
    let out = if playing { 0 } else { -1 };
    held.goalie_playing_or_out = out;
    held.ball_out_of_play_or_keeper = out;
    // Faithful to the original: his speed stopped and his speed in play are the same.
    frame.state.sprites[frame.player].speed = GAME_SPEED;
    let lower_half = frame.state.sprites[frame.player].y.whole() > MIDDLE.1;
    let away = match frame.team {
        TeamSide::Top => lower_half,
        TeamSide::Bottom => !lower_half,
    };
    if away {
        return Ok(Keeper::Stay.into());
    }
    let held = frame.info();
    if frame.is(held.controlled_player) {
        return Ok(Label::ItsControlledPlayer.into());
    }
    if frame.is(held.pass_to_player) {
        return Ok(Label::ReceiverExpectPass.into());
    }
    if !playing {
        return Ok(Label::NotControlledPlayer.into());
    }
    let book = &frame.state.ball;
    let in_box = match frame.team {
        TeamSide::Bottom => book.ball_in_lower_penalty_area != 0,
        TeamSide::Top => book.ball_in_upper_penalty_area != 0,
    };
    if !in_box {
        return Ok(Keeper::OutOfBox.into());
    }
    if frame.is(book.last_player_played) {
        return Ok(Keeper::Stay.into());
    }
    update_ball_variables(frame.state, frame.style, frame.player, frame.team);
    calculate_ball_next_ground(frame.state, frame.style);
    if frame.state.ball.ball_in_goalkeeper_area == 0 && misses_catch(frame)? {
        return Ok(Keeper::NotLanding.into());
    }
    Ok(Keeper::LandingInBox.into())
}

/// The ball landing in his box and nearer him than a quarter of its way: he goes there.
fn landing_in_box(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    let book = &frame.state.ball;
    let (x, y) = (
        book.ball_next_ground_x.cast_signed(),
        book.ball_next_yground_y.cast_signed(),
    );
    let box_y = match frame.team {
        TeamSide::Bottom => LOWER_BOX_Y,
        TeamSide::Top => UPPER_BOX_Y,
    };
    if x < 0 || !box_y.contains(&y) || !BOX_X.contains(&x) {
        return Ok(Keeper::NotLanding.into());
    }
    let squared = |(from_x, from_y): (i16, i16)| {
        let (dx, dy) = (
            i32::from(x) - i32::from(from_x),
            i32::from(y) - i32::from(from_y),
        );
        dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
    };
    let to_keeper = squared(keeper_place(frame));
    let to_ball = squared(ball_place(frame));
    if to_keeper.wrapping_shl(2) > to_ball {
        return Ok(Keeper::NotLanding.into());
    }
    to(frame, (x, y));
    frame.state.sprites[frame.player].speed = MOVE_TO_BALL_SPEED;
    Ok(Keeper::CanCatch.into())
}

/// The ball not landing in his box: in play, by the shot's line.
fn not_landing(frame: &Frame<'_>) -> Step {
    if !in_play(frame.state) {
        return Keeper::Stay.into();
    }
    if AT_GOAL.contains(&frame.state.flow.strike_dest_x.cast_signed()) {
        Keeper::GoalAttempt.into()
    } else {
        Keeper::Close.into()
    }
}

/// The ball near him and not high: he goes to it.
fn close(frame: &mut Frame<'_>) -> Step {
    if distance(frame) >= NEAR || high(frame) {
        return Keeper::DontThrow.into();
    }
    to(frame, ball_place(frame));
    Keeper::CanCatch.into()
}

/// Between the ball and his goal: under it in his area, else halfway to the middle while it
/// comes towards the goal it is nearer; halfway to its goal line.
fn dont_throw(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    if high(frame) {
        return Ok(Keeper::Meet.into());
    }
    let (x, y) = ball_place(frame);
    let x = if frame.state.ball.ball_in_goalkeeper_area != 0 {
        x
    } else {
        let dy = frame.state.sprites[SpriteId::Ball].delta_y.raw();
        let leaving = if y >= MIDDLE.1 { dy <= 0 } else { dy >= 0 };
        if leaving {
            return Ok(Keeper::Meet.into());
        }
        halfway_to_middle(x)
    };
    frame.state.sprites[frame.player].dest_x = x;
    toward_goal_line(frame)?;
    Ok(Keeper::CanCatch.into())
}

/// The ball's x halfway towards the pitch's middle.
const fn halfway_to_middle(x: i16) -> i16 {
    (x.wrapping_sub(MIDDLE.0) >> 1).wrapping_add(MIDDLE.0)
}

/// His y halfway between the ball and the goal line it is nearer, at his step's speed.
fn toward_goal_line(frame: &mut Frame<'_>) -> Result<(), PlayersError> {
    let speed = frame.skill_word(STEP_SPEED_WORD)?;
    let (_, y) = ball_place(frame);
    let dest = if y >= MIDDLE.1 {
        (GOAL_LINES.1.wrapping_sub(y) >> 1).wrapping_add(y)
    } else {
        (y.wrapping_sub(GOAL_LINES.0) >> 1).wrapping_add(GOAL_LINES.0)
    };
    let keeper = &mut frame.state.sprites[frame.player];
    keeper.dest_y = dest;
    keeper.speed = speed;
    Ok(())
}

/// The ball low and its meeting point known, no nearer the ball than him of the controlled
/// players and the receivers: he goes to where he meets it.
fn meet(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    let book = &frame.state.ball;
    if frame.state.sprites[SpriteId::Ball].z.whole() > TOO_HIGH
        || book.ball_defensive_x.cast_signed() < 0
    {
        return Ok(Keeper::Stay.into());
    }
    let mine = frame.state.sprites[frame.player].ball_distance;
    let held = frame.info();
    for rival in [held.controlled_player, held.pass_to_player] {
        if nearer(frame, rival, mine)? {
            return Ok(Keeper::Stay.into());
        }
    }
    let them = info(frame.state, frame.opponents()?);
    for rival in [them.controlled_player, them.pass_to_player] {
        if nearer(frame, rival, mine)? {
            return Ok(Keeper::Stay.into());
        }
    }
    let book = &frame.state.ball;
    let place = (
        book.ball_defensive_x.cast_signed(),
        book.ball_defensive_y.cast_signed(),
    );
    to(frame, place);
    Ok(Keeper::CanCatch.into())
}

/// Whether `rival` is nearer the ball than `mine`.
fn nearer(frame: &Frame<'_>, rival: Pointer<SpriteId>, mine: i32) -> Result<bool, PlayersError> {
    match rival {
        Pointer::Null => Ok(false),
        Pointer::Sentinel => Err(PlayersError::SentinelPlayer),
        Pointer::To(rival) => Ok(mine > frame.state.sprites[rival].ball_distance),
    }
}

/// A shot at his goal: his own team's loose ball a burst; near and not high he goes for the
/// ball; at midrange between it and his goal; farther, by who has it and how fast it goes.
fn goal_attempt(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    if own_loose_ball(frame) {
        return Ok(Keeper::Burst.into());
    }
    if distance(frame) < NEAR && !high(frame) {
        to(frame, ball_place(frame));
        return Ok(Keeper::ShotAtGoal.into());
    }
    if distance(frame) > MIDRANGE || high(frame) {
        return Ok(Keeper::FarShot.into());
    }
    let (x, _) = ball_place(frame);
    frame.state.sprites[frame.player].dest_x = halfway_to_middle(x);
    toward_goal_line(frame)?;
    Ok(Keeper::ShotAtGoal.into())
}

/// A shot from far: with someone on the ball he goes for it; his own team's loose ball a
/// burst; a fast one his dive; a slow, low, loose one near him he goes for, else he runs to
/// where it is low.
fn far_shot(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    let them = info(frame.state, frame.opponents()?);
    let held = frame.info();
    if them.player_has_ball != 0 || held.player_has_ball != 0 || held.pl_very_close_to_ball != 0 {
        return Ok(Keeper::Chase.into());
    }
    if own_loose_ball(frame) {
        return Ok(Keeper::Burst.into());
    }
    let ball = &frame.state.sprites[SpriteId::Ball];
    if SHOT_MINIMUM_SPEED < ball.speed {
        return Ok(Keeper::ShotAtGoal.into());
    }
    let loose = distance(frame) <= LOOSE
        && ball.z.whole() <= LOOSE_HIGH
        && ball.delta_z.raw() <= LOOSE_RISE
        && ball.delta_z.raw() >= frame.style.goalkeeping().loose_ball_min_delta_z;
    Ok(if loose { Keeper::Chase } else { Keeper::Run }.into())
}

/// A shot: too high to dive; close, low and fired by an opponent on the ball or his shot, the
/// finisher's chance against his skill, beaten diving where the ball is past him; else his
/// dive or not.
fn shot_at_goal(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    if frame.state.sprites[SpriteId::Ball].z.whole() > TOO_HIGH {
        return Ok(Keeper::Run.into());
    }
    if frame.info().goalkeeper_saved_comment_timer > 0
        || distance(frame) > CLOSE_SHOT
        || high(frame)
    {
        return Ok(Keeper::SaveAttempt.into());
    }
    let opponents = frame.opponents()?;
    let them = info(frame.state, opponents);
    if them.fire_pressed == 0 || (them.player_has_ball == 0 && them.pass_kick_timer < SHOT_TIMER) {
        return Ok(Keeper::SaveAttempt.into());
    }
    let finishing = match them.last_heading_tackling_player {
        Pointer::Null => 0,
        Pointer::Sentinel => return Err(PlayersError::SentinelPlayer),
        // Faithful to the original: the finisher's skill is that of his place in the keeper's
        // team.
        Pointer::To(finisher) => i16::from(skills(frame, finisher)?.0),
    };
    let skill = finishing.wrapping_sub(i16::from(skills(frame, frame.player)?.1));
    let index = skill.wrapping_add(SKILL_OFFSET);
    let chance = usize::try_from(index)
        .ok()
        .and_then(|index| GOAL_CHANCES.get(index))
        .copied()
        .ok_or(PlayersError::PastTable(i32::from(index)))?;
    let tick = (frame.state.clock.current_game_tick >> GOAL_TICK_SHIFT) & GOAL_TICK_BITS;
    if tick >= u16::from(chance) {
        frame.info_mut().goalkeeper_saved_comment_timer = SAVED;
        return Ok(Keeper::SaveAttempt.into());
    }
    frame.info_mut().goalkeeper_saved_comment_timer = BEATEN;
    let (ball_x, _) = ball_place(frame);
    let dive = if ball_x < keeper_place(frame).0 {
        DIVE_LEFT
    } else {
        DIVE_RIGHT
    };
    frame.state.sprites[frame.player].direction = dive;
    info_mut(frame.state, opponents).spin_timer = SPIN_OFF;
    let ball = &mut frame.state.sprites[SpriteId::Ball];
    ball.speed = ball.speed.min(BEATEN_BALL_SPEED);
    dive_at(frame, (dive, BEATEN_VARIANT, dive))
}

/// The finishing and goalkeeping skills of `player`'s place in the team's record.
fn skills(frame: &Frame<'_>, player: SpriteId) -> Result<(i8, i8), PlayersError> {
    let (record, place) = player_record(frame.state, player, frame.team)?;
    let game = match record {
        TeamSide::Top => &frame.state.teams.top_team_in_game,
        TeamSide::Bottom => &frame.state.teams.bottom_team_in_game,
    };
    let player = &game.players[place];
    Ok((player.finishing, player.goalie_skill))
}

/// His dive `(dive, speed variant, destination)`, the pass's kick forgotten.
fn dive_at(frame: &mut Frame<'_>, jump: (i16, i16, i16)) -> Result<Step, PlayersError> {
    goalkeeper_jumping(frame.state, jump, frame.player, frame.team)?;
    let held = frame.info_mut();
    held.pass_kick_timer = 0;
    held.passing_kicking_player = Pointer::Null;
    Ok(Keeper::Clamp.into())
}

/// Whether he dives: if so to the side the ball meets him, a penalty's a guess by the tick.
fn save_attempt(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    let dives = should_goalkeeper_dive(
        frame.state,
        (frame.rules, frame.style),
        frame.player,
        frame.team,
    )?;
    if !dives {
        return Ok(Keeper::Run.into());
    }
    let tick = frame.state.clock.current_game_tick;
    let penalty = frame.state.penalties.playing_penalties != 0 || frame.state.bench.penalty != 0;
    let right = frame.state.ball.ball_defensive_x.cast_signed() >= keeper_place(frame).0;
    let (dive, variant) = match (right, penalty) {
        (true, true) if tick & GUESS_RIGHT == 0 => (DIVE_LEFT, 1),
        (false, true) if tick & GUESS_LEFT == 0 => (DIVE_RIGHT, 1),
        (true, _) => (DIVE_RIGHT, 0),
        (false, _) => (DIVE_LEFT, 0),
    };
    frame.state.sprites[frame.player].direction = dive;
    dive_at(frame, (dive, variant, dive))
}

/// To where the ball is not high, then his catch.
fn chase_landing(frame: &mut Frame<'_>) -> Step {
    let book = &frame.state.ball;
    let place = (
        book.ball_not_high_x.cast_signed(),
        book.ball_not_high_y.cast_signed(),
    );
    to(frame, place);
    Keeper::CanCatch.into()
}

/// To the ball, at his step's speed, unless it is high.
fn chase(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    if high(frame) {
        return Ok(Keeper::Run.into());
    }
    to(frame, ball_place(frame));
    frame.state.sprites[frame.player].speed = frame.skill_word(STEP_SPEED_WORD)?;
    Ok(Keeper::CanCatch.into())
}

/// His catch: not his own team's loose ball; in his area, or by his catch's chance; the ball
/// landing, meeting him at a catching height near him.
fn can_catch(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    if own_loose_ball(frame)
        || (frame.state.ball.ball_in_goalkeeper_area == 0 && misses_catch(frame)?)
    {
        return Ok(Keeper::Take.into());
    }
    let book = &frame.state.ball;
    let height = book.ball_defensive_z.cast_signed();
    let (x, y) = keeper_place(frame);
    let off_x = x.wrapping_sub(book.ball_defensive_x.cast_signed());
    let off_y = y.wrapping_sub(book.ball_defensive_y.cast_signed());
    let slack = -CATCH_SLACK..=CATCH_SLACK;
    let catches = book.ball_next_ground_x.cast_signed() >= 0
        && height <= frame.style.goalkeeping().catch_height
        && height > CATCH_LOW
        && distance(frame) <= CATCH_REACH
        && slack.contains(&off_x)
        && slack.contains(&off_y);
    if catches {
        goalkeeper_caught_the_ball(frame.state, frame.player, frame.team)?;
    }
    Ok(Keeper::Take.into())
}

/// The ball at his feet, not high (or he catching it): his own team's loose ball his to play,
/// an opponent's his to claim.
fn take(frame: &mut Frame<'_>) -> Result<Step, PlayersError> {
    let held = frame.info();
    let catching =
        frame.state.sprites[frame.player].player_state == u8::from(PlayerState::GoalieCatchingBall);
    if frame.is(frame.state.ball.last_player_played)
        || distance(frame) > TAKE_REACH
        || held.ball_above17 != 0
        || (!catching && held.ball12_to17 != 0)
    {
        return Ok(Keeper::Clamp.into());
    }
    to(frame, keeper_place(frame));
    let player = frame.player;
    if own_loose_ball(frame) {
        update_ball_with_controlling_goalkeeper(frame.state, player)?;
        let held = frame.info_mut();
        held.controlled_player = Pointer::To(player);
        held.pass_to_player = Pointer::Null;
        held.player_switch_timer = SWITCH_FRAMES;
        held.passing_ball = 0;
        held.passing_to_player = 0;
        to(frame, keeper_place(frame));
        played_by(frame.state, frame.team, player);
        frame.state.bench.penalty = 0;
        frame.state.ball.player_had_ball = 0;
        let held = frame.info_mut();
        held.pass_kick_timer = 0;
        held.passing_kicking_player = Pointer::Null;
        held.field_74 = 0;
        held.goalkeeper_playing = 1;
        held.goalie_playing_or_out = 1;
        held.ball_out_of_play_or_keeper = 1;
        return Ok(Label::Finalize.into());
    }
    frame.state.ball.last_keeper_played = frame.state.ball.last_player_played;
    played_by(frame.state, frame.team, player);
    frame.state.bench.penalty = 0;
    frame.state.ball.player_had_ball = 0;
    update_ball_with_controlling_goalkeeper(frame.state, player)?;
    goalkeeper_claimed_the_ball(frame.state, frame.style, player, frame.team)?;
    Ok(Keeper::Clamp.into())
}

/// His destination kept between the goal lines.
fn clamp(frame: &mut Frame<'_>) -> Step {
    let keeper = &mut frame.state.sprites[frame.player];
    keeper.dest_y = keeper.dest_y.clamp(GOAL_LINES.0, GOAL_LINES.1);
    Label::Finalize.into()
}

/// Out of play to the others' place; in play, now and then to his.
fn stay(frame: &Frame<'_>) -> Step {
    if !in_play(frame.state) {
        return Label::NotControlledPlayer.into();
    }
    if frame.state.clock.frame_count & STAY_FRAMES != 0 {
        return Keeper::Clamp.into();
    }
    Label::IdleCommonPath.into()
}

/// The ball out of his box: he no longer holds it, nor waits for a pass.
fn out_of_box(frame: &mut Frame<'_>) -> Step {
    let receiver = frame.is(frame.info().pass_to_player);
    let held = frame.info_mut();
    held.ball_out_of_play_or_keeper = 0;
    if receiver {
        held.pass_to_player = Pointer::Null;
        held.passing_ball = 0;
        held.passing_to_player = 0;
    }
    Keeper::Stay.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_engine::ids::AnimTable;
    use crate::match_engine::player_anim::set_player_animation_table;
    use crate::match_engine::state::MatchState;

    #[test]
    fn the_dives_are_the_jumps_directions() {
        let mut state = MatchState::default();
        for (keeper, number) in [(SpriteId::Goalie1, 1), (SpriteId::Goalie2, 2)] {
            for dive in [DIVE_LEFT, DIVE_RIGHT] {
                let sprite = &mut state.sprites[keeper];
                sprite.team_number = number;
                sprite.player_ordinal = 1;
                sprite.direction = dive;
                for table in [
                    AnimTable::LeftGoalieJumpingHigh,
                    AnimTable::LeftGoalieJumpingLow,
                    AnimTable::RightGoalieJumpingHigh,
                    AnimTable::RightGoalieJumpingLow,
                ] {
                    assert!(set_player_animation_table(&mut state, table, keeper).is_ok());
                }
            }
        }
    }

    #[test]
    fn halfway_is_towards_the_middle() {
        assert_eq!(halfway_to_middle(MIDDLE.0), MIDDLE.0);
        assert_eq!(halfway_to_middle(MIDDLE.0 + 2), MIDDLE.0 + 1);
        assert_eq!(halfway_to_middle(MIDDLE.0 - 3), MIDDLE.0 - 2);
    }
}
