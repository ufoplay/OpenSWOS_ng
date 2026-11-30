//! The career's competitions advanced (docs/PLAN.md M7 #8f; upstream src/career_status.c
//! `Career_AutoAdvanceLeagueFixtures`, `Career_AutoAdvanceCupMatches`,
//! `Career_AutoAdvanceCompetitionSlots`): the competition under way played match by match up to
//! the phase the calendar is at (the key cache's current entry's), or to its end while an
//! advance runs or the season is over; the career pool's pending players put on the selected
//! teams as its fixtures move on (`DIY_AdvanceFixtureIndex`); the menu it ends on shown by the
//! caller (`ShowDiyLeaguesTournamentMenu`, `ShowDIYCupMenuWithParams`: the view's, which a
//! tournament's stages read back, a menu's exit marking a stage not to advance).
//!
//! The matches are the competitions' (`play_result`, `play_cup_match`: upstream
//! `DIY_PlayOrSimulateLeagueFixture`, `DIY_PlayCupMatchAndAdvance`), their results the caller's
//! source's; the career notes the club's (`_careerMatchSimulatedFlag`). The career's own
//! statistics of a match (`Career_UpdateStatsAfterMatch`, a career not loaded: the calendar's
//! own competition) join with the calendar's play.

use thiserror::Error;

use openswos_rng::Rng;

use super::match_form::ClubSide;
use super::match_stats::{Game, Played, Side, Sides as StatSides, StatsError, stats_after_match};
use super::pool::{self, PoolError};
use super::state::CareerState;
use crate::competition::cup::{
    CupHooks, CupPlayError, decide_cup_match, end_cup_round, next_round, record_cup_match,
};
use crate::competition::league::split::{Split, SplitState};
use crate::competition::league::{
    Components, LeagueRules, PlayError, advance_result, begin_result, record_result, sort_table,
};
use crate::competition::league_phase::{PhaseContests, PhaseHost};
use crate::competition::results::MatchResults;
use crate::competition::running::{RunningCompetition, TeamBytes};
use crate::competition::schedule::Schedule;
use crate::competition::start::LoadedTeam;
use crate::competition::table::TableTeams;
use crate::competition::tournament::{NextStageError, StageRules, TournamentState, next_stage};
use crate::sim::CAREER_LINE_UP;
use crate::sim::{MatchTeam, Simulation, Squads};

/// No phase (`0xFF`): an advance plays to the end.
pub const NO_PHASE: u8 = u8::MAX;

/// A key cache entry's sort key's offset, its stride's (`TeamSelectionKeyCacheEntry`).
const SORT_KEY_AT: usize = 1;

/// See [`SORT_KEY_AT`].
const STRIDE_AT: usize = 2;

/// The career club's identity in a competition (a standings row's, a cup fixture's).
const CAREER_CLUB: i32 = -1;

/// A competition's groups when none and when the last stage's (`hasGroups` 0, 2): its menu
/// shown at its end.
const NO_GROUPS: i16 = 0;

/// See [`NO_GROUPS`].
const LAST_GROUPS: i16 = 2;

/// A tournament's stage's groups (`hasGroups`): of a stage but the last, of the last.
const STAGE_GROUPS: i16 = 1;

/// The matches an advance plays at most (upstream plays on forever): past them, refused.
const MOST_MATCHES: usize = 100_000;

/// What runs while the competition advances (upstream's flags): an advance of the career
/// (`_careerAutoAdvanceInProgress`), the season's update (`_seasonUpdateInProgress`), an
/// international advance (`_internationalAutoAdvanceFlag`); and whether a league team is
/// highlighted (`_highlightedLeagueTeamId` not none).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Running {
    /// An advance of the career.
    pub career: bool,
    /// The season's update.
    pub season_update: bool,
    /// An international advance.
    pub international: bool,
    /// A league team highlighted.
    pub highlighted: bool,
}

/// The phases a competition plays to: the key cache's current entry's and the next's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Phases {
    /// The current entry's.
    pub current: u8,
    /// The next entry's, [`NO_PHASE`] at the cache's end.
    pub next: u8,
}

/// The menu an advance ends on, for the caller to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// The league's (`ShowDiyLeaguesTournamentMenu(1, view_only, 0)`).
    League {
        /// Whether only to view it.
        view_only: bool,
    },
    /// The cup's (`ShowDIYCupMenuWithParams(1, view_only, 0)`).
    Cup {
        /// Whether only to view it.
        view_only: bool,
    },
}

