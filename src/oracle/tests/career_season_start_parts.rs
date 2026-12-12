//! The helpers of a season's start against upstream's (M7 #9b1): the markets at a career's start
//! and at a season's (src/career_init.c `Career_InitTransferMarketState`,
//! `Career_InitSeasonTransferMarketState`: a random career's seasons, pool and market scalars,
//! random quota params, the second generator at a random state), the season's money at its start
//! (src/career_status.c `Career_InitializeNewSeasonFinances`: a random club's players, their
//! prices mostly within the steps, wages, balances, sponsor, division, European cup's index and
//! slots, random sponsorship and league money params, the club playing a continental cup or not,
//! the world's prizes paying its term or not, another confederation's tie's tier), the teams'
//! budget ranks (src/diy_competition.c `InitializeNewSeason_BuildTeamBudgetRankTable`: a drawn
//! league, cup or tournament of the club's in the league's slot, its index table its order, the
//! teams' records random) and every national team's nationality and file
//! (src/teams.c `GetNationalityAndTeamFile`, a number of none halting): the career and the
//! generator after alike. Cases ours refuses (no season left to spread the quota over, a price
//! past the steps, an index below zero: upstream divides by zero or reads and writes past its
//! tables) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod slot_harness;

use career_harness::{load, read};
use openswos_career_params_json_resource::{CareerParamsJsonFormat, UnsignedKnob};
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::finances::NoWorldMoney;
use openswos_core::career::market::MarketError;
use openswos_core::career::market::season::{start_markets, start_season_markets};
use openswos_core::career::national::{NationalTeam, nationality_and_file};
use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::NoWorldSquad;
use openswos_core::career::season_money::SeasonMoneyError;
use openswos_core::career::season_money::budget::budget_ranks;
use openswos_core::career::season_money::new_season::{EuropeanTerm, new_season_finances};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::wages::WageError;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::SLOT_LEN;
use openswos_core::competition::value::Prices;
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::career::WageFacts as OracleFacts;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use slot_harness::{
    CLUB_COUNTRY, Drawn, FIRST, Kind, PLAYER, PRICE, RECORD, drawn, loaded, record, searched,
};
use std::path::PathBuf;

/// The price steps.
const STEPS: u8 = 50;

/// The budget ranks' table's bytes.
const RANKS: usize = 128;

/// A tournament's index table's offset in its slot (its draw's parked shuffle).
const TOURNAMENT_INDICES: usize = 0x5A;

/// Upstream's halt for a national team it holds not.
const NO_NATIONAL_TEAM: u16 = 0x4543;

/// The national teams' numbers walked past the world's own: the first file's, to its last.
const NATIONAL_NUMBERS: std::ops::RangeInclusive<u16> = 0x5000..=0x55FF;

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_season_start_parts")
}

/// A career of `scalars` and the club's record `club`, nothing else held.
fn career(scalars: CareerScalars, club: [u8; CAREER_RECORD_LEN]) -> CareerState {
    CareerState {
        scalars,
        club: Box::new(club),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams::default(),
        contests: Contests::default(),
        seasons: Vec::new().into(),
        world: Default::default(),
    }
}

/// `params` read as upstream's loader and ours read them, loaded into the oracle.
fn params_into(oracle: &mut Oracle, text: &[u8]) -> CareerParams {
    let _ = oracle.load_career_params(&folder(), text);
    CareerParams::of(Some(&CareerParamsJsonFormat::import(text).expect("params")))
}

/// The second generator of state `(seed, xor_index, xor_key)`, set on upstream's and ours.
fn second(oracle: &mut Oracle, (seed, xor_index, xor_key): (u8, u8, u8)) -> Rng {
    oracle.set_rand2_state(RandState {
        seed,
        xor_index,
        xor_key,
    });
    let mut rng = Rng::default();
    rng.secondary = Generator {
        seed,
        xor_index,
        xor_key,
    };
    rng
}

/// Ours after (the second generator's scalars its) and upstream's career alike, and the
/// generators.
fn same(oracle: &mut Oracle, mut ours: CareerState, rng: &Rng) -> Result<(), TestCaseError> {
    let fields = oracle.career_scalar_fields();
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = rng.secondary;
    ours.scalars.seed_2 = seed;
    ours.scalars.rand_xor_index_2 = xor_index;
    ours.scalars.rand_xor_key_2 = xor_key;
    prop_assert_eq!(read(oracle, &fields).map_err(TestCaseError::fail)?, ours);
    let after = oracle.rand2_state();
    prop_assert_eq!(
        (after.seed, after.xor_index, after.xor_key),
        (seed, xor_index, xor_key),
        "the second generator"
    );
    Ok(())
}

/// The club's record: random, each of its 32 players' prices mostly within the steps.
fn club() -> impl Strategy<Value = [u8; CAREER_RECORD_LEN]> {
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec(
            prop_oneof![30 => 0..STEPS, 1 => any::<u8>()],
            CAREER_LINE_UP,
        ),
    )
        .prop_map(|(bytes, prices)| {
            let mut club: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("the club's bytes");
            for (slot, price) in prices.into_iter().enumerate() {
                club[FIRST + slot * PLAYER + PRICE] = price;
            }
            club
        })
}

