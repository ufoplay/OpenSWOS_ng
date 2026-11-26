//! `openswos_core::match_engine::update_players` against upstream's src/update_players.c, and
//! `player_positioning` against src/player_positioning.c, run on a random match state on both
//! sides: a team's players' frame with each player in a state of his own (tackling, tackled,
//! rolling injured, heading, throwing in, a goalkeeper diving, catching or claiming, down,
//! booked, celebrating) or a role (the goalkeeper, the controlled player, the receiver, the
//! others), the ball at the edges the sections act at, the restarts' places by their tables
//! and the tactics, the substitution, the booking, the timers; the tactics' place of a player
//! without the ball. Cases ours refuses are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state};
use openswos_common::ByteReader;
use openswos_core::match_engine::game_types::{GameState, PlayState, PlayerState};
use openswos_core::match_engine::input::Controls as InputControls;
use openswos_core::match_engine::player_positioning::{
    TACTICS_SLOTS, TacticsTable, set_player_with_no_ball_destination,
};
use openswos_core::match_engine::portable::{Pointer, ShotChance, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::records::TeamInfo;
use openswos_core::match_engine::rules::{GAME_PICTURES, MatchRules, PictureWidths};
use openswos_core::match_engine::sound::Cue;
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_core::match_engine::team_control::update_and_apply_team_controls;
use openswos_core::match_engine::update_players::update_players;
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{AudioCall, MatchFn, TACTICS_RECORD};
use openswos_tac_resource::TeamTactics;
use proptest::prelude::*;

/// The players' states, the normal one most often.
const STATES: [(u32, PlayerState); 15] = [
    (12, PlayerState::Normal),
    (2, PlayerState::Tackling),
    (2, PlayerState::Tackled),
    (1, PlayerState::GoalieCatchingBall),
    (2, PlayerState::ThrowIn),
    (2, PlayerState::GoalieDivingHigh),
    (2, PlayerState::GoalieDivingLow),
    (2, PlayerState::StaticHeading),
    (2, PlayerState::JumpHeading),
    (1, PlayerState::Down),
    (1, PlayerState::GoalieClaimed),
    (1, PlayerState::Booked),
    (1, PlayerState::RollingInjured),
    (1, PlayerState::Sad),
    (1, PlayerState::Happy),
];

/// The down timers' edges: run out, the throw's frame, a dive's hold and get-up, a jump's.
const DOWN_TIMERS: [i8; 21] = [
    1, 2, 3, 17, 18, 19, 20, 37, 38, 39, 41, 42, 43, 44, 59, 60, 61, 62, 75, 76, -1,
];

/// The ball distances' edges the sections act at.
const DISTANCES: [i32; 22] = [
    0, 32, 33, 64, 65, 72, 73, 128, 129, 512, 513, 2048, 2049, 2116, 2117, 2450, 2451, 3200, 3201,
    5000, 5001, -1,
];

/// The ball's heights' edges.
const HEIGHTS: [i16; 14] = [0, 4, 5, 8, 9, 12, 13, 15, 16, 17, 18, 20, 21, 30];

/// The ball's vertical speeds' edges (16.16): a loose ball's.
const DELTA_ZS: [i32; 6] = [-0x8001, -0x8000, 0, 1, 0x8000, 0x8001];

/// The x edges the sections act at: the pitch's, the boxes', the goals'.
const XS: [i16; 26] = [
    72, 73, 79, 80, 182, 183, 192, 193, 265, 273, 275, 290, 296, 305, 336, 366, 375, 381, 396, 398,
    406, 478, 488, 489, 592, 598,
];

/// The y edges the sections act at: the goal lines', the boxes', the middle's.
const YS: [i16; 28] = [
    120, 121, 127, 129, 132, 137, 158, 159, 161, 206, 216, 217, 226, 227, 449, 450, 671, 672, 682,
    692, 739, 740, 761, 766, 769, 771, 777, 778,
];

/// A goalkeeper's box's x edges: the box's, the area's, the goal's.
const BOX_XS: [i16; 11] = [193, 194, 272, 273, 295, 336, 376, 398, 399, 477, 478];

/// The ball's depths into a box from its goal line: the line, the area's edge, the box's.
const BOX_DEPTHS: [i16; 9] = [0, 1, 8, 28, 29, 30, 86, 87, 88];

/// The shot's line's x edges.
const STRIKE_XS: [u16; 6] = [294, 295, 336, 376, 377, 0xFFFF];

/// The stoppage timer's edges at the restart's wait for the computer: the styles' 50 and 55.
const STOPPAGE_EDGES: [u16; 6] = [49, 50, 51, 54, 55, 56];

/// The controlled player's ball distances' edges: very close, close.
const CONTROL_DISTANCES: [i32; 4] = [0, 32, 33, 72];

/// The pitch's edges a controlled player's run stops at: x across, y along.
const RUN_EDGE_XS: [i16; 6] = [78, 79, 80, 591, 592, 593];

/// See [`RUN_EDGE_XS`].
const RUN_EDGE_YS: [i16; 6] = [126, 127, 128, 770, 771, 772];

/// A team-mate's ball distances' edges: on the ball, the support's.
const MATE_DISTANCES: [i32; 4] = [71, 72, 73, 3200];

/// The directions a held one is drawn from, a draw's bits to them.
const HELD_DIRECTIONS: u8 = 8;

/// A draw's shift to the direction the ball was controlled in.
const CONTROL_SHIFT: u32 = 3;

/// A draw's bit for whether the controlled player was very close to the ball before.
const WAS_CLOSE_BIT: u8 = 0x40;

/// A draw's shift to the ball's low height, and the heights drawn.
const HEIGHT_SHIFT: u32 = 4;

/// See [`HEIGHT_SHIFT`].
const LOW_HEIGHTS: u8 = 6;

/// The spin timer's frames drawn for the opponents.
const SPIN_FRAMES: u8 = 10;

/// The throw-ins' states, from the first.
const THROW_INS: u8 = 6;

/// A throw-in's taker's down timers: none, his throw's last frame, the ball's frame, about it.
const THROW_TIMERS: [i8; 6] = [0, 0, 1, 18, 19, 20];

/// The receivers' x on the pitch.
const RECEIVER_X: (i16, i16) = (81, 590);

/// The receiver's ball distances' edges: on the ball, very close, the support's.
const RECEIVER_DISTANCES: [i32; 6] = [0, 32, 33, 3199, 3200, 3201];

/// The camera's directions as the receiver takes control out of play: the last, none.
const CAMERA_EDGES: [u16; 4] = [0, 7, 8, 0xFFFF];

/// The ball's areas' edges: the first, the last, past them, the mirrored wrap.
const AREA_EDGES: [u16; 4] = [0, 34, 35, 0xFFFF];

/// A full direction's byte.
const FULL_TURN: i16 = 0xFF;

/// The goal lines' y, the upper and the lower.
const GOAL_LINES: (i16, i16) = (129, 769);

/// The pitch's middle across.
const MIDDLE_X: i16 = 336;

/// The booked player's place from the foul: to its right.
const BOOKED_OFFSET: i16 = 21;

/// The injury level of a player carried off.
const CARRIED_OFF: i16 = -2;

/// The fixed random draws at the full-time reaction's edge.
const REACTION_DRAWS: [u8; 4] = [0, 64, 65, 255];

/// What a case focuses on: the section the drawn state rarely reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    /// Nothing: the state as drawn.
    Free,
    /// The goalkeeper in play in his own half, the ball in his box.
    Keeper,
    /// The round robin's player booked.
    Booking,
    /// The round robin's player substituted.
    Substitution,
    /// The round robin's player still at full time.
    Reaction,
    /// The round robin's player at a restart, out of play.
    Restart,
    /// The goalkeeper diving in play, the ball by him.
    Dive,
    /// The round robin's defender by his tactics at a free kick's distance from the foul.
    FreeKick,
    /// The goalkeeper at a close shot: the finisher's chance against him, the tick at its edge.
    Shot,
    /// The goalkeeper at a far shot: a slow, low ball nobody has.
    FarShot,
    /// A human's receiver of a long or spun pass, or the goalkeeper receiving at his area's edge.
    PassAssist,
    /// The controlled player on the ball: his held direction at the pitch's edges, his fire.
    Controlled,
    /// The receiver taking control out of play, a throw-in's taker or the keeper holding the ball.
    BreakReceiver,
    /// A throw-in's taker: his wind-up, his aim by the held direction, his throw by the fire.
    ThrowIn,
}

