//! `openswos_core::match_engine::team_set_up` against upstream's src/game_init.c, run on a random
//! match state on both sides: a player's in-game record from a random file record of his
//! (`InitInGamePlayer`: his short name by src/player_sprites.c `ExtractSurname`, his face, his
//! position, whether he may play by the suspensions' track, a training match, the testers' rule
//! and the bench's size, his cards, his injuries, his shirt), at any of the 16 places; his full
//! name and second face (`SetPlayerNameAndFace`). A team's record from a random team file
//! (`InitInGameTeamStructure`: each place's player by a random line-up, the full name of the
//! player its line-up's order puts there by random tactics' ball-out-of-play tactics, the player marked when picked, a training
//! game's own team and names, the appearance in a game of equal teams or a career's). The names
//! mostly letters and spaces, now and then any byte, each ended within its bytes (upstream reads
//! past an unended one, which ours refuses); line-ups past the team's records, which ours refuses
//! (upstream reads past them), are left out. The team is found by its number as the menus'
//! current team (`GetPlayerAtIndex` reads `_playerPositions`).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::{Setting, alike_answer, random_state, tactics, upstream_rules};
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_core::match_engine::team_set_up::{
    LONG_BENCH_PLACES, NONE_PICKED, TeamSetUp, TeamSource, in_game_player, init_in_game_team,
    name_and_face,
};
use openswos_core::sim::MatchTeam;
use openswos_hil_resource::{DosPlayerGame, TeamGame};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{
    LINE_UP, MatchFn, PLAYER_FILE, TACTICS_SLOTS, TEAM_NAME, TEAM_RECORD, TeamBuild,
};
use proptest::prelude::*;

/// A player record's name's first byte and its bytes (`playerName[23]`).
const NAME_AT: usize = 3;

/// See [`NAME_AT`].
const NAME_LEN: usize = 23;

/// The places a team's record holds.
const PLACES: u16 = 16;

/// The largest bench drawn: past the 5 of the 16 places, now and then past the 16.
const BENCH_SIZES: u16 = 8;

/// A team file's bytes before its players' records (`sizeof(TeamFile)`).
const HEADER: usize = 76;

/// A team file's controls' byte (`teamControls`) and a player and coach's (`TEAM_PLAYER_COACH`).
const CONTROLS_AT: usize = 4;

/// See [`CONTROLS_AT`].
const PLAYER_COACH: u8 = 2;

/// The team controls' codes.
const CONTROLS: u8 = 4;

/// A team file's name's first byte (`teamName[17]`).
const TEAM_NAME_AT: usize = 5;

/// A team file's tactics' byte (`tactics`).
const TACTICS_AT: usize = 24;

/// A career's game type (`GAME_TYPE_CAREER`).
const CAREER: u16 = 4;

/// A name's byte: mostly letters, spaces and dots, now and then any but the end.
fn name_byte() -> impl Strategy<Value = u8> {
    prop_oneof![
        8 => b'A'..=b'Z',
        3 => Just(b' '),
        1 => Just(b'.'),
        1 => 1..=u8::MAX,
    ]
}

/// A player's file record: any bytes, his name's ended within its 23 (now and then at its very
/// last byte).
fn record() -> impl Strategy<Value = [u8; PLAYER_FILE]> {
    (
        prop::array::uniform32(any::<u8>()),
        prop::array::uniform6(any::<u8>()),
        prop::collection::vec(name_byte(), 0..NAME_LEN),
    )
        .prop_map(|(head, tail, name)| {
            let mut record = [0; PLAYER_FILE];
            record[..head.len()].copy_from_slice(&head);
            record[head.len()..].copy_from_slice(&tail);
            record[NAME_AT..NAME_AT + name.len()].copy_from_slice(&name);
            record[NAME_AT + name.len()] = 0;
            record
        })
}

/// A team's file record: its header any bytes but its controls (mostly a player and coach's)
/// and its tactics (the session's), its players' records as [`record`]'s.
fn team() -> impl Strategy<Value = [u8; TEAM_RECORD]> {
    (
        prop::collection::vec(any::<u8>(), HEADER),
        prop_oneof![2 => Just(PLAYER_COACH), 1 => 0..CONTROLS],
        (0..TACTICS_SLOTS).prop_map(|slot| u8::try_from(slot).expect("18 slots")),
        prop::array::uniform16(record()),
    )
        .prop_map(|(header, controls, tactics, players)| {
            let mut team = [0; TEAM_RECORD];
            team[..HEADER].copy_from_slice(&header);
            team[CONTROLS_AT] = controls;
            team[TACTICS_AT] = tactics;
            for (at, player) in players.iter().enumerate() {
                team[HEADER + at * PLAYER_FILE..][..PLAYER_FILE].copy_from_slice(player);
            }
            team
        })
}

/// A line-up: each place's file index mostly within the team's records.
fn order() -> impl Strategy<Value = [u8; LINE_UP]> {
    let line_up = u8::try_from(LINE_UP).expect("16 places");
    prop::array::uniform16(prop_oneof![48 => 0..line_up, 1 => any::<u8>()])
}

