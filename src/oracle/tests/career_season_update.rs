//! `openswos_core::career::season_end::update_season` against upstream's src/career_season.c
//! `Career_AdvanceToNextSeason_UpdateCompetitions`: World 1996-97's whole season update on both
//! sides, every season country's clubs from a synthetic team file of its league's divisions and
//! as many more as its numbering's slots hold (the listed cups' teams' files besides), the
//! European cups' copies listing last season's clubs of their countries (each cup its own), the
//! Copa's its countries', the seed groups the world's, its matches simulated (upstream's loader
//! the career's held teams), the season shown a career's; a club coach of England (last
//! season's animations due), of Brazil (the Copa's; teams in the pool), of England its league
//! its own, a national coach outside a finals' season and in the championship's and the World
//! Cup's (their qualifiers listing national teams), an African one in it: the last
//! competition advanced, the tournament's state, the menus shown, the qualified teams' caches,
//! the seed groups' orders, the scratch, the competitions' finishes told, the career and the
//! second generator after alike; each halt alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
#[path = "career_season_update/next_season.rs"]
mod next_season;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use std::collections::BTreeMap;

use openswos_career_save_resource::SeasonInformation;
use openswos_common::TeamFileNumber;
use openswos_competitions_json_resource::Continent;
use openswos_core::career::europe::EuropeanSeeds;
use openswos_core::career::european_entries::{EntrantsError, TMD_POOL};
use openswos_core::career::match_stats::Game;
use openswos_core::career::season_end::{
    Finished, FinishedKind, InPlay, Own, SeasonEndComponents, SeasonEndError, SeasonUpdate,
    UpdateRecords, update_season,
};
use openswos_core::career::season_scratch::ScratchError;
use openswos_core::career::selection::SELECTED_TEAMS;
use openswos_core::career::state::Contests;
use openswos_core::competition::league::PlayError;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::start::Pitch;
use openswos_core::competition::table::TableTeams;
use openswos_core::sim::RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::play::{OwnRecords, SeasonOwn};
use season_harness::{
    FileClubs, ORDINAL_OFFSET, Ours, SEASONAL, Setting, WORLD, add_listed, compare, competitions,
    files_of, no_adjust, play_prepared, prepare_division, session_flags,
};

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// The national teams' files (upstream 0x50 to 0x55).
const NATIONAL: std::ops::RangeInclusive<u8> = 0x50..=0x55;

/// The national teams' first file, the qualifiers' teams'.
const NATIONAL_FILE: u8 = 0x50;

/// The bytes a copy's list holds (`teamSeedList[32]`'s pairs).
const LIST: usize = 64;

/// The national teams a qualifier's copy lists.
const LISTED: u8 = 32;

/// The qualifiers whose teams one national file holds.
const PER_FILE: u8 = 7;

/// The counts of teams the career keeps for two qualifiers (`Contests::dynamic`).
const COUNTED: [u8; 2] = [4, 6];

/// England, Brazil: the club coaches' countries.
const ENGLAND: u8 = 8;

/// See [`ENGLAND`].
const BRAZIL: u8 = 46;

/// A European national team (Europe's file's), the national coaches'.
const NATIONAL_TEAM: u16 = 0x5003;

/// An African national team (Africa's file's): its coach plays no championship's qualifiers.
const AFRICAN_TEAM: u16 = 0x5102;

/// A finals' season's flags (`_someTeamFlags`): the championship's and the World Cup's.
const FINALS_SEASON: u8 = 0x41;

/// The championship's qualified team, the World Cup's host, a finals' season's.
const QUALIFIED: [u16; 2] = [0x5030, 0x5031];

/// The clubs each European cup's copy lists, last season's draw's (its record's entrants).
const DRAWN: [usize; 3] = [16, 32, 32];

/// The cases: a club coach of England (last season's animations due), of Brazil (the pool
/// holding some), a national coach outside a finals' season, in the finals' season, a club coach
/// of England its league its own, an African national coach in the finals' season.
const CASES: usize = 6;

/// The cases of the national coaches in the finals' season.
const FINALS_CASES: [usize; 2] = [3, 5];

/// The teams the pool holds before the update of Brazil's club's case.
const POOLED: u16 = 3;

/// The case of England's club, its league its own.
const OWN_LEAGUE_CASE: usize = 4;

