//! The markets' state at a career's start and a season's (docs/PLAN.md M7 #9b1; upstream
//! src/career_init.c `Career_InitTransferMarketState`, `Career_InitSeasonTransferMarketState`):
//! the lists emptied and the market's random offsets drawn; the season's negotiations, offers
//! and backlogs cleared, its transfer quota (the pool's room spread over the seasons left, or
//! the params' fixed one) split between the offers' swaps and the pool's buys.

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_rng::Rng;

use super::MarketError;
use crate::career::params::CareerParams;
use crate::career::state::CareerState;

/// A market's random offset's bits (`& 0xF`: 0 to 15).
const OFFSET_BITS: u16 = 0xF;

/// The weeks a season's negotiation lasts (`_timeToNegotiate`).
const NEGOTIATION_WEEKS: u16 = 6;

/// No offer's primary player (`_lastOfferPrimaryPlayerOrdinal`).
const NO_PLAYER: u16 = u16::MAX;

/// The original's foreign pool (`0x1B0` players), the quota's room from it.
const ORIGINAL_POOL: i32 = 0x1B0;

/// The seasons the quota's room is kept for (`7 - _careerSeasonsCompleted`), sixteen players
/// each.
const KEPT_SEASONS: u16 = 7;

/// See [`KEPT_SEASONS`].
const KEPT_PER_SEASON: u16 = 16;

/// The quota's mode of a fixed quota (`transfer_quota_mode` 1).
const FIXED_QUOTA: u16 = 1;

/// The markets at a career's start (`Career_InitTransferMarketState`): the transfer list and the
/// career pool empty, the market's phase the first; its three random offsets drawn of 16 by the
/// second generator, the second's first, then the third's, then the first's.
pub fn start_markets(state: &mut CareerState, rng: &mut Rng) {
    let scalars = &mut state.scalars;
    scalars.num_players_on_transfer_market = 0;
    scalars.num_foreign_market_players_2 = 0;
    scalars.transfer_market_rand_offset_1 = rng.rand2() & OFFSET_BITS;
    scalars.transfer_market_rand_offset_2 = rng.rand2() & OFFSET_BITS;
    scalars.transfer_market_phase = 0;
    scalars.transfer_market_rand_offset_0 = rng.rand2() & OFFSET_BITS;
}

