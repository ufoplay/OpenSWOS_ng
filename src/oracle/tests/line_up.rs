//! `openswos_core::played::line_up` against upstream's src/game_init.c `SetupPlayers`: random
//! sides (their controls, tactics and numbers, now and then the career's club or a copy of it
//! by its number), a DIY or a career's game (no national selector: the career sets up its
//! players), the menu's parameters and a script of its answers (a side taken, the career's club
//! coached only, the game left), the line-up's globals before; the prompts asked and the globals
//! after alike.
#![cfg(not(oracle_unavailable))]

use openswos_core::match_engine::rules::TeamControls;
use openswos_core::played::line_up::{Answer, Call, LineUp, Prompt, Side, line_up};
use openswos_oracle::Oracle;
use openswos_oracle::line_up::{LineUpSetup, LineUpWords, MenuPrompt, MenuReply};
use openswos_oracle::match_call::TEAM_RECORD;
use proptest::prelude::*;

/// A team file's country number's byte, its ordinal's, its controls', its tactics'.
const COUNTRY: usize = 0;

/// See [`COUNTRY`].
const ORDINAL: usize = 1;

/// See [`COUNTRY`].
const CONTROLS: usize = 4;

/// See [`COUNTRY`].
const TACTICS: usize = 24;

/// The team controls' codes: not selected, the computer, a human, a coach.
const CONTROL_CODES: u8 = 4;

/// A side's file: its numbers, controls (now and then past the codes) and tactics.
fn record() -> impl Strategy<Value = [u8; TEAM_RECORD]> {
    (
        any::<(u8, u8)>(),
        prop_oneof![8 => 0..CONTROL_CODES, 1 => any::<u8>()],
        any::<u8>(),
    )
        .prop_map(|((country, ordinal), controls, tactics)| {
            let mut record = [0; TEAM_RECORD];
            record[COUNTRY] = country;
            record[ORDINAL] = ordinal;
            record[CONTROLS] = controls;
            record[TACTICS] = tactics;
            record
        })
}

/// A flag's word: 0 or 1.
fn flag() -> impl Strategy<Value = u16> {
    0..=1u16
}

/// The line-up's globals before: the flags 0 or 1.
fn words() -> impl Strategy<Value = LineUpWords> {
    (
        (
            any::<(u16, u16, u16)>(),
            any::<(u16, u16, u16)>(),
            any::<u16>(),
        ),
        (any::<[u16; 2]>(), (0..=1u8, 0..=1u8), any::<[u16; 2]>()),
        (flag(), flag(), flag(), flag()),
    )
        .prop_map(
            |((top, bottom, two_players), (tactics, (ai1, ai2), picked), flags)| {
                let (coach_only, is_career, exit, canceled) = flags;
                LineUpWords {
                    top,
                    bottom,
                    two_players,
                    tactics,
                    ai_injury_subs: [ai1, ai2],
                    coach_only,
                    is_career,
                    exit,
                    canceled,
                    picked,
                }
            },
        )
}

/// The menu's answers: mostly a side taken (by player 0 to 3, now and then coached only), now
/// and then the game left.
fn replies() -> impl Strategy<Value = Vec<MenuReply>> {
    let reply = prop_oneof![
        5 => (0..4u16, prop::bool::weighted(0.25))
            .prop_map(|(player, coach_only)| MenuReply::Taken(player, coach_only)),
        1 => Just(MenuReply::Left),
    ];
    prop::collection::vec(reply, 2)
}

/// Ours's line-up's globals as upstream's words.
fn as_words(line_up: &LineUp) -> LineUpWords {
    let controls = |side: TeamControls| (side.player, side.coach, side.player_coaches);
    LineUpWords {
        top: controls(line_up.controls[0]),
        bottom: controls(line_up.controls[1]),
        two_players: line_up.two_players,
        tactics: line_up.tactics.map(i16::cast_unsigned),
        ai_injury_subs: line_up.ai_injury_subs.map(u8::from),
        coach_only: u16::from(line_up.coach_only),
        is_career: u16::from(line_up.is_career),
        exit: u16::from(line_up.exit),
        canceled: u16::from(line_up.canceled),
        picked: line_up.picked,
    }
}

/// Upstream's words as ours's line-up's globals (the flags 0 or 1).
fn of_words(words: &LineUpWords) -> LineUp {
    let controls = |(player, coach, player_coaches)| TeamControls {
        player,
        coach,
        player_coaches,
    };
    LineUp {
        controls: [controls(words.top), controls(words.bottom)],
        two_players: words.two_players,
        tactics: words.tactics.map(u16::cast_signed),
        ai_injury_subs: words.ai_injury_subs.map(|allowed| allowed != 0),
        coach_only: words.coach_only != 0,
        is_career: words.is_career != 0,
        exit: words.exit != 0,
        canceled: words.canceled != 0,
        picked: words.picked,
    }
}

/// Ours's prompt as upstream's.
fn as_prompt(prompt: &Prompt) -> MenuPrompt {
    (
        prompt.free.cast_signed(),
        prompt.bench,
        prompt.exclude,
        i16::from(prompt.first),
        i16::from(prompt.squad_changes),
        prompt.side,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_line_up_is_upstream_s(
        records in (record(), record()),
        (career_club, career_game, by_number) in
            (prop::option::of(0..2usize), any::<bool>(), prop::option::of(0..2usize)),
        other_number in any::<u16>(),
        (bench, exclude, changes, mode) in (any::<i16>(), any::<i16>(), 0..=1i16, prop_oneof![3 => Just(0i16), 1 => any::<i16>()]),
        before in words(),
        replies in replies(),
    ) {
        let records = [records.0, records.1];
        let number = |record: &[u8; TEAM_RECORD]| u16::from_be_bytes([record[COUNTRY], record[ORDINAL]]);
        let sel_team_number = by_number.map_or(other_number, |at| number(&records[at]));
        let sides = std::array::from_fn(|at| {
            let record = &records[at];
            let career_club = career_club == Some(at);
            Side {
                controls: record[CONTROLS],
                tactics: record[TACTICS],
                career_club,
                managed: career_game && (career_club || number(record) == sel_team_number),
            }
        });
        let call = Call {
            sides,
            bench,
            exclude,
            squad_changes: changes != 0,
            watched: mode != 0,
            set_up_career: true,
        };
        let mut ours = of_words(&before);
        let mut prompts = Vec::new();
        let mut script = replies.iter();
        let remap = line_up(&call, &mut ours, |prompt| {
            prompts.push(as_prompt(&prompt));
            match script.next().expect("a scripted answer") {
                MenuReply::Left => Answer::Left,
                &MenuReply::Taken(player, coach_only) => Answer::Taken { player, coach_only },
            }
        });
        prop_assert!(!remap, "the career sets its players up");
        let (theirs, their_prompts) = Oracle::lock().set_up_players(&LineUpSetup {
            records,
            career_club,
            career_game,
            sel_team_number,
            params: (bench, exclude, changes, mode),
            before,
            replies: replies.clone(),
        });
        prop_assert_eq!(prompts, their_prompts, "the prompts");
        prop_assert_eq!(as_words(&ours), theirs, "the globals after");
    }
}
