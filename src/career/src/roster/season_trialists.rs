//! The club's trialists at a season's start (docs/PLAN.md M7 #9b1; upstream src/training_match.c
//! `TrainingMatch_AddTrialPlayersForNewSeason`, `TrainingMatch_TryAddTrialPlayerAtPosition`,
//! `TrainingMatch_ApplyUseMatchTeamAndSwapSubs`, `findBestSubSwapCandidates`,
//! `isPlayerBetterSwapCandidate`, `TrainingMatch_SaveTeamSelectionState`): ten trialists join a
//! club's squad (now and then a reserve), the line-up saved for the training match, its two best
//! outfield players past the starters its substitutes.

use openswos_rng::Rng;
use openswos_team_resource::layout::team_at;
use openswos_team_resource::{Form, POSITION_SHIFT};

use super::{Roster, RosterError, STARTERS, WorldSquad, add_trial_player_at, checked, ordered};
use crate::state::CareerState;
use crate::wages::update_wage;
use openswos_sim::CAREER_LINE_UP;

/// The positions of the season's ten trialists, in turn.
const SEASON_TRIALISTS: [u8; 10] = [2, 1, 5, 4, 3, 3, 6, 6, 7, 7];

/// The draw (`Rand2()`) from which a trialist joins as a reserve (`>= 0x99`).
const RESERVE_DRAW: u16 = 0x99;

/// The training match's substitutes' places: the first, the second (`[11]`, `[12]`).
const SUBSTITUTES: (usize, usize) = (STARTERS, STARTERS + 1);

/// No candidate yet (a price of `0xFF`).
const NONE: i8 = -1;

/// The club's trialists at a season's start (`TrainingMatch_AddTrialPlayersForNewSeason`): none
/// for a national team's manager; a world club's own players past its 16 instead
/// ([`WorldSquad::take_added`]); else ten of their positions ([`try_add_trial_player_at`]). Then
/// the line-up made the training match's ([`use_match_team`]).
///
/// # Errors
///
/// As [`try_add_trial_player_at`]'s and [`use_match_team`]'s; the state is left (the generators
/// moved).
pub fn add_season_trialists<W: WorldSquad>(
    state: &mut CareerState,
    roster: &mut Roster<'_, W>,
    rng: &mut Rng,
) -> Result<(), RosterError> {
    if state.scalars.is_national_selector != 0 {
        return Ok(());
    }
    let mut next = state.clone();
    if !roster.world.take_added(&mut next) {
        for position in SEASON_TRIALISTS {
            try_add_trial_player_at(&mut next, roster, position, rng)?;
        }
    }
    use_match_team(&mut next)?;
    *state = next;
    Ok(())
}

/// A trialist of position `position` joins the club ([`add_trial_player_at`]); by a draw of the
/// second generator from `0x99` he is a reserve, his wage reckoned again
/// (`TrainingMatch_TryAddTrialPlayerAtPosition`). His record.
///
/// # Errors
///
/// As [`add_trial_player_at`]'s and the wage's; the state is left (the generators moved).
pub fn try_add_trial_player_at<W: WorldSquad>(
    state: &mut CareerState,
    roster: &mut Roster<'_, W>,
    position: u8,
    rng: &mut Rng,
) -> Result<usize, RosterError> {
    let mut next = state.clone();
    let slot = add_trial_player_at(&mut next, roster, position, rng)?;
    if rng.rand2() >= RESERVE_DRAW {
        let mut team = next.club_players()?;
        team.set_form(slot, Form::Reserve.into());
        next.set_club_players(&team)?;
        let players = usize::from(next.scalars.career_num_players);
        let record = usize::from(next.scalars.training_match_saved_players[players - 1]);
        let facts = roster.world.wage_facts(&next, record);
        update_wage(&mut next, roster.params, record, facts)?;
    }
    *state = next;
    Ok(slot)
}

/// The line-up made the training match's (`TrainingMatch_ApplyUseMatchTeamAndSwapSubs`): saved
/// ([`save_team_selection`]), the menus' current team's tactics the club's; the two best
/// outfield players past the starters (`best_substitutes`) the saved line-up's substitutes,
/// each swapped with the place's player when his price is not below zero.
///
/// # Errors
///
/// As [`save_team_selection`]'s and `best_substitutes`'s; the state is left.
pub fn use_match_team(state: &mut CareerState) -> Result<(), RosterError> {
    let mut next = state.clone();
    save_team_selection(&mut next)?;
    next.teams.current[team_at::TACTICS] = next.club[team_at::TACTICS];
    let [first, second] = best_substitutes(&next)?;
    let saved = &mut next.scalars.training_match_saved_players;
    for ((price, place), substitute) in [first, second]
        .into_iter()
        .zip([SUBSTITUTES.0, SUBSTITUTES.1])
    {
        if price >= 0 {
            saved.swap(substitute, place);
        }
    }
    *state = next;
    Ok(())
}

