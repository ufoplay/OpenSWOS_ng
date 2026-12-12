//! The career's markets' lists (docs/PLAN.md M7 #6b; upstream src/transfer_market.c): the
//! transfer pool's and the offers' swap slots left (`GetRemainingTransferPoolSlots`,
//! `GetRemainingOfferSwapSlots`), the offers removed and pruned against the club's limits
//! (`RemoveTransferOfferAtIndex`, `PrunePlayerOffersAgainstRosterLimits`,
//! `RemovePlayerFromTransferOffers`), the career contest's and the foreign market's players
//! found, added, removed (`IsPlayerInCareerContest`, `AddPlayerToCareerContest`,
//! `RemovePlayerFromCareerContest`, `FindForeignMarketPlayer`, `AddForeignMarketPlayer`,
//! `RemoveForeignMarketPlayer`, `FindPlayerInCareerOrForeignMarket`).

pub mod fill;
pub mod foreign;
pub mod season;
pub mod transfer_list;

use thiserror::Error;

use openswos_career_params_json_resource::UnsignedKnob;

use super::params::CareerParams;
use super::state::{CareerState, TRANSFER_OFFER_LEN, TRANSFER_OFFERS};

/// A market list's entry's bytes: its team's country, its ordinal, the player's place, a pad.
const ENTRY_LEN: usize = 4;

/// The career contest's players at most (`HOME_MARKET_MAX`).
const CONTEST_MOST: u16 = 25;

/// The transfer quota's mode that limits buys by the pool's room.
const POOL_QUOTA: u16 = 1;

/// The most room a pool's quota reports (a signed word's).
const MOST_ROOM: u32 = 32_767;

/// The career club's line-up's places: a full squad (`0x20`).
const FULL_SQUAD: u16 = 32;

/// An offer's record's offsets: the offering team (a host word), the two players wanted, the
/// swap player and the extra player offered (signed bytes, below zero none).
const TEAM_OFFERING: usize = 0;

/// See [`TEAM_OFFERING`].
const PRIMARY: usize = 2;

/// See [`TEAM_OFFERING`].
const SECOND: usize = 3;

/// See [`TEAM_OFFERING`].
const SWAP: usize = 4;

/// See [`TEAM_OFFERING`].
const EXTRA: usize = 5;

/// Why a market's list cannot change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MarketError {
    /// The offers counted past the table's five (upstream reads and writes past it).
    #[error("{0} offers past the table's")]
    Offers(u16),
    /// An offer removed past the table's five, the ones after it moved (upstream writes past
    /// it).
    #[error("offer {0} past the table's")]
    OfferIndex(u16),
    /// A list's players counted past its bytes (upstream reads or writes past them).
    #[error("a list's {0} players past its bytes")]
    List(u16),
    /// The season's quota spread over no season left (upstream divides by zero).
    #[error("no season left to spread the transfer quota over")]
    NoSeasonLeft,
}

/// An offer's record.
type Offer = [u8; TRANSFER_OFFER_LEN];

/// The offering team of `offer`.
fn team_offering(offer: &Offer) -> u16 {
    u16::from_le_bytes([offer[TEAM_OFFERING], offer[TEAM_OFFERING + 1]])
}

/// Whether `offer`'s player at `at` is one (a signed byte not below zero).
fn named(offer: &Offer, at: usize) -> bool {
    offer[at].cast_signed() >= 0
}

/// The transfer pool's slots left (`GetRemainingTransferPoolSlots`): under the pool's quota, its
/// room (the foreign pool's capacity less its players, at most 32,767); else the season's
/// limit less those used, none past it.
#[must_use]
pub fn remaining_pool_slots(state: &CareerState, params: &CareerParams) -> u16 {
    let scalars = &state.scalars;
    if params.unsigned(UnsignedKnob::TransferQuotaMode) == POOL_QUOTA {
        let used = u32::from(scalars.num_foreign_market_players_2);
        let capacity = u32::from(params.unsigned(UnsignedKnob::ForeignPoolCapacity));
        let room = capacity.saturating_sub(used).min(MOST_ROOM);
        return u16::try_from(room).expect("at most a signed word");
    }
    scalars
        .transfer_pool_slot_limit
        .saturating_sub(scalars.transfer_pool_slots_used)
}

