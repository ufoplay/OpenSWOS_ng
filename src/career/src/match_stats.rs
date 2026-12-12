//! The career's statistics after a match (docs/PLAN.md M7 #5c; upstream src/career_status.c
//! `Career_UpdateStatsAfterMatch`, `KeyCacheFixtureIsPlayerControlled`; src/career_teams.c
//! `TeamSelectionKeyCache_GetCurrentMatchSlot`): unless the manager is sacked, the club's games,
//! goals and results and the board's modifiers (a league's matches also by a tour's or a groups'
//! league); a match of a team the player controls written into the calendar's current entry (the
//! key cache's: its result, its slots left one fewer); the slot under way.

use thiserror::Error;

use super::match_form::ClubSide;
use super::state::{CareerState, CareerStateError};
use openswos_competition::running::RunningCompetition;
use openswos_team_resource::TeamControls;

/// A match's kind as the statistics count it (`compType`, 0 or 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    /// A league's, or a league stage's.
    League,
    /// A cup's, or a knockout stage's.
    Cup,
}

/// A match's flag of a shoot-out (`flags & 8`).
const SHOOT_OUT: u16 = 8;

/// A key cache entry's offsets: its slots' count (`totalElements`), its slots left
/// (`remainingElements`, a signed byte), its first slot.
const TOTAL_AT: usize = 5;

/// See [`TOTAL_AT`].
const REMAINING_AT: usize = 6;

/// See [`TOTAL_AT`].
const SLOTS_AT: usize = 10;

/// A key cache slot's bytes, and its offsets: its match's flags (`matchFlags`), its score
/// (`packedGoals`), the aggregate (`aggregate`), the shoot-out's (`penaltyScore`), host words.
const SLOT_LEN: usize = 12;

/// See [`SLOT_LEN`].
const FLAGS_AT: usize = 1;

/// A key cache slot's fixture's teams' numbers (`teamId1`, `teamId2`, big-endian).
const FIXTURE_AT: [usize; 2] = [2, 4];

/// A match's flags: decided (`flags & 2`), its second team the winner (`flags & 1`).
const DECIDED: u16 = 2;

/// See [`DECIDED`].
const SECOND_WON: u16 = 1;

/// See [`SLOT_LEN`].
const GOALS_AT: usize = 6;

/// See [`SLOT_LEN`].
const AGGREGATE_AT: usize = 8;

/// See [`SLOT_LEN`].
const PENALTIES_AT: usize = 10;

/// A team of a match as the statistics read it: its number, its controls (`teamControls`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    /// The team's number.
    pub number: u16,
    /// Its controls (1 the computer).
    pub controls: u8,
}

/// A match's sides: the club's on one (the other team given; its own read off its record, as
/// upstream's `&_careerTeam`), or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sides {
    /// The club on this side, the other team.
    Club(ClubSide, Side),
    /// Neither side the club.
    Neither([Side; 2]),
}

/// A match's result as upstream packs it: each side's goals, each side's shoot-out's, the
/// aggregate, the flags (8 a shoot-out; the low byte kept).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Played {
    /// Each side's goals (`packedGoals`, the first's high).
    pub goals: [u8; 2],
    /// Each side's shoot-out's goals (`penalty`, the first's high).
    pub penalties: [u8; 2],
    /// The aggregate (`aggregate`).
    pub aggregate: u16,
    /// The flags (`flags`).
    pub flags: u16,
}

/// The game the player plays (`_gameType`): a career, or a season of its squads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Game {
    /// A career: the club its team.
    Career,
    /// A season (`GAME_TYPE_SEASON`): its squads' teams the player's too.
    Season,
}

/// Why the statistics cannot be kept as upstream's (upstream reads or writes past its arrays).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StatsError {
    /// The key cache's current slot past its bytes.
    #[error("the key cache's slot at {0} past its bytes")]
    KeyCache(usize),
    /// The season's squads counted past their list.
    #[error("{0} season's squads past their list")]
    Squads(u16),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// The career's statistics after a match (`Career_UpdateStatsAfterMatch`): the key cache's
