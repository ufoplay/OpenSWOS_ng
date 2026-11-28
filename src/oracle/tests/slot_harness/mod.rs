//! The competitions' tests' harness: random competitions (a league, a cup or a tournament,
//! coherent, now and then wild) in a career's slot or as the working tournament, and random
//! team records with the prices the stubbed loader gives them.
#![allow(dead_code)]

use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_core::competition::value::Prices;
use openswos_oracle::career;
use proptest::prelude::*;

/// A team's record's bytes.
pub const RECORD: usize = 684;

/// The selected teams the stubbed loader holds.
pub const SELECTED: usize = 160;

/// A player record's price, the first record's offset, its bytes.
pub const PRICE: usize = 32;

/// See [`PRICE`].
pub const FIRST: usize = 76;

/// See [`PRICE`].
pub const PLAYER: usize = 38;

/// The players a team's value counts.
pub const VALUED: usize = 16;

/// The most teams a drawn competition has.
pub const MOST_TEAMS: usize = 24;

/// A standings row's bytes.
pub const ROW_LEN: u16 = 18;

/// The stages a drawn tournament has.
pub const STAGES: usize = 4;

/// A competition's type, drawn: a league, a cup, a tournament.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A league.
    League,
    /// A cup.
    Cup,
    /// A tournament.
    Tournament,
}

/// A drawn competition.
#[derive(Debug, Clone)]
pub struct Drawn {
    /// Its kind; its type word (any when wild).
    pub kind: Kind,
    /// Its type word as written.
    pub type_word: i16,
    /// Its teams' numbers, distinct, none the career club's country.
    pub numbers: Vec<[u8; 2]>,
    /// Its order (a league's places' rows, a cup's grid, a tournament's order).
    pub order: Vec<u8>,
    /// A cup's: finished, its winner (one of its teams or any), its pairs a round.
    pub cup: (bool, Option<usize>, u16),
    /// A tournament's: its stage, its group stage under way, each stage's teams, league format
    /// and the doubled flag.
    pub tournament: (u16, bool, [u16; STAGES], [u16; STAGES], bool),
    /// Its current stage's competition: a league's or a cup's.
    pub stage_league: bool,
    /// The bytes under it.
    pub bytes: Vec<u8>,
    /// Whether it was drawn wild (its type, its indices any).
    pub wild: bool,
}

/// A drawn competition.
pub fn drawn() -> impl Strategy<Value = Drawn> {
    (
        (
            prop_oneof![Just(Kind::League), Just(Kind::Cup), Just(Kind::Tournament)],
            prop::bool::weighted(0.08),
        ),
        prop::collection::btree_set((0..0xFEu8, any::<u8>()), 2..=MOST_TEAMS),
        any::<u64>(),
        (any::<bool>(), prop::option::of(0..MOST_TEAMS), 0..12u16),
        (
            (0..3u16, any::<bool>()),
            prop::array::uniform4(0..2u16),
            any::<bool>(),
            any::<bool>(),
        ),
        prop::collection::vec(any::<u8>(), SLOT_LEN),
        any::<(i16, u8)>(),
    )
        .prop_map(
            |(
                (kind, wild),
                numbers,
                seed,
                cup,
                (stage, formats, doubled, _),
                bytes,
                (wild_type, wild_byte),
            )| {
                let numbers: Vec<[u8; 2]> = numbers
                    .into_iter()
                    .map(|(country, ordinal)| [country, ordinal])
                    .collect();
                let teams = numbers.len();
                let mut order: Vec<u8> = (0..u8::try_from(teams).expect("few teams")).collect();
                // A seeded shuffle of the order.
                let mut state = seed;
                for at in (1..order.len()).rev() {
                    state = state
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1);
                    let other = usize::try_from(state >> 33).expect("small") % (at + 1);
                    order.swap(at, other);
                }
                if wild && let Some(first) = order.first_mut() {
                    *first = wild_byte;
                }
                let thresholds = {
                    let mut teams = u16::try_from(teams).expect("few teams");
                    std::array::from_fn(|_| {
                        let now = teams;
                        teams /= 2;
                        now
                    })
                };
                let type_word = match kind {
                    _ if wild => wild_type,
                    Kind::League => 0,
                    Kind::Cup => 1,
                    Kind::Tournament => 2,
                };
                Drawn {
                    kind,
                    type_word,
                    numbers,
                    order,
                    cup,
                    tournament: (stage.0, stage.1, thresholds, formats, doubled),
                    // A league's when its slot says so.
                    stage_league: formats[usize::from(stage.0)] != 0,
                    bytes,
                    wild,
                }
            },
        )
}

/// `drawn`'s league or cup over `image`.
pub fn league_or_cup(image: &mut RunningCompetition, drawn: &Drawn, league: bool) {
    let teams = i16::try_from(drawn.numbers.len()).expect("few teams");
    image.set_num_teams(teams);
    if league {
        for (place, &row) in drawn.order.iter().enumerate() {
            image.set_team_entry_offset(place, u16::from(row) * ROW_LEN);
        }
        for (row, &number) in drawn.numbers.iter().enumerate() {
            image.set_league_team(row, number);
        }
    } else {
        for (place, &index) in drawn.order.iter().enumerate() {
            image.set_grid_pairing(place, index);
        }
        for (index, &number) in drawn.numbers.iter().enumerate() {
            image.set_cup_team(index, number);
        }
        let (finished, winner, pairs) = drawn.cup;
        image.set_competition_finished(i16::from(finished));
        let winner = winner
            .and_then(|at| drawn.numbers.get(at))
            .map_or(0x7777, |&number| u16::from_be_bytes(number));
        image.set_result_code(winner.cast_signed());
        image.set_match_pairs_per_round(pairs.cast_signed());
    }
}

