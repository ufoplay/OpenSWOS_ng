//! `openswos_core::competition::world_playoff`'s knockout of a play-off of the league's spec
//! against upstream's src/world_playoff.c (M8 #6i5a): random contests of World 2026-27's
//! play-offs (a few team words among the entrants, one club twice now and then; any priorities,
//! points close to a round's gap; ties decided or not; a round under way), each asked one of
//! the knockout's functions (its game rounds, a round's members, a game round's ties built, a
//! round's byes, the career club's result, a stage title decided and its `then_build`): the
//! answers and the state after alike. Without upstream's checkout the oracle is not built and
//! these tests are not either.
#![cfg(not(oracle_unavailable))]

use openswos_core::competition::rules_library::{League, spec_at};
use openswos_core::competition::world_playoff::{
    ContestKind, Entrant, GameRound, PlayoffState, RoundTie, StageKnockout, StageTitles, TieResult,
    games, round_at, rounds,
};
use openswos_oracle::Oracle;
use openswos_oracle::world_playoff::{
    ENTRANTS, KnockoutAfter, KnockoutOp, KnockoutSetup, TitleAfter,
};
use proptest::collection::vec;
use proptest::prelude::*;
use std::sync::LazyLock;

/// No entrant (`NOC`).
const NOC: u8 = 0xFF;

/// [`ENTRANTS`] as a byte.
const ENTRANTS_BYTE: u8 = 32;

/// A round's ties `k_members` takes (its pairing's room: 16 ties).
const MEMBER_TIES: u8 = 16;

/// The team words the entrants take.
const WORDS: [u16; 6] = [0x0101, 0x0102, 0x0203, 0x0204, 0x1F05, 0x1F06];

/// A World 2026-27 play-off: its league's country, its number, its bytes from its header on,
/// the play-off its end builds (none for none).
#[derive(Debug, Clone)]
struct PlayOff {
    country: u8,
    index: u8,
    spec: Vec<u8>,
    then: Option<u8>,
}

/// World 2026-27's play-offs of a knockout's shape (rounds within their bytes), each league's
/// last spec of its country (as upstream's `playoffs_of` finds it).
static PLAY_OFFS: LazyLock<Vec<PlayOff>> = LazyLock::new(|| {
    let tables = Oracle::lock().world_2627_season_tables();
    let mut leagues: Vec<(u8, Vec<u8>, Vec<u8>, usize)> = Vec::new();
    for league in &tables.playoffs {
        leagues.retain(|(country, ..)| *country != league.country);
        if let Some(spec) = &league.spec {
            leagues.push((
                league.country,
                spec.clone(),
                league.then.clone(),
                league.names.len(),
            ));
        }
    }
    let mut found = Vec::new();
    for (country, spec, then, names) in leagues {
        let league = League {
            spec: Some(spec),
            ..League::default()
        };
        let mut index = 0;
        while let Ok(Some(bytes)) = spec_at(&league, index) {
            let shaped = rounds(bytes).is_some_and(|count| {
                count >= 1
                    && round_at(bytes, i32::from(count)).is_some_and(|end| end <= bytes.len())
            });
            let number = u8::try_from(index).expect("a few play-offs");
            if shaped {
                found.push(PlayOff {
                    country,
                    index: number,
                    spec: bytes.to_vec(),
                    then: then
                        .get(usize::from(number))
                        .filter(|_| usize::from(number) < names)
                        .and_then(|&then| then.checked_sub(1)),
                });
            }
            index += 1;
        }
    }
    found
});

/// A case: a play-off (World 2026-27's, or a test league's: the setup's spec), the state, the
/// function.
#[derive(Debug, Clone)]
struct Case {
    play_off: PlayOff,
    setup: KnockoutSetup,
    op: KnockoutOp,
}

/// A test league's country (none of World 2026-27's).
const TEST_COUNTRY: u8 = 0xEE;

/// A test league's play-off: a knockout of 2 to 12 entrants, a first round of their ties, then
/// rounds of its ties' winners and losers, entrants and the round before's best placed loser;
/// any legs, host, level tie's rule, pairing and a small gap.
fn test_play_off() -> impl Strategy<Value = Vec<u8>> {
    (2..=12u8, 1..=4u8, 1..=2usize).prop_flat_map(|(entrants, ties, later)| {
        let rule = (
            prop::sample::select(vec![1u8, 2, 3]),
            prop::sample::select(vec![0u8, 1, 3, 0x81]),
            0..7u8,
            prop::sample::select(vec![0u8, 2, 4, 0x80]),
            prop_oneof![1 => Just(0u8), 1 => 1..5u8],
        );
        let first = (rule.clone(), vec(0..entrants, 2 * usize::from(ties)));
        let code = prop_oneof![
            2 => (0..ties).prop_map(|tie| 0x80 | tie),
            2 => (0..ties).prop_map(|tie| 0xC0 | tie),
            1 => Just(0x3F_u8),
            1 => 0..entrants,
        ];
        let next = (
            rule,
            (1..=2usize).prop_flat_map(move |pairs| vec(code.clone(), 2 * pairs)),
        );
        (first, vec(next, later)).prop_map(move |(first, next)| {
            let mut bytes = vec![
                1,
                entrants,
                u8::try_from(1 + next.len()).expect("3"),
                0,
                0,
                0,
            ];
            bytes.extend(vec![0; 4 * usize::from(entrants)]);
            for ((legs, host, level, pairing, gap), members) in std::iter::once(first).chain(next) {
                let ties = u8::try_from(members.len() / 2).expect("a few");
                bytes.extend([ties, legs, host, level, pairing, gap]);
                bytes.extend(members);
            }
            bytes
        })
    })
}