/// Why a competition cannot be advanced as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AdvanceError {
    /// The key cache holds no entry where its offset says (upstream reads past it).
    #[error("no key cache entry at {0}")]
    KeyCache(usize),
    /// The competition's id is past the last matches' indices (upstream reads past them).
    #[error("no last match index for competition {0}")]
    LastMatch(usize),
    /// A league's match.
    #[error(transparent)]
    League(#[from] PlayError),
    /// A cup's match.
    #[error(transparent)]
    Cup(#[from] CupPlayError),
    /// A tournament's next stage.
    #[error(transparent)]
    Stage(#[from] NextStageError),
    /// The career pool.
    #[error(transparent)]
    Pool(#[from] PoolError),
    /// More matches than an advance plays (upstream plays on forever).
    #[error("an advance that does not end")]
    Endless,
    /// The career's statistics of a match.
    #[error(transparent)]
    Stats(#[from] StatsError),
    /// A match's side of no selected team's (upstream reads past the selection).
    #[error("a side {0} of no selected team")]
    Team(i32),
}

/// A results' source whose squads are the career's selected teams: the pool's pending players
/// put on them as the fixtures move on.
pub trait CareerSquads: MatchResults {
    /// The squads.
    fn squads_mut(&mut self) -> &mut Squads;

    /// The last match's goals by each side's player record (`_team1GoalCounterByPlayer`,
    /// `_team2GoalCounterByPlayer`): none's before a match.
    fn scorers(&self) -> [[u8; CAREER_LINE_UP]; 2];

    /// The view's phase a career's match day simulates on (upstream `_viewRandomPhase`, which
    /// the calendar sets): none, each competition's own (a game outside a career's day). None
    /// kept by results that simulate none.
    fn set_view_phase(&mut self, _phase: Option<u8>) {}

    /// The view's phase moved on to `phase` (a competition's phase change mirrored), when a
    /// career's day set one.
    fn follow_view_phase(&mut self, _phase: u8) {}
}

impl<L: Fn(TeamBytes) -> Option<LoadedTeam>> CareerSquads for Simulation<'_, L> {
    fn squads_mut(&mut self) -> &mut Squads {
        &mut self.squads
    }

    fn scorers(&self) -> [[u8; CAREER_LINE_UP]; 2] {
        self.last_scorers()
    }

    fn set_view_phase(&mut self, phase: Option<u8>) {
        Simulation::set_view_phase(self, phase);
    }

    fn follow_view_phase(&mut self, phase: u8) {
        if self.view_phase().is_some() {
            Simulation::set_view_phase(self, Some(phase));
        }
    }
}

/// What a competition's matches are played with: the round robin of a league's groups of a
/// size, the world's splits and league phases, a split's state and the phases' host, the teams'
/// names and loads, the cups' hooks, the stages' rules.
pub struct Play<'a, N> {
    /// The round robin of a league's groups of a size (the world's, or the competition's own).
    pub schedule: &'a dyn Fn(u8) -> Option<Schedule>,
    /// The world's splits.
    pub splits: &'a [Split],
    /// The contests the world plays as league phases.
    pub phases: &'a PhaseContests,
    /// A split league's state.
    pub split: &'a mut SplitState,
    /// The world around a league phase.
    pub host: &'a mut dyn PhaseHost,
    /// The teams' names, by their identity.
    pub names: &'a N,
    /// The competition's teams' loads.
    pub teams: &'a dyn Fn(TeamBytes) -> Option<LoadedTeam>,
    /// The world's knockout components.
    pub hooks: &'a mut dyn CupHooks,
    /// The rules of a tournament's stages' loads.
    pub stages: StageRules<'a>,
}

/// Where an advance's menus are shown: the caller's view, the competition its menu may change
/// (a menu's exit marking a stage not to advance).
pub type Show<'a> = &'a mut dyn FnMut(&mut RunningCompetition, Shown);

/// The competition an advance plays: the competition under way, its tournament's state.
pub type Playing<'a> = (&'a mut RunningCompetition, &'a mut TournamentState);

/// The phases of `state`'s calendar (the key cache's current entry's sort key, the next's or
/// none at its end), none both while `running` an advance or the season's update, or once the
/// season is over.
///
/// # Errors
///
/// [`AdvanceError::KeyCache`] when the cache holds no entry where its offset says.
pub fn phases(state: &CareerState, running: Running) -> Result<Phases, AdvanceError> {
    let scalars = &state.scalars;
    if running.career
        || running.season_update
        || running.international
        || scalars.season_finished != 0
    {
        return Ok(Phases {
            current: NO_PHASE,
            next: NO_PHASE,
        });
    }
    let cache = &scalars.team_selection_key_cache;
    let at = usize::from(scalars.team_selection_key_cache_offset);
    let header = cache
        .get(at..at + STRIDE_AT + 2)
        .ok_or(AdvanceError::KeyCache(at))?;
    let current = header[SORT_KEY_AT];
    if scalars.team_selection_key_cache_index.wrapping_add(1)
        == scalars.team_selection_key_cache_count
    {
        return Ok(Phases {
            current,
            next: NO_PHASE,
        });
    }
    let stride = usize::from(u16::from_le_bytes([
        header[STRIDE_AT],
        header[STRIDE_AT + 1],
    ]));
    let next = *cache
        .get(at + stride + SORT_KEY_AT)
        .ok_or(AdvanceError::KeyCache(at + stride))?;
    Ok(Phases { current, next })
}

/// The pool's pending players of the view's phases `lo` to `hi` put on the selected teams
/// (`DIY_AdvanceFixtureIndex`, [`pool::apply_pending`]), the source's squads the teams'.
fn put_pending<R: CareerSquads>(
    state: &mut CareerState,
    results: &mut R,
    game: Game,
    phases: (u16, u16),
) -> Result<(), AdvanceError> {
    if !matches!(game, Game::Career) || state.scalars.pending_foreign_player_count == 0 {
        return Ok(());
    }
    let squads = results.squads_mut();
    for (record, team) in state.teams.selected.iter_mut().zip(&squads.selected) {
        record.copy_from_slice(team.image());
    }
    pool::apply_pending(state, game, phases)?;
    for (team, record) in squads.selected.iter_mut().zip(&state.teams.selected) {
        *team = MatchTeam::selected(record);
    }
    Ok(())
}

/// One match more, refused past [`MOST_MATCHES`].
fn counted(matches: &mut usize) -> Result<(), AdvanceError> {
    *matches += 1;
    if *matches > MOST_MATCHES {
        return Err(AdvanceError::Endless);
    }
    Ok(())
}

/// The league's next fixture played (upstream `DIY_PlayOrSimulateLeagueFixture`'s parts: its
/// result [`begin_result`], its groups' round robin `play`'s; its progress [`advance_result`],
/// the view's phase the competition's as a phase ends; the club's match noted
/// (`_careerMatchSimulatedFlag`); the career's statistics of it ([`career_stats`]); its record in
/// the table [`record_result`]). The career's records of a match (`updateCareerAfterResult`)
/// upstream skips while an advance of the career runs: none of these competitions is the club's
/// otherwise.
fn play_league<N: TableTeams, R: CareerSquads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    (play, results): (&mut Play<'_, N>, &mut R),
    game: Game,
    rng: &mut Rng,
) -> Result<(), AdvanceError> {
    let schedule = schedule_of(competition, play);
    let rules = league_rules(&schedule, (play.splits, play.phases));
    let played = begin_result(
        competition,
        tournament,
        (&rules, &mut *play.split),
        results,
        play.names,
        rng,
    )?;
    let progress = competition.league_match_progress();
    advance_result(competition, tournament, (&rules, &mut *play.split), &played)?;
    // Upstream mirrors the competition's month into the view's (`_viewRandomPhase`) as a
    // phase ends.
    if competition.league_match_progress() != progress {
        state.scalars.view_random_phase = competition.view_random_phase();
        results.follow_view_phase(state.scalars.view_random_phase);
    }
    let sides = [played.sides.home, played.sides.away];
    if sides.contains(&CAREER_CLUB) {
        state.scalars.career_match_simulated_flag = 1;
    }
    let [home, away] = [played.score.home, played.score.away].map(|goals| goals.to_le_bytes()[0]);
    let flags = if home == away {
        PLAYED
    } else {
        PLAYED | DECIDED | if away > home { SECOND_WON } else { 0 }
    };
    let stats = Played {
        goals: [home, away],
        penalties: [0, 0],
        aggregate: 0,
        flags: u16::from(flags),
    };
    career_stats(
        state,
        (competition, results.squads_mut()),
        (sides, LEAGUE_MATCH, &stats),
        game,
    )?;
    let mut components = Components {
        split: &mut *play.split,
        phase: &mut *play.host,
    };
    record_result(
        competition,
        tournament,
        (&rules, &mut components),
        &played,
        play.names,
        rng,
    )?;
    Ok(())
}

/// The cup's next match played (upstream `DIY_PlayCupMatchAndAdvance`'s parts: its tie decided
/// [`decide_cup_match`], its result kept [`record_cup_match`], the view's phase the
/// competition's as a round ends short of the cup's last month; the club's match noted; the
/// career's statistics of it ([`career_stats`]); the round's end [`end_cup_round`]).
fn play_cup<N, R: CareerSquads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    (play, results): (&mut Play<'_, N>, &mut R),
    game: Game,
    rng: &mut Rng,
) -> Result<(), AdvanceError> {
    let played = decide_cup_match(competition, tournament, results, rng)?;
    let sides = [played.fixture.home, played.fixture.away];
    let decision = played.decision;
    record_cup_match(competition, tournament, &played, &mut *play.hooks)?;
    // Upstream mirrors the competition's month into the view's (`_viewRandomPhase`) as a
    // round ends short of the cup's last month.
    if competition.round_complete() != 0
        && u32::from(competition.cur_month_idx()) + 1 != u32::from(competition.total_matches())
    {
        state.scalars.view_random_phase = competition.view_random_phase();
        results.follow_view_phase(state.scalars.view_random_phase);
    }
    if sides.contains(&CAREER_CLUB) {
        state.scalars.career_match_simulated_flag = 1;
    }
    let stats = Played {
        goals: decision.goals.to_be_bytes(),
        penalties: decision.penalties.to_be_bytes(),
        aggregate: decision.aggregate,
        flags: u16::from(decision.flags.0),
    };
    career_stats(
        state,
        (competition, results.squads_mut()),
        (sides, CUP_MATCH, &stats),
        game,
    )?;
    end_cup_round(competition, tournament, play.teams, rng)?;
    Ok(())
}

/// The career's statistics of a match (`Career_UpdateStatsAfterMatch`, which upstream's league
/// and cup plays call while the career is not loaded, in a career's game or a season's): its
/// sides by their identities (the club's, a selected team's of the squads it was played with). Faithful to the original: a tour's
/// wins count apart, but an advance plays no tour (a national coach's competitions are not
/// advanced so).
fn career_stats(
    state: &mut CareerState,
    (competition, squads): (&RunningCompetition, &Squads),
    (sides, kind, played): ([i32; 2], u16, &Played),
    game: Game,
) -> Result<(), AdvanceError> {
    if state.scalars.career_loaded_flag != 0 {
        return Ok(());
    }
    let side = |identity: i32| -> Result<Side, AdvanceError> {
        let team = usize::try_from(identity)
            .ok()
            .and_then(|index| squads.selected.get(index))
            .ok_or(AdvanceError::Team(identity))?;
        let record = team.image();
        Ok(Side {
            number: u16::from_be_bytes([record[0], record[1]]),
            controls: record[CONTROLS_AT],
        })
    };
    let sides = match sides {
        [CAREER_CLUB, other] => StatSides::Club(ClubSide::First, side(other)?),
        [other, CAREER_CLUB] => StatSides::Club(ClubSide::Second, side(other)?),
        [first, second] => StatSides::Neither([side(first)?, side(second)?]),
    };
    stats_after_match(state, sides, (kind, played), (competition, false), game)?;
    Ok(())
}

/// A match's flags (`flags`): played, decided, the second side won.
const PLAYED: u8 = 0x80;

/// See [`PLAYED`].
const DECIDED: u8 = 0x02;

/// See [`PLAYED`].
const SECOND_WON: u8 = 0x01;

/// A match's kind for the career's statistics: a league's, a cup's.
const LEAGUE_MATCH: u16 = 0;

/// See [`LEAGUE_MATCH`].
const CUP_MATCH: u16 = 1;

/// A team record's controls' offset (`teamControls`).
const CONTROLS_AT: usize = 4;

/// Where an advance's play stopped.
enum Stop {
    /// Short of the current phase: the next's caught up to, or the menu.
    Phase,
    /// At the competition's end: the menu.
    Menu,
    /// At a stage's end of groups but the last: nothing.
    Quiet,
}

/// The competition's last match index's place (`_careerLastMatchIndexByCompetitionSlot`, by its
/// id).
fn last_match_at(
    state: &CareerState,
    competition: &RunningCompetition,
) -> Result<usize, AdvanceError> {
    let at = usize::from(competition.comp_id());
    if at
        >= state
            .scalars
            .career_last_match_index_by_competition_slot
            .len()
    {
        return Err(AdvanceError::LastMatch(at));
    }
    Ok(at)
}

/// The league rules of a round robin, the world's splits and league phases.
fn league_rules<'r>(
    schedule: &'r Option<Schedule>,
    (splits, phases): (&'r [Split], &'r PhaseContests),
) -> LeagueRules<'r> {
    LeagueRules {
        schedule: schedule.as_ref(),
        splits,
        phases,
    }
}

