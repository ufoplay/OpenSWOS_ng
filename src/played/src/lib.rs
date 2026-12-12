//! A competition's fixture played by the match engine instead of simulated (docs/PLAN.md M8 #3a;
//! upstream src/diy_competition.c `PlayDIYLeagueMatchAndCacheResult`,
//! `PlayDIYCupFixtureAndCacheResult`): the game's set-up from the competition under way (its
//! pitch, its benches, its players' goals' column, a cup's extra time, shoot-out and second leg),
//! the match played to its end, its result kept for the competition
//! ([`openswos_sim::Simulation::cache_played`]). The line-ups' menu (`SetupPlayers`) and the game's
//! name and round (`_gameName`, `_gameRound`) are the view's.
// The original game has no floating point: every decision is integer arithmetic, and
// results must be bit-exact on every platform.
#![deny(clippy::float_arithmetic)]

use thiserror::Error;

pub mod friendly;
pub mod highlights;
pub mod line_up;
pub mod long_bench;
pub mod selector;

use openswos_competition::results::Played;
use openswos_competition::running::RunningCompetition;
use openswos_competition::table::Score;
use openswos_match_engine::game_loop::{FrameError, FrameResult, Match};
use openswos_match_engine::input::PlayerInput;
use openswos_match_engine::rules::{MatchRules, PitchSurface, SecondLeg};
use openswos_match_engine::start::PitchChoice;
use openswos_match_engine::state::MatchState;

/// A cup's tie of its second legs under way (`competitionFormat` 1), in the tests.
#[cfg(test)]
const SECOND_LEGS: u16 = 1;

/// The view's phase a season's months start at again (upstream `computeGameSeason`: a phase of
/// the year's second half, 0x60 on, its month counted from 0x60).
const SECOND_HALF: u8 = 0x60;

/// The phases of a month (`computeGameSeason` divides by 8).
const MONTH_PHASES: u8 = 8;

/// A cup's round of a single match (`roundLegs` 0 or 1; any other its legs').
const SINGLE: [i16; 2] = [0, 1];

/// A rule of a round that always holds (`roundExtraTime`, `roundPenalties` 1); above it, one
/// that holds in a replay only.
const ALWAYS: i16 = 1;

/// A cup's tie of its first legs under way (`competitionFormat` 0; any other its second legs').
const FIRST_LEGS: u16 = 0;

/// A league played once each way round (`playEachTeam` 1): its pitch drawn.
const ONCE_EACH: i16 = 1;

/// Why a fixture's game cannot be set up as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlayedError {
    /// A pitch type past the surfaces (upstream reads past its tables).
    #[error("pitch type {0} is past the surfaces")]
    PitchType(i16),
    /// A cup's round past its rounds' rules (upstream reads past them).
    #[error("cup round {0} is past its rules")]
    Round(i16),
    /// A second leg's tie past its aggregates (upstream reads past them).
    #[error("tie {0} is past the aggregates")]
    Tie(u16),
}

/// How a fixture's game is set up (`InitializeInGameTeamsAndStartGame`'s parameters and the
/// game's globals the competition sets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixtureGame {
    /// The pitch's picture drawn (`randomizePitch`: a league's played once each way round's, a
    /// cup's single match's of a round of one leg).
    pub random_picture: bool,
    /// The pitch's surface (`_gamePitchTypeOrSeason`, `_gameSeason`, `_gamePitchType`).
    pub pitch: PitchChoice,
    /// The fewest substitutes and the bench's size (`minSubs`, `maxSubs`: a league's
    /// `leagueMinSubstitutes` and `leagueMaxSubstitutes`, a cup's `minSubstitutes` and
    /// `pointsForAWin`).
    pub substitutes: (u16, u16),
    /// The track of the players' cards (`paramD3`, the competition's `substitutesCount`).
    pub cards_track: i16,
    /// The players' goals' column (`paramD7`, the word of `compSlot` and `slotId`).
    pub column: u16,
    /// Extra time played when the game is level (`_extraTimeState` 1).
    pub extra_time: bool,
    /// A shoot-out when the game is still level (`_penaltiesState` 1).
    pub penalties: bool,
    /// A two-legged tie's second leg (`_secondLeg`, its first leg's goals, `_playing2ndGame`).
    pub second_leg: Option<SecondLeg>,
}

