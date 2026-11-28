//! A player removed from the career club (upstream src/teams.c `RemovePlayerFromTeam`,
//! `Career_RemovePlayerFromSelectedTeamRoster`, `findReplacementPlayerByPositionOrder`,
//! `GetPlayerSlotIndexByPlayerNumber`'s club path; src/transfer_market.c
//! `Career_RemovePlayerFromTeamInternal`'s club path, `RemovePlayerFromTransferMarket`;
//! src/training_match.c `TrainingMatch_RemoveSavedPlayerId`): his offers and his place on the
//! transfer list gone, his goals counted among the removed players', his wage gone; a starter's
//! place taken by the best substitute of his position's order, a substitute's by the best reserve
//! (a squad of 16 keeping his record for a new trialist instead); the line-up closed up, his name
//! marked removed, the training match's players closed up; the club's values reckoned again, the
//! offers pruned.

use openswos_rng::Rng;

use super::{
    POSITION_SHIFT, Roster, RosterError, STARTERS, WorldSquad, checked, numbers_kept, ordered,
    record_of,
};
use crate::career::market::{prune_offers, remove_player_from_offers};
use crate::career::state::CareerState;
use crate::career::tables::REPLACEMENT_ORDERS;
use crate::career::trialist::generate_trialist;
use crate::career::wages::{remove_wage, update_wage};
use crate::sim::CAREER_LINE_UP;

/// The line-up's places of the squad: the starters and the substitutes (`0x10`).
const SQUAD: usize = 16;

/// A player not found in the line-up (`GetPlayerSlotIndexByPlayerNumber`, the club's).
const NOT_IN_LINE_UP: u16 = 0x2617;

/// No replacement of any position (`findReplacementPlayerByPositionOrder`).
const NO_REPLACEMENT: u16 = 0x2719;

/// A player not among the training match's (`TrainingMatch_RemoveSavedPlayerId`).
const NOT_SAVED: u16 = 0x1231;

/// None (a selected player's place, the training match's kept player's: `0xFFFF`).
const NONE: u16 = u16::MAX;

/// The line-up's end past its players (`0xFF`), the training match's (`0xAA`).
const LINE_UP_END: u8 = 0xFF;

/// See [`LINE_UP_END`].
const SAVED_END: u8 = 0xAA;

/// A removed player's name's first bytes (`*ERR* `).
const REMOVED_NAME: &[u8] = b"*ERR* ";

/// A trialist's form byte (`PLAYER_FORM_TRIALIST`), a reserve's (`PLAYER_FORM_RESERVE`).
const TRIAL_FORMS: [u8; 2] = [0x9B, 0x9A];

/// A team's players' values to be reckoned again (`TEAM_VALUES_DIRTY`).
const VALUES_DIRTY: u8 = 1;

/// A player's goals' columns (`goalStats[4]`).
const GOALS_COLUMNS: usize = 4;

/// The club's player of record `slot` removed (`RemovePlayerFromTeam`): his offers gone
/// (`RemovePlayerFromTransferOffers`), his place on the transfer list, the selected player's
/// place when his; his record from the squad (`remove_from_roster`); the club's values to be
/// reckoned again, its offers pruned.
///
/// # Errors
///
/// A [`RosterError`]; the state is left (the generator moved).
pub fn remove_player<W: WorldSquad>(
    state: &mut CareerState,
    roster: &mut Roster<'_, W>,
    slot: usize,
    rng: &mut Rng,
) -> Result<(), RosterError> {
    let ordinal = u8::try_from(slot)
        .ok()
        .filter(|_| slot < CAREER_LINE_UP)
        .ok_or(RosterError::Record(slot))?;
    let mut next = state.clone();
    let club = next.scalars.sel_team_number;
    remove_player_from_offers(&mut next, club, ordinal)?;
    remove_from_transfer_list(&mut next, slot)?;
    if usize::from(next.scalars.sel_team_selected_player_position) == slot {
        next.scalars.sel_team_selected_player_position = NONE;
    }
    remove_from_roster(&mut next, roster, slot, rng)?;
    let mut club = next.club_team()?;
    club.set_values_dirty(VALUES_DIRTY);
    next.set_club(&club)?;
    prune_offers(&mut next, roster.params)?;
    *state = next;
    Ok(())
}

