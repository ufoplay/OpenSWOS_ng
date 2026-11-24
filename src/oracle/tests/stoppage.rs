//! `openswos_core::match_engine::stoppage` against upstream's src/stoppage.c, each function run on
//! a random match state on both sides: stoppage time reset in random worlds (1996-97's game or
//! another, its first year, a career or not, a training match, the rule on or off), the clock's
//! step, minute roll and digits, the end of a half's check (minutes at the halves' starts and
//! ends, random events, dead-ball ticks and phases), the whistle, the dead-ball ticks.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, WorldSetting, alike_answer, random_state};
use openswos_core::match_engine::rules::{MatchRules, StoppageEra};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_core::match_engine::stoppage::{
    check, clock_ones, clock_plus, dead_ball, delta, goal_minute, minute_roll, reset, whistle,
};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// Upstream's era of today's football (stoppage.c `kEraToday`).
const ERA_TODAY: StoppageEra = StoppageEra {
    caps: [3, 5, 1],
    base: 1,
    dead_ball_ticks: 233,
};

/// Upstream's era of 1996's (`kEra1996`).
const ERA_1996: StoppageEra = StoppageEra {
    caps: [2, 3, 1],
    base: 1,
    dead_ball_ticks: 0,
};

/// A career's game type (`_gameType`).
const CAREER: u16 = 4;

/// The first year from which a career plays today's era.
const TODAY_FROM: u16 = 2000;

/// A team's statistics' word of its bookings (`TeamStatisticsData.bookings`).
const STATS_BOOKINGS: usize = 3;

/// Its word of its sendings-off (`TeamStatisticsData.sendingsOff`).
const STATS_SENDINGS_OFF: usize = 4;

/// The minutes stoppage time looks at: the first, the halves' starts and ends.
const MINUTES: [u16; 8] = [1, 45, 46, 90, 91, 105, 106, 120];

/// The game time's digits' weights: hundreds, tens.
const HUNDREDS: u16 = 100;

/// See [`HUNDREDS`].
const TENS: u16 = 10;

/// The era upstream plays in `world`: on in a world other than 1996-97's game, not in training,
/// by its rule; today's in a career from 2000.
fn era(world: WorldSetting) -> Option<StoppageEra> {
    let first_year = world.first_year?;
    (!world.training && world.stoppage_rule).then_some(
        if world.game_type == CAREER && first_year >= TODAY_FROM {
            ERA_TODAY
        } else {
            ERA_1996
        },
    )
}

fn world() -> impl Strategy<Value = WorldSetting> {
    (
        prop_oneof![
            Just(None),
            prop::sample::select(vec![1984u16, 1999, 2000, 2026]).prop_map(Some),
        ],
        prop_oneof![Just(CAREER), 0u16..=5],
        prop::bool::weighted(0.2),
        any::<bool>(),
    )
        .prop_map(
            |(first_year, game_type, training, stoppage_rule)| WorldSetting {
                first_year,
                game_type,
                training,
                stoppage_rule,
            },
        )
}

/// A minute's game time digits.
fn digits(minute: u16) -> [u8; 3] {
    [minute / HUNDREDS, minute / TENS % TENS, minute % TENS]
        .map(|digit| u8::try_from(digit).expect("a digit"))
}

/// The stoppage's random state: on, phase, added, playing, caps; the end minute, the rate; the
/// snapshots and dead-ball ticks.
type Stoppage = ([u8; 8], [u16; 2], [u32; 3]);

