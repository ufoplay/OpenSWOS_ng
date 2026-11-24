//! The tackles (upstream src/tackle_foul.c): a sliding tackle begun, the ball tackled weakly or
//! strongly, a tackled player's fall and injury, how long a tackler lies down, a goalkeeper's
//! catch, the foul test after a tackle (its cards) and the restart it gives. What upstream writes
//! outside the match state there (`_nearestTeammatePtr`, `_gameNotInProgressCounterWriteOnly`)
//! nothing reads; a gameplay mod's tackles, injuries and cards (`ModMatch_*`, `_cardsDisallowed`)
//! are the mods'.

use openswos_game_style::GameStyle;
use thiserror::Error;

use super::super::ball_physics::{player_record, reset_both_team_spin_timers};
use super::super::ball_possession::BallDestTable;
use super::super::game_types::{GameState, PlayState, PlayerState};
use super::super::ids::AnimTable;
use super::super::match_setup::{StopError, stop_all_players};
use super::super::player_anim::{AnimError, set_player_animation_table};
use super::super::portable::{Pointer, TeamSide};
use super::super::random::rand;
use super::super::records::TeamInfo;
use super::super::referee::{RefereeError, activate_referee};
use super::super::rules::MatchRules;
use super::super::sound::{
    DosEvent, dos_event, play_foul_whistle_sample, play_kick_sample, play_penalty,
};
use super::super::sprites::SpriteId;
use super::super::state::MatchState;
use super::{Card, CardError, try_booking_the_player, try_sending_off_the_player};

/// A tackle: begun (`0`).
const TACKLE_BEGUN: i16 = 0;

/// A tackle that reached the ball (`1`).
const TACKLE_BALL: i16 = 1;

/// A good tackle: the ball won clear of its holder (`TS_GOOD_TACKLE`).
const TACKLE_GOOD: i16 = 2;

/// The direction bits a turn is measured in.
const DIRECTION_MASK: i16 = 7;

/// A turn of half the compass: the tackle goes straight on.
const HALF_TURN: i16 = 4;

/// The distance (squared) beyond which the ball's former holder is clear of the tackler.
const CLEAR_DISTANCE: i32 = 32;

/// The ball distance (squared) from which the opponent counts as on the ball.
const ON_THE_BALL: i32 = 9;

/// The ball distance (squared) beyond which a fall is no foul.
const FOUL_DISTANCE: i32 = 800;

/// A player's tackling timer while the computer tackles (`0xFFFF`).
const COMPUTER_TACKLING: u16 = 0xFFFF;

/// How long a human's tackler lies down, by his tackling skill (`_kPlayerTacklingDownTime`).
const PLAYER_DOWN_TIME: [i16; 8] = [30, 27, 24, 21, 18, 15, 12, 9];

/// How long the computer's tackler lies down (`_kComputerTacklingDownTime`).
const COMPUTER_DOWN_TIME: [i16; 8] = [3; 8];

/// The chance of a tackle's injury by the game's length, of a byte
/// (`_kTackleInjuryProbability`).
const INJURY_CHANCE: [u8; 4] = [48, 28, 20, 14];

/// The same for a player already injured (`_kTackleInjuryProbabilityAlreadyInjured`).
const INJURY_CHANCE_INJURED: [u8; 4] = [96, 57, 41, 28];

/// The chances of each injury's severity, of 64 (`_kInjuryLevels`).
const INJURY_LEVELS: [u8; 7] = [42, 7, 5, 4, 3, 2, 1];

/// The same for a player already injured (`_kInjuryLevelAlreadyInjured`).
const INJURY_LEVELS_INJURED: [u8; 7] = [14, 15, 12, 9, 7, 5, 2];

/// How long an injury of each severity takes to recover from (`_kInjuryRecoveryTime`).
const RECOVERY_TIME: [i16; 8] = [0, 60, 70, 80, 90, 100, 110, 130];

/// An injury's severity's step, in the injuries' byte (`0x20`).
const SEVERITY_STEP: u16 = 0x20;

/// The injuries' byte's severity bits (`0xE0`).
const SEVERITY_BITS: u16 = 0xE0;

/// The shift of a severity to its index.
const SEVERITY_SHIFT: u32 = 5;

/// A draw's bits that pick a severity (`& 0x3F`).
const SEVERITY_DRAW: u16 = 0x3F;

/// A draw's bits that let a training match's tackle injure (`& 3`: a quarter).
const TRAINING_DRAW: u16 = 3;

/// How long a tackled player lies down (`0x32`).
const TACKLED_DOWN: i8 = 0x32;

/// The goalkeeper's ordinal.
const GOALKEEPER_ORDINAL: u16 = 1;

/// The pitch's area where a foul counts: x from 81 to 590, y from 129 to 769.
const PITCH_X: std::ops::RangeInclusive<i16> = 81..=590;

