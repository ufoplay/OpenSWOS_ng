//! `openswos_core::career::roster` against upstream's src/career_status.c, src/teams.c,
//! src/transfer_market.c and src/training_match.c: a random career (the club's 32 records of
//! random positions, names, shirts and goals, their forms half a trialist's or a reserve's,
//! their prices mostly within the steps, now and then 255; its record's number now and then
//! not the career's; its players mostly 16 to 29, now and then
//! 16 exactly, 30 to 32 or fewer than 16; its line-up, the menus' positions and the training
//! match's players mostly orders of its records, the positions now and then the line-up, the
//! training match's players now and then the line-up's; the menus' current team now and then
//! the club, its copy random; its transfer list, its offers, its selected and transfer market's
//! teams; the primary slot a tournament's or another's, its stage's teams and first round's legs
//! mostly small; a national team's manager or a sacked one now and then), random offers' params, the
//! world's own squad numbers or not, both generators at random states: the club's players
//! leaving and coming after a match (`CheckPlayersLeavingComing`), a trialist joining
//! (`AddTrialPlayer`, `TrainingMatch_AddTrialPlayerAtPosition`) or a player removed
//! (`RemovePlayerFromTeam`, mostly one the line-up fields). What the chairman says (each
//! message's code and name), the records the world is told left, each halt, the career and the
//! generators after alike. Cases ours refuses (records or players past the club's, a place past
//! its players, a price past the steps, a zero divisor, no players or no selected team of the
//! club's country to make a trialist by, a trialist's wage while the menus show the club:
//! upstream reads or writes past its arrays, divides by zero, draws for ever, or reads a
//! modifier at an address of its layout) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::Importer;
use openswos_core::career::market::MarketError;
use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::{
    Roster, RosterError, WorldSquad, add_trial_player, add_trial_player_at, leaving_coming,
    remove_player,
};
use openswos_core::career::state::{
    CareerState, Markets, SeasonTotals, TRANSFER_OFFER_LEN, TRANSFER_OFFERS, Teams,
};
use openswos_core::career::trialist::TrialistError;
use openswos_core::career::wages::{WageError, WageFacts};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::SLOT_LEN;
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, PLAYER_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::career::{RosterCall, RosterOutcome, WageFacts as OracleFacts};
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use squad_names::{COUNTRY, FIRST, NAME_AT, NAME_LEN, PRICE_AT, WORLD, country, name, team};
use std::path::PathBuf;

/// A player record's offsets: his shirt, his position and face, his form.
const SHIRT_AT: usize = 2;

/// See [`SHIRT_AT`].
const FACE_AT: usize = 26;

/// See [`SHIRT_AT`].
const FORM_AT: usize = 37;

/// The position bits' shift.
const POSITION_SHIFT: u8 = 5;

/// A trialist's form byte, a reserve's.
const TRIAL_FORMS: [u8; 2] = [0x9B, 0x9A];

/// The price steps.
const STEPS: u8 = 50;

/// The club's number, another its record's now and then.
const CLUB: u16 = 0x0A01;

/// See [`CLUB`].
const ANOTHER: u16 = 0x0A05;

/// The transfer list's entries the test fills.
const LISTED: usize = 5;

/// A tournament's type.
const TOURNAMENT: i16 = 2;

/// The club's records (the line-up's 32 places).
const RECORDS: u8 = 32;

/// The world told of the records leaving, its wage facts none.
#[derive(Debug, Default)]
struct Told(Vec<u16>);

impl WorldSquad for Told {
    fn own_leaving(&mut self, _: &CareerState, slot: usize) {
        self.0.push(u16::try_from(slot).expect("a record"));
    }

    fn wage_facts(&self, _: &CareerState, _: usize) -> WageFacts {
        WageFacts::default()
    }
}

