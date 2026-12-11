//! `openswos_core::competition::uefa_access` against upstream's src/uefa_access.c (the SWOS
//! 96/97 Mod's uefaq.c): worlds made as the career's season end makes them (each association
//! present by rank its top 9 and cup winner at its index, some its places past 9th from the
//! 553rd club on, holders seen or not, the European
//! Performance Spots, the career club or none, a forced round), some associations' league cup
//! winners and play-off specs (World 2026-27's, and 'europe' ones of every member code), the
//! cup-only association; a season played (`uq_season`) over a state of stale lists, then the
//! career club's ties resolved one by one with random results (`uq_resolve`), then the ties'
//! points (`uq_coef`). Every output, the state after each, is upstream's. The league tables'
//! colours of every rank (`UefaAccess_PlaceColours`) are upstream's.
//! Without upstream's checkout the oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_core::competition::uefa_access::{
    Association, Club, Cup, HolderStatus, Input, QualifyingState, RANK_SLOTS, Resolution, Round,
    SeenClub, Tie, place_colours, season,
};
use openswos_oracle::Oracle;
use openswos_oracle::uefa_access::{
    CLUB_SLOTS, LEAGUE_PLACES, PHASE_CLUBS, QualClub, QualResolved, QualSetup, QualState,
};
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::Index;

/// The ranks of the access list.
const RANKS: usize = 55;

/// An association's clubs' slots (its top 9 and its cup winner's).
const SLOTS: usize = 10;

/// An association's top places (`NL - 1`).
const TOP_PLACES: usize = 9;

/// An association's places past 9th at most (`NLP - 9`).
const DEEP: u8 = 7;

/// The clubs seen of a world's (`nclub`: 550 with a record, 3 holders' of none).
const CLUBS: usize = 553;

/// The clubs with a record.
const RECORDED: usize = 550;

/// Upstream's round of none (`NR`).
const NO_ROUND: u8 = 22;

/// Upstream's league phase of none (`dest`).
const NO_CUP: u8 = 3;

/// The team file of rank 1's clubs (the others' following).
const FIRST_FILE: u16 = 20;

/// The team file of the holders of no record.
const HOLDER_FILE: u16 = 200;

/// How far a Mod team word's ordinal is shifted.
const ORDINAL_SHIFT: u16 = 8;

/// The results steps a case walks.
const STEPS: usize = 8;

/// A 'europe' play-off's kind byte.
const EUROPE: u8 = 2;

/// World 2026-27's play-off specs, then 'europe' ones of every member code: entrants by place,
/// the best without Europe, the league cup's winner; a pairing by place; winners' codes.
static SPECS: LazyLock<Vec<Vec<u8>>> = LazyLock::new(|| {
    let mut specs: Vec<Vec<u8>> = Oracle::lock()
        .world_2627_playoff_specs()
        .into_iter()
        .map(|(_, spec)| spec)
        .collect();
    specs.push(vec![
        EUROPE, 2, 1, 0, 0, 0, // two entrants, one round
        0, 0, 10, 16, 0, 0, 11, 16, // from the 10th and the 11th
        1, 2, 0, 3, 0, 0, 0, 1, // their tie
        0,
    ]);
    specs.push(vec![
        EUROPE, 4, 2, 0, 0, 0, // four entrants, two rounds
        0, 0, 5, 9, 0, 0, 6, 9, 1, 0, 0, 0, 2, 0, 4, 7, // places 5 and 6, the best, the cup's
        2, 2, 0, 0, 4, 0, 0, 1, 2, 3, // two ties paired by place
        1, 1, 0, 2, 0, 0, 0x80, 0x81, // the final, one match, extra time and the better
        0,
    ]);
    specs.push(vec![
        1, 2, 1, 0, 0, 0, 0, 0, 2, 3, 0, 0, 3, 4, 1, 2, 0, 1, 0, 0, 0,
        1, // another kind first
        EUROPE, 3, 2, 0, 0, 0, 0, 0, 7, 9, 0, 0, 8, 9, 0, 0, 9, 9, // three from places 7 to 9
        1, 1, 0, 0, 3, 0, 1, 2, // a tie paired by place (an odd count)
        1, 2, 0, 1, 0, 0, 0x80, 0, // its winner against the first entrant
        0,
    ]);
    specs
});

