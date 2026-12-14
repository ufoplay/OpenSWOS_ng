//! `openswos_core::match_engine::ai::set_controls_direction` against upstream's src/ai.c
//! `AI_SetControlsDirection`, run on a random match state on both sides (the teams' tables,
//! opponents and numbers the game's): out of play every restart (its grace, the breaks' results
//! with both sides the computer's, the turns, the kicks' aftertouch and spin), in play the
//! shots, the kicks on, the looks for a team-mate by the opponents' marking, the man alone, the
//! spun ball, apart for a man near the ball and a man alone, the ball moving or lying still; the
//! ball at the goal's distances' edges and one past them, the bands', the ends' and the fouls'
//! edges, the man aimed at the goal or off it, both releases, fixed draws at the masks' edges.
//! Cases ours refuses (upstream reads through a sentinel or past its tables) are left out. A
//! goal's distance (squared) one past 3200 or 28800 is no sum of two squares: those edges' next
//! are never met. The sprites' and the ball's places are kept within a span, no two a word's
//! range apart (upstream's difference is undefined there).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, bound_sprites, bounded, random_state, upstream_rules};
use openswos_core::match_engine::ai::set_controls_direction;
use openswos_core::match_engine::game_types::{PlayState, PlayerState};
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::records::TeamInfo;
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_math::{DeltaScale, Fixed, Point, calculate_delta};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The directions a sprite faces.
const DIRECTIONS: i16 = 8;

/// A direction's eighth of a turn in a full direction's units.
const EIGHTH: i16 = 32;

/// The players of both teams.
const PLAYERS: u16 = 2 * TEAM_PLAYERS;

/// The goals' centre's x.
const GOAL_X: i16 = 336;

/// The upper goal line's y (the bottom team attacks it) and the lower's.
const GOAL_YS: (i16, i16) = (129, 769);

/// Offsets across and along from the goal at which the goal's distance (squared, 2k²) is at the
/// controls' edges: 3200, 9800, 12800, 28800, 57800, 180000.
const EQUAL_OFFSETS: [i16; 6] = [40, 70, 80, 120, 170, 300];

/// Offsets along at which it is at the square edges: 48400, 115600.
const SQUARE_OFFSETS: [i16; 2] = [220, 340];

/// The ball's x at the bands' and the corridor's edges.
const X_EDGES: [i16; 14] = [
    117, 118, 192, 193, 272, 273, 336, 337, 398, 399, 477, 478, 553, 554,
];

/// The ball's and a man's y at the ends', the fouls' and the spin's edges.
const Y_EDGES: [i16; 22] = [
    128, 129, 157, 158, 159, 215, 216, 217, 341, 342, 343, 554, 555, 556, 681, 682, 683, 739, 740,
    741, 769, 770,
];

/// A man's x at the box corridor's edges.
const CORRIDOR_XS: [i16; 5] = [272, 273, 336, 398, 399];

/// A man's y at the boxes' edges.
const BOX_YS: [i16; 6] = [157, 158, 159, 739, 740, 741];

/// The man passed to's x and y at the pitch's edges, the last on it and the first off it.
const MATE_XS: [i16; 5] = [80, 81, 336, 590, 591];
const MATE_YS: [i16; 5] = [128, 129, 449, 769, 770];

/// Offsets across and along from the goal at which the goal's distance (squared) is one past an
/// edge: 48401, 115601, 180001 (the other edges' next are no sums of two squares).
const PAST_EDGE_OFFSETS: [(i16, i16); 3] = [(1, 220), (1, 340), (15, 424)];

/// The offsets across and along within which the goal's distance is a close shot's (3200).
const CLOSE_SHOT_OFFSETS: i16 = 57;

/// The opponents' marker's distances at the marking's edges.
const MARKING_EDGES: [i32; 4] = [799, 800, 4999, 5000];

/// The stoppage's totals at both styles' results' edges.
const TOTAL_EDGES: [u16; 8] = [349, 350, 384, 385, 599, 600, 659, 660];

/// The draws at the masks' edges.
const DRAWS: [u8; 18] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 15, 16, 24, 25, 32, 48, 64, 128,
];

/// A team's pass or kick timer from which the computer waits to kick.
const RESUME_DELAY: i16 = 13;

/// The speed the goal's direction is measured at.
const ANGLE_SPEED: i16 = 256;

/// Half an eighth of a turn, which rounds a full direction to its eighth.
const HALF_EIGHTH: u16 = 16;