/// The club's record (its number now and then not the career's): each player's position, face
/// bits, form (half a trialist's or a reserve's), price (mostly within the steps, now and then
/// 255), shirt and name.
fn club() -> impl Strategy<Value = [u8; CAREER_RECORD_LEN]> {
    let player = (
        (0..8u8, any::<u8>()),
        prop_oneof![1 => any::<u8>(), 1 => prop::sample::select(TRIAL_FORMS.to_vec())],
        prop_oneof![20 => 0..STEPS, 1 => any::<u8>(), 1 => Just(u8::MAX)],
        prop_oneof![3 => 1..=40u8, 1 => any::<u8>()],
        name(),
    );
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec(player, CAREER_LINE_UP),
        prop_oneof![7 => Just(CLUB), 1 => Just(ANOTHER)],
    )
        .prop_map(|(bytes, players, number)| {
            let mut club: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("the club's bytes");
            let [country, ordinal] = number.to_be_bytes();
            club[0] = country;
            club[1] = ordinal;
            for (slot, ((position, face), form, price, shirt, name)) in
                players.into_iter().enumerate()
            {
                let at = FIRST + slot * PLAYER_LEN;
                club[at + FACE_AT] =
                    position << POSITION_SHIFT | face & !(u8::MAX << POSITION_SHIFT);
                club[at + FORM_AT] = form;
                club[at + PRICE_AT] = price;
                club[at + SHIRT_AT] = shirt;
                club[at + NAME_AT..at + NAME_AT + NAME_LEN].fill(0);
                club[at + NAME_AT..at + NAME_AT + name.len()].copy_from_slice(&name);
            }
            club
        })
}

/// An order of the club's records, now and then a byte random.
fn order() -> impl Strategy<Value = Vec<u8>> {
    (
        Just((0..RECORDS).collect::<Vec<_>>()).prop_shuffle(),
        prop::option::weighted(0.1, (0..CAREER_LINE_UP, any::<u8>())),
    )
        .prop_map(|(mut order, random)| {
            if let Some((at, byte)) = random {
                order[at] = byte;
            }
            order
        })
}

/// The primary slot: random bytes, a tournament's or another's type, its stage's teams and its
/// first round's legs mostly small.
fn primary() -> impl Strategy<Value = (i16, Vec<u8>)> {
    (
        prop::collection::vec(any::<u8>(), SLOT_LEN),
        prop_oneof![2 => Just(TOURNAMENT), 1 => Just(0i16), 1 => Just(1i16)],
        prop_oneof![20 => 0..=5i16, 1 => any::<i16>()],
        prop_oneof![20 => 0..=5u16, 1 => any::<u16>()],
    )
        .prop_map(|(mut bytes, kind, stage, legs)| {
            let image: [u8; IMAGE_LEN] = bytes[..IMAGE_LEN].try_into().expect("an image");
            let mut competition = RunningCompetition::from_image(&image);
            competition.set_competition_type(kind);
            competition.set_num_teams_in_stage(stage);
            competition.set_cup_round_legs(0, legs);
            bytes[..IMAGE_LEN].copy_from_slice(competition.image());
            (kind, bytes)
        })
}

/// An offer for one of the club's players or another's.
fn offer() -> impl Strategy<Value = [u8; TRANSFER_OFFER_LEN]> {
    (
        prop::collection::vec(any::<u8>(), TRANSFER_OFFER_LEN),
        prop_oneof![Just(CLUB), any::<u16>()],
        prop::collection::vec(prop_oneof![0..RECORDS, Just(0xFF)], 4),
    )
        .prop_map(|(bytes, team, players)| {
            let mut offer: [u8; TRANSFER_OFFER_LEN] = bytes.try_into().expect("a record");
            offer[..2].copy_from_slice(&team.to_le_bytes());
            offer[2..6].copy_from_slice(&players);
            offer
        })
}

