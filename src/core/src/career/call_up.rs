//! A national coach's call-up (upstream src/mod_career.c `ModApi_CallUpPlayer`; src/menus.c
//! `Career_AddInternationalPlayerPicked`, `addInternationalPlayerChosen`; src/career_teams.c
//! `Career_CopyUnavailablePlayerToCareerTeamSlot`; src/edit_tactics.c
//! `GetPlayerInfoBreakPosition`): a player of the coach's nationality, at his club, not in the
//! squad nor unavailable, put in the squad's first empty place of his kind, his club's name and
//! his place kept for the squad. The menus' screens that pick him (ADD PLAYER) are the view's.

use thiserror::Error;

use openswos_tac_resource::TeamTactics;

use super::state::{CareerState, CareerStateError};
use super::team_file::{
    TeamFileError, TeamFiles, TeamReader, peek_team, player_at, player_record, player_record_mut,
    team_pointer,
};
use super::transfer::{TransferError, set_bench_numbers};
use crate::career::match_stats::Game;
use crate::sim::tables::LINE_UP_ORDERS;
use crate::sim::{MatchTeam, PLAYER_LEN, PLAYERS, RECORD_LEN};

/// A national squad's places (`_careerNumPlayers < 20`).
const SQUAD: usize = 20;

/// The starters, whose places the formation orders (`slot < 11`).
const STARTERS: usize = 11;

/// The offset of a team record's first player (`sizeof(TeamFile)`).
const PLAYERS_AT: usize = RECORD_LEN - PLAYER_LEN * PLAYERS;

/// A team record's name's offset (`teamName` at 5).
const TEAM_NAME_AT: usize = 5;

/// A player record's offsets: his shirt (`shirtNumber`), his name's first byte (`playerName`),
/// his position and face (`positionAndFace`), his goals (`goalStats[4]`).
const SHIRT_AT: usize = 2;

/// See [`SHIRT_AT`].
const NAME_AT: usize = 3;

/// See [`SHIRT_AT`].
const POSITION_AT: usize = 26;

/// See [`SHIRT_AT`].
const GOALS: std::ops::Range<usize> = 33..37;

/// A player's name's first byte when his place is empty (`0xFF`).
const EMPTY: u8 = 0xFF;

/// A position's shift in its byte (`PF_POSITION_MASK >> 5`): 0 the goalkeeper's.
const POSITION_SHIFT: u8 = 5;

/// The squad's unavailable players' names' entries' bytes (`_careerUnavailablePlayerNames`, 17).
const NAME_ENTRY: usize = 17;

/// A lookup's or a list's entry's bytes: a team's word, a player's.
const ENTRY: usize = 4;

/// The unavailable players' list's entries (`_careerUnavailablePlayerList`, 4).
const UNAVAILABLE: usize = 4;

