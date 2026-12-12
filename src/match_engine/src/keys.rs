//! The match's keys (upstream src/menu_system.c `GetKey`, src/game_loop.c `MainKeysCheck`,
//! `AssignFakeGoalsToScorers`): a frame's key read from the keyboard's queue, then the key's
//! command: the pause, the statistics, the bench of either team, an instant replay, the
//! highlights after the game, a highlight scene kept, the S's spin, the player's name's corner,
//! the crowd's chants, the match left (a team that walks out of a match against a human loses
//! it, its winner given the goals). The fades are waited for as the match waits for them
//! (`fade`), their palettes the view's; the highlights' playback is the view's.

use thiserror::Error;

use super::fade::{FadeError, fade_out_and_in};
use super::game_state::{allow_statistics, statistics_off};
use super::game_types::{GameState, PlayState};
use super::player_positioning::TacticsTable;
use super::portable::TeamSide;
use super::random::rand2;
use super::rules::MatchRules;
use super::sound::{turn_crowd_chants_off, turn_crowd_chants_on};
use super::state::MatchState;
use openswos_sim::formation_orders;

/// The keyboard's queue's most scancodes (`_keyBuffer`'s 10).
pub const KEY_QUEUE_LEN: usize = 10;

/// The keys of the keyboard's scancodes (upstream `_keycodeLut`): each scancode's key, `?` (0x3F)
/// for none.
pub const KEYCODES: [u8; 128] = [
    0x27, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x30, 0x2D, 0x3D, 0x5C, 0x3F, 0xB0,
    0x51, 0x57, 0x45, 0x52, 0x54, 0x59, 0x55, 0x49, 0x4F, 0x50, 0x5B, 0x5D, 0x3F, 0xB1, 0xB2, 0xB3,
    0x41, 0x53, 0x44, 0x46, 0x47, 0x48, 0x4A, 0x4B, 0x4C, 0x3B, 0x27, 0x3F, 0x3F, 0xB4, 0xB5, 0xB6,
    0x3F, 0x5A, 0x58, 0x43, 0x56, 0x42, 0x4E, 0x4D, 0x2C, 0x2E, 0x2F, 0x3F, 0x3F, 0xB7, 0xB8, 0xB9,
    0x20, 0x7F, 0x3F, 0x0D, 0x0D, 0x1B, 0x7E, 0x3F, 0x3F, 0x3F, 0xAD, 0x3F, 0x10, 0x11, 0x12, 0x13,
    0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0xA8, 0xA9, 0xAF, 0xAA, 0xAB, 0x3F,
    0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F,
    0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F, 0x3F,
];

/// A scancode of no key (`?`).
const NO_KEY: u8 = 0x3F;

/// The keys' commands: an instant replay, the highlights, the S's spin, the name's corner, the
/// chants, the bottom team's bench, the top team's, the statistics, leaving, a scene kept, the
/// pause. Faithful to the original: its no-op for `W` is any other key's.
const REPLAY: u16 = 0x52;

/// See [`REPLAY`].
const HIGHLIGHTS: u16 = 0x48;

/// See [`REPLAY`].
const SPIN_S: u16 = 0x88;

/// See [`REPLAY`].
const NAME_CORNER: u16 = 0x87;

/// See [`REPLAY`].
const CHANTS: u16 = 0x89;

/// See [`REPLAY`].
const BOTTOM_BENCH: u16 = 0x10;

/// See [`REPLAY`].
const TOP_BENCH: u16 = 0x11;

/// See [`REPLAY`].
const STATISTICS: u16 = 0x53;

/// See [`REPLAY`].
const ESCAPE: u16 = 0x1B;

/// See [`REPLAY`].
const SCENE: u16 = 0x20;

/// See [`REPLAY`].
const PAUSE: u16 = 0x50;

/// The name's corners (`_currentPlayerIndicatorPosition`'s 0 to 4).
const CORNERS: u16 = 5;

/// The frames before another scene may be kept (`_spaceReplayTimer`'s 100).
const SCENE_FRAMES: u16 = 0x64;

