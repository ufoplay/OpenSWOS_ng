//! A world of no squad components (`NoWorldSquad`'s answers) told of the club's records
//! leaving, as upstream's stub of `SquadExtras_OwnLeaving` records them.

use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::{ExtraPlayer, NoWorldSquad, WorldSquad};
use openswos_core::career::squads::{BTeamError, ReturnContext};
use openswos_core::career::state::CareerState;
use openswos_core::career::team_file::{TeamFiles, TeamReader};
use openswos_core::career::transfer::TransferError;
use openswos_core::career::wages::WageFacts;
use openswos_core::sim::PLAYER_LEN;
use openswos_rng::Rng;

/// The world told of the records leaving (each record's slot, in order), its other answers
/// none's.
#[derive(Debug, Default)]
pub struct Told(pub Vec<u16>);

impl WorldSquad for Told {
    fn own_leaving(&mut self, _: &mut CareerState, slot: usize) {
        self.0.push(u16::try_from(slot).expect("a record"));
    }

    fn wage_facts(&mut self, state: &CareerState, slot: usize) -> WageFacts {
        NoWorldSquad.wage_facts(state, slot)
    }

    fn market_pick(&mut self, state: &CareerState, team: u16, pick: u16, rng: &mut Rng) -> u16 {
        NoWorldSquad.market_pick(state, team, pick, rng)
    }

    fn extra_player(&mut self, state: &CareerState, team: u16, pick: u16) -> Option<ExtraPlayer> {
        NoWorldSquad.extra_player(state, team, pick)
    }

    fn extra_record(&mut self, _: &CareerState, _: u16, _: u16) -> Option<&mut [u8; PLAYER_LEN]> {
        None
    }

    fn called_up(&self, state: &CareerState, slot: usize) -> bool {
        NoWorldSquad.called_up(state, slot)
    }

    fn extra_left(&mut self, state: &mut CareerState, team: u16, index: u16, name: &[u8]) {
        NoWorldSquad.extra_left(state, team, index, name);
    }

    fn after_sale<F: TeamFiles>(
        &mut self,
        state: &mut CareerState,
        market: (&TeamReader<'_, F>, &CareerParams),
        player: (u16, u16),
    ) -> Result<(), TransferError> {
        NoWorldSquad.after_sale(state, market, player)
    }

    fn take_added(&mut self, state: &mut CareerState) -> bool {
        NoWorldSquad.take_added(state)
    }

    fn club_loaded(&mut self, state: &mut CareerState) {
        NoWorldSquad.club_loaded(state);
    }

    fn job_change(&mut self, state: &mut CareerState) {
        NoWorldSquad.job_change(state);
    }

    fn career_started(&mut self, state: &mut CareerState) {
        NoWorldSquad.career_started(state);
    }

    fn season_ended(
        &mut self,
        state: &mut CareerState,
        context: ReturnContext<'_>,
        rng: &mut Rng,
    ) -> Result<(), BTeamError> {
        NoWorldSquad.season_ended(state, context, rng)
    }
}
