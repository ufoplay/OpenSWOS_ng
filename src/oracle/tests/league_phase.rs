//! `openswos_core::competition::league_phase` against upstream's src/league_phase.c: the pots
//! of any keys and countries (ties among the keys, a country in many places), the draw of any
//! field in either format (realistic fields dealt by the pots, and fields of few countries that
//! only a relaxed draw fits) from any seed, its rules on drawn calendars and broken ones, the
//! table of any figures over any calendar, running or finished. Without upstream's checkout the
//! oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use openswos_core::competition::league_phase::{
    CLUBS, Calendar, CheckFault, DAY_MATCHES, Format, PhaseRow, Progress, Relaxation, check, draw,
    pots, rank,
};
use openswos_oracle::Oracle;
use openswos_oracle::league_phase::PhaseRowSetup;
use proptest::collection::vec;
use proptest::prelude::*;

/// The most countries a field draws from.
const COUNTRIES: u8 = 36;

/// The format of `six`.
fn format(six: bool) -> Format {
    if six {
        Format::SixPots
    } else {
        Format::FourPots
    }
}

/// The 36 of a `Vec`.
fn field<T: Copy + std::fmt::Debug>(values: &[T]) -> [T; CLUBS] {
    values.try_into().expect("36 values")
}

/// Keys of the 36: of a small range (many ties) or any.
fn keys() -> impl Strategy<Value = [u32; CLUBS]> {
    prop_oneof![vec(0u32..8, CLUBS), vec(any::<u32>(), CLUBS)].prop_map(|keys| field(&keys))
}

/// Countries of the 36, from 1 to 36 of them.
fn countries() -> impl Strategy<Value = [u8; CLUBS]> {
    (1..=COUNTRIES)
        .prop_flat_map(|count| vec(0..count, CLUBS))
        .prop_map(|countries| field(&countries))
}

/// A field to draw, its countries in pot order: dealt by the pots from keys (a realistic field
/// of 8 to 36 countries), or any.
fn drawn_field() -> impl Strategy<Value = ([u8; CLUBS], bool)> {
    let dealt = (keys(), 8..=COUNTRIES, any::<bool>()).prop_flat_map(|(keys, count, six)| {
        vec(0..count, CLUBS).prop_map(move |countries| {
            let countries = field(&countries);
            let order = pots(&keys, &countries, format(six));
            (order.map(|club| countries[usize::from(club)]), six)
        })
    });
    prop_oneof![7 => dealt, 1 => (countries(), any::<bool>())]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_pots_are_upstream_s(keys in keys(), countries in countries(), six in any::<bool>()) {
        let theirs = Oracle::lock().league_phase_pots(&keys, &countries, six);
        prop_assert_eq!(theirs, pots(&keys, &countries, format(six)));
    }

    #[test]
    fn a_draw_is_upstream_s((countries, six) in drawn_field(), seed in any::<u32>()) {
        let mut oracle = Oracle::lock();
        let theirs = oracle.league_phase_draw(&countries, six, seed);
        let ours = draw(&countries, format(six), seed);
        match ours {
            None => prop_assert_eq!(theirs.drawn, 0, "none found"),
            Some(drawn) => {
                let relaxed = match drawn.relaxed {
                    Relaxation::None => 0,
                    Relaxation::CountryCap => 1,
                    Relaxation::OwnCountry => 2,
                };
                prop_assert_eq!((theirs.drawn, theirs.relaxed), (relaxed + 1, relaxed));
                let matches = drawn.calendar.matches();
                prop_assert_eq!(&theirs.calendar[..matches.len()], matches);
                let rules = oracle.league_phase_check(&countries, six, matches);
                prop_assert_eq!(fault(check(&countries, format(six), &drawn.calendar)), rules);
                if relaxed == 0 {
                    prop_assert_eq!(rules, 0, "a strict draw holds every rule");
                }
            }
        }
    }

    #[test]
    fn the_rules_are_upstream_s(
        (countries, six) in drawn_field(),
        seed in any::<u32>(),
        breaks in prop_oneof![Just(Vec::new()), vec((0usize..144, 0usize..2, 0u8..36), 1..3)],
        flip in proptest::option::of(0usize..144),
        relabel in proptest::option::of((0u8..36, 0u8..36)),
        away_swap in proptest::option::of((0usize..8, 0usize..18, 0usize..18)),
        rematch in proptest::option::of(0u8..36),
    ) {
        let format = format(six);
        let Some(drawn) = draw(&countries, format, seed) else {
            return Ok(());
        };
        let mut matches = drawn.calendar.matches().to_vec();
        let length = matches.len();
        // Two clubs' labels swapped throughout: every matchday and home count kept.
        if let Some((a, b)) = relabel {
            for club in matches.iter_mut().flatten() {
                if *club == a {
                    *club = b;
                } else if *club == b {
                    *club = a;
                }
            }
        }
        // Two matches of a matchday swap their away sides: the matchday and home counts kept.
        if let Some((day, first, second)) = away_swap {
            let at = (day % format.matchdays()) * DAY_MATCHES;
            let away = matches[at + first][1];
            matches[at + first][1] = matches[at + second][1];
            matches[at + second][1] = away;
        }
        if let Some(club) = rematch.filter(|_| format == Format::FourPots) {
            rematched(&mut matches, club, format.pot_clubs());
        }
        for (at, side, club) in breaks {
            matches[at % length][side] = club;
        }
        if let Some(at) = flip {
            matches[at % length].reverse();
        }
        let calendar = Calendar::new(matches.clone()).expect("clubs of the 36");
        let theirs = Oracle::lock().league_phase_check(&countries, six, &matches);
        prop_assert_eq!(fault(check(&countries, format, &calendar)), theirs);
    }

    #[test]
    fn the_table_is_upstream_s(
        rows in prop_oneof![vec(row(), CLUBS), templated()],
        matches in vec((0u8..36, 0u8..36), 0..=144),
        finished in any::<bool>(),
    ) {
        let rows: [PhaseRowSetup; CLUBS] = field(&rows);
        let matches: Vec<[u8; 2]> = matches.into_iter().map(|(home, away)| [home, away]).collect();
        let theirs = Oracle::lock().league_phase_rank(&rows, &matches, finished);
        let progress = if finished { Progress::Finished } else { Progress::Running };
        let ours = rank(
            &rows.map(|row| PhaseRow {
                points: row.points,
                goals_for: row.goals_for,
                goals_against: row.goals_against,
                wins: row.wins,
                away_goals: row.away_goals,
                away_wins: row.away_wins,
                discipline: row.discipline,
                name_rank: row.name_rank,
                coefficient: row.coefficient,
            }),
            &Calendar::new(matches).expect("clubs of the 36"),
            progress,
        );
        prop_assert_eq!(theirs, ours);
    }
}

