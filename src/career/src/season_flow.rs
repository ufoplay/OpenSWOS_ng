//! The season's flow after a match and at its end (docs/PLAN.md M7 #10b; upstream src/menus.c
//! `SeasonFinished`, src/career_status.c `Career_HandleRetirement`, `Career_PostMatchUpdate`):
//! the season over, a national manager reviewed and now and then not renewed; the manager's
//! year closed (the board's and the reputation's bonuses, the board's confidence, a job offer
//! now and then, the confidence's history); a sacked manager's season recorded, the offers
//! withdrawn and made, his competitions played to their ends by the computer.
//!
//! Upstream's menus (`ActivateMenu`, `SetExitMenuFlag`) are the front end's; a world's play-off
//! titles' lines (`WorldPlayoff_RecordLines`) its component's ([`FlowComponents`]).

use thiserror::Error;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_rng::Rng;
use openswos_team_resource::TeamControls;
use openswos_team_resource::layout::team_at;

use super::auto_advance::Show;
use super::board::{BoardError, push_confidence_history, update_confidence_score};
use super::chairman::{ChairmanMessage, maybe_not_renewed};
use super::from_record::CareerLoads;
use super::job_offers::generate::{JobWorld, maybe_offer};
use super::job_offers::{JobOfferError, remove_withdrawn};
use super::match_day::{DayPlay, MatchDayError, advance_slot};
use super::match_stats::Game;
use super::new_season::held_prices;
use super::new_season::loaded::Loaded;
use super::params::CareerParams;
use super::season_record::{RecordComponents, SeasonRecordError, fill_current_season};
use super::season_review::{ReviewError, season_review};
use super::slots::CareerSlot;
use super::state::{CareerState, CareerStateError};
use super::team_file::{TeamFiles, TeamReader};
use super::trophies::{Played, TrophyError, update_modifiers, update_reputation};
use crate::state::NONE;
use crate::state_hooks::with_split;
use openswos_competition::place::{PlaceError, Zones};
use openswos_competition::running::RunningCompetition;
use openswos_competition::tournament::TournamentState;

/// The job offers' waves of the params' (`job_offer_waves`): the original's one or two a match
/// (any but this).
const WAVES: u16 = 1;

/// The seasons' weeks deducted from which the waves' offers come: six, twelve, nineteen or
/// twenty (sacked: the last at once).
const SIX_FROM: u16 = 20;

/// See [`SIX_FROM`].
const TWELVE_FROM: u16 = 25;

/// See [`SIX_FROM`].
const MOST_FROM: u16 = 30;

/// See [`SIX_FROM`].
const SIX: u16 = 6;

/// See [`SIX_FROM`].
const TWELVE: u16 = 12;

/// See [`SIX_FROM`].
const MOST: u16 = 19;

/// The offers made a match at the fewest in the original's way (one or two).
const FEWEST: u16 = 1;

/// The tries to make the offers wanted (`for (i = 99; i >= 0; i--)`).
const OFFER_TRIES: usize = 100;