/// A focus's draws: the round robin's player (by his place, 1 to 10), the ball's place in the
/// box, the keeper's offset from it, the shot's line, whether the player is at his spot, the
/// substitution's stage, the fixed draw, a dive's level with the ball and its frames left, a
/// foul's offset from the player's place.
type FocusDraw = (
    u16,
    (i16, i16),
    Option<(i16, i16)>,
    u16,
    bool,
    u16,
    u8,
    bool,
    (i16, i8),
    (i16, i16),
    ShotDraw,
);

/// A shot's draws: the finisher's skill, the keeper's, the tick's offset from the chance, the
/// finisher's place, the opponents' pass timer; an edge's index; the pass's angle's index, its
/// kind's bits.
type ShotDraw = ((i8, i8, u16, u16, i16), (usize, usize, u8));

/// A shot's chance to beat the keeper in 16, by the finisher's skill less his from -7 (upstream
/// `_goalScoredChances`).
const GOAL_CHANCES: [u16; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0];

/// The offset of the finisher's skill less the keeper's into [`GOAL_CHANCES`].
const SKILL_OFFSET: i8 = 7;

/// The tick's bits of a shot's chance, and their shift.
const CHANCE_BITS: u16 = 0xF;

/// See [`CHANCE_BITS`].
const CHANCE_SHIFT: u32 = 1;

/// The ball's x on its way to the goal: its line's edges at the goal.
const SHOT_XS: [i16; 5] = [294, 295, 336, 376, 377];

/// The ball's speed along the pitch towards the goal at a shot, in pixels a frame, the slowest
/// and the drawn steps over it.
const SHOT_PACE: i32 = 2;

/// See [`SHOT_PACE`].
const SHOT_PACES: u8 = 4;

/// A pixel, 16.16.
const PIXEL: i32 = 0x1_0000;

/// The keeper's ball distances' edges at a close shot, and at a far one.
const SHOT_DISTANCES: [i32; 8] = [0, 127, 128, 129, 511, 512, 2048, 2049];

/// See [`SHOT_DISTANCES`].
const FAR_DISTANCES: [i32; 4] = [2049, 4999, 5000, 5001];

/// The ball's speeds' edges at a far shot, and at a pass.
const FAR_SPEEDS: [i16; 4] = [0, 511, 512, 513];

/// See [`FAR_SPEEDS`].
const PASS_SPEEDS: [i16; 4] = [511, 512, 1535, 1536];

/// The ball's heights' edges at a shot.
const SHOT_HEIGHTS: [i16; 4] = [11, 12, 13, 16];

/// The opponents' pass timers' edges at a shot.
const PASS_TIMERS: [i16; 3] = [21, 22, 23];

/// The pass's angles' edges off the receiver's facing.
const PASS_ANGLES: [i16; 12] = [0, 3, 4, 5, 63, 64, 65, 191, 192, 193, 251, 252];

/// A receiving keeper's place's edges: across, and along from his goal line.
const KEEPER_AREA_XS: [i16; 4] = [202, 203, 468, 469];

/// See [`KEEPER_AREA_XS`].
const KEEPER_AREA_DEPTHS: [i16; 4] = [75, 76, 77, 78];

/// A dive's frames left past its get-up.
const DIVE_FRAMES: [i8; 5] = [61, 62, 63, 70, 75];

/// A foul's offsets from a defender's place at a free kick's distance's edges.
const FOUL_OFFSETS: [(i16, i16); 8] = [
    (65, 0),
    (64, 0),
    (66, 0),
    (0, -65),
    (33, 56),
    (-39, 52),
    (-16, -63),
    (-17, 63),
];

fn focus() -> impl Strategy<Value = (Focus, FocusDraw)> {
    (
        prop_oneof![
            4 => Just(Focus::Free),
            4 => Just(Focus::Keeper),
            1 => Just(Focus::Booking),
            1 => Just(Focus::Substitution),
            1 => Just(Focus::Reaction),
            2 => Just(Focus::Restart),
            2 => Just(Focus::Dive),
            1 => Just(Focus::FreeKick),
            3 => Just(Focus::Shot),
            2 => Just(Focus::FarShot),
            2 => Just(Focus::PassAssist),
            3 => Just(Focus::Controlled),
            2 => Just(Focus::BreakReceiver),
            2 => Just(Focus::ThrowIn),
        ],
        (
            1u16..TEAM_PLAYERS,
            (
                prop::sample::select(BOX_XS.to_vec()),
                prop::sample::select(BOX_DEPTHS.to_vec()),
            ),
            prop_oneof![1 => Just(None), 3 => (-20i16..=20, -20i16..=20).prop_map(Some)],
            prop::sample::select(STRIKE_XS.to_vec()),
            any::<bool>(),
            prop_oneof![Just(1u16), Just(2u16), Just(0xFFFFu16)],
            prop::sample::select(REACTION_DRAWS.to_vec()),
            prop::bool::weighted(0.8),
            (-9i16..=9, prop::sample::select(DIVE_FRAMES.to_vec())),
            prop::sample::select(FOUL_OFFSETS.to_vec()),
            (
                (
                    0i8..8,
                    0i8..8,
                    0u16..3,
                    0u16..TEAM_PLAYERS,
                    prop::sample::select(PASS_TIMERS.to_vec()),
                ),
                (0usize..4, 0usize..PASS_ANGLES.len(), any::<u8>()),
            ),
        ),
    )
}

/// `team`'s goalkeeper in play in his own half, the ball in his box at `(box_x, depth)` from his
/// goal line, he at `offset` from it (else on his line), his roles cleared.
fn keeper_scene(
    state: &mut MatchState,
    team: TeamSide,
    (box_x, depth): (i16, i16),
    offset: Option<(i16, i16)>,
) -> SpriteId {
    state.flow.game_state_pl = PlayState::InProgress.word();
    state.penalties.playing_penalties = 0;
    let goal_y = match team {
        TeamSide::Top => GOAL_LINES.0 + depth,
        TeamSide::Bottom => GOAL_LINES.1 - depth,
    };
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.x = Fixed::from_parts(box_x, 0);
    ball.y = Fixed::from_parts(goal_y, 0);
    let keeper = of(team, 0);
    let (x, y) = offset.map_or((MIDDLE_X, goal_y), |(dx, dy)| (box_x + dx, goal_y + dy));
    let sprite = &mut state.sprites[keeper];
    sprite.x = Fixed::from_parts(x, 0);
    sprite.y = Fixed::from_parts(y, 0);
    let held = info(state, team);
    for role in [&mut held.controlled_player, &mut held.pass_to_player] {
        if *role == Pointer::To(keeper) {
            *role = Pointer::Null;
        }
    }
    held.goalkeeper_playing = 0;
    if state.ball.last_player_played == Pointer::To(keeper) {
        state.ball.last_player_played = Pointer::Null;
    }
    keeper
}