/// round ended; unless sacked, for the club on its side of `sides`, its games,
/// goals for and against (the board's values too), its win, draw or loss (level scores a shoot-out's
/// when the flags say, the first side's penalties more than the second's its win) and the
/// board's modifiers, a league's ([`MatchKind::League`]) by the working competition being a `tour` or a
/// groups' league; then, when either side is not the computer's and one is the player's (`game`'s),
/// the result into the key cache's current slot, its slots left one fewer; the slot under way the
/// working competition's league slot, or its round's completion.
///
/// # Errors
///
/// A [`StatsError`]; the state is left.
pub fn stats_after_match(
    state: &mut CareerState,
    sides: Sides,
    (kind, played): (MatchKind, &Played),
    (working, tour): (&RunningCompetition, bool),
    game: Game,
) -> Result<(), StatsError> {
    let mut next = state.clone();
    let scalars = &mut next.scalars;
    scalars.team_selection_key_cache_end = 1;
    let club = match sides {
        Sides::Club(side, _) => Some(side),
        Sides::Neither(_) => None,
    };
    if scalars.youre_sacked == 0
        && let Some(club) = club
    {
        let (side, other) = match club {
            ClubSide::First => (0, 1),
            ClubSide::Second => (1, 0),
        };
        let (scored, taken) = (played.goals[side], played.goals[other]);
        scalars.board_confidence_mod_0 = scalars.board_confidence_mod_0.wrapping_add(1);
        scalars.games_played = scalars.games_played.wrapping_add(1);
        scalars.board_confidence_value_0 = scalars
            .board_confidence_value_0
            .wrapping_add(u16::from(scored));
        scalars.goals_scored = scalars.goals_scored.wrapping_add(u16::from(scored));
        scalars.board_confidence_value_1 = scalars
            .board_confidence_value_1
            .wrapping_add(u16::from(taken));
        scalars.goals_taken = scalars.goals_taken.wrapping_add(u16::from(taken));
        let outcome = scored.cmp(&taken).then_with(|| {
            if played.flags & SHOOT_OUT == 0 {
                std::cmp::Ordering::Equal
            } else {
                // Faithful to the original: the first side's shoot-out more than the second's
                // wins it; level ones the second's.
                let [first, second] = played.penalties;
                let first_wins = first > second;
                match (club, first_wins) {
                    (ClubSide::First, true) | (ClubSide::Second, false) => {
                        std::cmp::Ordering::Greater
                    }
                    (ClubSide::First, false) | (ClubSide::Second, true) => std::cmp::Ordering::Less,
                }
            }
        });
        let (result, counted, by_tour, by_groups) = match outcome {
            std::cmp::Ordering::Greater => (
                &mut scalars.board_confidence_mod_1,
                &mut scalars.num_wins,
                &mut scalars.board_confidence_mod_7,
                &mut scalars.board_confidence_mod_4,
            ),
            std::cmp::Ordering::Less => (
                &mut scalars.board_confidence_mod_3,
                &mut scalars.num_lost,
                &mut scalars.board_confidence_mod_9,
                &mut scalars.board_confidence_mod_6,
            ),
            std::cmp::Ordering::Equal => (
                &mut scalars.board_confidence_mod_2,
                &mut scalars.num_drawn,
                &mut scalars.board_confidence_mod_8,
                &mut scalars.board_confidence_mod_5,
            ),
        };
        *result = result.wrapping_add(1);
        *counted = counted.wrapping_add(1);
        if kind == MatchKind::League {
            if tour {
                *by_tour = by_tour.wrapping_add(1);
            } else if working.has_groups_diy() != 0 {
                *by_groups = by_groups.wrapping_add(1);
            }
        }
    }
    let [first, second] = match sides {
        Sides::Club(ClubSide::First, other) => [club_side(state)?, other],
        Sides::Club(ClubSide::Second, other) => [other, club_side(state)?],
        Sides::Neither(sides) => sides,
    };
    if (first.controls != TeamControls::Computer || second.controls != TeamControls::Computer)
        && players_match(&next, [first.number, second.number], game)?
    {
        record(&mut next, played, [first.number, second.number])?;
    }
    next.scalars.career_slot_processing_in_progress = if kind == MatchKind::League {
        working.league_current_slot()
    } else {
        working.round_complete().cast_unsigned()
    };
    *state = next;
    Ok(())
}

/// The club's side as its record has it: its number, its controls.
fn club_side(state: &CareerState) -> Result<Side, StatsError> {
    let club = state.club_team()?;
    Ok(Side {
        number: u16::from_be_bytes([club.country(), club.ordinal()]),
        controls: club.controls(),
    })
}

