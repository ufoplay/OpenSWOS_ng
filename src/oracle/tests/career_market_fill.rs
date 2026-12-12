//! `openswos_core::career::market::{fill, foreign}` against upstream's src/transfer_market.c: a
//! random career (the club's players' prices mostly within the steps, now and then all past them,
//! its line-up an order of its records; its selected teams 2 to 23 or 40 to 79, mostly of its
//! country; the career contest's and the foreign market's lists their players mostly of those teams
//! and of the pool, their counts within their room mostly; their backlogs a few; the foreign pool's
//! players some of the transfer pool's, their count mostly a few; the transfer pool loaded, 900
//! records mostly of other countries, their prices mostly within the steps; a national team's
//! manager now and then), random offers' params (the foreign market's room, mostly about its
//! players', and refill), a career's game or a season's, the second generator random: the career
//! contest filled and updated (`FillCareerTeamPlayers`, `UpdateHomeMarketPlayers`), the pool loaded
//! (`LoadPoolplyrDat`: its foreign players copied in), a pool's player found
//! (`FindPoolplyrDatPlayer`), a pool's player into the foreign market
//! (`AddRandomForeignMarketPlayer`), the foreign market filled and updated
//! (`FillForeignMarketPlayers`, `UpdateForeignMarketPlayers`): what each finds, the career and the
//! generator after alike. Cases ours refuses (a list's players past its bytes, the foreign pool's
//! past its records, a record past the club's, a pick never made: upstream reads past them or draws
//! for ever) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::contest::PickError;
use openswos_core::career::market::MarketError;
use openswos_core::career::market::fill::{fill_home_market, update_home_market};
use openswos_core::career::market::foreign::{
    ForeignError, add_foreign_market_player, fill_foreign_market, find_pool_player, load_pool,
    update_foreign_market,
};
use openswos_core::career::match_stats::Game;
use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::NoWorldSquad;
use openswos_core::career::state::{
    CareerState, Contests, MARKET_PLAYER_LEN, Markets, ORIGINAL_FOREIGN_POOL, POOL_RECORD_LEN,
    POOL_RECORDS, SeasonTotals, Teams,
};
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, PLAYER_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::career::FillCall;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use squad_names::{COUNTRY, FIRST, PRICE_AT, WORLD, country, team};
use std::path::PathBuf;

/// The club's number.
const CLUB: u16 = 0x0A01;

/// The club's records.
const RECORDS: u8 = 32;

/// The price steps; a price past them.
const STEPS: u8 = 50;

/// See [`STEPS`].
const DEAR: u8 = 60;

/// A list's entry's bytes.
const ENTRY_LEN: usize = 4;

/// A pool record's player's price's offset (his record at 20, its price at 32).
const POOL_PRICE_AT: usize = 52;

/// The most a list's count is drawn within its entries.
const LIST_ROOM: u16 = 25;

/// A foreign pool record's place's offset.
const MARKET_ORDINAL_AT: usize = 2;

/// The transfer pool: random records, their countries mostly another's, their prices mostly
/// within the steps.
fn transfer_pool() -> impl Strategy<Value = Vec<[u8; POOL_RECORD_LEN]>> {
    (
        prop::collection::vec(any::<u8>(), POOL_RECORDS * POOL_RECORD_LEN),
        prop::collection::vec(
            (
                prop_oneof![8 => Just(COUNTRY + 1), 1 => Just(COUNTRY), 1 => any::<u8>()],
                prop_oneof![8 => 0..STEPS, 1 => any::<u8>()],
            ),
            POOL_RECORDS,
        ),
    )
        .prop_map(|(bytes, facts)| {
            bytes
                .chunks(POOL_RECORD_LEN)
                .zip(facts)
                .map(|(record, (country, price))| {
                    let mut record: [u8; POOL_RECORD_LEN] = record.try_into().expect("a record");
                    record[0] = country;
                    record[POOL_PRICE_AT] = price;
                    record
                })
                .collect()
        })
}

