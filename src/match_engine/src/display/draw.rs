//! The sprites' frame (upstream src/sprites.c `DrawSprites`' simulation half): the draw list
//! sorted; from its back each sprite with a picture culled from the game camera's 336-pixel
//! window (`onScreen`, which the match reads), a wider simulated draw's animation gate, and
//! queued when the view shows it (`BuildSpriteBandAndGeneralRenderStacks`, the SDL build's
//! stack: no hardware bands); the queue then drawn front first, each player's and team sprite's
//! picture and place recorded for the highlights (`DrawQueuedSprites`). The queue outlives the
//! frame (upstream's render stack, outside the state): an empty list draws the last frame's
//! again. The drawing itself, the Amiga's bands and their occlusion are the view's.

use super::super::camera::{
    render_camera_x, sim_draw_camera_x, sim_draw_camera_y, sim_draw_height,
};
use super::super::highlight::{Record, save_coordinates};
use super::super::portable::Pointer;
use super::super::rules::MatchRules;
use super::super::sprites::SpriteId;
use super::super::state::{MatchState, SORTED_SPRITES_LEN, SPRITE_ANIM_VISIBLE_LEN};
use super::{DisplayError, HUD_LAYER_Z_MIN, sort_sprites, sprite_walked_off};

/// The game camera's window a sprite is on the view within (x, pixels): the original's width,
/// whatever the view's (both releases cull to a 336-wide buffer).
const SCREEN_WIDTH: i16 = 336;

/// A queued sprite: it, its picture, its place on the view.
type Queued = (SpriteId, i16, i16, i16);

/// The sprites queued to be drawn (upstream `_renderStackBase` up to `_renderStackPtr`), in their
/// order: kept from frame to frame with the match, outside its state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrawQueue(Vec<Queued>);

/// The sprites' frame (upstream `DrawSprites`): the list sorted, each sprite's `onScreen` and
/// the animation gate's list set, the drawn players' and teams' sprites recorded for the
/// highlights, front first. Faithful to the original: an empty list leaves `queue` as the last
/// frame left it, drawn and recorded again.
///
/// # Errors
///
/// [`DisplayError`] when the list cannot be sorted or walked, a sprite's picture is past the
/// pictures' table, or a record is written past the highlight ring.
pub fn draw_sprites(
    state: &mut MatchState,
    rules: &MatchRules,
    queue: &mut DrawQueue,
) -> Result<(), DisplayError> {
    sort_sprites(state)?;
    if let Some(queued) = render_stack(state, rules)? {
        queue.0 = queued;
    }
    for &(sprite, picture, x, y) in queue.0.iter().rev() {
        if state.sprites[sprite].team_number != 0 {
            let record = Record::Sprite {
                picture: picture.cast_unsigned(),
                x: x.cast_unsigned(),
                y: y.cast_unsigned(),
            };
            save_coordinates(state, record).map_err(DisplayError::Ring)?;
        }
    }
    Ok(())
}

/// The listed sprites from the back culled and queued (upstream
/// `BuildSpriteBandAndGeneralRenderStacks`): the queue in its order, none for an empty list
/// (the queue as it was).
fn render_stack(
    state: &mut MatchState,
    rules: &MatchRules,
) -> Result<Option<Vec<Queued>>, DisplayError> {
    let listed = state.draw_list.num_sprites_to_render;
    state.draw_list.sprite_anim_visible_count = 0;
    if listed == 0 {
        return Ok(None);
    }
    let count = usize::try_from(listed.cast_signed())
        .ok()
        .filter(|&count| count <= SORTED_SPRITES_LEN)
        .ok_or(DisplayError::ListFull(
            usize::from(listed),
            SORTED_SPRITES_LEN,
        ))?;
    let view = rules.view;
    let camera = (state.camera.camera_x.whole(), state.camera.camera_y.whole());
    let render_x = render_camera_x(state, view);
    let wider = view.draw_width > i32::from(SCREEN_WIDTH);
    let mut queued = Vec::with_capacity(count);
    for index in (0..count).rev() {
        let Pointer::To(id) = state.draw_list.sorted_sprites[index] else {
            return Err(DisplayError::NoSprite(index));
        };
        let sprite = state.sprites[id];
        if sprite.image_index < 0 {
            continue;
        }
        let picture = rules
            .pictures
            .get(sprite.image_index)
            .ok_or(DisplayError::NoPicture(sprite.image_index))?;
        let left = sprite.x.whole().wrapping_sub(picture.center_x);
        let top = sprite
            .y
            .whole()
            .wrapping_sub(picture.center_y)
            .wrapping_sub(sprite.z.whole());
        let (x, y) = (left.wrapping_sub(camera.0), top.wrapping_sub(camera.1));
        let draw_x = left.wrapping_sub(render_x);
        let (least_x, least_y) = (picture.width.wrapping_neg(), picture.height.wrapping_neg());
        let on_screen = !(x >= SCREEN_WIDTH || y >= view.height || x <= least_x || y <= least_y);
        let in_view =
            !(draw_x >= view.width || y >= view.height || draw_x <= least_x || y <= least_y);
        state.sprites[id].on_screen = i16::from(on_screen);
        if !on_screen && wider && sprite.z.whole() < HUD_LAYER_Z_MIN {
            let height = sim_draw_height(view);
            let gate_x = left.wrapping_sub(sim_draw_camera_x(state, view));
            let gate_y = if height == view.height {
                y
            } else {
                top.wrapping_sub(sim_draw_camera_y(state, view))
            };
            let animates = !(i32::from(gate_x) >= view.draw_width
                || gate_y >= height
                || gate_x <= least_x
                || gate_y <= least_y);
            let list = &mut state.draw_list;
            let gated = usize::try_from(list.sprite_anim_visible_count).unwrap_or(0);
            if animates && gated < SPRITE_ANIM_VISIBLE_LEN {
                list.sprite_anim_visible[gated] = Pointer::To(id);
                list.sprite_anim_visible_count += 1;
            }
        }
        if !in_view || sprite_walked_off(state, &state.sprites[id]) {
            continue;
        }
        state.sprites[id].field_56 = 0;
        queued.push((id, sprite.image_index, draw_x, y));
    }
    Ok(Some(queued))
}