/// The round robin of `competition`'s groups' size, as `play` gives it.
fn schedule_of<N>(competition: &RunningCompetition, play: &Play<'_, N>) -> Option<Schedule> {
    let size = u8::try_from(competition.total_matches_in_round()).ok();
    size.and_then(|size| (play.schedule)(size))
}

/// The league's menu shown (`ShowDiyLeaguesTournamentMenu`: its table sorted first,
/// [`sort_table`]).
fn show_league<N: TableTeams>(
    competition: &mut RunningCompetition,
    play: &Play<'_, N>,
    view_only: bool,
    show: Show<'_>,
) -> Result<(), AdvanceError> {
    let schedule = schedule_of(competition, play);
    sort_table(
        competition,
        &league_rules(&schedule, (play.splits, play.phases)),
        play.names,
    )?;
    show(competition, Shown::League { view_only });
    Ok(())
}

/// The menu `shown` unless an advance of the career or an international one runs.
fn menu(running: Running, shown: Shown, show: Show<'_>, competition: &mut RunningCompetition) {
    if !(running.career || running.international) {
        show(competition, shown);
    }
}

/// A league advanced (`Career_AutoAdvanceLeagueFixtures`): the pool's pending players of the
/// view's phases to its own put on the selected teams; while short of the current phase
/// ([`phases`]), its fixtures played ([`play_league`]), each match day's end moving the
/// fixtures on (the pool's players of none), to its end (its menu, unless a stage of groups but
/// the last's). Short of the next phase, its menu; else caught up: the view's phase its last
/// match's, its day's matches played (its menu); else the phase noted as its last match's, its
/// menu (only to view when a league team is highlighted). A menu is `show`n unless an advance of
/// the career or an international one runs.
///
/// # Errors
///
/// [`AdvanceError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn advance_league<N: TableTeams, R: CareerSquads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    (play, results): (&mut Play<'_, N>, &mut R),
    (running, game, show): (Running, Game, Show<'_>),
    rng: &mut Rng,
) -> Result<(), AdvanceError> {
    let phases = phases(state, running)?;
    let last_at = last_match_at(state, competition)?;
    let last_match = state.scalars.career_last_match_index_by_competition_slot[last_at];
    let view = |competition: &RunningCompetition| u16::from(competition.view_random_phase());
    put_pending(state, results, game, (0, view(competition)))?;
    let mut matches = 0;
    let stop = loop {
        if phases.current <= competition.view_random_phase() {
            break Stop::Phase;
        }
        counted(&mut matches)?;
        play_league(state, (competition, tournament), (play, results), game, rng)?;
        if competition.league_current_slot() == 0 {
            continue;
        }
        if competition.min_substitutes() != 0 {
            let phase = view(competition);
            put_pending(state, results, game, (phase.wrapping_add(1), phase))?;
            continue;
        }
        break if matches!(competition.has_groups(), NO_GROUPS | LAST_GROUPS) {
            Stop::Menu
        } else {
            Stop::Quiet
        };
    };
    let quiet = running.career || running.international;
    match stop {
        Stop::Quiet => {}
        Stop::Menu if quiet => {}
        Stop::Menu => show_league(competition, play, true, show)?,
        Stop::Phase if phases.next <= competition.view_random_phase() => {
            if !quiet {
                show_league(competition, play, true, show)?;
            }
        }
        Stop::Phase if last_match == competition.view_random_phase() => {
            loop {
                counted(&mut matches)?;
                play_league(state, (competition, tournament), (play, results), game, rng)?;
                if competition.league_current_slot() != 0 {
                    break;
                }
            }
            if !quiet {
                show_league(competition, play, true, show)?;
            }
        }
        Stop::Phase => {
            state.scalars.career_last_match_index_by_competition_slot[last_at] =
                competition.view_random_phase();
            show_league(competition, play, running.highlighted, show)?;
        }
    }
    Ok(())
}

