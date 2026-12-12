//! A competition advanced from its record (docs/PLAN.md M7 #8g2; upstream src/career_status.c
//! `Career_AutoAdvanceCupCompetitionFromRecord`, `Career_AutoAdvanceLeagueCompetitionFromRecord`,
//! `Career_AutoAdvanceInternationalCompetitionFixtures`; src/match_sim.c `InitTeams`): a loaded
//! career's advance of a competition the season does not play for the club (a cup, a league's
//! tournament, an international competition's division), from its record: the second generator
//! saved and reseeded by the record and the season, the competition's teams selected
//! ([`select_teams`]), the career pool's settled players put on them, the competition started from
//! its record, its teams readied ([`init_teams`]), played to the calendar's phase or its end
//! ([`advance_cup`], [`advance_stages`], [`advance_league`]), the view's phase, the season and the
//! generator put back.
//!
//! The English cups' second records (`_englishCup_1`, `_englishLeagueCup_1`, which upstream
//! advances for the first ones) are the world's: the caller gives the record advanced.

use thiserror::Error;

use openswos_rng::{NothingSaved, Rng, SaveStackFull};
use openswos_team_resource::TeamControls;

use super::auto_advance::{
    AdvanceError, CareerSquads, Play, Running, Show, advance_cup, advance_league, advance_stages,
};
use super::match_stats::Game;
use super::pool::{self, PoolError};
use super::selection::{SelectionError, SelectionWorld, Spec, select_teams};
use super::state::{CareerState, CareerStateError, HeldTeam};
use super::state_hooks::{CareerCupHooks, CareerPhaseHost, StateHooks, StateHost};
use super::team_file::{TeamFiles, TeamReader};
use super::wages::ClubWages;
use openswos_competition::cup::{CupStart, StartError as CupStartError, start_cup};
use openswos_competition::league::split::Split;
use openswos_competition::league::{DivisionStart, StartError as LeagueStartError, start_division};
use openswos_competition::league_phase::PhaseContests;
use openswos_competition::national_cups::padded;
use openswos_competition::running::{RunningCompetition, TeamBytes};
use openswos_competition::schedule::{RoundRobin, Schedules};
use openswos_competition::start::LoadedTeam;
use openswos_competition::table::{TableTeams, TeamNumbers};
use openswos_competition::tournament::{
    OwnDraws, StartError as TournamentStartError, TournamentStart, TournamentState,
    start_tournament,
};
use openswos_competition::value::Prices;
use openswos_sim::{MatchTeam, RECORD_LEN, Simulation, Squads};
/// A team's players' values to compute again (`TEAM_VALUES_DIRTY`).
const VALUES_DIRTY: u8 = 1;

/// The players a selected team's readying clears (`teamInit(…, 15)`: its 16), the career
/// club's (`teamInit(&_careerTeam, 31)`: its 32).
const SELECTED_PLAYERS: usize = 16;

/// See [`SELECTED_PLAYERS`].
const CLUB_PLAYERS: usize = 32;

/// A team's match flags' bit its readying clears (`andWith0xFE &= 0xFE`).
const MATCH_FLAG: u8 = 0x01;

/// A player's position-and-face bits its readying clears: on loan (`PF_LOAN`), bit 2.
const ON_LOAN: u8 = 0x02;

/// See [`ON_LOAN`].
const BIT_2: u8 = 0x04;

/// A player's goals' columns (`goalStats[4]`).
const GOAL_COLUMNS: usize = 4;

/// None (`_selTeamNumber`'s 0xFFFF).
const NONE: u16 = u16::MAX;

/// `team` readied for a competition's matches (`teamInit`): its values to compute again, its
/// own goals none, its match flag cleared; each of its first `players`' cards and injuries none,
/// unless `kept` (the career club staying in its old club) his loan and his form none, his
/// position-and-face's bit 2 cleared, his goals none.
fn ready(team: &mut MatchTeam, players: usize, kept: bool) {
    team.set_values_dirty(VALUES_DIRTY);
    team.set_own_goals(0);
    team.set_match_flags(team.match_flags() & !MATCH_FLAG);
    for slot in 0..players {
        team.set_cards_injuries(slot, 0);
        if !kept {
            team.set_position_and_face(slot, team.position_and_face(slot) & !ON_LOAN);
            team.set_form(slot, 0);
        }
        team.set_position_and_face(slot, team.position_and_face(slot) & !BIT_2);
        for column in 0..GOAL_COLUMNS {
            team.set_goals(slot, column, 0);
        }
    }
}

