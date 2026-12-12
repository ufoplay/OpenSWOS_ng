//! `openswos_core::career::offers` and `market::transfer_list` against upstream's
//! src/transfer_market.c: a random career (the club's 32 records' positions, forms now and then a
//! trialist's or a reserve's, on loan now and then, prices mostly within the steps, statuses
//! mostly none; its players mostly 16 to 29 in an order of its records; its offers, mostly
//! within the table, their teams mostly of the selected teams', their lives a few; its swap and
//! pool slots; its transfer list; its weeks to count down a few; its selected teams mostly of its
//! country, its transfer market's teams mostly of others, their divisions random; the menus'
//! current team now and then one of the selected, its copy theirs; a national team's manager now
//! and then), random offers' params (the bids' chances, the domestic buyers' mode, the list's
//! room), rule A's world or 96/97, a training game now and then, the second generator random:
//! the offers counted down (`ProcessOfferExpiryCountdown`), updated
//! (`UpdateAndExpireTransferOffers`), drawn (`GenerateRandomTransferOffers`), one made for a
//! player (`CreateRandomTransferOfferForPlayer`), an unseen one found (`CheckForTransferOffers`),
//! a player found on the transfer list or put on it (`FindPlayerOnTransferMarket`,
//! `AddPlayerToTransferMarket`): what each returns, the career and the generator after alike.
//! The world's clubs outside their countries' leagues are upstream's (`Team_IsOutsideLeague`,
//! by the compiled competitions), the teams of countries it holds. Cases ours refuses (records, players, offers or values past
//! their arrays, a price past the steps, a modifier of the menus' copy: upstream reads or writes
//! past them, or its layout's) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::market::MarketError;
use openswos_core::career::market::transfer_list;
use openswos_core::career::offers::{
    OfferError, OfferWorld, count_down, create_offer, generate_offers, has_unseen_offer,
    update_offers,
};
use openswos_core::career::params::CareerParams;
use openswos_core::career::state::{
    CareerState, Contests, Markets, SeasonTotals, TRANSFER_OFFER_LEN, TRANSFER_OFFERS, Teams,
};
use openswos_core::career::tables::VALUE_BASES;
use openswos_core::career::wages::WageError;
use openswos_core::sim::{
    CAREER_LINE_UP, CAREER_RECORD_LEN, PLAYER_LEN, RECORD_LEN, StatusMode, StatusRules,
};
use openswos_oracle::Oracle;
use openswos_oracle::career::OfferCall;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_world_rules_resource::BidRule;
use proptest::prelude::*;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The SWOS 96/97 Mod's bids, as upstream's other worlds play (`OFFER_RULE_N`,
/// `OFFER_RULE_MARGIN`).
const BIDS: BidRule = BidRule {
    best: 12,
    margin: 2,
};

/// The club's country and number, another country.
const COUNTRY: u8 = 0x0A;

/// See [`COUNTRY`].
const CLUB: u16 = 0x0A01;

/// See [`COUNTRY`].
const ABROAD: u8 = 0x0B;

/// The countries the teams are of (World 1996-97's, upstream's competitions table holding
/// theirs): the club's, another's, England's, Italy's.
const COUNTRIES: [u8; 4] = [COUNTRY, ABROAD, 0x08, 0x14];

/// A player record's offsets: his position and face, his statuses, his price, his form; the
/// first's in a team's; a team's division's.
const FACE_AT: usize = 26;

/// See [`FACE_AT`].
const CARDS_AT: usize = 27;

/// See [`FACE_AT`].
const PRICE_AT: usize = 32;

/// See [`FACE_AT`].
const FORM_AT: usize = 37;

/// See [`FACE_AT`].
const FIRST: usize = 76;

/// See [`FACE_AT`].
const LEAGUE_AT: usize = 25;

/// The club's records; the players a team's record holds.
const RECORDS: u8 = 32;

/// See [`RECORDS`].
const PLAYERS: usize = 16;

/// The price steps.
const STEPS: u8 = 50;

/// A trialist's form byte, a reserve's; a player's position-and-face bit of being on loan.
const TRIAL_FORMS: [u8; 2] = [0x9B, 0x9A];

/// See [`TRIAL_FORMS`].
const ON_LOAN: u8 = 0x02;

/// An offer record's lives' offset.
const LIFESPAN_AT: usize = 12;

/// The transfer list's entries the test fills.
const LISTED: usize = 5;

/// A division's byte's values.
const DIVISIONS: usize = 256;

/// Upstream's clubs outside their countries' leagues, by country (of [`COUNTRIES`]) and
/// division.
static OUTSIDE: OnceLock<Vec<bool>> = OnceLock::new();

/// A player's record's bytes set: his position and face, form, price, statuses.
fn player() -> impl Strategy<Value = (u8, u8, u8, u8)> {
    (
        any::<u8>().prop_map(|face| face & !ON_LOAN),
        prop_oneof![6 => any::<u8>(), 1 => prop::sample::select(TRIAL_FORMS.to_vec())],
        prop_oneof![10 => 0..STEPS, 1 => any::<u8>()],
        prop_oneof![6 => Just(0u8), 1 => any::<u8>()],
    )
}

/// A record of `len` bytes, its first `players` players drawn, its number `number`, now and then
/// one on loan.
fn record(len: usize, players: usize) -> impl Strategy<Value = Vec<u8>> {
    (
        prop::collection::vec(any::<u8>(), len),
        prop::collection::vec((player(), prop::bool::weighted(0.1)), players),
    )
        .prop_map(move |(mut bytes, drawn)| {
            for (slot, ((face, form, price, cards), loan)) in drawn.into_iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN;
                bytes[at + FACE_AT] = if loan { face | ON_LOAN } else { face };
                bytes[at + FORM_AT] = form;
                bytes[at + PRICE_AT] = price;
                bytes[at + CARDS_AT] = cards;
            }
            bytes
        })
}