/// The club's player of record `slot` off the transfer list (`RemovePlayerFromTransferMarket`):
/// the entries after his moved up, one fewer.
fn remove_from_transfer_list(state: &mut CareerState, slot: usize) -> Result<(), RosterError> {
    let scalars = &mut state.scalars;
    let count = scalars.num_players_on_transfer_market;
    if count == 0 {
        return Ok(());
    }
    let list = scalars
        .players_on_transfer_market_ids
        .as_mut()
        .filter(|list| list.len() >= usize::from(count))
        .ok_or(RosterError::TransferList(count))?;
    let listed = usize::from(count);
    if let Some(found) = list[..listed]
        .iter()
        .position(|&id| usize::from(id) == slot)
    {
        list.copy_within(found + 1..listed, found);
        scalars.num_players_on_transfer_market = count - 1;
    }
    Ok(())
}

/// The club's player of record `slot` out of its squad
/// (`Career_RemovePlayerFromSelectedTeamRoster`): the world told; his goals added to the removed
/// players'; his wage gone; a starter's place taken by the best substitute of his position's
/// order, then (as a substitute's) by the best reserve, the two swapping places and (unless the
/// club keeps its numbers) shirts; with 16 players his record a new trialist instead, its wage
/// reckoned; else the line-up closed up from his last place, his name marked removed, the
/// training match's players closed up (`remove_saved`), one player fewer.
fn remove_from_roster<W: WorldSquad>(
    state: &mut CareerState,
    roster: &mut Roster<'_, W>,
    slot: usize,
    rng: &mut Rng,
) -> Result<(), RosterError> {
    roster.world.own_leaving(state, slot);
    let players = checked(state)?;
    let team = state.club_players()?;
    let accum = state
        .scalars
        .removed_player_stat_accum
        .first_mut()
        .ok_or(RosterError::Entries(0))?;
    for column in 0..GOALS_COLUMNS {
        *accum = accum.wrapping_add(u16::from(team.goals(slot, column)));
    }
    remove_wage(state, slot)?;
    let place = line_up_place(state, slot, players)?;
    let bench = if place < STARTERS {
        let substitute = replacement(state, place, (STARTERS, SQUAD))?;
        swap(state, roster, (place, substitute))?;
        substitute
    } else {
        place
    };
    let (from, record) = if bench < SQUAD {
        if players == SQUAD {
            let record = record_of(state.scalars.current_match_players[bench])?;
            generate_trialist(state, roster.numbering, record, rng)?;
            let facts = roster.world.wage_facts(state, record);
            update_wage(state, roster.params, record, facts)?;
            return Ok(());
        }
        let reserve = replacement(state, bench, (SQUAD, players))?;
        swap(state, roster, (bench, reserve))?;
        (reserve, state.scalars.current_match_players[reserve])
    } else {
        (bench, state.scalars.current_match_players[bench])
    };
    close_up(state, from, players)?;
    let record = record_of(record)?;
    let mut team = state.club_players()?;
    for (at, &byte) in REMOVED_NAME.iter().enumerate() {
        team.set_name_byte(record, at, byte);
    }
    state.set_club_players(&team)?;
    remove_saved(state, record, players)?;
    state.scalars.career_num_players = state.scalars.career_num_players.wrapping_sub(1);
    Ok(())
}

/// The place of the club's line-up that fields record `slot` (`GetPlayerSlotIndexByPlayerNumber`,
/// the club's: its first place looked at whatever its players).
fn line_up_place(state: &CareerState, slot: usize, players: usize) -> Result<usize, RosterError> {
    let line_up = &state.scalars.current_match_players;
    let mut place = 0;
    while usize::from(line_up[place]) != slot {
        place += 1;
        if place >= players {
            return Err(RosterError::Halt(NOT_IN_LINE_UP));
        }
    }
    Ok(place)
}