/// `drawn`'s tournament over `state`.
pub fn tournament(state: &mut TournamentState, drawn: &Drawn) {
    state.set_num_teams(i16::try_from(drawn.numbers.len()).expect("few teams"));
    for (place, &index) in drawn.order.iter().enumerate() {
        state.set_team_index(place, index);
    }
    for (index, &number) in drawn.numbers.iter().enumerate() {
        state.set_team(index, number);
    }
    let (stage, under_way, thresholds, formats, doubled) = drawn.tournament;
    state.set_round_complete(stage.cast_signed());
    state.set_current_round_index(i16::from(under_way));
    for stage in 0..STAGES {
        state.set_slot_num_teams(stage, thresholds[stage]);
        state.set_slot_is_league_format(stage, formats[stage]);
    }
    state.set_slot_pad(0, u16::from(doubled));
    state.set_total_matches_in_round(i16::try_from(STAGES).expect("few stages"));
}

/// `drawn` as ours and upstream's: a slot's image, or the working tournament and its stage.
pub fn searched(
    drawn: &Drawn,
    working: bool,
) -> (
    SlotBuffer,
    TournamentState,
    RunningCompetition,
    career::Searched,
) {
    let mut image: [u8; SLOT_LEN] = drawn.bytes.as_slice().try_into().expect("a slot's bytes");
    let mut stage = RunningCompetition::from_image(image[STATE_LEN..].try_into().expect("a stage"));
    stage.set_competition_type(i16::from(!drawn.stage_league));
    league_or_cup(&mut stage, drawn, drawn.stage_league);
    image[STATE_LEN..].copy_from_slice(stage.image());
    let mut state = TournamentState::from_image(image[..STATE_LEN].try_into().expect("a state"));
    match drawn.kind {
        Kind::League | Kind::Cup => {
            let mut competition =
                RunningCompetition::from_image(image[..IMAGE_LEN].try_into().expect("an image"));
            league_or_cup(&mut competition, drawn, drawn.kind == Kind::League);
            image[..IMAGE_LEN].copy_from_slice(competition.image());
            state = TournamentState::from_image(image[..STATE_LEN].try_into().expect("a state"));
        }
        Kind::Tournament => {
            tournament(&mut state, drawn);
            image[..STATE_LEN].copy_from_slice(state.image());
        }
    }
    state.set_competition_type(drawn.type_word);
    image[..STATE_LEN].copy_from_slice(state.image());
    let slot = SlotBuffer::from_image(&image);
    let theirs = if working {
        career::Searched::Working(state.image().to_vec(), stage.image().to_vec())
    } else {
        career::Searched::Slot(image.to_vec())
    };
    (slot, state, stage, theirs)
}

/// A team's record: random, its valued players' prices mostly within the steps.
pub fn record() -> impl Strategy<Value = [u8; RECORD]> {
    (
        prop::collection::vec(any::<u8>(), RECORD),
        prop::collection::vec(prop_oneof![10 => 0..50u8, 1 => any::<u8>()], VALUED),
    )
        .prop_map(|(bytes, prices)| {
            let mut record: [u8; RECORD] = bytes.try_into().expect("a record");
            for (slot, price) in prices.into_iter().enumerate() {
                record[FIRST + slot * PLAYER + PRICE] = price;
            }
            record
        })
}

/// A record's valued players' prices.
pub fn prices_of(record: &[u8; RECORD]) -> Prices {
    std::array::from_fn(|slot| record[FIRST + slot * PLAYER + PRICE])
}

/// The career club's country, which the stubbed loader gives the career club for (a test that
/// leaves the club's record cleared: no prices).
pub const CLUB_COUNTRY: u8 = 0xFF;

/// The prices the stubbed loader gives a team's number: the career club's for its country
/// (cleared), else its assigned record's, else the selected team of its ordinal's (cleared past
/// the assigned).
pub fn loaded(teams: &[([u8; 2], [u8; RECORD])], number: u16) -> Prices {
    if number.to_be_bytes()[0] == CLUB_COUNTRY {
        return [0; VALUED];
    }
    let record = teams
        .iter()
        .find(|(other, _)| u16::from_be_bytes(*other) == number)
        .or_else(|| teams.get(usize::from(number.to_be_bytes()[1]) % SELECTED));
    record.map_or([0; VALUED], |(_, record)| prices_of(record))
}

/// A tournament state's offsets: its finished flag (`compFinished`), its league's warnings
/// (`leagueWarningsEnabled`).
pub const FINISHED_AT: usize = 80;

/// See [`FINISHED_AT`].
pub const WARNINGS_AT: usize = 104;

/// A slot's image of `drawn`, the club in it, its league's warnings, its places and its
/// finished flag set.
pub fn slot_with(
    drawn: &mut Drawn,
    at: usize,
    club: u16,
    (warnings, places, finished): (bool, (u16, u16), bool),
) -> Vec<u8> {
    let place = at % drawn.numbers.len();
    drawn.numbers[place] = club.to_be_bytes();
    let (slot, _, _, _) = searched(drawn, false);
    let mut tournament = slot.tournament();
    tournament.set_current_round_index(places.0.cast_signed());
    tournament.set_num_rounds(places.1.cast_signed());
    let mut image = slot.image().to_vec();
    image[..tournament.image().len()].copy_from_slice(tournament.image());
    image[WARNINGS_AT..WARNINGS_AT + 2].copy_from_slice(&u16::from(warnings).to_le_bytes());
    image[FINISHED_AT..FINISHED_AT + 2].copy_from_slice(&u16::from(finished).to_le_bytes());
    image
}
