//! The states a player waits in (upstream `UpdatePlayers`' `booking_handler_waiting` to
//! `goalie_diving`): booked until the card is shown, celebrating or sad until half or full
//! time's walk, down, a goalkeeper catching, claiming or diving: the ball held, kept, pushed
//! away or saved by his skill (the penalties' table in a penalty) as his dive slows him.

use crate::state::CardShown;
use openswos_game_style::Release;

use super::super::ball_physics::{
    reset_both_team_spin_timers, update_ball_with_controlling_goalkeeper,
};
use super::super::game_types::{GameState, PlayerState};
use super::super::goalkeeper::{goalkeeper_claimed_the_ball, goalkeeper_deflected_ball};
use super::super::ids::AnimTable;
use super::super::player_anim::set_player_animation_table;
use super::super::portable::{Pointer, TeamSide};
use super::super::shot_chance::SHOT_CHANCE_WORDS;
use super::super::sound::{DosEvent, dos_event, play_miss_goal_sample};
use super::super::sprites::SpriteId;
use super::super::tackle_foul::STATS_GOAL_ATTEMPTS;
use super::{Frame, Label, PlayersError, game_state, in_play, played_by, shot_chance};

/// The ball's height in a goalkeeper's hands.
const HELD_HEIGHT: i16 = 5;

/// A diving keeper's frames left within which he holds a ball he had kept, and within which he
/// gets up in play.
const HOLD_FRAMES: u8 = 42;

/// See [`HOLD_FRAMES`].
const GET_UP_FRAMES: u8 = 60;

/// A dive's slowing each frame (upstream `_kGoalKeeperRecoveryStepBase`), with the ball caught
/// (`_kGoalKeeperRecoveryStepAlt`), the ball behind him (`_kGoalKeeperRecoveryStepFar`).
const RECOVERY_STEP: i16 = 0x70;

/// See [`RECOVERY_STEP`].
const CAUGHT_RECOVERY_STEP: i16 = 0xC0;

/// See [`RECOVERY_STEP`].
const FAR_RECOVERY_STEP: i16 = 0x80;

/// The goalkeepers' pictures with the ball caught: the first's, right and left, low and high,
/// then the second's (upstream `SPR_GOALIE1_CAUGHT_BALL_*`, `SPR_GOALIE2_CAUGHT_BALL_*` and
/// the literals beside them).
const CAUGHT_PICTURES: [i16; 8] = [0x35E, 0x360, 0x3E0, 0x3E2, 0x3D2, 0x3D4, 0x36C, 0x36E];

/// The ball's offset along the pitch behind a diving keeper past which he slows the most.
const BEHIND: i16 = 5;

/// What a diving keeper's picture reaches past its width, each side, and his reach's start
/// from his x.
const REACH_EXTRA: i16 = 6;

/// See [`REACH_EXTRA`].
const REACH_START: i16 = 5;

/// The ball's height above which a diving keeper does not reach it.
const REACH_HEIGHT: i16 = 20;

/// The ball's offset along the pitch from a diving keeper within which he reaches it, in a
/// penalty and in play.
const PENALTY_REACH: i16 = 5;

/// See [`PENALTY_REACH`].
const PLAY_REACH: i16 = 7;

/// The ball's offset across the pitch within which a diving keeper's save holds it.
const HOLD_REACH: i16 = 6;

/// A reach flagged in `field_46`'s high byte (upstream `move.b #1,$46(a6)`).
const REACHED: i16 = 0x0100;

/// The frames the pass's kick timer runs after a save.
const SAVE_KICK_FRAMES: i16 = 25;

/// A save's ball's speed caps: kept, pushed away.
const KEPT_SPEED: i16 = 1792;

/// See [`KEPT_SPEED`].
const PUSHED_SPEED: i16 = 1536;

/// The tick's bits of a skill's chance, and their shift.
const SKILL_TICK_BITS: u16 = 0xF0;

/// See [`SKILL_TICK_BITS`].
const SKILL_TICK_SHIFT: u32 = 4;

/// The tick's bits of a beaten keeper's ball's x, and their shift, less its middle.
const SPREAD_BITS: u16 = 0xF;

