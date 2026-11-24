//! `openswos_core::match_engine::team_control` against upstream's src/team_control.c, each
//! function run on a random match state on both sides: the player a team controls and the one it
//! would pass to (its sprites' table the game's; the ball in play or stopped or neither, a
//! shoot-out or not; random states, pitches, sendings-away, ordinals, positions and kept
//! distances, often tied; the players it keeps its own, other sprites or none).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{alike, random_state};
use openswos_core::match_engine::game_types::PlayerState;
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::sprites::SpriteId;
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_core::match_engine::team_control::{
    update_controlled_player, update_player_being_passed_to,
};
use openswos_math::Fixed;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The players of both teams, the first slots of the sprites' table.
const PLAYERS: u16 = 22;

/// The bottom team's first slot.
const BOTTOM_SLOT: u16 = 11;

/// The players a team keeps: controlled, passed to, kicking; of both teams.
const KEPT: usize = 6;

/// `_gameStatePl` in play (`ST_GAME_IN_PROGRESS`).
const IN_PROGRESS: u16 = 100;

/// `_gameStatePl` stopped (`ST_GAME_STOPPED`).
const STOPPED: u16 = 101;

/// `_gameStatePl` a shoot-out's kick (`ST_PENALTIES`).
const PENALTIES: u16 = 31;

/// A coordinate near the ball's, often tying the distances.
const NEAR: i16 = 2;

/// A player's random fields: state, on the pitch, sent away, ordinal, position, kept distance.
type Player = (u8, i16, i16, i16, (i16, i16), i32);

/// The team info's flags: goalkeeper out, ball out of play, ball out of play or keeper, ball
/// in play, a switch timed, a pass under way.
type Flags = (bool, bool, bool, bool, bool, bool);

/// A coordinate: near the ball's, the least (its squares' sum wrapping) or any.
fn coordinate() -> impl Strategy<Value = i16> {
    prop_oneof![3 => -NEAR..=NEAR, 1 => Just(i16::MIN), 1 => any::<i16>()]
}

fn player() -> impl Strategy<Value = Player> {
    (
        prop_oneof![
            3 => Just(u8::from(PlayerState::Normal)),
            1 => any::<u8>(),
        ],
        prop_oneof![3 => Just(1i16), 1 => Just(0i16)],
        prop_oneof![3 => Just(0i16), 1 => any::<i16>()],
        prop_oneof![1i16..=3, any::<i16>()],
        (coordinate(), coordinate()),
        prop_oneof![0i32..=3, Just(-1i32), any::<i32>()],
    )
}

fn kept() -> impl Strategy<Value = Pointer<SpriteId>> {
    prop_oneof![
        1 => Just(Pointer::Null),
        3 => (0..PLAYERS).prop_map(|slot| Pointer::To(SpriteId::at_slot(slot).expect("a player"))),
        1 => prop::sample::select(SpriteId::ALL.to_vec()).prop_map(Pointer::To),
    ]
}

fn flags() -> impl Strategy<Value = Flags> {
    let weighted = prop::bool::weighted;
    (
        any::<bool>(),
        weighted(0.75),
        any::<bool>(),
        weighted(0.75),
        weighted(0.25),
        any::<bool>(),
    )
}

/// A case's state: the teams' tables the game's, the players' fields, the kept players.
fn state_of(
    oracle: &mut Oracle,
    seed: u64,
    (players, ball): (&[Player], (i16, i16)),
    kept_players: &[Pointer<SpriteId>],
    (game_state_pl, playing_penalties, flags): (u16, u16, Flags),
) -> MatchState {
    let mut state = random_state(oracle, seed, Shape::default());
    state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
    state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(BOTTOM_SLOT));
    for (slot, &(player_state, on_screen, sent_away, ordinal, (x, y), distance)) in
        (0..PLAYERS).zip(players)
    {
        let target = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
        target.player_state = player_state;
        target.on_screen = on_screen;
        target.sent_away = sent_away;
        target.player_ordinal = ordinal;
        target.x = target.x.with_whole(x);
        target.y = target.y.with_whole(y);
        target.ball_distance = distance;
    }
    let target = &mut state.sprites[SpriteId::Ball];
    target.x = Fixed::from_parts(ball.0, 0);
    target.y = Fixed::from_parts(ball.1, 0);
    let (goalie_out, ball_out, keeper_out, in_play, switching, passing) = flags;
    for (info, kept) in [
        &mut state.teams.top_team_data,
        &mut state.teams.bottom_team_data,
    ]
    .into_iter()
    .zip(kept_players.chunks(KEPT / 2))
    {
        info.controlled_player = kept[0];
        info.pass_to_player = kept[1];
        info.passing_kicking_player = kept[2];
        info.goalie_playing_or_out = i16::from(goalie_out);
        info.ball_out_of_play = i16::from(ball_out);
        info.ball_out_of_play_or_keeper = i16::from(keeper_out);
        info.ball_in_play = i16::from(in_play);
        info.player_switch_timer = i16::from(switching);
        info.passing_to_player = i16::from(passing);
    }
    state.flow.game_state_pl = game_state_pl;
    state.penalties.playing_penalties = playing_penalties;
    state
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn a_team_s_players_are_chosen_as_upstream_s(
        seed in 1..u64::MAX,
        players in prop::collection::vec(player(), usize::from(PLAYERS)),
        ball in (coordinate(), coordinate()),
        kept_players in prop::collection::vec(kept(), KEPT),
        game_state_pl in prop_oneof![
            2 => Just(IN_PROGRESS),
            2 => Just(STOPPED),
            1 => Just(PENALTIES),
            1 => any::<u16>(),
        ],
        playing_penalties in prop_oneof![3 => Just(0u16), 1 => any::<u16>()],
        flags in flags(),
        bottom in any::<bool>(),
    ) {
        let mut oracle = Oracle::lock();
        let state = state_of(
            &mut oracle,
            seed,
            (&players, ball),
            &kept_players,
            (game_state_pl, playing_penalties, flags),
        );
        let (team, code) = if bottom { (TeamSide::Bottom, 1) } else { (TeamSide::Top, 0) };
        alike(&mut oracle, &state, MatchFn::UpdateControlledPlayer(code), |state| {
            update_controlled_player(state, team).expect("the game's players");
        })?;
        alike(&mut oracle, &state, MatchFn::UpdatePlayerBeingPassedTo(code), |state| {
            update_player_being_passed_to(state, team).expect("the game's players");
        })?;
    }
}
