//! `openswos_core::career::squads::WorldSquads`'s B team's call-ups (`call_up`, `return_match`,
//! `return_all`) against upstream's src/bteam.c `BTeam_Add`, `BTeam_ReturnMatch` and
//! `BTeam_ReturnAll`: a random career (the club's 32 records of random positions, names, shirts,
//! forms and prices; its players mostly 16 to 29; its line-up an order of its records; its
//! transfer list and offers; the primary slot's bench), the world's `bteams.json` (the club's B
//! team or not, its country's over-age cap, age, keepers' exception and windows, now and then
//! past the rules or the teams the game reads), the B team of the club's country (selected, the
//! transfer market's, the menus' current team, or only in the world's file) with its players past
//! its 16 (some gone) and their years of birth (some unknown), the call-ups listed (some named as
//! the club's players, some as the B team's), the calendar's week, the season, a club's or a
//! national team's career, a career's or a season's game; a call-up of a kind and a place, or the
//! call-ups back (the match's, all), random params, the second generator random: the code, the
//! call-ups, the departed list, each halt, the career and the generator after alike. Cases ours
//! refuses (records or places past theirs, a trialist of no players or of no team of the country,
//! a wage of a price past the steps: upstream reads or writes past them or draws for ever) are
//! left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::{Importer, TeamFileNumber};
use openswos_core::career::calendar::KEY_CACHE_SAVED;
use openswos_core::career::market::MarketError;
use openswos_core::career::match_stats::Game;
use openswos_core::career::params::CareerParams;
use openswos_core::career::pool::PoolError;
use openswos_core::career::roster::RosterError;
use openswos_core::career::squads::{
    BTeamCall, BTeamCalls, BTeamError, BTeamWorld, CallUpKind, CallUpRefused, Departed,
    DepartedPlayer, ExtrasCache, Replacements, SquadsState, TeamExtras, UsedSquad, WorldSquads,
};
use openswos_core::career::state::{
    CareerState, Contests, MARKET_PLAYER_LEN, Markets, SeasonTotals, TRANSFER_OFFER_LEN,
    TRANSFER_OFFERS, Teams,
};
use openswos_core::career::team_file::{TeamFileError, TeamFiles, TeamReader};
use openswos_core::career::transfer::TransferError;
use openswos_core::career::trialist::TrialistError;
use openswos_core::career::wages::WageError;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::SLOT_LEN;
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, PLAYER_LEN, PLAYERS, RECORD_LEN};
use openswos_core::world::TEAM_FILES;
use openswos_oracle::Oracle;
use openswos_oracle::b_team::{BTeamSetup, CallRaw, CalledUp};
use openswos_oracle::rng::RandState;
use openswos_oracle::squad_extras::DepartedRaw;
use openswos_rng::{Generator, Rng};
use openswos_world_package_resource::BTeamsDocument;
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

/// The club's number, its B team's.
const CLUB: u16 = 0x0A01;

/// See [`CLUB`].
const B_TEAM: u16 = 0x0A02;

/// The club's records.
const RECORDS: u8 = 32;

/// The transfer list's entries the test fills.
const LISTED: usize = 5;

/// The career contest's and the foreign market's bytes.
const LIST_LEN: usize = 100;

/// A tournament's type.
const TOURNAMENT: i16 = 2;

/// The game's first season's byte (`_seasonPlaying`), the world's first year.
const FIRST_SEASON: u8 = 96;

/// See [`FIRST_SEASON`].
const FIRST_YEAR: u16 = 2026;

/// The B team's players past its 16 at most (`SQX_MAX`).
const EXTRAS_MAX: usize = 14;

/// The call-ups held at most (`BTEAM_MAX`).
const CALLS_MAX: usize = 10;

/// The season's call-ups of a window at most (`BTEAM_MAX_WINDOW`).
const WINDOW_FULL: usize = 3;

/// The ordinals of the world file's teams of the club's country: past those the career holds.
const FILE_ORDINALS: std::ops::Range<u8> = 0x20..0x24;