impl FixtureGame {
    /// The match's state and rules set up for this game before its start (the globals the
    /// competition sets and `InitializeInGameTeamsAndStartGame`'s parameters): extra time's and
    /// the shoot-out's states, the second leg, the substitutes a team may make and names, the
    /// cards' track. The pitch and its picture are the start's ([`start_sequence`]'s), the
    /// cards' track the teams' set-up's too ([`TeamSetUp`]), the goals' column the match's
    /// end's ([`MatchEnd`]).
    ///
    /// [`start_sequence`]: openswos_match_engine::start::start_sequence
    /// [`TeamSetUp`]: openswos_match_engine::team_set_up::TeamSetUp
    /// [`MatchEnd`]: openswos_match_engine::end::MatchEnd
    pub fn set_up_match(&self, state: &mut MatchState, rules: &mut MatchRules) {
        let Self {
            random_picture: _,
            pitch: _,
            substitutes: (fewest, bench),
            cards_track,
            column: _,
            extra_time,
            penalties,
            second_leg,
        } = *self;
        state.flow.extra_time_state = u16::from(extra_time);
        state.flow.penalties_state = u16::from(penalties);
        rules.second_leg = second_leg;
        rules.max_subs = fewest;
        rules.bench_size = bench;
        rules.cards_track = cards_track.cast_unsigned();
    }
}

/// The match played to its end (upstream `GameLoop`'s frames, to `GAME_FRAME_MATCH_OVER`): each
/// frame by the players' inputs `inputs` gives for it (the computer's sides play themselves),
/// its cues dropped (the audio's, the view's); an instant replay is played inside its frame,
/// the highlights' playback is the view's. A pause lasts until the inputs' keys end it (upstream
/// waits for them for ever). Answers the frames played.
///
/// # Errors
///
/// [`FrameError`] when a frame cannot be played.
pub fn play_out(
    game: &mut Match,
    inputs: impl FnMut(&Match) -> [PlayerInput; 2],
) -> Result<usize, FrameError> {
    let frames = play_within(game, inputs, usize::MAX)?;
    Ok(frames.expect("a match ends within the frames a count holds"))
}

/// The match played as [`play_out`] plays it, at most `most` frames: the frames played to its
/// end, none when it did not end within them (a restart nobody takes: upstream's loop never
/// ends).
///
/// # Errors
///
/// [`FrameError`] when a frame cannot be played.
pub fn play_within(
    game: &mut Match,
    mut inputs: impl FnMut(&Match) -> [PlayerInput; 2],
    most: usize,
) -> Result<Option<usize>, FrameError> {
    for frames in 1..=most {
        let frame = game.step(inputs(game))?;
        match frame.result {
            FrameResult::MatchOver => return Ok(Some(frames)),
            FrameResult::Done
            | FrameResult::Held
            | FrameResult::Paused
            | FrameResult::Highlights
            | FrameResult::InstantReplay => {}
        }
    }
    Ok(None)
}

/// The result a played match leaves its competition (upstream's caches after
/// `InitializeInGameTeamsAndStartGame`), none when the game was canceled (`_gameCanceled`):
/// normal time's goals (`_statsTeam1GoalsCopy`), extra time's own when it was played
/// (`_extraTimeState` below 0: the goals past normal time's, wrapping as the C's), the
/// shoot-out's when one was taken (`_penaltiesState` below 0: `_team1PenaltyGoals`).
#[must_use]
pub fn played_result(state: &MatchState) -> Option<Played> {
    if state.replay.game_canceled != 0 {
        return None;
    }
    let flow = &state.flow;
    let normal_time = Score {
        home: flow.stats_team1_goals_copy,
        away: flow.stats_team2_goals_copy,
    };
    let extra_time = (flow.extra_time_state.cast_signed() < 0).then(|| Score {
        home: flow
            .stats_team1_goals
            .wrapping_sub(flow.stats_team1_goals_copy),
        away: flow
            .stats_team2_goals
            .wrapping_sub(flow.stats_team2_goals_copy),
    });
    let penalties = (flow.penalties_state.cast_signed() < 0).then_some(Score {
        home: state.penalties.team1_penalty_goals,
        away: state.penalties.team2_penalty_goals,
    });
    Some(Played {
        normal_time,
        extra_time,
        penalties,
    })
}

