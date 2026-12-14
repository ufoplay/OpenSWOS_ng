//! The career after a match (docs/PLAN.md M7 #5b; upstream src/career_status.c
//! `UpdateCareerAfterMatch`): the balance clamped and the club's status, the overdraft cleared
//! when recovered, the chairman's warnings, a selected team's player into the career contest
//! for each player an offer took from the club, the club's players leaving and coming.

use thiserror::Error;

use openswos_rng::Rng;

use super::chairman::{ChairmanError, ChairmanMessage, Others, warnings_after_match};
use super::contest::{PickError, pick_contest_player};
use super::finances::{clamp_balance, clear_overdraft_if_recovered};
use super::roster::{Roster, RosterError, SquadNews, WorldSquad, leaving_coming};
use super::state::CareerState;
use openswos_competition::place::Zones;
use openswos_competition::value::Prices;

/// What the chairman says after a match: his warning, his news of the squad.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AfterMatch {
    /// The warning (`UpdateCareerChairmanWarningsAfterMatch`'s).
    pub warning: Option<ChairmanMessage>,
    /// The news of the squad (`CheckPlayersLeavingComing`'s).
    pub news: Option<SquadNews>,
}

/// Why the career cannot be moved on after a match as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AfterMatchError {
    /// The chairman's warnings.
    #[error(transparent)]
    Chairman(#[from] ChairmanError),
    /// The career contest's pick.
    #[error(transparent)]
    Pick(#[from] PickError),
    /// The club's players leaving and coming.
    #[error(transparent)]
    Roster(#[from] RosterError),
}

/// The career after a match (`UpdateCareerAfterMatch`): the balance clamped
/// (`ClampNewBalanceAndUpdateClubStatus`), the overdraft cleared when recovered
/// (`ClearOverdraftStateIfRecovered`), the chairman's warnings (`others` and `tick` theirs,
/// [`warnings_after_match`]); while an offer has taken players from the club
/// (`_removedOfferPlayersFromSelectedTeamCount`), one fewer and a player into the career
/// contest ([`pick_contest_player`]); the club's players leaving and coming
/// ([`leaving_coming`]).
///
/// # Errors
///
/// An [`AfterMatchError`]; the state is left (the generators moved).
pub fn after_match<W: WorldSquad>(
    state: &mut CareerState,
    roster: &mut Roster<'_, W>,
    (others, tick): (Others, u16),
    (zones, prices): (Zones<'_>, &impl Fn(u16) -> Option<Prices>),
    rng: &mut Rng,
) -> Result<AfterMatch, AfterMatchError> {
    let mut next = state.clone();
    clamp_balance(&mut next.scalars);
    clear_overdraft_if_recovered(&mut next.scalars);
    let warning = warnings_after_match(&mut next, (others, tick), rng, zones, prices)?;
    let taken = &mut next.scalars.removed_offer_players_from_selected_team_count;
    if *taken != 0 {
        *taken -= 1;
        pick_contest_player(
            &mut next,
            (roster.params, roster.numbering),
            roster.world,
            rng,
        )?;
    }
    let news = leaving_coming(&mut next, roster, rng)?;
    *state = next;
    Ok(AfterMatch { warning, news })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chairman::Others;
    use crate::params::CareerParams;
    use crate::roster::NoWorldSquad;
    use crate::roster::tests::{career, fixed, numbering};
    use openswos_competition::league::split::SplitState;
    use openswos_competition::league_phase::PhaseContests;

    /// The career after a match for a national team's manager: no warning nor news, the
    /// balance clamped, a player into the contest for an offer's.
    #[test]
    fn a_national_team_s_manager_s_career_is_only_clamped_and_picked_for() {
        let mut state = career();
        state.scalars.is_national_selector = 1;
        state.scalars.new_balance = -1;
        state.scalars.removed_offer_players_from_selected_team_count = 1;
        // The contest picks from a team of the club's country the career holds.
        let mut other = state.teams.selected[0];
        other[1] = 3;
        state.teams.selected = vec![other].into();
        state.scalars.home_market_players = vec![0; 100];
        let params = CareerParams::default();
        let numbering = numbering(false);
        let mut world = NoWorldSquad;
        let mut roster = Roster {
            params: &params,
            numbering: &numbering,
            world: &mut world,
        };
        let mut split = SplitState::default();
        let zones = Zones {
            splits: &[],
            state: &mut split,
            phases: &PhaseContests::none(),
        };
        let outcome = after_match(
            &mut state,
            &mut roster,
            (Others::default(), 0),
            (zones, &|_| None),
            &mut fixed(1),
        );
        assert_eq!(outcome, Ok(AfterMatch::default()));
        assert_eq!(
            state.scalars.removed_offer_players_from_selected_team_count,
            0
        );
        assert_eq!(state.scalars.num_home_market_players, 1);
        assert_eq!(state.scalars.overdraft_streak, 1);
    }
}
