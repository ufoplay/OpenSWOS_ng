//! `openswos_core::career::transfer` and `trialist::convert_other_to_trialist` against upstream's
//! src/transfer_market.c `Career_RemovePlayerFromTeamInternal`,
//! `Career_ConvertPlayerToTrialistFromName` (another club's path),
//! `Career_RemovePlayerAndAddAsTrialist`, `Career_TransferPlayerAndAddReplacedToMarketPool`,
//! `Career_AcceptOffer_SellPlayer` and `Career_AcceptOffer_BuyPlayer`: a random career (the
//! club's 32 records of random positions, names, shirts, forms, prices and statuses; its players
//! mostly 16 to 29; its line-up and the training match's players orders of its records; its
//! transfer list, offers, swap and pool slots; the primary slot's bench; its money and its totals
//! due or not), its selected teams of its country (now and then the menus' current team one of
//! them), the transfer market's, a world team file of its country holding others, the career
//! contest and the foreign market holding some of the other club's players, a career pool with
//! room; the other club held or only in its file; a random call (a player off the markets, one
//! made a trialist, bought, sold, a deal accepted either way, a world's period's credit random),
//! random params, a season's game now and then, the second generator random: what the chairman
//! says, the world's calls, each halt, the career and the generator after alike. Cases ours
//! refuses (records, places or players past theirs, a price past the steps, no players or no
//! team of the country to make a trialist by, a file or a team the world has none of, a
//! trialist's wage while the menus show the club: upstream reads or writes past them, draws for
//! ever, divides by zero or loads a file of its own) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::{Importer, TeamFileNumber};
use openswos_core::career::finances::WorldMoney;
use openswos_core::career::market::MarketError;
use openswos_core::career::match_stats::Game;
use openswos_core::career::params::CareerParams;
use openswos_core::career::pool::PoolError;
use openswos_core::career::roster::{ExtraPlayer, Roster, RosterError, WorldSquad};
use openswos_core::career::squads::{BTeamError, ReturnContext};
use openswos_core::career::state::{
    CareerState, Contests, MARKET_PLAYER_LEN, Markets, SeasonTotals, TRANSFER_OFFER_LEN,
    TRANSFER_OFFERS, Teams,
};
use openswos_core::career::team_file::{TeamFileError, TeamFiles, TeamReader};
use openswos_core::career::transfer::{
    Deal, Market, TransferError, accept_purchase, accept_sale, buy_player, remove_from_team,
    sell_player,
};
use openswos_core::career::trialist::{TrialistError, convert_other_to_trialist};
use openswos_core::career::wages::{WageError, WageFacts};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::SLOT_LEN;
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, PLAYER_LEN, PLAYERS, RECORD_LEN};
use openswos_core::world::TEAM_FILES;
use openswos_oracle::Oracle;
use openswos_oracle::career::{BidOrdinals, TransferCall, TransferOutcome};
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use squad_names::{COUNTRY, FIRST, NAME_AT, NAME_LEN, PRICE_AT, WORLD, name, team};
use std::path::PathBuf;

/// A player record's offsets: his shirt, his position and face, his cards, his form.
const SHIRT_AT: usize = 2;

/// See [`SHIRT_AT`].
const FACE_AT: usize = 26;

/// See [`SHIRT_AT`].
const CARDS_AT: usize = 27;

/// See [`SHIRT_AT`].
const FORM_AT: usize = 37;

/// A team record's offset of its line-up.
const LINE_UP_AT: usize = 60;

/// The position bits' shift; the price steps.
const POSITION_SHIFT: u8 = 5;

/// See [`POSITION_SHIFT`].
const STEPS: u8 = 50;

/// The club's number.
const CLUB: u16 = 0x0A01;

/// The club's records.
const RECORDS: u8 = 32;

/// The transfer list's entries the test fills; a list's entries' bytes.
const LISTED: usize = 5;

/// See [`LISTED`].
const ENTRY_LEN: usize = 4;

