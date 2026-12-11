//! A season's update's world of World 1996-97 (no components of its own), or a world's own
//! components ([`Recording`]), recording the competitions' finishes it is told (upstream's `ModHooks_CompetitionFinished`), and what the
//! update leaves on both sides compared: the finishes told, the European cups' seed groups'
//! orders.

use openswos_common::TeamFileNumber;
use openswos_core::career::europe::EuropeanSeeds;
use openswos_core::career::european_entries::{Entrants, EntrantsError};
use openswos_core::career::season_end::{Finished, FinishedKind, SeasonEndComponents};
use openswos_core::career::state::CareerState;
use openswos_core::career::uefa_qualifying::{Filled, UefaQualifyingError};
use openswos_core::competition::league::PlayError;
use openswos_core::competition::league_playoffs::season_end::DecideError;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::table::TableTeams;
use openswos_core::sim::RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::play::FinishedCall;

/// The components of World 1996-97: none, but the finishes told recorded.
#[derive(Debug, Default)]
pub struct Recorded {
    /// The finishes told, in order.
    pub finished: Vec<Finished>,
}

impl SeasonEndComponents for Recorded {
    fn begin(&mut self, _: &mut openswos_core::career::state::CareerState) {}

    fn keep_table(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &RunningCompetition,
        _: &dyn TableTeams,
        _: u16,
    ) -> Result<(), PlayError> {
        Ok(())
    }

    fn competition_finished(&mut self, finished: Finished) {
        self.finished.push(finished);
    }

    fn restore_early_table(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &mut RunningCompetition,
        _: &dyn TableTeams,
        _: u16,
    ) -> Result<(), PlayError> {
        Ok(())
    }

    fn table_ended(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: TeamFileNumber,
    ) {
    }

    fn cup_ended(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: TeamFileNumber,
        _: (u16, u16),
    ) {
    }

    fn decide(
        &mut self,
        _: TeamFileNumber,
        _: (
            &mut openswos_core::career::state::CareerState,
            &mut openswos_core::career::european_entries::Entrants,
        ),
        _: &mut [u8],
        _: bool,
    ) -> Result<(), openswos_core::competition::league_playoffs::season_end::DecideError> {
        Ok(())
    }

    fn holders_ended(&mut self, _: &mut openswos_core::career::state::CareerState, _: [u16; 3]) {}

    fn uefa_keep_table(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &openswos_core::competition::running::RunningCompetition,
        _: bool,
    ) -> Result<(), openswos_core::career::european_entries::EntrantsError> {
        Ok(())
    }

    fn uefa_country(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &[[u8; RECORD_LEN]],
        _: [u16; 3],
    ) -> Result<(), UefaQualifyingError> {
        Ok(())
    }

    fn uefa_fill(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: [u16; 3],
        _: Option<u16>,
    ) -> Result<Filled, UefaQualifyingError> {
        Ok(Filled::default())
    }

    fn uefa_post(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
    ) -> Vec<[u8; RECORD_LEN]> {
        Vec::new()
    }

    fn continental_country(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &[[u8; RECORD_LEN]],
    ) {
    }

    fn continental_season_end(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &openswos_core::career::european_entries::Entrants,
    ) {
    }

    fn cups_season_ended(&mut self, _: &mut openswos_core::career::state::CareerState) {}
}

/// A world's own components `components` of the season's end, the finishes told recorded in
/// `recorded` as well.
pub struct Recording<'a, C> {
    /// The world's components.
    pub components: &'a mut C,
    /// The finishes told.
    pub recorded: &'a mut Recorded,
}