/// The goals a team that walks out gives its opponent above its own score (at least 5).
const WALK_OUT_GOALS: u16 = 5;

/// A highlights' scene number of none chosen (`_hilSceneNumber`'s -1).
const NO_SCENE: u16 = 0xFFFF;

/// A walk-out's goal's draw over which it is an own goal (`248`).
const OWN_GOAL_DRAW: u16 = 248;

/// A draw's bits a scorer's weights take (`0x7F`).
const SCORER_DRAW_BITS: u16 = 0x7F;

/// Each place's weight to score a walk-out's goal, the last first (upstream
/// `_kAbortLossScorerWeightTable`'s 11): the strikers most.
const SCORER_WEIGHTS: [u16; 11] = [35, 25, 20, 15, 11, 7, 5, 4, 3, 2, 124];

/// The places a walk-out's scorer is drawn from: the last's place, the second chance's two.
const LAST_PLACE: usize = 10;

/// See [`LAST_PLACE`].
const SECOND_CHANCE_PLACES: (usize, usize) = (1, 0);

/// The keyboard's queue of scancodes not yet read (`_keyBuffer`, `_keyCount`): kept from frame to
/// frame with the match, outside its state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyQueue(Vec<u8>);

impl KeyQueue {
    /// A queue of `scancodes`, none when one is past the keyboard's or they are more than the
    /// queue holds.
    #[must_use]
    pub fn of_scancodes(scancodes: &[u8]) -> Option<Self> {
        (scancodes.len() <= KEY_QUEUE_LEN
            && scancodes
                .iter()
                .all(|&code| usize::from(code) < KEYCODES.len()))
        .then(|| Self(scancodes.to_vec()))
    }

    /// The scancodes not yet read, the first first.
    #[must_use]
    pub fn scancodes(&self) -> &[u8] {
        &self.0
    }

    /// `key`'s first scancode queued (upstream `MatchStep_ApplyInput`'s key press): none when no
    /// scancode is the key's or the queue is full; whether it was.
    pub fn press(&mut self, key: u8) -> bool {
        let Some(scancode) = KEYCODES.iter().position(|&code| code == key) else {
            return false;
        };
        if self.0.len() >= KEY_QUEUE_LEN {
            return false;
        }
        self.0.push(u8::try_from(scancode).expect("128 scancodes"));
        true
    }
}

/// What a key asks of the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyRequest {
    /// Nothing.
    None,
    /// The highlights played (upstream `SaveHighlightsPointers`' highlights' loop).
    Highlights,
    /// The screen faded out and in (`FadeOutAndIn`): its palettes' animation (the match has
    /// waited for it).
    Fade,
}

/// Why a key's command cannot be run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum KeysError {
    /// The side's tactics are past the session's formations (upstream reads past them).
    #[error("tactics {0} are past the session's formations")]
    PastFormations(u16),
    /// A formation's place is past the team's players (upstream reads past them).
    #[error("formation place {0} is past the team's players")]
    PastPlayers(u8),
    /// The fade cannot be waited for.
    #[error("the fade: {0}")]
    Fade(FadeError),
}

/// The frame's key (upstream `GetKey`): the queue's count first (`_currentKey`'s), then its
/// first scancode's key, a scancode of no key passed over, none for none.
pub fn get_key(state: &mut MatchState, queue: &mut KeyQueue) -> u16 {
    state.bench.current_key = u16::try_from(queue.0.len()).expect("ten keys");
    if queue.0.is_empty() {
        return 0;
    }
    let mut key = 0;
    while !queue.0.is_empty() {
        let scancode = queue.0.remove(0);
        let code = KEYCODES[usize::from(scancode)];
        if code != NO_KEY {
            key = u16::from(code);
            break;
        }
    }
    state.bench.current_key = key;
    key
}

