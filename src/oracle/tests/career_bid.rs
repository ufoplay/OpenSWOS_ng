//! `openswos_core::career::bid` against upstream's src/transfer_market.c
//! `EvaluateTransferOfferNegotiation`: a random career (the club's 32 records' prices mostly within
//! the steps; its players mostly 16 to 29 in an order of its records; its swap slots; the career
//! contest and the foreign market holding some of the selling club's players; its tries; the month,
//! the season shown and the seeds random; its selected teams of its country or another's, its
//! transfer market's teams of others, their players' prices mostly within the steps, now and then
//! listed by their club; the menus' current team now and then the selling club, its copy its
//! record), a random bid (the selling club one of them, a player wanted and now and then a second,
//! the club's players offered now and then, the cash a value base, densely below 4000 or any),
//! random params, the second generator random: what the selling club says
//! (`_teamWillingToSellOrExchange`, or the chairman's message of a squad past 30), the career and
//! the generator after alike. Cases ours refuses (values past the bases, a price past the steps,
//! records past the club's: upstream reads past them; a trialist's of the menus' copy: its
//! layout's) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::bid::{Bid, BidError, TOO_MANY_PLAYERS, Verdict, evaluate_bid};
use openswos_core::career::offers::OfferError;
use openswos_core::career::params::CareerParams;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::tables::VALUE_BASES;
use openswos_core::career::wages::WageError;
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, PLAYER_LEN, RECORD_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::career::BidOrdinals;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use std::path::PathBuf;

/// The club's country and number, another country.
const COUNTRY: u8 = 0x0A;

/// See [`COUNTRY`].
const CLUB: u16 = 0x0A01;

/// See [`COUNTRY`].
const ABROAD: u8 = 0x0B;

/// A player record's offsets: his statuses, his price; the first's in a team's.
const CARDS_AT: usize = 27;

/// See [`CARDS_AT`].
const PRICE_AT: usize = 32;

/// See [`CARDS_AT`].
const FIRST: usize = 76;

/// The club's records; the players a team's record holds.
const RECORDS: u8 = 32;

/// See [`RECORDS`].
const PLAYERS: u8 = 16;

/// The price steps; a player's statuses' bit of being listed by his club.
const STEPS: u8 = 50;

/// See [`STEPS`].
const LISTED_BIT: u8 = 0x04;

/// The career contest's bytes, the foreign market's entries' bytes.
const CONTEST_LEN: usize = 100;

/// See [`CONTEST_LEN`].
const ENTRY_LEN: usize = 4;

/// The cash a bid is drawn below densely (about the players' worths: the verdicts' bounds hit).
const DENSE_CASH: u16 = 4000;

/// A record of `len` bytes, its first `players` players' prices mostly within the steps, their
/// statuses now and then a club's listing.
fn record(len: usize, players: usize) -> impl Strategy<Value = Vec<u8>> {
    (
        prop::collection::vec(any::<u8>(), len),
        prop::collection::vec(
            (
                prop_oneof![10 => 0..STEPS, 1 => any::<u8>()],
                prop_oneof![4 => Just(0u8), 1 => Just(LISTED_BIT), 1 => any::<u8>()],
            ),
            players,
        ),
    )
        .prop_map(move |(mut bytes, drawn)| {
            for (slot, (price, cards)) in drawn.into_iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN;
                bytes[at + PRICE_AT] = price;
                bytes[at + CARDS_AT] = cards;
            }
            bytes
        })
}

/// A team's record of `country`, a random ordinal.
fn team(country: impl Strategy<Value = u8>) -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (record(RECORD_LEN, usize::from(PLAYERS)), country, 2..=255u8).prop_map(
        |(bytes, country, ordinal)| {
            let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
            record[0] = country;
            record[1] = ordinal;
            record
        },
    )
}

/// Random params: the swap slots' quota.
fn params() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![Just(0u16), Just(1)]
        .prop_map(|mode| format!("{{\"transfer_quota_mode\": {mode}}}").into_bytes())
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_bid")
}

