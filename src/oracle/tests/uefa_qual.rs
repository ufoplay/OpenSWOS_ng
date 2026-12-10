//! `openswos_core::career::uefa_qualifying` against upstream's src/uefa_coef.c `UefaQual_*`, on
//! World 2026-27's completed package (its UEFA seeds, its numbering and second files, its
//! leagues' play-off specs): one season end or two in a row from a process's start, the
//! coefficients fresh or of random seasons. Each season end sees a random run of countries (a
//! UEFA association's top 9 of random clubs with holes, its cup winner one of them, another or
//! none; a country of no association), then plays the rounds (random holders seen, unseen or
//! none; the career club one of the clubs seen, another, or a national coach's), then posts the
//! opponents' records; between two, the career club's ties' results and the season reopened or
//! not. After each call the coefficients, the bracket, the ranking, the lists' and the pool's
//! appends and the season's tie are alike. Without the completed package (`just
//! world_complete_2627`) the check is skipped; without upstream's checkout the oracle is not
//! built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_common::TeamFileNumber;
use openswos_core::World;
use openswos_core::career::uefa_qualifying::{QualifyingWorld, UefaQualifying};
use openswos_core::competition::uefa_access::{Cup, QualifyingState, Round, Tie};
use openswos_core::competition::uefa_coef::{CoefWorld, Coefficients, UefaSeeds};
use openswos_oracle::Oracle;
use openswos_oracle::uefa_access::QualState;
use openswos_oracle::uefa_coef::{CoefSetup, CoefState, SeedsSetup};
use openswos_oracle::uefa_qual::{
    COUNTRY_RECORDS, QualAfter, QualCall, QualProcess, QualWorld, RECORD_LEN,
};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::Index;

/// A team's players priced (its first 16).
const PRICED: usize = 16;

/// A player's record's bytes.
const PLAYER_LEN: usize = 38;

/// A player's price byte in its record.
const PRICE: usize = 32;

/// The first player's record in a team's.
const FIRST_PLAYER: usize = RECORD_LEN - PLAYER_LEN * PRICED;

/// The league's places a country gives.
const LEAGUE: usize = 9;

/// A file of no UEFA association (Brazil's).
const NOT_UEFA: u8 = 0x2A;

/// The tie contests' first competition id (`COMPID_uefaTieChampionsLeague`).
const FIRST_TIE_ID: u8 = 239;

/// World 2026-27, completed, none without the package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// A country's run of records.
#[derive(Debug, Clone)]
struct CountryCase {
    /// Its association among the seeds', none: a country of none.
    association: Option<Index>,
    /// Its top 9's ordinals, each none (a hole: 0 or 0xFFFF).
    league: Vec<Option<u8>>,
    /// Its cup winner: none, one of its top 9, another club.
    cup: (u8, Index, u8),
    /// The holes' words (0 or 0xFFFF).
    hole: bool,
    /// The prices' seed.
    prices: u8,
}

/// A holder: none, 0, a club of the countries, a club of no country seen.
#[derive(Debug, Clone)]
enum HolderCase {
    /// `0xFFFF`.
    None,
    /// `0`.
    Zero,
    /// A club of the countries seen.
    Seen(Index),
    /// Another association's club.
    Unseen(Index, u8),
}

/// A season end.
#[derive(Debug, Clone)]
struct SeasonCase {
    /// The countries, in order.
    countries: Vec<CountryCase>,
    /// The holders.
    holders: [HolderCase; 3],
    /// The career club: one of the clubs seen, or another; a national coach's career.
    club: (Option<Index>, bool),
    /// Before it, the career club's ties played and their results, whether the season was
    /// reopened (a league phase drawn: the coefficients' close due again).
    before: (u8, u8, bool),
}

/// A case: the coefficients' start, the season ends.
#[derive(Debug, Clone)]
struct Case {
    /// The coefficients: fresh, or made from the seeds and then each association's last season
    /// random.
    coefficients: Option<Vec<u32>>,
    /// The season ends.
    seasons: Vec<SeasonCase>,
}

/// A holder.
fn holder() -> impl Strategy<Value = HolderCase> {
    prop_oneof![
        2 => Just(HolderCase::None),
        1 => Just(HolderCase::Zero),
        4 => any::<Index>().prop_map(HolderCase::Seen),
        2 => (any::<Index>(), 40u8..60).prop_map(|(association, ordinal)| HolderCase::Unseen(association, ordinal)),
    ]
}

/// A country.
fn country() -> impl Strategy<Value = CountryCase> {
    (
        prop_oneof![9 => any::<Index>().prop_map(Some), 1 => Just(None)],
        vec(
            prop_oneof![8 => (0u8..30).prop_map(Some), 1 => Just(None)],
            LEAGUE,
        ),
        (0u8..3, any::<Index>(), 30u8..40),
        any::<bool>(),
        any::<u8>(),
    )
        .prop_map(|(association, league, cup, hole, prices)| CountryCase {
            association,
            league,
            cup,
            hole,
            prices,
        })
}