/// The pitch a game of `competition` is played on: a season's month's odds (the month of its
/// view's phase), drawn by the standard odds (a type below 0), else its type's surface.
///
/// # Errors
///
/// [`PlayedError::PitchType`] for a type past the surfaces.
fn pitch_of(competition: &RunningCompetition) -> Result<PitchChoice, PlayedError> {
    let phase = competition.view_random_phase();
    let phase = if phase >= SECOND_HALF {
        phase - SECOND_HALF
    } else {
        phase
    };
    pitch_choice((
        competition.pitch_type_or_season().cast_unsigned(),
        u16::from(phase / MONTH_PHASES),
        competition.pitch_type(),
    ))
}

/// The pitch of a game by season `by_season` (non-zero: the month `season`'s odds), else of
/// type `pitch_type` (below 0 drawn by the standard odds, else its surface).
///
/// # Errors
///
/// [`PlayedError::PitchType`] for a type past the surfaces.
fn pitch_choice(
    (by_season, season, pitch_type): (u16, u16, i16),
) -> Result<PitchChoice, PlayedError> {
    if by_season != 0 {
        return Ok(PitchChoice::Season(season));
    }
    if pitch_type < 0 {
        return Ok(PitchChoice::Drawn);
    }
    u8::try_from(pitch_type)
        .ok()
        .and_then(|index| PitchSurface::try_from(index).ok())
        .map(PitchChoice::Surface)
        .ok_or(PlayedError::PitchType(pitch_type))
}

/// A friendly's goals' column (`d7` -1): its players' goals kept nowhere (the match's end's
/// none, [`MatchEnd`](openswos_match_engine::end::MatchEnd)'s `goals_column`).
pub(crate) const FRIENDLY_COLUMN: u16 = u16::MAX;

/// A friendly's menu's excluded entries (`SetupPlayers`' `excludeFlags` 1).
const FRIENDLY_EXCLUDE: i16 = 1;

/// The game of a friendly (src/game_init.c `InitAndPlayGame`, `PlayFriendly`'s and a training
/// game's): the session's pitch (`_pitchTypeOrSeason`, `_friendlySeason`, `_friendlyPitchType`),
/// its picture drawn, the session's benches (`_minSubstitutes`, `_maxSubstitutes`), no cards'
/// track, no goals' column ([`FRIENDLY_COLUMN`]), no extra time, shoot-out or second leg. The
/// game is a friendly (`_isGameFriendly`: the start's `TeamsStart::friendly`); a mod's rules and
/// an online match's tie rules are out of scope.
///
/// # Errors
///
/// [`PlayedError::PitchType`] for a pitch type past the surfaces.
pub fn friendly_game(
    pitch: (u16, u16, i16),
    substitutes: (u16, u16),
) -> Result<FixtureGame, PlayedError> {
    Ok(FixtureGame {
        random_picture: true,
        pitch: pitch_choice(pitch)?,
        substitutes,
        cards_track: 0,
        column: FRIENDLY_COLUMN,
        extra_time: false,
        penalties: false,
        second_leg: None,
    })
}

