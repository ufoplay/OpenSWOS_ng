//! `openswos_core::match_engine::tackle_foul` against upstream's src/tackle_foul.c, each function
//! run on a random match state on both sides: a booking and a sending-off (random rules: the
//! competition's track, the computer's bookings by the tweak or a world's rule, the testers'
//! rule; human or computer sides, team numbers, quotas, cards before and during the match), a
//! player sent away (marked or not).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state};
use openswos_core::match_engine::portable::{Pointer, TeamSide};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::sprites::SpriteId;
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_core::match_engine::tackle_foul::{
    Card, send_player_away, try_booking_the_player, try_sending_off_the_player,
};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The players of both teams, the first sprites.
const PLAYERS: usize = 22;

/// A team's players in its game record.
const TEAM_PLAYERS: i16 = 16;

/// A booking's or a sending-off's case.
#[derive(Debug, Clone)]
struct Case {
    seed: u64,
    rules: MatchRules,
    by_world: bool,
    player: usize,
    team: bool,
    ordinal: i16,
    cards: i16,
    team_numbers: (i16, i16),
    humans: (i16, i16),
    quotas: (u16, u16),
    previous: i8,
}

fn case(max_cards: i16) -> impl Strategy<Value = Case> {
    (
        (
            1..u64::MAX,
            0u16..3,
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
        ),
        (0..PLAYERS, any::<bool>(), 1..=TEAM_PLAYERS, 0..=max_cards),
        (
            (1i16..=2, 1i16..=2),
            (0i16..=1, 0i16..=1),
            (0u16..3, 0u16..3),
            0i8..=1,
        ),
    )
        .prop_map(
            |(
                (seed, cards_track, cpu_cards, no_injuries_cards, by_world),
                (player, team, ordinal, cards),
                (team_numbers, humans, quotas, previous),
            )| Case {
                seed,
                rules: MatchRules {
                    cards_track,
                    cpu_cards,
                    no_injuries_cards,
                    ..MatchRules::default()
                },
                by_world,
                player,
                team,
                ordinal,
                cards,
                team_numbers,
                humans,
                quotas,
                previous,
            },
        )
}

/// The case's state: the teams' records their sides', the player's ordinal and cards, the
/// sides human or not, the quotas.
fn state_of(oracle: &mut Oracle, case: &Case) -> (MatchState, SpriteId, TeamSide) {
    let mut state = random_state(oracle, case.seed, Shape::default());
    let sides = [TeamSide::Top, TeamSide::Bottom];
    for (info, (side, (number, human))) in [
        &mut state.teams.top_team_data,
        &mut state.teams.bottom_team_data,
    ]
    .into_iter()
    .zip(sides.into_iter().zip([
        (case.team_numbers.0, case.humans.0),
        (case.team_numbers.1, case.humans.1),
    ])) {
        info.in_game_team = Pointer::To(side);
        info.team_stats = Pointer::To(side);
        info.team_number = number;
        info.player_number = human;
        info.player_coach_number = 0;
    }
    state.bench.team1_num_allowed_injuries = case.quotas.0;
    state.bench.team2_num_allowed_injuries = case.quotas.1;
    let player = SpriteId::ALL[case.player];
    state.sprites[player].player_ordinal = case.ordinal;
    state.sprites[player].cards = case.cards;
    let team = if case.team {
        TeamSide::Bottom
    } else {
        TeamSide::Top
    };
    for game in [
        &mut state.teams.top_team_in_game,
        &mut state.teams.bottom_team_in_game,
    ] {
        for record in &mut game.players {
            record.previous_cards = case.previous;
        }
    }
    (state, player, team)
}

fn answer(card: Card) -> i64 {
    match card {
        Card::Given => 0,
        Card::NotEligible => 1,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_booking_is_upstream_s(case in case(3)) {
        let mut oracle = Oracle::lock();
        let (state, player, team) = state_of(&mut oracle, &case);
        let setting = Setting { rules: case.rules, cpu_cards_by_world: case.by_world, ..Setting::default() };
        let side = u8::from(team == TeamSide::Bottom);
        alike_answer(&mut oracle, (&state, &setting), MatchFn::TryBookingThePlayer(player.slot(), side), |state| {
            answer(try_booking_the_player(state, &case.rules, (player, team)).expect("a booking upstream reads within"))
        })?;
    }

    #[test]
    fn a_sending_off_is_upstream_s(case in case(1)) {
        let mut oracle = Oracle::lock();
        let (state, player, team) = state_of(&mut oracle, &case);
        let setting = Setting { rules: case.rules, cpu_cards_by_world: case.by_world, ..Setting::default() };
        let side = u8::from(team == TeamSide::Bottom);
        alike_answer(&mut oracle, (&state, &setting), MatchFn::TrySendingOffThePlayer(player.slot(), side), |state| {
            answer(try_sending_off_the_player(state, &case.rules, (player, team)).expect("a sending-off upstream reads within"))
        })?;
    }

    #[test]
    fn a_player_is_sent_away_as_upstream_s(case in case(3), marked in any::<bool>()) {
        let mut oracle = Oracle::lock();
        let (mut state, player, team) = state_of(&mut oracle, &case);
        if marked {
            let game = match team {
                TeamSide::Top => &mut state.teams.top_team_in_game,
                TeamSide::Bottom => &mut state.teams.bottom_team_in_game,
            };
            game.marked_player = case.ordinal - 1;
        }
        let side = u8::from(team == TeamSide::Bottom);
        alike_answer(&mut oracle, (&state, &Setting::default()), MatchFn::SendPlayerAway(player.slot(), side), |state| {
            send_player_away(state, (player, team)).expect("the team's record");
            0
        })?;
    }
}