/// The club's prices: its first 16 players'.
fn club_prices(club: &[u8]) -> Prices {
    std::array::from_fn(|slot| club[FIRST + slot * PLAYER + PRICE])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_markets_start_as_upstream_s(
        (completed, showing, pool) in (0..12u16, prop_oneof![10 => 0..40u16, 1 => any::<u16>()], prop_oneof![3 => 0..600u16, 1 => any::<u16>()]),
        (seasons, mode, quota) in (prop_oneof![1..=40u16, any::<u16>()], prop_oneof![Just(0u16), Just(1), any::<u16>()], any::<u16>()),
        (scalars, rand2, season) in (any::<[u16; 8]>(), any::<(u8, u8, u8)>(), any::<bool>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let [offers, weeks, listed, phase, used, swaps, pending, backlog] = scalars;
        let drawn = career(CareerScalars {
            career_seasons_completed: completed,
            current_season_showing: showing,
            num_foreign_market_players_2: pool,
            num_offers: offers,
            time_to_negotiate: weeks,
            num_players_on_transfer_market: listed,
            transfer_market_phase: phase,
            transfer_pool_slots_used: used,
            offer_swap_slots_used: swaps,
            pending_foreign_player_count: pending,
            home_market_update_backlog: backlog,
            ..CareerScalars::default()
        }, [0; CAREER_RECORD_LEN]);
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let text = format!(
            "{{\"num_seasons\": {seasons}, \"transfer_quota_mode\": {mode}, \"transfer_quota\": {quota}}}"
        );
        let params = params_into(&mut oracle, text.as_bytes());
        let mut rng = second(&mut oracle, rand2);
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut ours = state.clone();
        if season {
            match start_season_markets(&mut ours, &params) {
                Ok(()) => {}
                Err(MarketError::NoSeasonLeft) => {
                    prop_assert_eq!(params.unsigned(UnsignedKnob::NumSeasons), showing, "the last season");
                    prop_assert_eq!(&ours, &state, "left");
                    return Ok(());
                }
                Err(error) => prop_assert!(false, "refused: {}", error),
            }
        } else {
            start_markets(&mut ours, &mut rng);
        }
        oracle.career_start_markets(season);
        same(&mut oracle, ours, &rng)?;
    }

    #[test]
    fn the_season_s_money_starts_as_upstream_s(
        club in club(),
        (players, order, wages, modifiers) in (
            prop_oneof![8 => 0..=22u16, 2 => 23..=32u16],
            Just((0..32u8).collect::<Vec<_>>()).prop_shuffle(),
            prop::collection::vec(-5000..5000i32, CAREER_LINE_UP),
            prop::collection::vec(any::<u8>(), CAREER_LINE_UP),
        ),
        (balances, staying, factor, division, index, divisor) in (
            any::<(i32, i32, u16)>(),
            prop_oneof![Just(0u16), Just(1)],
            prop_oneof![3 => 0..=32u16, 1 => any::<u16>()],
            prop_oneof![10 => 0..4u16, 1 => any::<u16>()],
            prop_oneof![10 => 0..10u16, 1 => any::<u16>()],
            prop_oneof![20 => 1..40u16, 1 => any::<u16>().prop_filter("a divisor", |&divisor| divisor != 0)],
        ),
        (primary, european_slot) in (prop::collection::vec(any::<u8>(), SLOT_LEN), prop::collection::vec(any::<u8>(), SLOT_LEN)),
        (mode, sponsorship, league_money) in (
            prop_oneof![Just(0u16), Just(1)],
            prop::collection::vec(0..40u16, 0..=4),
            prop::collection::vec(0..40u16, 0..=4),
        ),
        (european, rand2) in ((any::<bool>(), any::<bool>(), prop_oneof![Just(-1i32), 0..4i32, any::<i32>()]), any::<(u8, u8, u8)>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let (new_balance, starting, investments) = balances;
        let club_number = u16::from_be_bytes([club[0], club[1]]);
        let drawn = career(CareerScalars {
            sel_team_number: club_number,
            current_team_number: club_number.wrapping_add(1),
            career_num_players: players,
            current_match_players: order.clone(),
            player_positions: order,
            weekly_wage_by_player_index: wages,
            player_form_modifiers: modifiers,
            wage_scaling_divisor: divisor,
            new_balance,
            starting_balance: starting,
            additional_investments: investments,
            staying_in_old_club: staying,
            sensisoft_plc_sponsorship_factor: factor,
            current_division_index: division,
            euro_cup_slot_index: index,
            primary_competition_context: primary,
            euro_cups_competition_context: european_slot,
            ..CareerScalars::default()
        }, club);
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        oracle.set_wage_facts([OracleFacts { own_extra: false, call_up: 0 }; CAREER_LINE_UP]);
        let list = |values: &[u16]| values.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
        let text = format!(
            "{{\"sponsorship_mode\": {mode}, \"sponsorship_weeks\": [{}], \"league_distribution_weeks\": [{}]}}",
            list(&sponsorship), list(&league_money)
        );
        let params = params_into(&mut oracle, text.as_bytes());
        let mut rng = second(&mut oracle, rand2);
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let (playing, prizes_pay, tier) = european;
        let term = EuropeanTerm {
            playing,
            prizes_pay,
            conti_tier: (tier >= 0).then(|| u16::try_from(tier & 0xFFFF).expect("a word")),
        };
        let mut ours = state.clone();
        match new_season_finances(&mut ours, &params, (&mut NoWorldMoney, &mut NoWorldSquad), term, &mut rng) {
            Ok(()) => {}
            Err(SeasonMoneyError::Wage(WageError::Price { price, .. })) => {
                prop_assert!(price >= STEPS, "a price within the steps refused");
                return Ok(());
            }
            Err(SeasonMoneyError::Gate(_)) => {
                prop_assert!(club_prices(state.club.as_slice()).iter().any(|&price| price >= STEPS), "a value base refused");
                return Ok(());
            }
            Err(error) => prop_assert!(false, "refused: {}", error),
        }
        prop_assert_eq!(oracle.career_new_season_finances((playing, prizes_pay, tier)), Ok(()));
        same(&mut oracle, ours, &rng)?;
    }

    #[test]
    fn the_teams_budget_ranks_are_upstream_s(
        (drawn, at) in (drawn(), 0..24usize),
        records in prop::collection::vec(record(), 2 * slot_harness::MOST_TEAMS),
        (club, ranks) in (club(), prop::collection::vec(any::<u8>(), RANKS)),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let club_number = u16::from_be_bytes([CLUB_COUNTRY, 1]);
        let image = slot_of(drawn.clone(), at, club_number);
        let mut club = club;
        club[..2].copy_from_slice(&club_number.to_be_bytes());
        let drawn_state = career(CareerScalars {
            sel_team_number: club_number,
            primary_competition_context: image,
            team_budget_rank_table: ranks,
            current_match_players: (0..32).collect(),
            ..CareerScalars::default()
        }, club);
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut numbers: Vec<[u8; 2]> = drawn.numbers.iter().copied().filter(|number| number[0] != CLUB_COUNTRY).collect();
        numbers.sort_unstable();
        let teams: Vec<([u8; 2], [u8; RECORD])> = numbers.into_iter().zip(records).collect();
        let club_record = state.club.clone();
        let held = teams.clone();
        let prices = move |number: u16| -> Option<Prices> {
            if number.to_be_bytes()[0] == CLUB_COUNTRY {
                Some(club_prices(club_record.as_slice()))
            } else {
                Some(loaded(&held, number))
            }
        };
        let mut ours = state.clone();
        match budget_ranks(&mut ours, &[], &prices) {
            Ok(()) => {}
            Err(SeasonMoneyError::Ranks(byte)) => {
                prop_assert!(drawn.wild, "an index {} refused of a drawn order", byte);
                return Ok(());
            }
            Err(error) => prop_assert!(false, "refused: {}", error),
        }
        prop_assert_eq!(oracle.career_budget_ranks(&teams), Ok(()));
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}

/// A slot's image of `drawn`, the club at its place `at`, its kind's index table its order (a
/// league's shuffle, a cup's grid pairings, a tournament's parked indices).
fn slot_of(mut drawn: Drawn, at: usize, club: u16) -> Vec<u8> {
    let place = at % drawn.numbers.len();
    drawn.numbers[place] = club.to_be_bytes();
    let (slot, _, _, _) = searched(&drawn, false);
    let mut image = slot.image().to_vec();
    match drawn.kind {
        Kind::League => {
            let bytes: [u8; IMAGE_LEN] = image[..IMAGE_LEN].try_into().expect("an image");
            let mut league = RunningCompetition::from_image(&bytes);
            for (place, &index) in drawn.order.iter().enumerate() {
                league.set_shuffle_and_pad(place, index);
            }
            image[..IMAGE_LEN].copy_from_slice(league.image());
        }
        Kind::Cup => {}
        Kind::Tournament => {
            for (place, &index) in drawn.order.iter().enumerate() {
                image[TOURNAMENT_INDICES + place] = index;
            }
        }
    }
    image
}

#[test]
fn every_national_team_s_nationality_and_file_are_upstream_s() {
    let mut oracle = Oracle::lock();
    let (records, (_, counted), _) = oracle.national_jobs();
    let national: Vec<NationalTeam> = records
        .into_iter()
        .take(usize::from(counted))
        .map(|(team, nationality, club_file, skill)| NationalTeam {
            team,
            nationality,
            club_file,
            skill,
        })
        .collect();
    let numbers: Vec<u16> = national
        .iter()
        .map(|team| team.team)
        .chain(NATIONAL_NUMBERS)
        .chain([0, u16::MAX])
        .collect();
    for team in numbers {
        let theirs = oracle.national_team_nationality(team);
        match nationality_and_file(&national, team) {
            Some(found) => assert_eq!(theirs, Ok(found), "team {team:#06x}"),
            None => assert_eq!(theirs, Err(NO_NATIONAL_TEAM), "team {team:#06x}"),
        }
    }
}