/// The shift of a full direction to its eighth.
const EIGHTH_SHIFT: u32 = 5;

/// The game states, each moment the controls tell apart as likely: after a goal, a goalkeeper's
/// ball, corners, free kicks, a foul, a penalty, throw-ins, the breaks, a shoot-out, any.
fn game_state() -> impl Strategy<Value = u16> {
    prop_oneof![
        Just(0u16),
        1u16..=3,
        4u16..=5,
        6u16..=12,
        Just(13u16),
        Just(14u16),
        15u16..=20,
        21u16..=30,
        Just(31u16),
        any::<u16>(),
    ]
}

/// The stoppage's active ticks: around the restart's grace (100 plus the tick's low bits), at
/// the kick-off's wait (150), any.
#[derive(Debug, Clone, Copy)]
enum Active {
    Grace(u16),
    Ticks(u16),
}

fn active() -> impl Strategy<Value = Active> {
    prop_oneof![
        (0u16..=2).prop_map(Active::Grace),
        prop::sample::select(vec![149u16, 150, 151]).prop_map(Active::Ticks),
        any::<u16>().prop_map(Active::Ticks),
    ]
}

/// The restart's grace's ticks.
const GRACE: u16 = 100;

/// The game tick's bits added to it.
const GRACE_TICKS: u16 = 0x3F;

/// Where the ball is: offsets across and along from the goal the team attacks, or a place.
#[derive(Debug, Clone, Copy)]
enum BallAt {
    FromGoal(i16, i16),
    Place(i16, i16),
}

