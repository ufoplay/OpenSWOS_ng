//! A career on the CLI (docs/PLAN.md M8 #5c): a club's career begun on a new career's storage,
//! then played under the autopilot from hub to hub, as upstream's golden careers play it
//! (src/career_autopilot.c `CareerAutopilot_Tick`, `at_hub`): NEXT MATCH (the day, the career
//! after its match, a sacked manager's season played out), FINISH SEASON, JOB OFFERS (a sacked
//! manager's next job), CONTINUE CAREER (the next season; after the career's last, the manager
//! retired), to the seasons asked or the career's end. Its generators begin as the autopilot
//! pins them ([`pinned_generators`]). Each step is core's ([`session`]); the CLI holds the
//! career between them.

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_career_save_resource::{CareerSave, ExactContinuation};
use openswos_core::career::auto_advance::{Show, Shown};
use openswos_core::career::autopilot::{
    Autopilot, HubAction, club_simulated, consider_offers, hub_action, national_call_ups,
    pinned_generators, take_offer,
};
use openswos_core::career::career_start::{load_user_tactics, seed_by_clock};
use openswos_core::career::chairman::ChairmanMessage;
use openswos_core::career::continue_career::retire;
use openswos_core::career::europe::EuropeanSeeds;
use openswos_core::career::european_entries::Entrants;
use openswos_core::career::from_record::Loads;
use openswos_core::career::job_offers::generate::TestNationalJob;
use openswos_core::career::match_stats;
use openswos_core::career::new_season::loaded::Loaded;
use openswos_core::career::new_season::primary_country;
use openswos_core::career::opening::template_contests;
use openswos_core::career::options::GameOptions;
use openswos_core::career::save::continuation::{
    continue_exactly, exact_continuation, keep_random_state, load_random_state,
};
use openswos_core::career::save::{SavedPicks, from_save};
use openswos_core::career::session::{self, CareerParts, CareerWorld, FlowCall, SessionError};
use openswos_core::career::squads::extras::TeamExtras;
use openswos_core::career::state::CareerState;
use openswos_core::career::team_file::{TeamFiles, TeamReader};
use openswos_core::career::world_components::CareerSettings;
use openswos_core::career::world_season_end::WorldSeasonEnd;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::team_pool::PoolSources;
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_core::data::CpuTactics;
use openswos_core::sim::tables::ELEVEN;
use openswos_core::sim::{
    Day, GameType, ModRules, Session, SimRules, Simulation, Squads, StatusMode, StatusRules,
    formation_orders,
};
use openswos_game_style::Release;
use openswos_rng::Rng;
use openswos_tac_resource::TeamTactics;

use crate::error::CliError;
use crate::game::Game;
use crate::manager::Manager;

/// The text a tie of three or more best scorers gives (upstream `_aSeveral`, the game's
/// English text, src/swos_amiga_strings.c).
pub(crate) const SEVERAL: &[u8] = b"SEVERAL";

/// The game clock a command line's career keeps at its hubs (`_currentGameTick`): none, its
/// matches simulated, no frame run.
const NO_GAME_CLOCK: u16 = 0;

/// The match days a season plays at most (a season's calendar holds fewer): past them, a hub
/// never ends its season.
const MOST_DAYS: usize = 200;

/// How a career begins: a club taken on, or a saved career resumed.
#[derive(Debug, Clone)]
pub enum CareerStart {
    /// A new career at the club of this team number.
    New(u16),
    /// The career of this save (checked against the world: [`read_save`](crate::save::read_save)).
    Load(Box<CareerSave>),
}

/// How a career is played.
#[derive(Debug, Clone)]
pub struct CareerOptions {
    /// How it begins.
    pub start: CareerStart,
    /// The seasons to play: the career stops at the hub of the last one's end.
    pub seasons: usize,
    /// The game's clock (upstream `_currentTick`, which the autopilot pins): the career's
    /// tick throughout.
    pub tick: u16,
    /// The release whose formations the session's tactics are (the game style's).
    pub formations: Release,
    /// The manager a new career begins with.
    pub manager: Manager,
    /// The game's options: the career's competitions play on its pitch.
    pub game: GameOptions,
    /// The SWOS 96/97 Mod's rules the world plays.
    pub mod_rules: ModRules,
    /// The player's settings the career begins with.
    pub settings: CareerSettings,
    /// Whether its save keeps, and a save loaded gives back, the career's random state and
    /// clocks (upstream's `[career] exact_continuation`), so that it plays on exactly.
    pub exact: bool,
    /// Whether the manager's own national team offers him its job as soon as offers come, and he
    /// takes it: the test switch of upstream's golden national coaches' careers
    /// (`SWOS_TEST_NATIONAL_JOB`), not the game's.
    pub national_job: bool,
}

