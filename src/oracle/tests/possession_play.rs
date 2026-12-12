//! `openswos_core::match_engine::ball_possession`'s play against upstream's
//! src/ball_possession.c, each run on a random match state on both sides (the teams' records,
//! tables and opponents the game's): a pass (to a team-mate found or the restart's way, the
//! computer's botched by its tick, its speed by the distance's bands), a kick (shots near and
//! far, the restarts), a contest for the ball (both ratings' rules, a fixed draw at the
//! chances' edges) or the ball taken (its nudge, its speed, a turn's loss), a player's speed
//! (in play and the breaks, the run slower, injuries, onto a pass), the shot-chance table. Cases
//! ours refuses (upstream reads past its tables) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_common::BugFixes;
use openswos_core::match_engine::ball_possession::{
    calculate_if_player_wins_ball, do_pass, player_kicking_ball, update_player_shot_chance_table,
    update_player_speed,
};
use openswos_core::match_engine::game_types::{PlayState, PlayerState};
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// A player's random place: x and y, direction and full direction's stray, ball distance.
type Place = ((i16, i16), (i16, i16), i32);

/// One of ours, run: whether it accepted the state.
type Ours<'a> = dyn Fn(&mut MatchState) -> bool + 'a;

/// A direction's eighth of a turn as a full direction's units.
const EIGHTH: i16 = 32;

/// The directions a sprite faces.
const DIRECTIONS: i16 = 8;

/// The players of both teams.
const PLAYERS: u16 = 2 * TEAM_PLAYERS;

/// The pass speed's bands' edges (distances squared).
const PASS_EDGES: [i32; 8] = [2499, 2500, 9999, 10_000, 62_500, 122_499, 122_500, 200_000];

/// The game states the kicks and speeds tell apart: in play, throw-ins, the breaks, others.
const STATES: [u16; 9] = [0, 4, 15, 20, 21, 23, 24, 29, 30];

/// The places the shots tell apart: x, y.
const SHOT_XS: [i16; 4] = [240, 241, 431, 432];

/// See [`SHOT_XS`].
const SHOT_YS: [i16; 8] = [203, 204, 342, 343, 555, 556, 693, 694];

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

/// The other team.
fn other(team: TeamSide) -> TeamSide {
    match team {
        TeamSide::Top => TeamSide::Bottom,
        TeamSide::Bottom => TeamSide::Top,
    }
}

/// A player of `team` by his place.
fn of(team: TeamSide, place: u16) -> SpriteId {
    let first = match team {
        TeamSide::Top => 0,
        TeamSide::Bottom => TEAM_PLAYERS,
    };
    SpriteId::at_slot(first + place % TEAM_PLAYERS).expect("a player")
}

/// A skill: the game's, or any.
fn skill() -> impl Strategy<Value = i8> {
    prop_oneof![4 => 0i8..=7, 1 => any::<i8>()]
}

/// A record's skills: passing, shooting, tackling, ball control, speed, finishing, goalkeeping;
/// its position and injuries.
type Skills = ([i8; 7], (i8, i8));

fn skills() -> impl Strategy<Value = Skills> {
    (
        (
            skill(),
            skill(),
            skill(),
            skill(),
            skill(),
            skill(),
            any::<i8>(),
        ),
        (
            prop_oneof![Just(0i8), 1i8..=4],
            prop_oneof![Just(0i8), Just(0x20i8), any::<i8>()],
        ),
    )
        .prop_map(|((a, b, c, d, e, f, g), rest)| ([a, b, c, d, e, f, g], rest))
}

/// `state`'s teams the game's: records with `skills`, tables, opponents, numbers; every player
/// of team 1 or 2, his ordinal by his place, at `places` facing `facing`.
fn the_game(state: &mut MatchState, skills: &[Skills], places: &[Place]) {
    let teams = &mut state.teams;
    for (team, info, slot, number) in [
        (TeamSide::Top, &mut teams.top_team_data, 0, 1),
        (
            TeamSide::Bottom,
            &mut teams.bottom_team_data,
            TEAM_PLAYERS,
            2,
        ),
    ] {
        info.in_game_team = Pointer::To(team);
        info.sprites_table = Pointer::To(SpritesTableSlot(slot));
        info.opponents_team = Pointer::To(other(team));
        info.team_number = number;
    }
    for game in [
        &mut state.teams.top_team_in_game,
        &mut state.teams.bottom_team_in_game,
    ] {
        for (
            record,
            &(
                [
                    passing,
                    shooting,
                    tackling,
                    ball_control,
                    speed,
                    finishing,
                    goalie,
                ],
                (position, injuries),
            ),
        ) in game.players.iter_mut().zip(skills.iter().cycle())
        {
            record.passing = passing;
            record.shooting = shooting;
            record.tackling = tackling;
            record.ball_control = ball_control;
            record.speed = speed;
            record.finishing = finishing;
            record.goalie_skill = goalie;
            record.position = position;
            record.injuries_bitfield = injuries;
        }
    }
    for (slot, &((x, y), (direction, full), distance)) in (0..PLAYERS).zip(places) {
        let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
        sprite.team_number = if slot < TEAM_PLAYERS { 1 } else { 2 };
        sprite.player_ordinal = i16::try_from(slot % TEAM_PLAYERS + 1).expect("11");
        sprite.x = Fixed::from_parts(x, 0);
        sprite.y = Fixed::from_parts(y, 0);
        sprite.direction = direction;
        sprite.full_direction = if (-20..=20).contains(&full) {
            (direction * EIGHTH).wrapping_add(full)
        } else {
            full
        };
        sprite.ball_distance = distance;
        sprite.player_state = u8::from(PlayerState::Normal);
        sprite.sent_away = 0;
    }
}

