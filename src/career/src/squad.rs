//! The career club's squad's statuses (docs/PLAN.md M7 #4a; upstream src/career_status.c
//! `IsMajorInternationalTournament`, `IsMajorTournamentAllowingRandomStatus`,
//! `IsMajorTournamentAllowingSquadChanges`, `IsTournamentAllowingSquadChangesIfNotCareer`,
//! `ShouldApplyRandomPlayerStatusAfterSim`, `ShouldSetupPlayers`,
//! `BuildCareerTeamUnavailablePlayerList`, `ClearCareerMatchPlayerStatusBucket`): whether a
//! national team's tournament lets a simulated match's statuses and the squad's changes apply,
//! the club's unavailable players' list, the match's status buckets cleared.

use thiserror::Error;

use super::state::{CareerState, CareerStateError};
use super::trophies::{Class, Played};
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_competition::tournament::TournamentState;
use openswos_sim::CAREER_LINE_UP;

/// A player's injury bits (`CI_INJURY_BITS`).
const INJURY_BITS: u8 = 0x1C;

/// A player's status bucket's bits (`CI_STATUS_BUCKET`), which a match's statuses leave.
const STATUS_BUCKET: u8 = 0xE0;

/// The unavailable players the list holds.
pub const UNAVAILABLE: usize = 4;

/// The bytes of an unavailable player's entry (two words).
const ENTRY_LEN: usize = 4;

/// An empty entry's first word (`0xFFFF`).
const EMPTY: u16 = 0xFFFF;

/// Why the squad's statuses cannot be reckoned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SquadError {
    /// A slot's image is not a slot's.
    #[error("a competition slot of {0} bytes")]
    Slot(usize),
    /// The club's line-up fields a record before the club's (upstream reads the bytes before
    /// its players), or holds more players than its places.
    #[error("the club's line-up place {0} is past its records")]
    LineUp(usize),
    /// An unavailable player's entry past the lookup table (upstream reads past it), or the
    /// lists not of their sizes.
    #[error("the unavailable players' tables do not hold place {0}")]
    Table(usize),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// Which of the career's slots a major tournament is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MajorSlot {
    /// The league's slot (`_primaryCompetitionBuf`).
    Primary,
    /// The secondary slot (`_competitionContextBuf`).
    Secondary,
}

/// The slot a national team's major tournament is in (`IsMajorInternationalTournament`): the
/// current competition when it is the World Cup's finals, a continental cup, the invitation or a
/// tour; else the secondary when it is one but the World Cup's; none otherwise.
#[must_use]
pub fn major_tournament(played: &Played) -> Option<MajorSlot> {
    let major = |class: Class, world_cup: bool| match class {
        Class::WorldCup => world_cup,
        Class::ContinentalCup | Class::Invitation | Class::Tour => true,
        Class::Friendly
        | Class::WorldCupQualifier(_)
        | Class::ChampionshipQualifier(_)
        | Class::Other => false,
    };
    if major(played.current, true) {
        Some(MajorSlot::Primary)
    } else if played.secondary.is_some_and(|class| major(class, false)) {
        Some(MajorSlot::Secondary)
    } else {
        None
    }
}

/// The major tournament's slot's state, if any.
fn major_state(
    state: &CareerState,
    played: &Played,
) -> Result<Option<TournamentState>, SquadError> {
    let bytes = match major_tournament(played) {
        None => return Ok(None),
        Some(MajorSlot::Primary) => &state.scalars.primary_competition_context,
        Some(MajorSlot::Secondary) => &state.scalars.competition_context,
    };
    let image: &[u8; SLOT_LEN] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| SquadError::Slot(bytes.len()))?;
    Ok(Some(SlotBuffer::from_image(image).tournament()))
}

/// Whether a major tournament lets a simulated match's random statuses apply
/// (`IsMajorTournamentAllowingRandomStatus`): its match started.
///
/// # Errors
///
/// [`SquadError::Slot`].
pub fn allows_random_status(state: &CareerState, played: &Played) -> Result<bool, SquadError> {
    Ok(major_state(state, played)?.is_some_and(|tournament| tournament.match_started() != 0))
}

