//! The teams' budget ranks at a season's start (docs/PLAN.md M7 #9b1; upstream
//! src/diy_competition.c `InitializeNewSeason_BuildTeamBudgetRankTable`): each team of the
//! league's slot's competition ranked by the teams dearer than it, by its index.

use super::{SeasonMoneyError, slot};
use crate::state::CareerState;
use openswos_competition::league::split::Split;
use openswos_competition::place::{PlaceError, Searched, dearer_teams};
use openswos_competition::value::Prices;
use openswos_competitions_json_resource::CompetitionType;

/// The offset of a tournament's index table in its slot (the raw bytes `0x5A` on, where its
/// draw parks its shuffle's indices), up to its teams' (`0x9A`).
const TOURNAMENT_INDICES: usize = 0x5A;

/// See [`TOURNAMENT_INDICES`].
const TOURNAMENT_TEAMS: usize = 0x9A;

/// The entries of a competition's index tables (`shuffleAndPad[64]`, `teamGridPairings[64]`).
const INDICES: usize = 64;

/// The teams' budget ranks (`InitializeNewSeason_BuildTeamBudgetRankTable`): for each of the
/// league's slot's competition's teams, its index by its type's index table (a league's shuffle,
/// a cup's grid pairings, a tournament's parked indices; a signed byte), its team the index's of
/// its type's teams; its rank the teams dearer than it ([`dearer_teams`]: in zones, its zone's),
/// at its index of the table. `prices` gives each team's.
///
/// # Errors
///
/// [`SeasonMoneyError::Ranks`] for a competition of teams past its index table, an index below
/// zero or past the rank table (upstream reads or writes past them); as the slot's and the
/// search's. The state is left.
pub fn budget_ranks(
    state: &mut CareerState,
    splits: &[Split],
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<(), SeasonMoneyError> {
    let primary = slot(&state.scalars.primary_competition_context)?;
    let tournament = primary.tournament();
    let competition = primary.competition();
    let kind = tournament.kind();
    let teams = tournament.num_teams().cast_unsigned();
    if usize::from(teams) > INDICES {
        return Err(SeasonMoneyError::Ranks(teams));
    }
    let mut table = state.scalars.team_budget_rank_table.clone();
    for place in 0..usize::from(teams) {
        let byte = match kind {
            Some(CompetitionType::League) => competition.shuffle_and_pad(place),
            Some(CompetitionType::Cup) => competition.grid_pairing(place),
            Some(CompetitionType::Tournament) | None => primary.image()[TOURNAMENT_INDICES + place],
        };
        let index = byte.cast_signed();
        let at = usize::try_from(index).map_err(|_| SeasonMoneyError::Ranks(u16::from(byte)))?;
        let team = match kind {
            Some(CompetitionType::League) => competition.league_team(at),
            Some(CompetitionType::Cup) => competition
                .cup_team_signed(i16::from(index))
                .ok_or(PlaceError::PastImage)?,
            Some(CompetitionType::Tournament) | None => {
                let offset = TOURNAMENT_TEAMS + 2 * at;
                [primary.image()[offset], primary.image()[offset + 1]]
            }
        };
        let rank = dearer_teams(
            Searched::Slot(&primary),
            u16::from_be_bytes(team),
            Some(splits),
            prices,
        )?;
        let entry = table
            .get_mut(at)
            .ok_or(SeasonMoneyError::Ranks(u16::from(byte)))?;
        *entry = rank.to_le_bytes()[0];
    }
    state.scalars.team_budget_rank_table = table;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::career;
    use openswos_competition::running::RunningCompetition;
    use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
    use openswos_competition::tournament::TournamentState;

    /// The rank table's bytes.
    const TABLE: usize = 128;

    /// A league of `teams` (each `0x0A00 + its place`), its shuffle `shuffle`, in the career's
    /// league slot.
    fn league(teams: &[u8], shuffle: &[u8]) -> CareerState {
        let mut state = career();
        let mut competition = RunningCompetition::default();
        competition.set_kind(CompetitionType::League);
        competition.set_num_teams(i16::try_from(teams.len()).expect("few"));
        for (place, &ordinal) in teams.iter().enumerate() {
            competition.set_league_team(place, [0x0A, ordinal]);
        }
        for (place, &index) in shuffle.iter().enumerate() {
            competition.set_shuffle_and_pad(place, index);
        }
        let mut buffer = SlotBuffer::from_image(&[0; SLOT_LEN]);
        buffer.store(&competition, &TournamentState::default());
        state.scalars.primary_competition_context = buffer.image().to_vec();
        state.scalars.team_budget_rank_table = vec![0xEE; TABLE];
        state
    }

    /// Each team's prices: its ordinal's.
    fn prices(number: u16) -> Option<Prices> {
        Some([number.to_be_bytes()[1]; 16])
    }

    #[test]
    fn each_team_is_ranked_by_the_dearer_teams_at_its_index() {
        let mut state = league(&[3, 1, 2], &[2, 0, 1]);
        budget_ranks(&mut state, &[], &prices).expect("ranked");
        let table = &state.scalars.team_budget_rank_table;
        assert_eq!(
            &table[..3],
            &[0, 2, 1],
            "by index: the dearest none above it"
        );
        assert_eq!(table[3], 0xEE, "the rest kept");
    }

    #[test]
    fn an_index_below_zero_or_too_many_teams_is_refused() {
        let mut state = league(&[1, 2], &[0, 0x80]);
        let before = state.clone();
        assert_eq!(
            budget_ranks(&mut state, &[], &prices),
            Err(SeasonMoneyError::Ranks(0x80))
        );
        assert_eq!(state, before, "left");
        let mut state = league(&[1; 65], &[]);
        assert_eq!(
            budget_ranks(&mut state, &[], &prices),
            Err(SeasonMoneyError::Ranks(65))
        );
    }
}