/// The career contest's and the foreign market's bytes.
const LIST_LEN: usize = 100;

/// A tournament's type.
const TOURNAMENT: i16 = 2;

/// A player's injury keeping him out.
const INJURED: u8 = 0x08;

/// The ordinals of the world file's teams of the club's country: past those the career holds.
const FILE_ORDINALS: std::ops::Range<u8> = 0x20..0x24;

/// The world told: the records leaving, the extras bought, the sales.
#[derive(Debug, Default)]
struct Told {
    /// The club's records told left.
    leaving: Vec<u16>,
    /// The extras bought.
    extras: Vec<(u16, u16)>,
    /// The sales.
    sales: Vec<(u16, u16)>,
}

impl WorldSquad for Told {
    fn own_leaving(&mut self, _: &mut CareerState, slot: usize) {
        self.leaving.push(u16::try_from(slot).expect("a record"));
    }

    fn wage_facts(&mut self, _: &CareerState, _: usize) -> WageFacts {
        WageFacts::default()
    }

    fn market_pick(&mut self, _: &CareerState, _: u16, pick: u16, _: &mut Rng) -> u16 {
        pick
    }

    fn extra_player(&mut self, _: &CareerState, _: u16, _: u16) -> Option<ExtraPlayer> {
        None
    }

    fn extra_record(&mut self, _: &CareerState, _: u16, _: u16) -> Option<&mut [u8; PLAYER_LEN]> {
        None
    }

    fn called_up(&self, _: &CareerState, _: usize) -> bool {
        false
    }

    fn extra_left(&mut self, _: &mut CareerState, team: u16, index: u16, _: &[u8]) {
        self.extras.push((team, index));
    }

    fn after_sale<F: TeamFiles>(
        &mut self,
        _: &mut CareerState,
        _: (&TeamReader<'_, F>, &CareerParams),
        player: (u16, u16),
    ) -> Result<(), TransferError> {
        self.sales.push(player);
        Ok(())
    }

    fn take_added(&mut self, _: &mut CareerState) -> bool {
        false
    }

    fn club_loaded(&mut self, _: &mut CareerState) {}

    fn job_change(&mut self, _: &mut CareerState) {}

    fn career_started(&mut self, _: &mut CareerState) {}

    fn season_ended(
        &mut self,
        _: &mut CareerState,
        _: ReturnContext<'_>,
        _: &mut Rng,
    ) -> Result<(), BTeamError> {
        Ok(())
    }
}

/// A world's period start crediting a fixed amount (wrapping); no weekly income, gate or fair
/// play here.
struct Credit(i32);

impl WorldMoney for Credit {
    fn charge_week(&mut self, _: &mut CareerState) {}

    fn start_period(&mut self, state: &mut CareerState) {
        state.scalars.new_balance = state.scalars.new_balance.wrapping_add(self.0);
    }

    fn gate_saturates(&self) -> bool {
        false
    }

    fn count_gate(&mut self, _: &mut CareerState, _: i32) {}
}

/// A world of the test's files, amending none.
struct Files(Vec<(u8, Vec<[u8; RECORD_LEN]>)>);

impl TeamFiles for Files {
    fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        self.0
            .iter()
            .find(|(file, _)| *file == number)
            .map(|(_, records)| records.clone())
    }

    fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
}

/// A team's record of the club's country (its players named, their positions, prices and
/// statuses drawn; its line-up its 16 in turn), its ordinal `ordinal`.
fn other(ordinal: impl Strategy<Value = u8>) -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (
        team(Just(COUNTRY)),
        ordinal,
        prop::collection::vec(
            (
                0..8u8,
                prop_oneof![8 => 0..STEPS, 1 => any::<u8>()],
                prop_oneof![6 => Just(0u8), 1 => any::<u8>()],
            ),
            PLAYERS,
        ),
        0..16u8,
    )
        .prop_map(|(mut record, ordinal, players, turn)| {
            record[1] = ordinal;
            for (slot, (position, price, cards)) in players.into_iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN;
                record[at + FACE_AT] = position << POSITION_SHIFT
                    | record[at + FACE_AT] & !(u8::MAX << POSITION_SHIFT);
                record[at + PRICE_AT] = price;
                record[at + CARDS_AT] = cards;
            }
            for (at, slot) in record[LINE_UP_AT..LINE_UP_AT + PLAYERS]
                .iter_mut()
                .enumerate()
            {
                *slot = (u8::try_from(at).expect("a place") + turn) % 16;
            }
            record
        })
}