/// A team's record: of `country`, a random ordinal, a division mostly a league's.
fn team(country: impl Strategy<Value = u8>) -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (
        record(RECORD_LEN, PLAYERS),
        country,
        2..=255u8,
        prop_oneof![4 => 0..5u8, 1 => any::<u8>()],
    )
        .prop_map(|(bytes, country, ordinal, league)| {
            let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
            record[0] = country;
            record[1] = ordinal;
            record[LEAGUE_AT] = league;
            record
        })
}

/// An offer: its team mostly a selected team's (by its index), its players mostly the club's,
/// its lives a few.
fn offer() -> impl Strategy<Value = (prop::sample::Index, bool, Vec<u8>)> {
    (
        any::<prop::sample::Index>(),
        prop::bool::weighted(0.8),
        (
            prop::collection::vec(any::<u8>(), TRANSFER_OFFER_LEN),
            prop::collection::vec(prop_oneof![0..RECORDS, Just(0xFF)], 4),
            1..=6u8,
        )
            .prop_map(|(mut bytes, players, lives)| {
                bytes[2..6].copy_from_slice(&players);
                bytes[LIFESPAN_AT] = lives;
                bytes
            }),
    )
}

/// The club's scalars: its players, line-up, offers' count and slots, transfer list, weeks, a
/// national team's manager.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![8 => 16..=29u16, 1 => 0..=32u16, 1 => any::<u16>()],
            Just((0..RECORDS).collect::<Vec<_>>()).prop_shuffle(),
            prop_oneof![10 => 0..=5u16, 1 => any::<u16>()],
            (0..4u16, 2..8u16, 0..8u16, 0..8u16),
        ),
        (
            prop::collection::vec(
                prop_oneof![3 => 0..u16::from(RECORDS), 1 => any::<u16>()],
                LISTED,
            ),
            prop_oneof![10 => 0..=4u16, 1 => any::<u16>()],
            0..4u16,
            prop::bool::weighted(0.1),
        ),
    )
        .prop_map(
            |(
                (players, line_up, offers, (swaps, swap_limit, pool, pool_limit)),
                (listed, count, weeks, national),
            )| {
                CareerScalars {
                    sel_team_number: CLUB,
                    career_num_players: players,
                    current_match_players: line_up.clone(),
                    player_positions: line_up,
                    num_offers: offers,
                    offer_swap_slots_used: swaps,
                    offer_swap_slot_limit: swap_limit,
                    transfer_pool_slots_used: pool,
                    transfer_pool_slot_limit: pool_limit,
                    players_on_transfer_market_ids: Some(listed),
                    num_players_on_transfer_market: count,
                    offer_expiry_iterations_remaining: weeks,
                    is_national_selector: u16::from(national),
                    player_form_modifiers: vec![0; CAREER_LINE_UP],
                    weekly_wage_by_player_index: vec![0; CAREER_LINE_UP],
                    wage_scaling_divisor: 1,
                    ..CareerScalars::default()
                }
            },
        )
}