/// A club's figures: small (ties) or any (wrapping).
fn row() -> impl Strategy<Value = PhaseRowSetup> {
    let small = (
        0u16..10,
        0u16..6,
        0u16..6,
        0u16..4,
        0u8..4,
        0u8..3,
        0u8..3,
        0u8..36,
        0u32..3,
    );
    let any_row = (
        any::<u16>(),
        any::<u16>(),
        any::<u16>(),
        any::<u16>(),
        any::<u8>(),
        any::<u8>(),
        any::<u8>(),
        any::<u8>(),
        any::<u32>(),
    );
    prop_oneof![3 => small, 1 => any_row].prop_map(
        |(
            points,
            goals_for,
            goals_against,
            wins,
            away_goals,
            away_wins,
            discipline,
            name_rank,
            coefficient,
        )| {
            PhaseRowSetup {
                points,
                goals_for,
                goals_against,
                wins,
                away_goals,
                away_wins,
                discipline,
                name_rank,
                coefficient,
            }
        },
    )
}

/// A check's result as upstream's number: 0 every rule held.
fn fault(result: Result<(), CheckFault>) -> i32 {
    result.err().map_or(0, |fault| fault as i32)
}

/// `club` meets its away opponent of a pot twice (four pots): on the matchday it hosts that
/// pot's other club, that club's away side swapped for the away opponent's match's. Nothing when
/// the away opponent hosts on that matchday.
fn rematched(matches: &mut [[u8; 2]], club: u8, pot_clubs: usize) {
    let pot = |club: u8| usize::from(club) / pot_clubs;
    let Some(hosted) = matches.iter().position(|&[home, _]| home == club) else {
        return;
    };
    let guest = matches[hosted][1];
    let Some(visited) = matches
        .iter()
        .find(|&&[home, away]| away == club && pot(home) == pot(guest))
        .map(|&[home, _]| home)
    else {
        return;
    };
    let day = hosted / DAY_MATCHES * DAY_MATCHES;
    let Some(other) = (day..day + DAY_MATCHES).find(|&at| matches[at][1] == visited) else {
        return;
    };
    matches[other][1] = guest;
    matches[hosted][1] = visited;
}

/// Rows of a few templates' figures, so the clubs tie on the table's first criteria: each club
/// its template's, maybe raised past the bytes and nibbles the keys keep (its goals both ways by
/// 256s, its wins and away wins by 16s: the same keys), its discipline, name rank and
/// coefficient its own (any coefficient past the 24 bits kept).
fn templated() -> impl Strategy<Value = Vec<PhaseRowSetup>> {
    (1..=4usize).prop_flat_map(|count| {
        (
            vec(row(), count),
            vec(
                (
                    0..count,
                    0u16..3,
                    0u8..3,
                    0u8..36,
                    prop_oneof![0u32..3, any::<u32>()],
                ),
                CLUBS,
            ),
        )
            .prop_map(|(templates, clubs)| {
                clubs
                    .into_iter()
                    .map(|(template, raised, discipline, name_rank, coefficient)| {
                        let mut row = templates[template];
                        row.goals_for = row.goals_for.wrapping_add(raised * 256);
                        row.goals_against = row.goals_against.wrapping_add(raised * 256);
                        row.wins = row.wins.wrapping_add(raised * 16);
                        let [raised_byte, ..] = raised.to_le_bytes();
                        row.away_wins = row.away_wins.wrapping_add(raised_byte * 16);
                        row.discipline = discipline;
                        row.name_rank = name_rank;
                        row.coefficient = coefficient;
                        row
                    })
                    .collect()
            })
    })
}
