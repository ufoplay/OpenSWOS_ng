//! `openswos_core::career::cup_record` against upstream's src/cup_record.c (M8 #6j1). Random
//! summaries (their lists up to their room, now and then nearly full), worlds (World 2026-27 or
//! 1996-97, every contest a league phase's cup or none, the career club or a national team's
//! manager, the world's seasons, the other confederations' edition under way or not, the club's
//! next game or none) and runs of calls: a reset, a season's start, a league phase's table, the
//! matches of the league-phase contests, the confederations' contests and others, the club's
//! team among a few. After each call the summary and whether each of its records is this
//! season's alike. Without upstream's checkout the oracle is not built and these tests are not
//! either.
#![cfg(not(oracle_unavailable))]

use openswos_competitions_json_resource::SymbolId;
use openswos_core::career::cup_record::{
    CupSummary, HeardMatch, MatchContest, SummaryMatch, SummaryRow,
};
use openswos_core::competition::conti::{Conti, EDITION_MARK, Segment};
use openswos_core::competition::league_phase::{Format, PhaseContests};
use openswos_core::competition::round_rules::ONE_MATCH_EXTRA_TIME;
use openswos_oracle::Oracle;
use openswos_oracle::cup_record::{
    CONTI_GAMES, CupGame, CupRecordAfter, CupRecordCall, CupRecordState, CupRecordWorld,
    EURO_GAMES, TABLE_ROWS,
};
use openswos_world_rules_resource::{ContinentalCups, RoundKind, TieLevel};
use proptest::prelude::*;

/// A tie of another confederation's cup's contest (upstream `COMPID_contiTie`).
const TIE: u8 = 242;

/// A main round's contest (`COMPID_contiMain`).
const MAIN: u8 = 243;

/// A league phase's contest.
const PHASE: u8 = 30;

/// Another contest.
const OTHER: u8 = 31;

/// The contests a run plays.
const CONTESTS: [u8; 4] = [PHASE, OTHER, TIE, MAIN];

/// No next game (`CT_SEG.kind`).
const NO_SEGMENT: u8 = 0xFF;

/// The team words a run's matches and tables are of, the career club's among them.
const TEAMS: [u16; 6] = [0x0101, 0x0102, 0x0203, 0x0B01, 0x0C02, 0x0C03];

/// The other confederations' cups: their contests' ids alone.
fn cups() -> ContinentalCups {
    ContinentalCups {
        tie_comp_id: TIE,
        main_comp_id: MAIN,
        groups_template: SymbolId("_euroCup".to_owned()),
        knockout_template: SymbolId("_cupWinnersCup".to_owned()),
        associations: Vec::new(),
        cups: Vec::new(),
        access: Vec::new(),
        holders: Vec::new(),
        ranking: Vec::new(),
        guests: Vec::new(),
        world_files: Vec::new(),
        forced: None,
    }
}

/// The engine of `world`: its editions built, its mark, its next game.
fn engine(world: &CupRecordWorld) -> Conti {
    let mut conti = Conti::new();
    conti.holders.season = world.conti_season;
    conti.edition.mark = world.mark;
    let (kind, cup, round) = world.segment;
    conti.segment = (kind != NO_SEGMENT).then(|| Segment {
        cup,
        round,
        kind: RoundKind::Knockout,
        main: false,
        live: false,
        legs: ONE_MATCH_EXTRA_TIME,
        level: TieLevel::Penalties,
        month: 0,
        position: 0,
        clubs: Vec::new(),
    });
    conti
}

/// A kept match as ours.
fn game_of(game: &CupGame) -> SummaryMatch {
    SummaryMatch {
        round: game.round,
        flags: game.flags,
        goals: game.goals,
        penalties: game.penalties,
        teams: game.teams,
    }
}

/// Our kept match as upstream's.
fn game_from(game: &SummaryMatch) -> CupGame {
    CupGame {
        round: game.round,
        flags: game.flags,
        goals: game.goals,
        penalties: game.penalties,
        teams: game.teams,
    }
}

/// Upstream's summary as ours.
fn summary_of(state: &CupRecordState) -> CupSummary {
    CupSummary {
        euro_season: state.euro_season,
        euro_comp: state.euro_comp,
        table: state
            .table
            .iter()
            .map(|&(team, points)| SummaryRow { team, points })
            .collect(),
        euro: state.games.iter().map(game_of).collect(),
        conti_edition: state.conti_edition,
        conti: state.conti.iter().map(game_of).collect(),
    }
}

