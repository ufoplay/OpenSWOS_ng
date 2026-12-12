//! `openswos_core::career::autopilot::national_call_ups` (and `career::call_up`) against
//! upstream's src/career_autopilot.c `national_callups` (through src/mod_career.c
//! `ModApi_CallUpPlayer` and src/menus.c `Career_ShowAddInternationalPlayerDialog`): a random
//! national coach (a career's game; his squad's places empty or not, their positions random,
//! the line-up's and the menus' orders random within the squad's 20, the menus' current team his
//! now and then, his tactics any of the session's; the squad's lookup and the unavailable list
//! naming the world's players now and then), a national coach or not, the world's team files
//! random (his nation's players among their clubs', some places empty, a region's file now and
//! then): whether upstream called some up, and the career after (the team file loaded with it)
//! alike. Cases ours refuses (a squad's place past the names' table: upstream writes past it)
//! are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod sim_setup;
mod slot_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_common::TeamFileNumber;
use openswos_core::career::autopilot::national_call_ups;
use openswos_core::career::call_up::CallUpError;
use openswos_core::career::match_stats::Game;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::team_file::{TeamFiles, TeamReader};
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_core::world::TEAM_FILES;
use openswos_oracle::Oracle;
use openswos_oracle::sim::TACTICS_SLOTS;
use proptest::prelude::*;
use sim_setup::core_tactics;
use slot_harness::record;
use squad_names::WORLD;

/// The clubs' countries of the world's files (the coach's nation's first), and a region's (the
/// national teams', which the call-ups pass over).
const COUNTRIES: [u8; 5] = [0x0A, 0x0B, 0x08, 0x14, 0x50];

/// The national team the coach manages (a region's file's).
const NATIONAL: u16 = 0x5003;

/// The coach's nationality, and another.
const NATIONALITY: u8 = 7;

/// See [`NATIONALITY`].
const OTHER: u8 = 9;

/// No team (`0xFFFF`).
const NONE: u16 = u16::MAX;

/// A team record's offsets: its name, its tactics; its first player's, a player's bytes, his
/// nationality's, name's, position's offsets.
const TEAM_NAME_AT: usize = 5;

/// See [`TEAM_NAME_AT`].
const TACTICS_AT: usize = 24;

/// See [`TEAM_NAME_AT`].
const PLAYERS_AT: usize = 76;

/// See [`TEAM_NAME_AT`].
const PLAYER_LEN: usize = 38;

/// See [`TEAM_NAME_AT`].
const NAME_AT: usize = 3;

/// See [`TEAM_NAME_AT`].
const POSITION_AT: usize = 26;

/// A team record's players, a career club's.
const PLAYERS: usize = 16;

/// See [`PLAYERS`].
const CLUB_PLAYERS: usize = 32;

/// A national squad's places.
const SQUAD: usize = 20;

/// The squad's lookup's, the unavailable list's, the names' bytes.
const LOOKUP_LEN: usize = 80;

/// See [`LOOKUP_LEN`].
const LIST_LEN: usize = 16;

/// See [`LOOKUP_LEN`].
const NAMES_LEN: usize = 340;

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

/// A player's place: his nationality (the coach's mostly), his name empty or not, his position.
fn player() -> impl Strategy<Value = (u8, bool, u8)> {
    (
        prop_oneof![2 => Just(NATIONALITY), 1 => Just(OTHER), 1 => any::<u8>()],
        prop::bool::weighted(0.1),
        any::<u8>(),
    )
}

/// A club's record: its players' places, its name ended.
fn club_team() -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (record(), prop::collection::vec(player(), PLAYERS)).prop_map(|(mut record, players)| {
        record[TEAM_NAME_AT..TEAM_NAME_AT + 5].copy_from_slice(b"CLUB\0");
        for (slot, (nationality, empty, position)) in players.into_iter().enumerate() {
            let at = PLAYERS_AT + slot * PLAYER_LEN;
            record[at] = nationality;
            if empty {
                record[at + NAME_AT] = 0xFF;
            } else if record[at + NAME_AT] == 0xFF {
                record[at + NAME_AT] = b'A';
            }
            record[at + POSITION_AT] = position;
        }
        record
    })
}

/// The world's team files: up to four of [`COUNTRIES`], each of 1 to 5 clubs numbered from 0.
fn files() -> impl Strategy<Value = Vec<(u8, Vec<[u8; RECORD_LEN]>)>> {
    prop::collection::vec(
        (
            prop::sample::select(COUNTRIES.to_vec()),
            prop::collection::vec(club_team(), 1..5),
        ),
        1..5,
    )
    .prop_map(|files| {
        let mut seen = Vec::new();
        files
            .into_iter()
            .filter(|(country, _)| {
                let fresh = !seen.contains(country);
                seen.push(*country);
                fresh
            })
            .map(|(country, mut records)| {
                for (ordinal, record) in records.iter_mut().enumerate() {
                    record[0] = country;
                    record[1] = u8::try_from(ordinal).expect("few");
                }
                (country, records)
            })
            .collect()
    })
}

