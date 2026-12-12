//! `openswos_core::career::season_end`'s Copa Libertadores against upstream's
//! src/career_copa.c: its qualification (`CopaQualification`: random sequences of countries, the
//! Copa's among others, now and then again, each its primary grid's champion and runner-up
//! random records) alike: the copy's list, the transfer market's pool, the teams qualified and
//! expected, each halt (a team twice in the pool); its slot's update
//! (`Career_UpdateCopaLibertadoresCompetitionSlot`, `update_copa`) alike, its copy's list the
//! record's seeds turned by the case, every other case the career's own (its slot prepared on
//! ours). World 1996-97's Copa, appended to the career index as the game's loader appends it.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use std::collections::BTreeMap;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::auto_advance::Shown;
use openswos_core::career::european_entries::{Entrants, EntrantsError, GRIDS, TMD_POOL};
use openswos_core::career::match_stats::Game;
use openswos_core::career::season_end::{
    CopaQualification, CopaWorld, SeasonEndError, expected_entrants, update_copa,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::tournament::TournamentState;
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_core::world::CompetitionRef;
use openswos_oracle::Oracle;
use season_harness::{
    CLUB, NONE, Ours, SEASONAL, Setting, WORLD, add_listed, compare, no_adjust, play_prepared,
    session_flags,
};

/// The pairs the Copa's copy's list holds (`teamSeedList[32]`).
const LIST: usize = 32;

/// The qualification's cases.
const CASES: usize = 40;

/// The slot's cases (every other the career's own).
const SLOT_CASES: usize = 8;

/// A country of none of the Copa's (England).
const OTHER: u8 = 8;

/// The Copa as World 1996-97 plays it.
fn copa_world() -> CopaWorld<'static> {
    let (contest, copa) = WORLD.copa().expect("World 1996-97's Copa");
    static COUNTRIES: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let countries = COUNTRIES.get_or_init(|| {
        WORLD
            .copa()
            .expect("the Copa")
            .1
            .countries
            .iter()
            .map(|country| country.0)
            .collect()
    });
    CopaWorld {
        contest: Some(contest),
        countries,
        expected: copa.entrants,
    }
}

/// Case `index`'s steps: the Copa's countries turned by the case, now and then one again or a
/// country of none of its, each its grid two records of their own teams (a team twice now and
/// then).
fn steps(index: usize) -> Vec<(u8, [[u8; RECORD_LEN]; 2])> {
    let copa = copa_world();
    let mut countries: Vec<u8> = copa.countries.to_vec();
    let len = countries.len();
    countries.rotate_left(index % len);
    if index % 3 == 1 {
        let first = countries[0];
        countries.insert(index % len, first);
    }
    if index % 4 == 2 {
        countries.insert(1, OTHER);
    }
    countries
        .iter()
        .enumerate()
        .map(|(step, &country)| {
            let record = |ordinal: u8| {
                let mut record = [0x11; RECORD_LEN];
                record[..2].copy_from_slice(&[country, ordinal]);
                record
            };
            let [ordinal, ..] = step.to_le_bytes();
            // A team twice in the pool now and then (the same records again).
            let ordinal = if index % 9 == 8 { 0 } else { ordinal };
            (country, [record(2 * ordinal), record(2 * ordinal + 1)])
        })
        .collect()
}