/// The club's record: its players' prices mostly within the steps, now and then all past them
/// (its range no pool's player's mostly: a pick's checks run out).
fn club() -> impl Strategy<Value = [u8; CAREER_RECORD_LEN]> {
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec(
            prop_oneof![10 => 0..STEPS, 1 => any::<u8>()],
            CAREER_LINE_UP,
        ),
        prop::bool::weighted(0.2),
    )
        .prop_map(|(bytes, prices, dear)| {
            let mut club: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("the club's bytes");
            club[..2].copy_from_slice(&CLUB.to_be_bytes());
            for (slot, price) in prices.into_iter().enumerate() {
                club[FIRST + slot * PLAYER_LEN + PRICE_AT] = if dear { DEAR } else { price };
            }
            club
        })
}

/// A list's entries' players: of the selected teams (`true`) or the pool, each by its index and
/// its player.
fn entries() -> impl Strategy<Value = Vec<(bool, prop::sample::Index, u8)>> {
    prop::collection::vec(
        (any::<bool>(), any::<prop::sample::Index>(), 0..16u8),
        0..30,
    )
}

/// Random offers' params: the foreign market's room (half of them 15 to 20) and refill.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (
        prop_oneof![Just(0u16), Just(1)],
        prop_oneof![1 => 15..=20u16, 1 => 15..=45u16],
        prop_oneof![3 => Just(1u16), 1 => 0..=3u16],
    )
        .prop_map(|(mode, listing, refill)| {
            format!(
                "{{\"transfer_quota_mode\": {mode}, \"foreign_listing_capacity\": {listing}, \
             \"foreign_refill_mult\": {refill}}}"
            )
            .into_bytes()
        })
}

/// The call: each unit, a pool's player found mostly one of its records.
fn call() -> impl Strategy<Value = (u8, prop::sample::Index, bool)> {
    (
        0..7u8,
        any::<prop::sample::Index>(),
        prop::bool::weighted(0.8),
    )
}

/// A list's count drawn: within its entries when a list's room's, else as drawn.
fn within(count: u16, entries: usize) -> u16 {
    let entries = u16::try_from(entries).expect("few");
    if count <= LIST_ROOM {
        count.min(entries)
    } else {
        count
    }
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_market_fill")
}

/// Whether ours refuses for a reason upstream reads past or draws for ever for.
fn legitimate_pick(error: PickError, state: &CareerState) -> bool {
    match error {
        PickError::Players(players) => usize::from(players) > CAREER_LINE_UP,
        PickError::Record(record) => record >= CAREER_LINE_UP,
        PickError::NoPick => true,
        PickError::Market(MarketError::List(count)) => {
            let shortest = state
                .scalars
                .home_market_players
                .len()
                .min(state.scalars.foreign_market_players.len());
            usize::from(count) * ENTRY_LEN + ENTRY_LEN > shortest
        }
        PickError::Team(_) | PickError::Market(_) | PickError::State(_) => false,
    }
}