#[cfg(test)]
mod tests {
    use super::super::super::portable::RingByte;
    use super::super::super::rules::{Picture, SimView};
    use super::super::super::state::GOAL_RING_LEN;
    use super::*;
    use openswos_math::Fixed;

    /// A picture's sides (pixels).
    const SIDE: i16 = 16;

    /// The picture the tests' sprites show.
    const PICTURE: i16 = 5;

    /// Rules whose picture [`PICTURE`] is [`SIDE`] square, its hotspot its top-left.
    fn rules(view: SimView) -> MatchRules {
        let mut rules = MatchRules {
            view,
            ..MatchRules::default()
        };
        rules.pictures.0[usize::try_from(PICTURE).expect("a slot")] = Picture {
            width: SIDE,
            height: SIDE,
            center_x: 0,
            center_y: 0,
        };
        rules
    }

    /// A state listing the ball alone at (`x`, `y`), the highlight ring the match's own.
    fn the_ball_at(x: i16, y: i16) -> MatchState {
        let mut state = MatchState::default();
        state.draw_list.sorted_sprites[0] = Pointer::To(SpriteId::Ball);
        state.draw_list.num_sprites_to_render = 1;
        let ball = &mut state.sprites[SpriteId::Ball];
        ball.image_index = PICTURE;
        ball.x = Fixed::from_parts(x, 0);
        ball.y = Fixed::from_parts(y, 0);
        ball.team_number = 1;
        ball.field_56 = 2;
        let end = u16::try_from(GOAL_RING_LEN).expect("38000");
        state.highlights.goal_base_ptr = Pointer::To(RingByte(0));
        state.highlights.next_goal_ptr = Pointer::To(RingByte(end));
        state.highlights.current_hil_ptr = Pointer::To(RingByte(0));
        state
    }

    #[test]
    fn a_sprite_on_the_window_is_on_screen_and_recorded() {
        let mut state = the_ball_at(SCREEN_WIDTH - 1, 0);
        draw_sprites(
            &mut state,
            &rules(SimView::default()),
            &mut DrawQueue::default(),
        )
        .expect("drawn");
        let ball = &state.sprites[SpriteId::Ball];
        assert_eq!((ball.on_screen, ball.field_56), (1, 0));
        assert_eq!(state.highlights.current_hil_ptr, Pointer::To(RingByte(4)));
        assert_eq!(state.highlights.goal_base[..4], [0x00, 0x55, 0x3C, 0x00]);
    }

    #[test]
    fn the_window_s_edges() {
        for (x, y, on) in [
            (SCREEN_WIDTH, 0, false),
            (1 - SIDE, 0, true),
            (-SIDE, 0, false),
            (0, SimView::default().height - 1, true),
            (0, SimView::default().height, false),
            (0, -SIDE, false),
        ] {
            let mut state = the_ball_at(x, y);
            draw_sprites(
                &mut state,
                &rules(SimView::default()),
                &mut DrawQueue::default(),
            )
            .expect("drawn");
            assert_eq!(
                state.sprites[SpriteId::Ball].on_screen,
                i16::from(on),
                "({x}, {y})"
            );
        }
    }

