//! `openswos_core::career::slot_cups::write_slot_cup` against upstream's src/world_cupd.c
//! `build_tie` and `build_cup64` writes (the career's functions they call, upstream's own, on a
//! record built as `make_record` and `make_cup64` build it over `_div1Playoffs`' header): a
//! career of England's league (its club one of its top division's, of a synthetic team file),
//! the league set into its slot, then a world's cup's tie of two English clubs written into the
//! play-offs' slot (the career club's or another's, hosting or not, one leg or two, of England
//! or of no country, continental or not), or a cup of 64 English clubs from its round of 64 into
//! the league cup's slot, the slot empty or holding it already (its entries retired): the
//! competition, the tournament's state, the career (its slots, its calendar, its
//! selection, its season's row) and both generators after alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use std::sync::LazyLock;

use openswos_career_save_resource::SeasonInformation;
use openswos_common::TeamFileNumber;
use openswos_competitions_json_resource::SymbolId;
use openswos_core::career::european_entries::TMD_POOL;
use openswos_core::career::from_record::{FromRecord, RecordStart};
use openswos_core::career::match_stats::Game;
use openswos_core::career::season_start::{SlotStart, StartPlay, set_slot};
use openswos_core::career::selection::{SELECTED_TEAMS, Spec};
use openswos_core::career::slot_cups::{SlotCupError, write_slot_cup};
use openswos_core::career::slots::CareerSlot;
use openswos_core::career::state::Contests;
use openswos_core::competition::league::WorldDivision;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::slot_cup::{ONE_MATCH_PENALTIES, SlotCup, TWO_LEGS_PENALTIES};
use openswos_core::competition::slot_cups::SlotBuild;
use openswos_core::competition::start::Pitch;
use openswos_core::sim::RECORD_LEN;
use openswos_core::world::{CompetitionRef, Source, TableContent, World};
use openswos_oracle::Oracle;
use openswos_oracle::level_cup::CupDRecord;
use openswos_oracle::rng::RandState;
use openswos_rng::Generator;
use openswos_test_utils::world_1996_97_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use openswos_world_rules_resource::SimulatedCups;
use season_harness::{
    ORDINAL_OFFSET, Ours, Setting, WORLD, compare, files_of, no_adjust, play_prepared,
};

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// England's team file.
const ENGLAND: u8 = 8;

/// The cases.
const CASES: usize = 8;

/// The clubs of the top division the cases' clubs are among.
const CLUBS: usize = 20;

/// England's clubs of the synthetic file a cup of 64 draws from (its four divisions').
const FILE_CLUBS: usize = 92;

/// A cup of 64's clubs.
const CUP_OF_64: usize = 64;

/// A cup of 64's rounds (64 to the final).
const CUP_OF_64_ROUNDS: usize = 6;

/// An offer accepted (none to come).
const ACCEPTED: u16 = 0;

/// The first case whose slot holds its build already.
const REWRITTEN: usize = 4;

/// A world's cups' competition ids (World 2026-27's level cup's tie and its rest, its Super
/// Cups', its first season's cup's).
const COMP_IDS: [u8; 3] = [201, 249, 250];

/// The first season's cup's competition id, upstream's continental one (`COMPID_ic2026`; the
/// Super Cups' is only for the UEFA Super Cup's tie, none here).
const CONTINENTAL_ID: u8 = 250;

/// The level cup's rest's competition id.
const CUP_OF_64_ID: u8 = 202;

/// A tie's weeks, one leg's and two's (World 2026-27's level cup's rounds').
const TIE_WEEKS: [[u8; 2]; 2] = [[61, 61], [100, 104]];

/// A cup of 64's first and last weeks.
const CUP_OF_64_WEEKS: [u8; 2] = [61, 120];

/// A slot's cup's record's flags upstream writes (`isPlayoff`, `reserved1`, `reserved2`,
/// `seedReorderFlag`).
const RECORD_FLAGS: [i8; 4] = [0, 15, 21, 1];

/// A slot's cup's record's away goals and rounds' captions' base.
const RECORD_HEADER: [i8; 2] = [0, 1];

/// A record's round rules.
const RECORD_ROUNDS: usize = 6;

/// The play-offs' slot's index and the league cup's.
const PLAY_OFFS_SLOT: u16 = 4;

/// See [`PLAY_OFFS_SLOT`].
const LEAGUE_CUP_SLOT: u16 = 2;