/// A test case: the world's input and the results walked.
#[derive(Debug, Clone)]
struct Case {
    /// The draws' seed.
    seed: u32,
    /// The ranks the world has at most.
    ranks: usize,
    /// Each rank present.
    present: Vec<bool>,
    /// Each rank's league clubs.
    league: Vec<usize>,
    /// Each rank's places past 9th (with its top 9 all there), while there are clubs' slots.
    deep: Vec<u8>,
    /// Each rank's cup winner: 0 none, 1 to 9 its league's, 10 its own.
    cup: Vec<u8>,
    /// Each club slot's coefficient.
    coefficients: Vec<u32>,
    /// Each club slot's strength.
    strengths: Vec<u32>,
    /// Each holder: 0 none, 1 a club seen, 2 its own of no record; the club seen.
    holders: Vec<(u8, Index)>,
    /// The European Performance Spots' ranks.
    spots: [u8; 2],
    /// The career club, none none.
    manager: Option<Index>,
    /// The forced round (0 none).
    force: u8,
    /// League cups' winners: the rank, the place.
    league_cups: Vec<(Index, usize)>,
    /// Play-offs: the rank, the spec.
    playoffs: Vec<(Index, Index)>,
    /// The cup-only association's rank, none none.
    cup_only: Option<Index>,
    /// The state's stale lists.
    stale: Vec<u16>,
    /// The results of each step.
    results: Vec<u8>,
    /// The ties played of each step past the first.
    played: Vec<u8>,
}

/// A case.
fn case() -> impl Strategy<Value = Case> {
    let world = (
        any::<u32>(),
        prop_oneof![2 => Just(RANKS), 2 => 40..=RANKS, 1 => 3..=20usize],
        vec(prop::bool::weighted(0.9), RANKS),
        vec(
            prop_oneof![8 => Just(TOP_PLACES), 1 => 0..=TOP_PLACES],
            RANKS,
        ),
        vec(prop_oneof![6 => Just(0u8), 1 => 1..=DEEP], RANKS),
        vec(0..=10u8, RANKS),
        vec(prop_oneof![1 => 0..50u32, 3 => 0..3000u32], CLUB_SLOTS),
        vec(0..=4080u32, CLUB_SLOTS),
    );
    let rest = (
        vec(
            (
                prop_oneof![2 => Just(0u8), 2 => Just(1u8), 1 => Just(2u8)],
                any::<Index>(),
            ),
            3,
        ),
        (0..=55u8, 0..=55u8),
        prop::option::weighted(0.7, any::<Index>()),
        prop_oneof![8 => Just(0u8), 1 => 0..=23u8],
        vec((any::<Index>(), 0..LEAGUE_PLACES), 0..4),
        vec((any::<Index>(), any::<Index>()), 0..8),
        prop::option::weighted(0.2, any::<Index>()),
        vec(any::<u16>(), 3 * PHASE_CLUBS),
        vec(any::<u8>(), STEPS),
        vec(0..=7u8, STEPS),
    );
    (world, rest).prop_map(
        |(
            (seed, ranks, present, league, deep, cup, coefficients, strengths),
            (
                holders,
                spots,
                manager,
                force,
                league_cups,
                playoffs,
                cup_only,
                stale,
                results,
                played,
            ),
        )| Case {
            seed,
            ranks,
            present,
            league,
            deep,
            cup,
            coefficients,
            strengths,
            holders,
            spots: [spots.0, spots.1],
            manager,
            force,
            league_cups,
            playoffs,
            cup_only,
            stale,
            results,
            played,
        },
    )
}

