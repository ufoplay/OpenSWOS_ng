//! A golden career's day on ours: the autopilot's menus' choices recorded, the world's bindings
//! of a day (the offers, the national teams, the board, the play-offs, the season record) and
//! of a sacked manager's season.

use openswos_core::career::continue_career::{
    NextSeason, NextSeasonError, NextSeasonWorld, next_season,
};
use openswos_core::career::europe::EuropeanSeeds;
use openswos_core::career::season_end::{SeasonUpdate, UpdateRecords};
use openswos_core::career::season_flow::{NoFlowComponents, handle_retirement, season_finished};
use season_harness::finishes;

use super::*;

/// The text a tie of three or more scorers gives (upstream's `_aSeveral`).
const SEVERAL: &[u8] = b"SEVERAL";

/// World 1996-97's record of no trophies of a world's own.
struct NoOwnTrophies;

impl RecordComponents for NoOwnTrophies {
    fn super_cup_won(&self, _: bool) -> bool {
        false
    }

    fn title_won(&self) -> bool {
        false
    }

    fn league_phases(&self) -> bool {
        false
    }

    fn conti_trophy_bit(&self) -> Option<u8> {
        None
    }
}

/// The autopilot's menus' choices, as upstream's script, and the menus shown in turn (each at
/// its exit).
#[derive(Default)]
pub(super) struct Recorded {
    /// The choices.
    pub(super) script: Vec<MenuCommand>,
    /// The menus shown.
    pub(super) shown: Vec<Shown>,
}

impl openswos_core::played::selector::MatchPlayer for Recorded {
    fn play(
        &mut self,
        _asked: &openswos_core::played::selector::MatchAsked,
        _squads: &mut openswos_core::sim::Squads,
    ) -> Option<openswos_core::competition::results::Played> {
        panic!("the autopilot plays no match");
    }
}

impl MenuDriver for Recorded {
    fn league(&mut self, menu: &LeagueMenu, competition: &RunningCompetition) -> LeagueCommand {
        let command = Autopilot.league(menu, competition);
        self.script.push(match command {
            LeagueCommand::NextMatch => MenuCommand::LeagueNext,
            LeagueCommand::Result { entry } => MenuCommand::LeagueResult(entry),
            LeagueCommand::ViewResult { entry } => MenuCommand::LeagueViewResult(entry),
            LeagueCommand::Match { .. }
            | LeagueCommand::Watch { .. }
            | LeagueCommand::ViewMatch { .. } => unreachable!("the autopilot plays no match"),
            LeagueCommand::Exit => {
                self.shown.push(Shown::League { view_only: false });
                MenuCommand::LeagueExit
            }
        });
        command
    }

    fn cup(&mut self, menu: &CupMenu, competition: &RunningCompetition) -> CupCommand {
        let command = Autopilot.cup(menu, competition);
        self.script.push(match command {
            CupCommand::Next => MenuCommand::CupNext,
            CupCommand::Result { entry } => MenuCommand::CupResult(entry),
            CupCommand::ViewResult { entry } => MenuCommand::CupViewResult(entry),
            CupCommand::Match { .. }
            | CupCommand::Watch { .. }
            | CupCommand::ViewMatch { .. }
            | CupCommand::ViewWatch { .. } => unreachable!("the autopilot plays no match"),
            CupCommand::Exit => {
                self.shown.push(Shown::Cup { view_only: false });
                MenuCommand::CupExit
            }
        });
        command
    }
}

