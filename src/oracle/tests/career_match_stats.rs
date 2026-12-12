//! `openswos_core::career::match_form` and `match_stats` against upstream's src/career_status.c:
//! the starters' form deltas' table (`_playerFormDeltaRandomTable`) as upstream's. On a random
//! career club (its 32 records' forms random, now and then a trialist's or a reserve's, their
//! match values, prices mostly within the steps, positions and statuses random; its players
//! mostly 16 to 29 in an order of its records; a national team's manager now and then), a random
//! competition (the working one or another, its substitutes, its points for a win and first
//! round's legs mostly small), the club on either side, a random score (mostly small, its
//! scorers few), a training game now and then, both generators random: the club's form after a
//! match (`UpdateCareerPlayersFormAfterMatch`) alike. On random statistics (the board's
//! modifiers, the games, goals and results; a sacked manager now and then; the key cache random,
//! its current entry mostly within it; the season's squads), the club on either side or neither,
//! a random match (its type a league's or another's, a shoot-out now and then; the slot played
//! next its fixture as played, the other way round, or left) and working
//! competition (a tour or not, a groups' league or not), a career's game or a season's: the
//! statistics after a match (`Career_UpdateStatsAfterMatch`) alike. Cases ours refuses (records
//! or players past the club's, the key cache's slot past its bytes, the squads past their list:
//! upstream reads or writes past them) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::match_form::{ClubSide, MatchFormError, Score, form_after_match};
use openswos_core::career::match_stats::{
    Game, MatchKind, Played, Side, Sides, StatsError, stats_after_match,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::tables::FORM_DELTAS;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, PLAYER_LEN, StatusMode, StatusRules};
use openswos_oracle::Oracle;
use openswos_oracle::career::StatsSides;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;

/// A player record's offsets: his match value, his position and face, his statuses, his price,
/// his form; the first's in the club's.
const VALUE_AT: usize = 1;

/// See [`VALUE_AT`].
const FACE_AT: usize = 26;

/// See [`VALUE_AT`].
const CARDS_AT: usize = 27;

/// See [`VALUE_AT`].
const PRICE_AT: usize = 32;

/// See [`VALUE_AT`].
const FORM_AT: usize = 37;

/// See [`VALUE_AT`].
const FIRST: usize = 76;

/// The club's number, another's.
const CLUB: u16 = 0x0A01;

/// See [`CLUB`].
const OTHER: u16 = 0x0B02;

/// The club's records.
const RECORDS: u8 = 32;

/// A trialist's form byte, a reserve's.
const TRIAL_FORMS: [u8; 2] = [0x9B, 0x9A];

/// The key cache's bytes, the season's squads' entries.
const KEY_CACHE_LEN: usize = 1870;

/// See [`KEY_CACHE_LEN`].
const SQUADS: usize = 24;

/// A key cache entry's offsets: its slots' count, its slots left (a signed byte), past them its
/// header's end; a slot's bytes.
const TOTAL_AT: usize = 5;

/// See [`TOTAL_AT`].
const REMAINING_AT: usize = 6;

/// See [`TOTAL_AT`].
const SLOT_LEN: usize = 12;

/// A key cache entry's first slot; a slot's fixture's teams' numbers (big-endian).
const SLOTS_AT: usize = 10;

/// See [`SLOTS_AT`].
const FIXTURE_AT: [usize; 2] = [2, 4];

