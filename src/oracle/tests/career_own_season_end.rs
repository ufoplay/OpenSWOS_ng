//! `openswos_core::career::season_end::end_country`'s career's own branches against upstream's
//! src/career_season.c `Career_ProcessCompetitionForNextSeason`: the club's country of World
//! 1996-97 ended on both sides, its own competitions played in their slots (prepared on ours as
//! a season leaves them: each advanced from its record, its image in its slot, the club's
//! division's selection parked), the others advanced: England with the club in each division
//! (its division's play-off its own), a country of one division with its cups the club's own.
//! The last competition, the tournament's state, the menus shown, the qualified teams' caches,
//! the scratch, the finishes told, the career (its parked selection) and the second generator
//! after alike; each halt alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use std::collections::BTreeMap;

use openswos_career_save_resource::CareerScalars;
use openswos_common::TeamFileNumber;
use openswos_core::career::auto_advance::Shown;
use openswos_core::career::european_entries::EntrantsError;
use openswos_core::career::from_record::{FromRecord, RecordStart, advance_from_record};
use openswos_core::career::match_stats::Game;
use openswos_core::career::season_end::{
    CountryEnd, EndRecords, Finished, Own, SeasonEndComponents, SeasonEndError, end_country,
};
use openswos_core::career::season_scratch::{GLOBAL_TEAM_NUMBERS, Scratch, ScratchError};
use openswos_core::career::selection::Spec;
use openswos_core::career::state::Contests;
use openswos_core::competition::cup::WorldKnockout;
use openswos_core::competition::league::{PlayError, WorldDivision};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::table::TableTeams;
use openswos_core::competition::tournament::TournamentState;
use openswos_core::world::{CompetitionRef, Source, TableContent, World};
use openswos_oracle::Oracle;
use openswos_oracle::play::OwnRecords;
use season_harness::{
    FileClubs, ORDINAL_OFFSET, Ours, SEASONAL, Setting, WORLD, compare, no_adjust, play_prepared,
    session_flags,
};

/// England, its league's divisions.
const ENGLAND: (TeamFileNumber, u8) = (TeamFileNumber(8), 4);

/// The countries whose cups the club plays as its own: Albania, Austria (one division, one
/// cup), Japan (two divisions, two cups: its league cup's, alone now and then), Bolivia (one
/// division, no cup: its division the season end's last).
const CUP_COUNTRIES: [TeamFileNumber; 4] = [
    TeamFileNumber(0),
    TeamFileNumber(1),
    TeamFileNumber(55),
    TeamFileNumber(45),
];

/// The cases each setting is checked in.
const CASES: usize = 3;

/// The play-off's teams a prepared play-off lists.
const PLAYOFF_TEAMS: usize = 4;

/// The components of World 1996-97: none.
struct Quiet;

impl SeasonEndComponents for Quiet {
    fn begin(&mut self) {}

    fn keep_table(
        &mut self,
        _: &RunningCompetition,
        _: &dyn TableTeams,
        _: u16,
    ) -> Result<(), PlayError> {
        Ok(())
    }

    fn competition_finished(&mut self, _: Finished) {}

    fn restore_early_table(&mut self, _: &mut RunningCompetition, _: u16) {}

    fn table_ended(&mut self, _: TeamFileNumber) {}

    fn cup_ended(&mut self, _: TeamFileNumber, _: u16, _: u16) {}

    fn decide(&mut self, _: TeamFileNumber, _: &[u8], _: &mut [u8]) {}
}

/// Country `country`'s league and cups.
fn competitions(world: &World, country: TeamFileNumber) -> (CompetitionRef, Vec<CompetitionRef>) {
    let table = world
        .country_tables()
        .iter()
        .find(|table| table.number == country)
        .expect("the country's table");
    let TableContent::Own { leagues, cups, .. } = &table.content else {
        panic!("a country's table");
    };
    (
        CompetitionRef::League(leagues[0]),
        cups.iter()
            .map(|&cup| CompetitionRef::Cup(world.advanced_from(cup)))
            .collect(),
    )
}

/// `competition`'s image in a slot (a fresh one's, its type the competition's).
fn slot_of(competition: &RunningCompetition) -> Vec<u8> {
    let mut slot = SlotBuffer::from_image(&[0; SLOT_LEN]);
    slot.store(competition, &TournamentState::default());
    slot.image().to_vec()
}

/// `record` advanced from its record on ours' preparation (its results apart): the
/// competition after.
fn advanced(ours: &mut Ours<'_, '_>, record: &FromRecord<'_>) -> RunningCompetition {
    let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
    let mut tournament = TournamentState::default();
    let mut show = |_: &mut RunningCompetition, _: Shown| {};
    advance_from_record(
        &mut ours.state,
        (&mut competition, &mut tournament),
        (record, &mut *ours.play),
        (&mut *ours.preparation, ours.running, Game::Career),
        &mut show,
        &mut ours.rng,
    )
    .expect("a competition of the season");
    competition
}

