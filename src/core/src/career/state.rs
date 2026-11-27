//! The career's state (docs/PLAN.md M7 #1): what upstream's career globals hold, as the save's
//! schema types it (D4, §3): the save's scalar table (`career_save::CareerScalars`, upstream
//! `s_career_scalars`) and the career club's record with its reserves (`_careerTeam`), fielding
//! its match line-up (the scalars' `_currentMatchPlayers`, `_careerNumPlayers`).

use thiserror::Error;

use openswos_career_save_resource::CareerScalars;

use crate::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, CareerLineUp, MatchTeam};

/// The career's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CareerState {
    /// The save's scalars (upstream's career globals the table names).
    pub scalars: CareerScalars,
    /// The career club's record and its 32 players' (`_careerTeam`, `CareerTeamEx`).
    pub club: Box<[u8; CAREER_RECORD_LEN]>,
}

/// Why the career's state cannot give its club.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CareerStateError {
    /// The club's match line-up is not its places' length (`_currentMatchPlayers`).
    #[error("the club's line-up holds {0} places, not 32")]
    LineUpLength(usize),
    /// A record is not the club's length.
    #[error("a record of {0} bytes is not the club's")]
    RecordLength(usize),
}

impl CareerState {
    /// The career club as the match and the simulated results read it: its record, fielding
    /// the scalars' line-up and players.
    ///
    /// # Errors
    ///
    /// [`CareerStateError::LineUpLength`] when the scalars' line-up is not 32 places.
    pub fn club_team(&self) -> Result<MatchTeam, CareerStateError> {
        let line_up = &self.scalars.current_match_players;
        let order: [u8; CAREER_LINE_UP] = line_up
            .as_slice()
            .try_into()
            .map_err(|_| CareerStateError::LineUpLength(line_up.len()))?;
        Ok(MatchTeam::career(
            &self.club,
            CareerLineUp {
                order,
                players: self.scalars.career_num_players,
            },
        ))
    }

    /// The club's record set to `team`'s (the club after a match or a simulated result).
    ///
    /// # Errors
    ///
    /// [`CareerStateError::RecordLength`] when `team` is not a career club's record.
    pub fn set_club(&mut self, team: &MatchTeam) -> Result<(), CareerStateError> {
        let image = team.image();
        *self.club = image
            .try_into()
            .map_err(|_| CareerStateError::RecordLength(image.len()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> CareerState {
        let scalars = CareerScalars {
            current_match_players: (0..32).collect(),
            career_num_players: 20,
            ..CareerScalars::default()
        };
        let mut club = Box::new([0; CAREER_RECORD_LEN]);
        club[0] = 7;
        CareerState { scalars, club }
    }

    #[test]
    fn the_club_fields_the_scalars_line_up() {
        let state = state();
        let team = state.club_team().expect("a club");
        assert_eq!(team.image()[0], 7);
        assert_eq!(
            team.career_line_up().map(|line_up| line_up.players),
            Some(20)
        );
        assert_eq!(team.line_up(31), Some(31));
        let mut short = state.clone();
        short.scalars.current_match_players.pop();
        assert_eq!(short.club_team(), Err(CareerStateError::LineUpLength(31)));
    }

    #[test]
    fn the_club_is_set_back_from_a_career_record() {
        let mut state = state();
        let mut image = [0; CAREER_RECORD_LEN];
        image[1] = 9;
        let team = MatchTeam::career(
            &image,
            CareerLineUp {
                order: [0; CAREER_LINE_UP],
                players: 1,
            },
        );
        state.set_club(&team).expect("a career's record");
        assert_eq!(state.club[1], 9);
        let selected = MatchTeam::selected(&[0; crate::sim::RECORD_LEN]);
        assert_eq!(
            state.set_club(&selected),
            Err(CareerStateError::RecordLength(crate::sim::RECORD_LEN))
        );
    }
}
