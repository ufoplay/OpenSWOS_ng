//! The club's players' form after a match by its score (docs/PLAN.md M7 #5c; upstream
//! src/career_status.c `UpdateCareerPlayersFormAfterMatch`): none for a national team's manager;
//! each player the line-up fields but its trialists and reserves, by his place (the goalkeeper by
//! the goals the club conceded, a starter by his match value against his form and price, a
//! substitute who played, one who did not; an unavailable one now and then down one), his goals'
//! bonus, the change at most one or two either way, his form within -100 to 100.
//!
//! Upstream keeps the club's average price halved (`_avgPlayerPriceHalfClamped`), which nothing
//! reads: not kept.

use thiserror::Error;

use openswos_rng::Rng;

use super::state::{CareerState, CareerStateError};
use super::tables::FORM_DELTAS;
use crate::competition::running::RunningCompetition;
use crate::sim::{CAREER_LINE_UP, StatusRules, unavailable};

/// A trialist's form byte, a reserve's (`PLAYER_FORM_TRIALIST`, `PLAYER_FORM_RESERVE`).
const TRIAL_FORMS: [u8; 2] = [0x9B, 0x9A];

/// The starters (`11`): their first the goalkeeper.
const STARTERS: u16 = 11;

/// The chance in 256 (`Rand2() > 0x33` none) a goalkeeper's, a substitute's who played or an
/// unavailable player's form changes; an unused substitute's (`> 0x55`).
const CHANGES: (u16, u16) = (0x33, 0x55);

/// A clean sheet's change.
const CLEAN_SHEET: i8 = 4;

/// The divisor of a starter's form in his expected value.
const FORM_DIVISOR: i16 = 10;

/// The most a starter's value off his expected one counts, and a row's draws of the deltas'
/// table (`0x11`, `& 7`).
const MOST_OFF: i16 = 0x11;

/// See [`MOST_OFF`].
const ROW_DRAWS: u16 = 8;

/// The goals' bonus's draws: another for a scorer by 1 in 2, another for two goals or more by 1
/// in 4.
const BONUS_DRAWS: (u16, u16) = (1, 3);

/// The form's least and most (`PLAYER_FORM_MIN`, `PLAYER_FORM_MAX`).
const FORM_RANGE: (i8, i8) = (-100, 100);

/// The position bits' shift (`PF_POSITION_SHIFT`).
const POSITION_SHIFT: u8 = 5;

/// The club's side in a match (upstream's `team1 == &_careerTeam`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClubSide {
    /// The first side.
    First,
    /// The second side (upstream's for any but the first).
    Second,
}

/// A match's score: each side's goals, each side's goals by player record
/// (`_team1GoalCounterByPlayer`, `_team2GoalCounterByPlayer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Score<'a> {
    /// Each side's goals.
    pub goals: [u16; 2],
    /// Each side's goals by player record.
    pub scorers: [&'a [u8; CAREER_LINE_UP]; 2],
}

/// Why the form cannot change as upstream's (upstream reads past its arrays).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MatchFormError {
    /// The club's players past its line-up's places (`_careerNumPlayers`).
    #[error("the club's {0} players past its line-up's places")]
    Players(u16),
    /// A line-up place fielding a record past the club's 32 (its byte sign-extended).
    #[error("record {0} past the club's")]
    Record(u8),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// The club's players' form after a match (`UpdateCareerPlayersFormAfterMatch`) of
