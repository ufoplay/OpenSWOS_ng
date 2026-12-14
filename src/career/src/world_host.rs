//! The world around a league phase as a world's components are (docs/PLAN.md M8 #6l7; upstream
//! src/league_phase.c's calls out: src/world.c's team files, src/uefa_coef.c's coefficients,
//! src/world_finance.c's UEFA prizes, src/cup_record.c's summary, src/states.c's contest,
//! src/conti_season.c's groups): `WorldComponents` answers the engine's league phases
//! ([`CareerPhaseHost`]) on the career's state lent, each part only where the world's data has
//! it.

use openswos_common::TeamFileNumber;
use openswos_competition::codes::GameKind;

use super::cup_record::{HeardMatch, MatchContest};
use super::state::{CareerState, WorldParts};
use super::state_hooks::CareerPhaseHost;
use super::world_components::WorldComponents;
use super::world_hooks::coef_world;
use super::world_money::Prizes;
use openswos_competition::league_phase::{CLUBS, Cards, CareerResult, PhaseError};
use openswos_competition::running::RunningCompetition;
use openswos_competition::states::ContestHost;
use openswos_competition::table::{Score, TableTeams};
use openswos_competition::tournament::TournamentState;
use openswos_competition::uefa_coef::Coefficients;
use openswos_world::World;

/// The Champions League's place among the European cups' title holders
/// (`_euroCupTitleHolderTeamId`, the first).
const CHAMPIONS_LEAGUE: usize = 0;

/// The UEFA prizes of `world` over the coefficients `coefficients` (a career's game or not,
/// `game_type`), none in a world without the money.
pub(crate) fn prizes<'w>(
    world: &'w World,
    coefficients: &'w Coefficients,
    game_type: GameKind,
) -> Option<Prizes<'w>> {
    Some(Prizes {
        finance: world.finance()?,
        world: coef_world(world),
        coefficients,
        career: game_type == GameKind::Career,
    })
}

/// The career club's team word, none for a national team's manager (`_selTeamNumber`,
/// `_isNationalSelector`).
pub(crate) fn club_of(career: &CareerState) -> Option<u16> {
    (career.scalars.is_national_selector == 0).then_some(career.scalars.sel_team_number)
}

/// The state contest of `career` in `world` (upstream src/states.c's globals, `career_states`:
/// the career club's country's state championships, none for a national team's manager); none
/// in a world without them.
pub(crate) fn state_contest<'s>(
    world: &'s World,
    career: &'s mut CareerState,
) -> Option<ContestHost<'s>> {
    let contests = world.state_contests()?;
    let states = club_of(career).and_then(|club| {
        let [file, _] = club.to_be_bytes();
        let country = world.team_numbering().file_country(TeamFileNumber(file));
        world.state_championships(country.0)
    });
    Some(ContestHost {
        comp_id: contests.comp_id,
        states,
        career: &mut career.world.states,
    })
}

