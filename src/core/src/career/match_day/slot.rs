//! A slot's matches on a career's match day (docs/PLAN.md M7 #8k; upstream src/career_teams.c
//! `Career_ProcessCurrentCompetitionSlotForMatch`, `Career_ProcessCurrentCompetitionSlotAfterMatch`,
//! `Career_AutoSimulateLeagueFixturesUntilHumanTeam`, `Career_AutoSimulateCupMatchesUntilHumanTeam`,
//! `Career_AutoSimulatePendingMatchUntilHumanTeam`, `Career_AutoPlayOrSimulateLeagueFixtureLoop`,
//! `Career_AutoPlayCupMatchAndAdvanceLoop`, `Career_UpdateHybridCompetitionProgressAndMaybeAdvanceSlot`,
//! `DIY_AdvanceToNextCompetitionSlot`'s career's end; src/diy_competition.c
//! `DIY_UpdateCompetitionProgress`'s career's end, `DIY_PostLoadCompetitionDispatch`;
//! src/league_split.c `LeagueSplit_RestOfDayWithoutCareerClub`): the calendar's current entry's
//! slot loaded, its matches of the computer's teams simulated up to a match of a team the player
//! controls, or (after that match) on to the day's end, the slot stored back.

use openswos_rng::Rng;

use super::{CONTROLS_AT, ClubRecords, Day, MatchDayError};
use crate::career::auto_advance::{
    Play, Running, Show, advance_cup, advance_league, advance_stages, follow_competition_phase,
};
use crate::career::calendar::{
    CalendarError, record_bracket, record_league, reset_progress, split_days,
};
use crate::career::from_record::{CareerLoads, Held};
use crate::career::match_stats::Game;
use crate::career::slots::CareerSlot;
use crate::career::state::CareerState;
use crate::career::state_hooks::{
    CareerCupHooks, CareerPhaseHost, StateHooks, StateHost, with_split,
};
use crate::career::wages::ClubWages;
use crate::competition::cup::{cup_fixture, next_round};
use crate::competition::league::split::{Split, day_left};
use crate::competition::league::{Components, LeagueRules, fixture};
use crate::competition::league_phase::CLUBS as PHASE_CLUBS;
use crate::competition::league_phase::{PhaseContests, all_played};
use crate::competition::results::Played;
use crate::competition::running::{RunningCompetition, STANDINGS_ROWS, TeamBytes};
use crate::competition::schedule::Schedule;
use crate::competition::slot::SlotBuffer;
use crate::competition::tournament::{Advance, StageRules, TournamentState, next_stage};
use crate::played::selector::{MatchAsked, MatchPlayer, Selector};
use crate::sim::{MatchTeam, Squads};

/// A team's controls: a computer's (`teamControls` 1).
const COMPUTER: u8 = 1;

/// A slot's type word: a cup's, a tournament's (any other a league's).
const CUP_SLOT: u16 = 1;

/// See [`CUP_SLOT`].
const TOURNAMENT_SLOT: u16 = 2;

/// Upstream's halt of a match's processing while a slot's still runs.
const PROCESSING: u16 = 0x3490;

/// The matches a match day plays at most (upstream plays on forever): past them, refused.
const MOST_MATCHES: usize = 100_000;

/// The slot of the calendar's current entry (`TeamSelectionKeyCache_GetCurrentListPtr`'s first
/// byte).
///
/// # Errors
///
/// [`MatchDayError::Slot`] for a byte of no slot, [`MatchDayError::Calendar`] past the cache.
pub fn current_slot(state: &CareerState) -> Result<CareerSlot, MatchDayError> {
    let at = usize::from(state.scalars.team_selection_key_cache_offset);
    let byte = *state
        .scalars
        .team_selection_key_cache
        .get(at)
        .ok_or(CalendarError::Past)?;
    Ok(CareerSlot::try_from(byte)?)
}

/// The day's other fixtures' player: they are simulated (RESULT), none asked to play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Simulated;

impl MatchPlayer for Simulated {
    fn play(&mut self, _asked: &MatchAsked, _squads: &mut Squads) -> Option<Played> {
        None
    }
}

/// What a match day plays with: the round robin of a league's groups of a size, the world's
/// splits and league phases, a split's state, the phases' host, the cups' hooks, the
/// tournaments' stages' rules, whether a competition's name is the friendly's or a tour's
/// (upstream compares its name's pointer: `_aFriendly`, `Career_IsTourName`). A world's own
/// say at the league's end (`WorldPlayoff_CareerLeagueEnded`, `CupD_InSlot4`, `SuperCup_InSlot4`)
/// is its play-offs' rebuild's ([`PlayOffs::rebuild`](super::PlayOffs::rebuild)).
pub struct DayPlay<'a> {
    /// The round robin of a league's groups of a size (the world's, or the competition's own).
    pub schedule: &'a dyn Fn(u8) -> Option<Schedule>,
    /// The world's splits.
    pub splits: &'a [Split],
    /// The contests the world plays as league phases.
    pub phases: &'a PhaseContests,
    /// The world around a league phase.
    pub host: &'a mut dyn CareerPhaseHost,
    /// The world's knockout components.
    pub hooks: &'a mut dyn CareerCupHooks,
    /// The rules of a tournament's stages' loads.
    pub stages: StageRules<'a>,
    /// The career club's players' wages.
    pub wages: &'a dyn ClubWages,
    /// Whether a competition's name is the friendly's.
    pub friendly: &'a dyn Fn(&RunningCompetition) -> bool,
    /// Whether a competition's name is a tour's.
    pub tour: &'a dyn Fn(&RunningCompetition) -> bool,
}

/// What a match day runs: what runs meanwhile, the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayFlags {
    /// What runs.
    pub running: Running,
    /// The game.
    pub game: Game,
}

/// Where a slot's matches after the club's stopped.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterMatch {
    /// The day's matches played.
    Played,
    /// The league's ended, no world's competition holding the play-offs' slot: their caches to
    /// rebuild (`DIY_RebuildCompetitionAndTeamSelectionCaches`), the caller's.
    LeagueEnded,
}

/// The kind of a slot, by its type word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A league's.
    League,
    /// A cup's.
    Cup,
    /// A tournament's.
    Tournament,
}

/// The kind of `buffer`'s slot.
pub(super) fn kind(buffer: &SlotBuffer) -> Kind {
    let [low, high, ..] = *buffer.image();
    match u16::from_le_bytes([low, high]) {
        CUP_SLOT => Kind::Cup,
        TOURNAMENT_SLOT => Kind::Tournament,
        _ => Kind::League,
    }
}