/// A cup advanced (`Career_AutoAdvanceCupMatches`): the pool's pending players of the view's
/// phases to its own put on the selected teams; while short of the current phase
/// ([`phases`]), its matches played ([`play_cup`]) round by round, each round's end (short of
/// its end) arranging the next ([`next_round`]) and putting the pool's players on, to its end
/// (its menu, unless a stage of groups but the last's). Short of the next phase, its menu; else
/// caught up: a round complete arranged on, the view's phase its last match's, its round's
/// matches played (its menu); else the phase noted as its last match's, its menu (only to view
/// when a league team is highlighted). A menu is `show`n unless an advance of the career or an
/// international one runs.
///
/// # Errors
///
/// [`AdvanceError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn advance_cup<N, R: CareerSquads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    (play, results): (&mut Play<'_, N>, &mut R),
    (running, game, show): (Running, Game, Show<'_>),
    rng: &mut Rng,
) -> Result<(), AdvanceError> {
    let phases = phases(state, running)?;
    let last_at = last_match_at(state, competition)?;
    let last_match = state.scalars.career_last_match_index_by_competition_slot[last_at];
    let view = |competition: &RunningCompetition| u16::from(competition.view_random_phase());
    put_pending(state, results, game, (0, view(competition)))?;
    let mut matches = 0;
    let stop = if phases.current <= competition.view_random_phase() {
        Stop::Phase
    } else {
        loop {
            counted(&mut matches)?;
            play_cup(state, (competition, tournament), (play, results), game, rng)?;
            if competition.round_complete() == 0 {
                continue;
            }
            if competition.competition_finished() != 0 {
                break if matches!(competition.has_groups(), NO_GROUPS | LAST_GROUPS) {
                    Stop::Menu
                } else {
                    Stop::Quiet
                };
            }
            if phases.current <= competition.view_random_phase() {
                break Stop::Phase;
            }
            next_round(competition, &mut *play.hooks)?;
            put_pending(state, results, game, (0, view(competition)))?;
        }
    };
    let viewed = Shown::Cup { view_only: true };
    match stop {
        Stop::Quiet => {}
        Stop::Menu => menu(running, viewed, show, competition),
        Stop::Phase if phases.next <= competition.view_random_phase() => {
            menu(running, viewed, show, competition);
        }
        Stop::Phase => {
            if competition.round_complete() != 0 {
                next_round(competition, &mut *play.hooks)?;
                put_pending(state, results, game, (0, view(competition)))?;
            }
            if last_match == competition.view_random_phase() {
                loop {
                    counted(&mut matches)?;
                    play_cup(state, (competition, tournament), (play, results), game, rng)?;
                    if competition.round_complete() != 0 {
                        break;
                    }
                }
                menu(running, viewed, show, competition);
            } else {
                state.scalars.career_last_match_index_by_competition_slot[last_at] =
                    competition.view_random_phase();
                show(
                    competition,
                    Shown::Cup {
                        view_only: running.highlighted,
                    },
                );
            }
        }
    }
    Ok(())
}