/// The line-up asked before a friendly (`InitAndPlayGame`'s `SetupPlayers`): the session's bench
/// (`_maxSubstitutes`) shown, one entry excluded, the squad's changes allowed, the sides
/// numbered.
#[must_use]
pub fn friendly_line_up(bench: u16) -> selector::LineUpAsked {
    selector::LineUpAsked {
        bench: bench.cast_signed(),
        exclude: FRIENDLY_EXCLUDE,
        squad_changes: true,
        watched: false,
    }
}

/// The players' goals' column of `competition` (the word of its `compSlot` and `slotId`).
fn column_of(competition: &RunningCompetition) -> u16 {
    u16::from_le_bytes([competition.comp_slot(), competition.slot_id()])
}

/// The game of a league's fixture (`PlayDIYLeagueMatchAndCacheResult`): its pitch, its picture
/// drawn when the league is played once each way round, the league's benches, no extra time,
/// shoot-out or second leg.
///
/// # Errors
///
/// [`PlayedError::PitchType`] for a pitch type past the surfaces.
pub fn league_game(competition: &RunningCompetition) -> Result<FixtureGame, PlayedError> {
    Ok(FixtureGame {
        random_picture: competition.play_each_team() == ONCE_EACH,
        pitch: pitch_of(competition)?,
        substitutes: (
            competition.league_min_substitutes(),
            competition.league_max_substitutes(),
        ),
        cards_track: competition.substitutes_count(),
        column: column_of(competition),
        extra_time: false,
        penalties: false,
        second_leg: None,
    })
}

/// Whether a round's rule `rule` holds (`roundExtraTime`, `roundPenalties`): always at 1, above
/// it in a replay.
fn holds(rule: i16, replay: bool) -> bool {
    rule == ALWAYS || (rule > ALWAYS && replay)
}

/// The game of a cup's tie (`PlayDIYCupFixtureAndCacheResult`), by its round's legs: a first leg
/// (a round of legs, no replay, its first legs under way) of no extra time or shoot-out; a
/// second leg (its second legs under way) its round's extra time and shoot-out, its first leg's
/// goals the tie's aggregate's (the second team's first), the league's `playEachTeam` its
/// second game's; else a single match (a round of one leg, or a replay) its round's extra time
/// and shoot-out, its pitch's picture drawn in a round of one leg. Its benches the cup's
/// (`minSubstitutes`, `pointsForAWin`).
///
/// # Errors
///
/// [`PlayedError`] for a pitch type past the surfaces, a round past its rules, a second leg's
/// tie past the aggregates.
pub fn cup_game(competition: &RunningCompetition) -> Result<FixtureGame, PlayedError> {
    let round = competition.current_round_index();
    let index = usize::try_from(round).map_err(|_| PlayedError::Round(round))?;
    let rules = |rule: fn(&RunningCompetition, usize) -> u16| -> Result<i16, PlayedError> {
        if index >= ROUND_RULES {
            return Err(PlayedError::Round(round));
        }
        Ok(rule(competition, index).cast_signed())
    };
    let legs = rules(RunningCompetition::cup_round_legs)?;
    let replay = competition.group_section_flag() != 0;
    let mut game = FixtureGame {
        random_picture: false,
        pitch: pitch_of(competition)?,
        substitutes: (competition.min_substitutes(), competition.points_for_win()),
        cards_track: competition.substitutes_count(),
        column: column_of(competition),
        extra_time: false,
        penalties: false,
        second_leg: None,
    };
    let single = SINGLE.contains(&legs) || replay;
    if !single && competition.competition_format() == FIRST_LEGS {
        return Ok(game);
    }
    game.extra_time = holds(rules(RunningCompetition::cup_round_extra_time)?, replay);
    game.penalties = holds(rules(RunningCompetition::cup_round_penalties)?, replay);
    if single {
        game.random_picture = competition.round_format() == 0;
    } else {
        let tie = competition.cup_current_match_index();
        if usize::from(tie) >= AGGREGATES {
            return Err(PlayedError::Tie(tie));
        }
        let [second, first] = competition
            .cup_aggregate_score(usize::from(tie))
            .to_le_bytes();
        game.second_leg = Some(SecondLeg {
            playing_second_game: competition.play_each_team() != 0,
            first_leg_goals: (u16::from(first), u16::from(second)),
        });
    }
    Ok(game)
}

