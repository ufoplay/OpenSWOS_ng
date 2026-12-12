//! `openswos_core::match_engine::match_setup::init_game_restore_teams` against upstream's
//! src/match_setup.c `InitGameRestoreTeams`, run on a random match state on both sides: the teams
//! at the kick-off another random state's (their players' record indices, past the records now
//! and then, and faces drawn), the highlight ring's base within it (the random state's own now
//! and then), a long
//! bench or not, any game's length, a second leg or not, a training game or not, the game played
//! or not, a recording's fixed draw or not, the teams' form and faces as their own tests draw
//! them, both releases; the last goalkeeper who played is none (see `init_teams_data`). Cases
//! ours refuses (upstream reads through a pointer that is no table,
//! past the records, the tactics or the goalkeepers' faces) are left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, tactics, upstream_rules};
use openswos_core::match_engine::form::{FormRoll, GameTeam};
use openswos_core::match_engine::highlight::SCENE_LEN;
use openswos_core::match_engine::match_setup::{KickOff, SetUpDraws, init_game_restore_teams};
use openswos_core::match_engine::player_sprites::{Faces, GOALIE_FACES_LEN};
use openswos_core::match_engine::portable::{Pointer, RingByte, SpritesTableSlot};
use openswos_core::match_engine::rules::{MatchRules, SecondLeg};
use openswos_core::match_engine::sound::Cue;
use openswos_core::match_engine::sprites::TEAM_PLAYERS;
use openswos_core::match_engine::state::{GOAL_RING_LEN, MatchState, Shape};
use openswos_core::sim::{Day, MatchTeam};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_hil_resource::{TeamGame, WordOrder};

use openswos_common::ByteWriter;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{
    AudioCall, FacesSetup, FormSetup, KickOffSetup, MatchFn, TEAM_GAME, TEAM_RECORD,
};
use proptest::prelude::*;

/// A team record's byte of its country, of its place in the file.
const COUNTRY: usize = 0;

/// See [`COUNTRY`].
const ORDINAL: usize = 1;

/// See [`COUNTRY`].
const CONTROLS: usize = 4;

/// A team's record's players: their records' first byte, its bytes, a player's price's byte.
const PLAYERS: std::ops::Range<usize> = 76..TEAM_RECORD;

/// See [`PLAYERS`].
const PLAYER_BYTES: usize = 38;

/// See [`PLAYERS`].
const PRICE: usize = 32;

/// The price steps a player's file price is within (`0` to `49`).
const PRICE_STEPS: u8 = 50;

/// The tactics the session's table holds.
const TACTICS: u16 = 18;

/// The game's lengths the card chances cover (3, 5, 7, 10 minutes).
const GAME_LENGTHS: u16 = 4;

/// The highlight ring's last base a scene fits after.
fn last_ring_base() -> u16 {
    u16::try_from(GOAL_RING_LEN - SCENE_LEN).expect("a ring's byte")
}

/// The seed's bits the kick-off's random state is drawn from instead.
const KICK_OFF_SEED: u64 = 0x5EED_0FF5;

/// The audio's call of a cue.
fn call(cue: Cue) -> AudioCall {
    match cue {
        Cue::Wave { channel, wave } => AudioCall::Wave { channel, wave },
        Cue::Preset(preset) => AudioCall::Preset(preset),
        Cue::Volume { channel, volume } => AudioCall::Volume { channel, volume },
        Cue::Dos(event, arg) => AudioCall::Dos {
            event: event as u8,
            arg,
        },
    }
}

/// A team's players drawn: their record indices, their faces (the goalkeepers' about their
/// faces' edges), face 3's or not.
fn players() -> impl Strategy<Value = Vec<(i8, i8, bool)>> {
    prop::collection::vec(
        (
            0i8..16,
            prop_oneof![30 => 0i8..4, 2 => 4i8..=10, 1 => any::<i8>()],
            prop::bool::weighted(0.2),
        ),
        11,
    )
}

/// A team's record: random bytes, its controls drawn, its players' prices within the steps but
/// now and then.
fn record() -> impl Strategy<Value = [u8; TEAM_RECORD]> {
    (
        prop::collection::vec(any::<u8>(), TEAM_RECORD),
        prop_oneof![3 => 0u8..=2, 1 => any::<u8>()],
        prop::bool::weighted(0.05),
    )
        .prop_map(|(bytes, controls, wild)| {
            let mut record = [0; TEAM_RECORD];
            record.copy_from_slice(&bytes);
            record[CONTROLS] = controls;
            if !wild {
                for at in PLAYERS.step_by(PLAYER_BYTES) {
                    record[at + PRICE] %= PRICE_STEPS;
                }
            }
            record
        })
}

/// `team`'s record in the C struct's layout.
fn c_layout(team: &TeamGame) -> [u8; TEAM_GAME] {
    let mut writer = ByteWriter::new();
    team.write(&mut writer, WordOrder::Little);
    writer.into_bytes().try_into().expect("a team's record")
}