/// Why a call-up cannot be made as upstream's.
#[derive(Debug, Error)]
pub enum CallUpError {
    /// A team read.
    #[error(transparent)]
    Team(#[from] TeamFileError),
    /// The club's record.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// The bench's numbers.
    #[error(transparent)]
    Bench(#[from] TransferError),
    /// The club's tactics past the session's, or their formation past the line-up orders
    /// (upstream reads past them).
    #[error("the club's tactics {0} past the session's or the line-up orders")]
    Tactics(u8),
    /// A call-up's table shorter than its entries (upstream reads or writes past it).
    #[error("a call-up's table of {0} bytes")]
    Table(usize),
    /// A player's record past the club's buffer.
    #[error("a player's record {0} past the club's")]
    Record(usize),
    /// A team's name with no end within its record (upstream copies past it).
    #[error("team {0:#06x}'s name runs past its record")]
    Name(u16),
}

/// Where a picked player went (`_careerAddIntlPlayerResult`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// Into the squad (0).
    InSquad,
    /// Nowhere: the squad full or no empty place of his kind (1, for ADD PLAYER to keep him
    /// pending).
    Pending,
}

/// Whether team `team`'s player `slot` may be called up (`ModApi_CallUpPlayer`'s checks): in a
/// career's game, by a national coach, a player of the team as the career has it
/// ([`peek_team`]) of the coach's nationality, neither in the squad (its lookup's 20) nor
/// unavailable (the list's 4, by his team's global number).
///
/// # Errors
///
/// A team read's; [`CallUpError::Table`] for a lookup or a list short of its entries.
pub fn may_call_up<F: TeamFiles>(
    state: &CareerState,
    reader: &TeamReader<'_, F>,
    (team, slot): (u16, usize),
) -> Result<bool, CallUpError> {
    let scalars = &state.scalars;
    if reader.game != Game::Career || scalars.is_national_selector == 0 || slot >= PLAYERS {
        return Ok(false);
    }
    let Some(record) = peek_team(state, reader, team)? else {
        return Ok(false);
    };
    let peeked = MatchTeam::selected(&record);
    if peeked.name_byte(slot, 0) == EMPTY
        || peeked.nationality(slot).cast_unsigned() != scalars.national_team_nationality
    {
        return Ok(false);
    }
    let lookup = entries(&scalars.career_unavailable_player_lookup_table, SQUAD)?;
    if lookup
        .iter()
        .any(|&(entry, place)| entry == team && usize::from(place) == slot)
    {
        return Ok(false);
    }
    let global = i32::from(peeked.global_number());
    let list = entries(&scalars.career_unavailable_player_list, UNAVAILABLE)?;
    Ok(!list
        .iter()
        .any(|&(entry, place)| i32::from(entry) == global && usize::from(place) == slot))
}

/// The first `count` entries of a lookup or a list: each a team's word and a player's.
fn entries(bytes: &[u8], count: usize) -> Result<Vec<(u16, u16)>, CallUpError> {
    let used = bytes
        .get(..count * ENTRY)
        .ok_or(CallUpError::Table(bytes.len()))?;
    Ok(used
        .as_chunks::<ENTRY>()
        .0
        .iter()
        .map(|&[a, b, c, d]| (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])))
        .collect())
}