/// The key's command (upstream `MainKeysCheck`): while paused only the pause; while the user's
/// statistics show only their key; while highlights play only the pause; else each key's.
///
/// # Errors
///
/// [`KeysError`] when a walk-out's goals' scorers' formation is past the session's or its
/// players.
pub fn main_keys_check(
    state: &mut MatchState,
    (rules, tactics): (&MatchRules, &TacticsTable),
    key: u16,
) -> Result<KeyRequest, KeysError> {
    if key == 0 {
        return Ok(KeyRequest::None);
    }
    if state.replay.paused != 0 {
        toggle_pause(state, key);
        return Ok(KeyRequest::None);
    }
    if state.bench.showing_user_stats != 0 {
        if key == STATISTICS {
            statistics_off(state);
        }
        return Ok(KeyRequest::None);
    }
    if state.replay.play_highlight_flag != 0 {
        toggle_pause(state, key);
        return Ok(KeyRequest::None);
    }
    // Faithful to the original: the highlights' playback's flag (`_normalReplayRunning`) is
    // the view's, never on in a match.
    let game_state = GameState::of_word(state.flow.game_state);
    match key {
        REPLAY => {
            if state.flow.fade_state == 0
                || state.bench.in_substitutes_menu != 0
                || matches!(
                    game_state,
                    Some(GameState::ResultAfterTheGame | GameState::ResultOnHalftime)
                )
            {
                return Ok(KeyRequest::None);
            }
            state.replay.instant_replay_flag = 1;
            if state.replay.replay_state == 0 {
                state.replay.user_requested_replay = 1;
            }
        }
        HIGHLIGHTS => {
            if state.replay.replay_state != 0
                || game_state != Some(GameState::ResultAfterTheGame)
                || state.highlights.num_scenes_in_hil_file == 0
            {
                return Ok(KeyRequest::None);
            }
            // Faithful to the original: a scene chosen alone (`_gHilOnlyScene`) is a test's.
            state.highlights.hil_scene_number = NO_SCENE;
            return Ok(KeyRequest::Highlights);
        }
        SPIN_S => state.adverts.spin_big_s ^= 1,
        NAME_CORNER => {
            let result = &mut state.result;
            result.current_player_indicator_position =
                result.current_player_indicator_position.wrapping_add(1);
            if result.current_player_indicator_position == CORNERS {
                result.current_player_indicator_position = 0;
            }
        }
        CHANTS => {
            fade_out_and_in(state).map_err(KeysError::Fade)?;
            if state.crowd.crowd_chants_on != 0 {
                turn_crowd_chants_off(state);
            } else {
                turn_crowd_chants_on(state);
            }
            return Ok(KeyRequest::Fade);
        }
        BOTTOM_BENCH | TOP_BENCH => {
            let team = if key == TOP_BENCH {
                &state.teams.top_team_data
            } else {
                &state.teams.bottom_team_data
            };
            if state.replay.replay_state != 0
                || (team.player_number == 0 && team.player_coach_number == 0)
            {
                return Ok(KeyRequest::None);
            }
            if key == TOP_BENCH {
                state.bench.bench1_called = 1;
            } else {
                state.bench.bench2_called = 1;
            }
        }
        STATISTICS => {
            let starting_to_over = (word(GameState::StartingGame)..=word(GameState::GameEnded))
                .contains(&state.flow.game_state);
            if state.flow.game_state_pl != PlayState::InProgress.word()
                && state.bench.in_substitutes_menu == 0
                && state.replay.replay_state == 0
                && !starting_to_over
            {
                allow_statistics(state);
            }
        }
        ESCAPE => escape(state, (rules, tactics))?,
        SCENE => {
            if state.replay.space_replay_timer == 0 {
                state.replay.fade_and_save_highlight_scene = 1;
                state.replay.space_replay_timer = SCENE_FRAMES;
            }
        }
        _ => toggle_pause(state, key),
    }
    Ok(KeyRequest::None)
}

/// A game state's word.
fn word(state: GameState) -> u16 {
    u16::from(u8::from(state))
}

