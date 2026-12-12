//! `openswos_core::competition::national_cups` against upstream's src/world_cups.c: World
//! 2026-27's 101 cups as its completed package states them (`rules/national_cups.json`, its
//! cups' real lists, its leagues with groups), upstream's as its install's tables state them
//! (each real list the same); each cup's clubs this season (the first season's real list, a
//! later one's by the rules library from a random season's moves and kept places, the career
//! club placed where its level is open), whether the career club plays it, a kept place, the
//! league cup's winner, the rounds' names, the European places; in a cup's image the padded
//! bracket and the cup made (a later season's draw), the real bracket's next round, a tie
//! decided. Without the completed package (`just world_complete_2627`) the check is skipped;
//! without upstream's checkout the oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_core::World;
use openswos_core::competition::codes::GameKind;
use openswos_core::competition::cup::CupHooks;
use openswos_core::competition::national_cups::{
    CareerClub, CountryClubs, CupSeason, CupsState, NationalCup, NationalCupHooks, enter,
    keep_place, league_cup_europe, league_cup_winner, padded, plays, round_name_index,
};
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_oracle::Oracle;
use openswos_oracle::national_cups::{CupsSetup, CupsStateBytes};
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use proptest::collection::vec;
use proptest::prelude::*;

/// The global numbers the season's table holds (`GLOBAL_TEAM_NUMBERS`).
const GLOBALS: usize = 2560;

/// A country's slots.
const SLOTS: usize = 512;

/// World 2026-27's cups.
const CUPS: usize = 101;

/// World 2026-27, completed, none without the package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// A case: a cup, the cups' state, the season's moves, the career club, what is asked.
#[derive(Debug, Clone)]
struct Case {
    /// The cup's index (among the cups of a country with groups, half the time: the only ones
    /// whose clubs the rules library takes in World 2026-27).
    cup: (usize, bool),
    /// The seasons ended.
    seasons: u8,
    /// The league cup's season and winner.
    league_cup: (u8, u16),
    /// The places' season and whether they are the cup's country's.
    places: (u8, bool),
    /// The kept places (each a place and a level).
    kept: Vec<u8>,
    /// The season's moves, by global number.
    moves: Vec<i8>,
    /// The career club: from the cup's real list (0), another country's (1), a club of the
    /// cup's league's groups (2), by its place; its league's division; a career or not.
    career: ((u8, usize), u16, bool),
    /// A kept place asked: its division, its club's place in the real list, its place.
    keep: (u16, usize, u8),
    /// A round's name asked: its round and the rounds.
    round: (u16, u16),
    /// The image a hook is run in.
    image: Vec<u8>,
    /// The bracket's pairs, its round, and a tie's sides (places in the real list) and winner.
    bracket: (u8, u8, (usize, usize, bool)),
    /// The second generator.
    rand: (u8, u8, u8),
}

fn case() -> impl Strategy<Value = Case> {
    (
        (
            (0..CUPS, any::<bool>()),
            prop_oneof![Just(0u8), 1..4u8],
            (0..4u8, any::<u16>()),
        ),
        ((0..4u8, any::<bool>()), vec(any::<u8>(), SLOTS)),
        vec(prop_oneof![6 => Just(0i8), 1 => -1..=1i8], GLOBALS),
        ((0..3u8, 0..512usize), 0..6u16, any::<bool>()),
        ((0..6u16, 0..64usize, any::<u8>()), (0..10u16, 0..10u16)),
        vec(any::<u8>(), IMAGE_LEN),
        (1..=32u8, 0..6u8, (0..64usize, 0..64usize, any::<bool>())),
        any::<(u8, u8, u8)>(),
    )
        .prop_map(
            |(
                (cup, seasons, league_cup),
                (places, kept),
                moves,
                career,
                (keep, round),
                image,
                bracket,
                rand,
            )| Case {
                cup,
                seasons,
                league_cup,
                places,
                kept,
                moves,
                career,
                keep,
                round,
                image,
                bracket,
                rand,
            },
        )
}