/// The components of World 1996-97: none, but the finishes told recorded.
#[derive(Default)]
struct Recorded {
    /// The finishes told, in order.
    finished: Vec<Finished>,
}

impl SeasonEndComponents for Recorded {
    fn begin(&mut self) {}

    fn keep_table(
        &mut self,
        _: &RunningCompetition,
        _: &dyn TableTeams,
        _: u16,
    ) -> Result<(), PlayError> {
        Ok(())
    }

    fn competition_finished(&mut self, finished: Finished) {
        self.finished.push(finished);
    }

    fn restore_early_table(&mut self, _: &mut RunningCompetition, _: u16) {}

    fn table_ended(&mut self, _: TeamFileNumber) {}

    fn cup_ended(&mut self, _: TeamFileNumber, _: u16, _: u16) {}

    fn decide(&mut self, _: TeamFileNumber, _: &[u8], _: &mut [u8]) {}

    fn holders_ended(&mut self, _: [u16; 3]) {}

    fn continental_season_end(&mut self) {}

    fn cups_season_ended(&mut self) {}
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

/// Every season country's files, a league's its clubs of no division past its divisions' (the
/// cups draw on them, as on a real file's): as many as its numbering's slots hold more.
fn files() -> BTreeMap<u8, FileClubs> {
    let world = &*WORLD;
    let numbering = world.team_numbering();
    let mut files = BTreeMap::new();
    for &country in &world.season_end().countries {
        for (file, clubs) in files_of(world, country) {
            let clubs = match clubs {
                FileClubs::Divisions(mut counts) => {
                    let slots = numbering
                        .base(TeamFileNumber(file.wrapping_add(1)))
                        .saturating_sub(numbering.base(TeamFileNumber(file)));
                    let league: u16 = counts.iter().map(|&count| u16::from(count)).sum();
                    let spare = u8::try_from(slots.saturating_sub(league)).unwrap_or(u8::MAX);
                    counts.push(spare);
                    FileClubs::Divisions(counts)
                }
                listed @ (FileClubs::Listed(_) | FileClubs::Records(_)) => listed,
            };
            files.entry(file).or_insert(clubs);
        }
    }
    files
}

/// The clubs of `country`'s file last season's European cups list: its second division's (none
/// of them qualifies again by its league, a holder of them entering the pool once), else its
/// top division's last half; none of no league.
fn clubs_of(files: &BTreeMap<u8, FileClubs>, country: u8) -> Vec<u16> {
    let Some(FileClubs::Divisions(counts)) = files.get(&country) else {
        return Vec::new();
    };
    // The divisions' clubs, the last count the file's spare clubs'.
    let [top, rest @ .., _] = counts.as_slice() else {
        return Vec::new();
    };
    let (first, count) = match rest.first() {
        Some(&second) if second > 0 => (*top, second),
        Some(_) | None => (top / 2, top - top / 2),
    };
    (0..count)
        .map(|place| {
            u16::from_be_bytes([
                country,
                ORDINAL_OFFSET.wrapping_add(first).wrapping_add(place),
            ])
        })
        .collect()
}

/// `count` clubs in turn over `countries`' clubs, each country's next, none twice.
fn clubs_over(files: &BTreeMap<u8, FileClubs>, countries: &[u8], count: usize) -> Vec<u16> {
    let clubs: Vec<Vec<u16>> = countries
        .iter()
        .map(|&country| clubs_of(files, country))
        .filter(|clubs| !clubs.is_empty())
        .collect();
    let most = clubs.iter().map(Vec::len).max().unwrap_or(0);
    (0..most)
        .flat_map(|round| {
            clubs
                .iter()
                .filter_map(move |country| country.get(round).copied())
        })
        .take(count)
        .collect()
}

/// A copy's list of `teams` (`{country, ordinal}` pairs), its bytes' length.
fn list_of(teams: &[u16]) -> Vec<u8> {
    let mut list: Vec<u8> = teams.iter().flat_map(|team| team.to_be_bytes()).collect();
    list.resize(LIST, 0);
    list
}

/// The contests' copies' lists: the European cups' of the European countries' clubs, each cup
/// its own (a club in two cups would hold both: in the pool twice); the Copa's of its
/// countries'; each finals' qualifier's its own national teams (seven qualifiers' a file, their
/// files into `files`), the counts the career keeps.
fn contests(files: &mut BTreeMap<u8, FileClubs>) -> Contests {
    let world = &*WORLD;
    let end = world.season_end();
    let mut team_lists = vec![Vec::new(); world.career().len()];
    let european: Vec<u8> = end
        .countries
        .iter()
        .map(|country| country.0)
        .filter(|&country| world.continent(TeamFileNumber(country)) == Some(Continent::Europe))
        .collect();
    let cups = &end.european.as_ref().expect("the cups").cups;
    let clubs = clubs_over(files, &european, DRAWN.iter().sum());
    let mut drawn = clubs.as_slice();
    for (cup, count) in cups.iter().zip(DRAWN) {
        let contest = world.career_contest(cup).expect("a cup's contest");
        let (listed, rest) = drawn.split_at(count.min(drawn.len()));
        team_lists[contest] = list_of(listed);
        drawn = rest;
    }
    if let Some((contest, copa)) = world.copa() {
        let countries: Vec<u8> = copa.countries.iter().map(|country| country.0).collect();
        team_lists[contest] = list_of(&clubs_over(files, &countries, usize::from(copa.entrants)));
    }
    let finals = [&end.championship, &end.world_cup];
    let qualifiers = finals
        .iter()
        .filter_map(|finals| finals.as_ref())
        .flat_map(|finals| &finals.qualifiers);
    for (at, qualifier) in qualifiers.enumerate() {
        let at = u8::try_from(at).expect("few");
        let file = NATIONAL_FILE + at / PER_FILE;
        let first = at % PER_FILE * LISTED;
        let teams: Vec<u16> = (0..LISTED)
            .map(|place| u16::from_be_bytes([file, first + place]))
            .collect();
        add_listed(files, &teams);
        let contest = world
            .career_contest(&qualifier.competition)
            .expect("a qualifier's contest");
        team_lists[contest] = list_of(&teams);
    }
    for finals in finals.iter().filter_map(|finals| finals.as_ref()) {
        let contest = world.career_contest(&finals.finals).expect("a finals'");
        team_lists[contest] = vec![0; LIST];
    }
    Contests {
        team_lists,
        dynamic: COUNTED,
        ..Contests::default()
    }
}

/// The club of case `index`: England's first, Brazil's first, a European national team (twice),
/// England's first again, an African national team.
fn club_of(index: usize) -> u16 {
    match index {
        0 | OWN_LEAGUE_CASE => u16::from_be_bytes([ENGLAND, ORDINAL_OFFSET]),
        1 => u16::from_be_bytes([BRAZIL, ORDINAL_OFFSET]),
        5 => AFRICAN_TEAM,
        _ => NATIONAL_TEAM,
    }
}

/// How a case went on both sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    /// Each side alike after.
    Alike,
    /// Each side halted alike, with this reason.
    Halted(u16),
}