/// A shot's ball: at `height`, heading straight for the team's goal at a drawn pace, last
/// played by the opponents.
fn shot_ball(state: &mut MatchState, team: TeamSide, height: i16, bits: u8) {
    let pace = (SHOT_PACE + i32::from(bits % SHOT_PACES)) * PIXEL;
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.delta_x = Fixed::from_raw(0);
    ball.delta_y = Fixed::from_raw(match team {
        TeamSide::Top => -pace,
        TeamSide::Bottom => pace,
    });
    ball.z = Fixed::from_parts(height, 0);
    state.ball.last_team_played = Pointer::To(other(team));
    info(state, team).player_has_ball = 0;
}

/// The countdown before the round robin's step that reaches the player at `place`.
fn round_robin_before(place: u16) -> i16 {
    let countdown = i16::try_from(TEAM_PLAYERS - 1 - place).expect("a place");
    (countdown + i16::try_from(TEAM_PLAYERS - 1).expect("11"))
        % i16::try_from(TEAM_PLAYERS).expect("11")
}

/// `team`'s player at `place` left to the others' update: normal, none of the team's roles.
fn of_no_role(state: &mut MatchState, team: TeamSide, place: u16) -> SpriteId {
    let player = of(team, place);
    let sprite = &mut state.sprites[player];
    sprite.player_state = u8::from(PlayerState::Normal);
    sprite.sent_away = 0;
    let held = info(state, team);
    for role in [&mut held.controlled_player, &mut held.pass_to_player] {
        if *role == Pointer::To(player) {
            *role = Pointer::Null;
        }
    }
    held.update_player_index = round_robin_before(place);
    player
}