/// The club's record: each player's position, face bits, form, price, shirt, name and statuses.
fn club() -> impl Strategy<Value = [u8; CAREER_RECORD_LEN]> {
    let player = (
        (0..8u8, any::<u8>()),
        any::<u8>(),
        prop_oneof![20 => 0..STEPS, 1 => any::<u8>()],
        prop_oneof![3 => 1..=40u8, 1 => any::<u8>()],
        name(),
        prop_oneof![6 => Just(0u8), 1 => Just(INJURED), 1 => any::<u8>()],
    );
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec(player, CAREER_LINE_UP),
    )
        .prop_map(|(bytes, players)| {
            let mut club: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("the club's bytes");
            club[..2].copy_from_slice(&CLUB.to_be_bytes());
            for (slot, ((position, face), form, price, shirt, name, cards)) in
                players.into_iter().enumerate()
            {
                let at = FIRST + slot * PLAYER_LEN;
                club[at + FACE_AT] =
                    position << POSITION_SHIFT | face & !(u8::MAX << POSITION_SHIFT);
                club[at + FORM_AT] = form;
                club[at + PRICE_AT] = price;
                club[at + SHIRT_AT] = shirt;
                club[at + CARDS_AT] = cards;
                club[at + NAME_AT..at + NAME_AT + NAME_LEN].fill(0);
                club[at + NAME_AT..at + NAME_AT + name.len()].copy_from_slice(&name);
            }
            club
        })
}

/// The primary slot: random bytes, a tournament's or another's type, its stage's teams and its
/// first round's legs mostly small.
fn primary() -> impl Strategy<Value = (i16, Vec<u8>)> {
    (
        prop::collection::vec(any::<u8>(), SLOT_LEN),
        prop_oneof![2 => Just(TOURNAMENT), 1 => Just(0i16)],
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

/// The club's scalars: its players, line-up, training match's players and shirts, form
/// modifiers, wages, transfer list, slots, money.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![8 => 16..=29u16, 1 => 30..=31u16, 1 => 0..16u16],
            Just((0..RECORDS).collect::<Vec<_>>()).prop_shuffle(),
            prop::collection::vec(any::<u8>(), CAREER_LINE_UP),
            prop::collection::vec(-5000..5000i32, CAREER_LINE_UP),
        ),
        (
            prop::collection::vec(
                prop_oneof![3 => 0..u16::from(RECORDS), 1 => any::<u16>()],
                LISTED,
            ),
            0..=u16::try_from(LISTED).expect("five"),
            prop_oneof![Just(u16::MAX), 0..u16::from(RECORDS)],
            (0..=2u16, 0..4u16, 0..8u16, 0..8u16, 0..8u16),
        ),
        (
            any::<i32>(),
            prop_oneof![Just(0u16), Just(1)],
            any::<(i32, i32, i32)>(),
        ),
    )
        .prop_map(
            |(
                (players, line_up, shirts, wages),
                (listed, count, selected, (offers, swaps, swap_limit, pool, pool_limit)),
                (balance, due, (old_balance, purchases, sales)),
            )| {
                let fielded = usize::from(players).min(CAREER_LINE_UP);
                let mut saved = line_up.clone();
                saved[fielded..].fill(0xAA);
                CareerScalars {
                    sel_team_number: CLUB,
                    career_num_players: players,
                    player_positions: line_up.clone(),
                    current_match_players: line_up,
                    training_match_saved_players: saved,
                    training_match_saved_shirt_nums: shirts,
                    player_form_modifiers: vec![0; CAREER_LINE_UP],
                    weekly_wage_by_player_index: wages,
                    wage_scaling_divisor: 1,
                    players_on_transfer_market_ids: Some(listed),
                    num_players_on_transfer_market: count,
                    sel_team_selected_player_position: selected,
                    training_match_saved_player_pos: u16::MAX,
                    removed_player_stat_accum: vec![0],
                    num_offers: offers,
                    offer_swap_slots_used: swaps,
                    offer_swap_slot_limit: swap_limit,
                    transfer_pool_slots_used: pool,
                    transfer_pool_slot_limit: pool_limit,
                    new_balance: balance,
                    finance_totals_need_reset_flag: due,
                    old_balance,
                    player_purchases: purchases,
                    player_sales: sales,
                    ..CareerScalars::default()
                }
            },
        )
}

