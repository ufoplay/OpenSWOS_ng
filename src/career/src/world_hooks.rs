//! A world's knockout components in the engine (docs/PLAN.md M8 #6l6; upstream
//! src/diy_competition.c's calls into them, in its order): the career club's play-off
//! (`WorldPlayoff_`), the national cups (`WorldCups_`), the cups of the play-offs' slot (the
//! level cup `CupD_`, the Super Cups `SuperCup_`, the first season's cup `Ic2026_`), the UEFA
//! qualifying ties (`UefaQual_`), the other confederations' cups (`Conti_`), the UEFA prizes
//! (`UefaPrize_CupWon`), each acting on the career's state lent ([`CareerCupHooks`]) and only
//! where the world's data has it, and a classic world's European knockouts' draws
//! (`WorldEurope_`: no tie of one country's clubs).

use openswos_common::{BugFixes, TeamFileNumber};
use openswos_competition::codes::GameKind;
use openswos_rng::Rng;
use thiserror::Error;

use super::calendar::{CalendarError, change_later};
use super::state::CareerState;
use super::state_hooks::CareerCupHooks;
use super::world_components::WorldComponents;
use super::world_host::prizes;
use openswos_competition::cup::{CupHooks, DecidedTie, TieSide};
use openswos_competition::european_knockouts::KnockoutCups;
use openswos_competition::first_season_cup::{FirstSeasonCup, ResultLine};
use openswos_competition::level_cup::LevelCup;
use openswos_competition::national_cups::NationalCupHooks;
use openswos_competition::rules_library::RulesError;
use openswos_competition::running::RunningCompetition;
use openswos_competition::slot_cups::{SlotCups, SlotCupsCareer};
use openswos_competition::super_cup::SuperCups;
use openswos_competition::team_pool::TeamPools;
use openswos_competition::uefa_coef::CoefWorld;
use openswos_competition::world_playoff::{ContestHooks, PlayOff, TitleDecided};
use openswos_world::World;

/// A cup's teams the level cup looks a club's place up in (`cupTeamIds[64]`).
const CUP_TEAMS: usize = 64;

/// A cup's grid's places the level cup lays its next round in (`teamGridPairings[64]`).
const GRID_PLACES: usize = 64;

/// Why a world's knockout component could not act as upstream's (kept in the session, the
/// engine's hooks answering nothing).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WorldHookError {
    /// The play-off's arrangement's calendar change.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// The play-off's spec read past the library's memory.
    #[error(transparent)]
    Rules(#[from] RulesError),
}

/// `error` kept in `career`'s session, the first one only.
fn failed(career: &mut CareerState, error: impl Into<WorldHookError>) {
    career.world.session.failed.get_or_insert(error.into());
}

/// The coefficients' world of `world` (upstream `UefaCoef_On`'s globals).
pub(crate) fn coef_world(world: &World) -> CoefWorld<'_> {
    CoefWorld {
        seeds: world.uefa_seeds(),
        phases: world.league_phases().plays_any(),
        numbering: world.team_numbering(),
    }
}

/// The cups of the play-offs' slot of `world` (none of a cup it does not play), the career's
/// pools `pools`, the world's seasons ended `seasons`.
pub(crate) fn slot_cups<'a>(world: &'a World, pools: &'a TeamPools, seasons: u8) -> SlotCups<'a> {
    let simulated = world.simulated_cups();
    SlotCups {
        level_cup: simulated
            .and_then(|cups| cups.level_cup.as_ref())
            .map(|data| LevelCup {
                data,
                numbering: world.team_numbering(),
                pools,
                seasons,
                first_year: world.first_year(),
            }),
        super_cups: world.super_cups().map(|data| SuperCups { data }),
        first_season_cup: simulated
            .and_then(|cups| cups.first_season_cup.as_ref())
            .map(|data| FirstSeasonCup { data }),
    }
}

