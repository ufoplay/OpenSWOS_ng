//! A career's sequence (docs/PLAN.md M8 #5b): a career begun, then its hubs' actions in turn,
//! each with the world's bindings upstream's globals and calls give it: the day
//! (`Career_NextMatch`) and the career after its match (`UpdateCareerAfterMatch`), a sacked
//! manager's season played out (`Career_PostMatchUpdate`), the season finished
//! (`SeasonFinished`), the next season (`ContinueCareerNextSeason`) and the manager's retirement
//! (`ContinueCareer` after the career's last season: [`retire`](super::continue_career::retire)).
//!
//! The world's bindings: its team files read by its numbering, a country's second file its
//! numbering's, its divisions' weights, round robins, splits and league phases, its national
//! teams' data (whose regions' files are the national teams', upstream's 0x50 to 0x55), the
//! foreign pool, the career's params, the pitch, the text of several best scorers. A world's own
//! components are its data's ([`WorldComponents`], M8 #6l13; none in a world without them, as
//! World 1996-97): the engine's knockout hooks and league phases' host, the new season's, the
//! career's, the season's flow's and record's, the calendar's ([`WorldCalendar`]), the club money
//! ([`WorldFinance`]), the squads of 30 (`WorldSquads`, over the session's copies); the
//! season's end's are the caller's ([`WorldSeasonEnd`](super::world_season_end::WorldSeasonEnd)).
//! A component's failure in the engine, whose hooks answer nothing, ends the step
//! ([`SessionError::World`]). The cards of a match played rather than simulated are its
//! player's to tell ([`WorldSession::played_cards`](super::world_components::WorldSession)). A
//! split league's state is the career's ([`WorldParts::split`](super::state::WorldParts::split)),
//! lent to each call.

mod through;

use openswos_common::{BugFixes, TeamFileNumber};
use openswos_rng::Rng;
use openswos_tac_resource::TeamTactics;
use thiserror::Error;

use super::after_match::{AfterMatch, AfterMatchError, after_match as update_after_match};
use super::auto_advance::{Playing, Running, Show};
use super::board::{BoardError, confidence_score};
use super::chairman::Others;
use super::continue_career::{NextSeason, NextSeasonError, NextSeasonWorld, next_season as next};
use super::europe::EuropeanSeeds;
use super::european_entries::Entrants;
use super::from_record::{CareerLoads, Loads, RecordPlay};
use super::init_career::{CareerOpening, InitCareerError, init_career};
use super::job_offers::generate::{JobWorld, TestNationalJob};
use super::match_day::{
    Calendar, DayCalls, DayFlags, DayPlay, MatchDayError, MenuDriver, PlayOffs, ResultWorld,
    next_match as day,
};
use super::match_stats::Game;
use super::national_data::NationalData;
use super::new_season::loaded::{LoadError, Loaded, after_load};
use super::new_season::restored::restore;
use super::new_season::{NewSeason, NewSeasonWorld, held_prices};
use super::offers::OfferWorld;
use super::params::CareerParams;
use super::play_offs::{PlayOffsError, PlayOffsWorld};
use super::roster::{Roster, WorldSquad};
use super::round_names::round_names;
use super::save::SavedPicks;
use super::season_end::{SeasonEndComponents, SeasonUpdate, UpdateRecords};
use super::season_flow::{
    Finished, FlowError, FlowWorld, handle_retirement, post_match_update, season_finished,
};
use super::season_record::{SeasonRecordError, fill_current_season};
use super::season_start::StartPlay;
use super::selection::SelectionWorld;
use super::slots::{CareerSlot, SlotError};
use super::squad::{SquadError, applies_random_status};
use super::squads::extras::TeamExtras;
use super::state::{CareerState, POOL_RECORD_LEN};
use super::team_file::{TeamFiles, TeamReader};
use super::trophies::{Class, Played};
use super::world_calendar::WorldCalendar;
use super::world_components::{CareerSettings, WorldComponents};
use super::world_hooks::WorldHookError;
use super::world_money::WorldFinance;
use crate::state_hooks::with_split;
use openswos_competition::place::{PlaceError, Searched, Zones, find_team};
use openswos_competition::running::RunningCompetition;
use openswos_competition::start::Pitch;
use openswos_competition::tournament::{ResetNames, StageRules, TournamentState};
use openswos_sim::Simulation;
use openswos_world::{LeagueRef, TableContent, World};

pub use through::{ThroughError, play_through};

/// What a career plays with of its world: the world, the career's params, the player's settings,
/// the original's bugs it is played without, its national teams' data, the foreign pool's records, its team files (their players past
/// their 16 too), the pitch its competitions play on, the text a tie of three or more best
/// scorers gives (upstream `_aSeveral`, the game's).
pub struct CareerWorld<'a, F> {
    /// The world.
    pub world: &'a World,
    /// The career's params.
    pub params: &'a CareerParams,
    /// The player's settings.
    pub settings: CareerSettings,
    /// The original's bugs the career is played without.
    pub fixes: BugFixes,
    /// The national teams' data.
    pub national: &'a NationalData,
    /// The foreign pool's records.
    pub pool: &'a [[u8; POOL_RECORD_LEN]],
    /// The team files.
    pub files: &'a F,
    /// The pitch.
    pub pitch: Pitch,
    /// The text of several best scorers.
    pub several: &'a [u8],
    /// The golden careers' national coach, when the career plays with it.
    pub test_national: Option<&'a TestNationalJob>,
}