/// `state`'s sprites' tables the game's, its players' teams numbered as the set-up numbers them.
fn game_tables(state: &mut MatchState) {
    state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
    state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
    for (first, number) in [(0, 1), (TEAM_PLAYERS, 2)] {
        for player in SpritesTableSlot(first).players().expect("11 sprites") {
            state.sprites[player].team_number = number;
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_set_up_is_upstream_s(
        seed in 1..u64::MAX,
        (long_bench, dos, base, (top, bottom, wild)) in (
            prop::bool::weighted(0.3),
            any::<bool>(),
            prop_oneof![9 => (0..=last_ring_base()).prop_map(Some), 1 => Just(None)],
            (players(), players(), prop_oneof![9 => Just(None), 1 => (any::<bool>(), 0..11usize, any::<i8>()).prop_map(Some)]),
        ),
        (game_length, leg, training, played, fixed) in (
            0..GAME_LENGTHS,
            prop_oneof![2 => Just(None), 1 => (any::<bool>(), (0u16..=12, 0u16..=12)).prop_map(Some)],
            prop::bool::weighted(0.2),
            prop::bool::weighted(0.8),
            prop_oneof![3 => Just(None), 1 => any::<u8>().prop_map(Some)],
        ),
        (records, chosen, appearances, (friendly, random_pitch)) in (
            (record(), record()),
            (prop_oneof![39 => 0..TACTICS, 1 => any::<u16>()], prop_oneof![39 => 0..TACTICS, 1 => any::<u16>()]),
            (50u16..150, 50u16..150),
            (any::<bool>(), any::<bool>()),
        ),
        ((day, random_seed), (individual, goalkeepers, face3)) in (
            ((any::<u16>(), any::<u8>()), any::<u16>()),
            (
                prop::bool::weighted(0.8),
                prop::collection::vec(prop_oneof![3 => 0u8..3, 1 => any::<u8>()], GOALIE_FACES_LEN),
                (any::<i16>(), any::<i16>()),
            ),
        ),
    ) {
        let mut oracle = Oracle::lock();
        let shape = Shape { long_bench, ..Shape::default() };
        let mut state = random_state(&mut oracle, seed, shape);
        game_tables(&mut state);
        if let Some(base) = base {
            state.highlights.goal_base_ptr = Pointer::To(RingByte(base));
        }
        (state.teams.pl1_tactics, state.teams.pl2_tactics) = chosen;
        state.clock.play_game = u16::from(played);
        // Upstream's 64-bit build clears only this pointer's low half (a 32-bit declaration in
        // src/game_init.c, `StartingMatch`'s `InitTeamsData`); none, it is cleared whole on both
        // sides.
        state.ball.last_keeper_played = Pointer::Null;
        let kicked_off = random_state(&mut oracle, seed ^ KICK_OFF_SEED, shape);
        let mut kick_off = KickOff {
            top: kicked_off.teams.top_team_in_game.clone(),
            bottom: kicked_off.teams.bottom_team_in_game.clone(),
            long_bench: kicked_off.long_bench.as_ref().map_or([0; _], |long| long.lb_extra),
        };
        for (team, drawn) in [(&mut kick_off.top, &top), (&mut kick_off.bottom, &bottom)] {
            for (player, &(index, face, blond)) in team.players.iter_mut().zip(drawn) {
                player.player_index = index;
                player.face = face;
                player.field_7 = i8::from(blond);
            }
        }
        if let Some((bottom, at, index)) = wild {
            let team = if bottom { &mut kick_off.bottom } else { &mut kick_off.top };
            team.players[at].player_index = index;
        }
        let mut records = [records.0, records.1];
        // Distinct teams: `GetPlayer` finds each by its number.
        records[1][COUNTRY] = records[0][COUNTRY];
        records[1][ORDINAL] = records[0][ORDINAL] ^ 1;
        let form = FormRoll {
            teams: [0, 1].map(|at| GameTeam {
                record: MatchTeam::selected(&records[at]),
                price_rank: 0,
                appearance: [appearances.0, appearances.1][at],
            }),
            game_draw: 0,
            friendly,
            random_pitch,
            day: Day { season: day.0, seed: day.1, phase: 0 },
            random_seed,
        };
        let goalkeepers: [u8; GOALIE_FACES_LEN] = goalkeepers.try_into().expect("the faces");
        let faces = Faces { individual, goalkeepers, face3: [face3.0, face3.1] };
        let (table, tactics_records) = tactics(seed);
        let rules = MatchRules {
            game_length,
            second_leg: leg.map(|(playing_second_game, first_leg_goals)| SecondLeg {
                playing_second_game,
                first_leg_goals,
            }),
            training,
            fixed_random: fixed,
            ..upstream_rules()
        };
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        let run = |state: &mut MatchState| {
            init_game_restore_teams(state, (style, &rules), (&form, &faces, &table), &kick_off)
        };
        if run(&mut state.clone()).is_err() {
            return Ok(());
        }
        let setting = Setting {
            style,
            rules: rules.clone(),
            tactics: Some(tactics_records),
            form: Some(FormSetup {
                teams: records,
                appearances: [appearances.0, appearances.1],
                game_draw: 0,
                friendly,
                random_pitch,
                day,
                random_seed,
            }),
            faces: Some(FacesSetup { individual, goalkeepers, face3: faces.face3 }),
            kick_off: Some(KickOffSetup {
                top: c_layout(&kick_off.top),
                bottom: c_layout(&kick_off.bottom),
                long_bench: kick_off.long_bench,
            }),
            ..Setting::default()
        };
        let mut after = alike_answer(&mut oracle, (&state, &setting), MatchFn::InitGameRestoreTeams, |state| {
            let SetUpDraws { card_chance, game_draw } = run(state).expect("accepted");
            i64::from(card_chance) << 16 | i64::from(game_draw)
        })?;
        let cues: Vec<AudioCall> = after.cues.take().into_iter().map(call).collect();
        prop_assert_eq!(cues, oracle.audio_calls(), "the cues");
    }
}
