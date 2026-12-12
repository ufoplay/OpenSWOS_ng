//! `openswos_core::career::team_file` against upstream's src/career_teams.c `GetTeamPointer` and
//! src/teams.c `LoadTeamFile`, `GetPlayerAtIndex`: random held teams (selected, the transfer
//! market's, the current team, the club; their numbers mostly a few, so they repeat), random
//! world team files of two countries (their records mostly of their country, their ordinals few,
//! now and then another country's; their line-ups mostly their 16 in turn), World 1996-97's
//! first global numbers, a file loaded now and then (one of the world's, changed or not, or
//! another), a career pool of those teams' players, a career's game or a season's, an automatic
//! advance or not; a random lookup (a team's record, a file loaded, a player by his place): the
//! team reached and the player's record alike, the career after alike (the file loaded, its
//! global numbers, the pool's players on its team). Cases ours refuses (a file the world has
//! none of, a team its file holds none of, a place past an order or a record past a team's:
//! upstream loads a file of its own, scans or reads past) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_common::TeamFileNumber;
use openswos_core::career::match_stats::Game;
use openswos_core::career::pool::PoolError;
use openswos_core::career::state::{
    CareerState, Contests, HeldTeam, MARKET_PLAYER_LEN, Markets, SeasonTotals, TeamFile, Teams,
};
use openswos_core::career::team_file::{
    PLACE_PAST, PlayerRef, TeamFileError, TeamFiles, TeamReader, load_team_file, player_at,
    team_pointer,
};
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, PLAYERS, RECORD_LEN};
use openswos_core::world::TEAM_FILES;
use openswos_oracle::Oracle;
use openswos_oracle::career::TeamLookup;
use proptest::prelude::*;
use squad_names::WORLD;

/// The world's files' countries, a third the world has no file of.
const COUNTRIES: [u8; 2] = [0x01, 0x0A];

/// See [`COUNTRIES`].
const NO_FILE: u8 = 0x05;

/// The ordinals the teams' numbers are mostly of.
const ORDINALS: u8 = 5;

/// A team record's offset of its line-up.
const LINE_UP_AT: usize = 60;

/// A pool record's offset of his place.
const ORDINAL_AT: usize = 2;

/// The codes of the teams reached: the current team, the club, the selected teams', the
/// transfer market's, the file's (`Oracle::career_team_lookup`'s).
const CLUB_CODE: usize = 1;

/// See [`CLUB_CODE`].
const SELECTED_CODE: usize = 2;

/// See [`CLUB_CODE`].
const TMD_CODE: usize = 1000;

/// See [`CLUB_CODE`].
const FILE_CODE: usize = 2000;

/// A team's number: mostly of the files' countries and few ordinals, now and then any.
fn number() -> impl Strategy<Value = u16> {
    prop_oneof![
        12 => (prop::sample::select(COUNTRIES.to_vec()), 0..ORDINALS)
            .prop_map(|(country, ordinal)| u16::from_be_bytes([country, ordinal])),
        1 => (Just(NO_FILE), 0..ORDINALS).prop_map(|(country, ordinal)| u16::from_be_bytes([country, ordinal])),
        1 => any::<u16>(),
    ]
}

/// A team's record of a drawn number, its bytes random, its line-up mostly its 16 in turn.
fn record(number: impl Strategy<Value = u16>) -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (
        prop::collection::vec(any::<u8>(), RECORD_LEN),
        number,
        prop::option::weighted(0.85, 0..16u8),
    )
        .prop_map(|(bytes, number, turn)| {
            let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
            record[..2].copy_from_slice(&number.to_be_bytes());
            if let Some(turn) = turn {
                for (at, slot) in record[LINE_UP_AT..LINE_UP_AT + PLAYERS]
                    .iter_mut()
                    .enumerate()
                {
                    *slot = (u8::try_from(at).expect("a place") + turn) % 16;
                }
            }
            record
        })
}

