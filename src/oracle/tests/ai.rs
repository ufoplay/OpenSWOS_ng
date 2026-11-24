//! `openswos_core::match_engine::ai` against upstream's src/ai.c, each function run on a random
//! match state on both sides: a computer side's direction towards the goal it attacks, its
//! tackle, its shot (random distances, heights, facings and directions, at their edges), the
//! nearest player of both teams facing a direction (random states, sendings-away, facings and
//! distances, often tied).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike, alike_answer, random_state};
use openswos_core::match_engine::ai::{
    decide_whether_to_trigger_fire, find_closest_player_to_ball_facing, kick,
    set_direction_toward_opponents_goal,
};
use openswos_core::match_engine::game_types::PlayerState;
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The directions a sprite faces.
const DIRECTIONS: i16 = 8;

/// The ball's x edges of an attack's aim: left of 300, right of 371.
const AIM_EDGES: [i16; 4] = [299, 300, 371, 372];

/// The tackle's distance edges (200).
const TACKLE_EDGES: [i32; 2] = [200, 201];

/// The shot's distance edges (648).
const SHOT_EDGES: [i32; 2] = [648, 649];

/// The ball's heights at the shot's edges.
const HEIGHT_EDGES: [i16; 8] = [7, 8, 11, 12, 14, 15, 20, 21];

/// A full direction's units in an eighth of a turn.
const EIGHTH: u16 = 32;

/// The players of both teams.
const PLAYERS: u16 = 2 * TEAM_PLAYERS;

fn team() -> impl Strategy<Value = TeamSide> {
    prop_oneof![Just(TeamSide::Top), Just(TeamSide::Bottom)]
}

/// A team's code in the oracle's calls.
fn code(team: TeamSide) -> u8 {
    match team {
        TeamSide::Top => 0,
        TeamSide::Bottom => 1,
    }
}

fn sprite() -> impl Strategy<Value = SpriteId> {
    prop::sample::select(SpriteId::ALL.to_vec())
}

fn player() -> impl Strategy<Value = SpriteId> {
    (0..PLAYERS).prop_map(|slot| SpriteId::at_slot(slot).expect("a player"))
}

fn info(
    state: &mut MatchState,
    team: TeamSide,
) -> &mut openswos_core::match_engine::records::TeamInfo {
    match team {
        TeamSide::Top => &mut state.teams.top_team_data,
        TeamSide::Bottom => &mut state.teams.bottom_team_data,
    }
}

/// A sprite's answer: its slot, -1 none.
fn answer(found: Option<SpriteId>) -> i64 {
    found.map_or(-1, |sprite| i64::from(sprite.slot()))
}

/// A player's random fields for a scan: sent away, state, full direction near `facing`,
/// distance.
type Scanned = (bool, bool, u8, i32);

fn scanned() -> impl Strategy<Value = Scanned> {
    (
        prop::bool::weighted(0.1),
        prop::bool::weighted(0.8),
        prop_oneof![
            Just(0u8),
            Just(16u8),
            Just(17u8),
            Just(239u8),
            Just(240u8),
            any::<u8>()
        ],
        prop_oneof![0i32..=3, Just(-1i32), any::<i32>()],
    )
}

/// `state`'s teams' tables the game's, its players scanned by `players` around full direction
/// `full`.
pub fn scanning(state: &mut MatchState, players: &[Scanned], full: u16) {
    state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
    state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
    for (slot, &(away, normal, stray, distance)) in (0..PLAYERS).zip(players) {
        let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
        sprite.sent_away = i16::from(away);
        if normal {
            sprite.player_state = u8::from(PlayerState::Normal);
        }
        let [low, ..] = full.to_le_bytes();
        sprite.full_direction = i16::from(low.wrapping_add(stray));
        sprite.ball_distance = distance;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_computer_aims_tackles_and_shoots_as_upstream(
        seed in 1..u64::MAX,
        (team, player) in (team(), sprite()),
        (counter, half) in (prop_oneof![Just(0u16), any::<u16>()], prop_oneof![Just(1u16), Just(2u16), any::<u16>()]),
        ball_x in prop_oneof![prop::sample::select(AIM_EDGES.to_vec()), any::<i16>()],
        distance in prop_oneof![
            prop::sample::select(TACKLE_EDGES.to_vec()),
            prop::sample::select(SHOT_EDGES.to_vec()),
            0..=SHOT_EDGES[0],
            any::<i32>(),
        ],
        (direction, theirs) in (
            prop_oneof![0..DIRECTIONS, any::<i16>()],
            prop_oneof![0..DIRECTIONS, any::<i16>()],
        ),
        (opponents, on_ball, their_player) in (
            team(),
            any::<bool>(),
            prop_oneof![Just(Pointer::Null), sprite().prop_map(Pointer::To)],
        ),
        (ordinal, height, falling, full) in (
            prop_oneof![Just(1i16), Just(2i16), any::<i16>()],
            prop_oneof![prop::sample::select(HEIGHT_EDGES.to_vec()), any::<i16>()],
            any::<bool>(),
            prop_oneof![(0..DIRECTIONS.cast_unsigned()).prop_map(|eighth| eighth * EIGHTH), any::<u16>()],
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.ai.ai_counter = counter;
        state.ai.ai_attack_half = half;
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.x = ball.x.with_whole(ball_x);
        ball.z = ball.z.with_whole(height);
        ball.delta_z = Fixed::from_raw(if falling { -1 } else { 0 });
        let sprite = &mut state.sprites[player];
        sprite.ball_distance = distance;
        sprite.direction = direction;
        sprite.player_ordinal = ordinal;
        sprite.full_direction = full.cast_signed();
        info(&mut state, team).opponents_team = Pointer::To(opponents);
        let them = info(&mut state, opponents);
        them.player_has_ball = i16::from(on_ball);
        them.controlled_player = their_player;
        if let Pointer::To(their_player) = their_player
            && their_player != player
        {
            state.sprites[their_player].direction = theirs;
        }
        alike(&mut oracle, &state, MatchFn::AiSetDirectionTowardOpponentsGoal(code(team)), |state| {
            set_direction_toward_opponents_goal(state, team);
        })?;
        alike(&mut oracle, &state, MatchFn::AiKick(player.slot(), code(team)), |state| {
            kick(state, player, team).expect("a team");
        })?;
        let call = MatchFn::AiDecideWhetherToTriggerFire(player.slot(), code(team), direction);
        alike_answer(&mut oracle, (&state, &Setting::default()), call, |state| {
            i64::from(!decide_whether_to_trigger_fire(state, player, team, direction))
        })?;
    }

    #[test]
    fn the_nearest_player_facing_is_upstream_s(
        seed in 1..u64::MAX,
        players in prop::collection::vec(scanned(), usize::from(PLAYERS)),
        full in any::<u16>(),
        team in team(),
        controlled in prop_oneof![Just(Pointer::Null), player().prop_map(Pointer::To)],
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        scanning(&mut state, &players, full);
        info(&mut state, team).controlled_player = controlled;
        let call = MatchFn::FindClosestPlayerToBallFacing(full, code(team));
        alike_answer(&mut oracle, (&state, &Setting::default()), call, |state| {
            answer(find_closest_player_to_ball_facing(state, full, team).expect("the tables"))
        })?;
    }
}