/// The line-up saved for the training match (`TrainingMatch_SaveTeamSelectionState`): its
/// places, the club's tactics, the menus' selected player's place, each record's shirt (where
/// upstream's `GetPlayer` reaches the club's players).
///
/// # Errors
///
/// [`RosterError::Entries`] for an array not of the club's records, or no saved tactics; as the
/// club's team's.
pub(crate) fn save_team_selection(state: &mut CareerState) -> Result<(), RosterError> {
    checked(state)?;
    let tactics = state.club_team()?.tactics();
    let players = state.club_players()?;
    let scalars = &mut state.scalars;
    let saved_tactics = scalars.training_match_saved_tactics.len();
    let saved = scalars
        .training_match_saved_tactics
        .first_mut()
        .ok_or(RosterError::Entries(saved_tactics))?;
    *saved = tactics;
    scalars
        .training_match_saved_players
        .copy_from_slice(&scalars.current_match_players);
    scalars.training_match_saved_player_pos = scalars.sel_team_selected_player_position;
    for record in (0..CAREER_LINE_UP).rev() {
        scalars.training_match_saved_shirt_nums[record] = players.shirt(record).cast_unsigned();
    }
    Ok(())
}

/// The two best outfield players past the starters (`findBestSubSwapCandidates`), each his
/// price and his place in the club's order (a price below zero none): walked in the club's
/// order from the twelfth place, a goalkeeper passed; a player better than the best
/// ([`better`]) the best, the best the second; else better than the second the second.
///
/// # Errors
///
/// [`RosterError::Starters`] for fewer players than the starters (upstream's walk wraps past the
/// line-up); as the club's order's and its players'.
fn best_substitutes(state: &CareerState) -> Result<[(i8, usize); 2], RosterError> {
    let players = checked(state)?;
    if players < STARTERS {
        return Err(RosterError::Starters(state.scalars.career_num_players));
    }
    let team = state.club_players()?;
    // Each rank's record and place (none yet), its price.
    let mut best: [(Option<(usize, usize)>, i8); 2] = [(None, NONE); 2];
    for place in STARTERS..players {
        let record = ordered(state, place)?;
        if team.position_and_face(record) >> POSITION_SHIFT == 0 {
            continue;
        }
        let price = team.price(record);
        let form = |record: usize| team.form(record).cast_unsigned();
        let beats = |(held, against): (Option<(usize, usize)>, i8)| {
            let rival = held.map_or(record, |(rival, _)| rival);
            better((form(record), price), form(rival), against)
        };
        if beats(best[0]) {
            best[1] = best[0];
            best[0] = (Some((record, place)), price);
        } else if beats(best[1]) {
            best[1] = (Some((record, place)), price);
        }
    }
    Ok(best.map(|(held, price)| (price, held.map_or(0, |(_, place)| place))))
}