/// See [`SPREAD_BITS`].
const SPREAD_SHIFT: u32 = 7;

/// See [`SPREAD_BITS`].
const SPREAD_MIDDLE: i16 = 960;

/// The tick's bits of a kept ball's ease towards its destination.
const EASE_BITS: u16 = 0xE;

/// The shifts of a kept ball's ease (upstream `_kKeeperEaseBallTable`).
const EASE_SHIFTS: [u32; 8] = [1, 4, 3, 3, 3, 2, 2, 2];

/// The tick's bits of a pushed ball's y, their shift, less their middle; the bit that slows
/// it more.
const PUSH_BITS: u16 = 0x1F;

/// See [`PUSH_BITS`].
const PUSH_SHIFT: u32 = 4;

/// See [`PUSH_BITS`].
const PUSH_MIDDLE: i16 = 256;

/// See [`PUSH_BITS`].
const PUSH_SLOWER: u16 = 0x10;

/// The shot-chance table's words: a catch's chance against the deflection, a dive's hold, its
/// keep.
const CATCH_WORD: usize = 24;

/// See [`CATCH_WORD`].
const HOLD_WORD: usize = 21;

/// See [`CATCH_WORD`].
const KEEP_WORD: usize = 22;

/// A goalkeeper's table in a penalty (upstream src/swos_amiga_data_imports.c
/// `_penaltyGoalieSkillTable`).
const PENALTY_KEEPER: [i16; SHOT_CHANCE_WORDS] = [
    0x1, 0x400, 0xB0, 0x400, 0x100, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 2, 0, 0xE, 0xD,
    3, 0xA, 5, 1, 8,
];

/// The player standing again.
fn stand(frame: &mut Frame<'_>) -> Result<(), PlayersError> {
    frame.state.sprites[frame.player].player_state = u8::from(PlayerState::Normal);
    set_player_animation_table(frame.state, AnimTable::PlayerNormalStanding, frame.player)?;
    Ok(())
}

/// The player's down timer, counted: whether it ran out.
fn count_down(frame: &mut Frame<'_>) -> bool {
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.player_down_timer = sprite.player_down_timer.wrapping_sub(1);
    sprite.player_down_timer == 0
}

/// The tick's chance against a skill's.
fn skill_tick(frame: &Frame<'_>) -> i16 {
    ((frame.state.clock.current_game_tick & SKILL_TICK_BITS) >> SKILL_TICK_SHIFT).cast_signed()
}

/// The ball held by the goalkeeper, then claimed.
fn hold(frame: &mut Frame<'_>) -> Result<(), PlayersError> {
    update_ball_with_controlling_goalkeeper(frame.state, frame.player)?;
    goalkeeper_claimed_the_ball(frame.state, frame.style, frame.player, frame.team)?;
    let ball = &mut frame.state.sprites[SpriteId::Ball];
    ball.z = ball.z.with_whole(HELD_HEIGHT);
    Ok(())
}

/// Booked: standing again once the card is shown (upstream `booking_handler_waiting`).
pub(super) fn booked(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if frame.state.referee.which_card == CardShown::None {
        stand(frame)?;
    }
    Ok(Label::Finalize)
}

/// Celebrating or sad: standing again for the walk off at half or full time (upstream
/// `player_sad_or_happy`).
pub(super) fn sad_or_happy(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if matches!(
        game_state(frame.state),
        Some(GameState::GoingToHalftime | GameState::PlayersGoingToShower)
    ) {
        stand(frame)?;
    }
    Ok(Label::Finalize)
}

/// Down: standing again once his timer runs out (upstream `player_down_st_10`).
pub(super) fn down(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if count_down(frame) {
        stand(frame)?;
    }
    Ok(Label::Finalize)
}