impl<C: SeasonEndComponents> SeasonEndComponents for Recording<'_, C> {
    fn begin(&mut self, state: &mut CareerState) {
        self.components.begin(state);
    }

    fn keep_table(
        &mut self,
        state: &mut CareerState,
        competition: &RunningCompetition,
        teams: &dyn TableTeams,
        comp_id: u16,
    ) -> Result<(), PlayError> {
        self.components
            .keep_table(state, competition, teams, comp_id)
    }

    fn competition_finished(&mut self, finished: Finished) {
        self.recorded.competition_finished(finished);
        self.components.competition_finished(finished);
    }

    fn restore_early_table(
        &mut self,
        state: &mut CareerState,
        competition: &mut RunningCompetition,
        teams: &dyn TableTeams,
        comp_id: u16,
    ) -> Result<(), PlayError> {
        self.components
            .restore_early_table(state, competition, teams, comp_id)
    }

    fn table_ended(&mut self, state: &mut CareerState, country: TeamFileNumber) {
        self.components.table_ended(state, country);
    }

    fn cup_ended(&mut self, state: &mut CareerState, country: TeamFileNumber, final_: (u16, u16)) {
        self.components.cup_ended(state, country, final_);
    }

    fn decide(
        &mut self,
        country: TeamFileNumber,
        career: (&mut CareerState, &mut Entrants),
        eligible: &mut [u8],
        auto_advance: bool,
    ) -> Result<(), DecideError> {
        self.components
            .decide(country, career, eligible, auto_advance)
    }

    fn holders_ended(&mut self, state: &mut CareerState, holders: [u16; 3]) {
        self.components.holders_ended(state, holders);
    }

    fn uefa_keep_table(
        &mut self,
        state: &mut CareerState,
        competition: &RunningCompetition,
        auto_advance: bool,
    ) -> Result<(), EntrantsError> {
        self.components
            .uefa_keep_table(state, competition, auto_advance)
    }

    fn uefa_country(
        &mut self,
        state: &mut CareerState,
        records: &[[u8; RECORD_LEN]],
        holders: [u16; 3],
    ) -> Result<(), UefaQualifyingError> {
        self.components.uefa_country(state, records, holders)
    }

    fn uefa_fill(
        &mut self,
        state: &mut CareerState,
        holders: [u16; 3],
        club: Option<u16>,
    ) -> Result<Filled, UefaQualifyingError> {
        self.components.uefa_fill(state, holders, club)
    }

    fn uefa_post(&mut self, state: &mut CareerState) -> Vec<[u8; RECORD_LEN]> {
        self.components.uefa_post(state)
    }

    fn continental_country(&mut self, state: &mut CareerState, records: &[[u8; RECORD_LEN]]) {
        self.components.continental_country(state, records);
    }

    fn continental_season_end(&mut self, state: &mut CareerState, entrants: &Entrants) {
        self.components.continental_season_end(state, entrants);
    }

    fn cups_season_ended(&mut self, state: &mut CareerState) {
        self.components.cups_season_ended(state);
    }
}

/// A finish's kind as upstream tells it (`MODCOMP_*`).
fn kind_code(kind: FinishedKind) -> u8 {
    match kind {
        FinishedKind::League => 0,
        FinishedKind::SecondCup => 2,
        FinishedKind::ThirdCup => 3,
        FinishedKind::Continental => 4,
    }
}

/// Case `id`'s finishes told on ours (`recorded`) and upstream's (`finished`) alike: each
/// competition's id, kind, division and winner, in order.
pub fn assert_finishes(id: &str, recorded: &Recorded, finished: &[FinishedCall]) {
    let ours: Vec<(u8, u8, u8, u16)> = recorded
        .finished
        .iter()
        .map(|finished| {
            (
                finished.comp_id,
                kind_code(finished.kind),
                finished.division,
                finished.winner,
            )
        })
        .collect();
    let theirs: Vec<(u8, u8, u8, u16)> = finished
        .iter()
        .map(|&(_, comp_id, kind, division, winner)| (comp_id, kind, division, winner))
        .collect();
    assert_eq!(ours, theirs, "{id}: the finishes told");
}

/// Case `id`'s European cups' seed groups' orders on ours (`seeds`) and upstream's alike.
pub fn assert_seeds(oracle: &mut Oracle, id: &str, seeds: &EuropeanSeeds) {
    let theirs: [Vec<Vec<u8>>; 3] = oracle
        .european_seeds()
        .map(|groups| groups.into_iter().map(|(countries, _)| countries).collect());
    let ours: [Vec<Vec<u8>>; 3] = seeds
        .cups
        .clone()
        .map(|groups| groups.into_iter().map(|group| group.countries).collect());
    assert_eq!(ours, theirs, "{id}: the seed groups' orders");
}