/// The case's focus set on `state`, the fixed random draw it needs.
fn set_focus(
    state: &mut MatchState,
    (team, tactics): (TeamSide, &TacticsTable),
    (focus, drawn): (Focus, FocusDraw),
) -> Option<u8> {
    let (place, (box_x, depth), offset, strike, at_spot, stage, draw, normal, dive, foul, shot) =
        drawn;
    let ((finishing, goalkeeping, tick_offset, finisher, pass_timer), (edge, angle, bits)) = shot;
    match focus {
        Focus::Free => None,
        Focus::Keeper => {
            state.flow.strike_dest_x = strike;
            let keeper = keeper_scene(state, team, (box_x, depth), offset);
            if normal {
                state.sprites[keeper].player_state = u8::from(PlayerState::Normal);
            }
            None
        }
        Focus::Booking => {
            let player = of_no_role(state, team, place);
            state.referee.booked_player = Pointer::To(player);
            if at_spot {
                let flow = &state.flow;
                let (x, y) = (
                    flow.foul_xcoordinate.cast_signed() + BOOKED_OFFSET,
                    flow.foul_ycoordinate.cast_signed(),
                );
                let sprite = &mut state.sprites[player];
                sprite.x = Fixed::from_parts(x, 0);
                sprite.y = Fixed::from_parts(y, 0);
            }
            None
        }
        Focus::Substitution => {
            let player = of_no_role(state, team, place);
            let bench = &mut state.bench;
            bench.substitute_in_progress = stage;
            bench.substituted_pl_sprite = Pointer::To(player);
            let (x, y) = (
                bench.substituted_pl_dest_x.cast_signed(),
                bench.substituted_pl_dest_y.cast_signed(),
            );
            let sprite = &mut state.sprites[player];
            if at_spot {
                sprite.x = Fixed::from_parts(x, 0);
                sprite.y = Fixed::from_parts(y, 0);
            }
            if !normal {
                sprite.injury_level = CARRIED_OFF;
            }
            if offset.is_some() {
                sprite.delta_x = Fixed::from_raw(0);
                sprite.delta_y = Fixed::from_raw(0);
            }
            None
        }
        Focus::Reaction => {
            let player = of_no_role(state, team, place);
            state.flow.game_state_pl = PlayState::Stopped.word();
            state.flow.game_state = u16::from(u8::from(GameState::GameEnded));
            state.penalties.playing_penalties = 0;
            state.ball.winning_team_ptr = Pointer::To(if at_spot { team } else { other(team) });
            let sprite = &mut state.sprites[player];
            sprite.delta_x = Fixed::from_raw(0);
            sprite.delta_y = Fixed::from_raw(0);
            Some(draw)
        }
        Focus::Restart => {
            let player = of_no_role(state, team, place);
            state.flow.game_state_pl = PlayState::Stopped.word();
            state.sprites[player].sent_away = 0;
            if normal {
                state.penalties.playing_penalties = 0;
            }
            None
        }
        Focus::Dive => {
            state.flow.game_state_pl = PlayState::InProgress.word();
            let keeper = of(team, 0);
            let held = info(state, team);
            held.field_46 = 0;
            held.goalkeeper_diving_right = 0;
            let (level, frames) = dive;
            let sprite = &mut state.sprites[keeper];
            sprite.player_state = u8::from(if normal {
                PlayerState::GoalieDivingHigh
            } else {
                PlayerState::GoalieDivingLow
            });
            sprite.player_down_timer = frames;
            let (x, y) = (sprite.x.whole(), sprite.y.whole());
            let across = offset.map_or(0, |(dx, _)| dx);
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.x = Fixed::from_parts(x.wrapping_add(across), 0);
            ball.y = Fixed::from_parts(y.wrapping_add(level), 0);
            let speed = i32::try_from(ball.delta_y.raw().unsigned_abs().clamp(1, 0x4_0000))
                .expect("a speed");
            ball.delta_y = Fixed::from_raw(match team {
                TeamSide::Top => -speed,
                TeamSide::Bottom => speed,
            });
            None
        }
        Focus::FreeKick => {
            let player = of_no_role(state, team, place);
            state.flow.game_state_pl = PlayState::Stopped.word();
            state.flow.game_state = u16::from(u8::from(GameState::KeeperHoldsBall));
            state.penalties.playing_penalties = 0;
            state.ball.last_team_played_before_break = Pointer::To(other(team));
            state.referee.booked_player = Pointer::Null;
            state.bench.substitute_in_progress = 0;
            let mut placed = state.clone();
            if set_player_with_no_ball_destination(&mut placed, tactics, (player, team), (0, 0))
                .is_ok()
            {
                let sprite = &placed.sprites[player];
                let (x, y) = if at_spot {
                    (MIDDLE_X, sprite.dest_y.wrapping_add(foul.1.signum()))
                } else {
                    (
                        sprite.dest_x.wrapping_add(foul.0),
                        sprite.dest_y.wrapping_add(foul.1),
                    )
                };
                state.flow.foul_xcoordinate = x.cast_unsigned();
                state.flow.foul_ycoordinate = y.cast_unsigned();
            }
            None
        }
        Focus::Shot => {
            let shot_x = SHOT_XS[usize::from(bits) % SHOT_XS.len()];
            let keeper = keeper_scene(state, team, (shot_x, depth), offset);
            shot_ball(state, team, SHOT_HEIGHTS[edge], bits);
            let sprite = &mut state.sprites[keeper];
            sprite.player_state = u8::from(PlayerState::Normal);
            sprite.ball_distance =
                SHOT_DISTANCES[(usize::from(bits) + edge) % SHOT_DISTANCES.len()];
            info(state, team).goalkeeper_saved_comment_timer = -i16::from(at_spot);
            let opponents = other(team);
            let them = info(state, opponents);
            them.fire_pressed = 1;
            them.player_has_ball = i16::from(normal);
            them.pass_kick_timer = pass_timer;
            them.last_heading_tackling_player = Pointer::To(of(opponents, finisher));
            let record = match team {
                TeamSide::Top => &mut state.teams.top_team_in_game,
                TeamSide::Bottom => &mut state.teams.bottom_team_in_game,
            };
            record.players[usize::from(finisher)].finishing = finishing;
            record.players[0].goalie_skill = goalkeeping;
            let index = usize::try_from(finishing - goalkeeping + SKILL_OFFSET).expect("a chance");
            let bits = (GOAL_CHANCES[index] + tick_offset)
                .saturating_sub(1)
                .min(CHANCE_BITS);
            let tick = &mut state.clock.current_game_tick;
            *tick = *tick & !(CHANCE_BITS << CHANCE_SHIFT) | bits << CHANCE_SHIFT;
            None
        }
        Focus::FarShot => {
            let shot_x = SHOT_XS[usize::from(bits) % SHOT_XS.len()];
            let keeper = keeper_scene(state, team, (shot_x, depth), offset);
            shot_ball(state, team, SHOT_HEIGHTS[edge], bits);
            state.sprites[SpriteId::Ball].speed = FAR_SPEEDS[edge];
            let sprite = &mut state.sprites[keeper];
            sprite.player_state = u8::from(PlayerState::Normal);
            sprite.ball_distance = FAR_DISTANCES[usize::from(bits) % FAR_DISTANCES.len()];
            info(state, other(team)).player_has_ball = 0;
            None
        }
        Focus::PassAssist => {
            state.flow.game_state_pl = PlayState::InProgress.word();
            let receiver = if normal {
                of_no_role(state, team, place)
            } else {
                let at = (
                    KEEPER_AREA_XS[edge],
                    KEEPER_AREA_DEPTHS[usize::from(bits) % 4],
                );
                let keeper = keeper_scene(state, team, at, Some((0, 0)));
                state.sprites[keeper].player_state = u8::from(PlayerState::Normal);
                keeper
            };
            let held = info(state, team);
            held.player_number = 1;
            held.pass_to_player = Pointer::To(receiver);
            held.passing_to_player = 1;
            held.long_pass = i16::from(bits & 1 != 0);
            held.long_spin_pass = i16::from(bits & 2 != 0);
            held.left_spin = i16::from(bits & 4 != 0);
            held.right_spin = i16::from(bits & 8 != 0);
            let sprite = &mut state.sprites[receiver];
            let (x, y) = (sprite.x.whole(), sprite.y.whole());
            let facing = i16::from(bits);
            sprite.full_direction = facing;
            sprite.ball_distance = RECEIVER_DISTANCES[angle % RECEIVER_DISTANCES.len()];
            let (dest_x, dest_y) = (x.wrapping_add(offset.map_or(5, |(dx, _)| dx)), y + 5);
            let held = info(state, team);
            held.ball_x = dest_x;
            held.ball_y = dest_y;
            let mate = of(team, (place % (TEAM_PLAYERS - 1)) + 1);
            if mate != receiver {
                info(state, team).controlled_player = Pointer::To(mate);
                state.sprites[mate].ball_distance = MATE_DISTANCES[edge];
            }
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.speed = PASS_SPEEDS[edge];
            ball.direction = i16::from(bits >> 5) - i16::from(at_spot);
            ball.full_direction = (facing + PASS_ANGLES[angle]) & FULL_TURN;
            if !normal {
                ball.z = Fixed::from_parts(0, 0);
            }
            None
        }
        Focus::Controlled => {
            let player = of(team, place);
            let human = normal;
            let held = info(state, team);
            held.controlled_player = Pointer::To(player);
            held.player_number = i16::from(human);
            held.reset_controls = 0;
            held.current_allowed_direction = i16::from(bits % HELD_DIRECTIONS);
            held.ball_controlling_player_direction =
                i16::from((bits >> CONTROL_SHIFT) % HELD_DIRECTIONS);
            held.prev_pl_very_close_to_ball = i8::from(bits & WAS_CLOSE_BIT != 0);
            held.won_the_ball_timer = 0;
            held.shooting = 0;
            let fire = edge.cast_signed() - 1;
            held.quick_fire = i8::from(fire == 0);
            held.normal_fire = i8::from(fire == 1);
            held.fire_this_frame = i8::from(fire > 1);
            if at_spot {
                held.pass_to_player = Pointer::Null;
            }
            let receiver = held.pass_to_player;
            let sprite = &mut state.sprites[player];
            sprite.player_state = u8::from(PlayerState::Normal);
            sprite.z = Fixed::from_parts(0, 0);
            let distance = CONTROL_DISTANCES[angle % CONTROL_DISTANCES.len()];
            sprite.ball_distance = distance;
            if at_spot {
                sprite.x = Fixed::from_parts(RUN_EDGE_XS[usize::from(bits) % RUN_EDGE_XS.len()], 0);
                sprite.y = Fixed::from_parts(RUN_EDGE_YS[angle % RUN_EDGE_YS.len()], 0);
            }
            let (x, y) = (sprite.x.whole(), sprite.y.whole());
            if let Pointer::To(receiver) = receiver
                && receiver != player
            {
                state.sprites[receiver].ball_distance = distance + i32::from(tick_offset) - 1;
            }
            let ball = &mut state.sprites[SpriteId::Ball];
            ball.x = Fixed::from_parts(x, 0);
            ball.y = Fixed::from_parts(y, 0);
            ball.z = Fixed::from_parts(i16::from((bits >> HEIGHT_SHIFT) % LOW_HEIGHTS), 0);
            let them = info(state, other(team));
            them.spin_timer = i16::from(bits % SPIN_FRAMES);
            them.player_has_ball = i16::from(at_spot);
            None
        }
        Focus::BreakReceiver => {
            state.flow.game_state_pl = PlayState::Stopped.word();
            state.ball.last_team_played_before_break = Pointer::To(team);
            let keeper_holds = edge == 0;
            let receiver = if keeper_holds {
                state.flow.game_state = u16::from(u8::from(GameState::KeeperHoldsBall));
                of(team, 0)
            } else {
                state.flow.game_state = u16::from(u8::from(GameState::ThrowInForwardRight))
                    + u16::from(bits % THROW_INS);
                of(team, place)
            };
            let held = info(state, team);
            held.pass_to_player = Pointer::To(receiver);
            if held.controlled_player == Pointer::To(receiver) {
                held.controlled_player = Pointer::Null;
            }
            let sprite = &mut state.sprites[receiver];
            sprite.player_state = u8::from(PlayerState::Normal);
            sprite.ball_distance = if normal { 0 } else { 1 };
            let x = RUN_EDGE_XS[usize::from(bits) % RUN_EDGE_XS.len()]
                .clamp(RECEIVER_X.0, RECEIVER_X.1);
            sprite.x = Fixed::from_parts(x, 0);
            sprite.y = Fixed::from_parts(GOAL_LINES.0 + depth, 0);
            state.camera.camera_direction = CAMERA_EDGES[angle % CAMERA_EDGES.len()];
            None
        }
        Focus::ThrowIn => {
            state.flow.game_state_pl = PlayState::Stopped.word();
            state.flow.game_state =
                u16::from(u8::from(GameState::ThrowInForwardRight)) + u16::from(bits % THROW_INS);
            state.bench.substitute_in_progress = 0;
            state.bench.in_substitutes_menu = u16::from(edge == 3 && at_spot);
            let taker = of(team, place);
            let held = info(state, team);
            held.player_number = i16::from(normal);
            held.current_allowed_direction = if at_spot {
                -1
            } else {
                i16::from((bits >> CONTROL_SHIFT) % HELD_DIRECTIONS)
            };
            let fire = edge.cast_signed() - 1;
            held.quick_fire = i8::from(fire == 0);
            held.normal_fire = i8::from(fire == 1);
            let sprite = &mut state.sprites[taker];
            sprite.player_state = u8::from(PlayerState::ThrowIn);
            sprite.player_down_timer = THROW_TIMERS[angle % THROW_TIMERS.len()];
            sprite.direction = i16::from(bits % HELD_DIRECTIONS);
            None
        }
    }
}