/// Ours' NEXT MATCH day (`Career_NextMatch`) of the career, its world `golden`'s, its
/// competitions' classes `classes`: the autopilot's choices recorded.
pub(super) fn day_on_ours(
    ours: &mut Ours<'_, '_>,
    (golden, classes): (&Golden, &InPlay),
    recorded: &mut Recorded,
) -> Result<(), MatchDayError> {
    let world = &golden.world;
    let params = CareerParams::default();
    let rules = ours.simulation.session.rules.status;
    let offers = OfferWorld {
        params: &params,
        outside_league: outside_of(world),
        top_twelve: false,
        rules,
    };
    let national = &golden.national;
    let jobs = jobs_of(golden);
    let mut money = NoWorldMoney;
    let reader = ours.play.reader;
    let selection = ours.play.selection;
    let mut records = ResultWorld {
        params: &params,
        reader,
        offers: &offers,
        jobs: &jobs,
        money: &mut money,
        rules,
    };
    let schedule = |size: u8| world.schedules().of_size(size).cloned();
    let friendly = |competition: &RunningCompetition| national.is_friendly(competition);
    let league = league_of(world, ours.state.scalars.sel_team_number);
    let mut split = SplitState::default();
    let mut host = phase_host::Quiet;
    let mut hooks = NoComponents;
    let mut offs_play = RecordPlay {
        reader,
        selection,
        schedules: world.schedules(),
        schedule: &schedule,
        splits: world.splits(),
        phases: NO_PHASES,
        split: &mut split,
        host: &mut host,
        hooks: &mut hooks,
    };
    let mut play_offs = PlayOffsWorld {
        world,
        league,
        pitch: Pitch::Seasonal,
        play: &mut offs_play,
        friendly: &friendly,
    };
    let mut calendar_money = NoWorldMoney;
    let mut calendar_components = NoCalendarComponents;
    let mut fill = |state: &mut CareerState| {
        let held = state.clone();
        let mut split = SplitState::default();
        let zones = Zones {
            splits: world.splits(),
            state: &mut split,
        };
        fill_current_season(
            state,
            (Game::Career, &params, classes),
            (&NoOwnTrophies, SEVERAL),
            zones,
            &|number| held_prices(&held, number),
        )
    };
    let mut calendar = Calendar {
        money: &mut calendar_money,
        components: &mut calendar_components,
        fill: &mut fill,
    };
    let flags = DayFlags {
        running: Running::default(),
        game: Game::Career,
    };
    with_day_play(&mut *ours.play, golden, |play| {
        let mut calls = DayCalls {
            play,
            records: &mut records,
            play_offs: &mut play_offs,
            driver: recorded,
            played: classes,
            calendar: &mut calendar,
        };
        next_match(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            &mut calls,
            (&mut *ours.simulation, flags),
            &mut ours.rng,
        )
    })
}

/// Whether a club of a country and division of `world` plays outside its league.
fn outside_of(world: &World) -> impl Fn(u8, u8) -> bool + Copy + '_ {
    |country: u8, division: u8| world.outside_league(TeamFileNumber(country), division)
}

/// Whether a club of a country and division plays outside its league.
type Outside<'a> = Box<dyn Fn(u8, u8) -> bool + 'a>;

/// The board's confidence in a career.
type Confidence<'a> = Box<dyn Fn(&CareerState) -> Result<i16, BoardError> + 'a>;

/// A team's place in a career's club's league.
type Place<'a> = Box<dyn Fn(&CareerState, u16) -> Result<u16, PlaceError> + 'a>;

/// The job offers' world of the golden careers.
type GoldenJobs<'a> = JobWorld<'a, Outside<'a>, Confidence<'a>, Place<'a>>;

/// The job offers' world of the golden careers' world `golden`: its national teams, the
/// board's confidence and a team's place in the club's league by the career's cache's prices.
fn jobs_of(golden: &Golden) -> GoldenJobs<'_> {
    let world = &golden.world;
    let national = &golden.national;
    JobWorld {
        national: national.teams(),
        picks: national.job_offer_pick(),
        hiring: national.hiring(),
        outside_league: Box::new(outside_of(world)),
        confidence: Box::new(|state: &CareerState| {
            let mut split = SplitState::default();
            let zones = Zones {
                splits: world.splits(),
                state: &mut split,
            };
            confidence_score(state, zones, &|number| held_prices(state, number))
        }),
        place: Box::new(|state: &CareerState, team: u16| {
            let mut split = SplitState::default();
            let zones = Zones {
                splits: world.splits(),
                state: &mut split,
            };
            let primary = CareerSlot::Primary
                .buffer(state)
                .expect("the league's slot");
            find_team(
                Searched::Slot(&primary),
                team,
                (false, false),
                Some(zones),
                &|number| held_prices(state, number),
            )
            .map(|found| found.place)
        }),
    }
}

