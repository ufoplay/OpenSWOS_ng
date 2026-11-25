//! The players of no role (upstream `UpdatePlayers`' `not_controlled_player` to
//! `enforce_free_kick_distance`): one a frame by the round robin; at full time a still player's
//! celebration or sadness; left alone at a corner's or a free kick's start; the booked player
//! to the referee and his card; the substitution's players off and on; each to his place: in
//! play by his tactics, for a restart by its table (the bottom team's mirrored, a free kick's
//! wall spaced), the defenders kept from a free kick.

use super::super::ai::set_controls_direction;
use super::super::game_types::{GameState, PlayerState};
use super::super::ids::AnimTable;
use super::super::player_anim::set_player_animation_table;
use super::super::player_positioning::set_player_with_no_ball_destination;
use super::super::portable::{Pointer, TeamSide};
use super::super::random::rand;
use super::super::sound::play_game_state_whistle_sample;
use super::super::sprites::SpriteId;
use super::restarts::{BY_TACTICS, FROM_BALL, positions};
use super::{Frame, Label, PlayersError, game_state, in_play, state_word};

/// The highest draw of 256 for a still player's reaction at full time.
const REACTION_CHANCE: u16 = 64;

/// The frames into play within which a corner's or a free kick's players are left alone.
const RESTART_FRAMES: i16 = 25;

/// A player's destination reached once (`destReachedState`), counted twice.
const REACHED_ONCE: i16 = 1;

/// See [`REACHED_ONCE`].
const REACHED_TWICE: i16 = 2;

/// The booked player's place from the foul: to its right.
const BOOKED_OFFSET: i16 = 21;

/// The referee waiting for the booked player (`REF_WAITING_PLAYER`), about to show the card
/// (`REF_ABOUT_TO_GIVE_CARD`).
const REF_WAITING_PLAYER: u16 = 2;

/// See [`REF_WAITING_PLAYER`].
const REF_ABOUT_TO_GIVE_CARD: u16 = 3;

/// The cards: yellow (`CARD_YELLOW`), red (`CARD_RED`), else a second yellow.
const CARD_YELLOW: u16 = 1;

/// See [`CARD_YELLOW`].
const CARD_RED: u16 = 2;

/// A booked player's frames before his card.
const BOOKED_FRAMES: i8 = 1;

/// The substitution's players' speed (upstream `_kSubstitutedPlayerSpeed`).
const SUBSTITUTION_SPEED: i16 = 0x600;

/// A substitution's stages: the player coming on (`_substituteInProgress` 2), the one going off
/// gone (`-1`).
const COMING_ON: u16 = 2;

/// See [`COMING_ON`].
const GONE_OFF: u16 = 0xFFFF;

/// The injury level of a player carried off (`-2`).
const CARRIED_OFF: i16 = -2;

/// The free kicks' wall's spacing factor by the kick, from the first left (upstream
/// `freeKickFactorsX_data`).
const WALL_FACTORS: [i16; 7] = [0, 3, 4, 5, 4, 3, 0];

/// The wall's players' ordinals, and their first's place in the team's table.
const WALL: std::ops::RangeInclusive<i16> = 2..=5;

/// The wall's players: those the spacing counts.
const WALL_PLAYERS: usize = 4;

/// The wall's spacing's shift of its factor.
const WALL_SHIFT: u32 = 2;

/// The table's fixed places' x shift, the pitch's left edge and top edge, and the mirrored
/// pitch's width and length for the bottom team's.
const TABLE_SHIFT_X: i16 = 5;

/// See [`TABLE_SHIFT_X`].
const PITCH_LEFT: i16 = 81;

/// See [`TABLE_SHIFT_X`].
const PITCH_TOP: i16 = 129;

/// See [`TABLE_SHIFT_X`].
const MIRROR_X: i16 = 509;

/// See [`TABLE_SHIFT_X`].
const MIRROR_Y: i16 = 640;

/// The distance (squared) a defender keeps from a free kick, and his step aside from it, by
/// the side of the pitch's middle it is on.
const FREE_KICK_DISTANCE: i32 = 4225;

/// See [`FREE_KICK_DISTANCE`].
const STEP_ASIDE: i16 = 70;

/// See [`FREE_KICK_DISTANCE`].
const MIDDLE_X: i16 = 336;