/// Whether a played cup match's extra time and shoot-out are kept for the competition's asks
/// (upstream `PlayDIYCupFixtureAndCacheResult`'s second legs and single matches; a first leg
/// keeps its normal time alone, as a league's match does).
///
/// # Errors
///
/// [`PlayedError::Round`] for a round past its rules.
pub fn cup_keeps_extra_parts(competition: &RunningCompetition) -> Result<bool, PlayedError> {
    let round = competition.current_round_index();
    let legs = usize::try_from(round)
        .ok()
        .filter(|&index| index < ROUND_RULES)
        .map(|index| competition.cup_round_legs(index).cast_signed())
        .ok_or(PlayedError::Round(round))?;
    let single = SINGLE.contains(&legs) || competition.group_section_flag() != 0;
    Ok(single || competition.competition_format() != FIRST_LEGS)
}

/// A played match's normal time alone (a league's, a cup's first leg's: upstream caches no other
/// part, the caches of extra time and the shoot-out left as they were).
#[must_use]
pub const fn normal_time_alone(played: Played) -> Played {
    Played {
        normal_time: played.normal_time,
        extra_time: None,
        penalties: None,
    }
}

/// A cup's rounds' rules (`roundLegs[6]`, `roundExtraTime[6]`, `roundPenalties[6]`).
const ROUND_RULES: usize = 6;

