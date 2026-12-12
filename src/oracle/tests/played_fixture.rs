//! A competition's fixture played by the match engine (`openswos_core::played`, docs/PLAN.md M8
//! #3a) against upstream's: two random team files the computer plays, the game's state as before
//! a match (`MatchState::at_start`) and its formations the built-in tactics, the game set up as a
//! fixture's (a cup's extra time and shoot-out, a second leg's first-leg goals, the benches, the
//! cards' track: `FixtureGame::set_up_match`, upstream's globals the competition sets before
//! `InitializeInGameTeamsAndStartGame`), then played on both sides to the match's end with no
//! stick moved (upstream's whole-match rig on an idle script, its last frame's state kept;
//! `play_out`): the frames played, the states at the end and the result left for the competition
//! (`played_result`: upstream's caches' sources) alike. Three minutes a match (the shortest
//! game). Cases whose start ours refuses are left out, and those upstream's match never ends in
//! (a restart a random file's players never take, as in the C).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::start::{
    CONTROLS, COUNTRY, DIY, HEADER, LINE_UP, NAME_AT, NAME_LEN, ORDINAL, PLAYER, STADIUM_BLANKS,
    SUBSTITUTES, TACTICS_AT, TEAM_NAME_AT, pitch, record, start_team,
};
use match_harness::{
    Setting, WorldSetting, alike_states, match_setup, state_extra, upstream_state,
};
use openswos_common::{ByteWriter, Importer};
use openswos_core::match_engine::form::{FormRoll, GameTeam};
use openswos_core::match_engine::game_loop::{Match, MatchSetUp};
use openswos_core::match_engine::input::{Controls, PlayerInput};
use openswos_core::match_engine::keys::KeyQueue;
use openswos_core::match_engine::player_positioning::TacticsTable;
use openswos_core::match_engine::player_sprites::Faces;
use openswos_core::match_engine::rules::{MatchRules, SecondLeg};
use openswos_core::match_engine::start::{
    PitchChoice, PitchFans, TeamsStart, set_up_teams, stadium, start_sequence,
};
use openswos_core::match_engine::state::{MatchState, Shape, Tiers};
use openswos_core::match_engine::team_set_up::TeamSetUp;
use openswos_core::played::{FixtureGame, play_out, played_result};
use openswos_core::sim::{Day, StatusMode};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{
    FacesSetup, FormSetup, FramesKept, KeyQueueSetup, MatchFn, START_SELECTED, StartBuild,
    TACTICS_RECORD, TACTICS_SLOTS, TEAM_NAME,
};
use openswos_tac_resource::TeamTactics;
use openswos_tactics_json_resource::{Preset, PresetFile, Release, TacticsJsonFormat};
use openswos_test_utils::tactics_path;
use proptest::prelude::*;

/// The most frames a match may take on upstream's side: past a three-minute match's, its extra
/// time and shoot-out at the DOS release's 70 frames a second.
const FRAMES: usize = 60_000;

/// A team file's controls: the computer's (`teamControls` 1).
const COMPUTER: u8 = 1;

/// The shortest game (`_gameLength` 0: three minutes).
const SHORTEST: u16 = 0;

/// The most goals of a first leg drawn.
const FIRST_LEG_GOALS: u16 = 4;

/// The cards' tracks drawn (`substitutesCount`: a league's 0, a cup's above).
const TRACKS: i16 = 3;

/// No stick moved, no key.
const IDLE: PlayerInput = PlayerInput {
    controls: Controls(0),
    key: 0,
};

/// The session's formations as the game's built-in tactics: the twelve presets in their slots
/// (as OpenSWOS plays them, `data/tactics/<id>.json`), the users' six the first six presets'
/// (the test's choice); ours and upstream's records.
fn built_in_tactics() -> (TacticsTable, [[u8; TACTICS_RECORD]; TACTICS_SLOTS]) {
    let dir = tactics_path();
    let presets = Preset::ALL.map(|preset| {
        let file = PresetFile {
            preset,
            release: Release::Shipped,
        };
        let bytes = std::fs::read(dir.join(file.file_name())).expect("a built-in tactics file");
        TacticsJsonFormat::import(&bytes)
            .expect("built-in tactics")
            .tactics
    });
    let mut slots = presets.iter().cycle();
    let table: [TeamTactics; TACTICS_SLOTS] =
        std::array::from_fn(|_| slots.next().expect("the presets, cycled").clone());
    let records = std::array::from_fn(|slot| {
        let mut writer = ByteWriter::new();
        table.get(slot).expect("a slot").write(&mut writer);
        writer.into_bytes().try_into().expect("a tactics record")
    });
    (TacticsTable(table), records)
}