/// The career of case `index` prepared on ours for the season's update: the season shown, the
/// record's rows, the pool's and the parked selection's records, a national coach's flag and
/// finals' season, now and then last season's animations due or teams in the pool; the club's
/// league its own (`own_league`), its top division under way.
fn prepare_update(ours: &mut Ours<'_, '_>, index: usize, own_league: bool) {
    let world = &*WORLD;
    // The season shown a career's (a match session's is its year), its matches' day of it
    // as upstream's reads it; its record's rows upstream's.
    let showing = u16::try_from(index).expect("a season");
    ours.simulation.session.day.season = showing;
    ours.preparation.session.day.season = showing;
    ours.state.seasons = vec![SeasonInformation::default(); ROWS];
    // The whole pool's and parked selection's records, as a career holds them.
    ours.state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL];
    ours.state.teams.parked.records = vec![[0; RECORD_LEN]; SELECTED_TEAMS];
    let scalars = &mut ours.state.scalars;
    scalars.current_season_showing = showing;
    // A national team's coach (the session's flag a club's), his finals' season.
    scalars.is_national_selector =
        u16::from(NATIONAL.contains(&scalars.sel_team_number.to_be_bytes()[0]));
    match index {
        // Last season's animations due: the update clears them.
        0 => {
            scalars.play_promoted_animation = 1;
            scalars.play_relegated_animation = 1;
        }
        // Teams in the pool: the update empties it.
        1 => scalars.tmd_team_count = POOLED,
        _ => {}
    }
    if FINALS_CASES.contains(&index) {
        scalars.some_team_flags = FINALS_SEASON;
        [
            scalars.euro_championship_qual_team,
            scalars.world_cup_host_team,
        ] = QUALIFIED;
    }
    if own_league {
        scalars.current_division_index = 0;
        let (league, _) = competitions(world, TeamFileNumber(ENGLAND));
        prepare_division(ours, (league, ENGLAND, 0));
        // Its selection in play, as its last match leaves it (the update parks it).
        ours.state
            .restore_selected()
            .expect("the league's selection");
    }
}

