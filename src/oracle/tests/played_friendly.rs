//! A friendly played by the match engine with the computer on both sides
//! (`openswos_core::played::friendly`, docs/PLAN.md M8 #5d) against upstream's: two of England's
//! clubs (the PC game's `TEAM.008`), the session's tactics as the game starts them, the game as
//! `InitAndPlayGame` sets a friendly up past its line-ups' menu (the session's pitch, its
//! benches, each side's tactics its file's, the game a friendly), kicked off by
//! `kick_off_friendly`, then played on both sides to the match's end with no stick moved
//! (upstream's whole-match rig on an idle script, its last frame's state kept; `play_within`):
//! the frames played, the states at the end and the result alike. Three minutes a match (the
//! shortest game). A season's pitch of a month past its odds (ours refuses, upstream reads past
//! its table) is left out.
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::start::{CONTROLS, SUBSTITUTES, TACTICS_AT, pitch};
use match_harness::{
    Setting, WorldSetting, alike_states, match_setup, state_extra, upstream_rules, upstream_state,
};
use openswos_common::{BugFixes, ByteWriter, Importer};
use openswos_core::data::{CpuTactics, PresetTactics};
use openswos_core::match_engine::input::PlayerInput;
use openswos_core::match_engine::start::StartError;
use openswos_core::match_engine::state::{Generators, MatchState, Shape, Tiers};
use openswos_core::played::friendly::{Friendly, FriendlyError, kick_off_friendly};
use openswos_core::played::{friendly_game, play_within, played_result};
use openswos_core::sim::{Day, ModRules, RECORD_LEN};
use openswos_game_style::{Amiga50Hz, Dos70Hz, GameStyle, Release};
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{
    FacesSetup, FormSetup, FramesKept, KeyQueueSetup, MatchFn, START_SELECTED, StartBuild,
    TACTICS_RECORD, TACTICS_SLOTS, TEAM_NAME,
};
use openswos_rng::Generator;
use openswos_tac_resource::TeamTactics;
use openswos_tactics_json_resource::read_folder;
use openswos_team_resource::{TeamControls, TeamFileFormat};
use openswos_test_utils::{assets_path, tactics_path};
use proptest::prelude::*;

/// The most frames a match may take: past a three-minute match's at the DOS release's 70
/// frames a second.
const FRAMES: usize = 60_000;

/// The shortest game (`_gameLength` 0: three minutes).
const SHORTEST: u16 = 0;

/// A friendly's game type (`_gameType` 0: none of the competitions').
const FRIENDLY: u16 = 0;

/// A selected team's line-up's places (`_selectedTeams`' players' prices, none here).
const PLACES: usize = 16;

/// The clubs of the PC game's `TEAM.008`.
const CLUBS: usize = 93;

/// The records of the PC game's `TEAM.008`, England's.
fn england() -> Vec<[u8; RECORD_LEN]> {
    let bytes = std::fs::read(assets_path().join("TEAM/TEAM.008")).expect("the fixture");
    let file = TeamFileFormat::import(&bytes).expect("a team file");
    file.teams
        .iter()
        .map(|team| {
            let mut writer = ByteWriter::with_capacity(RECORD_LEN);
            team.write(&mut writer);
            writer.into_bytes().try_into().expect("a team record")
        })
        .collect()
}

