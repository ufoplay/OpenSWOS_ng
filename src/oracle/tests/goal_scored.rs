//! `openswos_core::match_engine::goal_scored` against upstream's src/goal_scored.c, run on a
//! random match state on both sides: goals of either team or another number, own goals and
//! penalties, a shoot-out's, scores at 99; the scorer's slot empty, his, or past others' rows;
//! his goals up to 10, of every type and a random one, added minutes; names with an initial, a
//! NUL past them or none; random fonts and rows narrow enough for minutes to take the next rows
//! and steal rows below. Upstream's text drawn into the sprites is the view's: its stub measures
//! it in the test's font. Cases ours refuses (upstream reads past its records, tables or an
//! unset width) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, upstream_rules};
use openswos_common::FixedName;
use openswos_core::match_engine::goal_scored::goal_scored;
use openswos_core::match_engine::portable::{Pointer, TeamSide};
use openswos_core::match_engine::records::{GOAL_TIME_LEN, GoalInfo, SCORER_GOALS, ScorerInfo};
use openswos_core::match_engine::rules::{FONT_CHARS, MatchRules, ScorerFont};
use openswos_core::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::MatchFn;
use proptest::prelude::*;

/// A short name's bytes (a game record's player's).
const SHORT_NAME_LEN: usize = 15;

/// The players of both teams.
const PLAYERS: u16 = 2 * TEAM_PLAYERS;

/// A team's scorers' slots.
const SLOTS: usize = 8;

/// An own goal's scorer's key: his shirt number this much more.
const OWN_GOAL_KEY: i16 = 100;

/// The characters names are made of: letters, a dot, a space, an underscore.
const NAME_CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ. _";

/// A digit's character from its value.
const DIGIT_ZERO: u8 = b'0';

/// A slot of a team's scorers: empty, the scorer's, another's.
#[derive(Debug, Clone, Copy)]
enum Slot {
    Empty,
    Scorer,
    Other(i16),
}

/// A slot and its fields: its kind, its rows, its goals, their types, added and played minutes
/// and a NUL in their time.
type SlotFields = (Slot, i16, i16, [(i16, u8, u8, Option<usize>); SCORER_GOALS]);

fn slot() -> impl Strategy<Value = SlotFields> {
    (
        prop_oneof![
            2 => Just(Slot::Empty),
            2 => Just(Slot::Scorer),
            3 => prop_oneof![1i16..=16, 101i16..=116, any::<i16>()].prop_map(Slot::Other),
        ],
        prop_oneof![4 => 1i16..=3, 1 => any::<i16>()],
        prop_oneof![4 => 0i16..=10, 1 => any::<i16>()],
        prop::array::uniform10((
            prop_oneof![8 => 0i16..=2, 1 => any::<i16>()],
            prop_oneof![4 => Just(0u8), 2 => 1u8..=9, 1 => any::<u8>()],
            prop_oneof![8 => 0u8..=99, 1 => any::<u8>()],
            prop_oneof![9 => Just(None), 1 => (1usize..GOAL_TIME_LEN).prop_map(Some)],
        )),
    )
}

/// An initial before a name: none, a letter's, a NUL's (no initial: the name empty).
#[derive(Debug, Clone, Copy)]
enum Initial {
    None,
    Letter,
    Nul,
}

/// A name: its characters, an initial before it, its NUL kept.
type Name = (Vec<u8>, Initial, bool);

fn name() -> impl Strategy<Value = Name> {
    (
        prop::collection::vec(prop::sample::select(NAME_CHARS.to_vec()), 1..SHORT_NAME_LEN),
        prop_oneof![6 => Just(Initial::None), 3 => Just(Initial::Letter), 1 => Just(Initial::Nul)],
        prop::bool::weighted(0.95),
    )
}

/// `name` as a short name's bytes: its NUL dropped, the rest of it a random's.
fn short_name((chars, initial, terminated): &Name, filler: u8) -> FixedName<SHORT_NAME_LEN> {
    let mut bytes = [filler | 1; SHORT_NAME_LEN];
    let text: Vec<u8> = match initial {
        Initial::None => chars.clone(),
        Initial::Letter => [b"J. ".as_slice(), chars].concat(),
        Initial::Nul => [b"\0. ".as_slice(), chars].concat(),
    };
    for (byte, &ch) in bytes.iter_mut().zip(&text) {
        *byte = ch;
    }
    if *terminated {
        bytes[text.len().min(SHORT_NAME_LEN - 1)] = 0;
    }
    FixedName::from_bytes(bytes)
}

/// A font: its glyphs' base width and spread, its spacing, a space's width, a row's width.
type Font = (u16, u16, u16, u16, u16);

fn font() -> impl Strategy<Value = Font> {
    (
        2u16..=6,
        0u16..=3,
        0u16..=2,
        1u16..=4,
        prop_oneof![30u16..=90, 90u16..=250],
    )
}