/// A permutation of the squad's 20 places, then the club's places past them.
fn order() -> impl Strategy<Value = Vec<u8>> {
    Just((0..u8::try_from(SQUAD).expect("20")).collect::<Vec<u8>>())
        .prop_shuffle()
        .prop_map(|mut order| {
            order.extend(u8::try_from(SQUAD).expect("20")..u8::try_from(CLUB_PLAYERS).expect("32"));
            order
        })
}

/// A lookup's or a list's entries (`count`), each a team's word and a player's: none, a club of
/// [`COUNTRIES`]'s first ordinals, or any.
fn entries(count: usize) -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(
        prop_oneof![
            2 => Just((NONE, 0u16)),
            2 => (prop::sample::select(COUNTRIES.to_vec()), 0..5u8, 0..16u16).prop_map(|(country, ordinal, slot)| (u16::from_be_bytes([country, ordinal]), slot)),
            1 => (0..40u16, 0..16u16),
            1 => any::<(u16, u16)>(),
        ],
        count,
    )
    .prop_map(|entries| {
        entries
            .into_iter()
            .flat_map(|(team, slot)| [team.to_le_bytes(), slot.to_le_bytes()].concat())
            .collect()
    })
}

/// The coach's club record: the national team's number, its tactics, its squad's places empty
/// or not (`empty`'s chance), their positions random.
fn club() -> impl Strategy<Value = [u8; CAREER_RECORD_LEN]> {
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        0..u8::try_from(TACTICS_SLOTS).expect("few"),
        prop_oneof![Just(1.0), 0.2..1.0f64],
        prop::collection::vec((any::<u8>(), 0.0..1.0f64), CLUB_PLAYERS),
    )
        .prop_map(|(bytes, tactics, empty, places)| {
            let mut club: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("the club's bytes");
            club[..2].copy_from_slice(&NATIONAL.to_be_bytes());
            club[TACTICS_AT] = tactics;
            for (record, (position, roll)) in places.into_iter().enumerate() {
                let at = PLAYERS_AT + record * PLAYER_LEN;
                club[at + POSITION_AT] = position;
                if roll < empty {
                    club[at + NAME_AT] = 0xFF;
                } else if club[at + NAME_AT] == 0xFF {
                    club[at + NAME_AT] = b'B';
                }
            }
            club
        })
}

/// Whether ours refuses for a reason upstream writes past its tables for.
fn legitimate(error: &CallUpError) -> bool {
    match error {
        CallUpError::Table(_) => true,
        CallUpError::Team(_)
        | CallUpError::State(_)
        | CallUpError::Bench(_)
        | CallUpError::Tactics(_)
        | CallUpError::Record(_)
        | CallUpError::Name(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_national_coach_s_call_ups_are_upstream_s(
        (files, club, selector, current) in (files(), club(), prop::bool::weighted(0.9), prop::bool::weighted(0.2)),
        (line_up, positions, counted) in (order(), order(), prop_oneof![3 => Just(None), 1 => (0..=20u16).prop_map(Some)]),
        (lookup, list, names) in (entries(SQUAD), entries(LIST_LEN / 4), prop::collection::vec(any::<u8>(), NAMES_LEN)),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let numbering = WORLD.team_numbering().clone();
        let bases = (0..TEAM_FILES).map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file")))).collect();
        oracle.set_world_team_files(files.clone(), bases);
        let tactics = core_tactics(&oracle.compiled_tactics());
        let filled = (0..SQUAD).filter(|&record| club[PLAYERS_AT + record * PLAYER_LEN + NAME_AT] != 0xFF).count();
        let scalars = CareerScalars {
            is_national_selector: u16::from(selector),
            sel_team_number: NATIONAL,
            current_team_number: if current { NATIONAL } else { NONE },
            national_team_file_id: COUNTRIES[0],
            national_team_nationality: NATIONALITY,
            career_num_players: counted.unwrap_or(u16::try_from(filled).expect("20 at most")),
            current_match_players: line_up,
            player_positions: positions,
            career_unavailable_player_lookup_table: lookup,
            career_unavailable_player_list: list,
            career_unavailable_player_names: names,
            ..CareerScalars::default()
        };
        assert_eq!(scalars.career_unavailable_player_lookup_table.len(), LOOKUP_LEN);
        let drawn_state = CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams { current: Box::new(club), ..Teams::default() },
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let world_files = Files(files);
        let reader = TeamReader { files: &world_files, numbering: &numbering, game: Game::Career, auto_advance: false };
        let mut ours = state.clone();
        let added = match national_call_ups(&mut ours, (&reader, &WORLD), &tactics) {
            Ok(added) => added,
            Err(error) => {
                prop_assert!(legitimate(&error), "refused: {}", error);
                return Ok(());
            }
        };
        prop_assert_eq!(oracle.national_call_ups(), Ok(added > 0), "some called up");
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
