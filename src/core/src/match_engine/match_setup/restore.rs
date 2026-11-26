//! The match's set-up (upstream src/match_setup.c `InitGameRestoreTeams`): the adverts and the
//! names' widths, the match's card chance drawn by the game's length, the teams as they kicked
//! off, the players' frames, the game's draw and both teams' form, the crowd calmed, the sides
//! drawn (which plays up, which kicks off), the match's counters cleared (a second leg's score
//! the first's), the draw list, the highlight ring, the clock, the result, the goal attempt, the
//! crowd's patterns, the match started, its samples. The pitch's palette and the screen's are
//! the view's; its factors are the rules' (`MatchRules::pitch`).

use thiserror::Error;

use openswos_game_style::GameStyle;
use openswos_hil_resource::TeamGame;

use super::super::adverts::init_advertisements;
use super::super::display::{DisplayError, init_display_sprites};
use super::super::form::{FormError, FormRoll, apply_team_tactics};
use super::super::game_state::{
    HighlightError, clear_save_flag_for_goal_sprites, copy_player_name_lengths,
    init_current_goal_highlight, reset_goal_attempt, reset_result_sprites, reset_time,
};
use super::super::player_positioning::TacticsTable;
use super::super::player_sprites::{Faces, FacesError, initialize_player_sprite_frame_indices};
use super::super::portable::TeamSide;
use super::super::random::rand;
use super::super::rules::MatchRules;
use super::super::sound::{
    crowd_reset_match_state, play_penalty_sample, play_sample1_if_not_training,
};
use super::super::state::{LB_EXTRA_LEN, MatchState};
use super::{TransitionError, init_animated_patterns, starting_match};

/// The match's card chances, of 16, by the game's length (3, 5, 7, 10 minutes) and a draw
/// (upstream `_playerCardChances3min` to `_playerCardChances10min`): fewer the longer the game.
const CARD_CHANCES: [[i16; 16]; 4] = [
    [4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7, 8, 9, 10],
    [2, 2, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 6],
    [1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4],
    [1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3],
];

/// The card chance's draw's bits (`& 0x1E`, then `>> 1`: the mask's low bit is shifted out
/// anyway).
const CARD_DRAW_BITS: u16 = 0x1E;

/// The sides' draws' bit.
const SIDE_BIT: u16 = 1;

/// The sound queue's write index at the kick-off (`_sfxQueueWriteIdx`'s 500).
const KICK_OFF_SOUND_QUEUE: u16 = 500;

/// The frames the fans wait at the kick-off (`_showFansCounter`'s 100).
const KICK_OFF_FANS: u16 = 100;

/// The teams as they kicked off (upstream `_topTeamSaved`, `_bottomTeamSaved`, a long bench's
/// `s_kickoff`): kept by the match's set-up (`InitGameSaveTeams`), outside the match's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KickOff {
    /// The top team's game record.
    pub top: TeamGame,
    /// The bottom team's.
    pub bottom: TeamGame,
    /// A long bench's places past the game's (`g_lbExtra`'s copy).
    pub long_bench: [u8; LB_EXTRA_LEN],
}

/// What the set-up draws for the match, its rules' and form's for its rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetUpDraws {
    /// The match's card chance (`MatchRules::card_chance`).
    pub card_chance: i16,
    /// The game's draw (`FormRoll::game_draw`).
    pub game_draw: u16,
}

/// Why the match cannot be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SetUpError {
    /// The game's length is past the card chances' (upstream reads past them).
    #[error("game length {0} is past the card chances'")]
    PastGameLengths(u16),
    /// The draw list cannot be built.
    #[error("the draw list: {0}")]
    Display(DisplayError),
    /// A team's form cannot be rolled.
    #[error("a team's form: {0}")]
    Form(FormError),
    /// The players' frames cannot be set.
    #[error("the players' frames: {0}")]
    Faces(FacesError),
    /// The highlight ring cannot be started.
    #[error("the highlight ring: {0}")]
    Highlight(HighlightError),
    /// The match cannot be started.
    #[error("the match's start: {0}")]
    Start(TransitionError),
}

