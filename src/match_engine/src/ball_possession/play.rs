//! The ball's possession's play (upstream src/ball_possession.c): a pass (to a team-mate the
//! direction finds, the computer's botched now and then, or the restart's way), a kick (a
//! shot's skill), a contest for the ball between the two sides' men at it, a player's speed, a
//! team's shot-chance table. The contest log (`ContestLog_*`) writes nothing the match reads.

use openswos_common::BugFixes;
use openswos_hil_resource::TeamGame;
use openswos_math::{PERCENT, low_word, shift_left_16};

use super::super::ball_physics::{player_record, reset_both_team_spin_timers};
use super::super::game_types::{GameState, PlayerState};
use super::super::portable::{Pointer, ShotChance, TeamSide};
use super::super::random::rand;
use super::super::rules::MatchRules;
use super::super::sound::{DosEvent, dos_event, play_good_pass_sample, play_kick_sample};
use super::super::sprites::SpriteId;
use super::super::state::MatchState;
use super::{BallDestTable, PossessionError, ball_dest_table, closest_non_controlled_in_direction};
use crate::directions::{DOWN_THE_PITCH, EIGHTH, FULL_HALF_TURN};
use crate::sprites::GOALKEEPER_ORDINAL;

/// The pitch's width: a pass's destination is pushed out to it.
const PITCH_WIDTH: i16 = 672;

/// The pitch's height.
const PITCH_HEIGHT: i16 = 880;

/// The doublings of a pass's step before it must have left the pitch (16 bits).
const MOST_DOUBLINGS: u32 = u16::BITS + 1;

/// A pass's speed by the distance (squared) to its man: below 2500, 10000, 22500, 40000, 62500,
/// 90000, 122500, and beyond (`_kPassingSpeed*`).
const PASS_SPEEDS: [(u32, i16); 7] = [
    (2500, 1536),
    (10_000, 1664),
    (22_500, 1792),
    (40_000, 1877),
    (62_500, 1962),
    (90_000, 2048),
    (122_500, 2133),
];

/// See [`PASS_SPEEDS`]: beyond the last.
const LONGEST_PASS_SPEED: i16 = 2218;

/// What a passer's skill adds to a pass's speed (`_kBallSpeedPassingIncrease`).
const PASSING_SPEED: [i16; 8] = [0, 48, 96, 144, 192, 256, 320, 384];

/// A pass's speed released the restart's way (`_kFreePassReleasingBallSpeed`).
const FREE_PASS_SPEED: i16 = 1792;

/// The chance, of 16 ticks, that the computer's pass by a passer's skill is botched
/// (`_kAIFailedPassChance`).
const BOTCHED_PASS: [i16; 8] = [6, 4, 3, 2, 1, 0, 0, 0];

/// The tick's bits a botched pass is drawn from (`(tick & 0x1E) >> 1`).
const BOTCH_TICK_BITS: u16 = 0x1E;

/// The tick's bit that halves a botched pass's x, or its y (`btst #5`).
const BOTCH_AXIS_BIT: u32 = 5;

/// A botched pass's reach: its step times 32 (`<< 5`).
const BOTCH_SHIFT: u32 = 5;

/// A kick's speed (`_kBallKickingSpeed`).
const KICK_SPEED: i16 = 0x08A0;

/// A kick's lift (`_kBallKickingDeltaZ`).
const KICK_DELTA_Z: i32 = 0x1_4000;

/// What a shooter's skill adds to a long shot's speed (`_kBallSpeedKicking`).
const SHOOTING_SPEED: [i16; 8] = [-384, -270, -162, -54, 54, 162, 270, 384];

/// What his finishing adds to a close shot's (`_kBallSpeedFinishing`).
const FINISHING_SPEED: [i16; 8] = [-288, -160, -32, 96, 224, 352, 480, 608];

/// The ball's y from which the top team's kick towards the bottom goal is a shot.
const TOP_SHOT_Y: i16 = 556;

/// The ball's y up to which the bottom team's is.
const BOTTOM_SHOT_Y: i16 = 342;

/// See [`DOWN_THE_PITCH`].
const UP_THE_PITCH: [i16; 3] = [7, 0, 1];

/// The ball's x within which a shot may be a close one.
const SHOOTING_X: std::ops::RangeInclusive<i16> = 241..=431;