/// A season end.
fn season() -> impl Strategy<Value = SeasonCase> {
    (
        vec(country(), 0..60),
        [holder(), holder(), holder()],
        (
            prop_oneof![5 => any::<Index>().prop_map(Some), 1 => Just(None)],
            prop_oneof![6 => Just(false), 1 => Just(true)],
        ),
        (
            0u8..=6,
            any::<u8>(),
            prop_oneof![3 => Just(true), 1 => Just(false)],
        ),
    )
        .prop_map(|(countries, holders, club, before)| SeasonCase {
            countries,
            holders,
            club,
            before,
        })
}

/// A case.
fn case() -> impl Strategy<Value = Case> {
    (
        prop_oneof![1 => Just(None), 2 => vec(prop_oneof![3 => 0u32..20_000, 1 => any::<u32>()], 60).prop_map(Some)],
        vec(season(), 1..=2),
    )
        .prop_map(|(coefficients, seasons)| Case {
            coefficients,
            seasons,
        })
}

/// A record of team `team`: its players priced from `prices`, its other bytes the team's.
fn record(team: u16, prices: u8) -> Box<[u8; RECORD_LEN]> {
    let [file, ordinal] = team.to_be_bytes();
    let mut record = Box::new([file ^ ordinal ^ 0x5A; RECORD_LEN]);
    record[..2].copy_from_slice(&team.to_be_bytes());
    for player in 0..PRICED {
        let price = prices.wrapping_add(u8::try_from(player * 7).expect("a byte"));
        record[FIRST_PLAYER + player * PLAYER_LEN + PRICE] = price;
    }
    record
}

/// The season ends' calls of `case` on the world's associations `files`.
fn calls(case: &Case, files: &[u8]) -> Vec<QualCall> {
    let mut calls = Vec::new();
    for (at, season) in case.seasons.iter().enumerate() {
        if at > 0 {
            let (played, results, drawn) = season.before;
            calls.push(QualCall::Season(played, results, drawn));
        }
        let mut seen: Vec<u16> = Vec::new();
        let mut countries = Vec::new();
        for country in &season.countries {
            let file = country
                .association
                .as_ref()
                .map_or(NOT_UEFA, |index| *index.get(files));
            let hole = if country.hole { 0xFFFF } else { 0 };
            let league: Vec<u16> = country
                .league
                .iter()
                .map(|ordinal| ordinal.map_or(hole, |ordinal| u16::from_be_bytes([file, ordinal])))
                .collect();
            let named: Vec<u16> = league
                .iter()
                .copied()
                .filter(|&team| team != 0 && team != 0xFFFF)
                .collect();
            let (kind, pick, other) = &country.cup;
            let cup = match (kind, named.is_empty()) {
                (0, _) => hole,
                (1, false) => *pick.get(&named),
                _ => u16::from_be_bytes([file, *other]),
            };
            seen.extend(&named);
            let mut records = Box::new([[0; RECORD_LEN]; COUNTRY_RECORDS]);
            for (slot, &team) in records.iter_mut().zip(league.iter().chain([&cup])) {
                *slot = *record(team, country.prices);
            }
            countries.push(records);
        }
        let holders = season.holders.clone().map(|holder| match holder {
            HolderCase::None => 0xFFFF,
            HolderCase::Zero => 0,
            HolderCase::Seen(index) if !seen.is_empty() => *index.get(&seen),
            HolderCase::Seen(_) => 0xFFFF,
            HolderCase::Unseen(association, ordinal) => {
                u16::from_be_bytes([*association.get(files), ordinal])
            }
        });
        for records in countries {
            calls.push(QualCall::Country(records, holders));
        }
        let (club, national) = &season.club;
        let club = match club {
            Some(index) if !seen.is_empty() => *index.get(&seen),
            _ => u16::from_be_bytes([NOT_UEFA, 1]),
        };
        calls.push(QualCall::Fill(holders, club, *national));
        calls.push(QualCall::Post);
    }
    calls
}