/// The rows past which the game reads no B team (`MAX_TEAMS`).
const TEAMS_READ: usize = 64;

/// The world's team files and the B team's players past its 16 and years.
struct Files {
    /// The world's team files.
    world: Vec<(u8, Vec<[u8; RECORD_LEN]>)>,
    /// The B team's players past its 16.
    extras: Vec<[u8; PLAYER_LEN]>,
    /// Its players' years of birth.
    born: Vec<u16>,
}

impl TeamFiles for Files {
    fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        self.world
            .iter()
            .find(|(file, _)| *file == number)
            .map(|(_, records)| records.clone())
    }

    fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
}

impl TeamExtras for Files {
    fn extras(&self, number: u8, ordinal: u8) -> Vec<[u8; PLAYER_LEN]> {
        if u16::from_be_bytes([number, ordinal]) == B_TEAM {
            self.extras.clone()
        } else {
            Vec::new()
        }
    }

    fn born(&self, number: u8, ordinal: u8) -> Vec<u16> {
        if u16::from_be_bytes([number, ordinal]) == B_TEAM {
            self.born.clone()
        } else {
            Vec::new()
        }
    }
}

/// A player: his position, face bits, form, price, shirt, name, cards.
fn player() -> impl Strategy<Value = [u8; PLAYER_LEN]> {
    (
        prop::collection::vec(any::<u8>(), PLAYER_LEN),
        (0..8u8, any::<u8>()),
        prop_oneof![20 => 0..STEPS, 1 => any::<u8>()],
        prop_oneof![6 => name(), 1 => Just(Vec::new())],
        prop_oneof![6 => Just(0u8), 1 => any::<u8>()],
    )
        .prop_map(|(bytes, (position, face), price, name, cards)| {
            let mut player: [u8; PLAYER_LEN] = bytes.try_into().expect("a record");
            player[FACE_AT] = position << POSITION_SHIFT | face & !(u8::MAX << POSITION_SHIFT);
            player[PRICE_AT] = price;
            player[CARDS_AT] = cards;
            player[NAME_AT..NAME_AT + NAME_LEN].fill(0);
            player[NAME_AT..NAME_AT + name.len()].copy_from_slice(&name);
            player
        })
        .boxed()
}

/// A team's record of the club's country, its ordinal `ordinal`, its players drawn.
fn other(ordinal: impl Strategy<Value = u8>) -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (
        team(Just(COUNTRY)),
        ordinal,
        prop::collection::vec(player(), PLAYERS),
        0..16u8,
    )
        .prop_map(|(mut record, ordinal, players, turn)| {
            record[1] = ordinal;
            for (slot, player) in players.into_iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN;
                record[at..at + PLAYER_LEN].copy_from_slice(&player);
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
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec(
            (
                player(),
                any::<u8>(),
                prop_oneof![3 => 1..=40u8, 1 => any::<u8>()],
            ),
            CAREER_LINE_UP,
        ),
    )
        .prop_map(|(bytes, players)| {
            let mut club: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("the club's bytes");
            club[..2].copy_from_slice(&CLUB.to_be_bytes());
            for (slot, (player, form, shirt)) in players.into_iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN;
                club[at..at + PLAYER_LEN].copy_from_slice(&player);
                club[at + FORM_AT] = form;
                club[at + SHIRT_AT] = shirt;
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

/// The club's scalars: its players, line-up, training match's players and shirts, wages,
/// transfer list, offers' and pool's slots.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![8 => 16..=29u16, 1 => Just(30u16), 1 => 1..16u16],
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
            (0..=2u16, 0..8u16, 0..8u16),
        ),
    )
        .prop_map(
            |(
                (players, line_up, shirts, wages),
                (listed, count, selected, (offers, pool, pool_limit)),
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
                    transfer_pool_slots_used: pool,
                    transfer_pool_slot_limit: pool_limit,
                    ..CareerScalars::default()
                }
            },
        )
}