/// `competition` (the working one, `working`: its played substitutes its points for a win's,
/// else its first round's legs, past the starters; its substitutes' count the availability's
/// mode), the club on `side`, the `score`, the availability's `rules` (their mode the
/// competition's): each player the line-up fields, but trialists and reserves, his form changed
/// by his place (by the second generator, a starter's table by the first) and his goals, then
/// kept within -100 to 100.
///
/// # Errors
///
/// A [`MatchFormError`]; the state is left (the generators moved).
pub fn form_after_match(
    state: &mut CareerState,
    (competition, working): (&RunningCompetition, bool),
    (side, score): (ClubSide, &Score<'_>),
    rules: StatusRules,
    rng: &mut Rng,
) -> Result<(), MatchFormError> {
    if state.scalars.is_national_selector != 0 {
        return Ok(());
    }
    let [first, second] = score.goals;
    let (scorers, conceded) = match side {
        ClubSide::First => (score.scorers[0], second),
        ClubSide::Second => (score.scorers[1], first),
    };
    let rules = StatusRules {
        mode: competition.substitutes_count(),
        ..rules
    };
    let played = if working {
        competition.points_for_win()
    } else {
        competition.cup_round_legs(0)
    }
    .wrapping_add(STARTERS);
    let players = state.scalars.career_num_players;
    let line_up = state
        .scalars
        .current_match_players
        .get(..usize::from(players))
        .ok_or(MatchFormError::Players(players))?;
    let mut club = state.club_team()?;
    for (place, &byte) in (0u16..).zip(line_up) {
        let record = usize::from(byte);
        if record >= CAREER_LINE_UP {
            return Err(MatchFormError::Record(byte));
        }
        let form = club.form(record);
        if TRIAL_FORMS.contains(&form.cast_unsigned()) {
            continue;
        }
        let (often, seldom) = CHANGES;
        let change = if unavailable(club.cards_injuries(record), &rules) {
            (rng.rand2() <= often).then_some(-1)
        } else if place == 0 {
            (rng.rand2() <= often).then(|| {
                if conceded == 0 {
                    CLEAN_SHEET
                } else {
                    conceded.cast_signed().wrapping_neg().to_le_bytes()[0].cast_signed()
                }
            })
        } else if place < STARTERS {
            let expected = (i16::from(form) / FORM_DIVISOR).to_le_bytes()[0]
                .wrapping_add(club.price(record).cast_unsigned());
            let off = i16::from(
                club.match_value(record)
                    .cast_unsigned()
                    .wrapping_sub(expected)
                    .cast_signed(),
            );
            let row = off.abs().min(MOST_OFF).cast_unsigned();
            let at = usize::from(row * ROW_DRAWS + (rng.rand() & (ROW_DRAWS - 1)));
            let delta = FORM_DELTAS[at].cast_signed();
            Some(if off >= 0 {
                delta
            } else {
                delta.wrapping_neg()
            })
        } else if place < played {
            (rng.rand2() <= often).then(|| {
                if club.position_and_face(record) >> POSITION_SHIFT == 0 {
                    low_bit(rng).wrapping_neg()
                } else {
                    -1
                }
            })
        } else {
            (rng.rand2() <= seldom).then(|| low_bit(rng).wrapping_neg() - 1)
        };
        if let Some(mut change) = change {
            let goals = scorers[record];
            if goals != 0 {
                let (another, more) = BONUS_DRAWS;
                change = change.wrapping_add(1);
                if rng.rand2() & another == 0 {
                    change = change.wrapping_add(1);
                }
                if goals != 1 && rng.rand2() & more == 0 {
                    change = change.wrapping_add(1);
                }
            }
            let most = low_bit(rng) + 1;
            club.set_form(record, form.wrapping_add(change.clamp(-most, most)));
        }
        let (least, highest) = FORM_RANGE;
        club.set_form(record, club.form(record).clamp(least, highest));
    }
    state.set_club(&club)?;
    Ok(())
}

/// The second generator's draw's low bit.
fn low_bit(rng: &mut Rng) -> i8 {
    i8::from(rng.rand2() & 1 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::{career, fixed};
    use crate::competition::running::IMAGE_LEN;

    /// No goals by any player.
    const NO_GOALS: [u8; CAREER_LINE_UP] = [0; CAREER_LINE_UP];

    /// The club's form after a 0-0 (the club first), its scorers `scorers`, a league of no
    /// substitutes, the generators' draws all `draw`.
    fn after(
        state: &mut CareerState,
        scorers: &[u8; CAREER_LINE_UP],
        draw: u8,
    ) -> Result<(), MatchFormError> {
        let competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        let score = Score {
            goals: [0, 0],
            scorers: [scorers, &NO_GOALS],
        };
        let rules = StatusRules {
            mode: 0,
            training: false,
            no_injuries_cards: false,
        };
        form_after_match(
            state,
            (&competition, true),
            (ClubSide::First, &score),
            rules,
            &mut fixed(draw),
        )
    }

    /// The club's player of record `slot`'s form.
    fn form(state: &CareerState, slot: usize) -> i8 {
        state.club_team().expect("the club").form(slot)
    }

    #[test]
    fn a_national_team_s_manager_s_players_keep_their_form() {
        let mut state = career();
        state.scalars.is_national_selector = 1;
        let before = state.clone();
        after(&mut state, &NO_GOALS, 0).expect("kept");
        assert_eq!(state, before);
    }

    #[test]
    fn a_clean_sheet_lifts_the_goalkeeper_by_at_most_one_or_two() {
        let mut state = career();
        after(&mut state, &NO_GOALS, 0).expect("changed");
        // +4, kept within the draw's 1.
        assert_eq!(form(&state, 0), 1);
    }

    #[test]
    fn a_starter_s_form_follows_his_value_against_his_form_and_price() {
        let mut state = career();
        let mut club = state.club_team().expect("the club");
        // Record 5: price step 5, form 0, value 10: 5 steps above, the table's row 5 (its first 1).
        club.set_match_value(5, 10);
        state.set_club(&club).expect("the club set");
        after(&mut state, &NO_GOALS, 0).expect("changed");
        assert_eq!(form(&state, 5), 1);
        assert_eq!(FORM_DELTAS[5 * usize::from(ROW_DRAWS)], 1);
    }

    #[test]
    fn a_scorer_s_bonus_and_the_draw_s_bounds() {
        let mut state = career();
        let mut scorers = NO_GOALS;
        scorers[19] = 2;
        after(&mut state, &scorers, 0).expect("changed");
        // An unused substitute (19, past the 11 starters): -1, +3 for two goals; at most 1.
        assert_eq!(form(&state, 19), 1);
        let mut none = career();
        after(&mut none, &scorers, u8::MAX).expect("kept");
        // No change drawn: the scorer's form left.
        assert_eq!(form(&none, 19), 0);
    }

    #[test]
    fn trialists_are_left_and_forms_kept_within_bounds() {
        let mut state = career();
        let mut club = state.club_team().expect("the club");
        club.set_form(3, TRIAL_FORMS[0].cast_signed());
        club.set_form(4, 110);
        state.set_club(&club).expect("the club set");
        after(&mut state, &NO_GOALS, u8::MAX).expect("kept");
        assert_eq!(form(&state, 3), TRIAL_FORMS[0].cast_signed());
        assert_eq!(form(&state, 4), FORM_RANGE.1);
    }

    #[test]
    fn records_and_players_past_the_club_s_are_refused() {
        let mut state = career();
        state.scalars.current_match_players[2] = 40;
        assert_eq!(
            after(&mut state, &NO_GOALS, 0),
            Err(MatchFormError::Record(40))
        );
        state.scalars.career_num_players = 33;
        assert_eq!(
            after(&mut state, &NO_GOALS, 0),
            Err(MatchFormError::Players(33))
        );
    }
}
