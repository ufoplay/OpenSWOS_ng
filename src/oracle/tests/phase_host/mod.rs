//! A world around a league phase for the tests of competitions that play none: no
//! coefficients, prizes or records, each team file its own country, the first season (none of
//! it is asked of a competition that plays no league phase).

use openswos_core::competition::league_phase::{CLUBS, Cards, CareerResult, PhaseHost};
use openswos_core::competition::states::ContestHost;
use openswos_core::competition::table::Score;

/// The quiet world around a league phase.
#[derive(Debug, Default)]
pub struct Quiet;

impl PhaseHost for Quiet {
    fn file_country(&self, file: u8) -> u8 {
        file
    }

    fn season(&self) -> u8 {
        0
    }

    fn pot_key(&mut self, _competition: u8, _team: u16, value: u32) -> u32 {
        value
    }

    fn stage_started(&mut self, _competition: u8, _teams: &[u16; CLUBS]) {}

    fn played_cards(&mut self, _home: u16, _away: u16) -> Option<[Cards; 2]> {
        None
    }

    fn result(&mut self, _competition: u8, _home: u16, _away: u16, _score: Score) {}

    fn prized_club(&self) -> Option<u16> {
        None
    }

    fn career_result(&mut self, _result: CareerResult<'_>) {}

    fn phase_ended(&mut self, _competition: u8, _order: &[u16; CLUBS], _points: &[u16; CLUBS]) {}

    fn knockout_drawn(&mut self, _competition: u8, _stage: i16, _teams: &[u16]) {}

    fn state_contest(&mut self) -> Option<ContestHost<'_>> {
        None
    }
}