/// A goalkeeper catching the ball: standing again with it once his timer runs out, a ball he
/// kept now held; very close to the ball he keeps it by his catch's chance, else it is pushed
/// away (upstream `goalie_catching_ball`).
pub(super) fn goalie_catching_ball(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if count_down(frame) {
        stand(frame)?;
        if frame.info().goalkeeper_diving_left != 0 {
            frame.info_mut().goalkeeper_diving_left = 0;
            hold(frame)?;
        }
        return Ok(Label::Finalize);
    }
    if frame.info().goalkeeper_diving_left != 0 || frame.info().pl_very_close_to_ball == 0 {
        return Ok(Label::Finalize);
    }
    let catch = frame.skill_word(CATCH_WORD)?;
    if skill_tick(frame).wrapping_sub(catch) < 0 {
        frame.state.sprites[frame.player].speed = 0;
        frame.state.sprites[SpriteId::Ball].speed = 0;
        frame.info_mut().goalkeeper_diving_left = 1;
        goalkeeper_claimed_the_ball(frame.state, frame.style, frame.player, frame.team)?;
    } else {
        goalkeeper_deflected_ball(frame.state, frame.team)?;
    }
    dos_event(frame.state, DosEvent::KeeperClaimed, false);
    Ok(Label::Finalize)
}

/// A goalkeeper claiming the ball: standing again once his timer runs out (upstream
/// `goalie_claimed`).
pub(super) fn goalie_claimed(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if count_down(frame) {
        stand(frame)?;
        dos_event(frame.state, DosEvent::KeeperClaimed, false);
    }
    Ok(Label::Finalize)
}

/// A goalkeeper diving (upstream `goalie_diving`): up again once his timer runs out, or soon
/// with a ball he kept (now held), or in play late in his dive; slowing, by the ball caught or
/// behind him; in play, his first reach of a ball coming at his goal within his picture's width
/// and low, his save.
pub(super) fn goalie_diving(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if count_down(frame) {
        stand(frame)?;
        return Ok(Label::SnapDest);
    }
    let left = frame.state.sprites[frame.player]
        .player_down_timer
        .cast_unsigned();
    if frame.info().goalkeeper_diving_right != 0 && left <= HOLD_FRAMES {
        frame.info_mut().goalkeeper_diving_right = 0;
        hold(frame)?;
        stand(frame)?;
        return Ok(Label::SnapDest);
    }
    if in_play(frame.state) && left <= GET_UP_FRAMES {
        stand(frame)?;
        return Ok(Label::SnapDest);
    }
    let step = recovery_step(frame);
    let keeper = &mut frame.state.sprites[frame.player];
    keeper.speed = keeper.speed.wrapping_sub(step).max(0);
    if !in_play(frame.state) || frame.info().field_46 != 0 || !reaches(frame)? {
        return Ok(Label::Finalize);
    }
    save(frame)
}

/// A dive's slowing: more with the ball caught, or the ball behind him, once he has reached it
/// none of those.
fn recovery_step(frame: &Frame<'_>) -> i16 {
    if frame.info().field_46 != 0 {
        return RECOVERY_STEP;
    }
    let keeper = &frame.state.sprites[frame.player];
    if CAUGHT_PICTURES.contains(&keeper.image_index) {
        return CAUGHT_RECOVERY_STEP;
    }
    let behind = frame.state.sprites[SpriteId::Ball]
        .y
        .whole()
        .wrapping_sub(keeper.y.whole());
    let far = match frame.team {
        TeamSide::Top => behind < -BEHIND,
        TeamSide::Bottom => behind > BEHIND,
    };
    if far {
        FAR_RECOVERY_STEP
    } else {
        RECOVERY_STEP
    }
}

