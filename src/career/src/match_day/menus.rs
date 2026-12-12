//! The match day's menus' logic (docs/PLAN.md M7 #8l2; upstream src/diy_competition.c): a
//! league's menu (`ShowDiyLeaguesTournamentMenu`, `DIYLeagueTournamentInit`,
//! `DIYLeagueTournamentNextMatch`, `…Result`, `…ViewResult`, `…MatchCommon`, `…Exit`) and a
//! cup's (`ShowDIYCupMenuWithParams`, `DIYCupInit`, `DIYCupFinish`, `DIYCupOnSelect1`, `…5`,
//! `…8`, `DIYCupOnSelectCommon`, `DIYCupOnSelect10`): what an entry chosen does to the career
//! and its competition, its state the menu keeps (upstream's globals); the menus' drawing, their
//! entries' places and focus the view's. A match the engine plays (an entry's MATCH, VIEW MATCH,
//! the match watched) is the driver's player's ([`MatchPlayer`], docs/PLAN.md M8 #3c): a match
//! left leaves the competition begun and the menu on.

use super::{Day, MatchDayError};
use crate::from_record::CareerLoads;
use crate::state::CareerState;
use openswos_common::code_enum;
use openswos_competition::codes::Activity;
use openswos_competition::codes::{CupMenuStep, Groups};
use openswos_competition::cup::identities;
use openswos_competition::league::{LeagueRules, sort_table};
use openswos_competition::running::RunningCompetition;
use openswos_competition::tournament::TournamentState;
use openswos_played::selector::{MatchPlayer, Selector};

code_enum! {
    /// A league's view of its fixtures (`_diyFixtureViewMode`).
    pub enum FixtureView: i16 {
        /// The table.
        Table = 0,
        /// The next fixture.
        Fixture = 1,
        /// The results.
        Results = -1,
    }
}

/// A round of two legs (`roundFormat` 2).
const TWO_LEGS: u16 = 2;

/// A cup's menu's match's arguments' copy (`_diyCupMenuArg0Copy`): its matches' view, its
/// current match's, its last result's (`0xFFFF`).
const NO_MATCH: u16 = 0;

/// See [`NO_MATCH`].
const MATCH_VIEW: u16 = 1;

/// See [`NO_MATCH`].
const LAST_RESULT: u16 = u16::MAX;

/// What a menu's entry chosen leaves: the menu on, or left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuFlow {
    /// The menu on.
    Stay,
    /// The menu left.
    Exit,
}

/// A league's menu's entry chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeagueCommand {
    /// NEXT MATCH (`DIYLeagueTournamentNextMatch`): a league done its competition over, the
    /// menu left; else its next fixture viewed.
    NextMatch,
    /// RESULT of a fixture a player's team plays (`DIYLeagueTournamentResult`): the entry's
    /// ordinal the slot's state A, the fixture simulated.
    Result {
        /// The entry's ordinal.
        entry: u16,
    },
    /// VIEW RESULT of a fixture of computer's teams (`DIYLeagueTournamentViewResult`): the
    /// entry's ordinal the slot's state C, the fixture simulated.
    ViewResult {
        /// The entry's ordinal.
        entry: u16,
    },
    /// MATCH of a fixture a player's team plays (`DIYLeagueTournamentMatch`): the entry's
    /// ordinal the slot's state A, the fixture played (selector 2, the squad's changes allowed).
    Match {
        /// The entry's ordinal.
        entry: u16,
    },
    /// The match of a fixture a player's team plays, watched (`DIYLeagueTournamentOnSelect4`):
    /// the entry's ordinal the slot's state A, the fixture played (selector 3).
    Watch {
        /// The entry's ordinal.
        entry: u16,
    },
    /// VIEW MATCH of a fixture of computer's teams (`DIYLeagueTournamentViewMatch`): the entry's
    /// ordinal the slot's state C, the fixture played (selector 1).
    ViewMatch {
        /// The entry's ordinal.
        entry: u16,
    },
    /// EXIT (`DIYLeagueTournamentExit`).
    Exit,
}

/// A league's menu (`ShowDiyLeaguesTournamentMenu`): its kind (a career's 1), whether only to
/// view it, its fixtures' view, whether all its matches are played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeagueMenu {
    /// `_diyTournamentType`.
    kind: u16,
    /// `_diyTournamentViewOnly`.
    view_only: bool,
    /// `_diyFixtureViewMode`.
    view_mode: FixtureView,
    /// `_diyAllMatchesPlayed`.
    all_played: bool,
}

impl LeagueMenu {
    /// Its fixtures' view.
    #[must_use]
    pub fn view_mode(&self) -> FixtureView {
        self.view_mode
    }

    /// Whether all its matches are played.
    #[must_use]
    pub fn all_played(&self) -> bool {
        self.all_played
    }
}

/// A cup's menu's entry chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CupCommand {
    /// The state's entry (`DIYCupOnSelect1`: NEXT MATCH, 2ND LEG ROUND, NEXT ROUND CupMenuStep::Draw, PLAY
    /// CupMenuStep::Replays, NEXT ROUND).
    Next,
    /// RESULT of a tie a player's team plays (`DIYCupOnSelect5`): the entry's ordinal the slot's
    /// state A, the tie simulated.
    Result {
        /// The entry's ordinal.
        entry: u16,
    },
    /// VIEW RESULT of a tie of computer's teams (`DIYCupOnSelect8`): the entry's ordinal the
    /// slot's state C, the tie simulated.
    ViewResult {
        /// The entry's ordinal.
        entry: u16,
    },
    /// MATCH of a tie a player's team plays (`DIYCupOnSelect3`): the entry's ordinal the slot's
    /// state A, the tie played (mode 2, the squad's changes allowed).
    Match {
        /// The entry's ordinal.
        entry: u16,
    },
    /// The match of a tie a player's team plays, watched (`DIYCupOnSelect4`): the entry's
    /// ordinal the slot's state A, the tie played (mode 3).
    Watch {
        /// The entry's ordinal.
        entry: u16,
    },
    /// VIEW MATCH of a tie of computer's teams (`DIYCupOnSelect6`): the entry's ordinal the
    /// slot's state C, the tie played (mode 1).
    ViewMatch {
        /// The entry's ordinal.
        entry: u16,
    },
    /// The match of a tie of computer's teams, watched (`DIYCupOnSelect7`): the entry's ordinal
    /// the slot's state C, the tie played (mode 3).
    ViewWatch {
        /// The entry's ordinal.
        entry: u16,
    },
    /// EXIT (`DIYCupOnSelect10`).
    Exit,
}