/// The club's league's division `division` prepared on ours: advanced, its image in the primary
/// slot, its selection parked.
fn prepare_division(ours: &mut Ours<'_, '_>, (league, file, division): (CompetitionRef, u8, u8)) {
    let world = &*WORLD;
    let resolved = WorldDivision::resolve(world, league, Source::Record, usize::from(division))
        .expect("a division");
    let start = resolved.start(Pitch::Seasonal);
    let CompetitionRef::League(record) = league else {
        panic!("a league");
    };
    let teams = world.league(record).record.divisions[usize::from(division)]
        .teams
        .byte();
    let header = world.header(league);
    let competition = advanced(
        ours,
        &FromRecord {
            start: RecordStart::Division(&start),
            spec: Spec::Division {
                file,
                division,
                teams: i16::from(teams.cast_signed()),
            },
            comp_id: header.comp_id.byte(),
        },
    );
    // Its table as a season's last match may leave it: not sorted (the menu sorts it).
    let mut competition = competition;
    let places = usize::from(teams);
    let order: Vec<u16> = (0..places)
        .map(|place| competition.team_entry_offset(place))
        .collect();
    for (place, &entry) in order.iter().rev().enumerate() {
        competition.set_team_entry_offset(place, entry);
    }
    ours.state.scalars.primary_competition_context = slot_of(&competition);
    ours.state.park_selected();
}

/// Cup `cup` prepared on ours: advanced from its record, its image in the slot `slot` names.
fn prepare_cup(
    ours: &mut Ours<'_, '_>,
    cup: CompetitionRef,
    slot: fn(&mut CareerScalars) -> &mut Vec<u8>,
) {
    let world = &*WORLD;
    let resolved = WorldKnockout::resolve(world, cup, Source::Record).expect("a knockout");
    let start = resolved.start(Pitch::Seasonal);
    let header = world.header(cup);
    let CompetitionRef::Cup(record) = cup else {
        panic!("a cup");
    };
    let competition = advanced(
        ours,
        &FromRecord {
            start: RecordStart::Cup(&start),
            spec: Spec::Cup {
                file: header.team_number.byte(),
                teams: i16::from(world.cup(record).record.teams.byte().cast_signed()),
            },
            comp_id: header.comp_id.byte(),
        },
    );
    *slot(&mut ours.state.scalars) = slot_of(&competition);
}

/// The play-off of English division `division` prepared on ours: advanced from its record, its
/// teams `teams`, its image in the play-offs' slot.
fn prepare_playoff(ours: &mut Ours<'_, '_>, division: u8, teams: &[u16]) {
    let world = &*WORLD;
    let id = format!("_div{division}Playoffs");
    let playoff = world
        .competition(&openswos_competitions_json_resource::SymbolId(id))
        .expect("the play-off");
    let resolved = WorldKnockout::resolve(world, playoff, Source::Record).expect("a knockout");
    let start = resolved.start(Pitch::Seasonal);
    let competition = advanced(
        ours,
        &FromRecord {
            start: RecordStart::Cup(&start),
            spec: Spec::Listed(teams),
            comp_id: world.header(playoff).comp_id.byte(),
        },
    );
    ours.state.scalars.diy_competition_context = slot_of(&competition);
}

/// The career's manager sacked.
fn sacked(scalars: &mut CareerScalars, _: usize) {
    scalars.youre_sacked = 1;
}

/// Whether ours refuses or halts for a reason upstream halts for: a cup's team the career holds
/// none of (`VerifyTeamLoaded`).
fn not_held(error: &SeasonEndError) -> bool {
    matches!(
        error,
        SeasonEndError::Entrants(EntrantsError::NotHeld(_))
            | SeasonEndError::Scratch(ScratchError::NotHeld(_))
    )
}

