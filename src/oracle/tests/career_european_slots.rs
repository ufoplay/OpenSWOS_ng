//! `openswos_core::career::season_end::update_european_cup` against upstream's
//! src/career_eurocups.c `Career_UpdateEuroCupCompetitionSlot`,
//! `Career_UpdateCupWinnersCupCompetitionSlot` and `Career_UpdateUefaCupCompetitionSlot`: each
//! European cup of World 1996-97, not the career's own, advanced on both sides from its career
//! copy as a loaded career's (an advance of the career now and then), its teams its copy's list
//! (the record's seeds turned by the case, their files synthetic), the club outside it or among
//! its teams: the competition, the tournament's state, the menus shown, the title holder in the
//! qualified teams' caches, the career and the second generator after alike. Cases ours refuses
//! (a draw of no team left: upstream draws forever) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use std::collections::BTreeMap;

use openswos_core::career::from_record::FromRecordError;
use openswos_core::career::match_stats::Game;
use openswos_core::career::season_end::{EuropeanSlot, SeasonEndError, update_european_cup};
use openswos_core::career::selection::SelectionError;
use openswos_core::career::state::Contests;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::start::Pitch;
use openswos_core::world::CompetitionRef;
use openswos_oracle::Oracle;
use season_harness::{
    CLUB, SEASONAL, Setting, WORLD, add_listed, compare, no_adjust, play_case, session_flags,
};

/// The European cups: their places among them, the career contests they are played in.
const CUPS: [(u8, usize); 3] = [(0, 0), (1, 1), (2, 2)];

/// The cases a cup is checked in.
const CASES: usize = 12;

/// Whether ours refuses for a reason upstream draws on forever for.
fn legitimate(error: &SeasonEndError) -> bool {
    matches!(
        error,
        SeasonEndError::Advance(FromRecordError::Selection(SelectionError::NoTeams))
    )
}

/// The teams of career contest `contest`'s record's seeds, turned by `turn`.
fn seeds(contest: usize, turn: usize) -> Vec<u16> {
    let world = &*WORLD;
    let competition = world.career()[contest]
        .competition
        .expect("a European cup's contest");
    let seeds = match competition {
        CompetitionRef::Cup(cup) => &world.cup(cup).seeds,
        CompetitionRef::Tournament(tournament) => &world.tournament(tournament).seeds,
        CompetitionRef::League(_) | CompetitionRef::Playoff(_) => {
            panic!("a European cup is a cup or a tournament")
        }
    };
    let mut teams: Vec<u16> = seeds
        .iter()
        .map(|seed| u16::from_be_bytes([seed.file.0, seed.ordinal.0]))
        .collect();
    let len = teams.len();
    teams.rotate_left(turn % len.max(1));
    teams
}

/// Cup `cup` (played in career contest `contest`) updated in case `index` on both sides,
/// each side alike after: whether ours updated it (not refused).
fn check(oracle: &mut Oracle, (cup, contest): (u8, usize), index: usize) -> bool {
    let world = &*WORLD;
    let teams = seeds(contest, index);
    let mut files = BTreeMap::new();
    add_listed(&mut files, &teams);
    let mut team_lists = vec![Vec::new(); world.career().len()];
    team_lists[contest] = teams.iter().flat_map(|team| team.to_be_bytes()).collect();
    let setting = Setting {
        files,
        index,
        // Now and then the club among the cup's teams.
        club: if index % 3 == 1 {
            teams[index % teams.len()]
        } else {
            CLUB
        },
        contests: Contests {
            team_lists,
            ..Contests::default()
        },
        adjust: no_adjust,
    };
    let slot = EuropeanSlot {
        world,
        contest,
        cup: usize::from(cup),
        pitch: Pitch::Seasonal,
    };
    let (outcome, played) = play_case(oracle, &setting, |ours| {
        let shown = &mut ours.shown;
        let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
        update_european_cup(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            (&slot, &mut ours.entrants),
            (&mut *ours.play, &mut *ours.simulation),
            (ours.running, Game::Career),
            &mut show,
            &mut ours.rng,
        )
    });
    let id = format!("cup {cup}, case {index}");
    if let Err(error) = outcome {
        assert!(legitimate(&error), "{id}: refused: {error}");
        return false;
    }
    let flags = session_flags(season_harness::running(index));
    let advanced = oracle
        .update_european_slot(cup, (flags, SEASONAL))
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    compare(oracle, &id, played, advanced);
    true
}

#[test]
fn the_european_cups_slots_update_as_upstreams() {
    let mut oracle = Oracle::lock();
    for (cup, contest) in CUPS {
        let updated = (0..CASES)
            .filter(|&index| check(&mut oracle, (cup, contest), index))
            .count();
        assert!(
            updated > CASES / 2,
            "cup {cup}: {updated} of {CASES} updated"
        );
    }
}
