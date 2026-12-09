//! The career club's players' form after a match (docs/PLAN.md M7 #4b; upstream
//! src/career_status.c `Career_UpdateSinglePlayerPostMatchStats`,
//! `Career_ApplyPostMatchPlayerStatModsIfCareerTeam`): an in-form player's form up two (at most
//! 100), a trialist kept on as a reserve, a reserve now and then back to his form; each of the
//! line-up's first eleven, or now and then the player who stood in for him.

use thiserror::Error;

use openswos_rng::Rng;

use super::params::CareerParams;
use super::state::{CareerState, CareerStateError};
use super::wages::{WageError, WageFacts, update_wage};
use crate::sim::CAREER_LINE_UP;

/// A trialist's form byte (`PLAYER_FORM_TRIALIST`).
const TRIALIST: u8 = 0x9B;

/// A reserve's form byte (`PLAYER_FORM_RESERVE`).
const RESERVE: u8 = 0x9A;

/// A player's position-and-face bit of being in form (`PF_INFORM`).
const IN_FORM: u8 = 0x01;

/// An in-form player's form's rise a match.
const RISE: u8 = 2;

/// The most a form is (`PLAYER_FORM_MAX`).
const MOST_FORM: i8 = 100;

/// The chance in 256 (`Rand()`) a reserve gets back to his form (`< 0x33`: a fifth).
const BACK_TO_FORM: u16 = 0x33;

/// The chance in 256 a stand-in's form is the one changed (`< 0x20`: an eighth).
const STAND_IN: u16 = 0x20;

/// The line-up's places a match's form changes (its first eleven).
const ELEVEN: usize = 11;

/// Why the form cannot change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FormError {
    /// A player's record past the club's (upstream writes past them).
    #[error("the club's record {0} is past its records")]
    Record(usize),
    /// A stand-in's table past its entries (upstream reads past it).
    #[error("the stand-ins hold no entry {0}")]
    StandIn(usize),
    /// The player's wage cannot be reckoned again.
    #[error(transparent)]
    Wage(#[from] WageError),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// The form of the club's player of record `slot` after a match
/// (`Career_UpdateSinglePlayerPostMatchStats`): nothing for a national team's manager's; an
/// in-form player's up two (no longer in form past 127, at most 100); a trialist's a reserve's,
/// his wage again; a reserve's back to his form, in form, a fifth of the time (the first
/// generator), his wage again. `facts` are the world's of the player's wage.
///
/// # Errors
///
/// A [`FormError`]; the state is left.
pub fn update_after_match(
    state: &mut CareerState,
    (params, facts): (&CareerParams, WageFacts),
    slot: usize,
    rng: &mut Rng,
) -> Result<(), FormError> {
    if state.scalars.is_national_selector != 0 {
        return Ok(());
    }
    if slot >= CAREER_LINE_UP {
        return Err(FormError::Record(slot));
    }
    let mut next = state.clone();
    let mut club = next.club_team()?;
    let face = club.position_and_face(slot);
    let form = club.form(slot).cast_unsigned();
    if face & IN_FORM == 0 {
        let wage = match form {
            TRIALIST => {
                club.set_form(slot, RESERVE.cast_signed());
                true
            }
            RESERVE => {
                if rng.rand() >= BACK_TO_FORM {
                    false
                } else {
                    let modifier = next
                        .scalars
                        .player_form_modifiers
                        .get(slot)
                        .copied()
                        .ok_or(FormError::Record(slot))?;
                    club.set_form(slot, modifier.cast_signed());
                    club.set_position_and_face(slot, face | IN_FORM);
                    true
                }
            }
            _ => false,
        };
        next.set_club(&club)?;
        if wage {
            update_wage(&mut next, params, slot, facts)?;
        }
    } else {
        let risen = form.wrapping_add(RISE).cast_signed();
        if risen < 0 {
            club.set_position_and_face(slot, face & !IN_FORM);
        }
        club.set_form(slot, risen.min(MOST_FORM));
        next.set_club(&club)?;
    }
    *state = next;
    Ok(())
}

/// The club's players' form after a match (`Career_ApplyPostMatchPlayerStatModsIfCareerTeam`):
/// the club's (upstream's caller passes each team, and it does nothing for another), nothing for
/// a national team's manager's; each of the line-up's first eleven (from the eleventh), the
/// player of its record, or, an eighth of the time (the first generator), the one `stand_ins`
/// names for that record when it names one (the simulation's remap).
///
/// # Errors
///
/// A [`FormError`]; the state is left (the generator may have moved).
pub fn apply_after_match(
    state: &mut CareerState,
    (params, facts): (&CareerParams, &impl Fn(usize) -> WageFacts),
    stand_ins: &[u8],
    rng: &mut Rng,
) -> Result<(), FormError> {
    if state.scalars.is_national_selector != 0 {
        return Ok(());
    }
    let mut next = state.clone();
    for place in (0..ELEVEN).rev() {
        let record = next.scalars.current_match_players[place];
        let stand_in = *stand_ins
            .get(usize::from(record))
            .ok_or(FormError::StandIn(usize::from(record)))?;
        let slot = if stand_in.cast_signed() >= 0 && rng.rand() < STAND_IN {
            stand_in
        } else {
            record
        };
        let slot = usize::from(slot);
        update_after_match(&mut next, (params, facts(slot)), slot, rng)?;
    }
    *state = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::state::{Contests, Markets, SeasonTotals, Teams};
    use crate::sim::{CAREER_RECORD_LEN, PLAYER_LEN, RECORD_LEN};
    use openswos_career_save_resource::CareerScalars;

    /// A player record's offsets: his position and face, his form.
    const FACE: usize = 26;

    /// See [`FACE`].
    const FORM: usize = 37;

    /// The first record's offset.
    const FIRST: usize = RECORD_LEN - PLAYER_LEN * 16;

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
            seasons: Vec::new(),
            world: Default::default(),
        }
    }

    fn set(state: &mut CareerState, slot: usize, (face, form): (u8, u8)) {
        state.club[FIRST + slot * PLAYER_LEN + FACE] = face;
        state.club[FIRST + slot * PLAYER_LEN + FORM] = form;
    }

    fn form_of(state: &CareerState, slot: usize) -> (u8, u8) {
        let at = FIRST + slot * PLAYER_LEN;
        (state.club[at + FACE], state.club[at + FORM])
    }

    fn update(state: &mut CareerState, slot: usize, rng: &mut Rng) -> Result<(), FormError> {
        let params = CareerParams::default();
        update_after_match(state, (&params, WageFacts::default()), slot, rng)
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
    fn a_national_manager_s_squad_is_left_and_a_stand_in_past_the_table_refused() {
        let mut state = state();
        state.scalars.is_national_selector = 1;
        set(&mut state, 0, (IN_FORM, 10));
        let before = state.clone();
        let mut rng = Rng::default();
        update(&mut state, 0, &mut rng).expect("left");
        assert_eq!(state, before);
        let mut state = self::state();
        let params = CareerParams::default();
        let facts = |_| WageFacts::default();
        assert_eq!(
            apply_after_match(&mut state, (&params, &facts), &[0; 4], &mut rng),
            Err(FormError::StandIn(10))
        );
        assert_eq!(update(&mut state, 32, &mut rng), Err(FormError::Record(32)));
    }
}