/// A cup's menu (`ShowDIYCupMenuWithParams`): its arguments (a career's 1, view only, the
/// focus's), its match's arguments' copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CupMenu {
    /// `_diyCupMenuArg0`.
    kind: u16,
    /// `_diyCupMenuArg1`.
    view_only: u16,
    /// `_diyCupMenuArg0Copy`.
    copy: u16,
}

impl CupMenu {
    /// Its match's arguments' copy (`_diyCupMenuArg0Copy`).
    #[must_use]
    pub fn copy(&self) -> u16 {
        self.copy
    }
}

impl<R: CareerLoads> Day<'_, '_, R> {
    /// The league's table sorted (`DIY_SortLeagueTableByStandings`).
    fn sort(&self, competition: &mut RunningCompetition) -> Result<(), MatchDayError> {
        let schedule = self.schedule(competition);
        let rules = LeagueRules {
            schedule: schedule.as_ref(),
            splits: self.play.splits,
            phases: self.play.phases,
        };
        sort_table(competition, &rules, self.held)?;
        Ok(())
    }

    /// A league's menu opened (`ShowDiyLeaguesTournamentMenu(kind, view_only, _)`,
    /// `DIYLeagueTournamentInit`): its table sorted; its fixtures' view the kind's; a league of
    /// no cycle left and no groups all played (its table viewed); only to view it, its table;
    /// the competition in play; in the season's update, its table.
    pub(super) fn open_league(
        &self,
        competition: &mut RunningCompetition,
        (kind, view_only): (u16, bool),
    ) -> Result<LeagueMenu, MatchDayError> {
        self.sort(competition)?;
        let mut menu = LeagueMenu {
            kind,
            view_only,
            view_mode: i16::try_from(kind).map_or(FixtureView::Fixture, FixtureView::from),
            all_played: false,
        };
        if competition.min_substitutes() == 0 && competition.has_groups() == Groups::None {
            menu.all_played = true;
            menu.view_mode = FixtureView::Table;
        }
        if view_only {
            menu.view_mode = FixtureView::Table;
        }
        competition.set_activity(Activity::InPlay);
        if self.flags.running.season_update {
            menu.view_mode = FixtureView::Table;
        }
        Ok(menu)
    }

    /// A league's menu's entry chosen, a match the engine plays `player`'s.
    ///
    /// # Errors
    ///
    /// [`MatchDayError`]'s of the fixture's play or the table's sort.
    pub(super) fn league_command(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
        (menu, player): (&mut LeagueMenu, &mut dyn MatchPlayer),
        command: LeagueCommand,
    ) -> Result<MenuFlow, MatchDayError> {
        match command {
            LeagueCommand::NextMatch => {
                if competition.min_substitutes() == 0 {
                    competition.set_activity(Activity::Over);
                    return Ok(MenuFlow::Exit);
                }
                if menu.view_mode != FixtureView::Fixture {
                    menu.view_mode = FixtureView::Fixture;
                }
                Ok(MenuFlow::Stay)
            }
            LeagueCommand::Result { entry }
            | LeagueCommand::Match { entry }
            | LeagueCommand::Watch { entry } => {
                competition.set_slot_state_a(entry.cast_signed());
                let selector = match command {
                    LeagueCommand::Match { .. } => Selector::Match,
                    LeagueCommand::Watch { .. } => Selector::Watched,
                    LeagueCommand::Result { .. }
                    | LeagueCommand::NextMatch
                    | LeagueCommand::ViewResult { .. }
                    | LeagueCommand::ViewMatch { .. }
                    | LeagueCommand::Exit => Selector::Result,
                };
                self.league_result(state, (competition, tournament), menu, (selector, player))
            }
            LeagueCommand::ViewResult { entry } | LeagueCommand::ViewMatch { entry } => {
                competition.set_slot_state_c(entry.cast_signed());
                let selector = if matches!(command, LeagueCommand::ViewMatch { .. }) {
                    Selector::ViewMatch
                } else {
                    Selector::Result
                };
                self.league_result(state, (competition, tournament), menu, (selector, player))
            }
            LeagueCommand::Exit => {
                let groups = competition.has_groups();
                let cycles = competition.min_substitutes();
                if groups == Groups::None {
                    if cycles != 0 {
                        return Ok(MenuFlow::Exit);
                    }
                    competition.set_activity(Activity::Over);
                    return Ok(MenuFlow::Exit);
                }
                if groups == Groups::LastStage && cycles == 0 {
                    return Ok(MenuFlow::Exit);
                }
                competition.set_has_groups(Groups::NotAdvancing);
                Ok(MenuFlow::Exit)
            }
        }
    }

    /// A fixture's result (`DIYLeagueTournamentMatchCommon(selector)`): the fixture simulated
    /// or played (`DIY_PlayOrSimulateLeagueFixture`, the squad's changes a career menu's; a
    /// match left, the menu on as it was); the results viewed, all played once a league of
    /// groups, a career's day's end, or a league of no cycle left (but a stage's) is; the table
    /// sorted.
    fn league_result(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
        menu: &mut LeagueMenu,
        (selector, player): (Selector, &mut dyn MatchPlayer),
    ) -> Result<MenuFlow, MatchDayError> {
        let played = self.play_fixture(
            state,
            (&mut *competition, &mut *tournament),
            (selector, menu.kind != 0, player),
        )?;
        if !played {
            return Ok(MenuFlow::Stay);
        }
        menu.view_mode = FixtureView::Results;
        let all_played = competition.has_groups_diy() != 0
            || (menu.kind != 0 && competition.league_current_slot() != 0)
            || (competition.min_substitutes() == 0 && competition.has_groups() != Groups::Stage);
        if all_played {
            menu.all_played = true;
        }
        self.sort(competition)?;
        Ok(MenuFlow::Stay)
    }