/// A world file of `country`: its records mostly of its country.
fn file(country: u8) -> impl Strategy<Value = (u8, Vec<[u8; RECORD_LEN]>)> {
    let own = (0..ORDINALS).prop_map(move |ordinal| u16::from_be_bytes([country, ordinal]));
    let number = prop_oneof![10 => own, 1 => number()];
    prop::collection::vec(record(number), 2..8).prop_map(move |records| (country, records))
}

/// The world's files: each country's now and then missing.
fn files() -> impl Strategy<Value = Vec<(u8, Vec<[u8; RECORD_LEN]>)>> {
    (
        prop::option::weighted(0.9, file(COUNTRIES[0])),
        prop::option::weighted(0.95, file(COUNTRIES[1])),
    )
        .prop_map(|(first, second)| first.into_iter().chain(second).collect())
}

/// A pool record of one of the teams drawn: his place mostly within a team's.
fn entry() -> impl Strategy<Value = [u8; MARKET_PLAYER_LEN]> {
    (
        number(),
        prop_oneof![10 => 0..16u8, 1 => any::<u8>()],
        prop::collection::vec(any::<u8>(), MARKET_PLAYER_LEN),
    )
        .prop_map(|(team, ordinal, bytes)| {
            let mut entry: [u8; MARKET_PLAYER_LEN] = bytes.try_into().expect("an entry");
            entry[..ORDINAL_AT].copy_from_slice(&team.to_be_bytes());
            entry[ORDINAL_AT] = ordinal;
            entry
        })
}

/// A lookup: a team's record, a file loaded, a player by his place (mostly within a team's).
fn lookup() -> impl Strategy<Value = TeamLookup> {
    prop_oneof![
        3 => number().prop_map(TeamLookup::Pointer),
        1 => prop_oneof![
            4 => prop::sample::select(COUNTRIES.to_vec()),
            1 => Just(NO_FILE),
            1 => any::<u8>().prop_filter("not the custom teams' file", |&number| number != CUSTOMS),
        ]
        .prop_map(TeamLookup::Load),
        3 => (number(), prop_oneof![8 => 0..16u16, 1 => Just(16u16), 1 => 17..40u16])
            .prop_map(|(team, place)| TeamLookup::PlayerAt(team, place)),
    ]
}

/// The custom teams' file (`CUSTOMS.EDT`), which upstream loads by its own name.
const CUSTOMS: u8 = 100;

/// A world of the test's files, amending none (a pooled file's identities, today's names: none
/// in World 1996-97).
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

/// `team`'s code, as the oracle's.
fn code(team: HeldTeam) -> usize {
    match team {
        HeldTeam::Current => 0,
        HeldTeam::Club => CLUB_CODE,
        HeldTeam::Selected(at) => SELECTED_CODE + at,
        HeldTeam::Tmd(at) => TMD_CODE + at,
        HeldTeam::File(at) => FILE_CODE + at,
    }
}

/// Ours: `lookup` on `state`, as the oracle's answer.
fn ours(
    state: &mut CareerState,
    reader: &TeamReader<'_, Files>,
    lookup: TeamLookup,
) -> Result<(usize, usize), TeamFileError> {
    match lookup {
        TeamLookup::Pointer(team) => Ok((code(team_pointer(state, reader, team)?), 0)),
        TeamLookup::Load(number) => load_team_file(state, reader, number).map(|()| (0, 0)),
        TeamLookup::PlayerAt(team, place) => {
            let PlayerRef { team, record } = player_at(state, reader, team, place)?;
            Ok((code(team), record))
        }
    }
}

