//! A whole match (`openswos_core::match_engine::{start, game_loop}`) against upstream's, from two
//! random team files and a random match state (made a kick-off's): started on both sides
//! (`InitializeInGameTeamsAndStartGame` to its match's sequence, `InitGameRestoreTeams`,
//! `GameLoop`'s start), then a random script of each frame's sticks played by each side on its
//! own (`MatchStep_ApplyInput`, `GameLoop_Frame`, the frame's ticks, its end: a recording's rig's
//! step), the states compared after every frame (the Level-2 differential, docs/PLAN.md §7). No
//! key is pressed (the pause and the replays wait for the view). A case stops at the match's end,
//! at a frame that leaves for a detour, at a frame ours refuses, or once a player, the ball or the
//! referee leaves the span upstream's deltas are defined in. Cases whose start ours refuses are
//! left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::start::{
    COUNTRY, GAME_LENGTHS, ORDINAL, STADIUM_BLANKS, SUBSTITUTES, TACTICS_AT, TEAM_NAME_AT, pitch,
    record, start_team,
};
use match_harness::{
    Setting, WorldSetting, alike_states, kick_off_base, match_setup, random_state, state_extra,
    tactics, upstream_rules, upstream_state, within_span,
};
use openswos_core::match_engine::form::{FormRoll, GameTeam};
use openswos_core::match_engine::game_loop::{FrameResult, Match, MatchSetUp};
use openswos_core::match_engine::input::{Controls, PlayerInput};
use openswos_core::match_engine::keys::KeyQueue;
use openswos_core::match_engine::player_sprites::Faces;
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::start::{
    PitchFans, TeamsStart, set_up_teams, stadium, start_sequence,
};
use openswos_core::match_engine::state::{Shape, Tiers};
use openswos_core::match_engine::team_set_up::TeamSetUp;
use openswos_core::sim::{Day, StatusMode};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{
    FacesSetup, FormSetup, KeyQueueSetup, MatchFn, START_SELECTED, StartBuild, TEAM_NAME,
};
use proptest::prelude::*;

/// The most frames a case plays.
const FRAMES: usize = 600;

/// The controls' bits (`MATCH_*`): up, down, left, right, fire, the bench's button.
const STICK: [u8; 7] = [0, 0x01, 0x02, 0x04, 0x08, 0x20, 0x40];