/// The competition's teams readied (`InitTeams`): each selected team counted (`ready`), the
/// career club too (all its 32, its loans and forms kept while it stays in its old club) when
/// the career is not `loaded` and there is one.
///
/// # Errors
///
/// [`CareerStateError`] when the club's record does not make its team; the selected teams are
/// readied by then.
pub fn init_teams(state: &mut CareerState, loaded: bool) -> Result<(), CareerStateError> {
    let counted = usize::from(state.scalars.num_selected_teams_inner);
    for record in state.teams.selected.iter_mut().take(counted) {
        let mut team = MatchTeam::selected(record);
        ready(&mut team, SELECTED_PLAYERS, false);
        record.copy_from_slice(team.image());
    }
    if !loaded && state.scalars.sel_team_number != NONE {
        let mut club = state.club_team()?;
        ready(
            &mut club,
            CLUB_PLAYERS,
            state.scalars.staying_in_old_club != 0,
        );
        state.set_club(&club)?;
    }
    Ok(())
}

/// A team record's name's offset and length (`team.teamName[17]`).
const NAME_AT: usize = 5;

/// See [`NAME_AT`].
const NAME_LEN: usize = 17;

/// The career club's identity in a competition.
const CAREER_CLUB: i32 = -1;

/// The competition a record starts, as the world gives it.
#[derive(Debug, Clone, Copy)]
pub enum RecordStart<'a> {
    /// A cup's (`Career_AutoAdvanceCupCompetitionFromRecord`).
    Cup(&'a CupStart<'a>),
    /// A league's tournament (`Career_AutoAdvanceLeagueCompetitionFromRecord`).
    Tournament(&'a TournamentStart<'a>),
    /// An international competition's division
    /// (`Career_AutoAdvanceInternationalCompetitionFixtures`).
    Division(&'a DivisionStart<'a>),
}

/// A record advanced: its competition's start, its teams' spec, its id (its record's first
/// byte, the second generator's seed's high byte).
#[derive(Debug, Clone, Copy)]
pub struct FromRecord<'a> {
    /// Its competition's start.
    pub start: RecordStart<'a>,
    /// Its teams' spec.
    pub spec: Spec<'a>,
    /// Its id.
    pub comp_id: u8,
}

/// What a record's competition is played with: the team files, the selection's world, the
/// round robins (the world's, a league's groups' of a size), the world's splits and league
/// phases, a split's state, the phases' host, the cups' hooks.
pub struct RecordPlay<'a, F, S> {
    /// The team files.
    pub reader: &'a TeamReader<'a, F>,
    /// The selection's world.
    pub selection: &'a SelectionWorld<'a, S>,
    /// The world's round robins (a division's start).
    pub schedules: &'a Schedules,
    /// The round robin of a league's groups of a size.
    pub schedule: RoundRobin<'a>,
    /// The world's splits.
    pub splits: &'a [Split],
    /// The contests the world plays as league phases.
    pub phases: &'a PhaseContests,
    /// The world around a league phase.
    pub host: &'a mut dyn CareerPhaseHost,
    /// The world's knockout components.
    pub hooks: &'a mut dyn CareerCupHooks,
    /// The career club's players' wages.
    pub wages: &'a dyn ClubWages,
}

