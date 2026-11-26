//! The draw list (upstream src/sprites.c): the sprites drawn this frame, in their depth order.
//! It is match state: the render pass sets each listed sprite's `onScreen`, which the match
//! reads, and its order is history (each sort starts from the last frame's). The sprites' frame
//! (`draw`) culls and records them.

mod draw;

pub use draw::*;

use thiserror::Error;

use super::highlight::RingError;

use super::game_types::GameState;
use super::portable::Pointer;
use super::records::Sprite;
use super::sprites::{SpriteId, TEAM_SPRITE_SLOTS};
use super::state::MatchState;

/// The slot of `_teamSpritesTable` the drawn sprites start at (`_allSpritesArray`).
const ALL_SPRITES_FIRST: usize = 22;

/// A HUD sprite's depth and above (the panel, the clock, the names: their `z`).
const HUD_LAYER_Z_MIN: i16 = 8000;

/// The x past the touchline from which a player walks off (`WALK_OFF_EXIT_X_MIN`).
const WALK_OFF_EXIT_X_MIN: i16 = 590;

/// How near its exit point a player walking off is gone (`WALK_OFF_REACH`).
const WALK_OFF_REACH: i32 = 12;

/// Why the draw list cannot be built or sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DisplayError {
    /// More sprites to draw than the list holds (upstream writes past it).
    #[error("{0} sprites to draw: the list holds {1}")]
    ListFull(usize, usize),
    /// A listed sprite is no sprite (upstream reads through it).
    #[error("draw list entry {0} is no sprite")]
    NoSprite(usize),
    /// A sprite's picture is past the pictures' table (upstream reads past it).
    #[error("picture {0} is past the pictures' table")]
    NoPicture(i16),
    /// A sprite's record cannot be written into the highlight ring.
    #[error("a sprite's highlight record: {0}")]
    Ring(RingError),
}

/// The draw list sorted by depth (upstream `SortSprites`): the listed sprites by their `y`'s
/// whole part, a bubble sort of full passes until one swaps nothing (equal ones kept in their
/// order). Faithful to the original: the passes' bound is the count as a signed word less 2,
/// wrapping as a word: a count of 0x8002 or more sorts nothing.
///
/// # Errors
///
/// [`DisplayError`] when the count is past the list or a listed entry is no sprite (nothing
/// changed).
pub fn sort_sprites(state: &mut MatchState) -> Result<(), DisplayError> {
    let bound = state
        .draw_list
        .num_sprites_to_render
        .cast_signed()
        .wrapping_sub(2);
    let Ok(bound) = usize::try_from(bound) else {
        return Ok(());
    };
    let count = bound + 2;
    let list = &state.draw_list.sorted_sprites;
    if count > list.len() {
        return Err(DisplayError::ListFull(count, list.len()));
    }
    let mut sprites = Vec::with_capacity(count);
    for (index, entry) in list.iter().take(count).enumerate() {
        let Pointer::To(sprite) = *entry else {
            return Err(DisplayError::NoSprite(index));
        };
        sprites.push(sprite);
    }
    let depth = |sprite: SpriteId| state.sprites[sprite].y.whole();
    loop {
        let mut swapped = false;
        for at in 0..count - 1 {
            if depth(sprites[at]) > depth(sprites[at + 1]) {
                sprites.swap(at, at + 1);
                swapped = true;
            }
        }
        if !swapped {
            break;
        }
    }
    for (entry, sprite) in state.draw_list.sorted_sprites.iter_mut().zip(sprites) {
        *entry = Pointer::To(sprite);
    }
    Ok(())
}