/// A frame's sticks: each player's controls, mostly held a while (a direction, fire, the bench's
/// button or none), no key.
fn frames() -> impl Strategy<Value = Vec<[(u8, u8); 2]>> {
    let held = (
        prop::sample::select(STICK.to_vec()),
        prop::sample::select(STICK.to_vec()),
        1..60usize,
    );
    prop::collection::vec(held, 1..=40).prop_map(|runs| {
        runs.into_iter()
            .flat_map(|(first, second, length)| {
                std::iter::repeat_n([(first, 0), (second, 0)], length)
            })
            .take(FRAMES)
            .collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn a_whole_match_is_upstream_s(
        seed in 1..u64::MAX,
        records in (record(), record()),
        (kits_chosen, ((choice, (by_month, month, pitch_type)), random_picture)) in
            (any::<bool>(), (pitch(), any::<bool>())),
        (min_subs, max_subs, game_length, dos) in
            (0..=SUBSTITUTES, 0..=SUBSTITUTES, 0..GAME_LENGTHS, any::<bool>()),
        (individual, (season, day_seed, random_seed)) in
            (prop::bool::weighted(0.8), (any::<u16>(), any::<u8>(), any::<u16>())),
        script in frames(),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        kick_off_base(&mut state);
        let mut records = [records.0, records.1];
        // Distinct teams, neither numbered as no team: `GetPlayer` finds each by its number.
        records[0][COUNTRY] %= u8::MAX;
        records[1][COUNTRY] = records[0][COUNTRY];
        records[1][ORDINAL] = records[0][ORDINAL] ^ 1;
        // Each side's tactics its file's, as the menus' set-up leaves them (`SetupPlayers`).
        state.teams.pl1_tactics = records[0][TACTICS_AT].into();
        state.teams.pl2_tactics = records[1][TACTICS_AT].into();
        let (table, tactics_records) = tactics(seed);
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        let rules = MatchRules {
            max_subs: min_subs,
            bench_size: max_subs,
            ..upstream_rules()
        };
        let set_up = TeamSetUp {
            cards_track: 0,
            bench_size: max_subs,
            training: false,
            no_injuries_cards: false,
            equal_teams: None,
            tactics: &table.0,
        };
        let name = |at: usize| {
            let mut name = [0; TEAM_NAME];
            name.copy_from_slice(&records[at][TEAM_NAME_AT..TEAM_NAME_AT + TEAM_NAME]);
            name
        };
        let mut start = TeamsStart {
            teams: [
                start_team(&records[0], u16::MAX, name(0)),
                start_team(&records[1], u16::MAX, name(1)),
            ],
            kits_chosen,
            set_up,
            counted_bench: set_up.bench_size,
            value_mode: StatusMode::Injuries,
            friendly: true,
            career: false,
        };
        let mut ours = state.clone();
        let mut our_rules = rules.clone();
        let Ok(appearances) = set_up_teams(&mut ours, &mut our_rules, &mut start) else {
            return Ok(());
        };
        stadium(&mut ours, STADIUM_BLANKS, 0);
        let fans = PitchFans {
            top: ours.animation.pitch_dat_buffer_top_fans,
            bottom: ours.animation.pitch_dat_buffer_bottom_fans,
        };
        let Ok((_, kick_off)) = start_sequence(
            &mut ours,
            &mut our_rules,
            (choice, random_picture),
            (|_| fans, [Controls(0); 2], 0),
        ) else {
            return Ok(());
        };
        our_rules.game_length = game_length;
        let faces = Faces { individual, goalkeepers: [0, 1, 2, 0, 1, 2, 0, 0, 0, 0], face3: [0, 0] };
        let [top, bottom] = &start.teams;
        let form = FormRoll {
            teams: [(top, appearances[0]), (bottom, appearances[1])].map(|(team, appearance)| {
                GameTeam { record: team.file.clone(), price_rank: 0, appearance }
            }),
            game_draw: 0,
            friendly: true,
            random_pitch: random_picture,
            day: Day { season, seed: day_seed, phase: 0 },
            random_seed,
        };
        let set_up = MatchSetUp { rules: our_rules, form, faces, tactics: table };
        let Ok(mut game) = Match::kick_off(ours, style, set_up, (&kick_off, KeyQueue::default()))
        else {
            return Ok(());
        };
        let setting = Setting {
            style,
            rules,
            world: WorldSetting::default(),
            tactics: Some(tactics_records),
            form: Some(FormSetup {
                teams: records,
                appearances: [0, 0],
                game_draw: 0,
                friendly: true,
                random_pitch: random_picture,
                day: (season, day_seed),
                random_seed,
            }),
            faces: Some(FacesSetup {
                individual,
                goalkeepers: faces.goalkeepers,
                face3: faces.face3,
            }),
            keys: Some(KeyQueueSetup::default()),
            start_build: Some(StartBuild {
                records,
                kits_chosen,
                picked: [u16::MAX; 2],
                names: [[0; TEAM_NAME]; 2],
                selected: ([[0; 16]; START_SELECTED], 0, false),
                pitch: (by_month, month, pitch_type, random_picture),
                subs: (min_subs, max_subs),
                friendly: true,
                game_length,
                held: [0; 2],
                value_mode: 0,
                no_load_pause: false,
            }),
            ..Setting::default()
        };
        oracle.set_hil_scenes(&[]);
        oracle.set_match_script(&script);
        let setup = match_setup(&state, &setting);
        let (_, _, played) = oracle
            .match_call((&state.to_portable(Tiers::ALL), state_extra(&state)), setup, MatchFn::WholeMatch)
            .ok_or_else(|| TestCaseError::fail("upstream refuses the match"))?;
        let frames = oracle.played_frames();
        prop_assert_eq!(i64::try_from(frames.len()).expect("frames"), played);
        let shape = game.state.shape();
        for (at, (drawn, (theirs, extra))) in script.iter().zip(&frames).enumerate() {
            let inputs = drawn.map(|(controls, key)| PlayerInput { controls: Controls(controls), key });
            let Ok(frame) = game.step(inputs) else {
                break;
            };
            let upstream = upstream_state((theirs, *extra), shape)?;
            alike_states(&mut oracle, (&mut game.state, &upstream), &setting, &format!("frame {at}"))?;
            if frame.result != FrameResult::Done && frame.result != FrameResult::Held
                || !within_span(&game.state)
            {
                break;
            }
        }
    }
}
