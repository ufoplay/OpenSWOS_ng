//! The teams' set-up for a match (upstream src/game_init.c). Today the match's play reset and
//! the teams' match info filled at each start (`InitTeamsData`): the game's first team at the
//! top of the pitch while it plays up, its controls, sprites, records and tactics. The game
//! style upstream applies there first (`ApplyGameStyle`) is the match's `GameStyle`; what it
//! writes outside the match state (`_gameNotInProgressCounterWriteOnly`) nothing reads.

use super::game_types::PlayState;
use super::portable::{Pointer, SpritesTableSlot, TeamSide};
use super::records::TeamInfo;
use super::rules::{MatchRules, TeamControls};
use super::sprites::TEAM_PLAYERS;
use super::state::MatchState;

/// The game's first team's sprites' table: the table's first 11 slots (upstream
/// `_team1SpritesTable`).
const TEAM1_SPRITES: SpritesTableSlot = SpritesTableSlot(0);

/// The game's second team's: the next 11 (`_team2SpritesTable`).
const TEAM2_SPRITES: SpritesTableSlot = SpritesTableSlot(TEAM_PLAYERS);

/// `_teamPlayingUp` while the game's first team plays up the pitch, at the top.
const FIRST_PLAYS_UP: u16 = 1;

/// The game's first team's number.
const TEAM1_NUMBER: i16 = 1;

/// The game's second team's number.
const TEAM2_NUMBER: i16 = 2;

/// The player a team updates first: its last (`updatePlayerIndex`).
const FIRST_UPDATED_PLAYER: i16 = 10;

/// None: no direction, no spin (`0xFFFF`).
const NONE: i16 = -1;

/// No break camera mode (`0xFFFF`).
const NO_BREAK_CAMERA: u16 = 0xFFFF;

/// A team of the game: its side's records and stats (the game's first team's are the top's),
/// its sprites, its number, its controls, its tactics.
struct GameTeam {
    records: TeamSide,
    sprites: SpritesTableSlot,
    number: i16,
    controls: TeamControls,
    tactics: u16,
}

/// The match's play reset and both teams' match info filled (upstream `InitTeamsData`): no
/// scorer, booking, last player or team, penalty, stoppage; the game in progress; the game's
/// first team at the top while it plays up (else at the bottom), each facing the other.
/// Faithful to the original: the last goalkeeper who played is cleared whole, as the Amiga's
/// 32-bit pointer is (upstream's 64-bit build clears its low half only, through a 32-bit
/// declaration).
pub fn init_teams_data(state: &mut MatchState, rules: &MatchRules) {
    let ball = &mut state.ball;
    ball.current_scorer = Pointer::Null;
    ball.last_player_before_goalkeeper = Pointer::Null;
    ball.player_had_ball = 0;
    ball.last_keeper_played = Pointer::Null;
    ball.last_team_played = Pointer::Null;
    ball.last_player_played = Pointer::Null;
    ball.last_team_played_before_break = Pointer::Null;
    let flow = &mut state.flow;
    flow.goal_scored = 0;
    flow.run_slower = 0;
    flow.goal_out = 0;
    flow.fire_blocked = 0;
    flow.stoppage_timer_total = 0;
    flow.stoppage_timer_active = 0;
    flow.stoppage_event_timer = 0;
    flow.game_state_pl = PlayState::InProgress.word();
    flow.game_state = PlayState::InProgress.word();
    flow.break_state = 0;
    flow.break_camera_mode = NO_BREAK_CAMERA;
    state.referee.which_card = 0;
    state.referee.booked_player = Pointer::Null;
    state.bench.penalty = 0;
    state.camera.goal_camera_mode = 0;
    state.clock.in_game_counter = 0;
    let first = GameTeam {
        records: TeamSide::Top,
        sprites: TEAM1_SPRITES,
        number: TEAM1_NUMBER,
        controls: rules.team1_controls,
        tactics: state.teams.pl1_tactics,
    };
    let second = GameTeam {
        records: TeamSide::Bottom,
        sprites: TEAM2_SPRITES,
        number: TEAM2_NUMBER,
        controls: rules.team2_controls,
        tactics: state.teams.pl2_tactics,
    };
    let (top, bottom) = if state.flow.team_playing_up == FIRST_PLAYS_UP {
        (first, second)
    } else {
        (second, first)
    };
    fill(&mut state.teams.top_team_data, &top, TeamSide::Bottom);
    fill(&mut state.teams.bottom_team_data, &bottom, TeamSide::Top);
}