    #[test]
    fn a_wider_draw_gates_the_animation() {
        let wide = SimView {
            width: 336,
            height: 272,
            draw_width: 480,
        };
        let mut state = the_ball_at(SCREEN_WIDTH + 1, 0);
        draw_sprites(&mut state, &rules(wide), &mut DrawQueue::default()).expect("drawn");
        assert_eq!(state.sprites[SpriteId::Ball].on_screen, 0);
        assert_eq!(state.draw_list.sprite_anim_visible_count, 1);
        assert_eq!(
            state.draw_list.sprite_anim_visible[0],
            Pointer::To(SpriteId::Ball)
        );
        let mut state = the_ball_at(SCREEN_WIDTH + 1, 0);
        draw_sprites(
            &mut state,
            &rules(SimView::default()),
            &mut DrawQueue::default(),
        )
        .expect("drawn");
        assert_eq!(state.draw_list.sprite_anim_visible_count, 0);
    }

    #[test]
    fn a_sprite_off_the_view_is_neither_queued_nor_recorded() {
        let mut state = the_ball_at(SCREEN_WIDTH, 0);
        draw_sprites(
            &mut state,
            &rules(SimView::default()),
            &mut DrawQueue::default(),
        )
        .expect("drawn");
        assert_eq!(state.sprites[SpriteId::Ball].field_56, 2);
        assert_eq!(state.highlights.current_hil_ptr, Pointer::To(RingByte(0)));
    }

    #[test]
    fn a_sprite_of_no_team_is_queued_not_recorded() {
        let mut state = the_ball_at(0, 0);
        state.sprites[SpriteId::Ball].team_number = 0;
        draw_sprites(
            &mut state,
            &rules(SimView::default()),
            &mut DrawQueue::default(),
        )
        .expect("drawn");
        assert_eq!(state.sprites[SpriteId::Ball].field_56, 0);
        assert_eq!(state.highlights.current_hil_ptr, Pointer::To(RingByte(0)));
    }

    #[test]
    fn a_full_list_is_drawn() {
        let mut state = the_ball_at(0, 0);
        state
            .draw_list
            .sorted_sprites
            .fill(Pointer::To(SpriteId::Ball));
        state.draw_list.num_sprites_to_render =
            u16::try_from(SORTED_SPRITES_LEN).expect("78 entries");
        let mut queue = DrawQueue::default();
        draw_sprites(&mut state, &rules(SimView::default()), &mut queue).expect("drawn");
        assert_eq!(queue.0.len(), SORTED_SPRITES_LEN);
    }

    #[test]
    fn an_empty_list_draws_the_last_frame_s_queue_again() {
        let mut state = the_ball_at(0, 0);
        let mut queue = DrawQueue::default();
        draw_sprites(&mut state, &rules(SimView::default()), &mut queue).expect("drawn");
        assert_eq!(queue.0, vec![(SpriteId::Ball, PICTURE, 0, 0)]);
        state.draw_list.num_sprites_to_render = 0;
        state.sprites[SpriteId::Ball].x = Fixed::from_parts(SCREEN_WIDTH, 0);
        draw_sprites(&mut state, &rules(SimView::default()), &mut queue).expect("drawn again");
        assert_eq!(state.highlights.current_hil_ptr, Pointer::To(RingByte(8)));
        assert_eq!(state.highlights.goal_base[4..8], [0, 0x50, 0, 0]);
    }

    #[test]
    fn a_picture_past_the_table_is_refused() {
        let mut state = the_ball_at(0, 0);
        state.sprites[SpriteId::Ball].image_index = i16::MAX;
        assert_eq!(
            draw_sprites(
                &mut state,
                &rules(SimView::default()),
                &mut DrawQueue::default()
            ),
            Err(DisplayError::NoPicture(i16::MAX))
        );
        let mut state = the_ball_at(0, 0);
        state.sprites[SpriteId::Ball].image_index = -1;
        state.sprites[SpriteId::Ball].on_screen = 1;
        draw_sprites(
            &mut state,
            &rules(SimView::default()),
            &mut DrawQueue::default(),
        )
        .expect("skipped");
        assert_eq!(state.sprites[SpriteId::Ball].on_screen, 1);
    }

    #[test]
    fn the_queue_is_recorded_front_first() {
        let mut state = the_ball_at(0, 0);
        state.draw_list.sorted_sprites[1] = Pointer::To(SpriteId::Goalie1);
        state.draw_list.num_sprites_to_render = 2;
        let keeper = &mut state.sprites[SpriteId::Goalie1];
        keeper.image_index = PICTURE;
        keeper.y = Fixed::from_parts(1, 0);
        keeper.team_number = 1;
        draw_sprites(
            &mut state,
            &rules(SimView::default()),
            &mut DrawQueue::default(),
        )
        .expect("drawn");
        assert_eq!(
            state.highlights.goal_base[..8],
            [0, 0x50, 0, 0, 0, 0x50, 0, 1]
        );
        state.draw_list.num_sprites_to_render = u16::MAX;
        assert!(matches!(
            draw_sprites(
                &mut state,
                &rules(SimView::default()),
                &mut DrawQueue::default()
            ),
            Err(DisplayError::ListFull(..))
        ));
    }
}
