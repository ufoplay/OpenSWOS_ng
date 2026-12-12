//! A world's own components of a loaded career's slots (docs/PLAN.md M8 #6l12; upstream
//! src/career_init.c `Rebuild_CompetitionSlotPointers`' calls, in its order): a world's cup
//! played only by its clubs (`WorldCups_Plays`), the career club's state contest in the league
//! cup's slot (`States_RestoreContest`), the play-offs' slot's contest under way
//! (`WorldPlayoff_RestoreSlot`, `CupD_RestoreSlot`, `SuperCup_RestoreSlot`,
//! `Ic2026_RestoreSlot`), the European cups' slot's world tie (`UefaQual_RestoreTie`,
//! `Conti_RestoreTie`, `WorldPlayoff_GroupsRecord`), each acting only where the world's data
//! has it.

use openswos_common::TeamFileNumber;
use thiserror::Error;

use super::calendar::{CalendarError, slot_in_calendar, week_now};
use super::contest_slot::{GROUPS_INDEX, GroupsSlotError, groups_contest, groups_template};
use super::conti_season::{MAIN_INDEX, MainRecords, TIE_INDEX, TemplateError};
use super::euro_slot::BuiltContest;
use super::new_season::loaded::{LoadComponents, LoadError};
use super::retired_rows::HeldNames;
use super::slots::CareerSlot;
use super::state::CareerState;
use super::world_components::WorldComponents;
use super::world_contest::{no_names, plays_world_cup};
use super::world_hooks::slot_cups;
use super::world_host::club_of;
use openswos_competition::league_playoffs::PlayoffRules;
use openswos_competition::national_cups::CupsError;
use openswos_competition::rules_library::RulesError;
use openswos_competition::slot_cup::SlotCup;
use openswos_competition::slot_cups::PlayOffsHolder;
use openswos_competition::tournament::RecordError;
use openswos_competition::world_playoff::{ContestKind, LevelNames, contest_names};
use openswos_world::{CompetitionRef, ContestSlot};

/// The European cups' slot's indices of a world's qualifying ties (`_euroCupSlotIndex` 4 to
/// 6).
const QUALIFYING_TIES: std::ops::RangeInclusive<u16> = 4..=6;

