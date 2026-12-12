//! `openswos_core::match_engine::tackle_foul`'s tackles against upstream's src/tackle_foul.c,
//! each run on a random match state on both sides (the teams' records, tables, opponents and
//! statistics the game's): the ball tackled weakly and strongly (random turns, speeds, the
//! opponent on the ball near or clear), a tackler's time down (his skill, a human's or the
//! computer's), a player tackled (his injury over every game length, training, his team's
//! quota, a recording's fixed draw), the foul test after a tackle (its cards: the penalty areas,
//! the last man, the card's chance, the more fouls tweak) and the restart it gives (penalties,
//! free kicks by column, fouls), a goalkeeper's catch, a tackle begun. Cases ours refuses
//! (upstream halts or reads past its tables) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state};
use openswos_core::match_engine::game_types::PlayState;
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape, TackleState};
use openswos_core::match_engine::tackle_foul::{
    goalkeeper_caught_the_ball, player_begin_tackling, player_tackled,
    player_tackled_the_ball_strong, player_tackled_the_ball_weak, player_tackling_test_foul,
    set_player_downtime_after_tackle, test_foul_for_penalty_and_free_kick,
};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use openswos_rng::Generator;
use proptest::prelude::*;

/// The directions a sprite faces.
const DIRECTIONS: i16 = 8;

/// The players of both teams.
const PLAYERS: u16 = 2 * TEAM_PLAYERS;

/// The tackles' functions' indices in the oracle's list.
const WEAK: u8 = 0;
/// See [`WEAK`].
const STRONG: u8 = 1;
/// See [`WEAK`].
const DOWNTIME: u8 = 2;
/// See [`WEAK`].
const TACKLED: u8 = 3;
/// See [`WEAK`].
const TEST_FOUL: u8 = 4;
/// See [`WEAK`].
const KEEPER_CAUGHT: u8 = 5;
/// See [`WEAK`].
const RESTART: u8 = 6;

/// The pitch's edges a foul's place is drawn around: x, y.
const FOUL_XS: [i16; 12] = [80, 81, 152, 153, 192, 193, 309, 362, 478, 479, 590, 591];

/// See [`FOUL_XS`].
const FOUL_YS: [i16; 12] = [128, 129, 215, 216, 330, 331, 566, 567, 682, 683, 769, 770];

