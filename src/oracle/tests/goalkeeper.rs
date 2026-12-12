//! `openswos_core::match_engine::goalkeeper` against upstream's src/goalkeeper.c, each run on a
//! random match state on both sides (the teams' records, tables and opponents the game's):
//! whether a goalkeeper dives (the ball at the dive's edges, a shoot-out's, steps under a pixel,
//! every skill's table, every style's keepers and reach, the stronger keepers tweak), his
//! deflection (by his skill and the tick), his claim and its re-check, his jump (the ball's
//! height and distance, the speed's variants). Cases ours refuses (upstream halts or reads past
//! its tables) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::game_types::{GameState, PlayState};
use openswos_core::match_engine::goalkeeper::{
    check_if_goalkeeper_claimed_the_ball, goalkeeper_claimed_the_ball, goalkeeper_deflected_ball,
    goalkeeper_jumping, should_goalkeeper_dive,
};
use openswos_core::match_engine::portable::{Pointer, ShotChance, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_game_style::{GameStyle, STYLES};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The directions a sprite faces.
const DIRECTIONS: i16 = 8;

/// The players of both teams.
const PLAYERS: u16 = 2 * TEAM_PLAYERS;

/// The ball's distances ahead of the keeper at the dive's edges: 10 in front, the save
/// distances (16, 24), a shoot-out's (12, 20).
const AHEAD: [i16; 12] = [-11, -10, -1, 0, 11, 12, 16, 17, 20, 21, 24, 25];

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

/// A shot-chance table: a skill's or the outfield's.
fn shot_chance() -> impl Strategy<Value = ShotChance> {
    prop_oneof![3 => (0u8..8).prop_map(ShotChance::Goalie), 1 => Just(ShotChance::Outfield)]
}

/// `state`'s teams the game's, their tables `tables`; every player of team 1 or 2 by his place,
/// facing `directions`, his ordinal by his place; about half the sprites shown.
fn the_game(state: &mut MatchState, tables: (ShotChance, ShotChance), directions: &[i16]) {
    let teams = &mut state.teams;
    for (team, info, slot, number, table) in [
        (TeamSide::Top, &mut teams.top_team_data, 0, 1, tables.0),
        (
            TeamSide::Bottom,
            &mut teams.bottom_team_data,
            TEAM_PLAYERS,
            2,
            tables.1,
        ),
    ] {
        info.in_game_team = Pointer::To(team);
        info.sprites_table = Pointer::To(SpritesTableSlot(slot));
        info.team_number = number;
        info.shot_chance_table = Pointer::To(table);
    }
    for slot in 0..PLAYERS {
        let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
        sprite.team_number = if slot < TEAM_PLAYERS { 1 } else { 2 };
        sprite.player_ordinal = i16::try_from(slot % TEAM_PLAYERS + 1).expect("11");
        sprite.direction = directions[usize::from(slot)];
    }
}

/// The goalkeeper of `team`.
fn keeper(team: TeamSide) -> SpriteId {
    match team {
        TeamSide::Top => SpriteId::Goalie1,
        TeamSide::Bottom => SpriteId::Goalie2,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_goalkeepers_are_upstream_s(
        seed in 1..u64::MAX,
        (team, style, tables) in (team(), style(), (shot_chance(), shot_chance())),
        directions in prop::collection::vec(0..DIRECTIONS, usize::from(PLAYERS)),
        (ahead, defensive_x, keeper_x) in (
            prop_oneof![prop::sample::select(AHEAD.to_vec()), -30i16..=40],
            0i16..=672,
            0i16..=672,
        ),
        (ball_step, keeper_step) in (
            prop_oneof![Just(0i32), -0x1_0000i32..=0x1_0000, -0x8_0000i32..=0x8_0000],
            prop_oneof![Just(0i32), -0x1_0000i32..=0x1_0000, -0x4_0000i32..=0x4_0000],
        ),
        (penalties, penalty, tick, stronger, fixed) in (
            prop::bool::weighted(0.2),
            prop::bool::weighted(0.1),
            any::<u16>(),
            any::<bool>(),
            prop_oneof![Just(None), any::<u8>().prop_map(Some)],
        ),
        (human, diving, holding, not_high, distance, jump) in (
            any::<bool>(),
            (prop::bool::weighted(0.2), prop::bool::weighted(0.2)),
            prop::bool::weighted(0.5),
            prop_oneof![Just(5u16), Just(6u16), any::<u16>()],
            prop_oneof![Just(128i32), Just(129i32), 0i32..=1000],
            (any::<i16>(), 0i16..=3, 0..DIRECTIONS),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        the_game(&mut state, tables, &directions);
        let goalkeeper = keeper(team);
        let keeper_y = 400;
        let ball_y = match team { TeamSide::Top => keeper_y + ahead, TeamSide::Bottom => keeper_y - ahead };
        let k = &mut state.sprites[goalkeeper];
        k.x = Fixed::from_parts(keeper_x, 0);
        k.y = Fixed::from_parts(keeper_y, 0);
        k.delta_x = Fixed::from_raw(keeper_step);
        k.ball_distance = distance;
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.y = Fixed::from_parts(ball_y, 0);
        ball.delta_y = Fixed::from_raw(ball_step);
        state.ball.ball_defensive_x = defensive_x.cast_unsigned();
        state.ball.ball_not_high_z = not_high;
        state.penalties.playing_penalties = u16::from(penalties);
        state.bench.penalty = u16::from(penalty);
        state.clock.current_game_tick = tick;
        state.flow.game_state_pl = PlayState::InProgress.word();
        if holding {
            state.flow.game_state = u16::from(u8::from(GameState::KeeperHoldsBall));
        }
        state.ball.last_team_played_before_break = Pointer::To(team);
        let info = match team { TeamSide::Top => &mut state.teams.top_team_data, TeamSide::Bottom => &mut state.teams.bottom_team_data };
        info.player_number = i16::from(human);
        info.goalkeeper_diving_right = i16::from(diving.0);
        info.goalkeeper_diving_left = i16::from(diving.1);
        let rules = MatchRules { stronger_keepers: stronger, fixed_random: fixed, ..upstream_rules() };
        let setting = Setting { style, rules: rules.clone(), ..Setting::default() };
        let (slot, ball, side) = (goalkeeper.slot(), SpriteId::Ball.slot(), code(team));
        if should_goalkeeper_dive(&mut state.clone(), (&rules, style), goalkeeper, team).is_ok() {
            alike_answer(&mut oracle, (&state, &setting), MatchFn::ShouldGoalkeeperDive(slot, ball, side), |state| {
                i64::from(should_goalkeeper_dive(state, (&rules, style), goalkeeper, team).expect("the table"))
            })?;
        }
        alike_answer(&mut oracle, (&state, &setting), MatchFn::GoalkeeperDeflectedBall(ball, side), |state| {
            goalkeeper_deflected_ball(state, team).expect("the table");
            0
        })?;
        alike_answer(&mut oracle, (&state, &setting), MatchFn::GoalkeeperClaimedTheBall(slot, ball, side), |state| {
            goalkeeper_claimed_the_ball(state, style, goalkeeper, team).expect("the claim");
            0
        })?;
        alike_answer(&mut oracle, (&state, &setting), MatchFn::CheckIfGoalkeeperClaimedTheBall, |state| {
            check_if_goalkeeper_claimed_the_ball(state, style).expect("the claim");
            0
        })?;
        let jumped = |state: &mut MatchState| goalkeeper_jumping(state, jump, goalkeeper, team);
        if jumped(&mut state.clone()).is_ok() {
            alike_answer(&mut oracle, (&state, &setting), MatchFn::GoalkeeperJumping(jump, slot, ball, side), |state| {
                jumped(state).expect("the jump");
                0
            })?;
        }
    }
}

/// A step of whole pixels, 16.16.
const PIXEL: i32 = 0x1_0000;

/// Steps under a pixel, down to the smallest: their frames double, then wrap to none.
const SMALL_STEPS: [i32; 6] = [0x8000, 0x4000, 0x100, 2, 1, -1];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn an_open_play_dive_is_upstream_s(
        seed in 1..u64::MAX,
        (team, style, skill, stronger) in (team(), style(), 0u8..8, any::<bool>()),
        directions in prop::collection::vec(0..DIRECTIONS, usize::from(PLAYERS)),
        (ahead, across, tick) in (1i16..=16, 0i16..=64, any::<u16>()),
        (ball_pixels, keeper_step) in (
            prop_oneof![(1i32..=8).prop_map(|pixels| -pixels * PIXEL), prop::sample::select(SMALL_STEPS.to_vec())],
            prop_oneof![(1i32..=4).prop_map(|pixels| pixels * PIXEL), prop::sample::select(SMALL_STEPS.to_vec())],
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        the_game(&mut state, (ShotChance::Goalie(skill), ShotChance::Goalie(skill)), &directions);
        let goalkeeper = keeper(team);
        let (keeper_x, keeper_y) = (300, 400);
        let ball_y = match team { TeamSide::Top => keeper_y + ahead, TeamSide::Bottom => keeper_y - ahead };
        let k = &mut state.sprites[goalkeeper];
        k.x = Fixed::from_parts(keeper_x, 0);
        k.y = Fixed::from_parts(keeper_y, 0);
        k.delta_x = Fixed::from_raw(keeper_step);
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.y = Fixed::from_parts(ball_y, 0);
        ball.delta_y = Fixed::from_raw(ball_pixels);
        state.ball.ball_defensive_x = (keeper_x + across).cast_unsigned();
        state.penalties.playing_penalties = 0;
        state.bench.penalty = 0;
        state.clock.current_game_tick = tick;
        let rules = MatchRules { stronger_keepers: stronger, ..upstream_rules() };
        let setting = Setting { style, rules: rules.clone(), ..Setting::default() };
        let call = MatchFn::ShouldGoalkeeperDive(goalkeeper.slot(), SpriteId::Ball.slot(), code(team));
        alike_answer(&mut oracle, (&state, &setting), call, |state| {
            i64::from(should_goalkeeper_dive(state, (&rules, style), goalkeeper, team).expect("the table"))
        })?;
    }
}
