//! The crowd and the match's sounds (upstream src/sfx_crowd.c): what the match keeps of them (the
//! crowd's chants and their random draws, the sound queue's timers, the last sample played, the
//! crowd's reaction window) and the cues it sends the audio, which plays them (the view's, M8):
//! a wave queued on a channel, a preset, a channel's volume, the DOS release's sound events. The
//! audio's own fades are the view's.

use super::game_types::GameState;
use super::random::rand;
use super::rules::MatchRules;
use super::state::MatchState;

/// The audio channel the crowd chants on.
const CROWD_CHANNEL: u16 = 2;

/// The channel the match's sound effects play on.
const EFFECTS_CHANNEL: u16 = 3;

/// No crowd sample chosen yet (`0xFFFF`).
const NO_SAMPLE: u16 = 0xFFFF;

/// The crowd's chant samples (`_crowdSamples`).
const CROWD_SAMPLES: [u16; 4] = [0x37, 0x38, 0x3A, 0x3E];

/// A draw below which the crowd starts a chant, else waits (`Rand() < 128`).
const CHANT_CHANCE: u16 = 128;

/// A draw below which it keeps its sample (`< 0x80`).
const KEEP_SAMPLE_CHANCE: u16 = 0x80;

/// The bits of a draw that pick a sample's place, doubled (`& 6`).
const SAMPLE_PICK: u16 = 6;

/// A chant's fade, in and out, in frames.
const CHANT_FADE: u16 = 128;

/// The frames a chant lasts at least; a draw adds twice its value (`(Rand << 1) + 500`).
const CHANT_LENGTH: u16 = 500;

/// The frames the crowd waits at least before a chant; a draw adds four times its value
/// (`(Rand << 2) + 0x1F4`).
const CHANT_WAIT: u16 = 0x1F4;

/// The shift of a chant's fade timer to its volume.
const VOLUME_SHIFT: u32 = 1;

/// The sound queue's timer a penalty sets (`0x8C`).
const PENALTY_QUEUE: u16 = 0x8C;

/// The sound queue's timer a state's whistle sets (`0x96`).
const WHISTLE_QUEUE: u16 = 0x96;

/// The sound queue's timer the end of a half's sample sets (`0xFA`).
const END_OF_HALF_QUEUE: u16 = 0xFA;

/// The crowd's reaction count a bounce or a miss sets (`0x0A`).
const REACTION_COUNT: u16 = 0x0A;

/// The crowd's reaction window after a near miss (`0x39`).
const NEAR_MISS_WINDOW: u16 = 0x39;

/// The crowd's reaction window after a save (`0x32`).
const SAVE_WINDOW: u16 = 0x32;

/// The tick's bit that picks a kick's sample (`btst #1`).
const KICK_SAMPLE_BIT: u16 = 0x02;

/// The audio's flag's bit that gates the ball's samples (`_audioDbgFlagA & 0x80`).
const AUDIO_GATE: u8 = 0x80;

/// A wave: the referee's foul whistle (`SFX_WHISTLE_FOUL_1`).
const WHISTLE_FOUL: u16 = 0x04;

/// The crowd's "aaah" at a save (`SFX_CROWD_KEEPERSAVES`).
const CROWD_KEEPER_SAVES: u16 = 0x0F;

/// The ball's bounce (`SFX_BALL_BOUNCE_1`).
const BALL_BOUNCE: u16 = 0x10;

/// The crowd's "oooh" at a near miss (`SFX_CROWD_NEARMISS`).
const CROWD_NEAR_MISS: u16 = 0x12;

/// The half time and full time whistle, which the crowd never blocks
/// (`SFX_WHISTLE_ENDGAME`).
const WHISTLE_END_GAME: u16 = 0x16;

/// A keeper's save (`SFX_BALL_KEEPER_SAFE_2`).
const BALL_KEEPER_SAFE: u16 = 0x25;

/// A standing header (`SFX_BALL_HEADER_STANDING`).
const BALL_HEADER_STANDING: u16 = 0x26;