/// Why a record's competition cannot be advanced as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FromRecordError {
    /// The second generator's save stack.
    #[error(transparent)]
    SaveStack(#[from] SaveStackFull),
    /// The second generator's save stack holds no save.
    #[error(transparent)]
    Restore(#[from] NothingSaved),
    /// The teams' selection.
    #[error(transparent)]
    Selection(#[from] SelectionError),
    /// The career pool.
    #[error(transparent)]
    Pool(#[from] PoolError),
    /// A cup's start.
    #[error(transparent)]
    CupStart(#[from] CupStartError),
    /// A division's start.
    #[error(transparent)]
    DivisionStart(#[from] LeagueStartError),
    /// A tournament's start.
    #[error(transparent)]
    TournamentStart(#[from] TournamentStartError),
    /// The career's state.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// The advance.
    #[error(transparent)]
    Advance(#[from] AdvanceError),
}

/// The career's teams a competition reads (`VerifyTeamLoaded`): its cache's, by identity, as
/// the career held them once its teams were selected.
#[derive(Debug, Clone)]
pub(crate) struct Held {
    /// The career as it was.
    state: CareerState,
    /// Whether an automatic advance runs (the cache's).
    auto_advance: bool,
    /// The world's league phases (its clubs' coefficients' associations).
    phases: PhaseContests,
}

impl Held {
    /// The career's teams as `state` holds them now, an automatic advance running or not, in a
    /// world of league phases `phases`.
    pub(crate) fn new(state: &CareerState, auto_advance: bool, phases: &PhaseContests) -> Self {
        Self {
            state: state.clone(),
            auto_advance,
            phases: phases.clone(),
        }
    }

    /// The record of identity `identity`: a selected team's, the career club's.
    fn record(&self, identity: i32) -> Option<&[u8; RECORD_LEN]> {
        match usize::try_from(identity) {
            Ok(index) => self.state.held_record(HeldTeam::Selected(index)),
            Err(_) if identity == CAREER_CLUB => self.state.held_record(HeldTeam::Club),
            Err(_) => None,
        }
    }

    /// The team of number `bytes` as a competition loads it: its identity, its controls, its
    /// prices; none the cache holds not (the menus' current team among them).
    pub(crate) fn loaded(&self, bytes: TeamBytes) -> Option<LoadedTeam> {
        let identity = match self
            .state
            .cached_team(u16::from_be_bytes(bytes), self.auto_advance)?
        {
            HeldTeam::Selected(index) => i32::try_from(index).ok()?,
            HeldTeam::Club => CAREER_CLUB,
            HeldTeam::Current | HeldTeam::Tmd(_) | HeldTeam::File(_) => return None,
        };
        let record = self.record(identity)?;
        Some(LoadedTeam {
            identity,
            controls: TeamControls::try_from(record[CONTROLS_AT]).ok()?,
            prices: prices_of(record),
        })
    }
}

impl TableTeams for Held {
    fn name(&self, identity: i32) -> Option<Vec<u8>> {
        let name = &self.record(identity)?[NAME_AT..NAME_AT + NAME_LEN];
        Some(name.iter().copied().take_while(|&byte| byte != 0).collect())
    }

    fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
        let record = self.record(identity)?;
        Some(TeamNumbers {
            word: u16::from_be_bytes([record[0], record[1]]),
            global: MatchTeam::selected(record).global_number().cast_unsigned(),
        })
    }

    fn prices(&self, identity: i32) -> Option<Prices> {
        self.record(identity).map(prices_of)
    }

    fn coefficient(&self, word: u16) -> Option<u32> {
        self.phases
            .club_coefficient(&self.state.world.coefficients, word)
    }
}

/// A results' source whose squads and teams' loads are the career's: a competition the career
/// starts from its record loads its teams from the career's.
pub trait CareerLoads: CareerSquads {
    /// The competition's teams' loads from now on.
    fn set_loads(&mut self, loads: Loads);
}

/// The loads of a competition's teams by their numbers.
pub type Loads = Box<dyn Fn(TeamBytes) -> Option<LoadedTeam>>;

impl CareerLoads for Simulation<'_, Loads> {
    fn set_loads(&mut self, loads: Loads) {
        self.set_teams(loads);
    }
}

/// A team record's controls' offset (`team.teamControls`).
const CONTROLS_AT: usize = 4;

/// A team record's valued players' prices.
fn prices_of(record: &[u8; RECORD_LEN]) -> Prices {
    let team = MatchTeam::selected(record);
    std::array::from_fn(|slot| team.price(slot).cast_unsigned())
}

/// A loaded career's advance of a record's competition
/// (`Career_AutoAdvanceCupCompetitionFromRecord`, `…LeagueCompetitionFromRecord`,
/// `Career_AutoAdvanceInternationalCompetitionFixtures`): the career loaded, the key cache's end
/// marked unless the season's update or an international advance runs, the team file loaded
/// none; the second generator saved and reseeded by the record's id and the season (with the
/// session's seed); the competition's teams selected ([`select_teams`]) into its list, the
/// pool's settled players put on them; the competition started from its record; its teams
/// readied ([`init_teams`]), the results' squads theirs; played ([`advance_cup`],
/// [`advance_stages`], [`advance_league`]); the squads back into the career, the view's phase,
/// the season and the second generator put back, the career unloaded.
///
/// # Errors
///
/// [`FromRecordError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn advance_from_record<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (record, play): (&FromRecord<'_>, &mut RecordPlay<'_, F, S>),
    (results, running, game): (&mut R, Running, Game),
    show: Show<'_>,
    rng: &mut Rng,
) -> Result<(), FromRecordError> {
    state.scalars.career_loaded_flag = 1;
    if !running.season_update && !running.international {
        state.scalars.team_selection_key_cache_end = 1;
    }
    state.teams.file = None;
    rng.save_rand2_state()?;
    let (view, season) = (
        state.scalars.view_random_phase,
        state.scalars.season_playing,
    );
    rng.randomize2(
        u16::from_be_bytes([record.comp_id, season]),
        state.scalars.random_seed,
    );
    state.scalars.num_selected_teams_inner = 0;
    let selecting = super::selection::Selecting {
        game,
        loaded: true,
        auto_advance: running.career,
    };
    let numbers = select_teams(
        state,
        (play.reader, play.selection),
        record.spec,
        selecting,
        rng,
    )?;
    for (place, &team) in numbers.iter().enumerate() {
        let bytes = team.to_be_bytes();
        match record.start {
            RecordStart::Cup(_) => competition.set_cup_team(place, bytes),
            RecordStart::Tournament(_) => tournament.set_team(place, bytes),
            RecordStart::Division(_) => competition.set_league_team(place, bytes),
        }
    }
    if let Spec::WorldCup { cup, .. } = record.spec {
        padded(competition, cup);
    }
    pool::apply_settled(state, game)?;
    let held = Held::new(state, running.career, play.phases);
    {
        let loader = |bytes: TeamBytes| held.loaded(bytes);
        match record.start {
            RecordStart::Cup(start) => {
                let copy_id = tournament.comp_id();
                start_cup(
                    competition,
                    start,
                    loader,
                    &mut StateHooks::new(&mut *play.hooks, state, copy_id),
                    rng,
                )?;
            }
            RecordStart::Tournament(start) => start_tournament(
                tournament,
                competition,
                start,
                (loader, &held),
                &mut StateHost::new(&mut *play.host, state),
                rng,
            )?,
            RecordStart::Division(start) => {
                start_division(competition, start, play.schedules, play.splits, loader, rng)?;
            }
        }
    }
    init_teams(state, true)?;
    let counted = usize::from(state.scalars.num_selected_teams_inner);
    let squads = results.squads_mut();
    *squads = Squads {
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
    {
        let loader = |bytes: TeamBytes| held.loaded(bytes);
        let stages = match record.start {
            RecordStart::Tournament(start) => start.stage_rules(),
            RecordStart::Cup(_) | RecordStart::Division(_) => {
                const NO_DRAWS: &OwnDraws = &OwnDraws::none();
                openswos_competition::tournament::StageRules {
                    reset_names: openswos_competition::tournament::ResetNames {
                        tournament: &[],
                        league: &[],
                        cup: &[],
                    },
                    own_draws: NO_DRAWS,
                    splits: play.splits,
                    phases: play.phases,
                }
            }
        };
        let mut advance = Play {
            schedule: play.schedule,
            splits: play.splits,
            phases: play.phases,
            host: &mut *play.host,
            names: &held,
            teams: &loader,
            hooks: &mut *play.hooks,
            stages,
            wages: play.wages,
        };
        let playing = (&mut *competition, &mut *tournament);
        match record.start {
            RecordStart::Cup(_) => {
                advance_cup(
                    state,
                    playing,
                    (&mut advance, results),
                    (running, game, show),
                    rng,
                )?;
            }
            RecordStart::Tournament(_) => {
                advance_stages(
                    state,
                    playing,
                    (&mut advance, results),
                    (running, game, show),
                    rng,
                )?;
            }
            RecordStart::Division(_) => {
                // Faithful to the original: the division's start sets the view's phase its first
                // month's, which a split's start leaves as it moves the division's own phase to
                // its first day's week (LeagueSplit_Init): the first day's forms are the month's.
                results.set_view_phase(Some(playing.0.start_month().cast_unsigned()));
                advance_league(
                    state,
                    playing,
                    (&mut advance, results),
                    (running, game, show),
                    rng,
                )?;
                results.set_view_phase(None);
            }
        }
    }
    let squads = results.squads_mut();
    for (record, team) in state.teams.selected.iter_mut().zip(&squads.selected) {
        record.copy_from_slice(team.image());
    }
    if let Some(club) = squads.career.clone() {
        state.set_club(&club)?;
    }
    state.scalars.view_random_phase = view;
    state.scalars.season_playing = season;
    rng.restore_rand2_state()?;
    state.scalars.career_loaded_flag = 0;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::career;
    use openswos_sim::RECORD_LEN;

    /// A record all of `byte`.
    fn record(byte: u8) -> [u8; RECORD_LEN] {
        [byte; RECORD_LEN]
    }

    #[test]
    fn a_selected_team_s_players_are_readied() {
        let mut state = career();
        state.teams.selected = vec![record(0xFF), record(0xFF)].into();
        state.scalars.num_selected_teams_inner = 1;
        init_teams(&mut state, true).expect("readied");
        let team = MatchTeam::selected(&state.teams.selected[0]);
        assert_eq!(team.values_dirty(), VALUES_DIRTY);
        assert_eq!(team.own_goals(), 0);
        assert_eq!(team.match_flags(), 0xFE);
        assert_eq!(team.cards_injuries(0), 0);
        assert_eq!(team.form(15), 0);
        assert_eq!(team.position_and_face(15), !ON_LOAN & !BIT_2);
        assert_eq!(team.goals(15, 3), 0);
        // Past those counted: left.
        assert_eq!(state.teams.selected[1], record(0xFF));
    }

    #[test]
    fn the_club_s_players_are_readied_unless_loaded() {
        let mut state = career();
        state.teams.selected.clear();
        state.scalars.num_selected_teams_inner = 0;
        let mut club = state.club_team().expect("the club");
        for slot in 0..CLUB_PLAYERS {
            club.set_cards_injuries(slot, 1);
            club.set_form(slot, 1);
            club.set_position_and_face(slot, ON_LOAN | BIT_2);
        }
        state.set_club(&club).expect("set");
        let before = state.clone();
        init_teams(&mut state, true).expect("loaded");
        assert_eq!(state, before, "a loaded career's club left");
        state.scalars.staying_in_old_club = 1;
        init_teams(&mut state, false).expect("readied");
        let kept = state.club_team().expect("the club");
        assert_eq!(kept.cards_injuries(31), 0);
        assert_eq!(kept.form(31), 1, "its form kept while it stays");
        assert_eq!(kept.position_and_face(31), ON_LOAN);
        state.scalars.staying_in_old_club = 0;
        init_teams(&mut state, false).expect("readied");
        let cleared = state.club_team().expect("the club");
        assert_eq!((cleared.form(31), cleared.position_and_face(31)), (0, 0));
    }

    #[test]
    fn a_held_club_s_coefficient_is_its_career_s_by_the_world_s_associations() {
        use openswos_competition::uefa_coef::{Associations, ClubCoef};

        const TEAM: u16 = 0x0801;
        let mut state = career();
        state.world.coefficients.clubs.push(ClubCoef {
            team: TEAM,
            seasons: [20; 5],
            ..ClubCoef::default()
        });
        let keeps = PhaseContests::none().with_associations(Some(Associations::default()));
        assert_eq!(
            Held::new(&state, false, &keeps).coefficient(TEAM),
            Some(100)
        );
        assert_eq!(
            Held::new(&state, false, &keeps).coefficient(TEAM + 1),
            Some(0)
        );
        let none = PhaseContests::none();
        assert_eq!(Held::new(&state, false, &none).coefficient(TEAM), None);
    }
}
