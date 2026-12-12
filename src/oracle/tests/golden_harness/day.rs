//! A golden career's steps on ours, through the career's sequence (`core::career::session`):
//! the autopilot's menus' choices recorded, the session's world the golden careers' (the
//! national teams' data, the pool, the game's team files), a sacked manager's season, the next
//! season.

use crate::season_harness::{Files, finishes};
use openswos_common::BugFixes;
use openswos_core::career::continue_career::NextSeason;
use openswos_core::career::europe::EuropeanSeeds;
use openswos_core::career::session::{self, CareerParts, CareerWorld, FlowCall, SessionError};
use openswos_core::career::world_components::CareerSettings;
use openswos_core::career::world_season_end::WorldSeasonEnd;

use super::*;

/// The text a tie of three or more scorers gives (upstream's `_aSeveral`).
const SEVERAL: &[u8] = b"SEVERAL";

/// The autopilot's menus' choices, as upstream's script, and the menus shown in turn (each at
/// its exit).
#[derive(Default)]
pub struct Recorded {
    /// The choices.
    pub script: Vec<MenuCommand>,
    /// The menus shown.
    pub shown: Vec<Shown>,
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

/// The session's world of the golden careers' world `golden` (its national coach's test switch
/// with it), its params `params`, the team files `files`.
pub fn career_world<'a, F>(
    golden: &'a Golden,
    params: &'a CareerParams,
    files: &'a F,
) -> CareerWorld<'a, F> {
    CareerWorld {
        world: &golden.world,
        params,
        settings: CareerSettings::of_world(&golden.world),
        fixes: BugFixes::UPSTREAM_RIGS,
        national: &golden.national,
        pool: &golden.pool,
        files,
        pitch: Pitch::Seasonal,
        several: SEVERAL,
        test_national: golden.national_job.as_ref(),
    }
}

/// Ours as the session plays it, its team files, its menus shown.
pub fn session_of<'o, 'p>(
    ours: &'o mut Ours<'_, 'p>,
) -> (CareerParts<'o, 'p>, &'p Files, &'o mut Vec<Shown>) {
    let Ours {
        state,
        competition,
        tournament,
        play,
        simulation,
        rng,
        entrants,
        shown,
        ..
    } = ours;
    let parts = CareerParts {
        state,
        competition,
        tournament,
        results: simulation,
        rng,
        entrants,
    };
    (parts, play.reader.files, shown)
}

/// Ours' NEXT MATCH day (`Career_NextMatch`) of the career, its world `golden`'s, its
/// competitions' classes `classes`: the autopilot's choices recorded.
pub fn day_on_ours(
    ours: &mut Ours<'_, '_>,
    (golden, classes): (&Golden, &InPlay),
    recorded: &mut Recorded,
) -> Result<(), SessionError> {
    let params = CareerParams::default();
    let (mut parts, files, _) = session_of(ours);
    let world = career_world(golden, &params, files);
    session::next_match(&mut parts, &world, (classes, recorded))
}

/// Ours' season's flow `call` (a sacked manager's season played out after his match,
/// `Career_PostMatchUpdate`; the season finished, `SeasonFinished`), its world `golden`'s, its
/// competitions' classes `classes`, its competitions in play `begun`'s.
pub fn flow_on_ours(
    ours: &mut Ours<'_, '_>,
    (golden, classes, begun): (&Golden, &InPlay, &NewSeason),
    call: FlowCall,
) -> Result<(), SessionError> {
    let params = CareerParams::default();
    let (mut parts, files, shown) = session_of(ours);
    let world = career_world(golden, &params, files);
    let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
    let season = begun.competitions();
    session::season_flow(&mut parts, &world, (classes, &season), (call, &mut show)).map(|_| ())
}

/// Ours' next season (`ContinueCareerNextSeason`), its world `golden`'s, its season's
/// competitions' classes `classes`, its competitions in play `begun`'s, the European cups' seed
/// groups `seeds`, the finishes told `recorded`.
pub fn next_season_on_ours(
    ours: &mut Ours<'_, '_>,
    (golden, classes, begun): (&Golden, &InPlay, &NewSeason),
    (seeds, recorded): (&mut EuropeanSeeds, &mut finishes::Recorded),
) -> Result<NextSeason, SessionError> {
    let params = CareerParams::default();
    let (mut parts, files, shown) = session_of(ours);
    let world = career_world(golden, &params, files);
    let mut show = |_: &mut RunningCompetition, menu| shown.push(menu);
    let mut components = WorldSeasonEnd {
        components: world.components(),
        sources: files,
    };
    let mut season_end = finishes::Recording {
        components: &mut components,
        recorded,
    };
    session::next_season(
        &mut parts,
        &world,
        (classes, &begun.competitions()),
        (seeds, &mut season_end),
        &mut show,
    )
}
