//! Our squads of 30 (`openswos_core::career::squads`) against upstream's (src/squad_extras.c),
//! in World 2026-27: random clubs' players past their 16 (more clubs than the eight kept, names
//! alike across them and the career club's record, some of none, some past 14), random B-team
//! call-ups, computer clubs' replacements and departed lists (some nearly full), random careers
//! (a national team's now and then, the menus' current team the club's now and then), then random
//! runs of every call: each answer, the career's globals, the departed list and the second
//! generator after alike.

use std::collections::BTreeMap;

use openswos_career_save_resource::CareerScalars;
use openswos_core::career::roster::WorldSquad;
use openswos_core::career::squads::{
    BTeamCall, BTeamCalls, Departed, DepartedPlayer, ExtrasCache, Replacements, TeamExtras,
    UsedSquad, WorldSquads,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::sim::{CAREER_RECORD_LEN, PLAYER_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_oracle::squad_extras::{
    DepartedRaw, PLACES, SquadAnswer, SquadCareer, SquadOp, SquadSetup,
};
use openswos_rng::{Generator, Rng};
use openswos_team_resource::PLAYER_NAME_LEN;
use proptest::prelude::*;

/// The career club.
const CLUB: u16 = 0x0A01;

/// The world's clubs: the career club and ten others, more than the eight kept.
const CLUBS: u16 = 11;

/// The names the players are given, alike across the clubs: none, a few, one of all 23 bytes.
const NAMES: [&str; 6] = [
    "",
    "ROSSI",
    "BIANCHI",
    "VERDI",
    "NERI",
    "ABCDEFGHIJKLMNOPQRSTUVW",
];

/// A player record's name.
const NAME_AT: std::ops::Range<usize> = 3..26;

/// The offset of a team record's first player.
const FIRST_PLAYER: usize = 76;

/// The players a club's team file gives at most past 16, and one more (`max` cuts it).
const EXTRAS_DRAWN: usize = 15;

/// The departed list's entries at most.
const DEPARTED_MAX: usize = 256;

/// The calls a run makes at most.
const CALLS: usize = 40;

/// The players past their 16 the test's world has.
struct Files(BTreeMap<u16, Vec<[u8; PLAYER_LEN]>>);

impl TeamExtras for Files {
    fn extras(&self, number: u8, ordinal: u8) -> Vec<[u8; PLAYER_LEN]> {
        self.0
            .get(&u16::from_be_bytes([number, ordinal]))
            .cloned()
            .unwrap_or_default()
    }

    fn born(&self, _: u8, _: u8) -> Vec<u16> {
        Vec::new()
    }
}

/// A name's field.
fn name_field(index: usize) -> [u8; PLAYER_NAME_LEN] {
    let mut field = [0; PLAYER_NAME_LEN];
    let text = NAMES[index % NAMES.len()].as_bytes();
    field[..text.len()].copy_from_slice(text);
    field
}

/// A random player record, named from [`NAMES`].
fn player() -> impl Strategy<Value = [u8; PLAYER_LEN]> {
    (
        prop::array::uniform32(any::<u8>()),
        any::<[u8; 6]>(),
        0..NAMES.len(),
    )
        .prop_map(|(bytes, tail, name)| {
            let mut record = [0; PLAYER_LEN];
            record[..32].copy_from_slice(&bytes);
            record[32..].copy_from_slice(&tail);
            record[NAME_AT].copy_from_slice(&name_field(name));
            record
        })
}

/// A club of the world, now and then another number.
fn team() -> impl Strategy<Value = u16> {
    prop_oneof![
        8 => (0..CLUBS).prop_map(|at| CLUB + at),
        1 => any::<u16>(),
    ]
}

/// A place - 1: past the 16 mostly.
fn index() -> impl Strategy<Value = u16> {
    prop_oneof![8 => 12_u16..32, 1 => any::<u16>()]
}

/// A departed list's entry.
fn departed_entry() -> impl Strategy<Value = (u16, u8, [u8; PLAYER_NAME_LEN])> {
    (
        (0..CLUBS).prop_map(|at| CLUB + at),
        12_u8..32,
        0..NAMES.len(),
    )
        .prop_map(|(team, index, name)| (team, index, name_field(name)))
}

/// The world: each club's players past its 16, the call-ups, the replacements' used.
fn setup() -> impl Strategy<Value = SquadSetup> {
    (
        prop::collection::vec(prop::collection::vec(player(), 0..=EXTRAS_DRAWN), 11),
        prop::collection::vec((team(), 12_u16..32), 0..4),
        prop::collection::vec((team(), any::<u16>()), 0..3),
    )
        .prop_map(|(extras, holds, used)| SquadSetup {
            extras: (0..CLUBS).map(|at| CLUB + at).zip(extras).collect(),
            holds,
            used,
        })
}

/// A career's globals.
fn career() -> impl Strategy<Value = SquadCareer> {
    (
        (
            prop::bool::weighted(0.125),
            prop::bool::weighted(0.25),
            0_u16..=32,
        ),
        prop::collection::vec(player(), 64),
        (
            prop::array::uniform32(0_u8..32),
            prop::array::uniform32(0_u8..32),
        ),
    )
        .prop_map(
            |((national, current, players), records, (line_up, positions))| {
                let mut club = Box::new([0; CAREER_RECORD_LEN]);
                let mut held = Box::new([0; CAREER_RECORD_LEN]);
                for (at, record) in records.iter().enumerate() {
                    let (buffer, slot) = if at < PLACES {
                        (&mut club, at)
                    } else {
                        (&mut held, at - PLACES)
                    };
                    let start = FIRST_PLAYER + slot * PLAYER_LEN;
                    buffer[start..start + PLAYER_LEN].copy_from_slice(record);
                }
                SquadCareer {
                    national: u16::from(national),
                    club_team: CLUB,
                    current_team: if current { CLUB } else { CLUB + CLUBS },
                    players,
                    club,
                    current: held,
                    line_up,
                    positions,
                }
            },
        )
}

/// The departed list: a few, or nearly full.
fn departed() -> impl Strategy<Value = DepartedRaw> {
    (
        0_u16..256,
        prop_oneof![
            4 => prop::collection::vec(departed_entry(), 0..8),
            1 => prop::collection::vec(departed_entry(), DEPARTED_MAX - 8..=DEPARTED_MAX),
        ],
    )
        .prop_map(|(ring, left)| DepartedRaw { ring, left })
}

/// A call.
fn op() -> impl Strategy<Value = SquadOp> {
    let name = (0..NAMES.len()).prop_map(name_field);
    prop_oneof![
        1 => Just(SquadOp::Reset),
        1 => Just(SquadOp::Changed),
        2 => Just(SquadOp::ClubLoaded),
        1 => Just(SquadOp::TakeAdded),
        2 => (0_u16..32).prop_map(SquadOp::IsOwnExtra),
        2 => team().prop_map(SquadOp::Count),
        3 => (team(), index()).prop_map(|(team, index)| SquadOp::Player(team, index)),
        3 => (team(), index()).prop_map(|(team, index)| SquadOp::GetPlayer(team, index)),
        2 => (team(), -1_i32..16).prop_map(|(team, n)| SquadOp::Nth(team, n)),
        2 => (team(), -1_i32..16).prop_map(|(team, n)| SquadOp::BenchPlayer(team, n)),
        2 => (team(), index()).prop_map(|(team, index)| SquadOp::BenchRecord(team, index)),
        3 => (team(), index(), any::<u8>(), any::<u8>())
            .prop_map(|(team, index, at, value)| SquadOp::Write(team, index, at, value)),
        4 => (team(), 0_u16..16).prop_map(|(team, pick)| SquadOp::MarketPick(team, pick)),
        3 => (team(), index(), name.clone())
            .prop_map(|(team, index, name)| SquadOp::Left(team, index, name)),
        2 => (0_u16..34).prop_map(SquadOp::OwnLeaving),
        1 => Just(SquadOp::JobChange),
        2 => (team(), index(), name).prop_map(|(team, index, name)| SquadOp::Bought(team, index, name)),
    ]
}

/// Our career of the globals `career`, the departed list `departed`, the world's `setup`.
fn state_of(career: &SquadCareer, departed: &DepartedRaw, setup: &SquadSetup) -> CareerState {
    let mut state = CareerState {
        scalars: CareerScalars {
            is_national_selector: career.national,
            sel_team_number: career.club_team,
            current_team_number: career.current_team,
            career_num_players: career.players,
            current_match_players: career.line_up.to_vec(),
            player_positions: career.positions.to_vec(),
            ..CareerScalars::default()
        },
        club: career.club.clone(),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams {
            current: career.current.clone(),
            ..Teams::default()
        },
        contests: Contests::default(),
        seasons: Vec::new().into(),
        world: Default::default(),
    };
    let squads = &mut state.world.squads;
    squads.departed = Departed::new(
        departed.ring,
        departed
            .left
            .iter()
            .map(|&(team, index, name)| DepartedPlayer { team, index, name })
            .collect(),
    );
    squads.replacements = Replacements::new(
        false,
        setup
            .used
            .iter()
            .map(|&(team, mask)| UsedSquad { team, mask })
            .collect(),
    );
    squads.b_team = BTeamCalls::new(
        setup
            .holds
            .iter()
            .map(|&(team, index)| BTeamCall {
                kind: 0,
                index: u8::try_from(index).expect("a place"),
                team,
                name: [0; PLAYER_NAME_LEN],
            })
            .collect(),
    );
    state
}

/// Our answer to `op`.
fn ours(
    squads: &mut WorldSquads<'_, Files>,
    state: &mut CareerState,
    op: &SquadOp,
    rng: &mut Rng,
) -> SquadAnswer {
    let on = state.scalars.is_national_selector == 0;
    let number = |value: bool| SquadAnswer::Number(i32::from(value));
    match op {
        SquadOp::On => number(on),
        SquadOp::Reset => {
            squads.reset(&mut state.world.squads);
            SquadAnswer::None
        }
        SquadOp::Changed => {
            squads.changed();
            SquadAnswer::None
        }
        SquadOp::ClubLoaded => {
            squads.club_loaded(state);
            SquadAnswer::None
        }
        SquadOp::TakeAdded => number(squads.take_added(state)),
        &SquadOp::IsOwnExtra(slot) => {
            let start = FIRST_PLAYER + usize::from(slot) * PLAYER_LEN;
            let player: [u8; PLAYER_LEN] = state.club[start..start + PLAYER_LEN]
                .try_into()
                .expect("a record");
            number(squads.is_own_extra(state, &player))
        }
        &SquadOp::Count(team) => {
            SquadAnswer::Number(i32::try_from(squads.count(state, team)).expect("a few players"))
        }
        &SquadOp::Player(team, index) => {
            SquadAnswer::Record(squads.player(state, team, index).map(|player| *player))
        }
        &SquadOp::GetPlayer(team, index) => {
            SquadAnswer::Record(squads.get_player(state, team, index).map(|player| *player))
        }
        &SquadOp::Nth(team, n) => {
            SquadAnswer::Number(squads.nth(state, team, n).map_or(-1, i32::from))
        }
        &SquadOp::BenchPlayer(team, n) => SquadAnswer::Bench(
            squads
                .bench_player(&state.world.squads, on, (team, n))
                .map(|(index, player)| (index, *player)),
        ),
        &SquadOp::BenchRecord(team, index) => SquadAnswer::Record(
            squads
                .bench_record(&state.world.squads, team, index)
                .map(|player| *player),
        ),
        &SquadOp::Write(team, index, at, value) => {
            SquadAnswer::Record(squads.bench_record(&state.world.squads, team, index).map(
                |player| {
                    player[usize::from(at) % PLAYER_LEN] = value;
                    *player
                },
            ))
        }
        &SquadOp::MarketPick(team, pick) => {
            SquadAnswer::Number(i32::from(squads.market_pick(state, team, pick, rng)))
        }
        SquadOp::Left(team, index, name) => {
            squads.left(&mut state.world.squads, *team, *index, name);
            SquadAnswer::None
        }
        &SquadOp::OwnLeaving(slot) => {
            squads.own_leaving(state, usize::from(slot));
            SquadAnswer::None
        }
        SquadOp::JobChange => {
            squads.job_change(state);
            SquadAnswer::None
        }
        SquadOp::Bought(team, index, name) => {
            let bought = *index >= 16;
            if bought {
                squads.extra_left(state, *team, *index, name);
            }
            number(bought)
        }
    }
}

/// Our career's globals as upstream's.
fn career_of(state: &CareerState) -> SquadCareer {
    let places = |bytes: &[u8]| -> [u8; PLACES] { bytes[..PLACES].try_into().expect("32 places") };
    SquadCareer {
        national: state.scalars.is_national_selector,
        club_team: state.scalars.sel_team_number,
        current_team: state.scalars.current_team_number,
        players: state.scalars.career_num_players,
        club: state.club.clone(),
        current: state.teams.current.clone(),
        line_up: places(&state.scalars.current_match_players),
        positions: places(&state.scalars.player_positions),
    }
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_squads_of_30_are_upstreams(
        setup in setup(),
        career in career(),
        departed in departed(),
        ops in prop::collection::vec(op(), 1..CALLS),
        (seed, xor_index, xor_key) in any::<(u8, u8, u8)>(),
    ) {
        let mut oracle = Oracle::lock();
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let (theirs, their_career, their_departed) =
            oracle.squad_extras(&setup, (&career, &departed), &ops);
        let their_rng = oracle.rand2_state();
        drop(oracle);
        let files = Files(setup.extras.iter().cloned().collect());
        let mut cache = ExtrasCache::default();
        let mut squads = WorldSquads::new(&files, &mut cache);
        let mut state = state_of(&career, &departed, &setup);
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        for (at, (op, their)) in ops.iter().zip(&theirs).enumerate() {
            let answer = ours(&mut squads, &mut state, op, &mut rng);
            prop_assert_eq!(&answer, their, "call {} {:?}", at, op);
        }
        prop_assert_eq!(career_of(&state), their_career, "the career");
        prop_assert_eq!(departed_of(&state), their_departed, "the departed list");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        prop_assert_eq!(RandState { seed, xor_index, xor_key }, their_rng, "the generator");
    }
}
