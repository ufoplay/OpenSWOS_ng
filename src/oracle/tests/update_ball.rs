//! `openswos_core::match_engine::ball_physics`' ball frame against upstream's src/ball_physics.c
//! `UpdateBall` and `DoGoalkeeperSprites`, run on a random match state on both sides: the ball
//! at every branch's edges (the pitch's sides and ends while stopped, the goals' depths, frames,
//! mouths and bars, the woodwork's bands, the touchlines), moving or still, rising, falling and
//! bouncing on every pitch, held by a goalkeeper (a substitute coming on), hidden; both styles;
//! a diving goalkeeper's pictures and frames at their tables' edges. Cases ours refuses
//! (upstream reads past its frames or heights, or through a team or player that is none) are
//! left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_common::FixedName;
use openswos_core::match_engine::ball_physics::{do_goalkeeper_sprites, update_ball};
use openswos_core::match_engine::game_types::PlayState;
use openswos_core::match_engine::ids::FrameArray;
use openswos_core::match_engine::portable::{FrameRef, Pointer, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::rules::{MatchRules, PitchSurface};
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// A short name's bytes (a game record's player's).
const SHORT_NAME_LEN: usize = 15;

/// `ST_KEEPER_HOLDS_BALL`.
const KEEPER_HOLDS_BALL: u16 = 3;

/// The ball's x at the branches' edges.
const X_EDGES: [i16; 22] = [
    52, 53, 54, 80, 81, 82, 296, 297, 298, 302, 303, 304, 366, 367, 368, 372, 373, 374, 590, 591,
    618, 619,
];

/// The ball's y at the branches' edges.
const Y_EDGES: [i16; 30] = [
    99, 100, 101, 112, 113, 114, 118, 119, 120, 123, 124, 128, 129, 130, 132, 133, 448, 449, 450,
    765, 766, 769, 770, 777, 778, 779, 784, 785, 799, 800,
];

/// The ball's height at the branches' edges.
const Z_EDGES: [i16; 12] = [0, 4, 5, 6, 10, 11, 15, 16, 17, 19, 20, 21];

/// The vertical steps at the woodwork's and the bounces' edges (16.16).
const STEP_EDGES: [i32; 8] = [
    -0x5001, -0x5000, 0x5000, 0x5001, -0x1_0000, -0x8000, 0x2_0000, 1,
];

/// The pitches.
const PITCHES: [PitchSurface; 7] = [
    PitchSurface::Frozen,
    PitchSurface::Muddy,
    PitchSurface::Wet,
    PitchSurface::Soft,
    PitchSurface::Normal,
    PitchSurface::Dry,
    PitchSurface::Hard,
];

/// The ball's x, the goal frame's and mouth's edges (one more than the frame's own).
const GOAL_XS: [i16; 14] = [
    296, 297, 298, 302, 303, 304, 336, 366, 367, 368, 372, 373, 374, 375,
];

/// The ball's y at the goals' depths', backs', bars' steps' and the woodwork's edges.
const GOAL_YS: [i16; 32] = [
    112, 113, 114, 118, 119, 120, 122, 123, 124, 125, 127, 128, 129, 130, 132, 133, 765, 766, 767,
    769, 770, 771, 777, 778, 779, 783, 784, 785, 120, 121, 126, 131,
];

/// The ball's height at the bars' and the goal's top's edges.
const GOAL_ZS: [i16; 11] = [9, 10, 11, 12, 14, 15, 16, 17, 18, 19, 20];

/// Destinations' offsets and speeds whose vertical step is exactly the woodwork's strong edge:
/// -0x5000 at the Amiga's scale, 0x5000 at the DOS release's (found by brute force).
const STRONG_EDGES: [((i16, i16), i16); 4] = [
    ((-39, -200), 160),
    ((-37, -200), 160),
    ((36, 50), 296),
    ((-37, 50), 296),
];

/// A frame's start: the ball's vertical speed before gravity, to fall onto the ground exactly
/// (`Land`) or to bounce one past the last bounce's edge (`LastBounce`), else as drawn.
#[derive(Debug, Clone, Copy)]
enum Fall {
    Drawn,
    Land(i32),
    LastBounce(i32),
}

/// The ball's vertical speed whose step after `gravity` is `step` (odd).
fn before_gravity(step: i32, gravity: u32) -> i32 {
    step.wrapping_add(gravity.cast_signed())
}

/// The rising speed after a bounce of falling step `-rising` on a pitch losing `bounce` of 256.
fn bounced(rising: i32, bounce: u16) -> i32 {
    let [_, _, high, low] = (rising >> 8).to_be_bytes();
    let dampening = u32::from(u16::from_be_bytes([high, low])) * u32::from(bounce);
    rising.wrapping_sub(dampening.cast_signed()) | 1
}

/// The goalkeepers' diving pictures' firsts, both sets of both goalkeepers'.
const DIVE_BASES: [i16; 4] = [0x359, 0x393, 0x3CD, 0x407];

fn team_pointer() -> impl Strategy<Value = Pointer<TeamSide>> {
    prop_oneof![
        10 => Just(Pointer::To(TeamSide::Top)),
        10 => Just(Pointer::To(TeamSide::Bottom)),
        1 => Just(Pointer::Null),
    ]
}

/// `state`'s teams the game's: their tables, opponents, statistics, records and numbers, the
/// records' names terminated.
fn the_game(state: &mut MatchState) {
    for (info, (slot, side, other, number)) in [
        &mut state.teams.top_team_data,
        &mut state.teams.bottom_team_data,
    ]
    .into_iter()
    .zip([
        (0, TeamSide::Top, TeamSide::Bottom, 1),
        (TEAM_PLAYERS, TeamSide::Bottom, TeamSide::Top, 2),
    ]) {
        info.sprites_table = Pointer::To(SpritesTableSlot(slot));
        info.opponents_team = Pointer::To(other);
        info.team_stats = Pointer::To(side);
        info.in_game_team = Pointer::To(side);
        info.team_number = number;
    }
    let mut name = [0; SHORT_NAME_LEN];
    name[..5].copy_from_slice(b"SMITH");
    for record in [
        &mut state.teams.top_team_in_game,
        &mut state.teams.bottom_team_in_game,
    ] {
        for player in &mut record.players {
            player.short_name = FixedName::from_bytes(name);
        }
    }
}

/// The held ball's and the restart's fields: a goalkeeper's ball, a substitute coming on, the
/// team restarting, the team substituting (else the restarting one), the controlled players,
/// who has the ball.
type Held = (
    bool,
    bool,
    Pointer<TeamSide>,
    Option<Pointer<TeamSide>>,
    Pointer<SpriteId>,
    (bool, bool),
);

/// A case of the ball's frame.
struct Case {
    seed: u64,
    dos: bool,
    pitch: PitchSurface,
    hidden: bool,
    in_play: bool,
    game_state: Option<u16>,
    at: ((i16, u16), (i16, u16), Fixed),
    motion: (i16, i32, (i16, i16), bool),
    fall: Fall,
    picture: (Option<i16>, Option<(bool, i16)>),
    held: Held,
    last_team: Pointer<TeamSide>,
    tick: u16,
    fixed: Option<u8>,
}

/// `case` run on both sides: the states after alike (skipped when ours refuses it).
fn check(case: Case) -> Result<(), TestCaseError> {
    let Case {
        seed,
        dos,
        pitch,
        hidden,
        in_play,
        game_state,
        at,
        motion,
        fall,
        picture,
        held,
        last_team,
        tick,
        fixed,
    } = case;
    let ((x, x_fraction), (y, y_fraction), z) = at;
    let (speed, delta_z, (dest_x, dest_y), moving) = motion;
    let (image, frames) = picture;
    let (holding, substituting, restarting, substitutes, controlled, has_ball) = held;
    let mut oracle = Oracle::lock();
    let mut state = random_state(&mut oracle, seed, Shape::default());
    let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
    the_game(&mut state);
    state.flow.hide_ball = u16::from(hidden);
    state.flow.game_state_pl = if in_play {
        PlayState::InProgress.word()
    } else {
        PlayState::Stopped.word()
    };
    if let Some(game_state) = game_state {
        state.flow.game_state = game_state;
    }
    if holding {
        state.flow.game_state = KEEPER_HOLDS_BALL;
    }
    state.clock.current_game_tick = tick;
    let gravity = style.ball().gravity;
    let ball = &mut state.sprites[SpriteId::Ball];
    ball.x = Fixed::from_parts(x, x_fraction);
    ball.y = Fixed::from_parts(y, y_fraction);
    ball.speed = speed;
    (ball.z, ball.delta_z) = match fall {
        Fall::Drawn => (z, Fixed::from_raw(delta_z)),
        Fall::Land(height) => (
            Fixed::from_raw(height | 1),
            Fixed::from_raw(before_gravity(-(height | 1), gravity)),
        ),
        Fall::LastBounce(offset) => {
            let rising = (0xA000..0x2_0000)
                .step_by(2)
                .map(|rising| rising | 1)
                .find(|&rising| bounced(rising, pitch.bounce()) == 0xA001 + 2 * offset)
                .unwrap_or(0xA001);
            (
                Fixed::from_raw(0),
                Fixed::from_raw(before_gravity(-rising, gravity)),
            )
        }
    };
    ball.dest_x = if moving { x.wrapping_add(dest_x) } else { x };
    ball.dest_y = if moving { y.wrapping_add(dest_y) } else { y };
    if let Some(image) = image {
        ball.image_index = image;
    }
    if let Some((moving_frames, index)) = frames {
        let array = if moving_frames {
            FrameArray::BallMovingFrameIndices
        } else {
            FrameArray::BallStaticFrameIndices
        };
        ball.frame_indices_table = Pointer::To(FrameRef { array, element: 0 });
        ball.frame_index = index;
    }
    state.ball.last_team_played_before_break = restarting;
    state.ball.last_team_played = last_team;
    state.bench.substitute_in_progress = u16::from(substituting);
    state.bench.team_that_substitutes = substitutes.unwrap_or(restarting);
    for (info, has) in [
        &mut state.teams.top_team_data,
        &mut state.teams.bottom_team_data,
    ]
    .into_iter()
    .zip([has_ball.0, has_ball.1])
    {
        info.controlled_player = controlled;
        info.player_has_ball = i16::from(has);
    }
    let rules = MatchRules {
        pitch,
        fixed_random: fixed,
        ..upstream_rules()
    };
    let setting = Setting {
        style,
        rules: rules.clone(),
        ..Setting::default()
    };
    let ours = |state: &mut MatchState| update_ball(state, style, &rules);
    if ours(&mut state.clone()).is_err() {
        return Ok(());
    }
    alike_answer(
        &mut oracle,
        (&state, &setting),
        MatchFn::UpdateBall,
        |state| {
            ours(state).expect("accepted");
            0
        },
    )?;
    Ok(())
}

/// The held ball's and the restart's fields.
fn held() -> impl Strategy<Value = Held> {
    (
        prop::bool::weighted(0.2),
        prop::bool::weighted(0.2),
        team_pointer(),
        prop_oneof![3 => Just(None), 1 => team_pointer().prop_map(Some)],
        prop_oneof![3 => Just(Pointer::To(SpriteId::Goalie1)), 3 => Just(Pointer::To(SpriteId::Goalie2)), 1 => Just(Pointer::Null)],
        (prop::bool::weighted(0.3), prop::bool::weighted(0.3)),
    )
}

/// The ball's picture: its picture's index, its frame array and frame.
fn picture() -> impl Strategy<Value = (Option<i16>, Option<(bool, i16)>)> {
    (
        prop_oneof![2 => Just(None), 1 => prop::sample::select(vec![-1i16, 0, 1]).prop_map(Some)],
        prop_oneof![2 => Just(None), 1 => (any::<bool>(), 0i16..=4).prop_map(Some)],
    )
}

/// The game state: as drawn, or a half's or the game's end, a goal kick's.
fn game_state() -> impl Strategy<Value = Option<u16>> {
    prop_oneof![2 => Just(None), 1 => prop::sample::select(vec![1u16, 2, 3, 29, 30]).prop_map(Some)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_ball_s_frame_is_upstream_s(
        seed in 1..u64::MAX,
        (dos, pitch, hidden, in_play, game_state) in (
            any::<bool>(),
            prop::sample::select(PITCHES.to_vec()),
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.6),
            game_state(),
        ),
        at in (
            (prop_oneof![prop::sample::select(X_EDGES.to_vec()), 40i16..=640, any::<i16>()], any::<u16>()),
            (prop_oneof![prop::sample::select(Y_EDGES.to_vec()), 80i16..=820, any::<i16>()], any::<u16>()),
            prop_oneof![prop::sample::select(Z_EDGES.to_vec()).prop_map(|z| Fixed::from_parts(z, 0)), any::<i32>().prop_map(Fixed::from_raw)],
        ),
        motion in (
            prop_oneof![Just(0i16), 1i16..=0x0100, 0x0100i16..=0x1000, any::<i16>()],
            prop_oneof![Just(0i32), prop::sample::select(STEP_EDGES.to_vec()), -0x4_0000i32..=0x4_0000, any::<i32>()],
            // Not a word's range apart: upstream's difference of -32768 is undefined.
            (prop_oneof![-60i16..=60, (i16::MIN + 1)..=i16::MAX], prop_oneof![-60i16..=60, (i16::MIN + 1)..=i16::MAX]),
            prop::bool::weighted(0.7),
        ),
        (fall, picture, held) in (
            prop_oneof![
                6 => Just(Fall::Drawn),
                1 => prop_oneof![1i32..=0x10, 0x100..=0x2_0000].prop_map(Fall::Land),
                1 => (-1i32..=1).prop_map(Fall::LastBounce),
            ],
            picture(),
            held(),
        ),
        (last_team, tick, fixed) in (
            prop_oneof![Just(Pointer::To(TeamSide::Top)), Just(Pointer::To(TeamSide::Bottom))],
            any::<u16>(),
            prop_oneof![Just(None), any::<u8>().prop_map(Some)],
        ),
    ) {
        check(Case { seed, dos, pitch, hidden, in_play, game_state, at, motion, fall, picture, held, last_team, tick, fixed })?;
    }

    #[test]
    fn the_ball_in_the_goals_and_on_the_woodwork_is_upstream_s(
        seed in 1..u64::MAX,
        (dos, pitch, in_play) in (any::<bool>(), prop::sample::select(PITCHES.to_vec()), any::<bool>()),
        (x, y, z) in (
            prop::sample::select(GOAL_XS.to_vec()),
            prop::sample::select(GOAL_YS.to_vec()),
            prop::sample::select(GOAL_ZS.to_vec()),
        ),
        (motion, strong) in (
            (
                prop_oneof![3 => Just(0i16), 1 => 1i16..=0x0300],
                prop_oneof![Just(0i32), -0x2_0000i32..=0x2_0000],
                (-40i16..=40, prop_oneof![-200i16..=-50, 50i16..=200]),
                any::<bool>(),
            ),
            prop_oneof![3 => Just(None), 1 => prop::sample::select(STRONG_EDGES.to_vec()).prop_map(Some)],
        ),
        (tick, held) in (any::<u16>(), held()),
    ) {
        let motion = match strong {
            Some((offsets, speed)) => (speed, motion.1, offsets, true),
            None => motion,
        };
        let case = Case {
            seed,
            dos,
            pitch,
            hidden: false,
            in_play,
            game_state: None,
            at: ((x, 0), (y, 0), Fixed::from_parts(z, 0)),
            motion,
            fall: Fall::Drawn,
            picture: (None, None),
            held: (false, held.1, held.2, held.3, held.4, held.5),
            last_team: Pointer::To(TeamSide::Top),
            tick,
            fixed: None,
        };
        check(case)?;
    }

    #[test]
    fn a_diving_goalkeeper_s_ball_is_upstream_s(
        seed in 1..u64::MAX,
        (dos, diving, numbers) in (
            any::<bool>(),
            prop::array::uniform4(prop::bool::weighted(0.3)),
            prop_oneof![Just((1i16, 2i16)), Just((2i16, 1i16)), (any::<i16>(), any::<i16>())],
        ),
        (pictures, frames) in (
            prop::array::uniform2(prop_oneof![
                (prop::sample::select(DIVE_BASES.to_vec()), -1i16..=29).prop_map(|(base, at)| base + at),
                any::<i16>(),
            ]),
            prop::array::uniform2(prop_oneof![-1i16..=7, any::<i16>()]),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        let [top_right, top_left, bottom_right, bottom_left] = diving;
        let teams = &mut state.teams;
        teams.top_team_data.goalkeeper_diving_right = i16::from(top_right);
        teams.top_team_data.goalkeeper_diving_left = i16::from(top_left);
        teams.bottom_team_data.goalkeeper_diving_right = i16::from(bottom_right);
        teams.bottom_team_data.goalkeeper_diving_left = i16::from(bottom_left);
        (teams.top_team_data.team_number, teams.bottom_team_data.team_number) = numbers;
        for ((keeper, picture), frame) in [SpriteId::Goalie1, SpriteId::Goalie2].into_iter().zip(pictures).zip(frames) {
            state.sprites[keeper].image_index = picture;
            state.sprites[keeper].frame_switch_counter = frame;
        }
        let setting = Setting { style, ..Setting::default() };
        let ours = |state: &mut MatchState| do_goalkeeper_sprites(state, style);
        if ours(&mut state.clone()).is_err() {
            return Ok(());
        }
        alike_answer(&mut oracle, (&state, &setting), MatchFn::DoGoalkeeperSprites, |state| {
            ours(state).expect("accepted");
            0
        })?;
    }
}
