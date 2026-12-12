//! `openswos_core::career::market` against upstream's src/transfer_market.c: a random career
//! (its offers mostly within the table, each naming players of the club's or none and its
//! offering team mostly one drawn; its swap and pool slots used and their limits; the foreign
//! pool's players; its squad mostly about full; the career contest's and the foreign market's
//! lists mostly within their bytes, their entries now and then the player drawn), random quota
//! and capacities params (by upstream's loader): the slots left, an offer removed, the offers
//! pruned, a player found, added, removed in either list, found in either, removed from the
//! offers; what each returns and the career after alike. Cases ours refuses (the offers counted
//! past the table, a list's players past its bytes: upstream reads and writes past them) are
//! left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::market::{
    List, MarketError, add, find, in_either, prune_offers, remaining_pool_slots,
    remaining_swap_slots, remove, remove_offer, remove_player_from_offers,
};
use openswos_core::career::params::CareerParams;
use openswos_core::career::state::{
    CareerState, Contests, Markets, SeasonTotals, TRANSFER_OFFER_LEN, TRANSFER_OFFERS, Teams,
};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::career::MarketFn;
use proptest::prelude::*;
use std::path::PathBuf;

/// The player drawn: his team and his place in it.
const TEAM: u16 = 0x0A03;

/// See [`TEAM`].
const ORDINAL: u8 = 7;

/// The club's number.
const CLUB: u16 = 0x0B01;

/// A list's entry's bytes.
const ENTRY_LEN: usize = 4;

/// An offer's record: its offering team mostly the drawn one or the club, its players mostly
/// the drawn one's place, small or none.
fn offer() -> impl Strategy<Value = [u8; TRANSFER_OFFER_LEN]> {
    let player = prop_oneof![Just(ORDINAL), 0..12u8, Just(0xFF), any::<u8>()];
    (
        prop::collection::vec(any::<u8>(), TRANSFER_OFFER_LEN),
        prop_oneof![Just(TEAM), Just(CLUB), any::<u16>()],
        prop::collection::vec(player, 4),
    )
        .prop_map(|(bytes, team, players)| {
            let mut offer: [u8; TRANSFER_OFFER_LEN] = bytes.try_into().expect("a record");
            offer[..2].copy_from_slice(&team.to_le_bytes());
            offer[2..6].copy_from_slice(&players);
            offer
        })
}

/// A list's bytes: its entries mostly random, now and then the drawn player's.
fn list() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(
        prop_oneof![
            3 => prop::collection::vec(any::<u8>(), ENTRY_LEN),
            1 => any::<u8>().prop_map(|pad| {
                let [country, ordinal] = TEAM.to_be_bytes();
                vec![country, ordinal, ORDINAL, pad]
            }),
        ],
        64,
    )
    .prop_map(|entries| entries.concat())
}

/// The career's markets.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![10 => 0..=5u16, 1 => any::<u16>()],
            prop_oneof![5 => 28..=32u16, 5 => 31..=32u16, 1 => any::<u16>()],
        ),
        (
            prop_oneof![3 => 0..4u16, 1 => any::<u16>()],
            prop_oneof![3 => 2..8u16, 1 => 0..4u16, 1 => any::<u16>()],
            prop_oneof![0..8u16, any::<u16>()],
            prop_oneof![0..8u16, any::<u16>()],
        ),
        prop_oneof![400..500u16, any::<u16>()],
        (
            list(),
            prop_oneof![5 => 0..=25u16, 5 => 24..=25u16, 1 => any::<u16>()],
            list(),
            prop_oneof![5 => 0..=45u16, 5 => 14..=16u16, 1 => any::<u16>()],
        ),
    )
        .prop_map(
            |(
                (offers, players),
                (swaps_used, swap_limit, pool_used, pool_limit),
                pool,
                (home, homes, foreign, foreigns),
            )| CareerScalars {
                num_offers: offers,
                career_num_players: players,
                offer_swap_slots_used: swaps_used,
                offer_swap_slot_limit: swap_limit,
                transfer_pool_slots_used: pool_used,
                transfer_pool_slot_limit: pool_limit,
                num_foreign_market_players_2: pool,
                home_market_players: home,
                num_home_market_players: homes,
                foreign_market_players: foreign,
                num_foreign_market_players: foreigns,
                sel_team_number: CLUB,
                current_match_players: (0..32).collect(),
                ..CareerScalars::default()
            },
        )
}

/// Random quota and capacities params, as a world's `career_params.json`.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (
        prop_oneof![Just(0u16), Just(1)],
        prop_oneof![Just(432u16), 400..600u16],
        prop_oneof![Just(15u16), 15..=45u16],
    )
        .prop_map(|(mode, pool, listing)| {
            format!(
                "{{\"transfer_quota_mode\": {mode}, \"foreign_pool_capacity\": {pool}, \
                 \"foreign_listing_capacity\": {listing}}}"
            )
            .into_bytes()
        })
}