impl<'a, F> CareerWorld<'a, F> {
    /// The world's components of the career, the team files' players past their 16 its files'.
    #[must_use]
    pub fn components(&self) -> WorldComponents<'a, F> {
        WorldComponents {
            world: self.world,
            params: self.params,
            settings: self.settings,
            fixes: self.fixes,
            extras: self.files,
        }
    }

    /// The world's club money in the session's game, a career (upstream `_gameType`
    /// `GAME_TYPE_CAREER` throughout): none in a world without it.
    #[must_use]
    pub fn money(&self) -> Option<WorldFinance<'a>> {
        WorldFinance::of(self.world, true)
    }
}

/// A career as it is played: its state, the competition under way and the tournament's state,
/// the matches' results, the generators, the qualified teams' caches.
pub struct CareerParts<'c, 's> {
    /// The state.
    pub state: &'c mut CareerState,
    /// The competition under way.
    pub competition: &'c mut RunningCompetition,
    /// The tournament's state.
    pub tournament: &'c mut TournamentState,
    /// The matches' results.
    pub results: &'c mut Simulation<'s, Loads>,
    /// The generators.
    pub rng: &'c mut Rng,
    /// The qualified teams' caches.
    pub entrants: &'c mut Entrants,
}

/// Why a career's step cannot be taken as upstream's.
#[derive(Debug, Error)]
pub enum SessionError {
    /// The statuses' rule of a day.
    #[error(transparent)]
    Squad(#[from] SquadError),
    /// The career's start.
    #[error(transparent)]
    Begin(#[from] InitCareerError),
    /// A day.
    #[error(transparent)]
    MatchDay(#[from] MatchDayError),
    /// The career after a match.
    #[error(transparent)]
    AfterMatch(#[from] AfterMatchError),
    /// The season's flow.
    #[error(transparent)]
    Flow(#[from] FlowError),
    /// The next season.
    #[error(transparent)]
    NextSeason(#[from] NextSeasonError),
    /// A loaded career's slots.
    #[error(transparent)]
    Load(#[from] LoadError),
    /// A slot of the state's.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// A world's component in the engine, whose hooks answered nothing from then on.
    #[error(transparent)]
    World(#[from] WorldHookError),
}

/// A step's `outcome`, unless a world's component failed in the engine meanwhile: its first
/// failure, taken from the session (the step's own error then its consequence).
fn checked<T, E: Into<SessionError>>(
    state: &mut CareerState,
    outcome: Result<T, E>,
) -> Result<T, SessionError> {
    match (outcome, state.world.session.failed.take()) {
        (_, Some(failure)) => Err(SessionError::World(failure)),
        (Ok(value), None) => Ok(value),
        (Err(error), None) => Err(error.into()),
    }
}

/// A country's second team file, as the selection reads it.
type SecondFile<'a> = &'a dyn Fn(u8) -> Option<u8>;

/// Whether a club of a country and division plays outside its league.
type Outside<'a> = Box<dyn Fn(u8, u8) -> bool + 'a>;

/// The board's confidence in a career.
type Confidence<'a> = Box<dyn Fn(&CareerState) -> Result<i16, BoardError> + 'a>;

/// A team's place in a career's club's league.
type Place<'a> = Box<dyn Fn(&CareerState, u16) -> Result<u16, PlaceError> + 'a>;

/// The job offers' world of a career.
type CareerJobs<'a> = JobWorld<'a, Outside<'a>, Confidence<'a>, Place<'a>>;

/// The classes of a career's season's competitions in play, `season` its start's or its load's,
/// as the state's slots play them now ([`Loaded::now`]; upstream's `_currentCompetitionPtr`,
/// `_secondaryCompetitionPtr`, … that `Career_SetCurrentCompetitionSlot` sets): each slot's
/// competition's by its record's id in `world` ([`World::class_of`]), the primary's always, the
/// others' when in play; the trophy tier of another confederation's cup in the European cups'
/// slot (`Conti_TrophyTier`). Their trophies are counted without the original's bugs `fixes`.
///
/// # Errors
///
/// [`SlotError`] for a slot of the state's not a slot's.
pub fn played_of(
    state: &CareerState,
    (world, fixes): (&World, BugFixes),
    season: &Loaded,
) -> Result<Played, SlotError> {
    let class = |slot: CareerSlot| -> Result<Class, SlotError> {
        Ok(world.class_of(slot.buffer(state)?.competition().comp_id()))
    };
    let season = season.now(state);
    let in_play = |playing: bool, slot: CareerSlot| playing.then(|| class(slot)).transpose();
    Ok(Played {
        current: class(CareerSlot::Primary)?,
        secondary: in_play(season.cups[0], CareerSlot::Secondary)?,
        tertiary: in_play(season.cups[1], CareerSlot::Tertiary)?,
        european: in_play(season.in_play.quaternary.is_some(), CareerSlot::EuroCups)?,
        conti_tier: state
            .world
            .conti
            .trophy_tier(state.scalars.euro_cup_slot_index)
            .map(u16::from),
        fixes,
    })
}

/// The career begun at club and tick `opening`'s (`InitCareer`), the session's tactics `table`'s
/// user slots the career's: its first season.
///
/// # Errors
///
/// [`SessionError::Begin`]; the state is left part changed, as upstream's halts leave it.
pub fn begin<F: TeamFiles + TeamExtras>(
    parts: &mut CareerParts<'_, '_>,
    world: &CareerWorld<'_, F>,
    (opening, table): (&CareerOpening<'_>, &mut [TeamTactics]),
) -> Result<NewSeason, SessionError> {
    let new_season = new_season_world(world, national_of(world.national));
    let components = world.components();
    let mut money = world.money();
    let outcome = with_record_play(world, |play| {
        let round_names = round_names(world.world);
        let mut start = StartPlay {
            play,
            round_names: &round_names,
        };
        let (mut season, mut career) = (components, components);
        components.with_squads(parts.state, |squad, state| {
            init_career(
                state,
                (parts.competition, parts.tournament),
                (&new_season, opening, table),
                (&mut start, squad, &mut money),
                (&mut season, &mut career),
                parts.rng,
            )
        })
    });
    checked(parts.state, outcome)
}

/// A loaded career resumed (`RebuildPointersAfterLoad`): its slots as the season's start left
/// them, with the world's components ([`after_load`]; the club's country `country` when it has
/// no club, the save's `primary_country_code`; a national coach's pick list restored when the
/// save lost it, `picks`), then what its save leaves out again ([`restore`]): its season's
/// competitions in play.
///
/// # Errors
///
/// [`SessionError::Load`]; the state is left part changed, as upstream's halts leave it.
pub fn resume<F: TeamFiles + TeamExtras>(
    parts: &mut CareerParts<'_, '_>,
    world: &CareerWorld<'_, F>,
    (country, picks): (u8, SavedPicks),
) -> Result<Loaded, SessionError> {
    let mut components = world.components();
    let national = world.national.world();
    let outcome = with_record_play(world, |play| {
        let lost = match picks {
            SavedPicks::Kept => None,
            SavedPicks::Lost => Some((&national, &mut *parts.rng)),
        };
        after_load(
            parts.state,
            (parts.competition, parts.tournament),
            (world.world, country),
            play,
            &mut components,
            lost,
        )
    });
    let mut loaded = checked(parts.state, outcome)?;
    restore(
        parts.state,
        (parts.competition, parts.tournament),
        world.world,
        &mut loaded,
    )?;
    Ok(loaded)
}

/// The results ready for a day of the career: the session's day, national selector and copy of
/// the career team the career's (its season shown, its seed, `_isNationalSelector`,
/// [`CareerState::career_copy`]: upstream's simulation reads the globals), the keepers' injuries' generator the career's (kept with it after each step), a
/// simulated match's statuses applying as the career's competitions in play `played`
/// say (`ShouldApplyRandomPlayerStatusAfterSim`, asked at the day's start).
///
/// # Errors
///
/// [`SquadError`] of a major tournament's slot.
pub(crate) fn ready_results(
    state: &CareerState,
    results: &mut Simulation<'_, Loads>,
    played: &Played,
) -> Result<(), SquadError> {
    let scalars = &state.scalars;
    results.keepers = state.world.keepers;
    let session = &mut results.session;
    session.day.season = scalars.current_season_showing;
    session.day.seed = scalars.new_random_seed_copy;
    session.national_selector = scalars.is_national_selector != 0;
    session.career_copy = state.career_copy();
    session.statuses_apply = applies_random_status(state, played)?;
    Ok(())
}

/// The career's NEXT MATCH day (`Career_NextMatch`), its competitions' classes `played`, its
/// menus' choices `driver`'s: the results ready first ([`ready_results`]).
///
/// # Errors
///
/// [`ready_results`]' and [`next_match`](day)'s, the state left part changed, as upstream's halts
/// leave it.
pub fn next_match<F: TeamFiles + TeamExtras>(
    parts: &mut CareerParts<'_, '_>,
    world: &CareerWorld<'_, F>,
    (played, driver): (&Played, &mut dyn MenuDriver),
) -> Result<(), SessionError> {
    ready_results(parts.state, parts.results, played)?;
    let params = world.params;
    let rules = parts.results.session.rules.status;
    let mod_rules = parts.results.session.mod_rules;
    let offers = OfferWorld {
        params,
        outside_league: outside_of(world.world),
        bids: world.world.bid_rule(),
        rules,
    };
    let jobs = jobs_of(world);
    let mut money = world.money();
    let reader = reader_of(world);
    let mut records = ResultWorld {
        params,
        reader: &reader,
        offers: &offers,
        jobs: &jobs,
        money: &mut money,
        rules,
    };
    let mut fill = |state: &mut CareerState| fill_record(state, world, played);
    let flags = DayFlags {
        running: Running::default(),
        game: Game::Career,
    };
    let second = second_file_of(world.world);
    let selection = selection_of(world.world, &second);
    let schedule = |competition: &RunningCompetition| world.world.round_robin(competition).cloned();
    let components = world.components();
    let (mut host, mut hooks) = (components, components);
    let mut offs_play = RecordPlay {
        reader: &reader,
        selection: &selection,
        schedules: world.world.schedules(),
        schedule: &schedule,
        splits: world.world.splits(),
        phases: world.world.league_phases(),
        host: &mut host,
        hooks: &mut hooks,
        wages: &components,
    };
    let (mut start_host, mut start_hooks) = (components, components);
    let mut calendar_play = RecordPlay {
        host: &mut start_host,
        hooks: &mut start_hooks,
        ..offs_play
    };
    let round_names = round_names(world.world);
    let mut start = StartPlay {
        play: &mut calendar_play,
        round_names: &round_names,
    };
    let mut calendar_components = WorldCalendar {
        components,
        rules: (&mod_rules, &rules),
        start: &mut start,
        pitch: world.pitch,
        flags: (flags.running, flags.game),
    };
    let mut calendar_money = world.money();
    let mut calendar = Calendar {
        money: &mut calendar_money,
        components: &mut calendar_components,
        fill: &mut fill,
    };
    let mut play_offs = match league_of(world.world, parts.state.scalars.sel_team_number) {
        Some(league) => DayPlayOffs::League(PlayOffsWorld {
            world: world.world,
            league,
            pitch: world.pitch,
            play: &mut offs_play,
        }),
        None => DayPlayOffs::None,
    };
    let outcome = with_day_play(world, |play| {
        let mut calls = DayCalls {
            play,
            records: &mut records,
            play_offs: &mut play_offs,
            driver,
            played,
            calendar: &mut calendar,
        };
        day(
            parts.state,
            (parts.competition, parts.tournament),
            &mut calls,
            (parts.results, flags),
            parts.rng,
        )
    });
    keep_draws(parts);
    checked(parts.state, outcome)
}

/// The career `state` after its match (`UpdateCareerAfterMatch`) at tick `tick`, its season's
/// competitions in play `season` (its start's, read as they are now: [`Loaded::now`]), the
/// world's squads `squad` (told of the club's records leaving), the generators `rng`.
///
/// # Errors
///
/// [`SessionError::AfterMatch`]; the state is left as it was.
pub fn after_match<F, W: WorldSquad>(
    (state, rng): (&mut CareerState, &mut Rng),
    world: &CareerWorld<'_, F>,
    (season, tick): (&Loaded, u16),
    squad: &mut W,
) -> Result<AfterMatch, SessionError> {
    let mut roster = Roster {
        params: world.params,
        numbering: world.world.team_numbering(),
        world: squad,
    };
    let held = state.clone();
    let prices = |number: u16| held_prices(&held, number);
    let [secondary, tertiary] = season.now(state).cups;
    with_split(state, |split, state| {
        let zones = Zones {
            splits: world.world.splits(),
            state: split,
            phases: world.world.league_phases(),
        };
        update_after_match(
            state,
            &mut roster,
            (
                Others {
                    secondary,
                    tertiary,
                },
                tick,
            ),
            (zones, &prices),
            rng,
        )
    })
    .map_err(SessionError::from)
}

/// A call of the season's flow: a sacked manager's season played out after his match
/// (`Career_PostMatchUpdate`), the season finished (`SeasonFinished`), the manager's retirement
/// (`HandleCareerRetirement`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowCall {
    /// A sacked manager's season played out.
    PostMatch,
    /// The season finished.
    Finished,
    /// The manager's retirement.
    Retirement,
}

/// The season's flow `call`, its competitions' classes `played`, its competitions in play
/// `season` (its start's, read as they are now: [`Loaded::now`]), its menus shown by `show`, the results ready first ([`ready_results`]): how the
/// season ended when finished.
///
/// # Errors
///
/// [`ready_results`]' and [`SessionError::Flow`]; the state is left part changed, as upstream's
/// halts leave it.
pub fn season_flow<F: TeamFiles + TeamExtras>(
    parts: &mut CareerParts<'_, '_>,
    world: &CareerWorld<'_, F>,
    (played, season): (&Played, &Loaded),
    (call, show): (FlowCall, Show<'_>),
) -> Result<Option<Finished>, SessionError> {
    ready_results(parts.state, parts.results, played)?;
    let jobs = jobs_of(world);
    let reader = reader_of(world);
    let mut components = world.components();
    // Its record's facts before it is filled: the record changes none of them.
    let facts = components.record_facts(parts.state);
    let season = season.now(parts.state);
    let flow = FlowWorld {
        params: world.params,
        reader: &reader,
        jobs: &jobs,
        played,
        loaded: &season,
        records: &facts,
        several: world.several,
    };
    let outcome = with_day_play(world, |play| {
        let playing = (&mut *parts.competition, &mut *parts.tournament);
        match call {
            FlowCall::PostMatch => post_match_update(
                parts.state,
                playing,
                &flow,
                (play, &mut *parts.results),
                (Game::Career, show),
                parts.rng,
            )
            .map(|()| None),
            FlowCall::Finished => season_finished(
                parts.state,
                playing,
                &flow,
                (play, &mut *parts.results, &mut components),
                (Game::Career, show),
                parts.rng,
            )
            .map(Some),
            FlowCall::Retirement => {
                handle_retirement(parts.state, &flow, play, parts.rng).map(|()| None)
            }
        }
    });
    keep_draws(parts);
    checked(parts.state, outcome)
}

/// The career's next season (`ContinueCareerNextSeason`), its season's competitions' classes
/// `played`, its competitions in play `season` (its start's, read as they are now:
/// [`Loaded::now`]), the European cups' seed groups `seeds`, the
/// season's end's components `season_end` (told of the competitions finished), its menus shown
/// by `show`, the results ready first ([`ready_results`]).
///
/// # Errors
///
/// [`ready_results`]' and [`SessionError::NextSeason`]; the state is left part changed, as
/// upstream's halts leave it.
pub fn next_season<F: TeamFiles + TeamExtras>(
    parts: &mut CareerParts<'_, '_>,
    world: &CareerWorld<'_, F>,
    (played, in_season): (&Played, &Loaded),
    (seeds, season_end): (&mut EuropeanSeeds, &mut dyn SeasonEndComponents),
    show: Show<'_>,
) -> Result<NextSeason, SessionError> {
    ready_results(parts.state, parts.results, played)?;
    let national = national_of(world.national);
    let season = new_season_world(world, national);
    let update = SeasonUpdate {
        world: world.world,
        national,
        pitch: world.pitch,
        in_play: in_season.now(parts.state).in_play,
        cycles: world.national.cycles(),
        fixes: world.fixes,
    };
    let next_world = NextSeasonWorld {
        update: &update,
        season: &season,
        played,
    };
    let components = world.components();
    let mut money = world.money();
    let outcome = with_record_play(world, |play| {
        let round_names = round_names(world.world);
        let mut start = StartPlay {
            play,
            round_names: &round_names,
        };
        let records = UpdateRecords {
            seeds,
            entrants: &mut *parts.entrants,
        };
        let (mut season, mut career) = (components, components);
        components.with_squads(parts.state, |squad, state| {
            next(
                state,
                (parts.competition, parts.tournament),
                (&next_world, records),
                (&mut start, &mut *parts.results, squad, &mut money),
                (season_end, &mut season, &mut career),
                (Running::default(), show),
                parts.rng,
            )
        })
    });
    keep_draws(parts);
    checked(parts.state, outcome)
}

/// The keepers' injuries' generator, as the step's matches left it, kept with the career.
fn keep_draws(parts: &mut CareerParts<'_, '_>) {
    parts.state.world.keepers = parts.results.keepers;
}

/// Whether team file `file` is national teams' (upstream 0x50 to 0x55): one of `national`'s
/// regions'.
fn national_of(national: &NationalData) -> impl Fn(u8) -> bool + Copy + '_ {
    |file: u8| national.is_national_file(file)
}

/// The new season's world of `world`, a team file national teams' by `national`.
fn new_season_world<'a, F, N>(world: &CareerWorld<'a, F>, national: N) -> NewSeasonWorld<'a, N> {
    NewSeasonWorld {
        world: world.world,
        params: world.params,
        pitch: world.pitch,
        national,
        national_teams: world.national.teams(),
        national_tables: Some(world.national.tables()),
        pool: world.pool,
        splits: world.world.splits(),
        phases: world.world.league_phases(),
    }
}

/// The team files' reader of `world`, a career's.
fn reader_of<'a, F>(world: &'a CareerWorld<'a, F>) -> TeamReader<'a, F> {
    TeamReader {
        files: world.files,
        numbering: world.world.team_numbering(),
        game: Game::Career,
        auto_advance: false,
    }
}

/// A country's second team file in `world` (upstream `World_SecondFile`).
fn second_file_of(world: &World) -> impl Fn(u8) -> Option<u8> + '_ {
    let numbering = world.team_numbering();
    move |country: u8| {
        numbering
            .second_file(TeamFileNumber(country))
            .map(|file| file.0)
    }
}

/// The selection's world of `world`, the second files `second`'s.
fn selection_of<'a>(
    world: &'a World,
    second: SecondFile<'a>,
) -> SelectionWorld<'a, SecondFile<'a>> {
    let weights = world.region_weights();
    SelectionWorld {
        cup_weights: &weights.cup,
        tournament_weights: &weights.tournament,
        second_file: second,
    }
}

/// `run` with the records' play of `world` (its reader, its selection, its round robins, its
/// splits and league phases; its components the league phases' host and the knockouts'
/// hooks).
fn with_record_play<F: TeamFiles + TeamExtras, T>(
    world: &CareerWorld<'_, F>,
    run: impl FnOnce(&mut RecordPlay<'_, F, SecondFile<'_>>) -> T,
) -> T {
    let reader = reader_of(world);
    let second = second_file_of(world.world);
    let selection = selection_of(world.world, &second);
    let schedule = |competition: &RunningCompetition| world.world.round_robin(competition).cloned();
    let components = world.components();
    let (mut host, mut hooks) = (components, components);
    let mut play = RecordPlay {
        reader: &reader,
        selection: &selection,
        schedules: world.world.schedules(),
        schedule: &schedule,
        splits: world.world.splits(),
        phases: world.world.league_phases(),
        host: &mut host,
        hooks: &mut hooks,
        wages: &components,
    };
    run(&mut play)
}

/// `run` with a day's play of `world` (its round robins, its splits and league phases, its
/// texts' reset names, its national teams' tour; its components the league phases'
/// host and the knockouts' hooks).
fn with_day_play<F: TeamExtras, T>(
    world: &CareerWorld<'_, F>,
    run: impl FnOnce(&mut DayPlay<'_>) -> T,
) -> T {
    let schedule = |competition: &RunningCompetition| world.world.round_robin(competition).cloned();
    let tour = |competition: &RunningCompetition| world.national.is_tour(competition);
    let components = world.components();
    let (mut host, mut hooks) = (components, components);
    let texts = world.world.texts();
    let mut play = DayPlay {
        schedule: &schedule,
        splits: world.world.splits(),
        phases: world.world.league_phases(),
        host: &mut host,
        hooks: &mut hooks,
        stages: StageRules {
            reset_names: ResetNames {
                tournament: texts.tournament_reset_name(),
                league: texts.league_reset_name(),
                cup: texts.cup_reset_name(),
            },
            own_draws: world.world.own_draws(),
            splits: world.world.splits(),
            phases: world.world.league_phases(),
        },
        wages: &components,
        tour: &tour,
    };
    run(&mut play)
}

/// The season's record at its end (`Career_FillCurrentSeasonInformation`), its competitions'
/// classes `played`, a team's prices the career's cache's, the world's components' facts read
/// first.
fn fill_record<F>(
    state: &mut CareerState,
    world: &CareerWorld<'_, F>,
    played: &Played,
) -> Result<(), SeasonRecordError> {
    let held = state.clone();
    let facts = world.components().record_facts(state);
    with_split(state, |split, state| {
        let zones = Zones {
            splits: world.world.splits(),
            state: split,
            phases: world.world.league_phases(),
        };
        fill_current_season(
            state,
            (Game::Career, world.params, played),
            (&facts, world.several),
            zones,
            &|number| held_prices(&held, number),
        )
    })
}

/// Whether a club of a country and division of `world` plays outside its league.
fn outside_of(world: &World) -> impl Fn(u8, u8) -> bool + Copy + '_ {
    |country: u8, division: u8| world.outside_league(TeamFileNumber(country), division)
}

/// The job offers' world of the career's `world`: its national teams, the board's confidence
/// and a team's place in the club's league by the career's cache's prices, its golden careers'
/// national coach.
fn jobs_of<'a, F>(career: &CareerWorld<'a, F>) -> CareerJobs<'a> {
    let (world, national) = (career.world, career.national);
    JobWorld {
        national: national.teams(),
        picks: national.job_offer_pick(),
        hiring: national.hiring(),
        outside_league: Box::new(outside_of(world)),
        confidence: Box::new(|state: &CareerState| {
            let mut split = state.world.split.clone();
            let zones = Zones {
                splits: world.splits(),
                state: &mut split,
                phases: world.league_phases(),
            };
            confidence_score(state, zones, &|number| held_prices(state, number))
        }),
        place: Box::new(|state: &CareerState, team: u16| {
            let mut split = state.world.split.clone();
            let zones = Zones {
                splits: world.splits(),
                state: &mut split,
                phases: world.league_phases(),
            };
            let primary = CareerSlot::Primary
                .buffer(state)
                .map_err(|_| PlaceError::PastImage)?;
            find_team(
                Searched::Slot(&primary),
                team,
                (false, false),
                Some(zones),
                &|number| held_prices(state, number),
            )
            .map(|found| found.place)
        }),
        test_national: career.test_national,
    }
}

/// The first league of club `club`'s country in `world`; none of a region's (a national team's).
fn league_of(world: &World, club: u16) -> Option<LeagueRef> {
    let [country, _] = club.to_be_bytes();
    world
        .country_tables()
        .iter()
        .find(|table| table.number.0 == country)
        .and_then(|table| match &table.content {
            TableContent::Own { leagues, .. } => leagues.first().copied(),
            TableContent::Region(_) => None,
        })
}

/// The play-offs' rebuild of a career's day: its club's league's (upstream's
/// `_diyCompetitionPtr`, the play-off of the league's division the season's start found); none of
/// a national coach's (his primary slot plays no league: upstream's pointer null, its rebuild
/// returning at once).
enum DayPlayOffs<'a, 'p, F, S> {
    /// The club's league's.
    League(PlayOffsWorld<'a, 'p, F, S>),
    /// None.
    None,
}

impl<F: TeamFiles, S: Fn(u8) -> Option<u8>, R: CareerLoads> PlayOffs<R>
    for DayPlayOffs<'_, '_, F, S>
{
    fn rebuild(
        &mut self,
        state: &mut CareerState,
        playing: Playing<'_>,
        results: (&mut R, DayFlags),
        rng: &mut Rng,
    ) -> Result<(), PlayOffsError> {
        match self {
            Self::League(world) => world.rebuild(state, playing, results, rng),
            Self::None => Ok(()),
        }
    }

    fn contest_day(
        &mut self,
        state: &mut CareerState,
        playing: Playing<'_>,
        results: (&mut R, DayFlags),
        key: u8,
        rng: &mut Rng,
    ) -> Result<(), PlayOffsError> {
        match self {
            Self::League(world) => world.contest_day(state, playing, results, key, rng),
            Self::None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conti_season::MAIN_INDEX;
    use crate::national_data::tests::{package_1996_97, world_1996_97};
    use crate::roster::tests::career;
    use crate::season_end::InPlay;
    use crate::season_end::Quaternary;
    use openswos_competition::running::IMAGE_LEN;
    use openswos_competition::slot::SLOT_LEN;
    use openswos_competition::slot_cups::LeagueCupHolder;
    use openswos_competition::team_pool::TeamPools;
    use openswos_competition::tournament::STATE_LEN;
    use openswos_competitions_json_resource::SymbolId;
    use openswos_sim::{
        ComputerStatuses, Day, GameType, ModRules, PLAYER_LEN, RECORD_LEN, Session, SimRules,
        Squads, StatusMode, StatusRules,
    };
    use openswos_world::CompetitionRef;

    /// England's team file.
    const ENGLAND: u8 = 8;

    /// A free team file, England's second in the test of one.
    const SECOND: u8 = 120;

    /// Europe's national teams' file.
    const EUROPE: u8 = 0x50;

    /// A career's season shown and seed.
    const SEASON: u16 = 5;

    /// See [`SEASON`].
    const SEED: u8 = 0x77;

    /// The European cups' contest of [`begun`].
    const EUROPEAN: usize = 2;

    /// A season begun with its cup in play but not its league cup, the European cups' contest
    /// [`EUROPEAN`].
    fn begun() -> Loaded {
        Loaded {
            in_play: InPlay {
                country: Default::default(),
                primary: None,
                quaternary: Some(Quaternary::Contest(EUROPEAN)),
            },
            cups: [true, false],
        }
    }

    /// Results of no squads in a career's game, nothing applying, on day 0.
    pub(super) fn results() -> Simulation<'static, Loads> {
        let session = Session {
            tactics: &[],
            orders: &[],
            rules: SimRules {
                status: StatusRules {
                    mode: StatusMode::Injuries,
                    training: false,
                    no_injuries_cards: false,
                },
                game: GameType::Career,
                computer: ComputerStatuses {
                    cards: false,
                    injuries: false,
                },
            },
            mod_rules: ModRules::NONE,
            statuses_apply: false,
            national_selector: false,
            career_copy: None,
            day: Day {
                season: 0,
                seed: 0,
                phase: 0,
            },
        };
        let squads = Squads {
            selected: Vec::new(),
            career: None,
        };
        Simulation::new(squads, session, Box::new(|_| None))
    }

    /// A slot's competition's id's offset (`field_2E`, the competition's `compId`).
    const COMP_ID_AT: usize = 50;

    /// The shared career, its five slots of a slot's bytes (each competition of id 0).
    fn slotted() -> CareerState {
        let mut state = career();
        let scalars = &mut state.scalars;
        for context in [
            &mut scalars.primary_competition_context,
            &mut scalars.competition_context,
            &mut scalars.tertiary_competition_context,
            &mut scalars.euro_cups_competition_context,
            &mut scalars.diy_competition_context,
        ] {
            *context = vec![0; SLOT_LEN];
        }
        state
    }

    #[test]
    fn a_season_s_classes_are_its_slots_competitions_in_play() {
        let world = world_1996_97();
        let mut state = slotted();
        state.world.session.quaternary = begun().in_play.quaternary;
        // A club's league: no class of the world's.
        let played = played_of(&state, (&world, BugFixes::default()), &begun()).expect("its slots");
        assert_eq!(played.current, Class::Other);
        assert_eq!(played.secondary, Some(Class::Other));
        assert_eq!(played.tertiary, None);
        assert_eq!(played.european, Some(Class::Other));
        assert_eq!(played.conti_tier, None);
        // A national coach's: a championship's last qualifying group, the friendly.
        state.scalars.primary_competition_context[COMP_ID_AT] = 30;
        state.scalars.competition_context[COMP_ID_AT] = 20;
        let mut none = begun();
        none.cups = [true, false];
        // Its European cup's slot left since its start.
        state.world.session.quaternary = None;
        let played = played_of(&state, (&world, BugFixes::default()), &none).expect("its slots");
        assert_eq!(played.current, Class::ChampionshipQualifier(1));
        assert_eq!(played.secondary, Some(Class::Friendly));
        assert_eq!(played.tertiary, None);
        assert_eq!(played.european, None);
        state.scalars.tertiary_competition_context.clear();
        // The league cup's slot joined since its start.
        state.world.session.holders.league_cup = LeagueCupHolder::LevelCup;
        assert!(
            played_of(&state, (&world, BugFixes::default()), &none).is_err(),
            "no slot"
        );
    }

    #[test]
    fn another_confederation_s_cup_s_tier_is_its_season_s() {
        let world = world_1996_97();
        let mut state = slotted();
        state.scalars.euro_cup_slot_index = MAIN_INDEX;
        let played = played_of(&state, (&world, BugFixes::default()), &begun()).expect("its slots");
        assert_eq!(
            played.conti_tier,
            state.world.conti.trophy_tier(MAIN_INDEX).map(u16::from)
        );
        assert_eq!(played.conti_tier, Some(0), "its first cup's");
    }

    #[test]
    fn the_results_are_ready_for_the_career_s_day() {
        let mut state = slotted();
        state.scalars.current_season_showing = SEASON;
        state.scalars.new_random_seed_copy = SEED;
        state.scalars.is_national_selector = 0;
        let mut simulation = results();
        let played = played_of(&state, (&world_1996_97(), BugFixes::default()), &begun())
            .expect("its slots");
        ready_results(&state, &mut simulation, &played).expect("ready");
        let session = simulation.session;
        assert_eq!((session.day.season, session.day.seed), (SEASON, SEED));
        assert!(session.statuses_apply, "a club's statuses apply");
        assert!(!session.national_selector);
        // A national coach's apply in a major tournament under way only.
        state.scalars.is_national_selector = 1;
        ready_results(&state, &mut simulation, &played).expect("ready");
        assert!(!simulation.session.statuses_apply);
        assert!(simulation.session.national_selector);
    }

    #[test]
    fn a_club_s_league_is_its_country_s_first_and_a_region_has_none() {
        let world = world_1996_97();
        let league = league_of(&world, u16::from_be_bytes([ENGLAND, 3])).expect("England's");
        assert_eq!(
            world.competition_id(CompetitionRef::League(league)).0,
            "_englishLeague"
        );
        let national = u16::from_be_bytes([EUROPE, 1]);
        assert_eq!(league_of(&world, national), None);
    }

    /// No team file.
    pub(super) struct NoFiles;

    impl TeamExtras for NoFiles {
        fn extras(&self, _: u8, _: u8) -> Vec<[u8; PLAYER_LEN]> {
            Vec::new()
        }

        fn born(&self, _: u8, _: u8) -> Vec<u16> {
            Vec::new()
        }
    }

    impl TeamFiles for NoFiles {
        fn records(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    #[test]
    fn a_national_coach_s_day_rebuilds_no_play_offs() {
        let mut state = career();
        let held = state.clone();
        let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        let mut tournament = TournamentState::from_image(&[0; STATE_LEN]);
        let mut simulation = results();
        let flags = DayFlags {
            running: Running::default(),
            game: Game::Career,
        };
        let mut rng = Rng::default();
        let mut none = DayPlayOffs::<NoFiles, SecondFile<'_>>::None;
        PlayOffs::rebuild(
            &mut none,
            &mut state,
            (&mut competition, &mut tournament),
            (&mut simulation, flags),
            &mut rng,
        )
        .expect("none rebuilt");
        assert_eq!(state, held);
        assert_eq!(rng, Rng::default());
    }

    #[test]
    fn a_day_knows_the_national_teams_tour() {
        with_world(&NoFiles, |career_world| {
            let world = career_world.world;
            let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
            for (id, tour) in [
                ("_friendly", false),
                ("_tour", true),
                ("_englishLeague", false),
            ] {
                let record = world
                    .competition(&SymbolId(id.to_owned()))
                    .expect("a record");
                competition.set_comp_id(world.header(record).comp_id.byte());
                let known = with_day_play(career_world, |play| (play.tour)(&competition));
                assert_eq!(known, tour, "{id}");
            }
        });
    }

    #[test]
    fn the_selection_reads_the_world_s_weights_and_second_files() {
        let mut package = package_1996_97();
        package
            .rules
            .team_files
            .as_mut()
            .expect("its team files")
            .second_files
            .push(openswos_world_rules_resource::SecondFile {
                country: TeamFileNumber(ENGLAND),
                file: TeamFileNumber(SECOND),
            });
        let world = World::from_package(&package).expect("a valid world");
        let second = second_file_of(&world);
        let selection = selection_of(&world, &second);
        let weights = world.region_weights();
        assert_eq!(selection.cup_weights, &weights.cup);
        assert_eq!(selection.tournament_weights, &weights.tournament);
        assert_eq!((selection.second_file)(ENGLAND), Some(SECOND));
        assert_eq!((selection.second_file)(EUROPE), None);
    }

    /// `run` on World 1996-97 as a career plays it: its national teams' data, the default
    /// params, no pool, the team files `files`, the seasonal pitch.
    pub(super) fn with_world<F, T>(files: &F, run: impl FnOnce(&CareerWorld<'_, F>) -> T) -> T {
        let world = world_1996_97();
        let national = NationalData::of_world(&world).expect("its national seasons");
        let params = CareerParams::default();
        run(&CareerWorld {
            world: &world,
            params: &params,
            settings: CareerSettings::of_world(&world),
            fixes: BugFixes::default(),
            national: &national,
            pool: &[],
            files,
            pitch: Pitch::Seasonal,
            several: b"",
            test_national: None,
        })
    }

    #[test]
    fn the_new_season_reads_the_world_s_national_teams_and_tables() {
        with_world(&NoFiles, |career_world| {
            let national = career_world.national;
            let season = new_season_world(career_world, national_of(national));
            assert!((season.national)(EUROPE));
            assert!(!(season.national)(ENGLAND));
            assert_eq!(season.national_teams, national.teams());
            assert!(season.national_tables.is_some());
            assert_eq!(season.pitch, Pitch::Seasonal);
        });
    }
}