/// A fixture's game: its pitch's picture drawn, the benches, the cards' track, extra time, a
/// shoot-out, a second leg (its second game's, the first leg's goals). Its pitch is the case's
/// own, its column the match's end's.
fn fixture() -> impl Strategy<Value = FixtureGame> {
    (
        (0..=SUBSTITUTES, 0..=SUBSTITUTES, 0..TRACKS),
        (any::<bool>(), any::<bool>()),
        prop::option::of((any::<bool>(), (0..FIRST_LEG_GOALS, 0..FIRST_LEG_GOALS))),
    )
        .prop_map(
            |((fewest, bench, cards_track), (extra_time, penalties), leg)| FixtureGame {
                random_picture: false,
                pitch: PitchChoice::Drawn,
                substitutes: (fewest, bench),
                cards_track,
                column: 0,
                extra_time,
                penalties,
                second_leg: leg.map(|(playing_second_game, first_leg_goals)| SecondLeg {
                    playing_second_game,
                    first_leg_goals,
                }),
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn a_fixture_s_match_is_upstream_s(
        records in (record(), record()),
        (kits_chosen, ((choice, (by_month, month, pitch_type)), random_picture)) in
            (any::<bool>(), (pitch(), any::<bool>())),
        (game, dos) in (fixture(), any::<bool>()),
        (individual, (season, day_seed, random_seed)) in
            (prop::bool::weighted(0.8), (any::<u16>(), any::<u8>(), any::<u16>())),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = MatchState::at_start(Shape::default());
        // The game played, as the menus set it before the set-up.
        state.clock.play_game = 1;
        let mut records = [records.0, records.1];
        // Distinct teams, neither numbered as no team: `GetPlayer` finds each by its number.
        records[0][COUNTRY] %= u8::MAX;
        records[1][COUNTRY] = records[0][COUNTRY];
        records[1][ORDINAL] = records[0][ORDINAL] ^ 1;
        for record in &mut records {
            record[CONTROLS] = COMPUTER;
            // Each player's name within the font a scorer's row is written in, as the game's
            // are (upstream reads before its widths' table, ours refuses).
            for at in (HEADER..).step_by(PLAYER).take(usize::from(LINE_UP)) {
                let name = &mut record[at + NAME_AT..at + NAME_AT + NAME_LEN];
                for byte in name.iter_mut().take_while(|byte| **byte != 0) {
                    if *byte < b' ' {
                        *byte = b' ';
                    }
                }
            }
        }
        // Each side's tactics its file's, as the menus' set-up leaves them (`SetupPlayers`).
        state.teams.pl1_tactics = records[0][TACTICS_AT].into();
        state.teams.pl2_tactics = records[1][TACTICS_AT].into();
        let game = FixtureGame { random_picture, pitch: choice, ..game };
        let mut rules = MatchRules::default();
        game.set_up_match(&mut state, &mut rules);
        let (table, tactics_records) = built_in_tactics();
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        let (min_subs, max_subs) = game.substitutes;
        let set_up = TeamSetUp {
            cards_track: rules.cards_track,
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
            friendly: false,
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
            (game.pitch, game.random_picture),
            (|_| fans, [Controls(0); 2], 0),
        ) else {
            return Ok(());
        };
        our_rules.game_length = SHORTEST;
        let faces = Faces { individual, goalkeepers: [0, 1, 2, 0, 1, 2, 0, 0, 0, 0], face3: [0, 0] };
        let [top, bottom] = &start.teams;
        let form = FormRoll {
            teams: [(top, appearances[0]), (bottom, appearances[1])].map(|(team, appearance)| {
                GameTeam { record: team.file.clone(), price_rank: 0, appearance }
            }),
            game_draw: 0,
            friendly: false,
            random_pitch: random_picture,
            day: Day { season, seed: day_seed, phase: 0 },
            random_seed,
        };
        let set_up = MatchSetUp { rules: our_rules, form, faces, tactics: table };
        let Ok(mut played) = Match::kick_off(ours, style, set_up, (&kick_off, KeyQueue::default()))
        else {
            return Ok(());
        };
        let setting = Setting {
            style,
            rules,
            world: WorldSetting { game_type: DIY, ..WorldSetting::default() },
            tactics: Some(tactics_records),
            form: Some(FormSetup {
                teams: records,
                appearances: [0, 0],
                game_draw: 0,
                friendly: false,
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
                friendly: false,
                game_length: SHORTEST,
                held: [0; 2],
                value_mode: 0,
                no_load_pause: false,
            }),
            ..Setting::default()
        };
        oracle.set_hil_scenes(&[]);
        oracle.set_match_script(&vec![[(0, 0); 2]; FRAMES]);
        oracle.set_frames_kept(FramesKept::Last);
        let setup = match_setup(&state, &setting);
        let portable = state.to_portable(Tiers::ALL);
        let called = (portable.as_slice(), state_extra(&state));
        let Some((_, _, upstream_frames)) = oracle.match_call(called, setup, MatchFn::WholeMatch)
        else {
            // Upstream halts in a frame (a table read past): ours refuses the same frame.
            let halted = oracle.frames_played();
            let mut asked = 0;
            let refused = play_out(&mut played, |_| {
                asked += 1;
                assert!(asked <= halted + 1, "a frame past upstream's halt");
                [IDLE; 2]
            });
            prop_assert!(refused.is_err(), "upstream halts, ours plays on");
            prop_assert_eq!(asked, halted + 1, "the frame upstream halts in");
            return Ok(());
        };
        let upstream_frames = usize::try_from(upstream_frames).expect("frames");
        if upstream_frames == FRAMES {
            // Upstream's match never ended: a restart nobody takes.
            return Ok(());
        }
        let mut asked = 0;
        let frames = play_out(&mut played, |_| {
            asked += 1;
            assert!(asked <= upstream_frames, "a frame past upstream's match");
            [IDLE; 2]
        });
        prop_assert_eq!(frames, Ok(upstream_frames), "the frames played");
        let last = oracle.played_frames();
        let [(theirs, extra)] = last.as_slice() else {
            return Err(TestCaseError::fail("upstream's last frame kept alone"));
        };
        let upstream = upstream_state((theirs, *extra), played.state.shape())?;
        let result = played_result(&played.state);
        prop_assert_eq!(result, played_result(&upstream), "the result");
        alike_states(&mut oracle, (&mut played.state, &upstream), &setting, "the match's end")?;
    }
}