/// The club's record: each player's match value, position and face, statuses (mostly none),
/// price (mostly within the steps) and form (now and then a trialist's or a reserve's).
fn club() -> impl Strategy<Value = [u8; CAREER_RECORD_LEN]> {
    let player = (
        (any::<u8>(), any::<u8>()),
        prop_oneof![4 => Just(0u8), 1 => any::<u8>()],
        prop_oneof![10 => 0..50u8, 1 => any::<u8>()],
        prop_oneof![4 => any::<u8>(), 1 => prop::sample::select(TRIAL_FORMS.to_vec())],
    );
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec(player, CAREER_LINE_UP),
    )
        .prop_map(|(bytes, players)| {
            let mut club: [u8; CAREER_RECORD_LEN] = bytes.try_into().expect("the club's bytes");
            club[..2].copy_from_slice(&CLUB.to_be_bytes());
            for (slot, ((value, face), cards, price, form)) in players.into_iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN;
                club[at + VALUE_AT] = value;
                club[at + FACE_AT] = face;
                club[at + CARDS_AT] = cards;
                club[at + PRICE_AT] = price;
                club[at + FORM_AT] = form;
            }
            club
        })
}

/// A competition's image: random, its substitutes, points for a win and first round's legs
/// mostly small, a groups' league or not.
fn competition() -> impl Strategy<Value = Vec<u8>> {
    (
        prop::collection::vec(any::<u8>(), IMAGE_LEN),
        prop_oneof![5 => 0..=5i16, 1 => any::<i16>()],
        prop_oneof![5 => 0..=5u16, 1 => any::<u16>()],
        prop_oneof![5 => 0..=5u16, 1 => any::<u16>()],
        prop_oneof![Just(0u16), Just(1), any::<u16>()],
    )
        .prop_map(|(bytes, substitutes, points, legs, groups)| {
            let image: [u8; IMAGE_LEN] = bytes.try_into().expect("an image");
            let mut competition = RunningCompetition::from_image(&image);
            competition.set_substitutes_count(substitutes);
            competition.set_points_for_win(points);
            competition.set_cup_round_legs(0, legs);
            competition.set_has_groups_diy(groups);
            competition.image().to_vec()
        })
}

/// The club's players and line-up, a national team's manager now and then.
fn squad() -> impl Strategy<Value = (u16, Vec<u8>, bool)> {
    (
        prop_oneof![8 => 16..=29u16, 1 => 0..=32u16, 1 => any::<u16>()],
        (
            Just((0..RECORDS).collect::<Vec<_>>()).prop_shuffle(),
            prop::option::weighted(0.1, (0..CAREER_LINE_UP, any::<u8>())),
        )
            .prop_map(|(mut order, wild)| {
                if let Some((at, byte)) = wild {
                    order[at] = byte;
                }
                order
            }),
        prop::bool::weighted(0.1),
    )
}

/// A side's goals by player record: mostly none, now and then one to three.
fn scorers() -> impl Strategy<Value = [u8; CAREER_LINE_UP]> {
    prop::collection::vec(
        prop_oneof![8 => Just(0u8), 2 => 1..=3u8, 1 => any::<u8>()],
        CAREER_LINE_UP,
    )
    .prop_map(|goals| goals.try_into().expect("32 records"))
}

/// A generator of state `drawn`.
fn generator((seed, xor_index, xor_key): (u8, u8, u8)) -> Generator {
    Generator {
        seed,
        xor_index,
        xor_key,
    }
}

/// The oracle's generators set to `rand` and `rand2`, ours alike.
fn generators(oracle: &mut Oracle, (rand, rand2): ((u8, u8, u8), (u8, u8, u8))) -> Rng {
    let state_of = |(seed, xor_index, xor_key): (u8, u8, u8)| RandState {
        seed,
        xor_index,
        xor_key,
    };
    oracle.set_rand_state(state_of(rand));
    oracle.set_rand2_state(state_of(rand2));
    let mut rng = Rng::default();
    rng.primary = generator(rand);
    rng.secondary = generator(rand2);
    rng
}

/// `ours` with the second generator's state of `rng`'s, the first's checked against the
/// oracle's.
fn synced(oracle: &Oracle, mut ours: CareerState, rng: &Rng) -> Result<CareerState, TestCaseError> {
    let first = oracle.rand_state();
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = rng.primary;
    prop_assert_eq!(
        (first.seed, first.xor_index, first.xor_key),
        (seed, xor_index, xor_key),
        "the first generator"
    );
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = rng.secondary;
    ours.scalars.seed_2 = seed;
    ours.scalars.rand_xor_index_2 = xor_index;
    ours.scalars.rand_xor_key_2 = xor_key;
    Ok(ours)
}