/// Upstream's input of `case`, as `UefaQual_Country` and `UefaQual_Fill` make it.
fn setup(case: &Case) -> QualSetup {
    let mut setup = QualSetup {
        seed: case.seed,
        present: [0; RANK_SLOTS],
        eps: case.spots,
        hold: [0; 3],
        clubs: vec![QualClub::default(); CLUBS],
        league: [[0; LEAGUE_PLACES]; RANK_SLOTS],
        cup: [0; RANK_SLOTS],
        manager: 0,
        force: case.force,
        lcup: [0; RANK_SLOTS],
        eplay: Vec::new(),
        cup_only_file: 0,
    };
    let mut seen = Vec::new();
    let present: Vec<usize> = (1..=case.ranks)
        .filter(|&rank| case.present[rank - 1])
        .collect();
    for &rank in &present {
        setup.present[rank] = 1;
        let file = FIRST_FILE + u16::try_from(rank).expect("a rank");
        let mut club = |slot: usize, setup: &mut QualSetup| {
            let index = (rank - 1) * SLOTS + slot;
            setup.clubs[index] = QualClub {
                id: file | u16::try_from(slot).expect("a slot") << ORDINAL_SHIFT,
                rank: u8::try_from(rank).expect("a rank"),
                coef: case.coefficients[index],
                strength: case.strengths[index],
            };
            seen.push(index);
            u16::try_from(index + 1).expect("553 clubs")
        };
        for place in 0..case.league[rank - 1] {
            setup.league[rank][place] = club(place, &mut setup);
        }
        let cup = usize::from(case.cup[rank - 1]);
        if cup == SLOTS {
            setup.cup[rank] = club(TOP_PLACES, &mut setup);
        } else if (1..=case.league[rank - 1]).contains(&cup) {
            setup.cup[rank] = setup.league[rank][cup - 1];
        }
        if case.league[rank - 1] == TOP_PLACES {
            for past in 0..usize::from(case.deep[rank - 1]) {
                let index = setup.clubs.len();
                if index >= CLUB_SLOTS {
                    break;
                }
                setup.clubs.push(QualClub {
                    id: file | u16::try_from(SLOTS + past).expect("a slot") << ORDINAL_SHIFT,
                    rank: u8::try_from(rank).expect("a rank"),
                    coef: case.coefficients[index],
                    strength: case.strengths[index],
                });
                seen.push(index);
                setup.league[rank][TOP_PLACES + past] =
                    u16::try_from(index + 1).expect("600 clubs");
            }
        }
    }
    let pick = |index: &Index, from: &[usize]| (!from.is_empty()).then(|| *index.get(from));
    for (holder, &(kind, ref index)) in case.holders.iter().enumerate() {
        setup.hold[holder] = match (kind, pick(index, &seen)) {
            (1, Some(club)) => u16::try_from(club + 1).expect("553 clubs"),
            (2, _) => {
                let club = RECORDED + holder;
                setup.clubs[club] = QualClub {
                    id: HOLDER_FILE + u16::try_from(holder).expect("3 holders"),
                    rank: u8::try_from(holder + 1).expect("a rank"),
                    coef: case.coefficients[club],
                    strength: case.strengths[club],
                };
                u16::try_from(club + 1).expect("553 clubs")
            }
            _ => 0,
        };
    }
    if let Some(club) = case.manager.as_ref().and_then(|index| pick(index, &seen)) {
        setup.manager = u16::try_from(club + 1).expect("553 clubs");
    }
    for (rank, place) in &case.league_cups {
        if let Some(rank) = pick(rank, &present)
            && setup.league[rank][*place] != 0
        {
            setup.lcup[rank] = setup.league[rank][*place];
        }
    }
    for (rank, spec) in &case.playoffs {
        if let Some(rank) = pick(rank, &present)
            && !setup.eplay.iter().any(|(at, _)| *at == rank)
        {
            setup.eplay.push((rank, spec.get(&SPECS).clone()));
        }
    }
    if let Some(rank) = case
        .cup_only
        .as_ref()
        .and_then(|index| pick(index, &present))
        && setup.league[rank][0] != 0
    {
        setup.cup_only_file =
            u8::try_from(FIRST_FILE + u16::try_from(rank).expect("a rank")).expect("a file");
    }
    setup
}

/// `club` (upstream's index + 1, 0 none) as ours.
fn club(number: u16) -> Option<Club> {
    number.checked_sub(1).map(Club)
}

/// Upstream's number of `club`.
fn number(club: Option<Club>) -> u16 {
    club.map_or(0, |club| club.0 + 1)
}

/// Our input of `setup`.
fn input(setup: &QualSetup) -> Input<'_> {
    let mut associations = [Association::default(); RANK_SLOTS];
    for (rank, association) in associations.iter_mut().enumerate() {
        association.present = setup.present[rank] != 0;
        association.league = setup.league[rank].map(club);
        association.cup = club(setup.cup[rank]);
        association.league_cup = club(setup.lcup[rank]);
        association.europe_playoffs = setup
            .eplay
            .iter()
            .find(|(at, _)| *at == rank)
            .map(|(_, spec)| spec.as_slice());
    }
    Input {
        seed: setup.seed,
        associations,
        performance_spots: setup.eps,
        holders: setup.hold.map(club),
        clubs: setup
            .clubs
            .iter()
            .map(|club| SeenClub {
                id: club.id,
                rank: club.rank,
                coefficient: club.coef,
                strength: club.strength,
            })
            .collect(),
        manager: club(setup.manager),
        force: Round::try_from(setup.force).ok(),
        cup_only_file: setup.cup_only_file,
    }
}

/// Our state of upstream's.
fn ours(state: &QualState) -> QualifyingState {
    QualifyingState {
        mark: state.mark,
        manager: state.m,
        stand_in: state.s,
        stand_in_cup: Cup::try_from(state.sc).expect("a cup"),
        ties_played: state.k,
        results: state.res,
        bracket: state
            .br
            .iter()
            .map(|&(round, through, first, second)| Tie {
                round: Round::try_from(round).expect("a round"),
                first_through: through != 0,
                first,
                second,
            })
            .collect(),
        list_counts: state.gn,
        lists: state.gl,
    }
}