/// `font` as the scorers' font: each glyph its base width and a step of its spread.
fn scorer_font((base, spread, spacing, space, row): Font) -> ScorerFont {
    let mut glyph_widths = [0; FONT_CHARS];
    for (index, width) in (0u16..).zip(glyph_widths.iter_mut()) {
        *width = base + index % (spread + 1);
    }
    ScorerFont {
        glyph_widths,
        char_spacing: spacing,
        space_width: space,
        row_width: row,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn a_goal_scored_is_upstream_s(
        seed in 1..u64::MAX,
        (team, scorer_slot, number, ordinal) in (
            prop_oneof![8 => 1i16..=2, 1 => any::<i16>()],
            prop_oneof![9 => 0..PLAYERS, 1 => 0..u16::try_from(SpriteId::ALL.len()).expect("sprites")],
            prop_oneof![8 => 1i16..=2, 1 => any::<i16>()],
            prop_oneof![9 => 1i16..=16, 1 => any::<i16>()],
        ),
        (records_up, totals, shoot_out, penalty) in (
            prop_oneof![4 => Just(true), 1 => Just(false)],
            (
                prop_oneof![0u16..=3, Just(98u16), Just(99u16), any::<u16>()],
                prop_oneof![0u16..=3, Just(98u16), Just(99u16), any::<u16>()],
            ),
            prop::bool::weighted(0.1),
            prop::bool::weighted(0.2),
        ),
        (slots, shirt, names, fill) in (
            prop::collection::vec(slot(), SLOTS),
            prop_oneof![1i8..=16, any::<i8>()],
            prop::collection::vec(name(), 2),
            any::<u8>(),
        ),
        (font, time, digits) in (
            font(),
            prop::array::uniform3(prop_oneof![8 => 0u8..=9, 1 => any::<u8>()]),
            (prop_oneof![Just(9u16), Just(10u16), any::<u16>()], prop_oneof![Just(9u16), Just(10u16), any::<u16>()]),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        let scorer = SpriteId::at_slot(scorer_slot).expect("a sprite");
        let sprite = &mut state.sprites[scorer];
        sprite.team_number = number;
        sprite.player_ordinal = ordinal;
        state.teams.top_team_data.in_game_team = Pointer::To(if records_up { TeamSide::Top } else { TeamSide::Bottom });
        (state.result.team1_total_goals, state.result.team2_total_goals) = totals;
        (state.penalties.team1_goals_digit2, state.penalties.team2_goals_digit2) = digits;
        state.penalties.playing_penalties = u16::from(shoot_out);
        state.bench.penalty = u16::from(penalty);
        let [_, game_time @ ..] = &mut state.clock.game_time;
        *game_time = time;
        // The scorer's shirt in both records, names in each record's places.
        for (record, name) in [&mut state.teams.top_team_in_game, &mut state.teams.bottom_team_in_game].into_iter().zip(&names) {
            for player in &mut record.players {
                player.shirt_number = shirt;
                player.short_name = short_name(name, fill);
            }
        }
        let own = !penalty && number != team;
        let key = i16::from(shirt).wrapping_add(if own { OWN_GOAL_KEY } else { 0 });
        let scorers = if team == 1 { &mut state.result.team1_scorers } else { &mut state.result.team2_scorers };
        for (scorer, &(kind, rows, goals, times)) in scorers.iter_mut().zip(&slots) {
            *scorer = ScorerInfo {
                shirt_num: match kind {
                    Slot::Empty => 0,
                    Slot::Scorer => key,
                    Slot::Other(other) => if other == key || other == 0 { key.wrapping_add(1) } else { other },
                },
                num_sprites_taken: rows,
                num_goals: goals,
                goals: times.map(|(goal_type, added, minute, nul)| GoalInfo {
                    goal_type,
                    time: {
                        let mut time = [added; GOAL_TIME_LEN];
                        time[1] = DIGIT_ZERO;
                        time[2] = DIGIT_ZERO.wrapping_add(minute / 10);
                        time[3] = DIGIT_ZERO.wrapping_add(minute % 10);
                        if let Some(at) = nul {
                            time[at] = 0;
                        }
                        time
                    },
                }),
            };
        }
        let rules = MatchRules { scorer_font: scorer_font(font), ..upstream_rules() };
        let setting = Setting { rules: rules.clone(), ..Setting::default() };
        let ours = |state: &mut MatchState| goal_scored(state, &rules, team, Pointer::To(scorer));
        if ours(&mut state.clone()).is_err() {
            return Ok(());
        }
        alike_answer(&mut oracle, (&state, &setting), MatchFn::GoalScored(team, scorer_slot), |state| {
            ours(state).expect("accepted");
            0
        })?;
    }
}
