//! A career's matches (docs/PLAN.md M7 #8k1; upstream src/diy_competition.c
//! `updateCareerAfterResult`, the career's parts of `ProcessDIYLeagueMatchResultAndCareerUpdates`,
//! `ProcessDIYKnockoutMatchResultAndCareerUpdates`, `DIY_PlayOrSimulateLeagueFixture` and
//! `DIY_PlayCupMatchAndAdvance`; src/career_season.c `BeginContractNegotiationSequence`): a
//! fixture or a cup's match simulated in the career, the career club's result kept in its
//! records: its players' form, the contract negotiation's start (the season's totals committed
//! when due, the match's money, the offers counted down, the job offers withdrawn now and then
//! and made), its flag of the match; the career's statistics of the match (a career not
//! loaded: its calendar's), each at upstream's place between the play's parts.
//!
//! The simulation keeps its own copy of the club's squad (`Squads::career`): the club's record
//! (upstream's one `_careerTeam`) is set from it before the club's records and back after.

use openswos_rng::Rng;
use thiserror::Error;

mod menus;
mod sequence;
mod slot;

/// The match day's test fixtures, for the career's other modules' tests.
#[cfg(test)]
pub(in crate::career) mod fixtures {
    pub(in crate::career) use super::menus::tests::{opened_cup, opened_league};
    pub(in crate::career) use super::sequence::tests::{league_career, with_driver};
    pub(in crate::career) use super::slot::tests::{cup_career, flags, games};
}

pub use menus::{CupCommand, CupMenu, LeagueCommand, LeagueMenu, MenuFlow};
pub use sequence::{
    Calendar, CalendarWorld, DayCalls, MenuDriver, PlayOffs, next_match, open_slot_menu,
    play_career_match, play_match_menu_loop,
};
pub use slot::{
    AfterMatch, DayFlags, DayPlay, advance_slot, current_slot, play_after_match,
    simulate_until_club,
};

use super::auto_advance::{AdvanceError, CareerSquads, Running, follow_competition_phase};
use super::board::BoardError;
use super::calendar::CalendarError;
use super::cup_record::HeardMatch;
use super::finances::{WorldMoney, commit_balance};
use super::form::{FormError, club_after_match};
use super::from_record::Held;
use super::gate::{GateError, Match, Side as GateSide, match_money};
use super::job_offers::generate::{JobWorld, maybe_offer};
use super::job_offers::{JobOfferError, maybe_withdraw};
use super::match_form::{ClubSide, MatchFormError, Score as FormScore, form_after_match};
use super::match_stats::{Played, Side, Sides as StatSides, StatsError, stats_after_match};
use super::offers::{OfferError, OfferWorld, count_down};
use super::params::CareerParams;
use super::play_offs::PlayOffsError;
use super::slots::SlotError;
use super::squad::SquadError;
use super::state::{CareerState, CareerStateError};
use super::state_hooks::{StateHooks, StateHost, with_split};
use super::team_file::{TeamFiles, TeamReader};
use crate::competition::cup::StartError;
use crate::competition::cup::{
    CupPlayError, begin_cup_match, decide_cup_match, end_cup_round, record_cup_match,
};
use crate::competition::league::{
    Components, LeagueRules, PlayError, advance_result, begin_fixture, fixture_result,
    record_result,
};
use crate::competition::place::PlaceError;
use crate::competition::results::Sides;
use crate::competition::running::RunningCompetition;
use crate::competition::schedule::Schedule;
use crate::competition::tournament::{NextStageError, TournamentState};
use crate::played::selector::{MatchAsked, MatchPlayer, Selector};
use crate::played::{PlayedError, cup_game, cup_keeps_extra_parts, league_game, normal_time_alone};
use crate::sim::{MatchTeam, RECORD_LEN, StatusRules};

/// The career club's identity in a match (`&_careerTeam`).
const CAREER_CLUB: i32 = -1;

/// The contract negotiation's weeks (`_timeToNegotiate` 2).
const NEGOTIATION_WEEKS: u16 = 2;

/// No offer's player yet (`_lastOfferPrimaryPlayerOrdinal`).
const NO_PLAYER: u16 = 0xFFFF;

