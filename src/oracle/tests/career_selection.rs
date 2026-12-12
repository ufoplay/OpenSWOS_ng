//! `openswos_core::career::selection` against upstream's src/career_teams.c
//! `Career_InitCompetitionTeamSelection_Dispatch`: random records' specs (a league's, a cup's or
//! a tournament's; their teams listed, of the transfer market, a team file, none, the cache's, or
//! a team file's: a league's division, counted right mostly, a cup's and a tournament's drawn, a
//! few or past 32 and 64), random team files of a few divisions, random selected teams (of the
//! files now and then, any controls), a random transfer market, the club of the files now and
//! then, a season's or a career's game, loaded or not, an advance or not, the second generator
//! random: the competition's lists, each halt, the generator and the career after alike. Cases
//! ours refuses (a draw of no team left, a file the world has none of: upstream draws forever or
//! loads a file of its own) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_common::TeamFileNumber;
use openswos_core::career::match_stats::Game;
use openswos_core::career::selection::{
    SELECTED_TEAMS, Selecting, SelectionError, SelectionWorld, Spec, select_teams,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::team_file::{TeamFileError, TeamFiles, TeamReader};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_core::world::TEAM_FILES;
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_world_rules_resource::RegionWeights;
use proptest::prelude::*;

/// The team files: the competition's, another a listed team is of.
const FILE: u8 = 0x0E;

/// See [`FILE`].
const OTHER: u8 = 0x14;

/// A team record's league's offset, its controls'.
const LEAGUE_AT: usize = 25;

/// See [`LEAGUE_AT`].
const CONTROLS_AT: usize = 4;

/// The divisions the files' clubs are of.
const DIVISIONS: u8 = 4;

/// A spec's bytes: its type's, its file's, its list's offset's, a cup's count's, a league's, a
/// tournament's; a division's stride; the list's offset and its pointers' growth past 32 bits.
const TYPE_AT: usize = 1;

/// See [`TYPE_AT`].
const FILE_AT: usize = 2;

/// See [`TYPE_AT`].
const LIST_AT: usize = 7;

/// See [`TYPE_AT`].
const CUP_COUNT_AT: usize = 10;

/// See [`TYPE_AT`].
const LEAGUE_COUNT_AT: usize = 13;

/// See [`TYPE_AT`].
const TOURNAMENT_COUNT_AT: usize = 15;

/// See [`TYPE_AT`].
const DIVISION_STRIDE: usize = 6;

/// See [`TYPE_AT`].
const LIST_OFFSET: u8 = 40;

/// See [`TYPE_AT`].
const GROWTH: usize = 8;

/// A spec's buffer's size.
const SPEC_LEN: usize = 256;

/// None (no job accepted).
const NONE: u16 = u16::MAX;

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

/// A file's records: each its own ordinal, a division of [`DIVISIONS`], the rest random.
fn file(number: u8, count: std::ops::Range<usize>) -> impl Strategy<Value = Vec<[u8; RECORD_LEN]>> {
    prop::collection::vec(
        (prop::collection::vec(any::<u8>(), RECORD_LEN), 0..DIVISIONS),
        count,
    )
    .prop_map(move |teams| {
        teams
            .into_iter()
            .zip(0..)
            .map(|((bytes, league), ordinal)| {
                let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
                record[0] = number;
                record[1] = ordinal;
                record[LEAGUE_AT] = league;
                record
            })
            .collect()
    })
}

/// What a spec selects.
#[derive(Debug, Clone)]
enum Kind {
    /// Listed teams, a league's, a cup's or a tournament's (its type).
    Listed(u8, Vec<u16>),
    /// A division's, its count's error.
    Division(u8, i8),
    /// A cup's drawn, its count.
    Cup(i8),
    /// A tournament's drawn, its count.
    Tournament(i8),
}

/// A team's number: of the files mostly (now and then past their teams), now and then any.
fn number() -> impl Strategy<Value = u16> {
    prop_oneof![
        40 => (prop::sample::select(vec![FILE, OTHER]), 0..110u8).prop_map(|(file, ordinal)| u16::from_be_bytes([file, ordinal])),
        1 => any::<u16>(),
    ]
}

/// A spec's kind.
fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![
        2 => (0..3u8, prop::collection::vec(number(), 1..20)).prop_map(|(kind, teams)| Kind::Listed(kind, teams)),
        2 => (0..DIVISIONS, prop_oneof![6 => Just(0i8), 1 => -2..3i8]).prop_map(|(division, error)| Kind::Division(division, error)),
        2 => prop_oneof![6 => 1..12i8, 1 => 33..40i8, 1 => 65..70i8, 1 => Just(32i8), 1 => Just(64i8)].prop_map(Kind::Cup),
        1 => (1..12i8).prop_map(Kind::Tournament),
    ]
}