fn style() -> impl Strategy<Value = &'static dyn GameStyle> {
    prop_oneof![
        Just(&Amiga50Hz as &'static dyn GameStyle),
        Just(&Dos70Hz as &'static dyn GameStyle),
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

/// A player of `team`: his place in its table.
fn of(team: TeamSide, place: u16) -> SpriteId {
    let first = match team {
        TeamSide::Top => 0,
        TeamSide::Bottom => TEAM_PLAYERS,
    };
    SpriteId::at_slot(first + place % TEAM_PLAYERS).expect("a player")
}

/// `state`'s teams the game's: their records, tables, opponents, statistics, numbers; every
/// player of the teams' on the pitch facing `directions`, of ordinal by his place, about half
/// the sprites shown.
fn the_game(state: &mut MatchState, directions: &[i16], shown: &[bool]) {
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
        info.team_stats = Pointer::To(team);
        info.team_number = number;
    }
    for slot in 0..PLAYERS {
        let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
        sprite.team_number = if slot < TEAM_PLAYERS { 1 } else { 2 };
        sprite.player_ordinal = i16::try_from(slot % TEAM_PLAYERS + 1).expect("11");
        sprite.direction = directions[usize::from(slot)];
        sprite.cards = 0;
    }
    state.sprites[SpriteId::Referee].direction = directions[0];
    for game in [
        &mut state.teams.top_team_in_game,
        &mut state.teams.bottom_team_in_game,
    ] {
        for record in &mut game.players {
            record.num_yellow_cards = 0;
            record.previous_cards = 0;
        }
    }
    for (&sprite, &shown) in SpriteId::ALL
        .iter()
        .zip(shown.iter().chain(std::iter::repeat(&false)))
    {
        if SpriteId::ALL
            .iter()
            .position(|&s| s == sprite)
            .expect("listed")
            >= usize::from(PLAYERS)
        {
            state.sprites[sprite].visible = i16::from(shown);
        }
    }
}

/// The tackler near the victim: by up to 5 pixels each way, or farther.
fn near() -> impl Strategy<Value = (i16, i16)> {
    prop_oneof![3 => (-5i16..=5, -5i16..=5), 1 => (-20i16..=20, -20i16..=20)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_tackles_are_upstream_s(
        seed in 1..u64::MAX,
        (team, place, victim_place) in (team(), 0..TEAM_PLAYERS, 0..TEAM_PLAYERS),
        directions in prop::collection::vec(0..DIRECTIONS, usize::from(PLAYERS)),
        shown in prop::collection::vec(any::<bool>(), SpriteId::ALL.len()),
        (allowed, speed, human) in (prop_oneof![-1i16..DIRECTIONS, any::<i16>()], any::<i16>(), any::<bool>()),
        ((victim_x, victim_y), offset, ball_distance) in (
            (prop_oneof![prop::sample::select(FOUL_XS.to_vec()), 0i16..=700], prop_oneof![prop::sample::select(FOUL_YS.to_vec()), 0i16..=900]),
            near(),
            prop_oneof![Just(8i32), Just(9i32), Just(800i32), Just(801i32), 0i32..=2000],
        ),
        (controlled, tackle_state, skill, computer) in (
            any::<bool>(),
            prop_oneof![0i16..=2, any::<i16>()],
            prop_oneof![0i8..=7, any::<i8>()],
            any::<bool>(),
        ),
        (training, quota, game_length, injuries, fixed) in (
            prop::bool::weighted(0.2),
            0u16..=2,
            prop_oneof![0u16..=3, any::<u16>()],
            prop_oneof![Just(0i8), Just(0x20i8), any::<i8>()],
            prop_oneof![Just(None), any::<u8>().prop_map(Some)],
        ),
        (card_chance, more_fouls, tick, cpu_cards, play, style) in (
            0i16..=16,
            any::<bool>(),
            any::<u16>(),
            any::<bool>(),
            prop_oneof![Just(PlayState::InProgress.word()), Just(PlayState::Stopped.word())],
            style(),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        the_game(&mut state, &directions, &shown);
        let player = of(team, place);
        let opponents = other(team);
        let victim = of(opponents, victim_place);
        state.flow.game_state_pl = play;
        state.clock.current_game_tick = tick;
        state.bench.team1_num_allowed_injuries = quota;
        state.bench.team2_num_allowed_injuries = quota;
        let info = match team { TeamSide::Top => &mut state.teams.top_team_data, TeamSide::Bottom => &mut state.teams.bottom_team_data };
        info.current_allowed_direction = allowed;
        info.player_number = i16::from(human);
        let them = match opponents { TeamSide::Top => &mut state.teams.top_team_data, TeamSide::Bottom => &mut state.teams.bottom_team_data };
        them.controlled_player = if controlled { Pointer::To(victim) } else { Pointer::Null };
        let v = &mut state.sprites[victim];
        v.x = Fixed::from_parts(victim_x, 0);
        v.y = Fixed::from_parts(victim_y, 0);
        v.ball_distance = ball_distance;
        let p = &mut state.sprites[player];
        p.x = Fixed::from_parts(victim_x.wrapping_add(offset.0), 0);
        p.y = Fixed::from_parts(victim_y.wrapping_add(offset.1), 0);
        p.speed = speed;
        p.tackle_state = tackle_state.into();
        p.tackling_timer = if computer { -1 } else { 0 };
        for game in [&mut state.teams.top_team_in_game, &mut state.teams.bottom_team_in_game] {
            for record in &mut game.players {
                record.tackling = skill;
                record.injuries_bitfield = injuries;
            }
        }
        let rules = MatchRules { training, game_length, card_chance, more_fouls, cpu_cards, fixed_random: fixed, ..MatchRules::default() };
        let setting = Setting { style, rules: rules.clone(), ..Setting::default() };
        let calls: [(u8, SpriteId, TeamSide); 7] = [
            (WEAK, player, team),
            (STRONG, player, team),
            (DOWNTIME, player, team),
            (TACKLED, victim, opponents),
            (TEST_FOUL, player, team),
            (KEEPER_CAUGHT, player, team),
            (RESTART, victim, team),
        ];
        for (index, sprite, side) in calls {
            let ours = |state: &mut MatchState| match index {
                WEAK => player_tackled_the_ball_weak(state, sprite, side),
                STRONG => player_tackled_the_ball_strong(state, sprite, side),
                DOWNTIME => set_player_downtime_after_tackle(state, sprite, side),
                TACKLED => player_tackled(state, &rules, sprite, side),
                TEST_FOUL => player_tackling_test_foul(state, (&rules, style), sprite, side),
                KEEPER_CAUGHT => goalkeeper_caught_the_ball(state, sprite, side),
                _ => test_foul_for_penalty_and_free_kick(state, (&rules, style), sprite, side),
            };
            if ours(&mut state.clone()).is_err() {
                continue;
            }
            alike_answer(&mut oracle, (&state, &setting), MatchFn::Tackle(index, sprite.slot(), code(side)), |state| {
                ours(state).expect("the tackle");
                0
            })?;
        }
        let pressed = directions[usize::from(place)];
        let begun = |state: &mut MatchState| player_begin_tackling(state, pressed, player, team);
        if begun(&mut state.clone()).is_ok() {
            alike_answer(&mut oracle, (&state, &setting), MatchFn::BeginTackling(pressed, player.slot(), code(team)), |state| {
                begun(state).expect("the tackle");
                0
            })?;
        }
    }
}

/// The draws at the injuries' edges: the chances (14, 20, 28, 41, 48, 57, 96) and the severity
/// buckets' (14, 29, 41, 42, 49, 54, 58, 61, 63).
const INJURY_DRAWS: [u8; 20] = [
    0, 13, 14, 19, 20, 27, 28, 29, 40, 41, 42, 47, 48, 49, 54, 57, 58, 61, 62, 63,
];

/// A y far from the top team's goal, and from the bottom's.
const FAR_FROM_TOP_GOAL: i16 = 760;

/// See [`FAR_FROM_TOP_GOAL`].
const FAR_FROM_BOTTOM_GOAL: i16 = 140;

/// The goals' middle, across: a place mirrored about it is as far from either goal.
const GOAL_X: i16 = 336;

/// The victim's places at the penalty areas' and the pitch's edges.
const AREA_XS: [i16; 6] = [192, 193, 300, 336, 478, 479];

/// See [`AREA_XS`].
const AREA_YS: [i16; 10] = [129, 200, 216, 217, 400, 450, 681, 682, 700, 769];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn a_tackled_player_s_injury_is_upstream_s(
        seed in 1..u64::MAX,
        (team, place) in (team(), 0..TEAM_PLAYERS),
        directions in prop::collection::vec(0..DIRECTIONS, usize::from(PLAYERS)),
        (game_length, injuries, draw, training) in (
            0u16..=3,
            prop_oneof![Just(0i8), Just(0x20i8), Just(0x40i8), any::<i8>()],
            prop_oneof![
                3 => prop::sample::select(INJURY_DRAWS.to_vec()).prop_map(Some),
                2 => Just(None),
            ],
            prop::bool::weighted(0.2),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        the_game(&mut state, &directions, &[]);
        let victim = of(team, place);
        state.bench.team1_num_allowed_injuries = 1;
        state.bench.team2_num_allowed_injuries = 1;
        for game in [&mut state.teams.top_team_in_game, &mut state.teams.bottom_team_in_game] {
            for record in &mut game.players {
                record.injuries_bitfield = injuries;
            }
        }
        let rules = MatchRules { training, game_length, fixed_random: draw, ..MatchRules::default() };
        let setting = Setting { rules: rules.clone(), ..Setting::default() };
        prop_assume!(player_tackled(&mut state.clone(), &rules, victim, team).is_ok());
        alike_answer(&mut oracle, (&state, &setting), MatchFn::Tackle(TACKLED, victim.slot(), code(team)), |state| {
            player_tackled(state, &rules, victim, team).expect("the tackle");
            0
        })?;
    }

    #[test]
    fn a_foul_s_card_and_restart_are_upstream_s(
        seed in 1..u64::MAX,
        (team, place, victim_place, style) in (team(), 0..TEAM_PLAYERS, 1..TEAM_PLAYERS, style()),
        directions in prop::collection::vec(0..DIRECTIONS, usize::from(PLAYERS)),
        shown in prop::collection::vec(any::<bool>(), SpriteId::ALL.len()),
        (victim_x, victim_y, offset) in (
            prop_oneof![prop::sample::select(AREA_XS.to_vec()), prop::sample::select(FOUL_XS.to_vec()), 81i16..=590],
            prop_oneof![prop::sample::select(AREA_YS.to_vec()), prop::sample::select(FOUL_YS.to_vec()), 129i16..=769],
            (-4i16..=4, -4i16..=4),
        ),
        mates in prop::collection::vec((81i16..=590, 129i16..=769), usize::from(TEAM_PLAYERS)),
        (far, mirrored, quota) in (prop::bool::weighted(0.4), prop::bool::weighted(0.4), 0u16..=3),
        (card_chance, tick, fixed, human) in (
            0i16..=16,
            any::<u16>(),
            prop_oneof![Just(None), prop::sample::select(vec![0u8, 31, 32, 33, 255]).prop_map(Some)],
            any::<bool>(),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        the_game(&mut state, &directions, &shown);
        let player = of(team, place);
        let opponents = other(team);
        let victim = of(opponents, victim_place);
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.clock.current_game_tick = tick;
        state.bench.team1_num_allowed_injuries = quota;
        state.bench.team2_num_allowed_injuries = quota;
        let far_y = match team { TeamSide::Top => FAR_FROM_TOP_GOAL, TeamSide::Bottom => FAR_FROM_BOTTOM_GOAL };
        for (mate_place, &(x, y)) in (0..TEAM_PLAYERS).zip(&mates) {
            let mate = &mut state.sprites[of(team, mate_place)];
            mate.x = Fixed::from_parts(x, 0);
            mate.y = Fixed::from_parts(if far { far_y } else { y }, 0);
            mate.sent_away = 0;
        }
        if mirrored {
            let mate = &mut state.sprites[of(team, (place + 1) % TEAM_PLAYERS)];
            mate.x = Fixed::from_parts(2 * GOAL_X - victim_x, 0);
            mate.y = Fixed::from_parts(victim_y, 0);
        }
        let info = match team { TeamSide::Top => &mut state.teams.top_team_data, TeamSide::Bottom => &mut state.teams.bottom_team_data };
        info.player_number = i16::from(human);
        let them = match opponents { TeamSide::Top => &mut state.teams.top_team_data, TeamSide::Bottom => &mut state.teams.bottom_team_data };
        them.controlled_player = Pointer::To(victim);
        let v = &mut state.sprites[victim];
        v.x = Fixed::from_parts(victim_x, 0);
        v.y = Fixed::from_parts(victim_y, 0);
        v.ball_distance = 0;
        let p = &mut state.sprites[player];
        p.x = Fixed::from_parts(victim_x.wrapping_add(offset.0), 0);
        p.y = Fixed::from_parts(victim_y.wrapping_add(offset.1), 0);
        p.tackle_state = TackleState::Begun;
        let rules = MatchRules { card_chance, cpu_cards: true, fixed_random: fixed, ..MatchRules::default() };
        let setting = Setting { style, rules: rules.clone(), ..Setting::default() };
        let foul = |state: &mut MatchState| player_tackling_test_foul(state, (&rules, style), player, team);
        prop_assume!(foul(&mut state.clone()).is_ok());
        alike_answer(&mut oracle, (&state, &setting), MatchFn::Tackle(TEST_FOUL, player.slot(), code(team)), |state| {
            foul(state).expect("the foul");
            0
        })?;
        alike_answer(&mut oracle, (&state, &setting), MatchFn::Tackle(RESTART, victim.slot(), code(team)), |state| {
            test_foul_for_penalty_and_free_kick(state, (&rules, style), victim, team).expect("the restart");
            0
        })?;
    }
}

/// A generator whose first draw is below `chance` and whose second's severity bits are `bucket`.
fn drawing(chance: u16, bucket: u16) -> Generator {
    (0..=u8::MAX)
        .flat_map(|seed| (0..=u8::MAX).map(move |index| Generator::new(seed, index)))
        .find(|generator| {
            let mut drawn = *generator;
            drawn.next_value() < chance && drawn.next_value() & SEVERITY_DRAW == bucket
        })
        .expect("a generator for every bucket")
}

/// A draw's severity bits.
const SEVERITY_DRAW: u16 = 0x3F;

/// The first chance of an injury: the shortest game's, a player not injured.
const FIRST_CHANCE: u16 = 48;

#[test]
fn every_injury_s_severity_is_upstream_s() {
    let mut oracle = Oracle::lock();
    let mut state = random_state(&mut oracle, 1, Shape::default());
    the_game(&mut state, &[0; PLAYERS as usize], &[]);
    let victim = of(TeamSide::Top, 4);
    for game in [
        &mut state.teams.top_team_in_game,
        &mut state.teams.bottom_team_in_game,
    ] {
        for record in &mut game.players {
            record.injuries_bitfield = 0;
        }
    }
    state.bench.team1_num_allowed_injuries = 1;
    let rules = MatchRules::default();
    let setting = Setting {
        rules: rules.clone(),
        ..Setting::default()
    };
    for bucket in 0..=SEVERITY_DRAW {
        state.generators.primary = drawing(FIRST_CHANCE, bucket);
        alike_answer(
            &mut oracle,
            (&state, &setting),
            MatchFn::Tackle(TACKLED, victim.slot(), 0),
            |state| {
                player_tackled(state, &rules, victim, TeamSide::Top).expect("the tackle");
                0
            },
        )
        .expect("the bucket's injury alike");
    }
}
