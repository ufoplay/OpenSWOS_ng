//! The board's confidence (docs/PLAN.md M7 #3a; upstream src/career_status.c
//! `calcBoardConfidenceDeltaPercent`, `GetBoardConfidenceScore`, `UpdateBoardConfidenceScore`,
//! `PushBoardConfidenceHistory`): how far the club stands above its expected rank (a national
//! team's manager's, his season's review), its last three seasons' and its trophies' score.

use thiserror::Error;

use super::state::CareerState;
use openswos_competition::place::{PlaceError, Searched, Zones, find_team};
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_competition::value::Prices;
use openswos_math::{PERCENT, low_half};

/// A season's review's confidence, in percent, by its verdict (`seasonReviewConfidenceDeltaTable`:
/// excellent to terrible).
const REVIEW_PERCENTS: [i16; 5] = [50, 25, 0, -25, -50];

/// The seasons the history keeps (`_boardConfidenceHistory[4]`): the last three counted, the
/// fourth a national team's manager's while his season is under way.
pub(crate) const HISTORY: usize = 4;

/// The history's season a national team's manager's confidence is while his season is under way.
const NATIONAL_SEASON: usize = 3;

/// The trophies' confidence: a major trophy, the second and the first cup bonus, the league
/// cup won in the top division, the minor trophy, the world cup, a continental cup.
const TROPHIES: [i16; 7] = [100, 50, 50, 50, 25, 150, 100];

/// The most the trophies' score is.
const MOST_SCORE: i16 = 200;

/// Why the board's confidence cannot be reckoned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BoardError {
    /// A season's review past the verdicts (upstream reads past its table).
    #[error("a season's review of {0}")]
    Review(u16),
    /// The history not the board's four seasons.
    #[error("a history of {0} seasons")]
    History(usize),
    /// The club's league's slot not a slot's.
    #[error("a league's slot of {0} bytes")]
    Slot(usize),
    /// The club's league has no teams (upstream divides by them).
    #[error("a league of no teams")]
    Teams,
    /// The club's place cannot be found.
    #[error(transparent)]
    Place(#[from] PlaceError),
}

/// How far the club stands above its expected rank, in percent of its league's teams
/// (`calcBoardConfidenceDeltaPercent`); a national team's manager's, his season's review's (the
/// history's fourth season while it is under way).
///
/// # Errors
///
/// A [`BoardError`].
pub(crate) fn confidence_delta(
    state: &CareerState,
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<i16, BoardError> {
    let scalars = &state.scalars;
    if scalars.is_national_selector != 0 {
        if scalars.season_finished == 0 {
            return Ok(history(state)?[NATIONAL_SEASON].cast_signed());
        }
        let review = scalars.season_review;
        return REVIEW_PERCENTS
            .get(usize::from(review))
            .copied()
            .ok_or(BoardError::Review(review));
    }
    let bytes = &scalars.primary_competition_context;
    let image: &[u8; SLOT_LEN] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| BoardError::Slot(bytes.len()))?;
    let primary = SlotBuffer::from_image(image);
    let rank = find_team(
        Searched::Slot(&primary),
        scalars.sel_team_number,
        (false, false),
        Some(zones),
        prices,
    )?
    .place;
    let lead = low_half(
        i32::from(scalars.expected_league_rank_index.cast_signed()) - i32::from(rank.cast_signed()),
    );
    let teams = i32::from(primary.competition().num_teams());
    if teams == 0 {
        return Err(BoardError::Teams);
    }
    Ok(low_half(i32::from(lead) * PERCENT.cast_signed() / teams))
}

