//! The career's state (docs/PLAN.md M7 #1): what upstream's career globals hold, as the save's
//! schema types it (D4, §3): the save's scalar table (`career_save::CareerScalars`, upstream
//! `s_career_scalars`) and the career club's record with its reserves (`_careerTeam`), fielding
//! its match line-up (the scalars' `_currentMatchPlayers`, `_careerNumPlayers`); its markets and
//! offers, upstream's records (the save's sections); and the season's totals upstream keeps
//! outside the save.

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
    /// The season's totals, not saved.
    pub season: SeasonTotals,
    /// The markets and the offers.
    pub markets: Markets,
}

/// The bytes of a foreign market player's record (`sizeof(MarketPlayer)`: his team's number,
/// his place in it, a pad byte, his player record).
pub const MARKET_PLAYER_LEN: usize = 42;

/// The foreign market's records in the original game (`CAREER_ORIG_FOREIGN_POOL`).
pub const ORIGINAL_FOREIGN_POOL: usize = 432;

/// The bytes of a transfer offer's record (`TransferOfferEntry`).
pub const TRANSFER_OFFER_LEN: usize = 14;

/// The transfer offers the table holds (`_transferOfferTable[70]`).
pub const TRANSFER_OFFERS: usize = 5;

/// The bytes of a job offer's record (`sizeof(JobOffer)`, `JOB_OFFER_BYTES`).
pub const JOB_OFFER_LEN: usize = 26;

/// The job offers each queue holds in the original game (`CAREER_ORIG_JOB_OFFERS`).
pub const ORIGINAL_JOB_OFFERS: usize = 5;

/// The career's markets and offers, upstream's records as the save writes them: the foreign
/// market's pool (`_careerForeignMarketPlayers`, as many records as the save's, the original's
/// 432 at least), the clubs' offers for the club's players (`_transferOfferTable`), the job
/// offers not yet shown and those shown (`_newJobOffers`, `_jobOffers`, the original's 5 at
/// least).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Markets {
    /// The foreign market's pool.
    pub foreign_pool: Vec<[u8; MARKET_PLAYER_LEN]>,
    /// The transfer offers.
    pub transfer_offers: [[u8; TRANSFER_OFFER_LEN]; TRANSFER_OFFERS],
    /// The job offers not yet shown.
    pub new_job_offers: Vec<[u8; JOB_OFFER_LEN]>,
    /// The job offers.
    pub job_offers: Vec<[u8; JOB_OFFER_LEN]>,
}

impl Default for Markets {
    /// The original's sizes, every record cleared.
    fn default() -> Self {
        Self {
            foreign_pool: vec![[0; MARKET_PLAYER_LEN]; ORIGINAL_FOREIGN_POOL],
            transfer_offers: [[0; TRANSFER_OFFER_LEN]; TRANSFER_OFFERS],
            new_job_offers: vec![[0; JOB_OFFER_LEN]; ORIGINAL_JOB_OFFERS],
            job_offers: vec![[0; JOB_OFFER_LEN]; ORIGINAL_JOB_OFFERS],
        }
    }
}

/// The season's running totals upstream keeps outside the save (src/swos_amiga_data_imports.c),
/// zeroed at the season's start (`InitializeCareerSeasonFinancials`).
///
/// Faithful to the original: the save leaves them, so a career loaded in a new process starts
/// them at zero, its weeks deducted (which the job offers and the season's review read) with
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeasonTotals {
    /// The weeks whose wages and running costs were deducted (`_seasonWeeksDeducted`).
    pub weeks_deducted: u16,
    /// The running costs deducted (`_seasonRunningCostsAccum`; written, never read).
    pub running_costs: i32,
    /// The running costs deducted, a second total (`_seasonRunningCostsAccum2`; written, never
    /// read).
    pub running_costs_again: i32,
    /// The wages deducted (`_seasonWagesAccum`; written, never read).
    pub wages: i32,
    /// The gate receipts credited (`_seasonGateReceiptsAccum`; written, never read).
    pub gate_receipts: i32,
    /// The gate receipts credited, a second total (`_seasonGateReceiptsAccum2`; written, never
    /// read).
    pub gate_receipts_again: i32,
    /// The matches whose gates were counted (`_seasonMatchReceiptsCount`; written, never read).
    pub match_receipts: u16,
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
        CareerState {
            scalars,
            club,
            season: SeasonTotals::default(),
            markets: Markets::default(),
        }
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