/// The draw list built (upstream `InitDisplaySprites`): every drawn sprite that is visible, in
/// `_allSpritesArray`'s order, then sorted.
///
/// # Errors
///
/// [`DisplayError::ListFull`] when more are visible than the list holds (nothing changed).
pub fn init_display_sprites(state: &mut MatchState) -> Result<(), DisplayError> {
    let visible: Vec<SpriteId> = (ALL_SPRITES_FIRST..TEAM_SPRITE_SLOTS)
        .filter_map(|slot| SpriteId::at_slot(u16::try_from(slot).expect("104 slots")))
        .filter(|&sprite| state.sprites[sprite].visible != 0)
        .collect();
    let list = &mut state.draw_list.sorted_sprites;
    if visible.len() > list.len() {
        return Err(DisplayError::ListFull(visible.len(), list.len()));
    }
    for (entry, &sprite) in list.iter_mut().zip(&visible) {
        *entry = Pointer::To(sprite);
    }
    state.draw_list.num_sprites_to_render = u16::try_from(visible.len()).expect("78 sprites");
    sort_sprites(state)
}

/// Whether `sprite` is among the sprites the animation gate lets animate this frame (upstream
/// `Sprite_AnimVisible`).
#[must_use]
pub fn sprite_anim_visible(state: &MatchState, sprite: SpriteId) -> bool {
    let list = &state.draw_list.sprite_anim_visible;
    let count = usize::try_from(state.draw_list.sprite_anim_visible_count).unwrap_or(0);
    list.iter()
        .take(count)
        .any(|&entry| entry == Pointer::To(sprite))
}

/// Whether `sprite` has walked off (upstream `Sprite_WalkedOff`): while the players leave the
/// pitch or the result shows, a player within reach of his exit point past the touchline is
/// gone into the tunnel (not drawn; nothing the match decides reads it).
#[must_use]
pub fn sprite_walked_off(state: &MatchState, sprite: &Sprite) -> bool {
    let leaving = matches!(
        GameState::of_word(state.flow.game_state),
        Some(
            GameState::GoingToHalftime
                | GameState::PlayersGoingToShower
                | GameState::ResultOnHalftime
                | GameState::ResultAfterTheGame
        )
    );
    if !leaving || sprite.z.whole() >= HUD_LAYER_Z_MIN || sprite.dest_x <= WALK_OFF_EXIT_X_MIN {
        return false;
    }
    let dx = i32::from(sprite.x.whole()) - i32::from(sprite.dest_x);
    let dy = i32::from(sprite.y.whole()) - i32::from(sprite.dest_y);
    (-WALK_OFF_REACH..=WALK_OFF_REACH).contains(&dx)
        && (-WALK_OFF_REACH..=WALK_OFF_REACH).contains(&dy)
}

#[cfg(test)]
mod tests {
    use openswos_math::Fixed;

    use super::*;

    /// A state whose draw list is `sprites`, each at depth `depths`'.
    fn listed(sprites: &[(SpriteId, i16)]) -> MatchState {
        let mut state = MatchState::default();
        for (entry, &(sprite, depth)) in state.draw_list.sorted_sprites.iter_mut().zip(sprites) {
            *entry = Pointer::To(sprite);
            state.sprites[sprite].y = Fixed::from_parts(depth, 0);
        }
        state.draw_list.num_sprites_to_render = u16::try_from(sprites.len()).expect("a few");
        state
    }

    fn order(state: &MatchState) -> Vec<Pointer<SpriteId>> {
        let count = usize::from(state.draw_list.num_sprites_to_render);
        state.draw_list.sorted_sprites[..count].to_vec()
    }

    #[test]
    fn the_list_is_sorted_by_depth_equal_ones_kept_in_order() {
        let mut state = listed(&[
            (SpriteId::Ball, 9),
            (SpriteId::Goalie1, 3),
            (SpriteId::Referee, 9),
            (SpriteId::Goalie2, -1),
        ]);
        assert_eq!(sort_sprites(&mut state), Ok(()));
        assert_eq!(
            order(&state),
            [
                SpriteId::Goalie2,
                SpriteId::Goalie1,
                SpriteId::Ball,
                SpriteId::Referee
            ]
            .map(Pointer::To)
        );
    }