/// The board's confidence (`GetBoardConfidenceScore`): the delta, the last three seasons' and
/// the trophies' score, in a word that wraps.
///
/// # Errors
///
/// As [`confidence_delta`].
pub fn confidence_score(
    state: &CareerState,
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<i16, BoardError> {
    let delta = confidence_delta(state, zones, prices)?;
    let [first, second, third, _] = history(state)?;
    Ok(delta
        .wrapping_add(first.cast_signed())
        .wrapping_add(second.cast_signed())
        .wrapping_add(third.cast_signed())
        .wrapping_add(state.scalars.board_confidence_score.cast_signed()))
}

/// The trophies' score with the season's trophies (`UpdateBoardConfidenceScore`): a major
/// trophy, the cup bonuses, the league cup won in the top division, the minor trophy, the world
/// cup, a continental cup; at most 200.
pub fn update_confidence_score(state: &mut CareerState) -> i16 {
    let scalars = &mut state.scalars;
    let won = [
        scalars.major_trophy_bonus_active != 0,
        scalars.cup_bonus_2_active != 0,
        scalars.cup_bonus_1_active != 0,
        scalars.play_win_cup_animation != 0 && scalars.current_division_index == 0,
        scalars.minor_trophy_bonus_active != 0,
        scalars.won_world_cup != 0,
        scalars.won_continental_cup != 0,
    ];
    let score = won
        .iter()
        .zip(TROPHIES)
        .filter(|&(&won, _)| won)
        .fold(
            scalars.board_confidence_score.cast_signed(),
            |score, (_, add)| score.wrapping_add(add),
        )
        .min(MOST_SCORE);
    scalars.board_confidence_score = score.cast_unsigned();
    score
}

/// The history moved on a season, the delta its newest (`PushBoardConfidenceHistory`).
///
/// # Errors
///
/// As [`confidence_delta`]; the state is left.
pub fn push_confidence_history(
    state: &mut CareerState,
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<i16, BoardError> {
    let [first, second, third, _] = history(state)?;
    let mut moved = state.clone();
    moved.scalars.board_confidence_history = vec![first, first, second, third];
    let delta = confidence_delta(&moved, zones, prices)?;
    moved.scalars.board_confidence_history[0] = delta.cast_unsigned();
    *state = moved;
    Ok(delta)
}

/// The history's four seasons.
fn history(state: &CareerState) -> Result<[u16; HISTORY], BoardError> {
    let history = &state.scalars.board_confidence_history;
    history
        .as_slice()
        .try_into()
        .map_err(|_| BoardError::History(history.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_competition::league::split::SplitState;
    use openswos_competition::league_phase::PhaseContests;
    use openswos_competition::running::{IMAGE_LEN, RunningCompetition};
    use openswos_sim::CAREER_RECORD_LEN;

    /// The club's number.
    const CLUB: u16 = 0xFF01;

    fn state() -> CareerState {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(10);
        for place in 0..10u16 {
            let index = usize::from(place);
            competition.set_team_entry_offset(index, place * 18);
            let number = if place == 2 { CLUB } else { place + 1 };
            competition.set_league_team(index, number.to_be_bytes());
        }
        let mut image = vec![0; SLOT_LEN];
        image[..IMAGE_LEN].copy_from_slice(competition.image());
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            primary_competition_context: image,
            current_match_players: (0..32).collect(),
            expected_league_rank_index: 5,
            board_confidence_history: vec![10, 20, 30, 40],
            board_confidence_score: 7,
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

    fn prices(_: u16) -> Option<Prices> {
        Some([0; 16])
    }

    #[test]
    fn the_delta_is_the_lead_over_the_expected_rank() {
        let state = state();
        let mut split = SplitState::default();
        let zones = Zones {
            splits: &[],
            state: &mut split,
            phases: &PhaseContests::none(),
        };
        assert_eq!(confidence_delta(&state, zones, &prices), Ok(30), "3 of 10");
        let mut split = SplitState::default();
        let zones = Zones {
            splits: &[],
            state: &mut split,
            phases: &PhaseContests::none(),
        };
        assert_eq!(
            confidence_score(&state, zones, &prices),
            Ok(30 + 10 + 20 + 30 + 7)
        );
    }

    #[test]
    fn a_national_manager_s_delta_is_his_review() {
        let mut state = state();
        state.scalars.is_national_selector = 1;
        let mut split = SplitState::default();
        let delta = confidence_delta(
            &state,
            Zones {
                splits: &[],
                state: &mut split,
                phases: &PhaseContests::none(),
            },
            &prices,
        );
        assert_eq!(delta, Ok(40), "under way: the fourth season's");
        state.scalars.season_finished = 1;
        state.scalars.season_review = 4;
        let mut split = SplitState::default();
        let delta = confidence_delta(
            &state,
            Zones {
                splits: &[],
                state: &mut split,
                phases: &PhaseContests::none(),
            },
            &prices,
        );
        assert_eq!(delta, Ok(-50));
        state.scalars.season_review = 5;
        let mut split = SplitState::default();
        let delta = confidence_delta(
            &state,
            Zones {
                splits: &[],
                state: &mut split,
                phases: &PhaseContests::none(),
            },
            &prices,
        );
        assert_eq!(delta, Err(BoardError::Review(5)));
    }

    #[test]
    fn the_trophies_score_at_most_200() {
        let mut state = state();
        state.scalars.won_world_cup = 1;
        assert_eq!(update_confidence_score(&mut state), 157);
        state.scalars.won_continental_cup = 1;
        assert_eq!(update_confidence_score(&mut state), MOST_SCORE);
        assert_eq!(state.scalars.board_confidence_score, 200);
    }

    #[test]
    fn the_history_moves_on_a_season() {
        let mut state = state();
        let mut split = SplitState::default();
        let zones = Zones {
            splits: &[],
            state: &mut split,
            phases: &PhaseContests::none(),
        };
        assert_eq!(push_confidence_history(&mut state, zones, &prices), Ok(30));
        assert_eq!(state.scalars.board_confidence_history, vec![30, 10, 20, 30]);
    }
}