/// A play-off: World 2026-27's mostly, one whose end builds another now and then, else a test
/// league's.
fn play_off() -> impl Strategy<Value = (PlayOff, Option<Vec<u8>>)> {
    let building: Vec<usize> = (0..PLAY_OFFS.len())
        .filter(|&index| PLAY_OFFS[index].then.is_some())
        .collect();
    prop_oneof![
        3 => (0..PLAY_OFFS.len()).prop_map(|index| (PLAY_OFFS[index].clone(), None)),
        1 => prop::sample::select(building).prop_map(|index| (PLAY_OFFS[index].clone(), None)),
        2 => test_play_off().prop_map(|bytes| {
            let mut spec = bytes.clone();
            spec.push(0);
            (
                PlayOff {
                    country: TEST_COUNTRY,
                    index: 0,
                    spec: bytes,
                    then: None,
                },
                Some(spec),
            )
        }),
    ]
}

/// An entrant of a tie's result: none mostly, else one of `count`.
fn decided(count: u8) -> impl Strategy<Value = u8> {
    prop_oneof![2 => Just(NOC), 3 => 0..count]
}

/// A case.
fn case() -> impl Strategy<Value = Case> {
    (play_off(), 2..=ENTRANTS_BYTE).prop_flat_map(|((play_off, test_spec), count)| {
        let spec = &play_off.spec;
        let round_count = rounds(spec).expect("shaped");
        let game_count = u8::try_from(games(spec).expect("shaped").len()).expect("12");
        let member_rounds: Vec<i32> = (0..round_count)
            .filter(|&round| {
                round_at(spec, i32::from(round))
                    .and_then(|at| spec.get(at))
                    .is_some_and(|&ties| ties <= MEMBER_TIES)
            })
            .map(i32::from)
            .collect();
        let members = if member_rounds.is_empty() {
            Just(KnockoutOp::Games).boxed()
        } else {
            prop::sample::select(member_rounds)
                .prop_map(KnockoutOp::Members)
                .boxed()
        };
        let op = prop_oneof![
            1 => Just(KnockoutOp::Games),
            2 => members,
            4 => (0..=i32::from(game_count)).prop_map(KnockoutOp::Build),
            2 => (-1..i32::from(round_count)).prop_map(KnockoutOp::Waiting),
            2 => Just(KnockoutOp::ClubResult),
            2 => Just(KnockoutOp::Done),
        ];
        let entrants = usize::from(count);
        (
            Just((play_off, test_spec)),
            (
                vec(prop::sample::select(WORDS.to_vec()), entrants),
                vec(any::<u16>(), entrants),
                vec(0..40u8, entrants),
                vec(
                    prop_oneof![
                        1 => 0..60u16,
                        2 => 30..34u16,
                        2 => prop::sample::select(vec![22u16, 30, 38]),
                    ],
                    entrants,
                ),
            ),
            (vec(decided(count), ENTRANTS), vec(decided(count), ENTRANTS)),
            (0..=16u8, vec([0..count, 0..count, 0..ENTRANTS_BYTE], 16)),
            (
                prop_oneof![3 => 0..3u8, 1 => Just(3u8), 1 => Just(0xFFu8)],
                any::<u8>(),
                prop_oneof![4 => prop::sample::select(WORDS.to_vec()), 1 => Just(0x0999)],
                prop::option::of(0..8u8),
            ),
            op,
        )
            .prop_map(
                move |((play_off, test_spec), entrants, results, round, rest, op)| {
                    let (teams, globals, priorities, points) = entrants;
                    let pad = |values: Vec<u16>| {
                        let mut padded = [0; ENTRANTS];
                        padded[..values.len()].copy_from_slice(&values);
                        padded
                    };
                    let mut prio = [0; ENTRANTS];
                    prio[..priorities.len()].copy_from_slice(&priorities);
                    let (ties, tie_rows) = round;
                    let (stage, season, club, kept) = rest;
                    Case {
                        setup: KnockoutSetup {
                            country: play_off.country,
                            play_off: play_off.index,
                            spec: test_spec,
                            count,
                            stage,
                            season,
                            teams: pad(teams),
                            globals: pad(globals),
                            priorities: prio,
                            points: pad(points),
                            winners: results.0.try_into().expect("32"),
                            losers: results.1.try_into().expect("32"),
                            ties,
                            round: tie_rows.try_into().expect("16"),
                            club,
                            kept,
                        },
                        play_off,
                        op,
                    }
                },
            )
    })
}

