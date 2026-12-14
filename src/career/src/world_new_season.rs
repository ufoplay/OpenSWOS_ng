//! A world's own components of the season's start (docs/PLAN.md M8 #6l10; upstream
//! src/career_init.c `InitializeNewSeason`'s calls, in its order): last season's play-off gone
//! (`WorldPlayoff_Reset`), the leagues with groups' moves (`LeagueGroups_Apply`), a world's cups
//! played only by their clubs (`WorldCups_Plays`), the career club's state contest
//! (`States_SlotContest`), its continental tie (`UefaQual_SeasonTie`, `Conti_SeasonTie`), the
//! financial fair play about the season's money (`Ffp_SeasonStartBefore`,
//! `Ffp_SeasonStartAfter`), the European term's world parts (`UefaPrize_SkipSeasonStartTerm`,
//! `Conti_TrophyTier`), the cups of the play-offs' slot started (`CupD_SeasonStart`,
//! `SuperCup_SeasonStart`) and the cups' record begun again (`CupRecord_SeasonStart`), each
//! acting only where the world's data has it. A classic world's cycle's hosts
//! (`WorldNationals_Hosts`) are M8 #7's.

use openswos_common::TeamFileNumber;
use openswos_competition::codes::GameKind;
use thiserror::Error;

use super::calendar::season_keys;
use super::conti_season::{MainRecords, TemplateError};
use super::euro_slot::BuiltContest;
use super::national_cycles::season_cycle;
use super::new_season::{NewSeasonComponents, NewSeasonError};
use super::season_scratch::Scratch;
use super::slot_cups::SlotCupError;
use super::state::CareerState;
use super::world_components::WorldComponents;
use super::world_contest::plays_world_cup;
use super::world_hooks::{slot_cups, slot_cups_career};
use super::world_host::{club_of, prizes};
use super::world_money::WorldFinance;
use openswos_competition::league_groups::{self, GroupsError};
use openswos_competition::level_cup::LevelCupError;
use openswos_competition::national_cups::CupsError;
use openswos_competition::slot_cups::{SlotBuild, SlotCupsSeason};
use openswos_competition::tournament::RecordError;
use openswos_competition::world_playoff::PlayoffState;
use openswos_world::CompetitionRef;
use openswos_world::ContestSlot;