#[test]
fn the_copas_qualification_is_upstreams() {
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    let copa = copa_world();
    let contest = copa.contest.expect("its contest");
    let mut halted = 0;
    for index in 0..CASES {
        let mut team_lists = vec![Vec::new(); WORLD.career().len()];
        team_lists[contest] = vec![0; 2 * LIST];
        let steps = steps(index);
        // The whole pool's records, as a career holds them; now and then a step's champion in it
        // already (the pool's halt).
        let mut tmd = vec![[0; RECORD_LEN]; TMD_POOL];
        let in_pool = index % 5 == 4;
        if in_pool {
            tmd[0] = steps[steps.len() / 2].1[0];
        }
        let drawn = CareerState {
            scalars: CareerScalars {
                sel_team_number: CLUB,
                current_team_number: NONE,
                current_match_players: (0..32).collect(),
                tmd_team_count: u16::from(in_pool),
                ..CareerScalars::default()
            },
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams {
                tmd: tmd.into(),
                ..Teams::default()
            },
            contests: Contests {
                team_lists: team_lists.into(),
                ..Contests::default()
            },
            seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).expect("the career");
        let mut state = read(&mut oracle, &fields).expect("the career read");
        let mut entrants = Entrants {
            records: vec![[0; RECORD_LEN]; GRIDS],
            primary: [NONE; 9],
            secondary: [NONE; 3],
            tertiary: NONE,
        };
        oracle.set_european_entrants(&(
            entrants.records.clone(),
            entrants.primary,
            entrants.secondary,
            entrants.tertiary,
            [NONE; 3],
        ));
        let mut qualification = CopaQualification::prepare(&copa);
        let outcome = steps.iter().try_for_each(|(country, grid)| {
            entrants.records[..2].copy_from_slice(grid);
            qualification.process(&mut state, (&copa, &entrants), *country)
        });
        let theirs = oracle.copa_qualify(&steps);
        match outcome {
            Ok(()) => {
                let (qualified, expected) = theirs
                    .unwrap_or_else(|code| panic!("case {index}: upstream halts with {code:#06x}"));
                assert_eq!(
                    qualification.qualified(),
                    qualified,
                    "case {index}: qualified"
                );
                assert_eq!(expected_entrants(&copa), expected, "case {index}: expected");
                let theirs = read(&mut oracle, &fields).expect("the career read");
                assert_eq!(theirs, state, "case {index}: the career");
            }
            Err(SeasonEndError::Entrants(EntrantsError::Halt(code))) => {
                assert_eq!(theirs.err(), Some(code), "case {index}: upstream's halt");
                halted += 1;
            }
            Err(error) => panic!("case {index}: refused: {error}"),
        }
    }
    assert!(halted > 0 && halted < CASES, "{halted} of {CASES} halted");
}

/// The Copa's slot updated in case `index` on both sides, the career's own when `own` (its
/// slot prepared on ours), each side alike after.
fn check_slot(oracle: &mut Oracle, (index, own): (usize, bool)) {
    let world = &*WORLD;
    let copa = copa_world();
    let contest = copa.contest.expect("its contest");
    let Some(CompetitionRef::Tournament(record)) = world.career()[contest].competition else {
        panic!("the Copa a tournament");
    };
    let mut teams: Vec<u16> = world
        .tournament(record)
        .seeds
        .iter()
        .map(|seed| u16::from_be_bytes([seed.file.0, seed.ordinal.0]))
        .collect();
    let len = teams.len();
    teams.rotate_left(index % len);
    let mut files = BTreeMap::new();
    add_listed(&mut files, &teams);
    let mut team_lists = vec![Vec::new(); world.career().len()];
    let mut list: Vec<u8> = teams.iter().flat_map(|team| team.to_be_bytes()).collect();
    list.resize(2 * LIST, 0);
    team_lists[contest] = list;
    let setting = Setting {
        files,
        index,
        club: if own { teams[0] } else { CLUB },
        contests: Contests {
            team_lists: team_lists.into(),
            ..Contests::default()
        },
        adjust: no_adjust,
    };
    let prepare = |ours: &mut Ours<'_, '_>| {
        if !own {
            return;
        }
        let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        let mut tournament = TournamentState::default();
        let mut show = |_: &mut RunningCompetition, _: Shown| {};
        update_copa(
            &mut ours.state,
            (&mut competition, &mut tournament),
            (world, &copa, Pitch::Seasonal, false),
            (&mut *ours.play, &mut *ours.preparation),
            (ours.running, Game::Career),
            &mut show,
            &mut ours.rng,
        )
        .expect("the Copa's season");
        // Its slot, a tournament's: its state and its stage.
        let mut image = [0; SLOT_LEN];
        image[..2].copy_from_slice(&tournament.competition_type().to_le_bytes());
        let mut slot = SlotBuffer::from_image(&image);
        slot.store(&competition, &tournament);
        ours.state.scalars.euro_cups_competition_context = slot.image().to_vec();
        ours.state.park_selected();
    };
    let (outcome, played) = play_prepared(oracle, &setting, prepare, |ours| {
        let shown = &mut ours.shown;
        let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
        update_copa(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            (world, &copa, Pitch::Seasonal, own),
            (&mut *ours.play, &mut *ours.simulation),
            (ours.running, Game::Career),
            &mut show,
            &mut ours.rng,
        )
    });
    let id = format!("case {index}, own {own}");
    outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
    let flags = session_flags(season_harness::running(index));
    let advanced = oracle
        .update_copa((flags, SEASONAL), (contest, own))
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    compare(oracle, &id, played, advanced);
}

#[test]
fn the_copas_slot_updates_as_upstreams() {
    let mut oracle = Oracle::lock();
    for index in 0..SLOT_CASES {
        check_slot(&mut oracle, (index, index % 2 == 1));
    }
}