    /// A cup's menu opened (`ShowDIYCupMenuWithParams(kind, view_only, _)`, `DIYCupInit`,
    /// `DIYCupFinish`): its state its matches' (a round complete, its end's: no match), a
    /// finished cup of no groups its end's (no match), only to view it no match; the
    /// competition in play (in the season's update, no match); its teams' identities again (`DIY_BuildTeamSelectionPointerCache`),
    /// its round iterator kept.
    pub(super) fn open_cup(
        &self,
        competition: &mut RunningCompetition,
        (kind, view_only): (u16, u16),
    ) -> Result<CupMenu, MatchDayError> {
        let mut menu = CupMenu {
            kind,
            view_only,
            copy: kind,
        };
        if kind != 0 {
            competition.set_menu_state(CupMenuStep::Matches);
            if competition.round_complete() != 0 {
                competition.set_menu_state(CupMenuStep::CupEnd);
                menu.copy = NO_MATCH;
            }
        }
        if competition.competition_finished() != 0 && competition.has_groups() == Groups::None {
            menu.copy = NO_MATCH;
            competition.set_menu_state(CupMenuStep::CupEnd);
        }
        if view_only != 0 {
            menu.copy = NO_MATCH;
        }
        competition.set_activity(Activity::InPlay);
        if self.flags.running.season_update {
            menu.copy = NO_MATCH;
        }
        let iterator = competition.round_iterator();
        let held = self.held;
        identities(competition, &|bytes| held.loaded(bytes))?;
        competition.set_round_iterator(iterator);
        Ok(menu)
    }

    /// A cup's menu's entry chosen.
    ///
    /// # Errors
    ///
    /// [`MatchDayError`]'s of the tie's play or the next round's arrangement.
    pub(super) fn cup_command(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
        (menu, player): (&mut CupMenu, &mut dyn MatchPlayer),
        command: CupCommand,
    ) -> Result<MenuFlow, MatchDayError> {
        let (slot_a, selector) = match command {
            CupCommand::Result { .. } => (true, Selector::Result),
            CupCommand::Match { .. } => (true, Selector::Match),
            CupCommand::Watch { .. } => (true, Selector::Watched),
            CupCommand::ViewResult { .. } => (false, Selector::Result),
            CupCommand::ViewMatch { .. } => (false, Selector::ViewMatch),
            CupCommand::ViewWatch { .. } => (false, Selector::Watched),
            CupCommand::Next | CupCommand::Exit => (false, Selector::Result),
        };
        match command {
            CupCommand::Next => self.cup_next(state, (competition, tournament), menu),
            CupCommand::Result { entry }
            | CupCommand::Match { entry }
            | CupCommand::Watch { entry }
            | CupCommand::ViewResult { entry }
            | CupCommand::ViewMatch { entry }
            | CupCommand::ViewWatch { entry } => {
                if slot_a {
                    competition.set_slot_state_a(entry.cast_signed());
                } else {
                    competition.set_slot_state_c(entry.cast_signed());
                }
                self.cup_result(state, (competition, tournament), menu, (selector, player))
            }
            CupCommand::Exit => {
                let groups = competition.has_groups();
                let finished = competition.competition_finished();
                if groups != Groups::None {
                    if !(groups == Groups::LastStage && finished != 0) {
                        competition.set_has_groups(Groups::NotAdvancing);
                    }
                } else if finished != 0 {
                    competition.set_activity(Activity::Over);
                }
                Ok(MenuFlow::Exit)
            }
        }
    }

    /// The state's entry (`DIYCupOnSelect1`): second legs to arrange, replays or the next
    /// round, the next round arranged ([`Day::next_round`]), its matches again; the next
    /// round's draw, a career's cup's end, else its replays or its next round; a stage's end,
    /// the competition over and the menu left; its matches, a match viewed.
    fn cup_next(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
        menu: &mut CupMenu,
    ) -> Result<MenuFlow, MatchDayError> {
        match competition.menu_state() {
            CupMenuStep::SecondLegs | CupMenuStep::Replays | CupMenuStep::NextRound => {
                competition.set_menu_state(CupMenuStep::Matches);
                self.next_round(state, (competition, tournament))?;
            }
            CupMenuStep::Draw => {
                let next = if menu.kind != 0 {
                    CupMenuStep::CupEnd
                } else if competition.second_leg_counter() != 0 {
                    CupMenuStep::Replays
                } else {
                    CupMenuStep::NextRound
                };
                competition.set_menu_state(next);
            }
            CupMenuStep::StageEnd => {
                competition.set_activity(Activity::Over);
                return Ok(MenuFlow::Exit);
            }
            CupMenuStep::Matches | CupMenuStep::CupEnd | CupMenuStep::Other(_) => {
                menu.copy = MATCH_VIEW;
            }
        }
        Ok(MenuFlow::Stay)
    }

