//! `openswos_core::career::uefa_qualifying` against upstream's src/uefa_coef.c `UefaQual_*`, on
//! World 2026-27's completed package (its UEFA seeds, its numbering and second files, its
//! leagues' play-off specs): one season end or two in a row from a process's start, the
//! coefficients fresh or of random seasons. Each season end sees a random run of countries (a
//! UEFA association's top 9 of random clubs with holes, its cup winner one of them, another or
//! none; a country of no association; before it, its table's places from the 9th kept or not:
//! some of its top 9, its cup winner, others, for a European play-off past 9th), then plays the
//! rounds (random holders seen, unseen or
//! none; the career club one of the clubs seen, another, or a national coach's), then posts the
//! opponents' records, then a random run over the career club's ties (the season's tie asked
//! for, a loaded career's restored, ties decided in the tie contests or others, the days played,
//! the rounds' names); between two, the career club's ties' results and the season reopened or
//! not. After each call the coefficients, the bracket, the ranking, the lists' and the pool's
//! appends, the tie contests' records, the call's answer, the European cups' slot's calls and
//! the cups' copies' lists are alike. Without the completed package (`just
//! world_complete_2627`) the check is skipped; without upstream's checkout the oracle is not
//! built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_common::TeamFileNumber;
use openswos_core::World;
use openswos_core::career::uefa_qualifying::{QualifyingWorld, TieStep, UefaQualifying};
use openswos_core::competition::cup::WorldKnockout;
use openswos_core::competition::slot_cup::BuiltCup;
use openswos_core::competition::start::Pitch;
use openswos_core::competition::uefa_access::{Cup, QualifyingState, Round, Tie};
use openswos_core::competition::uefa_coef::{CoefWorld, Coefficients, UefaSeeds};
use openswos_oracle::Oracle;
use openswos_oracle::level_cup::CupDRecord;
use openswos_oracle::uefa_access::QualState;
use openswos_oracle::uefa_coef::{CoefSetup, CoefState, SeedsSetup};
use openswos_oracle::uefa_qual::{
    COUNTRY_RECORDS, QualAfter, QualAnswer, QualCall, QualProcess, QualSelected, QualWorld,
    RECORD_LEN,
};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use openswos_world_rules_resource::TieContest;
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

/// The European cups' slot (`Career_RetireSlotCalendarEntries(3)`).
const EURO_CUPS_SLOT: u8 = 3;

/// A tie contest's record's layout bytes (`reserved1`, `reserved2`: its names' and its list's
/// offsets), which ours does not keep.
const TIE_LAYOUT: [i8; 2] = [15, 21];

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
    /// Its table's places from the 9th kept before it (their ordinals: some of its top 9's,
    /// its cup winner's, others), none kept.
    table: Option<Vec<u8>>,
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

/// A call over the career club's ties after a season end.
#[derive(Debug, Clone)]
enum TieCase {
    /// The season's tie asked for: the career club's, or another club's.
    SeasonTie(bool),
    /// A loaded career's tie of the European cups' slot's index.
    Restore(u16),
    /// A tie decided in a contest (an id about the tie contests'): the career club first,
    /// second or neither (0, 1, 2), the second winning.
    Decided(u8, u8, bool),
    /// The day played, a national coach's or not.
    Daily(bool),
    /// A round's name in a contest.
    RoundName(u8),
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
    /// After it, the calls over the career club's ties.
    ties: Vec<TieCase>,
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
        prop::option::weighted(
            0.8,
            vec(
                prop_oneof![3 => 0u8..30, 1 => 30u8..40, 4 => 40u8..70],
                0..12,
            ),
        ),
    )
        .prop_map(
            |(association, league, cup, hole, prices, table)| CountryCase {
                association,
                league,
                cup,
                hole,
                prices,
                table,
            },
        )
}

/// A contest's id about the tie contests' (238 to 242), theirs mostly.
fn contest() -> impl Strategy<Value = u8> {
    prop_oneof![8 => 239u8..=241, 1 => Just(238u8), 1 => Just(242u8)]
}

