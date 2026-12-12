//! The autopilot (docs/PLAN.md M7 #10b2; upstream src/career_autopilot.c's policy, the golden
//! test's): a career that plays itself over the core's API. The club's matches simulated, as
//! every other fixture ([`club_simulated`]: its controls the computer's); the hubs' next
//! action ([`hub_action`]); the slots' menus' entries their focus's ([`Autopilot`]: upstream
//! fires on each menu's selection). The season's result screens are skipped (the caller's
//! [`Show`](super::auto_advance::Show) none). The calls each action makes, and their world,
//! are the caller's (#10c).
//!
//! A national coach's squad short of its 20 is called up by value ([`national_call_ups`]).
//! Upstream's other test switches (a national team's job taken, the screenshots, a save in the
//! middle of a season) are not the autopilot's: the caller's.

use super::match_day::{CupCommand, CupMenu, LeagueCommand, LeagueMenu, MenuDriver};
use openswos_career_params_json_resource::UnsignedKnob;
use openswos_tac_resource::TeamTactics;

use super::call_up::{CallUpError, Picked, add_picked, may_call_up};
use super::job_offers::{JobOfferError, Queue, accept, fill_names, listed, remove_withdrawn, show};
use super::params::CareerParams;
use super::state::CareerState;
use super::team_file::{TeamFiles, TeamReader, peek_file, peek_in, team_pointer};
use crate::competition::results::Played;
use crate::competition::running::RunningCompetition;
use crate::played::selector::{MatchAsked, MatchPlayer};
use crate::sim::Squads;
use crate::sim::{MatchTeam, PLAYERS};
use crate::world::{TableContent, World};
use openswos_rng::{Generator, Rng};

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

/// A national squad's places (`_careerNumPlayers < 20`).
const SQUAD: u16 = 20;

/// The team files the call-ups look through (`f < 100`: upstream's autopilot's; 100 is
/// CUSTOMS.EDT, never a career's).
const CALL_UP_FILES: u8 = 100;

/// A file's teams the call-ups look through at most (`o < 256`).
const FILE_TEAMS: u16 = 256;

/// The players the call-ups take in turn at most (`kMax`, 400).
const CANDIDATES: usize = 400;

/// A player's name's first byte when his place is empty (`0xFF`).
const NO_PLAYER: u8 = 0xFF;

/// The offers' rows a page of the JOB OFFERS screen shows (`JOB_OFFER_ROWS`, the original's
/// five).
const OFFER_ROWS: usize = 5;

/// The value both generators are pinned from before a career the autopilot plays
/// (`pin_random`'s `0x1234`, the port's `DETERMINISTIC_MODE`'s).
const PINNED_SEED: u16 = 0x1234;

/// The second generator's bits of [`PINNED_SEED`]: its counter's, then its key's index's a byte
/// on.
const SECOND_SHIFT: u32 = 4;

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
    /// JOB OFFERS at the season's end's hub of a sacked manager who has accepted none (CONTINUE
    /// CAREER disabled until he does): the first offer taken ([`take_offer`]), the hub again.
    TakeJob,
    /// The career over: sacked, no offer accepted and none left (CONTINUE CAREER disabled, JOB
    /// OFFERS too).
    Over,
}

/// Both generators as the autopilot pins them before a career it plays (`pin_random`): a new
/// career's menu then starts the first one's counter again
/// ([`seed_by_clock`](super::career_start::seed_by_clock)), a loaded one keeps its own second.
#[must_use]
pub fn pinned_generators() -> Rng {
    let [index, seed] = PINNED_SEED.to_be_bytes();
    let [second_index, second_seed] = (PINNED_SEED >> SECOND_SHIFT).to_be_bytes();
    let mut rng = Rng::default();
    rng.primary = Generator::new(seed, index);
    rng.secondary = Generator::new(second_seed, second_index);
    rng
}

/// The autopilot's next action at the hub `state` is at (upstream's `CareerAutopilot_Tick`):
/// once the manager's year is closed (`_retired`, the season's end's hub), CONTINUE CAREER
/// unless it is disabled (a sacked manager of no offer accepted, short of the career's last
/// season: src/menus.c `CareerOverFinish`, its entry at `$150`): then JOB OFFERS, the career
/// over without any; else NEXT MATCH, FINISH SEASON once the season is over (NEXT MATCH
/// disabled).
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
    let jobless = scalars.team_no_offer_accepted == NO_OFFER && scalars.youre_sacked != 0;
    if scalars.current_season_showing == last || !jobless {
        HubAction::ContinueCareer
    } else if scalars.num_new_job_offers != 0 || scalars.num_job_offers != 0 {
        HubAction::TakeJob
    } else {
        HubAction::Over
    }
}