/// Ours of `setup`.
fn ours(setup: &KnockoutSetup) -> PlayoffState {
    let mut state = PlayoffState {
        kind: Some(ContestKind::Spec),
        count: setup.count,
        country: setup.country,
        play_off: setup.play_off,
        stage: setup.stage,
        season: setup.season,
        ties: setup.ties,
        ..PlayoffState::default()
    };
    for (index, entrant) in state.entrants.iter_mut().enumerate() {
        *entrant = Entrant {
            team: setup.teams[index],
            priority: setup.priorities[index],
            points: setup.points[index],
            global: setup.globals[index],
            ..Entrant::default()
        };
    }
    for (index, result) in state.results.iter_mut().enumerate() {
        *result = TieResult {
            winner: setup.winners[index],
            loser: setup.losers[index],
            series: 0,
        };
    }
    for (tie, [first, second, index]) in state.round.iter_mut().zip(setup.round) {
        *tie = RoundTie {
            first,
            second,
            tie: index,
        };
    }
    state
}

/// `case` answered ours.
fn answer(case: &Case) -> KnockoutAfter {
    let play_off = &case.play_off;
    let spec = play_off.spec.as_slice();
    let setup = &case.setup;
    let mut state = ours(setup);
    let mut titles = StageTitles::default();
    let mut pending = setup.kept.map(|index| StageKnockout {
        due: false,
        country: setup.country,
        division: 0,
        play_off: index,
        week: 0,
        table: Vec::new(),
    });
    let (result, list) = match case.op {
        KnockoutOp::Games => {
            let found = games(spec).expect("shaped");
            let count = i32::try_from(found.len()).expect("12");
            let list = found
                .iter()
                .map(|GameRound { round, .. }| i32::from(*round))
                .chain(found.iter().map(|GameRound { game, .. }| i32::from(*game)))
                .collect();
            (count, list)
        }
        KnockoutOp::Members(round) => match state.members(spec, round) {
            Some(members) => (0, members.into_iter().map(i32::from).collect()),
            None => (-1, Vec::new()),
        },
        KnockoutOp::Build(game) => {
            let game = u8::try_from(game).expect("12 games");
            let built = state.build_game(spec, game, None);
            (built.map_or(-1, i32::from), Vec::new())
        }
        KnockoutOp::Waiting(round) => {
            let byes = state.waiting(spec, round).expect("shaped");
            let count = i32::try_from(byes.len()).expect("16");
            (count, byes.into_iter().map(i32::from).collect())
        }
        KnockoutOp::ClubResult => (i32::from(state.club_result(spec, setup.club)), Vec::new()),
        KnockoutOp::Done => {
            state.stage_done(
                spec,
                setup.club,
                &mut titles,
                play_off.then,
                pending.as_mut(),
            );
            (0, Vec::new())
        }
    };
    let mut round = [[0u8; 3]; 16];
    for (slot, tie) in round.iter_mut().zip(&state.round) {
        *slot = [tie.first, tie.second, tie.tie];
    }
    KnockoutAfter {
        result,
        list,
        winners: state.results.map(|result| result.winner),
        losers: state.results.map(|result| result.loser),
        ties: state.ties,
        round,
        titles: titles.map(|title| -> TitleAfter {
            (
                title.season,
                title.done,
                title.teams,
                title.globals,
                title.club_result,
                title.play_off,
            )
        }),
        pending: pending.map_or((0, 0), |pending| (u8::from(pending.due), pending.play_off)),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn a_knockout_s_functions_answer_as_upstream_s(case in case()) {
        let mine = answer(&case);
        let mut theirs = Oracle::lock().world_playoff_knockout(&case.setup, case.op);
        if mine.result < 0 && matches!(case.op, KnockoutOp::Members(_)) {
            theirs.list.clear();
        }
        prop_assert_eq!(mine, theirs, "{:?}", case);
    }
}

/// World 2026-27's play-offs are there, some of their ends building another.
#[test]
fn the_play_offs_are_there() {
    assert!(PLAY_OFFS.len() > 8, "{} play-offs", PLAY_OFFS.len());
    assert!(PLAY_OFFS.iter().any(|play_off| play_off.then.is_some()));
}
