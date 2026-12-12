//! `openswos_core::career::squads::WorldSquads`' replacement of a computer club's player sold
//! (`WorldSquad::after_sale`) against upstream's src/cpu_repl.c `CpuRepl_AfterSale` in World
//! 2026-27 (M8 #6d2): a random career (the selling club selected, in the transfer market's
//! teams, the menus' current team, or only in a world file of its country; the career pool with
//! room, now and then full, now and then claiming the hole; the career contest holding some of
//! the club's players), the club's players past its 16 random (now and then named as one of its
//! 16, any position, price, goals and cards; now and then more than 14 or 16), some of them gone
//! (by place or by name), some used, the replacements' clubs now and then full; FROM SQUAD now
//! and then off, a season's game now and then, a national team's career now and then, a place
//! now and then past the 16: the career, the replacements and the departed list after alike.
//! Cases ours refuses (none drawn: the world holds the club's file) would be left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::{Importer, TeamFileNumber};
use openswos_core::career::match_stats::Game;
use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::WorldSquad;
use openswos_core::career::squads::{
    BTeamCalls, Departed, DepartedPlayer, ExtrasCache, Replacements, SquadsState, TeamExtras,
    UsedSquad, WorldSquads,
};
use openswos_core::career::state::{
    CareerState, Contests, MARKET_PLAYER_LEN, Markets, SeasonTotals, Teams,
};
use openswos_core::career::team_file::{TeamFileError, TeamFiles, TeamReader};
use openswos_core::career::transfer::TransferError;
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::sim::{CAREER_RECORD_LEN, PLAYER_LEN, PLAYERS, RECORD_LEN};
use openswos_core::world::TEAM_FILES;
use openswos_oracle::Oracle;
use openswos_oracle::squad_extras::{DepartedRaw, Replaced, SquadSetup};
use openswos_team_resource::PLAYER_NAME_LEN;
use proptest::prelude::*;
use squad_names::{COUNTRY, FIRST, NAME_AT, PRICE_AT, WORLD, name, team};
use std::path::PathBuf;

/// The club's number.
const CLUB: u16 = 0x0A01;

/// The club selling, its ordinal.
const SELLER: u8 = 0x02;

/// A player record's position and face, cards.
const FACE_AT: usize = 26;

/// See [`FACE_AT`].
const CARDS_AT: usize = 27;

/// The position bits' shift.
const POSITION_SHIFT: u8 = 5;

/// The career contest's bytes, an entry's.
const LIST_LEN: usize = 100;

/// See [`LIST_LEN`].
const ENTRY_LEN: usize = 4;

/// The clubs of the replacements at most, the departed list's entries.
const CLUBS_MAX: usize = 64;

/// See [`CLUBS_MAX`].
const DEPARTED_MAX: usize = 256;

/// The career pool's capacity the params give at least (the original's).
const POOL_CAPACITY: u16 = 432;

/// The index of a club's 17th player.
const FIRST_EXTRA: u8 = 16;

/// A world of the test's file and the seller's players past its 16, amending none.
struct Files {
    /// The world's file of the club's country.
    world: Vec<(u8, Vec<[u8; RECORD_LEN]>)>,
    /// The seller's players past its 16.
    extras: Vec<[u8; PLAYER_LEN]>,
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
        if [number, ordinal] == seller().to_be_bytes() {
            self.extras.clone()
        } else {
            Vec::new()
        }
    }

    fn born(&self, _: u8, _: u8) -> Vec<u16> {
        Vec::new()
    }
}

/// The seller's number.
fn seller() -> u16 {
    u16::from_be_bytes([COUNTRY, SELLER])
}

