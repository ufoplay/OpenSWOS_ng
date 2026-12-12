//! The career club's players' form after a match, in the career (docs/PLAN.md M7 #4b; upstream
//! src/career_status.c `Career_UpdateSinglePlayerPostMatchStats`,
//! `Career_ApplyPostMatchPlayerStatModsIfCareerTeam`): the rule is the simulation's
//! ([`form_after_match`], [`line_up_form`](openswos_sim::line_up_form)); here the club its match
//! left is put back into the career, the wage of a trialist kept on or of a reserve back to his
//! form reckoned again.

use thiserror::Error;

use openswos_rng::Rng;
use openswos_team_resource::{Form, PlayerFlags};

use super::state::{CareerState, CareerStateError};
use super::wages::{ClubWages, WageError};
use openswos_sim::{CAREER_LINE_UP, MatchTeam, SimError, form_after_match};

/// Why the form cannot change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FormError {
    /// The rule's: a player's record past the club's (upstream writes past them).
    #[error(transparent)]
    Form(#[from] SimError),
    /// The player's wage cannot be reckoned again.
    #[error(transparent)]
    Wage(#[from] WageError),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// The career's club set to `club`, as its match left it, the wage of each player the match took
/// out of a trialist's or a reserve's form as it was reckoned again by `wages`
/// (`Career_UpdatePlayerWeeklyWageCache`, which upstream calls as it changes the form: a match
/// changes a player's once, the line-up an order of the records and a stand-in one of its
/// bench's).
///
/// # Errors
///
/// A [`FormError`]; the state is left part changed.
pub fn club_after_match(
    state: &mut CareerState,
    club: &MatchTeam,
    wages: &dyn ClubWages,
) -> Result<(), FormError> {
    let before = state.club_team()?;
    state.set_club(club)?;
    let looks = |club: &MatchTeam, slot: usize| {
        (
            club.position_and_face(slot) & PlayerFlags::IN_FORM.bits(),
            Form::from(club.form(slot)),
        )
    };
    for slot in 0..CAREER_LINE_UP {
        let held = looks(&before, slot);
        let on_trial = matches!(held, (0, Form::Trialist | Form::Reserve));
        if on_trial && looks(club, slot) != held {
            wages.reckon(state, slot)?;
        }
    }
    Ok(())
}

/// The form of the club's player of record `slot` after a match
/// (`Career_UpdateSinglePlayerPostMatchStats`, [`form_after_match`]): nothing for a national
/// team's manager's; his wage reckoned again by `wages` when it changes ([`club_after_match`]).
///
/// # Errors
///
/// A [`FormError`]; the state is left.
pub fn update_after_match(
    state: &mut CareerState,
    wages: &dyn ClubWages,
    slot: usize,
    rng: &mut Rng,
) -> Result<(), FormError> {
    if state.scalars.is_national_selector != 0 {
        return Ok(());
    }
    let mut next = state.clone();
    let mut club = next.club_team()?;
    form_after_match(&mut club, slot, rng)?;
    club_after_match(&mut next, &club, wages)?;
    *state = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::CareerParams;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_sim::{CAREER_RECORD_LEN, PLAYER_LEN};
    use openswos_team_resource::layout::{player_at, team_at};

    /// A trialist's form byte.
    const TRIALIST: u8 = 0x9B;

    /// A reserve's form byte.
    const RESERVE: u8 = 0x9A;

    /// The in-form flag.
    const IN_FORM: u8 = 0x01;

    fn state() -> CareerState {
        let scalars = CareerScalars {
            sel_team_number: 0x0B01,
            current_match_players: (0..32).collect(),
            career_num_players: 16,
            player_form_modifiers: vec![12; 32],
            weekly_wage_by_player_index: vec![0; 32],
            wage_scaling_divisor: 1,
            ..CareerScalars::default()
        };
        CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        }
    }

    fn set(state: &mut CareerState, slot: usize, (face, form): (u8, u8)) {
        state.club[team_at::PLAYERS + slot * PLAYER_LEN + player_at::POSITION_AND_FACE] = face;
        state.club[team_at::PLAYERS + slot * PLAYER_LEN + player_at::FORM] = form;
    }

    fn form_of(state: &CareerState, slot: usize) -> (u8, u8) {
        let at = team_at::PLAYERS + slot * PLAYER_LEN;
        (
            state.club[at + player_at::POSITION_AND_FACE],
            state.club[at + player_at::FORM],
        )
    }

    fn update(state: &mut CareerState, slot: usize, rng: &mut Rng) -> Result<(), FormError> {
        update_after_match(state, &CareerParams::default(), slot, rng)
    }

    #[test]
    fn an_in_form_player_rises_to_100() {
        let mut state = state();
        let mut rng = Rng::default();
        set(&mut state, 0, (IN_FORM, 99));
        update(&mut state, 0, &mut rng).expect("risen");
        assert_eq!(form_of(&state, 0), (IN_FORM, 100));
        set(&mut state, 0, (IN_FORM, 126));
        update(&mut state, 0, &mut rng).expect("risen");
        assert_eq!(
            form_of(&state, 0),
            (0, 0x80),
            "past 127: out of form, not clamped"
        );
    }

    #[test]
    fn a_trialist_is_kept_on_as_a_reserve() {
        let mut state = state();
        let mut rng = Rng::default();
        set(&mut state, 3, (0, TRIALIST));
        update(&mut state, 3, &mut rng).expect("kept");
        assert_eq!(form_of(&state, 3), (0, RESERVE));
        assert!(state.scalars.weekly_player_wages > 0, "his wage reckoned");
    }

    #[test]
    fn a_reserve_gets_back_to_his_form_by_chance() {
        let mut back = 0;
        let mut rng = Rng::default();
        for _ in 0..256 {
            let mut state = state();
            set(&mut state, 2, (0, RESERVE));
            update(&mut state, 2, &mut rng).expect("judged");
            if form_of(&state, 2) == (IN_FORM, 12) {
                back += 1;
            }
        }
        assert!(back > 0 && back < 128, "a fifth or so: {back}");
    }

    #[test]
    fn a_national_manager_s_squad_is_left_and_a_record_past_the_club_s_refused() {
        let mut state = state();
        state.scalars.is_national_selector = 1;
        set(&mut state, 0, (IN_FORM, 10));
        let before = state.clone();
        let mut rng = Rng::default();
        update(&mut state, 0, &mut rng).expect("left");
        assert_eq!(state, before);
        let mut state = self::state();
        assert_eq!(
            update(&mut state, 32, &mut rng),
            Err(FormError::Form(SimError::RecordPastTeam(32)))
        );
    }

    #[test]
    fn a_match_s_club_is_put_back_its_changed_trials_wages_alone_reckoned() {
        let mut state = state();
        for (slot, looks) in [
            (0, (0, TRIALIST)),
            (1, (0, RESERVE)),
            (2, (0, RESERVE)),
            (3, (IN_FORM, 20)),
        ] {
            set(&mut state, slot, looks);
        }
        let mut club = state.club_team().expect("the club");
        club.set_form(0, RESERVE.cast_signed());
        club.set_position_and_face(1, IN_FORM);
        club.set_form(3, 22);
        // A form its match left: not a trial's end.
        club.set_goals(2, 0, 4);
        club_after_match(&mut state, &club, &CareerParams::default()).expect("put back");
        assert_eq!(state.club_team().expect("the club"), club);
        let wages = &state.scalars.weekly_wage_by_player_index;
        let reckoned: Vec<usize> = (0..CAREER_LINE_UP)
            .filter(|&slot| wages[slot] != 0)
            .collect();
        assert_eq!(reckoned, [0, 1]);
    }
}