/// The pause toggled by its key (upstream `key_p_toggle_pause`), not in the bench's menu: the
/// overlay on while paused, as it was after.
fn toggle_pause(state: &mut MatchState, key: u16) {
    if key != PAUSE || state.bench.in_substitutes_menu != 0 {
        return;
    }
    state.replay.paused ^= 1;
    if state.replay.paused != 0 {
        state.result.overlay_flag_backup = state.unregistered.overlay_active;
        state.unregistered.overlay_active = 1;
    } else {
        state.unregistered.overlay_active = state.result.overlay_flag_backup;
    }
}

/// The match left (upstream `MainKeysCheck`'s escape): a highlights' playback stopped; else
/// the game over, and unless after it, a team of no human against one that has a human loses
/// (its opponent's goals at least 5 above its score, scored), a match of two humans or none
/// cancelled.
fn escape(
    state: &mut MatchState,
    (rules, tactics): (&MatchRules, &TacticsTable),
) -> Result<(), KeysError> {
    if state.replay.replay_state != 0 {
        return Ok(());
    }
    // Faithful to the original: out of the game it stops the highlights' playback, whose flag is
    // never on here (its key is the pause's).
    if state.clock.play_game == 0 {
        return Ok(());
    }
    state.clock.play_game = 0;
    state.unregistered.overlay_active = 0;
    if state.flow.game_state_pl != PlayState::InProgress.word()
        && matches!(
            GameState::of_word(state.flow.game_state),
            Some(GameState::PlayersGoingToShower | GameState::ResultAfterTheGame)
        )
    {
        return Ok(());
    }
    let (mut first, mut second) = (&state.teams.top_team_data, &state.teams.bottom_team_data);
    if first.team_number != 1 {
        std::mem::swap(&mut first, &mut second);
    }
    let human = |player: i16, coach: i16| player != 0 || coach != 0;
    let (first_human, second_human) = (
        human(first.player_number, first.player_coach_number),
        human(second.player_number, second.player_coach_number),
    );
    // A human's walk-out loses against the computer: the goals to the second game team when the
    // first has a human (its player or its coach alone), to the first when the second has.
    let winner = match (first_human, second_human) {
        (true, false) => Some(TeamSide::Bottom),
        (false, true) => Some(TeamSide::Top),
        (true, true) | (false, false) => None,
    };
    let played = state.clock.game_time != [0; super::state::GAME_TIME_LEN];
    match winner {
        Some(team) if played => {
            let result = &mut state.result;
            let flow = &mut state.flow;
            let (own, other, stats) = match team {
                TeamSide::Top => (
                    &mut result.team1_total_goals,
                    result.team2_total_goals,
                    &mut flow.stats_team1_goals,
                ),
                TeamSide::Bottom => (
                    &mut result.team2_total_goals,
                    result.team1_total_goals,
                    &mut flow.stats_team2_goals,
                ),
            };
            *stats = stats.wrapping_add(WALK_OUT_GOALS);
            *own = own.wrapping_add(WALK_OUT_GOALS);
            while other >= *own {
                *stats = stats.wrapping_add(1);
                *own = own.wrapping_add(1);
            }
            let goals = own.wrapping_sub(other).cast_signed();
            assign_fake_goals_to_scorers(state, (rules, tactics), team, goals)?;
            let flow = &mut state.flow;
            flow.stats_team1_goals_copy = flow.stats_team1_goals;
            flow.stats_team2_goals_copy = flow.stats_team2_goals;
        }
        Some(_) | None => state.replay.game_canceled = 1,
    }
    state.flow.extra_time_state = 0;
    state.flow.penalties_state = 0;
    Ok(())
}