/// The club's matches simulated as every other fixture (upstream's autopilot, each pass): its
/// record's controls the computer's.
pub fn club_simulated(state: &mut CareerState) {
    state.club[CONTROLS_AT] = COMPUTER;
}

/// A job offer the autopilot takes up: its queue, its place in it, its club, its funds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfferRow {
    /// Its queue.
    pub queue: Queue,
    /// Its place in it.
    pub ordinal: usize,
    /// Its club's number.
    pub team: u16,
    /// Its funds.
    pub funds: u32,
}

/// The job offer the autopilot opens on the JOB OFFERS screen (upstream's autopilot at
/// `JobOffersInit`: `select_first` of `JobOffersCommon`, then on the season's end's screen of
/// `OldJobOffersCommon`): of the screen's first page (`jobOfferPageRange`: five rows, the new
/// offers', then the shown ones'), the first row a player could fire, a new offer's, else on the
/// season's end's screen (`season_end`, `_jobOffersFromRetired`) a shown one's; a withdrawn
/// offer's row (of no funds) is disabled. None when it can fire none (the screen's EXIT fired).
///
/// # Errors
///
/// [`JobOfferError::Count`] when a queue counts past its records.
pub fn offer_row(state: &CareerState, season_end: bool) -> Result<Option<OfferRow>, JobOfferError> {
    let new = listed(state, Queue::New)?;
    let shown = listed(state, Queue::Shown)?;
    let new_rows = new.len().min(OFFER_ROWS);
    let shown_rows = shown.len().min(OFFER_ROWS - new_rows);
    let pages = [
        (Queue::New, &new[..new_rows]),
        (Queue::Shown, &shown[..shown_rows]),
    ];
    let fired = if season_end { &pages[..] } else { &pages[..1] };
    Ok(fired.iter().find_map(|&(queue, rows)| {
        rows.iter()
            .enumerate()
            .find(|(_, (_, funds))| *funds != 0)
            .map(|(ordinal, &(team, funds))| OfferRow {
                queue,
                ordinal,
                team,
                funds,
            })
    }))
}

/// The job offers considered at the season's hub (upstream's autopilot at `national_offer`, JOB
/// OFFERS, then at `JobOffersInit`): the new offers' names filled ([`fill_names`]), each one it
/// opens ([`offer_row`]) shown, its club's team read ([`show`]), the withdrawn ones removed
/// ([`remove_withdrawn`]): none accepted, which the season's end's hub alone lets. The offers it
/// opened, in turn.
///
/// # Errors
///
/// A [`JobOfferError`]; the state is left part changed.
pub fn consider_offers<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    params: &CareerParams,
) -> Result<Vec<OfferRow>, JobOfferError> {
    fill_names(state, reader)?;
    let mut opened = Vec::new();
    while let Some(row) = offer_row(state, false)? {
        team_pointer(state, reader, row.team)?;
        show(state, params, (row.team, row.funds))?;
        opened.push(row);
    }
    remove_withdrawn(state)?;
    Ok(opened)
}

/// The first job offered taken at the season's end's hub (upstream's autopilot at `at_hub`, JOB
/// OFFERS, then at `JobOffersInit` and `GotJobOfferInit`): the new offers' names filled
/// ([`fill_names`]), the offer it opens ([`offer_row`]), its club's team read, accepted
/// ([`accept`]): which. None when the screen's first page has no row it can fire: its EXIT, the
/// withdrawn offers removed ([`remove_withdrawn`]).
///
/// # Errors
///
/// A [`JobOfferError`]; the state is left part changed.
pub fn take_offer<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
) -> Result<Option<OfferRow>, JobOfferError> {
    fill_names(state, reader)?;
    let Some(row) = offer_row(state, true)? else {
        remove_withdrawn(state)?;
        return Ok(None);
    };
    team_pointer(state, reader, row.team)?;
    accept(state, (row.queue, row.ordinal))?;
    Ok(Some(row))
}

/// A player the call-ups may take: his team, his place in it, his price.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Candidate {
    /// His team.
    team: u16,
    /// His place in it.
    slot: usize,
    /// His price, by its step.
    price: u8,
}