/// Whether ours refuses for a reason upstream loads a file of its own, scans or reads past for.
fn legitimate(error: TeamFileError) -> bool {
    match error {
        TeamFileError::NoFile(_) | TeamFileError::NotInFile(_) => true,
        TeamFileError::Place(place) => usize::from(place) >= CAREER_LINE_UP,
        TeamFileError::Record(record, _) => record >= PLAYERS,
        TeamFileError::Pool(PoolError::Ordinal(ordinal)) => usize::from(ordinal) >= PLAYERS,
        TeamFileError::Halt(_) | TeamFileError::Pool(_) | TeamFileError::Global(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_teams_read_are_upstream_s(
        (world, loaded) in (
            files(),
            prop_oneof![
                3 => Just(None),
                2 => (any::<prop::sample::Index>(), prop::option::weighted(0.3, any::<u8>())).prop_map(|(at, changed)| Some(Ok((at, changed)))),
                1 => (Just(NO_FILE), prop::collection::vec(record(number()), 1..4)).prop_map(|file| Some(Err(file))),
            ],
        ),
        (selected, tmd, current, club) in (
            prop::collection::vec(record(number()), 0..4),
            prop::collection::vec(record(number()), 0..3),
            record(number()),
            record(number()),
        ),
        (current_number, entries, club_number) in (
            number(),
            prop::collection::vec(entry(), 0..10),
            prop::option::weighted(0.3, number()),
        ),
        (lookup, auto_advance, season) in (lookup(), any::<bool>(), prop::bool::weighted(0.2)),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let numbering = WORLD.team_numbering().clone();
        let bases = (0..TEAM_FILES)
            .map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file"))))
            .collect();
        oracle.set_world_team_files(world.clone(), bases);
        let file = match loaded {
            None => None,
            Some(Ok((at, changed))) => world.get(at.index(world.len().max(1))).map(|(number, records)| {
                let mut records = records.clone();
                if let (Some(byte), Some(record)) = (changed, records.first_mut()) {
                    record[RECORD_LEN - 1] = byte;
                }
                TeamFile { number: *number, records: records.into() }
            }),
            Some(Err((number, records))) => Some(TeamFile { number, records: records.into() }),
        };
        let mut club_buffer = [0; CAREER_RECORD_LEN];
        club_buffer[..RECORD_LEN].copy_from_slice(&club);
        let mut current_buffer = [0; CAREER_RECORD_LEN];
        current_buffer[..RECORD_LEN].copy_from_slice(&current);
        let mut foreign_pool = entries.clone();
        foreign_pool.resize(foreign_pool.len().max(1), [0; MARKET_PLAYER_LEN]);
        let scalars = CareerScalars {
            // The club's number mostly its record's, now and then another (its record then
            // reached by an automatic advance alone).
            sel_team_number: club_number.unwrap_or(u16::from_be_bytes([club[0], club[1]])),
            current_team_number: current_number,
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            tmd_team_count: u16::try_from(tmd.len()).expect("few"),
            num_foreign_market_players_2: u16::try_from(entries.len()).expect("few"),
            current_match_players: (0..32).collect(),
            player_positions: (0..32).rev().collect(),
            ..CareerScalars::default()
        };
        let drawn = CareerState {
            scalars,
            club: Box::new(club_buffer),
            season: SeasonTotals::default(),
            markets: Markets { foreign_pool, ..Markets::default() },
            teams: Teams { selected: selected.into(), tmd: tmd.into(), current: Box::new(current_buffer), file, ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let files = Files(world);
        let game = if season { Game::Season } else { Game::Career };
        let reader = TeamReader { files: &files, numbering: &numbering, game, auto_advance };
        let mut ours_state = state.clone();
        let outcome = ours(&mut ours_state, &reader, lookup);
        if let TeamLookup::PlayerAt(team, place) = lookup {
            let scalars = &state.scalars;
            let another = team != scalars.current_team_number && team != scalars.sel_team_number;
            if another && usize::from(place) >= PLAYERS {
                prop_assert_eq!(outcome, Err(TeamFileError::Halt(PLACE_PAST)), "another team's place past its 16");
            }
        }
        let answer = match outcome {
            Ok(answer) => answer,
            Err(TeamFileError::Halt(code)) => {
                prop_assert_eq!(oracle.career_team_lookup(lookup, (auto_advance, season)), Err(code), "the halt");
                prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours_state);
                return Ok(());
            }
            Err(error) => {
                prop_assert!(legitimate(error), "refused: {}", error);
                prop_assert_eq!(ours_state, state, "left");
                return Ok(());
            }
        };
        prop_assert_eq!(oracle.career_team_lookup(lookup, (auto_advance, season)), Ok(answer), "the team reached");
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours_state);
    }
}
