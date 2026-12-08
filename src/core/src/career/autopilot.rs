//! The autopilot (docs/PLAN.md M7 #10b2; upstream src/career_autopilot.c's policy, the golden
//! test's): a career that plays itself over the core's API. The club's matches simulated, as
//! every other fixture ([`club_simulated`]: its controls the computer's); the hubs' next
//! action ([`hub_action`]); the slots' menus' entries their focus's ([`Autopilot`]: upstream
//! fires on each menu's selection). The season's result screens are skipped (the caller's
//! [`Show`](super::auto_advance::Show) none). The calls each action makes, and their world,
//! are the caller's (#10c).
//!
//! Upstream's test switches (a national team's job taken, the screenshots, a save in the middle
//! of a season) and a national coach's call-ups (the mods' `ModApi_CallUpPlayer`) are not the
//! autopilot's.

use super::match_day::{CupCommand, CupMenu, LeagueCommand, LeagueMenu, MenuDriver};
use openswos_career_params_json_resource::UnsignedKnob;

use super::params::CareerParams;
use super::state::CareerState;
use crate::competition::results::Played;
use crate::competition::running::RunningCompetition;
use crate::played::selector::{MatchAsked, MatchPlayer};
use crate::sim::Squads;

/// A team record's controls' offset (`teamControls`), the computer's.
const CONTROLS_AT: usize = 4;

/// See [`CONTROLS_AT`].
const COMPUTER: u8 = 1;

/// No offer accepted (`_teamNoOfferAccepted` `0xFFFF`).
const NO_OFFER: u16 = u16::MAX;

/// A cup's menu's state of the cup's end (`menuState` 6), its matches' (0).
const CUP_END: i16 = 6;

/// See [`CUP_END`].
const MATCHES: i16 = 0;

/// What the autopilot does next at the career's hubs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubAction {
    /// NEXT MATCH at the season's hub (`NextMatch`): the next match day (`Career_NextMatch`), the
    /// career after it (`UpdateCareerAfterMatch`), a sacked manager's season played out
    /// (`Career_PostMatchUpdate`).
    NextMatch,
    /// FINISH SEASON at the season's hub once the season is over (`PlayMatchMenu`:
    /// `SeasonFinished`).
    FinishSeason,
    /// CONTINUE CAREER at the season's end's hub (`ContinueCareer`): the next season, or after
    /// the career's last the manager retired.
    ContinueCareer,
    /// The career over: sacked, no offer accepted and none left (CONTINUE CAREER disabled).
    Over,
}

/// The autopilot's next action at the hub `state` is at (upstream's `CareerAutopilot_Tick`):
/// once the manager's year is closed (`_retired`, the season's end's hub), CONTINUE CAREER
/// unless it is disabled (a sacked manager of no offer accepted and none left, short of the
/// career's last season: the career over); else NEXT MATCH, FINISH SEASON once the season is
/// over (NEXT MATCH disabled). Faithful to the original: a sacked manager of offers continues
/// his career without taking one (the hub's CONTINUE CAREER is enabled), and the autopilot
/// takes no job (its JOB OFFERS shows none once CONTINUE CAREER is disabled).
#[must_use]
pub fn hub_action(state: &CareerState, params: &CareerParams) -> HubAction {
    let scalars = &state.scalars;
    if scalars.retired == 0 {
        return if scalars.season_finished == 0 {
            HubAction::NextMatch
        } else {
            HubAction::FinishSeason
        };
    }
    let last = params.unsigned(UnsignedKnob::NumSeasons).wrapping_sub(1);
    let offers = scalars.num_new_job_offers != 0 || scalars.num_job_offers != 0;
    let stranded =
        scalars.team_no_offer_accepted == NO_OFFER && scalars.youre_sacked != 0 && !offers;
    if scalars.current_season_showing != last && stranded {
        HubAction::Over
    } else {
        HubAction::ContinueCareer
    }
}

/// The club's matches simulated as every other fixture (upstream's autopilot, each pass): its
/// record's controls the computer's.
pub fn club_simulated(state: &mut CareerState) {
    state.club[CONTROLS_AT] = COMPUTER;
}

/// The slots' menus' entries as the autopilot fires them: each menu's focus
/// (`DIYLeagueTournament_UpdateMenuEntryVisibilityAndFocus`,
/// `DesignDIYCup_UpdateMenuEntriesVisibilityAndSelection`), every fixture the computer's (the
/// club's too, [`club_simulated`]): its result viewed, by the slot's state C's entry. A league's
/// menu's focus on EXIT once its matches are played, on its next fixture's result in its
/// fixtures' view of a league of matches left, else NEXT MATCH (NEXT ROUND); a cup's on EXIT at
/// its end, on its tie's result in its matches' view, else its state's entry. A career's menus
/// are never only to view. PLAY MATCH's focus on EXIT the first time (a league of groups' match
/// day, `_diyInitFocusOverride`) is not the autopilot's: it fires NEXT MATCH.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Autopilot;