/// The slot `buffer` stored back into slot `slot` (the save's fields over it refreshed).
pub(super) fn store(
    state: &mut CareerState,
    (slot, mut buffer): (CareerSlot, SlotBuffer),
    (competition, tournament): (&RunningCompetition, &TournamentState),
) {
    buffer.store(competition, tournament);
    slot.store(state, &buffer);
}

/// The teams the career holds for a match day in a world of league phases `phases`, the results'
/// squads and loads the career's, their simulations on the view's phase the calendar set.
pub(super) fn ready<R: CareerLoads>(
    state: &CareerState,
    results: &mut R,
    (running, phases): (Running, &PhaseContests),
) -> Result<Held, MatchDayError> {
    let held = Held::new(state, running.career, phases);
    let counted = usize::from(state.scalars.num_selected_teams_inner);
    *results.squads_mut() = Squads {
        selected: state
            .teams
            .selected
            .iter()
            .take(counted)
            .map(MatchTeam::selected)
            .collect(),
        career: Some(state.club_team()?),
    };
    let owned = held.clone();
    results.set_loads(Box::new(move |bytes| owned.loaded(bytes)));
    // Upstream's simulation reads the view's phase the calendar set (`_viewRandomPhase`).
    results.set_view_phase(Some(state.scalars.view_random_phase));
    Ok(held)
}

/// The results' squads back into the career, their simulations on each competition's phase
/// again.
pub(super) fn put_back<R: CareerLoads>(
    state: &mut CareerState,
    results: &mut R,
) -> Result<(), MatchDayError> {
    let squads = results.squads_mut();
    for (record, team) in state.teams.selected.iter_mut().zip(&squads.selected) {
        record.copy_from_slice(team.image());
    }
    if let Some(club) = squads.career.clone() {
        state.set_club(&club)?;
    }
    results.set_view_phase(None);
    Ok(())
}

/// The controls of the team of identity `identity` (upstream `diy_resolve_team`: below 0 the
/// career club's).
fn controls(state: &CareerState, identity: i32) -> Result<u8, MatchDayError> {
    match usize::try_from(identity) {
        Ok(index) => state
            .teams
            .selected
            .get(index)
            .map(|record| record[CONTROLS_AT])
            .ok_or(MatchDayError::Team(identity)),
        Err(_) => Ok(state.club[CONTROLS_AT]),
    }
}

/// Whether both `sides` are the computer's.
fn computers(state: &CareerState, sides: [i32; 2]) -> Result<bool, MatchDayError> {
    for identity in sides {
        if controls(state, identity)? != COMPUTER {
            return Ok(false);
        }
    }
    Ok(true)
}

/// One match more, refused past [`MOST_MATCHES`].
fn counted(matches: &mut usize) -> Result<(), MatchDayError> {
    *matches += 1;
    if *matches > MOST_MATCHES {
        return Err(MatchDayError::Endless);
    }
    Ok(())
}

/// Whether the tournament's current stage is a league's (its slot's format).
pub(super) fn league_stage(tournament: &TournamentState) -> Result<bool, MatchDayError> {
    let current = tournament.round_complete();
    let stage = usize::try_from(current)
        .ok()
        .filter(|&stage| TournamentState::has_slot(stage))
        .ok_or(MatchDayError::NoStage(current))?;
    Ok(tournament.slot_is_league_format(stage) != 0)
}

/// The rows' sides of a league's standings.
fn row_sides(competition: &RunningCompetition, (home, away): (usize, usize)) -> [i32; 2] {
    [competition.row(home).team, competition.row(away).team]
}

/// A match day's playing: the competition under way, its tournament's state.
pub(super) type Playing<'p> = (&'p mut RunningCompetition, &'p mut TournamentState);

