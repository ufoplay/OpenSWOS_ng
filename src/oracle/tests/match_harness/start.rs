//! The match's start's tests' helpers: random team files as a match starts from, the pitch's
//! choices, a team's start as the menus give it.

use openswos_common::ByteWriter;
use openswos_core::match_engine::kits::FileKits;
use openswos_core::match_engine::rules::PitchSurface;
use openswos_core::match_engine::start::{PitchChoice, StartTeam};
use openswos_core::match_engine::team_set_up::{LONG_BENCH_PLACES, NONE_PICKED};
use openswos_core::sim::MatchTeam;
use openswos_hil_resource::{TeamGame, WordOrder};
use openswos_oracle::match_call::{TEAM_GAME, TEAM_NAME, TEAM_RECORD};
use proptest::prelude::*;

/// A team file's bytes before its players' records (`sizeof(TeamFile)`).
pub const HEADER: usize = 76;

/// A team file's byte of its country, of its place in its file.
pub const COUNTRY: usize = 0;

/// See [`COUNTRY`].
pub const ORDINAL: usize = 1;

/// A team file's controls' byte (`teamControls`).
pub const CONTROLS: usize = 4;

/// A team file's name's first byte (`teamName[17]`).
pub const TEAM_NAME_AT: usize = 5;

/// A team file's tactics' byte (`tactics`).
pub const TACTICS_AT: usize = 24;

/// A team file's kits' first byte (`prShirtType`): two kits of a pattern and four colours.
pub const KITS_AT: usize = 26;

/// See [`KITS_AT`].
pub const KIT: usize = 5;

/// The shirts' patterns and the team colours (`_shirtColorTable`'s 11).
pub const PATTERNS: u8 = 4;

/// See [`PATTERNS`].
pub const COLOURS: u8 = 11;

/// Where the pitch's picture is in `_pitchNumberAndType`: its high byte.
pub const PICTURE_SHIFT: u32 = 8;

/// A team file's line-up's first byte (`playerNumbers[16]`).
pub const LINE_UP_AT: usize = 60;

/// The places a team's line-up orders.
pub const LINE_UP: u8 = 16;

/// A player record's bytes, its name's first byte and bytes, its price's byte.
pub const PLAYER: usize = 38;

/// See [`PLAYER`].
pub const NAME_AT: usize = 3;

/// See [`PLAYER`].
pub const NAME_LEN: usize = 23;

/// See [`PLAYER`].
pub const PRICE: usize = 32;

/// The price steps a player's file price is within (`0` to `49`).
pub const PRICE_STEPS: u8 = 50;

/// The tactic slots.
pub const TACTICS: u8 = 18;

/// The team controls' codes.
pub const CONTROL_CODES: u8 = 4;

/// The game's lengths (3, 5, 7, 10 minutes).
pub const GAME_LENGTHS: u16 = 4;

/// The game's types (`_gameType`: none, a DIY competition, a preset one, a season, a career).
pub const GAME_TYPES: u16 = 5;

/// A DIY competition's game type, whose game's length is the options'.
pub const DIY: u16 = 1;

/// A career's game type.
pub const CAREER: u16 = 4;

/// The months the pitch's odds are kept for, and one past them now and then.
pub const MONTHS: u16 = 12;

/// The pitch's surfaces.
pub const SURFACES: [PitchSurface; 7] = [
    PitchSurface::Frozen,
    PitchSurface::Muddy,
    PitchSurface::Wet,
    PitchSurface::Soft,
    PitchSurface::Normal,
    PitchSurface::Dry,
    PitchSurface::Hard,
];

/// The substitutes drawn: the game's bench's five at most.
pub const SUBSTITUTES: u16 = 5;

/// The vertical blanks the stadium's screen is shown for (`0x95` down to 0).
pub const STADIUM_BLANKS: u16 = 150;

