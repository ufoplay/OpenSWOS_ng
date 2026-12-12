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