/// The match set up (upstream `InitGameRestoreTeams`) from its teams at the kick-off, its form
/// rolled from `form` (its game's draw the drawn one) with `faces` and `tactics`: the draws the
/// match keeps.
///
/// # Errors
///
/// [`SetUpError`] when the game's length is past the card chances', or a layer cannot be run.
pub fn init_game_restore_teams(
    state: &mut MatchState,
    (style, rules): (&dyn GameStyle, &MatchRules),
    (form, faces, tactics): (&FormRoll, &Faces, &TacticsTable),
    kick_off: &KickOff,
) -> Result<SetUpDraws, SetUpError> {
    init_advertisements(state).map_err(SetUpError::Display)?;
    copy_player_name_lengths(state, rules);
    let chances = CARD_CHANCES
        .get(usize::from(rules.game_length))
        .ok_or(SetUpError::PastGameLengths(rules.game_length))?;
    let card_chance = chances[usize::from((rand(state, rules) & CARD_DRAW_BITS) >> 1)];
    state.unregistered.overlay_active = 0;
    state.teams.top_team_in_game = kick_off.top.clone();
    state.teams.bottom_team_in_game = kick_off.bottom.clone();
    if let Some(long) = &mut state.long_bench {
        long.lb_extra = kick_off.long_bench;
    }
    initialize_player_sprite_frame_indices(state, faces).map_err(SetUpError::Faces)?;
    let game_draw = rand(state, rules);
    let rolled = FormRoll {
        game_draw,
        ..form.clone()
    };
    for team in [TeamSide::Top, TeamSide::Bottom] {
        apply_team_tactics(state, (rules, tactics), &rolled, team).map_err(SetUpError::Form)?;
    }
    crowd_reset_match_state(state);
    state.flow.team_playing_up = (rand(state, rules) & SIDE_BIT) + 1;
    state.flow.team_starting = (rand(state, rules) & SIDE_BIT) + 1;
    clear_counters(state, rules);
    // Faithful to the original: the draw list built again, though nothing since the adverts'
    // init changed which sprites show.
    init_display_sprites(state).map_err(SetUpError::Display)?;
    init_current_goal_highlight(state).map_err(SetUpError::Highlight)?;
    reset_time(state, rules);
    reset_result_sprites(state).map_err(SetUpError::Display)?;
    clear_save_flag_for_goal_sprites(state);
    reset_goal_attempt(state);
    init_animated_patterns(state);
    let rules = MatchRules {
        card_chance,
        ..*rules
    };
    starting_match(state, style, &rules).map_err(SetUpError::Start)?;
    play_sample1_if_not_training(state, &rules);
    if state.clock.play_game != 0 {
        play_penalty_sample(state, &rules);
        state.crowd.sfx_queue_write_idx = KICK_OFF_SOUND_QUEUE;
        if !rules.training {
            state.animation.show_fans_counter = KICK_OFF_FANS;
        }
    }
    Ok(SetUpDraws {
        card_chance,
        game_draw,
    })
}