/// The game's states, the play's restarts and ends.
fn game_state() -> impl Strategy<Value = u16> {
    prop_oneof![
        6 => 0u16..=31,
        1 => Just(u16::from(u8::from(GameState::Penalty))),
        2 => Just(PlayState::InProgress.word()),
        1 => any::<u16>(),
    ]
}

/// A team's player by his place in its table, or none.
fn who() -> impl Strategy<Value = Option<u16>> {
    prop_oneof![1 => Just(None), 3 => (0u16..TEAM_PLAYERS).prop_map(Some)]
}

/// The sprite of `team`'s player at `place`.
fn of(team: TeamSide, place: u16) -> SpriteId {
    let first = match team {
        TeamSide::Top => 0,
        TeamSide::Bottom => TEAM_PLAYERS,
    };
    SpriteId::at_slot(first + place).expect("a player")
}

/// The pointer to `team`'s player `who`.
fn pointer(who: Option<u16>, team: TeamSide) -> Pointer<SpriteId> {
    who.map_or(Pointer::Null, |place| Pointer::To(of(team, place)))
}

/// The other team.
fn other(team: TeamSide) -> TeamSide {
    match team {
        TeamSide::Top => TeamSide::Bottom,
        TeamSide::Bottom => TeamSide::Top,
    }
}

/// The match info of `team`.
fn info(state: &mut MatchState, team: TeamSide) -> &mut TeamInfo {
    match team {
        TeamSide::Top => &mut state.teams.top_team_data,
        TeamSide::Bottom => &mut state.teams.bottom_team_data,
    }
}

/// A player as drawn: his state, his down timer, his tackling timer, his ball distance, his
/// place (near the ball, at an edge, anywhere), moving, his picture, his injury, his cards,
/// sent off, heading, his tackle's state, his direction, his destination's reach, his ordinal,
/// his height.
type Player = (
    (PlayerState, i8, i16, i32),
    (u8, (i16, i16), bool, i16, (usize, usize)),
    (i16, i16, bool, bool, bool),
    (i16, i16, i16, i16),
);

fn player() -> impl Strategy<Value = Player> {
    let states: Vec<_> = STATES
        .iter()
        .map(|&(weight, state)| (weight, Just(state)))
        .collect();
    (
        (
            prop::strategy::Union::new_weighted(states),
            prop_oneof![3 => prop::sample::select(DOWN_TIMERS.to_vec()), 1 => any::<i8>()],
            prop_oneof![3 => -3i16..=3, 1 => any::<i16>()],
            prop_oneof![3 => prop::sample::select(DISTANCES.to_vec()), 1 => 0i32..6000],
        ),
        (
            0u8..3,
            (-12i16..=12, -12i16..=12),
            any::<bool>(),
            prop_oneof![6 => 833i16..=1000, 2 => 0i16..1220, 1 => -1i16..=0, 1 => any::<i16>()],
            (0usize..XS.len(), 0usize..YS.len()),
        ),
        (
            prop_oneof![3 => Just(0i16), 1 => Just(-2i16), 1 => 1i16..=40],
            prop_oneof![4 => Just(0i16), 1 => Just(-1i16)],
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.2),
            prop::bool::weighted(0.2),
        ),
        (
            prop_oneof![30 => 0i16..8, 1 => any::<i16>()],
            prop_oneof![2 => Just(0i16), 1 => 1i16..=2],
            prop_oneof![30 => 1i16..=11, 1 => any::<i16>()],
            prop_oneof![6 => Just(0i16), 1 => 1i16..=20],
        ),
    )
}

/// A team as drawn: a human's, its fires, its held direction, its controls reset, its controlled
/// player, its
/// receiver, its kicker, its last header or tackler; its flags; its timers; its tactics, its
/// round robin, its keeper's table.
type Team = (
    (bool, (bool, bool, bool, bool), i16, bool),
    (Option<u16>, Option<u16>, Option<u16>, Option<u16>),
    (bool, bool, (bool, bool), (bool, bool)),
    (i16, i16, i16, (bool, bool, bool, bool)),
    (u8, i16, u8, (bool, bool, (i16, i16))),
);

fn team() -> impl Strategy<Value = Team> {
    (
        (
            any::<bool>(),
            (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()),
            prop_oneof![10 => Just(-1i16), 15 => 0i16..8, 1 => any::<i16>()],
            prop::bool::weighted(0.1),
        ),
        (who(), who(), who(), who()),
        (
            prop::bool::weighted(0.3),
            prop::bool::weighted(0.2),
            (prop::bool::weighted(0.2), prop::bool::weighted(0.2)),
            (prop::bool::weighted(0.2), prop::bool::weighted(0.3)),
        ),
        (
            prop_oneof![2 => Just(0i16), 1 => -6i16..=6],
            prop_oneof![1 => Just(0i16), 1 => 1i16..=30],
            prop_oneof![2 => Just(0i16), 1 => 1i16..=13],
            (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()),
        ),
        (
            0u8..18,
            prop_oneof![3 => 0i16..=10, 1 => any::<i16>()],
            0u8..9,
            (
                prop::bool::weighted(0.3),
                prop::bool::weighted(0.3),
                (300i16..=500, 120i16..=780),
            ),
        ),
    )
}

/// A tactics record's cells' bytes: after its name, 10 players' 35.
const CELLS: std::ops::Range<usize> = 9..359;

/// The shift of a cell's column, the columns on the pitch, a cell's row's bits.
const COLUMN_SHIFT: u32 = 4;

/// See [`COLUMN_SHIFT`].
const COLUMNS: u8 = 15;

/// See [`COLUMN_SHIFT`].
const ROW_BITS: u8 = 0xF;

/// A tactics record's byte of its ball-out-of-play tactics.
const BALL_OUT_OF_PLAY: usize = 369;

/// The tactic slots, as a byte.
const SLOTS: u8 = 18;

/// The pictures' widths' bits drawn, and the narrowest.
const WIDTH_BITS: i16 = 0x1F;

/// See [`WIDTH_BITS`].
const NARROWEST: i16 = 4;

/// The match's tactics drawn from `seed`: every cell's column on the pitch, its ball-out-of-play
/// tactics a slot; ours and upstream's records.
fn tactics(seed: u64) -> (TacticsTable, [[u8; TACTICS_RECORD]; TACTICS_SLOTS]) {
    let mut word = seed | 1;
    let mut next = || {
        word ^= word << 13;
        word ^= word >> 7;
        word ^= word << 17;
        word.to_le_bytes()[0]
    };
    let records: [[u8; TACTICS_RECORD]; TACTICS_SLOTS] = std::array::from_fn(|_| {
        let mut record = [0; TACTICS_RECORD];
        for (at, byte) in record.iter_mut().enumerate() {
            let drawn = next();
            *byte = if CELLS.contains(&at) {
                ((drawn >> COLUMN_SHIFT) % COLUMNS) << COLUMN_SHIFT | drawn & ROW_BITS
            } else if at == BALL_OUT_OF_PLAY {
                drawn % SLOTS
            } else {
                drawn
            };
        }
        record
    });
    let table =
        TacticsTable(records.map(|record| {
            TeamTactics::read(&mut ByteReader::new(&record)).expect("a tactics record")
        }));
    (table, records)
}

