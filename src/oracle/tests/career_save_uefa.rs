//! The career save's UEFA sections (M8 #6k3c; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `uefa_coef`, `uefa_qualifying`): ours' writer
//! against upstream's over the same coefficients and qualifying state, ours' loader against
//! upstream's of the same sections in upstream's save.
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::{CareerSaveFormat, UefaCoef, UefaQualifying};
use openswos_common::{Exporter, Importer};
use openswos_core::career::save::uefa::{
    load_uefa_coef, load_uefa_qualifying, uefa_coef, uefa_qualifying,
};
use openswos_core::competition::uefa_access::{
    ALL_CUPS, ALL_ROUNDS, LEAGUE_PHASE_CLUBS, MARK, QualifyingState, Tie,
};
use openswos_core::competition::uefa_coef::{
    ASSOCIATIONS, CUPS, ClubCoef, Coefficients, FINALISTS, KNOCKOUT_CLUBS, SEASONS,
};
use openswos_oracle::Oracle;
use openswos_oracle::uefa_access::QualState;
use openswos_oracle::uefa_coef::CoefState;
use openswos_oracle::uefa_save::UefaParts;
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

/// The cases each property runs: each a whole save written or loaded.
const CASES: u32 = 64;

/// The clubs a case's coefficients hold at most (of their 1024).
const CLUBS: usize = 40;

/// The ties a case's bracket holds at most (of its 320).
const TIES: usize = 24;

/// A byte of `index`.
fn byte(index: usize) -> u8 {
    u8::try_from(index).expect("a byte")
}

/// Our coefficients as upstream's.
fn coef_state(coefficients: &Coefficients) -> CoefState {
    CoefState {
        init: coefficients.init,
        ring: coefficients.ring,
        done: coefficients.done,
        teams: coefficients.teams,
        points: coefficients.points,
        seasons: coefficients.seasons,
        clubs: coefficients
            .clubs
            .iter()
            .map(|club| (club.team, club.points, club.seasons))
            .collect(),
        previous_counts: coefficients.previous_counts,
        previous: coefficients.previous,
        finals: coefficients.finals,
        phase_ended: coefficients.phase_ended,
    }
}

/// Our qualifying state as upstream's.
fn qual_state(state: &QualifyingState) -> QualState {
    QualState {
        mark: state.mark,
        m: state.manager,
        s: state.stand_in,
        sc: byte(state.stand_in_cup.index()),
        k: state.ties_played,
        res: state.results,
        gn: state.list_counts,
        gl: state.lists,
        br: state
            .bracket
            .iter()
            .map(|tie| {
                (
                    byte(tie.round.index()),
                    u8::from(tie.first_through),
                    tie.first,
                    tie.second,
                )
            })
            .collect(),
    }
}

/// `N` values of `value`, as an array.
fn array<T: std::fmt::Debug, const N: usize>(
    value: impl Strategy<Value = T>,
) -> impl Strategy<Value = [T; N]> {
    vec(value, N).prop_map(|values| values.try_into().expect("its length"))
}

/// Our coefficients: made now and then, anything.
fn coefficients() -> impl Strategy<Value = Coefficients> {
    (
        (prop_oneof![Just(0u8), any::<u8>()], any::<[u8; 2]>()),
        array::<u8, ASSOCIATIONS>(any::<u8>()),
        array::<u32, ASSOCIATIONS>(any::<u32>()),
        array::<[u32; ASSOCIATIONS], SEASONS>(array::<u32, ASSOCIATIONS>(any::<u32>())),
        vec(
            (any::<[u16; 2]>(), any::<[u16; SEASONS]>()).prop_map(|([team, points], seasons)| {
                ClubCoef {
                    team,
                    points,
                    seasons,
                }
            }),
            0..=CLUBS,
        ),
        (
            any::<[u8; CUPS]>(),
            any::<[[u16; KNOCKOUT_CLUBS]; CUPS]>(),
            any::<[[u16; FINALISTS]; CUPS]>(),
            any::<[u8; CUPS]>(),
        ),
    )
        .prop_map(
            |(
                (init, [ring, done]),
                teams,
                points,
                seasons,
                clubs,
                (previous_counts, previous, finals, phase_ended),
            )| Coefficients {
                init,
                ring,
                done,
                teams,
                points,
                seasons,
                clubs,
                previous_counts,
                previous,
                finals,
                phase_ended,
            },
        )
}

/// A tie of the bracket.
fn tie() -> impl Strategy<Value = Tie> {
    (
        select(ALL_ROUNDS.to_vec()),
        any::<bool>(),
        any::<[u16; 2]>(),
    )
        .prop_map(|(round, first_through, [first, second])| Tie {
            round,
            first_through,
            first,
            second,
        })
}