/// Why a world's component of the season's start could not answer as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WorldStartError {
    /// A league with groups' club past the tables.
    #[error(transparent)]
    Groups(#[from] GroupsError),
    /// A world's cup's clubs past its data.
    #[error(transparent)]
    Cups(#[from] CupsError),
    /// The state contests' template's record.
    #[error(transparent)]
    Record(#[from] RecordError),
    /// The other confederations' main rounds' templates read as records.
    #[error(transparent)]
    Template(#[from] TemplateError),
    /// The level cup's step.
    #[error(transparent)]
    LevelCup(#[from] LevelCupError),
    /// A cup of the play-offs' slot written into its slot.
    #[error(transparent)]
    SlotCup(#[from] SlotCupError),
}

/// `error` as the season's start's.
fn world(error: impl Into<WorldStartError>) -> NewSeasonError {
    NewSeasonError::from(error.into())
}

impl<X> WorldComponents<'_, X> {
    /// The world's club money in the career's game, none in a world without it.
    fn finance(&self, state: &CareerState) -> Option<WorldFinance<'_>> {
        WorldFinance::of(
            self.world,
            GameKind::from(state.scalars.game_type) == GameKind::Career,
        )
    }
}

impl<X> NewSeasonComponents for WorldComponents<'_, X> {
    /// Upstream `WorldPlayoff_Reset`.
    fn reset_playoff(&mut self, state: &mut CareerState) {
        state.world.play_off = PlayoffState::default();
    }

    /// Upstream `LeagueGroups_Apply`: each league's moves placed by the rules library, the
    /// slots entering from below forgotten.
    ///
    /// Faithful to the original: a league the library refuses keeps the game's moves.
    fn league_groups(
        &mut self,
        state: &mut CareerState,
        scratch: &mut Scratch,
    ) -> Result<(), NewSeasonError> {
        let world_data = self.world;
        let numbering = world_data.team_numbering();
        let bases = |country: u8| numbering.base(TeamFileNumber(country));
        let table: Vec<i8> = state
            .scalars
            .diy_league_season_state_table
            .iter()
            .map(|offset| offset.cast_signed())
            .collect();
        let mut moves: Vec<i8> = scratch
            .moves
            .iter()
            .map(|offset| offset.cast_signed())
            .collect();
        let parts = &mut state.world;
        league_groups::apply(
            world_data.group_leagues(),
            &bases,
            (world_data.team_pools(), &parts.pools),
            &mut parts.session.entering,
            &table,
            &mut moves,
        )
        .map_err(world)?;
        for (to, from) in scratch.moves.iter_mut().zip(moves) {
            *to = from.cast_unsigned();
        }
        Ok(())
    }

    /// Upstream `WorldCups_Plays`: a world's cup by its record, any other competition played.
    fn plays(
        &mut self,
        state: &CareerState,
        competition: CompetitionRef,
    ) -> Result<bool, NewSeasonError> {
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

    /// Upstream `WorldNationals_Hosts`: a world's own national competitions' season's cycle's
    /// World Cup's and European Championship's hosts, over the game's.
    fn hosts(&mut self, state: &mut CareerState) {
        let scalars = &mut state.scalars;
        let cycle = self
            .world
            .national_competitions()
            .and_then(|nationals| season_cycle(nationals, scalars.current_season_showing));
        if let Some(cycle) = cycle {
            scalars.world_cup_qualifying_team = cycle.world_cup_host;
            scalars.euro_championship_qual_team = cycle.championship_host;
        }
    }

    /// Upstream `States_SlotContest`: the contest of the state that holds the career club, its
    /// country's (none for a national team's manager).
    fn state_contest(
        &mut self,
        state: &mut CareerState,
    ) -> Result<Option<ContestSlot>, NewSeasonError> {
        let Some(club) = club_of(state) else {
            return Ok(None);
        };
        let world_data = self.world;
        let [file, _] = club.to_be_bytes();
        let country = world_data
            .team_numbering()
            .file_country(TeamFileNumber(file));
        let Some(states) = world_data.state_championships(country.0) else {
            return Ok(None);
        };
        let career = &mut state.world.states;
        let Some(played) = career.slot_contest(states, club) else {
            return Ok(None);
        };
        ContestSlot::resolve(world_data, career, states, played).map_err(world)
    }

    /// Upstream `UefaQual_SeasonTie`, else `Conti_SeasonTie`.
    fn season_tie(
        &mut self,
        state: &mut CareerState,
    ) -> Result<Option<(BuiltContest, u16)>, NewSeasonError> {
        let world_data = self.world;
        if let Some(contests) = world_data.qualifying_ties()
            && let Some(tie) = state
                .world
                .qualifying
                .season_tie(state.scalars.sel_team_number)
        {
            return Ok(Some((
                BuiltContest::Cup(tie.record(contests)),
                tie.slot_index(),
            )));
        }
        let (Some(cups), Some(templates)) = (
            world_data.continental_cups(),
            world_data.continental_templates(),
        ) else {
            return Ok(None);
        };
        let Some(records) = MainRecords::of(world_data).map_err(world)? else {
            return Ok(None);
        };
        let club = club_of(state);
        Ok(state
            .world
            .conti
            .season_tie(cups, club, records.templates())
            .map(|(index, contest)| (contest.built(templates), index)))
    }

    /// Upstream `Ffp_SeasonStartBefore`.
    fn fair_play_before(&mut self, state: &mut CareerState) {
        if let Some(finance) = self.finance(state) {
            finance.season_start_before(state);
        }
    }

    /// Upstream `Ffp_SeasonStartAfter`.
    fn fair_play_after(&mut self, state: &mut CareerState) -> Option<i32> {
        self.finance(state)?.season_start_after(state)
    }

    /// Upstream `UefaPrize_SkipSeasonStartTerm`, `Conti_TrophyTier`.
    fn european_term(&self, state: &CareerState, index: u16) -> (bool, Option<u16>) {
        let parts = &state.world;
        let prizes_pay = prizes(
            self.world,
            &parts.coefficients,
            state.scalars.game_type.into(),
        )
        .is_some_and(|prizes| prizes.skip_season_start_term(&parts.money.prizes, index));
        (prizes_pay, parts.conti.trophy_tier(index).map(u16::from))
    }

    /// Upstream `CupD_SeasonStart`, `SuperCup_SeasonStart` (the calendar's first key, none for
    /// an empty calendar), `CupRecord_SeasonStart`.
    fn season_started(
        &mut self,
        state: &mut CareerState,
    ) -> Result<Vec<SlotBuild>, NewSeasonError> {
        let first_key = if state.scalars.team_selection_key_cache_count == 0 {
            None
        } else {
            let (first, _) = season_keys(state)?;
            Some(first)
        };
        let facts = slot_cups_career(state);
        let offsets: Vec<i8> = state
            .scalars
            .diy_league_season_state_table
            .iter()
            .map(|offset| offset.cast_signed())
            .collect();
        let parts = &mut state.world;
        let season = SlotCupsSeason {
            session: &parts.session.level_cup,
            offsets: &offsets,
            winners: &parts.season_end.winners,
        };
        let builds = slot_cups(self.world, &parts.pools, parts.cups.seasons)
            .season_start(
                (&mut parts.slot_cups, &mut parts.session.holders),
                (&facts, &season),
                first_key,
            )
            .map_err(world)?;
        parts.summary.season_start();
        Ok(builds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conti_season::{MAIN_INDEX, TIE_INDEX};
    use crate::params::CareerParams;
    use crate::roster::tests::career;
    use crate::world_components::CareerSettings;
    use openswos_common::BugFixes;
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
            fixes: BugFixes::default(),
            extras: &(),
        };
        run(&mut components)
    }

    #[test]
    fn a_world_s_own_cycle_names_the_season_s_hosts() {
        use openswos_world_rules_resource::{CompetitionCycle, NationalCompetitions};
        let cycle = |hosts: (u16, u16)| CompetitionCycle {
            world_cup_host: hosts.0,
            championship_host: hosts.1,
            world_cup_groups: Vec::new(),
            championship_groups: Vec::new(),
            direct: Vec::new(),
        };
        let mut package = package();
        package.rules.national_competitions = Some(NationalCompetitions {
            holder: 0x5017,
            points_for_win: 2,
            world_cup_teams: 24,
            cycles: vec![cycle((0x5308, 0x5011)), cycle((0x5017, 0x502B))],
        });
        let world = World::from_package(&package).expect("a valid world");
        let mut state = career();
        let hosts = |state: &CareerState| {
            let scalars = &state.scalars;
            (
                scalars.world_cup_qualifying_team,
                scalars.euro_championship_qual_team,
            )
        };
        for (season, expected) in [
            (3, (0x5308, 0x5011)),
            (4, (0x5017, 0x502B)),
            (19, (0x5017, 0x502B)),
        ] {
            state.scalars.current_season_showing = season;
            with_components(&world, |components| components.hosts(&mut state));
            assert_eq!(hosts(&state), expected, "season {season}");
        }
        // A world without its own keeps the game's.
        let world =
            World::from_package(&openswos_world::fixture::package()).expect("a valid world");
        state.scalars.world_cup_qualifying_team = 1;
        with_components(&world, |components| components.hosts(&mut state));
        assert_eq!(hosts(&state).0, 1);
    }

    #[test]
    fn a_world_of_no_components_answers_as_none_and_leaves_the_career() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        state.scalars.sel_team_number = CLUB;
        let mut scratch = Scratch::load(&state);
        let (before, scratch_before) = (state.clone(), scratch.clone());
        with_components(&world, |components| {
            components.reset_playoff(&mut state);
            assert_eq!(components.league_groups(&mut state, &mut scratch), Ok(()));
            let cup = CompetitionRef::Cup(CupRef(0));
            assert_eq!(components.plays(&state, cup), Ok(true));
            assert_eq!(components.state_contest(&mut state), Ok(None));
            assert_eq!(components.season_tie(&mut state), Ok(None));
            components.fair_play_before(&mut state);
            assert_eq!(components.fair_play_after(&mut state), None);
            assert_eq!(components.european_term(&state, 0), (false, None));
            assert_eq!(components.season_started(&mut state), Ok(Vec::new()));
        });
        assert_eq!(state, before);
        assert_eq!(scratch, scratch_before);
    }

    #[test]
    fn last_season_s_play_off_and_european_record_are_gone() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        state.world.play_off.count = 2;
        state.world.summary.euro_season = 3;
        state.world.summary.euro_comp = 1;
        with_components(&world, |components| {
            components.reset_playoff(&mut state);
            assert_eq!(components.season_started(&mut state), Ok(Vec::new()));
        });
        assert_eq!(state.world.play_off, PlayoffState::default());
        assert_eq!(
            (
                state.world.summary.euro_season,
                state.world.summary.euro_comp
            ),
            (0, 0)
        );
    }

    #[test]
    fn another_confederation_s_term_is_its_main_round_s_tier() {
        let world = World::from_package(&package()).expect("a valid world");
        let state = career();
        with_components(&world, |components| {
            assert_eq!(
                components.european_term(&state, MAIN_INDEX),
                (false, Some(0))
            );
            assert_eq!(
                components.european_term(&state, TIE_INDEX),
                (false, None),
                "a tie before its final"
            );
        });
    }
}
