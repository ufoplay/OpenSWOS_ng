//! `openswos_core::career::after_match` against upstream's src/career_status.c
//! `UpdateCareerAfterMatch`: a random career (its slots random competitions of the club's,
//! `slot_harness`, the club in its league's, its warnings, places and finished flags random; its
//! chairman's warnings' states and cooldowns, its balance mostly about none, its expected rank, the
//! season's month and the job offers' bias, the wages' divisor; the club's 32 records' forms half a
//! trialist's or a reserve's, their prices mostly within the steps, its players mostly 16 to 29 in
//! an order of its records; its selected teams the slots' (their names ended) and some of its
//! country's, now and then a player an offer took from it; a national team's manager now and then),
//! random offers' params, both generators random, the game's tick random: the career after a match,
//! the chairman's messages (each code, and the squad's news's name), the records the world is told
//! left, each halt, the career and the generators after alike. Cases ours refuses (as the
//! chairman's, the roster's and the contest's tests leave out) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod slot_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::after_match::{AfterMatchError, after_match};
use openswos_core::career::chairman::{ChairmanError, Others};
use openswos_core::career::contest::PickError;
use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::{ExtraPlayer, Roster, RosterError, WorldSquad};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::trialist::TrialistError;
use openswos_core::career::wages::{WageError, WageFacts};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::place::{PlaceError, Zones};
use openswos_core::competition::value::Prices;
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, MatchTeam, PLAYER_LEN, PLAYERS};
use openswos_oracle::Oracle;
use openswos_oracle::career::{RosterOutcome, WageFacts as OracleFacts};
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use slot_harness::{CLUB_COUNTRY, RECORD, drawn, loaded, record, slot_with};
use squad_names::{FIRST, NAME_AT, NAME_LEN, PRICE_AT, WORLD, name, team};
use std::path::PathBuf;

/// A player record's offsets: his position and face, his form.
const FACE_AT: usize = 26;

/// See [`FACE_AT`].
const FORM_AT: usize = 37;

/// The position bits' shift.
const POSITION_SHIFT: u8 = 5;

/// A trialist's form byte, a reserve's.
const TRIAL_FORMS: [u8; 2] = [0x9B, 0x9A];

/// The price steps.
const STEPS: u8 = 50;

/// The club's records.
const RECORDS: u8 = 32;

/// The career contest's bytes (the original's 25 entries of 4).
const CONTEST_LEN: usize = 100;

/// The world told of the records leaving, its wage facts none, its picks the 16's.
#[derive(Debug, Default)]
struct Told(Vec<u16>);

impl WorldSquad for Told {
    fn own_leaving(&mut self, _: &CareerState, slot: usize) {
        self.0.push(u16::try_from(slot).expect("a record"));
    }

    fn wage_facts(&self, _: &CareerState, _: usize) -> WageFacts {
        WageFacts::default()
    }

    fn market_pick(&mut self, _: u16, pick: u16, _: &mut Rng) -> u16 {
        pick
    }

    fn extra_player(&self, _: u16, _: u16) -> Option<ExtraPlayer> {
        None
    }

    fn called_up(&self, _: &CareerState, _: usize) -> bool {
        false
    }

    fn extra_left(&mut self, _: u16, _: u16, _: &[u8]) {}

    fn after_sale(&mut self, _: &mut CareerState, _: u16, _: u16) {}

    fn take_added(&mut self, _: &mut CareerState) -> bool {
        false
    }

    fn club_loaded(&mut self, _: &mut CareerState) {}

    fn job_change(&mut self, _: &mut CareerState) {}
}

