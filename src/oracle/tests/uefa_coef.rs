//! `openswos_core::competition::uefa_coef` against upstream's src/uefa_coef.c: random seeds (or
//! none), a world with league phases or not, World 2026-27's second team files (its completed
//! package's numbering); a fresh state or a random one; a run of operations (a league phase's
//! clubs drawn, results, its end, knockouts drawn, pot keys, a club's coefficient, an
//! association's rank, the season's close with random holders and qualifying points, a reset),
//! each one's answer and the whole state after it alike. Without the completed package (`just
//! world_complete_2627`) the check is skipped; without upstream's checkout the oracle is not
//! built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};
use openswos_core::World;
use openswos_core::competition::table::Score;
use openswos_core::competition::uefa_coef::{
    ClubCoef, CoefWorld, Coefficients, QualifyingPoints, SeedAssociation, SeedClub, UefaSeeds,
};
use openswos_oracle::Oracle;
use openswos_oracle::uefa_coef::{
    ASSOCIATIONS, CUPS, CoefAnswer, CoefOp, CoefSetup, CoefState, KNOCKOUT_CLUBS, PHASE_CLUBS,
    SEASONS, SeedsSetup,
};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use proptest::collection::vec;
use proptest::prelude::*;

/// The countries the clubs are of, besides the second files: Albania, England, Italy,
/// Argentina, Liechtenstein, and a file past the world's.
const COUNTRIES: [u8; 6] = [0, 8, 20, 43, 90, 250];

/// A club's ordinals drawn (few: the same clubs met again).
const ORDINALS: u8 = 6;

/// The clubs the state holds at most.
const CLUBS: usize = 1024;

/// A knockout draw's clubs drawn at most: past the 16 upstream takes.
const DRAWN_MAX: usize = 18;

/// The competition ids drawn: the three cups and one past them.
const COMPETITIONS: u8 = 4;

/// The stages drawn: from before the first to past the final.
const STAGES: std::ops::Range<i32> = -1..6;

/// The associations seeded at most: the ranking's 64 and one past.
const ASSOCIATIONS_MAX: usize = 65;

/// World 2026-27, completed, none without the package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// The second team files' numbers.
fn second_files(world: &World) -> Vec<u8> {
    world
        .team_numbering()
        .second_files
        .iter()
        .map(|second| second.file.0)
        .collect()
}

/// A team file: a country of [`COUNTRIES`], or a second file.
fn file(seconds: Vec<u8>) -> BoxedStrategy<u8> {
    let countries = prop::sample::select(COUNTRIES.to_vec());
    if seconds.is_empty() {
        countries.boxed()
    } else {
        prop_oneof![3 => countries, 1 => prop::sample::select(seconds)].boxed()
    }
}

/// A team word.
fn team(seconds: Vec<u8>) -> BoxedStrategy<u16> {
    (file(seconds), 0..ORDINALS)
        .prop_map(|(file, ordinal)| u16::from_be_bytes([file, ordinal]))
        .boxed()
}

/// A season's thousandths of points: mostly real ones, now and then any.
fn thousandths() -> BoxedStrategy<u32> {
    prop_oneof![4 => 0u32..20_000, 1 => any::<u32>()].boxed()
}

/// The seeds, or none.
fn seeds(seconds: Vec<u8>) -> BoxedStrategy<Option<UefaSeeds>> {
    let association = (
        file(seconds.clone()),
        [
            thousandths(),
            thousandths(),
            thousandths(),
            thousandths(),
            thousandths(),
        ],
    )
        .prop_map(|(country, seasons)| SeedAssociation {
            country: TeamFileNumber(country),
            seasons,
        });
    let club = (
        team(seconds.clone()),
        prop_oneof![4 => 0u16..30, 1 => any::<u16>()],
    )
        .prop_map(|(team, units)| {
            let [file, ordinal] = team.to_be_bytes();
            SeedClub {
                team: TeamId {
                    file: TeamFileNumber(file),
                    ordinal: TeamOrdinal(ordinal),
                },
                units,
            }
        });
    prop_oneof![
        1 => Just(None),
        6 => (
            prop_oneof![4 => vec(association.clone(), 1..12), 1 => vec(association, 0..=ASSOCIATIONS_MAX)],
            vec(club, 0..40),
            any::<u8>(),
        )
            .prop_map(|(associations, clubs, cup_only)| Some(UefaSeeds {
                associations,
                clubs,
                cup_only: TeamFileNumber(cup_only),
            })),
    ]
    .boxed()
}