impl<R: CareerLoads> Day<'_, '_, R> {
    /// A league's fixtures of the computer's teams simulated (`Career_AutoSimulateLeagueFixturesUntilHumanTeam`):
    /// a split's day without the career club played to its end ([`day_left`]; the calendar's
    /// days its freeze tells again written, [`split_days`]), then stopped; a league phase's
    /// draw all played ([`all_played`]), stopped; otherwise each next fixture ([`fixture`]) of
    /// two computer's teams, up to one of a team the player controls.
    fn league_until_club(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): Playing<'_>,
    ) -> Result<(), MatchDayError> {
        let mut matches = 0;
        loop {
            let left = day_left(
                competition,
                self.play.splits,
                &mut state.world.split,
                self.held,
            )?;
            if let Some(days) = state.world.split.calendar.take() {
                split_days(state, &days)?;
            }
            if let Some(left) = left {
                let mut rest = true;
                for &rows in &left {
                    if !computers(state, row_sides(competition, rows))? {
                        rest = false;
                        break;
                    }
                }
                if rest {
                    loop {
                        counted(&mut matches)?;
                        self.play_fixture(
                            state,
                            (&mut *competition, &mut *tournament),
                            (Selector::Result, false, &mut Simulated),
                        )?;
                        if competition.league_current_slot() != 0 {
                            return Ok(());
                        }
                    }
                }
            }
            // A league phase with its draw played: no fixture left to look for (the engine's
            // own pairing past it gives a club against itself, then a row past the table).
            if all_played(competition, self.play.phases) {
                return Ok(());
            }
            let schedule = self.schedule(competition);
            let rules = LeagueRules {
                schedule: schedule.as_ref(),
                splits: self.play.splits,
                phases: self.play.phases,
            };
            let next = with_split(state, |split, state| {
                fixture(
                    competition,
                    (&rules, tournament.comp_id()),
                    &mut Components {
                        split,
                        phase: &mut StateHost::new(&mut *self.play.host, state),
                    },
                    self.held,
                )
            })?;
            if !computers(state, row_sides(competition, (next.home(), next.away())))? {
                return Ok(());
            }
            counted(&mut matches)?;
            self.play_fixture(
                state,
                (&mut *competition, &mut *tournament),
                (Selector::Result, false, &mut Simulated),
            )?;
        }
    }

    /// A cup's matches of the computer's teams simulated (`Career_AutoSimulateCupMatchesUntilHumanTeam`):
    /// each next match ([`cup_fixture`]) of two computer's teams, up to one of a team the player
    /// controls or the round's end.
    pub(super) fn cup_until_club(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): Playing<'_>,
    ) -> Result<(), MatchDayError> {
        let mut matches = 0;
        loop {
            let next = cup_fixture(competition)?;
            if !computers(state, [next.home, next.away])? {
                return Ok(());
            }
            counted(&mut matches)?;
            self.play_cup_fixture(
                state,
                (&mut *competition, &mut *tournament),
                (Selector::Result, false, &mut Simulated),
            )?;
            if competition.round_complete() != 0 {
                return Ok(());
            }
        }
    }

    /// A league's fixtures simulated after the club's match (`Career_AutoPlayOrSimulateLeagueFixtureLoop`):
    /// up to a day's end once the club's match is processed.
    pub(super) fn league_on(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): Playing<'_>,
    ) -> Result<(), MatchDayError> {
        let mut matches = 0;
        while competition.league_current_slot() == 0
            || state.scalars.career_slot_processing_in_progress == 0
        {
            counted(&mut matches)?;
            self.play_fixture(
                state,
                (&mut *competition, &mut *tournament),
                (Selector::Result, false, &mut Simulated),
            )?;
        }
        Ok(())
    }

    /// A cup's matches simulated after the club's match (`Career_AutoPlayCupMatchAndAdvanceLoop`):
    /// up to the round's end once the club's match is processed, its next round then arranged
    /// ([`Day::next_round`]).
    pub(super) fn cup_on(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): Playing<'_>,
    ) -> Result<(), MatchDayError> {
        let mut matches = 0;
        while competition.round_complete() == 0
            || state.scalars.career_slot_processing_in_progress == 0
        {
            counted(&mut matches)?;
            self.play_cup_fixture(
                state,
                (&mut *competition, &mut *tournament),
                (Selector::Result, false, &mut Simulated),
            )?;
        }
        self.next_round(state, (competition, tournament))
    }

    /// The cup's next round arranged in a career (`DIY_UpdateCompetitionProgress`): nothing once
    /// it is finished; [`next_round`], then, the career not loaded, its round to come in the
    /// calendar ([`record_bracket`]).
    pub(super) fn next_round(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): (&mut RunningCompetition, &TournamentState),
    ) -> Result<(), MatchDayError> {
        if competition.competition_finished() != 0 {
            return Ok(());
        }
        let copy_id = tournament.comp_id();
        next_round(
            competition,
            &mut StateHooks::new(&mut *self.play.hooks, state, copy_id),
        )?;
        if state.scalars.career_loaded_flag == 0 {
            record_bracket(state, competition, tournament)?;
        }
        Ok(())
    }

    /// A tournament's stage after the club's match
    /// (`Career_UpdateHybridCompetitionProgressAndMaybeAdvanceSlot`): a league's stage's
    /// fixtures ([`Day::league_on`]), its match's state the tournament's, its next stage once
    /// its cycles are done; a knockout stage's matches ([`Day::cup_on`]), its match's state and
    /// iterator the tournament's, its next stage once it is finished ([`Day::next_stage`]).
    pub(super) fn stage_on(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): Playing<'_>,
    ) -> Result<(), MatchDayError> {
        let league = league_stage(tournament)?;
        if league {
            self.league_on(state, (&mut *competition, &mut *tournament))?;
        } else {
            self.cup_on(state, (&mut *competition, &mut *tournament))?;
        }
        tournament.set_match_started(competition.match_started());
        tournament.set_career_team_involved(competition.career_team_involved());
        tournament.set_result_code(competition.result_code());
        let ended = if league {
            competition.min_substitutes() == 0
        } else {
            tournament.set_has_groups(competition.round_iterator());
            competition.competition_finished() != 0
        };
        if ended {
            self.next_stage(state, (competition, tournament))?;
        }
        Ok(())
    }

    /// The tournament's next stage in a career (`DIY_AdvanceToNextCompetitionSlot`): [`next_stage`];
    /// a stage loaded and the career not loaded, its matches to come in the calendar
    /// (`DIY_PostLoadCompetitionDispatch`: a knockout's round, [`record_bracket`]; a league's
    /// fixtures, [`record_league`], its progress reset after, [`reset_progress`]).
    pub(super) fn next_stage(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): Playing<'_>,
    ) -> Result<(), MatchDayError> {
        let held = self.held;
        let advance = next_stage(
            tournament,
            competition,
            &self.play.stages,
            |bytes| held.loaded(bytes),
            held,
            &mut StateHost::new(&mut *self.play.host, state),
            self.rng,
        )?;
        match advance {
            Advance::Over | Advance::Ended => return Ok(()),
            // Upstream's stage load sets the view's phase the stage's.
            Advance::Loaded => follow_competition_phase(state, competition, self.results),
        }
        if state.scalars.career_loaded_flag != 0 || tournament.current_round_index() != 0 {
            return Ok(());
        }
        if league_stage(tournament)? {
            let schedule = self.schedule(competition);
            let rules = LeagueRules {
                schedule: schedule.as_ref(),
                splits: self.play.splits,
                phases: self.play.phases,
            };
            let friendly = (self.play.friendly)(competition);
            record_league(
                state,
                (competition, tournament),
                (&rules, &mut *self.play.host, held),
                friendly,
            )?;
            reset_progress(competition);
        } else {
            record_bracket(state, competition, tournament)?;
        }
        Ok(())
    }
}

/// The calendar's current slot's matches simulated up to the club's
/// (`Career_ProcessCurrentCompetitionSlotForMatch`): the slot loaded, the career's teams the
/// results'; a cup's matches of the computer's teams to one of a team the player controls or
/// its round's end, a league's fixtures likewise (a split's day without the career club to its
/// end), a tournament's by its stage's format (`Career_AutoSimulatePendingMatchUntilHumanTeam`);
/// the squads back into the career, the slot stored.
///
/// # Errors
///
/// [`MatchDayError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn simulate_until_club<R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    (play, records): (&mut DayPlay<'_>, &mut dyn ClubRecords),
    (results, flags): (&mut R, DayFlags),
    rng: &mut Rng,
) -> Result<(), MatchDayError> {
    let slot = current_slot(state)?;
    let buffer = slot.buffer(state)?;
    buffer.load(competition, tournament);
    let held = ready(state, results, (flags.running, play.phases))?;
    let mut day = Day {
        play: &mut *play,
        records: &mut *records,
        results: &mut *results,
        flags,
        held: &held,
        rng,
    };
    let playing = (&mut *competition, &mut *tournament);
    let played = match kind(&buffer) {
        Kind::Cup => day.cup_until_club(state, playing),
        Kind::Tournament => match league_stage(playing.1) {
            Ok(true) => day.league_until_club(state, playing),
            Ok(false) => day.cup_until_club(state, playing),
            Err(error) => Err(error),
        },
        Kind::League => day.league_until_club(state, playing),
    };
    put_back(state, results)?;
    played?;
    store(state, (slot, buffer), (competition, tournament));
    Ok(())
}