/// The game's pictures' widths drawn from `seed`.
fn pictures(seed: u16) -> PictureWidths {
    let mut widths = [0; GAME_PICTURES];
    for (at, width) in (0i16..).zip(widths.iter_mut()) {
        *width = (at.wrapping_mul(seed.cast_signed()) & WIDTH_BITS) + NARROWEST;
    }
    PictureWidths(widths)
}

/// The match as drawn: the play, the restart, the break's state, a shoot-out, a penalty, the
/// last to play; the ball; the clock; the restart's foul and place; the substitution; the
/// booking; the end.
type Game = (
    (u16, u16, u16, (bool, bool, u16)),
    ((i16, i16), i16, (i32, i32), (i16, i16, i16, i32)),
    (u16, u16, u16, u8),
    ((i16, i16), u16, (u16, u16), (u16, u16)),
    (u16, Option<u16>, (i16, i16), bool),
    (Option<u16>, u16, u16, Option<bool>),
    (u16, u16, bool, bool, bool),
);

fn game() -> impl Strategy<Value = Game> {
    (
        (
            prop_oneof![3 => Just(PlayState::InProgress.word()), 2 => Just(PlayState::Stopped.word()), 1 => any::<u16>()],
            game_state(),
            prop_oneof![3 => 0u16..=31, 1 => any::<u16>()],
            (
                prop::bool::weighted(0.1),
                prop::bool::weighted(0.1),
                prop_oneof![45u16..=60, any::<u16>()],
            ),
        ),
        (
            prop_oneof![
                2 => (prop::sample::select(XS.to_vec()), prop::sample::select(YS.to_vec())),
                1 => (60i16..=610, 110i16..=790),
            ],
            prop_oneof![3 => prop::sample::select(HEIGHTS.to_vec()), 1 => any::<i16>()],
            (
                prop_oneof![2 => Just(0i32), 2 => -0x3_0000i32..=0x3_0000, 1 => any::<i32>()],
                prop_oneof![2 => Just(0i32), 2 => -0x2_0000i32..=0x2_0000, 1 => any::<i32>()],
            ),
            (
                prop_oneof![1 => Just(0i16), 2 => 0i16..=2500, 1 => any::<i16>()],
                prop_oneof![20 => -1i16..8, 1 => any::<i16>()],
                prop_oneof![20 => 0i16..256, 1 => any::<i16>()],
                prop_oneof![
                    2 => prop::sample::select(DELTA_ZS.to_vec()),
                    1 => -0x4_0000i32..=0x4_0000,
                    1 => any::<i32>(),
                ],
            ),
        ),
        (
            any::<u16>(),
            any::<u16>(),
            prop_oneof![0u16..=8, Just(0xFFFFu16), any::<u16>()],
            any::<u8>(),
        ),
        (
            (60i16..=610, 110i16..=790),
            prop_oneof![3 => 0u16..35, 1 => any::<u16>()],
            (
                prop_oneof![0u16..40, any::<u16>()],
                prop_oneof![0u16..40, any::<u16>()],
            ),
            (
                prop_oneof![290u16..=380, any::<u16>()],
                prop_oneof![
                    prop::sample::select(STOPPAGE_EDGES.to_vec()),
                    40u16..=70,
                    any::<u16>()
                ],
            ),
        ),
        (
            prop_oneof![4 => Just(0u16), 1 => Just(1u16), 1 => Just(2u16), 1 => Just(0xFFFFu16)],
            who(),
            (60i16..=610, 110i16..=790),
            any::<bool>(),
        ),
        (
            prop_oneof![3 => Just(None), 1 => (0u16..TEAM_PLAYERS).prop_map(Some)],
            prop_oneof![Just(2u16), 0u16..5],
            0u16..4,
            prop_oneof![Just(None), any::<bool>().prop_map(Some)],
        ),
        (
            prop_oneof![0u16..30, any::<u16>()],
            any::<u16>(),
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
        ),
    )
}

/// `state`'s teams the game's: their tables, opponents, numbers, records and statistics; their
/// players' teams and ordinals; their records' skills.
fn the_game(state: &mut MatchState) {
    for (team, number) in [(TeamSide::Top, 1), (TeamSide::Bottom, 2)] {
        let first = match team {
            TeamSide::Top => 0,
            TeamSide::Bottom => TEAM_PLAYERS,
        };
        let held = info(state, team);
        held.sprites_table = Pointer::To(SpritesTableSlot(first));
        held.opponents_team = Pointer::To(other(team));
        held.team_number = number;
        held.in_game_team = Pointer::To(team);
        held.team_stats = Pointer::To(team);
        for (place, ordinal) in (0..TEAM_PLAYERS).zip(1i16..) {
            let sprite = &mut state.sprites[of(team, place)];
            sprite.team_number = number;
            sprite.player_ordinal = ordinal;
        }
    }
    for record in [
        &mut state.teams.top_team_in_game,
        &mut state.teams.bottom_team_in_game,
    ] {
        for player in &mut record.players {
            for skill in [
                &mut player.passing,
                &mut player.shooting,
                &mut player.heading,
                &mut player.tackling,
                &mut player.ball_control,
                &mut player.speed,
                &mut player.finishing,
                &mut player.goalie_skill,
            ] {
                *skill = skill.rem_euclid(8);
            }
        }
    }
}

/// A place or destination drawn anywhere, kept within [`SPAN`] from [`SPAN_START`]: no two of
/// the frame's points a word's range apart, where upstream's difference is undefined (its
/// absolute value of -32768).
fn bounded(at: i16) -> i16 {
    at.rem_euclid(SPAN) + SPAN_START
}

/// See [`bounded`].
const SPAN: i16 = 3000;

/// See [`bounded`].
const SPAN_START: i16 = -1000;

/// `team`'s player at `place` set as drawn, by the ball at `ball`.
fn set_player(
    state: &mut MatchState,
    (team, place): (TeamSide, u16),
    drawn: &Player,
    ball: (i16, i16),
) {
    let (
        (player_state, down, tackling, distance),
        (at, near, moving, picture, (edge_x, edge_y)),
        (injury, cards, away, heading, tackle_state),
        (direction, reached, ordinal, height),
    ) = *drawn;
    let sprite = &mut state.sprites[of(team, place)];
    sprite.player_state = u8::from(player_state);
    sprite.player_down_timer = down;
    sprite.tackling_timer = tackling;
    sprite.ball_distance = distance;
    let (x, y) = match at {
        0 => (ball.0.wrapping_add(near.0), ball.1.wrapping_add(near.1)),
        1 => (XS[edge_x], YS[edge_y]),
        _ => (bounded(sprite.x.whole()), bounded(sprite.y.whole())),
    };
    sprite.dest_x = bounded(sprite.dest_x);
    sprite.dest_y = bounded(sprite.dest_y);
    sprite.x = Fixed::from_parts(x, 0);
    sprite.y = Fixed::from_parts(y, 0);
    if !moving {
        sprite.delta_x = Fixed::from_raw(0);
        sprite.delta_y = Fixed::from_raw(0);
    }
    sprite.image_index = picture;
    sprite.injury_level = injury;
    sprite.cards = cards;
    sprite.sent_away = i16::from(away);
    sprite.heading = i16::from(heading);
    sprite.tackle_state = i16::from(tackle_state);
    sprite.direction = direction;
    sprite.dest_reached_state = reached;
    sprite.z = Fixed::from_parts(height, 0);
    if ordinal != 1 && place > 0 && !(1..=11).contains(&ordinal) {
        sprite.player_ordinal = ordinal;
    }
}

