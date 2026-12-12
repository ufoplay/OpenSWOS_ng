//! The session's user tactics begun (upstream src/menus.c `InitUserTactics`): the 4-4-2's, named
//! `USER A` to `F`.

use openswos_common::{FixedName, Tactics};
use openswos_tac_resource::{TACTICS_NAME_LEN, TeamTactics};
use thiserror::Error;

/// The user tactics' slots (`_teamTacticsUSERA` to `…F`), their names.
pub const USER_TACTICS: usize = 6;

/// See [`USER_TACTICS`].
const USER_NAMES: [&[u8]; USER_TACTICS] = [
    b"USER A", b"USER B", b"USER C", b"USER D", b"USER E", b"USER F",
];

/// The outfield players whose spots the 4-4-2 and the sweeper take of the 5-3-2 (the ninth and
/// the tenth: `positions[8..9]`).
const TAKEN_SPOTS: std::ops::Range<usize> = 8..10;

/// A tactics' table of this many, short of the user slots (upstream reads or writes past it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("a tactics' table of {0}, short of the user slots")]
pub struct ShortTactics(pub usize);

/// The user tactics begun (`InitUserTactics`): the session's 4-4-2 and sweeper given the 5-3-2's
/// ninth and tenth outfield players' spots; each user slot of the session's the 4-4-2's, named
/// `USER A` to `F` over its name's first bytes (and its 0). The user slots, as the career keeps
/// them.
///
/// # Errors
///
/// [`ShortTactics`] for a table short of the user slots.
pub fn user_tactics(
    table: &mut [TeamTactics],
) -> Result<[TeamTactics; USER_TACTICS], ShortTactics> {
    let slot = |tactics: Tactics| usize::from(tactics as u8);
    let first_user = slot(Tactics::UserA);
    if table.len() < first_user + USER_TACTICS {
        return Err(ShortTactics(table.len()));
    }
    take_spots(table);
    let four = &table[slot(Tactics::FourFourTwo)];
    let users = USER_NAMES.map(|name| {
        let mut user = four.clone();
        let mut bytes = *user.name.as_bytes();
        bytes[..name.len()].copy_from_slice(name);
        bytes[name.len()] = 0;
        user.name = FixedName::<TACTICS_NAME_LEN>::from_bytes(bytes);
        user
    });
    table[first_user..first_user + USER_TACTICS].clone_from_slice(&users);
    Ok(users)
}

/// The 4-4-2 and the sweeper of the presets `table` (twelve at least) given the 5-3-2's ninth
/// and tenth outfield players' spots (`InitUserTactics`' copy, which upstream also makes on
/// SWOS 2020's improved set: src/tactics_expert.c `TacticsExpert_Set`).
pub fn take_spots(table: &mut [TeamTactics]) {
    let slot = |tactics: Tactics| usize::from(tactics as u8);
    let spots = table[slot(Tactics::FiveThreeTwo)].players[TAKEN_SPOTS].to_vec();
    for taker in [slot(Tactics::FourFourTwo), slot(Tactics::Sweep)] {
        table[taker].players[TAKEN_SPOTS].clone_from_slice(&spots);
    }
}

#[cfg(test)]
mod tests {
    use openswos_common::ByteReader;

    use super::*;

    /// A tactics record's bytes.
    const TACTICS_LEN: usize = 370;

    /// A session's tactics: the twelve presets, the six user slots.
    const SESSION_TACTICS: u8 = 18;

    /// The session's table: each tactic's spots its own index, named by it.
    fn table() -> Vec<TeamTactics> {
        (0..SESSION_TACTICS)
            .map(|index| {
                let mut bytes = [0; TACTICS_LEN];
                bytes[..TACTICS_NAME_LEN].copy_from_slice(b"TACTICS\0\0");
                bytes[TACTICS_NAME_LEN..TACTICS_NAME_LEN + 350].fill(index);
                TeamTactics::read(&mut ByteReader::new(&bytes)).expect("a record")
            })
            .collect()
    }

    #[test]
    fn the_user_tactics_are_the_4_4_2_s_after_its_spots_are_the_5_3_2_s() {
        let mut table = table();
        let five = table[3].players[TAKEN_SPOTS].to_vec();
        let users = user_tactics(&mut table).expect("begun");
        assert_eq!(table[0].players[TAKEN_SPOTS], five[..]);
        assert_eq!(table[8].players[TAKEN_SPOTS], five[..], "the sweeper's too");
        assert_ne!(table[0].players[0], table[3].players[0], "the rest its own");
        assert_eq!(users[0].players, table[0].players);
        assert_eq!(&users[0].name.as_bytes()[..7], b"USER A\0");
        assert_eq!(&users[5].name.as_bytes()[..], b"USER F\0\0\0");
        assert_eq!(table[12], users[0], "the session's user slots");
        let mut short = table[..17].to_vec();
        assert_eq!(user_tactics(&mut short), Err(ShortTactics(17)));
    }
}