/// Whether the match is of a team the player controls (`KeyCacheFixtureIsPlayerControlled`):
/// the club's, or in a season one of its squads'.
fn players_match(state: &CareerState, numbers: [u16; 2], game: Game) -> Result<bool, StatsError> {
    let scalars = &state.scalars;
    if numbers.contains(&scalars.sel_team_number) {
        return Ok(true);
    }
    match game {
        Game::Career => Ok(false),
        Game::Season => {
            let count = scalars.season_number_of_squads;
            let squads = scalars
                .season_squad_team_numbers
                .get(..usize::from(count))
                .ok_or(StatsError::Squads(count))?;
            Ok(squads.iter().any(|squad| numbers.contains(squad)))
        }
    }
}

/// The result of the match of teams `numbers` (as played) written into the key cache's current
/// entry's current slot (`TeamSelectionKeyCache_GetCurrentMatchSlot`: its slots played, none when
/// it has none left below zero) in the slot's fixture's order (a match played the other way
/// round, a group's home and away swapped: its goals, aggregate and shoot-out turned round, a
/// winner's flag too), the entry's slots left one fewer.
fn record(state: &mut CareerState, played: &Played, numbers: [u16; 2]) -> Result<(), StatsError> {
    let scalars = &mut state.scalars;
    let entry = usize::from(scalars.team_selection_key_cache_offset);
    let cache = &mut scalars.team_selection_key_cache;
    let header = cache
        .get(entry..entry + SLOTS_AT)
        .ok_or(StatsError::KeyCache(entry))?;
    let remaining = header[REMAINING_AT].cast_signed();
    let done = if remaining < 0 {
        0
    } else {
        header[TOTAL_AT].wrapping_sub(remaining.cast_unsigned())
    };
    let slot = entry + SLOTS_AT + usize::from(done) * SLOT_LEN;
    let bytes = cache
        .get_mut(slot..slot + SLOT_LEN)
        .ok_or(StatsError::KeyCache(slot))?;
    let fixture = FIXTURE_AT.map(|at| u16::from_be_bytes([bytes[at], bytes[at + 1]]));
    let [first, second] = numbers;
    let reversed = fixture == [second, first] && first != second;
    let turned = |word: u16| if reversed { word.swap_bytes() } else { word };
    let goals = turned(u16::from_be_bytes(played.goals));
    let aggregate = turned(played.aggregate);
    let penalties = turned(u16::from_be_bytes(played.penalties));
    let flags = if reversed && played.flags & DECIDED != 0 {
        played.flags ^ SECOND_WON
    } else {
        played.flags
    };
    bytes[FLAGS_AT] = flags.to_le_bytes()[0];
    bytes[GOALS_AT..GOALS_AT + 2].copy_from_slice(&goals.to_le_bytes());
    bytes[AGGREGATE_AT..AGGREGATE_AT + 2].copy_from_slice(&aggregate.to_le_bytes());
    bytes[PENALTIES_AT..PENALTIES_AT + 2].copy_from_slice(&penalties.to_le_bytes());
    cache[entry + REMAINING_AT] = remaining.wrapping_sub(1).cast_unsigned();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::career;
    use openswos_competition::running::IMAGE_LEN;

    /// Another team, the player's not.
    const OTHER: Side = Side {
        number: 0x0B02,
        controls: TeamControls::Computer as u8,
    };

    /// A match of `goals`, `penalties` and `flags`.
    fn played(goals: [u8; 2], penalties: [u8; 2], flags: u16) -> Played {
        Played {
            goals,
            penalties,
            aggregate: 0,
            flags,
        }
    }

    /// The career with a key cache of `total` slots, `remaining` left, at its start.
    fn with_cache(total: u8, remaining: i8) -> CareerState {
        let mut state = career();
        let mut cache = vec![0; SLOTS_AT + SLOT_LEN * 4];
        cache[TOTAL_AT] = total;
        cache[REMAINING_AT] = remaining.cast_unsigned();
        state.scalars.team_selection_key_cache = cache;
        state
    }

    /// The statistics after `played` of `kind`, the club on `side`, the working competition a
    /// groups' league or not and a tour or not.
    fn after(
        state: &mut CareerState,
        sides: Sides,
        (kind, played): (MatchKind, &Played),
        (groups, tour): (bool, bool),
    ) -> Result<(), StatsError> {
        let mut working = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        working.set_has_groups_diy(u16::from(groups));
        working.set_league_current_slot(3);
        working.set_round_complete(5);
        stats_after_match(state, sides, (kind, played), (&working, tour), Game::Career)
    }

    #[test]
    fn a_win_counts_its_games_goals_and_the_board_s() {
        let mut state = with_cache(1, 1);
        let won = played([3, 1], [0, 0], 0);
        after(
            &mut state,
            Sides::Club(ClubSide::First, OTHER),
            (MatchKind::League, &won),
            (false, false),
        )
        .expect("kept");
        let scalars = &state.scalars;
        assert_eq!((scalars.games_played, scalars.num_wins), (1, 1));
        assert_eq!((scalars.goals_scored, scalars.goals_taken), (3, 1));
        assert_eq!(
            (
                scalars.board_confidence_mod_0,
                scalars.board_confidence_mod_1
            ),
            (1, 1)
        );
        assert_eq!(scalars.board_confidence_value_0, 3);
        assert_eq!(scalars.career_slot_processing_in_progress, 3);
        assert_eq!(scalars.team_selection_key_cache_end, 1);
    }

    #[test]
    fn a_shoot_out_decides_a_level_score_and_level_shoot_outs_the_second_s() {
        for (side, penalties, won) in [
            (ClubSide::First, [4, 3], true),
            (ClubSide::First, [3, 3], false),
            (ClubSide::Second, [3, 3], true),
            (ClubSide::Second, [4, 3], false),
        ] {
            let mut state = with_cache(1, 1);
            let level = played([1, 1], penalties, SHOOT_OUT);
            after(
                &mut state,
                Sides::Club(side, OTHER),
                (MatchKind::Cup, &level),
                (false, false),
            )
            .expect("kept");
            assert_eq!(
                (state.scalars.num_wins, state.scalars.num_lost),
                (u16::from(won), u16::from(!won))
            );
            assert_eq!(state.scalars.career_slot_processing_in_progress, 5);
        }
        let mut state = with_cache(1, 1);
        after(
            &mut state,
            Sides::Club(ClubSide::Second, OTHER),
            (MatchKind::Cup, &played([2, 2], [0, 0], 0)),
            (false, false),
        )
        .expect("kept");
        assert_eq!(state.scalars.num_drawn, 1);
    }

    #[test]
    fn a_league_s_result_counts_by_a_tour_or_a_groups_league() {
        let draw = played([0, 0], [0, 0], 0);
        let sides = Sides::Club(ClubSide::First, OTHER);
        let mut tour = with_cache(1, 1);
        after(&mut tour, sides, (MatchKind::League, &draw), (true, true)).expect("kept");
        assert_eq!(
            (
                tour.scalars.board_confidence_mod_8,
                tour.scalars.board_confidence_mod_5
            ),
            (1, 0)
        );
        let mut groups = with_cache(1, 1);
        after(
            &mut groups,
            sides,
            (MatchKind::League, &draw),
            (true, false),
        )
        .expect("kept");
        assert_eq!(
            (
                groups.scalars.board_confidence_mod_8,
                groups.scalars.board_confidence_mod_5
            ),
            (0, 1)
        );
        let mut cup = with_cache(1, 1);
        after(&mut cup, sides, (MatchKind::Cup, &draw), (true, true)).expect("kept");
        assert_eq!(
            (
                cup.scalars.board_confidence_mod_8,
                cup.scalars.board_confidence_mod_5
            ),
            (0, 0)
        );
    }

    #[test]
    fn the_club_s_match_is_written_into_the_key_cache_s_slot_played_next() {
        let mut state = with_cache(3, 2);
        let result = Played {
            goals: [2, 1],
            penalties: [0, 0],
            aggregate: 0x0304,
            flags: 0x1F7,
        };
        after(
            &mut state,
            Sides::Club(ClubSide::First, OTHER),
            (MatchKind::Cup, &result),
            (false, false),
        )
        .expect("kept");
        let cache = &state.scalars.team_selection_key_cache;
        // One played: the second slot; one left.
        let slot = SLOTS_AT + SLOT_LEN;
        assert_eq!(cache[slot + FLAGS_AT], 0xF7);
        assert_eq!(
            cache[slot + GOALS_AT..slot + GOALS_AT + 2],
            0x0201u16.to_le_bytes()
        );
        assert_eq!(
            cache[slot + AGGREGATE_AT..slot + AGGREGATE_AT + 2],
            0x0304u16.to_le_bytes()
        );
        assert_eq!(cache[REMAINING_AT], 1);
        // None left below zero: the first slot.
        let mut spent = with_cache(3, -1);
        after(
            &mut spent,
            Sides::Club(ClubSide::First, OTHER),
            (MatchKind::Cup, &result),
            (false, false),
        )
        .expect("kept");
        assert_eq!(
            spent.scalars.team_selection_key_cache[SLOTS_AT + FLAGS_AT],
            0xF7
        );
        assert_eq!(
            spent.scalars.team_selection_key_cache[REMAINING_AT],
            (-2i8).cast_unsigned()
        );
    }

    #[test]
    fn a_match_played_the_other_way_round_is_written_in_its_fixture_s_order() {
        let result = Played {
            goals: [2, 1],
            penalties: [5, 4],
            aggregate: 0x0304,
            flags: 0x1F7,
        };
        let written = |fixture: [u16; 2]| {
            let mut state = with_cache(1, 1);
            for (at, number) in FIXTURE_AT.into_iter().zip(fixture) {
                state.scalars.team_selection_key_cache[SLOTS_AT + at..SLOTS_AT + at + 2]
                    .copy_from_slice(&number.to_be_bytes());
            }
            after(
                &mut state,
                Sides::Club(ClubSide::First, OTHER),
                (MatchKind::Cup, &result),
                (false, false),
            )
            .expect("kept");
            let slot = &state.scalars.team_selection_key_cache[SLOTS_AT..SLOTS_AT + SLOT_LEN];
            let word = |at: usize| u16::from_le_bytes([slot[at], slot[at + 1]]);
            (
                slot[FLAGS_AT],
                word(GOALS_AT),
                word(AGGREGATE_AT),
                word(PENALTIES_AT),
            )
        };
        let club = club_side(&with_cache(1, 1)).expect("the club").number;
        // The fixture the other way round: turned round, the winner's flag too.
        assert_eq!(
            written([OTHER.number, club]),
            (0xF6, 0x0102, 0x0403, 0x0405)
        );
        // In its order, or of other teams: as played.
        let as_played = (0xF7, 0x0201, 0x0304, 0x0504);
        assert_eq!(written([club, OTHER.number]), as_played);
        assert_eq!(written([0, 0]), as_played);
    }

    #[test]
    fn a_match_of_computer_teams_or_not_the_player_s_is_not_written() {
        let other = Side {
            number: 0x0C03,
            controls: 0,
        };
        let result = played([1, 0], [0, 0], 1);
        let mut state = with_cache(1, 1);
        let before = state.scalars.team_selection_key_cache.clone();
        after(
            &mut state,
            Sides::Neither([OTHER, other]),
            (MatchKind::Cup, &result),
            (false, false),
        )
        .expect("kept");
        assert_eq!(state.scalars.team_selection_key_cache, before);
        assert_eq!(state.scalars.games_played, 0);
        // A season: its squads' matches the player's.
        state.scalars.season_squad_team_numbers = vec![0x0C03];
        state.scalars.season_number_of_squads = 1;
        let working = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        stats_after_match(
            &mut state,
            Sides::Neither([OTHER, other]),
            (MatchKind::Cup, &result),
            (&working, false),
            Game::Season,
        )
        .expect("kept");
        assert_eq!(
            state.scalars.team_selection_key_cache[SLOTS_AT + FLAGS_AT],
            1
        );
        state.scalars.season_number_of_squads = 2;
        assert_eq!(
            stats_after_match(
                &mut state,
                Sides::Neither([OTHER, other]),
                (MatchKind::Cup, &result),
                (&working, false),
                Game::Season
            ),
            Err(StatsError::Squads(2))
        );
    }

    #[test]
    fn a_sacked_manager_s_match_is_still_written_and_a_slot_past_the_cache_refused() {
        let mut state = with_cache(1, 1);
        state.scalars.youre_sacked = 1;
        let result = played([1, 0], [0, 0], 1);
        after(
            &mut state,
            Sides::Club(ClubSide::First, OTHER),
            (MatchKind::Cup, &result),
            (false, false),
        )
        .expect("kept");
        assert_eq!(state.scalars.games_played, 0);
        assert_eq!(
            state.scalars.team_selection_key_cache[SLOTS_AT + FLAGS_AT],
            1
        );
        let mut past = with_cache(9, 0);
        assert_eq!(
            after(
                &mut past,
                Sides::Club(ClubSide::First, OTHER),
                (MatchKind::Cup, &result),
                (false, false)
            ),
            Err(StatsError::KeyCache(SLOTS_AT + SLOT_LEN * 9))
        );
    }
}