/// The place among `start..end` of the club's order whose player takes place `leaving`'s
/// (`findReplacementPlayerByPositionOrder`): by the leaving player's position's order of
/// positions, the first position with a player among them; of them a regular player before a
/// trialist or a reserve, else the dearest (the first of a price; one priced past 127 never, as
/// upstream's signed compare against none).
fn replacement(
    state: &CareerState,
    leaving: usize,
    (start, end): (usize, usize),
) -> Result<usize, RosterError> {
    let team = state.club_players()?;
    let position = team.position_and_face(ordered(state, leaving)?) >> POSITION_SHIFT;
    let trial = |record: usize| TRIAL_FORMS.contains(&team.form(record).cast_unsigned());
    for &wanted in &REPLACEMENT_ORDERS[usize::from(position)] {
        let mut best: Option<(usize, usize)> = None;
        let mut best_price: i8 = -1;
        for place in start..end {
            let record = ordered(state, place)?;
            if team.position_and_face(record) >> POSITION_SHIFT != wanted {
                continue;
            }
            let price = team.price(record);
            let accept = match best {
                Some((_, kept)) if best_price >= 0 => match (trial(record), trial(kept)) {
                    (true, false) => false,
                    (false, true) => true,
                    (true, true) | (false, false) => best_price < price,
                },
                Some(_) | None => best_price < price,
            };
            if accept {
                best = Some((place, record));
                best_price = price;
            }
        }
        if let Some((place, _)) = best {
            return Ok(place);
        }
    }
    Err(RosterError::Halt(NO_REPLACEMENT))
}

/// The club's line-up's places `a` and `b` swapped, and (unless the club keeps its numbers) the
/// shirts of the players they then field.
fn swap<W>(
    state: &mut CareerState,
    roster: &Roster<'_, W>,
    (a, b): (usize, usize),
) -> Result<(), RosterError> {
    state.scalars.current_match_players.swap(a, b);
    if numbers_kept(state, roster.numbering)? {
        return Ok(());
    }
    let line_up = &state.scalars.current_match_players;
    let (first, second) = (record_of(line_up[a])?, record_of(line_up[b])?);
    let mut team = state.club_players()?;
    let shirt = team.shirt(second);
    team.set_shirt(second, team.shirt(first));
    team.set_shirt(first, shirt);
    state.set_club_players(&team)?;
    Ok(())
}

/// The club's line-up closed up from place `from`: the places after it moved up, its last
/// player's place its end.
fn close_up(state: &mut CareerState, from: usize, players: usize) -> Result<(), RosterError> {
    let line_up = &mut state.scalars.current_match_players;
    let end = if players - from >= 2 {
        line_up.copy_within(from + 1..players, from);
        players - 1
    } else {
        from
    };
    *line_up
        .get_mut(end)
        .ok_or(RosterError::Entries(CAREER_LINE_UP))? = LINE_UP_END;
    Ok(())
}