/// A cup's season record's lines `lines` frozen in the season shown's extra lines.
pub(crate) fn freeze_lines(career: &mut CareerState, lines: Vec<ResultLine>) {
    let season = usize::from(career.scalars.current_season_showing);
    for ResultLine { name, code } in lines {
        career
            .world
            .season_extras
            .freeze(season, name.as_bytes(), code);
    }
}

/// The career's facts the cups of the play-offs' slot read.
pub(crate) fn slot_cups_career(career: &CareerState) -> SlotCupsCareer {
    let scalars = &career.scalars;
    SlotCupsCareer {
        club: scalars.sel_team_number,
        plays: GameKind::from(scalars.game_type) == GameKind::Career
            && scalars.is_national_selector == 0,
        seasons: career.world.cups.seasons,
        world_playoff: career.world.play_off.kind.is_some(),
    }
}

impl<X> WorldComponents<'_, X> {
    /// `run` on the career club's play-off's hooks (its league's play-off by its country), the
    /// tournament under way's copy `copy_id`; none in a world of no play-offs, or for a spec the
    /// library cannot read (kept in the session).
    fn contest<T>(
        &self,
        career: &mut CareerState,
        copy_id: u8,
        run: impl FnOnce(&mut ContestHooks<'_>) -> T,
    ) -> Option<T> {
        let contests = self.world.playoff_contests()?;
        let parts = &career.world;
        let rules = self
            .world
            .league_playoffs(TeamFileNumber(parts.play_off.country));
        let play_off = match PlayOff::of(contests, rules, &parts.play_off) {
            Ok(play_off) => play_off,
            Err(error) => {
                failed(career, error);
                return None;
            }
        };
        let club = career.scalars.sel_team_number;
        let parts = &mut career.world;
        let mut hooks = ContestHooks {
            state: &mut parts.play_off,
            play_off,
            title: TitleDecided {
                club,
                titles: &mut parts.stage_titles,
                pending: parts.split.stage_knockout.as_mut(),
            },
            copy_id,
            pairs: &mut parts.session.pairs,
            changed: Vec::new(),
            fixes: self.fixes,
        };
        Some(run(&mut hooks))
    }

    /// The level cup's next round (`CupD_ArrangeNextRound`), laid out by its table in the cup's
    /// grid; nothing in a world without it.
    fn level_cup_round(&self, career: &mut CareerState, competition: &mut RunningCompetition) {
        let parts = &mut career.world;
        let Some(cup) = slot_cups(self.world, &parts.pools, parts.cups.seasons).level_cup else {
            return;
        };
        let teams: Vec<u16> = (0..CUP_TEAMS)
            .map(|place| u16::from_be_bytes(competition.cup_team(place)))
            .collect();
        let mut pairings: Vec<u8> = (0..GRID_PLACES)
            .map(|place| competition.grid_pairing(place))
            .collect();
        let current = competition.current_round_index().cast_unsigned();
        cup.arrange_next_round(
            &mut parts.slot_cups.level_cup,
            (competition.comp_id(), current),
            &teams,
            &mut pairings,
        );
        for (place, pairing) in pairings.into_iter().enumerate() {
            competition.set_grid_pairing(place, pairing);
        }
    }

    /// The world's European knockout cups, none for a world without them.
    fn knockout_cups(&self) -> Option<KnockoutCups<impl Fn(u8) -> u8 + '_>> {
        let numbering = self.world.team_numbering();
        Some(KnockoutCups {
            comp_ids: self.world.knockout_comp_ids()?,
            file_country: |file| numbering.file_country(TeamFileNumber(file)).0,
        })
    }

    /// The world's national cups' hooks over the career's.
    fn national_cups<'s>(&self, career: &'s mut CareerState) -> NationalCupHooks<'s>
    where
        Self: 's,
    {
        NationalCupHooks {
            cups: self.world.national_cups(),
            state: &mut career.world.cups,
        }
    }
}