fn ball_at() -> impl Strategy<Value = BallAt> {
    prop_oneof![
        Just(BallAt::FromGoal(0, 0)),
        (
            prop::sample::select(EQUAL_OFFSETS.to_vec()),
            -1i16..=1,
            -1i16..=1,
            any::<bool>()
        )
            .prop_map(|(k, a, b, left)| BallAt::FromGoal(
                if left { -(k + a) } else { k + a },
                k + b
            )),
        (prop::sample::select(SQUARE_OFFSETS.to_vec()), -1i16..=1)
            .prop_map(|(k, b)| BallAt::FromGoal(0, k + b)),
        (-400i16..=400, 0i16..=700).prop_map(|(a, b)| BallAt::FromGoal(a, b)),
        (
            prop_oneof![prop::sample::select(X_EDGES.to_vec()), 0i16..=672],
            prop_oneof![prop::sample::select(Y_EDGES.to_vec()), 0i16..=880],
        )
            .prop_map(|(x, y)| BallAt::Place(x, y)),
        (any::<i16>(), any::<i16>()).prop_map(|(x, y)| BallAt::Place(bounded(x), bounded(y))),
    ]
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

fn info(state: &mut MatchState, team: TeamSide) -> &mut TeamInfo {
    state.teams.info_mut(team)
}

/// Who a pointer points at: none, the sentinel, a man of the team by his place, any sprite.
#[derive(Debug, Clone, Copy)]
enum Who {
    Null,
    Sentinel,
    Ours(u16),
    Any(u16),
}

fn who(null_weight: u32) -> impl Strategy<Value = Who> {
    prop_oneof![
        null_weight => Just(Who::Null),
        1 => Just(Who::Sentinel),
        20 => (0..TEAM_PLAYERS).prop_map(Who::Ours),
        2 => (0..PLAYERS).prop_map(Who::Any),
    ]
}

/// The pointer `who` of `team`.
fn pointer(who: Who, team: TeamSide) -> Pointer<SpriteId> {
    match who {
        Who::Null => Pointer::Null,
        Who::Sentinel => Pointer::Sentinel,
        Who::Ours(place) => Pointer::To(of(team, place)),
        Who::Any(slot) => Pointer::To(SpriteId::at_slot(slot).expect("a player")),
    }
}

/// A player's random fields for the search of the nearest facing: sent away, normal, full
/// direction's stray from the facing, distance, team number kept.
type Scanned = (bool, bool, u8, i32, bool);

fn scanned() -> impl Strategy<Value = Scanned> {
    (
        prop::bool::weighted(0.05),
        prop::bool::weighted(0.8),
        prop_oneof![
            Just(0u8),
            Just(16u8),
            Just(17u8),
            Just(239u8),
            Just(240u8),
            any::<u8>()
        ],
        prop_oneof![
            0i32..=6000,
            prop::sample::select(MARKING_EDGES.to_vec()),
            any::<i32>()
        ],
        prop::bool::weighted(0.95),
    )
}

/// The controlled man's facing: the eighth towards the goal his team attacks turned by a step
/// or none, a direction, any.
#[derive(Debug, Clone, Copy)]
enum Facing {
    AtGoal(i16),
    Direction(i16),
}

fn facing() -> impl Strategy<Value = Facing> {
    prop_oneof![
        4 => (-1i16..=1).prop_map(Facing::AtGoal),
        4 => (0..DIRECTIONS).prop_map(Facing::Direction),
        1 => Just(Facing::Direction(-1)),
        1 => any::<i16>().prop_map(Facing::Direction),
    ]
}

/// The controlled man's fields: facing, full direction's stray (else any), ball distance, his
/// place (else the state's).
type Man = (Facing, Option<i16>, i32, Option<(i16, i16)>);

fn man() -> impl Strategy<Value = Man> {
    (
        facing(),
        prop_oneof![3 => (-20i16..=20).prop_map(Some), 1 => Just(None)],
        prop_oneof![0i32..=1000, Just(800i32), Just(799i32), any::<i32>()],
        prop_oneof![
            2 => (
                prop_oneof![prop::sample::select(X_EDGES.to_vec()), 0i16..=672],
                prop_oneof![prop::sample::select(Y_EDGES.to_vec()), 0i16..=880],
            )
                .prop_map(Some),
            1 => Just(None),
        ],
    )
}

/// The controlled man near the ball: mostly aimed at the goal (up to two eighths off), his ball
/// distance far (no shot).
fn man_near() -> impl Strategy<Value = Man> {
    (
        prop_oneof![
            4 => (-2i16..=2).prop_map(Facing::AtGoal),
            1 => (0..DIRECTIONS).prop_map(Facing::Direction),
        ],
        prop_oneof![3 => (-20i16..=20).prop_map(Some), 1 => Just(None)],
        prop_oneof![Just(i32::MAX), prop::sample::select(MARKING_EDGES.to_vec())],
        prop_oneof![
            (
                prop::sample::select(X_EDGES.to_vec()),
                prop::sample::select(Y_EDGES.to_vec()),
            )
                .prop_map(Some),
            Just(None),
        ],
    )
}

/// The controlled man alone: at the box corridor's and the boxes' edges.
fn man_alone() -> impl Strategy<Value = Man> {
    (
        (0..DIRECTIONS).prop_map(Facing::Direction),
        prop_oneof![3 => (-20i16..=20).prop_map(Some), 1 => Just(None)],
        prop_oneof![0i32..=1000, any::<i32>()],
        (
            prop::sample::select(CORRIDOR_XS.to_vec()),
            prop::sample::select(BOX_YS.to_vec()),
        )
            .prop_map(Some),
    )
}

/// The eighth towards (`x`, `y`)'s goal for `team`, as the controls measure it.
fn at_goal(team: TeamSide, at: Point) -> i16 {
    let goal_y = match team {
        TeamSide::Top => GOAL_YS.1,
        TeamSide::Bottom => GOAL_YS.0,
    };
    let goal = Point {
        x: GOAL_X,
        y: goal_y,
    };
    let angle = calculate_delta(at, goal, ANGLE_SPEED, DeltaScale::UNSCALED)
        .direction
        .unwrap_or(0);
    ((u16::from(angle) + HALF_EIGHTH) & u16::from(u8::MAX)).cast_signed() >> EIGHTH_SHIFT
}

/// The team's fields: spin timer, very close, close, looking, pass or kick timer, aftertouch,
/// spin, the controlled player's direction, the pass's lead.
type Fields = ((i16, bool, bool), (i16, i16), (i16, i16, i16), i32);

fn fields() -> impl Strategy<Value = Fields> {
    (
        (
            prop_oneof![3 => Just(-1i16), 1 => Just(0i16), 1 => any::<i16>()],
            any::<bool>(),
            any::<bool>(),
        ),
        (
            prop_oneof![3 => Just(0i16), 1 => 1i16..=4, 1 => any::<i16>()],
            prop_oneof![0i16..=20, Just(12i16), Just(13i16), any::<i16>()],
        ),
        (
            prop_oneof![8 => 0i16..=3, 1 => Just(-1i16), 1 => any::<i16>()],
            prop_oneof![-1i16..=1, any::<i16>()],
            prop_oneof![0..DIRECTIONS, any::<i16>()],
        ),
        prop_oneof![Just(49i32), Just(50i32), -100i32..=100, any::<i32>()],
    )
}

/// A case: the state's and the rules' random parts.
type Case = (
    (u64, (TeamSide, bool, BallAt, i32), (u16, u16, bool)),
    ((bool, bool), u16, Active, u16),
    (u16, u16, Option<u16>, u8),
    (bool, bool, bool, bool),
    (u16, u16, u16, u16),
    (Who, Who, Man, Fields),
    (Who, Who, (i32, i32), bool),
    ((bool, bool), Vec<Scanned>, Option<u8>),
    (bool, Focus, (i16, i16)),
);

/// The balls near the controls' edges: the goal's distances' and the bands', the ends', the
/// fouls' and the spin's.
fn ball_at_edges() -> impl Strategy<Value = BallAt> {
    prop_oneof![
        (
            prop::sample::select(EQUAL_OFFSETS.to_vec()),
            -1i16..=1,
            -1i16..=1,
            any::<bool>()
        )
            .prop_map(|(k, a, b, left)| BallAt::FromGoal(
                if left { -(k + a) } else { k + a },
                k + b
            )),
        (prop::sample::select(SQUARE_OFFSETS.to_vec()), -1i16..=1)
            .prop_map(|(k, b)| BallAt::FromGoal(0, k + b)),
        (
            prop::sample::select(PAST_EDGE_OFFSETS.to_vec()),
            any::<bool>()
        )
            .prop_map(|((a, b), left)| BallAt::FromGoal(if left { -a } else { a }, b)),
        (
            -CLOSE_SHOT_OFFSETS..=CLOSE_SHOT_OFFSETS,
            -CLOSE_SHOT_OFFSETS..=CLOSE_SHOT_OFFSETS
        )
            .prop_map(|(a, b)| BallAt::FromGoal(a, b)),
        (
            prop::sample::select(X_EDGES.to_vec()),
            prop::sample::select(Y_EDGES.to_vec()),
        )
            .prop_map(|(x, y)| BallAt::Place(x, y)),
        (0i16..=672, prop::sample::select(Y_EDGES.to_vec())).prop_map(|(x, y)| BallAt::Place(x, y)),
    ]
}

/// What a case focuses on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    /// Nothing: the state's fields as drawn.
    Free,
    /// A man of the side near the ball, its ball not spun, the computer not waiting, no shot.
    Near,
    /// No man of the side near the ball, its ball not spun, a team-mate passed to about the
    /// pitch's edges, the sides the computer's.
    Alone,
}