/// Whether a major tournament lets the squad change (`IsMajorTournamentAllowingSquadChanges`): the
/// career club involved in it.
///
/// # Errors
///
/// [`SquadError::Slot`].
pub fn allows_squad_changes(state: &CareerState, played: &Played) -> Result<bool, SquadError> {
    Ok(
        major_state(state, played)?
            .is_some_and(|tournament| tournament.career_team_involved() != 0),
    )
}

/// Whether the squad changes in a tournament outside the career
/// (`IsTournamentAllowingSquadChangesIfNotCareer`): never in the career (`_isCareer`).
///
/// # Errors
///
/// [`SquadError::Slot`].
pub fn allows_squad_changes_outside(
    state: &CareerState,
    played: &Played,
) -> Result<bool, SquadError> {
    if state.scalars.is_career != 0 {
        return Ok(false);
    }
    allows_squad_changes(state, played)
}

/// Whether a simulated match's random statuses apply to the career's teams
/// (`ShouldApplyRandomPlayerStatusAfterSim`, a career's): a national team's manager's only in a
/// major tournament that allows them.
///
/// # Errors
///
/// [`SquadError::Slot`].
pub fn applies_random_status(state: &CareerState, played: &Played) -> Result<bool, SquadError> {
    Ok(state.scalars.is_national_selector == 0 || allows_random_status(state, played)?)
}

/// Whether the players are set up for a match (`ShouldSetupPlayers`, a career's): a national team's
/// manager's only in a major tournament that lets the squad change.
///
/// # Errors
///
/// [`SquadError::Slot`].
pub fn sets_up_players(state: &CareerState, played: &Played) -> Result<bool, SquadError> {
    Ok(state.scalars.is_national_selector == 0 || allows_squad_changes(state, played)?)
}

/// The club's unavailable players' list (`BuildCareerTeamUnavailablePlayerList`): its four
/// entries emptied; when a simulated match's statuses do not apply, the injured players of the
/// line-up (from its last place), each its place's entry of the lookup table, four at most.
///
/// # Errors
///
/// A [`SquadError`]; the state is left.
pub fn build_unavailable(state: &mut CareerState, played: &Played) -> Result<(), SquadError> {
    let scalars = &state.scalars;
    let mut list = scalars.career_unavailable_player_list.clone();
    if list.len() != UNAVAILABLE * ENTRY_LEN {
        return Err(SquadError::Table(list.len()));
    }
    for entry in list.as_chunks_mut::<ENTRY_LEN>().0 {
        entry[..2].copy_from_slice(&EMPTY.to_le_bytes());
    }
    if !applies_random_status(state, played)? {
        let club = state.club_team()?;
        let table = &state.scalars.career_unavailable_player_lookup_table;
        let mut written = 0;
        for place in places(state)?.rev() {
            let record = record_of(state, place)?;
            if club.cards_injuries(record) & INJURY_BITS == 0 {
                continue;
            }
            let entry = table
                .get(place * ENTRY_LEN..(place + 1) * ENTRY_LEN)
                .ok_or(SquadError::Table(place))?;
            list[written * ENTRY_LEN..(written + 1) * ENTRY_LEN].copy_from_slice(entry);
            written += 1;
            if written == UNAVAILABLE {
                break;
            }
        }
    }
    state.scalars.career_unavailable_player_list = list;
    Ok(())
}

/// The match's status buckets cleared from the line-up's players
/// (`ClearCareerMatchPlayerStatusBucket`).
///
/// # Errors
///
/// A [`SquadError`]; the state is left.
pub fn clear_status_buckets(state: &mut CareerState) -> Result<(), SquadError> {
    let mut club = state.club_team()?;
    for place in places(state)? {
        let record = record_of(state, place)?;
        club.set_cards_injuries(record, club.cards_injuries(record) & !STATUS_BUCKET);
    }
    state.set_club(&club)?;
    Ok(())
}

/// The line-up's places the club's players take (`_careerNumPlayers` of them).
fn places(state: &CareerState) -> Result<std::ops::Range<usize>, SquadError> {
    let players = usize::from(state.scalars.career_num_players);
    if players > state.scalars.current_match_players.len() {
        return Err(SquadError::LineUp(players));
    }
    Ok(0..players)
}

