//! A world's own components on the calendar's day (docs/PLAN.md M8 #6l8; upstream
//! src/career_teams.c `Career_AdvanceToNextTeamSelectionKeyCacheEntry`'s calls, in its order):
//! the B teams' call-ups back (`BTeam_ReturnMatch`), the computer clubs' countdowns
//! (`WorldRules_CpuDay`), then, the day's key known, the cups of the play-offs' slot
//! (`CupD_Step`, `SuperCup_Step`, `Ic2026_Step`, each contest built written into its slot before
//! the next cup steps), the UEFA qualifying ties (`UefaQual_Daily`), the other confederations'
//! cups (`Conti_Daily`), each acting only where the world's data has it. The career club's
//! play-off's advance (`WorldPlayoff_Advance`) is M8 #6l9's.

use openswos_rng::Rng;
use thiserror::Error;

use super::auto_advance::Running;
use super::calendar::{CalendarComponents, CalendarError, last_week, week_now};
use super::conti_season::{MainRecords, SlotContest, TemplateError, into_slot3};
use super::euro_slot::{EuroSlotError, write_tie_step};
use super::match_stats::Game;
use super::mod_rules::computer_clubs_day;
use super::new_season::Placing;
use super::season_end::Quaternary;
use super::season_start::StartPlay;
use super::slot_cups::{SlotCupError, write_slot_cup};
use super::slots::{CareerSlot, SlotError};
use super::squads::BTeamError;
use super::squads::extras::TeamExtras;
use super::state::CareerState;
use super::team_file::TeamFiles;
use super::world_components::WorldComponents;
use super::world_hooks::{freeze_lines, slot_cups, slot_cups_career};
use super::world_host::club_of;
use openswos_competition::level_cup::LevelCupError;
use openswos_competition::running::RunningCompetition;
use openswos_competition::slot_cups::{SlotBuild, SlotCupKind, SlotCupsSeason};
use openswos_competition::start::Pitch;
use openswos_competition::tournament::TournamentState;
use openswos_sim::{ModRules, StatusRules};