/// The cases with the play state drawn by `play`, the ball by `ball`, the controlled man by
/// `man`, focused on `focus`.
fn case(
    play: impl Strategy<Value = u16>,
    ball: impl Strategy<Value = BallAt>,
    man: impl Strategy<Value = Man>,
    focus: Focus,
) -> impl Strategy<Value = Case> {
    (
        (
            1..u64::MAX,
            (team(), any::<bool>(), ball, -1i32..=1),
            (play, game_state(), prop::bool::weighted(0.9)),
        ),
        (
            (any::<bool>(), any::<bool>()),
            prop_oneof![prop::sample::select(TOTAL_EDGES.to_vec()), any::<u16>()],
            active(),
            prop_oneof![4 => Just(0u16), 1 => any::<u16>()],
        ),
        (
            any::<u16>(),
            any::<u16>(),
            prop_oneof![
                Just(None),
                (0u16..8).prop_map(Some),
                any::<u16>().prop_map(Some)
            ],
            any::<u8>(),
        ),
        (
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.05),
            prop::bool::weighted(0.05),
        ),
        (
            prop_oneof![Just(0u16), Just(1u16), any::<u16>()],
            prop_oneof![3 => Just(0u16), 1 => Just(1u16), 1 => any::<u16>()],
            prop_oneof![(-3i16..=3).prop_map(i16::cast_unsigned), any::<u16>()],
            any::<u16>(),
        ),
        (who(2), who(5), man, fields()),
        (
            who(5),
            who(5),
            (
                prop_oneof![
                    prop::sample::select(MARKING_EDGES.to_vec()),
                    0i32..=8000,
                    any::<i32>()
                ],
                prop_oneof![
                    prop::sample::select(MARKING_EDGES.to_vec()),
                    0i32..=8000,
                    any::<i32>()
                ],
            ),
            prop::bool::weighted(0.97),
        ),
        (
            (prop::bool::weighted(0.15), prop::bool::weighted(0.15)),
            prop::collection::vec(scanned(), usize::from(PLAYERS)),
            prop_oneof![3 => prop::sample::select(DRAWS.to_vec()).prop_map(Some), 1 => any::<u8>().prop_map(Some), 1 => Just(None)],
        ),
        (
            prop::bool::weighted(0.1),
            Just(focus),
            (
                prop::sample::select(MATE_XS.to_vec()),
                prop::sample::select(MATE_YS.to_vec()),
            ),
        ),
    )
}