/// The player standing still, or none of his team's players' turn: the round robin's, but the
/// substitution's player; at full time a still outfield player's reaction by the draw (upstream
/// `not_controlled_player`).
pub(super) fn not_controlled_player(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let bench = &frame.state.bench;
    if bench.substitute_in_progress != 0 && frame.is(bench.substituted_pl_sprite) {
        return Ok(Label::IdleCommonPath);
    }
    if frame.info().update_player_index != frame.countdown {
        return Ok(Label::NextPlayer);
    }
    if in_play(frame.state) {
        return Ok(Label::IdleCommonPath);
    }
    let sprite = &frame.state.sprites[frame.player];
    let still = sprite.player_state == u8::from(PlayerState::Normal)
        && !frame.is_keeper()
        && sprite.delta_x.raw() == 0
        && sprite.delta_y.raw() == 0;
    if game_state(frame.state) == Some(GameState::GameEnded)
        && frame.state.ball.winning_team_ptr != Pointer::Null
        && still
        && rand(frame.state, frame.rules) <= REACTION_CHANCE
    {
        let (table, state) = if frame.info().in_game_team == frame.state.ball.winning_team_ptr {
            (AnimTable::PlayerWinningReaction, PlayerState::Happy)
        } else {
            (AnimTable::PlayerLosingReaction, PlayerState::Sad)
        };
        set_player_animation_table(frame.state, table, frame.player)?;
        frame.state.sprites[frame.player].player_state = u8::from(state);
    }
    Ok(Label::IdleCommonPath)
}

/// The player to his place (upstream `idle_player_common_path`): left alone early in a corner's
/// or a free kick's play; his destination's reach counted; the computer's controls without a
/// controlled player; the booked player's walk and card; the substitution.
pub(super) fn idle_player_common_path(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if in_play(frame.state) && frame.state.clock.in_game_counter.cast_signed() <= RESTART_FRAMES {
        let set_piece = [
            state_word(GameState::CornerLeft),
            state_word(GameState::CornerRight),
        ]
        .contains(&frame.state.flow.break_state)
            || (state_word(GameState::FreeKickLeft1)..=state_word(GameState::FreeKickRight3))
                .contains(&frame.state.flow.break_state);
        if set_piece {
            return Ok(Label::NextPlayer);
        }
    }
    let sprite = &mut frame.state.sprites[frame.player];
    if sprite.dest_reached_state == REACHED_ONCE {
        sprite.dest_reached_state = REACHED_TWICE;
    }
    let held = frame.info();
    if held.controlled_player == Pointer::Null && held.player_number == 0 {
        set_controls_direction(frame.state, frame.style, frame.rules, frame.team)?;
    }
    if frame.is(frame.state.referee.booked_player) {
        return booked_walk(frame);
    }
    if frame.state.bench.substitute_in_progress != 0
        && let Some(label) = substitution(frame)
    {
        return Ok(label);
    }
    idle_target(frame)
}

/// The booked player to the referee's side of the foul, then, the referee waiting, his card.
fn booked_walk(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    let flow = &frame.state.flow;
    let (x, y) = (
        flow.foul_xcoordinate
            .cast_signed()
            .wrapping_add(BOOKED_OFFSET),
        flow.foul_ycoordinate.cast_signed(),
    );
    let sprite = &mut frame.state.sprites[frame.player];
    if (x, y) != (sprite.x.whole(), sprite.y.whole()) {
        sprite.dest_x = x;
        sprite.dest_y = y;
        return Ok(Label::Finalize);
    }
    if frame.state.referee.ref_state != REF_WAITING_PLAYER {
        return Ok(Label::Finalize);
    }
    frame.state.referee.ref_state = REF_ABOUT_TO_GIVE_CARD;
    let table = match frame.state.referee.which_card {
        CARD_YELLOW => AnimTable::PlGettingYellowCard,
        CARD_RED => AnimTable::PlGettingRedCard,
        _ => AnimTable::PlGetting2ndYellowCard,
    };
    set_player_animation_table(frame.state, table, frame.player)?;
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.player_state = u8::from(PlayerState::Booked);
    sprite.player_down_timer = BOOKED_FRAMES;
    play_game_state_whistle_sample(frame.state, frame.rules);
    Ok(Label::Finalize)
}