/// Random params: the bids' chances, the domestic buyers' mode, the list's room, the quotas.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (
        prop_oneof![Just(0u16), Just(1)],
        prop_oneof![Just(11u16), 0..=255u16],
        prop_oneof![Just(8u16), 0..=255u16],
        0..=1u16,
        prop_oneof![Just(5u16), 0..=5u16],
    )
        .prop_map(|(mode, listed, foreign, domestic, list)| {
            format!(
                "{{\"transfer_quota_mode\": {mode}, \"listed_bid_chance\": {listed}, \
                 \"foreign_bid_chance\": {foreign}, \"domestic_buyer_mode\": {domestic}, \
                 \"transfer_list_capacity\": {list}}}"
            )
            .into_bytes()
        })
}

/// The call: each unit, of a player mostly the line-up's.
fn call() -> impl Strategy<Value = (u8, usize)> {
    (
        prop_oneof![2 => Just(0u8), 2 => Just(1), 2 => Just(2), 4 => Just(3), 1 => Just(4), 1 => Just(5), 1 => Just(6)],
        prop_oneof![4 => 0..CAREER_LINE_UP, 1 => 32..64usize],
    )
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_offers")
}

/// Whether ours refuses for a reason upstream reads or writes past, or reads its layout for.
fn legitimate(error: OfferError, state: &CareerState) -> bool {
    let scalars = &state.scalars;
    match error {
        // (an offer made into a full table writes its sixth)
        OfferError::Offers(offers) => usize::from(offers) >= TRANSFER_OFFERS,
        OfferError::Market(MarketError::Offers(offers)) => usize::from(offers) > TRANSFER_OFFERS,
        OfferError::Market(MarketError::OfferIndex(index)) => usize::from(index) >= TRANSFER_OFFERS,
        OfferError::Players(players) | OfferError::Wage(WageError::Players(players)) => {
            usize::from(players) > CAREER_LINE_UP
        }
        OfferError::Record(record) | OfferError::Wage(WageError::Player(record)) => {
            record >= CAREER_LINE_UP
        }
        OfferError::Value(value) => value > *VALUE_BASES.last().expect("bases"),
        OfferError::Wage(WageError::Price { price, .. }) => price >= STEPS,
        OfferError::Wage(WageError::ShownModifier(_)) => scalars.current_team_number != 0,
        OfferError::TransferList(transfer_list::TransferListError(count)) => scalars
            .players_on_transfer_market_ids
            .as_ref()
            .is_none_or(|list| list.len() < usize::from(count)),
        OfferError::NotHeld(_)
        | OfferError::Candidate(_)
        | OfferError::Wage(_)
        | OfferError::Market(_)
        | OfferError::State(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_offers_are_upstream_s(
        (club, scalars, offers) in (record(CAREER_RECORD_LEN, CAREER_LINE_UP), scalars(), prop::collection::vec(offer(), TRANSFER_OFFERS)),
        (selected, tmd) in (
            prop::collection::vec(team(prop_oneof![5 => Just(COUNTRY), 1 => Just(ABROAD)]), 1..12),
            prop::collection::vec(team(prop_oneof![1 => Just(COUNTRY), 5 => Just(ABROAD), 1 => prop::sample::select(COUNTRIES.to_vec())]), 0..8),
        ),
        (shown, current) in (prop::option::weighted(0.2, any::<prop::sample::Index>()), record(CAREER_RECORD_LEN, CAREER_LINE_UP)),
        (text, rule_a, training, call, rand2) in (params(), any::<bool>(), prop::bool::weighted(0.1), call(), any::<(u8, u8, u8)>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let outside = OUTSIDE.get_or_init(|| {
            COUNTRIES.iter().flat_map(|&country| (0..=u8::MAX).map(move |league| (country, league))).map(|(country, league)| oracle.outside_league(country, league)).collect()
        });
        let mut club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        club[..2].copy_from_slice(&CLUB.to_be_bytes());
        let mut scalars = scalars;
        scalars.num_selected_teams_inner = u16::try_from(selected.len()).expect("few");
        scalars.tmd_team_count = u16::try_from(tmd.len()).expect("few");
        let mut current: [u8; CAREER_RECORD_LEN] = current.try_into().expect("the copy's bytes");
        if let Some(at) = shown {
            let record = &selected[at.index(selected.len())];
            current[..RECORD_LEN].copy_from_slice(record);
            scalars.current_team_number = u16::from_be_bytes([record[0], record[1]]);
        }
        let transfer_offers: Vec<[u8; TRANSFER_OFFER_LEN]> = offers
            .iter()
            .map(|(team, of_selected, bytes)| {
                let mut offer: [u8; TRANSFER_OFFER_LEN] = bytes.as_slice().try_into().expect("an offer");
                if *of_selected {
                    let record = &selected[team.index(selected.len())];
                    offer[..2].copy_from_slice(&u16::from_be_bytes([record[0], record[1]]).to_le_bytes());
                }
                offer
            })
            .collect();
        let markets = Markets { transfer_offers: transfer_offers.try_into().expect("five offers"), ..Markets::default() };
        let teams = Teams { selected: selected.into(), tmd: tmd.into(), current: Box::new(current), file: None, ..Teams::default() };
        let drawn = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets, teams, contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let outside_league = |country: u8, league: u8| {
            let at = COUNTRIES.iter().position(|&known| known == country).expect("a known country");
            outside[at * DIVISIONS + usize::from(league)]
        };
        let world = OfferWorld {
            params: &params,
            outside_league,
            bids: rule_a.then_some(BIDS),
            rules: StatusRules { mode: StatusMode::Injuries, training, no_injuries_cards: false },
        };
        let (kind, place) = call;
        let players = usize::from(state.scalars.career_num_players).clamp(1, CAREER_LINE_UP);
        let slot = if place < CAREER_LINE_UP {
            u16::from(state.scalars.current_match_players[place % players])
        } else {
            u16::try_from(place - CAREER_LINE_UP).expect("a record")
        };
        let call = match kind {
            0 => OfferCall::CountDown,
            1 => OfferCall::Update,
            2 => OfferCall::Generate,
            3 => OfferCall::Create(slot),
            4 => OfferCall::HasUnseen,
            5 => OfferCall::FindListed(slot),
            _ => OfferCall::AddListed(slot),
        };
        let mut ours = state.clone();
        let outcome: Result<Option<i16>, OfferError> = match call {
            OfferCall::CountDown => count_down(&mut ours, &world, &mut rng).map(|()| None),
            OfferCall::Update => update_offers(&mut ours, &world, &mut rng).map(|()| None),
            OfferCall::Generate => generate_offers(&mut ours, &world, &mut rng).map(|()| None),
            OfferCall::Create(slot) => create_offer(&mut ours, &world, usize::from(slot), &mut rng).map(|_| None),
            OfferCall::HasUnseen => has_unseen_offer(&ours).map(|unseen| Some(i16::from(!unseen))),
            OfferCall::FindListed(slot) => transfer_list::find(&ours, slot).map(|listed| Some(i16::from(!listed))).map_err(OfferError::from),
            OfferCall::AddListed(slot) => transfer_list::add(&mut ours, &params, slot).map(|()| None).map_err(OfferError::from),
        };
        let returned = match outcome {
            Ok(returned) => returned,
            Err(error) => {
                prop_assert!(legitimate(error, &state), "refused: {}", error);
                return Ok(());
            }
        };
        prop_assert_eq!(oracle.career_offers(call, (rule_a, training)), Ok(returned), "what it returns");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