impl MatchPlayer for Autopilot {
    /// The autopilot plays no match: it chooses the results (RESULT, VIEW RESULT), so none is
    /// asked of it; one would be left.
    fn play(&mut self, _asked: &MatchAsked, _squads: &mut Squads) -> Option<Played> {
        None
    }
}

impl MenuDriver for Autopilot {
    fn league(&mut self, menu: &LeagueMenu, competition: &RunningCompetition) -> LeagueCommand {
        if menu.all_played() {
            LeagueCommand::Exit
        } else if competition.min_substitutes() != 0 && menu.view_mode() > 0 {
            LeagueCommand::ViewResult {
                entry: competition.slot_state_c().cast_unsigned(),
            }
        } else {
            LeagueCommand::NextMatch
        }
    }

    fn cup(&mut self, menu: &CupMenu, competition: &RunningCompetition) -> CupCommand {
        let state = competition.menu_state();
        if state == CUP_END {
            CupCommand::Exit
        } else if state == MATCHES && menu.copy().cast_signed() > 0 {
            CupCommand::ViewResult {
                entry: competition.slot_state_c().cast_unsigned(),
            }
        } else {
            CupCommand::Next
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_rng::Rng;

    use super::*;
    use crate::career::match_day::fixtures::{
        cup_career, flags, games, league_career, opened_cup, opened_league, with_driver,
    };
    use crate::career::match_day::{MatchDayError, next_match};
    use crate::career::roster::tests::career;
    use crate::career::slots::CareerSlot;
    use crate::competition::tournament::TournamentState;

    /// The slots' state C's entry: VIEW RESULT (upstream's career's slots' default).
    const VIEW_RESULT: u16 = 8;

    /// The ties of the cup of eight's first round.
    const TIES: usize = 4;

    /// The club's unavailable players' list's bytes (4 entries of 4).
    const UNAVAILABLE_BYTES: usize = 16;

    /// The autopilot, its commands recorded.
    #[derive(Default)]
    struct Recorded {
        league: Vec<LeagueCommand>,
        cup: Vec<CupCommand>,
    }

    impl MatchPlayer for Recorded {
        fn play(&mut self, _asked: &MatchAsked, _squads: &mut Squads) -> Option<Played> {
            panic!("no match asked");
        }
    }

    impl MenuDriver for Recorded {
        fn league(&mut self, menu: &LeagueMenu, competition: &RunningCompetition) -> LeagueCommand {
            let command = Autopilot.league(menu, competition);
            self.league.push(command);
            command
        }

        fn cup(&mut self, menu: &CupMenu, competition: &RunningCompetition) -> CupCommand {
            let command = Autopilot.cup(menu, competition);
            self.cup.push(command);
            command
        }
    }

    #[test]
    fn the_hub_s_next_action_is_upstream_autopilot_s() {
        let params = CareerParams::default();
        let mut state = career();
        state.scalars.team_no_offer_accepted = NO_OFFER;
        assert_eq!(hub_action(&state, &params), HubAction::NextMatch);
        state.scalars.season_finished = 1;
        assert_eq!(hub_action(&state, &params), HubAction::FinishSeason);
        state.scalars.retired = 1;
        assert_eq!(hub_action(&state, &params), HubAction::ContinueCareer);
        state.scalars.youre_sacked = 1;
        assert_eq!(
            hub_action(&state, &params),
            HubAction::Over,
            "no offer left"
        );
        for (new, shown) in [(1, 0), (0, 1)] {
            state.scalars.num_new_job_offers = new;
            state.scalars.num_job_offers = shown;
            assert_eq!(
                hub_action(&state, &params),
                HubAction::ContinueCareer,
                "an offer left: the career goes on without it"
            );
        }
        state.scalars.num_new_job_offers = 0;
        state.scalars.num_job_offers = 0;
        state.scalars.team_no_offer_accepted = 0x0801;
        assert_eq!(
            hub_action(&state, &params),
            HubAction::ContinueCareer,
            "a job taken"
        );
        state.scalars.team_no_offer_accepted = NO_OFFER;
        state.scalars.current_season_showing =
            params.unsigned(UnsignedKnob::NumSeasons).wrapping_sub(1);
        assert_eq!(
            hub_action(&state, &params),
            HubAction::ContinueCareer,
            "the last season's: the manager retires"
        );
    }

    #[test]
    fn the_club_s_league_day_views_its_result() {
        let mut state = league_career();
        state.scalars.career_unavailable_player_list = vec![0; UNAVAILABLE_BYTES];
        club_simulated(&mut state);
        assert_eq!(state.club[CONTROLS_AT], COMPUTER);
        let (mut competition, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let mut driver = Recorded::default();
        let (outcome, _) = with_driver(&mut state, &mut driver, |state, calls, results| {
            next_match(
                state,
                (&mut competition, &mut tournament),
                calls,
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert_eq!(outcome, Ok(()));
        assert_eq!(
            state.scalars.career_match_simulated_flag, 1,
            "the club's match"
        );
        let played = CareerSlot::Primary
            .buffer(&state)
            .expect("the slot")
            .competition();
        assert_eq!(played.slot_state_c().cast_unsigned(), VIEW_RESULT);
        assert!(
            games(&played).iter().all(|&games| games == 1),
            "the day played"
        );
        let viewed = LeagueCommand::ViewResult { entry: VIEW_RESULT };
        assert_eq!(
            driver.league,
            [
                viewed,
                LeagueCommand::NextMatch,
                viewed,
                LeagueCommand::Exit
            ],
            "each fixture's result viewed, the next shown between, the menu left at the day's end"
        );
        assert!(driver.cup.is_empty());
    }

    #[test]
    fn the_club_s_cup_day_views_its_ties_to_the_round_s_end() {
        let mut state = cup_career();
        state.scalars.career_unavailable_player_list = vec![0; UNAVAILABLE_BYTES];
        club_simulated(&mut state);
        let (mut competition, mut tournament) =
            (RunningCompetition::default(), TournamentState::default());
        let mut driver = Recorded::default();
        let (outcome, _) = with_driver(&mut state, &mut driver, |state, calls, results| {
            next_match(
                state,
                (&mut competition, &mut tournament),
                calls,
                (results, flags()),
                &mut Rng::default(),
            )
        });
        assert!(
            !matches!(outcome, Err(MatchDayError::Endless)),
            "the menu left"
        );
        outcome.expect("the day");
        let played = CareerSlot::Secondary
            .buffer(&state)
            .expect("the slot")
            .competition();
        assert_eq!(played.slot_state_c().cast_unsigned(), VIEW_RESULT);
        assert_eq!(
            (played.current_round_index(), played.menu_state()),
            (1, CUP_END),
            "the round played, the next arranged, the menu left at the cup's end"
        );
        let viewed = CupCommand::ViewResult { entry: VIEW_RESULT };
        let mut ties = [viewed, CupCommand::Next].repeat(TIES);
        ties.push(CupCommand::Exit);
        assert_eq!(
            driver.cup, ties,
            "each tie's result viewed, the menu left at its end"
        );
        assert!(driver.league.is_empty());
    }

    #[test]
    fn a_menu_s_focus_is_its_state_s_entry_but_in_its_matches_view() {
        /// A cup's menu's state of the next round's draw (`menuState` 2).
        const DRAW: i16 = 2;
        let none = |_: &mut RunningCompetition| {};
        let mut state = league_career();
        // Its cycles done after it opened on its fixtures (a tournament's stage's): NEXT ROUND.
        let done = |competition: &mut RunningCompetition| competition.set_min_substitutes(0);
        let (menu, competition) = opened_league(&mut state, (none, done));
        assert!(!menu.all_played() && menu.view_mode() > 0);
        assert_eq!(
            Autopilot.league(&menu, &competition),
            LeagueCommand::NextMatch
        );
        let mut state = cup_career();
        // Its matches' view in another state: the state's entry.
        let draw = |competition: &mut RunningCompetition| competition.set_menu_state(DRAW);
        let (menu, competition) = opened_cup(&mut state, (none, draw));
        assert!(menu.copy().cast_signed() > 0);
        assert_eq!(Autopilot.cup(&menu, &competition), CupCommand::Next);
        // A finished cup's menu of no match, its matches' state again: NEXT MATCH.
        let finished =
            |competition: &mut RunningCompetition| competition.set_competition_finished(1);
        let matches = |competition: &mut RunningCompetition| competition.set_menu_state(MATCHES);
        let (menu, competition) = opened_cup(&mut state, (finished, matches));
        assert_eq!(menu.copy(), 0);
        assert_eq!(Autopilot.cup(&menu, &competition), CupCommand::Next);
    }
}