/// Why a world's day could not write its contests as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WorldDayError {
    /// The level cup's step.
    #[error(transparent)]
    LevelCup(#[from] LevelCupError),
    /// A cup of the play-offs' slot written into its slot.
    #[error(transparent)]
    SlotCup(#[from] SlotCupError),
    /// A contest written into the European cups' slot.
    #[error(transparent)]
    EuroSlot(#[from] EuroSlotError),
    /// The European cups' slot read.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// The other confederations' main rounds' templates read as records.
    #[error(transparent)]
    Template(#[from] TemplateError),
}

/// The contest the European cups' slot plays now kept in `state`'s session, when it changed.
pub(crate) fn slot3_changed(state: &mut CareerState, changed: Option<Quaternary>) {
    if let Some(quaternary) = changed {
        state.world.session.quaternary = Some(quaternary);
    }
}

/// `error` as the calendar's.
fn world(error: impl Into<WorldDayError>) -> CalendarError {
    CalendarError::from(error.into())
}

/// A world's calendar in a career's session: its components, the computer clubs' rules (the
/// world's settings', the statuses kept), the records' play its contests are written with, the
/// session's pitch, how the career's teams are held and the game. A change of the contest the
/// European cups' slot plays is kept in the session (`_quaternaryCompetitionPtr`).
pub(crate) struct WorldCalendar<'w, 'a, 'p, F, S, X> {
    /// The world's components.
    pub components: WorldComponents<'w, X>,
    /// The computer clubs' rules.
    pub rules: (&'w ModRules, &'w StatusRules),
    /// The records' play.
    pub start: &'w mut StartPlay<'a, 'p, F, S>,
    /// The session's pitch.
    pub pitch: Pitch,
    /// How the career's teams are held, the game.
    pub flags: (Running, Game),
}

impl<'a, 'p, F: TeamFiles, S: Fn(u8) -> Option<u8>, X: TeamExtras>
    WorldCalendar<'_, 'a, 'p, F, S, X>
{
    /// What a slot's contest is set with.
    fn placing(&mut self) -> Placing<'_, 'a, 'p, F, S> {
        Placing {
            world: self.components.world,
            pitch: self.pitch,
            play: &mut *self.start,
            game: self.flags.1,
        }
    }

    /// Cup `cup`'s step of the day of key `key` (its lines frozen in the season shown's): the
    /// contests built.
    fn slot_cup_step(
        &self,
        state: &mut CareerState,
        cup: SlotCupKind,
        key: u8,
        rng: &mut Rng,
    ) -> Result<Vec<SlotBuild>, LevelCupError> {
        let facts = slot_cups_career(state);
        let offsets: Vec<i8> = state
            .scalars
            .diy_league_season_state_table
            .iter()
            .map(|offset| offset.cast_signed())
            .collect();
        let mut lines = Vec::new();
        let parts = &mut state.world;
        let season = SlotCupsSeason {
            session: &parts.session.level_cup,
            offsets: &offsets,
            winners: &parts.season_end.winners,
        };
        let builds = slot_cups(self.components.world, &parts.pools, parts.cups.seasons).step(
            cup,
            (&mut parts.slot_cups, &mut parts.session.holders),
            (&facts, &season),
            key,
            (rng, &mut lines),
        )?;
        freeze_lines(state, lines);
        Ok(builds)
    }

    /// The cups of the play-offs' slot's day of key `key`: each cup's step, its contests
    /// written into their slots before the next steps.
    fn slot_cups_day(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
        key: u8,
        rng: &mut Rng,
    ) -> Result<(), CalendarError> {
        let (running, game) = self.flags;
        for &cup in SlotCupKind::DAY {
            let builds = self.slot_cup_step(state, cup, key, rng).map_err(world)?;
            for build in &builds {
                write_slot_cup(
                    state,
                    (&mut *competition, &mut *tournament),
                    (self.components.world, self.pitch),
                    (&mut *self.start, running, game),
                    build,
                    rng,
                )
                .map_err(world)?;
            }
        }
        Ok(())
    }

    /// The UEFA qualifying ties' day: the career club's next tie, or its ties over, written into
    /// the European cups' slot.
    fn qualifying_day(
        &mut self,
        state: &mut CareerState,
        playing: (&mut RunningCompetition, &mut TournamentState),
        rng: &mut Rng,
    ) -> Result<(), CalendarError> {
        let Some(contests) = self.components.world.qualifying_ties() else {
            return Ok(());
        };
        let scalars = &state.scalars;
        let (club, national) = (scalars.sel_team_number, scalars.is_national_selector != 0);
        let Some(step) = state.world.qualifying.daily(club, national) else {
            return Ok(());
        };
        let changed = write_tie_step(state, playing, &mut self.placing(), (contests, &step), rng)
            .map_err(world)?;
        slot3_changed(state, changed);
        Ok(())
    }

    /// The other confederations' cups' day: the career club's next game written into the
    /// European cups' slot.
    fn conti_day(
        &mut self,
        state: &mut CareerState,
        playing: (&mut RunningCompetition, &mut TournamentState),
        rng: &mut Rng,
    ) -> Result<(), CalendarError> {
        let world_data = self.components.world;
        let (Some(cups), Some(templates)) = (
            world_data.continental_cups(),
            world_data.continental_templates(),
        ) else {
            return Ok(());
        };
        let Some(records) = MainRecords::of(world_data).map_err(world)? else {
            return Ok(());
        };
        let view = CareerSlot::EuroCups
            .buffer(state)
            .map_err(world)?
            .competition();
        let slot = SlotContest {
            comp_id: view.comp_id(),
            winner: view.winner_team(),
        };
        let weeks = (week_now(&state.scalars)?, last_week(&state.scalars)?);
        let club = club_of(state);
        let Some(next) =
            state
                .world
                .conti
                .daily(cups, (club, Some(slot)), weeks, records.templates())
        else {
            return Ok(());
        };
        let mut extras = std::mem::take(&mut state.world.season_extras);
        let written = into_slot3(
            state,
            playing,
            &mut self.placing(),
            (&mut extras, (next, templates)),
            rng,
        );
        state.world.season_extras = extras;
        slot3_changed(state, written.map_err(world)?);
        Ok(())
    }
}

impl<F: TeamFiles, S: Fn(u8) -> Option<u8>, X: TeamExtras> CalendarComponents
    for WorldCalendar<'_, '_, '_, F, S, X>
{
    /// Upstream `BTeam_ReturnMatch`.
    fn match_returned(&mut self, state: &mut CareerState, rng: &mut Rng) -> Result<(), BTeamError> {
        let components = self.components;
        let (params, numbering) = (components.params, components.world.team_numbering());
        components.with_squads(state, |squads, state| {
            squads.return_match(state, (params, numbering), rng)
        })
    }

    /// Upstream `WorldRules_CpuDay`.
    fn computer_day(
        &mut self,
        state: &mut CareerState,
        rng: &mut Rng,
    ) -> Result<(), CalendarError> {
        Ok(computer_clubs_day(state, self.rules, rng)?)
    }

    /// Upstream's order: `CupD_Step`, `SuperCup_Step`, `Ic2026_Step`, `UefaQual_Daily`,
    /// `Conti_Daily`.
    fn day_played(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
        key: u8,
        rng: &mut Rng,
    ) -> Result<(), CalendarError> {
        self.slot_cups_day(state, (&mut *competition, &mut *tournament), key, rng)?;
        self.qualifying_day(state, (&mut *competition, &mut *tournament), rng)?;
        self.conti_day(state, (competition, tournament), rng)
    }
}

#[cfg(test)]
mod tests {
    use openswos_common::BugFixes;
    use openswos_world_rules_resource as rules_file;

    use super::*;
    use crate::euro_slot::tests::placed;
    use crate::params::CareerParams;
    use crate::roster::tests::career;
    use crate::world_components::CareerSettings;
    use openswos_sim::{PLAYER_LEN, StatusMode};
    use openswos_world::World;
    use openswos_world::fixture::package;

    /// The career club's team word in these tests.
    const CLUB: u16 = 0x1203;

    /// The second qualifying tie's competition (the tests' world's).
    const TIE: u8 = 240;

    /// Team files without players past their 16.
    struct NoExtras;

    impl TeamExtras for NoExtras {
        fn extras(&self, _: u8, _: u8) -> Vec<[u8; PLAYER_LEN]> {
            Vec::new()
        }

        fn born(&self, _: u8, _: u8) -> Vec<u16> {
            Vec::new()
        }
    }

    /// `state`'s day of key `key` in `world`, its computer clubs' rules none: the contest the
    /// European cups' slot plays after it changed.
    fn day(
        world: &World,
        state: &mut CareerState,
        key: u8,
        rng: &mut Rng,
    ) -> Result<Option<Quaternary>, CalendarError> {
        let params = CareerParams::default();
        let status = StatusRules {
            mode: StatusMode::Injuries,
            training: false,
            no_injuries_cards: false,
        };
        placed(world, |placing| {
            let mut calendar = WorldCalendar {
                components: WorldComponents {
                    world,
                    params: &params,
                    settings: CareerSettings {
                        finance: None,
                        replacements_from_squad: false,
                    },
                    fixes: BugFixes::default(),
                    extras: &NoExtras,
                },
                rules: (&ModRules::NONE, &status),
                start: &mut *placing.play,
                pitch: Pitch::Seasonal,
                flags: (Running::default(), Game::Career),
            };
            calendar.match_returned(state, rng)?;
            calendar.computer_day(state, rng)?;
            calendar.day_played(
                state,
                (
                    &mut RunningCompetition::default(),
                    &mut TournamentState::default(),
                ),
                key,
                rng,
            )?;
            Ok(state.world.session.quaternary)
        })
    }

    #[test]
    fn a_world_of_no_components_leaves_the_career_as_it_was() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        state.scalars.sel_team_number = CLUB;
        let (before, mut rng) = (state.clone(), Rng::default());
        assert_eq!(day(&world, &mut state, 1, &mut rng), Ok(None));
        assert_eq!(state, before);
        assert_eq!(rng, Rng::default());
    }

    #[test]
    fn the_qualifying_tie_decided_is_read_once_on_the_day() {
        let mut package = package();
        let contest = |competition: u8| rules_file::TieContest {
            competition,
            names: [format!("QUAL. {competition}"), format!("Q{competition}")],
        };
        package.rules.league_phases = Some(rules_file::LeaguePhases {
            contests: vec![rules_file::PhaseContest {
                competition: 0,
                pots: 4,
            }],
            qualifying_ties: vec![contest(239), contest(TIE), contest(241)],
        });
        let world = World::from_package(&package).expect("a valid world");
        let contests = world.qualifying_ties().expect("the ties");
        let mut state = career();
        state.scalars.sel_team_number = CLUB;
        let before = state.clone();
        state
            .world
            .qualifying
            .tie_decided((contests, TIE), (2, CLUB, true), CLUB);
        assert_ne!(state, before, "the tie's winner kept");
        assert_eq!(day(&world, &mut state, 1, &mut Rng::default()), Ok(None));
        assert_eq!(state, before, "another career's bracket: no tie to write");
    }
}