/// Our qualifying state: its mark or none now and then, its bracket empty now and then.
fn qualifying() -> impl Strategy<Value = QualifyingState> {
    (
        prop_oneof![Just(MARK), Just(0), any::<u16>()],
        any::<[u16; 2]>(),
        select(ALL_CUPS.to_vec()),
        any::<[u8; 2]>(),
        vec(tie(), 0..=TIES),
        any::<[u8; CUPS]>(),
        array::<[u16; LEAGUE_PHASE_CLUBS], CUPS>(array::<u16, LEAGUE_PHASE_CLUBS>(any::<u16>())),
    )
        .prop_map(
            |(
                mark,
                [manager, stand_in],
                stand_in_cup,
                [ties_played, results],
                bracket,
                list_counts,
                lists,
            )| {
                QualifyingState {
                    mark,
                    manager,
                    stand_in,
                    stand_in_cup,
                    ties_played,
                    results,
                    bracket,
                    list_counts,
                    lists,
                }
            },
        )
}

/// A coefficients' section: its lists past their storage now and then (the previous rounds' and
/// finals' whole: upstream reads the rest from its stack).
fn coef_section() -> impl Strategy<Value = UefaCoef> {
    (
        any::<[u8; 2]>(),
        vec(any::<u8>(), 0..=ASSOCIATIONS + 2),
        vec(any::<u32>(), 0..=ASSOCIATIONS + 2),
        vec(array::<u32, ASSOCIATIONS>(any::<u32>()), 0..=SEASONS + 1),
        vec(any::<[u16; 7]>(), 0..=CLUBS),
        (
            vec(any::<u8>(), 0..=CUPS + 2),
            vec(any::<[u16; KNOCKOUT_CLUBS]>(), CUPS..=CUPS + 1),
            vec(any::<[u16; FINALISTS]>(), CUPS..=CUPS + 1),
            vec(any::<u8>(), 0..=CUPS + 2),
        ),
    )
        .prop_map(
            |(
                [ring, season_closed],
                association_clubs,
                association_points,
                association_seasons,
                clubs,
                (previous_counts, previous, finals, phase_ended),
            )| UefaCoef {
                ring,
                season_closed,
                association_clubs,
                association_points,
                association_seasons,
                clubs,
                previous_counts,
                previous,
                finals,
                phase_ended,
            },
        )
}

/// A qualifying section of its codes: its lists past their storage now and then (its lists
/// whole: upstream reads the rest from its stack).
fn qualifying_section() -> impl Strategy<Value = UefaQualifying> {
    (
        any::<[u16; 3]>(),
        0..byte(CUPS),
        any::<[u8; 2]>(),
        vec(any::<u8>(), 0..=CUPS + 2),
        vec(
            array::<u16, LEAGUE_PHASE_CLUBS>(any::<u16>()),
            CUPS..=CUPS + 1,
        ),
        vec(
            (
                0..u16::from(byte(ALL_ROUNDS.len())),
                0..=1u16,
                any::<[u16; 2]>(),
            )
                .prop_map(|(round, through, [first, second])| [round, through, first, second]),
            0..=TIES,
        ),
    )
        .prop_map(
            |(
                [mark, manager_club, stand_in],
                stand_in_cup,
                [ties_played, results],
                list_counts,
                lists,
                bracket,
            )| UefaQualifying {
                mark,
                manager_club,
                stand_in,
                stand_in_cup,
                ties_played,
                results,
                list_counts,
                lists,
                bracket,
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    #[test]
    fn ours_saves_the_uefa_sections_as_upstream(
        coefficients in coefficients(),
        qualifying in qualifying(),
    ) {
        let mut oracle = Oracle::lock();
        let bytes = oracle
            .write_uefa_save(&UefaParts {
                coef: coef_state(&coefficients),
                qualifying: qual_state(&qualifying),
            })
            .expect("written");
        let save = CareerSaveFormat::import(&bytes).expect("a career save");
        prop_assert_eq!(
            (save.uefa_coef, save.uefa_qualifying),
            (uefa_coef(&coefficients), uefa_qualifying(&coefficients, &qualifying))
        );
    }

    #[test]
    fn ours_loads_the_uefa_sections_as_upstream(
        coef in proptest::option::of(coef_section()),
        qualifying in proptest::option::of(qualifying_section()),
    ) {
        let mut oracle = Oracle::lock();
        let written = oracle.write_career_save().expect("written");
        let mut save = CareerSaveFormat::import(&written).expect("a career save");
        save.uefa_coef = coef.clone();
        save.uefa_qualifying = qualifying.clone();
        let bytes = CareerSaveFormat::export(&save).expect("written back");
        let (result, theirs) = oracle.load_uefa_save(&bytes).expect("loaded");
        prop_assert_eq!(result, 0, "upstream's load");
        let ours = UefaParts {
            coef: coef_state(&load_uefa_coef(coef.as_ref())),
            qualifying: qual_state(
                &load_uefa_qualifying(qualifying.as_ref()).expect("its codes"),
            ),
        };
        prop_assert_eq!(theirs, ours);
    }
}
