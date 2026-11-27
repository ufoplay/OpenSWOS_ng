//! A career's competition slot (docs/PLAN.md M7 #2d2; upstream include/game_types.h
//! `CompetitionSlotBuffer`): the image a career keeps each of its competitions in, a
//! tournament's state (`tourn`) then its current stage's competition (`stageSnapshot`). A
//! league's or a cup's slot is read as a competition under way over the same bytes, as
//! upstream's code casts it (`(DIYCompetitionEx *)&_primaryCompetitionBuf`).

use super::running::{IMAGE_LEN, RunningCompetition};
use super::tournament::{STATE_LEN, TournamentState};

/// The bytes of a slot (`sizeof(CompetitionSlotBuffer)`).
pub const SLOT_LEN: usize = STATE_LEN + IMAGE_LEN;

/// A career's competition slot: upstream's image of it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SlotBuffer {
    /// The image.
    image: Box<[u8; SLOT_LEN]>,
}

impl SlotBuffer {
    /// The slot `image` holds.
    #[must_use]
    pub fn from_image(image: &[u8; SLOT_LEN]) -> Self {
        Self {
            image: Box::new(*image),
        }
    }

    /// Its image.
    #[must_use]
    pub fn image(&self) -> &[u8; SLOT_LEN] {
        &self.image
    }

    /// The slot read as a competition under way (its first bytes: a league's, a cup's).
    #[must_use]
    pub fn competition(&self) -> RunningCompetition {
        let (bytes, _) = self.image.split_first_chunk::<IMAGE_LEN>().expect("a slot");
        RunningCompetition::from_image(bytes)
    }

    /// The slot read as a tournament's state (`tourn`).
    #[must_use]
    pub fn tournament(&self) -> TournamentState {
        let (bytes, _) = self.image.split_first_chunk::<STATE_LEN>().expect("a slot");
        TournamentState::from_image(bytes)
    }

    /// The tournament's current stage's competition (`stageSnapshot`).
    #[must_use]
    pub fn stage(&self) -> RunningCompetition {
        let (_, bytes) = self.image.split_last_chunk::<IMAGE_LEN>().expect("a slot");
        RunningCompetition::from_image(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_s_views_are_its_bytes() {
        let mut image = [0; SLOT_LEN];
        image[0] = 2;
        image[STATE_LEN] = 1;
        let slot = SlotBuffer::from_image(&image);
        assert_eq!(slot.competition().competition_type(), 2);
        assert_eq!(slot.tournament().competition_type(), 2);
        assert_eq!(slot.stage().competition_type(), 1);
        assert_eq!(slot.image(), &image);
    }
}