/// The offers' swap slots left (`GetRemainingOfferSwapSlots`): none past the limit when the
/// capacities are raised, or under the pool's quota once the limit or the pool is reached; else
/// the season's limit less those used, in a word that wraps.
#[must_use]
pub fn remaining_swap_slots(state: &CareerState, params: &CareerParams) -> u16 {
    let scalars = &state.scalars;
    let (used, limit) = (scalars.offer_swap_slots_used, scalars.offer_swap_slot_limit);
    if params.capacities_raised() && used > limit {
        return 0;
    }
    let pool_full =
        scalars.num_foreign_market_players_2 >= params.unsigned(UnsignedKnob::ForeignPoolCapacity);
    if params.unsigned(UnsignedKnob::TransferQuotaMode) == POOL_QUOTA
        && (used >= limit || pool_full)
    {
        return 0;
    }
    limit.wrapping_sub(used)
}

/// The offer at `index` removed (`RemoveTransferOfferAtIndex`): those after it moved down one,
/// the offers counted one fewer.
///
/// # Errors
///
/// [`MarketError::Offers`] when the move reaches past the table; the state is left.
pub fn remove_offer(state: &mut CareerState, index: u16) -> Result<(), MarketError> {
    let scalars = &state.scalars;
    let offers = scalars.num_offers;
    let remaining = i32::from(offers.cast_signed()) - i32::from(index.cast_signed()) - 2;
    let remaining = i32::from(low_half(remaining));
    if remaining >= 0 {
        let from = usize::from(index);
        let last = from + usize::try_from(remaining).expect("not below zero") + 1;
        if last >= TRANSFER_OFFERS {
            return Err(if from >= TRANSFER_OFFERS {
                MarketError::OfferIndex(index)
            } else {
                MarketError::Offers(offers)
            });
        }
        state
            .markets
            .transfer_offers
            .copy_within(from + 1..=last, from);
    }
    state.scalars.num_offers = offers.wrapping_sub(1);
    Ok(())
}

/// The offers pruned against the club's limits (`PrunePlayerOffersAgainstRosterLimits`): with no
/// swap slot left, none; else each in turn removed (and the walk begun again) when it wants a
/// second player and one swap slot is left, or offers a swap player with no pool slot left (or
/// one, an extra player offered too); then, a full squad, each that offers an extra player and
/// wants no second one.
///
/// # Errors
///
/// [`MarketError::Offers`] when the offers are counted past the table; the state is left.
pub fn prune_offers(state: &mut CareerState, params: &CareerParams) -> Result<(), MarketError> {
    let mut next = state.clone();
    'first: while next.scalars.num_offers != 0 {
        let swaps = remaining_swap_slots(&next, params);
        if swaps == 0 {
            next.scalars.num_offers = 0;
            break;
        }
        let pool = remaining_pool_slots(&next, params);
        for index in 0..next.scalars.num_offers {
            let offer = offer_at(&next, index)?;
            let pruned = (named(&offer, SECOND) && swaps == 1)
                || (named(&offer, SWAP) && (pool == 0 || (pool < 2 && named(&offer, EXTRA))));
            if pruned {
                remove_offer(&mut next, index)?;
                continue 'first;
            }
        }
        break;
    }
    if next.scalars.career_num_players >= FULL_SQUAD {
        'second: while next.scalars.num_offers != 0 {
            for index in 0..next.scalars.num_offers {
                let offer = offer_at(&next, index)?;
                if named(&offer, EXTRA) && !named(&offer, SECOND) {
                    remove_offer(&mut next, index)?;
                    continue 'second;
                }
            }
            break;
        }
    }
    *state = next;
    Ok(())
}

/// The offer at `index`, within the table.
fn offer_at(state: &CareerState, index: u16) -> Result<Offer, MarketError> {
    state
        .markets
        .transfer_offers
        .get(usize::from(index))
        .copied()
        .ok_or(MarketError::Offers(state.scalars.num_offers))
}

/// The offers that name team `team`'s player `ordinal` removed
/// (`RemovePlayerFromTransferOffers`): one for one of the club's players it wants (the career
/// club's), or one offering it from `team` (its swap or extra player), each removal walking
/// again from the first.
///
/// # Errors
///
/// [`MarketError::Offers`] when the offers are counted past the table; the state is left.
pub fn remove_player_from_offers(
    state: &mut CareerState,
    team: u16,
    ordinal: u8,
) -> Result<(), MarketError> {
    let mut next = state.clone();
    let club = next.scalars.sel_team_number == team;
    'walk: while next.scalars.num_offers != 0 {
        for index in 0..next.scalars.num_offers {
            let offer = offer_at(&next, index)?;
            let wanted = club && (offer[PRIMARY] == ordinal || offer[SECOND] == ordinal);
            let offered = team_offering(&offer) == team
                && (offer[SWAP] == ordinal || offer[EXTRA] == ordinal);
            if wanted || offered {
                remove_offer(&mut next, index)?;
                continue 'walk;
            }
        }
        break;
    }
    *state = next;
    Ok(())
}