/// The ball's y between which a shot is a long one (from 204, below 694).
const LONG_SHOT_Y: std::ops::Range<i16> = 204..694;

/// The goalkeeper's sideways kicks, which keep his team's spin timer.
const SIDEWAYS: [i16; 2] = [2, 6];

/// The chance, of 32, that the side ahead in the contest wins it, by the difference of the two
/// men's average of tackling and ball control (`_plAvgTacklingBallControlDiffChance`).
const CONTEST_CHANCE: [u16; 8] = [16, 17, 18, 19, 20, 21, 22, 23];

/// A draw's bits the contest is rolled with (`& 0x1F`).
const CONTEST_DRAW: u16 = 0x1F;

/// How long the contest's winner keeps the ball from another (`wonTheBallTimer`).
const CONTEST_WON: i16 = 12;

/// How long a turn's loss of the ball keeps it from another.
const TURN_LOST: i16 = 8;

/// The ball's lift once a player has it, while rising (`-1`).
const BALL_HELD_DELTA_Z: i32 = -1;

/// How near (exclusive) a player facing up must be to the ball across for it to be nudged.
const NUDGE_REACH: i16 = 4;

/// The tick's bit that adds a ball control's speed (`btst #1,currentTick+1`).
const CONTROL_TICK_BIT: u16 = 0x02;

/// What a player's ball control adds to the ball's speed (`_kBallSpeedDeltaWhenControlled`).
const CONTROL_SPEED: [i16; 8] = [130, 116, 102, 88, 74, 60, 46, 32];

/// The turns of the ball's way from a player's full direction that speed it, half way round:
/// from 64 to 192 of 256.
const SPEEDING_TURN: std::ops::RangeInclusive<u8> = 64..=192;

/// The ball's speed a turned-round player gives it.
const TURNED_ROUND_SPEED: i16 = 256;

/// The turns a player with the ball takes before he loses it, by his ball control
/// (`_ballControlTurnThresholds`).
const TURN_THRESHOLDS: [i16; 8] = [4, 5, 6, 8, 11, 14, 17, 21];

/// A player's speed in play by his speed skill (`_kPlayerSpeedsGameInProgress`).
const SPEED_IN_PLAY: [i16; 8] = [928, 974, 1020, 1066, 1112, 1158, 1204, 1250];

/// Out of play (`_kPlayerSpeedsGameStopped`).
const SPEED_STOPPED: [i16; 8] = [1136, 1152, 1168, 1184, 1200, 1216, 1232, 1248];

/// What an injury's severity takes from a human's player's speed (`_kInjuriesSpeedHandicap`).
const INJURY_SPEED: [i16; 8] = [0, -96, -128, -160, -192, -224, -256, -288];

/// The injuries' byte's severity bits.
const SEVERITY_BITS: u8 = 0xE0;

/// The shift of a severity to its handicap's place (`>> 4`, then halved).
const SEVERITY_SHIFT: u32 = 5;

/// How far (of 256) a player's full direction may stray from the ball's to run at a pass's
/// speed, and within which his speed is the lower one.
const PASS_FACING: i8 = 7;

/// See [`PASS_FACING`].
const PASS_FACING_CLOSE: i8 = 5;

/// A player's speed running onto a pass, facing it closely, and less so.
const ONTO_PASS_SPEED: i16 = 256;

/// See [`ONTO_PASS_SPEED`].
const ONTO_PASS_WIDE_SPEED: i16 = 512;

/// The stoppage timer's step taken from a player's speed after a half (`* 32`).
const HALF_END_SLOWING: i16 = 32;

/// Its step of the speed's hundredths walking off (`* 4`, at most 100).
const WALK_OFF_SLOWING: i16 = 4;

/// See [`WALK_OFF_SLOWING`]: the hundredths' whole.
const HUNDRED: u16 = low_word(PERCENT);

/// A player's frame delay: `(1280 - speed) >> 7`, plus 6.
const DELAY_SPEED: i16 = 1280;

/// See [`DELAY_SPEED`].
const DELAY_SHIFT: u32 = 7;

/// See [`DELAY_SPEED`].
const DELAY_LEAST: i16 = 6;

/// The goalkeepers' skill tables (`& 7`).
const GOALIE_SKILLS: u8 = 7;

