//! `openswos_core::career::season_end::update_championship` and `update_world_cup` against
//! upstream's src/career_eurocups.c `Career_UpdateEuropeanChampionshipCompetitions` and
//! `Career_UpdateWorldCupCompetitions`: a national coach's finals' season of World 1996-97, none
//! of its qualifiers the career's own, each qualifier's career copy advanced on both sides as a
//! loaded career's (an advance of the career now and then), its teams its copy's list
//! (synthetic national teams' files), the World Cup's host the primary slot's winner now and
//! then: the finals' copies' lists, the competition, the tournament's state, the menus shown,
//! the career and the second generator after alike; out of a finals' season, nothing. Cases
//! ours refuses (a draw of no team left: upstream draws forever) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use std::collections::BTreeMap;

use openswos_career_save_resource::CareerScalars;
use openswos_core::career::from_record::FromRecordError;
use openswos_core::career::match_stats::Game;
use openswos_core::career::season_end::{
    Finals, NationalEnd, Qualifier, SeasonEndError, update_championship, update_world_cup,
};
use openswos_core::career::selection::SelectionError;
use openswos_core::career::state::Contests;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::slot::SLOT_LEN;
use openswos_core::competition::start::Pitch;
use openswos_oracle::Oracle;
use season_harness::{
    CLUB, SEASONAL, Setting, WORLD, add_listed, compare, play_case, session_flags,
};

/// The European Championship's finals' copy's career contest, its eight groups' and the teams
/// each qualifies (upstream's `Career_UpdateEuropeanChampionshipCompetitions` list).
const CHAMPIONSHIP: (usize, [Qualifier; 8]) = (
    6,
    [
        Qualifier {
            contest: 7,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 8,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 9,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 10,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 11,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 12,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 13,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 14,
            places: 1,
            counted: None,
        },
    ],
);

/// The World Cup's finals' copy's career contest, its qualifiers' and the teams each qualifies
/// (upstream's `Career_UpdateWorldCupCompetitions` list: eight groups, five regions).
const WORLD_CUP: (usize, [Qualifier; 13]) = (
    20,
    [
        Qualifier {
            contest: 21,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 22,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 23,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 24,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 25,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 26,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 27,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 28,
            places: 2,
            counted: Some(0),
        },
        Qualifier {
            contest: 29,
            places: 3,
            counted: None,
        },
        Qualifier {
            contest: 30,
            places: 4,
            counted: None,
        },
        Qualifier {
            contest: 31,
            places: 5,
            counted: None,
        },
        Qualifier {
            contest: 32,
            places: 2,
            counted: None,
        },
        Qualifier {
            contest: 33,
            places: 1,
            counted: Some(1),
        },
    ],
);

/// The national teams' first file the qualifiers' teams are of.
const NATIONAL_FILE: u8 = 0x50;

/// The teams a qualifier's copy lists (a region's tournament's first stage's at most).
const LISTED: u8 = 32;

/// The qualifiers whose teams one file holds.
const PER_FILE: u8 = 7;

/// The counts of teams the career keeps for two qualifiers (`Contests::dynamic`).
const COUNTED: [u8; 3] = [4, 6, 2];

/// The pairs a finals' copy's list holds.
const FINALS_LIST: usize = 32;

/// The seasons' flags: the championship's finals, the World Cup's, its host the primary slot's
/// winner (`_someTeamFlags`).
const FLAGS: [u8; 4] = [0x01, 0x40, 0xC0, 0x00];

/// A tournament header's winner's offset in a slot (its tournament's state first).
const WINNER_AT: usize = 62;

/// The primary slot's winner, a national team.
const WINNER: u16 = 0x5021;

/// The championship's qualified team, the World Cup's host.
const QUALIFIED: [u16; 2] = [0x5030, 0x5031];

/// Whether ours refuses for a reason upstream draws on forever for.
fn legitimate(error: &SeasonEndError) -> bool {
    matches!(
        error,
        SeasonEndError::Advance(FromRecordError::Selection(SelectionError::NoTeams))
    )
}