/// Whether a player of form and price `candidate` is a better substitute than one of form
/// `best_form` whose price was `best` (`isPlayerBetterSwapCandidate`): with none yet (`best`
/// below zero) by price; else a player neither a trialist nor a reserve before one who is, and
/// between two alike by price, his above `best`.
///
/// Faithful to the original: the prices are signed, so with none yet a player whose price is
/// below zero is never better.
fn better((form, price): (u8, i8), best_form: u8, best: i8) -> bool {
    let trial = |form: u8| Form::from(form.cast_signed()).on_trial();
    if best >= 0 && trial(form) != trial(best_form) {
        return !trial(form);
    }
    best < price
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::CareerParams;
    use crate::roster::NoWorldSquad;
    use crate::roster::tests::{career, numbering};

    /// A trialist's form byte.
    const TRIALIST: u8 = 0x9B;

    /// A reserve's form byte.
    const RESERVE: u8 = 0x9A;

    /// A plain player's form.
    const PLAIN: u8 = 0;

    /// An outfield position's bits.
    const DEFENDER: u8 = 1 << POSITION_SHIFT;

    #[test]
    fn a_trialist_beats_none_by_price_and_a_plain_player_a_trialist() {
        assert!(better((PLAIN, 0), PLAIN, NONE), "a price of 0 beats none");
        assert!(
            !better((PLAIN, -3), PLAIN, NONE),
            "a price below zero beats not even none"
        );
        assert!(better((PLAIN, 1), TRIALIST, 9), "plain over a trialist");
        assert!(
            !better((RESERVE, 40), PLAIN, 1),
            "a reserve below a plain one"
        );
        assert!(better((RESERVE, 5), TRIALIST, 4), "two alike by price");
        assert!(!better((PLAIN, 4), PLAIN, 4), "a price equal is not better");
        assert!(
            better((TRIALIST, 5), PLAIN, -3),
            "a best below zero by price alone, the flags passed"
        );
    }

    /// The fixture's club of `players` players, its order its records in turn, each record's
    /// position outfield (the 14th a goalkeeper), its price `prices`' by record.
    fn club_of(players: u16, prices: &[(usize, i8, u8)]) -> CareerState {
        let mut state = career();
        state.scalars.career_num_players = players;
        state.scalars.training_match_saved_tactics = vec![0; 2];
        let mut team = state.club_players().expect("the club");
        for record in 0..CAREER_LINE_UP {
            team.set_position_and_face(record, DEFENDER);
            team.set_price(record, 0);
            team.set_form(record, 0);
        }
        team.set_position_and_face(13, 0);
        for &(record, price, form) in prices {
            team.set_price(record, price);
            team.set_form(record, form.cast_signed());
        }
        state.set_club_players(&team).expect("set");
        state
    }

    #[test]
    fn the_two_best_outfield_players_past_the_starters_are_found() {
        let state = club_of(
            18,
            &[
                (11, 3, PLAIN),
                (12, 9, TRIALIST),
                (13, 30, PLAIN),
                (14, 7, PLAIN),
                (15, 5, PLAIN),
            ],
        );
        assert_eq!(
            best_substitutes(&state),
            Ok([(7, 14), (5, 15)]),
            "the trialist's price passed for the plain ones, the goalkeeper passed"
        );
        let state = club_of(11, &[]);
        assert_eq!(best_substitutes(&state), Ok([(NONE, 0), (NONE, 0)]));
        let state = club_of(10, &[]);
        assert_eq!(best_substitutes(&state), Err(RosterError::Starters(10)));
    }

    #[test]
    fn the_match_team_is_saved_and_its_substitutes_swapped() {
        let mut state = club_of(18, &[(15, 20, PLAIN), (16, 10, PLAIN)]);
        state.club[team_at::TACTICS] = 4;
        state.scalars.sel_team_selected_player_position = 7;
        let line_up = state.scalars.current_match_players.clone();
        use_match_team(&mut state).expect("the match team");
        let saved = &state.scalars.training_match_saved_players;
        assert_eq!(saved[11], line_up[15], "the best the first substitute");
        assert_eq!(saved[15], line_up[11]);
        assert_eq!(saved[12], line_up[16], "the second the second");
        assert_eq!(saved[16], line_up[12]);
        assert_eq!(state.scalars.training_match_saved_tactics[0], 4);
        assert_eq!(
            state.teams.current[team_at::TACTICS],
            4,
            "the menus' team's tactics"
        );
        assert_eq!(state.scalars.training_match_saved_player_pos, 7);
        let team = state.club_players().expect("the club");
        assert!(
            (0..CAREER_LINE_UP).all(
                |record| state.scalars.training_match_saved_shirt_nums[record]
                    == team.shirt(record).cast_unsigned()
            ),
            "the shirts saved"
        );
        let mut free = club_of(14, &[(11, -2, PLAIN), (12, 0, PLAIN)]);
        let line_up = free.scalars.current_match_players.clone();
        use_match_team(&mut free).expect("the match team");
        assert_eq!(
            free.scalars.training_match_saved_players[11], line_up[12],
            "a best of price 0 swapped in"
        );
        let mut none = club_of(18, &[]);
        none.scalars.training_match_saved_tactics.clear();
        assert_eq!(use_match_team(&mut none), Err(RosterError::Entries(0)));
    }

    #[test]
    fn a_national_manager_takes_no_trialist() {
        let mut state = club_of(16, &[]);
        state.scalars.is_national_selector = 1;
        let before = state.clone();
        let params = CareerParams::default();
        let numbering = numbering(false);
        let mut world = NoWorldSquad;
        let mut roster = Roster {
            params: &params,
            numbering: &numbering,
            world: &mut world,
        };
        let mut rng = Rng::default();
        add_season_trialists(&mut state, &mut roster, &mut rng).expect("none");
        assert_eq!(state, before);
        assert_eq!(rng, Rng::default(), "no draw");
    }
}