/// What the chairman told the manager, in turn: each message and the season it came in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// The season shown (`_currentSeasonShowing`).
    pub season: u16,
    /// The message.
    pub message: ChairmanMessage,
}

/// What a career's save is written of ([`save_bytes`](crate::save::save_bytes)), at one of its
/// hubs.
#[derive(Debug)]
pub struct Saving<'a> {
    /// The career's state.
    pub state: &'a mut CareerState,
    /// The country of the competition its primary slot plays ([`Career::country`]).
    pub country: Option<u8>,
    /// The SWOS 96/97 Mod's rules it plays, which its save names.
    pub rules: ModRules,
    /// What its save keeps to go on exactly, when asked.
    pub exact: Option<ExactContinuation>,
}

/// What is done at a season's end's hub, the career's save in hand: the seasons that ended
/// before it in this run, the save's parts.
pub type AtSeasonEnd<'a> = dyn FnMut(usize, Saving<'_>) -> Result<(), CliError> + 'a;

/// How far a career went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// The seasons asked were played.
    Seasons,
    /// The manager retired after the career's last season.
    Retired,
    /// The career is over: sacked, no offer taken and none left.
    Over,
}

/// A career played: its state at its last hub, the seasons ended, the sackings, how it ended,
/// the chairman's messages, the country of the competition its primary slot plays (the save's).
#[derive(Debug, Clone)]
pub struct Career {
    /// The state.
    pub state: CareerState,
    /// The seasons ended.
    pub seasons: usize,
    /// The sackings.
    pub sackings: usize,
    /// How it ended.
    pub ending: Ending,
    /// The chairman's messages.
    pub said: Vec<Said>,
    /// The country of the competition the primary slot plays: its last season's start's (the
    /// save's, as upstream's writer reads `_currentCompetitionPtr`, which a season's start
    /// sets and a sacking or a retirement leaves).
    pub country: Option<u8>,
    /// The SWOS 96/97 Mod's rules it played, which its save names.
    pub rules: ModRules,
    /// What its save keeps to go on exactly, when asked.
    pub exact: Option<ExactContinuation>,
}

impl Career {
    /// What its save is written of.
    pub fn saving(&mut self) -> Saving<'_> {
        Saving {
            state: &mut self.state,
            country: self.country,
            rules: self.rules,
            exact: self.exact.clone(),
        }
    }
}

/// The career `options` asks for, of `game`'s world, played.
///
/// # Errors
///
/// A [`CliError`]: a world whose team files change on load, no European cups' seed groups, a
/// step refused, a hub that never ends its season.
pub fn play(game: &Game, options: &CareerOptions) -> Result<Career, CliError> {
    play_saving(game, options, &mut |_, _| Ok(()))
}