/// A state: a fresh one, or one of random fields (the ring within its 5).
fn state(seconds: Vec<u8>) -> BoxedStrategy<Coefficients> {
    let club = (team(seconds.clone()), any::<u16>(), any::<[u16; SEASONS]>()).prop_map(
        |(team, points, seasons)| ClubCoef {
            team,
            points,
            seasons,
        },
    );
    let random = (
        (0u8..2, 0..u8::try_from(SEASONS).expect("5"), 0u8..2),
        vec(
            (any::<u8>(), any::<u8>(), any::<u32>(), any::<u32>()),
            0..12,
        ),
        prop_oneof![4 => vec(club.clone(), 0..30), 1 => vec(club, CLUBS - 4..=CLUBS)],
        (
            [0..=16u8, 0..=16u8, 0..=16u8],
            vec(team(seconds.clone()), KNOCKOUT_CLUBS * CUPS),
            vec(prop_oneof![team(seconds), Just(0)], 2 * CUPS),
            [0u8..2, 0u8..2, 0u8..2],
        ),
    )
        .prop_map(
            |((init, ring, done), associations, clubs, (counts, previous, finals, ended))| {
                let mut state = Coefficients::new();
                (state.init, state.ring, state.done) = (init, ring, done);
                for (association, teams, points, season) in associations {
                    let at = usize::from(association);
                    state.teams[at] = teams;
                    state.points[at] = points;
                    state.seasons[usize::from(ring)][at] = season;
                }
                state.clubs = clubs;
                state.previous_counts = counts;
                for (cup, chunk) in previous.chunks(KNOCKOUT_CLUBS).enumerate() {
                    state.previous[cup].copy_from_slice(chunk);
                }
                for (cup, chunk) in finals.chunks(2).enumerate() {
                    state.finals[cup].copy_from_slice(chunk);
                }
                state.phase_ended = ended;
                state
            },
        );
    prop_oneof![1 => Just(Coefficients::new()), 2 => random].boxed()
}

/// An operation.
fn op(seconds: Vec<u8>) -> BoxedStrategy<CoefOp> {
    let team = || team(seconds.clone());
    let comp = || 0..COMPETITIONS;
    prop_oneof![
        1 => Just(CoefOp::Reset),
        3 => (comp(), vec(team(), 0..=PHASE_CLUBS)).prop_map(|(comp, teams)| CoefOp::StageStart(comp, teams)),
        6 => (comp(), team(), team(), 0u16..4, 0u16..4).prop_map(|(comp, home, away, g1, g2)| CoefOp::Result(comp, home, away, g1, g2)),
        2 => (comp(), vec(team(), PHASE_CLUBS)).prop_map(|(comp, order)| CoefOp::PhaseEnd(comp, order.try_into().expect("36"))),
        3 => (comp(), STAGES, vec(team(), 0..=DRAWN_MAX)).prop_map(|(comp, stage, teams)| CoefOp::Draw(comp, stage, teams)),
        3 => (comp(), team(), prop_oneof![0u32..2000, any::<u32>()], prop_oneof![team(), Just(0)])
            .prop_map(|(comp, team, value, holder)| CoefOp::PotKey(comp, team, value, holder)),
        1 => (comp(), team(), any::<u32>()).prop_map(|(comp, team, value)| CoefOp::PotKey(comp, team, value, team)),
        2 => team().prop_map(CoefOp::Club),
        2 => prop_oneof![prop::sample::select(COUNTRIES.to_vec()), any::<u8>()].prop_map(CoefOp::AssociationRank),
        2 => (
            [team(), team(), team()],
            vec((team(), prop_oneof![Just(4u8), Just(12u8), any::<u8>()], any::<bool>()), 0..12),
        )
            .prop_map(|(holders, points)| CoefOp::Close(holders, points)),
    ]
    .boxed()
}

/// A case: the seeds, league phases or not, the state, the operations.
fn case(
    seconds: Vec<u8>,
) -> impl Strategy<Value = (Option<UefaSeeds>, bool, Coefficients, Vec<CoefOp>)> {
    (
        seeds(seconds.clone()),
        prop_oneof![5 => Just(true), 1 => Just(false)],
        state(seconds.clone()),
        vec(op(seconds), 1..40),
    )
}

/// `state` as the oracle's.
fn oracle_state(state: &Coefficients) -> CoefState {
    CoefState {
        init: state.init,
        ring: state.ring,
        done: state.done,
        teams: state.teams,
        points: state.points,
        seasons: state.seasons,
        clubs: state
            .clubs
            .iter()
            .map(|club| (club.team, club.points, club.seasons))
            .collect(),
        previous_counts: state.previous_counts,
        previous: state.previous,
        finals: state.finals,
        phase_ended: state.phase_ended,
    }
}