/// A team of the club's country of ordinal `ordinal`: its players' positions, prices and cards
/// drawn.
fn other(ordinal: u8) -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (
        team(Just(COUNTRY)),
        prop::collection::vec((0..8u8, any::<u8>(), any::<u8>()), PLAYERS),
    )
        .prop_map(move |(mut record, players)| {
            record[1] = ordinal;
            for (slot, (position, price, cards)) in players.into_iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN;
                record[at + FACE_AT] = position << POSITION_SHIFT
                    | record[at + FACE_AT] & !(u8::MAX << POSITION_SHIFT);
                record[at + PRICE_AT] = price;
                record[at + CARDS_AT] = cards;
            }
            record
        })
}

/// The seller's players past its 16: random records, named now and then as one of its 16
/// (`Some(slot)`), now and then not at all; any position and price, prices now and then alike.
fn extras() -> impl Strategy<Value = Vec<([u8; PLAYER_LEN], Option<u8>)>> {
    let player = (
        prop::collection::vec(any::<u8>(), PLAYER_LEN),
        prop_oneof![6 => name(), 1 => Just(Vec::new())],
        prop_oneof![3 => 0..8u8, 1 => Just(7u8)],
        prop_oneof![2 => 0..4u8, 2 => any::<u8>()],
        prop::option::weighted(0.15, 0..16u8),
    )
        .prop_map(|(bytes, name, position, price, named)| {
            let mut player: [u8; PLAYER_LEN] = bytes.try_into().expect("a record");
            player[NAME_AT..NAME_AT + PLAYER_NAME_LEN].fill(0);
            player[NAME_AT..NAME_AT + name.len()].copy_from_slice(&name);
            player[FACE_AT] =
                position << POSITION_SHIFT | player[FACE_AT] & !(u8::MAX << POSITION_SHIFT);
            player[PRICE_AT] = price;
            (player, named)
        })
        .boxed();
    prop_oneof![
        6 => prop::collection::vec(player.clone(), 0..10),
        1 => prop::collection::vec(player, 14..=18),
    ]
}

/// A departed entry drawn: the seller's (`(place past 16, by name only)`), else another's team,
/// index and name.
type DepartedEntry = (Option<(u8, bool)>, u16, u8, Vec<u8>);

/// The departed list: a few of the seller's and others', or nearly full.
fn departed() -> impl Strategy<Value = (u16, Vec<DepartedEntry>)> {
    let entry = (
        prop::option::weighted(0.6, (0..18u8, prop::bool::weighted(0.2))),
        any::<u16>(),
        FIRST_EXTRA..30,
        name(),
    )
        .boxed();
    (
        0_u16..256,
        prop_oneof![
            4 => prop::collection::vec(entry.clone(), 0..5),
            1 => prop::collection::vec(entry, DEPARTED_MAX - 4..=DEPARTED_MAX),
        ],
    )
}

/// The replacements' clubs: the seller's mask (none when it has no record) where among them,
/// and the others' masks: a few, or the clubs full.
fn used() -> impl Strategy<Value = (Option<(u16, prop::sample::Index)>, Vec<u16>)> {
    (
        prop::option::weighted(
            0.6,
            (
                prop_oneof![1 => any::<u16>(), 2 => 0..8u16],
                any::<prop::sample::Index>(),
            ),
        ),
        prop_oneof![
            4 => prop::collection::vec(any::<u16>(), 0..3),
            1 => prop::collection::vec(any::<u16>(), CLUBS_MAX - 1..=CLUBS_MAX),
        ],
    )
}

/// The name field of a player's record.
fn name_field(player: &[u8; PLAYER_LEN]) -> [u8; PLAYER_NAME_LEN] {
    player[NAME_AT..NAME_AT + PLAYER_NAME_LEN]
        .try_into()
        .expect("a name")
}

/// Our replacements as upstream's.
fn used_of(state: &CareerState) -> Vec<(u16, u16)> {
    state
        .world
        .squads
        .replacements
        .used()
        .iter()
        .map(|used| (used.team, used.mask))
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
            .map(|entry| (entry.team, entry.index, entry.name))
            .collect(),
    }
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_replacement")
}