/// Why a world's component of a loaded career's slots could not answer as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WorldLoadError {
    /// A world's cup's clubs past its data.
    #[error(transparent)]
    Cups(#[from] CupsError),
    /// The calendar read past its cache.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// The other confederations' main rounds' templates read as records.
    #[error(transparent)]
    Template(#[from] TemplateError),
    /// The play-offs' contests of groups' template.
    #[error(transparent)]
    Groups(#[from] GroupsSlotError),
    /// The rules library read a play-off past its memory.
    #[error(transparent)]
    Rules(#[from] RulesError),
    /// The state contests' template read as a tournament's record.
    #[error(transparent)]
    Record(#[from] RecordError),
}

/// `error` as the load's.
fn world(error: impl Into<WorldLoadError>) -> LoadError {
    LoadError::from(error.into())
}

impl<X> WorldComponents<'_, X> {
    /// The career club's contest of groups again (`WorldPlayoff_GroupsRecord`), its names its
    /// play-off's (kept in the session): none for no contest of groups.
    fn groups_again(&self, state: &mut CareerState) -> Result<Option<BuiltContest>, LoadError> {
        let world_data = self.world;
        let Some(contests) = world_data.playoff_contests() else {
            return Ok(None);
        };
        if state.world.play_off.kind != Some(ContestKind::Groups) {
            return Ok(None);
        }
        let (template, record) = groups_template(world_data).map_err(world)?;
        let parts = &mut state.world;
        let rules = world_data.league_playoffs(TeamFileNumber(parts.play_off.country));
        let mut knockout = contests.default_names.clone();
        let groups = parts.play_off.groups_slot(
            &record,
            (contests.groups_id, rules, &contests.default_names),
            &mut knockout,
        );
        parts.session.knockout_names = Some(knockout);
        Ok(groups
            .map_err(world)?
            .map(|groups| groups_contest(template, &groups)))
    }

    /// Another confederation's game under way again (`Conti_RestoreTie`), of the European
    /// cups' slot's index `index`.
    fn conti_again(
        &self,
        state: &mut CareerState,
        index: u16,
    ) -> Result<Option<BuiltContest>, LoadError> {
        let world_data = self.world;
        let (Some(cups), Some(templates)) = (
            world_data.continental_cups(),
            world_data.continental_templates(),
        ) else {
            return Ok(None);
        };
        let Some(records) = MainRecords::of(world_data).map_err(world)? else {
            return Ok(None);
        };
        let slot_comp_id = CareerSlot::EuroCups.buffer(state)?.competition().comp_id();
        let now = week_now(&state.scalars).map_err(world)?;
        let club = club_of(state);
        Ok(state
            .world
            .conti
            .restore_tie(cups, (index, club, slot_comp_id), now, records.templates())
            .map(|contest| contest.built(templates)))
    }
}

impl<X> LoadComponents for WorldComponents<'_, X> {
    /// Upstream `WorldCups_Plays`: a world's cup by its record, any other competition played.
    fn plays(
        &mut self,
        state: &CareerState,
        competition: CompetitionRef,
    ) -> Result<bool, LoadError> {
        match competition {
            CompetitionRef::Cup(cup) => {
                let cups = self.world.national_cups();
                match cups.iter().position(|national| national.cup == cup) {
                    Some(index) => plays_world_cup(self.world, state, index).map_err(world),
                    None => Ok(true),
                }
            }
            CompetitionRef::League(_)
            | CompetitionRef::Tournament(_)
            | CompetitionRef::Playoff(_) => Ok(true),
        }
    }

    /// Upstream `States_RestoreContest`, when the league cup's slot's contest is the state
    /// contests' (`field_2E`): the career club's state played, of its country's (none for a
    /// national team's manager), its contest's names.
    fn state_contest(&mut self, state: &CareerState) -> Result<Option<HeldNames>, LoadError> {
        let world_data = self.world;
        let Some(contests) = world_data.state_contests() else {
            return Ok(None);
        };
        let slot = CareerSlot::Tertiary.buffer(state)?;
        if slot.competition().comp_id() != contests.comp_id {
            return Ok(None);
        }
        let Some(club) = club_of(state) else {
            return Ok(None);
        };
        let [file, _] = club.to_be_bytes();
        let country = world_data
            .team_numbering()
            .file_country(TeamFileNumber(file));
        let states = &state.world.states;
        let Some((championships, played)) =
            world_data
                .state_championships(country.0)
                .and_then(|championships| {
                    Some((championships, states.restore_contest(championships)?))
                })
        else {
            return Ok(None);
        };
        let contest =
            ContestSlot::resolve(world_data, states, championships, played).map_err(world)?;
        Ok(contest.map(|contest| contest.names))
    }

    /// Upstream `WorldPlayoff_RestoreSlot` (a play-off under way, not a contest of groups, in
    /// the play-offs' slot; a spec's its names again), then `CupD_RestoreSlot`,
    /// `SuperCup_RestoreSlot`, `Ic2026_RestoreSlot` (`Career_SlotInCalendar(4)`).
    fn restore_slots(&mut self, state: &mut CareerState) -> Result<(), LoadError> {
        let world_data = self.world;
        let parts = &mut state.world;
        let play_off = &parts.play_off;
        let restored = match play_off.kind {
            None | Some(ContestKind::Groups) => false,
            Some(ContestKind::Spec) => {
                if let Some(contests) = world_data.playoff_contests() {
                    let rules = world_data.league_playoffs(TeamFileNumber(play_off.country));
                    parts.session.knockout_names = Some(contest_names(
                        rules.map(PlayoffRules::data),
                        play_off.play_off,
                        &contests.default_names,
                    ));
                }
                true
            }
            Some(
                ContestKind::UpperPlayOut
                | ContestKind::UpperPlayOff
                | ContestKind::GroupTie
                | ContestKind::LowerPlayOff
                | ContestKind::Placement,
            ) => true,
        };
        if restored {
            let session = &mut parts.session;
            session.holders.play_offs = PlayOffsHolder::Other;
            session.slot_names[usize::from(CareerSlot::Diy.index())] =
                world_data.playoff_contests().map(|contests| {
                    let level_names = session
                        .level_names
                        .clone()
                        .unwrap_or_else(|| LevelNames::of(contests));
                    let knockout = session.knockout_names.clone().unwrap_or_else(no_names);
                    let [long, short] = play_off.names(contests, &level_names, &knockout);
                    HeldNames::of_pair(long, short)
                });
        }
        let tie_in_calendar = slot_in_calendar(state, CareerSlot::Diy.index()).map_err(world)?;
        let parts = &mut state.world;
        let cups = slot_cups(world_data, &parts.pools, parts.cups.seasons).restore(
            &parts.slot_cups,
            &mut parts.session.holders,
            (parts.cups.seasons, tie_in_calendar),
        );
        let held = |cup: &SlotCup| {
            let [long, short] = &cup.names;
            HeldNames::of_pair(long, short)
        };
        let names = &mut parts.session.slot_names;
        if let Some(cup) = &cups.play_offs {
            names[usize::from(CareerSlot::Diy.index())] = Some(held(cup));
        }
        if let Some(cup) = &cups.league_cup {
            names[usize::from(CareerSlot::Tertiary.index())] = Some(held(cup));
        }
        Ok(())
    }

    /// Upstream `UefaQual_RestoreTie` (indices 4 to 6), `Conti_RestoreTie` (7, 8),
    /// `WorldPlayoff_GroupsRecord` (9).
    fn restore_tie(
        &mut self,
        state: &mut CareerState,
        index: u16,
    ) -> Result<Option<BuiltContest>, LoadError> {
        if QUALIFYING_TIES.contains(&index) {
            let Some(contests) = self.world.qualifying_ties() else {
                return Ok(None);
            };
            let club = state.scalars.sel_team_number;
            return Ok(state
                .world
                .qualifying
                .restore_tie(index, club)
                .map(|tie| BuiltContest::Cup(tie.record(contests))));
        }
        if index == TIE_INDEX || index == MAIN_INDEX {
            return self.conti_again(state, index);
        }
        if index == GROUPS_INDEX {
            return self.groups_again(state);
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::CareerParams;
    use crate::roster::tests::career;
    use crate::world_components::CareerSettings;
    use openswos_competition::slot_cups::{LeagueCupHolder, SlotHolders};
    use openswos_world::fixture::package;
    use openswos_world::{CupRef, World};

    /// The career club's team word in these tests.
    const CLUB: u16 = 0x1203;

    /// `run` on the components of `world`, the career's params the default's, no settings.
    fn with_components<T>(world: &World, run: impl FnOnce(&mut WorldComponents<'_, ()>) -> T) -> T {
        let params = CareerParams::default();
        let mut components = WorldComponents {
            world,
            params: &params,
            settings: CareerSettings {
                finance: None,
                replacements_from_squad: false,
            },
            extras: &(),
        };
        run(&mut components)
    }

    #[test]
    fn a_world_of_no_components_restores_nothing() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        state.scalars.sel_team_number = CLUB;
        let before = state.clone();
        with_components(&world, |components| {
            let cup = CompetitionRef::Cup(CupRef(0));
            assert_eq!(components.plays(&state, cup), Ok(true));
            assert_eq!(components.state_contest(&state), Ok(None));
            assert_eq!(components.restore_slots(&mut state), Ok(()));
            for index in 4..=GROUPS_INDEX {
                assert_eq!(
                    components.restore_tie(&mut state, index),
                    Ok(None),
                    "{index}"
                );
            }
        });
        assert_eq!(state, before);
    }

    #[test]
    fn a_play_off_under_way_takes_the_play_offs_slot_but_a_contest_of_groups() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        state.world.play_off.kind = Some(ContestKind::LowerPlayOff);
        with_components(&world, |components| {
            assert_eq!(components.restore_slots(&mut state), Ok(()));
        });
        assert_eq!(
            state.world.session.holders,
            SlotHolders {
                play_offs: PlayOffsHolder::Other,
                league_cup: LeagueCupHolder::Empty,
            }
        );
        let lower = world.playoff_contests().map(|contests| {
            let names = &contests.lower_play_off;
            HeldNames::of_pair(&names.name, &names.short)
        });
        assert_eq!(
            state.world.session.slot_names[4], lower,
            "its record's names"
        );
        let mut groups = career();
        groups.world.play_off.kind = Some(ContestKind::Groups);
        with_components(&world, |components| {
            assert_eq!(components.restore_slots(&mut groups), Ok(()));
            assert_eq!(components.restore_tie(&mut groups, GROUPS_INDEX), Ok(None));
        });
        assert_eq!(groups.world.session.holders, SlotHolders::default());
        assert_eq!(groups.world.session.slot_names[4], None);
    }
}