/// `run` with a day's play of the golden careers' world `golden` (its schedules, its texts' reset
/// names, its friendly), on the harness's play `play` (its split's state, its host, its hooks).
fn with_day_play<F, S, T>(
    play: &mut RecordPlay<'_, F, S>,
    golden: &Golden,
    run: impl FnOnce(&mut DayPlay<'_>) -> T,
) -> T {
    let world = &golden.world;
    let schedule = |size: u8| world.schedules().of_size(size).cloned();
    let friendly = |competition: &RunningCompetition| golden.national.is_friendly(competition);
    let none = |_: &RunningCompetition| false;
    let mut components = NoMatchDayComponents;
    let texts = world.texts();
    let mut day = DayPlay {
        schedule: &schedule,
        splits: world.splits(),
        phases: NO_PHASES,
        split: &mut *play.split,
        host: &mut *play.host,
        hooks: &mut *play.hooks,
        stages: StageRules {
            reset_names: ResetNames {
                tournament: texts.tournament_reset_name(),
                league: texts.league_reset_name(),
                cup: texts.cup_reset_name(),
            },
            own_draw: None,
            splits: world.splits(),
            phases: NO_PHASES,
        },
        friendly: &friendly,
        tour: &none,
        components: &mut components,
    };
    run(&mut day)
}

/// Ours' season's flow `call` (a sacked manager's season played out after his match,
/// `Career_PostMatchUpdate`; the season finished, `SeasonFinished`), its world `golden`'s, its
/// competitions' classes `classes`, its competitions in play `begun`'s.
pub(super) fn flow_on_ours(
    ours: &mut Ours<'_, '_>,
    (golden, classes, begun): (&Golden, &InPlay, &NewSeason),
    call: SeasonFlowCall,
) -> Result<(), FlowError> {
    let params = CareerParams::default();
    let jobs = jobs_of(golden);
    let loaded = Loaded {
        in_play: begun.in_play,
        cups: begun.cups,
    };
    let world = FlowWorld {
        params: &params,
        reader: ours.play.reader,
        jobs: &jobs,
        played: classes,
        loaded: &loaded,
        records: &NoOwnTrophies,
        several: SEVERAL,
    };
    let shown = &mut ours.shown;
    let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
    with_day_play(&mut *ours.play, golden, |play| {
        let playing = (&mut ours.competition, &mut ours.tournament);
        match call {
            SeasonFlowCall::PostMatch => post_match_update(
                &mut ours.state,
                playing,
                &world,
                (play, &mut *ours.simulation),
                (Game::Career, &mut show),
                &mut ours.rng,
            ),
            SeasonFlowCall::Finished => season_finished(
                &mut ours.state,
                playing,
                &world,
                (play, &mut *ours.simulation, &mut NoFlowComponents),
                (Game::Career, &mut show),
                &mut ours.rng,
            )
            .map(|_| ()),
            SeasonFlowCall::Retirement => {
                handle_retirement(&mut ours.state, &world, play, &mut ours.rng)
            }
        }
    })
}

/// Ours' next season (`ContinueCareerNextSeason`), its world `golden`'s, its season's
/// competitions' classes `classes`, its competitions in play `begun`'s, the European cups' seed
/// groups `seeds`, the finishes told `recorded`.
pub(super) fn next_season_on_ours(
    ours: &mut Ours<'_, '_>,
    (golden, classes, begun): (&Golden, &InPlay, &NewSeason),
    (seeds, recorded): (&mut EuropeanSeeds, &mut finishes::Recorded),
) -> Result<NextSeason, NextSeasonError> {
    let world = &golden.world;
    let params = CareerParams::default();
    let national = |file: u8| NATIONAL_FILES.contains(&file);
    let update = SeasonUpdate {
        world,
        national,
        pitch: Pitch::Seasonal,
        in_play: begun.in_play,
    };
    let season = NewSeasonWorld {
        world,
        params: &params,
        pitch: Pitch::Seasonal,
        national,
        national_teams: golden.national.teams(),
        national_tables: None,
        pool: &golden.pool,
        splits: world.splits(),
    };
    let next = NextSeasonWorld {
        update: &update,
        season: &season,
        played: classes,
    };
    let shown = &mut ours.shown;
    let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
    let none = |_: &RunningCompetition| false;
    let mut play = StartPlay {
        play: &mut *ours.play,
        cups: &[],
        friendly: &none,
    };
    let records = UpdateRecords {
        seeds,
        entrants: &mut ours.entrants,
    };
    next_season(
        &mut ours.state,
        (&mut ours.competition, &mut ours.tournament),
        (&next, records),
        (
            &mut play,
            &mut *ours.simulation,
            &mut NoWorldSquad,
            &mut NoWorldMoney,
        ),
        (
            recorded,
            &mut NoNewSeasonComponents,
            &mut NoCareerComponents,
        ),
        (Running::default(), &mut show),
        &mut ours.rng,
    )
}

/// The league of club `club`'s country.
fn league_of(world: &World, club: u16) -> LeagueRef {
    let [country, _] = club.to_be_bytes();
    world
        .country_tables()
        .iter()
        .find(|table| table.number.0 == country)
        .and_then(|table| match &table.content {
            TableContent::Own { leagues, .. } => leagues.first().copied(),
            TableContent::Region(_) => None,
        })
        .expect("the club's country's league")
}