/// A player picked: one of the team's, none, now and then any.
fn pick() -> impl Strategy<Value = u16> {
    prop_oneof![4 => 0..PLACES, 2 => Just(NONE_PICKED), 1 => any::<u16>()]
}

/// The suspensions' track: a league's, a cup's, now and then any.
fn cards_track() -> impl Strategy<Value = u16> {
    prop_oneof![4 => Just(0), 4 => Just(1), 2 => Just(u16::MAX), 1 => any::<u16>()]
}

/// The rules who may play is read by, and the set-up of them.
fn rules(
    (cards_track, bench_size): (u16, u16),
    (training, no_injuries_cards): (bool, bool),
) -> (Setting, TeamSetUp<'static>) {
    let rules = MatchRules {
        cards_track,
        bench_size,
        training,
        no_injuries_cards,
        ..upstream_rules()
    };
    let set_up = TeamSetUp {
        cards_track,
        bench_size,
        training,
        no_injuries_cards,
        equal_teams: None,
        tactics: &[],
    };
    (
        Setting {
            rules,
            ..Setting::default()
        },
        set_up,
    )
}

/// The bottom in-game team, the top's otherwise.
fn side(state: &mut MatchState, bottom: bool) -> &mut TeamGame {
    if bottom {
        &mut state.teams.bottom_team_in_game
    } else {
        &mut state.teams.top_team_in_game
    }
}

/// The top in-game team's player at `place`.
fn top_player(state: &mut MatchState, place: u16) -> &mut DosPlayerGame {
    &mut state.teams.top_team_in_game.players[usize::from(place)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn a_player_s_record_is_upstream_s(
        seed in 1..u64::MAX,
        record in record(),
        (place, index) in (0..PLACES, any::<u8>()),
        track in (cards_track(), prop_oneof![8 => 0..=BENCH_SIZES, 1 => any::<u16>()]),
        flags in (prop::bool::weighted(0.2), prop::bool::weighted(0.2)),
    ) {
        let mut oracle = Oracle::lock();
        let state = random_state(&mut oracle, seed, Shape::default());
        let (setting, set_up) = rules(track, flags);
        let function = MatchFn::InGamePlayer(record, place, u16::from(index));
        alike_answer(&mut oracle, (&state, &setting), function, |state| {
            in_game_player(top_player(state, place), &record, (place, index), &set_up)
                .expect("an ended name");
            0
        })?;
    }

    #[test]
    fn a_player_s_full_name_and_face_are_upstream_s(
        seed in 1..u64::MAX,
        record in record(),
        place in 0..PLACES,
    ) {
        let mut oracle = Oracle::lock();
        let state = random_state(&mut oracle, seed, Shape::default());
        let function = MatchFn::PlayerNameAndFace(record, place);
        alike_answer(&mut oracle, (&state, &Setting::default()), function, |state| {
            name_and_face(top_player(state, place), &record).expect("an ended name");
            0
        })?;
    }

    #[test]
    fn a_team_s_record_is_upstream_s(
        seed in 1..u64::MAX,
        (record, order) in (team(), order()),
        (bottom, current) in (any::<bool>(), any::<bool>()),
        (picked, names) in (prop::array::uniform3(pick()), any::<[[u8; TEAM_NAME]; 2]>()),
        (equal_teams, career) in (prop::option::of(any::<u16>()), prop::bool::weighted(0.2)),
        track in (cards_track(), prop_oneof![8 => 0..=BENCH_SIZES, 1 => any::<u16>()]),
        flags in (prop::bool::weighted(0.3), prop::bool::weighted(0.2)),
    ) {
        let mut oracle = Oracle::lock();
        let state = random_state(&mut oracle, seed, Shape::default());
        let (table, records) = tactics(seed);
        let (mut setting, rules_set_up) = rules(track, flags);
        let (training, _) = flags;
        let team = MatchTeam::selected(&record);
        let at = usize::from(bottom);
        let mut name = [0; TEAM_NAME];
        name.copy_from_slice(&record[TEAM_NAME_AT..TEAM_NAME_AT + TEAM_NAME]);
        let source = TeamSource {
            team: &team,
            order,
            picked: [picked[at], if current { picked[2] } else { NONE_PICKED }],
            name: if training { names[at] } else { name },
            training_own: training && current,
            bench: [None; LONG_BENCH_PLACES],
        };
        let set_up = TeamSetUp {
            equal_teams: equal_teams.filter(|_| !career),
            tactics: &table.0,
            ..rules_set_up
        };
        let mut ours = state.clone();
        let Ok(appearance) = init_in_game_team(side(&mut ours, bottom), &source, &set_up) else {
            return Ok(());
        };
        setting.tactics = Some(records);
        setting.world.game_type = if career { CAREER } else { 0 };
        setting.team_build =
            Some(TeamBuild { record, bottom, current, order, picked, names, equal_teams });
        alike_answer(&mut oracle, (&state, &setting), MatchFn::InGameTeam, |state| {
            *state = ours;
            i64::from(appearance)
        })?;
    }
}