/// See [`PITCH_X`].
const PITCH_Y: std::ops::RangeInclusive<i16> = 129..=769;

/// The penalty areas' width: x from 193 to 478.
const PENALTY_AREA_X: std::ops::RangeInclusive<i16> = 193..=478;

/// The top penalty area's lowest y.
const TOP_PENALTY_Y: i16 = 216;

/// The bottom penalty area's highest y.
const BOTTOM_PENALTY_Y: i16 = 682;

/// The goals' middle, across.
const GOAL_X: i16 = 336;

/// The top goal's line.
const TOP_GOAL_Y: i16 = 129;

/// The bottom goal's line.
const BOTTOM_GOAL_Y: i16 = 769;

/// A draw below which a card is red (`< 32`).
const RED_DRAW: u16 = 32;

/// The tick's bits a card's chance is drawn from (`(tick & 0x1E) >> 1`).
const CARD_TICK_BITS: u16 = 0x1E;

/// A draw's bits the borderline foul is taken with (`& 0xFF`, below 16).
const BORDERLINE_DRAW: u16 = 0xFF;

/// See [`BORDERLINE_DRAW`].
const BORDERLINE_CHANCE: u16 = 16;

/// A team's statistics' word of its fouls (`TeamStatisticsData.foulsConceded`).
const STATS_FOULS: usize = 2;

/// The top team's penalty spot.
const TOP_PENALTY_SPOT: (i16, i16) = (336, 187);

/// The bottom team's penalty spot.
const BOTTOM_PENALTY_SPOT: (i16, i16) = (336, 711);

/// The players' turn flags at the top team's penalty (`0x83`).
const TOP_PENALTY_TURNS: u8 = 0x83;

/// At the bottom team's penalty (`0x38`).
const BOTTOM_PENALTY_TURNS: u8 = 0x38;

/// At a free kick or a foul (`0xFF`).
const FOUL_TURNS: u8 = 0xFF;

/// The free kicks' band for the top team: y from 216 below 331.
const TOP_FREE_KICK_Y: std::ops::Range<i16> = 216..331;

/// The free kicks' band for the bottom team: y from 567 to 682.
const BOTTOM_FREE_KICK_Y: std::ops::RangeInclusive<i16> = 567..=682;

/// The free kicks' columns' right edges, left to right.
const FREE_KICK_COLUMNS: [i16; 6] = [153, 261, 309, 362, 410, 518];

/// The top team's free kicks by column, left to right.
const TOP_FREE_KICKS: [GameState; 7] = [
    GameState::FreeKickLeft1,
    GameState::FreeKickLeft2,
    GameState::FreeKickLeft3,
    GameState::FreeKickCenter,
    GameState::FreeKickRight1,
    GameState::FreeKickRight2,
    GameState::FreeKickRight3,
];

/// The bottom team's, mirrored.
const BOTTOM_FREE_KICKS: [GameState; 7] = [
    GameState::FreeKickRight3,
    GameState::FreeKickRight2,
    GameState::FreeKickRight1,
    GameState::FreeKickCenter,
    GameState::FreeKickLeft3,
    GameState::FreeKickLeft2,
    GameState::FreeKickLeft1,
];

/// The break's camera mode after a foul (`-1`).
const FOUL_BREAK_CAMERA: u16 = 0xFFFF;

/// The camera's direction after the top team's foul (up) and the bottom's (down).
const TOP_FOUL_CAMERA: u16 = 0;

/// See [`TOP_FOUL_CAMERA`].
const BOTTOM_FOUL_CAMERA: u16 = 4;

/// A goalkeeper's catch: his direction for the top team (down) and the bottom's (up).
const TOP_KEEPER_FACING: i16 = 4;

/// See [`TOP_KEEPER_FACING`].
const BOTTOM_KEEPER_FACING: i16 = 0;

/// How long a catch holds the goalkeeper.
const CATCH_DOWN: i8 = 15;

/// The goalkeeper's speed as he catches (`_kGoalkeeperCatchSpeed`).
const CATCH_SPEED: i16 = 0x0300;

/// The y a catch's destination is kept within: from 137, below 761.
const CATCH_Y_MIN: i16 = 137;

/// See [`CATCH_Y_MIN`].
const CATCH_Y_MAX: i16 = 761;

/// A tackler's speed (`_kPlayerTacklingSpeed`).
const TACKLING_SPEED: i16 = 0x0700;

/// How long a tackle lasts: until it ends (`0xFF`: the original's own value, overwriting the
/// style's and the fasterTackle player's).
const TACKLING_DOWN: i8 = -1;