/// The substitution's player (upstream `substitute_in_progress_hub`): once gone off, the
/// substitution over when he stands still; off to the touchline, then the one coming on in his
/// place; none for the others. Where he then goes, if anywhere.
fn substitution(frame: &mut Frame<'_>) -> Option<Label> {
    let substituted = frame.is(frame.state.bench.substituted_pl_sprite);
    let bench = &mut frame.state.bench;
    if bench.substitute_in_progress.cast_signed() < 0 {
        if substituted {
            let sprite = &mut frame.state.sprites[frame.player];
            sprite.speed = SUBSTITUTION_SPEED;
            if sprite.delta_x.raw() == 0 && sprite.delta_y.raw() == 0 {
                frame.state.bench.substitute_in_progress = 0;
            }
        }
        return None;
    }
    if !substituted {
        return None;
    }
    let sprite = &mut frame.state.sprites[frame.player];
    let mut gone = sprite.injury_level == CARRIED_OFF;
    if !gone {
        let here = (sprite.x.whole(), sprite.y.whole());
        let there = (
            bench.substituted_pl_dest_x.cast_signed(),
            bench.substituted_pl_dest_y.cast_signed(),
        );
        if here == there {
            if bench.substitute_in_progress == COMING_ON {
                gone = true;
            } else {
                bench.substitute_in_progress = COMING_ON;
                bench.substituted_pl_dest_x = bench.pl_coming_x;
                bench.substituted_pl_dest_y = bench.pl_coming_y;
            }
        }
    }
    if gone {
        bench.substitute_in_progress = GONE_OFF;
        sprite.x = sprite.x.with_whole(bench.pl_substituted_x.cast_signed());
        sprite.y = sprite.y.with_whole(bench.pl_substituted_y.cast_signed());
        sprite.speed = SUBSTITUTION_SPEED;
        sprite.sent_away = 0;
        return None;
    }
    sprite.dest_x = bench.substituted_pl_dest_x.cast_signed();
    sprite.dest_y = bench.substituted_pl_dest_y.cast_signed();
    sprite.speed = SUBSTITUTION_SPEED;
    Some(Label::Finalize)
}

/// His place (upstream `choose_idle_target`): none sent off; in play his tactics'; out of play
/// the restart's, a shoot-out's by the penalties' table.
fn idle_target(frame: &mut Frame<'_>) -> Result<Label, PlayersError> {
    if frame.state.sprites[frame.player].sent_away != 0 {
        return Ok(Label::Finalize);
    }
    let foul = (
        frame.state.flow.foul_xcoordinate.cast_signed(),
        frame.state.flow.foul_ycoordinate.cast_signed(),
    );
    let shoot_out = frame.state.penalties.playing_penalties != 0;
    if !shoot_out && in_play(frame.state) {
        let ball = &frame.state.sprites[SpriteId::Ball];
        let at = (ball.x.whole(), ball.y.whole());
        return by_tactics(frame, at);
    }
    let table_state = if shoot_out {
        state_word(GameState::Penalties)
    } else {
        frame.state.flow.game_state
    };
    match game_state(frame.state) {
        Some(GameState::FirstHalfEnded | GameState::GameEnded) => return Ok(Label::Finalize),
        Some(GameState::KeeperHoldsBall | GameState::GoalOutLeft | GameState::GoalOutRight) => {
            return by_tactics(frame, foul);
        }
        Some(_) | None => {}
    }
    restart_place(frame, table_state, foul)
}

/// His place by his tactics for the ball at `at`, then kept from a free kick.
fn by_tactics(frame: &mut Frame<'_>, at: (i16, i16)) -> Result<Label, PlayersError> {
    set_player_with_no_ball_destination(
        frame.state,
        frame.tactics,
        (frame.player, frame.team),
        at,
    )?;
    Ok(keep_from_free_kick(frame))
}

