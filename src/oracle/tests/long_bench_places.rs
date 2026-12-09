//! `openswos_core::played::long_bench`'s own orders and a long bench's places against upstream's
//! src/long_bench.c, in World 2026-27 (M8 #6d4b). A friendly club's own order: random clubs
//! (their line-ups mostly in some order, now and then any bytes; their players past their 16;
//! any team file, the game's custom teams and the national teams among them; made from a club or
//! not), random steps turning the orders on for two sides (a club, none, the career club; with a
//! long bench or not) in any game, training or not, asking for an order, swapping any two places,
//! rotating from any place, ending the match: each answer and the clubs' line-ups after alike. A
//! long bench's place past the 16 (`LongBench_InitPlace`): the career club (its records, its
//! order, its players) or another club (its players past its 16, its own order on or not), any
//! place, the in-game record before random, the suspensions' track, the bench's size, a training
//! game and the testers' rule random: the record after alike. Names end within their bytes
//! (upstream reads past an unended one, which ours refuses).
#![cfg(not(oracle_unavailable))]

use openswos_common::{ByteReader, ByteWriter, TeamFileNumber};
use openswos_core::match_engine::team_set_up::{TeamSetUp, long_bench_place};
use openswos_core::played::long_bench::{
    FriendlyOrders, LINE_UP, OrderCandidate, OrderClub, OrderGame, career_seats, club_seats,
    keeps_own_order, record_order, squad,
};
use openswos_hil_resource::DosPlayerGame;
use openswos_oracle::Oracle;
use openswos_oracle::long_bench::{
    CAREER_ORDER, CAREER_RECORD, HeldClub, OrderAnswer, OrderScript, OrderSide, OrderStep,
    PLAYER_FILE, PLAYER_INFO, PlaceSetup, PlaceTeam, TEAM_RECORD,
};
use proptest::prelude::*;

/// A team record's line-up's first byte (`playerNumbers[16]`).
const LINE_UP_AT: usize = 60;

/// A team record's first player's record (`sizeof(TeamFile)`).
const PLAYERS_AT: usize = 76;

/// A player record's name's first byte and its bytes (`playerName[23]`).
const NAME_AT: usize = 3;

/// See [`NAME_AT`].
const NAME_LEN: usize = 23;

/// The clubs' team files drawn: clubs' countries, the custom teams', the national teams' first
/// and last.
const FILES: [u8; 6] = [1, 8, 30, 72, 80, 85];

/// A club's players past its 16 at most, their first index and the squad's end (`16 + SQX_MAX`).
const EXTRAS: usize = 14;

/// See [`EXTRAS`].
const FIRST_EXTRA: u16 = 16;

/// See [`EXTRAS`].
const SQUAD_END: u16 = 30;

/// The game's types (`_gameType`: none, a DIY competition, a preset one, a season, a career).
const GAME_TYPES: u16 = 5;

/// The long bench's places past the 16: the first and the last.
const PLACES: std::ops::RangeInclusive<u16> = 16..=25;

/// A name of `len` letters and spaces, ended within its bytes.
fn name() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(prop_oneof![b'A'..=b'Z', Just(b' ')], 0..NAME_LEN)
}

/// A player record: random bytes, an ended name.
fn player() -> impl Strategy<Value = [u8; PLAYER_FILE]> {
    (any::<[u8; PLAYER_FILE]>(), name()).prop_map(|(mut record, name)| {
        record[NAME_AT..NAME_AT + NAME_LEN].fill(0);
        record[NAME_AT..NAME_AT + name.len()].copy_from_slice(&name);
        record
    })
}

/// A named player record.
fn named_player() -> impl Strategy<Value = [u8; PLAYER_FILE]> {
    (player(), b'A'..=b'Z').prop_map(|(mut record, first)| {
        record[NAME_AT] = first;
        record
    })
}

/// A line-up: some order of the 16, now and then any bytes.
fn line_up() -> impl Strategy<Value = [u8; LINE_UP]> {
    prop_oneof![
        8 => Just((0..16_u8).collect::<Vec<_>>()).prop_shuffle().prop_map(|order| {
            order.try_into().expect("16 places")
        }),
        1 => any::<[u8; LINE_UP]>(),
    ]
}

/// A club's players past its 16: named, their indices rising within the squad.
fn extras() -> impl Strategy<Value = Vec<(u16, [u8; PLAYER_FILE])>> {
    (
        prop::sample::subsequence((FIRST_EXTRA..SQUAD_END).collect::<Vec<_>>(), 0..=EXTRAS),
        prop::collection::vec(named_player(), EXTRAS),
    )
        .prop_map(|(indices, players)| indices.into_iter().zip(players).collect())
}

