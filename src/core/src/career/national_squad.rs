//! A national coach's squad at a season's start (docs/PLAN.md M7 #9b1; upstream
//! src/career_teams.c `Career_InitInternationalSquadAndLookupTablesForNewSeason`): the squad's
//! twenty places emptied for the coach to call players into, its starters' default shirts.

use thiserror::Error;

use super::state::{CareerState, CareerStateError};

/// The squad's places a national coach fills (20).
const SQUAD: usize = 20;

/// The starters (11), the first substitute's place.
const STARTERS: usize = 11;

/// The starters' default shirts (`_careerDefaultInternationalSquadSlotsTable`).
const DEFAULT_SHIRTS: [u8; STARTERS] = [1, 2, 5, 6, 3, 9, 4, 7, 11, 10, 8];

/// An unavailable player's lookup entry's bytes (a team's word, a player's), its team's empty
/// word (`0xFFFF`).
const LOOKUP_ENTRY: usize = 4;

/// See [`LOOKUP_ENTRY`].
const EMPTY: u16 = u16::MAX;

/// A player's name's first byte when his place is empty (`0xFF`).
const REMOVED: u8 = 0xFF;

/// A player's position and face's bits kept (`& 0x1F`: the face's and the flags'), the
/// position's bits set for an outfield place (`0x60`: a midfielder's).
const KEPT_BITS: u8 = 0x1F;

/// See [`KEPT_BITS`].
const OUTFIELD: u8 = 0x60;

/// Why a national coach's squad cannot be emptied as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum NationalSquadError {
    /// The unavailable players' lookup or the line-up shorter than the squad's (upstream writes
    /// past them).
    #[error("a squad's array of {0} entries")]
    Entries(usize),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// A national coach's squad emptied (`Career_InitInternationalSquadAndLookupTablesForNewSeason`):
/// for each of its twenty places, its unavailable player's lookup's team empty, the line-up's
/// place its own record, the record's player removed (his name's first byte `0xFF`), a starter's
/// shirt the default's, his position kept but for the goalkeeper's and the first substitute's
/// places, a midfielder's; no player counted.
///
/// # Errors
///
/// A [`NationalSquadError`]; the state is left.
pub fn empty_squad(state: &mut CareerState) -> Result<(), NationalSquadError> {
    let mut next = state.clone();
    let scalars = &mut next.scalars;
    let lookup = &mut scalars.career_unavailable_player_lookup_table;
    if lookup.len() < SQUAD * LOOKUP_ENTRY {
        return Err(NationalSquadError::Entries(lookup.len()));
    }
    if scalars.current_match_players.len() < SQUAD {
        return Err(NationalSquadError::Entries(
            scalars.current_match_players.len(),
        ));
    }
    for (place, entry) in lookup
        .as_chunks_mut::<LOOKUP_ENTRY>()
        .0
        .iter_mut()
        .take(SQUAD)
        .enumerate()
    {
        entry[..2].copy_from_slice(&EMPTY.to_le_bytes());
        scalars.current_match_players[place] = u8::try_from(place).expect("a place of 20");
    }
    let mut team = next.club_players()?;
    for record in 0..SQUAD {
        team.set_name_byte(record, 0, REMOVED);
        if let Some(&shirt) = DEFAULT_SHIRTS.get(record) {
            team.set_shirt(record, shirt.cast_signed());
        }
        let mut position = team.position_and_face(record) & KEPT_BITS;
        if record != 0 && record != STARTERS {
            position |= OUTFIELD;
        }
        team.set_position_and_face(record, position);
    }
    next.set_club_players(&team)?;
    next.scalars.career_num_players = 0;
    *state = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::career;
    use crate::sim::CAREER_LINE_UP;

    #[test]
    fn the_squad_s_twenty_places_are_emptied() {
        let mut state = career();
        state.scalars.career_unavailable_player_lookup_table = (0..80).collect();
        state.scalars.current_match_players = (0..32).rev().collect();
        let mut team = state.club_players().expect("the club");
        for record in 0..CAREER_LINE_UP {
            team.set_position_and_face(record, 0xFF);
            team.set_shirt(record, 40);
        }
        state.set_club_players(&team).expect("set");
        empty_squad(&mut state).expect("emptied");
        let lookup = &state.scalars.career_unavailable_player_lookup_table;
        assert_eq!(&lookup[..4], &[0xFF, 0xFF, 2, 3], "the team's word emptied");
        assert_eq!(&lookup[76..80], &[0xFF, 0xFF, 78, 79]);
        let line_up = &state.scalars.current_match_players;
        assert!((0..SQUAD).all(|place| usize::from(line_up[place]) == place));
        assert_eq!(line_up[SQUAD], 11, "the places past the squad's kept");
        let team = state.club_players().expect("the club");
        assert_eq!(team.name_byte(19, 0), REMOVED);
        assert_ne!(team.name_byte(20, 0), REMOVED);
        let shirts: Vec<u8> = (0..STARTERS)
            .map(|record| team.shirt(record).cast_unsigned())
            .collect();
        assert_eq!(shirts, DEFAULT_SHIRTS);
        assert_eq!(team.shirt(STARTERS), 40, "a substitute's kept");
        assert_eq!(team.position_and_face(0), KEPT_BITS, "the goalkeeper's");
        assert_eq!(team.position_and_face(STARTERS), KEPT_BITS);
        assert_eq!(team.position_and_face(5), KEPT_BITS | OUTFIELD);
        assert_eq!(team.position_and_face(SQUAD), 0xFF, "past the squad's kept");
        assert_eq!(state.scalars.career_num_players, 0);
    }

    #[test]
    fn a_short_lookup_is_refused() {
        let mut state = career();
        state.scalars.career_unavailable_player_lookup_table = vec![0; 79];
        let before = state.clone();
        assert_eq!(
            empty_squad(&mut state),
            Err(NationalSquadError::Entries(79))
        );
        assert_eq!(state, before);
    }
}