/// `team`'s info set as drawn.
fn set_team(state: &mut MatchState, team: TeamSide, drawn: &Team) {
    let (
        (human, (quick, normal, pressed, this_frame), direction, reset),
        (controlled, receiver, kicker, header),
        (shooting, keeper_playing, (diving_left, diving_right), (reached, passing)),
        (comment, pass_kick, won, (long, long_spin, left, right)),
        (tactics, round, table, (very_close, prev_very_close, ball_at)),
    ) = *drawn;
    let held = info(state, team);
    held.player_number = i16::from(human);
    held.reset_controls = i16::from(reset);
    held.quick_fire = i8::from(quick);
    held.normal_fire = i8::from(normal);
    held.fire_pressed = i8::from(pressed);
    held.fire_this_frame = i8::from(this_frame);
    held.current_allowed_direction = direction;
    held.controlled_player = pointer(controlled, team);
    held.pass_to_player = pointer(receiver, team);
    held.passing_kicking_player = pointer(kicker, team);
    held.last_heading_tackling_player = pointer(header, team);
    held.shooting = i16::from(shooting);
    held.goalkeeper_playing = i16::from(keeper_playing);
    held.goalkeeper_diving_left = i16::from(diving_left);
    held.goalkeeper_diving_right = i16::from(diving_right);
    held.field_46 = if reached { 0x100 } else { 0 };
    held.passing_to_player = i16::from(passing);
    held.passing_ball = i16::from(!passing);
    held.goalkeeper_saved_comment_timer = comment;
    held.pass_kick_timer = pass_kick;
    held.won_the_ball_timer = won;
    held.long_pass = i16::from(long);
    held.long_spin_pass = i16::from(long_spin);
    held.left_spin = i16::from(left);
    held.right_spin = i16::from(right);
    held.tactics = i16::from(tactics);
    held.update_player_index = round;
    held.shot_chance_table = Pointer::To(if table == 8 {
        ShotChance::Outfield
    } else {
        ShotChance::Goalie(table)
    });
    held.pl_very_close_to_ball = i8::from(very_close);
    held.prev_pl_very_close_to_ball = i8::from(prev_very_close);
    held.ball_x = ball_at.0;
    held.ball_y = ball_at.1;
    held.spin_timer = if long { -1 } else { comment.rem_euclid(10) };
    held.controlled_pl_direction = direction.rem_euclid(8);
}

/// The match set as drawn: `team`'s turn.
fn set_game(state: &mut MatchState, team: TeamSide, drawn: &Game) {
    let (
        (play, restart, break_state, (shoot_out, penalty, penalties_timer)),
        ((x, y), z, (dx, dy), (speed, direction, full, dz)),
        (tick, frames, camera, turn_flags),
        ((foul_x, foul_y), quadrant, (offset_x, offset_y), (strike_x, stoppage)),
        (substitution, substituted, (coming_x, coming_y), menu),
        (booked, ref_state, card, winner),
        (counter, stats, goal_out, hide, pass_or_kick),
    ) = *drawn;
    let flow = &mut state.flow;
    flow.game_state_pl = play;
    flow.game_state = restart;
    flow.break_state = break_state;
    flow.foul_xcoordinate = foul_x.cast_unsigned();
    flow.foul_ycoordinate = foul_y.cast_unsigned();
    flow.strike_dest_x = strike_x;
    flow.stoppage_timer_active = stoppage;
    flow.stats_timer = stats;
    flow.goal_out = u16::from(goal_out);
    flow.hide_ball = u16::from(hide);
    flow.throw_in_pass_or_kick = u16::from(pass_or_kick);
    state.penalties.playing_penalties = u16::from(shoot_out);
    state.penalties.penalties_timer = penalties_timer;
    state.bench.penalty = u16::from(penalty);
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.x = Fixed::from_parts(x, 0);
    ball.y = Fixed::from_parts(y, 0);
    ball.z = Fixed::from_parts(z, 0);
    ball.delta_x = Fixed::from_raw(dx);
    ball.delta_y = Fixed::from_raw(dy);
    ball.delta_z = Fixed::from_raw(dz);
    ball.speed = speed;
    ball.direction = direction;
    ball.full_direction = full;
    state.clock.current_game_tick = tick;
    state.clock.frame_count = frames;
    state.clock.in_game_counter = counter;
    state.camera.camera_direction = camera;
    state.ball.player_turn_flags = turn_flags;
    state.ball.ball_quadrant_index = quadrant;
    state.ball.player_xquadrant_offset = offset_x;
    state.ball.player_yquadrant_offset = offset_y;
    state.ball.last_keeper_played = match tick % 4 {
        0 => Pointer::Null,
        1 => Pointer::To(SpriteId::Goalie1),
        2 => Pointer::To(SpriteId::Goalie2),
        _ => Pointer::To(of(team, 3)),
    };
    let bench = &mut state.bench;
    bench.substitute_in_progress = substitution;
    bench.substituted_pl_sprite = pointer(substituted, team);
    bench.pl_coming_x = coming_x.cast_unsigned();
    bench.pl_coming_y = coming_y.cast_unsigned();
    bench.in_substitutes_menu = u16::from(menu);
    state.referee.booked_player = pointer(booked, team);
    state.referee.ref_state = ref_state;
    state.referee.which_card = card;
    state.ball.winning_team_ptr = match winner {
        None => Pointer::Null,
        Some(ours) => Pointer::To(if ours { team } else { other(team) }),
    };
}

/// A case: the seed, the team updated, the style, the rules' draws; the match; the teams; the
/// team's players.
type Case = (
    (u64, TeamSide, bool, (u16, Option<u8>, bool, bool)),
    Game,
    (Team, Team),
    (Vec<Player>, (Option<u16>, Option<bool>, bool, Option<bool>)),
    ((Focus, FocusDraw), (bool, bool)),
);

fn case() -> impl Strategy<Value = Case> {
    (
        (
            1..u64::MAX,
            prop_oneof![Just(TeamSide::Top), Just(TeamSide::Bottom)],
            any::<bool>(),
            (
                any::<u16>(),
                prop_oneof![Just(None), any::<u8>().prop_map(Some)],
                prop::bool::weighted(0.2),
                prop::bool::weighted(0.2),
            ),
        ),
        game(),
        (team(), team()),
        (
            prop::collection::vec(player(), usize::from(TEAM_PLAYERS)),
            (
                who(),
                prop_oneof![Just(None), any::<bool>().prop_map(Some)],
                prop::bool::weighted(0.7),
                prop_oneof![Just(None), any::<bool>().prop_map(Some)],
            ),
        ),
        (focus(), (any::<bool>(), any::<bool>())),
    )
}

/// Case `case` run on both sides: the states after alike (skipped when ours refuses it).
/// A case's scene: its match, style, rules, oracle setting, tactics and team.
struct Scene {
    state: MatchState,
    style: &'static dyn GameStyle,
    rules: MatchRules,
    setting: Setting,
    tactics: TacticsTable,
    team: TeamSide,
}

