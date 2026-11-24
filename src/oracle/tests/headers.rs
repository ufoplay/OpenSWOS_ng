//! `openswos_core::match_engine::headers` against upstream's src/headers.c, each run on a random
//! match state on both sides (the teams' records the game's): a jumping header's hit set in the
//! air (its moment's edges), hit (every turn of the controls, none held, every heading skill),
//! a static header aimed (both releases), hit and attempted, a jumping one attempted (every
//! style's down time). Cases ours refuses (upstream halts or reads past its tables) are left
//! out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state};
use openswos_core::match_engine::headers::{
    attempt_static_header, player_attempting_jump_header, player_hitting_jump_header,
    player_hitting_static_header, set_jump_header_hit_anim_table, set_static_header_direction,
};
use openswos_core::match_engine::ids::AnimTable;
use openswos_core::match_engine::portable::{Pointer, TeamSide};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_game_style::{GameStyle, STYLES};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// One of ours, run: whether it accepted the state.
type Ours<'a> = dyn Fn(&mut MatchState) -> bool + 'a;

/// The directions a sprite faces.
const DIRECTIONS: i16 = 8;

/// The tables a header's player may be playing.
const TABLES: [AnimTable; 5] = [
    AnimTable::JumpHeaderHit,
    AnimTable::JumpHeaderAttempt,
    AnimTable::StaticHeaderAttempt,
    AnimTable::StaticHeaderHit,
    AnimTable::PlayerRunning,
];

fn style() -> impl Strategy<Value = &'static dyn GameStyle> {
    prop::sample::select(STYLES.to_vec())
}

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

/// A player of `team` by his place, not its goalkeeper.
fn of(team: TeamSide, place: u16) -> SpriteId {
    let first = match team {
        TeamSide::Top => 0,
        TeamSide::Bottom => TEAM_PLAYERS,
    };
    SpriteId::at_slot(first + 1 + place % (TEAM_PLAYERS - 1)).expect("a player")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_headers_are_upstream_s(
        seed in 1..u64::MAX,
        (team, place, style) in (team(), 0..TEAM_PLAYERS, style()),
        (direction, allowed, table) in (
            0..DIRECTIONS,
            prop_oneof![-1i16..DIRECTIONS, any::<i16>()],
            prop::sample::select(TABLES.to_vec()),
        ),
        (down, switches, heading, tick, speed) in (
            prop_oneof![prop::sample::select(vec![17i8, 18, 19, 39, 40, 41]), any::<i8>()],
            prop_oneof![0i16..=3, any::<i16>()],
            prop_oneof![Just(0i16), any::<i16>()],
            any::<u16>(),
            any::<i16>(),
        ),
        (skill, ball_speed, lift, attempted) in (
            prop_oneof![0i8..=7, any::<i8>()],
            any::<i16>(),
            any::<i32>(),
            0u16..=9,
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let player = of(team, place);
        let info = match team { TeamSide::Top => &mut state.teams.top_team_data, TeamSide::Bottom => &mut state.teams.bottom_team_data };
        info.in_game_team = Pointer::To(team);
        info.current_allowed_direction = allowed;
        let sprite = &mut state.sprites[player];
        sprite.team_number = if team == TeamSide::Top { 1 } else { 2 };
        sprite.player_ordinal = i16::try_from(place % (TEAM_PLAYERS - 1) + 2).expect("11");
        sprite.direction = direction;
        sprite.animation_table = Pointer::To(table);
        sprite.player_down_timer = down;
        sprite.frame_switch_counter = switches;
        sprite.heading = heading;
        sprite.speed = speed;
        sprite.frame_index = 0;
        state.clock.current_game_tick = tick;
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.speed = ball_speed;
        ball.delta_z = Fixed::from_raw(lift);
        for game in [&mut state.teams.top_team_in_game, &mut state.teams.bottom_team_in_game] {
            for record in &mut game.players {
                record.heading = skill;
            }
        }
        let rules = MatchRules::default();
        let setting = Setting { style, rules, ..Setting::default() };
        let (slot, side) = (player.slot(), code(team));
        let calls: [(MatchFn, &Ours); 6] = [
            (MatchFn::SetJumpHeaderHitAnimTable(slot), &|state| set_jump_header_hit_anim_table(state, player).is_ok()),
            (MatchFn::PlayerHittingJumpHeader(slot, side), &|state| player_hitting_jump_header(state, player, team).is_ok()),
            (MatchFn::SetStaticHeaderDirection(slot, side), &|state| set_static_header_direction(state, style, player, team).is_ok()),
            (MatchFn::PlayerHittingStaticHeader(slot, side), &|state| player_hitting_static_header(state, player, team).is_ok()),
            (MatchFn::AttemptStaticHeader(slot, attempted), &|state| attempt_static_header(state, player, attempted).is_ok()),
            (MatchFn::PlayerAttemptingJumpHeader(attempted, slot), &|state| player_attempting_jump_header(state, style, attempted, player).is_ok()),
        ];
        for (call, ours) in calls {
            if !ours(&mut state.clone()) {
                continue;
            }
            alike_answer(&mut oracle, (&state, &setting), call, |state| {
                assert!(ours(state));
                0
            })?;
        }
    }
}