/// A cup's second legs' aggregates (`cupAggregateScores[48]`).
const AGGREGATES: usize = 48;

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_match_engine::game_loop::fixture::kicked_off;
    use openswos_match_engine::input::Controls;
    use openswos_match_engine::state::Shape;

    /// A state's extra time or shoot-out played (`_extraTimeState`, `_penaltiesState` -1).
    const PLAYED: u16 = u16::MAX;

    /// A league's fewest substitutes and bench, a cup's.
    const LEAGUE_BENCH: (u16, u16) = (2, 5);

    /// See [`LEAGUE_BENCH`].
    const CUP_BENCH: (u16, u16) = (3, 4);

    /// The cards' track.
    const TRACK: i16 = 2;

    /// The competition's slot and its id.
    const SLOT: (u8, u8) = (1, 2);

    /// The tie under way, its aggregate's goals (the first team's, the second's).
    const TIE: u16 = 3;

    /// See [`TIE`].
    const FIRST_LEG: (u8, u8) = (2, 1);

    /// A competition of the tests' benches, track and slot, its pitch normal.
    fn competition() -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_league_min_substitutes(LEAGUE_BENCH.0);
        competition.set_league_max_substitutes(LEAGUE_BENCH.1);
        competition.set_min_substitutes(CUP_BENCH.0);
        competition.set_points_for_win(CUP_BENCH.1);
        competition.set_substitutes_count(TRACK);
        competition.set_comp_slot(SLOT.0);
        competition.set_slot_id(SLOT.1);
        competition.set_pitch_type(4);
        competition
    }

    #[test]
    fn a_league_s_game_is_on_its_pitch_with_its_benches() {
        let mut league = competition();
        let game = league_game(&league).expect("a game");
        assert_eq!(
            game,
            FixtureGame {
                random_picture: false,
                pitch: PitchChoice::Surface(PitchSurface::Normal),
                substitutes: LEAGUE_BENCH,
                cards_track: TRACK,
                column: 0x0201,
                extra_time: false,
                penalties: false,
                second_leg: None,
            }
        );
        league.set_play_each_team(ONCE_EACH);
        assert!(league_game(&league).expect("a game").random_picture);
    }

    #[test]
    fn the_pitch_is_the_season_s_drawn_or_its_type_s() {
        let mut league = competition();
        league.set_pitch_type(-1);
        assert_eq!(pitch_of(&league), Ok(PitchChoice::Drawn));
        league.set_pitch_type(7);
        assert_eq!(pitch_of(&league), Err(PlayedError::PitchType(7)));
        league.set_pitch_type_or_season(1);
        for (phase, month) in [(0x17, 2), (0x60, 0), (0x6F, 1), (0x5F, 11)] {
            league.set_view_random_phase(phase);
            assert_eq!(pitch_of(&league), Ok(PitchChoice::Season(month)));
        }
    }

    /// The tests' cup in round 1 of `legs`, its extra time's and shoot-out's rules `rules`.
    fn cup(legs: u16, rules: (u16, u16)) -> RunningCompetition {
        let mut cup = competition();
        cup.set_current_round_index(1);
        cup.set_cup_round_legs(1, legs);
        cup.set_cup_round_extra_time(1, rules.0);
        cup.set_cup_round_penalties(1, rules.1);
        cup.set_cup_current_match_index(TIE);
        cup.set_cup_aggregate_score(
            usize::from(TIE),
            u16::from_be_bytes([FIRST_LEG.0, FIRST_LEG.1]),
        );
        cup
    }

    #[test]
    fn a_cup_s_first_leg_has_no_extra_time() {
        let game = cup_game(&cup(2, (1, 1))).expect("a game");
        assert_eq!(game.substitutes, CUP_BENCH);
        assert_eq!(
            (
                game.extra_time,
                game.penalties,
                game.second_leg,
                game.random_picture
            ),
            (false, false, None, false)
        );
    }

    #[test]
    fn a_cup_s_second_leg_carries_the_first_s_goals() {
        let mut second = cup(2, (1, 2));
        second.set_competition_format(SECOND_LEGS);
        second.set_play_each_team(1);
        let game = cup_game(&second).expect("a game");
        assert_eq!((game.extra_time, game.penalties), (true, false));
        assert_eq!(
            game.second_leg,
            Some(SecondLeg {
                playing_second_game: true,
                first_leg_goals: (u16::from(FIRST_LEG.0), u16::from(FIRST_LEG.1)),
            })
        );
    }

    #[test]
    fn a_single_match_s_rules_hold_in_a_replay_and_its_picture_is_drawn() {
        let single = cup(1, (2, 1));
        let game = cup_game(&single).expect("a game");
        assert_eq!(
            (game.extra_time, game.penalties, game.random_picture),
            (false, true, true)
        );
        let mut replay = cup(2, (2, 2));
        replay.set_group_section_flag(1);
        replay.set_round_format(2);
        let game = cup_game(&replay).expect("a game");
        assert_eq!(
            (
                game.extra_time,
                game.penalties,
                game.random_picture,
                game.second_leg
            ),
            (true, true, false, None)
        );
    }

    #[test]
    fn a_round_of_odd_legs_or_format_plays_as_upstream_s_paths() {
        // Legs below 0 a round of legs; a format other than 1 a second leg's.
        let negative = cup(u16::MAX, (1, 1));
        assert!(!cup_game(&negative).expect("a game").extra_time);
        let mut format = cup(2, (1, 1));
        format.set_competition_format(2);
        assert!(cup_game(&format).expect("a game").second_leg.is_some());
    }

    #[test]
    fn a_round_or_a_tie_past_the_cup_s_is_refused() {
        let mut past = cup(1, (0, 0));
        past.set_current_round_index(6);
        assert_eq!(cup_game(&past), Err(PlayedError::Round(6)));
        past.set_current_round_index(-1);
        assert_eq!(cup_game(&past), Err(PlayedError::Round(-1)));
        let mut second = cup(2, (0, 0));
        second.set_competition_format(SECOND_LEGS);
        second.set_cup_current_match_index(48);
        assert_eq!(cup_game(&second), Err(PlayedError::Tie(48)));
    }

    #[test]
    fn a_fixture_s_game_sets_the_match_up() {
        let game = FixtureGame {
            random_picture: true,
            pitch: PitchChoice::Drawn,
            substitutes: CUP_BENCH,
            cards_track: TRACK,
            column: 0,
            extra_time: true,
            penalties: false,
            second_leg: Some(SecondLeg {
                playing_second_game: true,
                first_leg_goals: (2, 1),
            }),
        };
        let mut state = MatchState::at_start(Shape::default());
        state.flow.penalties_state = PLAYED;
        let mut rules = MatchRules::default();
        game.set_up_match(&mut state, &mut rules);
        assert_eq!(
            (state.flow.extra_time_state, state.flow.penalties_state),
            (1, 0)
        );
        assert_eq!(rules.second_leg, game.second_leg);
        assert_eq!((rules.max_subs, rules.bench_size), CUP_BENCH);
        assert_eq!(rules.cards_track, TRACK.cast_unsigned());
    }

    #[test]
    fn a_match_is_played_to_its_end() {
        let mut game = kicked_off(MatchRules::default());
        game.state.clock.play_game = 0;
        let mut asked = 0;
        let idle = PlayerInput {
            controls: Controls(0),
            key: 0,
        };
        let frames = play_out(&mut game, |_| {
            asked += 1;
            [idle; 2]
        });
        assert_eq!(frames, Ok(1));
        assert_eq!(asked, 1);
    }

    #[test]
    fn a_played_match_leaves_its_goals_its_extra_time_s_and_shoot_out_s() {
        let mut state = MatchState::at_start(Shape::default());
        let flow = &mut state.flow;
        (flow.stats_team1_goals_copy, flow.stats_team2_goals_copy) = (2, 2);
        (flow.stats_team1_goals, flow.stats_team2_goals) = (3, 2);
        (
            state.penalties.team1_penalty_goals,
            state.penalties.team2_penalty_goals,
        ) = (4, 5);
        let score = |home, away| Score { home, away };
        assert_eq!(
            played_result(&state),
            Some(Played {
                normal_time: score(2, 2),
                extra_time: None,
                penalties: None,
            }),
            "neither played"
        );
        // Asked for (1), not played: the game was decided in normal time.
        state.flow.extra_time_state = 1;
        state.flow.penalties_state = 1;
        assert_eq!(
            played_result(&state).map(|played| (played.extra_time, played.penalties)),
            Some((None, None)),
            "asked for, not played"
        );
        state.flow.extra_time_state = PLAYED;
        state.flow.penalties_state = PLAYED;
        // Normal time's copy above the goals: the C's subtraction wraps.
        state.flow.stats_team2_goals_copy = 3;
        assert_eq!(
            played_result(&state),
            Some(Played {
                normal_time: score(2, 3),
                extra_time: Some(score(1, u16::MAX)),
                penalties: Some(score(4, 5)),
            })
        );
        state.replay.game_canceled = 1;
        assert_eq!(played_result(&state), None, "canceled");
    }

    #[test]
    fn a_friendly_is_the_session_s_pitch_and_benches() {
        let game = friendly_game((0, 3, -1), CUP_BENCH).expect("a game");
        assert_eq!(
            game,
            FixtureGame {
                random_picture: true,
                pitch: PitchChoice::Drawn,
                substitutes: CUP_BENCH,
                cards_track: 0,
                column: FRIENDLY_COLUMN,
                extra_time: false,
                penalties: false,
                second_leg: None,
            }
        );
        let by_season = friendly_game((1, 8, -1), CUP_BENCH).expect("a game");
        assert_eq!(by_season.pitch, PitchChoice::Season(8));
        let surface = friendly_game((0, 0, 2), CUP_BENCH).expect("a game");
        assert_eq!(
            surface.pitch,
            PitchChoice::Surface(PitchSurface::try_from(2).expect("a surface"))
        );
        assert_eq!(
            friendly_game((0, 0, 7), CUP_BENCH),
            Err(PlayedError::PitchType(7))
        );
        let asked = friendly_line_up(5);
        assert_eq!(
            (
                asked.bench,
                asked.exclude,
                asked.squad_changes,
                asked.watched
            ),
            (5, 1, true, false)
        );
    }
}