/// The club's record line-up place `place` fields (a signed byte: below zero, the bytes before
/// its players; past its 32, the bytes after them).
fn record_of(state: &CareerState, place: usize) -> Result<usize, SquadError> {
    let index = state.scalars.current_match_players[place].cast_signed();
    usize::try_from(index)
        .ok()
        .filter(|&record| record < CAREER_LINE_UP)
        .ok_or(SquadError::LineUp(place))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_sim::{CAREER_RECORD_LEN, PLAYER_LEN, RECORD_LEN};

    /// A player's record's status byte, the first record's offset.
    const STATUS: usize = 27;

    /// See [`STATUS`].
    const FIRST: usize = RECORD_LEN - PLAYER_LEN * 16;

    /// A slot whose match started and whose club is involved, or not.
    fn slot(on: bool) -> Vec<u8> {
        let mut image = [0; SLOT_LEN];
        let mut tournament = SlotBuffer::from_image(&image).tournament();
        tournament.set_match_started(i16::from(on));
        tournament.set_career_team_involved(i16::from(on));
        image[..tournament.image().len()].copy_from_slice(tournament.image());
        image.to_vec()
    }

    fn state() -> CareerState {
        let scalars = CareerScalars {
            current_match_players: (0..32).collect(),
            career_num_players: 6,
            primary_competition_context: slot(true),
            competition_context: slot(false),
            career_unavailable_player_list: vec![7; 16],
            career_unavailable_player_lookup_table: (0..80).collect(),
            is_national_selector: 1,
            ..CareerScalars::default()
        };
        let mut club = Box::new([0; CAREER_RECORD_LEN]);
        for record in [1, 4] {
            club[FIRST + record * PLAYER_LEN + STATUS] = 0x04 | 0x40;
        }
        CareerState {
            scalars,
            club,
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        }
    }

    fn played(current: Class, secondary: Option<Class>) -> Played {
        Played {
            current,
            secondary,
            tertiary: None,
            european: None,
            conti_tier: None,
        }
    }

    #[test]
    fn a_major_tournament_is_the_current_or_the_secondary() {
        assert_eq!(
            major_tournament(&played(Class::WorldCup, None)),
            Some(MajorSlot::Primary)
        );
        let secondary = played(Class::Other, Some(Class::Tour));
        assert_eq!(major_tournament(&secondary), Some(MajorSlot::Secondary));
        let world = played(Class::Other, Some(Class::WorldCup));
        assert_eq!(
            major_tournament(&world),
            None,
            "the secondary's World Cup is none"
        );
        let state = state();
        assert_eq!(
            allows_random_status(&state, &played(Class::Invitation, None)),
            Ok(true)
        );
        assert_eq!(
            allows_squad_changes(&state, &secondary),
            Ok(false),
            "not involved"
        );
    }

    #[test]
    fn a_national_manager_s_statuses_apply_in_a_major_tournament_only() {
        let state = state();
        assert_eq!(
            applies_random_status(&state, &played(Class::Other, None)),
            Ok(false)
        );
        assert_eq!(
            applies_random_status(&state, &played(Class::WorldCup, None)),
            Ok(true)
        );
        assert_eq!(
            sets_up_players(&state, &played(Class::Other, None)),
            Ok(false)
        );
    }

    #[test]
    fn the_unavailable_are_the_injured_from_the_last_place() {
        let mut state = state();
        build_unavailable(&mut state, &played(Class::Other, None)).expect("built");
        let list = &state.scalars.career_unavailable_player_list;
        assert_eq!(&list[..4], &[16, 17, 18, 19], "place 4's entry first");
        assert_eq!(&list[4..8], &[4, 5, 6, 7], "then place 1's");
        assert_eq!(&list[8..10], &[0xFF, 0xFF], "the rest emptied");
        assert_eq!(&list[10..12], &[7, 7], "but their second words");
    }

    #[test]
    fn the_match_s_buckets_are_cleared() {
        let mut state = state();
        clear_status_buckets(&mut state).expect("cleared");
        assert_eq!(
            state.club[FIRST + PLAYER_LEN + STATUS],
            0x04,
            "the injury kept"
        );
        state.scalars.current_match_players[0] = 0x80;
        assert_eq!(clear_status_buckets(&mut state), Err(SquadError::LineUp(0)));
    }
}
