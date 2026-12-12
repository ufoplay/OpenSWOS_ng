//! The career club's players' form after a match (docs/PLAN.md M7 #4b; upstream
//! src/career_status.c `Career_UpdateSinglePlayerPostMatchStats`,
//! `Career_ApplyPostMatchPlayerStatModsIfCareerTeam`): an in-form player's form up two (at most
//! 100), a trialist kept on as a reserve, a reserve now and then back to his form; each of the
//! line-up's first eleven, or now and then the player who stood in for him. The wages the two
//! last change are the career's ([`openswos_career::form`]).

use openswos_rng::Rng;
use openswos_team_resource::{Form, PlayerFlags};

use super::tables::ELEVEN;
use super::team::{CAREER_LINE_UP, MatchTeam};
use super::value::SimError;

/// An in-form player's form's rise a match.
const RISE: i8 = 2;

/// The most a form is (`PLAYER_FORM_MAX`).
const MOST_FORM: i8 = 100;

/// The chance in 256 (`Rand()`) a reserve gets back to his form (`< 0x33`: a fifth).
const BACK_TO_FORM: u16 = 0x33;

/// The chance in 256 a stand-in's form is the one changed (`< 0x20`: an eighth).
const STAND_IN: u16 = 0x20;

/// The form of the career club `club`'s player of record `slot` after a match
/// (`Career_UpdateSinglePlayerPostMatchStats` of a club's manager's): an in-form player's up two
/// (no longer in form past 127, at most 100); a trialist's a reserve's; a reserve's back to his
/// form, in form, a fifth of the time (the first generator).
///
/// # Errors
///
/// [`SimError::NotCareerClub`] for another team, [`SimError::RecordPastTeam`] past the club's
/// records (upstream writes past them); the club is left.
pub fn form_after_match(club: &mut MatchTeam, slot: usize, rng: &mut Rng) -> Result<(), SimError> {
    let modifiers = club
        .career_line_up()
        .ok_or(SimError::NotCareerClub)?
        .form_modifiers;
    let modifier = *modifiers.get(slot).ok_or(SimError::RecordPastTeam(slot))?;
    let face = club.position_and_face(slot);
    let in_form = PlayerFlags::IN_FORM.bits();
    let form = club.form(slot);
    if face & in_form != 0 {
        let risen = form.wrapping_add(RISE);
        if risen < 0 {
            club.set_position_and_face(slot, face & !in_form);
        }
        club.set_form(slot, risen.min(MOST_FORM));
        return Ok(());
    }
    match Form::from(form) {
        Form::Trialist => club.set_form(slot, Form::Reserve.into()),
        Form::Reserve => {
            if rng.rand() < BACK_TO_FORM {
                club.set_form(slot, modifier.cast_signed());
                club.set_position_and_face(slot, face | in_form);
            }
        }
        Form::Level(_) => {}
    }
    Ok(())
}