/// The session's tactics as the game starts them, the Amiga's formations; upstream's records.
fn session_tactics() -> (Vec<TeamTactics>, [[u8; TACTICS_RECORD]; TACTICS_SLOTS]) {
    let presets = PresetTactics::new(read_folder(&tactics_path()).expect("the built-in tactics"))
        .expect("every preset");
    let table = presets.session_table(Release::Amiga, CpuTactics::Normal, BugFixes::UPSTREAM_RIGS);
    let records = std::array::from_fn(|slot| {
        let mut writer = ByteWriter::new();
        table.get(slot).expect("a slot").write(&mut writer);
        writer.into_bytes().try_into().expect("a tactics record")
    });
    (table, records)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn a_friendly_is_upstream_s(
        clubs in (0..CLUBS, 0..CLUBS),
        ((_, globals), substitutes) in (pitch(), (0..=SUBSTITUTES, 0..=SUBSTITUTES)),
        (dos, individual, replays, highlights) in
            (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()),
        (generator, (season, day_seed, random_seed)) in
            ((any::<u8>(), any::<u8>()), (any::<u16>(), any::<u8>(), any::<u16>())),
    ) {
        prop_assume!(clubs.0 != clubs.1, "two clubs");
        let mut oracle = Oracle::lock();
        let england = england();
        let teams = [&england[clubs.0], &england[clubs.1]];
        let (table, tactics_records) = session_tactics();
        let style: &'static dyn GameStyle = if dos { &Dos70Hz } else { &Amiga50Hz };
        let game = friendly_game(globals, substitutes).expect("a pitch of the surfaces");
        let generators = Generators {
            primary: Generator::new(generator.0, generator.1),
            secondary: Generator::default(),
        };
        let friendly = Friendly {
            teams,
            game,
            game_length: SHORTEST,
            replays_highlights: (replays, highlights),
            individual_faces: individual,
            tactics: &table,
            style,
            generators,
            day: (Day { season, seed: day_seed, phase: 0 }, random_seed),
            mod_rules: ModRules::NONE,
            stoppage: None,
            long_bench: None,
            fixes: BugFixes::UPSTREAM_RIGS,
        };
        let kicked = kick_off_friendly(&friendly);
        prop_assume!(
            !matches!(kicked, Err(FriendlyError::Start(StartError::PastMonths(_)))),
            "a month past the season's odds"
        );
        let (mut played, _) = kicked.expect("kicked off");
        // Upstream's: the state and rules before the set-up as `InitAndPlayGame` leaves them.
        let mut state = MatchState::at_start(Shape::default());
        state.generators = generators;
        state.clock.play_game = 1;
        state.teams.pl1_tactics = u16::from(teams[0][TACTICS_AT]);
        state.teams.pl2_tactics = u16::from(teams[1][TACTICS_AT]);
        let mut rules = upstream_rules();
        game.set_up_match(&mut state, &mut rules);
        rules.game_length = SHORTEST;
        rules.auto_replays = replays;
        rules.auto_save_highlights = highlights;
        let records = teams.map(|record| {
            let mut record = *record;
            record[CONTROLS] = TeamControls::Computer.into();
            record
        });
        let (by_month, month, pitch_type) = globals;
        let faces = played.set_up.faces;
        let setting = Setting {
            style,
            rules,
            world: WorldSetting { game_type: FRIENDLY, ..WorldSetting::default() },
            tactics: Some(tactics_records),
            form: Some(FormSetup {
                teams: records,
                appearances: [0, 0],
                game_draw: 0,
                friendly: true,
                random_pitch: true,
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
                kits_chosen: false,
                picked: [u16::MAX; 2],
                names: [[0; TEAM_NAME]; 2],
                selected: ([[0; PLACES]; START_SELECTED], 0, false),
                pitch: (by_month, month, pitch_type, true),
                subs: substitutes,
                friendly: true,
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
            return Err(TestCaseError::fail("upstream halts in a friendly of the game's clubs"));
        };
        let upstream_frames = usize::try_from(upstream_frames).expect("frames");
        prop_assume!(upstream_frames < FRAMES, "upstream's match ended");
        let frames = play_within(&mut played, |_| [PlayerInput::default(); 2], FRAMES)
            .expect("played");
        prop_assert_eq!(frames, Some(upstream_frames), "the frames played");
        let last = oracle.played_frames();
        let [(theirs, extra)] = last.as_slice() else {
            return Err(TestCaseError::fail("upstream's last frame kept alone"));
        };
        let upstream = upstream_state((theirs, *extra), played.state.shape())?;
        prop_assert_eq!(played_result(&played.state), played_result(&upstream), "the result");
        alike_states(&mut oracle, (&mut played.state, &upstream), &setting, "the match's end")?;
    }
}