/// Team `team`'s player `slot` added to the national squad
/// (`Career_AddInternationalPlayerPicked`): the team read (`GetTeamPointer`); unless the squad
/// is full, the first of its 20 places of the club's formation's order
/// (`GetPlayerInfoBreakPosition`, the session's `tactics`) whose player is none and of his kind
/// (a goalkeeper's for a goalkeeper, an outfield one's else) takes him: a place past the 16
/// first moved down to the lowest one of no player (the line-up's order turned), his club's
/// name and his place kept for the squad's (`Career_CopyUnavailablePlayerToCareerTeamSlot`), his
/// record copied over its player's but for its shirt, his goals none, the bench numbered again,
/// counted. (The lowest place of no player, not the original's 16: upstream's fix.)
///
/// # Errors
///
/// A [`CallUpError`]; the state is left.
pub fn add_picked<F: TeamFiles>(
    state: &mut CareerState,
    (reader, tactics): (&TeamReader<'_, F>, &[TeamTactics]),
    (team, slot): (u16, usize),
) -> Result<Picked, CallUpError> {
    let mut next = state.clone();
    let held = team_pointer(&mut next, reader, team)?;
    let source = *next.held_record(held).ok_or(CallUpError::Record(slot))?;
    let player_at_slot = PLAYERS_AT + slot * PLAYER_LEN;
    let player: [u8; PLAYER_LEN] = source
        .get(player_at_slot..player_at_slot + PLAYER_LEN)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(CallUpError::Record(slot))?;
    let picked = if usize::from(next.scalars.career_num_players) >= SQUAD {
        Picked::Pending
    } else {
        put_in(
            &mut next,
            (reader, tactics),
            (team, slot),
            (&source, &player),
        )?
    };
    *state = next;
    Ok(picked)
}

/// See [`add_picked`]: the player `player` of team `team`'s record `source`, his place `slot`
/// in it, put in the squad's first empty place of his kind.
fn put_in<F: TeamFiles>(
    state: &mut CareerState,
    (reader, tactics): (&TeamReader<'_, F>, &[TeamTactics]),
    (team, slot): (u16, usize),
    (source, player): (&[u8; RECORD_LEN], &[u8; PLAYER_LEN]),
) -> Result<Picked, CallUpError> {
    let goalkeeper = position(player) == 0;
    let club = state.club_team()?;
    let number = u16::from_be_bytes([club.country(), club.ordinal()]);
    let chosen = club.tactics();
    for at in 0..SQUAD {
        let place = if at < STARTERS {
            usize::try_from(chosen.cast_signed())
                .ok()
                .and_then(|index| tactics.get(index))
                .and_then(|tactics| {
                    LINE_UP_ORDERS.get(usize::from(u8::from(tactics.ball_out_of_play)))
                })
                .and_then(|order| order.get(at))
                .ok_or(CallUpError::Tactics(chosen))?
                .wrapping_sub(1)
        } else {
            u8::try_from(at).expect("a place of 20")
        };
        let found = player_at(state, reader, number, u16::from(place))?;
        let record = player_record(state, found).ok_or(CallUpError::Record(found.record))?;
        if record[NAME_AT] != EMPTY || (position(record) == 0) != goalkeeper {
            continue;
        }
        if usize::from(place) >= PLAYERS {
            turn_down(state, reader, usize::from(place))?;
        }
        copy_in(state, (team, slot), source, found.record)?;
        let target = player_record_mut(state, found).ok_or(CallUpError::Record(found.record))?;
        let shirt = target[SHIRT_AT];
        *target = *player;
        target[SHIRT_AT] = shirt;
        target[GOALS].fill(0);
        set_bench_numbers(state, reader)?;
        state.scalars.career_num_players += 1;
        return Ok(Picked::InSquad);
    }
    Ok(Picked::Pending)
}

/// A player record's position (`(positionAndFace & PF_POSITION_MASK) >> 5`).
fn position(player: &[u8; PLAYER_LEN]) -> u8 {
    player[POSITION_AT] >> POSITION_SHIFT
}

/// The squad's place `place` past its 16 moved down to its lowest one of no player (of the club's
/// order, `GetPlayerAtIndex`), the line-up's order between them turned by one; none when every
/// place before it has a player.
fn turn_down<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    place: usize,
) -> Result<(), CallUpError> {
    let club = state.scalars.sel_team_number;
    let mut home = place;
    for at in 0..place {
        let found = player_at(
            state,
            reader,
            club,
            u16::try_from(at).expect("a place of 20"),
        )?;
        let record = player_record(state, found).ok_or(CallUpError::Record(found.record))?;
        if record[NAME_AT] == EMPTY {
            home = at;
            break;
        }
    }
    let order = &mut state.scalars.current_match_players;
    let len = order.len();
    order
        .get_mut(home..=place)
        .ok_or(CallUpError::Table(len))?
        .rotate_right(1);
    Ok(())
}

/// The squad's record `record`'s player's club's name and his place kept
/// (`Career_CopyUnavailablePlayerToCareerTeamSlot`): the name of team `team`'s record `source`,
/// to its end, in the names' entry `record`, the team and the player's place `slot` in the
/// lookup's.
fn copy_in(
    state: &mut CareerState,
    (team, slot): (u16, usize),
    source: &[u8; RECORD_LEN],
    record: usize,
) -> Result<(), CallUpError> {
    let name = &source[TEAM_NAME_AT..];
    let end = name
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(CallUpError::Name(team))?;
    let scalars = &mut state.scalars;
    let names = &mut scalars.career_unavailable_player_names;
    let len = names.len();
    names
        .get_mut(record * NAME_ENTRY..record * NAME_ENTRY + end + 1)
        .ok_or(CallUpError::Table(len))?
        .copy_from_slice(&name[..=end]);
    let lookup = &mut scalars.career_unavailable_player_lookup_table;
    let len = lookup.len();
    let entry = lookup
        .get_mut(record * ENTRY..(record + 1) * ENTRY)
        .ok_or(CallUpError::Table(len))?;
    let slot = u16::try_from(slot).expect("a player of 16");
    entry[..2].copy_from_slice(&team.to_le_bytes());
    entry[2..].copy_from_slice(&slot.to_le_bytes());
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_common::{FixedName, Tactics};
    use openswos_tac_resource::{OUTFIELD_PLAYERS, PlayerSpots, Spot};

    use super::*;
    use crate::career::roster::tests::{career, numbering};
    use crate::competition::team_pool::TeamPools;

    /// The selected team the shared career holds, its players of no nationality.
    const SELECTED: u16 = 0x0A02;

    /// The coach's nationality.
    const NATIONALITY: u8 = 7;

    /// A world without files.
    struct NoFiles;

    impl TeamFiles for NoFiles {
        fn records(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// The session's tactics: one, its formation the line-up's order.
    fn tactics() -> Vec<TeamTactics> {
        vec![TeamTactics {
            name: FixedName::from_bytes([0; 9]),
            players: std::array::from_fn(|_| PlayerSpots([[Spot::from(0); 5]; 7])),
            pairs: [None; OUTFIELD_PLAYERS],
            ball_out_of_play: Tactics::FourFourTwo,
        }]
    }

    /// The shared career as a national coach's of [`NATIONALITY`], his tables blank; the
    /// selected team's player 3 of his nationality, a striker, priced 9.
    fn coach() -> CareerState {
        let mut state = career();
        let scalars = &mut state.scalars;
        scalars.is_national_selector = 1;
        scalars.national_team_nationality = NATIONALITY;
        scalars.career_unavailable_player_lookup_table = vec![0xFF; SQUAD * ENTRY];
        scalars.career_unavailable_player_list = vec![0xFF; UNAVAILABLE * ENTRY];
        scalars.career_unavailable_player_names = vec![0; SQUAD * NAME_ENTRY];
        scalars.current_match_players = (0..32).collect();
        scalars.career_num_players = 18;
        let selected = &mut state.teams.selected[0];
        selected[TEAM_NAME_AT..TEAM_NAME_AT + 4].copy_from_slice(b"SEL\0");
        let at = PLAYERS_AT + 3 * PLAYER_LEN;
        selected[at] = NATIONALITY;
        selected[at + POSITION_AT] = 7 << POSITION_SHIFT;
        selected[at + 32] = 9;
        selected[at + GOALS.start] = 4;
        state
    }

    /// `f` with a reader of no files, a career's game or `game`.
    fn with_reader<T>(game: Game, f: impl FnOnce(&TeamReader<'_, NoFiles>) -> T) -> T {
        let numbering = numbering(false);
        f(&TeamReader {
            files: &NoFiles,
            numbering: &numbering,
            game,
            auto_advance: false,
        })
    }

    /// Whether the selected team's player `slot` may be called up in `state`.
    fn may(state: &CareerState, slot: usize) -> bool {
        with_reader(Game::Career, |reader| {
            may_call_up(state, reader, (SELECTED, slot))
        })
        .expect("checked")
    }

    #[test]
    fn a_player_of_the_coach_s_nation_free_to_come_may_be_called_up() {
        let state = coach();
        assert!(may(&state, 3));
        assert!(!may(&state, 2), "another nation's");
        assert!(!may(&state, PLAYERS), "past the team's 16");
        let season = with_reader(Game::Season, |reader| {
            may_call_up(&state, reader, (SELECTED, 3))
        });
        assert!(!season.expect("checked"), "a season's game");
        let mut club = coach();
        club.scalars.is_national_selector = 0;
        assert!(!may(&club, 3), "a club's manager");
        let mut gone = coach();
        gone.teams.selected[0][PLAYERS_AT + 3 * PLAYER_LEN + NAME_AT] = EMPTY;
        assert!(!may(&gone, 3), "no player");
    }

    #[test]
    fn a_player_in_the_squad_or_unavailable_may_not_be_called_up() {
        let mut called = coach();
        called.scalars.career_unavailable_player_lookup_table[8..12]
            .copy_from_slice(&[0x02, 0x0A, 3, 0]);
        assert!(!may(&called, 3), "in the squad");
        // Unavailable: by his team's global number (its record's, 0 here).
        let mut unavailable = coach();
        unavailable.scalars.career_unavailable_player_list[4..8].copy_from_slice(&[0, 0, 3, 0]);
        assert!(!may(&unavailable, 3));
        let mut short = coach();
        short.scalars.career_unavailable_player_list.pop();
        assert!(matches!(
            with_reader(Game::Career, |reader| may_call_up(
                &short,
                reader,
                (SELECTED, 3)
            )),
            Err(CallUpError::Table(15))
        ));
    }

    /// The selected team's player 3 added to `state`'s squad.
    fn add(state: &mut CareerState) -> Picked {
        with_reader(Game::Career, |reader| {
            add_picked(state, (reader, &tactics()), (SELECTED, 3))
        })
        .expect("added")
    }

    #[test]
    fn a_player_called_up_takes_the_first_empty_place_of_his_kind() {
        let mut state = coach();
        // Record 8 empty, a goalkeeper's (positions cycle by 8); record 5 an outfield one's.
        let mut team = state.club_team().expect("the club");
        team.set_name_byte(8, 0, EMPTY);
        team.set_name_byte(5, 0, EMPTY);
        state.set_club(&team).expect("set");
        assert_eq!(add(&mut state), Picked::InSquad);
        let club = state.club_players().expect("the club");
        assert_eq!(club.nationality(5).cast_unsigned(), NATIONALITY);
        assert_eq!(club.shirt(5), 6, "his shirt the place's");
        assert_eq!(club.goals(5, 0), 0, "his goals none");
        assert_eq!(club.name_byte(8, 0), EMPTY, "not a goalkeeper's");
        let scalars = &state.scalars;
        assert_eq!(&scalars.career_unavailable_player_names[85..89], b"SEL\0");
        assert_eq!(
            &scalars.career_unavailable_player_lookup_table[20..24],
            &[0x02, 0x0A, 3, 0]
        );
        assert_eq!(scalars.career_num_players, 19);
    }

    #[test]
    fn a_full_squad_or_none_of_his_kind_leaves_him_pending() {
        let mut state = coach();
        state.scalars.career_num_players = 19;
        let before = state.clone();
        assert_eq!(add(&mut state), Picked::Pending, "no place empty");
        assert_eq!(state, before);
        state.scalars.career_num_players = 20;
        assert_eq!(add(&mut state), Picked::Pending, "full");
        assert_eq!(state.scalars.career_num_players, 20);
    }

    #[test]
    fn a_place_past_the_sixteen_is_moved_down_to_the_lowest_empty_one() {
        let mut state = coach();
        // Record 17 empty, an outfield one's; record 8 empty, a goalkeeper's.
        let mut team = state.club_team().expect("the club");
        team.set_name_byte(17, 0, EMPTY);
        team.set_name_byte(8, 0, EMPTY);
        state.set_club(&team).expect("set");
        assert_eq!(add(&mut state), Picked::InSquad);
        let order = &state.scalars.current_match_players;
        assert_eq!(order[8], 17, "moved down to place 8");
        assert_eq!(&order[9..=17], &[8, 9, 10, 11, 12, 13, 14, 15, 16]);
        assert_eq!(order[18], 18, "the places past it kept");
    }

    #[test]
    fn a_squad_s_tactics_past_the_session_s_are_refused() {
        let mut state = coach();
        let mut team = state.club_team().expect("the club");
        team.set_name_byte(5, 0, EMPTY);
        team.set_tactics(1);
        state.set_club(&team).expect("set");
        let before = state.clone();
        let refused = with_reader(Game::Career, |reader| {
            add_picked(&mut state, (reader, &tactics()), (SELECTED, 3))
        });
        assert!(matches!(refused, Err(CallUpError::Tactics(1))));
        assert_eq!(state, before);
    }
}