/// A club of team file `file` and place `ordinal` (its number never 0: the form's teams'), its
/// line-up, its players and those past its 16.
fn club(file: u8, ordinal: u8) -> impl Strategy<Value = HeldClub> {
    (
        line_up(),
        prop::collection::vec(player(), 16),
        extras(),
        prop::bool::weighted(0.1),
    )
        .prop_map(move |(order, players, extras, edited)| {
            let mut record = [0; TEAM_RECORD];
            (record[0], record[1]) = (file, ordinal);
            record[LINE_UP_AT..LINE_UP_AT + LINE_UP].copy_from_slice(&order);
            for (slot, player) in players.iter().enumerate() {
                let at = PLAYERS_AT + slot * PLAYER_FILE;
                record[at..at + PLAYER_FILE].copy_from_slice(player);
            }
            HeldClub {
                record,
                extras,
                edited,
            }
        })
}

/// Two to five clubs of distinct numbers.
fn clubs() -> impl Strategy<Value = Vec<HeldClub>> {
    prop::collection::vec(prop::sample::select(FILES.to_vec()), 2..=5).prop_flat_map(|files| {
        files
            .into_iter()
            .zip(1_u8..)
            .map(|(file, ordinal)| club(file, ordinal))
            .collect::<Vec<_>>()
    })
}

/// A club's team number.
fn number_of(club: &HeldClub) -> u16 {
    u16::from_be_bytes([club.record[0], club.record[1]])
}

/// A club's line-up.
fn line_up_of(club: &HeldClub) -> [u8; LINE_UP] {
    club.record[LINE_UP_AT..LINE_UP_AT + LINE_UP]
        .try_into()
        .expect("16 places")
}

/// A club's players' indices past its 16.
fn indices_of(club: &HeldClub) -> Vec<u16> {
    club.extras.iter().map(|&(index, _)| index).collect()
}

/// A step over `count` clubs of numbers `numbers`.
fn step(numbers: Vec<u16>) -> impl Strategy<Value = OrderStep> {
    let count = numbers.len();
    let side = prop_oneof![
        1 => Just(OrderSide::None),
        4 => (0..count).prop_map(OrderSide::Club),
        1 => (0..count).prop_map(OrderSide::Career),
    ];
    let team = prop_oneof![9 => prop::sample::select(numbers), 1 => any::<u16>()];
    prop_oneof![
        3 => ([side.clone(), side], prop::bool::weighted(0.8))
            .prop_map(|(sides, on)| OrderStep::Activate(sides, on)),
        3 => team.clone().prop_map(OrderStep::Order),
        4 => (team.clone(), -2_i16..32, -2_i16..32).prop_map(|(team, a, b)| OrderStep::Swap(team, a, b)),
        2 => (team, 0_u16..33).prop_map(|(team, from)| OrderStep::Rotate(team, from)),
        1 => Just(OrderStep::End),
    ]
}

/// Our own orders through `script`'s steps: each step's answer, the clubs' line-ups after.
fn our_orders(script: &OrderScript) -> (Vec<OrderAnswer>, Vec<[u8; LINE_UP]>) {
    let game = OrderGame {
        online: false,
        friendly: script.game_type <= 1,
        training: script.training,
    };
    let mut line_ups: Vec<[u8; LINE_UP]> = script.clubs.iter().map(line_up_of).collect();
    let indices: Vec<Vec<u16>> = script.clubs.iter().map(indices_of).collect();
    let mut orders = FriendlyOrders::default();
    let mut answers = Vec::new();
    for step in &script.steps {
        let answer = match *step {
            OrderStep::Activate(sides, on) => {
                let sides = sides.map(|side| {
                    let (at, career) = match side {
                        OrderSide::None => return None,
                        OrderSide::Club(at) => (at, false),
                        OrderSide::Career(at) => (at, true),
                    };
                    let club = &script.clubs[at];
                    let candidate = OrderCandidate {
                        file: TeamFileNumber(club.record[0]),
                        career,
                        edited: club.edited,
                        extras: !club.extras.is_empty(),
                    };
                    (on && keeps_own_order(game, &candidate)).then(|| number_of(club))
                });
                orders.activate(sides);
                OrderAnswer::Nothing
            }
            OrderStep::Order(team) => {
                let club = held(script, team, &mut line_ups, &indices);
                OrderAnswer::Order(orders.order(team, club).map(<[u8]>::to_vec))
            }
            OrderStep::Swap(team, a, b) => {
                let club = held(script, team, &mut line_ups, &indices);
                OrderAnswer::Done(orders.swap(team, (a, b), club))
            }
            OrderStep::Rotate(team, from) => {
                let club = held(script, team, &mut line_ups, &indices);
                OrderAnswer::Done(orders.rotate(team, from, club))
            }
            OrderStep::End => {
                orders.end();
                OrderAnswer::Nothing
            }
        };
        answers.push(answer);
    }
    (answers, line_ups)
}

/// The held club of team number `team` as its own order reads it, none for none.
fn held<'a>(
    script: &OrderScript,
    team: u16,
    line_ups: &'a mut [[u8; LINE_UP]],
    indices: &'a [Vec<u16>],
) -> Option<OrderClub<'a>> {
    let at = script
        .clubs
        .iter()
        .position(|club| number_of(club) == team)?;
    Some(OrderClub {
        line_up: &mut line_ups[at],
        extras: &indices[at],
    })
}