/// The controls' bits (`MATCH_*`): up, down, left, right, fire.
pub const STICK: [u8; 5] = [0, 0x01, 0x02, 0x04, 0x08];

/// Fire (`MATCH_FIRE`).
pub const FIRE: u8 = 0x20;

/// A name's byte: mostly letters and spaces, now and then any but the end.
pub fn name_byte() -> impl Strategy<Value = u8> {
    prop_oneof![8 => b'A'..=b'Z', 3 => Just(b' '), 1 => 1..=u8::MAX]
}

/// A team file: random bytes, its controls drawn, its tactics a slot, its line-up mostly within
/// its records, its players' names ended, their prices within the steps.
pub fn record() -> impl Strategy<Value = [u8; TEAM_RECORD]> {
    (
        prop::collection::vec(any::<u8>(), TEAM_RECORD),
        prop_oneof![3 => 0..CONTROL_CODES, 1 => any::<u8>()],
        0..TACTICS,
        prop::array::uniform16(prop_oneof![200 => 0..LINE_UP, 1 => any::<u8>()]),
        prop::collection::vec(prop::collection::vec(name_byte(), 0..NAME_LEN), 16),
        prop::bool::weighted(0.05),
    )
        .prop_map(|(bytes, controls, tactics, line_up, names, wild_kits)| {
            let mut record = [0; TEAM_RECORD];
            record.copy_from_slice(&bytes);
            record[CONTROLS] = controls;
            record[TACTICS_AT] = tactics;
            if !wild_kits {
                for kit in record[KITS_AT..KITS_AT + 2 * KIT].chunks_mut(KIT) {
                    kit[0] %= PATTERNS;
                    for colour in &mut kit[1..] {
                        *colour %= COLOURS;
                    }
                }
            }
            record[LINE_UP_AT..LINE_UP_AT + line_up.len()].copy_from_slice(&line_up);
            for (at, name) in (HEADER..).step_by(PLAYER).zip(names) {
                record[at + PRICE] %= PRICE_STEPS;
                record[at + NAME_AT..at + NAME_AT + name.len()].copy_from_slice(&name);
                record[at + NAME_AT + name.len()] = 0;
            }
            record
        })
}

/// A stick held: mostly a direction or none, now and then fire.
pub fn stick() -> impl Strategy<Value = u8> {
    prop_oneof![12 => prop::sample::select(STICK.to_vec()), 1 => Just(FIRE)]
}

/// The pitch's choice: by month (now and then past the months), drawn, or chosen.
pub fn pitch() -> impl Strategy<Value = (PitchChoice, (u16, u16, i16))> {
    prop_oneof![
        (0..=MONTHS).prop_map(|month| (PitchChoice::Season(month), (1, month, 0))),
        Just((PitchChoice::Drawn, (0, 0, -1))),
        prop::sample::select(SURFACES.to_vec()).prop_map(|surface| {
            let index = i16::try_from(surface.index()).expect("7 surfaces");
            (PitchChoice::Surface(surface), (0, 0, index))
        }),
    ]
}

/// `team`'s record in the C struct's layout.
pub fn c_layout(team: &TeamGame) -> [u8; TEAM_GAME] {
    let mut writer = ByteWriter::new();
    team.write(&mut writer, WordOrder::Little);
    writer.into_bytes().try_into().expect("a team's record")
}

/// What `record` brings to the match: its own line-up, its pick, its name or a training game's.
pub fn start_team(record: &[u8; TEAM_RECORD], pick: u16, name: [u8; TEAM_NAME]) -> StartTeam {
    let mut order = [0; 16];
    let places = order.len();
    order.copy_from_slice(&record[LINE_UP_AT..LINE_UP_AT + places]);
    StartTeam {
        file: MatchTeam::selected(record),
        squad: None,
        order,
        picked: [pick, NONE_PICKED],
        name,
        training_own: false,
        bench: [None; LONG_BENCH_PLACES],
        kits: FileKits::of_record(record),
    }
}