/// An offer for one of the club's players or another's.
fn offer(team: u16) -> impl Strategy<Value = [u8; TRANSFER_OFFER_LEN]> {
    (
        prop::collection::vec(any::<u8>(), TRANSFER_OFFER_LEN),
        prop_oneof![Just(CLUB), Just(team), any::<u16>()],
        prop::collection::vec(prop_oneof![0..RECORDS, Just(0xFF)], 4),
    )
        .prop_map(|(bytes, team, players)| {
            let mut offer: [u8; TRANSFER_OFFER_LEN] = bytes.try_into().expect("a record");
            offer[..2].copy_from_slice(&team.to_le_bytes());
            offer[2..6].copy_from_slice(&players);
            offer
        })
}

/// Random params, as a world's `career_params.json`.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (prop_oneof![Just(0u16), Just(1)], 400..600u16).prop_map(|(mode, pool)| {
        format!("{{\"transfer_quota_mode\": {mode}, \"foreign_pool_capacity\": {pool}}}")
            .into_bytes()
    })
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_transfer")
}

/// A drawn call: its kind, the club's places drawn (the first, a second), the other team's
/// records drawn (the first, a second; each now and then none), the cash, the period's credit.
type DrawnCall = (
    u8,
    (usize, Option<usize>),
    (u8, Option<u8>, Option<u8>),
    (u16, i32),
);

/// A call: a player off the markets, made a trialist, bought, sold, a deal either way.
fn call() -> impl Strategy<Value = DrawnCall> {
    (
        prop_oneof![1 => Just(0u8), 1 => Just(1), 3 => Just(2), 3 => Just(3), 3 => Just(4), 3 => Just(5)],
        (
            0..CAREER_LINE_UP,
            prop::option::weighted(0.3, 0..CAREER_LINE_UP),
        ),
        (
            prop_oneof![10 => 0..16u8, 1 => 16..40u8],
            prop::option::weighted(0.3, 0..16u8),
            prop::option::weighted(0.3, 0..16u8),
        ),
        (prop_oneof![2 => 0..500u16, 1 => any::<u16>()], any::<i32>()),
    )
}

/// The oracle's ordinal of an optional player: none -1.
fn ordinal(player: Option<u8>) -> i16 {
    player.map_or(-1, i16::from)
}

/// Upstream's halt ours refuses for, if any: its own, the squad's, a team read's.
fn halt_of(error: TransferError) -> Option<u16> {
    match error {
        TransferError::Halt(code)
        | TransferError::Roster(RosterError::Halt(code))
        | TransferError::TeamFile(TeamFileError::Halt(code))
        | TransferError::Trialist(TrialistError::TeamFile(TeamFileError::Halt(code))) => Some(code),
        TransferError::Record(_)
        | TransferError::Insert { .. }
        | TransferError::TransferList(_)
        | TransferError::Market(_)
        | TransferError::TeamFile(_)
        | TransferError::Trialist(_)
        | TransferError::Roster(_)
        | TransferError::Pool(_)
        | TransferError::Wage(_)
        | TransferError::State(_) => None,
    }
}

