//! `openswos_core::match_engine::start` against upstream's src/game_init.c
//! `InitializeInGameTeamsAndStartGame` to its match's sequence (`SetPitchTypeAndNumber`, the
//! match on, `InitGameSaveTeams`), run on a random match state on both sides: two random team
//! files (each line-up its own, its players' names ended, its prices within the steps), the kits
//! chosen or not, the picks, a training game's names, the selected teams and the equal teams, the
//! pitch by month, drawn or chosen and its picture drawn or not, the substitutes, the
//! suspensions' track, the game's type and length, a friendly, a training game, the testers'
//! rule, the value's mode, the sticks held (fire mostly released). The state, the answers (the
//! appearances, the pitch, the fans' sides, the computer's teams, the game's length played), the
//! teams as they kicked off and the files after (their values reckoned) alike. Cases ours refuses
//! (a line-up or a record past the team's, a colour past the kits' tables, fire held: upstream
//! reads past them, waits for ever) are left out. The pitch's file is the state's (`LoadPitchMap`'s stub), its pictures' work the
//! view's (`FixupAndColorPitchFile`'s stub keeps its simulation half).
#![cfg(not(oracle_unavailable))]

mod match_harness;

use match_harness::start::{
    CAREER, COUNTRY, DIY, FIRE, GAME_LENGTHS, GAME_TYPES, MONTHS, ORDINAL, PICTURE_SHIFT,
    STADIUM_BLANKS, SUBSTITUTES, TEAM_NAME_AT, c_layout, pitch, record, start_team, stick,
};
use match_harness::{Setting, WorldSetting, alike_answer, random_state, tactics, upstream_rules};
use openswos_core::competition::value::selected_teams_average;
use openswos_core::match_engine::input::Controls;
use openswos_core::match_engine::rules::MatchRules;
use openswos_core::match_engine::start::{
    PitchFans, StartError, TeamsStart, set_up_teams, stadium, start_sequence,
};
use openswos_core::match_engine::state::{MatchState, Shape};
use openswos_core::match_engine::team_set_up::TeamSetUp;
use openswos_oracle::Oracle;
use openswos_oracle::match_call::{MatchFn, START_SELECTED, StartBuild, TEAM_NAME, started};
use proptest::prelude::*;