/// A call over the ties.
fn tie_case() -> impl Strategy<Value = TieCase> {
    let club_at = prop_oneof![4 => Just(0u8), 4 => Just(1u8), 1 => Just(2u8)];
    prop_oneof![
        1 => any::<bool>().prop_map(TieCase::SeasonTie),
        1 => (3u16..=8).prop_map(TieCase::Restore),
        4 => (contest(), club_at, any::<bool>())
            .prop_map(|(id, at, won)| TieCase::Decided(id, at, won)),
        4 => prop_oneof![9 => Just(false), 1 => Just(true)].prop_map(TieCase::Daily),
        3 => contest().prop_map(TieCase::RoundName),
    ]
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
        vec(tie_case(), 0..24),
    )
        .prop_map(|(countries, holders, club, before, ties)| SeasonCase {
            countries,
            holders,
            club,
            before,
            ties,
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
            let table = country.table.as_ref().map(|ordinals| {
                ordinals
                    .iter()
                    .map(|&ordinal| record(u16::from_be_bytes([file, ordinal]), ordinal))
                    .collect()
            });
            countries.push((table, records));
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
        for (table, records) in countries {
            if let Some(table) = table {
                calls.push(QualCall::KeepTable(table));
            }
            calls.push(QualCall::Country(records, holders));
        }
        let (club, national) = &season.club;
        let club = match club {
            Some(index) if !seen.is_empty() => *index.get(&seen),
            _ => u16::from_be_bytes([NOT_UEFA, 1]),
        };
        calls.push(QualCall::Fill(holders, club, *national));
        calls.push(QualCall::Post);
        let (other, another) = (
            u16::from_be_bytes([NOT_UEFA, 2]),
            u16::from_be_bytes([NOT_UEFA, 3]),
        );
        for tie in &season.ties {
            calls.push(match *tie {
                TieCase::SeasonTie(own) => QualCall::SeasonTie(if own { club } else { other }),
                TieCase::Restore(index) => QualCall::RestoreTie(index, club),
                TieCase::Decided(id, at, won) => {
                    let (first, second) = match at {
                        0 => (club, other),
                        1 => (other, club),
                        _ => (other, another),
                    };
                    QualCall::TieDecided(id, (first, second, won), club)
                }
                TieCase::Daily(national) => QualCall::Daily(club, national),
                TieCase::RoundName(id) => QualCall::RoundName(id),
            });
        }
    }
    calls
}

/// A tie contest's record as the oracle reads upstream's, and its substitutes, of `built` in
/// `world`.
fn tie_record(world: &World, built: &BuiltCup) -> (CupDRecord, u8) {
    let knockout = WorldKnockout::built(world, built).expect("built");
    let start = knockout.start(Pitch::Seasonal);
    assert_eq!(start.prefix, None, "a contest of no country");
    let record = start.record;
    let mut round_rules = [0; 6];
    for (rule, &ours) in round_rules.iter_mut().zip(&record.round_rules) {
        *rule = ours.cast_signed();
    }
    let [layout_names, layout_list] = TIE_LAYOUT;
    (
        CupDRecord {
            comp_id: record.comp_id,
            team_number: built.cup.team_number,
            weeks: [record.begin_month, record.end_month],
            flags: [0, layout_names, layout_list, record.seed_reorder],
            header: [
                record.teams,
                record.away_goals_mode,
                record.round_string_base,
            ],
            round_rules,
            names: [start.name.to_vec(), built.cup.names[1].as_bytes().to_vec()],
            clubs: built.cup.teams.clone(),
        },
        record.substitutes,
    )
}

