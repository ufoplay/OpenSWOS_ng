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
use openswos_core::career::auto_advance::Shown;
use openswos_core::career::from_record::FromRecordError;
use openswos_core::career::from_record::{FromRecord, RecordStart, advance_from_record};
use openswos_core::career::match_stats::Game;
use openswos_core::career::national_cycles::NationalCycles;
use openswos_core::career::national_season::GROUPS;
use openswos_core::career::season_end::{
    Finals, NationalEnd, Qualifier, SeasonEndError, update_championship, update_world_cup,
};
use openswos_core::career::selection::SelectionError;
use openswos_core::career::selection::Spec;
use openswos_core::career::state::Contests;
use openswos_core::competition::league::StartError;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::SLOT_LEN;
use openswos_core::competition::slot::SlotBuffer;
use openswos_core::competition::start::Pitch;
use openswos_core::competition::tournament::TournamentState;
use openswos_core::world::WorldDivision;
use openswos_core::world::WorldTournament;
use openswos_core::world::{CompetitionRef, Source, World};
use openswos_oracle::Oracle;
use openswos_world_rules_resource::NationalCompetitions;
use season_harness::{
    CLUB, Ours, SEASONAL, Setting, WORLD, add_listed, compare, play_prepared_in, session_flags,
    world_with,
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

/// The championship's qualifiers the career's own (their places in its list): its first group,
/// its last.
const OWN_CHAMPIONSHIP: [usize; 2] = [0, 7];

/// The World Cup's qualifiers the career's own: a group, North America's and South America's
/// tournaments, Oceania's group (of the count the career keeps).
const OWN_WORLD_CUP: [usize; 4] = [3, 8, 9, 12];

/// The places in [`FLAGS`] of the championship's finals' seasons, the World Cup's.
const CHAMPIONSHIP_SEASONS: [usize; 1] = [0];

/// See [`CHAMPIONSHIP_SEASONS`].
const WORLD_CUP_SEASONS: [usize; 2] = [1, 2];

/// A tournament header's winner's offset in a slot (its tournament's state first).
const WINNER_AT: usize = 62;

/// The primary slot's winner, a national team.
const WINNER: u16 = 0x5021;

/// The championship's qualified team, the World Cup's host.
const QUALIFIED: [u16; 2] = [0x5030, 0x5031];

/// A classic world's cases' seasons (its cycles': the first, the second's first, its holder no
/// longer the world's, the third, past the last) and World Cup hosts (another continent's, none,
/// the case's holder, a European), by the case's turn of [`FLAGS`].
const CLASSIC: [(u16, u16); 4] = [(0, 0x5308), (4, 0xFFFF), (9, 0x5031), (14, 0x5017)];

/// Upstream's halt for a league of no real rounds.
const NOT_ROUNDS: u16 = 0x1313;

/// A club's team, the holder now and then in a classic world's case (a coach hired in a World
/// Cup's season took his primary competition's winner).
const CLUB_HOLDER: u16 = 0x0A05;

/// The national teams' files (upstream's 0x50 to 0x55).
const NATIONAL_FILES: std::ops::RangeInclusive<u8> = 0x50..=0x55;

/// Whether ours refuses for a reason upstream draws on forever for.
fn legitimate(error: &SeasonEndError) -> bool {
    matches!(
        error,
        SeasonEndError::Advance(FromRecordError::Selection(SelectionError::NoTeams))
    )
}

/// The scalars of case `index`: its season's flags, the qualified team, the host, the primary
/// slot's winner.
fn adjust(scalars: &mut CareerScalars, index: usize) {
    scalars.some_team_flags = FLAGS[index % FLAGS.len()];
    [
        scalars.euro_championship_qual_team,
        scalars.world_cup_host_team,
    ] = QUALIFIED;
    let mut slot = vec![0; SLOT_LEN];
    slot[WINNER_AT..WINNER_AT + 2].copy_from_slice(&WINNER.to_le_bytes());
    scalars.primary_competition_context = slot;
}

/// The scalars of a classic world's case `index`: [`adjust`]'s, the World Cup's host its
/// turn's ([`CLASSIC`]), the holder a club's in its odd turns.
fn adjust_classic(scalars: &mut CareerScalars, index: usize) {
    adjust(scalars, index);
    let turn = index / FLAGS.len();
    (_, scalars.world_cup_qualifying_team) = CLASSIC[turn % CLASSIC.len()];
    if turn % 2 == 1 {
        scalars.world_cup_host_team = CLUB_HOLDER;
    }
}

/// Upstream's halt that ours' refusal `error` stands for: a group of a size whose round robin
/// plays no real rounds (a cycle's group of four the holder or the host is listed in).
fn halt_of(error: &SeasonEndError) -> Option<u16> {
    matches!(
        error,
        SeasonEndError::Advance(FromRecordError::DivisionStart(StartError::NotRounds(_)))
    )
    .then_some(NOT_ROUNDS)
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
            team_lists: team_lists.into(),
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

/// The career's own qualifier `qualifier` prepared on ours: its copy advanced from its record
/// (a group as a division of its own, the count the career keeps for it if any; a tournament
/// its seeds its list), its image in the primary slot (a tournament's its state and its stage),
/// its selection parked.
fn prepare_own(ours: &mut Ours<'_, '_>, qualifier: &Qualifier) {
    let world = &*WORLD;
    let competition = world.career()[qualifier.contest]
        .competition
        .expect("a qualifier");
    let header = world.header(competition);
    let list: Vec<u16> = ours.state.contests.team_lists[qualifier.contest]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_be_bytes(pair))
        .collect();
    let mut running = RunningCompetition::from_image(&[0; IMAGE_LEN]);
    let mut tournament = TournamentState::default();
    let mut show = |_: &mut RunningCompetition, _: Shown| {};
    let mut slot_image = [0; SLOT_LEN];
    match competition {
        CompetitionRef::Tournament(record) => {
            let teams = world.tournament(record).record.rounds[0].team_count.byte();
            let seeds: Vec<[u8; 2]> = list.iter().map(|team| team.to_be_bytes()).collect();
            let resolved = WorldTournament::resolve(world, competition, Source::CareerCopy)
                .expect("a tournament")
                .with_seeds(&seeds);
            let start = resolved.start(Pitch::Seasonal);
            advance_from_record(
                &mut ours.state,
                (&mut running, &mut tournament),
                (
                    &FromRecord {
                        start: RecordStart::Tournament(&start),
                        spec: Spec::Listed(&list[..usize::from(teams)]),
                        comp_id: header.comp_id.byte(),
                    },
                    &mut *ours.play,
                ),
                (&mut *ours.preparation, ours.running, Game::Career),
                &mut show,
                &mut ours.rng,
            )
            .expect("the qualifier's season");
            slot_image[..2].copy_from_slice(&tournament.competition_type().to_le_bytes());
        }
        CompetitionRef::Cup(_) | CompetitionRef::League(_) | CompetitionRef::Playoff(_) => {
            let mut resolved =
                WorldDivision::resolve(world, competition, Source::CareerCopy, 0).expect("a group");
            if let Some(counted) = qualifier.counted {
                let count = ours.state.contests.dynamic[counted];
                resolved = resolved.with_teams(count.cast_signed());
            }
            let start = resolved.start(Pitch::Seasonal);
            let [teams, ..] = start.record.divisions[0];
            advance_from_record(
                &mut ours.state,
                (&mut running, &mut tournament),
                (
                    &FromRecord {
                        start: RecordStart::Division(&start),
                        spec: Spec::Listed(&list[..usize::try_from(teams).expect("a count")]),
                        comp_id: header.comp_id.byte(),
                    },
                    &mut *ours.play,
                ),
                (&mut *ours.preparation, ours.running, Game::Career),
                &mut show,
                &mut ours.rng,
            )
            .expect("the qualifier's season");
        }
    }
    let mut slot = SlotBuffer::from_image(&slot_image);
    slot.store(&running, &tournament);
    ours.state.scalars.primary_competition_context = slot.image().to_vec();
    ours.state.park_selected();
}

/// Case `index` of `call` (0 the championship's, 1 the World Cup's) on both sides, the career's
/// own the qualifier `own` names (its slot prepared on ours, [`prepare_own`]), each side alike
/// after: whether ours updated it (not refused).
fn check(
    (oracle, world): (&mut Oracle, &World),
    call: u8,
    (index, own, classic): (usize, Option<&Qualifier>, Option<&NationalCompetitions>),
) -> bool {
    let (contests, files) = contests(index);
    let setting = Setting {
        files,
        index,
        club: CLUB,
        contests,
        adjust: if classic.is_some() {
            adjust_classic
        } else {
            adjust
        },
    };
    let groups = |qualifiers: &[Qualifier]| -> [u8; GROUPS] {
        std::array::from_fn(|at| u8::try_from(qualifiers[at].contest).expect("a contest"))
    };
    let cycles = classic.map(|competitions| NationalCycles {
        competitions,
        world_cup_groups: groups(&WORLD_CUP.1),
        championship_groups: groups(&CHAMPIONSHIP.1),
    });
    let national = |file: u8| NATIONAL_FILES.contains(&file);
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
        own: own.map(|qualifier| qualifier.contest),
        cycles,
        national: &national,
    };
    let prepare = |ours: &mut Ours<'_, '_>| {
        if classic.is_some() {
            // The season the case's turn's (after the harness's own), the matches' too.
            let (season, _) = CLASSIC[index / FLAGS.len() % CLASSIC.len()];
            ours.state.scalars.current_season_showing = season;
            ours.simulation.session.day.season = season;
            ours.preparation.session.day.season = season;
        }
        if let Some(qualifier) = own {
            prepare_own(ours, qualifier);
        }
    };
    let (outcome, played) = play_prepared_in((oracle, world), &setting, prepare, |ours| {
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
    let id = format!(
        "call {call}, case {index}, own {:?}",
        own.map(|qualifier| qualifier.contest)
    );
    if let Err(error) = outcome {
        if let Some(code) = halt_of(&error) {
            oracle.play_classic_nationals(classic.is_some());
            let halted = oracle.update_national(
                call,
                (session_flags(season_harness::running(index)), SEASONAL),
                own.map(|qualifier| qualifier.contest),
            );
            oracle.play_classic_nationals(false);
            assert_eq!(halted.err(), Some(code), "{id}: upstream's halt");
            return false;
        }
        assert!(legitimate(&error), "{id}: refused: {error}");
        return false;
    }
    let flags = session_flags(season_harness::running(index));
    oracle.play_classic_nationals(classic.is_some());
    let advanced = oracle.update_national(
        call,
        (flags, SEASONAL),
        own.map(|qualifier| qualifier.contest),
    );
    oracle.play_classic_nationals(false);
    let advanced = advanced.unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
    compare(oracle, &id, played, advanced);
    true
}

#[test]
fn the_finals_qualifiers_update_as_upstreams() {
    let mut oracle = Oracle::lock();
    for call in 0..2 {
        let qualifiers: &[Qualifier] = if call == 0 {
            &CHAMPIONSHIP.1
        } else {
            &WORLD_CUP.1
        };
        let updated = (0..2 * FLAGS.len())
            .filter(|&index| check((&mut oracle, &WORLD), call, (index, None, None)))
            .count();
        assert!(updated > FLAGS.len(), "call {call}: {updated} updated");
        // A qualifier the career's own in its finals' season: groups, regions' tournaments.
        let (picks, seasons): (&[usize], &[usize]) = if call == 0 {
            (&OWN_CHAMPIONSHIP, &CHAMPIONSHIP_SEASONS)
        } else {
            (&OWN_WORLD_CUP, &WORLD_CUP_SEASONS)
        };
        for (turn, &pick) in picks.iter().enumerate() {
            let index = FLAGS.len() * turn + seasons[turn % seasons.len()];
            assert!(
                check(
                    (&mut oracle, &WORLD),
                    call,
                    (index, Some(&qualifiers[pick]), None)
                ),
                "call {call}: own qualifier {pick} refused"
            );
        }
    }
}

#[test]
fn a_classic_world_s_cycle_qualifies_as_upstream_s() {
    let mut oracle = Oracle::lock();
    let classic = oracle.classic_nationals().expect("Europe 1984-85's");
    // Its groups of an odd number of teams play real rounds, as its install makes them.
    let world = world_with(&oracle.install_fixture_rounds(), None);
    for call in 0..2 {
        let updated = (0..CLASSIC.len() * FLAGS.len())
            .filter(|&index| check((&mut oracle, &world), call, (index, None, Some(&classic))))
            .count();
        assert!(updated > FLAGS.len(), "call {call}: {updated} updated");
    }
}