/// The team of `pointer`.
fn side(pointer: Pointer<TeamSide>) -> Result<TeamSide, PossessionError> {
    match pointer {
        Pointer::To(side) => Ok(side),
        Pointer::Null | Pointer::Sentinel => Err(PossessionError::NoTeam),
    }
}

/// The record of `player` of `team`.
fn record(
    state: &MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<&openswos_hil_resource::DosPlayerGame, PossessionError> {
    let (record, place) = player_record(state, player, team)
        .map_err(|_| PossessionError::NoPlace(state.sprites[player].player_ordinal))?;
    let game: &TeamGame = state.teams.in_game(record);
    Ok(&game.players[place])
}

/// The entry of `table` for skill `skill`.
fn by_skill<T: Copy>(table: &[T], skill: i8) -> Result<T, PossessionError> {
    usize::try_from(skill)
        .ok()
        .and_then(|skill| table.get(skill))
        .copied()
        .ok_or(PossessionError::PastTable(i32::from(skill)))
}

/// The entry of `table` for direction `direction`.
fn by_direction(table: BallDestTable, direction: i16) -> Result<(i16, i16), PossessionError> {
    usize::try_from(direction)
        .ok()
        .and_then(|direction| table.deltas().get(direction).copied())
        .ok_or(PossessionError::PastTable(i32::from(direction)))
}

/// Whether play is stopped for a throw-in.
fn throw_in(state: &MatchState) -> bool {
    !state.in_play()
        && matches!(
            state.game_state(),
            Some(
                GameState::ThrowInForwardRight
                    | GameState::ThrowInCenterRight
                    | GameState::ThrowInBackRight
                    | GameState::ThrowInForwardLeft
                    | GameState::ThrowInCenterLeft
                    | GameState::ThrowInBackLeft
            )
        )
}

/// A pass by `player` of `team` (upstream `DoPass`): to the team-mate his direction finds, the
/// ball sent past him to the pitch's edge (the computer's botched, by his passing and the tick,
/// short of him), its speed by the distance and his passing; to no one, the restart's way at a
/// free pass's speed. The spin timers off (a human's own on), a pass under way, its sample
/// (not at a throw-in).
///
/// # Errors
///
/// [`PossessionError`] when the team's table, his record or skill, or the direction is not
/// upstream's.
pub fn do_pass(
    state: &mut MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), PossessionError> {
    let direction = state.sprites[player].direction;
    let found = closest_non_controlled_in_direction(state, direction.cast_unsigned(), team)?;
    state.teams.info_mut(team).controlled_pl_direction = direction;
    let in_play = state.in_play();
    let to_team_mate = found.is_some();
    match found {
        None => {
            let (dx, dy) = by_direction(ball_dest_table(state), direction)?;
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.dest_x = ball.x.whole().wrapping_add(dx);
            ball.dest_y = ball.y.whole().wrapping_add(dy);
            ball.speed = FREE_PASS_SPEED;
        }
        Some(mate) => {
            let passing = record(state, player, team)?.passing;
            let botch_chance = by_skill(&BOTCHED_PASS, passing)?;
            let bonus = by_skill(&PASSING_SPEED, passing)?;
            let held = state.teams.info_mut(team);
            held.pass_to_player = Pointer::To(mate);
            held.passing_ball = 1;
            held.passing_to_player = 1;
            let tick = state.clock.current_game_tick;
            let botched = in_play
                && state.teams.info(team).player_number == 0
                && ((tick & BOTCH_TICK_BITS) >> 1).cast_signed() < botch_chance;
            let (mate_x, mate_y) = (state.sprites[mate].x.whole(), state.sprites[mate].y.whole());
            let ball = &state.sprites[SpriteId::Ball];
            let (ball_x, ball_y) = (ball.x.whole(), ball.y.whole());
            let (mut dx, mut dy) = (mate_x.wrapping_sub(ball_x), mate_y.wrapping_sub(ball_y));
            let dest = if botched {
                let halves_y = (tick >> BOTCH_AXIS_BIT) & 1 != 0;
                if halves_y {
                    dy >>= 1;
                } else {
                    dx >>= 1;
                }
                (
                    shift_left_16(dx, BOTCH_SHIFT).wrapping_add(ball_x),
                    shift_left_16(dy, BOTCH_SHIFT).wrapping_add(ball_y),
                )
            } else {
                if dx == 0 && dy == 0 {
                    dx = 1;
                }
                let mut doublings = 0;
                while (0..PITCH_WIDTH).contains(&ball_x.wrapping_add(dx))
                    && (0..PITCH_HEIGHT).contains(&ball_y.wrapping_add(dy))
                {
                    doublings += 1;
                    if doublings > MOST_DOUBLINGS {
                        return Err(PossessionError::PastTable(0));
                    }
                    dx = shift_left_16(dx, 1);
                    dy = shift_left_16(dy, 1);
                }
                (ball_x.wrapping_add(dx), ball_y.wrapping_add(dy))
            };
            let distance = state.sprites[mate].ball_distance.cast_unsigned();
            let speed = PASS_SPEEDS
                .iter()
                .find(|&&(below, _)| distance < below)
                .map_or(LONGEST_PASS_SPEED, |&(_, speed)| speed);
            let ball = &mut state.sprites[SpriteId::Ball];
            (ball.dest_x, ball.dest_y) = dest;
            ball.speed = speed.wrapping_add(bonus);
        }
    }
    reset_both_team_spin_timers(state);
    let held = state.teams.info_mut(team);
    if held.player_number != 0 {
        held.spin_timer = 0;
    }
    held.pass_in_progress = 1;
    if !throw_in(state) {
        dos_event(state, DosEvent::Kick, false);
        if to_team_mate {
            dos_event(state, DosEvent::Pass, false);
        }
        play_good_pass_sample(state);
    }
    Ok(())
}

/// A kick by `player` of `team` (upstream `PlayerKickingBall`): the restart's way by his
/// direction at a kick's speed and lift, the spin timers off; at a throw-in, nothing more. A
/// shot (the ball in the half he attacks, kicked at its goal) is sped by his finishing near the
/// goal, by his shooting from farther; his team's spin timer on (not for a goalkeeper's
/// sideways kick, nor after the opponents' keeper's save), no pass under way, its sample.
///
/// # Errors
///
/// [`PossessionError`] when the direction, his record or skill, or the opponents are not
/// upstream's.
pub fn player_kicking_ball(
    state: &mut MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), PossessionError> {
    let direction = state.sprites[player].direction;
    let (dx, dy) = by_direction(ball_dest_table(state), direction)?;
    state.teams.info_mut(team).controlled_pl_direction = direction;
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.dest_x = ball.x.whole().wrapping_add(dx);
    ball.dest_y = ball.y.whole().wrapping_add(dy);
    ball.speed = KICK_SPEED;
    ball.delta_z = openswos_math::Fixed::from_raw(KICK_DELTA_Z);
    reset_both_team_spin_timers(state);
    if throw_in(state) {
        return Ok(());
    }
    let ball = &state.sprites[SpriteId::Ball];
    let (ball_x, ball_y) = (ball.x.whole(), ball.y.whole());
    let shot = match team {
        TeamSide::Top => ball_y >= TOP_SHOT_Y && DOWN_THE_PITCH.contains(&direction),
        TeamSide::Bottom => ball_y <= BOTTOM_SHOT_Y && UP_THE_PITCH.contains(&direction),
    };
    if shot {
        let player_record = record(state, player, team)?;
        let close = SHOOTING_X.contains(&ball_x) && !LONG_SHOT_Y.contains(&ball_y);
        let bonus = if close {
            by_skill(&FINISHING_SPEED, player_record.finishing)?
        } else {
            by_skill(&SHOOTING_SPEED, player_record.shooting)?
        };
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.speed = ball.speed.wrapping_add(bonus);
    }
    let sprite = &state.sprites[player];
    let keeper_sideways =
        sprite.player_ordinal == GOALKEEPER_ORDINAL && SIDEWAYS.contains(&sprite.direction);
    if !keeper_sideways {
        let opponents = side(state.teams.info(team).opponents_team)?;
        if state.teams.info(opponents).goalkeeper_saved_comment_timer >= 0 {
            state.teams.info_mut(team).spin_timer = 0;
        }
    }
    state.teams.info_mut(team).pass_in_progress = 0;
    play_kick_sample(state);
    Ok(())
}

/// A man's average of tackling and ball control, as a byte.
fn contest_rating(
    state: &MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<u8, PossessionError> {
    let record = record(state, player, team)?;
    let sum = (i16::from(record.tackling) + i16::from(record.ball_control)) >> 1;
    Ok(sum.to_le_bytes()[0])
}

/// The contest for the ball when `player` of `team` reaches it while the opponents' man has it:
/// the side whose man rates higher wins it by a draw against the difference's chance, else the
/// other; none when the opponents have no man. The winner's lock on the ball returned, `None`
/// without a contest. The original rates this team by the opponent's man's place in this team's
/// record, not by its own man at the ball ([`BugFixes::CONTEST_RATINGS`]).
fn contest(
    state: &mut MatchState,
    rules: &MatchRules,
    player: SpriteId,
    team: TeamSide,
) -> Result<Option<TeamSide>, PossessionError> {
    let opponents = side(state.teams.info(team).opponents_team)?;
    let held = state.teams.info(opponents);
    if held.won_the_ball_timer != 0
        || held.player_has_ball == 0
        || held.current_allowed_direction < 0
    {
        return Ok(None);
    }
    let theirs = match held.controlled_player {
        Pointer::Null => return Ok(None),
        Pointer::Sentinel => return Err(PossessionError::SentinelPlayer),
        Pointer::To(theirs) => theirs,
    };
    let rated = if rules.fixes.contains(BugFixes::CONTEST_RATINGS) {
        player
    } else {
        theirs
    };
    let ours_rating = contest_rating(state, rated, team)?;
    let Pointer::To(at_ball) = state.teams.info(opponents).controlled_player else {
        return Ok(None);
    };
    let theirs_rating = contest_rating(state, at_ball, opponents)?;
    let mut difference = ours_rating.wrapping_sub(theirs_rating).cast_signed();
    let mut winner = opponents;
    if difference < 0 {
        difference = difference.wrapping_neg();
        winner = side(state.teams.info(winner).opponents_team)?;
    }
    let chance = usize::try_from(difference)
        .ok()
        .and_then(|difference| CONTEST_CHANCE.get(difference))
        .copied()
        .ok_or(PossessionError::PastTable(i32::from(difference)))?;
    if rand(state, rules) & CONTEST_DRAW >= chance {
        winner = side(state.teams.info(winner).opponents_team)?;
    }
    Ok(Some(winner))
}

/// `player` of `team` at the ball facing `direction` (upstream `CalculateIfPlayerWinsBall`): no
/// pass under way; while the opponents' man has it unlocked and moving, the contest for it, the
/// winner locking it, the ball stopped. Otherwise the ball his: brought down, nudged across
/// facing up close, sent ahead of him at his speed (and his ball control's, every other tick),
/// faster turned round; turning with it, his turns counted, the ball lost past his ball
/// control's limit; the spin timers off.
///
/// # Errors
///
/// [`PossessionError`] when a team, a record, a skill or the direction is not upstream's.
pub fn calculate_if_player_wins_ball(
    state: &mut MatchState,
    rules: &MatchRules,
    direction: u16,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), PossessionError> {
    state.teams.info_mut(team).pass_in_progress = 0;
    if let Some(winner) = contest(state, rules, player, team)? {
        state.teams.info_mut(winner).won_the_ball_timer = CONTEST_WON;
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.speed = 0;
        ball.dest_x = ball.x.whole();
        ball.dest_y = ball.y.whole();
        return Ok(());
    }
    let direction = direction.cast_signed();
    let (dx, dy) = by_direction(BallDestTable::Default, direction)?;
    let control = record(state, player, team)?.ball_control;
    let control_speed = if state.clock.current_tick & CONTROL_TICK_BIT != 0 {
        by_skill(&CONTROL_SPEED, control)?
    } else {
        0
    };
    let facing = state.sprites[player].direction;
    let threshold = if direction == facing {
        None
    } else {
        Some(by_skill(&TURN_THRESHOLDS, control)?)
    };
    state.teams.info_mut(team).controlled_pl_direction = direction;
    let sprite = &state.sprites[player];
    let (player_x, player_y, speed) = (sprite.x.whole(), sprite.y.whole(), sprite.speed);
    let full = sprite.full_direction.cast_unsigned();
    let ball = &mut state.sprites[SpriteId::Ball];
    if ball.delta_z.raw() > 0 {
        ball.delta_z = openswos_math::Fixed::from_raw(BALL_HELD_DELTA_Z);
    }
    if direction == 0 {
        let across = ball.x.whole().wrapping_sub(player_x);
        if across.unsigned_abs() < NUDGE_REACH.unsigned_abs() {
            let nudge = if across >= 0 { 1 } else { -1 };
            ball.x = ball.x.with_whole(ball.x.whole().wrapping_add(nudge));
        }
    }
    ball.dest_x = player_x.wrapping_add(dx);
    ball.dest_y = player_y.wrapping_add(dy);
    let turned_round = full.wrapping_add(FULL_HALF_TURN).to_le_bytes()[0]
        .wrapping_sub(facing.wrapping_mul(EIGHTH).to_le_bytes()[0]);
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.speed = control_speed.wrapping_add(speed);
    if SPEEDING_TURN.contains(&turned_round) {
        ball.speed = ball.speed.wrapping_add(TURNED_ROUND_SPEED);
    }
    let held = state.teams.info_mut(team);
    if let Some(threshold) = threshold {
        held.ball_control_turn_timer = held.ball_control_turn_timer.wrapping_add(1);
        if threshold <= held.ball_control_turn_timer {
            held.won_the_ball_timer = TURN_LOST;
        }
    }
    reset_both_team_spin_timers(state);
    Ok(())
}

/// `player` of `team`'s speed (upstream `UpdatePlayerSpeed`), in his normal state (a goalkeeper
/// in play only while controlled): by his speed skill in play or out of it; slower when the
/// match runs slower; a human's or a coach's slower by his injuries; slower with the ball; a
/// human's running onto a long or spun pass at a pass's pace facing it; after a half and as the
/// teams walk off, slowed by the stoppage timer; his frame delay by his speed.
///
/// # Errors
///
/// [`PossessionError`] when his record or skill is not upstream's.
pub fn update_player_speed(
    state: &mut MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), PossessionError> {
    let in_play = state.in_play();
    let sprite = &state.sprites[player];
    let held = state.teams.info(team);
    if PlayerState::try_from(sprite.player_state) != Ok(PlayerState::Normal)
        || (in_play
            && sprite.player_ordinal == GOALKEEPER_ORDINAL
            && held.controlled_player != Pointer::To(player))
    {
        return Ok(());
    }
    let player_record = record(state, player, team)?;
    let (speed_skill, injuries) = (
        player_record.speed,
        player_record.injuries_bitfield.cast_unsigned(),
    );
    let mut speed = by_skill(
        if in_play {
            &SPEED_IN_PLAY
        } else {
            &SPEED_STOPPED
        },
        speed_skill,
    )?;
    if state.flow.run_slower != 0 {
        let quarter = speed >> 2;
        speed = speed.wrapping_sub(quarter).wrapping_sub(quarter >> 1);
    }
    let held = state.teams.info(team);
    if (held.player_number != 0 || held.player_coach_number != 0) && injuries != 0 {
        let handicap = INJURY_SPEED[usize::from((injuries & SEVERITY_BITS) >> SEVERITY_SHIFT)];
        speed = speed.wrapping_add(handicap);
    }
    if held.controlled_player == Pointer::To(player) && held.player_has_ball != 0 {
        speed = speed.wrapping_sub(speed >> 3);
    }
    let ball = &state.sprites[SpriteId::Ball];
    let onto_pass = held.player_number != 0
        && held.pass_to_player == Pointer::To(player)
        && held.passing_to_player != 0
        && (held.long_pass != 0
            || held.long_spin_pass != 0
            || held.left_spin != 0
            || held.right_spin != 0)
        && ball.speed != 0;
    if onto_pass {
        let [ball_low, _] = ball.full_direction.to_le_bytes();
        let [player_low, _] = state.sprites[player].full_direction.to_le_bytes();
        let stray = ball_low.wrapping_sub(player_low).cast_signed();
        if (-PASS_FACING..=PASS_FACING).contains(&stray) {
            speed = if (-PASS_FACING_CLOSE..=PASS_FACING_CLOSE).contains(&stray) {
                ONTO_PASS_SPEED
            } else {
                ONTO_PASS_WIDE_SPEED
            };
        }
    }
    if !in_play {
        let stoppage = state.flow.stoppage_timer_total.cast_signed();
        let game_state = state.game_state();
        if matches!(
            game_state,
            Some(GameState::FirstHalfEnded | GameState::GameEnded)
        ) {
            speed = speed
                .wrapping_sub(stoppage.wrapping_mul(HALF_END_SLOWING))
                .max(0);
        } else if matches!(
            game_state,
            Some(GameState::GoingToHalftime | GameState::PlayersGoingToShower)
        ) {
            let factor = stoppage.wrapping_mul(WALK_OFF_SLOWING);
            let factor = factor.min(HUNDRED.cast_signed()).cast_unsigned();
            let scaled = u32::from(speed.cast_unsigned()) * u32::from(factor) / PERCENT;
            speed = low_word(scaled).cast_signed();
        }
    }
    let sprite = &mut state.sprites[player];
    sprite.speed = speed;
    sprite.frame_delay = (DELAY_SPEED.wrapping_sub(speed).max(0) >> DELAY_SHIFT) + DELAY_LEAST;
    Ok(())
}

/// `team`'s shot-chance table by its man `player` (upstream `UpdatePlayerShotChanceTable`): a
/// goalkeeper's by his skill (its low three bits), the outfield's otherwise.
///
/// # Errors
///
/// [`PossessionError`] when his record is not upstream's (nothing changed).
pub fn update_player_shot_chance_table(
    state: &mut MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), PossessionError> {
    let player_record = record(state, player, team)?;
    let table = if player_record.position != 0 {
        ShotChance::Outfield
    } else {
        ShotChance::Goalie(player_record.goalie_skill.cast_unsigned() & GOALIE_SKILLS)
    };
    state.teams.info_mut(team).shot_chance_table = Pointer::To(table);
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_math::Fixed;

    use super::*;
    use crate::game_types::PlayState;
    use crate::portable::SpritesTableSlot;
    use crate::sprites::TEAM_PLAYERS;

    /// Both teams' records, tables and opponents; players of team 1 and 2 by place.
    fn the_game() -> MatchState {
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
            sprite.player_state = u8::from(PlayerState::Normal);
        }
        state
    }

    #[test]
    fn a_pass_to_no_one_goes_the_restart_s_way() {
        let mut state = the_game();
        let player = SpriteId::Team1Player6;
        state.sprites[player].direction = 2;
        state.sprites[player].full_direction = 0;
        assert_eq!(do_pass(&mut state, player, TeamSide::Top), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!((ball.dest_x, ball.speed), (1000, FREE_PASS_SPEED));
        assert_eq!(state.teams.top_team_data.pass_in_progress, 1);
    }

    #[test]
    fn a_pass_to_a_team_mate_reaches_past_him_by_the_distance_s_speed() {
        let mut state = the_game();
        let player = SpriteId::Team1Player6;
        state.sprites[player].direction = 2;
        let mate = &mut state.sprites[SpriteId::Team1Player7];
        mate.full_direction = 0x40;
        mate.x = Fixed::from_parts(10, 0);
        mate.ball_distance = 2500;
        state.teams.top_team_data.player_number = 1;
        state.teams.top_team_in_game.players[5].passing = 7;
        assert_eq!(do_pass(&mut state, player, TeamSide::Top), Ok(()));
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!(ball.dest_x, 1280, "10 doubled past the pitch");
        assert_eq!(ball.speed, 1664 + 384);
        assert_eq!(
            state.teams.top_team_data.pass_to_player,
            Pointer::To(SpriteId::Team1Player7)
        );
        assert_eq!(state.teams.top_team_data.spin_timer, 0, "a human's");
    }

    #[test]
    fn a_close_shot_is_sped_by_finishing() {
        let mut state = the_game();
        let player = SpriteId::Team1Player9;
        state.sprites[player].direction = 4;
        state.flow.game_state_pl = PlayState::InProgress.word();
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.x = Fixed::from_parts(336, 0);
        ball.y = Fixed::from_parts(700, 0);
        state.teams.top_team_in_game.players[8].finishing = 7;
        assert_eq!(
            player_kicking_ball(&mut state, player, TeamSide::Top),
            Ok(())
        );
        assert_eq!(state.sprites[SpriteId::Ball].speed, KICK_SPEED + 608);
    }

    #[test]
    fn the_contest_s_draw_picks_the_side() {
        let mut state = the_game();
        let (ours, theirs) = (SpriteId::Team1Player4, SpriteId::Team2Player4);
        let them = &mut state.teams.bottom_team_data;
        them.player_has_ball = 1;
        them.current_allowed_direction = 0;
        them.controlled_player = Pointer::To(theirs);
        let low = MatchRules {
            fixed_random: Some(0),
            ..MatchRules::default()
        };
        assert_eq!(
            calculate_if_player_wins_ball(&mut state, &low, 0, ours, TeamSide::Top),
            Ok(())
        );
        assert_eq!(
            state.teams.bottom_team_data.won_the_ball_timer, CONTEST_WON,
            "level: the draw keeps the opponents"
        );
        state.teams.bottom_team_data.won_the_ball_timer = 0;
        let high = MatchRules {
            fixed_random: Some(31),
            ..MatchRules::default()
        };
        assert_eq!(
            calculate_if_player_wins_ball(&mut state, &high, 0, ours, TeamSide::Top),
            Ok(())
        );
        assert_eq!(state.teams.top_team_data.won_the_ball_timer, CONTEST_WON);
    }

    #[test]
    fn a_player_s_speed_follows_his_skill_and_the_ball() {
        let mut state = the_game();
        let player = SpriteId::Team1Player3;
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.teams.top_team_in_game.players[2].speed = 7;
        assert_eq!(
            update_player_speed(&mut state, player, TeamSide::Top),
            Ok(())
        );
        assert_eq!(state.sprites[player].speed, 1250);
        assert_eq!(
            state.sprites[player].frame_delay, DELAY_LEAST,
            "(1280 - 1250) >> 7 = 0"
        );
        let held = &mut state.teams.top_team_data;
        held.controlled_player = Pointer::To(player);
        held.player_has_ball = 1;
        assert_eq!(
            update_player_speed(&mut state, player, TeamSide::Top),
            Ok(())
        );
        assert_eq!(state.sprites[player].speed, 1250 - (1250 >> 3));
    }

    #[test]
    fn a_goalkeeper_s_shot_chance_table_is_his_skill_s() {
        let mut state = the_game();
        state.teams.top_team_in_game.players[0].goalie_skill = 13;
        assert_eq!(
            update_player_shot_chance_table(&mut state, SpriteId::Goalie1, TeamSide::Top),
            Ok(())
        );
        assert_eq!(
            state.teams.top_team_data.shot_chance_table,
            Pointer::To(ShotChance::Goalie(5))
        );
        state.teams.top_team_in_game.players[0].position = 1;
        assert_eq!(
            update_player_shot_chance_table(&mut state, SpriteId::Goalie1, TeamSide::Top),
            Ok(())
        );
        assert_eq!(
            state.teams.top_team_data.shot_chance_table,
            Pointer::To(ShotChance::Outfield)
        );
    }

    #[test]
    fn a_contest_rates_the_man_at_the_ball() {
        // Who wins the ball with a draw of 18, the man at it as bad as they come and the player
        // at his opponent's place in his team as good, under `fixes`, online or not.
        let top_wins = |fixes: BugFixes, online: bool| {
            let mut state = the_game();
            let (ours, theirs) = (SpriteId::Team1Player4, SpriteId::Team2Player6);
            let them = &mut state.teams.bottom_team_data;
            them.player_has_ball = 1;
            them.current_allowed_direction = 0;
            them.controlled_player = Pointer::To(theirs);
            let team_mate = &mut state.teams.top_team_in_game.players[5];
            (team_mate.tackling, team_mate.ball_control) = (7, 7);
            let holder = &mut state.teams.bottom_team_in_game.players[5];
            (holder.tackling, holder.ball_control) = (3, 3);
            let rules = MatchRules {
                fixed_random: Some(18),
                fixes,
                online,
                ..MatchRules::default()
            };
            assert_eq!(
                calculate_if_player_wins_ball(&mut state, &rules, 0, ours, TeamSide::Top),
                Ok(())
            );
            state.teams.top_team_data.won_the_ball_timer != 0
        };
        let original = BugFixes::all() - BugFixes::CONTEST_RATINGS;
        for online in [false, true] {
            assert_ne!(
                top_wins(BugFixes::default(), online),
                top_wins(original, online),
                "online: {online}"
            );
        }
        assert_eq!(
            top_wins(BugFixes::default(), false),
            top_wins(BugFixes::default(), true)
        );
    }
}