/// A career of `scalars` and `club`.
fn career(scalars: CareerScalars, club: [u8; CAREER_RECORD_LEN]) -> CareerState {
    CareerState {
        scalars,
        club: Box::new(club),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams::default(),
        contests: Contests::default(),
        seasons: Vec::new().into(),
        world: Default::default(),
    }
}

#[test]
fn the_form_deltas_are_upstream_s() {
    assert_eq!(Oracle::lock().career_tables().form_deltas, FORM_DELTAS);
}

/// A team of a match: its number (mostly the other's, now and then the club's), its controls.
fn side() -> impl Strategy<Value = (u16, u8)> {
    (
        prop_oneof![3 => Just(OTHER), 1 => Just(CLUB), 1 => any::<u16>()],
        0..4u8,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_club_s_form_after_a_match_by_its_score_is_upstream_s(
        (club, (players, line_up, national), image) in (club(), squad(), competition()),
        (working, club_first, goals, scorers) in (any::<bool>(), any::<bool>(), prop_oneof![5 => prop::array::uniform2(0..6u16), 1 => any::<[u16; 2]>()], (scorers(), scorers()).prop_map(<[_; 2]>::from)),
        (training, rand) in (prop::bool::weighted(0.1), any::<((u8, u8, u8), (u8, u8, u8))>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            career_num_players: players,
            current_match_players: line_up,
            is_national_selector: u16::from(national),
            ..CareerScalars::default()
        };
        load(&mut oracle, &fields, &career(scalars, club)).map_err(TestCaseError::fail)?;
        let mut rng = generators(&mut oracle, rand);
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let bytes: [u8; IMAGE_LEN] = image.as_slice().try_into().expect("an image");
        let competition = RunningCompetition::from_image(&bytes);
        let side = if club_first { ClubSide::First } else { ClubSide::Second };
        let [first, second] = &scorers;
        let score = Score { goals, scorers: [first, second] };
        let rules = StatusRules { mode: StatusMode::Injuries, training, no_injuries_cards: false };
        let mut ours = state.clone();
        if let Err(error) = form_after_match(&mut ours, (&competition, working), (side, &score), rules, &mut rng) {
            let legitimate = match error {
                MatchFormError::Players(players) => usize::from(players) > CAREER_LINE_UP,
                MatchFormError::Record(record) => usize::from(record) >= CAREER_LINE_UP,
                MatchFormError::State(_) => false,
            };
            prop_assert!(legitimate, "refused: {}", error);
            return Ok(());
        }
        oracle.career_form_after_match((&image, working), club_first, (goals, scorers), training);
        let ours = synced(&oracle, ours, &rng)?;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }

    #[test]
    fn the_career_s_statistics_after_a_match_are_upstream_s(
        (club, image, counters) in (club(), competition(), prop::collection::vec(any::<u16>(), 20)),
        (cache, (offset, total, remaining), squads, sacked) in (
            prop::collection::vec(any::<u8>(), KEY_CACHE_LEN),
            (prop_oneof![10 => 0..1700u16, 1 => any::<u16>()], 0..8u8, prop_oneof![5 => -1..8i8, 1 => any::<i8>()]),
            (prop::collection::vec(prop_oneof![Just(OTHER), any::<u16>()], SQUADS), prop_oneof![10 => 0..=24u16, 1 => any::<u16>()]),
            prop::bool::weighted(0.15),
        ),
        (sides, kind, played, tour, season) in (
            (0..3u8, side(), side()),
            prop_oneof![2 => Just(0u16), 1 => Just(1), 1 => any::<u16>()],
            (prop::array::uniform2(0..8u8), prop::array::uniform2(0..8u8), any::<u16>(), prop_oneof![Just(8u16), Just(0), any::<u16>()]),
            any::<bool>(),
            prop::bool::weighted(0.25),
        ),
        fixture in 0..3u8,
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut cache = cache;
        let entry = usize::from(offset);
        if entry + REMAINING_AT < cache.len() {
            cache[entry + TOTAL_AT] = total;
            cache[entry + REMAINING_AT] = remaining.cast_unsigned();
            // The slot played next its fixture's teams: as played, the other way round, or left.
            let done = if remaining < 0 { 0 } else { total.wrapping_sub(remaining.cast_unsigned()) };
            let at = entry + SLOTS_AT + usize::from(done) * SLOT_LEN;
            let (which, one, two) = sides;
            let numbers = match which {
                0 => [CLUB, one.0],
                1 => [one.0, CLUB],
                _ => [one.0, two.0],
            };
            let teams = match fixture {
                1 => Some(numbers),
                2 => Some([numbers[1], numbers[0]]),
                _ => None,
            };
            if let Some(teams) = teams
                && at + FIXTURE_AT[1] + 2 <= cache.len()
            {
                for (offset, number) in FIXTURE_AT.into_iter().zip(teams) {
                    cache[at + offset..at + offset + 2].copy_from_slice(&number.to_be_bytes());
                }
            }
        }
        let (numbers, count) = squads;
        let c = &counters;
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            youre_sacked: u16::from(sacked),
            board_confidence_mod_0: c[0], board_confidence_mod_1: c[1], board_confidence_mod_2: c[2],
            board_confidence_mod_3: c[3], board_confidence_mod_4: c[4], board_confidence_mod_5: c[5],
            board_confidence_mod_6: c[6], board_confidence_mod_7: c[7], board_confidence_mod_8: c[8],
            board_confidence_mod_9: c[9], board_confidence_value_0: c[10], board_confidence_value_1: c[11],
            games_played: c[12], num_wins: c[13], num_drawn: c[14], num_lost: c[15],
            goals_scored: c[16], goals_taken: c[17],
            team_selection_key_cache: cache,
            team_selection_key_cache_offset: offset,
            season_squad_team_numbers: numbers,
            season_number_of_squads: count,
            current_match_players: (0..RECORDS).collect(),
            ..CareerScalars::default()
        };
        load(&mut oracle, &fields, &career(scalars, club)).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let (which, one, two) = sides;
        let to_side = |(number, controls): (u16, u8)| Side { number, controls };
        let (ours_sides, theirs_sides) = match which {
            0 => (Sides::Club(ClubSide::First, to_side(one)), StatsSides::ClubFirst(one)),
            1 => (Sides::Club(ClubSide::Second, to_side(one)), StatsSides::ClubSecond(one)),
            _ => (Sides::Neither([to_side(one), to_side(two)]), StatsSides::Neither([one, two])),
        };
        let (goals, penalties, aggregate, flags) = played;
        let played = Played { goals, penalties, aggregate, flags };
        let bytes: [u8; IMAGE_LEN] = image.as_slice().try_into().expect("an image");
        let working = RunningCompetition::from_image(&bytes);
        let game = if season { Game::Season } else { Game::Career };
        let mut ours = state.clone();
        let ours_kind = if kind == 0 { MatchKind::League } else { MatchKind::Cup };
        if let Err(error) = stats_after_match(&mut ours, ours_sides, (ours_kind, &played), (&working, tour), game) {
            let legitimate = match error {
                StatsError::KeyCache(at) => at + SLOT_LEN > state.scalars.team_selection_key_cache.len(),
                StatsError::Squads(count) => usize::from(count) > state.scalars.season_squad_team_numbers.len(),
                StatsError::State(_) => false,
            };
            prop_assert!(legitimate, "refused: {}", error);
            return Ok(());
        }
        let packed = [u16::from_be_bytes(goals), aggregate, u16::from_be_bytes(penalties), flags];
        oracle.career_stats_after_match((&image, tour), theirs_sides, (kind, packed), season);
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