/// Why a tackle cannot be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TackleError {
    /// A team pointer (the opponents, a record, the statistics) is no team.
    #[error("a team pointer is no team")]
    NoTeam,
    /// A player pointer upstream reads through is the -1 sentinel.
    #[error("a player pointer is the -1 sentinel")]
    SentinelPlayer,
    /// A direction is none of the 8 (upstream reads past its table).
    #[error("direction {0} is none of the 8")]
    NoDirection(i16),
    /// A player's ordinal is no place of his team's 16.
    #[error("player ordinal {0} is no place of a team's 16")]
    NoPlace(i16),
    /// A skill or the game's length is past its table.
    #[error("{0} is past its table")]
    PastTable(i32),
    /// An animation cannot be set.
    #[error(transparent)]
    Anim(#[from] AnimError),
    /// A card cannot be given.
    #[error(transparent)]
    Card(#[from] CardError),
    /// The referee cannot come.
    #[error(transparent)]
    Referee(#[from] RefereeError),
    /// The players cannot be stopped.
    #[error(transparent)]
    Stop(#[from] StopError),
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

/// The team of `pointer`.
fn side(pointer: Pointer<TeamSide>) -> Result<TeamSide, TackleError> {
    match pointer {
        Pointer::To(side) => Ok(side),
        Pointer::Null | Pointer::Sentinel => Err(TackleError::NoTeam),
    }
}

/// The squared distance between two points, as a long, wrapping.
fn distance((x, y): (i16, i16), (to_x, to_y): (i16, i16)) -> i32 {
    let dx = i32::from(x.wrapping_sub(to_x));
    let dy = i32::from(y.wrapping_sub(to_y));
    (dx * dx).wrapping_add(dy * dy)
}

/// `player`'s place.
fn place(state: &MatchState, player: SpriteId) -> (i16, i16) {
    let sprite = &state.sprites[player];
    (sprite.x.whole(), sprite.y.whole())
}

/// The ball's destination by `direction` from where it is.
fn ball_towards(state: &mut MatchState, direction: i16) -> Result<(), TackleError> {
    let (dx, dy) = usize::try_from(direction)
        .ok()
        .and_then(|index| BallDestTable::Default.deltas().get(index).copied())
        .ok_or(TackleError::NoDirection(direction))?;
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.dest_x = ball.x.whole().wrapping_add(dx);
    ball.dest_y = ball.y.whole().wrapping_add(dy);
    Ok(())
}

/// The direction a tackle sends the ball: the tackler's, an eighth towards the controls' turn.
fn tackle_direction(state: &MatchState, player: SpriteId, team: TeamSide) -> i16 {
    let facing = state.sprites[player].direction;
    let held = info(state, team).current_allowed_direction;
    let held = if held < 0 { facing } else { held };
    let turn = facing.wrapping_sub(held);
    let direction = if turn == 0 || turn & DIRECTION_MASK == HALF_TURN {
        facing
    } else if turn & DIRECTION_MASK < HALF_TURN {
        facing.wrapping_sub(1)
    } else {
        facing.wrapping_add(1)
    };
    direction & DIRECTION_MASK
}

/// Whether the opponents' controlled player, on the ball, is clear of the tackler: the tackle a
/// good one.
fn clear_of_the_tackler(
    state: &MatchState,
    player: SpriteId,
    opponents: TeamSide,
) -> Result<bool, TackleError> {
    match info(state, opponents).controlled_player {
        Pointer::Null => Ok(false),
        Pointer::Sentinel => Err(TackleError::SentinelPlayer),
        Pointer::To(holder) => Ok(state.sprites[holder].ball_distance >= ON_THE_BALL
            && distance(place(state, player), place(state, holder)) > CLEAR_DISTANCE),
    }
}

/// The ball tackled weakly by `player` of `team` (upstream `PlayerTackledTheBallWeak`): no pass
/// under way, the ball sent an eighth towards the controls' turn, half the tackler's speed taken
/// and half again given the ball; a good tackle when the opponent on the ball is clear.
///
/// # Errors
///
/// [`TackleError`] when the opponents are no team or their controlled player is the sentinel
/// (nothing changed).
pub fn player_tackled_the_ball_weak(
    state: &mut MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), TackleError> {
    let opponents = side(info(state, team).opponents_team)?;
    let good = clear_of_the_tackler(state, player, opponents)?;
    info_mut(state, team).pass_in_progress = 0;
    let direction = tackle_direction(state, player, team);
    info_mut(state, team).controlled_pl_direction = direction;
    ball_towards(state, direction)?;
    let sprite = &mut state.sprites[player];
    let half = sprite.speed >> 1;
    sprite.speed = sprite.speed.wrapping_sub(half) | 1;
    let speed = sprite.speed;
    sprite.tackle_state = if good { TACKLE_GOOD } else { TACKLE_BALL };
    state.sprites[SpriteId::Ball].speed = speed.wrapping_add(speed >> 1);
    play_kick_sample(state);
    reset_both_team_spin_timers(state);
    Ok(())
}

/// The ball tackled strongly by `player` of `team` (upstream `PlayerTackledTheBallStrong`): the
/// ball sent an eighth towards the controls' turn at the tackler's speed (a quarter more for a
/// human's), the tackler halved; a good tackle when the opponent on the ball is clear.
///
/// # Errors
///
/// As [`player_tackled_the_ball_weak`].
pub fn player_tackled_the_ball_strong(
    state: &mut MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), TackleError> {
    let opponents = side(info(state, team).opponents_team)?;
    let good = clear_of_the_tackler(state, player, opponents)?;
    let direction = tackle_direction(state, player, team);
    info_mut(state, team).controlled_pl_direction = direction;
    ball_towards(state, direction)?;
    let human = info(state, team).player_number != 0;
    let sprite = &mut state.sprites[player];
    let speed = sprite.speed.cast_unsigned();
    let ball_speed = if human {
        ((speed >> 2).wrapping_add(speed)).cast_signed()
    } else {
        sprite.speed
    };
    sprite.speed = (speed >> 1).cast_signed();
    sprite.tackle_state = if good { TACKLE_GOOD } else { TACKLE_BALL };
    state.sprites[SpriteId::Ball].speed = ball_speed;
    if good {
        dos_event(state, DosEvent::GoodTackle, false);
    }
    play_kick_sample(state);
    reset_both_team_spin_timers(state);
    Ok(())
}

/// How long `player` of `team` lies down after his tackle, by his tackling skill (upstream
/// `SetPlayerDowntimeAfterTackle`): a human's longer the less skilled, the computer's short.
///
/// # Errors
///
/// [`TackleError`] when his record or skill is not upstream's (nothing changed).
pub fn set_player_downtime_after_tackle(
    state: &mut MatchState,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), TackleError> {
    let (record, place) = player_record(state, player, team)
        .map_err(|_| TackleError::NoPlace(state.sprites[player].player_ordinal))?;
    let skill = game(state, record).players[place].tackling;
    let table = if state.sprites[player].tackling_timer.cast_unsigned() == COMPUTER_TACKLING {
        &COMPUTER_DOWN_TIME
    } else {
        &PLAYER_DOWN_TIME
    };
    let down = usize::try_from(skill)
        .ok()
        .and_then(|skill| table.get(skill))
        .copied()
        .ok_or(TackleError::PastTable(i32::from(skill)))?;
    let [low, _] = down.to_le_bytes();
    state.sprites[player].player_down_timer = low.cast_signed();
    Ok(())
}

/// The game record of `team`.
fn game(state: &MatchState, team: TeamSide) -> &openswos_hil_resource::TeamGame {
    match team {
        TeamSide::Top => &state.teams.top_team_in_game,
        TeamSide::Bottom => &state.teams.bottom_team_in_game,
    }
}

/// `player` of `team` tackled (upstream `PlayerTackled`): while his team may still lose one (in
/// training, a quarter of the time), injured by a draw against the game's length's chance
/// (higher for one already injured), its severity drawn, his injuries' worst kept, his recovery
/// time set, his team's quota counted; then down, his fall animated.
///
/// # Errors
///
/// [`TackleError`] when his record, the game's length or his animation is past upstream's tables.
pub fn player_tackled(
    state: &mut MatchState,
    rules: &MatchRules,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), TackleError> {
    let ordinal = state.sprites[player].player_ordinal;
    let mut injurable = !rules.training || rand(state, rules) & TRAINING_DRAW == 0;
    let team_one = info(state, team).team_number == 1;
    if injurable && *super::allowed_injuries(state, team_one) == 0 {
        injurable = false;
    }
    if injurable {
        let record = side(info(state, team).in_game_team)?;
        let place = usize::from(ordinal.cast_unsigned().wrapping_sub(1));
        let injuries = game(state, record)
            .players
            .get(place)
            .ok_or(TackleError::NoPlace(ordinal))?
            .injuries_bitfield;
        let injured = u16::from(injuries.cast_unsigned()) & SEVERITY_BITS == SEVERITY_STEP;
        let chances = if injured {
            &INJURY_CHANCE_INJURED
        } else {
            &INJURY_CHANCE
        };
        let chance = *chances
            .get(usize::from(rules.game_length))
            .ok_or(TackleError::PastTable(i32::from(rules.game_length)))?;
        let [roll, _] = rand(state, rules).to_le_bytes();
        if roll < chance {
            let levels = if injured {
                &INJURY_LEVELS_INJURED
            } else {
                &INJURY_LEVELS
            };
            let mut roll = rand(state, rules) & SEVERITY_DRAW;
            let mut severity = SEVERITY_STEP;
            for &level in levels {
                if roll.to_le_bytes()[0] < level {
                    break;
                }
                roll = roll.wrapping_sub(u16::from(level));
                severity += SEVERITY_STEP;
            }
            let [severity_byte, _] = severity.to_le_bytes();
            let human = info(state, team).player_number != 0;
            let record_player = match record {
                TeamSide::Top => &mut state.teams.top_team_in_game.players[place],
                TeamSide::Bottom => &mut state.teams.bottom_team_in_game.players[place],
            };
            record_player.is_injured = 1;
            if severity_byte > record_player.injuries_bitfield.cast_unsigned() {
                record_player.injuries_bitfield = severity_byte.cast_signed();
            }
            dos_event(state, DosEvent::Injury, human);
            let index = usize::from((severity & SEVERITY_BITS) >> SEVERITY_SHIFT);
            state.sprites[player].injury_level = RECOVERY_TIME[index];
            let quota = super::allowed_injuries(state, team_one);
            *quota = quota.wrapping_sub(1);
        }
    }
    let sprite = &mut state.sprites[player];
    sprite.player_state = u8::from(PlayerState::Tackled);
    sprite.player_down_timer = TACKLED_DOWN;
    set_player_animation_table(state, AnimTable::PlayerTackled, player)?;
    Ok(())
}

/// What a foul gives: a card's colour, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Booking {
    /// A yellow card.
    Yellow,
    /// A red card.
    Red,
    /// No card.
    None,
}

/// The card a foul by `player` of `team` on `victim` draws (upstream's `PlayerTacklingTestFoul`
/// after the foul is counted): none in training; in a penalty area at the card's chance, a red
/// one a draw in 8; outside them, a last man's foul (the victim nearer the goal than the
/// tackler's team-mates) a yellow a draw in 8 and a red otherwise, any other at the card's
/// chance as in a penalty area.
fn booking(
    state: &mut MatchState,
    rules: &MatchRules,
    (player, victim): (SpriteId, SpriteId),
    team: TeamSide,
) -> Result<Booking, TackleError> {
    if rules.training {
        return Ok(Booking::None);
    }
    let (x, y) = place(state, victim);
    let in_area = PENALTY_AREA_X.contains(&x)
        && PITCH_Y.contains(&y)
        && match team {
            TeamSide::Top => y <= TOP_PENALTY_Y,
            TeamSide::Bottom => y >= BOTTOM_PENALTY_Y,
        };
    if !in_area {
        let goal = (
            GOAL_X,
            match team {
                TeamSide::Top => TOP_GOAL_Y,
                TeamSide::Bottom => BOTTOM_GOAL_Y,
            },
        );
        let Pointer::To(first) = info(state, team).sprites_table else {
            return Err(TackleError::NoTeam);
        };
        let squad = first.players().ok_or(TackleError::NoTeam)?;
        let mut nearest = (victim, distance((x, y), goal));
        for mate in squad {
            let sprite = &state.sprites[mate];
            if sprite.sent_away != 0
                || sprite.player_ordinal.cast_unsigned() == GOALKEEPER_ORDINAL
                || mate == player
            {
                continue;
            }
            let reach = distance(place(state, mate), goal);
            if reach <= nearest.1 {
                nearest = (mate, reach);
            }
        }
        if nearest.0 == victim {
            return Ok(if rand(state, rules) < RED_DRAW {
                Booking::Yellow
            } else {
                Booking::Red
            });
        }
    }
    let chance = ((state.clock.current_game_tick & CARD_TICK_BITS) >> 1).cast_signed();
    if chance >= rules.card_chance {
        return Ok(Booking::None);
    }
    Ok(if rand(state, rules) < RED_DRAW {
        Booking::Red
    } else {
        Booking::Yellow
    })
}

/// A tackle by `player` of `team` tested for a foul (upstream `PlayerTacklingTestFoul`): on the
/// opponents' controlled player within reach, the tackler slowed (a goalkeeper only slows him);
/// on the pitch, the victim tackled; near the ball, a foul unless the tackle won the ball cleanly
/// or came from the side (one in 16 of those with the more fouls tweak); counted, its card drawn
/// and given (the referee comes), the restart given.
///
/// # Errors
///
/// [`TackleError`] when a pointer, a record or a table is not upstream's.
pub fn player_tackling_test_foul(
    state: &mut MatchState,
    (rules, style): (&MatchRules, &dyn GameStyle),
    player: SpriteId,
    team: TeamSide,
) -> Result<(), TackleError> {
    let opponents = side(info(state, team).opponents_team)?;
    let victim = match info(state, opponents).controlled_player {
        Pointer::Null => return Ok(()),
        Pointer::Sentinel => return Err(TackleError::SentinelPlayer),
        Pointer::To(victim) => victim,
    };
    if distance(place(state, player), place(state, victim)) > CLEAR_DISTANCE {
        return Ok(());
    }
    let slow = |state: &mut MatchState| {
        let sprite = &mut state.sprites[player];
        sprite.speed = ((sprite.speed.cast_unsigned() >> 1) >> 1).cast_signed() | 1;
    };
    if state.sprites[victim].player_ordinal.cast_unsigned() == GOALKEEPER_ORDINAL {
        slow(state);
        return Ok(());
    }
    let (x, y) = place(state, victim);
    if !PITCH_X.contains(&x) || !PITCH_Y.contains(&y) {
        return Ok(());
    }
    slow(state);
    player_tackled(state, rules, victim, opponents)?;
    if state.sprites[victim].ball_distance > FOUL_DISTANCE {
        return Ok(());
    }
    let tackle = state.sprites[player].tackle_state;
    if tackle != TACKLE_BEGUN {
        if tackle == TACKLE_GOOD {
            dos_event(state, DosEvent::DangerousPlay, false);
            return Ok(());
        }
        let turn = state.sprites[player]
            .direction
            .wrapping_sub(state.sprites[victim].direction);
        if !(-1..=1).contains(&turn)
            && (!rules.more_fouls || rand(state, rules) & BORDERLINE_DRAW >= BORDERLINE_CHANCE)
        {
            return Ok(());
        }
    }
    let stats = side(info(state, team).team_stats)?;
    let fouls = &mut super::stats(state, stats)[STATS_FOULS];
    *fouls = fouls.wrapping_add(1);
    let given = match booking(state, rules, (player, victim), team)? {
        Booking::Yellow => try_booking_the_player(state, rules, (player, team))?,
        Booking::Red => try_sending_off_the_player(state, rules, (player, team))?,
        Booking::None => Card::NotEligible,
    };
    test_foul_for_penalty_and_free_kick(state, (rules, style), victim, team)?;
    if given == Card::Given {
        activate_referee(state, rules)?;
    }
    Ok(())
}

/// The restart a foul by `team` on `victim` gives (upstream `TestFoulForPenaltyAndFreeKick`),
/// unless play is stopped: the whistle; a penalty in the team's own penalty area, a free kick
/// by its column in the band before it, a foul elsewhere; play stopped, the opponents the last
/// team to play, the players stopped, the camera still. Faithful to the original: the check of
/// a team forced to the left behind a value never set is left out.
///
/// # Errors
///
/// [`TackleError`] when the players cannot be stopped or the opponents are no team.
pub fn test_foul_for_penalty_and_free_kick(
    state: &mut MatchState,
    (rules, style): (&MatchRules, &dyn GameStyle),
    victim: SpriteId,
    team: TeamSide,
) -> Result<(), TackleError> {
    if PlayState::of_word(state.flow.game_state_pl) == Some(PlayState::Stopped) {
        return Ok(());
    }
    let opponents = info(state, team).opponents_team;
    play_foul_whistle_sample(state);
    let (x, y) = place(state, victim);
    let (camera, spot, turns, in_area, in_band, free_kicks) = match team {
        TeamSide::Top => (
            TOP_FOUL_CAMERA,
            TOP_PENALTY_SPOT,
            TOP_PENALTY_TURNS,
            y <= TOP_PENALTY_Y,
            TOP_FREE_KICK_Y.contains(&y),
            &TOP_FREE_KICKS,
        ),
        TeamSide::Bottom => (
            BOTTOM_FOUL_CAMERA,
            BOTTOM_PENALTY_SPOT,
            BOTTOM_PENALTY_TURNS,
            y >= BOTTOM_PENALTY_Y,
            BOTTOM_FREE_KICK_Y.contains(&y),
            &BOTTOM_FREE_KICKS,
        ),
    };
    state.camera.camera_direction = camera;
    let flow = &mut state.flow;
    flow.break_camera_mode = FOUL_BREAK_CAMERA;
    if in_area && PENALTY_AREA_X.contains(&x) {
        flow.game_state = u16::from(u8::from(GameState::Penalty));
        state.ball.player_turn_flags = turns;
        (flow.foul_xcoordinate, flow.foul_ycoordinate) =
            (spot.0.cast_unsigned(), spot.1.cast_unsigned());
        play_penalty(state, rules);
    } else {
        dos_event(state, DosEvent::Foul, false);
        let restart = if in_band {
            let column = FREE_KICK_COLUMNS
                .iter()
                .position(|&edge| x < edge)
                .unwrap_or(FREE_KICK_COLUMNS.len());
            free_kicks[column]
        } else {
            GameState::Foul
        };
        let flow = &mut state.flow;
        flow.game_state = u16::from(u8::from(restart));
        state.ball.player_turn_flags = FOUL_TURNS;
        (flow.foul_xcoordinate, flow.foul_ycoordinate) = (x.cast_unsigned(), y.cast_unsigned());
    }
    let flow = &mut state.flow;
    flow.game_state_pl = PlayState::Stopped.word();
    state.ball.last_team_played_before_break = opponents;
    flow.stoppage_timer_total = 0;
    flow.stoppage_timer_active = 0;
    stop_all_players(state, style)?;
    state.camera.camera_xvelocity = 0;
    state.camera.camera_yvelocity = 0;
    Ok(())
}

/// Goalkeeper `keeper` of `team` catching the ball (upstream `GoalkeeperCaughtTheBall`): facing
/// out of his goal, not diving, his catch animated, held, running at his catch's speed to where
/// the ball lands (its y kept off the goal lines).
///
/// # Errors
///
/// [`TackleError::Anim`] when his catch has no frames (nothing changed).
pub fn goalkeeper_caught_the_ball(
    state: &mut MatchState,
    keeper: SpriteId,
    team: TeamSide,
) -> Result<(), TackleError> {
    let before = state.sprites[keeper].direction;
    state.sprites[keeper].direction = match team {
        TeamSide::Top => TOP_KEEPER_FACING,
        TeamSide::Bottom => BOTTOM_KEEPER_FACING,
    };
    if let Err(error) = set_player_animation_table(state, AnimTable::GoalieCatchingBall, keeper) {
        state.sprites[keeper].direction = before;
        return Err(error.into());
    }
    info_mut(state, team).goalkeeper_diving_left = 0;
    let (land_x, land_y) = (
        state.ball.ball_next_ground_x.cast_signed(),
        state.ball.ball_next_yground_y.cast_signed(),
    );
    let sprite = &mut state.sprites[keeper];
    sprite.player_state = u8::from(PlayerState::GoalieCatchingBall);
    sprite.player_down_timer = CATCH_DOWN;
    sprite.speed = CATCH_SPEED;
    sprite.dest_x = land_x;
    sprite.dest_y = land_y.clamp(CATCH_Y_MIN, CATCH_Y_MAX);
    Ok(())
}

/// `player` of `team` beginning a sliding tackle in direction `pressed` (upstream
/// `PlayerBeginTackling`): facing it, his controls' direction too; his tackle animated, at the
/// tackling speed towards its destination, his tackle's timer started.
///
/// # Errors
///
/// [`TackleError`] when the direction is none of the 8 or his tackle has no frames.
pub fn player_begin_tackling(
    state: &mut MatchState,
    pressed: i16,
    player: SpriteId,
    team: TeamSide,
) -> Result<(), TackleError> {
    let (dx, dy) = usize::try_from(pressed)
        .ok()
        .and_then(|index| BallDestTable::Default.deltas().get(index).copied())
        .ok_or(TackleError::NoDirection(pressed))?;
    let before = state.sprites[player].direction;
    state.sprites[player].direction = pressed;
    if let Err(error) = set_player_animation_table(state, AnimTable::PlTackling, player) {
        state.sprites[player].direction = before;
        return Err(error.into());
    }
    info_mut(state, team).controlled_pl_direction = pressed;
    let sprite = &mut state.sprites[player];
    sprite.tackle_state = TACKLE_BEGUN;
    sprite.player_state = u8::from(PlayerState::Tackling);
    sprite.player_down_timer = TACKLING_DOWN;
    sprite.dest_x = sprite.x.whole().wrapping_add(dx);
    sprite.dest_y = sprite.y.whole().wrapping_add(dy);
    sprite.speed = TACKLING_SPEED;
    sprite.tackling_timer = 0;
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_game_style::Amiga50Hz;
    use openswos_math::Fixed;

    use super::*;
    use crate::match_engine::portable::SpritesTableSlot;
    use crate::match_engine::sprites::TEAM_PLAYERS;

    /// A state of both teams' records, tables and opponents, players of team 1 and 2.
    fn the_game() -> MatchState {
        let mut state = MatchState::default();
        for (team, slot, number) in [(TeamSide::Top, 0, 1), (TeamSide::Bottom, TEAM_PLAYERS, 2)] {
            let other = match team {
                TeamSide::Top => TeamSide::Bottom,
                TeamSide::Bottom => TeamSide::Top,
            };
            let info = info_mut(&mut state, team);
            info.in_game_team = Pointer::To(team);
            info.sprites_table = Pointer::To(SpritesTableSlot(slot));
            info.opponents_team = Pointer::To(other);
            info.team_stats = Pointer::To(team);
            info.team_number = number;
        }
        for slot in 0..2 * TEAM_PLAYERS {
            let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
            sprite.team_number = if slot < TEAM_PLAYERS { 1 } else { 2 };
            sprite.player_ordinal = i16::try_from(slot % TEAM_PLAYERS + 1).expect("11");
        }
        state
    }

    #[test]
    fn a_weak_tackle_turns_the_ball_an_eighth_and_shares_the_speed() {
        let mut state = the_game();
        let player = SpriteId::Team1Player5;
        state.sprites[player].direction = 2;
        state.sprites[player].speed = 0x400;
        state.teams.top_team_data.current_allowed_direction = 1;
        state.teams.top_team_data.pass_in_progress = 1;
        assert_eq!(
            player_tackled_the_ball_weak(&mut state, player, TeamSide::Top),
            Ok(())
        );
        assert_eq!(state.teams.top_team_data.controlled_pl_direction, 1);
        assert_eq!(state.teams.top_team_data.pass_in_progress, 0);
        assert_eq!(state.sprites[player].speed, 0x201);
        assert_eq!(state.sprites[SpriteId::Ball].speed, 0x301);
        assert_eq!(state.sprites[SpriteId::Ball].dest_x, 1000);
        assert_eq!(state.sprites[player].tackle_state, TACKLE_BALL);
    }

    #[test]
    fn a_tackler_lies_down_by_his_skill() {
        let mut state = the_game();
        let player = SpriteId::Team1Player3;
        state.teams.top_team_in_game.players[2].tackling = 7;
        assert_eq!(
            set_player_downtime_after_tackle(&mut state, player, TeamSide::Top),
            Ok(())
        );
        assert_eq!(state.sprites[player].player_down_timer, 9);
        state.sprites[player].tackling_timer = -1;
        assert_eq!(
            set_player_downtime_after_tackle(&mut state, player, TeamSide::Top),
            Ok(())
        );
        assert_eq!(state.sprites[player].player_down_timer, 3, "the computer's");
        state.teams.top_team_in_game.players[2].tackling = 8;
        assert_eq!(
            set_player_downtime_after_tackle(&mut state, player, TeamSide::Top),
            Err(TackleError::PastTable(8))
        );
    }

    #[test]
    fn a_tackled_player_is_injured_by_a_low_draw() {
        let mut state = the_game();
        let victim = SpriteId::Team2Player6;
        state.bench.team2_num_allowed_injuries = 1;
        let rules = MatchRules {
            fixed_random: Some(0),
            ..MatchRules::default()
        };
        assert_eq!(
            player_tackled(&mut state, &rules, victim, TeamSide::Bottom),
            Ok(())
        );
        let record = &state.teams.bottom_team_in_game.players[5];
        assert_eq!((record.is_injured, record.injuries_bitfield), (1, 0x20));
        assert_eq!(state.sprites[victim].injury_level, RECOVERY_TIME[1]);
        assert_eq!(state.bench.team2_num_allowed_injuries, 0);
        assert_eq!(
            state.sprites[victim].player_state,
            u8::from(PlayerState::Tackled)
        );
        let high = MatchRules {
            fixed_random: Some(48),
            ..rules
        };
        state.bench.team2_num_allowed_injuries = 1;
        state.teams.bottom_team_in_game.players[5].is_injured = 0;
        state.teams.bottom_team_in_game.players[5].injuries_bitfield = 0;
        assert_eq!(
            player_tackled(&mut state, &high, victim, TeamSide::Bottom),
            Ok(())
        );
        assert_eq!(
            state.teams.bottom_team_in_game.players[5].is_injured, 0,
            "48 of 48"
        );
    }

    #[test]
    fn a_foul_in_the_area_gives_a_penalty_and_elsewhere_a_free_kick() {
        let mut state = the_game();
        state.flow.game_state_pl = PlayState::InProgress.word();
        let victim = SpriteId::Team2Player9;
        state.sprites[victim].x = Fixed::from_parts(300, 0);
        state.sprites[victim].y = Fixed::from_parts(200, 0);
        let both = (&MatchRules::default(), &Amiga50Hz as &dyn GameStyle);
        assert_eq!(
            test_foul_for_penalty_and_free_kick(&mut state, both, victim, TeamSide::Top),
            Ok(())
        );
        assert_eq!(
            state.flow.game_state,
            u16::from(u8::from(GameState::Penalty))
        );
        assert_eq!(
            (state.flow.foul_xcoordinate, state.flow.foul_ycoordinate),
            (336, 187)
        );
        assert_eq!(state.flow.game_state_pl, PlayState::Stopped.word());
        assert_eq!(
            state.ball.last_team_played_before_break,
            Pointer::To(TeamSide::Bottom)
        );
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.sprites[victim].x = Fixed::from_parts(100, 0);
        state.sprites[victim].y = Fixed::from_parts(300, 0);
        assert_eq!(
            test_foul_for_penalty_and_free_kick(&mut state, both, victim, TeamSide::Top),
            Ok(())
        );
        assert_eq!(
            state.flow.game_state,
            u16::from(u8::from(GameState::FreeKickLeft1))
        );
        assert_eq!(state.flow.foul_xcoordinate, 100);
    }

    #[test]
    fn a_tackle_begins_towards_its_direction() {
        let mut state = the_game();
        let player = SpriteId::Team1Player7;
        state.sprites[player].x = Fixed::from_parts(200, 0);
        assert_eq!(
            player_begin_tackling(&mut state, 2, player, TeamSide::Top),
            Ok(())
        );
        let sprite = &state.sprites[player];
        assert_eq!(
            (sprite.direction, sprite.dest_x, sprite.speed),
            (2, 1200, TACKLING_SPEED)
        );
        assert_eq!(sprite.player_state, u8::from(PlayerState::Tackling));
        assert_eq!(
            player_begin_tackling(&mut state, 8, player, TeamSide::Top),
            Err(TackleError::NoDirection(8))
        );
    }
}
