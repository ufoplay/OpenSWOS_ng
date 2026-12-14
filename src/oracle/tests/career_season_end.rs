//! `openswos_core::career::season_end::end_country` against upstream's src/career_season.c
//! `Career_ProcessCompetitionForNextSeason`: each country of World 1996-97's season end, none
//! of its competitions the career's own, advanced on both sides as a loaded career's (an advance
//! of the career now and then), its clubs from a synthetic team file of its league's divisions
//! (the listed cups' teams' files besides), its matches simulated (upstream's loader the career's
//! held teams): the last competition advanced, the tournament's state, the menus shown, the
//! qualified teams' caches, the scratch, the competitions' finishes told, the career and the
//! second generator after alike; each halt alike. Countries ours refuses (a draw of no team
//! left: upstream draws forever) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use std::collections::BTreeMap;

use openswos_common::{BugFixes, TeamFileNumber};
use openswos_core::career::european_entries::{Entrants, PRIMARY};
use openswos_core::career::from_record::FromRecordError;
use openswos_core::career::match_stats::Game;
use openswos_core::career::season_end::{
    CountryEnd, EndRecords, Finished, FinishedKind, Own, SeasonEndComponents, SeasonEndError,
    end_country,
};
use openswos_core::career::season_scratch::{GLOBAL_TEAM_NUMBERS, Scratch, ScratchError};
use openswos_core::career::selection::SelectionError;
use openswos_core::career::state::{Contests, NONE};
use openswos_core::career::uefa_qualifying::{Filled, UefaQualifyingError};
use openswos_core::competition::league::PlayError;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::start::Pitch;
use openswos_core::competition::table::TableTeams;
use openswos_core::sim::{RECORD_LEN, record_number};
use openswos_oracle::Oracle;
use season_harness::{
    CLUB, FileClubs, ORDINAL_OFFSET, SEASONAL, Setting, WORLD, compare, files_of, no_adjust,
    play_case, session_flags,
};

/// England.
const ENGLAND: TeamFileNumber = TeamFileNumber(8);

/// England's cases: the club outside its league, its top division's first, each time another
/// of its second division's.
const ENGLAND_CASES: usize = 36;

/// Upstream's halt for a scratch whose moves sum to something.
const SCRATCH_SUM: u16 = 0x4444;

/// The components of World 1996-97: none, but the finishes told recorded.
#[derive(Default)]
struct Recorded {
    /// The finishes told, in order.
    finished: Vec<Finished>,
}

impl SeasonEndComponents for Recorded {
    fn begin(&mut self, _: &mut openswos_core::career::state::CareerState) {}

    fn keep_table(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &RunningCompetition,
        _: &dyn TableTeams,
        _: u16,
    ) -> Result<(), PlayError> {
        Ok(())
    }

    fn competition_finished(&mut self, finished: Finished) {
        self.finished.push(finished);
    }

    fn restore_early_table(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &mut RunningCompetition,
        _: &dyn TableTeams,
        _: u16,
    ) -> Result<(), PlayError> {
        Ok(())
    }

    fn table_ended(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: TeamFileNumber,
    ) {
    }

    fn cup_ended(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: TeamFileNumber,
        _: (u16, u16),
    ) {
    }

    fn decide(
        &mut self,
        _: TeamFileNumber,
        _: (
            &mut openswos_core::career::state::CareerState,
            &mut openswos_core::career::european_entries::Entrants,
        ),
        _: &mut [u8],
        _: bool,
    ) -> Result<(), openswos_core::competition::league_playoffs::season_end::DecideError> {
        Ok(())
    }

    fn holders_ended(&mut self, _: &mut openswos_core::career::state::CareerState, _: [u16; 3]) {}

    fn uefa_keep_table(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &openswos_core::competition::running::RunningCompetition,
        _: bool,
    ) -> Result<(), openswos_core::career::european_entries::EntrantsError> {
        Ok(())
    }

    fn uefa_country(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &[[u8; RECORD_LEN]],
        _: [u16; 3],
    ) -> Result<(), UefaQualifyingError> {
        Ok(())
    }

    fn uefa_fill(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: [u16; 3],
        _: Option<u16>,
    ) -> Result<Filled, UefaQualifyingError> {
        Ok(Filled::default())
    }

    fn uefa_post(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
    ) -> Vec<[u8; RECORD_LEN]> {
        Vec::new()
    }

    fn continental_country(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &[[u8; RECORD_LEN]],
    ) {
    }