/// Team info `info` filled for `team`, facing `opponents`: its play reset.
fn fill(info: &mut TeamInfo, team: &GameTeam, opponents: TeamSide) {
    info.opponents_team = Pointer::To(opponents);
    info.in_game_team = Pointer::To(team.records);
    info.team_stats = Pointer::To(team.records);
    info.player_number = team.controls.player.cast_signed();
    info.player_coach_number = team.controls.coach.cast_signed();
    info.is_pl_coach = team.controls.player_coaches.cast_signed();
    info.sprites_table = Pointer::To(team.sprites);
    info.team_number = team.number;
    info.tactics = team.tactics.cast_signed();
    info.goalkeeper_playing = 0;
    info.reset_controls = 0;
    info.update_player_index = FIRST_UPDATED_PLAYER;
    info.controlled_player = Pointer::Null;
    info.pass_to_player = Pointer::Null;
    info.passing_kicking_player = Pointer::Null;
    info.player_has_ball = 0;
    info.goalkeeper_diving_right = 0;
    info.goalkeeper_diving_left = 0;
    info.ball_out_of_play_or_keeper = 0;
    info.goalie_playing_or_out = 0;
    info.passing_ball = 0;
    info.passing_to_player = 0;
    info.player_switch_timer = 0;
    info.ball_in_play = 0;
    info.ball_out_of_play = 0;
    info.pass_kick_timer = 0;
    info.ball_can_be_controlled = 0;
    info.field_72 = 0;
    info.ball_controlling_player_direction = NONE;
    info.field_74 = 0;
    info.won_the_ball_timer = 0;
    info.spin_timer = NONE;
    info.field_3_c = 0;
    info.goalkeeper_saved_comment_timer = 0;
    info.last_heading_tackling_player = Pointer::Null;
    info.field_4_e = 0;
    info.header_or_tackle = 0;
    info.shooting = 0;
    info.pass_in_progress = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rules with the game's first team a player's and the second a coach's.
    fn rules() -> MatchRules {
        MatchRules {
            team1_controls: TeamControls {
                player: 1,
                coach: 0,
                player_coaches: 0,
            },
            team2_controls: TeamControls {
                player: 0,
                coach: 2,
                player_coaches: 0x00FF,
            },
            ..MatchRules::default()
        }
    }

    #[test]
    fn the_first_team_plays_at_the_top_while_it_plays_up() {
        let mut state = MatchState::default();
        state.flow.team_playing_up = FIRST_PLAYS_UP;
        state.teams.pl1_tactics = 3;
        state.teams.pl2_tactics = 5;
        init_teams_data(&mut state, &rules());
        let top = &state.teams.top_team_data;
        assert_eq!(
            (
                top.team_number,
                top.sprites_table,
                top.in_game_team,
                top.opponents_team,
                top.player_number,
                top.tactics
            ),
            (
                TEAM1_NUMBER,
                Pointer::To(TEAM1_SPRITES),
                Pointer::To(TeamSide::Top),
                Pointer::To(TeamSide::Bottom),
                1,
                3
            )
        );
        let bottom = &state.teams.bottom_team_data;
        assert_eq!(
            (
                bottom.team_number,
                bottom.sprites_table,
                bottom.team_stats,
                bottom.player_coach_number,
                bottom.is_pl_coach,
                bottom.tactics
            ),
            (
                TEAM2_NUMBER,
                Pointer::To(TEAM2_SPRITES),
                Pointer::To(TeamSide::Bottom),
                2,
                0x00FF,
                5
            )
        );
        assert_eq!(
            (
                bottom.spin_timer,
                bottom.update_player_index,
                bottom.ball_controlling_player_direction
            ),
            (NONE, FIRST_UPDATED_PLAYER, NONE)
        );
    }

    #[test]
    fn otherwise_the_second_team_plays_at_the_top() {
        for up in [2, 0] {
            let mut state = MatchState::default();
            state.flow.team_playing_up = up;
            init_teams_data(&mut state, &rules());
            let top = &state.teams.top_team_data;
            assert_eq!(
                (top.team_number, top.player_coach_number),
                (TEAM2_NUMBER, 2),
                "{up}"
            );
            assert_eq!(state.teams.bottom_team_data.player_number, 1);
        }
    }

    #[test]
    fn the_play_is_reset_and_in_progress() {
        let mut state = MatchState::default();
        state.referee.booked_player = Pointer::Sentinel;
        state.ball.last_team_played = Pointer::To(TeamSide::Top);
        state.bench.penalty = 1;
        state.flow.stoppage_event_timer = 9;
        state.teams.top_team_data.controlled_player = Pointer::Sentinel;
        init_teams_data(&mut state, &MatchRules::default());
        assert_eq!(state.referee.booked_player, Pointer::Null);
        assert_eq!(state.ball.last_team_played, Pointer::Null);
        assert_eq!(
            (state.bench.penalty, state.flow.stoppage_event_timer),
            (0, 0)
        );
        assert_eq!(state.teams.top_team_data.controlled_player, Pointer::Null);
        let in_progress = PlayState::InProgress.word();
        assert_eq!(
            (
                state.flow.game_state,
                state.flow.game_state_pl,
                state.flow.break_camera_mode
            ),
            (in_progress, in_progress, NO_BREAK_CAMERA)
        );
    }
}