/// A sacked manager's slot played to its end (`Career_AutoAdvanceCompetitionAndPersistSlotState`):
/// slot `slot` loaded, the career's teams the results' (an advance of the career running: the
/// held teams the advance's); a competition of no sane state (its teams none or past a league
/// phase's 36, its round's matches none or past 32, a league's row's team past the selection's
/// records or a megabyte before them, as upstream's guard reads them) left as it is; else a
/// cup's matches advanced ([`advance_cup`]), a tournament's stages ([`advance_stages`]), a
/// league's fixtures ([`advance_league`]); the squads back into the career, the slot stored.
///
/// # Errors
///
/// [`MatchDayError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn advance_slot<R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    (slot, play): (CareerSlot, &mut DayPlay<'_>),
    (results, game, show): (&mut R, Game, Show<'_>),
    rng: &mut Rng,
) -> Result<(), MatchDayError> {
    let buffer = slot.buffer(state)?;
    buffer.load(competition, tournament);
    let kind = kind(&buffer);
    if !sane(competition, kind) {
        store(state, (slot, buffer), (competition, tournament));
        return Ok(());
    }
    let running = Running {
        career: true,
        ..Running::default()
    };
    let held = ready(state, results, (running, play.phases))?;
    let advanced = {
        let loader = |bytes: TeamBytes| held.loaded(bytes);
        let mut advance = Play {
            schedule: play.schedule,
            splits: play.splits,
            phases: play.phases,
            host: &mut *play.host,
            names: &held,
            teams: &loader,
            hooks: &mut *play.hooks,
            stages: play.stages,
            wages: play.wages,
        };
        let playing = (&mut *competition, &mut *tournament);
        let flags = (running, game, show);
        match kind {
            Kind::Cup => advance_cup(state, playing, (&mut advance, results), flags, rng),
            Kind::Tournament => advance_stages(state, playing, (&mut advance, results), flags, rng),
            Kind::League => advance_league(state, playing, (&mut advance, results), flags, rng),
        }
    };
    put_back(state, results)?;
    advanced?;
    store(state, (slot, buffer), (competition, tournament));
    Ok(())
}

/// Whether the competition under way is of a state upstream's guard advances
/// (`Career_AutoAdvanceCompetitionAndPersistSlotState`'s): its teams 1 to a league phase's, its
/// round's matches 1 to 32; a league's rows' teams within the guard's offsets.
fn sane(competition: &RunningCompetition, kind: Kind) -> bool {
    let teams = competition.num_teams();
    let round = competition.total_matches_in_round();
    if teams <= 0 || usize::from(teams.cast_unsigned()) > PHASE_CLUBS {
        return false;
    }
    if round <= 0 || round > MOST_ROUND_MATCHES {
        return false;
    }
    match kind {
        Kind::League => (0..usize::from(teams.cast_unsigned()))
            .take(STANDINGS_ROWS)
            .all(|row| (LEAST_TEAM_OFFSET..=MOST_TEAM_OFFSET).contains(&competition.row(row).team)),
        Kind::Cup | Kind::Tournament => true,
    }
}

/// A league's round's matches upstream's guard advances at most.
const MOST_ROUND_MATCHES: i16 = 32;

/// A league row's team offset upstream's guard takes at most: 64 records of 684 bytes past the
/// selection (`64 * 684`; the row's word is an offset there).
const MOST_TEAM_OFFSET: i32 = 43_776;

/// A league row's team offset upstream's guard takes at least: a megabyte before the selection
/// (`-1 * 1024 * 1024`).
const LEAST_TEAM_OFFSET: i32 = -1_048_576;

/// The calendar's current slot's matches after the club's
/// (`Career_ProcessCurrentCompetitionSlotAfterMatch`): refused while a slot's processing runs
/// (upstream's halt 0x3490); the slot loaded, the career's teams the results'; a cup's matches
/// to its round's end ([`Day::cup_on`]), a tournament's stage's ([`Day::stage_on`]), a league's
/// fixtures to the day's end ([`Day::league_on`]); the squads back into the career, the slot
/// stored. A league's slot of no id whose cycles are done ends the league: the play-offs'
/// caches to rebuild, unless a world's competition holds their slot.
///
/// # Errors
///
/// [`MatchDayError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn play_after_match<R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): Playing<'_>,
    (play, records): (&mut DayPlay<'_>, &mut dyn ClubRecords),
    (results, flags): (&mut R, DayFlags),
    rng: &mut Rng,
) -> Result<AfterMatch, MatchDayError> {
    if state.scalars.career_slot_processing_in_progress != 0 {
        return Err(MatchDayError::Halt(PROCESSING));
    }
    let slot = current_slot(state)?;
    let buffer = slot.buffer(state)?;
    buffer.load(competition, tournament);
    let held = ready(state, results, (flags.running, play.phases))?;
    let mut day = Day {
        play: &mut *play,
        records: &mut *records,
        results: &mut *results,
        flags,
        held: &held,
        rng,
    };
    let playing = (&mut *competition, &mut *tournament);
    let slot_kind = kind(&buffer);
    let played = match slot_kind {
        Kind::Cup => day.cup_on(state, playing),
        Kind::Tournament => day.stage_on(state, playing),
        Kind::League => day.league_on(state, playing),
    };
    put_back(state, results)?;
    played?;
    store(state, (slot, buffer), (competition, tournament));
    let ended = match slot_kind {
        Kind::Cup | Kind::Tournament => false,
        Kind::League => {
            u16::from_le_bytes([competition.comp_slot(), competition.slot_id()]) == 0
                && competition.min_substitutes() == 0
        }
    };
    Ok(if ended {
        AfterMatch::LeagueEnded
    } else {
        AfterMatch::Played
    })
}

#[cfg(test)]
pub(super) mod tests {
    use openswos_team_resource::TeamControls;