/// Our summary as upstream's.
fn state_of(summary: &CupSummary) -> CupRecordState {
    CupRecordState {
        euro_season: summary.euro_season,
        euro_comp: summary.euro_comp,
        table: summary
            .table
            .iter()
            .map(|row| (row.team, row.points))
            .collect(),
        games: summary.euro.iter().map(game_from).collect(),
        conti_edition: summary.conti_edition,
        conti: summary.conti.iter().map(game_from).collect(),
    }
}

/// Our run of `calls` in `world` from `state`: a world of no summary (World 1996-97) hears no
/// table nor match.
fn ours(
    world: &CupRecordWorld,
    state: &CupRecordState,
    calls: &[CupRecordCall],
) -> Vec<CupRecordAfter> {
    let cups = cups();
    let phases = if world.phases {
        PhaseContests::new(CONTESTS.map(|id| (id, Format::FourPots)).to_vec())
    } else {
        PhaseContests::none()
    };
    let conti = engine(world);
    let mut summary = summary_of(state);
    calls
        .iter()
        .map(|call| {
            match call {
                CupRecordCall::Reset => summary = CupSummary::default(),
                CupRecordCall::SeasonStart => summary.season_start(),
                CupRecordCall::PhaseEnd {
                    comp_id,
                    teams,
                    points,
                } => {
                    if world.world_2627 {
                        summary.league_phase_ended(
                            (*comp_id, world.seasons),
                            (teams, points),
                            (!world.national).then_some(world.club),
                        );
                    }
                }
                CupRecordCall::Match {
                    comp_id,
                    teams,
                    goals,
                    flags,
                    penalties,
                    league,
                } => {
                    if world.world_2627 {
                        let contest = MatchContest {
                            comp_id: *comp_id,
                            phases: &phases,
                            continental: Some((&cups, &conti)),
                        };
                        let heard = HeardMatch {
                            teams: *teams,
                            goals: *goals,
                            flags: u8::try_from(*flags).expect("a flags byte"),
                            penalties: *penalties,
                            league: *league,
                        };
                        summary.record_match(&contest, &heard);
                    }
                }
            }
            CupRecordAfter {
                state: state_of(&summary),
                euro: world.world_2627 && summary.euro_record().is_some(),
                conti: world.world_2627 && summary.conti_record(&conti).is_some(),
            }
        })
        .collect()
}

/// A team word of the run's.
fn team() -> impl Strategy<Value = u16> {
    prop::sample::select(TEAMS.to_vec())
}

/// A contest of the run's.
fn contest() -> impl Strategy<Value = u8> {
    prop::sample::select(CONTESTS.to_vec())
}

/// A kept match: its stage a low one.
fn game() -> impl Strategy<Value = CupGame> {
    (
        prop_oneof![3 => 0u8..4, 1 => any::<u8>()],
        any::<u8>(),
        [0u8..100, 0u8..100],
        [0u8..100, 0u8..100],
        [team(), team()],
    )
        .prop_map(|(round, flags, goals, penalties, teams)| CupGame {
            round,
            flags,
            goals,
            penalties,
            teams,
        })
}

/// Up to `room` of `item`, now and then nearly full.
fn listed<S: Strategy + 'static>(
    item: impl Fn() -> S,
    room: usize,
) -> impl Strategy<Value = Vec<S::Value>> {
    prop_oneof![
        3 => prop::collection::vec(item(), 0..8),
        1 => prop::collection::vec(item(), room - 2..=room),
    ]
}

/// A summary.
fn summary() -> impl Strategy<Value = CupRecordState> {
    (
        any::<u8>(),
        contest(),
        listed(|| (team(), any::<u8>()), TABLE_ROWS),
        listed(game, EURO_GAMES),
        0u8..4,
        listed(game, CONTI_GAMES),
    )
        .prop_map(
            |(euro_season, euro_comp, table, games, conti_edition, conti)| CupRecordState {
                euro_season,
                euro_comp,
                table,
                games,
                conti_edition,
                conti,
            },
        )
}