fn place() -> impl Strategy<Value = Place> {
    (
        (
            prop_oneof![prop::sample::select(SHOT_XS.to_vec()), 0i16..=672],
            prop_oneof![prop::sample::select(SHOT_YS.to_vec()), 0i16..=880],
        ),
        (
            0..DIRECTIONS,
            prop_oneof![3 => -20i16..=20, 1 => any::<i16>()],
        ),
        prop_oneof![prop::sample::select(PASS_EDGES.to_vec()), 0i32..=200_000],
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_possession_s_play_is_upstream_s(
        seed in 1..u64::MAX,
        (team, place_index, direction) in (team(), 0..TEAM_PLAYERS, 0u16..8),
        skills in prop::collection::vec(skills(), 4),
        places in prop::collection::vec(place(), usize::from(PLAYERS)),
        (play, game_state, tick, current_tick) in (
            prop_oneof![Just(PlayState::InProgress.word()), Just(PlayState::Stopped.word())],
            prop::sample::select(STATES.to_vec()),
            any::<u16>(),
            any::<u16>(),
        ),
        (human, coach, has_ball, won_timer, allowed) in (
            any::<bool>(),
            prop::bool::weighted(0.2),
            any::<bool>(),
            prop_oneof![Just(0i16), Just(1i16)],
            prop_oneof![-1i16..DIRECTIONS, Just(-1i16)],
        ),
        (ball_at, ball_offset, ball_turn) in (
            (
                prop_oneof![prop::sample::select(SHOT_XS.to_vec()), 0i16..=672],
                prop_oneof![prop::sample::select(SHOT_YS.to_vec()), 0i16..=880],
            ),
            prop_oneof![Just(None), (-5i16..=5).prop_map(Some)],
            -10i16..=10,
        ),
        (controlled, passing, spins, ball_speed, ball_lift) in (
            any::<bool>(),
            any::<bool>(),
            (any::<bool>(), any::<bool>()),
            prop_oneof![Just(0i16), any::<i16>()],
            any::<i32>(),
        ),
        (run_slower, stoppage, saved, own_ratings, fixed, turn_timer) in (
            prop::bool::weighted(0.2),
            prop_oneof![0u16..=30, any::<u16>()],
            prop_oneof![Just(0i16), Just(-1i16)],
            any::<bool>(),
            prop_oneof![Just(None), prop::sample::select(vec![15u8, 16, 17, 22, 23, 24, 31]).prop_map(Some)],
            prop_oneof![0i16..=25, any::<i16>()],
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        the_game(&mut state, &skills, &places);
        let player = of(team, place_index);
        let opponents = other(team);
        let theirs = of(opponents, place_index + 3);
        state.flow.game_state_pl = play;
        state.flow.game_state = game_state;
        state.clock.current_game_tick = tick;
        state.clock.current_tick = current_tick;
        state.flow.run_slower = u16::from(run_slower);
        state.flow.stoppage_timer_total = stoppage;
        state.sprites[player].player_state = u8::from(PlayerState::Normal);
        let (player_x, player_y, player_full) = {
            let sprite = &state.sprites[player];
            (sprite.x.whole(), sprite.y.whole(), sprite.full_direction)
        };
        let ball = &mut state.sprites[SpriteId::Ball];
        let (ball_x, ball_y) = match ball_offset {
            Some(offset) => (player_x.wrapping_add(offset), player_y),
            None => ball_at,
        };
        ball.x = Fixed::from_parts(ball_x, 0);
        ball.y = Fixed::from_parts(ball_y, 0);
        ball.full_direction = player_full.wrapping_add(ball_turn);
        ball.speed = ball_speed;
        ball.delta_z = Fixed::from_raw(ball_lift);
        for (side, man) in [(team, player), (opponents, theirs)] {
            let info = match side { TeamSide::Top => &mut state.teams.top_team_data, TeamSide::Bottom => &mut state.teams.bottom_team_data };
            info.player_number = i16::from(human);
            info.player_coach_number = i16::from(coach);
            info.player_has_ball = i16::from(has_ball);
            info.won_the_ball_timer = won_timer;
            info.current_allowed_direction = allowed;
            info.controlled_player = if controlled { Pointer::To(man) } else { Pointer::Null };
            info.pass_to_player = Pointer::To(man);
            info.passing_to_player = i16::from(passing);
            info.left_spin = i16::from(spins.0);
            info.long_pass = i16::from(spins.1);
            info.goalkeeper_saved_comment_timer = saved;
            info.ball_control_turn_timer = turn_timer;
        }
        let mut rules = MatchRules { fixed_random: fixed, ..upstream_rules() };
        rules.fixes.set(BugFixes::CONTEST_RATINGS, own_ratings);
        let setting = Setting { rules: rules.clone(), ..Setting::default() };
        let (slot, side) = (player.slot(), code(team));
        let plays: [(u8, &Ours); 4] = [
            (0, &|state| do_pass(state, player, team).is_ok()),
            (1, &|state| player_kicking_ball(state, player, team).is_ok()),
            (2, &|state| update_player_speed(state, player, team).is_ok()),
            (3, &|state| update_player_shot_chance_table(state, player, team).is_ok()),
        ];
        for (index, ours) in plays {
            if !ours(&mut state.clone()) {
                continue;
            }
            alike_answer(&mut oracle, (&state, &setting), MatchFn::Possession(index, slot, side), |state| {
                assert!(ours(state));
                0
            })?;
        }
        let wins = |state: &mut MatchState| calculate_if_player_wins_ball(state, &rules, direction, player, team);
        if wins(&mut state.clone()).is_ok() {
            alike_answer(&mut oracle, (&state, &setting), MatchFn::CalculateIfPlayerWinsBall(direction, slot, side), |state| {
                wins(state).expect("the contest");
                0
            })?;
        }
    }
}