/// Why the season's flow cannot go on as upstream's.
#[derive(Debug, Error)]
pub enum FlowError {
    /// The board's confidence.
    #[error(transparent)]
    Board(#[from] BoardError),
    /// The trophies' bonuses.
    #[error(transparent)]
    Trophy(#[from] TrophyError),
    /// A job offer.
    #[error(transparent)]
    JobOffer(#[from] JobOfferError),
    /// The season's review.
    #[error(transparent)]
    Review(#[from] ReviewError),
    /// The season's record.
    #[error(transparent)]
    Record(#[from] SeasonRecordError),
    /// A competition played to its end.
    #[error(transparent)]
    MatchDay(#[from] MatchDayError),
}

/// A world's components of the season's flow (src/world_playoff.c): none in a world without them
/// ([`NoFlowComponents`]).
pub trait FlowComponents {
    /// The world's play-off titles into the season's record (`WorldPlayoff_RecordLines`).
    ///
    /// # Errors
    ///
    /// [`CareerStateError`] of the season shown past the seasons' rows.
    fn record_lines(&mut self, state: &mut CareerState) -> Result<(), CareerStateError>;
}

/// A world without components of the season's flow (World 1996-97).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoFlowComponents;

impl FlowComponents for NoFlowComponents {
    fn record_lines(&mut self, _: &mut CareerState) -> Result<(), CareerStateError> {
        Ok(())
    }
}

/// What the season's flow reads of the world: the career's params, the team files, the job
/// offers' world, the career's competitions' classes in play and the slots in play, the season
/// record's components and its `several` text.
pub struct FlowWorld<'a, F, O, C, P, R> {
    /// The career's params.
    pub params: &'a CareerParams,
    /// The team files.
    pub reader: &'a TeamReader<'a, F>,
    /// The job offers' world.
    pub jobs: &'a JobWorld<'a, O, C, P>,
    /// The career's competitions' classes in play.
    pub played: &'a Played,
    /// The career's competitions in play (the cups' and the league cup's slots, the European
    /// cups').
    pub loaded: &'a Loaded,
    /// The season record's components.
    pub records: &'a R,
    /// The season record's text for several best scorers.
    pub several: &'a [u8],
}

/// How the season ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finished {
    /// The manager's year closed.
    Season,
    /// A national manager not renewed after his review: the chairman's message, his season
    /// played to its end.
    Sacked(ChairmanMessage),
}

/// The season over (`SeasonFinished`, a career's): a national manager's review
/// ([`season_review`]) and the board's renewal ([`maybe_not_renewed`]): not renewed, his season
/// played on ([`post_match_update`]); else a world's play-off titles' lines
/// ([`FlowComponents::record_lines`]) and the manager's year closed ([`handle_retirement`]).
///
/// # Errors
///
/// [`FlowError`]'s; the state is left part changed, as upstream's halts leave it.
#[allow(clippy::too_many_arguments)]
pub fn season_finished<F, O, C, P, R, L>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    world: &FlowWorld<'_, F, O, C, P, R>,
    (play, results, components): (&mut DayPlay<'_>, &mut L, &mut dyn FlowComponents),
    (game, show): (Game, Show<'_>),
    rng: &mut Rng,
) -> Result<Finished, FlowError>
where
    F: TeamFiles,
    O: Fn(u8, u8) -> bool,
    C: Fn(&CareerState) -> Result<i16, BoardError>,
    P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
    R: RecordComponents,
    L: CareerLoads,
{
    if state.scalars.is_national_selector != 0 {
        let held = state.clone();
        let prices = move |number: u16| held_prices(&held, number);
        with_split(state, |split, state| {
            let zones = Zones {
                splits: play.splits,
                state: split,
                phases: play.phases,
            };
            season_review(state, world.played, zones, &prices)
        })?;
        if let Some(message) = maybe_not_renewed(state, world.jobs.test_national, rng) {
            post_match_update(state, playing, world, (play, results), (game, show), rng)?;
            return Ok(Finished::Sacked(message));
        }
    }
    components
        .record_lines(state)
        .map_err(SeasonRecordError::from)?;
    handle_retirement(state, world, play, rng)?;
    Ok(Finished::Season)
}

/// The manager's year closed (`Career_HandleRetirement`): retired, the board's confidence
/// modifiers and the reputation's bonuses ([`update_modifiers`], [`update_reputation`]), the
/// confidence's score ([`update_confidence_score`]), a job offer now and then ([`maybe_offer`]),
/// the confidence's history moved on ([`push_confidence_history`]); the teams' prices the held
/// ones'.
///
/// # Errors
///
/// [`FlowError`]'s; the state is left part changed.
pub fn handle_retirement<F, O, C, P, R>(
    state: &mut CareerState,
    world: &FlowWorld<'_, F, O, C, P, R>,
    play: &mut DayPlay<'_>,
    rng: &mut Rng,
) -> Result<(), FlowError>
where
    F: TeamFiles,
    O: Fn(u8, u8) -> bool,
    C: Fn(&CareerState) -> Result<i16, BoardError>,
    P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
{
    state.scalars.retired = 1;
    let held = state.clone();
    let prices = move |number: u16| held_prices(&held, number);
    with_split(state, |split, state| {
        let zones = Zones {
            splits: play.splits,
            state: split,
            phases: play.phases,
        };
        update_modifiers(state, world.played, zones, &prices)
    })?;
    update_reputation(state, world.played)?;
    let _score = update_confidence_score(state);
    maybe_offer(state, (world.params, world.reader), world.jobs, rng)?;
    with_split(state, |split, state| {
        let zones = Zones {
            splits: play.splits,
            state: split,
            phases: play.phases,
        };
        push_confidence_history(state, zones, &prices)
    })?;
    Ok(())
}

/// The job offers a match aims at (`Career_PostMatchUpdate`'s): one or two by the second
/// generator; in the params' waves, nineteen or twenty when sacked or from the season's
/// thirtieth week deducted, twelve from its twenty-fifth, six from its twentieth, none before.
pub(crate) fn offers_wanted(state: &CareerState, params: &CareerParams, rng: &mut Rng) -> u16 {
    let drawn = |rng: &mut Rng| (rng.rand2() & 1) + FEWEST;
    if params.unsigned(UnsignedKnob::JobOfferWaves) != WAVES {
        return drawn(rng);
    }
    let weeks = state.season.weeks_deducted;
    // Faithful to the original: its job offer mode (`_careerJobOfferMode`) is never set.
    if state.scalars.youre_sacked != 0 || weeks >= MOST_FROM {
        drawn(rng) + MOST - FEWEST
    } else if weeks >= TWELVE_FROM {
        TWELVE
    } else if weeks >= SIX_FROM {
        SIX
    } else {
        0
    }
}

/// A sacked manager's season after his match (`Career_PostMatchUpdate`): the season's record
/// ([`fill_current_season`]), the withdrawn offers removed ([`remove_withdrawn`]), offers made
/// to those wanted ([`offers_wanted`], a hundred tries); a national manager's year closed; a
/// club's competitions in play played to their ends by the computer (no club, its controls the
/// computer's: [`advance_slot`] of the league's slot, then the cups', the league cup's and the
/// European cups' when in play, as they were after), then his year closed
/// ([`handle_retirement`]).
///
/// # Errors
///
/// [`FlowError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn post_match_update<F, O, C, P, R, L>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    world: &FlowWorld<'_, F, O, C, P, R>,
    (play, results): (&mut DayPlay<'_>, &mut L),
    (game, show): (Game, Show<'_>),
    rng: &mut Rng,
) -> Result<(), FlowError>
where
    F: TeamFiles,
    O: Fn(u8, u8) -> bool,
    C: Fn(&CareerState) -> Result<i16, BoardError>,
    P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
    R: RecordComponents,
    L: CareerLoads,
{
    let held = state.clone();
    let prices = move |number: u16| held_prices(&held, number);
    with_split(state, |split, state| {
        let zones = Zones {
            splits: play.splits,
            state: split,
            phases: play.phases,
        };
        fill_current_season(
            state,
            (game, world.params, world.played),
            (world.records, world.several),
            zones,
            &prices,
        )
    })?;
    remove_withdrawn(state)?;
    let wanted = offers_wanted(state, world.params, rng);
    for _ in 0..OFFER_TRIES {
        let scalars = &state.scalars;
        if scalars
            .num_job_offers
            .wrapping_add(scalars.num_new_job_offers)
            >= wanted
        {
            break;
        }
        maybe_offer(state, (world.params, world.reader), world.jobs, rng)?;
    }
    if state.scalars.is_national_selector != 0 {
        return handle_retirement(state, world, play, rng);
    }
    let (club, controls) = (state.scalars.sel_team_number, state.club[team_at::CONTROLS]);
    state.scalars.sel_team_number = NONE;
    state.club[team_at::CONTROLS] = TeamControls::Computer.into();
    let Loaded { in_play, cups } = *world.loaded;
    let slots = [
        (CareerSlot::Primary, true),
        (CareerSlot::Secondary, cups[0]),
        (CareerSlot::Tertiary, cups[1]),
        (CareerSlot::EuroCups, in_play.quaternary.is_some()),
    ];
    for (slot, in_play) in slots {
        if !in_play {
            continue;
        }
        advance_slot(
            state,
            (&mut *competition, &mut *tournament),
            (slot, &mut *play),
            (&mut *results, game, &mut *show),
            rng,
        )?;
    }
    state.club[team_at::CONTROLS] = controls;
    state.scalars.sel_team_number = club;
    handle_retirement(state, world, play, rng)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::career;
    use openswos_career_params_json_resource::CareerParamsJsonFormat;
    use openswos_common::Importer;

    /// The params' waves of job offers (`job_offer_waves`).
    fn waves() -> CareerParams {
        let text = format!(r#"{{"job_offer_waves": {WAVES}}}"#);
        let document = CareerParamsJsonFormat::import(text.as_bytes()).expect("a document");
        CareerParams::of(Some(&document))
    }

    #[test]
    fn the_original_aims_at_one_or_two_offers_a_match() {
        let state = career();
        let params = CareerParams::default();
        let mut rng = Rng::default();
        for _ in 0..OFFER_TRIES {
            let wanted = offers_wanted(&state, &params, &mut rng);
            assert!((FEWEST..=FEWEST + 1).contains(&wanted), "{wanted}");
        }
    }

    #[test]
    fn the_waves_come_with_the_season_s_weeks() {
        let params = waves();
        let mut state = career();
        let mut rng = Rng::default();
        for (weeks, wanted) in [(0, 0), (SIX_FROM, SIX), (TWELVE_FROM, TWELVE)] {
            state.season.weeks_deducted = weeks;
            let before = rng.clone();
            assert_eq!(
                offers_wanted(&state, &params, &mut rng),
                wanted,
                "week {weeks}"
            );
            assert_eq!(rng, before, "no draw");
        }
        for (weeks, sacked) in [(MOST_FROM, 0), (0, 1)] {
            state.season.weeks_deducted = weeks;
            state.scalars.youre_sacked = sacked;
            let wanted = offers_wanted(&state, &params, &mut rng);
            assert!((MOST..=MOST + 1).contains(&wanted), "{wanted}");
        }
    }
}