/// A walk-out's goals scored (upstream `AssignFakeGoalsToScorers`): each goal a draw's own goal,
/// else the place a second draw picks by the places' weights, the last first, by the side's
/// formation's order.
fn assign_fake_goals_to_scorers(
    state: &mut MatchState,
    (rules, tactics): (&MatchRules, &TacticsTable),
    team: TeamSide,
    goals: i16,
) -> Result<(), KeysError> {
    let chosen = match team {
        TeamSide::Top => state.teams.pl1_tactics,
        TeamSide::Bottom => state.teams.pl2_tactics,
    };
    let orders = formation_orders(&tactics.0);
    let order = *orders
        .get(usize::from(chosen))
        .ok_or(KeysError::PastFormations(chosen))?;
    for _ in 0..goals.max(0) {
        let draw = rand2(state, rules);
        let record = match team {
            TeamSide::Top => &mut state.teams.top_team_in_game,
            TeamSide::Bottom => &mut state.teams.bottom_team_in_game,
        };
        if draw & 0xFF >= OWN_GOAL_DRAW {
            record.num_own_goals = record.num_own_goals.wrapping_add(1);
            continue;
        }
        let mut left = draw & SCORER_DRAW_BITS;
        let mut place = None;
        for (offset, &weight) in SCORER_WEIGHTS.iter().enumerate() {
            if left < weight {
                place = Some(LAST_PLACE - offset);
                break;
            }
            left -= weight;
        }
        let place = match place {
            Some(place) => place,
            None => {
                let second = rand2(state, rules) & SCORER_DRAW_BITS;
                if second < SCORER_WEIGHTS[LAST_PLACE] {
                    SECOND_CHANCE_PLACES.0
                } else {
                    SECOND_CHANCE_PLACES.1
                }
            }
        };
        let index = order[place];
        let record = match team {
            TeamSide::Top => &mut state.teams.top_team_in_game,
            TeamSide::Bottom => &mut state.teams.bottom_team_in_game,
        };
        let player = record
            .players
            .get_mut(usize::from(index))
            .ok_or(KeysError::PastPlayers(index))?;
        player.goals_scored = player.goals_scored.wrapping_add(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_common::ByteReader;
    use openswos_tac_resource::{TACTICS_RECORD_LEN, TeamTactics};

    /// The session's tactics, blank.
    fn tactics() -> TacticsTable {
        let blank = [0; TACTICS_RECORD_LEN];
        TacticsTable(std::array::from_fn(|_| {
            TeamTactics::read(&mut ByteReader::new(&blank)).expect("a tactics record")
        }))
    }

    fn key(state: &mut MatchState, key: u16) -> KeyRequest {
        main_keys_check(state, (&MatchRules::default(), &tactics()), key).expect("run")
    }

    #[test]
    fn a_scancode_of_no_key_is_passed_over() {
        let mut state = MatchState::default();
        let mut queue = KeyQueue::of_scancodes(&[14, 25]).expect("two scancodes");
        assert_eq!(get_key(&mut state, &mut queue), u16::from(b'P'));
        assert_eq!(get_key(&mut state, &mut queue), 0);
        assert_eq!(state.bench.current_key, 0);
        let mut queue = KeyQueue::of_scancodes(&[14]).expect("a scancode");
        assert_eq!(get_key(&mut state, &mut queue), 0);
        assert!(KeyQueue::of_scancodes(&[128]).is_none());
        assert!(KeyQueue::of_scancodes(&[0; KEY_QUEUE_LEN + 1]).is_none());
    }

    #[test]
    fn the_pause_hides_nothing_of_the_overlay() {
        let mut state = MatchState::default();
        state.unregistered.overlay_active = 0;
        key(&mut state, PAUSE);
        assert_eq!(
            (state.replay.paused, state.unregistered.overlay_active),
            (1, 1)
        );
        key(&mut state, STATISTICS);
        assert_eq!(state.flow.show_stats, 0);
        key(&mut state, PAUSE);
        assert_eq!(
            (state.replay.paused, state.unregistered.overlay_active),
            (0, 0)
        );
    }

    #[test]
    fn the_name_s_corner_cycles() {
        let mut state = MatchState::default();
        // Upstream's five corners: 0 to 4.
        state.result.current_player_indicator_position = 4;
        key(&mut state, NAME_CORNER);
        assert_eq!(state.result.current_player_indicator_position, 0);
        key(&mut state, NAME_CORNER);
        assert_eq!(state.result.current_player_indicator_position, 1);
    }

    #[test]
    fn a_bench_key_calls_a_human_s_bench() {
        let mut state = MatchState::default();
        key(&mut state, TOP_BENCH);
        assert_eq!(state.bench.bench1_called, 0);
        state.teams.top_team_data.player_coach_number = 1;
        key(&mut state, TOP_BENCH);
        assert_eq!(state.bench.bench1_called, 1);
        state.teams.bottom_team_data.player_number = 2;
        key(&mut state, BOTTOM_BENCH);
        assert_eq!(state.bench.bench2_called, 1);
    }

    #[test]
    fn a_human_walking_out_against_the_computer_loses() {
        let mut state = MatchState::default();
        state.clock.play_game = 1;
        state.clock.game_time = [0, 0, 0, 1];
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.teams.top_team_data.team_number = 1;
        state.teams.top_team_data.player_number = 1;
        state.result.team1_total_goals = 2;
        let rules = MatchRules {
            fixed_random: Some(0),
            ..MatchRules::default()
        };
        main_keys_check(&mut state, (&rules, &tactics()), ESCAPE).expect("left");
        assert_eq!(state.clock.play_game, 0);
        // Five goals, three above the other's two, the three scored.
        assert_eq!(state.result.team2_total_goals, 5);
        assert_eq!(state.flow.stats_team2_goals_copy, 5);
        let scored: i32 = state
            .teams
            .bottom_team_in_game
            .players
            .iter()
            .map(|player| i32::from(player.goals_scored))
            .sum();
        assert_eq!(scored, 3);
        assert_eq!(state.replay.game_canceled, 0);
    }

    #[test]
    fn two_humans_walking_out_cancel_the_match() {
        let mut state = MatchState::default();
        state.clock.play_game = 1;
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.teams.top_team_data.player_number = 1;
        state.teams.bottom_team_data.player_number = 2;
        state.flow.extra_time_state = 1;
        key(&mut state, ESCAPE);
        assert_eq!(state.replay.game_canceled, 1);
        assert_eq!(state.flow.extra_time_state, 0);
    }

    #[test]
    fn the_chants_key_turns_them_on_and_off() {
        let mut state = MatchState::default();
        assert_eq!(key(&mut state, CHANTS), KeyRequest::Fade);
        assert_eq!(state.crowd.crowd_chants_on, 1);
        key(&mut state, CHANTS);
        assert_eq!(state.crowd.crowd_chants_on, 0);
    }

    #[test]
    fn a_walk_out_s_scorer_by_the_draw() {
        // Upstream's weights: places 10 to 1 for 0 to 126, place 0 for 127; 248 an own goal.
        for (draw, place) in [
            (0, Some(10)),
            (34, Some(10)),
            (35, Some(9)),
            (121, Some(3)),
            (122, Some(2)),
            (124, Some(2)),
            (125, Some(1)),
            (126, Some(1)),
            (127, Some(0)),
            (247, Some(3)),
            (248, None),
        ] {
            let mut state = MatchState::default();
            let rules = MatchRules {
                fixed_random: Some(draw),
                ..MatchRules::default()
            };
            assign_fake_goals_to_scorers(&mut state, (&rules, &tactics()), TeamSide::Top, 1)
                .expect("scored");
            let record = &state.teams.top_team_in_game;
            let scorer = record
                .players
                .iter()
                .position(|player| player.goals_scored == 1);
            assert_eq!(scorer, place, "{draw}");
            assert_eq!(record.num_own_goals, i8::from(place.is_none()), "{draw}");
        }
    }

    #[test]
    fn a_scene_is_kept_once_a_while() {
        let mut state = MatchState::default();
        key(&mut state, SCENE);
        assert_eq!(state.replay.fade_and_save_highlight_scene, 1);
        assert_eq!(state.replay.space_replay_timer, SCENE_FRAMES);
        state.replay.fade_and_save_highlight_scene = 0;
        key(&mut state, SCENE);
        assert_eq!(state.replay.fade_and_save_highlight_scene, 0);
    }
}