/// An offer for one of the club's players or the B team's.
fn offer() -> impl Strategy<Value = [u8; TRANSFER_OFFER_LEN]> {
    (
        prop::collection::vec(any::<u8>(), TRANSFER_OFFER_LEN),
        prop_oneof![Just(CLUB), Just(B_TEAM), any::<u16>()],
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

/// The folder the oracle's data files are put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_b_team")
}

/// A country's rules as `bteams.json` writes them: each key now and then absent; windows of the
/// calendar's weeks (now and then long ones), now and then past the four read.
fn rules() -> impl Strategy<Value = String> {
    (
        prop::option::weighted(0.8, 0..4u8),
        prop::option::weighted(0.7, 20..25u8),
        prop::option::weighted(0.7, any::<bool>()),
        prop::option::weighted(
            0.9,
            prop_oneof![
                6 => prop::collection::vec((0..120u8, 0..120u8), 0..3),
                3 => prop::collection::vec((0..40u8, 60..120u8), 1..3),
                1 => prop::collection::vec((0..120u8, 0..120u8), 4..7),
            ],
        ),
    )
        .prop_map(|(cap, age, keeper, windows)| {
            let mut keys = Vec::new();
            if let Some(cap) = cap {
                keys.push(format!("\"over_age_cap\": {cap}"));
            }
            if let Some(age) = age {
                keys.push(format!("\"u23\": {age}"));
            }
            if let Some(keeper) = keeper {
                keys.push(format!("\"gk_any_age\": {keeper}"));
            }
            if let Some(windows) = windows {
                let windows: Vec<String> = windows
                    .iter()
                    .map(|(first, last)| format!("[{first}, {}]", first.max(last)))
                    .collect();
                keys.push(format!("\"windows\": [{}]", windows.join(", ")));
            }
            format!("{{{}}}", keys.join(", "))
        })
}

/// A B team's row: the B team, its parent, its rules' index.
fn row(b: u16, parent: u16, rules: u8) -> String {
    format!("{{\"b\": {b}, \"parent\": {parent}, \"rules\": {rules}}}")
}

/// The world's `bteams.json`: none now and then; its rules (now and then past the 16 read), the
/// club's row (its rules' index now and then past them; now and then after the 64 rows read, or
/// none) among others.
fn b_teams() -> impl Strategy<Value = Option<Vec<u8>>> {
    prop::option::weighted(
        0.95,
        (
            prop_oneof![8 => prop::collection::vec(rules(), 1..3), 1 => prop::collection::vec(rules(), 15..19)],
            prop_oneof![
                10 => prop::collection::vec((any::<u16>(), 0x0A03..0x0A10u16, 0..3u8), 0..4),
                1 => prop::collection::vec((any::<u16>(), 0x0A03..0x0A10u16, 0..3u8), TEAMS_READ..TEAMS_READ + 2),
            ],
            prop::option::weighted(0.92, (prop_oneof![6 => Just(0u8), 3 => 0..2u8, 1 => 0..20u8], any::<prop::sample::Index>())),
            prop::option::weighted(0.1, (0..3u8, 0x0A03..0x0A10u16)),
        )
            .prop_map(|(rules, others, own, earlier)| {
                let mut rows: Vec<String> = others.iter().map(|&(b, parent, rules)| row(b, parent, rules)).collect();
                if let Some((rules, at)) = own {
                    rows.insert(at.index(rows.len() + 1), row(B_TEAM, CLUB, rules));
                }
                // Now and then another B team of the club's first.
                if let Some((rules, b)) = earlier {
                    rows.insert(0, row(b, CLUB, rules));
                }
                format!("{{\"rules\": [{}], \"teams\": [{}]}}", rules.join(", "), rows.join(", ")).into_bytes()
            }),
    )
}

/// The B team's players past its 16 and their years (its 16's first), each now and then
/// unknown.
fn extras() -> impl Strategy<Value = (Vec<[u8; PLAYER_LEN]>, Vec<u16>)> {
    (
        prop_oneof![4 => prop::collection::vec(player(), 0..6), 1 => prop::collection::vec(player(), EXTRAS_MAX..=EXTRAS_MAX + 2)],
        prop::collection::vec(prop_oneof![1 => Just(0u16), 4 => 1995..2010u16], PLAYERS + EXTRAS_MAX + 2),
        0..=PLAYERS + EXTRAS_MAX + 2,
    )
        .prop_map(|(extras, mut born, known)| {
            born.truncate(known);
            (extras, born)
        })
}

/// A call-up drawn: its kind's bits, its B team's place, whose name (the club's record of a
/// line-up's place, the B team's player of a place, any), its team the B team's or another's.
type DrawnCall = (u8, u8, (u8, usize), bool);

/// The call-ups listed: their kinds (the match's, the season's of a window, over age, any
/// byte now and then), places and names; now and then a window full, the list full.
fn calls() -> impl Strategy<Value = Vec<DrawnCall>> {
    let call = (
        prop_oneof![
            3 => Just(1u8),
            1 => Just(0x09),
            3 => (1..5u8).prop_map(|window| window << 4 | 2),
            1 => (1..5u8).prop_map(|window| window << 4 | 0x0A),
            1 => any::<u8>(),
        ],
        prop_oneof![4 => 0..16u8, 2 => 16..30u8, 1 => any::<u8>()],
        (0..3u8, 0..CAREER_LINE_UP),
        prop::bool::weighted(0.9),
    );
    // Now and then three for the season in the first window (the long windows'), before others.
    let window = (
        prop::collection::vec(
            (
                Just(1u8 << 4 | 2),
                0..16u8,
                (0..3u8, 0..CAREER_LINE_UP),
                Just(true),
            ),
            WINDOW_FULL,
        ),
        prop::collection::vec(call.clone(), 0..3),
    )
        .prop_map(|(mut full, others)| {
            full.extend(others);
            full
        });
    prop_oneof![
        4 => prop::collection::vec(call.clone(), 0..5),
        1 => window,
        1 => prop::collection::vec(call, CALLS_MAX - 1..=CALLS_MAX),
    ]
}

/// The call: a call-up of a kind (1 the next match, 2 the season) and a place, else the
/// call-ups back (all, or the match's).
#[derive(Debug, Clone, Copy)]
enum Call {
    /// `BTeam_Add`.
    Up(CallUpKind, u16),
    /// `BTeam_ReturnAll` (`true`), `BTeam_ReturnMatch`.
    Back(bool),
}

/// See [`Call`].
fn call() -> impl Strategy<Value = Call> {
    prop_oneof![
        6 => (
            prop_oneof![Just(CallUpKind::NextMatch), Just(CallUpKind::Season)],
            prop_oneof![8 => 0..16u16, 4 => 16..30u16, 1 => 30..40u16],
        )
            .prop_map(|(kind, index)| Call::Up(kind, index)),
        2 => any::<bool>().prop_map(Call::Back),
    ]
}

/// Upstream's code of a refusal (`BTEAM_*`).
fn code_of(refused: CallUpRefused) -> i32 {
    match refused {
        CallUpRefused::MatchFull => 1,
        CallUpRefused::OverAge => 2,
        CallUpRefused::WindowClosed => 3,
        CallUpRefused::SquadFull => 4,
        CallUpRefused::WindowFull => 5,
        CallUpRefused::Already => 6,
        CallUpRefused::NoBTeam => 7,
        CallUpRefused::NoPlayer => 8,
        CallUpRefused::ListFull => 9,
    }
}

/// Upstream's halt ours refuses for, if any.
fn halt_of(error: BTeamError) -> Option<u16> {
    match error {
        BTeamError::Transfer(TransferError::Halt(code))
        | BTeamError::Transfer(TransferError::Roster(RosterError::Halt(code)))
        | BTeamError::Roster(RosterError::Halt(code))
        | BTeamError::TeamFile(TeamFileError::Halt(code))
        | BTeamError::Trialist(TrialistError::TeamFile(TeamFileError::Halt(code))) => Some(code),
        BTeamError::Key(_)
        | BTeamError::Record(_)
        | BTeamError::TeamFile(_)
        | BTeamError::Roster(_)
        | BTeamError::Transfer(_)
        | BTeamError::Trialist(_)
        | BTeamError::Wage(_)
        | BTeamError::Pool(_)
        | BTeamError::State(_) => None,
    }
}

/// Whether ours refuses for a reason upstream reads or writes past or draws for ever for.
fn legitimate(error: BTeamError, state: &CareerState) -> bool {
    match error {
        BTeamError::Key(at) => at >= KEY_CACHE_SAVED,
        BTeamError::Record(record) => record >= CAREER_LINE_UP,
        BTeamError::TeamFile(file) => file_legitimate(file),
        BTeamError::Roster(roster) => roster_legitimate(roster, state),
        BTeamError::Transfer(transfer) => transfer_legitimate(transfer, state),
        BTeamError::Trialist(trialist) => trialist_legitimate(trialist, state),
        BTeamError::Wage(wage) => wage_legitimate(wage, state),
        BTeamError::Pool(pool) => pool_legitimate(pool),
        BTeamError::State(_) => false,
    }
}

/// Whether ours refuses the club's squad for a reason upstream reads or writes past for.
fn roster_legitimate(error: RosterError, state: &CareerState) -> bool {
    match error {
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
    }
}

/// Whether ours refuses the markets for a reason upstream reads or writes past for.
fn transfer_legitimate(error: TransferError, state: &CareerState) -> bool {
    match error {
        TransferError::Record(record) => record >= PLAYERS,
        TransferError::Insert { place, players } => place > players,
        TransferError::TransferList(_) => true,
        TransferError::Market(MarketError::Offers(offers)) => usize::from(offers) > TRANSFER_OFFERS,
        TransferError::TeamFile(file) => file_legitimate(file),
        TransferError::Trialist(trialist) => trialist_legitimate(trialist, state),
        TransferError::Roster(error) => roster_legitimate(error, state),
        TransferError::Wage(wage) => wage_legitimate(wage, state),
        TransferError::Pool(pool) => pool_legitimate(pool),
        TransferError::Halt(_) | TransferError::Market(_) | TransferError::State(_) => false,
    }
}

/// Whether ours refuses the career pool for a reason upstream writes past for.
fn pool_legitimate(error: PoolError) -> bool {
    match error {
        PoolError::Ordinal(ordinal) => usize::from(ordinal) >= PLAYERS,
        PoolError::Full(_) => true,
        PoolError::Pending { pending, count } => pending > count,
        PoolError::Count(_) | PoolError::Selected(_) | PoolError::Tmd(_) => false,
    }
}

/// Whether ours refuses a team read for a reason upstream loads a file of its own or reads past
/// for.
fn file_legitimate(error: TeamFileError) -> bool {
    match error {
        TeamFileError::NoFile(_) | TeamFileError::NotInFile(_) => true,
        TeamFileError::Place(place) => usize::from(place) >= CAREER_LINE_UP,
        TeamFileError::Record(record, _) => record >= PLAYERS,
        TeamFileError::Pool(pool) => pool_legitimate(pool),
        TeamFileError::Halt(_) | TeamFileError::Global(_) => false,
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
        TrialistError::Pool(pool) => pool_legitimate(pool),
        TrialistError::Team(_) | TrialistError::Name | TrialistError::State(_) => false,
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

/// The name field of a player's record.
fn name_field(player: &[u8]) -> [u8; NAME_LEN] {
    player[NAME_AT..NAME_AT + NAME_LEN]
        .try_into()
        .expect("a name")
}

/// Our call-ups as upstream's.
fn calls_of(state: &CareerState) -> Vec<CallRaw> {
    state
        .world
        .squads
        .b_team
        .called()
        .iter()
        .map(|call| CallRaw {
            kind: call.kind,
            index: call.index,
            team: call.team,
            name: call.name,
        })
        .collect()
}

/// Our departed list as upstream's.
fn departed_of(state: &CareerState) -> DepartedRaw {
    let departed = &state.world.squads.departed;
    DepartedRaw {
        ring: departed.ring(),
        left: departed
            .left()
            .iter()
            .map(|left| (left.team, left.index, left.name))
            .collect(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_b_team_s_players_are_called_up_and_back_as_upstream_s(
        (club, scalars, (kind, primary)) in (club(), scalars(), primary()),
        (b_record, held, (selected, filed)) in (
            other(Just(2u8)),
            0..4u8,
            (prop::collection::vec(other(3..8u8), 1..3), prop::collection::vec(other(FILE_ORDINALS), 0..2)),
        ),
        ((extras, born), json, drawn_calls) in (extras(), b_teams(), calls()),
        (gone, used, (week, count, offset)) in (
            prop::collection::vec(0..u8::try_from(EXTRAS_MAX).expect("a few"), 0..3),
            prop::option::weighted(0.2, any::<u16>()),
            (0..120u8, prop_oneof![1 => Just(0u16), 6 => 1..4u16], prop_oneof![6 => Just(0u16), 1 => 0..1000u16]),
        ),
        (season_byte, national, season) in (
            prop_oneof![3 => Just(FIRST_SEASON), 1 => any::<u8>()],
            prop::bool::weighted(0.08),
            prop::bool::weighted(0.08),
        ),
        (offers, pool, room) in (
            prop::collection::vec(offer(), TRANSFER_OFFERS),
            prop::collection::vec(prop::collection::vec(any::<u8>(), MARKET_PLAYER_LEN), 0..4),
            2..8usize,
        ),
        (call, text, rand2) in (call(), params(), any::<(u8, u8, u8)>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let numbering = WORLD.team_numbering().clone();
        let bases = (0..TEAM_FILES).map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file")))).collect();
        // The B team selected (0), the transfer market's (1), the menus' current team and
        // selected (2), or only in the world's file (3).
        let (mut selected, mut tmd) = (selected, Vec::new());
        let mut current = [0; CAREER_RECORD_LEN];
        let mut current_team = 0;
        match held {
            0 => selected.push(b_record),
            1 => tmd.push(b_record),
            2 => {
                selected.insert(0, b_record);
                current[..RECORD_LEN].copy_from_slice(&b_record);
                current_team = B_TEAM;
            }
            _ => {}
        }
        let mut file_records: Vec<[u8; RECORD_LEN]> = selected.iter().chain(&tmd).copied().collect();
        file_records.extend(filed.iter().copied());
        if held == 3 {
            file_records.push(b_record);
        }
        let world = vec![(COUNTRY, file_records)];
        oracle.set_world_team_files(world.clone(), bases);
        let mut scalars = scalars;
        scalars.primary_slot_type = kind;
        scalars.primary_competition_context = primary;
        scalars.num_selected_teams_inner = u16::try_from(selected.len()).expect("few");
        scalars.tmd_team_count = u16::try_from(tmd.len()).expect("few");
        scalars.current_team_number = current_team;
        scalars.is_national_selector = u16::from(national);
        scalars.season_playing = season_byte;
        let mut cache = vec![0; KEY_CACHE_SAVED];
        cache[usize::from(offset) + 1] = week;
        scalars.team_selection_key_cache = cache;
        scalars.team_selection_key_cache_count = count;
        scalars.team_selection_key_cache_offset = offset;
        scalars.home_market_players = vec![0; LIST_LEN];
        scalars.foreign_market_players = vec![0; LIST_LEN];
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
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        // The call-ups listed: named as the club's players of the line-up, as the B team's, or
        // anyhow.
        let players = usize::from(state.scalars.career_num_players).clamp(1, CAREER_LINE_UP);
        let listed: Vec<CallRaw> = drawn_calls.iter().map(|&(kind, index, (whose, place), ours)| {
            let name = match whose {
                0 => {
                    let record = usize::from(state.scalars.current_match_players[place % players]) % CAREER_LINE_UP;
                    name_field(&club[FIRST + record * PLAYER_LEN..])
                }
                1 => name_field(&b_record[FIRST + (place % PLAYERS) * PLAYER_LEN..]),
                _ => name_field(&extras.get(place % EXTRAS_MAX).copied().unwrap_or([0; PLAYER_LEN])),
            };
            CallRaw { kind, index, team: if ours { B_TEAM } else { CLUB }, name }
        }).collect();
        // Some of the B team's players past its 16 gone (bought), or used (replacements).
        let departed = DepartedRaw {
            ring: 0,
            left: gone.iter().filter_map(|&at| extras.get(usize::from(at)).map(|player| (B_TEAM, 16 + at, name_field(player)))).collect(),
        };
        let used: Vec<(u16, u16)> = used.map(|mask| (B_TEAM, mask)).into_iter().collect();
        let setup = BTeamSetup {
            extras: vec![(B_TEAM, extras.clone())],
            born: vec![(B_TEAM, born.clone())],
            b_teams: json.clone(),
            first_year: FIRST_YEAR,
            calls: listed.clone(),
            departed: departed.clone(),
            used: used.clone(),
        };
        // Ours.
        let mut ours = state.clone();
        ours.world.squads = SquadsState {
            departed: Departed::new(departed.ring, departed.left.iter().map(|&(team, index, name)| DepartedPlayer { team, index, name }).collect()),
            replacements: Replacements::new(false, used.iter().map(|&(team, mask)| UsedSquad { team, mask }).collect()),
            b_team: BTeamCalls::new(listed.iter().map(|call| BTeamCall { kind: call.kind, index: call.index, team: call.team, name: call.name }).collect()),
        };
        let files = Files { world, extras, born };
        let game = if season && matches!(call, Call::Up(..)) { Game::Season } else { Game::Career };
        let reader = TeamReader { files: &files, numbering: &numbering, game, auto_advance: false };
        let b_teams = json.as_ref().map(|bytes| BTeamsDocument::read(bytes).expect("the B teams").content);
        let b_world = BTeamWorld { b_teams: b_teams.as_ref(), first_year: FIRST_YEAR };
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let mut extras_cache = ExtrasCache::default();
        let mut squads = WorldSquads::new(&files, &mut extras_cache);
        let outcome: Result<i32, BTeamError> = match call {
            Call::Up(kind, index) => squads
                .call_up(&mut ours, (&reader, &params, &b_world), (kind, index), &mut rng)
                .map(|called| called.map_or_else(code_of, |_| 0)),
            Call::Back(all) => if all {
                squads.return_all(&mut ours, (&params, &numbering), &mut rng)
            } else {
                squads.return_match(&mut ours, (&params, &numbering), &mut rng)
            }.map(|()| 0),
        };
        // Upstream's, unless it reads or writes past what it holds (a B team in no team file
        // walks past the file's).
        let mut theirs = || match call {
            Call::Up(kind, index) => {
                let kind = match kind { CallUpKind::NextMatch => 1, CallUpKind::Season => 2 };
                oracle.call_up(&setup, &folder(), (kind, index), game == Game::Season)
            }
            Call::Back(all) => oracle.return_call_ups(&setup, &folder(), all),
        };
        let (code, theirs) = match outcome {
            Ok(code) => (code, theirs()),
            Err(error) => {
                if let Some(halt) = halt_of(error) {
                    prop_assert_eq!(theirs().map(|_| ()), Err(halt), "the halt");
                } else {
                    prop_assert!(legitimate(error, &state), "refused: {}", error);
                }
                return Ok(());
            }
        };
        prop_assert_eq!(theirs, Ok(CalledUp { code, calls: calls_of(&ours), departed: departed_of(&ours) }));
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        prop_assert_eq!(oracle.rand2_state(), RandState { seed, xor_index, xor_key }, "the second generator");
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        ours.world = Default::default();
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
