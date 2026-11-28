//! A competition advanced from its record (docs/PLAN.md M7 #8g2; upstream src/career_status.c
//! `Career_AutoAdvanceCupCompetitionFromRecord`, `Career_AutoAdvanceLeagueCompetitionFromRecord`,
//! `Career_AutoAdvanceInternationalCompetitionFixtures`; src/match_sim.c `InitTeams`): first its
//! teams readied for its matches (`init_teams`).

use super::state::{CareerState, CareerStateError};
use crate::sim::MatchTeam;

/// A team's players' values to compute again (`TEAM_VALUES_DIRTY`).
const VALUES_DIRTY: u8 = 1;

/// The players a selected team's readying clears (`teamInit(…, 15)`: its 16), the career
/// club's (`teamInit(&_careerTeam, 31)`: its 32).
const SELECTED_PLAYERS: usize = 16;

/// See [`SELECTED_PLAYERS`].
const CLUB_PLAYERS: usize = 32;

/// A team's match flags' bit its readying clears (`andWith0xFE &= 0xFE`).
const MATCH_FLAG: u8 = 0x01;

/// A player's position-and-face bits its readying clears: on loan (`PF_LOAN`), bit 2.
const ON_LOAN: u8 = 0x02;

/// See [`ON_LOAN`].
const BIT_2: u8 = 0x04;

/// A player's goals' columns (`goalStats[4]`).
const GOAL_COLUMNS: usize = 4;

/// None (`_selTeamNumber`'s 0xFFFF).
const NONE: u16 = u16::MAX;

/// `team` readied for a competition's matches (`teamInit`): its values to compute again, its
/// own goals none, its match flag cleared; each of its first `players`' cards and injuries none,
/// unless `kept` (the career club staying in its old club) his loan and his form none, his
/// position-and-face's bit 2 cleared, his goals none.
fn ready(team: &mut MatchTeam, players: usize, kept: bool) {
    team.set_values_dirty(VALUES_DIRTY);
    team.set_own_goals(0);
    team.set_match_flags(team.match_flags() & !MATCH_FLAG);
    for slot in 0..players {
        team.set_cards_injuries(slot, 0);
        if !kept {
            team.set_position_and_face(slot, team.position_and_face(slot) & !ON_LOAN);
            team.set_form(slot, 0);
        }
        team.set_position_and_face(slot, team.position_and_face(slot) & !BIT_2);
        for column in 0..GOAL_COLUMNS {
            team.set_goals(slot, column, 0);
        }
    }
}

/// The competition's teams readied (`InitTeams`): each selected team counted ([`ready`]), the
/// career club too (all its 32, its loans and forms kept while it stays in its old club) when
/// the career is not `loaded` and there is one.
///
/// # Errors
///
/// [`CareerStateError`] when the club's record does not make its team; the selected teams are
/// readied by then.
pub fn init_teams(state: &mut CareerState, loaded: bool) -> Result<(), CareerStateError> {
    let counted = usize::from(state.scalars.num_selected_teams_inner);
    for record in state.teams.selected.iter_mut().take(counted) {
        let mut team = MatchTeam::selected(record);
        ready(&mut team, SELECTED_PLAYERS, false);
        record.copy_from_slice(team.image());
    }
    if !loaded && state.scalars.sel_team_number != NONE {
        let mut club = state.club_team()?;
        ready(
            &mut club,
            CLUB_PLAYERS,
            state.scalars.staying_in_old_club != 0,
        );
        state.set_club(&club)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::career;
    use crate::sim::RECORD_LEN;

    /// A record all of `byte`.
    fn record(byte: u8) -> [u8; RECORD_LEN] {
        [byte; RECORD_LEN]
    }

    #[test]
    fn a_selected_team_s_players_are_readied() {
        let mut state = career();
        state.teams.selected = vec![record(0xFF), record(0xFF)];
        state.scalars.num_selected_teams_inner = 1;
        init_teams(&mut state, true).expect("readied");
        let team = MatchTeam::selected(&state.teams.selected[0]);
        assert_eq!(team.values_dirty(), VALUES_DIRTY);
        assert_eq!(team.own_goals(), 0);
        assert_eq!(team.match_flags(), 0xFE);
        assert_eq!(team.cards_injuries(0), 0);
        assert_eq!(team.form(15), 0);
        assert_eq!(team.position_and_face(15), !ON_LOAN & !BIT_2);
        assert_eq!(team.goals(15, 3), 0);
        // Past those counted: left.
        assert_eq!(state.teams.selected[1], record(0xFF));
    }

    #[test]
    fn the_club_s_players_are_readied_unless_loaded() {
        let mut state = career();
        state.teams.selected.clear();
        state.scalars.num_selected_teams_inner = 0;
        let mut club = state.club_team().expect("the club");
        for slot in 0..CLUB_PLAYERS {
            club.set_cards_injuries(slot, 1);
            club.set_form(slot, 1);
            club.set_position_and_face(slot, ON_LOAN | BIT_2);
        }
        state.set_club(&club).expect("set");
        let before = state.clone();
        init_teams(&mut state, true).expect("loaded");
        assert_eq!(state, before, "a loaded career's club left");
        state.scalars.staying_in_old_club = 1;
        init_teams(&mut state, false).expect("readied");
        let kept = state.club_team().expect("the club");
        assert_eq!(kept.cards_injuries(31), 0);
        assert_eq!(kept.form(31), 1, "its form kept while it stays");
        assert_eq!(kept.position_and_face(31), ON_LOAN);
        state.scalars.staying_in_old_club = 0;
        init_teams(&mut state, false).expect("readied");
        let cleared = state.club_team().expect("the club");
        assert_eq!((cleared.form(31), cleared.position_and_face(31)), (0, 0));
    }
}