/// Whether ours refuses for a reason upstream reads or writes past, divides by zero, draws for
/// ever or loads a file of its own for.
fn legitimate(error: TransferError, state: &CareerState) -> bool {
    let roster = |error: RosterError| match error {
        RosterError::Players(players) => usize::from(players) >= CAREER_LINE_UP,
        RosterError::Record(record) | RosterError::Trialist(TrialistError::Record(record)) => {
            record >= CAREER_LINE_UP
        }
        RosterError::Insert { place, players } => place > players,
        RosterError::Wage(wage) => wage_legitimate(wage, state),
        RosterError::Trialist(trialist) => trialist_legitimate(trialist, state),
        RosterError::Market(MarketError::Offers(offers)) => usize::from(offers) > TRANSFER_OFFERS,
        RosterError::TransferList(_) => true,
        RosterError::Halt(_)
        | RosterError::Entries(_)
        | RosterError::Starters(_)
        | RosterError::Market(_)
        | RosterError::State(_)
        | RosterError::Count(_) => false,
    };
    match error {
        TransferError::Record(record) => record >= PLAYERS,
        TransferError::Insert { place, players } => place > players,
        TransferError::TransferList(_) => true,
        TransferError::Market(MarketError::Offers(offers)) => usize::from(offers) > TRANSFER_OFFERS,
        TransferError::TeamFile(file) => file_legitimate(file),
        TransferError::Trialist(trialist) => trialist_legitimate(trialist, state),
        TransferError::Roster(error) => roster(error),
        TransferError::Wage(wage) => wage_legitimate(wage, state),
        TransferError::Pool(PoolError::Ordinal(ordinal)) => usize::from(ordinal) >= PLAYERS,
        TransferError::Pool(PoolError::Full(_)) => true,
        TransferError::Halt(_)
        | TransferError::Market(_)
        | TransferError::Pool(_)
        | TransferError::State(_) => false,
    }
}

/// Whether ours refuses a team read for a reason upstream loads a file of its own or reads past
/// for.
fn file_legitimate(error: TeamFileError) -> bool {
    match error {
        TeamFileError::NoFile(_) | TeamFileError::NotInFile(_) => true,
        TeamFileError::Place(place) => usize::from(place) >= CAREER_LINE_UP,
        TeamFileError::Record(record, _) => record >= PLAYERS,
        TeamFileError::Pool(PoolError::Ordinal(ordinal)) => usize::from(ordinal) >= PLAYERS,
        TeamFileError::Halt(_) | TeamFileError::Pool(_) | TeamFileError::Global(_) => false,
    }
}

/// Whether ours refuses a trialist for a reason upstream reads past, divides by zero or draws for
/// ever for.
fn trialist_legitimate(error: TrialistError, state: &CareerState) -> bool {
    match error {
        TrialistError::Record(record) => record >= PLAYERS,
        TrialistError::NoPlayers | TrialistError::NoName => true,
        TrialistError::NoCountryTeam => !state
            .teams
            .selected
            .iter()
            .any(|record| record[0] == COUNTRY),
        TrialistError::TeamFile(file) => file_legitimate(file),
        TrialistError::Pool(PoolError::Full(_)) => true,
        TrialistError::Team(_)
        | TrialistError::Name
        | TrialistError::State(_)
        | TrialistError::Pool(_) => false,
    }
}