/// A national coach's squad short of its 20 called up as a coach would (upstream's autopilot's
/// `national_callups`: the job's first season, a retirement): the players of the coach's
/// nationality of the clubs (by their teams as the career has them, each file's in turn to its
/// first number of none), its home league's file first, then every other's below 100 but the
/// world's regions' (the national teams', the custom teams'), at most 400 of each pass, by value
/// (dearest first, then team and place); each one the call-up allows ([`may_call_up`]) added
/// ([`add_picked`], the session's `tactics`) until the squad is full. How many it added. (The
/// hub drawn again after, `ContestMenuOnReturn`, is the view's.)
///
/// # Errors
///
/// A [`CallUpError`]; the state is left part changed, as upstream's halts leave it.
pub fn national_call_ups<F: TeamFiles>(
    state: &mut CareerState,
    (reader, world): (&TeamReader<'_, F>, &World),
    tactics: &[TeamTactics],
) -> Result<u16, CallUpError> {
    if state.scalars.is_national_selector == 0 || state.scalars.career_num_players >= SQUAD {
        return Ok(0);
    }
    let home = state.scalars.national_team_file_id;
    let mut added = 0;
    for home_pass in [true, false] {
        if state.scalars.career_num_players >= SQUAD {
            break;
        }
        let candidates = candidates(state, (reader, world), |file| (file == home) == home_pass)?;
        for candidate in candidates {
            if state.scalars.career_num_players >= SQUAD {
                break;
            }
            let picked = (candidate.team, candidate.slot);
            if !may_call_up(state, reader, picked)? {
                continue;
            }
            if add_picked(state, (reader, tactics), picked)? == Picked::InSquad {
                added += 1;
            }
        }
    }
    Ok(added)
}

/// The call-ups' players of a pass (the files `taken` takes, but the world's regions'), at most
/// [`CANDIDATES`], dearest first, then by team and place.
fn candidates<F: TeamFiles>(
    state: &CareerState,
    (reader, world): (&TeamReader<'_, F>, &World),
    taken: impl Fn(u8) -> bool,
) -> Result<Vec<Candidate>, CallUpError> {
    let nationality = state.scalars.national_team_nationality;
    let mut found = Vec::new();
    for file in (0..CALL_UP_FILES).filter(|&file| taken(file) && !regional(world, file)) {
        if found.len() >= CANDIDATES {
            break;
        }
        let Some(records) = peek_file(state, reader, file)? else {
            continue;
        };
        for ordinal in 0..FILE_TEAMS {
            if found.len() >= CANDIDATES {
                break;
            }
            let team = u16::from(file) << u8::BITS | ordinal;
            let Some(record) = peek_in(state, reader, &records, team)? else {
                break;
            };
            let players = MatchTeam::selected(&record);
            for slot in 0..PLAYERS {
                if found.len() >= CANDIDATES {
                    break;
                }
                if players.name_byte(slot, 0) != NO_PLAYER
                    && players.nationality(slot).cast_unsigned() == nationality
                {
                    found.push(Candidate {
                        team,
                        slot,
                        price: players.price(slot).cast_unsigned(),
                    });
                }
            }
        }
    }
    found.sort_by(|a, b| {
        b.price
            .cmp(&a.price)
            .then(a.team.cmp(&b.team))
            .then(a.slot.cmp(&b.slot))
    });
    Ok(found)
}

/// Whether team file `file` is a region's of `world` (its table a qualifying group's: the
/// national teams', the custom teams'), which the call-ups pass over.
fn regional(world: &World, file: u8) -> bool {
    world
        .country_tables()
        .iter()
        .any(|table| table.number.0 == file && matches!(table.content, TableContent::Region(_)))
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
    use openswos_career_save_resource::SeasonInformation;

    use super::*;
    use crate::career::job_offers::tests::{offer, with_offers};
    use crate::career::match_day::fixtures::{
        cup_career, flags, games, league_career, opened_cup, opened_league, with_driver,
    };
    use crate::career::match_day::{MatchDayError, next_match};
    use crate::career::match_stats::Game;
    use crate::career::roster::tests::{career, numbering};
    use crate::career::slots::CareerSlot;
    use crate::competition::team_pool::TeamPools;
    use crate::competition::tournament::TournamentState;
    use crate::sim::RECORD_LEN;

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
    fn the_autopilot_opens_the_first_offer_it_can_fire_a_new_one_first() {
        const FIRST: u16 = 0x0A05;
        const SECOND: u16 = 0x0A06;
        const THIRD: u16 = 0x0A07;
        let withdrawn = |team| offer(team, b"W\0", 0);
        let row = |queue, ordinal, team, funds| {
            Some(OfferRow {
                queue,
                ordinal,
                team,
                funds,
            })
        };
        let state = with_offers(
            &[withdrawn(FIRST), offer(SECOND, b"B\0", 9)],
            &[offer(THIRD, b"C\0", 5)],
        );
        assert_eq!(offer_row(&state, false), Ok(row(Queue::New, 1, SECOND, 9)));
        assert_eq!(offer_row(&state, true), Ok(row(Queue::New, 1, SECOND, 9)));
        let shown_only = with_offers(
            &[withdrawn(FIRST)],
            &[withdrawn(SECOND), offer(THIRD, b"C\0", 5)],
        );
        assert_eq!(
            offer_row(&shown_only, false),
            Ok(None),
            "in the season, new ones only"
        );
        assert_eq!(
            offer_row(&shown_only, true),
            Ok(row(Queue::Shown, 1, THIRD, 5))
        );
        let paged = with_offers(&[withdrawn(FIRST); 5], &[offer(THIRD, b"C\0", 5)]);
        assert_eq!(
            offer_row(&paged, true),
            Ok(None),
            "the shown one on the next page"
        );
    }

    /// A world without files, amending none.
    struct NoFiles;

    impl TeamFiles for NoFiles {
        fn records(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    #[test]
    fn offers_considered_are_shown_and_the_withdrawn_ones_removed() {
        /// The shared career's selected team, read without a file.
        const CLUB: u16 = 0x0A02;
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &NoFiles,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        };
        let mut state = with_offers(&[offer(0x0A05, b"W\0", 0), offer(CLUB, b"B\0", 9)], &[]);
        state.scalars.team_no_offer_accepted = NO_OFFER;
        let opened =
            consider_offers(&mut state, &reader, &CareerParams::default()).expect("considered");
        assert_eq!(
            opened.iter().map(|row| row.team).collect::<Vec<_>>(),
            [CLUB]
        );
        let scalars = &state.scalars;
        assert_eq!(
            (scalars.num_new_job_offers, scalars.num_job_offers),
            (0, 1),
            "shown, the withdrawn one removed"
        );
        assert_eq!(scalars.team_no_offer_accepted, NO_OFFER, "none accepted");
    }

    #[test]
    fn a_sacked_manager_takes_the_first_offer_or_leaves_the_withdrawn_ones() {
        /// The shared career's selected team, read without a file.
        const CLUB: u16 = 0x0A02;
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &NoFiles,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        };
        let mut state = with_offers(&[offer(0x0A05, b"W\0", 0), offer(CLUB, b"B\0", 9)], &[]);
        state.seasons = vec![SeasonInformation::default()];
        state.scalars.youre_sacked = 1;
        state.scalars.team_no_offer_accepted = NO_OFFER;
        let taken = take_offer(&mut state, &reader).expect("taken");
        assert_eq!(taken.map(|row| (row.team, row.funds)), Some((CLUB, 9)));
        assert_eq!(state.scalars.team_no_offer_accepted, CLUB);
        let mut withdrawn = with_offers(&[offer(0x0A05, b"W\0", 0)], &[]);
        withdrawn.scalars.team_no_offer_accepted = NO_OFFER;
        assert_eq!(take_offer(&mut withdrawn, &reader), Ok(None));
        assert_eq!(withdrawn.scalars.num_new_job_offers, 0, "removed");
        assert_eq!(withdrawn.scalars.team_no_offer_accepted, NO_OFFER);
    }

    #[test]
    fn the_generators_are_pinned_as_upstream_s_autopilot_pins_them() {
        let rng = pinned_generators();
        assert_eq!(rng.primary, Generator::new(0x34, 0x12));
        assert_eq!(rng.secondary, Generator::new(0x23, 0x01));
        assert_eq!((rng.fixed, rng.saved().len()), (None, 0));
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
                HubAction::TakeJob,
                "an offer left"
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

    /// A world of the test's files, amending none.
    struct Files(Vec<(u8, Vec<[u8; crate::sim::RECORD_LEN]>)>);

    impl TeamFiles for Files {
        fn records(&self, number: u8) -> Option<Vec<[u8; crate::sim::RECORD_LEN]>> {
            self.0
                .iter()
                .find(|(file, _)| *file == number)
                .map(|(_, records)| records.clone())
        }

        fn amend(
            &self,
            _: u8,
            _: &mut [[u8; crate::sim::RECORD_LEN]],
            _: crate::career::match_stats::Game,
            _: &mut crate::competition::team_pool::TeamPools,
        ) {
        }
    }

    /// A club `team` of the call-ups' tests: its players of no nationality but `called`'s
    /// (each's place and price), strikers all.
    fn club(team: u16, called: &[(usize, i8)]) -> [u8; crate::sim::RECORD_LEN] {
        let mut record = [0; crate::sim::RECORD_LEN];
        record[..2].copy_from_slice(&team.to_be_bytes());
        record[5..10].copy_from_slice(b"CLUB\0");
        let mut players = MatchTeam::selected(&record);
        for slot in 0..PLAYERS {
            players.set_name_byte(slot, 0, b'A');
            players.set_position_and_face(slot, 7 << 5);
        }
        for &(slot, price) in called {
            players.set_nationality(slot, 7);
            players.set_price(slot, price);
        }
        players.image().try_into().expect("a record")
    }

    #[test]
    fn a_national_squad_is_called_up_dearest_first_its_home_file_first() {
        use crate::career::national_data::tests::world_1996_97;
        use crate::career::roster::tests::numbering;
        use openswos_common::{FixedName, Tactics};
        use openswos_tac_resource::{OUTFIELD_PLAYERS, PlayerSpots, Spot};

        let world = world_1996_97();
        // Home file 0x0B: two clubs; another file 0x14, its player dearer than the home's;
        // Europe's region (0x50), its dearest none's.
        let files = Files(vec![
            (
                0x0B,
                vec![club(0x0B00, &[(2, 30), (6, 10)]), club(0x0B01, &[(0, 20)])],
            ),
            (0x14, vec![club(0x1400, &[(1, 45)])]),
            (0x50, vec![club(0x5000, &[(4, 49)])]),
        ]);
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &files,
            numbering: &numbering,
            game: crate::career::match_stats::Game::Career,
            auto_advance: false,
        };
        let tactics = [TeamTactics {
            name: FixedName::from_bytes([0; 9]),
            players: std::array::from_fn(|_| PlayerSpots([[Spot::from(0); 5]; 7])),
            pairs: [None; OUTFIELD_PLAYERS],
            ball_out_of_play: Tactics::FourFourTwo,
        }];
        let mut state = career();
        let scalars = &mut state.scalars;
        scalars.is_national_selector = 1;
        scalars.national_team_nationality = 7;
        scalars.national_team_file_id = 0x0B;
        scalars.career_num_players = 16;
        scalars.career_unavailable_player_lookup_table = vec![0xFF; 80];
        scalars.career_unavailable_player_list = vec![0xFF; 16];
        scalars.career_unavailable_player_names = vec![0; 340];
        // Four outfield places empty (records 3, 5, 6, 7; 8 a goalkeeper's, kept).
        let mut team = state.club_team().expect("the club");
        for record in [3, 5, 6, 7] {
            team.set_name_byte(record, 0, NO_PLAYER);
        }
        state.set_club(&team).expect("set");
        let mut club_only = state.clone();
        club_only.scalars.is_national_selector = 0;
        let before = club_only.clone();
        let none = national_call_ups(&mut club_only, (&reader, &world), &tactics);
        assert_eq!(none.expect("none"), 0, "a club's manager calls none up");
        assert_eq!(club_only, before);
        let added = national_call_ups(&mut state, (&reader, &world), &tactics).expect("called");
        assert_eq!(added, 4);
        let lookup = &state.scalars.career_unavailable_player_lookup_table;
        let called: Vec<(u16, u16)> = [3, 5, 6, 7]
            .map(|record: usize| {
                let entry = &lookup[record * 4..record * 4 + 4];
                (
                    u16::from_le_bytes([entry[0], entry[1]]),
                    u16::from_le_bytes([entry[2], entry[3]]),
                )
            })
            .to_vec();
        // The home file's by value, then the others': the region's never.
        assert_eq!(called, [(0x0B00, 2), (0x0B01, 0), (0x0B00, 6), (0x1400, 1)]);
        assert_eq!(state.scalars.career_num_players, 20);
    }
}