/// World 1996-97 naming `_div1Playoffs` the header its slots' cups' records are written over
/// (World 2026-27's `slot_header`).
static SLOT_WORLD: LazyLock<World> = LazyLock::new(|| {
    let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    files
        .insert(
            "WORLD.ini",
            b"tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n".to_vec(),
        )
        .expect("a safe path");
    let mut opened = WorldPackage::from_files(&files).expect("the package opens");
    opened.package.rules.simulated_cups = Some(SimulatedCups {
        level_cup: None,
        first_season_cup: None,
        slot_header: Some(SymbolId("_div1Playoffs".to_owned())),
    });
    World::from_package(&opened.package).expect("a valid world")
});

/// The club of case `index`: one of the top division's.
fn club_of(index: usize) -> u16 {
    let ordinal = u8::try_from(index * 7 % CLUBS).expect("a club") + ORDINAL_OFFSET;
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// England's club of the synthetic file at `place`.
fn english(place: usize) -> u16 {
    let ordinal = u8::try_from(place).expect("a club") + ORDINAL_OFFSET;
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// England's league.
fn english_league() -> openswos_core::world::LeagueRef {
    let table = WORLD
        .country_tables()
        .iter()
        .find(|table| table.number == TeamFileNumber(ENGLAND))
        .expect("England's table");
    let TableContent::Own { leagues, .. } = &table.content else {
        panic!("a country's table");
    };
    leagues[0]
}

/// The build of case `index`: a tie into the play-offs' slot (its clubs the career club and
/// another, either hosting, or two others; one leg or two; of England or of no country), or every
/// fourth a cup of 64 into the league cup's slot.
fn build_of(index: usize) -> SlotBuild {
    let club = club_of(index);
    if index % 4 == 3 {
        let teams: Vec<u16> = (0..CUP_OF_64)
            .map(|at| english((at * 3 + index) % FILE_CLUBS))
            .collect();
        let round_rules = (0..CUP_OF_64_ROUNDS)
            .map(|round| {
                if round.is_multiple_of(2) {
                    TWO_LEGS_PENALTIES
                } else {
                    ONE_MATCH_PENALTIES
                }
            })
            .collect();
        return SlotBuild::LeagueCup(SlotCup {
            comp_id: CUP_OF_64_ID,
            team_number: ENGLAND.cast_signed(),
            weeks: CUP_OF_64_WEEKS,
            round_rules,
            names: [
                "COPPA ITALIA SERIE D".to_owned(),
                "COPPA SERIE D".to_owned(),
            ],
            teams,
            continental: false,
        });
    }
    let other = english((index * 11 + 3) % FILE_CLUBS);
    let teams = match index % 3 {
        0 => vec![club, other],
        1 => vec![other, club],
        _ => vec![other, english((index * 5 + 40) % FILE_CLUBS)],
    };
    let legs = index % 2;
    let comp_id = COMP_IDS[index % COMP_IDS.len()];
    SlotBuild::PlayOffs(SlotCup {
        comp_id,
        team_number: if index.is_multiple_of(2) {
            ENGLAND.cast_signed()
        } else {
            -1
        },
        weeks: TIE_WEEKS[legs],
        round_rules: vec![if legs == 1 {
            TWO_LEGS_PENALTIES
        } else {
            ONE_MATCH_PENALTIES
        }],
        names: ["SUPERCOPPA ITALIANA".to_owned(), "SUPERCOPPA".to_owned()],
        teams,
        continental: comp_id == CONTINENTAL_ID,
    })
}

/// A slot's cup as upstream's record states it (`make_record`'s, `make_cup64`'s fields).
fn record(cup: &SlotCup) -> CupDRecord {
    let mut round_rules = [0i8; RECORD_ROUNDS];
    for (rule, &ours) in round_rules.iter_mut().zip(&cup.round_rules) {
        *rule = ours.cast_signed();
    }
    let [away_goals, round_names] = RECORD_HEADER;
    CupDRecord {
        comp_id: cup.comp_id,
        team_number: cup.team_number,
        weeks: cup.weeks.map(u8::cast_signed),
        flags: RECORD_FLAGS,
        header: [
            i8::try_from(cup.teams.len()).expect("64 clubs at most"),
            away_goals,
            round_names,
        ],
        round_rules,
        names: cup.names.clone().map(String::into_bytes),
        clubs: cup.teams.clone(),
    }
}

/// The career of case `index` prepared on ours: the season shown, the records upstream holds,
/// no offer to come, its slots empty, no team selected or team file loaded, no calendar; then
/// England's league set into the league's slot; from case [`REWRITTEN`] on, `build` written once
/// already, the calendar's current entry its last (the slot's earlier entries retired again).
fn prepare(ours: &mut Ours<'_, '_>, index: usize, build: &SlotBuild) {
    let showing = u16::try_from(index).expect("a season");
    ours.simulation.session.day.season = showing;
    ours.preparation.session.day.season = showing;
    ours.state.seasons = vec![SeasonInformation::default(); ROWS];
    ours.state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL];
    ours.state.teams.parked.records = vec![[0; RECORD_LEN]; SELECTED_TEAMS];
    ours.state.teams.file = None;
    let scalars = &mut ours.state.scalars;
    scalars.current_season_showing = showing;
    scalars.current_division_index = 0;
    scalars.team_no_offer_accepted = ACCEPTED;
    scalars.num_selected_teams_inner = 0;
    scalars.team_selection_key_cache_count = 0;
    for slot in [
        CareerSlot::Primary,
        CareerSlot::Secondary,
        CareerSlot::Tertiary,
        CareerSlot::EuroCups,
        CareerSlot::Diy,
    ] {
        slot.store(&mut ours.state, &SlotBuffer::from_image(&[0; SLOT_LEN]));
    }
    let league = english_league();
    let league_record = &WORLD.league(league).record;
    let resolved =
        WorldDivision::resolve(&WORLD, CompetitionRef::League(league), Source::Record, 0)
            .expect("the division");
    let start = resolved.start(Pitch::Seasonal);
    let from = FromRecord {
        start: RecordStart::Division(&start),
        spec: Spec::Division {
            file: league_record.comp.team_number.byte(),
            division: 0,
            teams: i16::from(league_record.divisions[0].teams.byte().cast_signed()),
        },
        comp_id: league_record.comp.comp_id.byte(),
    };
    let none = |_: &RunningCompetition| false;
    let mut play = StartPlay {
        play: &mut *ours.play,
        cups: &[],
        friendly: &none,
    };
    set_slot(
        &mut ours.state,
        (&mut ours.competition, &mut ours.tournament),
        &SlotStart {
            slot: CareerSlot::Primary,
            record: &from,
            division: 0,
            selected: false,
            state_contest: false,
        },
        (&mut play, Game::Career),
        &mut ours.rng,
    )
    .expect("England's league set");
    if index >= REWRITTEN {
        write_on_ours(ours, build).expect("written once");
        let scalars = &mut ours.state.scalars;
        scalars.team_selection_key_cache_index =
            scalars.team_selection_key_cache_count.saturating_sub(1);
    }
}

/// `build` written on ours.
fn write_on_ours(ours: &mut Ours<'_, '_>, build: &SlotBuild) -> Result<(), SlotCupError> {
    let none = |_: &RunningCompetition| false;
    let mut play = StartPlay {
        play: &mut *ours.play,
        cups: &[],
        friendly: &none,
    };
    write_slot_cup(
        &mut ours.state,
        (&mut ours.competition, &mut ours.tournament),
        (&SLOT_WORLD, Pitch::Seasonal),
        (&mut play, ours.running, Game::Career),
        build,
        &mut ours.rng,
    )
}

/// Upstream's first generator as ours starts (the harness sets the second).
fn reset_primary(oracle: &mut Oracle) {
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = Generator::default();
    oracle.set_rand_state(RandState {
        seed,
        xor_index,
        xor_key,
    });
}

#[test]
fn a_world_s_cup_is_written_into_its_slot_as_upstream_s() {
    let mut oracle = Oracle::lock();
    for index in 0..CASES {
        let build = build_of(index);
        let setting = Setting {
            files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
            index,
            club: club_of(index),
            contests: Contests::default(),
            adjust: no_adjust,
        };
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting,
            |ours| prepare(ours, index, &build),
            |ours| write_on_ours(ours, &build),
        );
        let id = format!("case {index}");
        outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let (cup, slot) = match &build {
            SlotBuild::PlayOffs(cup) => (cup, PLAY_OFFS_SLOT),
            SlotBuild::LeagueCup(cup) => (cup, LEAGUE_CUP_SLOT),
        };
        assert_eq!(
            played.state.scalars.competition_slot_updated_flag, 1,
            "{id}"
        );
        let advanced = oracle
            .career_slot_cup(&record(cup), slot)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        let primary = played.rng.primary;
        compare(&mut oracle, &id, played, advanced);
        assert_eq!(
            oracle.rand_state(),
            RandState {
                seed: primary.seed,
                xor_index: primary.xor_index,
                xor_key: primary.xor_key,
            },
            "{id}: the first generator"
        );
    }
}
