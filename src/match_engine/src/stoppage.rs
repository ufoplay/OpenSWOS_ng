//! A world's stoppage time (upstream src/stoppage.c, include/stoppage.h; the SWOS 96/97 Mod's
//! tools/stoppage.py): the Mod's hooks into the match clock. At the end of a half (45, 90, 105,
//! 120 minutes) the half's events in 10-second units (3 a goal or a substitution, 2 a card, both
//! teams; the dead-ball ticks by the era's rate) give the minutes added, the era's base plus a
//! minute every 6 units, capped by the half; the clock then runs at the 10-minute match's pace
//! until they are played. The clock's picture with its "+N" is the view's.
//!
//! Copyright (c) 2026 Davide Lorigliola. MIT licence (the SWOS 96/97 Mod's stoppage.py, as
//! upstream's stoppage.c ports it).

use super::state::MatchState;
use super::tackle_foul::{STATS_BOOKINGS, STATS_SENDINGS_OFF};
use openswos_common::code_enum;
use openswos_sim::StoppageEra;

/// `g_stoppageB`'s byte: stoppage time on (`ST_ON`).
const ON: usize = 0;

/// Its byte: the phase, 0 none, 1 being played, 2 played (`ST_PH`).
const PHASE: usize = 1;

/// Its byte: the minutes added (`ST_N`).
const ADDED: usize = 2;

/// Its byte: the added minute being played, from 1 (`ST_K`).
const PLAYING: usize = 3;

/// Its bytes: the caps, the first half's to extra time's, then the base (`ST_CAPS`).
const CAPS: usize = 4;

/// The base's place after the caps.
const BASE: usize = 3;

/// `g_stoppageW`'s word: the end minute stoppage was decided at (`ST_AT`).
const AT: usize = 0;

/// Its word: the dead-ball ticks a unit is worth (`ST_KD`).
const DEAD_BALL_RATE: usize = 1;

/// `g_stoppageL`'s long: the events' units when last counted (`ST_SNAP`).
const SNAPSHOT: usize = 0;

/// Its long: the dead-ball ticks (`ST_DEAD`).
const DEAD: usize = 1;

/// Its long: the dead-ball ticks at the half's start (`ST_DSNAP`).
const DEAD_SNAPSHOT: usize = 2;

code_enum! {
    /// Where a half's added minutes are (`ST_PHASE`).
    enum Phase: u8 {
        /// None yet.
        None = 0,
        /// Being played.
        BeingPlayed = 1,
        /// Played.
        Played = 2,
    }
}

/// Where the half's added minutes are.
fn phase(state: &MatchState) -> Phase {
    state.clock.stoppage_b[PHASE].into()
}

/// The clock's step while the added minutes are played: the 10-minute match's
/// (`_gameLenSecondsTable[3]`).
const TEN_MINUTE_PACE: u16 = 9;

/// A goal's or a substitution's units.
const GOAL_UNITS: u32 = 3;

/// A card's units.
const CARD_UNITS: u32 = 2;

/// The units a minute added is worth.
const UNITS_A_MINUTE: u32 = 6;

/// The match's first minute.
const FIRST_MINUTE: u16 = 1;

/// The first minutes of the second half and of extra time's halves: the dead-ball ticks count
/// from there.
const HALF_STARTS: [u16; 3] = [46, 91, 106];

/// The end minutes, by the caps' index: the first half, the second, extra time's halves.
const HALF_ENDS: [(u16, usize); 4] = [(45, 0), (90, 1), (105, 2), (120, 2)];

/// The game time's digits' weights: hundreds, tens, ones (`_gameTime[1..4]`).
const DIGIT_WEIGHTS: [u16; 3] = [100, 10, 1];

/// The match's minute, from the game time's digits.
fn minute(state: &MatchState) -> u16 {
    let [_, hundreds, tens, ones] = state.clock.game_time;
    [hundreds, tens, ones]
        .into_iter()
        .zip(DIGIT_WEIGHTS)
        .fold(0u16, |minute, (digit, weight)| {
            minute.wrapping_add(u16::from(digit).wrapping_mul(weight))
        })
}

/// The half's events in 10-second units, both teams: 3 a goal or a substitution made, 2 a card
/// (the cards' sum as a word).
fn score(state: &MatchState) -> u32 {
    let flow = &state.flow;
    let teams = &state.teams;
    let events = [
        flow.stats_team1_goals,
        flow.stats_team2_goals,
        state.bench.team1_num_subs,
        state.bench.team2_num_subs,
    ]
    .into_iter()
    .map(u32::from)
    .fold(0u32, u32::wrapping_add);
    let cards = [&teams.team1_stats_data, &teams.team2_stats_data]
        .into_iter()
        .flat_map(|stats| [stats[STATS_BOOKINGS], stats[STATS_SENDINGS_OFF]])
        .fold(0u16, u16::wrapping_add);
    GOAL_UNITS
        .wrapping_mul(events)
        .wrapping_add(CARD_UNITS.wrapping_mul(u32::from(cards)))
}