/// The club's country `country` (its league's file `file`, the club's division `division`,
/// its own `own`) ended on both sides in case `index`, each side alike after: whether it
/// compared (not halted).
fn check(
    oracle: &mut Oracle,
    (country, file, counts): (TeamFileNumber, u8, &[u8]),
    (division, own, index): (u8, OwnRecords, usize),
    adjust: fn(&mut CareerScalars, usize),
) -> bool {
    let world = &*WORLD;
    let (league, cups) = competitions(world, country);
    let first = ORDINAL_OFFSET + counts[..usize::from(division)].iter().sum::<u8>();
    let club = u16::from_be_bytes([file, first + u8::try_from(index).expect("few")]);
    let setting = Setting {
        files: BTreeMap::from([(file, FileClubs::Divisions(counts.to_vec()))]),
        index,
        club,
        contests: Contests::default(),
        adjust,
    };
    let playoff = own.playoff.map(|division| {
        let id = format!("_div{division}Playoffs");
        let Some(CompetitionRef::Playoff(playoff)) =
            world.competition(&openswos_competitions_json_resource::SymbolId(id))
        else {
            panic!("the play-off");
        };
        playoff
    });
    let end = CountryEnd {
        world,
        country,
        pitch: Pitch::Seasonal,
        own: Own {
            league: own.league,
            cup: own.cup,
            league_cup: own.league_cup,
            playoff,
        },
    };
    let mut scratch = Scratch {
        moves: vec![0; GLOBAL_TEAM_NUMBERS],
    };
    let prepare = |ours: &mut Ours<'_, '_>| {
        ours.state.scalars.current_division_index = u16::from(division);
        if own.cup {
            prepare_cup(ours, cups[0], |scalars| &mut scalars.competition_context);
        }
        if own.league_cup {
            prepare_cup(ours, cups[1], |scalars| {
                &mut scalars.tertiary_competition_context
            });
        }
        if let Some(division) = own.playoff {
            // The club and three of its division's next clubs.
            let teams: Vec<u16> = (0..PLAYOFF_TEAMS)
                .map(|at| club + u16::try_from(at).expect("few"))
                .collect();
            prepare_playoff(ours, division, &teams);
        }
        prepare_division(ours, (league, file, division));
    };
    let (outcome, played) = play_prepared(oracle, &setting, prepare, |ours| {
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
            (&mut *ours.play, &mut *ours.simulation, &mut Quiet),
            (ours.running, Game::Career),
            &mut show,
            &mut ours.rng,
        )
    });
    let id = format!("country {}, division {division}, case {index}", country.0);
    let flags = session_flags(season_harness::running(index));
    let theirs = oracle.end_country(
        country.0,
        (flags, SEASONAL),
        (&vec![0; GLOBAL_TEAM_NUMBERS], own),
    );
    match outcome {
        Ok(()) => {}
        Err(SeasonEndError::Halt(code) | SeasonEndError::Scratch(ScratchError::Halt(code))) => {
            assert_eq!(theirs.err(), Some(code), "{id}: upstream's halt");
            return false;
        }
        Err(error) if not_held(&error) => {
            assert!(theirs.is_err(), "{id}: upstream halts");
            return false;
        }
        Err(error) => panic!("{id}: refused: {error}"),
    }
    let (advanced, scratch_after, _) =
        theirs.unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    assert_eq!(scratch.moves, scratch_after, "{id}: the scratch");
    compare(oracle, &id, played, advanced);
    true
}

#[test]
fn englands_own_divisions_and_play_offs_end_as_upstreams() {
    let mut oracle = Oracle::lock();
    let world = &*WORLD;
    let (country, divisions) = ENGLAND;
    let (league, _) = competitions(world, country);
    let CompetitionRef::League(record) = league else {
        panic!("a league");
    };
    let record = &world.league(record).record;
    let counts: Vec<u8> = record
        .divisions
        .iter()
        .map(|division| division.teams.byte())
        .collect();
    let file = record.comp.team_number.byte();
    let mut compared = 0;
    for division in 0..divisions {
        for index in 0..CASES {
            let own = OwnRecords {
                league: true,
                playoff: (division > 0).then_some(division),
                ..OwnRecords::default()
            };
            compared += usize::from(check(
                &mut oracle,
                (country, file, &counts),
                (division, own, index),
                no_adjust,
            ));
            // The manager sacked: his play-off advanced as any other's.
            if own.playoff.is_some() {
                compared += usize::from(check(
                    &mut oracle,
                    (country, file, &counts),
                    (division, own, index),
                    sacked,
                ));
            }
        }
    }
    assert!(compared > 0, "none compared");
}

#[test]
fn a_countrys_own_cups_end_as_upstreams() {
    let mut oracle = Oracle::lock();
    let world = &*WORLD;
    let mut compared = 0;
    for country in CUP_COUNTRIES {
        let (league, cups) = competitions(world, country);
        let CompetitionRef::League(record) = league else {
            panic!("a league");
        };
        let record = &world.league(record).record;
        let counts: Vec<u8> = record
            .divisions
            .iter()
            .map(|division| division.teams.byte())
            .collect();
        let file = record.comp.team_number.byte();
        for index in 0..CASES {
            // Japan's cup now and then not the club's, its league cup the club's.
            let own = OwnRecords {
                league: true,
                cup: !cups.is_empty() && !(cups.len() > 1 && index == CASES - 1),
                league_cup: cups.len() > 1,
                playoff: None,
            };
            compared += usize::from(check(
                &mut oracle,
                (country, file, &counts),
                (0, own, index),
                no_adjust,
            ));
        }
    }
    assert!(compared > 0, "none compared");
}
