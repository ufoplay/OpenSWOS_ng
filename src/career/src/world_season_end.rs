//! A world's own components of the season's end (docs/PLAN.md M8 #6l11; upstream
//! src/career_season.c's and src/career_eurocups.c's calls, in their order): the final tables
//! kept (`LeaguePlayoffs_Begin`, `LeaguePlayoffs_KeepTable`), an early table put back
//! (`WorldPlayoff_RestoreEarlyTable`), the Super Cups' facts (`SuperCup_TableEnded`,
//! `SuperCup_CupEnded`, `SuperCup_HoldersEnded`), the play-offs' decision
//! (`LeaguePlayoffs_Decide`) with the SEASON WINNERS page's season (`WorldWinners_SeasonDecided`)
//! and the state championships' season (`States_SeasonEnd`), the UEFA qualifying
//! (`UefaQual_Country`, `UefaQual_Fill`, `UefaQual_Post`), the other confederations' cups
//! (`Conti_Country`, `Conti_SeasonEnd`) and the world's cups' next season
//! (`WorldCups_SeasonEnded`), each acting only where the world's data has it. A finished
//! competition is told to the career mods (`ModHooks_CompetitionFinished`), none here.

use std::mem;

use openswos_common::TeamFileNumber;

use super::conti_season::{COUNTRY_RECORDS, SeasonEndInput, season_seed};
use super::european_entries::{Entrants, EntrantsError, place_records};
use super::league_playoffs::{LeaguePlayoffs, PlayoffsEnd, refresh_records};
use super::season_end::{Finished, SeasonEndComponents};
use super::state::{CareerState, HeldTeam};
use super::uefa_qualifying::{Filled, QualifyingWorld, UefaQualifying, UefaQualifyingError};
use super::world_components::WorldComponents;
use super::world_hooks::{coef_world, slot_cups};
use openswos_competition::league::PlayError;
use openswos_competition::league_playoffs::season_end::DecideError;
use openswos_competition::running::RunningCompetition;
use openswos_competition::states::SeasonEnd as StatesSeasonEnd;
use openswos_competition::super_cup::SuperCups;
use openswos_competition::table::TableTeams;
use openswos_competition::team_pool::PoolSources;
use openswos_sim::{MatchTeam, RECORD_LEN};

/// The European Champions' Cup's place among the cups' title holders
/// (`_euroCupTitleHolderTeamId`, the first).
const CHAMPIONS_CUP: usize = 0;

/// A world's season end in a career's session: its components, the sources of its pools'
/// identities (the team files, the world's rosters).
pub struct WorldSeasonEnd<'w, X, P> {
    /// The world's components.
    pub components: WorldComponents<'w, X>,
    /// The pools' identities' sources.
    pub sources: &'w P,
}

impl<X, P> WorldSeasonEnd<'_, X, P> {
    /// The world's Super Cups, none in a world without them.
    fn super_cups(&self) -> Option<SuperCups<'_>> {
        self.components
            .world
            .super_cups()
            .map(|data| SuperCups { data })
    }

    /// `run` on the UEFA qualifying's world: the coefficients' world, each league's play-off
    /// spec (`World_LeaguePlayoffs`' with one).
    fn qualifying<T>(&self, run: impl FnOnce(&QualifyingWorld<'_>) -> T) -> T {
        let world = self.components.world;
        let play_offs: Vec<(TeamFileNumber, &[u8])> = world
            .play_off_rules()
            .iter()
            .filter_map(|rules| {
                rules
                    .data()
                    .spec
                    .as_deref()
                    .map(|spec| (rules.country(), spec))
            })
            .collect();
        run(&QualifyingWorld {
            coefficients: coef_world(world),
            play_offs: &play_offs,
        })
    }
}