/// The markets at a season's start (`Career_InitSeasonTransferMarketState`): six weeks to
/// negotiate, no offer, slot used, attempt, pending player, backlog or removal; the season's
/// quota the original pool's room less the career pool's players and sixteen for each of the
/// seven first seasons not yet complete, over the seasons left (a signed word, divided
/// unsigned), or the params' fixed quota; half of it the offers' swaps', the rest the pool's.
///
/// Faithful to the original: the quota's room wraps as words, its sign spreads over the
/// division's long word (a room below zero gives a quota of a long's wrap), and the division is
/// made even under the fixed quota.
///
/// # Errors
///
/// [`MarketError::NoSeasonLeft`] when the season shown is the career's last (upstream divides by
/// zero); the state is left.
pub fn start_season_markets(
    state: &mut CareerState,
    params: &CareerParams,
) -> Result<(), MarketError> {
    let scalars = &state.scalars;
    let kept = KEPT_SEASONS
        .wrapping_sub(scalars.career_seasons_completed)
        .wrapping_mul(KEPT_PER_SEASON);
    let left = params
        .unsigned(UnsignedKnob::NumSeasons)
        .wrapping_sub(scalars.current_season_showing);
    if left == 0 {
        return Err(MarketError::NoSeasonLeft);
    }
    let room = ORIGINAL_POOL - i32::from(scalars.num_foreign_market_players_2) - i32::from(kept);
    let [low, high, ..] = room.to_le_bytes();
    let room = i16::from_le_bytes([low, high]);
    let [low, high, ..] = (i32::from(room).cast_unsigned() / u32::from(left)).to_le_bytes();
    let mut quota = u16::from_le_bytes([low, high]);
    if params.unsigned(UnsignedKnob::TransferQuotaMode) == FIXED_QUOTA {
        quota = params.unsigned(UnsignedKnob::TransferQuota);
    }
    let scalars = &mut state.scalars;
    scalars.time_to_negotiate = NEGOTIATION_WEEKS;
    scalars.num_offers = 0;
    scalars.transfer_pool_slots_used = 0;
    scalars.offer_swap_slots_used = 0;
    scalars.last_offer_primary_player_ordinal = NO_PLAYER;
    scalars.offer_negotiation_attempt_count = 0;
    scalars.season_transfer_quota = quota;
    scalars.pending_foreign_player_count = 0;
    let half = quota >> 1;
    scalars.offer_swap_slot_limit = half;
    scalars.transfer_pool_slot_limit = quota - half;
    scalars.home_market_update_backlog = 0;
    scalars.foreign_market_update_backlog = 0;
    scalars.offer_expiry_iterations_remaining = 0;
    scalars.removed_offer_players_from_selected_team_count = 0;
    scalars.removed_offer_players_from_other_teams_count = 0;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::tests::career;
    use openswos_career_params_json_resource::CareerParamsJsonFormat;
    use openswos_common::Importer;

    /// The params a world's file `text` sets.
    fn params_of(text: &[u8]) -> CareerParams {
        CareerParams::of(Some(&CareerParamsJsonFormat::import(text).expect("params")))
    }

    #[test]
    fn the_markets_start_empty_their_offsets_drawn() {
        let mut state = career();
        state.scalars.num_players_on_transfer_market = 3;
        state.scalars.num_foreign_market_players_2 = 9;
        state.scalars.transfer_market_phase = 2;
        let mut rng = Rng::default();
        let mut drawn = rng.clone();
        start_markets(&mut state, &mut rng);
        let scalars = &state.scalars;
        assert_eq!(
            (
                scalars.num_players_on_transfer_market,
                scalars.num_foreign_market_players_2,
                scalars.transfer_market_phase,
            ),
            (0, 0, 0)
        );
        let draws: Vec<u16> = (0..3).map(|_| drawn.rand2() & OFFSET_BITS).collect();
        assert_eq!(
            [
                scalars.transfer_market_rand_offset_1,
                scalars.transfer_market_rand_offset_2,
                scalars.transfer_market_rand_offset_0,
            ],
            [draws[0], draws[1], draws[2]],
            "the second's, the third's, then the first's"
        );
        assert_eq!(rng, drawn, "three draws of the second generator");
    }

    #[test]
    fn the_season_s_quota_is_the_pool_s_room_over_the_seasons_left() {
        let mut state = career();
        state.scalars.career_seasons_completed = 2;
        state.scalars.current_season_showing = 5;
        state.scalars.num_foreign_market_players_2 = 40;
        state.scalars.num_offers = 4;
        state.scalars.last_offer_primary_player_ordinal = 3;
        let params = CareerParams::default();
        start_season_markets(&mut state, &params).expect("a quota");
        // (432 - 40 - 5 × 16) / (20 - 5) = 312 / 15.
        let scalars = &state.scalars;
        assert_eq!(scalars.season_transfer_quota, 20);
        assert_eq!(
            (
                scalars.offer_swap_slot_limit,
                scalars.transfer_pool_slot_limit
            ),
            (10, 10)
        );
        assert_eq!(scalars.time_to_negotiate, NEGOTIATION_WEEKS);
        assert_eq!(
            (
                scalars.num_offers,
                scalars.last_offer_primary_player_ordinal
            ),
            (0, NO_PLAYER)
        );
        state.scalars.num_foreign_market_players_2 = 1;
        state.scalars.current_season_showing = 19;
        start_season_markets(&mut state, &params).expect("a quota");
        assert_eq!(state.scalars.season_transfer_quota, 351);
        assert_eq!(
            (
                state.scalars.offer_swap_slot_limit,
                state.scalars.transfer_pool_slot_limit
            ),
            (175, 176),
            "an odd quota's spare the pool's"
        );
    }

    #[test]
    fn a_room_below_zero_wraps_and_a_fixed_quota_replaces_it() {
        let mut state = career();
        state.scalars.num_foreign_market_players_2 = 500;
        state.scalars.current_season_showing = 18;
        let params = CareerParams::default();
        start_season_markets(&mut state, &params).expect("a quota");
        // (432 - 500 - 112) = -180, as a long over 2 seasons, its low word.
        let wrapped = ((-180i32).cast_unsigned() / 2).to_le_bytes();
        assert_eq!(
            state.scalars.season_transfer_quota,
            u16::from_le_bytes([wrapped[0], wrapped[1]])
        );
        let fixed = params_of(br#"{"transfer_quota_mode": 1, "transfer_quota": 31}"#);
        start_season_markets(&mut state, &fixed).expect("a quota");
        assert_eq!(state.scalars.season_transfer_quota, 31);
        assert_eq!(
            (
                state.scalars.offer_swap_slot_limit,
                state.scalars.transfer_pool_slot_limit
            ),
            (15, 16)
        );
    }

    #[test]
    fn the_career_s_last_season_divides_by_none() {
        let mut state = career();
        state.scalars.current_season_showing = 20;
        let before = state.clone();
        let fixed = params_of(br#"{"transfer_quota_mode": 1}"#);
        assert_eq!(
            start_season_markets(&mut state, &fixed),
            Err(MarketError::NoSeasonLeft)
        );
        assert_eq!(state, before);
    }
}