/// See [`legitimate_pick`].
fn legitimate_foreign(error: ForeignError, state: &CareerState) -> bool {
    match error {
        ForeignError::ForeignPool(count) => usize::from(count) > state.markets.foreign_pool.len(),
        ForeignError::NoPick => true,
        ForeignError::Range(error) => legitimate_pick(error, state),
        ForeignError::Market(error) => legitimate_pick(PickError::Market(error), state),
        ForeignError::Pool(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_markets_fills_and_updates_are_upstream_s(
        (club, pool, selected) in (club(), transfer_pool(), prop_oneof![1 => 2..24usize, 1 => 40..80usize].prop_flat_map(|teams| prop::collection::vec(team(country()), teams))),
        (home, foreign, listed) in (entries(), entries(), prop::collection::vec((any::<prop::sample::Index>(), prop::collection::vec(any::<u8>(), PLAYER_LEN)), 0..20)),
        (players, national, backlogs, (home_count, foreign_count)) in (
            prop_oneof![8 => 16..=29u16, 1 => 0..=32u16],
            prop::bool::weighted(0.1),
            (0..4u16, 0..4u16),
            (prop_oneof![10 => 0..=25u16, 1 => any::<u16>()], prop_oneof![6 => 0..=15u16, 4 => 14..=30u16, 1 => any::<u16>()]),
        ),
        (text, season, call, rand2) in (params(), prop::bool::weighted(0.2), call(), any::<(u8, u8, u8)>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let size = |name: &str| fields.iter().find(|field| field.name == name).map(|field| field.size).expect("a field");
        // The lists: players of the selected teams or of the pool.
        let player_of = |(of_teams, at, player): &(bool, prop::sample::Index, u8)| -> [u8; ENTRY_LEN] {
            if *of_teams {
                let record = &selected[at.index(selected.len())];
                [record[0], record[1], *player, 0]
            } else {
                let record = &pool[at.index(POOL_RECORDS)];
                [record[0], record[1], record[MARKET_ORDINAL_AT], 0]
            }
        };
        let list = |entries: &[(bool, prop::sample::Index, u8)], len: usize| -> Vec<u8> {
            let mut bytes: Vec<u8> = entries.iter().flat_map(player_of).collect();
            bytes.resize(len, 0);
            bytes
        };
        // The foreign pool's players: some of the transfer pool's, their records random.
        let mut foreign_pool = vec![[0; MARKET_PLAYER_LEN]; ORIGINAL_FOREIGN_POOL];
        for (entry, (at, player)) in foreign_pool.iter_mut().zip(&listed) {
            let record = &pool[at.index(POOL_RECORDS)];
            entry[..3].copy_from_slice(&record[..3]);
            entry[4..].copy_from_slice(player);
        }
        let (home_backlog, foreign_backlog) = backlogs;
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            career_num_players: players,
            current_match_players: (0..RECORDS).collect(),
            is_national_selector: u16::from(national),
            home_market_players: list(&home, size("home_market_players")),
            num_home_market_players: within(home_count, home.len()),
            foreign_market_players: list(&foreign, size("foreign_market_players")),
            num_foreign_market_players: within(foreign_count, foreign.len()),
            home_market_update_backlog: home_backlog,
            foreign_market_update_backlog: foreign_backlog,
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            num_foreign_market_players_2: u16::try_from(listed.len()).expect("few"),
            ..CareerScalars::default()
        };
        let markets = Markets { foreign_pool, transfer_pool: pool.clone(), ..Markets::default() };
        let teams = Teams { selected: selected.into(), ..Teams::default() };
        let drawn = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets, teams, contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let numbering = WORLD.team_numbering();
        let game = if season { Game::Season } else { Game::Career };
        let (kind, at, of_pool) = call;
        let found_player = {
            let record = &pool[at.index(POOL_RECORDS)];
            if of_pool {
                (u16::from_be_bytes([record[0], record[1]]), record[MARKET_ORDINAL_AT])
            } else {
                (u16::from_be_bytes([record[1], record[0]]), record[MARKET_ORDINAL_AT].wrapping_add(1))
            }
        };
        let call = match kind {
            0 => FillCall::FillHome,
            1 => FillCall::UpdateHome,
            2 => FillCall::LoadPool,
            3 => FillCall::FindPool(found_player.0, found_player.1),
            4 => FillCall::AddForeign,
            5 => FillCall::FillForeign,
            _ => FillCall::UpdateForeign,
        };
        let mut ours = state.clone();
        let mut world = NoWorldSquad;
        let outcome = match call {
            FillCall::FillHome => fill_home_market(&mut ours, (&params, numbering), &mut world, &mut rng).map(|()| None).map_err(|error| (legitimate_pick(error, &state), error.to_string())),
            FillCall::UpdateHome => update_home_market(&mut ours, (&params, numbering), &mut world, &mut rng).map(|()| None).map_err(|error| (legitimate_pick(error, &state), error.to_string())),
            FillCall::LoadPool => load_pool(&mut ours, &[], game).map(|()| None).map_err(|error| (legitimate_foreign(error, &state), error.to_string())),
            FillCall::FindPool(team, player) => Ok(find_pool_player(&ours, (team, player))),
            FillCall::AddForeign => add_foreign_market_player(&mut ours, &params, &mut rng).map(|()| None).map_err(|error| (legitimate_foreign(error, &state), error.to_string())),
            FillCall::FillForeign => fill_foreign_market(&mut ours, (&params, &[]), game, &mut rng).map(|()| None).map_err(|error| (legitimate_foreign(error, &state), error.to_string())),
            FillCall::UpdateForeign => update_foreign_market(&mut ours, &params, &mut rng).map(|()| None).map_err(|error| (legitimate_foreign(error, &state), error.to_string())),
        };
        let found = match outcome {
            Ok(found) => found,
            Err((legitimate, error)) => {
                prop_assert!(legitimate, "refused: {}", error);
                return Ok(());
            }
        };
        prop_assert_eq!(oracle.career_market_fill(call, season), Ok(found), "what it finds");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