impl<X> CareerPhaseHost for WorldComponents<'_, X> {
    /// Upstream `World_FileCountry`.
    fn file_country(&self, _: &CareerState, file: u8) -> u8 {
        self.world
            .team_numbering()
            .file_country(TeamFileNumber(file))
            .0
    }

    /// Upstream `_seasonPlaying`.
    fn season(&self, career: &CareerState) -> u8 {
        career.scalars.season_playing
    }

    /// Upstream `UefaCoef_PotKey`, the Champions League's holder first.
    fn pot_key(&mut self, career: &mut CareerState, competition: u8, team: u16, value: u32) -> u32 {
        let holder = career.world.title_holders[CHAMPIONS_LEAGUE];
        career.world.coefficients.pot_key(
            &coef_world(self.world),
            (competition, team),
            value,
            holder,
        )
    }

    /// Upstream `UefaCoef_StageStart`.
    fn stage_started(&mut self, career: &mut CareerState, competition: u8, teams: &[u16; CLUBS]) {
        career
            .world
            .coefficients
            .stage_start(&coef_world(self.world), competition, teams);
    }

    /// The cards the session kept of the match the engine played between these clubs,
    /// forgotten once read (`LeaguePhase_GameStarting`'s match and its statistics).
    fn played_cards(
        &mut self,
        career: &mut CareerState,
        home: u16,
        away: u16,
    ) -> Option<[Cards; 2]> {
        let (sides, cards) = career.world.session.played_cards.take()?;
        (sides == (home, away)).then_some(cards)
    }

    /// Upstream `UefaCoef_Result`.
    fn result(
        &mut self,
        career: &mut CareerState,
        competition: u8,
        teams: (u16, u16),
        score: Score,
    ) {
        career
            .world
            .coefficients
            .result(&coef_world(self.world), competition, teams, score);
    }

    /// Upstream `UefaPrize_On`'s career club.
    fn prized_club(&self, career: &CareerState) -> Option<u16> {
        let world = &career.world;
        prizes(
            self.world,
            &world.coefficients,
            career.scalars.game_type.into(),
        )
        .filter(|prizes| prizes.on(&world.money.prizes))
        .map(|_| career.scalars.sel_team_number)
    }

    /// Upstream `UefaPrize_Result`.
    fn career_result(&mut self, career: &mut CareerState, result: CareerResult<'_>) {
        let game_type = career.scalars.game_type.into();
        if let Some(prizes) = prizes(self.world, &career.world.coefficients, game_type) {
            prizes.result(
                (&mut career.world.money.prizes, &mut career.scalars),
                &result,
            );
        }
    }

    /// Upstream's order: `UefaCoef_PhaseEnd`, `UefaPrize_PhaseEnd`, `CupRecord_LeaguePhaseEnd`.
    fn phase_ended(
        &mut self,
        career: &mut CareerState,
        competition: u8,
        (order, points): (&[u16; CLUBS], &[u16; CLUBS]),
    ) {
        career
            .world
            .coefficients
            .phase_end(&coef_world(self.world), competition, order);
        let game_type = career.scalars.game_type.into();
        if let Some(prizes) = prizes(self.world, &career.world.coefficients, game_type) {
            prizes.phase_end(
                (&mut career.world.money.prizes, &mut career.scalars),
                competition,
                order,
            );
        }
        let club = club_of(career);
        let seasons = career.world.cups.seasons;
        career
            .world
            .summary
            .league_phase_ended((competition, seasons), (order, points), club);
    }

    /// Upstream's order: `UefaCoef_Draw`, `UefaPrize_Stage`.
    fn knockout_drawn(
        &mut self,
        career: &mut CareerState,
        competition: u8,
        stage: i16,
        teams: &[u16],
    ) {
        career.world.coefficients.draw(
            &coef_world(self.world),
            (competition, i32::from(stage)),
            teams,
        );
        let game_type = career.scalars.game_type.into();
        if let Some(prizes) = prizes(self.world, &career.world.coefficients, game_type) {
            prizes.stage(
                (&mut career.world.money.prizes, &mut career.scalars),
                (competition, stage),
                teams,
            );
        }
    }

    /// Upstream `CupRecord_Match`.
    fn match_heard(&mut self, career: &mut CareerState, competition: u8, heard: &HeardMatch) {
        let WorldParts { conti, summary, .. } = &mut career.world;
        let contest = MatchContest {
            comp_id: competition,
            phases: self.world.league_phases(),
            continental: self
                .world
                .continental_cups()
                .map(|cups| (cups, &*conti.conti)),
        };
        summary.record_match(&contest, heard);
    }

    /// The career's state contest ([`state_contest`]).
    fn state_contest<'s>(&'s mut self, career: &'s mut CareerState) -> Option<ContestHost<'s>> {
        state_contest(self.world, career)
    }

    /// Upstream `Conti_GroupsEnd(diy, 0)`.
    fn groups_ending(
        &mut self,
        career: &mut CareerState,
        competition: &RunningCompetition,
        teams: &dyn TableTeams,
    ) -> Result<(), PhaseError> {
        let Some(cups) = self.world.continental_cups() else {
            return Ok(());
        };
        let club = club_of(career);
        career
            .world
            .conti
            .groups_end(cups, club, (competition, teams))
    }

    /// Upstream `Conti_GroupsEnd(diy, 1)`.
    fn groups_ended(
        &mut self,
        career: &mut CareerState,
        competition: u8,
        tournament: &mut TournamentState,
    ) {
        if let Some(cups) = self.world.continental_cups() {
            career
                .world
                .conti
                .groups_reordered(cups, competition, tournament);
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_common::BugFixes;
    use openswos_world_rules_resource::{LeaguePhases, PhaseContest};

    use super::*;
    use crate::params::CareerParams;
    use crate::roster::tests::career;
    use crate::state_hooks::StateHost;
    use crate::world_components::CareerSettings;
    use openswos_competition::league_phase::PhaseHost;
    use openswos_world::fixture::package;

    /// The career club's team word in these tests.
    const CLUB: u16 = 0x1203;

    /// `run` on the host of `world`'s components lent `state`.
    fn with_host<T>(
        world: &World,
        state: &mut CareerState,
        run: impl FnOnce(&mut StateHost<'_>) -> T,
    ) -> T {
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
        run(&mut StateHost::new(&mut components, state))
    }

    #[test]
    fn a_world_of_no_league_phase_parts_answers_as_none_and_leaves_the_career() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        state.scalars.sel_team_number = CLUB;
        state.scalars.season_playing = 3;
        let before = state.clone();
        let teams = [CLUB; CLUBS];
        with_host(&world, &mut state, |host| {
            assert_eq!(PhaseHost::season(host), 3);
            assert_eq!(PhaseHost::pot_key(host, 0, CLUB, 77), 77, "no coefficients");
            assert_eq!(PhaseHost::prized_club(host), None, "no prizes");
            assert_eq!(PhaseHost::played_cards(host, CLUB, 1), None);
            assert!(PhaseHost::state_contest(host).is_none());
            PhaseHost::stage_started(host, 0, &teams);
            PhaseHost::knockout_drawn(host, 0, 2, &teams[..16]);
        });
        assert_eq!(state, before);
    }

    #[test]
    fn a_match_heard_is_kept_in_the_summary_of_its_contest() {
        /// The league-phase cup's id.
        const PHASE: u8 = 0;
        let mut phased = package();
        phased.rules.league_phases = Some(LeaguePhases {
            contests: vec![PhaseContest {
                competition: PHASE,
                pots: 4,
            }],
            qualifying_ties: Vec::new(),
        });
        let heard = HeardMatch {
            teams: [1, 2],
            goals: [1, 0],
            flags: 0x82,
            penalties: [0, 0],
            league: false,
        };
        let params = CareerParams::default();
        let settings = CareerSettings {
            finance: None,
            replacements_from_squad: false,
        };
        let mut state = career();
        state
            .world
            .summary
            .league_phase_ended((PHASE, 0), (&[CLUB], &[0]), Some(CLUB));
        for (package, kept) in [(package(), 0), (phased, 1)] {
            let mut components = WorldComponents {
                world: &World::from_package(&package).expect("a valid world"),
                params: &params,
                settings,
                fixes: BugFixes::default(),
                extras: &(),
            };
            components.match_heard(&mut state, PHASE, &heard);
            assert_eq!(state.world.summary.euro.len(), kept);
        }
    }

    #[test]
    fn the_engine_s_played_cards_are_the_match_s_once() {
        let world = World::from_package(&package()).expect("a valid world");
        let mut state = career();
        let cards = [
            Cards {
                bookings: 2,
                sendings_off: 0,
            },
            Cards {
                bookings: 1,
                sendings_off: 1,
            },
        ];
        state.world.session.played_cards = Some(((CLUB, 1), cards));
        with_host(&world, &mut state, |host| {
            assert_eq!(PhaseHost::played_cards(host, CLUB, 1), Some(cards));
            assert_eq!(PhaseHost::played_cards(host, CLUB, 1), None, "forgotten");
        });
        state.world.session.played_cards = Some(((CLUB, 1), cards));
        with_host(&world, &mut state, |host| {
            assert_eq!(
                PhaseHost::played_cards(host, 1, CLUB),
                None,
                "another match"
            );
        });
        assert_eq!(state.world.session.played_cards, None);
    }
}