/// A list's function: on the career contest's or the foreign market's, of the drawn player or
/// another.
fn function() -> impl Strategy<Value = MarketFn> {
    let player = prop_oneof![3 => Just((TEAM, u16::from(ORDINAL))), 1 => (any::<u16>(), 0..16u16)];
    (
        0..9u8,
        any::<bool>(),
        player,
        prop_oneof![0..6u16, any::<u16>()],
    )
        .prop_map(|(kind, contest, (team, ordinal), index)| match kind {
            0 => MarketFn::PoolSlots,
            1 => MarketFn::SwapSlots,
            2 => MarketFn::RemoveOffer(index),
            3 => MarketFn::Prune,
            4 => MarketFn::Find {
                contest,
                team,
                ordinal,
            },
            5 => MarketFn::Add {
                contest,
                team,
                ordinal,
            },
            6 => MarketFn::Remove {
                contest,
                team,
                ordinal,
            },
            7 => MarketFn::InEither(team, ordinal),
            _ => MarketFn::RemoveFromOffers(team, ordinal),
        })
}

/// Ours: `function` on `state`, what upstream returns.
fn ours(
    state: &mut CareerState,
    params: &CareerParams,
    function: MarketFn,
) -> Result<u32, MarketError> {
    let list = |contest: bool| {
        if contest {
            List::Contest
        } else {
            List::Foreign
        }
    };
    let ordinal_of = |ordinal: u16| ordinal.to_le_bytes()[0];
    Ok(match function {
        MarketFn::PoolSlots => u32::from(remaining_pool_slots(state, params)),
        MarketFn::SwapSlots => u32::from(remaining_swap_slots(state, params)),
        MarketFn::RemoveOffer(index) => remove_offer(state, index).map(|()| 0)?,
        MarketFn::Prune => prune_offers(state, params).map(|()| 0)?,
        MarketFn::Find {
            contest,
            team,
            ordinal,
        } => match find(state, list(contest), (team, ordinal_of(ordinal)))? {
            Some(index) => u32::from(index),
            None => u32::from(u16::MAX),
        },
        MarketFn::Add {
            contest,
            team,
            ordinal,
        } => u32::from(add(
            state,
            params,
            list(contest),
            (team, ordinal_of(ordinal)),
        )?),
        MarketFn::Remove {
            contest,
            team,
            ordinal,
        } => remove(state, list(contest), (team, ordinal_of(ordinal))).map(|()| 0)?,
        MarketFn::InEither(team, ordinal) => {
            u32::from(!in_either(state, (team, ordinal_of(ordinal)))?)
        }
        MarketFn::RemoveFromOffers(team, ordinal) => {
            remove_player_from_offers(state, team, ordinal_of(ordinal)).map(|()| 0)?
        }
    })
}

/// Whether ours refuses for a reason upstream reads or writes past for.
fn legitimate(error: MarketError, state: &CareerState) -> bool {
    let scalars = &state.scalars;
    match error {
        MarketError::Offers(offers) => usize::from(offers) > TRANSFER_OFFERS,
        MarketError::OfferIndex(index) => usize::from(index) >= TRANSFER_OFFERS,
        MarketError::List(count) => {
            let shortest = scalars
                .home_market_players
                .len()
                .min(scalars.foreign_market_players.len());
            usize::from(count) * ENTRY_LEN + ENTRY_LEN > shortest
        }
        MarketError::NoSeasonLeft => false,
    }
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_market")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_markets_lists_are_upstream_s(
        (scalars, offers) in (scalars(), prop::collection::vec(offer(), TRANSFER_OFFERS)),
        (text, function) in (params(), function()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let size = |name: &str| fields.iter().find(|field| field.name == name).map(|field| field.size).expect("a field");
        let mut scalars = scalars;
        scalars.home_market_players.resize(size("home_market_players"), 0);
        scalars.foreign_market_players.resize(size("foreign_market_players"), 0);
        let markets = Markets { transfer_offers: offers.try_into().expect("five offers"), ..Markets::default() };
        let drawn = CareerState { scalars, club: Box::new([0; CAREER_RECORD_LEN]), season: SeasonTotals::default(), markets, teams: Teams::default(), contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let mut mine = state.clone();
        let value = match ours(&mut mine, &params, function) {
            Ok(value) => value,
            Err(error) => {
                prop_assert!(legitimate(error, &state), "refused: {}", error);
                return Ok(());
            }
        };
        prop_assert_eq!(oracle.career_market(function), Ok(value), "what it returns");
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, mine);
    }
}