/// The club's scalars: its players, line-up, positions, training match's players and shirts,
/// form modifiers, wages, transfer list, offers' slots, a national team's or a sacked manager.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![6 => 17..=29u16, 2 => Just(16u16), 2 => 30..=32u16, 1 => 0..16u16],
            order(),
            prop_oneof![1 => Just(None), 1 => order().prop_map(Some)],
            prop_oneof![2 => Just(None), 1 => order().prop_map(Some)],
        ),
        (
            prop::collection::vec(any::<u8>(), CAREER_LINE_UP),
            prop::collection::vec(any::<u8>(), CAREER_LINE_UP),
            prop::collection::vec(-5000..5000i32, CAREER_LINE_UP),
            prop_oneof![20 => 1..=u16::MAX, 1 => Just(0)],
        ),
        (
            prop::collection::vec(
                prop_oneof![3 => 0..u16::from(RECORDS), 1 => any::<u16>()],
                LISTED,
            ),
            0..=u16::try_from(LISTED).expect("five"),
            prop_oneof![Just(u16::MAX), 0..u16::from(RECORDS)],
            prop_oneof![Just(u16::MAX), 0..u16::from(RECORDS)],
            any::<u16>(),
        ),
        (
            prop_oneof![10 => Just(0u16), 1 => Just(1)],
            prop_oneof![10 => Just(0u16), 1 => Just(1)],
            (0..=2u16, 0..4u16, 2..8u16, 0..8u16, 0..8u16),
        ),
    )
        .prop_map(
            |(
                (players, line_up, positions, saved),
                (shirts, modifiers, wages, divisor),
                (listed, count, selected, kept, accum),
                (national, sacked, (offers, swaps, swap_limit, pool, pool_limit)),
            )| {
                let saved = saved.unwrap_or_else(|| {
                    let fielded = usize::from(players).min(CAREER_LINE_UP);
                    let mut saved = line_up.clone();
                    saved[fielded..].fill(0xAA);
                    saved
                });
                CareerScalars {
                    sel_team_number: CLUB,
                    career_num_players: players,
                    player_positions: positions.unwrap_or_else(|| line_up.clone()),
                    current_match_players: line_up,
                    training_match_saved_players: saved,
                    training_match_saved_shirt_nums: shirts,
                    player_form_modifiers: modifiers,
                    weekly_wage_by_player_index: wages,
                    wage_scaling_divisor: divisor,
                    players_on_transfer_market_ids: Some(listed),
                    num_players_on_transfer_market: count,
                    sel_team_selected_player_position: selected,
                    training_match_saved_player_pos: kept,
                    removed_player_stat_accum: vec![accum],
                    is_national_selector: national,
                    youre_sacked: sacked,
                    num_offers: offers,
                    offer_swap_slots_used: swaps,
                    offer_swap_slot_limit: swap_limit,
                    transfer_pool_slots_used: pool,
                    transfer_pool_slot_limit: pool_limit,
                    ..CareerScalars::default()
                }
            },
        )
}

/// The call: the check after a match, a trialist joining (of a position drawn or given), a
/// player removed (mostly one the line-up fields: its place's, by a draw of the places).
fn call() -> impl Strategy<Value = (u8, u16, usize)> {
    (
        prop_oneof![1 => Just(0u8), 1 => Just(1), 3 => Just(2), 3 => Just(3)],
        0..8u16,
        prop_oneof![4 => 0..CAREER_LINE_UP, 1 => 32..64usize],
    )
}

/// The call of `kind` on `state`'s line-up.
fn roster_call((kind, position, place): (u8, u16, usize), state: &CareerState) -> RosterCall {
    let players = usize::from(state.scalars.career_num_players).clamp(1, CAREER_LINE_UP);
    let slot = if place < CAREER_LINE_UP {
        u16::from(state.scalars.current_match_players[place % players])
    } else {
        u16::try_from(place - CAREER_LINE_UP).expect("a record")
    };
    match kind {
        0 => RosterCall::AddTrialPlayer,
        1 => RosterCall::AddTrialPlayerAt(position),
        2 => RosterCall::Remove(slot),
        _ => RosterCall::LeavingComing,
    }
}

/// Whether ours refuses for a reason upstream reads or writes past, divides by zero, draws for
/// ever or reads its layout for.
fn legitimate(error: RosterError, state: &CareerState) -> bool {
    let scalars = &state.scalars;
    match error {
        RosterError::Players(players) => usize::from(players) >= CAREER_LINE_UP,
        RosterError::Record(record) | RosterError::Trialist(TrialistError::Record(record)) => {
            record >= CAREER_LINE_UP
        }
        RosterError::Insert { place, players } => place > players,
        RosterError::Wage(WageError::ShownModifier(_)) => state.club_players_in_current(),
        RosterError::Wage(WageError::Price { price, .. }) => price >= STEPS,
        RosterError::Wage(WageError::Divisor) => scalars.wage_scaling_divisor == 0,
        RosterError::Wage(WageError::LineUp { record, .. }) => {
            usize::from(record) >= CAREER_LINE_UP
        }
        RosterError::Wage(WageError::Player(record)) => record >= CAREER_LINE_UP,
        RosterError::Wage(WageError::Players(players)) => usize::from(players) > CAREER_LINE_UP,
        RosterError::Trialist(TrialistError::NoPlayers) => true,
        RosterError::Trialist(TrialistError::NoCountryTeam) => !state
            .teams
            .selected
            .iter()
            .any(|record| record[0] == COUNTRY),
        RosterError::Trialist(TrialistError::NoName) => true,
        RosterError::Market(MarketError::Offers(offers)) => usize::from(offers) > TRANSFER_OFFERS,
        RosterError::TransferList(count) => scalars
            .players_on_transfer_market_ids
            .as_ref()
            .is_none_or(|list| list.len() < usize::from(count)),
        RosterError::Halt(_)
        | RosterError::Entries(_)
        | RosterError::Wage(_)
        | RosterError::Trialist(_)
        | RosterError::Market(_)
        | RosterError::State(_) => false,
    }
}