/// The coefficients' state as the oracle's.
fn oracle_coefficients(state: &Coefficients) -> CoefState {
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

/// The bracket as the oracle's.
fn oracle_state(state: &QualifyingState) -> QualState {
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
            .map(|tie: &Tie| {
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

/// The clubs an association's season's points are over, at most.
const SEASON_CLUBS: u32 = 7;

/// The coefficients the case starts from, in `world`: fresh, or made from the seeds with each
/// association's season's points random (the season the close puts into the ring: its ranking
/// and European Performance Spots).
fn start(case: &Case, world: &CoefWorld<'_>, seeds: &UefaSeeds) -> Coefficients {
    let mut coefficients = Coefficients::new();
    if let Some(points) = &case.coefficients {
        // Made from the seeds: a pot key asks for it.
        let _ = coefficients.pot_key(world, (0, 0), 0, 0);
        for (association, &units) in seeds.associations.iter().zip(points) {
            let at = usize::from(association.country.0);
            coefficients.points[at] = units;
            coefficients.teams[at] = u8::try_from(units % SEASON_CLUBS).expect("a few clubs");
        }
    }
    coefficients
}

/// Our side of `call` and the oracle's after it alike.
fn check_call(
    (world, qualifying, coefficients): (
        &QualifyingWorld<'_>,
        &mut UefaQualifying,
        &mut Coefficients,
    ),
    call: &QualCall,
    after: &QualAfter,
    step: usize,
) -> Result<(), TestCaseError> {
    let (mut listed, mut pooled) = (Vec::new(), Vec::new());
    match call {
        QualCall::Country(records, holders) => {
            qualifying
                .country(world, coefficients, (records.as_slice(), *holders))
                .expect("seen");
        }
        &QualCall::Fill(holders, club, national) => {
            let filled = qualifying
                .fill(world, coefficients, holders, (!national).then_some(club))
                .expect("played");
            prop_assert_eq!(
                usize::from(after.listed),
                filled.entrants.len(),
                "step {}",
                step
            );
            prop_assert_eq!(
                after.keeps_conference_holder,
                i32::from(filled.keeps_conference_holder),
                "step {}",
                step
            );
            listed = filled
                .entrants
                .into_iter()
                .map(|(cup, record)| (i32::try_from(cup.index()).expect("3"), Box::new(record)))
                .collect();
        }
        QualCall::Post => {
            pooled = qualifying.post().into_iter().map(Box::new).collect();
        }
        &QualCall::Season(played, results, drawn) => {
            qualifying.state.ties_played = played;
            qualifying.state.results = results;
            if drawn {
                coefficients.done = 0;
            }
        }
    }
    prop_assert!(
        listed == after.listed_records,
        "step {}: the lists' appends",
        step
    );
    prop_assert!(pooled == after.pooled, "step {}: the pool's appends", step);
    prop_assert!(
        oracle_coefficients(coefficients) == after.coef,
        "step {}: the coefficients",
        step
    );
    prop_assert_eq!(
        &oracle_state(&qualifying.state),
        &after.state,
        "step {}",
        step
    );
    let ranking: Vec<u8> = qualifying
        .ranking()
        .iter()
        .map(|country| country.0)
        .collect();
    prop_assert_eq!(&ranking, &after.ranking, "step {}", step);
    let tie = qualifying.season_tie();
    for (cup, &(teams, id, _, opponent)) in after.ties.iter().enumerate() {
        let ours = tie.filter(|tie| tie.round.cup().index() == cup);
        match ours {
            Some(tie) => {
                prop_assert_eq!(teams, 2, "step {}", step);
                prop_assert_eq!(usize::from(id - FIRST_TIE_ID), cup, "step {}", step);
                prop_assert_eq!(opponent, tie.opponent, "step {}", step);
            }
            None => prop_assert_eq!(teams, 0, "step {}: cup {}", step, cup),
        }
    }
    Ok(())
}

/// The case run on both sides.
fn check(world: &World, case: &Case) -> Result<(), TestCaseError> {
    let seeds = world.uefa_seeds().expect("World 2026-27's seeds");
    let numbering = world.team_numbering();
    let coefficient_world = CoefWorld {
        seeds: Some(seeds),
        phases: true,
        numbering,
    };
    let specs: Vec<(TeamFileNumber, Vec<u8>)> = world
        .play_off_rules()
        .iter()
        .filter_map(|rules| {
            rules
                .data()
                .spec
                .clone()
                .map(|spec| (rules.country(), spec))
        })
        .collect();
    let play_offs: Vec<(TeamFileNumber, &[u8])> = specs
        .iter()
        .map(|(country, spec)| (*country, spec.as_slice()))
        .collect();
    let ours_world = QualifyingWorld {
        coefficients: coefficient_world,
        play_offs: &play_offs,
    };
    let theirs_world = QualWorld {
        coef: CoefSetup {
            seeds: Some(SeedsSetup {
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
            phases: true,
            second_files: numbering
                .second_files
                .iter()
                .map(|second| (second.country.0, second.file.0))
                .collect(),
        },
        play_offs: specs
            .iter()
            .map(|(country, spec)| (country.0, spec.clone()))
            .collect(),
    };
    let files: Vec<u8> = seeds
        .associations
        .iter()
        .map(|association| association.country.0)
        .collect();
    let mut coefficients = start(case, &coefficient_world, seeds);
    let mut qualifying = UefaQualifying::new();
    let process = QualProcess {
        coef: oracle_coefficients(&coefficients),
        state: QualState::default(),
        ranking: Vec::new(),
    };
    let calls = calls(case, &files);
    let afters = Oracle::lock().uefa_qual(&theirs_world, &process, &calls);
    for (step, (call, after)) in calls.iter().zip(&afters).enumerate() {
        check_call(
            (&ours_world, &mut qualifying, &mut coefficients),
            call,
            after,
            step,
        )?;
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_qualifying_season_end_is_upstream_s(case in case()) {
        let Some(world) = WORLD.as_ref() else {
            return Ok(());
        };
        check(world, &case)?;
    }
}

#[test]
fn the_completed_package_is_there_or_skipped() {
    openswos_test_utils::require!(world_2026_27_completed_path());
    assert!(WORLD.is_some());
}

#[test]
fn the_tie_contests_follow_the_cups() {
    assert_eq!(Round::ClQ1.cup(), Cup::Champions);
    assert_eq!(Round::CoQ1.cup(), Cup::Conference);
}