    /// A tie's result (`DIYCupOnSelectCommon(mode)`): the tie simulated or played
    /// (`DIY_PlayCupMatchAndAdvance`, the squad's changes a career menu's; a match left, the menu
    /// on as it was), the last result viewed; at the round's end its
    /// state next (a career's stage of groups, its cup's end): after first legs, the second
    /// legs' (a career's, its cup's end); undecided ties, replays (but a cup's earlier round's,
    /// the next round's draw; a career's last round's, its cup's end); a stage of groups', its
    /// end (the last stage's checked on); a round of replays' or the cup's last, the next
    /// round (a career's, its cup's end); else the next round's draw. Checked, a finished cup's
    /// state its end's.
    fn cup_result(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
        menu: &mut CupMenu,
        (selector, player): (Selector, &mut dyn MatchPlayer),
    ) -> Result<MenuFlow, MatchDayError> {
        let played = self.play_cup_fixture(
            state,
            (&mut *competition, &mut *tournament),
            (selector, menu.kind != 0, player),
        )?;
        if !played {
            return Ok(MenuFlow::Stay);
        }
        menu.copy = LAST_RESULT;
        let career = menu.kind != 0;
        let last_round = u32::from(competition.current_round_index().cast_unsigned()) + 1
            == u32::from(competition.num_rounds().cast_unsigned());
        let ended = if career {
            CupMenuStep::CupEnd
        } else {
            CupMenuStep::NextRound
        };
        let (next, checked) = if competition.round_complete() == 0 {
            (None, true)
        } else if competition.has_groups() != Groups::None && career {
            (Some(CupMenuStep::CupEnd), true)
        } else if competition.competition_format() == 0 && competition.round_format() == TWO_LEGS {
            (
                Some(if career {
                    CupMenuStep::CupEnd
                } else {
                    CupMenuStep::SecondLegs
                }),
                true,
            )
        } else if competition.second_leg_counter() != 0 {
            let next = if competition.group_section_flag() != 0
                || competition.has_groups() != Groups::None
            {
                CupMenuStep::Replays
            } else if !last_round {
                CupMenuStep::Draw
            } else if career {
                CupMenuStep::CupEnd
            } else {
                CupMenuStep::Replays
            };
            (Some(next), true)
        } else if competition.has_groups() != Groups::None {
            (
                Some(CupMenuStep::StageEnd),
                competition.has_groups() == Groups::LastStage,
            )
        } else if competition.group_section_flag() != 0 || last_round {
            (Some(ended), true)
        } else {
            (Some(CupMenuStep::Draw), true)
        };
        if let Some(next) = next {
            competition.set_menu_state(next);
        }
        if checked && competition.competition_finished() != 0 {
            competition.set_menu_state(CupMenuStep::CupEnd);
        }
        Ok(MenuFlow::Stay)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use openswos_competition::results::Played;
    use openswos_played::selector::{CachePlayed, MatchAsked};
    use openswos_rng::Rng;
    use openswos_team_resource::TeamControls;

    use super::*;
    use crate::auto_advance::Running;
    use crate::auto_advance::tests::started;
    use crate::auto_advance::tests::{HomeWins, NO_PHASES};
    use crate::from_record::Loads;
    use crate::match_day::slot::ready;
    use crate::match_day::slot::tests::{
        CUP_TEAMS, LEAGUE_SELECTED, career_of, cup_career, flags, games, on_day_with,
    };
    use crate::slots::CareerSlot;
    use openswos_competition::cup::fixture::{REPLAYED, started as cup_of};
    use openswos_competition::results::{MatchResults, MatchSetup, Sides};
    use openswos_competition::table::Score;
    use openswos_sim::{CAREER_LINE_UP, SimError, Squads};

    /// A league's menu's RESULT's ordinal, VIEW RESULT's.
    const RESULT: u16 = 5;

    /// See [`RESULT`].
    const VIEW_RESULT: u16 = 8;

    /// `call` on a match day's day of `state`, its competition loaded from slot `slot`.
    fn with_day<T>(
        state: &mut CareerState,
        slot: CareerSlot,
        call: impl FnOnce(&mut Day<'_, '_, HomeWins>, &mut CareerState, Playing<'_>) -> T,
    ) -> T {
        let mut results = HomeWins(Squads {
            selected: Vec::new(),
            career: None,
        });
        with_results(state, slot, &mut results, call)
    }

    /// [`with_day`] of results `results`, the career's squads theirs.
    fn with_results<R: CareerLoads, T>(
        state: &mut CareerState,
        slot: CareerSlot,
        results: &mut R,
        call: impl FnOnce(&mut Day<'_, '_, R>, &mut CareerState, Playing<'_>) -> T,
    ) -> T {
        let buffer = slot.buffer(state).expect("the slot");
        let (mut competition, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        buffer.load(&mut competition, &mut tournament);
        let held = ready(state, results, (Running::default(), NO_PHASES)).expect("ready");
        let mut rng = Rng::default();
        let (outcome, _) = on_day_with(results, |play, counted, results| {
            let mut day = Day {
                play,
                records: counted,
                results,
                flags: flags(),
                held: &held,
                rng: &mut rng,
            };
            call(&mut day, state, (&mut competition, &mut tournament))
        });
        outcome
    }

    /// A match day's playing.
    type Playing<'p> = (&'p mut RunningCompetition, &'p mut TournamentState);

    /// The menu `open` opens on `state`'s slot `slot`'s competition, `before` and `after` it
    /// opens: the menu and the competition after.
    fn opened<M>(
        state: &mut CareerState,
        slot: CareerSlot,
        (before, after): (
            impl FnOnce(&mut RunningCompetition),
            impl FnOnce(&mut RunningCompetition),
        ),
        open: impl FnOnce(&Day<'_, '_, HomeWins>, &mut RunningCompetition) -> M,
    ) -> (M, RunningCompetition) {
        with_day(state, slot, |day, _, (competition, _)| {
            before(competition);
            let menu = open(day, competition);
            after(competition);
            (menu, competition.clone())
        })
    }

    /// The career's league's menu of `state`'s league's slot ([`opened`]).
    pub(crate) fn opened_league(
        state: &mut CareerState,
        adjust: (
            impl FnOnce(&mut RunningCompetition),
            impl FnOnce(&mut RunningCompetition),
        ),
    ) -> (LeagueMenu, RunningCompetition) {
        opened(state, CareerSlot::Primary, adjust, |day, competition| {
            day.open_league(competition, (1, false)).expect("opened")
        })
    }

    /// The career's cup's menu of `state`'s cup's slot ([`opened`]).
    pub(crate) fn opened_cup(
        state: &mut CareerState,
        adjust: (
            impl FnOnce(&mut RunningCompetition),
            impl FnOnce(&mut RunningCompetition),
        ),
    ) -> (CupMenu, RunningCompetition) {
        opened(state, CareerSlot::Secondary, adjust, |day, competition| {
            day.open_cup(competition, (1, 0)).expect("opened")
        })
    }

    /// The league of four in the league's slot, the club the player's.
    fn league_career() -> CareerState {
        let mut competition = started();
        career_of(
            (&mut competition, None),
            CareerSlot::Primary,
            (LEAGUE_SELECTED, None, TeamControls::PlayerCoach),
        )
    }

    #[test]
    fn a_league_s_menu_opens_in_play_on_its_fixtures_and_plays_its_results() {
        let mut state = league_career();
        with_day(
            &mut state,
            CareerSlot::Primary,
            |day, state, (competition, tournament)| {
                let mut menu = day.open_league(competition, (1, false)).expect("opened");
                assert_eq!(competition.activity(), Activity::InPlay);
                assert_eq!(
                    (menu.view_mode(), menu.all_played()),
                    (FixtureView::Fixture, false)
                );
                assert_eq!(
                    day.league_command(
                        state,
                        (competition, tournament),
                        (&mut menu, &mut NoMatches),
                        LeagueCommand::NextMatch
                    ),
                    Ok(MenuFlow::Stay)
                );
                let flow = day.league_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut NoMatches),
                    LeagueCommand::Result { entry: RESULT },
                );
                assert_eq!(flow, Ok(MenuFlow::Stay));
                assert_eq!(competition.slot_state_a(), RESULT.cast_signed());
                assert_eq!(menu.view_mode(), FixtureView::Results);
                assert!(!menu.all_played(), "the day's other fixture left");
                let flow = day.league_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut NoMatches),
                    LeagueCommand::ViewResult { entry: VIEW_RESULT },
                );
                assert_eq!(flow, Ok(MenuFlow::Stay));
                assert_eq!(competition.slot_state_c(), VIEW_RESULT.cast_signed());
                assert!(menu.all_played(), "a career's day's end");
                assert_eq!(
                    games(competition).iter().sum::<u16>(),
                    4,
                    "the day's two fixtures"
                );
                assert_eq!(
                    day.league_command(
                        state,
                        (competition, tournament),
                        (&mut menu, &mut NoMatches),
                        LeagueCommand::Exit
                    ),
                    Ok(MenuFlow::Exit)
                );
                assert_eq!(competition.activity(), Activity::InPlay, "its cycles left");
            },
        );
    }

