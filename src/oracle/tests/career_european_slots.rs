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

use openswos_core::career::auto_advance::Shown;
use openswos_core::career::from_record::FromRecordError;
use openswos_core::career::match_stats::Game;
use openswos_core::career::season_end::{EuropeanSlot, SeasonEndError, update_european_cup};
use openswos_core::career::selection::SelectionError;
use openswos_core::career::state::Contests;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::tournament::TournamentState;
use openswos_core::world::CompetitionRef;
use openswos_oracle::Oracle;
use season_harness::{
    CLUB, Ours, SEASONAL, Setting, WORLD, add_listed, compare, no_adjust, play_prepared,
    session_flags,
};

/// The European cups: their places among them, the career contests they are played in.
const CUPS: [(u8, usize); 3] = [(0, 0), (1, 1), (2, 2)];

/// The cases a cup is checked in (every other the career's own).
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

/// Cup `cup` (played in career contest `contest`) updated in case `index` on both sides, the
/// career's own when `own` (its slot prepared on ours: its copy advanced, its image in the
/// European cups' slot, its selection parked; the club among its teams), each side alike
/// after: whether ours updated it (not refused).
fn check(oracle: &mut Oracle, (cup, contest): (u8, usize), (index, own): (usize, bool)) -> bool {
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
        club: if own || index % 3 == 1 {
            teams[index % teams.len()]
        } else {
            CLUB
        },
        contests: Contests {
            team_lists: team_lists.into(),
            ..Contests::default()
        },
        adjust: no_adjust,
    };
    let slot = EuropeanSlot {
        world,
        contest,
        cup: usize::from(cup),
        pitch: Pitch::Seasonal,
        own,
    };
    let prepare = |ours: &mut Ours<'_, '_>| {
        if !own {
            return;
        }
        let auto = EuropeanSlot { own: false, ..slot };
        let mut entrants = ours.entrants.clone();
        let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        let mut tournament = TournamentState::default();
        let mut show = |_: &mut RunningCompetition, _: Shown| {};
        update_european_cup(
            &mut ours.state,
            (&mut competition, &mut tournament),
            (&auto, &mut entrants),
            (&mut *ours.play, &mut *ours.preparation),
            (ours.running, Game::Career),
            &mut show,
            &mut ours.rng,
        )
        .expect("the cup's season");
        // Its slot of its record's kind: a tournament's its state and its stage, a cup's its
        // image.
        let mut image = [0; SLOT_LEN];
        if matches!(
            world.career()[contest].competition,
            Some(CompetitionRef::Tournament(_))
        ) {
            image[..2].copy_from_slice(&tournament.competition_type().to_le_bytes());
        }
        let mut buffer = SlotBuffer::from_image(&image);
        buffer.store(&competition, &tournament);
        ours.state.scalars.euro_cups_competition_context = buffer.image().to_vec();
        ours.state.park_selected();
    };
    let (outcome, played) = play_prepared(oracle, &setting, prepare, |ours| {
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
    let id = format!("cup {cup}, case {index}, own {own}");
    if let Err(error) = outcome {
        assert!(legitimate(&error), "{id}: refused: {error}");
        return false;
    }
    let flags = session_flags(season_harness::running(index));
    let advanced = oracle
        .update_european_slot(cup, (flags, SEASONAL), own.then_some(contest))
        .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    compare(oracle, &id, played, advanced);
    true
}

#[test]
fn the_european_cups_slots_update_as_upstreams() {
    let mut oracle = Oracle::lock();
    for (cup, contest) in CUPS {
        let updated = (0..CASES)
            .filter(|&index| check(&mut oracle, (cup, contest), (index, index % 2 == 1)))
            .count();
        assert!(
            updated > CASES / 2,
            "cup {cup}: {updated} of {CASES} updated"
        );
    }
}
