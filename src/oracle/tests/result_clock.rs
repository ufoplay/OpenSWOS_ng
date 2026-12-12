//! `openswos_core::match_engine::game_state`'s result panel and clock against upstream's
//! src/game_state.c, run on a random match state on both sides: the clock's reset, the panel hidden, the names' widths copied
//! (a long bench's places too), the result shown at each of its timer's starts, counted down by
//! random ticks and hidden (a second leg's or a shoot-out's totals, the scorers' rows, the
//! views' heights and widths, the first team's name's width, the panel across the view); the clock's frame at the halves', the game's and extra time's
//! minutes and their seconds' edges, the last minute played on by the ball's place, full time's
//! winners by the total goals and a second leg's away goals, extra time, the shoot-out, the
//! clock's pictures and heights in both views. Cases ours refuses are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_core::match_engine::game_state::{
    copy_player_name_lengths, reset_result_sprites, reset_time, show_result, update_time,
};
use openswos_core::match_engine::game_types::PlayState;
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::rules::{MatchRules, NameWidths, SecondLeg, SimView};
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The result's timer's edges: none, counting, its starts (half time's, a break's, the game's
/// end's), hidden.
const RESULT_TIMERS: [u16; 8] = [0, 1, 2, 3, 30_000, 31_000, 32_000, 0xFFFF];

/// The clock's minutes at the edges it acts at: the first, half time's, the second half's
/// first, full time's, extra time's half and end, past them.
const MINUTES: [[u8; 4]; 12] = [
    [0, 0, 0, 0],
    [0, 0, 0, 1],
    [0, 0, 4, 4],
    [0, 0, 4, 5],
    [0, 0, 4, 6],
    [0, 0, 8, 9],
    [0, 0, 9, 0],
    [0, 1, 0, 4],
    [0, 1, 0, 5],
    [0, 1, 1, 9],
    [0, 1, 2, 0],
    [0, 0, 9, 9],
];

/// The ball's y at the last minute's edges: the boxes' and the middle's.
const BALL_YS: [i16; 6] = [216, 217, 449, 450, 681, 682];

/// One of ours, run: whether it accepted the state.
type Ours = fn(&mut MatchState, &dyn GameStyle, &MatchRules) -> bool;

/// Ours, in the order of the oracle's `RESULT_FUNCTIONS`.
const OURS: [Ours; 5] = [
    |state, _, rules| {
        reset_time(state, rules);
        true
    },
    |state, _, _| reset_result_sprites(state).is_ok(),
    |state, _, rules| {
        copy_player_name_lengths(state, rules);
        true
    },
    |state, style, rules| show_result(state, rules, style).is_ok(),
    |state, style, rules| update_time(state, style, rules).is_ok(),
];

fn view() -> impl Strategy<Value = SimView> {
    prop_oneof![
        Just(SimView::default()),
        Just(SimView {
            width: 320,
            height: 200,
            draw_width: 320
        }),
        Just(SimView {
            width: 336,
            height: 272,
            draw_width: 480
        }),
        Just(SimView {
            width: 336,
            height: 272,
            draw_width: 337
        }),
        Just(SimView {
            width: 480,
            height: 272,
            draw_width: 480
        }),
        Just(SimView {
            width: 672,
            height: 272,
            draw_width: 672
        }),
    ]
}

fn second_leg() -> impl Strategy<Value = Option<SecondLeg>> {
    prop_oneof![
        3 => Just(None),
        1 => (any::<bool>(), (0u16..=3, 0u16..=3)).prop_map(|(playing_second_game, first_leg_goals)| Some(SecondLeg { playing_second_game, first_leg_goals })),
    ]
}

/// `state`'s sprites hidden but one in `shown` (a sprite's slot's bit of a word): the draw list
/// holds them.
fn mostly_hidden(state: &mut MatchState, shown: u64) {
    for (slot, &sprite) in SpriteId::ALL.iter().enumerate() {
        if shown
            .checked_shr(u32::try_from(slot).expect("slots"))
            .unwrap_or(0)
            & 1
            == 0
        {
            state.sprites[sprite].visible = 0;
        }
    }
}

/// `state`'s teams the game's: their tables, opponents, numbers, its players' teams.
fn the_game(state: &mut MatchState) {
    for (info, (slot, other, number)) in [
        &mut state.teams.top_team_data,
        &mut state.teams.bottom_team_data,
    ]
    .into_iter()
    .zip([(0, TeamSide::Bottom, 1), (TEAM_PLAYERS, TeamSide::Top, 2)])
    {
        info.sprites_table = Pointer::To(SpritesTableSlot(slot));
        info.opponents_team = Pointer::To(other);
        info.team_number = number;
    }
    for (first, number) in [(0, 1), (TEAM_PLAYERS, 2)] {
        for player in SpritesTableSlot(first).players().expect("11 sprites") {
            state.sprites[player].team_number = number;
        }
    }
    state.ball.last_keeper_played = Pointer::Null;
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_result_panel_is_upstream_s(
        seed in 1..u64::MAX,
        (function, dos, long_bench, view) in (0..4usize, any::<bool>(), prop::bool::weighted(0.2), view()),
        (timer, ticks, game_state, shoot_out) in (
            prop_oneof![prop::sample::select(RESULT_TIMERS.to_vec()), any::<u16>()],
            prop_oneof![1u16..=3, any::<u16>()],
            prop_oneof![Just(25u16), Just(26u16), any::<u16>()],
            prop::bool::weighted(0.2),
        ),
        ((widths, team1_width), scorer_rows, second_leg, shown, digits) in (
            (any::<[u8; 32]>(), any::<u16>()),
            (0usize..=8, 0usize..=8),
            second_leg(),
            any::<u64>(),
            prop::array::uniform4(0u16..=2),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let shape = Shape { long_bench, ..Shape::default() };
        let mut state = random_state(&mut oracle, seed, shape);
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        mostly_hidden(&mut state, shown);
        let p = &mut state.penalties;
        [p.team1_goals_digit1, p.team1_goals_digit2, p.team2_goals_digit1, p.team2_goals_digit2] = digits;
        state.flow.result_timer = timer;
        state.clock.last_frame_ticks = ticks;
        state.flow.game_state = game_state;
        state.penalties.dont_show_scorers = u16::from(shoot_out);
        for (scorers, rows) in [&mut state.result.team1_scorer_sprites_widths, &mut state.result.team2_scorer_sprites_widths]
            .into_iter()
            .zip([scorer_rows.0, scorer_rows.1])
        {
            for (at, width) in scorers.iter_mut().enumerate() {
                *width = if at < rows { (*width).max(1) } else { 0 };
            }
        }
        let rules = MatchRules {
            name_widths: NameWidths { game: widths, team1: team1_width, ..NameWidths::default() },
            second_leg,
            view,
            ..upstream_rules()
        };
        let setting = Setting { style, rules: rules.clone(), ..Setting::default() };
        let ours = OURS[function];
        if !ours(&mut state.clone(), style, &rules) {
            return Ok(());
        }
        let index = u8::try_from(function).expect("5");
        alike_answer(&mut oracle, (&state, &setting), MatchFn::Result(index), |state| {
            assert!(ours(state, style, &rules));
            0
        })?;
    }

    #[test]
    fn the_clock_is_upstream_s(
        seed in 1..u64::MAX,
        (dos, dos_view, game_length, view) in (any::<bool>(), any::<bool>(), 0u16..=3, view()),
        (time, seconds, accumulator, counter) in (
            prop_oneof![prop::sample::select(MINUTES.to_vec()), prop::array::uniform4(0u8..=9)],
            prop_oneof![Just(0u16), Just(58u16), Just(59u16), Just(0xFFFFu16), 0u16..=60, any::<u16>()],
            prop_oneof![0u16..=30, Just(0xFFFFu16), any::<u16>()],
            prop_oneof![0u16..=3, any::<u16>()],
        ),
        (in_play, shoot_out, ticks, ball_y, last_team) in (
            prop::bool::weighted(0.8),
            prop::bool::weighted(0.1),
            prop_oneof![1u16..=3, any::<u16>()],
            prop_oneof![prop::sample::select(BALL_YS.to_vec()), any::<i16>()],
            prop_oneof![Just(Pointer::To(TeamSide::Top)), Just(Pointer::To(TeamSide::Bottom)), Just(Pointer::Null)],
        ),
        (totals, stats, ties, second_leg) in (
            (0u16..=3, 0u16..=3),
            (0u16..=3, 0u16..=3),
            (prop::bool::weighted(0.3), prop::bool::weighted(0.3)),
            second_leg(),
        ),
        (ending, end, level) in (
            prop::bool::weighted(0.4),
            prop::sample::select(vec![MINUTES[3], MINUTES[6], MINUTES[8], MINUTES[10]]),
            any::<bool>(),
        ),
        (copy, indicator, fixed, shown) in (
            any::<bool>(),
            prop_oneof![Just(4u16), any::<u16>()],
            prop_oneof![Just(None), any::<u8>().prop_map(Some)],
            any::<u64>(),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        mostly_hidden(&mut state, shown);
        the_game(&mut state);
        let clock = &mut state.clock;
        clock.game_time = time;
        clock.game_seconds = seconds;
        clock.seconds_switch_accumulator = accumulator;
        clock.last_frame_ticks = ticks;
        state.flow.end_game_counter = counter;
        state.flow.game_state_pl = if in_play { PlayState::InProgress.word() } else { PlayState::Stopped.word() };
        state.penalties.playing_penalties = u16::from(shoot_out);
        state.sprites[SpriteId::Ball].y = Fixed::from_parts(ball_y, 0);
        state.ball.last_team_played = last_team;
        (state.result.team1_total_goals, state.result.team2_total_goals) = totals;
        (state.flow.stats_team1_goals, state.flow.stats_team2_goals) = stats;
        state.flow.extra_time_state = u16::from(ties.0);
        state.flow.penalties_state = u16::from(ties.1);
        if ending {
            // A half's, the game's or extra time's end now: its last minute run out, no world's
            // stoppage time, the score often level.
            state.clock.game_time = end;
            state.clock.game_seconds = 0xFFFF;
            state.flow.end_game_counter = 0;
            state.clock.stoppage_b = Default::default();
            state.clock.stoppage_w = Default::default();
            state.clock.stoppage_l = Default::default();
            if level {
                state.result.team2_total_goals = state.result.team1_total_goals;
            }
            // Players who played the first half, not sent off: their halves counted.
            for record in [&mut state.teams.top_team_in_game, &mut state.teams.bottom_team_in_game] {
                for player in &mut record.players {
                    player.half_played = 1;
                    player.num_yellow_cards = 0;
                }
            }
        }
        state.result.copy_time_sprite = u16::from(copy);
        state.result.current_player_indicator_position = indicator;
        let rules = MatchRules { game_length, second_leg, dos_view, view, fixed_random: fixed, ..upstream_rules() };
        let setting = Setting { style, rules: rules.clone(), ..Setting::default() };
        let ours = OURS[4];
        if !ours(&mut state.clone(), style, &rules) {
            return Ok(());
        }
        alike_answer(&mut oracle, (&state, &setting), MatchFn::Result(4), |state| {
            assert!(ours(state, style, &rules));
            0
        })?;
    }
}