    /// Results whose matches a player plays: a played match's normal time cached, a simulated
    /// one the home side's by a goal.
    struct Cached {
        /// The squads.
        squads: Squads,
        /// The played match's normal time cached.
        cached: Option<Score>,
        /// The played results taken.
        taken: u32,
    }

    impl MatchResults for Cached {
        fn normal_time(
            &mut self,
            _: &RunningCompetition,
            _: Sides,
            _: &MatchSetup,
            _: &mut Rng,
        ) -> Result<Score, SimError> {
            Ok(match self.cached.take() {
                Some(score) => {
                    self.taken += 1;
                    score
                }
                None => Score { home: 1, away: 0 },
            })
        }

        fn extra_time(&mut self, _: Sides, _: &mut Rng) -> Result<Score, SimError> {
            Ok(Score { home: 0, away: 0 })
        }

        fn penalties(&mut self, _: Sides, _: &mut Rng) -> Result<Score, SimError> {
            Ok(Score { home: 0, away: 0 })
        }
    }

    impl CachePlayed for Cached {
        fn cache_played(&mut self, played: Played) {
            self.cached = Some(played.normal_time);
        }
    }

    impl crate::auto_advance::CareerSquads for Cached {
        fn squads_mut(&mut self) -> &mut Squads {
            &mut self.squads
        }

        fn scorers(&self) -> [[u8; CAREER_LINE_UP]; 2] {
            [[0; CAREER_LINE_UP]; 2]
        }
    }

    impl CareerLoads for Cached {
        fn set_loads(&mut self, _: Loads) {}
    }

    /// A player of the matches asked: each one asked kept, its result `result` (none: left).
    struct Plays {
        /// The matches asked.
        asked: Vec<MatchAsked>,
        /// The result.
        result: Option<Played>,
    }

    impl MatchPlayer for Plays {
        fn play(&mut self, asked: &MatchAsked, _squads: &mut Squads) -> Option<Played> {
            self.asked.push(*asked);
            self.result
        }
    }

    /// The goals the league's rows scored.
    fn goals(competition: &RunningCompetition) -> u16 {
        (0..4).map(|row| competition.row(row).line.goals_for).sum()
    }

