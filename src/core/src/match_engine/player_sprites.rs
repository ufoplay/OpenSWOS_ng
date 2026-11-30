//! The players' pictures' frames by their faces (upstream src/player_sprites.c
//! `InitializePlayerSpriteFrameIndices`): each of both teams' eleven's frame offset, his face's
//! set of frames when each player keeps his own skin (a goalkeeper's by his face's set
//! position, face 3's from its own frames), none otherwise. The frames themselves are the
//! view's.

use thiserror::Error;

use openswos_hil_resource::TeamGame;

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

/// Each team's goalkeepers' sets' first byte (`team1Faces`, `team2Faces`), after both teams'
/// faces' entries.
const KEEPER_SETS: [usize; 2] = [6, 8];

/// The faces a goalkeepers' entries cover (`gkFaceToIndex`'s 3), and the sets a team's
/// goalkeepers wear (`gkFaceIndices`' 2: the main one's, the reserve's).
const FACES: usize = 3;

/// See [`FACES`].
const SETS: usize = 2;

/// No set (`0xFF`).
const NO_FACE: u8 = 0xFF;

/// A goalkeeper's position (`0`).
const GOALKEEPER_POSITION: i8 = 0;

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

/// A team's goalkeepers' faces (upstream `DetermineGoalieFaces`' outputs): each face's set, and
/// the sets' faces (the main goalkeeper's, the reserve's; none `0xFF`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoalieFaces {
    /// Each face's set (`gkFaceToIndex`).
    pub face_to_position: [u8; FACES],
    /// The sets' faces (`gkFaceIndices`).
    pub faces: [u8; SETS],
}

/// `team`'s goalkeepers' faces (upstream `DetermineGoalieFaces`): a keeper substituted (the
/// player off the pitch with the most goalkeeping, an outfield player's none) his face the main
/// set's, as it was at the kick-off (a replay's or the highlights' team is the match's at its
/// end); then from its players in order, those with a position, a face not yet the main set's (a
/// goalkeeper's even the reserve's) recorded in the next set, the set moved on by the first
/// player and each goalkeeper; two sets at most.
///
/// # Errors
///
/// [`FacesError::PastFaces`] when a player's face is past the faces' entries (upstream writes
/// past them).
pub fn determine_goalie_faces(team: &TeamGame) -> Result<GoalieFaces, FacesError> {
    let mut faces = GoalieFaces {
        face_to_position: [0; FACES],
        faces: [NO_FACE; SETS],
    };
    let mut set = 0;
    // The first of the most goalkeeping (the reversed walk's last).
    let substituted = team
        .players
        .iter()
        .filter(|player| player.position < 0 && player.goalie_skill > 0)
        .rev()
        .max_by_key(|player| player.goalie_skill);
    if let Some(off) = substituted
        && let Ok(entry) = usize::try_from(off.face)
        && entry < FACES
    {
        faces.face_to_position[entry] = 0;
        faces.faces[0] = off.face.cast_unsigned();
        set = 1;
    }
    for (index, player) in team.players.iter().enumerate() {
        let position = player.position;
        if position < 0 {
            continue;
        }
        let face = player.face.cast_unsigned();
        if face == faces.faces[0] || (position != GOALKEEPER_POSITION && face == faces.faces[1]) {
            continue;
        }
        let entry = usize::try_from(player.face)
            .ok()
            .filter(|&entry| entry < FACES)
            .ok_or(FacesError::PastFaces(player.face))?;
        faces.face_to_position[entry] = u8::try_from(set).expect("two sets");
        faces.faces[set] = face;
        if index == 0 || position == GOALKEEPER_POSITION {
            set += 1;
            if set == SETS {
                break;
            }
        }
    }
    Ok(faces)
}

/// Both teams' goalkeepers' faces as the frames read them (upstream `_goalieFaces`: each
/// team's faces' entries, then each team's sets).
///
/// # Errors
///
/// As [`determine_goalie_faces`].
pub fn goalie_faces(
    top: &TeamGame,
    bottom: &TeamGame,
) -> Result<[u8; GOALIE_FACES_LEN], FacesError> {
    let mut bytes = [0; GOALIE_FACES_LEN];
    for (at, team) in [top, bottom].into_iter().enumerate() {
        let faces = determine_goalie_faces(team)?;
        let entries = FACE_TO_POSITION[at];
        bytes[entries..entries + FACES].copy_from_slice(&faces.face_to_position);
        let sets = KEEPER_SETS[at];
        bytes[sets..sets + SETS].copy_from_slice(&faces.faces);
    }
    Ok(bytes)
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
    /// A player's face is past the goalkeepers' faces' entries (upstream writes past them).
    #[error("face {0} is past the goalkeepers' faces' entries")]
    PastFaces(i8),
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

    /// A team of `players`' positions and faces, the rest without a position.
    fn team(players: &[(i8, i8)]) -> TeamGame {
        let mut team = MatchState::default().teams.top_team_in_game;
        for (player, &(position, face)) in team.players.iter_mut().zip(players) {
            player.position = position;
            player.face = face;
        }
        for player in team.players.iter_mut().skip(players.len()) {
            player.position = -1;
        }
        team
    }

    #[test]
    fn the_goalkeepers_wear_the_first_player_s_face_and_the_reserve_s() {
        // The first player (a goalkeeper, face 1) the main set; an outfield face 1 passed over;
        // the reserve goalkeeper (face 2) the second set.
        let faces = determine_goalie_faces(&team(&[(0, 1), (3, 1), (0, 2)])).expect("faces");
        assert_eq!(faces.faces, [1, 2]);
        assert_eq!(faces.face_to_position, [0, 0, 1]);
        // An outfield player's face recorded in the next set, the set kept for a goalkeeper.
        let faces = determine_goalie_faces(&team(&[(0, 0), (4, 2), (0, 1)])).expect("faces");
        assert_eq!(faces.faces, [0, 1]);
        assert_eq!(faces.face_to_position, [0, 1, 1]);
        assert_eq!(
            determine_goalie_faces(&team(&[(-1, 2)]))
                .expect("faces")
                .faces,
            [NO_FACE; 2],
            "none with a position"
        );
    }

    #[test]
    fn a_substituted_keeper_s_face_is_the_main_set_s() {
        // Off the pitch: an outfield player (no goalkeeping), a keeper of 3, one of 5 (face 2).
        let mut substituted = team(&[(0, 1), (3, 0), (-1, 0), (-1, 1), (-1, 2)]);
        for (player, skill) in substituted.players[2..5].iter_mut().zip([0, 3, 5]) {
            player.goalie_skill = skill;
        }
        let faces = determine_goalie_faces(&substituted).expect("faces");
        // The keeper on (face 1) the second set; the outfield face 0 none (two sets).
        assert_eq!(faces.faces, [2, 1]);
        assert_eq!(faces.face_to_position, [0, 1, 0]);
        // One past the faces is passed over: the keeper on the main set, the outfield face 0
        // the next.
        substituted.players[4].face = 3;
        let faces = determine_goalie_faces(&substituted).expect("faces");
        assert_eq!(faces.faces, [1, 0]);
    }

    #[test]
    fn a_face_past_the_entries_is_refused_and_both_teams_laid_out() {
        assert_eq!(
            determine_goalie_faces(&team(&[(0, 3)])),
            Err(FacesError::PastFaces(3))
        );
        let bytes =
            goalie_faces(&team(&[(0, 1), (0, 2)]), &team(&[(0, 2), (0, 0)])).expect("faces");
        assert_eq!(bytes, [0, 0, 1, 1, 0, 0, 1, 2, 2, 0]);
    }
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