/// Record `record` off the training match's players (`TrainingMatch_RemoveSavedPlayerId`): its
/// kept player's place none when his; his last place among the club's players (upstream halts
/// without one); a starter's place taken by the dearest substitute of his position (the first
/// substitute when none; the substitute given his shirt); the places after closed up, the
/// club's last one's end.
fn remove_saved(state: &mut CareerState, record: usize, players: usize) -> Result<(), RosterError> {
    let scalars = &mut state.scalars;
    if usize::from(scalars.training_match_saved_player_pos) == record {
        scalars.training_match_saved_player_pos = NONE;
    }
    let saved = &state.scalars.training_match_saved_players;
    let found = (0..players)
        .rev()
        .find(|&place| usize::from(saved[place]) == record)
        .ok_or(RosterError::Halt(NOT_SAVED))?;
    let mut from = found;
    if found < STARTERS {
        let position = state.club_players()?.position_and_face(record) >> POSITION_SHIFT;
        let club = state.club_team()?;
        let mut best: (i8, usize) = (-1, STARTERS);
        for (place, &byte) in saved.iter().enumerate().take(players).skip(STARTERS) {
            let substitute = record_of(byte)?;
            if club.position_and_face(substitute) >> POSITION_SHIFT != position {
                continue;
            }
            let price = club.price(substitute);
            if price > best.0 {
                best = (price, place);
            }
        }
        // None of his position: the first substitute's place (upstream's, its price none).
        let (_, best) = best;
        let (removed, substitute) = (usize::from(saved[found]), usize::from(saved[best]));
        let shirts = &mut state.scalars.training_match_saved_shirt_nums;
        let shirt = *shirts.get(removed).ok_or(RosterError::Record(removed))?;
        *shirts
            .get_mut(substitute)
            .ok_or(RosterError::Record(substitute))? = shirt;
        let saved = &mut state.scalars.training_match_saved_players;
        saved[found] = saved[best];
        from = best;
    }
    let saved = &mut state.scalars.training_match_saved_players;
    if from + 2 <= players {
        saved.copy_within(from + 1..players, from);
    }
    saved[players - 1] = SAVED_END;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::{
        DRAWN_NAME, PLAYERS, career, fixed, numbering, set_form, with_roster,
    };

    /// The club's player of record `slot` removed, by the default params, a numbering of no
    /// squad numbers, the generator's draws all 0.
    fn removed(state: &mut CareerState, slot: usize) -> Result<(), RosterError> {
        with_roster(&numbering(false), |roster| {
            remove_player(state, roster, slot, &mut fixed(0))
        })
    }

    #[test]
    fn a_reserve_leaves_and_the_line_up_and_the_training_match_close_up() {
        let mut state = career();
        let mut team = state.club_team().expect("the club");
        for column in 0..GOALS_COLUMNS {
            team.set_goals(18, column, u8::try_from(column + 1).expect("goals"));
        }
        team.set_values_dirty(0);
        state.set_club(&team).expect("the club set");
        state.scalars.weekly_wage_by_player_index[18] = 7;
        removed(&mut state, 18).expect("removed");
        let scalars = &state.scalars;
        assert_eq!(scalars.career_num_players, PLAYERS - 1);
        assert_eq!(scalars.current_match_players[18..20], [19, LINE_UP_END]);
        assert_eq!(
            scalars.training_match_saved_players[18..20],
            [19, SAVED_END]
        );
        assert_eq!(scalars.removed_player_stat_accum, [10]);
        assert_eq!(scalars.weekly_wage_by_player_index[18], 0);
        let team = state.club_team().expect("the club");
        let name: Vec<u8> = (0..REMOVED_NAME.len())
            .map(|at| team.name_byte(18, at))
            .collect();
        assert_eq!(name, REMOVED_NAME);
        assert_eq!(team.values_dirty(), VALUES_DIRTY);
    }

    #[test]
    fn a_starter_s_place_is_taken_by_his_position_s_best_substitute_and_reserve() {
        let mut state = career();
        // Record 3 a defender (3): substitute 11 the only defender among 11 to 15, reserve 19
        // the only one among 16 to 19.
        removed(&mut state, 3).expect("removed");
        let line_up = &state.scalars.current_match_players;
        assert_eq!(
            (line_up[3], line_up[11], line_up[19]),
            (11, 19, LINE_UP_END)
        );
        let team = state.club_team().expect("the club");
        // The shirts swapped twice: 11 wears 3's 4, 19 wears 11's 12.
        assert_eq!((team.shirt(11), team.shirt(19)), (4, 12));
        // The training match's: its defenders 11 and 19 (prices 1 and 9), 19 the dearest.
        let scalars = &state.scalars;
        assert_eq!(scalars.training_match_saved_players[3], 19);
        assert_eq!(scalars.training_match_saved_players[19], SAVED_END);
        assert_eq!(scalars.training_match_saved_shirt_nums[19], 4);
    }

    #[test]
    fn a_squad_number_kept_is_not_swapped() {
        let mut state = career();
        with_roster(&numbering(true), |roster| {
            remove_player(&mut state, roster, 3, &mut fixed(0))
        })
        .expect("removed");
        let team = state.club_team().expect("the club");
        assert_eq!((team.shirt(11), team.shirt(19)), (12, 20));
    }

    #[test]
    fn a_squad_of_16_keeps_the_record_for_a_trialist() {
        let mut state = career();
        state.scalars.career_num_players = 16;
        removed(&mut state, 12).expect("removed");
        assert_eq!(state.scalars.career_num_players, 16);
        assert_eq!(
            state.scalars.current_match_players[..16],
            (0..16).collect::<Vec<_>>()[..]
        );
        let team = state.club_team().expect("the club");
        let name: Vec<u8> = (0..DRAWN_NAME.len())
            .map(|at| team.name_byte(12, at))
            .collect();
        assert_eq!(name, DRAWN_NAME);
        assert_eq!(team.form(12), 0);
    }

    #[test]
    fn a_regular_player_takes_the_place_before_a_trialist_and_the_dearer_first() {
        let mut state = career();
        // Goalkeepers 11 (a trialist, dearer) and 12, both of the first position looked at.
        let mut team = state.club_team().expect("the club");
        team.set_position_and_face(12, 0);
        team.set_price(11, 9);
        state.set_club(&team).expect("the club set");
        assert_eq!(replacement(&state, 0, (STARTERS, SQUAD)), Ok(12));
        set_form(&mut state, 11, TRIAL_FORMS[0]);
        team = state.club_team().expect("the club");
        team.set_position_and_face(11, 0);
        state.set_club(&team).expect("the club set");
        assert_eq!(replacement(&state, 0, (STARTERS, SQUAD)), Ok(12));
        set_form(&mut state, 11, 0);
        assert_eq!(replacement(&state, 0, (STARTERS, SQUAD)), Ok(11));
        // A price past 127 is never taken: the next position of the order with a player, a
        // midfielder (6: record 14).
        let mut team = state.club_team().expect("the club");
        team.set_price(11, -1);
        team.set_price(12, -2);
        state.set_club(&team).expect("the club set");
        assert_eq!(replacement(&state, 0, (STARTERS, SQUAD)), Ok(14));
        assert_eq!(
            replacement(&state, 0, (SQUAD, SQUAD)),
            Err(RosterError::Halt(NO_REPLACEMENT))
        );
    }

    #[test]
    fn the_transfer_list_and_the_kept_places_lose_the_player() {
        let mut state = career();
        state.scalars.players_on_transfer_market_ids = Some(vec![3, 18, 7, 0, 0]);
        state.scalars.num_players_on_transfer_market = 3;
        state.scalars.sel_team_selected_player_position = 18;
        state.scalars.training_match_saved_player_pos = 18;
        removed(&mut state, 18).expect("removed");
        let scalars = &state.scalars;
        assert_eq!(
            scalars.players_on_transfer_market_ids,
            Some(vec![3, 7, 7, 0, 0])
        );
        assert_eq!(scalars.num_players_on_transfer_market, 2);
        assert_eq!(scalars.sel_team_selected_player_position, NONE);
        assert_eq!(scalars.training_match_saved_player_pos, NONE);
        let mut state = career();
        state.scalars.players_on_transfer_market_ids = Some(vec![3]);
        state.scalars.num_players_on_transfer_market = 2;
        assert_eq!(removed(&mut state, 18), Err(RosterError::TransferList(2)));
    }

    #[test]
    fn upstream_s_halts_are_refused_and_the_state_left() {
        let mut state = career();
        let before = state.clone();
        assert_eq!(
            removed(&mut state, 25),
            Err(RosterError::Halt(NOT_IN_LINE_UP))
        );
        assert_eq!(state, before);
        state.scalars.career_num_players = 15;
        assert_eq!(
            removed(&mut state, 12),
            Err(RosterError::Halt(NO_REPLACEMENT))
        );
        let mut state = career();
        state.scalars.training_match_saved_players[18] = 30;
        assert_eq!(removed(&mut state, 18), Err(RosterError::Halt(NOT_SAVED)));
        assert_eq!(removed(&mut state, 32), Err(RosterError::Record(32)));
    }

    #[test]
    fn the_line_up_closes_up_to_its_end() {
        let mut state = career();
        close_up(&mut state, 19, 20).expect("closed");
        assert_eq!(state.scalars.current_match_players[19], LINE_UP_END);
        close_up(&mut state, 5, 20).expect("closed");
        assert_eq!(state.scalars.current_match_players[5..8], [6, 7, 8]);
        assert_eq!(state.scalars.current_match_players[19], LINE_UP_END);
        assert_eq!(line_up_place(&state, 6, 20), Ok(5));
    }
}