    fn continental_season_end(
        &mut self,
        _: &mut openswos_core::career::state::CareerState,
        _: &openswos_core::career::european_entries::Entrants,
    ) {
    }

    fn cups_season_ended(&mut self, _: &mut openswos_core::career::state::CareerState) {}
}

/// A finish's kind as upstream tells it (`MODCOMP_*`).
fn kind_code(kind: FinishedKind) -> u8 {
    match kind {
        FinishedKind::League => 0,
        FinishedKind::SecondCup => 2,
        FinishedKind::ThirdCup => 3,
        FinishedKind::Continental => 4,
    }
}

/// Whether ours refuses for a reason upstream draws on forever for.
fn legitimate(error: &SeasonEndError) -> bool {
    matches!(
        error,
        SeasonEndError::Advance(FromRecordError::Selection(SelectionError::NoTeams))
    )
}

/// The career club of case `index`: of no file the competitions list; its league file's top
/// division's first club; its second division's first (playing in the league, its play-offs
/// now and then).
fn club_of(files: &BTreeMap<u8, FileClubs>, index: usize) -> u16 {
    let league = files.iter().find_map(|(&file, clubs)| match clubs {
        FileClubs::Divisions(counts) => Some((file, counts)),
        FileClubs::Listed(_) | FileClubs::Records(_) => None,
    });
    match (index % 3, league) {
        (1, Some((file, _))) => u16::from_be_bytes([file, ORDINAL_OFFSET]),
        (2, Some((file, counts))) if counts.len() > 1 && counts[1] > 0 => {
            // Each time another of the second division's (its play-offs' now and then).
            let [place, ..] = (index / 3 % usize::from(counts[1])).to_le_bytes();
            u16::from_be_bytes([
                file,
                ORDINAL_OFFSET.wrapping_add(counts[0]).wrapping_add(place),
            ])
        }
        _ => CLUB,
    }
}

/// How a country's season end went on both sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    /// Each side alike after.
    Alike,
    /// Each side halted alike, with this reason.
    Halted(u16),
    /// Ours refused.
    Refused,
}

/// Country `country` (the `index`th) ended on both sides, the scratch `moves` before, each
/// side alike after.
fn check(oracle: &mut Oracle, (country, index): (TeamFileNumber, usize), moves: &[u8]) -> Ended {
    let world = &*WORLD;
    let files = files_of(world, country);
    let setting = Setting {
        club: club_of(&files, index),
        files,
        index,
        contests: Contests::default(),
        adjust: no_adjust,
    };
    let mut scratch = Scratch {
        moves: moves.to_vec(),
    };
    let mut components = Recorded::default();
    let end = CountryEnd {
        world,
        country,
        pitch: Pitch::Seasonal,
        own: Own::default(),
        fixes: BugFixes::UPSTREAM_RIGS,
    };
    let (outcome, played) = play_case(oracle, &setting, |ours| {
        let shown = &mut ours.shown;
        let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
        end_country(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            (
                &end,
                EndRecords {
                    entrants: &mut ours.entrants,
                    scratch: &mut scratch,
                },
            ),
            (&mut *ours.play, &mut *ours.simulation, &mut components),
            (ours.running, Game::Career),
            &mut show,
            &mut ours.rng,
        )
    });
    let id = format!("country {}", country.0);
    let flags = session_flags(season_harness::running(index));
    let mut theirs = || {
        oracle.end_country(
            country.0,
            (flags, SEASONAL),
            (moves, openswos_oracle::play::OwnRecords::default()),
        )
    };
    match outcome {
        Err(SeasonEndError::Halt(code) | SeasonEndError::Scratch(ScratchError::Halt(code))) => {
            assert_eq!(theirs().err(), Some(code), "{id}: upstream's halt");
            return Ended::Halted(code);
        }
        Err(error) => {
            assert!(legitimate(&error), "{id}: refused: {error}");
            return Ended::Refused;
        }
        Ok(()) => {}
    }
    let (advanced, scratch_after, finished) =
        theirs().unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    assert_eq!(scratch.moves, scratch_after, "{id}: the scratch");
    let ours_finished: Vec<(u8, u8, u8, u16)> = components
        .finished
        .iter()
        .map(|finished| {
            (
                finished.comp_id,
                kind_code(finished.kind),
                finished.division,
                finished.winner,
            )
        })
        .collect();
    let their_finished: Vec<(u8, u8, u8, u16)> = finished
        .iter()
        .map(|&(_, comp_id, kind, division, winner)| (comp_id, kind, division, winner))
        .collect();
    assert_eq!(ours_finished, their_finished, "{id}: the finishes told");
    compare(oracle, &id, played, advanced);
    Ended::Alike
}