fn stoppage() -> impl Strategy<Value = Stoppage> {
    (
        (
            prop_oneof![3 => Just(1u8), 1 => Just(0u8), 1 => any::<u8>()],
            prop_oneof![0u8..=2, any::<u8>()],
            0u8..=6,
            0u8..=7,
            prop::array::uniform4(0u8..=6),
        ),
        (
            prop_oneof![prop::sample::select(MINUTES.to_vec()), any::<u16>()],
            prop_oneof![Just(0u16), Just(233u16), any::<u16>()],
        ),
        (
            prop_oneof![3 => 0u32..=40, 1 => any::<u32>()],
            prop_oneof![3 => 0u32..=3000, 1 => any::<u32>()],
            prop_oneof![3 => 0u32..=3000, 1 => any::<u32>()],
        )
            .prop_map(|(snapshot, dead, dead_snapshot)| [snapshot, dead, dead_snapshot]),
    )
        .prop_map(|((on, phase, added, playing, caps), words, longs)| {
            let [first, second, extra, base] = caps;
            (
                [on, phase, added, playing, first, second, extra, base],
                [words.0, words.1],
                longs,
            )
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn stoppage_time_is_upstream_s(
        seed in 1..u64::MAX,
        world in world(),
        (bytes, words, longs) in stoppage(),
        minute in prop_oneof![prop::sample::select(MINUTES.to_vec()), 0u16..=130],
        game_seconds in prop_oneof![Just(0u16), any::<u16>()],
        events in prop::array::uniform4(0u16..=3),
        cards in prop::array::uniform4(prop_oneof![3 => 0u16..=2, 1 => any::<u16>()]),
        (step, ticks, ones) in (any::<u16>(), any::<u16>(), any::<u8>()),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let clock = &mut state.clock;
        clock.stoppage_b = bytes;
        clock.stoppage_w = words;
        clock.stoppage_l = longs;
        let [hundreds, tens, units] = digits(minute);
        clock.game_time[1..].copy_from_slice(&[hundreds, tens, units]);
        clock.game_seconds = game_seconds;
        let [goals1, goals2, subs1, subs2] = events;
        state.flow.stats_team1_goals = goals1;
        state.flow.stats_team2_goals = goals2;
        state.bench.team1_num_subs = subs1;
        state.bench.team2_num_subs = subs2;
        let [bookings1, off1, bookings2, off2] = cards;
        for (stats, bookings, off) in [
            (&mut state.teams.team1_stats_data, bookings1, off1),
            (&mut state.teams.team2_stats_data, bookings2, off2),
        ] {
            stats[STATS_BOOKINGS] = bookings;
            stats[STATS_SENDINGS_OFF] = off;
        }
        let era = era(world);
        let setting = Setting {
            rules: MatchRules { stoppage: era, ..MatchRules::default() },
            world,
            ..Setting::default()
        };
        let mut both = |function: MatchFn, ours: &dyn Fn(&mut MatchState) -> i64| {
            alike_answer(&mut oracle, (&state, &setting), function, ours)
        };
        both(MatchFn::StoppageReset, &|state| {
            reset(state, era);
            0
        })?;
        both(MatchFn::StoppageDelta(step), &|state| i64::from(delta(state, step)))?;
        both(MatchFn::StoppageMinuteRoll, &|state| i64::from(minute_roll(state)))?;
        both(MatchFn::StoppageCheck, &|state| i64::from(check(state)))?;
        both(MatchFn::StoppageWhistle, &|state| {
            whistle(state);
            0
        })?;
        both(MatchFn::StoppageDeadBall(ticks), &|state| {
            dead_ball(state, ticks);
            0
        })?;
        both(MatchFn::StoppageClockOnes(ones), &|state| i64::from(clock_ones(state, ones)))?;
        both(MatchFn::StoppageClockPlus, &|state| i64::from(clock_plus(state)))?;
        both(MatchFn::StoppageGoalMinute, &|state| i64::from(goal_minute(state)))?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_minutes_added_are_upstream_s(
        seed in 1..u64::MAX,
        end in prop::sample::select(MINUTES.to_vec()),
        (caps, base, rate) in (
            prop::array::uniform3(0u8..=6),
            0u8..=3,
            prop_oneof![Just(0u16), Just(233u16), 1u16..=500],
        ),
        (events, cards, earlier) in (
            prop::array::uniform4(0u16..=3),
            prop::array::uniform4(0u16..=3),
            0u32..=12,
        ),
        (dead_snapshot, dead_since) in (0u32..=100_000, 0u32..=3000),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let [first, second, extra] = caps;
        let clock = &mut state.clock;
        clock.stoppage_b = [1, 0, 0, 0, first, second, extra, base];
        clock.stoppage_w = [0, rate];
        clock.stoppage_l = [earlier, dead_snapshot + dead_since, dead_snapshot];
        let [hundreds, tens, units] = digits(end);
        clock.game_time[1..].copy_from_slice(&[hundreds, tens, units]);
        clock.game_seconds = 0;
        let [goals1, goals2, subs1, subs2] = events;
        state.flow.stats_team1_goals = goals1;
        state.flow.stats_team2_goals = goals2;
        state.bench.team1_num_subs = subs1;
        state.bench.team2_num_subs = subs2;
        let [bookings1, off1, bookings2, off2] = cards;
        for (stats, bookings, off) in [
            (&mut state.teams.team1_stats_data, bookings1, off1),
            (&mut state.teams.team2_stats_data, bookings2, off2),
        ] {
            stats[STATS_BOOKINGS] = bookings;
            stats[STATS_SENDINGS_OFF] = off;
        }
        alike_answer(&mut oracle, (&state, &Setting::default()), MatchFn::StoppageCheck, |state| {
            i64::from(check(state))
        })?;
    }
}
