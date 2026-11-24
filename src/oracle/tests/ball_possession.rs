//! `openswos_core::match_engine::ball_possession` against upstream's src/ball_possession.c, each
//! function run on a random match state on both sides: the ball's destination table by the
//! restart and the foul's place (at the pitch's middles), a team's nearest player facing a
//! direction (random states, sendings-away, facings and distances, often tied).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state};
use openswos_core::match_engine::ball_possession::{
    BallDestTable, ball_dest_table, closest_non_controlled_in_direction,
};
use openswos_core::match_engine::game_types::{GameState, PlayerState};
use openswos_core::match_engine::portable::{Pointer, SpritesTableSlot, TeamSide};
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::Shape;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// The players of both teams.
const PLAYERS: u16 = 2 * TEAM_PLAYERS;

/// The foul's x and y at the pitch's middles: 336, 449.
const FOUL_EDGES: [u16; 6] = [335, 336, 337, 449, 450, 0xFFFF];

/// The shift of a direction's eighth to a full direction.
const EIGHTH_SHIFT: u32 = 5;

/// A player's random fields: sent away, normal, his stray from the facing, distance.
type Scanned = (bool, bool, u8, i32);

fn scanned() -> impl Strategy<Value = Scanned> {
    (
        prop::bool::weighted(0.1),
        prop::bool::weighted(0.8),
        prop_oneof![
            Just(0u8),
            Just(16u8),
            Just(17u8),
            Just(239u8),
            Just(240u8),
            any::<u8>()
        ],
        prop_oneof![0i32..=3, Just(-1i32), any::<i32>()],
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn the_destination_table_is_upstream_s(
        seed in 1..u64::MAX,
        game_state in prop_oneof![
            (0u8..=31).prop_map(u16::from),
            Just(u16::from(u8::from(GameState::CornerRight))),
            any::<u16>(),
        ],
        (x, y) in (
            prop_oneof![prop::sample::select(FOUL_EDGES.to_vec()), any::<u16>()],
            prop_oneof![prop::sample::select(FOUL_EDGES.to_vec()), any::<u16>()],
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.flow.game_state = game_state;
        state.flow.foul_xcoordinate = x;
        state.flow.foul_ycoordinate = y;
        alike_answer(&mut oracle, (&state, &Setting::default()), MatchFn::BallDestTable, |state| {
            let table = ball_dest_table(state);
            let index = BallDestTable::ALL.iter().position(|&listed| listed == table);
            index.and_then(|index| i64::try_from(index).ok()).unwrap_or(-1)
        })?;
    }

    #[test]
    fn a_team_s_nearest_player_facing_is_upstream_s(
        seed in 1..u64::MAX,
        players in prop::collection::vec(scanned(), usize::from(PLAYERS)),
        direction in any::<u16>(),
        bottom in any::<bool>(),
        controlled in prop_oneof![
            Just(Pointer::Null),
            (0..PLAYERS).prop_map(|slot| Pointer::To(SpriteId::at_slot(slot).expect("a player"))),
        ],
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        let [facing, ..] = direction.wrapping_shl(EIGHTH_SHIFT).to_le_bytes();
        for (slot, &(away, normal, stray, distance)) in (0..PLAYERS).zip(&players) {
            let sprite = &mut state.sprites[SpriteId::at_slot(slot).expect("a player")];
            sprite.sent_away = i16::from(away);
            if normal {
                sprite.player_state = u8::from(PlayerState::Normal);
            }
            sprite.full_direction = i16::from(facing.wrapping_add(stray));
            sprite.ball_distance = distance;
        }
        let (team, code) = if bottom { (TeamSide::Bottom, 1) } else { (TeamSide::Top, 0) };
        match team {
            TeamSide::Top => state.teams.top_team_data.controlled_player = controlled,
            TeamSide::Bottom => state.teams.bottom_team_data.controlled_player = controlled,
        }
        let call = MatchFn::ClosestNonControlledInDirection(direction, code);
        alike_answer(&mut oracle, (&state, &Setting::default()), call, |state| {
            closest_non_controlled_in_direction(state, direction, team)
                .expect("the tables")
                .map_or(-1, |sprite| i64::from(sprite.slot()))
        })?;
    }
}