/// Case `case` run on both sides: the states after alike (skipped when ours refuses it).
fn check(case: Case) -> Result<(), TestCaseError> {
    let (
        (seed, (team, dos, ball, ball_moving), (play, game_state, last_played)),
        (computers, total, active, result_timer),
        (tick, frame, camera, turn_flags),
        (shoot_out, penalty, subs, reset),
        (counter, resume, turn_way, max_stoppage),
        (controlled, passed_to, man, fields),
        (their_controlled, their_passed_to, their_distances, opponents_kept),
        (humans, players, fixed),
        (shooting, focus, mate_at),
    ) = case;
    let mut oracle = Oracle::lock();
    let mut state = random_state(&mut oracle, seed, Shape::default());
    bound_sprites(&mut state);
    let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
    let opponents = other(team);
    let near = focus == Focus::Near;
    let alone = focus == Focus::Alone;
    let controlled = if (near || alone) && !matches!(controlled, Who::Ours(_)) {
        Pointer::To(of(team, 9))
    } else {
        pointer(controlled, team)
    };
    let goal_y = match team {
        TeamSide::Top => GOAL_YS.1,
        TeamSide::Bottom => GOAL_YS.0,
    };
    let (ball_x, ball_y) = match ball {
        BallAt::FromGoal(across, along) => (
            GOAL_X.wrapping_add(across),
            match team {
                TeamSide::Top => goal_y.wrapping_sub(along),
                TeamSide::Bottom => goal_y.wrapping_add(along),
            },
        ),
        BallAt::Place(x, y) => (x, y),
    };
    let facing = match man.0 {
        Facing::AtGoal(turn) => {
            at_goal(
                team,
                Point {
                    x: ball_x,
                    y: ball_y,
                },
            )
            .wrapping_add(turn)
                & (DIRECTIONS - 1)
        }
        Facing::Direction(direction) => direction,
    };
    state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
    state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
    let full = facing.wrapping_mul(EIGHTH);
    for (slot, &(away, normal, stray, distance, numbered)) in (0..PLAYERS).zip(&players) {
        let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
        sprite.sent_away = i16::from(away);
        sprite.player_state = if normal {
            u8::from(PlayerState::Normal)
        } else {
            sprite.player_state
        };
        sprite.full_direction = full.wrapping_add(i16::from(stray.cast_signed()));
        sprite.ball_distance = distance;
        if numbered {
            sprite.team_number = if slot < TEAM_PLAYERS { 1 } else { 2 };
        }
    }
    state.flow.game_state_pl = play;
    state.flow.game_state = game_state;
    state.flow.stoppage_timer_total = total;
    state.flow.stoppage_timer_active = match active {
        Active::Grace(offset) => ((tick & GRACE_TICKS) + GRACE + offset).wrapping_sub(1),
        Active::Ticks(ticks) => ticks,
    };
    state.flow.result_timer = result_timer;
    state.flow.ai_max_stoppage_time = max_stoppage;
    state.clock.current_game_tick = tick;
    state.clock.frame_count = frame;
    state.camera.camera_direction = camera.unwrap_or(facing.cast_unsigned());
    state.ball.player_turn_flags = turn_flags;
    state.ball.last_team_played_before_break = if last_played {
        Pointer::To(team)
    } else {
        state.ball.last_team_played_before_break
    };
    state.penalties.playing_penalties = u16::from(shoot_out);
    state.bench.penalty = u16::from(penalty);
    state.bench.in_substitutes_menu = u16::from(subs);
    state.ai.ai_counter = counter;
    state.ai.ai_resume_play_timer = if near { 0 } else { resume };
    state.ai.ai_turn_direction = turn_way;
    state.teams.top_team_data.player_number = i16::from(humans.0 && !alone);
    state.teams.bottom_team_data.player_number = i16::from(humans.1 && !alone);
    let sprite = &mut state.sprites[SpriteId::Ball];
    sprite.x = Fixed::from_parts(ball_x, 0);
    sprite.y = Fixed::from_parts(ball_y, 0);
    sprite.delta_y = Fixed::from_raw(ball_moving);
    if ball_moving == 0 {
        // Lying still: the Amiga's man in front of a goal goes to it when the man passed to is
        // off the pitch (a correction of ours).
        sprite.speed = 0;
    }
    if !shooting || near || alone {
        sprite.z = Fixed::from_parts(0, 0);
    }
    let ((spin_timer, very_close, close), (looking, pass_kick), (touch, spin, pl_direction), lead) =
        fields;
    let held = info(&mut state, team);
    held.reset_controls = i16::from(reset);
    held.controlled_player = controlled;
    held.pass_to_player = pointer(passed_to, team);
    held.spin_timer = spin_timer;
    held.pl_very_close_to_ball = i8::from(very_close);
    held.pl_close_to_ball = i8::from(close);
    held.field_84 = looking;
    held.pass_kick_timer = pass_kick;
    if near {
        held.spin_timer = -1;
        held.pl_close_to_ball = 1;
        held.pass_kick_timer = pass_kick.rem_euclid(RESUME_DELAY);
    }
    if alone {
        held.spin_timer = -1;
        held.pl_close_to_ball = 0;
        held.pl_very_close_to_ball = 0;
        if !matches!(passed_to, Who::Ours(_)) {
            held.pass_to_player = Pointer::To(of(team, 10));
        }
    }
    held.ai_after_touch_strength = touch;
    held.ai_ball_spin_direction = spin;
    held.controlled_pl_direction = pl_direction;
    if opponents_kept {
        held.opponents_team = Pointer::To(opponents);
    }
    let mate = held.pass_to_player;
    if let Pointer::To(player) = controlled {
        let (_, stray, distance, place) = man;
        let sprite = &mut state.sprites[player];
        sprite.direction = facing;
        if let Some((x, y)) = place {
            sprite.x = Fixed::from_parts(x, 0);
            sprite.y = Fixed::from_parts(y, 0);
        }
        sprite.full_direction =
            stray.map_or(sprite.full_direction, |stray| full.wrapping_add(stray));
        sprite.ball_distance = distance;
        if let Pointer::To(mate) = mate
            && mate != player
        {
            let mate = &mut state.sprites[mate];
            mate.ball_distance = distance.wrapping_add(lead);
            if alone {
                mate.x = Fixed::from_parts(mate_at.0, 0);
                mate.y = Fixed::from_parts(mate_at.1, 0);
            }
        }
    }
    let them = info(&mut state, opponents);
    them.controlled_player = pointer(their_controlled, opponents);
    them.pass_to_player = pointer(their_passed_to, opponents);
    for (who, distance) in [
        (them.controlled_player, their_distances.0),
        (them.pass_to_player, their_distances.1),
    ] {
        if let Pointer::To(marker) = who
            && Pointer::To(marker) != controlled
        {
            state.sprites[marker].ball_distance = distance;
        }
    }
    let rules = MatchRules {
        fixed_random: fixed,
        team1_computer: computers.0,
        team2_computer: computers.1,
        ..upstream_rules()
    };
    let setting = Setting {
        style,
        rules: rules.clone(),
        ..Setting::default()
    };
    let ours = |state: &mut MatchState| set_controls_direction(state, style, &rules, team);
    if ours(&mut state.clone()).is_err() {
        return Ok(());
    }
    alike_answer(
        &mut oracle,
        (&state, &setting),
        MatchFn::AiSetControlsDirection(code(team)),
        |state| {
            ours(state).expect("accepted");
            0
        },
    )?;
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16_384))]

    #[test]
    fn the_computer_s_controls_out_of_play_are_upstream_s(
        case in case(
            prop_oneof![19 => Just(PlayState::Stopped.word()), 1 => any::<u16>()],
            prop_oneof![ball_at(), ball_at_edges()],
            man(),
            Focus::Free,
        ),
    ) {
        check(case)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8192))]

    #[test]
    fn the_computer_s_controls_in_play_are_upstream_s(
        case in case(Just(PlayState::InProgress.word()), ball_at(), man(), Focus::Free),
    ) {
        check(case)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8192))]

    #[test]
    fn the_computer_s_controls_near_the_ball_are_upstream_s(
        case in case(Just(PlayState::InProgress.word()), ball_at_edges(), man_near(), Focus::Near),
    ) {
        check(case)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_computer_s_controls_of_a_man_alone_are_upstream_s(
        case in case(Just(PlayState::InProgress.word()), ball_at(), man_alone(), Focus::Alone),
    ) {
        check(case)?;
    }
}