    use super::super::{DECIDED, DayMatch, PLAYED};
    use super::*;
    use crate::career::auto_advance::tests::{
        HomeWins, NO_PHASES, Quiet, TWO_KNOCKOUTS_TEAMS, schedules, started, two_knockouts,
    };
    use crate::career::calendar::{KEY_CACHE_LEN, build};
    use crate::career::cup_record::HeardMatch;
    use crate::career::from_record::Loads;
    use crate::career::match_form::Score as FormScore;
    use crate::career::params::CareerParams;
    use crate::career::roster::tests::career;
    use crate::competition::cup::NoComponents;
    use crate::competition::cup::play_tests::{ONE_LEG, started as cup_of};
    use crate::competition::league::PlayError;
    use crate::competition::league::split::SplitState;
    use crate::competition::league_phase::Format;
    use crate::competition::schedule::Schedules;
    use crate::competition::slot::SLOT_LEN;
    use crate::competition::tournament::ResetNames;
    use crate::sim::{RECORD_LEN, Squads};

    /// The league of four's selected teams (its fourth the club), its days.
    pub(in crate::career::match_day) const LEAGUE_SELECTED: u8 = 3;

    /// See [`LEAGUE_SELECTED`].
    pub(in crate::career::match_day) const LEAGUE_DAYS: usize = 6;

    /// The tests' cup's teams, its player's.
    pub(in crate::career::match_day) const CUP_TEAMS: u8 = 8;

    /// See [`CUP_TEAMS`].
    pub(in crate::career::match_day) const PLAYER: i32 = 1;

    /// The career club's identity.
    const CLUB: i32 = -1;

    /// A slot's tournament's type word.
    const TOURNAMENT: i16 = 2;

    /// A tournament's iterator before its stage's is kept.
    const STALE_ITERATOR: i16 = 7;

    impl CareerLoads for HomeWins {
        fn set_loads(&mut self, _: Loads) {}
    }

    /// Results simulating none, the view's phases set on them recorded.
    struct PhasesSet {
        /// The squads.
        squads: Squads,
        /// The phases set, in turn.
        set: Vec<Option<u8>>,
    }

    impl crate::competition::results::MatchResults for PhasesSet {
        fn normal_time(
            &mut self,
            _: &RunningCompetition,
            _: crate::competition::results::Sides,
            _: &crate::competition::results::MatchSetup,
            _: &mut Rng,
        ) -> Result<crate::competition::table::Score, crate::sim::SimError> {
            panic!("no match");
        }

        fn extra_time(
            &mut self,
            _: crate::competition::results::Sides,
            _: &mut Rng,
        ) -> Result<crate::competition::table::Score, crate::sim::SimError> {
            panic!("no match");
        }

        fn penalties(
            &mut self,
            _: crate::competition::results::Sides,
            _: &mut Rng,
        ) -> Result<crate::competition::table::Score, crate::sim::SimError> {
            panic!("no match");
        }
    }

    impl crate::played::selector::CachePlayed for PhasesSet {
        fn cache_played(&mut self, _played: crate::competition::results::Played) {
            panic!("no match played here");
        }
    }

    impl crate::career::auto_advance::CareerSquads for PhasesSet {
        fn squads_mut(&mut self) -> &mut Squads {
            &mut self.squads
        }

        fn scorers(&self) -> [[u8; crate::sim::CAREER_LINE_UP]; 2] {
            [[0; crate::sim::CAREER_LINE_UP]; 2]
        }

        fn set_view_phase(&mut self, phase: Option<u8>) {
            self.set.push(phase);
        }
    }

    impl CareerLoads for PhasesSet {
        fn set_loads(&mut self, _: Loads) {}
    }

    #[test]
    fn a_slot_s_day_simulates_on_the_calendar_s_phase_then_each_competition_s() {
        /// The calendar's phase of the fixture's day.
        const PHASE: u8 = 7;
        let mut state = career();
        state.scalars.view_random_phase = PHASE;
        let mut results = PhasesSet {
            squads: Squads {
                selected: Vec::new(),
                career: None,
            },
            set: Vec::new(),
        };
        ready(&state, &mut results, (Running::default(), NO_PHASES)).expect("ready");
        put_back(&mut state, &mut results).expect("put back");
        assert_eq!(results.set, [Some(PHASE), None]);
    }

    /// The club's records counted, none kept; the matches heard before them counted.
    pub(in crate::career::match_day) struct Counted(
        pub(in crate::career::match_day) usize,
        pub(in crate::career::match_day) usize,
    );

    impl ClubRecords for Counted {
        fn match_heard(
            &mut self,
            state: &CareerState,
            _: &RunningCompetition,
            game: &DayMatch,
        ) -> Result<(), MatchDayError> {
            game.heard(state)?;
            assert_eq!(self.1, self.0, "each match heard before its records");
            self.1 += 1;
            Ok(())
        }

        fn after_result(
            &mut self,
            _: &mut CareerState,
            _: (&RunningCompetition, &TournamentState),
            _: ([i32; 2], &FormScore<'_>, u8),
            _: Running,
            _: &mut Rng,
        ) -> Result<(), MatchDayError> {
            self.0 += 1;
            Ok(())
        }
    }

    /// Selected team `[0, ordinal]` of `controls`.
    pub(in crate::career::match_day) fn record(
        ordinal: u8,
        controls: TeamControls,
    ) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[1] = ordinal;
        record[CONTROLS_AT] = controls as u8;
        record
    }

    /// The career of `count` selected teams `[0, n]`, the computer's but `player`, the club's
    /// controls `club`; `competition` in slot `slot` (its slot byte the slot's), its calendar
    /// built, a career's.
    pub(in crate::career::match_day) fn career_of(
        (competition, tournament): (&mut RunningCompetition, Option<&TournamentState>),
        slot: CareerSlot,
        (count, player, club): (u8, Option<i32>, TeamControls),
    ) -> CareerState {
        let mut state = career();
        state.teams.selected = (0..count)
            .map(|ordinal| {
                let controls = if player == Some(i32::from(ordinal)) {
                    TeamControls::PlayerCoach
                } else {
                    TeamControls::Computer
                };
                record(ordinal, controls)
            })
            .collect();
        state.scalars.num_selected_teams_inner = u16::from(count);
        // No menus' current team.
        state.scalars.current_team_number = u16::MAX;
        state.club[CONTROLS_AT] = club as u8;
        state.scalars.team_selection_key_cache = vec![0; KEY_CACHE_LEN];
        let byte = match slot {
            CareerSlot::Primary => 0,
            CareerSlot::Secondary => 1,
            CareerSlot::Tertiary => 2,
            CareerSlot::EuroCups => 3,
            CareerSlot::Diy => 4,
        };
        competition.set_comp_slot(byte);
        let mut image = [0; SLOT_LEN];
        if let Some(tournament) = tournament {
            image[..2].copy_from_slice(&TOURNAMENT.to_le_bytes());
            let mut buffer = SlotBuffer::from_image(&image);
            buffer.store(competition, tournament);
            slot.store(&mut state, &buffer);
            state.scalars.team_selection_key_cache[0] = byte;
            state.scalars.team_selection_key_cache_count = 1;
            return state;
        }
        let mut buffer = SlotBuffer::from_image(&image);
        buffer.store(competition, &TournamentState::default());
        slot.store(&mut state, &buffer);
        build(&mut state, &buffer, (Game::Career, &[])).expect("the calendar");
        state
    }