/// A pass or a sliding tackle's thump (`SFX_BALL_PASSED_OR_TACKLED`).
const BALL_PASSED_OR_TACKLED: u16 = 0x27;

/// A low shot or a flying header (`SFX_BALL_SHOT_HEADER_LOW`).
const BALL_SHOT_HEADER_LOW: u16 = 0x28;

/// A bounce's third variant (`SFX_BALL_BOUNCE_3`).
const BALL_BOUNCE_3: u16 = 0x2C;

/// The kick-off whistle (`SFX_WHISTLE_KICKOFF`).
const WHISTLE_KICK_OFF: u16 = 0x31;

/// A preset: the first one played outside training (`SFX_PRESET_NOT_TRAINING_1`).
const PRESET_1: u16 = 1;

/// The second (`SFX_PRESET_NOT_TRAINING_2`).
const PRESET_2: u16 = 3;

/// The fourth (`SFX_PRESET_NOT_TRAINING_4`).
const PRESET_4: u16 = 4;

/// A penalty's (`SFX_PRESET_PENALTY`).
const PRESET_PENALTY: u16 = 6;

/// The seventh (`SFX_PRESET_NOT_TRAINING_7`).
const PRESET_7: u16 = 7;

/// The DOS release's sound events the match sends (upstream include/dos_sound.h
/// `DOS_EV_*`), which its audio turns into its own samples and comments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DosEvent {
    /// `DOS_EV_MATCH_START`: the argument the top team's shirt's colour, a training game's bit.
    MatchStart = 1,
    /// `DOS_EV_TICK`: once a frame.
    Tick = 3,
    /// `DOS_EV_KICK`.
    Kick = 10,
    /// `DOS_EV_BOUNCE`.
    Bounce = 11,
    /// `DOS_EV_WHISTLE`.
    Whistle = 12,
    /// `DOS_EV_FOUL_WHISTLE`.
    FoulWhistle = 13,
    /// `DOS_EV_END_WHISTLE`.
    EndWhistle = 14,
    /// `DOS_EV_GOAL_CROWD`.
    GoalCrowd = 15,
    /// `DOS_EV_MISS_CROWD`.
    MissCrowd = 16,
    /// `DOS_EV_GOAL`: the argument a shoot-out's.
    Goal = 20,
    /// `DOS_EV_OWN_GOAL`.
    OwnGoal = 21,
    /// `DOS_EV_NEAR_MISS`.
    NearMiss = 22,
    /// `DOS_EV_KEEPER_SAVED`.
    KeeperSaved = 23,
    /// `DOS_EV_KEEPER_CLAIMED`.
    KeeperClaimed = 24,
    /// `DOS_EV_WOODWORK`: the argument whether a post's side, not the crossbar.
    Woodwork = 25,
    /// `DOS_EV_PENALTY`.
    Penalty = 26,
    /// `DOS_EV_FOUL`.
    Foul = 27,
    /// `DOS_EV_DANGEROUS_PLAY`.
    DangerousPlay = 28,
    /// `DOS_EV_GOOD_TACKLE`.
    GoodTackle = 29,
    /// `DOS_EV_PASS`.
    Pass = 30,
    /// `DOS_EV_CORNER`.
    Corner = 31,
    /// `DOS_EV_THROW_IN`.
    ThrowIn = 32,
    /// `DOS_EV_YELLOW_CARD`.
    YellowCard = 33,
    /// `DOS_EV_RED_CARD`.
    RedCard = 34,
    /// `DOS_EV_SUBSTITUTION`.
    Substitution = 35,
    /// `DOS_EV_TACTICS`.
    Tactics = 36,
    /// `DOS_EV_SCORE`: the argument the score.
    Score = 37,
    /// `DOS_EV_GAME_OVER`: the argument the score.
    GameOver = 38,
    /// `DOS_EV_HEADER`.
    Header = 39,
    /// `DOS_EV_INJURY`.
    Injury = 40,
}