/// Upstream's state of ours.
fn theirs(state: &QualifyingState) -> QualState {
    QualState {
        mark: state.mark,
        m: state.manager,
        s: state.stand_in,
        sc: u8::try_from(state.stand_in_cup.index()).expect("3 cups"),
        k: state.ties_played,
        res: state.results,
        gn: state.list_counts,
        gl: state.lists,
        br: state
            .bracket
            .iter()
            .map(|tie| {
                (
                    u8::try_from(tie.round.index()).expect("22 rounds"),
                    u8::from(tie.first_through),
                    tie.first,
                    tie.second,
                )
            })
            .collect(),
    }
}

/// Upstream's round byte of `round`.
fn round_byte(round: Option<Round>) -> u8 {
    round.map_or(NO_ROUND, |round| {
        u8::try_from(round.index()).expect("22 rounds")
    })
}

/// Our resolution as upstream's.
fn resolved(resolution: &Resolution) -> QualResolved {
    match resolution {
        Resolution::Next { round, opponent } => {
            QualResolved::Next(round_byte(Some(*round)), *opponent)
        }
        Resolution::Done { destination, lists } => QualResolved::Done(
            destination.map_or(NO_CUP, |cup| u8::try_from(cup.index()).expect("3 cups")),
            lists.clone(),
        ),
    }
}

/// The stale state a case starts from.
fn stale(case: &Case) -> QualState {
    let mut state = QualState::default();
    for (slot, &word) in state.gl.iter_mut().flatten().zip(&case.stale) {
        *slot = word;
    }
    state
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn a_season_and_its_ties_are_upstream_s(case in case()) {
        LazyLock::force(&SPECS);
        let setup = setup(&case);
        let mut oracle = Oracle::lock();
        let start = stale(&case);
        let upstream = oracle.uq_season(&setup, &start);
        let input = input(&setup);
        let mut state = ours(&start);
        let ported = season(&input, &mut state).expect("a valid input");

        let out = &upstream.out;
        prop_assert_eq!(&theirs(&state), &upstream.state);
        let phases = ported.league_phases.clone().map(|list| {
            list.into_iter().map(|club| number(Some(club))).collect::<Vec<_>>()
        });
        prop_assert_eq!(&phases, &out.ls);
        let status = ported.status.map(|status| match status {
            HolderStatus::NoHolder => 0,
            HolderStatus::League => 1,
            HolderStatus::Own => 2,
        });
        prop_assert_eq!(status, out.status);
        prop_assert_eq!(ported.entries, usize::from(out.nent));
        let round_of: Vec<u8> = ported.round_of.iter().map(|&round| round_byte(round)).collect();
        prop_assert_eq!(&round_of, &out.round_of);
        let last: Vec<u8> = ported.last.iter().map(|&round| round_byte(round)).collect();
        prop_assert_eq!(&last, &out.last);
        let ties: Vec<(u8, u16, u8)> = ported
            .manager_ties
            .iter()
            .map(|tie| (round_byte(Some(tie.round)), number(Some(tie.opponent)), u8::from(tie.won)))
            .collect();
        prop_assert_eq!(&ties, &out.manager_ties);
        prop_assert_eq!(number(ported.stand_in), out.standin);
        let lists = ported.lists.clone().map(|list| {
            list.into_iter().map(|club| number(Some(club))).collect::<Vec<_>>()
        });
        prop_assert_eq!(&lists, &out.gl);
        prop_assert_eq!(ported.keeps.map(u8::from), out.hkeep);
        prop_assert_eq!(&ported.opponents, &upstream.pot);

        for step in 0..STEPS {
            if step > 0 {
                state.ties_played = case.played[step];
            }
            state.results = case.results[step];
            let resolution = state.resolve();
            prop_assert_eq!(resolved(&resolution), oracle.uq_resolve(&theirs(&state)));
        }
        let (points, after) = oracle.uq_coef(&theirs(&state));
        let ported_points: Vec<(u16, u8, u8)> = state
            .coefficient_points()
            .iter()
            .map(|point| (point.team.swap_bytes(), point.units, u8::from(point.counted)))
            .collect();
        prop_assert_eq!(&ported_points, &points);
        prop_assert_eq!(&theirs(&state), &after);
    }
}

#[test]
fn a_table_s_european_places_are_upstream_s() {
    let mut oracle = Oracle::lock();
    for rank in 0..=60u8 {
        for places in 0..=12 {
            let (found, colours) = oracle.uefa_place_colours(i32::from(rank), places);
            let ported = place_colours(rank, places);
            assert_eq!(ported.is_some(), found != 0, "rank {rank}");
            assert_eq!(
                ported.unwrap_or_else(|| vec![0; places]),
                colours,
                "rank {rank}, {places}"
            );
        }
    }
}

#[test]
fn world_2627_has_europe_play_offs() {
    assert!(SPECS.len() > 2, "World 2026-27's play-off specs");
}