    /// What runs on a match day: nothing, a career's game.
    pub(in crate::career) fn flags() -> DayFlags {
        DayFlags {
            running: Running::default(),
            game: Game::Career,
        }
    }

    /// `call` on a day's play of the league of four's round robin, the club's records counted.
    pub(in crate::career::match_day) fn on_day<T>(
        call: impl FnOnce(&mut DayPlay<'_>, &mut Counted, &mut HomeWins) -> T,
    ) -> (T, usize) {
        let mut results = HomeWins(Squads {
            selected: Vec::new(),
            career: None,
        });
        on_day_with(&mut results, call)
    }

    /// [`on_day`] of results `results`.
    pub(in crate::career::match_day) fn on_day_with<R, T>(
        results: &mut R,
        call: impl FnOnce(&mut DayPlay<'_>, &mut Counted, &mut R) -> T,
    ) -> (T, usize) {
        on_day_in(NO_PHASES, results, call)
    }

    /// [`on_day_with`] in a world whose league phases are `phases`.
    fn on_day_in<R, T>(
        phases: &PhaseContests,
        results: &mut R,
        call: impl FnOnce(&mut DayPlay<'_>, &mut Counted, &mut R) -> T,
    ) -> (T, usize) {
        let schedules: Schedules = schedules();
        let schedule = |size: u8| schedules.of_size(size).cloned();
        let mut host = Quiet;
        let mut hooks = NoComponents;
        let none = |_: &RunningCompetition| false;
        let mut play = DayPlay {
            schedule: &schedule,
            splits: &[],
            phases,
            host: &mut host,
            hooks: &mut hooks,
            stages: StageRules {
                reset_names: ResetNames {
                    tournament: &[],
                    league: &[],
                    cup: &[],
                },
                own_draw: None,
                splits: &[],
                phases,
            },
            wages: &CareerParams::default(),
            friendly: &none,
            tour: &none,
        };
        let mut counted = Counted(0, 0);
        let outcome = call(&mut play, &mut counted, results);
        assert_eq!(counted.1, counted.0);
        (outcome, counted.0)
    }

    /// The games the league's rows played.
    pub(in crate::career) fn games(competition: &RunningCompetition) -> Vec<u16> {
        (0..4).map(|row| competition.row(row).line.played).collect()
    }

    /// The row of `identity`.
    pub(in crate::career::match_day) fn row_of(
        competition: &RunningCompetition,
        identity: i32,
    ) -> usize {
        (0..4)
            .find(|&row| competition.row(row).team == identity)
            .expect("its row")
    }

    #[test]
    fn the_calendar_s_entry_names_its_slot() {
        let mut competition = started();
        let mut state = career_of(
            (&mut competition, None),
            CareerSlot::Primary,
            (LEAGUE_SELECTED, None, TeamControls::PlayerCoach),
        );
        assert_eq!(current_slot(&state), Ok(CareerSlot::Primary));
        state.scalars.team_selection_key_cache[0] = 5;
        assert_eq!(
            current_slot(&state),
            Err(MatchDayError::Slot(
                crate::career::slots::SlotError::NoSlot(5)
            ))
        );
        state.scalars.team_selection_key_cache_offset = u16::MAX;
        assert_eq!(
            current_slot(&state),
            Err(MatchDayError::Calendar(CalendarError::Past))
        );
    }

    #[test]
    fn a_heard_match_s_sides_are_the_club_s_and_the_selected_teams_words() {
        let mut competition = started();
        let mut state = career_of(
            (&mut competition, None),
            CareerSlot::Primary,
            (LEAGUE_SELECTED, None, TeamControls::PlayerCoach),
        );
        state.club[..2].copy_from_slice(&[0x0B, 0x01]);
        let game = DayMatch {
            sides: [-1, 2],
            goals: [3, 1],
            flags: 0x82,
            penalties: [4, 5],
            league: false,
        };
        assert_eq!(
            game.heard(&state),
            Ok(HeardMatch {
                teams: [0x0B01, 0x0002],
                goals: [3, 1],
                flags: 0x82,
                penalties: [4, 5],
                league: false,
            })
        );
        let missing = DayMatch {
            sides: [9, -1],
            ..game
        };
        assert_eq!(missing.heard(&state), Err(MatchDayError::Team(9)));
    }

    #[test]
    fn a_league_s_computer_fixtures_are_simulated_up_to_the_club_s() {
        let mut competition = started();
        let mut state = career_of(
            (&mut competition, None),
            CareerSlot::Primary,
            (LEAGUE_SELECTED, None, TeamControls::PlayerCoach),
        );
        let (mut playing, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, records) = on_day(|play, counted, results| {
            simulate_until_club(
                &mut state,
                (&mut playing, &mut tournament),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        outcome.expect("simulated");
        let club = row_of(&playing, CLUB);
        assert_eq!(playing.row(club).line.played, 0, "the club's fixture left");
        let played: u16 = games(&playing).iter().sum();
        assert_eq!(usize::from(played), 2 * records, "each match recorded");
        assert_eq!(
            CareerSlot::Primary
                .buffer(&state)
                .expect("the slot")
                .competition(),
            playing,
            "the slot stored"
        );
        // The next fixture the club's.
        let schedules = schedules();
        let schedule = schedules.of_size(4).cloned();
        let rules = LeagueRules {
            schedule: schedule.as_ref(),
            splits: &[],
            phases: NO_PHASES,
        };
        let next = fixture(
            &mut playing,
            (&rules, 0),
            &mut Components {
                split: &mut SplitState::default(),
                phase: &mut Quiet,
            },
            &Held::new(&state, false, NO_PHASES),
        )
        .expect("the next fixture");
        assert!([next.home(), next.away()].contains(&club));
    }

    #[test]
    fn a_league_of_no_player_s_team_plays_to_its_season_s_end() {
        let mut competition = started();
        let mut state = career_of(
            (&mut competition, None),
            CareerSlot::Primary,
            (LEAGUE_SELECTED, None, TeamControls::Computer),
        );
        let (mut playing, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, records) = on_day(|play, counted, results| {
            simulate_until_club(
                &mut state,
                (&mut playing, &mut tournament),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert!(
            matches!(outcome, Err(MatchDayError::Play(PlayError::SeasonOver(_)))),
            "{outcome:?}"
        );
        assert_eq!(records, LEAGUE_DAYS * 2, "every fixture played");
    }

    #[test]
    fn a_league_phase_s_draw_all_played_leaves_no_fixture_to_simulate() {
        let mut competition = started();
        competition.set_match_pairs_per_round(2);
        competition.set_total_matches_in_round(18);
        competition.set_section_matches_progress(72);
        let phases = PhaseContests::new(vec![(competition.comp_id(), Format::FourPots)]);
        let mut state = career_of(
            (&mut competition, None),
            CareerSlot::Primary,
            (LEAGUE_SELECTED, None, TeamControls::Computer),
        );
        let (mut playing, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let mut results = HomeWins(Squads {
            selected: Vec::new(),
            career: None,
        });
        let (outcome, records) = on_day_in(&phases, &mut results, |play, counted, results| {
            simulate_until_club(
                &mut state,
                (&mut playing, &mut tournament),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert!(outcome.is_ok(), "{outcome:?}");
        assert_eq!(records, 0, "nothing left to simulate");
    }

    #[test]
    fn a_league_s_day_plays_on_after_the_club_s_match_to_its_end() {
        let mut competition = started();
        let mut state = career_of(
            (&mut competition, None),
            CareerSlot::Primary,
            (LEAGUE_SELECTED, None, TeamControls::PlayerCoach),
        );
        let (mut playing, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        for day in 0..LEAGUE_DAYS {
            let (outcome, records) = on_day(|play, counted, results| {
                play_after_match(
                    &mut state,
                    (&mut playing, &mut tournament),
                    (play, counted),
                    (results, flags()),
                    &mut Rng::default(),
                )
            });
            let expected = if day + 1 == LEAGUE_DAYS {
                AfterMatch::LeagueEnded
            } else {
                AfterMatch::Played
            };
            assert_eq!(outcome, Ok(expected), "day {day}");
            assert_eq!(records, 2, "the day's two matches");
            assert!(
                games(&playing)
                    .iter()
                    .all(|&games| usize::from(games) == day + 1),
                "day {day}: each club's match"
            );
            // The calendar's next day: none processing.
            state.scalars.career_slot_processing_in_progress = 0;
        }
    }

    #[test]
    fn a_match_s_processing_under_way_halts() {
        let mut competition = started();
        let mut state = career_of(
            (&mut competition, None),
            CareerSlot::Primary,
            (LEAGUE_SELECTED, None, TeamControls::PlayerCoach),
        );
        state.scalars.career_slot_processing_in_progress = 1;
        let before = state.clone();
        let (mut playing, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, _) = on_day(|play, counted, results| {
            play_after_match(
                &mut state,
                (&mut playing, &mut tournament),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Err(MatchDayError::Halt(PROCESSING)));
        assert_eq!(state, before);
    }

    /// The cup of eight in the career's cup's slot, its player team 1.
    pub(in crate::career) fn cup_career() -> CareerState {
        let mut competition = cup_of(8, [ONE_LEG; 6]);
        career_of(
            (&mut competition, None),
            CareerSlot::Secondary,
            (CUP_TEAMS, Some(PLAYER), TeamControls::PlayerCoach),
        )
    }

    #[test]
    fn a_cup_s_computer_ties_are_simulated_up_to_the_player_s() {
        let mut state = cup_career();
        let (mut playing, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, records) = on_day(|play, counted, results| {
            simulate_until_club(
                &mut state,
                (&mut playing, &mut tournament),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        outcome.expect("simulated");
        let next = cup_fixture(&playing).expect("the next tie");
        assert!(
            playing.round_complete() != 0 || [next.home, next.away].contains(&PLAYER),
            "the player's tie next"
        );
        assert_eq!(usize::from(playing.cup_current_match_index()), records);
    }

    #[test]
    fn a_cup_of_no_player_s_tie_simulates_to_its_round_s_end() {
        let mut competition = cup_of(8, [ONE_LEG; 6]);
        let mut state = career_of(
            (&mut competition, None),
            CareerSlot::Secondary,
            (CUP_TEAMS, None, TeamControls::PlayerCoach),
        );
        let (mut playing, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, records) = on_day(|play, counted, results| {
            simulate_until_club(
                &mut state,
                (&mut playing, &mut tournament),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(
            records,
            usize::from(CUP_TEAMS / 2),
            "the round's ties, once each"
        );
        assert_ne!(playing.round_complete(), 0);
    }

    #[test]
    fn a_cup_s_next_round_is_in_the_calendar_of_a_career_not_loaded() {
        for loaded in [false, true] {
            let mut state = cup_career();
            state.scalars.career_loaded_flag = u16::from(loaded);
            let buffer = CareerSlot::Secondary.buffer(&state).expect("the slot");
            let mut competition = buffer.competition();
            // The round played: the player's tie won (its home side's).
            competition.set_round_complete(1);
            for tie in 0..usize::from(CUP_TEAMS / 2) {
                competition.set_cup_round_result(tie, PLAYED | DECIDED);
            }
            let before = state.scalars.team_selection_key_cache.clone();
            let held = Held::new(&state, false, NO_PHASES);
            let ((), _) = on_day(|play, counted, results| {
                let mut day = Day {
                    play,
                    records: counted,
                    results,
                    flags: flags(),
                    held: &held,
                    rng: &mut Rng::default(),
                };
                day.next_round(&mut state, (&mut competition, &TournamentState::default()))
                    .expect("the next round");
            });
            assert_eq!(competition.current_round_index(), 1);
            let recorded = state.scalars.team_selection_key_cache != before;
            assert_eq!(recorded, !loaded, "loaded {loaded}");
        }
    }

    #[test]
    fn a_cup_s_round_plays_on_after_the_player_s_tie_its_next_round_in_the_calendar() {
        let mut state = cup_career();
        let (mut playing, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let (outcome, records) = on_day(|play, counted, results| {
            play_after_match(
                &mut state,
                (&mut playing, &mut tournament),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Ok(AfterMatch::Played));
        assert_eq!(records, usize::from(CUP_TEAMS / 2), "the round's ties");
        assert_eq!(playing.current_round_index(), 1, "the next round arranged");
        assert_eq!(
            state.scalars.view_random_phase,
            playing.view_random_phase(),
            "the view's phase the next round's"
        );
    }

    #[test]
    fn a_tournament_s_stage_past_its_state_is_refused() {
        let mut competition = cup_of(8, [ONE_LEG; 6]);
        let mut tournament = TournamentState::default();
        tournament.set_competition_type(TOURNAMENT);
        tournament.set_round_complete(-1);
        let mut state = career_of(
            (&mut competition, Some(&tournament)),
            CareerSlot::EuroCups,
            (CUP_TEAMS, Some(PLAYER), TeamControls::PlayerCoach),
        );
        let (mut playing, mut stage) = (RunningCompetition::default(), TournamentState::default());
        let (outcome, _) = on_day(|play, counted, results| {
            simulate_until_club(
                &mut state,
                (&mut playing, &mut stage),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Err(MatchDayError::NoStage(-1)));
    }

    #[test]
    fn a_tournament_s_last_knockout_ends_it_after_the_player_s_tie() {
        let mut competition = cup_of(2, [ONE_LEG; 6]);
        competition.set_has_groups(2);
        let mut tournament = TournamentState::default();
        tournament.set_competition_type(TOURNAMENT);
        tournament.set_total_matches_in_round(1);
        tournament.set_has_groups(STALE_ITERATOR);
        let mut state = career_of(
            (&mut competition, Some(&tournament)),
            CareerSlot::EuroCups,
            (2, Some(PLAYER), TeamControls::PlayerCoach),
        );
        let (mut playing, mut stage) = (RunningCompetition::default(), TournamentState::default());
        let (outcome, records) = on_day(|play, counted, results| {
            play_after_match(
                &mut state,
                (&mut playing, &mut stage),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Ok(AfterMatch::Played));
        assert_eq!(records, 1, "the final");
        assert_ne!(playing.competition_finished(), 0, "the cup finished");
        assert_eq!(
            stage.has_groups(),
            playing.round_iterator(),
            "its iterator kept"
        );
        assert_eq!(
            stage.result_code(),
            playing.result_code(),
            "its result kept"
        );
        assert_eq!(stage.current_round_index(), 1, "the tournament ended");
    }

    #[test]
    fn a_tournament_s_next_stage_after_the_club_s_match_sets_the_view_s_phase_its_own() {
        /// The view's phase before.
        const STALE_PHASE: u8 = 0xEE;
        /// The first stage's last tie.
        const LAST_TIE: u16 = 1;
        /// A career's calendar entry's bytes (its header's 10, one match's 12), its stride's
        /// offset, its round's.
        const ENTRY_LEN: u16 = 22;
        /// See [`ENTRY_LEN`].
        const STRIDE_AT: usize = 2;
        /// See [`ENTRY_LEN`].
        const ROUND_AT: usize = 7;
        /// The European cups' slot's byte.
        const EUROPEAN_SLOT: u8 = 3;
        /// The second stage's index.
        const SECOND_STAGE: u8 = 1;
        let (mut tournament, mut competition) = two_knockouts();
        tournament.set_comp_slot(EUROPEAN_SLOT);
        // The player's the last tie's home side (its match processed, the round complete).
        competition.set_cup_current_match_index(LAST_TIE);
        let player = cup_fixture(&competition).expect("the last tie").home;
        competition.set_cup_current_match_index(0);
        let mut state = career_of(
            (&mut competition, Some(&tournament)),
            CareerSlot::EuroCups,
            (TWO_KNOCKOUTS_TEAMS, Some(player), TeamControls::PlayerCoach),
        );
        // The calendar: the first stage's day (its current entry), then the second stage's.
        let cache = &mut state.scalars.team_selection_key_cache;
        let second = usize::from(ENTRY_LEN);
        cache[STRIDE_AT..STRIDE_AT + 2].copy_from_slice(&ENTRY_LEN.to_le_bytes());
        cache[second] = EUROPEAN_SLOT;
        cache[second + STRIDE_AT..second + STRIDE_AT + 2].copy_from_slice(&ENTRY_LEN.to_le_bytes());
        cache[second + ROUND_AT] = SECOND_STAGE;
        state.scalars.team_selection_key_cache_count = 2;
        state.scalars.view_random_phase = STALE_PHASE;
        let (mut playing, mut stage) = (RunningCompetition::default(), TournamentState::default());
        let (outcome, _) = on_day(|play, counted, results| {
            play_after_match(
                &mut state,
                (&mut playing, &mut stage),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Ok(AfterMatch::Played));
        assert_eq!(stage.round_complete(), 1, "the second stage loaded");
        assert_eq!(state.scalars.view_random_phase, playing.view_random_phase());
        assert_ne!(state.scalars.view_random_phase, STALE_PHASE);
    }

    #[test]
    fn a_tournament_s_knockout_stage_plays_as_a_cup_its_state_kept() {
        let mut competition = cup_of(8, [ONE_LEG; 6]);
        competition.set_has_groups(2);
        let mut tournament = TournamentState::default();
        tournament.set_competition_type(TOURNAMENT);
        tournament.set_total_matches_in_round(1);
        let mut state = career_of(
            (&mut competition, Some(&tournament)),
            CareerSlot::EuroCups,
            (CUP_TEAMS, Some(PLAYER), TeamControls::PlayerCoach),
        );
        let (mut playing, mut stage) = (RunningCompetition::default(), TournamentState::default());
        let (outcome, records) = on_day(|play, counted, results| {
            simulate_until_club(
                &mut state,
                (&mut playing, &mut stage),
                (play, counted),
                (results, flags()),
                &mut Rng::default(),
            )
        });
        outcome.expect("simulated");
        assert_eq!(usize::from(playing.cup_current_match_index()), records);
        let stored = CareerSlot::EuroCups.buffer(&state).expect("the slot");
        assert_eq!(stored.stage(), playing, "the stage stored");
        assert_eq!(stored.tournament(), stage, "the state stored");
    }
}