/// A cue the match sends the audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cue {
    /// A wave queued on a channel (`AudioChannelQueueNextWaveIfEnabled`).
    Wave {
        /// The channel.
        channel: u16,
        /// The wave.
        wave: u16,
    },
    /// A preset applied to the channels (`PlaySample`, `AudioApplyPresetToChannels`).
    Preset(u16),
    /// A channel's volume (`AudioSetChannelVolume`).
    Volume {
        /// The channel.
        channel: u16,
        /// The volume.
        volume: u16,
    },
    /// The DOS release's sound event and its argument (`DOS_SOUND`): a flag, or a score (team
    /// 1's goals in its high byte, team 2's in its low).
    Dos(DosEvent, u16),
}

/// The cues a match sends the audio, oldest first, until the audio takes them. Not the match's
/// state: two lists always compare equal.
#[derive(Debug, Clone, Default)]
pub struct Cues(Vec<Cue>);

impl Cues {
    /// `cue` sent.
    pub fn push(&mut self, cue: Cue) {
        self.0.push(cue);
    }

    /// The cues sent since the last take, the list emptied.
    pub fn take(&mut self) -> Vec<Cue> {
        std::mem::take(&mut self.0)
    }

    /// The cues sent since the last take.
    #[must_use]
    pub fn sent(&self) -> &[Cue] {
        &self.0
    }
}