/// `state` made a match's to start from: nothing paused (the stadium's waits are vertical
/// blanks).
fn base(state: &mut MatchState) {
    state.replay.paused = 0;
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_match_s_start_is_upstream_s(
        seed in 1..u64::MAX,
        records in (record(), record()),
        (kits_chosen, picked, names) in
            (any::<bool>(), any::<[u16; 2]>(), any::<[[u8; TEAM_NAME]; 2]>()),
        (selected, count, equal) in (
            any::<[[u8; 16]; START_SELECTED]>(),
            0..=u16::try_from(START_SELECTED).expect("4 teams"),
            prop::bool::weighted(0.3),
        ),
        ((choice, (by_month, month, pitch_type)), random_picture) in (pitch(), any::<bool>()),
        (min_subs, max_subs, cards_track) in
            (0..=SUBSTITUTES, 0..=SUBSTITUTES, prop_oneof![Just(0u16), Just(1), any::<u16>()]),
        (game_type, game_length, friendly) in (0..GAME_TYPES, 0..GAME_LENGTHS, any::<bool>()),
        (training, no_injuries_cards, value_mode) in
            (prop::bool::weighted(0.2), prop::bool::weighted(0.2), prop_oneof![Just(0i16), -1i16..=1]),
        (held, no_load_pause, audio_flag) in ([stick(), stick()], any::<bool>(), any::<u8>()),
    ) {
        let mut oracle = Oracle::lock();
        let mut state = random_state(&mut oracle, seed, Shape::default());
        base(&mut state);
        // The vertical blanks' audio flag the state's own: upstream's blank sets it (no audio).
        state.unregistered.audio_flag = audio_flag;
        let mut records = [records.0, records.1];
        // Distinct teams, neither numbered as no team: `GetPlayer` finds each by its number.
        records[0][COUNTRY] %= u8::MAX;
        records[1][COUNTRY] = records[0][COUNTRY];
        records[1][ORDINAL] = records[0][ORDINAL] ^ 1;
        let (table, tactics_records) = tactics(seed);
        let rules = MatchRules {
            cards_track,
            max_subs: min_subs,
            bench_size: max_subs,
            training,
            no_injuries_cards,
            ..upstream_rules()
        };
        let career = game_type == CAREER;
        let selected_teams = &selected[..usize::from(count)];
        let set_up = TeamSetUp {
            cards_track,
            bench_size: max_subs,
            training,
            no_injuries_cards,
            equal_teams: (equal && !career).then(|| selected_teams_average(selected_teams))
                .flatten(),
            tactics: &table.0,
        };
        let team_name = |at: usize| {
            let mut name = [0; TEAM_NAME];
            name.copy_from_slice(&records[at][TEAM_NAME_AT..TEAM_NAME_AT + TEAM_NAME]);
            if training { names[at] } else { name }
        };
        let mut start = TeamsStart {
            teams: [
                start_team(&records[0], picked[0], team_name(0)),
                start_team(&records[1], picked[1], team_name(1)),
            ],
            kits_chosen,
            set_up,
            counted_bench: set_up.bench_size,
            value_mode: value_mode.into(),
            friendly,
            career,
        };
        let mut ours = state.clone();
        let mut our_rules = rules.clone();
        let Ok(appearances) = set_up_teams(&mut ours, &mut our_rules, &mut start) else {
            return Ok(());
        };
        stadium(&mut ours, if no_load_pause { 0 } else { STADIUM_BLANKS }, 0);
        let fans = PitchFans {
            top: ours.animation.pitch_dat_buffer_top_fans,
            bottom: ours.animation.pitch_dat_buffer_bottom_fans,
        };
        let controls = held.map(Controls);
        let (pitch, kick_off) = match start_sequence(
            &mut ours,
            &mut our_rules,
            (choice, random_picture),
            (|_| fans, controls, 0),
        ) {
            Ok(started) => started,
            Err(refused) => {
                // Refused only where upstream reads past the odds or waits for ever.
                let reason = match refused {
                    StartError::PastMonths(_) => month >= MONTHS,
                    StartError::FireHeld => held.iter().any(|&stick| stick & FIRE != 0),
                    StartError::Team(_)
                    | StartError::Status(_)
                    | StartError::PastOdds
                    | StartError::Fade(_) => false,
                };
                prop_assert!(reason, "refused: {:?}", refused);
                return Ok(());
            }
        };
        let game_length_played = if friendly || game_type == DIY { game_length } else { 0 };
        let setting = Setting {
            rules,
            world: WorldSetting { game_type, ..WorldSetting::default() },
            tactics: Some(tactics_records),
            start_build: Some(StartBuild {
                records,
                kits_chosen,
                picked,
                names,
                selected: (selected, count, equal),
                pitch: (by_month, month, pitch_type, random_picture),
                subs: (min_subs, max_subs),
                friendly,
                game_length,
                held,
                value_mode,
                no_load_pause,
            }),
            ..Setting::default()
        };
        let answer = started(
            appearances,
            u16::from(pitch.picture) << PICTURE_SHIFT
                | u16::try_from(pitch.surface.index()).expect("7 surfaces"),
            our_rules.fans_sides_swapped,
            ([our_rules.team1_computer, our_rules.team2_computer], game_length_played),
        );
        alike_answer(&mut oracle, (&state, &setting), MatchFn::StartMatch, |state| {
            *state = ours.clone();
            answer
        })?;
        prop_assert_eq!(
            oracle.kick_off_teams(),
            [c_layout(&kick_off.top), c_layout(&kick_off.bottom)],
            "the teams as they kicked off"
        );
        let files = oracle.form_teams();
        for (theirs, team) in files.iter().zip(&start.teams) {
            prop_assert_eq!(&theirs[..], team.file.image(), "a team's file after");
        }
    }
}