/// The match's counters cleared (upstream `InitGameRestoreTeams`' clears): the shoot-out, the
/// statistics, the bench, the scores (a second leg's the first leg's), the substitutions, the
/// teams' statistics.
fn clear_counters(state: &mut MatchState, rules: &MatchRules) {
    state.penalties.playing_penalties = 0;
    state.penalties.dont_show_scorers = 0;
    let flow = &mut state.flow;
    flow.stats_timer = 0;
    flow.show_stats = 0;
    flow.wait_for_player_to_go_in_timer = 0;
    flow.stats_team1_goals = 0;
    flow.stats_team2_goals = 0;
    let bench = &mut state.bench;
    bench.showing_user_stats = 0;
    bench.subs_teams_swapped = 0;
    bench.in_substitutes_menu = 0;
    bench.bench_off = 0;
    bench.leaving_subs_menu = 0;
    bench.substitute_in_progress = 0;
    bench.team1_num_subs = 0;
    bench.team2_num_subs = 0;
    bench.team1_goalkeeper_replaced = 0;
    bench.team2_goalkeeper_replaced = 0;
    state.camera.camera_leaving_subs_timer = 0;
    let penalties = &mut state.penalties;
    penalties.team1_goals_digit1 = 0;
    penalties.team1_goals_digit2 = 0;
    penalties.team2_goals_digit1 = 0;
    penalties.team2_goals_digit2 = 0;
    let (team1, team2) = rules.second_leg.map_or((0, 0), |leg| leg.first_leg_goals);
    state.result.team1_total_goals = team1;
    state.result.team2_total_goals = team2;
    state.teams.team1_stats_data.fill(0);
    state.teams.team2_stats_data.fill(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_engine::form::GameTeam;
    use crate::match_engine::portable::{Pointer, RingByte, SpritesTableSlot};
    use crate::match_engine::rules::SecondLeg;
    use crate::match_engine::sprites::{SpriteId, TEAM_PLAYERS};
    use crate::sim::{Day, MatchTeam, RECORD_LEN};
    use openswos_common::ByteReader;
    use openswos_game_style::Amiga50Hz;
    use openswos_tac_resource::{TACTICS_RECORD_LEN, TeamTactics};

    #[test]
    fn a_second_leg_starts_from_the_first_s_score() {
        let mut state = MatchState::default();
        state.result.team1_total_goals = 5;
        state.teams.team1_stats_data[0] = 3;
        let leg = MatchRules {
            second_leg: Some(SecondLeg {
                playing_second_game: true,
                first_leg_goals: (2, 1),
            }),
            ..MatchRules::default()
        };
        clear_counters(&mut state, &leg);
        assert_eq!(
            (
                state.result.team1_total_goals,
                state.result.team2_total_goals
            ),
            (2, 1)
        );
        assert_eq!(state.teams.team1_stats_data, [0; 7]);
        clear_counters(&mut state, &MatchRules::default());
        assert_eq!(state.result.team1_total_goals, 0);
    }

    /// A set-up's inputs: blank records and tactics, no faces of their own.
    fn inputs() -> (FormRoll, Faces, TacticsTable) {
        let team = GameTeam {
            record: MatchTeam::selected(&[0; RECORD_LEN]),
            price_rank: 0,
            appearance: 0,
        };
        let form = FormRoll {
            teams: [team.clone(), team],
            game_draw: 0,
            friendly: false,
            random_pitch: false,
            day: Day {
                season: 0,
                seed: 0,
                phase: 0,
            },
            random_seed: 0,
        };
        let faces = Faces {
            individual: false,
            goalkeepers: [0; _],
            face3: [0; 2],
        };
        let blank = [0; TACTICS_RECORD_LEN];
        let tactics = TacticsTable(std::array::from_fn(|_| {
            TeamTactics::read(&mut ByteReader::new(&blank)).expect("a tactics record")
        }));
        (form, faces, tactics)
    }

    /// `state`'s teams at the kick-off.
    fn kick_off(state: &MatchState) -> KickOff {
        KickOff {
            top: state.teams.top_team_in_game.clone(),
            bottom: state.teams.bottom_team_in_game.clone(),
            long_bench: [0; LB_EXTRA_LEN],
        }
    }

    #[test]
    fn the_teams_are_those_at_the_kick_off_the_adverts_hidden() {
        let mut state = MatchState::default();
        state.teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        state.teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        for (first, number) in [(0, 1), (TEAM_PLAYERS, 2)] {
            for player in SpritesTableSlot(first).players().expect("11 sprites") {
                state.sprites[player].team_number = number;
            }
        }
        state.highlights.goal_base_ptr = Pointer::To(RingByte(0));
        let mut kicked_off = kick_off(&state);
        kicked_off.top.field_27 = 1;
        kicked_off.bottom.field_27 = 2;
        state.adverts.advert_index = 3;
        for sprite in SpriteId::ALL {
            state.sprites[sprite].visible = 1;
        }
        let (form, faces, tactics) = inputs();
        init_game_restore_teams(
            &mut state,
            (&Amiga50Hz, &MatchRules::default()),
            (&form, &faces, &tactics),
            &kicked_off,
        )
        .expect("set up");
        assert_eq!(state.teams.top_team_in_game.field_27, 1);
        assert_eq!(state.teams.bottom_team_in_game.field_27, 2);
        assert_eq!(state.adverts.advert_index, 0);
        assert_eq!(state.sprites[SpriteId::Advert0].visible, 0);
    }

    #[test]
    fn a_game_past_the_card_chances_lengths_is_refused() {
        let mut state = MatchState::default();
        let long = MatchRules {
            game_length: 4,
            ..MatchRules::default()
        };
        let kicked_off = kick_off(&state);
        let (form, faces, tactics) = inputs();
        let result = init_game_restore_teams(
            &mut state,
            (&Amiga50Hz, &long),
            (&form, &faces, &tactics),
            &kicked_off,
        );
        assert_eq!(result, Err(SetUpError::PastGameLengths(4)));
    }

    #[test]
    fn a_longer_game_draws_fewer_cards() {
        for chances in CARD_CHANCES.windows(2) {
            for (shorter, longer) in chances[0].iter().zip(&chances[1]) {
                assert!(longer <= shorter);
            }
        }
    }
}