/// Both sides' state of `case` for cup `cup`.
fn state_of(case: &Case, cup: &NationalCup) -> (CupsState, CupsStateBytes) {
    let places_country = if case.places.1 {
        cup.country.0
    } else {
        cup.country.0.wrapping_add(1)
    };
    let mut ours = CupsState::new();
    ours.seasons = case.seasons;
    ours.league_cup_season = case.league_cup.0;
    ours.league_cup_winner = case.league_cup.1;
    ours.places_season = case.places.0;
    ours.places_country = places_country;
    ours.places.copy_from_slice(&case.kept);
    let theirs = CupsStateBytes {
        seasons: case.seasons,
        league_cup_season: case.league_cup.0,
        league_cup_winner: case.league_cup.1,
        places_season: case.places.0,
        places_country,
        places: case.kept.clone(),
    };
    (ours, theirs)
}

/// The state's bytes.
fn bytes_of(state: &CupsState) -> CupsStateBytes {
    CupsStateBytes {
        seasons: state.seasons,
        league_cup_season: state.league_cup_season,
        league_cup_winner: state.league_cup_winner,
        places_season: state.places_season,
        places_country: state.places_country,
        places: state.places.clone(),
    }
}

/// The cups of `case` on both sides.
#[allow(clippy::too_many_lines, reason = "one case's every question")]
fn alike(case: &Case) -> Result<(), TestCaseError> {
    let Some(world) = WORLD.as_ref() else {
        return Ok(());
    };
    let cups = world.national_cups();
    prop_assert_eq!(cups.len(), CUPS);
    let mut oracle = Oracle::lock();
    let tables = oracle.world_2627_season_tables();
    for (cup, baked) in cups.iter().zip(&tables.cups) {
        let listed: Vec<u16> = baked
            .record
            .team_seed_list
            .iter()
            .map(|&(country, ordinal)| u16::from_be_bytes([country, ordinal]))
            .collect();
        prop_assert_eq!(&cup.real, &listed, "the package's real list, the install's");
    }
    let grouped: Vec<usize> = (0..cups.len())
        .filter(|&index| world.league_groups(cups[index].country).is_some())
        .collect();
    let index = match case.cup {
        (pick, true) if !grouped.is_empty() => grouped[pick % grouped.len()],
        (pick, _) => pick,
    };
    let cup = &cups[index];
    let country = cup.country;
    let career_word = match case.career.0 {
        (0, at) => cup
            .real
            .get(at % cup.real.len())
            .copied()
            .unwrap_or_default(),
        (2, at) => world.league_groups(country).map_or(0, |league| {
            let club = &league.clubs[at % league.clubs.len()];
            world.team_numbering().slot_team(country, club.slot)
        }),
        _ => u16::from_be_bytes([country.0.wrapping_add(1), 0]),
    };
    let career = CareerClub {
        word: career_word,
        division: case.career.1,
        game: if case.career.2 {
            GameKind::Career
        } else {
            GameKind::None
        },
    };
    let (ours, theirs) = state_of(case, cup);
    let setup = CupsSetup {
        state: theirs,
        real: cups.iter().map(|cup| cup.real.clone()).collect(),
        listed: Vec::new(),
        table: case.moves.clone(),
        career: (career.word, career.division, career.game.into()),
    };
    let clubs = CountryClubs {
        groups: world.league_groups(country),
        cup_clubs: None,
    };
    let season = CupSeason {
        base: oracle.team_file_base(country.0),
        table: &case.moves,
        numbering: world.team_numbering(),
    };
    // The clubs this season, and whether the career club plays.
    let ((count, theirs_listed), _) = oracle.world_cup_entrants(&setup, index);
    let our_list = enter((cups, &mut ours.clone()), index, clubs, &season, career)
        .map_err(|error| TestCaseError::fail(error.to_string()))?;
    prop_assert_eq!(usize::from(count), our_list.len(), "the clubs' count");
    prop_assert_eq!(&theirs_listed, &our_list, "the clubs");
    let our_plays = plays((cups, &ours), index, clubs, &season, career)
        .map_err(|error| TestCaseError::fail(error.to_string()))?;
    prop_assert_eq!(oracle.cup_plays(&setup, index), our_plays, "plays");
    // A kept place.
    let (division, at, place) = case.keep;
    let team = cup
        .real
        .get(at % cup.real.len())
        .copied()
        .unwrap_or_default();
    let theirs_kept = oracle.cup_keep_place(&setup, (country.0, division, team, place));
    let mut kept = ours.clone();
    keep_place(
        (cups, &mut kept),
        (world.team_numbering(), world.league_groups(country)),
        (country, division),
        team,
        place,
    );
    prop_assert_eq!(theirs_kept, bytes_of(&kept), "the kept places");
    // The league cup's winner, a round's name, the European places.
    let (round, rounds) = case.round;
    let (winner, name, europe) =
        oracle.cup_answers(&setup, country.0, (cup.comp_id, round, rounds));
    prop_assert_eq!(
        winner,
        league_cup_winner(cups, &ours, country),
        "the league cup's winner"
    );
    prop_assert_eq!(
        name,
        round_name_index(cups, cup.comp_id, round, rounds).unwrap_or(-1),
        "the round's name"
    );
    let ours_europe: Vec<bool> = cups
        .iter()
        .map(|cup| league_cup_europe(cups, cup.cup))
        .collect();
    prop_assert_eq!(europe, ours_europe, "the European places");
    // In an image: the cup made, then a tie decided; the next round, then a tie decided.
    let (pairs, round_index, (first, second, second_won)) = case.bracket;
    // The cup made: any bracket's pairs. The next round: round 1's winners as many as its
    // places after round 1 (upstream reads that many), a later round's any; the draw's order a
    // rotation.
    let image_of = |made: bool| {
        let mut competition =
            RunningCompetition::from_image(&case.image.clone().try_into().expect("an image"));
        let winners = match (&cup.order1, round_index) {
            (Some(order), 0) if !made => order.len(),
            _ => usize::from(pairs),
        };
        competition.set_comp_id(cup.comp_id);
        competition.set_match_pairs_per_round(i16::try_from(winners).expect("64"));
        competition.set_current_round_index(i16::from(round_index));
        competition.set_num_rounds(i16::from(cup.rounds));
        for place in 0..winners {
            let rotated = (place + usize::from(round_index)) % winners;
            competition.set_shuffle_order(place, u8::try_from(rotated).expect("64"));
        }
        *competition.image()
    };
    let tie = (
        cup.real
            .get(first % cup.real.len())
            .copied()
            .unwrap_or_default(),
        cup.real
            .get(second % cup.real.len())
            .copied()
            .unwrap_or_default(),
        second_won,
    );
    let decided = openswos_core::competition::cup::DecidedTie {
        first: tie.0,
        second: tie.1,
        second_won,
    };
    let (seed, xor_index, xor_key) = case.rand;
    for made in [Some(index), None] {
        let image = image_of(made.is_some());
        oracle.set_rand2_state(RandState {
            seed,
            xor_index,
            xor_key,
        });
        let (theirs_image, theirs_state) = oracle.in_world_cup(&setup, &image, made, Some(tie));
        let mut rng = Rng::default();
        rng.secondary = Generator {
            seed,
            xor_index,
            xor_key,
        };
        let mut competition = RunningCompetition::from_image(&image);
        let mut state = ours.clone();
        let mut hooks = NationalCupHooks {
            cups,
            state: &mut state,
        };
        match made {
            Some(_) => {
                padded(&mut competition, cup);
                hooks.cup_made(&mut competition, &mut rng);
            }
            None => hooks.round_arranged(&mut competition),
        }
        hooks.tie_decided(&competition, decided);
        let what = if made.is_some() {
            "the cup made"
        } else {
            "the next round"
        };
        for (offset, (&mine, &upstream)) in competition
            .image()
            .iter()
            .zip(theirs_image.iter())
            .enumerate()
        {
            prop_assert_eq!(mine, upstream, "{}: byte {}", what, offset);
        }
        prop_assert_eq!(theirs_state, bytes_of(&state), "{}: the cups' state", what);
        let generator = oracle.rand2_state();
        prop_assert_eq!(
            (
                rng.secondary.seed,
                rng.secondary.xor_index,
                rng.secondary.xor_key
            ),
            (generator.seed, generator.xor_index, generator.xor_key),
            "{}: the second generators",
            what
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn world_2026_27_s_cups_are_upstream_s(case in case()) {
        alike(&case)?;
    }
}

#[test]
fn the_completed_package_is_there_or_skipped() {
    openswos_test_utils::require!(world_2026_27_completed_path());
    assert!(WORLD.is_some());
}
