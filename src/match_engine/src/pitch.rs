//! The pitch, in its own pixels: its lines, its middle, its goals and its areas.

/// Its x between the side lines.
pub(crate) const PITCH_X: std::ops::RangeInclusive<i16> = 81..=590;

/// Its y between the goal lines.
pub(crate) const PITCH_Y: std::ops::RangeInclusive<i16> = 129..=769;

/// Its middle's x: the kick-off's spot's, and the goals'.
pub(crate) const MIDDLE_X: i16 = 336;

/// Its middle line's y: the kick-off's spot's.
pub(crate) const MIDDLE_Y: i16 = 449;

/// The upper goal line's y, which the bottom team attacks.
pub(crate) const TOP_GOAL_Y: i16 = 129;

/// The lower goal line's y, which the top team attacks.
pub(crate) const BOTTOM_GOAL_Y: i16 = 769;

/// A penalty area's x.
pub(crate) const BOX_X: std::ops::RangeInclusive<i16> = 193..=478;

/// The ball's x, one less, between the posts.
pub(crate) const GOAL_MOUTH: std::ops::RangeInclusive<i16> = 302..=366;

/// The pitch's edges past which no direction out of it takes a man further: the x of the left
/// and right touchlines, the y of the upper and lower goal lines.
const EDGES: (i16, i16, i16, i16) = (79, 592, 127, 771);

/// The directions blocked past each edge, a bit a direction: left (down left, left, up left),
/// right (up right, right, down right), up (up left, up, up right), down (down right, down,
/// down left).
const EDGE_BLOCKS: (u8, u8, u8, u8) = (0xE0, 0x0E, 0x83, 0x38);

/// The directions the pitch's edges block a man at (`x`, `y`), a bit a direction: none on the
/// pitch.
pub(crate) fn edge_blocks(x: i16, y: i16) -> u8 {
    let (left, right, top, bottom) = EDGES;
    [
        (x < left, EDGE_BLOCKS.0),
        (x > right, EDGE_BLOCKS.1),
        (y < top, EDGE_BLOCKS.2),
        (y > bottom, EDGE_BLOCKS.3),
    ]
    .into_iter()
    .filter(|&(past, _)| past)
    .fold(0, |blocked, (_, block)| blocked | block)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edges_block_the_directions_out_of_the_pitch() {
        let (left, right, top, bottom) = EDGES;
        assert_eq!(edge_blocks(MIDDLE_X, MIDDLE_Y), 0);
        assert_eq!(edge_blocks(left, top), 0, "on the edges");
        assert_eq!(edge_blocks(right, bottom), 0, "on the edges");
        assert_eq!(edge_blocks(left - 1, MIDDLE_Y), EDGE_BLOCKS.0);
        assert_eq!(edge_blocks(right + 1, MIDDLE_Y), EDGE_BLOCKS.1);
        assert_eq!(edge_blocks(MIDDLE_X, top - 1), EDGE_BLOCKS.2);
        assert_eq!(
            edge_blocks(left - 1, bottom + 1),
            EDGE_BLOCKS.0 | EDGE_BLOCKS.3,
            "in a corner"
        );
    }
}