/// The club's record of number `number`: each player's position, form (half a trialist's or a
/// reserve's), price (mostly within the steps) and name.
fn club(number: u16) -> impl Strategy<Value = [u8; CAREER_RECORD_LEN]> {
    let player = (
        0..8u8,
        prop_oneof![1 => any::<u8>(), 1 => prop::sample::select(TRIAL_FORMS.to_vec())],
        prop_oneof![20 => 0..STEPS, 1 => any::<u8>()],
        name(),
    );
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec(player, CAREER_LINE_UP),
    )
        .prop_map(move |(bytes, players)| {
            let mut club: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("the club's bytes");
            club[..2].copy_from_slice(&number.to_be_bytes());
            for (slot, (position, form, price, name)) in players.into_iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN;
                club[at + FACE_AT] = position << POSITION_SHIFT;
                club[at + FORM_AT] = form;
                club[at + PRICE_AT] = price;
                club[at + NAME_AT..at + NAME_AT + NAME_LEN].fill(0);
                club[at + NAME_AT..at + NAME_AT + name.len()].copy_from_slice(&name);
            }
            club
        })
}

/// The career's chairman's and squad's scalars, the club of number `number`.
fn scalars(number: u16) -> impl Strategy<Value = CareerScalars> {
    let warning = || prop_oneof![10 => 0..8u16, 1 => any::<u16>()];
    let order = || Just((0..RECORDS).collect::<Vec<_>>()).prop_shuffle();
    (
        (
            prop::bool::weighted(0.2),
            (warning(), warning()),
            (0..3u16, 0..3u16),
            prop_oneof![-500..500i32, any::<i32>()],
            prop_oneof![10 => 0..30u16, 1 => any::<u16>()],
        ),
        (
            any::<(u8, u8)>(),
            prop_oneof![20 => 1..20u16, 1 => Just(0)],
            any::<(bool, bool)>(),
            0..=2u16,
        ),
        (
            prop_oneof![6 => 17..=29u16, 1 => Just(16u16), 1 => 30..=32u16],
            order(),
            prop::collection::vec(any::<u8>(), CAREER_LINE_UP),
            prop::collection::vec(-5000..5000i32, CAREER_LINE_UP),
        ),
    )
        .prop_map(
            move |(
                (
                    national,
                    (performance, overdraft),
                    (performance_cooldown, overdraft_cooldown),
                    balance,
                    expected,
                ),
                ((phase, bias), divisor, (lost, updated), taken),
                (players, line_up, modifiers, wages),
            )| {
                let fielded = usize::from(players).min(CAREER_LINE_UP);
                let mut saved = line_up.clone();
                saved[fielded..].fill(0xAA);
                CareerScalars {
                    sel_team_number: number,
                    is_national_selector: u16::from(national),
                    performance_warning_state: performance,
                    overdraft_warning_state: overdraft,
                    performance_warning_cooldown: performance_cooldown,
                    overdraft_warning_cooldown: overdraft_cooldown,
                    new_balance: balance,
                    expected_league_rank_index: expected,
                    view_random_phase: phase,
                    career_job_offer_phase_bias: bias,
                    wage_scaling_divisor: divisor,
                    career_team_lost_match: u16::from(lost),
                    competition_slot_updated_flag: u16::from(updated),
                    removed_offer_players_from_selected_team_count: taken,
                    career_num_players: players,
                    player_positions: line_up.clone(),
                    training_match_saved_players: saved,
                    training_match_saved_shirt_nums: (1..=RECORDS).collect(),
                    current_match_players: line_up,
                    player_form_modifiers: modifiers,
                    weekly_wage_by_player_index: wages,
                    removed_player_stat_accum: vec![0],
                    players_on_transfer_market_ids: Some(vec![0; 5]),
                    home_market_players: vec![0; CONTEST_LEN],
                    offer_swap_slot_limit: 4,
                    transfer_pool_slot_limit: 4,
                    ..CareerScalars::default()
                }
            },
        )
}