/// A market list: the career contest's or the foreign market's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    /// The career contest's players (`_homeMarketPlayers`, 25 at most).
    Contest,
    /// The foreign market's players (`_foreignMarketPlayers`, `foreign_listing_capacity` at
    /// most).
    Foreign,
}

/// The list's bytes and its count.
fn list_of(state: &CareerState, list: List) -> (&Vec<u8>, u16) {
    let scalars = &state.scalars;
    match list {
        List::Contest => (
            &scalars.home_market_players,
            scalars.num_home_market_players,
        ),
        List::Foreign => (
            &scalars.foreign_market_players,
            scalars.num_foreign_market_players,
        ),
    }
}

/// The list's place of team `team`'s player `ordinal` (`IsPlayerInCareerContest`,
/// `FindForeignMarketPlayer`): the first entry of its team and its place.
///
/// # Errors
///
/// [`MarketError::List`] when its players are counted past its bytes.
pub fn find(
    state: &CareerState,
    list: List,
    (team, ordinal): (u16, u8),
) -> Result<Option<u16>, MarketError> {
    let (bytes, count) = list_of(state, list);
    for index in 0..count {
        let at = usize::from(index) * ENTRY_LEN;
        let entry = bytes
            .get(at..at + ENTRY_LEN)
            .ok_or(MarketError::List(count))?;
        if u16::from_be_bytes([entry[0], entry[1]]) == team && entry[2] == ordinal {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

/// Whether team `team`'s player `ordinal` is in either list (`FindPlayerInCareerOrForeignMarket`,
/// its answer the other way round: upstream's 0 is found).
///
/// # Errors
///
/// As [`find`].
pub fn in_either(state: &CareerState, player: (u16, u8)) -> Result<bool, MarketError> {
    Ok(find(state, List::Contest, player)?.is_some()
        || find(state, List::Foreign, player)?.is_some())
}

/// Team `team`'s player `ordinal` added at the list's end (`AddPlayerToCareerContest`,
/// `AddForeignMarketPlayer`): none when it is full (its pad byte left as it was).
///
/// # Errors
///
/// [`MarketError::List`] when the entry lies past its bytes; the state is left.
pub fn add(
    state: &mut CareerState,
    params: &CareerParams,
    list: List,
    (team, ordinal): (u16, u8),
) -> Result<bool, MarketError> {
    let most = match list {
        List::Contest => CONTEST_MOST,
        List::Foreign => params.unsigned(UnsignedKnob::ForeignListingCapacity),
    };
    let scalars = &mut state.scalars;
    let (bytes, count) = match list {
        List::Contest => (
            &mut scalars.home_market_players,
            &mut scalars.num_home_market_players,
        ),
        List::Foreign => (
            &mut scalars.foreign_market_players,
            &mut scalars.num_foreign_market_players,
        ),
    };
    if *count >= most {
        return Ok(false);
    }
    let at = usize::from(*count) * ENTRY_LEN;
    let entry = bytes
        .get_mut(at..at + ENTRY_LEN)
        .ok_or(MarketError::List(*count))?;
    let [country, team_ordinal] = team.to_be_bytes();
    entry[..3].copy_from_slice(&[country, team_ordinal, ordinal]);
    *count += 1;
    Ok(true)
}

/// Team `team`'s player `ordinal` removed from the list (`RemovePlayerFromCareerContest`,
/// `RemoveForeignMarketPlayer`): the entries after it moved down one, the list one fewer.
///
/// # Errors
///
/// [`MarketError::List`] when its players are counted past its bytes; the state is left.
pub fn remove(state: &mut CareerState, list: List, player: (u16, u8)) -> Result<(), MarketError> {
    let Some(index) = find(state, list, player)? else {
        return Ok(());
    };
    let scalars = &mut state.scalars;
    let (bytes, count) = match list {
        List::Contest => (
            &mut scalars.home_market_players,
            &mut scalars.num_home_market_players,
        ),
        List::Foreign => (
            &mut scalars.foreign_market_players,
            &mut scalars.num_foreign_market_players,
        ),
    };
    let from = usize::from(index) * ENTRY_LEN;
    let end = usize::from(*count) * ENTRY_LEN;
    if end > bytes.len() {
        return Err(MarketError::List(*count));
    }
    bytes.copy_within(from + ENTRY_LEN..end, from);
    *count -= 1;
    Ok(())
}

/// The low half of `value`, signed.
fn low_half(value: i32) -> i16 {
    let [low, high, _, _] = value.to_le_bytes();
    i16::from_le_bytes([low, high])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_sim::CAREER_RECORD_LEN;

    /// The club's number.
    const CLUB: u16 = 0x0B01;

    fn state() -> CareerState {
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            home_market_players: vec![0; 100],
            foreign_market_players: vec![0; 180],
            offer_swap_slot_limit: 3,
            transfer_pool_slot_limit: 4,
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

    /// An offer from `team` for the club's `wanted` players, offering `offered` ones.
    fn offer(team: u16, wanted: [u8; 2], offered: [u8; 2]) -> Offer {
        let mut offer = [0; TRANSFER_OFFER_LEN];
        offer[..2].copy_from_slice(&team.to_le_bytes());
        offer[PRIMARY] = wanted[0];
        offer[SECOND] = wanted[1];
        offer[SWAP] = offered[0];
        offer[EXTRA] = offered[1];
        offer
    }

    #[test]
    fn a_list_s_player_is_added_found_and_removed() {
        let mut state = state();
        let params = CareerParams::default();
        assert_eq!(
            add(&mut state, &params, List::Contest, (0x0A03, 7)),
            Ok(true)
        );
        assert_eq!(
            add(&mut state, &params, List::Contest, (0x0A04, 2)),
            Ok(true)
        );
        assert_eq!(find(&state, List::Contest, (0x0A04, 2)), Ok(Some(1)));
        assert_eq!(in_either(&state, (0x0A04, 2)), Ok(true));
        remove(&mut state, List::Contest, (0x0A03, 7)).expect("removed");
        assert_eq!(
            find(&state, List::Contest, (0x0A04, 2)),
            Ok(Some(0)),
            "moved down"
        );
        assert_eq!(state.scalars.num_home_market_players, 1);
        state.scalars.num_foreign_market_players = 15;
        assert_eq!(
            add(&mut state, &params, List::Foreign, (1, 1)),
            Ok(false),
            "full"
        );
    }

    #[test]
    fn the_slots_left_are_the_limits_less_those_used() {
        let mut state = state();
        let params = CareerParams::default();
        state.scalars.transfer_pool_slots_used = 5;
        assert_eq!(
            remaining_pool_slots(&state, &params),
            0,
            "past the limit: none"
        );
        state.scalars.offer_swap_slots_used = 1;
        assert_eq!(remaining_swap_slots(&state, &params), 2);
    }

    #[test]
    fn an_offer_removed_moves_the_others_down() {
        let mut state = state();
        state.markets.transfer_offers[0] = offer(1, [0, 0xFF], [0xFF, 0xFF]);
        state.markets.transfer_offers[1] = offer(2, [1, 0xFF], [0xFF, 0xFF]);
        state.scalars.num_offers = 2;
        remove_offer(&mut state, 0).expect("removed");
        assert_eq!(team_offering(&state.markets.transfer_offers[0]), 2);
        assert_eq!(state.scalars.num_offers, 1);
        state.scalars.num_offers = 9;
        assert_eq!(remove_offer(&mut state, 0), Err(MarketError::Offers(9)));
    }

    #[test]
    fn the_offers_are_pruned_and_a_player_s_removed() {
        let mut state = state();
        state.markets.transfer_offers[0] = offer(1, [0, 3], [0xFF, 0xFF]);
        state.markets.transfer_offers[1] = offer(2, [1, 0xFF], [0xFF, 0xFF]);
        state.scalars.num_offers = 2;
        state.scalars.offer_swap_slots_used = 2;
        let params = CareerParams::default();
        prune_offers(&mut state, &params).expect("pruned");
        assert_eq!(
            state.scalars.num_offers, 1,
            "one swap slot: the second player's offer"
        );
        assert_eq!(team_offering(&state.markets.transfer_offers[0]), 2);
        remove_player_from_offers(&mut state, CLUB, 1).expect("removed");
        assert_eq!(state.scalars.num_offers, 0);
    }
}
