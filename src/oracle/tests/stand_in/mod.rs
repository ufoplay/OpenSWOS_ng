//! A played fixture's match as the oracle's stand-in plays it (the competitions' played checks:
//! `play.rs`, `cup.rs`): a random result left (or the game canceled), read as ours reads a
//! played match's (`played_result`), and the game the competition started compared with ours's
//! (`FixtureGame`).
#![allow(dead_code, reason = "each check uses a part of it")]

use openswos_core::competition::results::{Played, Sides};
use openswos_core::match_engine::rules::{PitchSurface, SecondLeg};
use openswos_core::match_engine::start::PitchChoice;
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_core::played::selector::{PlayMatch, Selector};
use openswos_core::played::{FixtureGame, played_result};
use openswos_oracle::played::{GameCall, StandIn};
use proptest::prelude::*;

/// A state after extra time or a shoot-out played (-1), asked for (1), neither (0).
const STATES: [u16; 3] = [u16::MAX, 1, 0];

/// The most goals of a part.
const GOALS: u16 = 8;

/// A stand-in's result: mostly played (its parts' goals, its states any of the three), now and
/// then canceled.
pub(crate) fn stand_in() -> impl Strategy<Value = StandIn> {
    let played = (
        (0..GOALS, 0..GOALS),
        (0..3u16, 0..3u16),
        (0..GOALS, 0..GOALS),
        (
            prop::sample::select(STATES.to_vec()),
            prop::sample::select(STATES.to_vec()),
        ),
    )
        .prop_map(
            |((home, away), (extra1, extra2), (pens1, pens2), (extra, shoot_out))| {
                StandIn::Played {
                    normal: [home, away],
                    total: [home + extra1, away + extra2],
                    penalties: [pens1, pens2],
                    states: [extra, shoot_out],
                }
            },
        );
    prop_oneof![6 => played, 1 => Just(StandIn::Canceled)]
}

/// A selector that plays: VIEW MATCH, MATCH or the match watched.
pub(crate) fn played_selector() -> impl Strategy<Value = (u16, Selector)> {
    (1..=3u16).prop_map(|code| (code, Selector::try_from(code).expect("a selector")))
}

/// Any selector: mostly one that plays, now and then RESULT (simulated).
pub(crate) fn any_selector() -> impl Strategy<Value = (u16, Selector)> {
    prop_oneof![3 => played_selector(), 1 => Just((0, Selector::Result))]
}

/// The result ours reads from a match that ended as `stand_in` (`played_result` of its state),
/// none when canceled.
pub(crate) fn played(stand_in: StandIn) -> Option<Played> {
    let StandIn::Played {
        normal,
        total,
        penalties,
        states,
    } = stand_in
    else {
        return None;
    };
    let mut state = MatchState::at_start(Shape::default());
    let flow = &mut state.flow;
    [flow.stats_team1_goals_copy, flow.stats_team2_goals_copy] = normal;
    [flow.stats_team1_goals, flow.stats_team2_goals] = total;
    [flow.extra_time_state, flow.penalties_state] = states;
    [
        state.penalties.team1_penalty_goals,
        state.penalties.team2_penalty_goals,
    ] = penalties;
    played_result(&state)
}

/// The game upstream's competition started, as ours's.
pub(crate) fn game_of(call: &GameCall) -> FixtureGame {
    let [randomize, min_subs, max_subs, track, column] = call.params;
    let [by_season, season, pitch_type] = call.pitch;
    let pitch = if by_season != 0 {
        PitchChoice::Season(season)
    } else if pitch_type.cast_signed() < 0 {
        PitchChoice::Drawn
    } else {
        u8::try_from(pitch_type)
            .ok()
            .and_then(|index| PitchSurface::try_from(index).ok())
            .map_or(PitchChoice::Drawn, PitchChoice::Surface)
    };
    let [second, playing] = call.second_leg;
    let [first1, first2] = call.first_leg;
    let [extra, shoot_out] = call.states;
    FixtureGame {
        random_picture: randomize != 0,
        pitch,
        substitutes: (min_subs.cast_unsigned(), max_subs.cast_unsigned()),
        cards_track: track,
        column: column.cast_unsigned(),
        extra_time: extra == 1,
        penalties: shoot_out == 1,
        second_leg: (second != 0).then_some(SecondLeg {
            playing_second_game: playing != 0,
            first_leg_goals: (first1, first2),
        }),
    }
}

/// What ours's played match saw: its game and its sides.
pub(crate) type Seen = Option<(FixtureGame, Sides)>;

/// Ours's match played as the stand-in: its game and sides kept in `seen`, its result
/// `stand_in`'s.
pub(crate) fn playing<'s, R>(
    seen: &'s mut Seen,
    stand_in: StandIn,
) -> impl FnMut(&FixtureGame, Sides, &mut R) -> Option<Played> + 's {
    move |game, sides, _results| {
        *seen = Some((*game, sides));
        played(stand_in)
    }
}

/// [`PlayMatch`] of a closure, for the calls.
pub(crate) fn as_play<'p, R>(
    play: &'p mut impl FnMut(&FixtureGame, Sides, &mut R) -> Option<Played>,
) -> PlayMatch<'p, R> {
    play
}