/// Stoppage time reset for a match (upstream `Stoppage_Reset`): on by `era`, its caps and
/// dead-ball rate kept.
pub fn reset(state: &mut MatchState, era: Option<StoppageEra>) {
    let clock = &mut state.clock;
    clock.stoppage_b = Default::default();
    clock.stoppage_w = Default::default();
    clock.stoppage_l = Default::default();
    let Some(era) = era else {
        return;
    };
    clock.stoppage_b[ON] = 1;
    let [first, second, extra] = era.caps;
    clock.stoppage_b[CAPS..CAPS + BASE + 1].copy_from_slice(&[first, second, extra, era.base]);
    clock.stoppage_w[DEAD_BALL_RATE] = u16::from(era.dead_ball_ticks);
}

/// The clock's step (upstream `Stoppage_Delta`): the 10-minute match's while the added minutes
/// are played, `delta` otherwise.
#[must_use]
pub fn delta(state: &MatchState, delta: u16) -> u16 {
    if phase(state) == Phase::BeingPlayed {
        TEN_MINUTE_PACE
    } else {
        delta
    }
}

/// A minute rolled (upstream `Stoppage_MinuteRoll`): while the added minutes are played, the next
/// one, the clock redrawn; whether so (the clock's own minute held).
pub fn minute_roll(state: &mut MatchState) -> bool {
    if phase(state) != Phase::BeingPlayed {
        return false;
    }
    let bytes = &mut state.clock.stoppage_b;
    bytes[PLAYING] = bytes[PLAYING].wrapping_add(1);
    state.result.copy_time_sprite = 1;
    true
}

/// Whether the half's end waits (upstream `Stoppage_Check`, at the game's end check): at the
/// match's first minute the events counted from 0; at a half's start the dead-ball ticks from
/// there; while the added minutes are played until they are; at a half's end (once, the clock
/// running) the minutes added decided, none when the cap is 0.
pub fn check(state: &mut MatchState) -> bool {
    let now = minute(state);
    let clock = &state.clock;
    if clock.stoppage_b[ON] == 0 {
        return false;
    }
    if now == FIRST_MINUTE {
        let events = score(state);
        let clock = &mut state.clock;
        clock.stoppage_b[PHASE] = 0;
        clock.stoppage_w[AT] = 0;
        clock.stoppage_l[SNAPSHOT] = events;
        clock.stoppage_l[DEAD_SNAPSHOT] = clock.stoppage_l[DEAD];
        return false;
    }
    if HALF_STARTS.contains(&now) {
        let clock = &mut state.clock;
        clock.stoppage_l[DEAD_SNAPSHOT] = clock.stoppage_l[DEAD];
        return false;
    }
    if phase(state) == Phase::BeingPlayed {
        if clock.stoppage_b[PLAYING] <= clock.stoppage_b[ADDED] {
            return true;
        }
        state.clock.stoppage_b[PHASE] = Phase::Played.into();
        state.result.copy_time_sprite = 1;
        return false;
    }
    if clock.stoppage_b[PHASE] != 0
        || now == clock.stoppage_w[AT]
        || clock.game_seconds.cast_signed() < 0
    {
        return false;
    }
    let Some(&(_, cap)) = HALF_ENDS.iter().find(|&&(end, _)| end == now) else {
        return false;
    };
    let events = score(state);
    let clock = &mut state.clock;
    clock.stoppage_w[AT] = now;
    let mut units = events.wrapping_sub(clock.stoppage_l[SNAPSHOT]);
    clock.stoppage_l[SNAPSHOT] = events;
    let rate = clock.stoppage_w[DEAD_BALL_RATE];
    if rate != 0 {
        let dead = clock.stoppage_l[DEAD].wrapping_sub(clock.stoppage_l[DEAD_SNAPSHOT]);
        units = units.wrapping_add(dead / u32::from(rate));
    }
    let base = u32::from(clock.stoppage_b[CAPS + BASE]);
    let added = base
        .wrapping_add(units / UNITS_A_MINUTE)
        .min(u32::from(clock.stoppage_b[CAPS + cap]));
    if added == 0 {
        return false;
    }
    let [added, ..] = added.to_le_bytes();
    clock.stoppage_b[ADDED] = added;
    clock.stoppage_b[PLAYING] = 1;
    clock.stoppage_b[PHASE] = Phase::BeingPlayed.into();
    state.result.copy_time_sprite = 1;
    true
}