/// Whether ours refuses for a reason upstream draws forever or loads a file of its own for.
fn legitimate(error: SelectionError) -> bool {
    match error {
        SelectionError::NoTeams | SelectionError::TeamFile(TeamFileError::NoFile(_)) => true,
        SelectionError::Halt(_)
        | SelectionError::TeamFile(_)
        | SelectionError::Full
        | SelectionError::Records => false,
    }
}

#[test]
fn the_world_s_divisions_weights_are_upstream_s() {
    let weights = squad_names::WORLD.region_weights();
    assert_eq!(
        Oracle::lock().region_weights(),
        (weights.cup, weights.tournament)
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn a_competition_s_teams_are_selected_as_upstream_s(
        (first, other) in (file(FILE, 30..100), file(OTHER, 5..20)),
        (kind, (selected, picks), tmd) in (
            kind(),
            (prop::collection::vec((prop::collection::vec(any::<u8>(), RECORD_LEN), 0..4u8), 0..12), prop::collection::vec(any::<prop::sample::Index>(), 12)),
            prop::collection::vec(number(), 0..4),
        ),
        (club, game, loaded, auto_advance, rand2) in (number(), any::<bool>(), any::<bool>(), any::<bool>(), any::<(u8, u8, u8)>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let RegionWeights { cup: cup_weights, tournament: tournament_weights } = *squad_names::WORLD.region_weights();
        let numbering = squad_names::WORLD.team_numbering().clone();
        let bases = (0..TEAM_FILES).map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file")))).collect();
        let world_files = vec![(FILE, first.clone()), (OTHER, other.clone())];
        oracle.set_world_team_files(world_files.clone(), bases);
        // The selected teams: random records, now and then a file's team's number, any controls.
        let all: Vec<[u8; RECORD_LEN]> = first.iter().chain(&other).copied().collect();
        let mut records: Vec<[u8; RECORD_LEN]> = selected
            .iter()
            .zip(&picks)
            .map(|((bytes, controls), pick)| {
                let mut record: [u8; RECORD_LEN] = bytes.clone().try_into().expect("a record");
                if pick.index(2) == 0 {
                    record[..2].copy_from_slice(&all[pick.index(all.len())][..2]);
                }
                record[CONTROLS_AT] = *controls;
                record
            })
            .collect();
        let count = u16::try_from(records.len()).expect("few");
        records.resize(SELECTED_TEAMS, [0; RECORD_LEN]);
        let market: Vec<[u8; RECORD_LEN]> = tmd
            .iter()
            .map(|&team| {
                let mut record = [0; RECORD_LEN];
                record[..2].copy_from_slice(&team.to_be_bytes());
                record
            })
            .collect();
        let game = if game { Game::Career } else { Game::Season };
        let game_type = match game {
            Game::Career => 4,
            Game::Season => 3,
        };
        let scalars = CareerScalars {
            sel_team_number: club,
            num_selected_teams_inner: count,
            tmd_team_count: u16::try_from(market.len()).expect("few"),
            team_no_offer_accepted: NONE,
            game_type,
            career_loaded_flag: u16::from(loaded),
            current_match_players: (0..32).collect(),
            ..CareerScalars::default()
        };
        let drawn = CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams { selected: records.into(), tmd: market.into(), ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        // The spec's bytes and ours.
        let mut spec_bytes = vec![0u8; SPEC_LEN];
        spec_bytes[FILE_AT] = FILE;
        let counted = |division: u8| i8::try_from(first.iter().filter(|record| record[LEAGUE_AT] == division).count()).expect("few");
        let (index, spec_type) = match &kind {
            Kind::Listed(spec_type, teams) => {
                spec_bytes[LIST_AT] = LIST_OFFSET;
                let at = LIST_AT + usize::from(LIST_OFFSET) + GROWTH;
                for (place, team) in teams.iter().enumerate() {
                    spec_bytes[at + place * 2..at + place * 2 + 2].copy_from_slice(&team.to_be_bytes());
                }
                let len = u8::try_from(teams.len()).expect("few");
                spec_bytes[LEAGUE_COUNT_AT] = len;
                spec_bytes[CUP_COUNT_AT] = len;
                spec_bytes[TOURNAMENT_COUNT_AT] = len;
                (0, *spec_type)
            }
            Kind::Division(division, error) => {
                let teams = counted(*division).wrapping_add(*error);
                spec_bytes[LEAGUE_COUNT_AT + usize::from(*division) * DIVISION_STRIDE] = teams.cast_unsigned();
                (u16::from(*division), 0)
            }
            Kind::Cup(teams) => {
                spec_bytes[CUP_COUNT_AT] = teams.cast_unsigned();
                (0, 1)
            }
            Kind::Tournament(teams) => {
                spec_bytes[TOURNAMENT_COUNT_AT] = teams.cast_unsigned();
                (0, 2)
            }
        };
        spec_bytes[TYPE_AT] = spec_type;
        let spec = match &kind {
            Kind::Listed(_, teams) => Spec::Listed(teams),
            Kind::Division(division, error) => Spec::Division { file: FILE, division: *division, teams: i16::from(counted(*division).wrapping_add(*error)) },
            Kind::Cup(teams) => Spec::Cup { file: FILE, teams: i16::from(*teams) },
            Kind::Tournament(teams) => Spec::Tournament { file: FILE, teams: i16::from(*teams) },
        };
        let files = Files(world_files);
        let reader = TeamReader { files: &files, numbering: &numbering, game, auto_advance: false };
        let world = SelectionWorld { cup_weights: &cup_weights, tournament_weights: &tournament_weights, second_file: |_: u8| None };
        let selecting = Selecting { game, loaded, auto_advance };
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let mut ours = state.clone();
        let expected = match select_teams(&mut ours, (&reader, &world), spec, selecting, &mut rng) {
            Ok(numbers) => Ok(numbers),
            Err(SelectionError::Halt(code)) => Err(code),
            Err(error) => {
                prop_assert!(legitimate(error), "refused: {}", error);
                return Ok(());
            }
        };
        let theirs = oracle.select_competition_teams(&spec_bytes, index, (game_type, loaded, auto_advance));
        match (expected, theirs) {
            (Err(code), theirs) => prop_assert_eq!(theirs.map(|_| ()), Err(code), "the halt"),
            (Ok(numbers), Err(code)) => prop_assert!(false, "upstream halts with {:#06x}, ours selects {:x?}", code, numbers),
            (Ok(numbers), Ok((image, tournament))) => {
                let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
                let mut state_ours = TournamentState::from_image(&[0; STATE_LEN]);
                for (place, &team) in numbers.iter().enumerate() {
                    match spec_type {
                        0 => competition.set_league_team(place, team.to_be_bytes()),
                        1 => competition.set_cup_team(place, team.to_be_bytes()),
                        _ => state_ours.set_team(place, team.to_be_bytes()),
                    }
                }
                prop_assert_eq!(competition.image(), &*image, "the competition's list");
                prop_assert_eq!(state_ours.image(), &*tournament, "the tournament's list");
                let Generator { seed, xor_index, xor_key } = rng.secondary;
                prop_assert_eq!(oracle.rand2_state(), RandState { seed, xor_index, xor_key }, "the second generator");
                ours.scalars.seed_2 = seed;
                ours.scalars.rand_xor_index_2 = xor_index;
                ours.scalars.rand_xor_key_2 = xor_key;
                prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours, "the career after");
            }
        }
    }
}