impl<X, P: PoolSources> WorldSeasonEnd<'_, X, P> {
    /// Country `country`'s state championships' season (`States_SeasonEnd`): their states
    /// simulated, the slots their pools swapped refreshed in the career's records.
    fn states_season_end(&self, state: &mut CareerState, country: TeamFileNumber) {
        let world = self.components.world;
        let Some(states) = world.state_championships(country.0) else {
            return;
        };
        let numbering = world.team_numbering();
        let [club_file, _] = state.scalars.sel_team_number.to_be_bytes();
        let career_global = state.held_record(HeldTeam::Club).map_or(0, |club| {
            MatchTeam::selected(club).global_number().cast_unsigned()
        });
        let end = StatesSeasonEnd {
            states,
            team_pools: world.team_pools(),
            base: numbering.base(country),
            first_year: world.first_year(),
            career_country: numbering.file_country(TeamFileNumber(club_file)).0,
            career_global,
            offsets: &state.scalars.diy_league_season_state_table,
        };
        let parts = &mut state.world;
        let refreshes = parts.states.season_end(&mut parts.pools, &end);
        for refresh in &refreshes {
            refresh_records(state, world, refresh, self.sources);
        }
    }
}

impl<X, P: PoolSources> SeasonEndComponents for WorldSeasonEnd<'_, X, P> {
    /// Upstream `LeaguePlayoffs_Begin`.
    fn begin(&mut self, state: &mut CareerState) {
        state.world.session.finals.begin();
    }

    /// Upstream `LeaguePlayoffs_KeepTable`.
    fn keep_table(
        &mut self,
        state: &mut CareerState,
        competition: &RunningCompetition,
        teams: &dyn TableTeams,
        division: u16,
    ) -> Result<(), PlayError> {
        state
            .world
            .session
            .finals
            .keep_table(competition, teams, division)
    }

    /// Upstream `ModHooks_CompetitionFinished`: the career mods', none of a world's.
    fn competition_finished(&mut self, _: Finished) {}

    /// Upstream `WorldPlayoff_RestoreEarlyTable`.
    fn restore_early_table(
        &mut self,
        state: &mut CareerState,
        competition: &mut RunningCompetition,
        teams: &dyn TableTeams,
        division: u16,
    ) -> Result<(), PlayError> {
        state
            .world
            .play_off
            .restore_early_table(division, competition, teams)
    }

    /// Upstream `SuperCup_TableEnded` (`LeaguePlayoffs_TopTable`: the top division's order
    /// kept).
    fn table_ended(&mut self, state: &mut CareerState, country: TeamFileNumber) {
        if let Some(cups) = self.super_cups() {
            let parts = &mut state.world;
            let top_table = parts.session.finals.top_table();
            cups.table_ended(
                &mut parts.slot_cups.super_cup,
                parts.cups.seasons,
                country.0,
                &top_table,
            );
        }
    }

    /// Upstream `SuperCup_CupEnded`.
    fn cup_ended(&mut self, state: &mut CareerState, country: TeamFileNumber, cup: (u16, u16)) {
        if let Some(cups) = self.super_cups() {
            let parts = &mut state.world;
            cups.cup_ended(
                &mut parts.slot_cups.super_cup,
                parts.cups.seasons,
                country.0,
                cup,
            );
        }
    }

    /// Upstream `LeaguePlayoffs_Decide` (its state out of the career while the career's
    /// records are refreshed), `WorldWinners_SeasonDecided`, `States_SeasonEnd`.
    fn decide(
        &mut self,
        country: TeamFileNumber,
        (state, entrants): (&mut CareerState, &mut Entrants),
        scratch: &mut [u8],
        auto_advance: bool,
    ) -> Result<(), DecideError> {
        let parts = &mut state.world;
        let mut playoffs = LeaguePlayoffs {
            season_end: mem::take(&mut parts.season_end),
            banks: mem::take(&mut parts.split.stages),
            contest: mem::take(&mut parts.play_off),
            stage_titles: mem::take(&mut parts.stage_titles),
        };
        let mut finals = mem::take(&mut parts.session.finals);
        let mut entering = mem::take(&mut parts.session.entering);
        let mut cups = mem::take(&mut parts.cups);
        let mut level_cup = mem::take(&mut parts.session.level_cup);
        let decided = PlayoffsEnd {
            world: self.components.world,
            playoffs: &mut playoffs,
            finals: &mut finals,
            entering: &mut entering,
            cups: &mut cups,
            level_cup: &mut level_cup,
            sources: self.sources,
            test_held: false,
        }
        .decide(country, (&mut *state, entrants), scratch, auto_advance);
        let parts = &mut state.world;
        let LeaguePlayoffs {
            season_end,
            banks,
            contest,
            stage_titles,
        } = playoffs;
        parts.season_end = season_end;
        parts.split.stages = banks;
        parts.play_off = contest;
        parts.stage_titles = stage_titles;
        parts.session.finals = finals;
        parts.session.entering = entering;
        parts.cups = cups;
        parts.session.level_cup = level_cup;
        decided?;
        let seasons = parts.cups.seasons;
        parts.season_end.winners.season_decided(seasons);
        self.states_season_end(state, country);
        Ok(())
    }

    /// Upstream `SuperCup_HoldersEnded`.
    fn holders_ended(&mut self, state: &mut CareerState, holders: [u16; 3]) {
        if let Some(cups) = self.super_cups() {
            let parts = &mut state.world;
            cups.holders_ended(&mut parts.slot_cups.super_cup, parts.cups.seasons, holders);
        }
    }

    /// Upstream `UefaQual_KeepTable`.
    fn uefa_keep_table(
        &mut self,
        state: &mut CareerState,
        competition: &RunningCompetition,
        auto_advance: bool,
    ) -> Result<(), EntrantsError> {
        let records = match self.qualifying(UefaQualifying::kept_places) {
            Some(places) => place_records(state, competition, places, auto_advance)?,
            None => Vec::new(),
        };
        state.world.qualifying.keep_table(records);
        Ok(())
    }

    /// Upstream `UefaQual_Country`.
    fn uefa_country(
        &mut self,
        state: &mut CareerState,
        records: &[[u8; RECORD_LEN]],
        holders: [u16; 3],
    ) -> Result<(), UefaQualifyingError> {
        let parts = &mut state.world;
        self.qualifying(|world| {
            parts
                .qualifying
                .country(world, &mut parts.coefficients, (records, holders))
        })
    }

    /// Upstream `UefaQual_Fill`.
    fn uefa_fill(
        &mut self,
        state: &mut CareerState,
        holders: [u16; 3],
        club: Option<u16>,
    ) -> Result<Filled, UefaQualifyingError> {
        let parts = &mut state.world;
        self.qualifying(|world| {
            parts
                .qualifying
                .fill(world, &parts.coefficients, holders, club)
        })
    }

    /// Upstream `UefaQual_Post`.
    fn uefa_post(&mut self, state: &mut CareerState) -> Vec<[u8; RECORD_LEN]> {
        state.world.qualifying.post()
    }

    /// Upstream `Conti_Country` (`LeaguePlayoffs_TopTable`: the top division's order; its top
    /// 9's and cup winner's records).
    fn continental_country(&mut self, state: &mut CareerState, records: &[[u8; RECORD_LEN]]) {
        let Some(cups) = self.components.world.continental_cups() else {
            return;
        };
        let Some(records) = records
            .get(..COUNTRY_RECORDS)
            .and_then(|records| <&[_; COUNTRY_RECORDS]>::try_from(records).ok())
        else {
            return;
        };
        let parts = &mut state.world;
        let table = parts.session.finals.top_table();
        parts.conti.country(cups, &table, records);
    }

    /// Upstream `Conti_SeasonEnd`: the season's seed of the qualified teams' first record, the
    /// European Champions' Cup's holder, the world's first season's cup's winner.
    fn continental_season_end(&mut self, state: &mut CareerState, entrants: &Entrants) {
        let world = self.components.world;
        let Some(cups) = world.continental_cups() else {
            return;
        };
        let Some(first) = entrants.records.first() else {
            return;
        };
        let scalars = &state.scalars;
        let parts = &mut state.world;
        let uefa_holder = parts.title_holders[CHAMPIONS_CUP];
        let first_season_winner = slot_cups(world, &parts.pools, parts.cups.seasons)
            .first_season_cup
            .and_then(|cup| cup.winner(&parts.slot_cups.first_season_cup))
            .unwrap_or(0);
        let input = SeasonEndInput {
            club: (scalars.is_national_selector == 0).then_some(scalars.sel_team_number),
            seed: season_seed(first),
            uefa_holder,
            first_season_winner,
        };
        parts.conti.season_end(cups, world.first_year(), input);
    }

    /// Upstream `WorldCups_SeasonEnded`.
    fn cups_season_ended(&mut self, state: &mut CareerState) {
        state.world.cups.season_ended();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::CareerParams;
    use crate::roster::tests::career;
    use crate::world_components::CareerSettings;
    use openswos_common::BugFixes;
    use openswos_competition::running::IMAGE_LEN;
    use openswos_world::World;
    use openswos_world::fixture::package;

    /// The career club's team word in these tests.
    const CLUB: u16 = 0x1203;

    /// No team files, no rosters.
    struct NoSources;

    impl PoolSources for NoSources {
        fn file(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn roster(&self, _: &str) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }
    }

    /// No team.
    struct NoTeams;

    impl TableTeams for NoTeams {
        fn name(&self, _: i32) -> Option<Vec<u8>> {
            None
        }

        fn numbers(&self, _: i32) -> Option<openswos_competition::table::TeamNumbers> {
            None
        }
    }

    /// `run` on the season end of `world`, the career's params the default's, no settings, no
    /// sources.
    fn with_season_end<T>(
        world: &World,
        run: impl FnOnce(&mut WorldSeasonEnd<'_, (), NoSources>) -> T,
    ) -> T {
        let params = CareerParams::default();
        let mut end = WorldSeasonEnd {
            components: WorldComponents {
                world,
                params: &params,
                settings: CareerSettings {
                    finance: None,
                    replacements_from_squad: false,
                },
                fixes: BugFixes::default(),
                extras: &(),
            },
            sources: &NoSources,
        };
        run(&mut end)
    }

    #[test]
    fn a_world_of_no_components_ends_its_season_with_its_cups_next_season_only() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        state.scalars.sel_team_number = CLUB;
        let before = state.clone();
        let mut competition = RunningCompetition::from_image(&[0; IMAGE_LEN]);
        let mut entrants = Entrants::fresh();
        let country = TeamFileNumber(0);
        let mut scratch = [1, 2];
        with_season_end(&world, |end| {
            end.begin(&mut state);
            assert_eq!(
                end.keep_table(&mut state, &competition, &NoTeams, 0),
                Ok(())
            );
            assert_eq!(
                end.restore_early_table(&mut state, &mut competition, &NoTeams, 0),
                Ok(())
            );
            end.table_ended(&mut state, country);
            end.cup_ended(&mut state, country, (CLUB, 0));
            let decided = end.decide(country, (&mut state, &mut entrants), &mut scratch, false);
            assert_eq!(decided, Ok(()));
            end.holders_ended(&mut state, [CLUB; 3]);
            let records = entrants.records.clone();
            assert_eq!(end.uefa_country(&mut state, &records, [0; 3]), Ok(()));
            assert_eq!(
                end.uefa_fill(&mut state, [0; 3], Some(CLUB)),
                Ok(Filled::default())
            );
            end.continental_country(&mut state, &records);
            end.continental_season_end(&mut state, &entrants);
            assert!(end.uefa_post(&mut state).is_empty());
            end.cups_season_ended(&mut state);
        });
        assert_eq!(scratch, [1, 2]);
        assert_eq!(state.world.cups.seasons, before.world.cups.seasons + 1);
        state.world.cups.seasons = before.world.cups.seasons;
        let finals = &state.world.session.finals;
        assert_eq!(finals.tables().divisions(), 1, "a league of no clubs kept");
        assert!(finals.top_table().is_empty());
        state.world.session.finals = before.world.session.finals.clone();
        assert_eq!(state, before);
    }

    #[test]
    fn the_play_offs_state_is_the_career_s_again_and_the_winners_season_set() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        let parts = &mut state.world;
        parts.play_off.count = 2;
        parts.stage_titles = Default::default();
        parts.cups.seasons = 4;
        parts.session.entering.enter(7);
        parts.season_end.winners.fresh = 1;
        let mut entrants = Entrants::fresh();
        let mut expected = state.clone();
        expected.world.season_end.winners.fresh = 0;
        expected.world.season_end.winners.season = 5;
        with_season_end(&world, |end| {
            assert_eq!(
                end.decide(
                    TeamFileNumber(0),
                    (&mut state, &mut entrants),
                    &mut [],
                    false
                ),
                Ok(())
            );
        });
        assert_eq!(state, expected);
    }
}