/// The career club's record: random players with ended names, its number never 0 (the form's
/// teams') nor 0xFFFF (the menus' current team's here).
fn career_record() -> impl Strategy<Value = Box<[u8; CAREER_RECORD]>> {
    (
        1_u8..=254,
        any::<u8>(),
        prop::collection::vec(player(), CAREER_ORDER),
    )
        .prop_map(|(file, ordinal, players)| {
            let mut record = Box::new([0; CAREER_RECORD]);
            (record[0], record[1]) = (file, ordinal);
            for (slot, player) in players.iter().enumerate() {
                let at = PLAYERS_AT + slot * PLAYER_FILE;
                record[at..at + PLAYER_FILE].copy_from_slice(player);
            }
            record
        })
}

/// The team a place is built for: the career club or another.
fn place_team() -> impl Strategy<Value = PlaceTeam> {
    let career = (
        career_record(),
        prop::array::uniform32(0_u8..32),
        0_u16..=32,
    )
        .prop_map(|(record, order, players)| PlaceTeam::Career {
            record,
            order,
            players,
        });
    let other =
        (prop::sample::select(FILES.to_vec()), any::<bool>()).prop_flat_map(|(file, own_order)| {
            club(file, 1).prop_map(move |club| PlaceTeam::Club {
                club: Box::new(HeldClub {
                    edited: false,
                    ..club
                }),
                own_order,
            })
        });
    prop_oneof![1 => career, 2 => other]
}

/// Our long bench's place `setup` asks for: its in-game record after, none where ours refuses.
fn our_place(setup: &PlaceSetup) -> Option<[u8; PLAYER_INFO]> {
    let seat = usize::from(setup.place - FIRST_EXTRA);
    let (image, index) = match &setup.team {
        PlaceTeam::Career {
            record,
            order,
            players,
        } => (record.to_vec(), career_seats(order, *players)[seat]),
        PlaceTeam::Club { club, own_order } => {
            let record: [u8; TEAM_RECORD] = club.record;
            let team = squad(&record, &club.extras);
            let mut line_up = line_up_of(club);
            let indices = indices_of(club);
            let number = number_of(club);
            let game = OrderGame {
                online: false,
                friendly: true,
                training: setup.training,
            };
            let candidate = OrderCandidate {
                file: TeamFileNumber(record[0]),
                career: false,
                edited: false,
                extras: !club.extras.is_empty(),
            };
            let mut orders = FriendlyOrders::default();
            orders.activate([
                (*own_order && keeps_own_order(game, &candidate)).then_some(number),
                None,
            ]);
            let order = orders
                .order(
                    number,
                    Some(OrderClub {
                        line_up: &mut line_up,
                        extras: &indices,
                    }),
                )
                .map(<[u8]>::to_vec)
                .unwrap_or_else(|| record_order(&line_up, &club.extras));
            (team.image().to_vec(), club_seats(&team, &order)[seat])
        }
    };
    let set_up = TeamSetUp {
        cards_track: setup.cards_track,
        bench_size: setup.bench_size,
        training: setup.training,
        no_injuries_cards: setup.no_injuries_cards,
        equal_teams: None,
        tactics: &[],
    };
    let mut player =
        DosPlayerGame::read(&mut ByteReader::new(&setup.player)).expect("a record's bytes");
    let seat = index.map(|index| {
        let at = PLAYERS_AT + usize::from(index) * PLAYER_FILE;
        (index, &image[at..at + PLAYER_FILE])
    });
    long_bench_place(&mut player, setup.place, seat, &set_up).ok()?;
    let mut writer = ByteWriter::new();
    player.write(&mut writer);
    Some(writer.into_bytes().try_into().expect("a record's bytes"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn a_friendly_club_s_own_order_is_upstream_s(
        (clubs, steps) in clubs().prop_flat_map(|clubs| {
            let numbers: Vec<u16> = clubs.iter().map(number_of).collect();
            (Just(clubs), prop::collection::vec(step(numbers), 1..30))
        }),
        (game_type, training) in (0..GAME_TYPES, prop::bool::weighted(0.1)),
    ) {
        let script = OrderScript { clubs, game_type, training, steps };
        let ours = our_orders(&script);
        let theirs = Oracle::lock().own_orders(&script);
        prop_assert_eq!(ours, theirs);
    }

    #[test]
    fn a_long_bench_s_place_is_upstream_s(
        place in PLACES,
        player in any::<[u8; PLAYER_INFO]>(),
        team in place_team(),
        (cards_track, bench_size) in (prop_oneof![Just(0_u16), Just(1), any::<u16>()], 0_u16..=20),
        (training, no_injuries_cards) in (prop::bool::weighted(0.2), prop::bool::weighted(0.2)),
    ) {
        let setup = PlaceSetup {
            place,
            player,
            team,
            cards_track,
            bench_size,
            training,
            no_injuries_cards,
        };
        let Some(ours) = our_place(&setup) else {
            return Ok(());
        };
        let theirs = Oracle::lock().long_bench_place(&setup);
        prop_assert_eq!(&ours[..], &theirs[..]);
    }
}