/// Upstream's halt ours refuses for, if any.
fn halt_of(error: TransferError) -> Option<u16> {
    match error {
        TransferError::TeamFile(TeamFileError::Halt(code)) => Some(code),
        TransferError::Halt(_)
        | TransferError::Record(_)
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn a_sold_player_is_replaced_from_his_club_s_squad_as_upstream_s(
        (seller_record, others, held) in (other(SELLER), prop::collection::vec(3..12u8, 1..4), 0..4u8),
        (others_records, extras) in (prop::collection::vec(other(0x20), 3), extras()),
        (departed, used) in (departed(), used()),
        (contest, pool, (room, full, claim, phase)) in (
            prop::collection::vec((prop::bool::weighted(0.7), 0..32u8), 0..6),
            prop::collection::vec(prop::collection::vec(any::<u8>(), MARKET_PLAYER_LEN), 0..4),
            (1..4u16, prop::bool::weighted(0.15), prop::bool::weighted(0.15), any::<u8>()),
        ),
        (slot, capacity, (from_squad, season, national)) in (
            prop_oneof![12 => 0..16u16, 1 => 16..20u16],
            POOL_CAPACITY..POOL_CAPACITY + 4,
            (prop::bool::weighted(0.85), prop::bool::weighted(0.1), prop::bool::weighted(0.1)),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let numbering = WORLD.team_numbering().clone();
        let bases = (0..TEAM_FILES).map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file")))).collect();
        let seller = seller();
        // The others: distinct ordinals, past the seller's.
        let mut ordinals = others.clone();
        ordinals.sort_unstable();
        ordinals.dedup();
        let records: Vec<[u8; RECORD_LEN]> = ordinals.iter().zip(others_records.iter().cycle()).map(|(&ordinal, record)| {
            let mut record = *record;
            record[1] = ordinal;
            record
        }).collect();
        // The seller selected (0), in the transfer market's teams (1), the menus' current team
        // and selected (2), or only in the world's file (3).
        let (mut selected, mut tmd) = (records.clone(), Vec::new());
        let mut current = [0; CAREER_RECORD_LEN];
        let mut current_team = 0;
        match held {
            0 => selected.push(seller_record),
            1 => tmd.push(seller_record),
            2 => {
                selected.insert(0, seller_record);
                current[..RECORD_LEN].copy_from_slice(&seller_record);
                current_team = seller;
            }
            _ => {}
        }
        let mut file_records = selected.clone();
        file_records.extend(tmd.iter().copied());
        if held == 3 {
            file_records.push(seller_record);
        }
        let world = vec![(COUNTRY, file_records)];
        oracle.set_world_team_files(world.clone(), bases);
        // The seller's players past its 16, some named as one of its 16.
        let extras: Vec<[u8; PLAYER_LEN]> = extras.into_iter().map(|(mut player, named)| {
            if let Some(slot) = named {
                let at = FIRST + usize::from(slot) * PLAYER_LEN + NAME_AT;
                player[NAME_AT..NAME_AT + PLAYER_NAME_LEN].copy_from_slice(&seller_record[at..at + PLAYER_NAME_LEN]);
            }
            player
        }).collect();
        // The departed list: the seller's by place (and name), or by name at another place.
        let (ring, entries) = departed;
        let left: Vec<(u16, u8, [u8; PLAYER_NAME_LEN])> = entries.into_iter().map(|(of_seller, team, index, text)| {
            let mut other_name = [0; PLAYER_NAME_LEN];
            other_name[..text.len()].copy_from_slice(&text);
            match of_seller.and_then(|(at, by_name)| extras.get(usize::from(at)).map(|player| (at, by_name, player))) {
                Some((at, by_name, player)) => {
                    let index = if by_name { index } else { FIRST_EXTRA + at };
                    (seller, index, name_field(player))
                }
                None => (team, index, other_name),
            }
        }).collect();
        let departed = DepartedRaw { ring, left };
        // The replacements' clubs.
        let (seller_used, others_used) = used;
        let mut used: Vec<(u16, u16)> = (0_u16..).zip(others_used).map(|(at, mask)| (0x0B00 + at, mask)).collect();
        if let Some((mask, at)) = seller_used {
            used.insert(at.index(used.len() + 1), (seller, mask));
        }
        used.truncate(CLUBS_MAX);
        // The career contest: some of the seller's players, others'.
        let mut home = vec![0; LIST_LEN];
        for (at, &(of_seller, place)) in contest.iter().enumerate() {
            let team = if of_seller { seller } else { CLUB + 0x10 };
            home[at * ENTRY_LEN..at * ENTRY_LEN + 3].copy_from_slice(&[team.to_be_bytes()[0], team.to_be_bytes()[1], place]);
        }
        // The career pool: a few, now and then one claiming the hole, now and then full.
        let mut foreign_pool: Vec<[u8; MARKET_PLAYER_LEN]> = pool.iter().map(|bytes| bytes.as_slice().try_into().expect("an entry")).collect();
        if claim {
            let mut entry = [0; MARKET_PLAYER_LEN];
            entry[..2].copy_from_slice(&seller.to_be_bytes());
            entry[2] = u8::try_from(slot).expect("a place");
            foreign_pool.push(entry);
        }
        let count = if full { capacity } else { u16::try_from(foreign_pool.len()).expect("few") };
        foreign_pool.resize(usize::from(count) + usize::from(room), [0; MARKET_PLAYER_LEN]);
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            current_team_number: current_team,
            is_national_selector: u16::from(national),
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            tmd_team_count: u16::try_from(tmd.len()).expect("few"),
            num_foreign_market_players_2: count,
            pending_foreign_player_count: count.min(1),
            view_random_phase: phase,
            home_market_players: home,
            num_home_market_players: u16::try_from(contest.len()).expect("few"),
            ..CareerScalars::default()
        };
        let markets = Markets { foreign_pool, ..Markets::default() };
        let drawn = CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets,
            teams: Teams { selected: selected.into(), tmd: tmd.into(), current: Box::new(current), file: None, ..Teams::default() },
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let text = format!("{{\"foreign_pool_capacity\": {capacity}}}").into_bytes();
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        // Ours.
        let mut ours = state.clone();
        ours.world.squads = SquadsState {
            departed: Departed::new(departed.ring, departed.left.iter().map(|&(team, index, name)| DepartedPlayer { team, index, name }).collect()),
            replacements: Replacements::new(from_squad, used.iter().map(|&(team, mask)| UsedSquad { team, mask }).collect()),
            b_team: BTeamCalls::default(),
        };
        let before = ours.world.squads.replacements.used_of(seller);
        let files = Files { world, extras: extras.clone() };
        let game = if season { Game::Season } else { Game::Career };
        let reader = TeamReader { files: &files, numbering: &numbering, game, auto_advance: false };
        let mut cache = ExtrasCache::default();
        let outcome = WorldSquads::new(&files, &mut cache).after_sale(&mut ours, (&reader, &params), (seller, slot));
        let setup = SquadSetup { extras: vec![(seller, extras)], holds: Vec::new(), used: used.clone() };
        let theirs = oracle.replace_sold(&setup, (from_squad, &departed), (seller, slot), season);
        match outcome {
            Ok(()) => {}
            Err(error) => {
                let halt = halt_of(error);
                prop_assert!(halt.is_some(), "refused: {}", error);
                prop_assert_eq!(theirs.map(|_| ()), Err(halt.expect("a halt")), "the halt");
                return Ok(());
            }
        }
        let replaced = ours.world.squads.replacements.used_of(seller) != before;
        prop_assert_eq!(theirs, Ok(Replaced { replaced, used: used_of(&ours), departed: departed_of(&ours) }));
        ours.world = Default::default();
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