/// A tie contest's record cleared (`clear_tie`).
fn cleared() -> (CupDRecord, u8) {
    (
        CupDRecord {
            comp_id: 0,
            team_number: 0,
            weeks: [0; 2],
            flags: [0; 4],
            header: [0; 3],
            round_rules: [0; 6],
            names: [Vec::new(), Vec::new()],
            clubs: Vec::new(),
        },
        0,
    )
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

/// Our side of the run: the qualifying, the coefficients, the European cups' copies' lists.
struct Ours {
    /// The qualifying.
    qualifying: UefaQualifying,
    /// The coefficients.
    coefficients: Coefficients,
    /// The copies' lists.
    copies: [[u16; 36]; 3],
}

/// Our side of `call` and the oracle's after it alike, in `world` (its tie contests
/// `contests`).
fn check_call(
    (world, qualifying_world, contests): (&World, &QualifyingWorld<'_>, &[TieContest; 3]),
    ours: &mut Ours,
    (call, after): (&QualCall, &QualAfter),
    step: usize,
) -> Result<(), TestCaseError> {
    let Ours {
        qualifying,
        coefficients,
        copies,
    } = ours;
    let (mut listed, mut pooled) = (Vec::new(), Vec::new());
    let mut answer = QualAnswer::None;
    let (mut retired, mut selected) = (Vec::new(), Vec::new());
    match call {
        QualCall::KeepTable(table) => {
            let records =
                UefaQualifying::kept_places(qualifying_world).map_or_else(Vec::new, |places| {
                    table
                        .iter()
                        .take(places.len())
                        .map(|record| **record)
                        .collect()
                });
            qualifying.keep_table(records);
        }
        QualCall::Country(records, holders) => {
            qualifying
                .country(
                    qualifying_world,
                    coefficients,
                    (records.as_slice(), *holders),
                )
                .expect("seen");
        }
        &QualCall::Fill(holders, club, national) => {
            let filled = qualifying
                .fill(
                    qualifying_world,
                    coefficients,
                    holders,
                    (!national).then_some(club),
                )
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
        &QualCall::SeasonTie(club) => {
            answer = match qualifying.season_tie(club) {
                Some(tie) => QualAnswer::Tie(Some(tie.cup().index()), tie.slot_index()),
                None => QualAnswer::Tie(None, 0),
            };
        }
        &QualCall::RestoreTie(index, club) => {
            let restored = qualifying.restore_tie(index, club);
            answer = QualAnswer::Tie(restored.map(|tie| tie.cup().index()), 0);
        }
        &QualCall::TieDecided(comp_id, tie, club) => {
            qualifying.tie_decided((contests, comp_id), tie, club);
        }
        &QualCall::Daily(club, national) => match qualifying.daily(club, national) {
            None => {}
            Some(TieStep::Next(tie)) => {
                retired = vec![EURO_CUPS_SLOT];
                selected = vec![(QualSelected::Tie(tie.cup().index()), tie.slot_index())];
            }
            Some(TieStep::Done { lists, destination }) => {
                for (copy, list) in copies.iter_mut().zip(&lists) {
                    copy[..list.len()].copy_from_slice(list);
                }
                if let Some(cup) = destination {
                    let index = u16::try_from(cup.index()).expect("3 cups");
                    retired = vec![EURO_CUPS_SLOT];
                    selected = vec![(QualSelected::Copy(cup.index()), index)];
                }
            }
        },
        &QualCall::RoundName(comp_id) => {
            let name = qualifying.round_name_index(contests, comp_id);
            answer = QualAnswer::Number(name.map_or(-1, i32::from));
        }
    }
    prop_assert_eq!(answer, after.answer, "step {}: the answer", step);
    prop_assert_eq!(&retired, &after.retired, "step {}: retired", step);
    prop_assert_eq!(&selected, &after.selected, "step {}: the slot", step);
    prop_assert_eq!(&*copies, &after.copies, "step {}: the copies", step);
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
    let kept = qualifying.kept_tie();
    for (cup, (record, &substitutes)) in after.ties.iter().zip(&after.tie_substitutes).enumerate() {
        let expected = kept
            .filter(|tie| tie.cup().index() == cup)
            .map_or_else(cleared, |tie| tie_record(world, &tie.record(contests)));
        prop_assert_eq!(
            &expected,
            &(record.clone(), substitutes),
            "step {}: cup {}'s tie",
            step,
            cup
        );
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
    let contests = world
        .qualifying_ties()
        .expect("World 2026-27's tie contests");
    let mut ours = Ours {
        coefficients: start(case, &coefficient_world, seeds),
        qualifying: UefaQualifying::new(),
        copies: [[0; 36]; 3],
    };
    let process = QualProcess {
        coef: oracle_coefficients(&ours.coefficients),
        state: QualState::default(),
        ranking: Vec::new(),
    };
    let calls = calls(case, &files);
    let afters = Oracle::lock().uefa_qual(&theirs_world, &process, &calls);
    for (step, (call, after)) in calls.iter().zip(&afters).enumerate() {
        check_call(
            (world, &ours_world, contests),
            &mut ours,
            (call, after),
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
    let Some(world) = WORLD.as_ref() else {
        return;
    };
    let contests = world.qualifying_ties().expect("the tie contests");
    let ids: Vec<u8> = contests.iter().map(|contest| contest.competition).collect();
    assert_eq!(ids, [239, 240, 241], "upstream's COMPID_uefaTie*");
}