/// His place for the restart of `code` from `(ball_x, ball_y)` (upstream `lookup_positions`):
/// the top team's table but for the team restarting (and the shoot-out's bottom team); a fixed
/// place, one from the ball (a free kick's wall's spaced by its players not sent off), or his
/// tactics'.
fn restart_place(
    frame: &mut Frame<'_>,
    code: u16,
    (ball_x, ball_y): (i16, i16),
) -> Result<Label, PlayersError> {
    let restart = GameState::of_word(code).ok_or(PlayersError::PastTable(i32::from(code)))?;
    let top = if frame.state.penalties.playing_penalties != 0 {
        frame.team == TeamSide::Top
    } else {
        frame.state.ball.last_team_played_before_break != Pointer::To(frame.team)
    };
    let Some(table) = positions(top, restart) else {
        return by_tactics(frame, (ball_x, ball_y));
    };
    let (ordinal, wall) = wall_place(frame, restart);
    let (x, y) = usize::try_from(ordinal.wrapping_sub(1))
        .ok()
        .and_then(|place| table.get(place))
        .copied()
        .ok_or(PlayersError::PastTable(i32::from(ordinal)))?;
    if x == BY_TACTICS {
        return by_tactics(frame, (ball_x, ball_y));
    }
    let from_ball = x <= -FROM_BALL || x >= FROM_BALL;
    let off = if x <= -FROM_BALL {
        x.wrapping_add(FROM_BALL)
    } else {
        x.wrapping_sub(FROM_BALL)
    };
    let (dest_x, dest_y) = match (frame.team, from_ball) {
        (TeamSide::Top, true) => (
            off.wrapping_add(wall).wrapping_add(ball_x),
            y.wrapping_add(ball_y),
        ),
        (TeamSide::Bottom, true) => (
            off.wrapping_neg().wrapping_sub(wall).wrapping_add(ball_x),
            y.wrapping_neg().wrapping_add(ball_y),
        ),
        (TeamSide::Top, false) => (
            x.wrapping_add(TABLE_SHIFT_X).wrapping_add(PITCH_LEFT),
            y.wrapping_add(PITCH_TOP),
        ),
        (TeamSide::Bottom, false) => (
            MIRROR_X
                .wrapping_sub(x)
                .wrapping_sub(TABLE_SHIFT_X)
                .wrapping_add(PITCH_LEFT),
            MIRROR_Y.wrapping_sub(y).wrapping_add(PITCH_TOP),
        ),
    };
    let sprite = &mut frame.state.sprites[frame.player];
    sprite.dest_x = dest_x;
    sprite.dest_y = dest_y;
    Ok(Label::Finalize)
}

/// The player's ordinal in the restart's table and the wall's spacing: a defender of the wall
/// at a free kick not straight on takes the place of his count among the wall's players not
/// sent off, the wall spaced by its factor for each of them.
fn wall_place(frame: &Frame<'_>, restart: GameState) -> (i16, i16) {
    let ordinal = frame.state.sprites[frame.player].player_ordinal;
    let defending = frame.state.ball.last_team_played_before_break != Pointer::To(frame.team);
    let side_kick = matches!(
        restart,
        GameState::FreeKickLeft2
            | GameState::FreeKickLeft3
            | GameState::FreeKickCenter
            | GameState::FreeKickRight1
            | GameState::FreeKickRight2
    );
    if !defending || !side_kick || !WALL.contains(&ordinal) {
        return (ordinal, 0);
    }
    let playing = |sprite: &SpriteId| frame.state.sprites[*sprite].cards >= 0;
    let before = usize::from((ordinal - WALL.start()).cast_unsigned());
    let count = frame.table[1..=before]
        .iter()
        .filter(|sprite| playing(sprite))
        .count();
    let factor = WALL_FACTORS[usize::from(u8::from(restart) - u8::from(GameState::FreeKickLeft1))];
    let wall = frame.table[1..=WALL_PLAYERS]
        .iter()
        .filter(|sprite| playing(sprite))
        .fold(factor << WALL_SHIFT, |wall, _| wall - factor);
    let count = i16::try_from(count).expect("under 4 players");
    (WALL.start() + count, wall)
}

/// A defender kept from a free kick out of play: within its distance, stepped aside towards
/// the pitch's middle (upstream `enforce_free_kick_distance`).
fn keep_from_free_kick(frame: &mut Frame<'_>) -> Label {
    let defending = frame.state.ball.last_team_played_before_break != Pointer::To(frame.team);
    if in_play(frame.state) || frame.is_keeper() || !defending {
        return Label::Finalize;
    }
    let flow = &frame.state.flow;
    let (foul_x, foul_y) = (
        flow.foul_xcoordinate.cast_signed(),
        flow.foul_ycoordinate.cast_signed(),
    );
    let sprite = &mut frame.state.sprites[frame.player];
    let dx = i32::from(sprite.dest_x) - i32::from(foul_x);
    let dy = i32::from(sprite.dest_y) - i32::from(foul_y);
    if dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) <= FREE_KICK_DISTANCE {
        sprite.dest_x = if foul_x >= MIDDLE_X {
            foul_x.wrapping_sub(STEP_ASIDE)
        } else {
            foul_x.wrapping_add(STEP_ASIDE)
        };
    }
    Label::Finalize
}