/// Whether ours refuses for a reason upstream reads or writes past, divides by zero, draws for
/// ever or reads its layout for.
fn legitimate(error: AfterMatchError, state: &CareerState, wild: bool) -> bool {
    let scalars = &state.scalars;
    let past = |record: usize| record >= CAREER_LINE_UP;
    match error {
        AfterMatchError::Chairman(ChairmanError::Divisor)
        | AfterMatchError::Roster(RosterError::Wage(WageError::Divisor)) => {
            scalars.wage_scaling_divisor == 0
        }
        AfterMatchError::Chairman(
            ChairmanError::Place(PlaceError::PastImage) | ChairmanError::Teams,
        ) => wild,
        AfterMatchError::Roster(RosterError::Players(players)) => {
            usize::from(players) >= CAREER_LINE_UP
        }
        AfterMatchError::Roster(
            RosterError::Record(record) | RosterError::Trialist(TrialistError::Record(record)),
        )
        | AfterMatchError::Pick(PickError::Record(record)) => past(record),
        AfterMatchError::Roster(RosterError::Insert { place, players }) => place > players,
        AfterMatchError::Roster(RosterError::Wage(WageError::Price { price, .. })) => {
            price >= STEPS
        }
        AfterMatchError::Roster(RosterError::Wage(WageError::LineUp { record, .. })) => {
            past(usize::from(record))
        }
        AfterMatchError::Roster(RosterError::Trialist(
            TrialistError::NoPlayers | TrialistError::NoName,
        ))
        | AfterMatchError::Pick(PickError::NoPick) => true,
        AfterMatchError::Roster(RosterError::Trialist(TrialistError::NoCountryTeam)) => !state
            .teams
            .selected
            .iter()
            .any(|record| record[0] == CLUB_COUNTRY),
        AfterMatchError::Pick(PickError::Players(players)) => usize::from(players) > CAREER_LINE_UP,
        AfterMatchError::Chairman(ChairmanError::Slot(_) | ChairmanError::Place(_))
        | AfterMatchError::Roster(
            RosterError::Halt(_)
            | RosterError::Entries(_)
            | RosterError::Starters(_)
            | RosterError::TransferList(_)
            | RosterError::Wage(_)
            | RosterError::Trialist(_)
            | RosterError::Market(_)
            | RosterError::State(_)
            | RosterError::Count(_),
        )
        | AfterMatchError::Pick(PickError::Team(_) | PickError::Market(_) | PickError::State(_)) => {
            false
        }
    }
}

/// The halt upstream makes for `error`, if one.
fn halt(error: AfterMatchError) -> Option<u16> {
    match error {
        AfterMatchError::Chairman(ChairmanError::Place(PlaceError::Halt(code)))
        | AfterMatchError::Roster(RosterError::Halt(code)) => Some(code),
        AfterMatchError::Chairman(_) | AfterMatchError::Roster(_) | AfterMatchError::Pick(_) => {
            None
        }
    }
}