/// Whether ours refuses for a reason upstream reads past for.
fn legitimate(error: BidError, state: &CareerState) -> bool {
    match error {
        BidError::Offer(OfferError::Wage(WageError::ShownModifier(_))) => {
            state.scalars.current_team_number != 0
        }
        BidError::Offer(OfferError::Value(value)) => value > *VALUE_BASES.last().expect("bases"),
        BidError::Offer(OfferError::Wage(WageError::Price { price, .. })) => price >= STEPS,
        BidError::Offer(
            OfferError::Record(record) | OfferError::Wage(WageError::Player(record)),
        ) => record >= CAREER_LINE_UP,
        BidError::Offer(_)
        | BidError::Market(_)
        | BidError::SaveStack(_)
        | BidError::NothingSaved(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn the_club_s_bids_are_weighed_as_upstream_s(
        (club, players, line_up, swaps) in (
            record(CAREER_RECORD_LEN, CAREER_LINE_UP),
            prop_oneof![8 => 16..=29u16, 1 => 0..=32u16],
            Just((0..RECORDS).collect::<Vec<_>>()).prop_shuffle(),
            (0..4u16, 0..8u16),
        ),
        (selected, tmd, shown) in (
            prop::collection::vec(team(prop_oneof![3 => Just(COUNTRY), 1 => Just(ABROAD)]), 1..8),
            prop::collection::vec(team(Just(ABROAD)), 0..4),
            prop::bool::weighted(0.2),
        ),
        (seller, wanted, offered, amount) in (
            any::<prop::sample::Index>(),
            (0..PLAYERS, prop::option::weighted(0.3, 0..PLAYERS)),
            (prop::option::weighted(0.3, 0..CAREER_LINE_UP), prop::option::weighted(0.5, 0..CAREER_LINE_UP)),
            prop_oneof![2 => prop::sample::select(VALUE_BASES.to_vec()), 3 => 0..DENSE_CASH, 1 => any::<u16>()],
        ),
        (listed, tries, (phase, season, seed, random_seed)) in (
            prop::collection::vec((prop::bool::weighted(0.5), 0..PLAYERS), 0..4),
            prop_oneof![3 => 0..=3u16, 1 => 0..=8u16],
            any::<(u8, u16, u8, u16)>(),
        ),
        (text, rand2) in (params(), any::<(u8, u8, u8)>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        club[..2].copy_from_slice(&CLUB.to_be_bytes());
        let teams: Vec<[u8; RECORD_LEN]> = selected.iter().chain(&tmd).copied().collect();
        let selling = teams[seller.index(teams.len())];
        let seller = u16::from_be_bytes([selling[0], selling[1]]);
        // The markets: some of the selling club's players.
        let mut home = vec![0; CONTEST_LEN];
        let mut abroad = vec![0; CONTEST_LEN];
        let (mut homes, mut aboards) = (0u16, 0u16);
        for (in_home, player) in &listed {
            let (list, count) = if *in_home { (&mut home, &mut homes) } else { (&mut abroad, &mut aboards) };
            let at = usize::from(*count) * ENTRY_LEN;
            list[at..at + 3].copy_from_slice(&[selling[0], selling[1], *player]);
            *count += 1;
        }
        let (swaps_used, swap_limit) = swaps;
        let mut scalars = CareerScalars {
            sel_team_number: CLUB,
            career_num_players: players,
            current_match_players: line_up.clone(),
            player_positions: line_up,
            offer_swap_slots_used: swaps_used,
            offer_swap_slot_limit: swap_limit,
            home_market_players: home,
            num_home_market_players: homes,
            foreign_market_players: abroad,
            num_foreign_market_players: aboards,
            offer_negotiation_attempt_count: tries,
            view_random_phase: phase,
            current_season_showing: season,
            new_random_seed_copy: seed,
            random_seed,
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            tmd_team_count: u16::try_from(tmd.len()).expect("few"),
            player_form_modifiers: vec![0; CAREER_LINE_UP],
            weekly_wage_by_player_index: vec![0; CAREER_LINE_UP],
            wage_scaling_divisor: 1,
            ..CareerScalars::default()
        };
        let mut current = [0; CAREER_RECORD_LEN];
        if shown {
            current[..RECORD_LEN].copy_from_slice(&selling);
            scalars.current_team_number = seller;
        }
        let state_teams = Teams { selected: selected.into(), tmd: tmd.into(), current: Box::new(current), file: None, ..Teams::default() };
        let drawn = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams: state_teams, contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (rand_seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed: rand_seed, xor_index, xor_key });
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let (primary, second) = wanted;
        let (swap, extra) = offered;
        let extra = swap.and(extra);
        let byte = |slot: usize| u8::try_from(slot).expect("a record");
        let swap = swap.map(|place| state.scalars.current_match_players[place]);
        let extra = extra.map(|place| state.scalars.current_match_players[place]).map(|record| record.min(RECORDS - 1));
        let swap = swap.map(|record| byte(usize::from(record.min(RECORDS - 1))));
        let bid = Bid { seller, wanted: (primary, second), offered: (swap, extra), amount };
        let mut rng = Rng::default();
        rng.secondary = Generator { seed: rand_seed, xor_index, xor_key };
        let mut ours = state.clone();
        let verdict = match evaluate_bid(&mut ours, (&params, &bid), &mut rng) {
            Ok(verdict) => verdict,
            Err(error) => {
                prop_assert!(legitimate(error, &state), "refused: {}", error);
                return Ok(());
            }
        };
        let ordinal = |player: Option<u8>| player.map_or(-1, i16::from);
        let ordinals = BidOrdinals { seller, primary: u16::from(primary), second: ordinal(second), swap: ordinal(swap), extra: ordinal(extra), amount };
        let theirs = oracle.career_bid(ordinals);
        let expected = match verdict {
            Verdict::TooManyPlayers => (None, vec![TOO_MANY_PLAYERS]),
            Verdict::Accepted | Verdict::Countered(_) | Verdict::Refused(_) => {
                (verdict.willing(), Vec::new())
            }
        };
        prop_assert_eq!(theirs, Ok(expected), "what the selling club says");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        prop_assert_eq!(oracle.rand2_state(), RandState { seed, xor_index, xor_key }, "the second generator");
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