/// The career `options` asks for, of `game`'s world, played ([`play`]), `at_end` called at each
/// season's end's hub as upstream's golden careers write each season's save there
/// (src/career_autopilot.c `at_hub`).
///
/// # Errors
///
/// As [`play`]; `at_end`'s own.
pub fn play_saving(
    game: &Game,
    options: &CareerOptions,
    at_end: &mut AtSeasonEnd<'_>,
) -> Result<Career, CliError> {
    let files = game.files();
    let national_job = options.national_job.then(TestNationalJob::default);
    let world = CareerWorld {
        world: game.data.world(),
        params: &game.params,
        settings: options.settings,
        fixes: game.fixes,
        national: &game.national,
        pool: &game.pool,
        files: &files,
        pitch: options.game.pitch,
        several: SEVERAL,
        test_national: national_job.as_ref(),
    };
    let mut seeds = EuropeanSeeds::of_world(world.world).ok_or(CliError::NoSeeds)?;
    // The game's own formations whatever upstream's CPU tactics option says: its career's
    // autopilot plays them (`TacticsExpert_MatchBegin`).
    let mut table =
        game.data
            .tactics()
            .session_table(options.formations, CpuTactics::Normal, game.fixes);
    let mut state = match &options.start {
        CareerStart::New(_) => {
            let mut state = CareerState::fresh();
            options.game.apply(&mut state.scalars);
            options.manager.apply(&mut state.scalars);
            state
        }
        CareerStart::Load(save) => {
            let state = from_save(save, template_contests(world.world)?)?;
            load_user_tactics(&state, &mut table)?;
            state
        }
    };
    let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
    let mut tournament = TournamentState::from_image(&[0; STATE_LEN]);
    let mut rng = pinned_generators();
    let mut tick = options.tick;
    match &options.start {
        CareerStart::New(_) => seed_by_clock(&mut rng, tick),
        CareerStart::Load(save) => {
            load_random_state(&state, &mut rng);
            if let Some(saved) = save.exact_continuation.as_ref().filter(|_| options.exact) {
                (tick, _) = continue_exactly(saved, &mut rng, &mut seeds);
            }
        }
    }
    let mut entrants = Entrants::fresh();
    let mut said = Vec::new();
    // The career's start (or its load) reads no result: its session's tactics are the table it
    // begins.
    let (season, fallback) = {
        let mut results = results(&[], &[], options.mod_rules);
        let mut parts = CareerParts {
            state: &mut state,
            competition: &mut competition,
            tournament: &mut tournament,
            results: &mut results,
            rng: &mut rng,
            entrants: &mut entrants,
        };
        match &options.start {
            CareerStart::New(club) => {
                let opening = game.opening.opening(*club, tick);
                let begun = session::begin(&mut parts, &world, (&opening, &mut table))?;
                said.push(Said {
                    season: parts.state.scalars.current_season_showing,
                    message: begun.message,
                });
                let [club_country, _] = club.to_be_bytes();
                (begun.competitions(), club_country)
            }
            CareerStart::Load(save) => {
                let country = save.primary_country_code;
                let picks = SavedPicks::of(save);
                (
                    session::resume(&mut parts, &world, (country, picks))?,
                    country,
                )
            }
        }
    };
    // A save made at a season's end resumes there: that season ended before this run.
    let counted = matches!(options.start, CareerStart::Load(_))
        && match hub_action(&state, world.params) {
            HubAction::ContinueCareer | HubAction::TakeJob => true,
            HubAction::NextMatch | HubAction::FinishSeason | HubAction::Over => false,
        };
    let mut hubs = Hubs {
        season,
        fallback,
        counted,
        seasons: 0,
        sackings: 0,
        national_offer: NationalOffer::default(),
        said,
        country: primary_country(&state, world.world, fallback),
    };
    let ending = {
        let orders = formation_orders(&table);
        let mut results = results(&table, &orders, options.mod_rules);
        let mut parts = CareerParts {
            state: &mut state,
            competition: &mut competition,
            tournament: &mut tournament,
            results: &mut results,
            rng: &mut rng,
            entrants: &mut entrants,
        };
        let mut run = Run {
            options,
            tick,
            seeds: &mut seeds,
            at_end,
        };
        hubs.play(&mut parts, &world, &mut run)?
    };
    let Hubs {
        seasons,
        sackings,
        mut said,
        country,
        ..
    } = hubs;
    if ending == Ending::Retired {
        let message = retire(&mut state, &game.params, (tick, &mut table), &mut rng)?;
        said.extend(message.map(|message| Said {
            season: state.scalars.current_season_showing,
            message,
        }));
    }
    let exact = kept(&mut state, &rng, (options, tick, &seeds));
    Ok(Career {
        state,
        seasons,
        sackings,
        ending,
        said,
        country,
        rules: options.mod_rules,
        exact,
    })
}

/// The career's random state kept in `state` for its save; what the save keeps besides to go on
/// exactly, when `options` asks for it, at the game's clock `tick` and the European cups'
/// `seeds`.
fn kept(
    state: &mut CareerState,
    rng: &Rng,
    (options, tick, seeds): (&CareerOptions, u16, &EuropeanSeeds),
) -> Option<ExactContinuation> {
    keep_random_state(state, rng);
    options
        .exact
        .then(|| exact_continuation(rng, (tick, NO_GAME_CLOCK), seeds))
}

/// What the hubs are played with: the options, the game's clock, the European cups' seeds, what
/// is done at each season's end.
struct Run<'a, 'f> {
    /// The options.
    options: &'a CareerOptions,
    /// The game's clock.
    tick: u16,
    /// The European cups' seeds.
    seeds: &'a mut EuropeanSeeds,
    /// What is done at each season's end.
    at_end: &'a mut AtSeasonEnd<'f>,
}

/// How far the national team's offer of upstream's golden national coaches' careers is
/// (`SWOS_TEST_NATIONAL_JOB`): each step the autopilot's once (its `considered`,
/// `s_nationalTaken`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum NationalOffer {
    /// Not seen yet.
    #[default]
    Awaited,
    /// Considered at the season's hub.
    Considered,
    /// Accepted at the season's end's hub.
    Accepted,
}