/// A result's flags (upstream's `d7`, a cup's `ResultFlags`): played, decided, the second side
/// the winner.
const PLAYED: u8 = 0x80;

/// See [`PLAYED`].
const DECIDED: u8 = 0x02;

/// See [`PLAYED`].
const SECOND_WON: u8 = 0x01;

/// A match's kind the career's statistics take: a league's, a cup's.
const LEAGUE_MATCH: u16 = 0;

/// See [`LEAGUE_MATCH`].
const CUP_MATCH: u16 = 1;

/// A team record's controls' offset (`teamControls`).
const CONTROLS_AT: usize = 4;

/// What the career's records of a match read of the world: the career's params, the teams'
/// reader, the offers' and the job offers' worlds, the world's money, the availability's rules.
pub struct ResultWorld<'w, F, L, O, C, P, M> {
    /// The career's params.
    pub params: &'w CareerParams,
    /// The teams' reader.
    pub reader: &'w TeamReader<'w, F>,
    /// The transfer offers' world.
    pub offers: &'w OfferWorld<'w, L>,
    /// The job offers' world.
    pub jobs: &'w JobWorld<'w, O, C, P>,
    /// The world's money.
    pub money: &'w mut M,
    /// The availability's rules.
    pub rules: StatusRules,
}

/// Why a career's match cannot be kept as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MatchDayError {
    /// The club's players' form.
    #[error(transparent)]
    Form(#[from] MatchFormError),
    /// The match's money.
    #[error(transparent)]
    Gate(#[from] GateError),
    /// The transfer offers.
    #[error(transparent)]
    Offer(#[from] OfferError),
    /// The job offers.
    #[error(transparent)]
    JobOffer(#[from] JobOfferError),
    /// The career's statistics.
    #[error(transparent)]
    Stats(#[from] StatsError),
    /// A league's fixture.
    #[error(transparent)]
    Play(#[from] PlayError),
    /// A cup's match.
    #[error(transparent)]
    Cup(#[from] CupPlayError),
    /// The club's state.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// The club's players' form and wages after its match.
    #[error(transparent)]
    ClubForm(#[from] FormError),
    /// A side of no selected team (upstream reads past the selection).
    #[error("a side {0} of no selected team")]
    Team(i32),
    /// The calendar.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// A tournament's next stage.
    #[error(transparent)]
    Stage(#[from] NextStageError),
    /// A played match's game cannot be set up.
    #[error("a played match's game: {0}")]
    Game(#[from] PlayedError),
    /// A competition's advance.
    #[error(transparent)]
    Advance(#[from] AdvanceError),
    /// A slot of the career's.
    #[error(transparent)]
    Slot(#[from] SlotError),
    /// A tournament's current stage past its state (upstream reads past it).
    #[error("a tournament's stage {0} past its state")]
    NoStage(i16),
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// More matches than a match day plays (upstream plays on forever).
    #[error("a match day that does not end")]
    Endless,
    /// The play-offs' rebuild.
    #[error(transparent)]
    PlayOffs(#[from] PlayOffsError),
    /// The club's squad after its match.
    #[error(transparent)]
    Squad(#[from] SquadError),
    /// A cup's teams' identities.
    #[error(transparent)]
    Identities(#[from] StartError),
}

/// The record of the selected team of `identity`.
fn selected(state: &CareerState, identity: i32) -> Result<[u8; RECORD_LEN], MatchDayError> {
    usize::try_from(identity)
        .ok()
        .and_then(|index| state.teams.selected.get(index))
        .copied()
        .ok_or(MatchDayError::Team(identity))
}

/// The contract negotiation's start after a match the career club played
/// (`BeginContractNegotiationSequence`): its flags, the season's totals committed when due and
/// due again, the match's money (`sides` home first: the club, or a selected team), the offers
/// counted down, the new job offers withdrawn now and then, a job offer made now and then.
///
/// # Errors
///
/// A [`MatchDayError`]; the state is left part changed, as upstream's halts leave it.
pub fn begin_negotiation<F, L, O, C, P, M>(
    state: &mut CareerState,
    (competition, tournament): (&RunningCompetition, &TournamentState),
    sides: [i32; 2],
    world: &mut ResultWorld<'_, F, L, O, C, P, M>,
    rng: &mut Rng,
) -> Result<(), MatchDayError>
where
    F: TeamFiles,
    L: Fn(u8, u8) -> bool,
    O: Fn(u8, u8) -> bool,
    C: Fn(&CareerState) -> Result<i16, BoardError>,
    P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
    M: WorldMoney,
{
    let scalars = &mut state.scalars;
    scalars.contract_negotiation_active = 1;
    scalars.time_to_negotiate = NEGOTIATION_WEEKS;
    scalars.last_offer_primary_player_ordinal = NO_PLAYER;
    scalars.offer_negotiation_attempt_count = 0;
    commit_balance(state, &mut *world.money);
    state.scalars.finance_totals_need_reset_flag = 1;
    let teams: Vec<Option<MatchTeam>> = sides
        .iter()
        .map(|&identity| {
            if identity == CAREER_CLUB {
                Ok(None)
            } else {
                selected(state, identity).map(|record| Some(MatchTeam::selected(&record)))
            }
        })
        .collect::<Result<_, _>>()?;
    fn side_of(team: &Option<MatchTeam>) -> GateSide<'_> {
        match team {
            Some(team) => GateSide::Team(team),
            None => GateSide::Club,
        }
    }
    let played = Match {
        competition,
        tournament,
        home: side_of(&teams[0]),
        opponent: side_of(&teams[1]),
    };
    match_money(state, world.params, &mut *world.money, &played)?;
    count_down(state, world.offers, rng)?;
    maybe_withdraw(state, world.params, rng)?;
    maybe_offer(state, (world.params, world.reader), world.jobs, rng)?;
    Ok(())
}

/// A match a match day played or simulated, as the career's records hear it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DayMatch {
    /// Its sides' identities, the home side first (the career club's `-1`, a selected team's
    /// index).
    pub sides: [i32; 2],
    /// Its goals, extra time's in.
    pub goals: [u16; 2],
    /// Its flags byte (a tie's [`crate::competition::cup::ResultFlags`], a league match's).
    pub flags: u8,
    /// Its shoot-out's penalties (a league match's none).
    pub penalties: [u8; 2],
    /// A league match (a group's or a league phase's among them), not a tie's.
    pub league: bool,
}

impl DayMatch {
    /// The match as the cups' summary hears it: its sides' team words `{country, ordinal}`,
    /// the career club's record's or a selected team's.
    ///
    /// # Errors
    ///
    /// [`MatchDayError::Team`] for a side of no selected team.
    pub fn heard(&self, state: &CareerState) -> Result<HeardMatch, MatchDayError> {
        let word = |identity: i32| -> Result<u16, MatchDayError> {
            if identity == CAREER_CLUB {
                let [country, ordinal, ..] = &*state.club;
                return Ok(u16::from_be_bytes([*country, *ordinal]));
            }
            let [country, ordinal, ..] = selected(state, identity)?;
            Ok(u16::from_be_bytes([country, ordinal]))
        };
        Ok(HeardMatch {
            teams: [word(self.sides[0])?, word(self.sides[1])?],
            goals: self.goals,
            flags: self.flags,
            penalties: self.penalties.map(u16::from),
            league: self.league,
        })
    }
}

/// The career's records of a club's match ([`after_result`] in a world's): the world a match
/// day's plays tell.
pub trait ClubRecords {
    /// A match played or simulated in `competition`, before the club's records (upstream's
    /// `CupRecord_Match` before `updateCareerAfterResult`: a world's cups' summary,
    /// [`crate::career::cup_record`]): nothing by default.
    ///
    /// # Errors
    ///
    /// The world's [`MatchDayError`].
    fn match_heard(
        &mut self,
        _state: &CareerState,
        _competition: &RunningCompetition,
        _game: &DayMatch,
    ) -> Result<(), MatchDayError> {
        Ok(())
    }

    /// The club's records after its match's result ([`after_result`]).
    ///
    /// # Errors
    ///
    /// [`after_result`]'s.
    fn after_result(
        &mut self,
        state: &mut CareerState,
        playing: (&RunningCompetition, &TournamentState),
        result: ([i32; 2], &FormScore<'_>, u8),
        running: Running,
        rng: &mut Rng,
    ) -> Result<(), MatchDayError>;
}

impl<F, L, O, C, P, M> ClubRecords for ResultWorld<'_, F, L, O, C, P, M>
where
    F: TeamFiles,
    L: Fn(u8, u8) -> bool,
    O: Fn(u8, u8) -> bool,
    C: Fn(&CareerState) -> Result<i16, BoardError>,
    P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
    M: WorldMoney,
{
    fn after_result(
        &mut self,
        state: &mut CareerState,
        playing: (&RunningCompetition, &TournamentState),
        result: ([i32; 2], &FormScore<'_>, u8),
        running: Running,
        rng: &mut Rng,
    ) -> Result<(), MatchDayError> {
        after_result(state, playing, result, self, running, rng)
    }
}

/// The career club's records after its match's result (`updateCareerAfterResult`): none while
/// an advance of the career runs, nor for a match not the club's; its players' form, the
/// contract negotiation's start ([`begin_negotiation`]), its flag of the match: set when it won
/// a decided match.
///
/// # Errors
///
/// A [`MatchDayError`]; the state is left part changed, as upstream's halts leave it.
pub fn after_result<F, L, O, C, P, M>(
    state: &mut CareerState,
    (competition, tournament): (&RunningCompetition, &TournamentState),
    (sides, score, flags): ([i32; 2], &FormScore<'_>, u8),
    world: &mut ResultWorld<'_, F, L, O, C, P, M>,
    running: Running,
    rng: &mut Rng,
) -> Result<(), MatchDayError>
where
    F: TeamFiles,
    L: Fn(u8, u8) -> bool,
    O: Fn(u8, u8) -> bool,
    C: Fn(&CareerState) -> Result<i16, BoardError>,
    P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
    M: WorldMoney,
{
    if running.career {
        return Ok(());
    }
    let side = match sides {
        [CAREER_CLUB, _] => ClubSide::First,
        [_, CAREER_CLUB] => ClubSide::Second,
        _ => return Ok(()),
    };
    form_after_match(state, (competition, true), (side, score), world.rules, rng)?;
    begin_negotiation(state, (competition, tournament), sides, world, rng)?;
    state.scalars.career_team_lost_match = 0;
    if flags & DECIDED == 0 {
        return Ok(());
    }
    // Faithful to the original: the flag is set when the club won the match, not lost it.
    let second_won = flags & SECOND_WON != 0;
    let club_won = match side {
        ClubSide::First => !second_won,
        ClubSide::Second => second_won,
    };
    if club_won {
        state.scalars.career_team_lost_match = 1;
    }
    Ok(())
}

/// A match's sides as the career's statistics read them.
fn stat_sides(state: &CareerState, sides: [i32; 2]) -> Result<StatSides, MatchDayError> {
    let side = |identity: i32| -> Result<Side, MatchDayError> {
        let record = selected(state, identity)?;
        Ok(Side {
            number: u16::from_be_bytes([record[0], record[1]]),
            controls: record[CONTROLS_AT],
        })
    };
    Ok(match sides {
        [CAREER_CLUB, other] => StatSides::Club(ClubSide::First, side(other)?),
        [other, CAREER_CLUB] => StatSides::Club(ClubSide::Second, side(other)?),
        [first, second] => StatSides::Neither([side(first)?, side(second)?]),
    })
}

/// A match of a match day: what it plays with, the club's records' world, the results, the
/// flags, the teams the career holds, the generators.
struct Day<'m, 'a, R> {
    /// What it plays with.
    play: &'m mut DayPlay<'a>,
    /// The club's records' world.
    records: &'m mut dyn ClubRecords,
    /// The results.
    results: &'m mut R,
    /// The flags.
    flags: DayFlags,
    /// The teams the career holds.
    held: &'m Held,
    /// The generators.
    rng: &'m mut Rng,
}

impl<R: CareerSquads> Day<'_, '_, R> {
    /// The round robin of `competition`'s groups' size.
    fn schedule(&self, competition: &RunningCompetition) -> Option<Schedule> {
        let size = u8::try_from(competition.total_matches_in_round()).ok();
        size.and_then(|size| (self.play.schedule)(size))
    }

    /// The career's records of `game`: heard ([`ClubRecords::match_heard`]), the club's record
    /// the simulation's, its players' wages its match changed ([`club_after_match`]), its records ([`after_result`]), the simulation's copy the club's
    /// record after.
    fn records(
        &mut self,
        state: &mut CareerState,
        playing: (&RunningCompetition, &TournamentState),
        game: &DayMatch,
    ) -> Result<(), MatchDayError> {
        self.records.match_heard(state, playing.0, game)?;
        let DayMatch {
            sides,
            goals,
            flags,
            ..
        } = *game;
        let club = sides.contains(&CAREER_CLUB);
        if club && let Some(squad) = &self.results.squads_mut().career {
            club_after_match(state, squad, self.play.wages)?;
        }
        let scorers = self.results.scorers();
        let score = FormScore {
            goals,
            scorers: [&scorers[0], &scorers[1]],
        };
        self.records.after_result(
            state,
            playing,
            (sides, &score, flags),
            self.flags.running,
            self.rng,
        )?;
        if club {
            self.results.squads_mut().career = Some(state.club_team()?);
        }
        Ok(())
    }

    /// The career's statistics of a match (a career not loaded).
    fn stats(
        &self,
        state: &mut CareerState,
        competition: &RunningCompetition,
        (sides, kind, played): ([i32; 2], u16, &Played),
    ) -> Result<(), MatchDayError> {
        if state.scalars.career_loaded_flag == 0 {
            stats_after_match(
                state,
                stat_sides(state, sides)?,
                (kind, played),
                (competition, (self.play.tour)(competition)),
                self.flags.game,
            )?;
        }
        Ok(())
    }

    /// A league's next fixture simulated or played in a career (`DIY_PlayOrSimulateLeagueFixture`
    /// of `selector`, its career's parts): begun ([`begin_fixture`]); when the engine plays it,
    /// its game ([`league_game`]) played by `player` with the squad's changes `squad_changes`,
    /// its normal time cached (a match left: none played, the league left begun); its result
    /// ([`fixture_result`]), the career's records of it, its progress ([`advance_result`]; the
    /// view's phase the competition's as a phase ends), the club's match noted, the career's
    /// statistics (a career not loaded), its record in the table ([`record_result`]). Answers
    /// whether it was played.
    fn play_fixture(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
        (selector, squad_changes, player): (Selector, bool, &mut dyn MatchPlayer),
    ) -> Result<bool, MatchDayError> {
        let schedule = self.schedule(competition);
        let rules = LeagueRules {
            schedule: schedule.as_ref(),
            splits: self.play.splits,
            phases: self.play.phases,
        };
        let begun = with_split(state, |split, state| {
            begin_fixture(
                competition,
                tournament,
                (
                    &rules,
                    &mut Components {
                        split,
                        phase: &mut StateHost::new(&mut *self.play.host, state),
                    },
                ),
                self.held,
            )
        })?;
        if let Some(line_up) = selector.played_line_up(competition, false, squad_changes) {
            let asked = MatchAsked {
                game: league_game(competition)?,
                sides: begun.sides,
                line_up,
            };
            let Some(played) = player.play(&asked, self.results.squads_mut()) else {
                return Ok(false);
            };
            self.results.cache_played(normal_time_alone(played));
        }
        let played = fixture_result(competition, &begun, &mut *self.results, self.rng)?;
        let sides = [played.sides.home, played.sides.away];
        let goals = [played.score.home, played.score.away];
        let [home, away] = goals.map(|goals| goals.to_le_bytes()[0]);
        let flags = if goals[0] == goals[1] {
            PLAYED
        } else {
            PLAYED | DECIDED | if away > home { SECOND_WON } else { 0 }
        };
        let game = DayMatch {
            sides,
            goals,
            flags,
            penalties: [0, 0],
            league: true,
        };
        self.records(state, (competition, tournament), &game)?;
        let progress = competition.league_match_progress();
        advance_result(
            competition,
            tournament,
            (&rules, &mut state.world.split),
            &played,
        )?;
        // Upstream mirrors the competition's month into the view's as a phase ends.
        if competition.league_match_progress() != progress {
            follow_competition_phase(state, competition, self.results);
        }
        if sides.contains(&CAREER_CLUB) {
            state.scalars.career_match_simulated_flag = 1;
        }
        let played_stats = Played {
            goals: [home, away],
            penalties: [0, 0],
            aggregate: 0,
            flags: u16::from(flags),
        };
        self.stats(state, competition, (sides, LEAGUE_MATCH, &played_stats))?;
        let (held, rng) = (self.held, &mut *self.rng);
        with_split(state, |split, state| {
            let mut components = Components {
                split,
                phase: &mut StateHost::new(&mut *self.play.host, state),
            };
            record_result(
                competition,
                tournament,
                (&rules, &mut components),
                &played,
                held,
                rng,
            )
        })?;
        Ok(true)
    }

    /// A cup's next match simulated or played in a career (`DIY_PlayCupMatchAndAdvance` of
    /// `selector`, its career's parts): begun ([`begin_cup_match`]); when the engine plays it,
    /// its game ([`cup_game`]) played by `player` with the squad's changes `squad_changes`, its
    /// result cached (a first leg's normal time alone; a match left: none played, the cup left
    /// begun); its tie decided ([`decide_cup_match`]), the career's records of it, its result
    /// kept ([`record_cup_match`]; the view's phase the competition's as a round ends short of
    /// the last month), the club's match noted, the career's statistics (a career not loaded),
    /// the round's end ([`end_cup_round`]). Answers whether it was played.
    fn play_cup_fixture(
        &mut self,
        state: &mut CareerState,
        (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
        (selector, squad_changes, player): (Selector, bool, &mut dyn MatchPlayer),
    ) -> Result<bool, MatchDayError> {
        let fixture = begin_cup_match(competition, tournament)?;
        if let Some(line_up) = selector.played_line_up(competition, true, squad_changes) {
            let asked = MatchAsked {
                game: cup_game(competition)?,
                sides: Sides {
                    home: fixture.home,
                    away: fixture.away,
                },
                line_up,
            };
            let whole = cup_keeps_extra_parts(competition)?;
            let Some(played) = player.play(&asked, self.results.squads_mut()) else {
                return Ok(false);
            };
            self.results.cache_played(if whole {
                played
            } else {
                normal_time_alone(played)
            });
        }
        let copy_id = tournament.comp_id();
        let played = decide_cup_match(
            competition,
            tournament,
            (
                &mut *self.results,
                &mut StateHooks::new(&mut *self.play.hooks, state, copy_id),
            ),
            self.rng,
        )?;
        let sides = [played.fixture.home, played.fixture.away];
        let decision = played.decision;
        let [home, away] = decision.goals.to_be_bytes();
        let game = DayMatch {
            sides,
            goals: [u16::from(home), u16::from(away)],
            flags: decision.flags.0,
            penalties: decision.penalties.to_be_bytes(),
            league: false,
        };
        self.records(state, (competition, tournament), &game)?;
        let copy_id = tournament.comp_id();
        record_cup_match(
            competition,
            tournament,
            &played,
            &mut StateHooks::new(&mut *self.play.hooks, state, copy_id),
        )?;
        // Upstream mirrors the competition's month into the view's as a round ends short of
        // the cup's last month.
        if competition.round_complete() != 0
            && u32::from(competition.cur_month_idx()) + 1 != u32::from(competition.total_matches())
        {
            follow_competition_phase(state, competition, self.results);
        }
        if sides.contains(&CAREER_CLUB) {
            state.scalars.career_match_simulated_flag = 1;
        }
        let played_stats = Played {
            goals: [home, away],
            penalties: decision.penalties.to_be_bytes(),
            aggregate: decision.aggregate,
            flags: u16::from(decision.flags.0),
        };
        self.stats(state, competition, (sides, CUP_MATCH, &played_stats))?;
        let held = self.held;
        let copy_id = tournament.comp_id();
        end_cup_round(
            competition,
            tournament,
            (
                |bytes| held.loaded(bytes),
                &mut StateHooks::new(&mut *self.play.hooks, state, copy_id),
            ),
            self.rng,
        )?;
        Ok(true)
    }
}