/// A world.
fn world() -> impl Strategy<Value = CupRecordWorld> {
    (
        prop::bool::weighted(0.8),
        any::<bool>(),
        team(),
        prop::bool::weighted(0.15),
        any::<u8>(),
        prop_oneof![4 => 0u16..3, 1 => Just(0xFF), 1 => Just(0xFFFF)],
        prop_oneof![4 => Just(EDITION_MARK), 1 => any::<u16>()],
        (
            prop_oneof![1 => Just(NO_SEGMENT), 4 => any::<u8>()],
            any::<u8>(),
            any::<u8>(),
        ),
    )
        .prop_map(
            |(world_2627, phases, club, national, seasons, conti_season, mark, segment)| {
                CupRecordWorld {
                    world_2627,
                    phases,
                    club,
                    national,
                    seasons,
                    conti_season,
                    mark,
                    segment,
                }
            },
        )
}

/// A call.
fn call() -> impl Strategy<Value = CupRecordCall> {
    let phase_end = (
        contest(),
        prop::collection::vec((team(), 0u16..300), 0..=40),
    )
        .prop_map(|(comp_id, rows)| {
            let (teams, points) = rows.into_iter().unzip();
            CupRecordCall::PhaseEnd {
                comp_id,
                teams,
                points,
            }
        });
    let played = (
        contest(),
        [team(), team()],
        [0u16..120, 0u16..120],
        any::<u8>(),
        [0u16..120, 0u16..120],
        prop::bool::weighted(0.3),
    )
        .prop_map(
            |(comp_id, teams, goals, flags, penalties, league)| CupRecordCall::Match {
                comp_id,
                teams,
                goals,
                flags: u16::from(flags),
                penalties,
                league,
            },
        );
    prop_oneof![
        1 => Just(CupRecordCall::Reset),
        1 => Just(CupRecordCall::SeasonStart),
        3 => phase_end,
        15 => played,
    ]
}

/// Our run and upstream's alike.
fn check(world: &CupRecordWorld, state: &CupRecordState, calls: &[CupRecordCall]) {
    let theirs = Oracle::lock().cup_record(world, state, calls);
    assert_eq!(ours(world, state, calls), theirs);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_summary_follows_upstream_s(
        world in world(),
        state in summary(),
        calls in prop::collection::vec(call(), 1..40),
    ) {
        check(&world, &state, &calls);
    }
}

#[test]
fn a_season_s_cups_are_kept_as_upstream_s() {
    let club = TEAMS[3];
    let mut world = CupRecordWorld {
        world_2627: true,
        phases: true,
        club,
        national: false,
        seasons: 4,
        conti_season: 1,
        mark: EDITION_MARK,
        segment: (0, 0x12, 0x23),
    };
    let table = CupRecordCall::PhaseEnd {
        comp_id: PHASE,
        teams: TEAMS.to_vec(),
        points: vec![18, 15, 300, 12, 9, 3],
    };
    let tie = |teams, flags: u16| CupRecordCall::Match {
        comp_id: PHASE,
        teams,
        goals: [2, 1],
        flags,
        penalties: [4, 3],
        league: false,
    };
    let calls = [
        CupRecordCall::Reset,
        table,
        tie([TEAMS[0], club], 0x80),
        tie([club, TEAMS[0]], 0xA2),
        tie([TEAMS[1], TEAMS[2]], 0x80),
        tie([TEAMS[2], TEAMS[1]], 0xAE),
        tie([club, TEAMS[2]], 0x80),
    ];
    let theirs = Oracle::lock().cup_record(&world, &CupRecordState::default(), &calls);
    let last = theirs.last().expect("the calls'");
    assert_eq!(last.state.games.len(), 5);
    assert!(last.euro);
    assert_eq!(ours(&world, &CupRecordState::default(), &calls), theirs);
    world.phases = false;
    let conti = [CupRecordCall::Match {
        comp_id: MAIN,
        teams: [club, TEAMS[4]],
        goals: [1, 1],
        flags: 0x80,
        penalties: [0, 0],
        league: true,
    }];
    let theirs = Oracle::lock().cup_record(&world, &CupRecordState::default(), &conti);
    assert_eq!(theirs[0].state.conti.len(), 1);
    assert!(theirs[0].conti);
    assert_eq!(ours(&world, &CupRecordState::default(), &conti), theirs);
}
