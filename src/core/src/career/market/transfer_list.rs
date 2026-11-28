//! The career club's transfer list (docs/PLAN.md M7 #6f; upstream src/transfer_market.c
//! `FindPlayerOnTransferMarket`, `AddPlayerToTransferMarket`, `RemovePlayerFromTransferMarket`):
//! the club's players it puts up for sale, by their records (`_playersOnTransferMarket`, the
//! save's `players_on_transfer_market_ids`).

use thiserror::Error;

use openswos_career_params_json_resource::UnsignedKnob;

use crate::career::params::CareerParams;
use crate::career::state::CareerState;

/// The transfer list counted past its entries (`_numPlayersOnTransferMarket`: upstream reads or
/// writes past them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("{0} players on the transfer list past its entries")]
pub struct TransferListError(pub u16);

/// The transfer list's players: its entries, as many as it counts.
fn listed(state: &CareerState) -> Result<&[u16], TransferListError> {
    let count = state.scalars.num_players_on_transfer_market;
    if count == 0 {
        return Ok(&[]);
    }
    state
        .scalars
        .players_on_transfer_market_ids
        .as_ref()
        .and_then(|list| list.get(..usize::from(count)))
        .ok_or(TransferListError(count))
}

/// Whether the club's player of record `slot` is on the transfer list
/// (`FindPlayerOnTransferMarket`).
///
/// # Errors
///
/// A [`TransferListError`].
pub fn find(state: &CareerState, slot: u16) -> Result<bool, TransferListError> {
    Ok(listed(state)?.contains(&slot))
}

/// The club's player of record `slot` put on the transfer list (`AddPlayerToTransferMarket`):
/// none while it holds the params' `transfer_list_capacity`.
///
/// # Errors
///
/// A [`TransferListError`] past the list's entries; the state is left.
pub fn add(
    state: &mut CareerState,
    params: &CareerParams,
    slot: u16,
) -> Result<(), TransferListError> {
    let scalars = &mut state.scalars;
    let count = scalars.num_players_on_transfer_market;
    if count >= params.unsigned(UnsignedKnob::TransferListCapacity) {
        return Ok(());
    }
    let entry = scalars
        .players_on_transfer_market_ids
        .as_mut()
        .and_then(|list| list.get_mut(usize::from(count)))
        .ok_or(TransferListError(count))?;
    *entry = slot;
    scalars.num_players_on_transfer_market = count + 1;
    Ok(())
}

/// The club's player of record `slot` off the transfer list (`RemovePlayerFromTransferMarket`):
/// the entries after his moved up, one fewer.
///
/// # Errors
///
/// A [`TransferListError`]; the state is left.
pub fn remove(state: &mut CareerState, slot: u16) -> Result<(), TransferListError> {
    let count = usize::from(state.scalars.num_players_on_transfer_market);
    let Some(found) = listed(state)?.iter().position(|&id| id == slot) else {
        return Ok(());
    };
    let scalars = &mut state.scalars;
    if let Some(list) = scalars.players_on_transfer_market_ids.as_mut() {
        list.copy_within(found + 1..count, found);
    }
    scalars.num_players_on_transfer_market -= 1;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::career;

    #[test]
    fn a_player_is_listed_found_and_taken_off() {
        let mut state = career();
        let params = CareerParams::default();
        assert_eq!(find(&state, 3), Ok(false));
        add(&mut state, &params, 3).expect("listed");
        add(&mut state, &params, 7).expect("listed");
        assert_eq!((find(&state, 3), find(&state, 7)), (Ok(true), Ok(true)));
        remove(&mut state, 3).expect("taken off");
        assert_eq!(
            state.scalars.players_on_transfer_market_ids,
            Some(vec![7, 7, 0, 0, 0])
        );
        assert_eq!(
            (
                find(&state, 3),
                state.scalars.num_players_on_transfer_market
            ),
            (Ok(false), 1)
        );
        remove(&mut state, 9).expect("none");
        assert_eq!(state.scalars.num_players_on_transfer_market, 1);
    }

    #[test]
    fn a_full_list_takes_none_and_one_past_its_entries_is_refused() {
        let mut state = career();
        let params = CareerParams::default();
        let capacity = params.unsigned(UnsignedKnob::TransferListCapacity);
        state.scalars.num_players_on_transfer_market = capacity;
        state.scalars.players_on_transfer_market_ids = Some(vec![0; usize::from(capacity) + 1]);
        add(&mut state, &params, 3).expect("full");
        assert_eq!(state.scalars.num_players_on_transfer_market, capacity);
        state.scalars.num_players_on_transfer_market = capacity + 2;
        assert_eq!(find(&state, 3), Err(TransferListError(capacity + 2)));
    }
}