/// The players' form of `team` after a match (`Career_ApplyPostMatchPlayerStatModsIfCareerTeam`
/// of a club's manager's): the career club's alone; each of the line-up's first eleven (from the
/// eleventh), the player of its record, or, an eighth of the time (the first generator), the one
/// `stand_ins` names for that record when it names one.
///
/// # Errors
///
/// [`SimError::StandInPastTable`] for a line-up's record past the stand-ins' table (upstream
/// reads past it), and [`form_after_match`]'s; the club may be left part changed.
pub fn line_up_form(
    team: &mut MatchTeam,
    stand_ins: &[u8; CAREER_LINE_UP],
    rng: &mut Rng,
) -> Result<(), SimError> {
    let Some(line_up) = team.career_line_up().copied() else {
        return Ok(());
    };
    for &record in line_up.order[..ELEVEN].iter().rev() {
        let stand_in = *stand_ins
            .get(usize::from(record))
            .ok_or(SimError::StandInPastTable(record.cast_signed()))?;
        let slot = if stand_in.cast_signed() >= 0 && rng.rand() < STAND_IN {
            stand_in
        } else {
            record
        };
        form_after_match(team, usize::from(slot), rng)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CAREER_RECORD_LEN, CareerLineUp, NONE, RECORD_LEN};

    /// A trialist's form byte.
    const TRIALIST: u8 = 0x9B;

    /// A reserve's form byte.
    const RESERVE: u8 = 0x9A;

    /// The in-form flag.
    const IN_FORM: u8 = 0x01;

    /// A club whose line-up is its records in order, each modifier his record's and 10.
    fn club() -> MatchTeam {
        let line_up = CareerLineUp {
            order: std::array::from_fn(|place| u8::try_from(place).expect("32")),
            players: 16,
            form_modifiers: std::array::from_fn(|slot| 10 + u8::try_from(slot).expect("32")),
        };
        MatchTeam::career(&[0; CAREER_RECORD_LEN], line_up)
    }

    fn set(club: &mut MatchTeam, slot: usize, (face, form): (u8, u8)) {
        club.set_position_and_face(slot, face);
        club.set_form(slot, form.cast_signed());
    }

    fn form_of(club: &MatchTeam, slot: usize) -> (u8, u8) {
        (
            club.position_and_face(slot),
            club.form(slot).cast_unsigned(),
        )
    }

    /// A generator whose every draw is `draw`.
    fn drawing(draw: u8) -> Rng {
        let mut rng = Rng::default();
        rng.fixed = Some(draw);
        rng
    }

    #[test]
    fn an_in_form_player_s_form_rises_by_two_to_100() {
        let mut rng = drawing(0);
        for (before, after) in [
            ((0x21, 50), (0x21, 52)),
            ((0x21, 99), (0x21, 100)),
            ((0x21, 125), (0x21, 100)),
            ((0x21, 126), (0x20, 0x80)),
        ] {
            let mut club = club();
            set(&mut club, 3, before);
            form_after_match(&mut club, 3, &mut rng).expect("changed");
            assert_eq!(form_of(&club, 3), after, "{before:?}");
        }
    }

    #[test]
    fn a_trialist_stays_on_and_a_reserve_finds_his_form_a_fifth_of_the_time() {
        for (draw, before, after) in [
            (0xFF, (0x20, TRIALIST), (0x20, RESERVE)),
            (0x32, (0x20, RESERVE), (0x21, 13)),
            (0x33, (0x20, RESERVE), (0x20, RESERVE)),
            (0, (0x20, 40), (0x20, 40)),
        ] {
            let mut club = club();
            set(&mut club, 3, before);
            form_after_match(&mut club, 3, &mut drawing(draw)).expect("changed");
            assert_eq!(form_of(&club, 3), after, "{before:?} drawn {draw}");
        }
    }

    #[test]
    fn a_record_past_the_club_s_and_another_team_are_refused() {
        let mut rng = drawing(0);
        assert_eq!(
            form_after_match(&mut club(), CAREER_LINE_UP, &mut rng),
            Err(SimError::RecordPastTeam(CAREER_LINE_UP))
        );
        let mut other = MatchTeam::selected(&[0; RECORD_LEN]);
        assert_eq!(
            form_after_match(&mut other, 0, &mut rng),
            Err(SimError::NotCareerClub)
        );
    }

    #[test]
    fn the_eleven_s_forms_rise_or_now_and_then_their_stand_ins() {
        let mut stand_ins = [NONE; CAREER_LINE_UP];
        stand_ins[4] = 12;
        for (draw, changed, left) in [(0x1F, 12, 4), (0x20, 4, 12)] {
            let mut club = club();
            for slot in 0..CAREER_LINE_UP {
                set(&mut club, slot, (IN_FORM, 20));
            }
            line_up_form(&mut club, &stand_ins, &mut drawing(draw)).expect("changed");
            assert_eq!(form_of(&club, changed), (IN_FORM, 22), "drawn {draw}");
            assert_eq!(form_of(&club, left), (IN_FORM, 20), "drawn {draw}");
            assert_eq!(form_of(&club, 10), (IN_FORM, 22), "the eleventh");
            assert_eq!(form_of(&club, 11), (IN_FORM, 20), "past the eleven");
        }
    }

    #[test]
    fn another_team_s_forms_are_left_and_a_record_past_the_stand_ins_is_refused() {
        let mut other = MatchTeam::selected(&[IN_FORM; RECORD_LEN]);
        let before = other.clone();
        line_up_form(&mut other, &[NONE; CAREER_LINE_UP], &mut drawing(0)).expect("left");
        assert_eq!(other, before);
        let mut order = [0; CAREER_LINE_UP];
        order[0] = 32;
        let line_up = CareerLineUp {
            order,
            players: 16,
            form_modifiers: [0; CAREER_LINE_UP],
        };
        let mut club = MatchTeam::career(&[0; CAREER_RECORD_LEN], line_up);
        assert_eq!(
            line_up_form(&mut club, &[NONE; CAREER_LINE_UP], &mut drawing(0)),
            Err(SimError::StandInPastTable(32))
        );
    }
}