/// Where `ours` and `upstream` differ.
fn differences(ours: &CoefState, upstream: &CoefState) -> String {
    let mut found = Vec::new();
    let fields = [
        ("init", ours.init == upstream.init),
        ("ring", ours.ring == upstream.ring),
        ("done", ours.done == upstream.done),
        ("teams", ours.teams == upstream.teams),
        ("points", ours.points == upstream.points),
        ("seasons", ours.seasons == upstream.seasons),
        (
            "previous_counts",
            ours.previous_counts == upstream.previous_counts,
        ),
        ("previous", ours.previous == upstream.previous),
        ("finals", ours.finals == upstream.finals),
        ("phase_ended", ours.phase_ended == upstream.phase_ended),
    ];
    found.extend(
        fields
            .iter()
            .filter(|(_, same)| !same)
            .map(|(name, _)| (*name).to_owned()),
    );
    found.extend(
        ours.clubs
            .iter()
            .zip(&upstream.clubs)
            .enumerate()
            .filter(|(_, (ours, upstream))| ours != upstream)
            .take(4)
            .map(|(index, (ours, upstream))| format!("club {index}: {ours:?} != {upstream:?}")),
    );
    if ours.clubs.len() != upstream.clubs.len() {
        found.push(format!(
            "clubs: {} != {}",
            ours.clubs.len(),
            upstream.clubs.len()
        ));
    }
    found.join("; ")
}

/// `op` on `state` in `world`: its answer as the oracle's.
fn port(world: &CoefWorld<'_>, state: &mut Coefficients, op: &CoefOp) -> CoefAnswer {
    match op {
        CoefOp::Reset => {
            state.reset();
            CoefAnswer::None
        }
        CoefOp::StageStart(comp, teams) => {
            state.stage_start(world, *comp, teams);
            CoefAnswer::None
        }
        &CoefOp::Result(comp, home, away, goals1, goals2) => {
            let score = Score {
                home: goals1,
                away: goals2,
            };
            state.result(world, comp, (home, away), score);
            CoefAnswer::None
        }
        CoefOp::PhaseEnd(comp, order) => {
            state.phase_end(world, *comp, order);
            CoefAnswer::None
        }
        CoefOp::Draw(comp, stage, teams) => {
            state.draw(world, (*comp, *stage), teams);
            CoefAnswer::None
        }
        &CoefOp::PotKey(comp, team, value, holder) => {
            CoefAnswer::Number(state.pot_key(world, (comp, team), value, holder))
        }
        &CoefOp::Club(team) => CoefAnswer::Number(state.club_coefficient(world, team)),
        &CoefOp::AssociationRank(country) => {
            CoefAnswer::Rank(state.association_rank(world, TeamFileNumber(country)))
        }
        CoefOp::Close(holders, points) => {
            let points: Vec<QualifyingPoints> = points
                .iter()
                .map(|&(team, units, counted)| QualifyingPoints {
                    team,
                    units,
                    counted,
                })
                .collect();
            let closed = state
                .close_season(world, *holders, || points)
                .expect("the ring within its 5");
            CoefAnswer::Closed(
                closed.map(|ranking| ranking.iter().map(|country| country.0).collect()),
            )
        }
    }
}

/// The run of `ops` from `state` alike on both sides, each operation's answer and the state
/// after it.
fn check(
    world: &World,
    (seeds, phases, mut state, ops): (Option<UefaSeeds>, bool, Coefficients, Vec<CoefOp>),
) -> Result<(), TestCaseError> {
    let setup = CoefSetup {
        seeds: seeds.as_ref().map(|seeds| SeedsSetup {
            associations: seeds
                .associations
                .iter()
                .map(|association| (association.country.0, association.seasons))
                .collect(),
            clubs: seeds
                .clubs
                .iter()
                .map(|club| {
                    (
                        u16::from_be_bytes([club.team.file.0, club.team.ordinal.0]),
                        club.units,
                    )
                })
                .collect(),
            cup_only: seeds.cup_only.0,
        }),
        phases,
        second_files: world
            .team_numbering()
            .second_files
            .iter()
            .map(|second| (second.country.0, second.file.0))
            .collect(),
    };
    let coef_world = CoefWorld {
        seeds: seeds.as_ref(),
        phases,
        numbering: world.team_numbering(),
    };
    let mut oracle = Oracle::lock();
    let mut upstream = oracle_state(&state);
    for (step, op) in ops.iter().enumerate() {
        let (answer, after) = oracle.uefa_coef(&setup, &upstream, op);
        let ours = port(&coef_world, &mut state, op);
        prop_assert_eq!(&ours, &answer, "step {}: {:?}", step, op);
        let mirrored = oracle_state(&state);
        prop_assert!(
            mirrored == after,
            "step {step}: {op:?}: the states differ: {}",
            differences(&mirrored, &after)
        );
        upstream = after;
    }
    Ok(())
}

/// The second team files of the world, none without the package.
fn seconds() -> Vec<u8> {
    WORLD.as_ref().map(second_files).unwrap_or_default()
}

proptest! {
    #[test]
    fn the_coefficients_are_upstream_s(world_case in case(seconds())) {
        let Some(world) = WORLD.as_ref() else {
            return Ok(());
        };
        check(world, world_case)?;
    }
}

#[test]
fn the_completed_package_is_there_or_skipped() {
    openswos_test_utils::require!(world_2026_27_completed_path());
    assert!(WORLD.is_some());
}

#[test]
fn associations_are_256_files() {
    assert_eq!(
        ASSOCIATIONS,
        openswos_core::competition::uefa_coef::ASSOCIATIONS
    );
}