/// Random offers' params, as a world's `career_params.json`.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (prop_oneof![Just(0u16), Just(1)], 400..600u16, 15..=45u16).prop_map(|(mode, pool, listing)| {
        format!(
            "{{\"transfer_quota_mode\": {mode}, \"foreign_pool_capacity\": {pool}, \
             \"foreign_listing_capacity\": {listing}}}"
        )
        .into_bytes()
    })
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_roster")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_club_s_players_leave_and_come_as_upstream_s(
        (club, scalars, (kind, primary)) in (club(), scalars(), primary()),
        (selected, tmd, current, shown) in (
            prop::collection::vec(team(country()), 1..6),
            prop::collection::vec(team(country()), 0..3),
            prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
            prop_oneof![4 => Just(false), 1 => Just(true)],
        ),
        (call, offers, text, squad_numbers) in (
            call(),
            prop::collection::vec(offer(), TRANSFER_OFFERS),
            params(),
            prop_oneof![3 => Just(false), 1 => Just(true)],
        ),
        (rand, rand2) in (any::<(u8, u8, u8)>(), any::<(u8, u8, u8)>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut scalars = scalars;
        scalars.primary_slot_type = kind;
        scalars.primary_competition_context = primary;
        scalars.num_selected_teams_inner = u16::try_from(selected.len()).expect("few");
        scalars.tmd_team_count = u16::try_from(tmd.len()).expect("few");
        if shown {
            scalars.current_team_number = CLUB;
        }
        let current = Box::new(current.try_into().expect("the copy's bytes"));
        let markets = Markets { transfer_offers: offers.try_into().expect("five offers"), ..Markets::default() };
        let drawn = CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals::default(),
            markets,
            teams: Teams { selected, tmd, current },
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand;
        oracle.set_rand_state(RandState { seed, xor_index, xor_key });
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        oracle.set_wage_facts([OracleFacts { own_extra: false, call_up: 0 }; CAREER_LINE_UP]);
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut numbering = WORLD.team_numbering().clone();
        numbering.squad_numbers = squad_numbers;
        let call = roster_call(call, &state);
        let mut rng = Rng::default();
        let (seed, xor_index, xor_key) = rand;
        rng.primary = Generator { seed, xor_index, xor_key };
        let (seed, xor_index, xor_key) = rand2;
        rng.secondary = Generator { seed, xor_index, xor_key };
        let mut ours = state.clone();
        let mut told = Told::default();
        let mut roster = Roster { params: &params, numbering: &numbering, world: &mut told };
        let outcome = match call {
            RosterCall::LeavingComing => leaving_coming(&mut ours, &mut roster, &mut rng)
                .map(|news| news.into_iter().map(|news| (news.message.code(), news.name)).collect()),
            RosterCall::AddTrialPlayer => add_trial_player(&mut ours, &mut roster, &mut rng).map(|_| Vec::new()),
            RosterCall::AddTrialPlayerAt(position) => {
                let position = u8::try_from(position).expect("a position");
                add_trial_player_at(&mut ours, &mut roster, position, &mut rng).map(|_| Vec::new())
            }
            RosterCall::Remove(slot) => remove_player(&mut ours, &mut roster, usize::from(slot), &mut rng).map(|()| Vec::new()),
        };
        let shown = match outcome {
            Ok(shown) => shown,
            Err(RosterError::Halt(code)) => {
                prop_assert_eq!(oracle.career_roster(call, squad_numbers).map(|_| ()), Err(code), "the halt");
                return Ok(());
            }
            Err(error) => {
                prop_assert!(legitimate(error, &state), "refused: {}", error);
                prop_assert_eq!(&ours, &state, "left");
                return Ok(());
            }
        };
        let theirs = oracle.career_roster(call, squad_numbers);
        prop_assert_eq!(theirs, Ok(RosterOutcome { shown, leaving: told.0 }));
        let Generator { seed, xor_index, xor_key } = rng.primary;
        prop_assert_eq!(oracle.rand_state(), RandState { seed, xor_index, xor_key }, "the first generator");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