/// The career's hubs as the autopilot plays them: the season's competitions in play, the
/// country of a career of no club, the seasons ended, the sackings, the chairman's messages,
/// the primary competition's country.
struct Hubs {
    /// The season's competitions in play.
    season: Loaded,
    /// The country a career of no club plays in (the club's it began at, a save's).
    fallback: u8,
    /// The season whose end's hub the career is at is counted (or ended before this run, a
    /// save's).
    counted: bool,
    /// The seasons ended.
    seasons: usize,
    /// The sackings.
    sackings: usize,
    /// How far the golden careers' national team's offer is.
    national_offer: NationalOffer,
    /// The chairman's messages.
    said: Vec<Said>,
    /// The country of the competition the primary slot plays, as the season started.
    country: Option<u8>,
}

impl Hubs {
    /// The hubs' actions in turn, to the seasons `run`'s options ask for or the career's end (the
    /// manager's retirement the caller's: it needs the session's tactics).
    fn play<F: TeamFiles + TeamExtras + PoolSources>(
        &mut self,
        parts: &mut CareerParts<'_, '_>,
        world: &CareerWorld<'_, F>,
        run: &mut Run<'_, '_>,
    ) -> Result<Ending, CliError> {
        let (options, tick) = (run.options, run.tick);
        let last = world
            .params
            .unsigned(UnsignedKnob::NumSeasons)
            .wrapping_sub(1);
        let mut show = |_: &mut RunningCompetition, _: Shown| {};
        let days = MOST_DAYS.saturating_mul(options.seasons.max(1));
        for _ in 0..days {
            club_simulated(parts.state);
            let played = session::played_of(parts.state, (world.world, world.fixes), &self.season)
                .map_err(SessionError::from)?;
            let action = hub_action(parts.state, world.params);
            if matches!(action, HubAction::NextMatch | HubAction::FinishSeason)
                && self.national_coach_at_hub(parts, world)?
            {
                continue;
            }
            match action {
                HubAction::NextMatch => {
                    session::next_match(parts, world, (&played, &mut Autopilot))?;
                    let rng = &mut *parts.rng;
                    let after = world
                        .components()
                        .with_squads(parts.state, |squads, state| {
                            session::after_match((state, rng), world, (&self.season, tick), squads)
                        })?;
                    self.tell(parts.state, after.warning);
                    if parts.state.scalars.youre_sacked != 0 {
                        self.sackings += 1;
                        let call: (FlowCall, Show<'_>) = (FlowCall::PostMatch, &mut show);
                        session::season_flow(parts, world, (&played, &self.season), call)?;
                    }
                }
                HubAction::FinishSeason => {
                    let call: (FlowCall, Show<'_>) = (FlowCall::Finished, &mut show);
                    session::season_flow(parts, world, (&played, &self.season), call)?;
                }
                HubAction::TakeJob => {
                    if self.season_ended(parts, run)? && self.seasons >= options.seasons {
                        return Ok(Ending::Seasons);
                    }
                    take_offer(parts.state, &reader_of(world))?;
                }
                HubAction::ContinueCareer => {
                    let ended = self.season_ended(parts, run)?;
                    // Upstream's autopilot (career_autopilot.c `at_hub`) is done at the hub once
                    // the seasons asked are played, before the last season's CONTINUE CAREER
                    // retires the manager.
                    if ended && self.seasons >= options.seasons {
                        return Ok(Ending::Seasons);
                    }
                    if parts.state.scalars.current_season_showing == last {
                        return Ok(Ending::Retired);
                    }
                    if self.national_offer != NationalOffer::Accepted
                        && national_job_offered(parts.state, world)
                    {
                        self.national_offer = NationalOffer::Accepted;
                        take_offer(parts.state, &reader_of(world))?;
                        continue;
                    }
                    self.counted = false;
                    let mut season_end = WorldSeasonEnd {
                        components: world.components(),
                        sources: world.files,
                    };
                    let next = session::next_season(
                        parts,
                        world,
                        (&played, &self.season),
                        (&mut *run.seeds, &mut season_end),
                        &mut show,
                    )?;
                    self.tell(parts.state, next.said);
                    self.country = primary_country(parts.state, world.world, self.fallback);
                    self.season = next.begun.competitions();
                    self.tell(parts.state, Some(next.begun.message));
                }
                HubAction::Over => return Ok(Ending::Over),
            }
        }
        Err(CliError::Runaway(days))
    }

    /// What the autopilot does at the season's hub before its action, for a national coach or
    /// the one the golden careers make (`national_offer`, `national_callups`): his nation's
    /// offer considered, his squad short of its places called up. Whether the hub comes again.
    fn national_coach_at_hub<F: TeamFiles + TeamExtras + PoolSources>(
        &mut self,
        parts: &mut CareerParts<'_, '_>,
        world: &CareerWorld<'_, F>,
    ) -> Result<bool, CliError> {
        let reader = reader_of(world);
        if self.national_offer == NationalOffer::Awaited && national_job_offered(parts.state, world)
        {
            self.national_offer = NationalOffer::Considered;
            consider_offers(parts.state, &reader, world.params)?;
            return Ok(true);
        }
        let tactics = parts.results.session.tactics;
        let called_up = national_call_ups(parts.state, (&reader, world.world), tactics)?;
        Ok(called_up != 0)
    }

    /// The season whose end's hub the career is at counted, once, `run`'s season's end done with
    /// its save's parts: whether it was now.
    fn season_ended(
        &mut self,
        parts: &mut CareerParts<'_, '_>,
        run: &mut Run<'_, '_>,
    ) -> Result<bool, CliError> {
        let now = !std::mem::replace(&mut self.counted, true);
        if now {
            let exact = kept(parts.state, parts.rng, (run.options, run.tick, &*run.seeds));
            let saving = Saving {
                state: &mut *parts.state,
                country: self.country,
                rules: run.options.mod_rules,
                exact,
            };
            (run.at_end)(self.seasons, saving)?;
            self.seasons += 1;
        }
        Ok(now)
    }

    /// The chairman's `message`, when told, at the season `state` shows.
    fn tell(&mut self, state: &CareerState, message: Option<ChairmanMessage>) {
        self.said.extend(message.map(|message| Said {
            season: state.scalars.current_season_showing,
            message,
        }));
    }
}

/// The reader of a career's hub's teams: `world`'s files, no automatic advance running.
fn reader_of<'a, F>(world: &CareerWorld<'a, F>) -> TeamReader<'a, F> {
    TeamReader {
        files: world.files,
        numbering: world.world.team_numbering(),
        game: match_stats::Game::Career,
        auto_advance: false,
    }
}