impl PartialEq for Cues {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Cues {}

impl std::hash::Hash for Cues {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}

/// Whether a penalty shoot-out is under way, for the DOS release's events
/// (`_penaltiesState == -1`).
fn shoot_out(state: &MatchState) -> bool {
    state.flow.penalties_state == u16::MAX
}

/// The crowd and the sound queue reset for a match (upstream `CrowdResetMatchState`).
pub fn crowd_reset_match_state(state: &mut MatchState) {
    let crowd = &mut state.crowd;
    state.animation.patterns_goal_counter = 0;
    state.animation.show_fans_counter = 0;
    crowd.crowd_chant_volume = 0;
    crowd.crowd_event_flags = 0;
    crowd.sfx_queue_count = 0;
    crowd.sfx_queue_write_idx = 0;
    crowd.goal_counter = 0;
    crowd.current_crowd_sample = NO_SAMPLE;
}

/// The crowd's chants on, from silence (upstream `TurnCrowdChantsOn`).
pub fn turn_crowd_chants_on(state: &mut MatchState) {
    let crowd = &mut state.crowd;
    crowd.fade_in_chant_timer = 0;
    crowd.next_chant_timer = 0;
    crowd.fade_out_chant_timer = 0;
    crowd.crowd_chants_on = 1;
    crowd.crowd_chant_volume = 0;
    state.cues.push(Cue::Volume {
        channel: CROWD_CHANNEL,
        volume: 0,
    });
}

/// The crowd's chants off (upstream `TurnCrowdChantsOff`).
pub fn turn_crowd_chants_off(state: &mut MatchState) {
    state.crowd.crowd_chants_on = 0;
    state.crowd.crowd_chant_volume = 0;
    state.cues.push(Cue::Volume {
        channel: CROWD_CHANNEL,
        volume: 0,
    });
}

/// The crowd's chants a frame (upstream `PlayCrowdChants`), outside training while on: a chant
/// faded in, held, faded out; between chants, a draw starts one (its sample kept or drawn anew,
/// its length drawn) or sets a wait (drawn).
pub fn play_crowd_chants(state: &mut MatchState, rules: &MatchRules) {
    let crowd = &state.crowd;
    if rules.training || crowd.crowd_chants_on == 0 {
        return;
    }
    let (fade_in, next, fade_out) = (
        crowd.fade_in_chant_timer,
        crowd.next_chant_timer,
        crowd.fade_out_chant_timer,
    );
    let volume = if fade_in != 0 {
        let timer = fade_in.wrapping_sub(1);
        state.crowd.fade_in_chant_timer = timer;
        CHANT_FADE.wrapping_sub(timer) >> VOLUME_SHIFT
    } else if next != 0 {
        state.crowd.next_chant_timer = next.wrapping_sub(1);
        return;
    } else if fade_out != 0 {
        let timer = fade_out.wrapping_sub(1);
        state.crowd.fade_out_chant_timer = timer;
        timer >> VOLUME_SHIFT
    } else {
        start_chant(state, rules);
        return;
    };
    state.crowd.crowd_chant_volume = volume;
    state.cues.push(Cue::Volume {
        channel: CROWD_CHANNEL,
        volume,
    });
}

/// A chant started, or a wait set, by a draw.
fn start_chant(state: &mut MatchState, rules: &MatchRules) {
    if rand(state, rules) >= CHANT_CHANCE {
        let wait = rand(state, rules);
        state.crowd.next_chant_timer = (wait << 2).wrapping_add(CHANT_WAIT);
        return;
    }
    state.crowd.crowd_chant_volume = 0;
    state.cues.push(Cue::Volume {
        channel: CROWD_CHANNEL,
        volume: 0,
    });
    let keep =
        state.crowd.current_crowd_sample != NO_SAMPLE && rand(state, rules) < KEEP_SAMPLE_CHANCE;
    if !keep {
        let pick = rand(state, rules) & SAMPLE_PICK;
        state.crowd.current_crowd_sample = CROWD_SAMPLES[usize::from(pick >> 1)];
    }
    let sample = state.crowd.current_crowd_sample;
    state.cues.push(Cue::Wave {
        channel: CROWD_CHANNEL,
        wave: sample,
    });
    state.crowd.fade_in_chant_timer = CHANT_FADE;
    let length = rand(state, rules);
    state.crowd.next_chant_timer = (length << 1).wrapping_add(CHANT_LENGTH);
    state.crowd.fade_out_chant_timer = CHANT_FADE;
}

/// A timer counted down while it runs: whether it reached 0.
fn count_down(timer: &mut u16) -> bool {
    if *timer == 0 {
        return false;
    }
    *timer -= 1;
    *timer == 0
}

/// The sound queue's timers a frame (upstream `PlayEnqueuedSamples`): the end of a half's sample,
/// the goal's, the queue's, the crowd's reaction window, the crowd's reaction; then the chants.
pub fn play_enqueued_samples(state: &mut MatchState, rules: &MatchRules) {
    let arg = shoot_out(state);
    state.cues.push(Cue::Dos(DosEvent::Tick, u16::from(arg)));
    if count_down(&mut state.flow.end_of_half_write_only) {
        play_penalty_sample(state, rules);
        state.crowd.sfx_queue_write_idx = END_OF_HALF_QUEUE;
    }
    if count_down(&mut state.crowd.goal_counter) {
        play_sample4_if_not_training(state, rules);
    }
    if count_down(&mut state.crowd.sfx_queue_write_idx) {
        play_sample7_if_not_training(state, rules);
    }
    let flags = &mut state.crowd.crowd_event_flags;
    *flags = flags.saturating_sub(1);
    if count_down(&mut state.crowd.sfx_queue_count) {
        play_corner_kick_sample(state, rules);
    }
    play_crowd_chants(state, rules);
}

/// A preset played outside training.
fn preset_if_not_training(state: &mut MatchState, rules: &MatchRules, preset: u16) {
    if !rules.training {
        state.cues.push(Cue::Preset(preset));
    }
}

/// The penalty's sample, outside training (upstream `PlayPenaltySample`).
pub fn play_penalty_sample(state: &mut MatchState, rules: &MatchRules) {
    preset_if_not_training(state, rules, PRESET_PENALTY);
}

/// The seventh preset, outside training (upstream `PlaySample7IfNotTraining`).
pub fn play_sample7_if_not_training(state: &mut MatchState, rules: &MatchRules) {
    preset_if_not_training(state, rules, PRESET_7);
}

/// The first preset, outside training (upstream `PlaySample1IfNotTraining`).
pub fn play_sample1_if_not_training(state: &mut MatchState, rules: &MatchRules) {
    preset_if_not_training(state, rules, PRESET_1);
}

/// The first preset (upstream `PlaySample1`).
pub fn play_sample1(state: &mut MatchState) {
    state.cues.push(Cue::Preset(PRESET_1));
}

/// The second preset, outside training (upstream `PlaySample2IfNotTraining`; the pending sample
/// it writes nothing reads).
pub fn play_sample2_if_not_training(state: &mut MatchState, rules: &MatchRules) {
    preset_if_not_training(state, rules, PRESET_2);
}

/// The fourth preset, outside training (upstream `PlaySample4IfNotTraining`; the pending sample
/// it writes nothing reads).
pub fn play_sample4_if_not_training(state: &mut MatchState, rules: &MatchRules) {
    preset_if_not_training(state, rules, PRESET_4);
}

/// A bounce's third variant, outside training, the crowd's reaction counted (upstream
/// `PlaySample3IfNotTraining`).
pub fn play_sample3_if_not_training(state: &mut MatchState, rules: &MatchRules) {
    if rules.training {
        return;
    }
    state.crowd.sfx_queue_count = REACTION_COUNT;
    gate_kick_sample_and_crowd(state, BALL_BOUNCE_3);
}

/// The ball's bounce (upstream `PlaySfxSample16`).
pub fn play_sfx_sample16(state: &mut MatchState) {
    state.cues.push(Cue::Dos(DosEvent::Bounce, 0));
    gate_kick_sample_and_crowd(state, BALL_BOUNCE);
}

/// A pass's or a sliding tackle's thump (upstream `PlayGoodPassSample`).
pub fn play_good_pass_sample(state: &mut MatchState) {
    gate_kick_sample_and_crowd(state, BALL_PASSED_OR_TACKLED);
}

/// A kick's sample, a save's or a low shot's by the tick (upstream `PlayKickSample`).
pub fn play_kick_sample(state: &mut MatchState) {
    state.cues.push(Cue::Dos(DosEvent::Kick, 0));
    let wave = if state.clock.current_game_tick & KICK_SAMPLE_BIT != 0 {
        BALL_SHOT_HEADER_LOW
    } else {
        BALL_KEEPER_SAFE
    };
    gate_kick_sample_and_crowd(state, wave);
}

/// A ball's sample, unless the audio's gate is armed and the last sample was no crowd reaction
/// (upstream `GateKickSampleAndCrowd`).
fn gate_kick_sample_and_crowd(state: &mut MatchState, wave: u16) {
    let last = state.crowd.last_kick_sample_tick;
    if state.unregistered.audio_flag & AUDIO_GATE != 0
        && last != CROWD_KEEPER_SAVES
        && last != CROWD_NEAR_MISS
    {
        return;
    }
    handle_kick_sample_and_crowd(state, wave);
}

/// The kick-off whistle (upstream `PlayRefereeWhistleSample`).
pub fn play_referee_whistle_sample(state: &mut MatchState) {
    state.cues.push(Cue::Dos(DosEvent::Whistle, 0));
    handle_kick_sample_and_crowd(state, WHISTLE_KICK_OFF);
}

/// The foul whistle (upstream `PlayFoulWhistleSample`).
pub fn play_foul_whistle_sample(state: &mut MatchState) {
    state.cues.push(Cue::Dos(DosEvent::FoulWhistle, 0));
    handle_kick_sample_and_crowd(state, WHISTLE_FOUL);
}

/// The half time and full time whistle (upstream `PlayEndGameWhistleSample`).
pub fn play_end_game_whistle_sample(state: &mut MatchState) {
    state.cues.push(Cue::Dos(DosEvent::EndWhistle, 0));
    handle_kick_sample_and_crowd(state, WHISTLE_END_GAME);
}

/// A standing header's thump, outside training, the crowd's reaction counted (upstream
/// `PlayMissGoalSample`).
pub fn play_miss_goal_sample(state: &mut MatchState, rules: &MatchRules) {
    let arg = shoot_out(state);
    state
        .cues
        .push(Cue::Dos(DosEvent::KeeperSaved, u16::from(arg)));
    state.cues.push(Cue::Dos(DosEvent::MissCrowd, 0));
    if rules.training {
        return;
    }
    state.crowd.sfx_queue_count = REACTION_COUNT;
    handle_kick_sample_and_crowd(state, BALL_HEADER_STANDING);
}

/// A penalty's sample, outside training, the sound queue's timer set (upstream `PlayPenalty`).
pub fn play_penalty(state: &mut MatchState, rules: &MatchRules) {
    state.cues.push(Cue::Dos(DosEvent::Penalty, 0));
    if rules.training {
        return;
    }
    play_penalty_sample(state, rules);
    state.crowd.sfx_queue_write_idx = PENALTY_QUEUE;
}

/// A state's whistle, outside training: the penalty's sample unless a penalty's is queued, the
/// sound queue's timer set (upstream `PlayGameStateWhistleSample`).
pub fn play_game_state_whistle_sample(state: &mut MatchState, rules: &MatchRules) {
    if rules.training {
        return;
    }
    let penalty = GameState::of_word(state.flow.game_state) == Some(GameState::Penalty);
    if !(penalty && state.crowd.sfx_queue_write_idx != 0) {
        play_penalty_sample(state, rules);
    }
    state.crowd.sfx_queue_write_idx = WHISTLE_QUEUE;
}

/// The second preset at a goal's replay, outside training (upstream
/// `PlayGoalReplayBottomSample`).
pub fn play_goal_replay_bottom_sample(state: &mut MatchState, rules: &MatchRules) {
    play_sample2_if_not_training(state, rules);
}

/// The crowd's near miss, outside training, its reaction window opened when it plays (upstream
/// `PlayGoalKickOffSample`).
pub fn play_goal_kick_off_sample(state: &mut MatchState, rules: &MatchRules) {
    let arg = shoot_out(state);
    state
        .cues
        .push(Cue::Dos(DosEvent::NearMiss, u16::from(arg)));
    state.cues.push(Cue::Dos(DosEvent::MissCrowd, 0));
    if !rules.training && handle_kick_sample_and_crowd(state, CROWD_NEAR_MISS) {
        state.crowd.crowd_event_flags = NEAR_MISS_WINDOW;
    }
}

/// The crowd's save, outside training, its reaction window opened when it plays (upstream
/// `PlayCornerKickSample`).
pub fn play_corner_kick_sample(state: &mut MatchState, rules: &MatchRules) {
    if !rules.training && handle_kick_sample_and_crowd(state, CROWD_KEEPER_SAVES) {
        state.crowd.crowd_event_flags = SAVE_WINDOW;
    }
}

/// A sample on the effects' channel unless the crowd's reaction window is open (the end whistle
/// always), kept as the last played (upstream `HandleKickSampleAndCrowd`, which answers 0 when
/// it plays): whether it played.
pub fn handle_kick_sample_and_crowd(state: &mut MatchState, wave: u16) -> bool {
    if wave != WHISTLE_END_GAME && state.crowd.crowd_event_flags != 0 {
        return false;
    }
    state.crowd.last_kick_sample_tick = wave;
    state.cues.push(Cue::Wave {
        channel: EFFECTS_CHANNEL,
        wave,
    });
    true
}

/// The DOS release's sound event `event` with its argument (upstream `DOS_SOUND`), for a caller
/// outside this unit.
pub(crate) fn dos_event(state: &mut MatchState, event: DosEvent, arg: bool) {
    state.cues.push(Cue::Dos(event, u16::from(arg)));
}

/// The DOS release's sound event `event` with the score as its argument: team 1's goals in its
/// high byte, team 2's in its low (upstream `DOS_SOUND(event, team1 << 8 | team2)`).
pub(crate) fn dos_score_event(state: &mut MatchState, event: DosEvent) {
    let [_, team1] = state.flow.stats_team1_goals.to_be_bytes();
    let [_, team2] = state.flow.stats_team2_goals.to_be_bytes();
    state
        .cues
        .push(Cue::Dos(event, u16::from_be_bytes([team1, team2])));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_plays_unless_the_crowd_reacts() {
        let mut state = MatchState::default();
        assert!(handle_kick_sample_and_crowd(&mut state, BALL_BOUNCE));
        assert_eq!(state.crowd.last_kick_sample_tick, BALL_BOUNCE);
        assert_eq!(
            state.cues.take(),
            [Cue::Wave {
                channel: EFFECTS_CHANNEL,
                wave: BALL_BOUNCE
            }]
        );
        state.crowd.crowd_event_flags = 1;
        assert!(!handle_kick_sample_and_crowd(&mut state, BALL_KEEPER_SAFE));
        assert!(
            handle_kick_sample_and_crowd(&mut state, WHISTLE_END_GAME),
            "the end whistle always"
        );
    }

    #[test]
    fn the_audio_s_gate_lets_a_ball_s_sample_through_after_a_crowd_reaction() {
        let mut state = MatchState::default();
        state.unregistered.audio_flag = AUDIO_GATE;
        play_good_pass_sample(&mut state);
        assert!(state.cues.sent().is_empty(), "gated");
        state.crowd.last_kick_sample_tick = CROWD_NEAR_MISS;
        play_good_pass_sample(&mut state);
        assert_eq!(state.crowd.last_kick_sample_tick, BALL_PASSED_OR_TACKLED);
    }

    #[test]
    fn a_save_opens_the_crowd_s_reaction_window_outside_training() {
        let mut state = MatchState::default();
        let training = MatchRules {
            training: true,
            ..MatchRules::default()
        };
        play_corner_kick_sample(&mut state, &training);
        assert_eq!(state.crowd.crowd_event_flags, 0);
        play_corner_kick_sample(&mut state, &MatchRules::default());
        assert_eq!(state.crowd.crowd_event_flags, SAVE_WINDOW);
    }

    #[test]
    fn the_sound_queue_s_timers_run_out_into_their_samples() {
        let mut state = MatchState::default();
        state.crowd.sfx_queue_write_idx = 1;
        state.crowd.goal_counter = 2;
        state.crowd.crowd_event_flags = 3;
        play_enqueued_samples(&mut state, &MatchRules::default());
        assert_eq!(
            (
                state.crowd.sfx_queue_write_idx,
                state.crowd.goal_counter,
                state.crowd.crowd_event_flags
            ),
            (0, 1, 2)
        );
        assert_eq!(
            state.cues.take(),
            [Cue::Dos(DosEvent::Tick, 0), Cue::Preset(PRESET_7)]
        );
    }

    #[test]
    fn a_chant_fades_in_then_waits_then_fades_out() {
        let mut state = MatchState::default();
        let rules = MatchRules::default();
        turn_crowd_chants_on(&mut state);
        state.crowd.fade_in_chant_timer = 2;
        play_crowd_chants(&mut state, &rules);
        assert_eq!(state.crowd.crowd_chant_volume, (CHANT_FADE - 1) >> 1);
        state.crowd.fade_in_chant_timer = 0;
        state.crowd.next_chant_timer = 5;
        play_crowd_chants(&mut state, &rules);
        assert_eq!(state.crowd.next_chant_timer, 4);
        state.crowd.next_chant_timer = 0;
        state.crowd.fade_out_chant_timer = 9;
        play_crowd_chants(&mut state, &rules);
        assert_eq!(state.crowd.crowd_chant_volume, 4);
        state.crowd.fade_out_chant_timer = 0;
        state.crowd.current_crowd_sample = NO_SAMPLE;
        let fixed = MatchRules {
            fixed_random: Some(0),
            ..rules.clone()
        };
        play_crowd_chants(&mut state, &fixed);
        assert_eq!(
            (
                state.crowd.current_crowd_sample,
                state.crowd.next_chant_timer
            ),
            (CROWD_SAMPLES[0], CHANT_LENGTH),
            "a draw of 0: a chant of the first sample"
        );
        turn_crowd_chants_off(&mut state);
        state.crowd.fade_in_chant_timer = 3;
        play_crowd_chants(&mut state, &rules);
        assert_eq!(state.crowd.fade_in_chant_timer, 3, "off");
    }

    #[test]
    fn the_cues_are_not_the_state() {
        let mut state = MatchState::default();
        play_sample1(&mut state);
        assert_eq!(state, MatchState::default());
        assert_eq!(state.cues.sent(), [Cue::Preset(PRESET_1)]);
    }
}
