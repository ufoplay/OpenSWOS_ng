//! The players' pictures' frames by their faces (upstream src/player_sprites.c
//! `InitializePlayerSpriteFrameIndices`): each of both teams' eleven's frame offset, his face's
//! set of frames when each player keeps his own skin (a goalkeeper's by his face's set
//! position, face 3's from its own frames), none otherwise. The frames themselves are the
//! view's.

use thiserror::Error;

use super::portable::{SpritesTableSlot, TeamSide};
use super::state::MatchState;

/// The first sprite table slots of the two teams (`_team1SpritesTable`, `_team2SpritesTable`).
const TABLES: [SpritesTableSlot; 2] = [SpritesTableSlot(0), SpritesTableSlot(11)];

/// The goalkeeper's place.
const GOALKEEPER: usize = 0;

/// The goalkeepers' faces' bytes (`GoalieFaceState`): each team's face to set position, its
/// faces.
pub const GOALIE_FACES_LEN: usize = 10;

/// The first byte of each team's goalkeeper's face to set position (`team1FaceToPosition`,
/// `team2FaceToPosition`).
const FACE_TO_POSITION: [usize; 2] = [0, 3];

/// A goalkeeper's face of no set (`-1`): the first set's.
const NO_SET: i16 = -1;

/// A goalkeeper's set's frames.
const KEEPER_FRAMES: i16 = 0x3A;

/// An outfield face's frames.
const PLAYER_FRAMES: i16 = 0x65;

/// The faces the players' pictures are drawn with: the setting, the match set-up's goalkeepers'
/// sets, the view's face 3 frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Faces {
    /// Each player drawn in his own skin (`_useIndividualPlayerSkinColor`).
    pub individual: bool,
    /// The goalkeepers' faces (`_goalieFaces`: `DetermineGoalieFaces`' at the set-up).
    pub goalkeepers: [u8; GOALIE_FACES_LEN],
    /// Each team's face 3's frame offset (`Face3_FrameOffset`: the view's copy of its frames).
    pub face3: [i16; 2],
}

/// Why the frames cannot be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FacesError {
    /// A goalkeeper's face is past the goalkeepers' faces (upstream reads past them).
    #[error("goalkeeper face {0} is past the goalkeepers' faces")]
    PastGoalieFaces(i8),
    /// A team's table holds no 11 sprites.
    #[error("a team's sprites' table holds no 11")]
    NoTeam,
}

/// Both teams' eleven's frame offsets set (upstream `InitializePlayerSpriteFrameIndices`), the
/// top team's and the bottom's player by player.
///
/// # Errors
///
/// [`FacesError`] when a goalkeeper's face is past the goalkeepers' faces (the players before
/// him set).
pub fn initialize_player_sprite_frame_indices(
    state: &mut MatchState,
    faces: &Faces,
) -> Result<(), FacesError> {
    let tables = TABLES.map(SpritesTableSlot::players);
    let [Some(top), Some(bottom)] = tables else {
        return Err(FacesError::NoTeam);
    };
    for (place, sprites) in top.into_iter().zip(bottom).enumerate() {
        for (at, (team, sprite)) in [(TeamSide::Top, sprites.0), (TeamSide::Bottom, sprites.1)]
            .into_iter()
            .enumerate()
        {
            state.sprites[sprite].frame_offset = 0;
            if !faces.individual {
                continue;
            }
            let player = match team {
                TeamSide::Top => &state.teams.top_team_in_game.players[place],
                TeamSide::Bottom => &state.teams.bottom_team_in_game.players[place],
            };
            let face = player.face;
            let offset = if place == GOALKEEPER {
                let set = usize::try_from(face)
                    .ok()
                    .and_then(|face| faces.goalkeepers.get(FACE_TO_POSITION[at] + face))
                    .ok_or(FacesError::PastGoalieFaces(face))?;
                let set = i16::from(set.cast_signed());
                let set = if set == NO_SET { 0 } else { set };
                set.wrapping_mul(KEEPER_FRAMES)
            } else if player.field_7 != 0 {
                // The player's record's byte 7 (`blond`): face 3, black with blond hair.
                faces.face3[at]
            } else {
                i16::from(face).wrapping_mul(PLAYER_FRAMES)
            };
            state.sprites[sprite].frame_offset = offset;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_engine::sprites::SpriteId;

    /// Faces each drawn in his own skin, the goalkeepers' sets 2 and none, face 3 at 7 and 9.
    fn faces() -> Faces {
        let mut goalkeepers = [0; GOALIE_FACES_LEN];
        goalkeepers[1] = 2;
        goalkeepers[FACE_TO_POSITION[1] + 1] = NO_SET.to_le_bytes()[0];
        Faces {
            individual: true,
            goalkeepers,
            face3: [7, 9],
        }
    }

    #[test]
    fn each_player_s_frames_by_his_face() {
        let mut state = MatchState::default();
        for team in [
            &mut state.teams.top_team_in_game,
            &mut state.teams.bottom_team_in_game,
        ] {
            team.players[0].face = 1;
            team.players[1].face = 2;
            team.players[2].field_7 = 1;
        }
        initialize_player_sprite_frame_indices(&mut state, &faces()).expect("set");
        let offset = |sprite: SpriteId| state.sprites[sprite].frame_offset;
        assert_eq!(offset(SpriteId::Goalie1), 2 * KEEPER_FRAMES);
        assert_eq!(offset(SpriteId::Goalie2), 0);
        assert_eq!(offset(SpriteId::Team1Player2), 2 * PLAYER_FRAMES);
        assert_eq!(offset(SpriteId::Team1Player3), 7);
        assert_eq!(offset(SpriteId::Team2Player3), 9);
        assert_eq!(offset(SpriteId::Team1Player4), 0);
    }

    #[test]
    fn without_their_own_skin_no_frames() {
        let mut state = MatchState::default();
        state.sprites[SpriteId::Goalie1].frame_offset = 5;
        state.teams.top_team_in_game.players[0].face = -1;
        let faces = Faces {
            individual: false,
            ..faces()
        };
        initialize_player_sprite_frame_indices(&mut state, &faces).expect("set");
        assert_eq!(state.sprites[SpriteId::Goalie1].frame_offset, 0);
    }

    #[test]
    fn a_goalkeeper_s_face_past_the_faces_is_refused() {
        let mut state = MatchState::default();
        state.teams.bottom_team_in_game.players[0].face = 7;
        assert_eq!(
            initialize_player_sprite_frame_indices(&mut state, &faces()),
            Err(FacesError::PastGoalieFaces(7))
        );
        state.teams.bottom_team_in_game.players[0].face = 6;
        assert!(initialize_player_sprite_frame_indices(&mut state, &faces()).is_ok());
    }
}