/// Whether a club's coach of a golden national coach's career (`world`'s switch on) has job
/// offers.
fn national_job_offered<F>(state: &CareerState, world: &CareerWorld<'_, F>) -> bool {
    let scalars = &state.scalars;
    world.test_national.is_some()
        && scalars.is_national_selector == 0
        && (scalars.num_new_job_offers != 0 || scalars.num_job_offers != 0)
}

/// The results of a career's matches: the session's tactics `tactics` and their formations'
/// orders `orders`, a career's game, its statuses' rules the original's but for the SWOS 96/97
/// Mod's rules `mod_rules` (the computer's statuses kept as they say, upstream
/// `WorldRules_CpuOpen`); its squads, loads and day the career's at each day
/// ([`session::ready_results`], the slot's readying).
pub(crate) fn results<'a>(
    tactics: &'a [TeamTactics],
    orders: &'a [[u8; ELEVEN]],
    mod_rules: ModRules,
) -> Simulation<'a, Loads> {
    let session = Session {
        tactics,
        orders,
        rules: SimRules {
            status: StatusRules {
                mode: StatusMode::Injuries,
                training: false,
                no_injuries_cards: false,
            },
            game: GameType::Career,
            computer: mod_rules.computer(),
        },
        mod_rules,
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

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_core::sim::ComputerStatuses;

    #[test]
    fn a_career_s_results_are_a_career_game_s_of_the_original_s_status_rules() {
        let results = results(&[], &[], ModRules::NONE);
        let rules = results.session.rules;
        assert_eq!(rules.game, GameType::Career);
        assert_eq!(
            rules.status,
            StatusRules {
                mode: StatusMode::Injuries,
                training: false,
                no_injuries_cards: false,
            }
        );
        assert_eq!(
            rules.computer,
            ComputerStatuses {
                cards: false,
                injuries: false,
            }
        );
        assert!(!results.session.statuses_apply);
        assert_eq!(results.session.mod_rules, ModRules::NONE);
    }

    #[test]
    fn a_world_s_rules_keep_the_computer_s_statuses_as_they_say() {
        let cards = ModRules {
            stoppage: false,
            cpu_cards: true,
            cpu_injuries: false,
            keeper_injuries: true,
        };
        let results = results(&[], &[], cards);
        assert_eq!(results.session.mod_rules, cards);
        assert_eq!(
            results.session.rules.computer,
            ComputerStatuses {
                cards: true,
                injuries: false,
            }
        );
    }
}