/// A tournament's stages advanced (`Career_AutoAdvanceCompetitionSlots`): its current stage
/// (the state's) marked of groups (the last's when it is the last stage), advanced as a league
/// ([`advance_league`]) or a cup ([`advance_cup`]) by its format; a stage whose menu marked it
/// not to advance (its groups below none) left; a league's table sorted, the tournament moved on
/// ([`next_stage`]), and its next stage advanced the same while it goes on.
///
/// # Errors
///
/// [`AdvanceError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn advance_stages<N: TableTeams, R: CareerSquads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    (play, results): (&mut Play<'_, N>, &mut R),
    (running, game, show): (Running, Game, Show<'_>),
    rng: &mut Rng,
) -> Result<(), AdvanceError> {
    loop {
        let stage = tournament.round_complete().cast_unsigned();
        let groups = if stage.wrapping_add(1) == tournament.total_matches_in_round().cast_unsigned()
        {
            LAST_GROUPS
        } else {
            STAGE_GROUPS
        };
        let league = tournament.slot_is_league_format(usize::from(stage)) != 0;
        competition.set_has_groups(groups);
        if league {
            advance_league(
                state,
                (competition, tournament),
                (play, results),
                (running, game, show),
                rng,
            )?;
        } else {
            advance_cup(
                state,
                (competition, tournament),
                (play, results),
                (running, game, show),
                rng,
            )?;
        }
        if competition.has_groups() < 0 {
            return Ok(());
        }
        if league {
            let schedule = schedule_of(competition, play);
            sort_table(
                competition,
                &league_rules(&schedule, (play.splits, play.phases)),
                play.names,
            )?;
        }
        let teams = play.teams;
        next_stage(
            tournament,
            competition,
            &play.stages,
            teams,
            play.names,
            &mut *play.host,
            rng,
        )?;
        if tournament.current_round_index() != 0 {
            return Ok(());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;

    use openswos_team_resource::TeamControls;

    use super::*;
    use crate::career::roster::tests::career;
    use crate::competition::cup::NoComponents;
    use crate::competition::league::{DivisionStart, LeagueRecord, start_division};
    use crate::competition::league_phase::{CLUBS, Cards, CareerResult};
    use crate::competition::results::{MatchSetup, Sides};
    use crate::competition::schedule::{Pair, Schedules};
    use crate::competition::start::Pitch;
    use crate::competition::table::Score;
    use crate::competition::tournament::ResetNames;
    use crate::sim::{RECORD_LEN, SimError};

    /// The tests' league's id.
    pub(crate) const COMP_ID: u8 = 40;

    /// The round robin of 4 clubs, in real rounds: three days of two pairs.
    pub(crate) fn schedules() -> Schedules {
        let pair = |home, away| Pair { home, away };
        let pairs = vec![
            pair(0, 1),
            pair(2, 3),
            pair(0, 2),
            pair(1, 3),
            pair(3, 0),
            pair(1, 2),
        ];
        Schedules::new(
            BTreeMap::from([(4, Schedule::new(4, true, pairs))]),
            BTreeMap::new(),
        )
    }

    /// Team `[0, n]` the selected team `n`; team 3 the career club.
    fn teams(team: [u8; 2]) -> Option<LoadedTeam> {
        let [_, ordinal] = team;
        Some(LoadedTeam {
            identity: if ordinal == 3 {
                CAREER_CLUB
            } else {
                i32::from(ordinal)
            },
            controls: TeamControls::Computer,
            prices: [ordinal; 16],
        })
    }

    /// The selected teams 0 to 2 of [`teams`], each its number `[0, n]`, the computer's but
    /// team `player` the player's.
    pub(crate) fn squads(player: Option<u8>) -> Squads {
        let selected = (0..3)
            .map(|ordinal| {
                let mut record = [0; RECORD_LEN];
                record[1] = ordinal;
                record[CONTROLS_AT] = if player == Some(ordinal) {
                    TeamControls::PlayerCoach
                } else {
                    TeamControls::Computer
                } as u8;
                MatchTeam::selected(&record)
            })
            .collect();
        Squads {
            selected,
            career: None,
        }
    }

    /// Each team's name, one letter.
    fn name(identity: i32) -> Option<Vec<u8>> {
        Some(vec![
            b'A' + u8::try_from(identity.rem_euclid(4)).expect("small"),
        ])
    }

    /// A league of 4 started, twice round.
    pub(crate) fn started() -> RunningCompetition {
        let record = LeagueRecord {
            country: 0,
            comp_id: COMP_ID,
            begin_month: 0x40,
            end_month: 0x60,
            rounds: 2,
            points_for_win: 3,
            substitutes: 0x35,
            divisions: vec![[4, 1, 1, 1, 1, 0]],
        };
        let mut competition = RunningCompetition::default();
        for ordinal in 0..4 {
            competition.set_league_team(usize::from(ordinal), [0, ordinal]);
        }
        let start = DivisionStart {
            record: &record,
            division: 0,
            name: Some(b"PREMIER"),
            prefix: None,
            default_name: b"DIY LEAGUE",
            continental: false,
            pitch: Pitch::Seasonal,
        };
        let mut rng = Rng::default();
        rng.fixed = Some(u8::MAX);
        start_division(&mut competition, &start, &schedules(), &[], teams, &mut rng)
            .expect("started");
        competition
    }

    /// Results of one goal at home, the squads none.
    pub(crate) struct HomeWins(pub(crate) Squads);

    impl MatchResults for HomeWins {
        fn normal_time(
            &mut self,
            _: &RunningCompetition,
            _: Sides,
            _: &MatchSetup,
            _: &mut Rng,
        ) -> Result<Score, SimError> {
            Ok(Score { home: 1, away: 0 })
        }

        fn extra_time(&mut self, _: Sides, _: &mut Rng) -> Result<Score, SimError> {
            Ok(Score { home: 0, away: 0 })
        }

        fn penalties(&mut self, _: Sides, _: &mut Rng) -> Result<Score, SimError> {
            Ok(Score { home: 1, away: 0 })
        }
    }

    impl CareerSquads for HomeWins {
        fn squads_mut(&mut self) -> &mut Squads {
            &mut self.0
        }

        fn scorers(&self) -> [[u8; CAREER_LINE_UP]; 2] {
            [[0; CAREER_LINE_UP]; 2]
        }
    }

    /// Results of one goal away.
    struct AwayWins(Squads);

    impl MatchResults for AwayWins {
        fn normal_time(
            &mut self,
            _: &RunningCompetition,
            _: Sides,
            _: &MatchSetup,
            _: &mut Rng,
        ) -> Result<Score, SimError> {
            Ok(Score { home: 0, away: 1 })
        }

        fn extra_time(&mut self, _: Sides, _: &mut Rng) -> Result<Score, SimError> {
            Ok(Score { home: 0, away: 0 })
        }

        fn penalties(&mut self, _: Sides, _: &mut Rng) -> Result<Score, SimError> {
            Ok(Score { home: 0, away: 1 })
        }
    }

    impl CareerSquads for AwayWins {
        fn squads_mut(&mut self) -> &mut Squads {
            &mut self.0
        }

        fn scorers(&self) -> [[u8; CAREER_LINE_UP]; 2] {
            [[0; CAREER_LINE_UP]; 2]
        }
    }

    /// Results of one goal at home, the view's phases they follow recorded.
    struct Followed {
        /// The results.
        wins: HomeWins,
        /// The phases followed, in turn.
        phases: Vec<u8>,
    }

    impl MatchResults for Followed {
        fn normal_time(
            &mut self,
            competition: &RunningCompetition,
            sides: Sides,
            setup: &MatchSetup,
            rng: &mut Rng,
        ) -> Result<Score, SimError> {
            self.wins.normal_time(competition, sides, setup, rng)
        }

        fn extra_time(&mut self, sides: Sides, rng: &mut Rng) -> Result<Score, SimError> {
            self.wins.extra_time(sides, rng)
        }

        fn penalties(&mut self, sides: Sides, rng: &mut Rng) -> Result<Score, SimError> {
            self.wins.penalties(sides, rng)
        }
    }

    impl CareerSquads for Followed {
        fn squads_mut(&mut self) -> &mut Squads {
            self.wins.squads_mut()
        }

        fn scorers(&self) -> [[u8; CAREER_LINE_UP]; 2] {
            self.wins.scorers()
        }

        fn follow_view_phase(&mut self, phase: u8) {
            self.phases.push(phase);
        }
    }

    /// No league phase's world.
    pub(crate) struct Quiet;

    impl PhaseHost for Quiet {
        fn file_country(&self, file: u8) -> u8 {
            file
        }

        fn season(&self) -> u8 {
            0
        }

        fn pot_key(&mut self, _: u8, _: u16, value: u32) -> u32 {
            value
        }

        fn stage_started(&mut self, _: u8, _: &[u16; CLUBS]) {}

        fn played_cards(&mut self, _: u16, _: u16) -> Option<[Cards; 2]> {
            None
        }

        fn result(&mut self, _: u8, _: u16, _: u16, _: Score) {}

        fn prized_club(&self) -> Option<u16> {
            None
        }

        fn career_result(&mut self, _: CareerResult<'_>) {}

        fn phase_ended(&mut self, _: u8, _: &[u16; CLUBS], _: &[u16; CLUBS]) {}

        fn knockout_drawn(&mut self, _: u8, _: i16, _: &[u16]) {}
    }

    /// No league phase.
    pub(crate) const NO_PHASES: &PhaseContests = &PhaseContests::none();

    /// The career, its last matches' indices past the tests' league's id, its club the
    /// computer's (its matches none of the key cache's).
    fn state() -> CareerState {
        let mut state = career();
        state.scalars.career_last_match_index_by_competition_slot =
            vec![0; usize::from(COMP_ID) + 1];
        state.club[CONTROLS_AT] = TeamControls::Computer as u8;
        state
    }

    /// `competition` advanced as a league in `state`, `running`, every home side winning: the
    /// menus shown.
    fn advanced(
        state: &mut CareerState,
        competition: &mut RunningCompetition,
        running: Running,
    ) -> Result<Vec<Shown>, AdvanceError> {
        let mut results = HomeWins(squads(None));
        advanced_with(state, (competition, running), &mut results)
    }

    /// `competition` advanced as a league in `state`, `running`, of `results`: the menus shown.
    fn advanced_with<R: CareerSquads>(
        state: &mut CareerState,
        (competition, running): (&mut RunningCompetition, Running),
        results: &mut R,
    ) -> Result<Vec<Shown>, AdvanceError> {
        let schedules = schedules();
        let schedule = |size: u8| schedules.of_size(size).cloned();
        let mut split = SplitState::default();
        let mut host = Quiet;
        let mut hooks = NoComponents;
        let mut play = Play {
            schedule: &schedule,
            splits: &[],
            phases: NO_PHASES,
            split: &mut split,
            host: &mut host,
            names: &name,
            teams: &teams,
            hooks: &mut hooks,
            stages: StageRules {
                reset_names: ResetNames {
                    tournament: b"DIY TOURNAMENT",
                    league: b"DIY LEAGUE",
                    cup: b"DIY CUP",
                },
                own_draw: None,
                splits: &[],
                phases: NO_PHASES,
            },
        };
        let mut tournament = TournamentState::default();
        let mut shown = Vec::new();
        let mut show = |_: &mut RunningCompetition, menu: Shown| shown.push(menu);
        advance_league(
            state,
            (competition, &mut tournament),
            (&mut play, results),
            (running, Game::Season, &mut show),
            &mut Rng::default(),
        )?;
        Ok(shown)
    }

    #[test]
    fn the_season_s_update_plays_a_league_to_its_end_its_menu_viewed() {
        let mut state = state();
        let mut competition = started();
        let update = Running {
            season_update: true,
            ..Running::default()
        };
        let shown = advanced(&mut state, &mut competition, update).expect("advanced");
        assert_eq!(competition.min_substitutes(), 0, "every match played");
        assert_eq!(competition.row(0).line.played, 6);
        assert_eq!(shown, [Shown::League { view_only: true }]);
        // The career club (team 3) played.
        assert_eq!(state.scalars.career_match_simulated_flag, 1);
    }

    #[test]
    fn the_simulation_follows_the_view_s_phase_as_a_league_s_phase_ends() {
        let mut state = state();
        let mut competition = started();
        let update = Running {
            season_update: true,
            ..Running::default()
        };
        let mut results = Followed {
            wins: HomeWins(squads(None)),
            phases: Vec::new(),
        };
        advanced_with(&mut state, (&mut competition, update), &mut results).expect("advanced");
        assert!(!results.phases.is_empty(), "a phase ended");
        assert_eq!(
            results.phases.last(),
            Some(&state.scalars.view_random_phase),
            "the view's phase the last mirrored"
        );
    }

    #[test]
    fn an_advance_of_the_career_shows_no_menu() {
        let mut state = state();
        let mut competition = started();
        let quiet = Running {
            career: true,
            ..Running::default()
        };
        let shown = advanced(&mut state, &mut competition, quiet).expect("advanced");
        assert_eq!(competition.min_substitutes(), 0);
        assert!(shown.is_empty());
        let international = Running {
            international: true,
            ..Running::default()
        };
        let mut again = started();
        assert!(
            advanced(&mut state, &mut again, international)
                .expect("advanced")
                .is_empty()
        );
    }

    #[test]
    fn the_calendar_s_phase_stops_a_league_short_of_its_end() {
        let mut state = state();
        let mut competition = started();
        let phase = competition.view_random_phase();
        // One entry at the cache's end: its sort key the league's phase, the next none.
        state.scalars.team_selection_key_cache = vec![0, phase, 10, 0, 0, 0, 0, 0, 0, 0];
        state.scalars.team_selection_key_cache_offset = 0;
        state.scalars.team_selection_key_cache_index = 0;
        state.scalars.team_selection_key_cache_count = 1;
        let shown = advanced(&mut state, &mut competition, Running::default()).expect("advanced");
        // Short of the current phase: nothing played; past the next (none): caught up, its last
        // match noted, the menu its own.
        assert_eq!(competition.row(0).line.played, 0);
        assert_eq!(shown, [Shown::League { view_only: false }]);
        assert_eq!(
            state.scalars.career_last_match_index_by_competition_slot[usize::from(COMP_ID)],
            phase
        );
        // Again: its last match's phase, the day's matches played.
        let shown = advanced(&mut state, &mut competition, Running::default()).expect("again");
        assert_eq!(shown, [Shown::League { view_only: true }]);
        assert!(competition.league_current_slot() != 0, "a day played");
        assert!(competition.min_substitutes() != 0, "the season goes on");
    }

    #[test]
    fn the_phases_are_the_key_cache_s_or_none() {
        let mut state = state();
        // Two entries: the first of stride 10, sort key 7; the next's 9.
        let mut cache = vec![0, 7, 10, 0, 0, 0, 0, 0, 0, 0];
        cache.extend([0, 9, 10, 0, 0, 0, 0, 0, 0, 0]);
        state.scalars.team_selection_key_cache = cache;
        state.scalars.team_selection_key_cache_count = 2;
        let none = Phases {
            current: NO_PHASE,
            next: NO_PHASE,
        };
        assert_eq!(
            phases(&state, Running::default()),
            Ok(Phases {
                current: 7,
                next: 9
            })
        );
        for running in [
            Running {
                career: true,
                ..Running::default()
            },
            Running {
                season_update: true,
                ..Running::default()
            },
            Running {
                international: true,
                ..Running::default()
            },
        ] {
            assert_eq!(phases(&state, running), Ok(none));
        }
        state.scalars.team_selection_key_cache_index = 1;
        state.scalars.team_selection_key_cache_offset = 10;
        assert_eq!(
            phases(&state, Running::default()),
            Ok(Phases {
                current: 9,
                next: NO_PHASE
            })
        );
        state.scalars.team_selection_key_cache_offset = 30;
        assert_eq!(
            phases(&state, Running::default()),
            Err(AdvanceError::KeyCache(30))
        );
        state.scalars.season_finished = 1;
        assert_eq!(phases(&state, Running::default()), Ok(none));
    }

    #[test]
    fn a_competition_of_no_last_match_index_is_refused() {
        let mut state = state();
        state
            .scalars
            .career_last_match_index_by_competition_slot
            .clear();
        let mut competition = started();
        let update = Running {
            season_update: true,
            ..Running::default()
        };
        let refused = advanced(&mut state, &mut competition, update);
        assert_eq!(refused, Err(AdvanceError::LastMatch(usize::from(COMP_ID))));
    }

    #[test]
    fn the_player_s_matches_go_into_the_key_cache_away_wins_flagged() {
        /// The key cache's entry's header's bytes, its slots past it.
        const HEADER: usize = 10;
        /// The header's slots' total's offset.
        const TOTAL_AT: usize = 5;
        /// The header's slots left's offset.
        const LEFT_AT: usize = 6;
        /// A slot's bytes.
        const SLOT: usize = 12;
        /// A slot's flags' offset.
        const FLAGS_AT: usize = 1;
        /// Team 1's matches, twice round a league of 4.
        const MATCHES: usize = 6;
        /// A match played, decided, the second side its winner.
        const AWAY_WON: u8 = 0x83;
        let mut state = state();
        // Team 1 the player's.
        state.scalars.sel_team_number = 1;
        let mut cache = vec![0; HEADER + MATCHES * SLOT];
        let matches = u8::try_from(MATCHES).expect("few");
        cache[TOTAL_AT] = matches;
        cache[LEFT_AT] = matches;
        state.scalars.team_selection_key_cache = cache;
        let mut competition = started();
        let quiet = Running {
            career: true,
            ..Running::default()
        };
        let mut results = AwayWins(squads(Some(1)));
        advanced_with(&mut state, (&mut competition, quiet), &mut results).expect("advanced");
        let cache = &state.scalars.team_selection_key_cache;
        assert_eq!(cache[LEFT_AT], 0, "every slot filled");
        let flags: Vec<u8> = cache[HEADER..]
            .chunks(SLOT)
            .map(|slot| slot[FLAGS_AT])
            .collect();
        assert_eq!(
            flags,
            vec![AWAY_WON; MATCHES],
            "played, decided, the second won"
        );
    }
}