/// A half's end whistled (upstream `Stoppage_Whistle`): no added minutes, the clock redrawn.
pub fn whistle(state: &mut MatchState) {
    if state.clock.stoppage_b[ON] == 0 {
        return;
    }
    state.clock.stoppage_b[PHASE] = 0;
    state.result.copy_time_sprite = 1;
}

/// `ticks` of dead ball counted (upstream `Stoppage_DeadBall`).
pub fn dead_ball(state: &mut MatchState, ticks: u16) {
    let dead = &mut state.clock.stoppage_l[DEAD];
    *dead = dead.wrapping_add(u32::from(ticks));
}

/// The clock's ones digit (upstream `Stoppage_ClockOnes`): the added minute being played on
/// `ones`, or all of them once played.
#[must_use]
pub fn clock_ones(state: &MatchState, ones: u8) -> u8 {
    let bytes = &state.clock.stoppage_b;
    match phase(state) {
        Phase::BeingPlayed => ones.wrapping_add(bytes[PLAYING]).wrapping_sub(1),
        Phase::Played => ones.wrapping_add(bytes[ADDED]),
        Phase::None | Phase::Other(_) => ones,
    }
}

/// The clock's "+N" (upstream `Stoppage_ClockPlus`): the minutes added while they are played or
/// once they are, 0 otherwise.
#[must_use]
pub fn clock_plus(state: &MatchState) -> u8 {
    if phase(state) == Phase::None {
        0
    } else {
        state.clock.stoppage_b[ADDED]
    }
}

/// A goal's added minute (upstream `Stoppage_GoalMinute`): the one being played, all of them once
/// played, 0 otherwise.
#[must_use]
pub fn goal_minute(state: &MatchState) -> u8 {
    let bytes = &state.clock.stoppage_b;
    match phase(state) {
        Phase::BeingPlayed => bytes[PLAYING],
        Phase::Played => bytes[ADDED],
        Phase::None | Phase::Other(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An era: caps of 2, 3 and 1 minutes, none added by itself, a unit every 100 dead-ball
    /// ticks.
    const ERA: StoppageEra = StoppageEra {
        caps: [2, 3, 1],
        base: 0,
        dead_ball_ticks: 100,
    };

    /// `state` at minute `minute`.
    fn at(state: &mut MatchState, minute: u8) {
        state.clock.game_time = [0, 0, minute / 10, minute % 10];
    }

    #[test]
    fn a_half_s_events_add_minutes_played_at_the_short_match_s_pace() {
        let mut state = MatchState::default();
        reset(&mut state, Some(ERA));
        at(&mut state, 1);
        assert!(!check(&mut state));
        state.flow.stats_team1_goals = 2;
        state.bench.team2_num_subs = 1;
        state.teams.team1_stats_data[STATS_BOOKINGS] = 3;
        dead_ball(&mut state, 600);
        at(&mut state, 45);
        assert!(check(&mut state), "9 + 6 + 6 units: 3 minutes, the cap 2");
        assert_eq!((clock_plus(&state), goal_minute(&state)), (2, 1));
        assert_eq!(delta(&state, 30), TEN_MINUTE_PACE);
        assert_eq!(clock_ones(&state, 5), 5);
        assert!(minute_roll(&mut state));
        assert_eq!(clock_ones(&state, 5), 6);
        assert!(check(&mut state), "the second added minute");
        assert!(minute_roll(&mut state));
        assert!(!check(&mut state), "played");
        assert_eq!((clock_ones(&state, 5), goal_minute(&state)), (7, 2));
        assert_eq!(delta(&state, 30), 30);
        assert!(!check(&mut state), "once a half");
        whistle(&mut state);
        assert_eq!(clock_plus(&state), 0);
        assert_eq!(state.result.copy_time_sprite, 1);
    }

    #[test]
    fn no_events_no_minutes() {
        let mut state = MatchState::default();
        reset(&mut state, Some(ERA));
        at(&mut state, 90);
        assert!(!check(&mut state), "no base, no events");
        let mut state = MatchState::default();
        reset(&mut state, None);
        state.flow.stats_team1_goals = 9;
        at(&mut state, 90);
        assert!(!check(&mut state), "off");
        assert!(!minute_roll(&mut state));
        whistle(&mut state);
        assert_eq!(state.result.copy_time_sprite, 0);
    }

    #[test]
    fn the_end_waits_for_the_clock_to_run() {
        let mut state = MatchState::default();
        reset(&mut state, Some(StoppageEra { base: 1, ..ERA }));
        at(&mut state, 120);
        state.clock.game_seconds = 0x8000;
        assert!(!check(&mut state), "the end counter's pass");
        state.clock.game_seconds = 0;
        assert!(check(&mut state));
        assert_eq!(clock_plus(&state), 1, "extra time's cap");
    }
}