#[test]
fn englands_season_ends_as_upstreams() {
    let mut oracle = Oracle::lock();
    let balanced = vec![0; GLOBAL_TEAM_NUMBERS];
    for index in 0..ENGLAND_CASES {
        assert_eq!(
            check(&mut oracle, (ENGLAND, index), &balanced),
            Ended::Alike,
            "the club of case {index}"
        );
    }
    // A move of no team's: the scratch's check halts.
    let mut unbalanced = balanced;
    unbalanced[0] = 1;
    assert_eq!(
        check(&mut oracle, (ENGLAND, 0), &unbalanced),
        Ended::Halted(SCRATCH_SUM)
    );
}

#[test]
fn every_countrys_season_ends_as_upstreams() {
    let mut oracle = Oracle::lock();
    let mut ended = BTreeMap::new();
    for (index, &country) in WORLD.season_end().countries.iter().enumerate() {
        ended
            .entry(format!(
                "{:?}",
                check(&mut oracle, (country, index), &[0; GLOBAL_TEAM_NUMBERS])
            ))
            .or_insert_with(Vec::new)
            .push(country.0);
    }
    eprintln!("{ended:?}");
    assert!(
        ended
            .get("Alike")
            .is_some_and(|alike| alike.len() > WORLD.season_end().countries.len() / 2),
        "{ended:?}"
    );
}

/// India's team file: a league of six clubs, without a cup.
const INDIA: TeamFileNumber = TeamFileNumber(75);

/// India's clubs.
const INDIANS: usize = 6;

/// India ended on our side with the original's bugs `fixes` fixed: the qualified teams' caches
/// before and after.
fn india_ended(oracle: &mut Oracle, fixes: BugFixes) -> [Entrants; 2] {
    let world = &*WORLD;
    let files = files_of(world, INDIA);
    let setting = Setting {
        club: club_of(&files, 0),
        files,
        index: 0,
        contests: Contests::default(),
        adjust: no_adjust,
    };
    let mut scratch = Scratch {
        moves: vec![0; GLOBAL_TEAM_NUMBERS],
    };
    let end = CountryEnd {
        world,
        country: INDIA,
        pitch: Pitch::Seasonal,
        own: Own::default(),
        fixes,
    };
    let mut ended = None;
    let (outcome, _) = play_case(oracle, &setting, |ours| {
        // The country before left a club at every place.
        ours.entrants.primary = std::array::from_fn(|_| CLUB);
        let before = ours.entrants.clone();
        let outcome = end_country(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            (
                &end,
                EndRecords {
                    entrants: &mut ours.entrants,
                    scratch: &mut scratch,
                },
            ),
            (
                &mut *ours.play,
                &mut *ours.simulation,
                &mut Recorded::default(),
            ),
            (ours.running, Game::Career),
            &mut |_, _| {},
            &mut ours.rng,
        );
        ended = Some([before, ours.entrants.clone()]);
        outcome
    });
    outcome.expect("India's season ends");
    ended.expect("ended")
}

#[test]
fn a_short_league_keeps_the_places_past_its_clubs_for_none() {
    let mut oracle = Oracle::lock();
    let [before, original] = india_ended(&mut oracle, BugFixes::UPSTREAM_RIGS);
    let [_, fixed] = india_ended(
        &mut oracle,
        BugFixes::UPSTREAM_RIGS | BugFixes::SHORT_LEAGUES,
    );
    let [file, _] = original.primary[0].to_be_bytes();
    assert_eq!(file, INDIA.0, "its own champion");
    let past = INDIANS..PRIMARY;
    assert_eq!(original.primary[past.clone()], before.primary[past.clone()]);
    assert_eq!(original.records[past.clone()], before.records[past.clone()]);
    assert_eq!(fixed.primary[past.clone()], [NONE; PRIMARY - INDIANS]);
    for record in &fixed.records[past] {
        assert_eq!(record_number(record), NONE);
    }
    assert_eq!(fixed.primary[..INDIANS], original.primary[..INDIANS]);
    assert_eq!(fixed.records[..INDIANS], original.records[..INDIANS]);
    assert_eq!(fixed.records[PRIMARY..], original.records[PRIMARY..]);
}