impl<X> CareerCupHooks for WorldComponents<'_, X> {
    /// Upstream's order: `WorldCups_CupMade`, `WorldEurope_DrawMade`.
    fn cup_made(
        &mut self,
        career: &mut CareerState,
        competition: &mut RunningCompetition,
        rng: &mut Rng,
    ) {
        CupHooks::cup_made(&mut self.national_cups(career), competition, rng);
        if let Some(cups) = self.knockout_cups() {
            cups.draw_made(competition, career.scalars.game_type.into());
        }
    }

    /// Upstream `WorldPlayoff_LevelWinner`.
    fn level_winner(
        &mut self,
        career: &mut CareerState,
        competition: &RunningCompetition,
        sides: (u16, u16),
    ) -> Option<TieSide> {
        self.contest(career, 0, |hooks| {
            CupHooks::level_winner(hooks, competition, sides)
        })
        .flatten()
    }

    /// Upstream's order: `WorldPlayoff_TieDecided`, `WorldCups_TieDecided`, `CupD_TieDecided`,
    /// `SuperCup_TieDecided`, `Ic2026_TieDecided` (its season record's lines frozen in the season
    /// shown's extra lines), `UefaQual_TieDecided`, `Conti_TieDecided`.
    fn tie_decided(
        &mut self,
        career: &mut CareerState,
        (competition, copy_id): (&RunningCompetition, u8),
        tie: DecidedTie,
    ) {
        let copy_id = if self.fixes.contains(BugFixes::CONTEST_TIES) {
            // A stage has its tournament's own id: the copy's is another's, played before.
            competition.comp_id()
        } else {
            copy_id
        };
        self.contest(career, copy_id, |hooks| {
            CupHooks::tie_decided(hooks, competition, tie);
        });
        CupHooks::tie_decided(&mut self.national_cups(career), competition, tie);
        let comp_id = competition.comp_id();
        let sides = (tie.first, tie.second, tie.second_won);
        let facts = slot_cups_career(career);
        let mut lines = Vec::new();
        let parts = &mut career.world;
        slot_cups(self.world, &parts.pools, parts.cups.seasons).tie_decided(
            &mut parts.slot_cups,
            (&facts, comp_id),
            sides,
            &mut lines,
        );
        freeze_lines(career, lines);
        let club = career.scalars.sel_team_number;
        if let Some(contests) = self.world.qualifying_ties() {
            career
                .world
                .qualifying
                .tie_decided((contests, comp_id), sides, club);
        }
        if let Some(cups) = self.world.continental_cups() {
            career
                .world
                .conti
                .tie_decided(cups, sides, (comp_id, copy_id), club);
        }
    }

    /// Upstream's order: `WorldPlayoff_ArrangeNextRound` (its calendar's changes made at once),
    /// `WorldCups_ArrangeNextRound`, `CupD_ArrangeNextRound` (the level cup's round laid out by
    /// its table in the cup's grid), `WorldEurope_RoundPlayed`.
    fn round_arranged(&mut self, career: &mut CareerState, competition: &mut RunningCompetition) {
        let changed = self.contest(career, 0, |hooks| {
            CupHooks::round_arranged(hooks, competition);
            std::mem::take(&mut hooks.changed)
        });
        for change in changed.into_iter().flatten() {
            if let Err(error) = change_later(career, &change) {
                failed(career, error);
            }
        }
        CupHooks::round_arranged(&mut self.national_cups(career), competition);
        self.level_cup_round(career, competition);
        if let Some(cups) = self.knockout_cups() {
            cups.round_played(competition, career.scalars.game_type.into());
        }
    }

    /// Upstream `WorldPlayoff_RoundSize`.
    fn round_sized(&mut self, career: &mut CareerState, competition: &mut RunningCompetition) {
        self.contest(career, 0, |hooks| CupHooks::round_sized(hooks, competition));
    }

    /// Upstream `UefaPrize_CupWon`: the career club's prize for the cup won, in a world of the
    /// prizes.
    fn cup_won(&mut self, career: &mut CareerState, competition: &RunningCompetition, winner: u16) {
        let game_type = career.scalars.game_type.into();
        let Some(prizes) = prizes(self.world, &career.world.coefficients, game_type) else {
            return;
        };
        prizes.cup_won(
            (&mut career.world.money.prizes, &mut career.scalars),
            competition.comp_id(),
            winner,
        );
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource as rules_file;

    use super::*;
    use crate::conti_season::MainTie;
    use crate::params::CareerParams;
    use crate::roster::tests::career;
    use crate::state_hooks::StateHooks;
    use crate::world_components::CareerSettings;
    use openswos_competition::conti::fixture::cups;
    use openswos_competition::world_playoff::ContestKind;
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world::fixture::package;

    /// The career club's team word in these tests.
    const CLUB: u16 = 0x1203;

    /// The second qualifying tie's competition (the tests' world's).
    const TIE: u8 = 240;

    /// The career of the tests' club.
    fn club_career() -> CareerState {
        let mut state = career();
        state.scalars.sel_team_number = CLUB;
        state
    }

    /// The hooks of `world`'s components lent `state`, every bug fixed, no tournament played.
    fn with_hooks<T>(
        world: &World,
        state: &mut CareerState,
        run: impl FnOnce(&mut StateHooks<'_>) -> T,
    ) -> T {
        hooks_after(world, state, (BugFixes::default(), 0), run)
    }

    /// The hooks of `world`'s components lent `state`, of the bugs `fixes` fixed, the last
    /// tournament played of id `played`.
    fn hooks_after<T>(
        world: &World,
        state: &mut CareerState,
        (fixes, played): (BugFixes, u8),
        run: impl FnOnce(&mut StateHooks<'_>) -> T,
    ) -> T {
        let params = CareerParams::default();
        let mut components = WorldComponents {
            world,
            params: &params,
            settings: CareerSettings {
                finance: None,
                replacements_from_squad: false,
            },
            fixes,
            extras: &(),
        };
        run(&mut StateHooks::new(&mut components, state, played))
    }

    /// A tie of the club against another, the second winning or not.
    fn tie(first: u16, second: u16) -> DecidedTie {
        DecidedTie {
            first,
            second,
            second_won: true,
        }
    }

    #[test]
    fn a_world_of_no_components_leaves_the_career_as_it_was() {
        let world = World::from_package(&package()).expect("a valid world");
        let (mut state, mut rng) = (club_career(), Rng::default());
        let mut competition = RunningCompetition::default();
        competition.set_match_pairs_per_round(2);
        let before = (state.clone(), competition.clone());
        with_hooks(&world, &mut state, |hooks| {
            CupHooks::cup_made(hooks, &mut competition, &mut rng);
            assert_eq!(CupHooks::level_winner(hooks, &competition, (CLUB, 1)), None);
            CupHooks::tie_decided(hooks, &competition, tie(CLUB, 1));
            CupHooks::round_arranged(hooks, &mut competition);
            CupHooks::round_sized(hooks, &mut competition);
            CupHooks::cup_won(hooks, &competition, CLUB);
        });
        assert_eq!((state, competition), before);
        assert_eq!(rng, Rng::default());
    }

    #[test]
    fn the_club_s_qualifying_tie_is_kept_for_the_day_s_end() {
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
        let mut state = club_career();
        let before = state.clone();
        let mut competition = RunningCompetition::default();
        competition.set_comp_id(TIE);
        with_hooks(&world, &mut state, |hooks| {
            CupHooks::tie_decided(hooks, &competition, tie(1, 2));
        });
        assert_eq!(state, before, "another club's tie");
        competition.set_comp_id(TIE + 2);
        with_hooks(&world, &mut state, |hooks| {
            CupHooks::tie_decided(hooks, &competition, tie(CLUB, 2));
        });
        assert_eq!(state, before, "another contest");
        competition.set_comp_id(TIE);
        with_hooks(&world, &mut state, |hooks| {
            CupHooks::tie_decided(hooks, &competition, tie(2, CLUB));
        });
        assert_ne!(state.world.qualifying, before.world.qualifying);
        assert_eq!(state.world.session.failed, None);
    }
    /// The id of the tests' world's contest of groups.
    const GROUPS: u8 = 248;

    /// A domestic cup's id.
    const DOMESTIC: u8 = 12;

    /// The fixture's world with a contest of groups and the fixture's continental cups.
    fn contests_world() -> World {
        let names = || rules_file::ContestNames {
            name: "PLAY-OFF".to_owned(),
            short: "PLAY-OFF".to_owned(),
        };
        let mut package = package();
        package.rules.continental_cups = Some(cups());
        package.rules.league_playoffs = Some(rules_file::LeaguePlayoffs {
            leagues: Vec::new(),
            contests: Some(rules_file::PlayoffContests {
                knockout_id: 200,
                groups_id: GROUPS,
                groups_template: SymbolId("_euroCup".to_owned()),
                default_names: names(),
                group_play_out: names(),
                group_placement: names(),
                upper_play_out: names(),
                upper_play_off: names(),
                lower_play_off: names(),
                preliminary_round: "PRELIMINARY ROUND".to_owned(),
            }),
        });
        World::from_package(&package).expect("a valid world")
    }

    /// `state` after `sides`' tie of competition `comp_id`, the last tournament played `played`.
    fn decided(
        state: &CareerState,
        (comp_id, played): (u8, u8),
        fixes: BugFixes,
        sides: DecidedTie,
    ) -> CareerState {
        let mut state = state.clone();
        let mut competition = RunningCompetition::default();
        competition.set_comp_id(comp_id);
        hooks_after(&contests_world(), &mut state, (fixes, played), |hooks| {
            CupHooks::tie_decided(hooks, &competition, sides);
        });
        assert_eq!(state.world.session.failed, None);
        state
    }

    #[test]
    fn a_contest_of_groups_keeps_its_champion_when_its_clubs_meet_in_a_cup() {
        let mut state = club_career();
        let play_off = &mut state.world.play_off;
        (play_off.kind, play_off.count) = (Some(ContestKind::Groups), 3);
        for (entrant, team) in play_off.entrants.iter_mut().zip([CLUB, 1, 2]) {
            (entrant.team, entrant.priority) = (team, 1);
        }
        let original = BugFixes::all() - BugFixes::CONTEST_TIES;
        let result = |state: &CareerState| {
            let first = state.world.play_off.results[0];
            (first.winner, first.loser)
        };
        for fixes in [BugFixes::default(), original] {
            let ended = decided(&state, (GROUPS, GROUPS), fixes, tie(1, CLUB));
            assert_eq!(result(&ended), (0, 1), "its final");
            let after = decided(&ended, (DOMESTIC, GROUPS), fixes, tie(CLUB, 2));
            let kept = if fixes == original { (2, 0) } else { (0, 1) };
            assert_eq!(result(&after), kept, "a domestic cup's tie");
            let other = decided(&ended, (DOMESTIC, DOMESTIC), fixes, tie(CLUB, 2));
            assert_eq!(result(&other), (0, 1), "after another tournament");
        }
    }

    #[test]
    fn a_domestic_cup_s_tie_lost_leaves_the_club_in_its_continental_cup() {
        let state = club_career();
        let main = cups().main_comp_id;
        let original = BugFixes::all() - BugFixes::CONTEST_TIES;
        for (fixes, domestic) in [
            (BugFixes::default(), MainTie::None),
            (original, MainTie::Lost),
        ] {
            let lost = |ids: (u8, u8)| {
                decided(&state, ids, fixes, tie(CLUB, 2))
                    .world
                    .conti
                    .main_tie
            };
            assert_eq!(lost((main, main)), MainTie::Lost, "its own tie");
            assert_eq!(lost((DOMESTIC, main)), domestic);
            assert_eq!(lost((DOMESTIC, DOMESTIC)), MainTie::None);
        }
    }
}