/// The scene of `case`, from `oracle`'s random state.
fn scene(oracle: &mut Oracle, case: &Case) -> Scene {
    let (
        (seed, team, dos, (widths, fixed, tackle_controlled, no_teammate)),
        game,
        (ours_drawn, theirs_drawn),
        (players, (last_player, last_team, before_break, had)),
        (focus, has_ball),
    ) = case;
    let (team, dos) = (*team, *dos);
    let mut state = random_state(oracle, *seed, Shape::default());
    let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
    the_game(&mut state);
    set_game(&mut state, team, game);
    set_team(&mut state, team, ours_drawn);
    set_team(&mut state, other(team), theirs_drawn);
    let ball = {
        let ball = &state.sprites[SpriteId::Ball];
        (ball.x.whole(), ball.y.whole())
    };
    for (place, drawn) in (0..TEAM_PLAYERS).zip(players) {
        set_player(&mut state, (team, place), drawn, ball);
    }
    state.ball.last_player_played = pointer(*last_player, team);
    state.ball.last_team_played = match last_team {
        None => Pointer::Null,
        Some(ours) => Pointer::To(if *ours { team } else { other(team) }),
    };
    state.ball.last_team_played_before_break = if *before_break {
        Pointer::To(team)
    } else {
        Pointer::To(other(team))
    };
    if let Some(had) = had {
        state.ball.player_had_ball = u16::from(*had);
    }
    info(&mut state, team).player_has_ball = i16::from(has_ball.0);
    info(&mut state, other(team)).player_has_ball = i16::from(has_ball.1);
    let (tactics, records) = tactics(*seed);
    let fixed = set_focus(&mut state, (team, &tactics), *focus).or(*fixed);
    let rules = MatchRules {
        fixed_random: fixed,
        picture_widths: pictures(*widths),
        tackle_controlled_player: *tackle_controlled,
        no_teammate_tackles: *no_teammate,
        ..MatchRules::default()
    };
    let setting = Setting {
        style,
        rules,
        tactics: Some(records),
        ..Setting::default()
    };
    Scene {
        state,
        style,
        rules,
        setting,
        tactics,
        team,
    }
}

/// The team's code, as the oracle names it.
fn code(team: TeamSide) -> u8 {
    match team {
        TeamSide::Top => 0,
        TeamSide::Bottom => 1,
    }
}

/// Case `case` run on both sides: the states after alike (skipped when ours refuses it).
fn check(case: &Case) -> Result<(), TestCaseError> {
    let mut oracle = Oracle::lock();
    let Scene {
        state,
        style,
        rules,
        setting,
        tactics,
        team,
    } = scene(&mut oracle, case);
    let ours = |state: &mut MatchState| update_players(state, (style, &rules), &tactics, team);
    if ours(&mut state.clone()).is_err() {
        return Ok(());
    }
    let mut after = alike_answer(
        &mut oracle,
        (&state, &setting),
        MatchFn::UpdatePlayers(code(team)),
        |state| {
            ours(state).expect("accepted");
            0
        },
    )?;
    let cues: Vec<AudioCall> = after.cues.take().into_iter().map(call).collect();
    prop_assert_eq!(cues, oracle.audio_calls(), "the cues");
    Ok(())
}

/// A cue as the audio's call upstream makes.
fn call(cue: Cue) -> AudioCall {
    match cue {
        Cue::Wave { channel, wave } => AudioCall::Wave { channel, wave },
        Cue::Preset(preset) => AudioCall::Preset(preset),
        Cue::Volume { channel, volume } => AudioCall::Volume { channel, volume },
        Cue::Dos(event, arg) => AudioCall::Dos {
            event: event as u8,
            arg,
        },
    }
}

/// The fire counters drawn, either side of 0, a tap's and a hold's edges among them.
const FIRE_COUNTER_SPAN: i16 = 6;

/// See [`FIRE_COUNTER_SPAN`].
const FIRE_COUNTER_EDGES: u16 = 13;

/// The teams' controls' draws: the players' controls, fire blocked, the frame's parity and the
/// DOS release's counter, the fire hold's lockout.
type Controls = ([u8; 2], bool, (u16, u16), bool);

/// Case `case` and the controls `controls` run through the teams' controls on both sides.
fn check_controls(case: &Case, controls: Controls) -> Result<(), TestCaseError> {
    let (inputs, blocked, (frames, counter), lockout) = controls;
    let mut oracle = Oracle::lock();
    let Scene {
        mut state,
        style,
        mut rules,
        mut setting,
        tactics,
        ..
    } = scene(&mut oracle, case);
    state.flow.fire_blocked = u16::from(blocked);
    // The sticks' fire counters at a tap's and a hold's edges.
    let counter_edge = |bits: u16| (bits % FIRE_COUNTER_EDGES).cast_signed() - FIRE_COUNTER_SPAN;
    state.controls.pl1_fire_counter = counter_edge(frames).cast_unsigned();
    state.controls.pl2_fire_counter = counter_edge(counter).cast_unsigned();
    state.clock.frame_count = frames;
    state.flow.team_switch_counter = counter;
    rules.fire_hold_lockout = lockout;
    setting.rules = rules;
    let controls = inputs.map(InputControls);
    let ours = |state: &mut MatchState| {
        update_and_apply_team_controls(state, (style, &rules), &tactics, controls)
    };
    if ours(&mut state.clone()).is_err() {
        return Ok(());
    }
    let mut after = alike_answer(
        &mut oracle,
        (&state, &setting),
        MatchFn::TeamControls(inputs),
        |state| {
            ours(state).expect("accepted");
            0
        },
    )?;
    let cues: Vec<AudioCall> = after.cues.take().into_iter().map(call).collect();
    prop_assert_eq!(cues, oracle.audio_calls(), "the cues");
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8192))]

    #[test]
    fn the_players_frame_is_upstream_s(case in case()) {
        check(&case)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_teams_controls_are_upstream_s(
        case in case(),
        controls in (
            any::<[u8; 2]>(),
            prop::bool::weighted(0.2),
            (any::<u16>(), any::<u16>()),
            any::<bool>(),
        ),
    ) {
        check_controls(&case, controls)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn a_player_s_place_by_his_tactics_is_upstream_s(
        seed in 1..u64::MAX,
        (team, place, ordinal, tactic) in (
            prop_oneof![Just(TeamSide::Top), Just(TeamSide::Bottom)],
            0u16..TEAM_PLAYERS,
            prop_oneof![4 => 1i16..=11, 1 => -2i16..=14, 1 => any::<i16>()],
            prop_oneof![4 => 0i16..18, 1 => any::<i16>()],
        ),
        (restart, quadrant, offsets, ball) in (
            game_state(),
            prop_oneof![4 => 0u16..35, 1 => prop::sample::select(AREA_EDGES.to_vec()), 1 => any::<u16>()],
            (prop_oneof![0u16..40, any::<u16>()], prop_oneof![0u16..40, any::<u16>()]),
            prop_oneof![
                2 => (prop::sample::select(XS.to_vec()), prop::sample::select(YS.to_vec())),
                1 => (60i16..=610, 110i16..=790),
                1 => (any::<i16>(), any::<i16>()),
            ],
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        the_game(&mut state);
        let player = of(team, place);
        state.sprites[player].player_ordinal = ordinal;
        info(&mut state, team).tactics = tactic;
        state.flow.game_state = restart;
        state.ball.ball_quadrant_index = quadrant;
        (state.ball.player_xquadrant_offset, state.ball.player_yquadrant_offset) = offsets;
        let (tactics, records) = tactics(seed);
        let setting = Setting { tactics: Some(records), ..Setting::default() };
        let ours = |state: &mut MatchState| {
            set_player_with_no_ball_destination(state, &tactics, (player, team), ball)
        };
        if ours(&mut state.clone()).is_err() {
            return Ok(());
        }
        let code = match team {
            TeamSide::Top => 0,
            TeamSide::Bottom => 1,
        };
        alike_answer(
            &mut oracle,
            (&state, &setting),
            MatchFn::SetPlayerWithNoBallDestination(player.slot(), code, ball),
            |state| {
                ours(state).expect("accepted");
                0
            },
        )?;
    }
}