/// Whether the diving keeper reaches the ball: coming at his goal, within his picture's width
/// past him the way he dives, low and level with him; the DOS release's pass's clock started on
/// a reach in play. Faithful to the original: the x are compared unsigned.
fn reaches(frame: &mut Frame<'_>) -> Result<bool, PlayersError> {
    let ball = &frame.state.sprites[SpriteId::Ball];
    let at_goal = match frame.team {
        TeamSide::Bottom => ball.delta_y.raw() > 0,
        TeamSide::Top => ball.delta_y.raw() < 0,
    };
    let keeper = &frame.state.sprites[frame.player];
    if !at_goal || keeper.image_index < 0 {
        return Ok(false);
    }
    let width = frame
        .rules
        .pictures
        .width(keeper.image_index)
        .ok_or(PlayersError::NoPicture(keeper.image_index))?;
    let ball_x = ball.x.whole().cast_unsigned();
    let reach = width.wrapping_add(REACH_EXTRA);
    let x = keeper.x.whole();
    let within = if keeper.delta_x.raw() < 0 {
        let start = x.wrapping_sub(REACH_START);
        start.cast_unsigned() < ball_x && start.wrapping_add(reach).cast_unsigned() > ball_x
    } else {
        let start = x.wrapping_add(REACH_START);
        start.cast_unsigned() >= ball_x && start.wrapping_sub(reach).cast_unsigned() <= ball_x
    };
    if !within || ball.z.whole() > REACH_HEIGHT {
        return Ok(false);
    }
    let level = keeper.y.whole().wrapping_sub(ball.y.whole());
    let penalty = frame.state.penalties.playing_penalties != 0 || frame.state.bench.penalty != 0;
    let reach = if penalty { PENALTY_REACH } else { PLAY_REACH };
    if !(-reach..=reach).contains(&level) {
        return Ok(false);
    }
    if penalty {
        let ball = &mut frame.state.sprites[SpriteId::Ball];
        ball.speed = ball.speed.wrapping_sub(ball.speed >> 2);
    } else if frame.style.release() == Release::Dos {
        // The DOS release starts the pass's clock and forgets the opponents' pass here, the
        // Amiga's only below (upstream's comment: swos.asm cseg_805A7).
        let opponents = frame.opponents()?;
        frame.info_mut().pass_kick_timer = SAVE_KICK_FRAMES;
        let them = frame.state.teams.info_mut(opponents);
        them.passing_to_player = 0;
        them.passing_kicking_player = Pointer::Null;
    }
    Ok(true)
}

/// The diving keeper's save: his dive slowed, the shot counted, the ball held by his skill
/// near him, else kept or pushed away by his skill and his saved comment's timer.
fn save(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    frame.info_mut().field_46 = REACHED;
    let keeper = &mut frame.state.sprites[frame.player];
    let high = keeper.player_state == u8::from(PlayerState::GoalieDivingHigh);
    let slowing = if high {
        keeper.speed >> 2
    } else {
        keeper.speed >> 1
    };
    keeper.speed = keeper.speed.wrapping_sub(slowing);
    let penalty = frame.state.bench.penalty != 0 || frame.state.penalties.playing_penalties != 0;
    let table = if penalty {
        &PENALTY_KEEPER
    } else {
        shot_chance(frame.state, frame.team)?
    };
    frame.state.bench.penalty = 0;
    frame.state.ball.player_had_ball = 0;
    forget_their_pass(frame)?;
    if frame.state.ball.ball_in_goalkeeper_area == 0 {
        let opponents = frame.opponents()?;
        let stats = match frame.state.teams.info(opponents).team_stats {
            Pointer::To(TeamSide::Top) => &mut frame.state.teams.team1_stats_data,
            Pointer::To(TeamSide::Bottom) => &mut frame.state.teams.team2_stats_data,
            Pointer::Null | Pointer::Sentinel => return Err(PlayersError::NoTeam),
        };
        stats[STATS_GOAL_ATTEMPTS] = stats[STATS_GOAL_ATTEMPTS].wrapping_add(1);
    }
    reset_both_team_spin_timers(frame.state);
    let chance = skill_tick(frame).wrapping_sub(table[HOLD_WORD]);
    if chance < 0 {
        let keeper = &frame.state.sprites[frame.player];
        let (x, y) = (keeper.x.whole(), keeper.y.whole());
        let off = x.wrapping_sub(frame.state.sprites[SpriteId::Ball].x.whole());
        if !(-HOLD_REACH..=HOLD_REACH).contains(&off) {
            return pushed(frame);
        }
        played_by(frame.state, frame.team, frame.player);
        let ball = &mut frame.state.sprites[SpriteId::Ball];
        ball.x = ball.x.with_whole(x);
        ball.y = ball.y.with_whole(y);
        ball.dest_x = x;
        ball.dest_y = y;
        ball.speed = 0;
        frame.info_mut().goalkeeper_diving_right = 1;
        goalkeeper_claimed_the_ball(frame.state, frame.style, frame.player, frame.team)?;
        play_miss_goal_sample(frame.state, frame.rules);
        return Ok(Label::Finalize);
    }
    let keep = chance.wrapping_sub(table[KEEP_WORD]) < 0;
    let saved = frame.info().goalkeeper_saved_comment_timer >= 0;
    if keep == saved {
        kept(frame)
    } else {
        pushed(frame)
    }
}

