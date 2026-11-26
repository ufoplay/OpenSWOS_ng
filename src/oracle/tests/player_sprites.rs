//! `openswos_core::match_engine::player_sprites` against upstream's src/player_sprites.c
//! `InitializePlayerSpriteFrameIndices`, run on a random match state on both sides: each player
//! in his own skin or not, the players' faces (the goalkeepers' about their faces' edges), face
//! 3's players, any goalkeepers' faces' sets (none of them now and then), any face 3 offsets.
//! Cases ours refuses (upstream reads past the goalkeepers' faces) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state};
use openswos_core::match_engine::player_sprites::{
    Faces, GOALIE_FACES_LEN, initialize_player_sprite_frame_indices,
};
use openswos_core::match_engine::state::Shape;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{FacesSetup, MatchFn};
use proptest::prelude::*;

/// A team's players drawn: their faces, face 3's or not.
fn players() -> impl Strategy<Value = Vec<(i8, bool)>> {
    prop::collection::vec(
        (
            prop_oneof![6 => 0i8..4, 1 => 4i8..=10, 1 => any::<i8>()],
            prop::bool::weighted(0.2),
        ),
        11,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_players_frames_are_upstream_s(
        seed in 1..u64::MAX,
        (individual, top, bottom) in (prop::bool::weighted(0.8), players(), players()),
        (goalkeepers, face3) in (
            prop::collection::vec(prop_oneof![3 => 0u8..3, 1 => Just(0xFF), 1 => any::<u8>()], GOALIE_FACES_LEN),
            (any::<i16>(), any::<i16>()),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        for (team, drawn) in [
            (&mut state.teams.top_team_in_game, &top),
            (&mut state.teams.bottom_team_in_game, &bottom),
        ] {
            for (player, &(face, blond)) in team.players.iter_mut().zip(drawn) {
                player.face = face;
                player.field_7 = i8::from(blond);
            }
        }
        let mut faces_bytes = [0; GOALIE_FACES_LEN];
        faces_bytes.copy_from_slice(&goalkeepers);
        let faces = Faces { individual, goalkeepers: faces_bytes, face3: [face3.0, face3.1] };
        if initialize_player_sprite_frame_indices(&mut state.clone(), &faces).is_err() {
            return Ok(());
        }
        let setting = Setting {
            faces: Some(FacesSetup { individual, goalkeepers: faces_bytes, face3: faces.face3 }),
            ..Setting::default()
        };
        alike_answer(&mut oracle, (&state, &setting), MatchFn::InitializePlayerSpriteFrameIndices, |state| {
            initialize_player_sprite_frame_indices(state, &faces).expect("accepted");
            0
        })?;
    }
}