/// Random offers' params, as a world's `career_params.json`.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (prop_oneof![Just(0u16), Just(1)], 15..=45u16).prop_map(|(mode, listing)| {
        format!("{{\"transfer_quota_mode\": {mode}, \"foreign_listing_capacity\": {listing}}}")
            .into_bytes()
    })
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_after_match")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_career_after_a_match_is_upstream_s(
        (number, (club, scalars)) in any::<u8>().prop_flat_map(|ordinal| {
            let number = u16::from_be_bytes([CLUB_COUNTRY, ordinal]);
            (Just(number), (club(number), scalars(number)))
        }),
        (slots, places, settings) in (prop::collection::vec(drawn(), 3), prop::array::uniform3(0..24usize), prop::array::uniform3((any::<bool>(), (0..4u16, 0..4u16), any::<bool>()))),
        (records, own) in (
            prop::collection::vec(record(), 3 * slot_harness::MOST_TEAMS),
            prop::collection::vec(team(Just(CLUB_COUNTRY)), 1..4),
        ),
        (others, tick, text) in (any::<(bool, bool)>(), any::<u16>(), params()),
        (rand, rand2) in (any::<(u8, u8, u8)>(), any::<(u8, u8, u8)>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut slots = slots;
        let images: Vec<Vec<u8>> = slots.iter_mut().zip(places).zip(settings).map(|((drawn, at), setting)| slot_with(drawn, at, number, setting)).collect();
        // The selected teams: the slots' (their records' numbers theirs), then some of the
        // club's country.
        let mut numbers: Vec<[u8; 2]> = slots.iter().flat_map(|drawn| drawn.numbers.iter().copied()).filter(|number| number[0] != CLUB_COUNTRY).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let mut teams: Vec<([u8; 2], [u8; RECORD])> = numbers
            .into_iter()
            .zip(records)
            .map(|(number, mut record)| {
                record[..2].copy_from_slice(&number);
                // Each name ended within its bytes (a trialist's origin may draw from them).
                for slot in 0..PLAYERS {
                    record[FIRST + slot * PLAYER_LEN + NAME_AT + NAME_LEN - 1] = 0;
                }
                (number, record)
            })
            .collect();
        teams.extend(own.into_iter().map(|record| ([record[0], record[1]], record)));
        let mut scalars = scalars;
        scalars.primary_competition_context = images[0].clone();
        scalars.competition_context = images[1].clone();
        scalars.tertiary_competition_context = images[2].clone();
        scalars.num_selected_teams_inner = u16::try_from(teams.len()).expect("few");
        let selected = teams.iter().map(|(_, record)| *record).collect();
        let current = Box::new([0; CAREER_RECORD_LEN]);
        let drawn_state = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams: Teams { selected, tmd: Vec::new(), current, file: None, ..Teams::default() }, contests: Contests::default(), seasons: Vec::new() };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        let state_of = |(seed, xor_index, xor_key): (u8, u8, u8)| RandState { seed, xor_index, xor_key };
        oracle.set_rand_state(state_of(rand));
        oracle.set_rand2_state(state_of(rand2));
        oracle.set_wage_facts([OracleFacts { own_extra: false, call_up: 0 }; CAREER_LINE_UP]);
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        // The club's country's teams' prices are the club's (the loader's career club).
        let record = state.club.first_chunk::<RECORD>().expect("a record");
        let club_prices: Prices = std::array::from_fn(|slot| MatchTeam::selected(record).price(slot).cast_unsigned());
        let prices = |number: u16| {
            if number.to_be_bytes()[0] == CLUB_COUNTRY {
                Some(club_prices)
            } else {
                Some(loaded(&teams, number))
            }
        };
        let generator = |(seed, xor_index, xor_key): (u8, u8, u8)| Generator { seed, xor_index, xor_key };
        let mut rng = Rng::default();
        rng.primary = generator(rand);
        rng.secondary = generator(rand2);
        let mut ours = state.clone();
        let mut told = Told::default();
        let numbering = WORLD.team_numbering();
        let mut roster = Roster { params: &params, numbering, world: &mut told };
        let mut split = SplitState::default();
        let zones = Zones { splits: &[], state: &mut split };
        let in_play = Others { secondary: others.0, tertiary: others.1 };
        let outcome = after_match(&mut ours, &mut roster, (in_play, tick), (zones, &prices), &mut rng);
        let in_play = ([others.0, others.1], tick);
        let done = match outcome {
            Ok(done) => done,
            Err(error) => {
                if let Some(code) = halt(error) {
                    let theirs = oracle.career_after_match(in_play, &teams, false);
                    prop_assert_eq!(theirs.map(|_| ()), Err(code), "the halt");
                } else {
                    prop_assert!(legitimate(error, &state, slots[0].wild), "refused: {}", error);
                }
                return Ok(());
            }
        };
        let theirs = oracle.career_after_match(in_play, &teams, false);
        let shown = done.warning.map(|message| (message.code(), Vec::new())).into_iter()
            .chain(done.news.map(|news| (news.message.code(), news.name)))
            .collect();
        prop_assert_eq!(theirs, Ok(RosterOutcome { shown, leaving: told.0, answer: None }));
        let first = oracle.rand_state();
        prop_assert_eq!((first.seed, first.xor_index, first.xor_key), (rng.primary.seed, rng.primary.xor_index, rng.primary.xor_key), "the first generator");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