    #[test]
    fn a_league_s_match_is_played_by_the_player_and_a_match_left_leaves_it_begun() {
        let score = |home, away| Score { home, away };
        let mut state = league_career();
        let mut results = Cached {
            squads: Squads {
                selected: Vec::new(),
                career: None,
            },
            cached: None,
            taken: 0,
        };
        with_results(
            &mut state,
            CareerSlot::Primary,
            &mut results,
            |day, state, (competition, tournament)| {
                let mut menu = day.open_league(competition, (1, false)).expect("opened");
                let mut left = Plays {
                    asked: Vec::new(),
                    result: None,
                };
                let flow = day.league_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut left),
                    LeagueCommand::Watch { entry: RESULT },
                );
                assert_eq!(flow, Ok(MenuFlow::Stay));
                assert_eq!(left.asked.len(), 1);
                let asked = left.asked[0];
                assert!(asked.line_up.watched, "watched");
                assert_eq!(competition.slot_state_a(), RESULT.cast_signed());
                assert_eq!(competition.match_started(), 1, "begun");
                assert_eq!(games(competition).iter().sum::<u16>(), 0, "none played");
                assert_eq!(menu.view_mode(), FixtureView::Fixture, "the menu as it was");
                let mut plays = Plays {
                    asked: Vec::new(),
                    result: Some(Played {
                        normal_time: score(3, 2),
                        extra_time: None,
                        penalties: None,
                    }),
                };
                let flow = day.league_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut plays),
                    LeagueCommand::Match { entry: RESULT },
                );
                assert_eq!(flow, Ok(MenuFlow::Stay));
                assert_eq!(plays.asked[0].sides, asked.sides, "the same fixture");
                let matched = plays.asked[0].line_up;
                assert!(matched.squad_changes && !matched.watched, "MATCH's");
                assert_eq!(goals(competition), 5, "the played match's");
                assert_eq!(menu.view_mode(), FixtureView::Results);
                let flow = day.league_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut plays),
                    LeagueCommand::ViewMatch { entry: VIEW_RESULT },
                );
                assert_eq!(flow, Ok(MenuFlow::Stay));
                assert_eq!(competition.slot_state_c(), VIEW_RESULT.cast_signed());
                let viewed = plays.asked[1].line_up;
                assert!(
                    viewed.squad_changes && !viewed.watched,
                    "a career's VIEW MATCH"
                );
                assert_eq!(goals(competition), 10, "both played");
                assert!(menu.all_played());
            },
        );
        assert_eq!(results.taken, 2, "both played results taken");
    }

    #[test]
    fn a_league_done_is_all_played_its_next_match_and_exit_end_it() {
        let mut state = league_career();
        with_day(
            &mut state,
            CareerSlot::Primary,
            |day, state, (competition, tournament)| {
                competition.set_min_substitutes(0);
                let mut menu = day.open_league(competition, (1, false)).expect("opened");
                assert_eq!(
                    (menu.view_mode(), menu.all_played()),
                    (FixtureView::Table, true)
                );
                assert_eq!(
                    day.league_command(
                        state,
                        (competition, tournament),
                        (&mut menu, &mut NoMatches),
                        LeagueCommand::NextMatch
                    ),
                    Ok(MenuFlow::Exit)
                );
                assert_eq!(competition.activity(), Activity::Over);
                competition.set_activity(Activity::InPlay);
                assert_eq!(
                    day.league_command(
                        state,
                        (competition, tournament),
                        (&mut menu, &mut NoMatches),
                        LeagueCommand::Exit
                    ),
                    Ok(MenuFlow::Exit)
                );
                assert_eq!(competition.activity(), Activity::Over);
                let menu = day.open_league(competition, (1, true)).expect("opened");
                assert_eq!(menu.view_mode(), FixtureView::Table, "only to view it");
            },
        );
    }

    #[test]
    fn a_done_league_of_groups_is_not_all_played_its_last_stage_left_early_holds() {
        let mut state = league_career();
        with_day(
            &mut state,
            CareerSlot::Primary,
            |day, state, (competition, tournament)| {
                competition.set_min_substitutes(0);
                competition.set_has_groups(Groups::Stage);
                let mut menu = day.open_league(competition, (1, false)).expect("opened");
                assert!(!menu.all_played(), "a stage of groups");
                competition.set_has_groups(Groups::LastStage);
                competition.set_min_substitutes(1);
                day.league_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut NoMatches),
                    LeagueCommand::Exit,
                )
                .expect("left");
                assert_eq!(
                    competition.has_groups(),
                    Groups::NotAdvancing,
                    "its cycles left"
                );
            },
        );
    }

    #[test]
    fn a_stage_s_league_left_does_not_advance_but_its_last_done() {
        let mut state = league_career();
        with_day(
            &mut state,
            CareerSlot::Primary,
            |day, state, (competition, tournament)| {
                let mut menu = day.open_league(competition, (1, false)).expect("opened");
                competition.set_has_groups(Groups::Stage);
                day.league_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut NoMatches),
                    LeagueCommand::Exit,
                )
                .expect("left");
                assert_eq!(competition.has_groups(), Groups::NotAdvancing);
                competition.set_has_groups(Groups::LastStage);
                competition.set_min_substitutes(0);
                day.league_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut NoMatches),
                    LeagueCommand::Exit,
                )
                .expect("left");
                assert_eq!(competition.has_groups(), Groups::LastStage);
            },
        );
    }

    #[test]
    fn a_cup_s_menu_opens_on_its_matches_or_its_end() {
        let mut state = cup_career();
        with_day(
            &mut state,
            CareerSlot::Secondary,
            |day, _, (competition, _)| {
                competition.set_round_iterator(STALE);
                let menu = day.open_cup(competition, (1, 0)).expect("opened");
                assert_eq!(
                    (competition.menu_state(), menu.copy()),
                    (CupMenuStep::Matches, 1)
                );
                assert_eq!(competition.activity(), Activity::InPlay);
                assert_eq!(competition.round_iterator(), STALE, "its iterator kept");
                competition.set_round_complete(1);
                let menu = day.open_cup(competition, (1, 0)).expect("opened");
                assert_eq!(
                    (competition.menu_state(), menu.copy()),
                    (CupMenuStep::CupEnd, NO_MATCH)
                );
                competition.set_round_complete(0);
                competition.set_competition_finished(1);
                let menu = day.open_cup(competition, (1, 0)).expect("opened");
                assert_eq!(
                    (competition.menu_state(), menu.copy()),
                    (CupMenuStep::CupEnd, NO_MATCH)
                );
                competition.set_competition_finished(0);
                let menu = day.open_cup(competition, (1, 1)).expect("opened");
                assert_eq!(menu.copy(), NO_MATCH, "only to view it");
            },
        );
    }

    /// The player of the tests' simulated entries: asked no match.
    struct NoMatches;

    impl MatchPlayer for NoMatches {
        fn play(&mut self, _asked: &MatchAsked, _squads: &mut Squads) -> Option<Played> {
            panic!("no match asked");
        }
    }

    /// Results all draws: no extra time's or shoot-out's goal.
    struct Draws(Squads);

    impl MatchResults for Draws {
        fn normal_time(
            &mut self,
            _: &RunningCompetition,
            _: Sides,
            _: &MatchSetup,
            _: &mut Rng,
        ) -> Result<Score, SimError> {
            Ok(Score { home: 0, away: 0 })
        }

        fn extra_time(&mut self, _: Sides, _: &mut Rng) -> Result<Score, SimError> {
            Ok(Score { home: 0, away: 0 })
        }

        fn penalties(&mut self, _: Sides, _: &mut Rng) -> Result<Score, SimError> {
            Ok(Score { home: 0, away: 0 })
        }
    }

    impl CachePlayed for Draws {
        fn cache_played(&mut self, _played: Played) {
            panic!("no match played here");
        }
    }

    impl crate::auto_advance::CareerSquads for Draws {
        fn squads_mut(&mut self) -> &mut Squads {
            &mut self.0
        }

        fn scorers(&self) -> [[u8; CAREER_LINE_UP]; 2] {
            [[0; CAREER_LINE_UP]; 2]
        }
    }

    impl CareerLoads for Draws {
        fn set_loads(&mut self, _: Loads) {}
    }

    #[test]
    fn a_cup_s_match_is_played_by_the_player_and_a_match_left_leaves_it_begun() {
        let mut state = replays_career();
        let mut results = Cached {
            squads: Squads {
                selected: Vec::new(),
                career: None,
            },
            cached: None,
            taken: 0,
        };
        with_results(
            &mut state,
            CareerSlot::Secondary,
            &mut results,
            |day, state, (competition, tournament)| {
                let mut menu = day.open_cup(competition, (1, 0)).expect("opened");
                let tie = competition.cup_current_match_index();
                let mut left = Plays {
                    asked: Vec::new(),
                    result: None,
                };
                let flow = day.cup_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut left),
                    CupCommand::Watch { entry: RESULT },
                );
                assert_eq!(flow, Ok(MenuFlow::Stay));
                let asked = left.asked[0].line_up;
                assert!(asked.squad_changes && asked.watched, "watched");
                assert_eq!(competition.slot_state_a(), RESULT.cast_signed());
                assert_eq!(competition.match_started(), 1, "begun");
                assert_eq!(competition.cup_current_match_index(), tie, "the tie left");
                competition.set_slot_state_c(0);
                let flow = day.cup_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut left),
                    CupCommand::ViewWatch { entry: VIEW_RESULT },
                );
                assert_eq!(flow, Ok(MenuFlow::Stay));
                assert!(left.asked[1].line_up.watched, "watched");
                assert_eq!(competition.slot_state_c(), VIEW_RESULT.cast_signed());
                assert_eq!(competition.slot_state_a(), RESULT.cast_signed(), "A kept");
                competition.set_slot_state_c(0);
                let mut plays = Plays {
                    asked: Vec::new(),
                    result: Some(Played {
                        normal_time: Score { home: 0, away: 2 },
                        extra_time: None,
                        penalties: None,
                    }),
                };
                let flow = day.cup_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut plays),
                    CupCommand::ViewMatch { entry: VIEW_RESULT },
                );
                assert_eq!(flow, Ok(MenuFlow::Stay));
                assert_eq!(competition.slot_state_c(), VIEW_RESULT.cast_signed());
                assert_ne!(competition.cup_current_match_index(), tie, "the tie played");
            },
        );
        assert_eq!(results.taken, 1, "the played result taken");
    }

    /// A cup of eight replaying its drawn ties in the career's cup's slot, the player team 1.
    fn replays_career() -> CareerState {
        let mut competition = cup_of(8, [REPLAYED; 6]);
        career_of(
            (&mut competition, None),
            CareerSlot::Secondary,
            (CUP_TEAMS, Some(1), TeamControls::PlayerCoach),
        )
    }

    /// The ties of a cup's round all played through its menu (`kind` its menu's), each its
    /// RESULT.
    fn round_played<R: CareerLoads>(
        day: &mut Day<'_, '_, R>,
        state: &mut CareerState,
        (competition, tournament): Playing<'_>,
        menu: &mut CupMenu,
    ) {
        while competition.round_complete() == 0 {
            day.cup_command(
                state,
                (competition, tournament),
                (menu, &mut NoMatches),
                CupCommand::Result { entry: RESULT },
            )
            .expect("played");
        }
    }

    #[test]
    fn a_round_of_drawn_ties_leads_to_the_draw_or_a_career_s_cup_end() {
        let mut state = replays_career();
        let mut draws = Draws(Squads {
            selected: Vec::new(),
            career: None,
        });
        with_results(
            &mut state,
            CareerSlot::Secondary,
            &mut draws,
            |day, state, (competition, tournament)| {
                let mut menu = day.open_cup(competition, (1, 0)).expect("opened");
                round_played(day, state, (competition, tournament), &mut menu);
                assert_ne!(competition.second_leg_counter(), 0, "its ties to replay");
                assert_eq!(
                    competition.menu_state(),
                    CupMenuStep::Draw,
                    "an earlier round's: the draw"
                );
            },
        );
        // A career's stage's round of drawn ties: its cup's end, the stage not finished.
        let mut state = replays_career();
        let mut draws = Draws(Squads {
            selected: Vec::new(),
            career: None,
        });
        with_results(
            &mut state,
            CareerSlot::Secondary,
            &mut draws,
            |day, state, (competition, tournament)| {
                competition.set_has_groups(Groups::Stage);
                let mut menu = day.open_cup(competition, (1, 0)).expect("opened");
                round_played(day, state, (competition, tournament), &mut menu);
                assert_eq!(competition.competition_finished(), 0);
                assert_eq!(competition.menu_state(), CupMenuStep::CupEnd);
            },
        );
    }

    #[test]
    fn a_career_s_stage_round_ends_its_cup_another_s_stage_keeps_its_end() {
        let mut state = cup_career();
        with_day(
            &mut state,
            CareerSlot::Secondary,
            |day, state, (competition, tournament)| {
                competition.set_has_groups(Groups::Stage);
                let mut menu = day.open_cup(competition, (1, 0)).expect("opened");
                round_played(day, state, (competition, tournament), &mut menu);
                assert_eq!(competition.menu_state(), CupMenuStep::CupEnd, "a career's");
            },
        );
        let mut final_only = cup_of(2, [REPLAYED; 6]);
        let mut state = career_of(
            (&mut final_only, None),
            CareerSlot::Secondary,
            (2, Some(1), TeamControls::PlayerCoach),
        );
        with_day(
            &mut state,
            CareerSlot::Secondary,
            |day, state, (competition, tournament)| {
                competition.set_has_groups(Groups::Stage);
                let mut menu = day.open_cup(competition, (0, 0)).expect("opened");
                round_played(day, state, (competition, tournament), &mut menu);
                assert_ne!(competition.competition_finished(), 0);
                assert_eq!(
                    competition.menu_state(),
                    CupMenuStep::StageEnd,
                    "a stage's, not checked on"
                );
            },
        );
    }

    /// A cup's round iterator the menu's identities leave.
    const STALE: i16 = 9;

    #[test]
    fn a_cup_s_round_played_through_its_menu_leads_to_its_next_round() {
        let mut state = cup_career();
        with_day(
            &mut state,
            CareerSlot::Secondary,
            |day, state, (competition, tournament)| {
                let mut menu = day.open_cup(competition, (1, 0)).expect("opened");
                assert_eq!(
                    day.cup_command(
                        state,
                        (competition, tournament),
                        (&mut menu, &mut NoMatches),
                        CupCommand::Next
                    ),
                    Ok(MenuFlow::Stay)
                );
                assert_eq!(menu.copy(), MATCH_VIEW);
                for tie in 0..usize::from(CUP_TEAMS / 2) {
                    let command = if tie == 0 {
                        CupCommand::Result { entry: RESULT }
                    } else {
                        CupCommand::ViewResult { entry: VIEW_RESULT }
                    };
                    day.cup_command(
                        state,
                        (competition, tournament),
                        (&mut menu, &mut NoMatches),
                        command,
                    )
                    .expect("played");
                }
                assert_eq!(menu.copy(), LAST_RESULT);
                assert_eq!(competition.slot_state_a(), RESULT.cast_signed());
                assert_eq!(competition.slot_state_c(), VIEW_RESULT.cast_signed());
                assert_eq!(
                    competition.menu_state(),
                    CupMenuStep::Draw,
                    "the next round's draw"
                );
                day.cup_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut NoMatches),
                    CupCommand::Next,
                )
                .expect("the draw");
                assert_eq!(competition.menu_state(), CupMenuStep::CupEnd, "a career's");
            },
        );
    }

    #[test]
    fn a_cup_s_states_entry_arranges_its_next_round_or_ends_its_stage() {
        let mut state = cup_career();
        with_day(
            &mut state,
            CareerSlot::Secondary,
            |day, state, (competition, tournament)| {
                let mut menu = day.open_cup(competition, (0, 0)).expect("opened");
                for (before, after) in [
                    (CupMenuStep::Draw, CupMenuStep::Replays),
                    (CupMenuStep::Draw, CupMenuStep::NextRound),
                ] {
                    competition.set_menu_state(before);
                    competition.set_second_leg_counter(u16::from(after == CupMenuStep::Replays));
                    day.cup_command(
                        state,
                        (competition, tournament),
                        (&mut menu, &mut NoMatches),
                        CupCommand::Next,
                    )
                    .expect("chosen");
                    assert_eq!(competition.menu_state(), after);
                }
                competition.set_menu_state(CupMenuStep::StageEnd);
                assert_eq!(
                    day.cup_command(
                        state,
                        (competition, tournament),
                        (&mut menu, &mut NoMatches),
                        CupCommand::Next
                    ),
                    Ok(MenuFlow::Exit)
                );
                assert_eq!(competition.activity(), Activity::Over);
                competition.set_menu_state(CupMenuStep::NextRound);
                competition.set_round_complete(1);
                competition.set_second_leg_counter(0);
                day.cup_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut NoMatches),
                    CupCommand::Next,
                )
                .expect("the next round");
                assert_eq!(competition.menu_state(), CupMenuStep::Matches);
            },
        );
    }

    #[test]
    fn a_cup_left_ends_or_holds_its_stage() {
        let mut state = cup_career();
        with_day(
            &mut state,
            CareerSlot::Secondary,
            |day, state, (competition, tournament)| {
                let mut menu = day.open_cup(competition, (1, 0)).expect("opened");
                competition.set_competition_finished(1);
                assert_eq!(
                    day.cup_command(
                        state,
                        (competition, tournament),
                        (&mut menu, &mut NoMatches),
                        CupCommand::Exit
                    ),
                    Ok(MenuFlow::Exit)
                );
                assert_eq!(competition.activity(), Activity::Over);
                competition.set_has_groups(Groups::Stage);
                day.cup_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut NoMatches),
                    CupCommand::Exit,
                )
                .expect("left");
                assert_eq!(competition.has_groups(), Groups::NotAdvancing);
                competition.set_has_groups(Groups::LastStage);
                day.cup_command(
                    state,
                    (competition, tournament),
                    (&mut menu, &mut NoMatches),
                    CupCommand::Exit,
                )
                .expect("left");
                assert_eq!(
                    competition.has_groups(),
                    Groups::LastStage,
                    "the last stage finished"
                );
            },
        );
    }
}