/// Whether ours refuses a wage for a reason upstream reads past or reads its layout for.
fn wage_legitimate(error: WageError, state: &CareerState) -> bool {
    match error {
        WageError::ShownModifier(_) => state.club_players_in_current(),
        WageError::Price { price, .. } => price >= STEPS,
        WageError::Divisor => state.scalars.wage_scaling_divisor == 0,
        WageError::LineUp { record, .. } => usize::from(record) >= CAREER_LINE_UP,
        WageError::Player(record) => record >= CAREER_LINE_UP,
        WageError::Players(players) => usize::from(players) > CAREER_LINE_UP,
        WageError::Entries(_) | WageError::State(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn players_are_bought_and_sold_as_upstream_s(
        (club, scalars, (kind, primary)) in (club(), scalars(), primary()),
        (selected, tmd, filed) in (
            prop::collection::vec(other(2..8u8), 2..6),
            prop::collection::vec(other(8..12u8), 0..3),
            prop::collection::vec(other(FILE_ORDINALS), 1..4),
        ),
        (which, listed, shown) in (any::<prop::sample::Index>(), prop::collection::vec((any::<bool>(), 0..16u8), 0..4), prop::bool::weighted(0.15)),
        (offers, pool, room) in (
            prop::collection::vec(offer(0x0A02), TRANSFER_OFFERS),
            prop::collection::vec(prop::collection::vec(any::<u8>(), MARKET_PLAYER_LEN), 0..4),
            2..8usize,
        ),
        (call, text, season, rand2) in (call(), params(), prop::bool::weighted(0.1), any::<(u8, u8, u8)>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let numbering = WORLD.team_numbering().clone();
        let bases = (0..TEAM_FILES).map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file")))).collect();
        // The world's file of the club's country: the selected teams' and the market's, and
        // others the career does not hold.
        let mut file_records: Vec<[u8; RECORD_LEN]> = selected.iter().chain(&tmd).copied().collect();
        file_records.extend(filed.iter().copied());
        let world = vec![(COUNTRY, file_records)];
        oracle.set_world_team_files(world.clone(), bases);
        let teams: Vec<[u8; RECORD_LEN]> = selected.iter().chain(&tmd).chain(&filed).copied().collect();
        let other_record = teams[which.index(teams.len())];
        let other_team = u16::from_be_bytes([other_record[0], other_record[1]]);
        let mut scalars = scalars;
        scalars.primary_slot_type = kind;
        scalars.primary_competition_context = primary;
        scalars.num_selected_teams_inner = u16::try_from(selected.len()).expect("few");
        scalars.tmd_team_count = u16::try_from(tmd.len()).expect("few");
        // The menus' current team now and then one of the selected teams, its copy its record.
        let mut current = [0; CAREER_RECORD_LEN];
        if shown {
            current[..RECORD_LEN].copy_from_slice(&selected[0]);
            scalars.current_team_number = u16::from_be_bytes([selected[0][0], selected[0][1]]);
        }
        // The markets: some of the other club's players.
        let (mut home, mut abroad) = (vec![0; LIST_LEN], vec![0; LIST_LEN]);
        let (mut homes, mut aboards) = (0u16, 0u16);
        for (in_home, player) in &listed {
            let (list, count) = if *in_home { (&mut home, &mut homes) } else { (&mut abroad, &mut aboards) };
            let at = usize::from(*count) * ENTRY_LEN;
            list[at..at + 3].copy_from_slice(&[other_record[0], other_record[1], *player]);
            *count += 1;
        }
        scalars.home_market_players = home;
        scalars.num_home_market_players = homes;
        scalars.foreign_market_players = abroad;
        scalars.num_foreign_market_players = aboards;
        let mut foreign_pool: Vec<[u8; MARKET_PLAYER_LEN]> = pool.iter().map(|bytes| bytes.as_slice().try_into().expect("an entry")).collect();
        scalars.num_foreign_market_players_2 = u16::try_from(foreign_pool.len()).expect("few");
        foreign_pool.resize(foreign_pool.len() + room, [0; MARKET_PLAYER_LEN]);
        let markets = Markets { foreign_pool, transfer_offers: offers.try_into().expect("five offers"), ..Markets::default() };
        let drawn = CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals::default(),
            markets,
            teams: Teams { selected: selected.into(), tmd: tmd.into(), current: Box::new(current), file: None, ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        // The call, on the line-up's records and the other club's.
        let (kind, (place, second_place), (record, second, extra), (amount, credit)) = call;
        let players = usize::from(state.scalars.career_num_players).clamp(1, CAREER_LINE_UP);
        let own = |place: usize| state.scalars.current_match_players[place % players];
        let call = match kind {
            0 => TransferCall::RemoveFromTeam(other_team, u16::from(record)),
            1 => TransferCall::Convert(other_team, u16::from(record)),
            2 => TransferCall::Buy(other_team, u16::from(record)),
            3 => TransferCall::Sell(other_team, u16::from(own(place))),
            4 => TransferCall::AcceptSale(
                BidOrdinals { seller: other_team, primary: u16::from(own(place)), second: ordinal(second_place.map(own)), swap: ordinal(second), extra: ordinal(extra), amount },
                credit,
            ),
            _ => TransferCall::AcceptPurchase(
                BidOrdinals { seller: other_team, primary: u16::from(record), second: ordinal(second), swap: ordinal(second_place.map(own)), extra: ordinal(extra.and(second_place).map(|_| own(place))), amount },
                credit,
            ),
        };
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let mut ours = state.clone();
        let files = Files(world);
        let mut told = Told::default();
        let game = if season { Game::Season } else { Game::Career };
        let byte = |value: u16| u8::try_from(value).expect("a record");
        let option = |value: i16| u8::try_from(value).ok();
        let outcome: Result<Vec<u16>, TransferError> = {
            let roster = Roster { params: &params, numbering: &numbering, world: &mut told };
            let mut market = Market { roster, files: &files, game, auto_advance: false };
            match call {
                TransferCall::RemoveFromTeam(team, player) => remove_from_team(&mut ours, (team, byte(player))).map(|()| Vec::new()),
                TransferCall::Convert(team, record) => {
                    let reader = TeamReader { files: &files, numbering: &numbering, game, auto_advance: false };
                    convert_other_to_trialist(&mut ours, &reader, (team, usize::from(record)), &mut rng).map(|()| Vec::new()).map_err(TransferError::Trialist)
                }
                TransferCall::Buy(team, record) => buy_player(&mut ours, &mut market, (team, byte(record)), &mut rng).map(|_| Vec::new()),
                TransferCall::Sell(team, record) => sell_player(&mut ours, &mut market, (team, byte(record)), &mut rng).map(|()| Vec::new()),
                TransferCall::AcceptSale(deal, credit) | TransferCall::AcceptPurchase(deal, credit) => {
                    let BidOrdinals { seller, primary, second, swap, extra, amount } = deal;
                    let deal = Deal { team: seller, primary: byte(primary), second: option(second), swap: option(swap), extra: option(extra), amount };
                    let mut money = Credit(credit);
                    if matches!(call, TransferCall::AcceptSale(..)) {
                        accept_sale(&mut ours, (&mut market, &mut money), &deal, &mut rng)
                            .map(|word| word.map(|message| message.code()).into_iter().collect())
                    } else {
                        accept_purchase(&mut ours, (&mut market, &mut money), &deal, &mut rng).map(|()| Vec::new())
                    }
                }
            }
        };
        let shown_messages = match outcome {
            Ok(shown) => shown,
            Err(error) if halt_of(error).is_some() => {
                prop_assert_eq!(oracle.career_transfer(call, season).map(|_| ()), Err(halt_of(error).expect("a halt")), "the halt");
                return Ok(());
            }
            Err(error) => {
                prop_assert!(legitimate(error, &state), "refused: {}", error);
                return Ok(());
            }
        };
        let theirs = oracle.career_transfer(call, season);
        let Told { leaving, extras, sales } = told;
        prop_assert_eq!(theirs, Ok(TransferOutcome { shown: shown_messages, extras, sales, leaving }), "the world's calls");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        prop_assert_eq!(oracle.rand2_state(), RandState { seed, xor_index, xor_key }, "the second generator");
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