/// Case `index` on both sides, each side alike after.
fn check(oracle: &mut Oracle, index: usize) -> Ended {
    let world = &*WORLD;
    let mut files = files();
    let contests = contests(&mut files);
    let setting = Setting {
        contests,
        files,
        index,
        club: club_of(index),
        adjust: no_adjust,
    };
    let seeds = EuropeanSeeds::of_world(world).expect("the seed groups");
    oracle.set_european_seeds(
        &seeds
            .cups
            .clone()
            .map(|groups| groups.into_iter().map(|group| group.countries).collect()),
    );
    let mut ours_seeds = seeds;
    let mut components = Recorded::default();
    let own_league = index == OWN_LEAGUE_CASE;
    let update = SeasonUpdate {
        world,
        national: |file: u8| NATIONAL.contains(&file),
        pitch: Pitch::Seasonal,
        in_play: InPlay {
            country: Own {
                league: own_league,
                ..Own::default()
            },
            ..InPlay::default()
        },
    };
    let prepare = |ours: &mut Ours<'_, '_>| prepare_update(ours, index, own_league);
    let (outcome, played) = play_prepared(oracle, &setting, prepare, |ours| {
        let shown = &mut ours.shown;
        let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
        update_season(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            (
                &update,
                UpdateRecords {
                    seeds: &mut ours_seeds,
                    entrants: &mut ours.entrants,
                },
            ),
            (&mut *ours.play, &mut *ours.simulation, &mut components),
            (ours.running, Game::Career),
            &mut show,
            &mut ours.rng,
        )
    });
    let id = format!("case {index}");
    let flags = session_flags(season_harness::running(index));
    let [file, _] = club_of(index).to_be_bytes();
    let own = SeasonOwn {
        country: OwnRecords {
            league: own_league,
            ..OwnRecords::default()
        },
        ..SeasonOwn::default()
    };
    let mut theirs = || oracle.update_season((flags, SEASONAL), (file, own), &[]);
    let scratch = match outcome {
        Ok(scratch) => scratch,
        Err(
            SeasonEndError::Halt(code)
            | SeasonEndError::Entrants(EntrantsError::Halt(code))
            | SeasonEndError::Scratch(ScratchError::Halt(code)),
        ) => {
            assert_eq!(theirs().err(), Some(code), "{id}: upstream's halt");
            return Ended::Halted(code);
        }
        // A refusal is no case's: the world's every season plays (upstream would draw forever).
        Err(error) => panic!("{id}: refused: {error}"),
    };
    let (advanced, scratch_after, finished) =
        theirs().unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    let differing: Vec<(usize, u8, u8)> = scratch
        .moves
        .iter()
        .zip(&scratch_after)
        .enumerate()
        .filter(|(_, (ours, theirs))| ours != theirs)
        .map(|(at, (&ours, &theirs))| (at, ours, theirs))
        .collect();
    assert_eq!(differing, [], "{id}: the scratch (place, ours, upstream's)");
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
    let theirs_seeds: [Vec<Vec<u8>>; 3] = oracle
        .european_seeds()
        .map(|groups| groups.into_iter().map(|(countries, _)| countries).collect());
    let ours_orders: [Vec<Vec<u8>>; 3] = ours_seeds
        .cups
        .map(|groups| groups.into_iter().map(|group| group.countries).collect());
    assert_eq!(ours_orders, theirs_seeds, "{id}: the seed groups' orders");
    compare(oracle, &id, played, advanced);
    Ended::Alike
}

#[test]
fn the_season_s_update_is_upstream_s() {
    let mut oracle = Oracle::lock();
    let ended: Vec<Ended> = (0..CASES).map(|index| check(&mut oracle, index)).collect();
    assert_eq!(ended, [Ended::Alike; CASES], "every case plays its season");
}