/// The pass's clock started after a save; the opponents' pass forgotten, its kicker unless the
/// keeper was beaten.
fn forget_their_pass(frame: &mut Frame<'_>) -> Result<(), PlayersError> {
    let opponents = frame.opponents()?;
    let saved = frame.info().goalkeeper_saved_comment_timer >= 0;
    frame.info_mut().pass_kick_timer = SAVE_KICK_FRAMES;
    let them = frame.state.teams.info_mut(opponents);
    them.passing_to_player = 0;
    if saved {
        them.passing_kicking_player = Pointer::Null;
    }
    Ok(())
}

/// The ball kept: slowed; beaten, off at a random spread; saved, eased back and to where he
/// goes.
fn kept(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    frame.state.ball.last_keeper_played = frame.state.ball.last_player_played;
    played_by(frame.state, frame.team, frame.player);
    let tick = frame.state.clock.current_game_tick;
    let beaten = frame.info().goalkeeper_saved_comment_timer < 0;
    let dest_x = frame.state.sprites[frame.player].dest_x;
    let ball = &mut frame.state.sprites[SpriteId::Ball];
    ball.speed = ball.speed.wrapping_sub(ball.speed >> 2).min(KEPT_SPEED);
    if beaten {
        let spread = ((tick & SPREAD_BITS) << SPREAD_SHIFT)
            .cast_signed()
            .wrapping_sub(SPREAD_MIDDLE);
        ball.dest_x = ball.dest_x.wrapping_add(spread);
    } else {
        let y = ball.y.whole();
        let shift = EASE_SHIFTS[usize::from((tick & EASE_BITS) >> 1)];
        let ease = ball.dest_y.wrapping_sub(y) >> shift;
        ball.dest_y = y.wrapping_add(ease);
        ball.dest_x = dest_x;
    }
    off_his_body(frame)
}

/// The ball pushed away: back the way it came, spread by the tick, to where he goes, slowed
/// (more by the tick).
fn pushed(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    played_by(frame.state, frame.team, frame.player);
    let tick = frame.state.clock.current_game_tick;
    let dest_x = frame.state.sprites[frame.player].dest_x;
    let ball = &mut frame.state.sprites[SpriteId::Ball];
    let y = ball.y.whole();
    let back = y.wrapping_sub(ball.dest_y.wrapping_sub(y));
    let spread = ((tick & PUSH_BITS) << PUSH_SHIFT)
        .cast_signed()
        .wrapping_sub(PUSH_MIDDLE);
    ball.dest_y = back.wrapping_add(spread);
    ball.dest_x = dest_x;
    let mut slowing = ball.speed >> 2;
    ball.speed = ball.speed.wrapping_sub(slowing);
    if tick & PUSH_SLOWER != 0 {
        slowing >>= 1;
        ball.speed = ball.speed.wrapping_sub(slowing);
    }
    ball.speed = ball.speed.min(PUSHED_SPEED);
    off_his_body(frame)
}

/// The ball off the keeper's body, a pixel towards the pitch; the pass's clock started, the
/// save's sample.
fn off_his_body(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let off = match frame.team {
        TeamSide::Top => 1,
        TeamSide::Bottom => -1,
    };
    let y = frame.state.sprites[frame.player].y.whole();
    let ball = &mut frame.state.sprites[SpriteId::Ball];
    ball.y = ball.y.with_whole(y.wrapping_add(off));
    forget_their_pass(frame)?;
    play_miss_goal_sample(frame.state, frame.rules);
    Ok(Label::Finalize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_penalty_keeper_s_words_are_upstream_s() {
        assert_eq!(PENALTY_KEEPER[HOLD_WORD], 2);
        assert_eq!(PENALTY_KEEPER[KEEP_WORD], 0);
        assert_eq!(PENALTY_KEEPER[SHOT_CHANCE_WORDS - 1], 8);
    }
}