/// The scalars of case `index`: its season's flags, a loaded career's, the qualified team, the
/// host, the primary slot's winner.
fn adjust(scalars: &mut CareerScalars, index: usize) {
    scalars.some_team_flags = FLAGS[index % FLAGS.len()];
    // A loaded career's, as the oracle's calls run (its flag kept when nothing advances).
    scalars.career_loaded_flag = 1;
    [
        scalars.euro_championship_qual_team,
        scalars.world_cup_host_team,
    ] = QUALIFIED;
    let mut slot = vec![0; SLOT_LEN];
    slot[WINNER_AT..WINNER_AT + 2].copy_from_slice(&WINNER.to_le_bytes());
    scalars.primary_competition_context = slot;
}

/// The contests' lists of case `index`: each qualifier's its own national teams (turned by the
/// case; seven qualifiers' a file), each finals' copy's as many pairs as it holds; their files.
fn contests(index: usize) -> (Contests, BTreeMap<u8, season_harness::FileClubs>) {
    let mut team_lists = vec![Vec::new(); WORLD.career().len()];
    let mut files = BTreeMap::new();
    let qualifiers = CHAMPIONSHIP.1.iter().chain(&WORLD_CUP.1);
    for (at, qualifier) in qualifiers.enumerate() {
        let at = u8::try_from(at).expect("few");
        let file = NATIONAL_FILE + at / PER_FILE;
        let first = at % PER_FILE * LISTED;
        let mut teams: Vec<u16> = (0..LISTED)
            .map(|place| u16::from_be_bytes([file, first + place]))
            .collect();
        teams.rotate_left(index % usize::from(LISTED));
        add_listed(&mut files, &teams);
        team_lists[qualifier.contest] = teams.iter().flat_map(|team| team.to_be_bytes()).collect();
    }
    for finals in [CHAMPIONSHIP.0, WORLD_CUP.0] {
        team_lists[finals] = vec![0; 2 * FINALS_LIST];
    }
    (
        Contests {
            team_lists,
            // The grouped region's last World Cup group's teams, Oceania's.
            dynamic: [
                COUNTED[index % COUNTED.len()],
                COUNTED[(index + 1) % COUNTED.len()],
            ],
            ..Contests::default()
        },
        files,
    )
}

/// Case `index` of `call` (0 the championship's, 1 the World Cup's) on both sides, each side
/// alike after: whether ours updated it (not refused).
fn check(oracle: &mut Oracle, call: u8, index: usize) -> bool {
    let world = &*WORLD;
    let (contests, files) = contests(index);
    let setting = Setting {
        files,
        index,
        club: CLUB,
        contests,
        adjust,
    };
    let end = NationalEnd {
        world,
        championship: Finals {
            contest: CHAMPIONSHIP.0,
            qualifiers: &CHAMPIONSHIP.1,
        },
        world_cup: Finals {
            contest: WORLD_CUP.0,
            qualifiers: &WORLD_CUP.1,
        },
        pitch: Pitch::Seasonal,
    };
    let (outcome, played) = play_case(oracle, &setting, |ours| {
        let shown = &mut ours.shown;
        let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
        let update = if call == 0 {
            update_championship
        } else {
            update_world_cup
        };
        update(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            &end,
            (&mut *ours.play, &mut *ours.simulation),
            (ours.running, Game::Career),
            &mut show,
            &mut ours.rng,
        )
    });
    let id = format!("call {call}, case {index}");
    if let Err(error) = outcome {
        assert!(legitimate(&error), "{id}: refused: {error}");
        return false;
    }
    let flags = session_flags(season_harness::running(index));
    let advanced = oracle
        .update_national(call, (flags, SEASONAL))
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    compare(oracle, &id, played, advanced);
    true
}

#[test]
fn the_finals_qualifiers_update_as_upstreams() {
    let mut oracle = Oracle::lock();
    for call in 0..2 {
        let updated = (0..2 * FLAGS.len())
            .filter(|&index| check(&mut oracle, call, index))
            .count();
        assert!(updated > FLAGS.len(), "call {call}: {updated} updated");
    }
}