    #[test]
    fn a_count_of_its_signed_word_wrapped_is_sorted_or_refused() {
        let mut state = listed(&[(SpriteId::Ball, 9), (SpriteId::Goalie1, 3)]);
        state.draw_list.num_sprites_to_render = 1;
        assert_eq!(sort_sprites(&mut state), Ok(()));
        assert_eq!(
            state.draw_list.sorted_sprites[0],
            Pointer::To(SpriteId::Ball)
        );
        state.draw_list.num_sprites_to_render = 0x8002;
        assert_eq!(sort_sprites(&mut state), Ok(()), "a negative bound: none");
        state.draw_list.num_sprites_to_render = 0x8000;
        assert_eq!(
            sort_sprites(&mut state),
            Err(DisplayError::ListFull(0x8000, 78))
        );
        state.draw_list.num_sprites_to_render = 79;
        assert_eq!(
            sort_sprites(&mut state),
            Err(DisplayError::ListFull(79, 78))
        );
        state.draw_list.num_sprites_to_render = 3;
        assert_eq!(sort_sprites(&mut state), Err(DisplayError::NoSprite(2)));
        assert_eq!(
            state.draw_list.sorted_sprites[0],
            Pointer::To(SpriteId::Ball),
            "unchanged"
        );
    }

    #[test]
    fn the_list_holds_the_visible_drawn_sprites() {
        let mut state = MatchState::default();
        state.sprites[SpriteId::Referee].visible = 1;
        state.sprites[SpriteId::Referee].y = Fixed::from_parts(-5, 0);
        state.sprites[SpriteId::Ball].visible = 1;
        state.sprites[SpriteId::Goalie1].visible = 1;
        state.sprites[SpriteId::Goalie1].y = Fixed::from_parts(7, 0);
        assert_eq!(init_display_sprites(&mut state), Ok(()));
        assert_eq!(
            order(&state),
            [SpriteId::Referee, SpriteId::Ball, SpriteId::Goalie1].map(Pointer::To)
        );
        for sprite in SpriteId::ALL {
            state.sprites[sprite].visible = 1;
        }
        assert_eq!(
            init_display_sprites(&mut state),
            Err(DisplayError::ListFull(82, 78))
        );
    }

    #[test]
    fn the_gate_and_the_walk_off_are_read_from_the_state() {
        let mut state = MatchState::default();
        state.draw_list.sprite_anim_visible[1] = Pointer::To(SpriteId::Ball);
        state.draw_list.sprite_anim_visible_count = 1;
        assert!(!sprite_anim_visible(&state, SpriteId::Ball));
        state.draw_list.sprite_anim_visible_count = 2;
        assert!(sprite_anim_visible(&state, SpriteId::Ball));
        state.draw_list.sprite_anim_visible_count = -1;
        assert!(!sprite_anim_visible(&state, SpriteId::Ball));
        let mut walker = Sprite {
            dest_x: 600,
            dest_y: 50,
            x: Fixed::from_parts(612, 0),
            y: Fixed::from_parts(38, 0),
            ..Sprite::default()
        };
        assert!(!sprite_walked_off(&state, &walker), "the match plays on");
        state.flow.game_state = u16::from(u8::from(GameState::PlayersGoingToShower));
        assert!(sprite_walked_off(&state, &walker));
        walker.x = Fixed::from_parts(613, 0);
        assert!(!sprite_walked_off(&state, &walker), "past its reach");
        walker.x = Fixed::from_parts(600, 0);
        walker.z = Fixed::from_parts(HUD_LAYER_Z_MIN, 0);
        assert!(!sprite_walked_off(&state, &walker), "the HUD's");
        walker.z = Fixed::default();
        walker.dest_x = WALK_OFF_EXIT_X_MIN;
        assert!(
            !sprite_walked_off(&state, &walker),
            "not past the touchline"
        );
    }
}
