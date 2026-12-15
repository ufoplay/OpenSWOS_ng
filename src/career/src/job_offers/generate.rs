//! A club's job offer made now and then (docs/PLAN.md M7 #7b; upstream src/job_offers.c
//! `Career_MaybeGenerateJobOffer`; src/teams.c `IsTeamCodeOkForNationalSelector`,
//! `IsPlayerOkForNationalSelector`; src/career_status.c `CalculateStartingBalance`): while the
//! manager accepted none and the queues have room, by the first generator, his own nation's
//! national team when his board trusts him, else (a chance in 256) a club of his league's country
//! or abroad, or a national team, whose players' worth is within his reputation's window (from
//! his trophy bonus and his league's place; widened when nothing is found for a national job or
//! a sacked national manager), its funds drawn by the second generator.
//!
//! Upstream's golden careers' test switch (`SWOS_TEST_NATIONAL_JOB`, its SDL build's) is a
//! [`TestNationalJob`] the caller gives; its debugging hook (`SWOS_INJECT_WC`) is not kept.
//! Faithful to the original: its job offer mode (`_careerJobOfferMode`: a search of the
//! national teams by reputation, the own nation's alone) is never set, nor saved: always none,
//! its modes' paths are not kept.
//!
//! Not upstream's: it compares the manager's division's index where the original compares the
//! place in his league of the club that would offer. Corrected alike in the oracle's copy of
//! the C.

use openswos_sim::record_number;
use std::cell::Cell;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_common::TeamFileNumber;
use openswos_math::low_word;
use openswos_rng::{Rng, scaled, scaled_word};
use openswos_team_resource::layout::team_at;

use super::{JobOfferError, Queue, add_new, holds};
use crate::board::BoardError;
use crate::national::NationalTeam;
use crate::params::CareerParams;
use crate::state::{CareerState, NONE};
use crate::tables::{VALUE_BASES, VALUE_INDICES};
use crate::team_file::{TeamFiles, TeamReader, load_team_file, team_pointer};
use openswos_competition::place::{NOT_FOUND, PlaceError};
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_competition::value::average_price;
use openswos_sim::{MatchTeam, RECORD_LEN};

/// The season after which offers stop when the params say (`_careerSeasonsCompleted == 7`).
const LAST_SEASONS: u16 = 7;

/// The phase gate's pass (`divided == 3`), its shift.
const PHASE_PASS: u16 = 3;

/// See [`PHASE_PASS`].
const PHASE_SHIFT: i32 = 2;

/// The board's confidence a national offer needs (`0xC8`).
const NATIONAL_CONFIDENCE: i16 = 0xC8;

/// A national job's funds (`(uint32_t)-1`).
const NATIONAL_FUNDS: u32 = u32::MAX;

/// The reputation's window from the trophy bonus, in percent (`* 0x4B / 100`, `* 0x96 / 100`),
/// and a percent's whole.
const LOW_PERCENT: u16 = 75;

/// See [`LOW_PERCENT`].
const HIGH_PERCENT: u16 = 150;

/// See [`LOW_PERCENT`].
const PERCENT: u16 = low_word(openswos_math::PERCENT);

/// A chance's draw's byte (`& 0xFF`).
const BYTE: u16 = 0xFF;

/// The chances in 256 a club search turns elsewhere (`< 0x15`), and goes abroad then (`< 0x55`).
const ELSEWHERE: u16 = 0x15;

/// See [`ELSEWHERE`].
const ABROAD: u16 = 0x55;

/// The seasons completed before a club manager is looked at for national jobs (`>= 2`).
const NATIONAL_SEASONS: u16 = 2;

/// A search's draws (`tries = 99..0`).
const TRIES: u16 = 100;

/// The window's widening when a national search or a sacked one finds none (`-= 8`).
const WIDEN: u16 = 8;

/// The seasons before which a national job is none but when looking for one (`< 3`).
const FIRST_NATIONAL_SEASON: u16 = 3;

/// The national team file whose selector's seasons are the first mask's (`0x50`).
const FIRST_MASK_FILE: u8 = 0x50;

/// Upstream's golden careers' national coach (`SWOS_TEST_NATIONAL_JOB`, a test switch of its SDL
/// build: src/job_offers.c, src/career_status.c): the manager's own national team offers him its
/// job as soon as offers come, and no club before it, once (`s_testNationalOffered`); a national
/// coach never sacked after his review. Not the game's: a career plays with it to be compared
/// with upstream's golden careers.
#[derive(Debug, Default)]
pub struct TestNationalJob {
    /// Its offer made.
    offered: Cell<bool>,
}

impl TestNationalJob {
    /// The switch, its offer made already.
    #[must_use]
    pub fn made() -> Self {
        Self {
            offered: Cell::new(true),
        }
    }

    /// Whether its offer was made.
    #[must_use]
    pub fn offered(&self) -> bool {
        self.offered.get()
    }
}

/// What a job offer reads of the world and of the club's standing: its national teams (each
/// drawn among the first `picks`, `_nat_teams_rand_limit1`), the seasons its national teams hire
/// in (`_nationalSelectorSeasonMaskA`, of file 0x50's, and `…MaskB`), whether a club of a country
/// plays outside its league (`Team_IsOutsideLeague`), the board's confidence
/// (`GetBoardConfidenceScore`) and a team's place in the club's league (`FindTeamInDIY` on the
/// primary slot), each asked only when upstream asks.
pub struct JobWorld<'a, O, C, P> {
    /// The national teams.
    pub national: &'a [NationalTeam],
    /// The national teams a draw picks among.
    pub picks: u16,
    /// The seasons national teams hire in: file 0x50's, the others'.
    pub hiring: (u32, u32),
    /// Whether a club of a country and division plays outside its league.
    pub outside_league: O,
    /// The board's confidence.
    pub confidence: C,
    /// A team's place in the club's league.
    pub place: P,
    /// The golden careers' national coach, when the career plays with it.
    pub test_national: Option<&'a TestNationalJob>,
}

/// What the gates let through: nothing, the own nation's offer, a search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// No offer.
    Stop,
    /// The own nation's national team's offer.
    OwnNation(u16),
    /// The own nation's national team's offer of the golden careers' national coach.
    TestNation(u16),
    /// A search.
    Search,
}

/// Where a search goes next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Search {
    /// The selected teams of the club's country.
    Domestic,
    /// The transfer market's teams of other countries.
    Foreign,
    /// The national teams.
    National,
    /// The national teams' file, for a sacked national manager.
    Sacked,
}

/// A club's job offer made now and then (`Career_MaybeGenerateJobOffer`): see the module.
///
/// # Errors
///
/// A [`JobOfferError`]; the state is left (the generators moved).
pub fn maybe_offer<F, O, C, P>(
    state: &mut CareerState,
    (params, reader): (&CareerParams, &TeamReader<'_, F>),
    world: &JobWorld<'_, O, C, P>,
    rng: &mut Rng,
) -> Result<(), JobOfferError>
where
    F: TeamFiles,
    O: Fn(u8, u8) -> bool,
    C: Fn(&CareerState) -> Result<i16, BoardError>,
    P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
{
    let mut next = state.clone();
    let step = gates(&next, params, world, rng)?;
    match step {
        Step::Stop => {}
        Step::OwnNation(team) | Step::TestNation(team) => {
            add_new(&mut next, params, (team, NATIONAL_FUNDS))?;
        }
        Step::Search => search_job(&mut next, (params, reader), world, rng)?,
    }
    *state = next;
    if let (Step::TestNation(_), Some(test)) = (step, world.test_national) {
        test.offered.set(true);
    }
    Ok(())
}

/// The gates before a search: when no offer is made, the own nation's offer, else the search's
/// first.
fn gates<O, C, P>(
    state: &CareerState,
    params: &CareerParams,
    world: &JobWorld<'_, O, C, P>,
    rng: &mut Rng,
) -> Result<Step, JobOfferError>
where
    C: Fn(&CareerState) -> Result<i16, BoardError>,
{
    let scalars = &state.scalars;
    let knob = |knob| params.unsigned(knob);
    if scalars.team_no_offer_accepted != NONE {
        return Ok(Step::Stop);
    }
    if scalars.career_seasons_completed == LAST_SEASONS
        && knob(UnsignedKnob::JobOfferStopSeason7) != 0
    {
        return Ok(Step::Stop);
    }
    let first_week = knob(UnsignedKnob::JobOfferFirstWeek);
    let sacked = scalars.youre_sacked != 0;
    if first_week != 0 && !sacked && state.season.weeks_deducted < first_week {
        return Ok(Step::Stop);
    }
    let room = knob(UnsignedKnob::JobOffersCapacity)
        .cast_signed()
        .wrapping_sub(scalars.num_job_offers.cast_signed());
    if room == 0 || scalars.num_new_job_offers.cast_signed() >= room {
        return Ok(Step::Stop);
    }
    if scalars.current_season_showing == knob(UnsignedKnob::NumSeasons).wrapping_sub(1) {
        return Ok(Step::Stop);
    }
    if let Some(test) = world.test_national
        && scalars.is_national_selector == 0
        && !test.offered()
    {
        // The golden careers' national coach: his nation's offer, else none (no club's).
        let national = scalars.last_nationality_call;
        let fresh = national != NONE
            && !holds(state, Queue::New, national)?
            && !holds(state, Queue::Shown, national)?;
        return Ok(if fresh {
            Step::TestNation(national)
        } else {
            Step::Stop
        });
    }
    if sacked {
        return Ok(Step::Search);
    }
    if knob(UnsignedKnob::JobOfferPhaseGate) != 0 {
        let phase = scalars
            .view_random_phase
            .cast_signed()
            .wrapping_sub(scalars.career_job_offer_phase_bias.cast_signed());
        let shifted = (i32::from(phase) << PHASE_SHIFT).cast_unsigned();
        let divisor = u32::from(scalars.wage_scaling_divisor);
        if divisor == 0 {
            return Err(JobOfferError::Divisor);
        }
        if low_word(shifted / divisor) != PHASE_PASS {
            return Ok(Step::Stop);
        }
    }
    let national = scalars.last_nationality_call;
    let own = knob(UnsignedKnob::JobOfferOwnNational) != 0;
    if scalars.same_national_call_flag == 0
        && own
        && national != NONE
        && scalars.board_confidence_score != 0
        && !holds(state, Queue::New, national)?
        && !holds(state, Queue::Shown, national)?
        && (world.confidence)(state)? >= NATIONAL_CONFIDENCE
        && hiring(state, world, national.to_be_bytes()[0])?
    {
        return Ok(Step::OwnNation(national));
    }
    if rng.rand() >= knob(UnsignedKnob::JobOfferPass) {
        return Ok(Step::Stop);
    }
    Ok(Step::Search)
}

/// The search for a job (`searchDomestic` on): the reputation's window, then the searches in
/// upstream's order; an offer of the club or national team found.
fn search_job<F, O, C, P>(
    state: &mut CareerState,
    (params, reader): (&CareerParams, &TeamReader<'_, F>),
    world: &JobWorld<'_, O, C, P>,
    rng: &mut Rng,
) -> Result<(), JobOfferError>
where
    F: TeamFiles,
    O: Fn(u8, u8) -> bool,
    C: Fn(&CareerState) -> Result<i16, BoardError>,
    P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
{
    let window = window(state, params, world)?;
    let scalars = &state.scalars;
    let knob = |knob| params.unsigned(knob);
    let sacked = scalars.youre_sacked != 0;
    let selector = scalars.is_national_selector != 0;
    let selector_clubs = knob(UnsignedKnob::JobOfferSelectorClubs);
    let national_chance = knob(UnsignedKnob::JobOfferNationalChance);
    let abroad_chance = knob(UnsignedKnob::JobOfferAbroadChance);
    let search = if sacked && selector {
        Search::Sacked
    } else if selector_clubs != 0 && selector {
        if rng.rand() & BYTE < selector_clubs {
            Search::National
        } else {
            Search::Foreign
        }
    } else if national_chance != 0
        && !selector
        && !sacked
        && scalars.career_seasons_completed >= NATIONAL_SEASONS
        && (world.confidence)(state)? >= 0
        && rng.rand() & BYTE < national_chance
    {
        Search::National
    } else if abroad_chance != 0 && !selector && rng.rand() & BYTE < abroad_chance {
        Search::Foreign
    } else if rng.rand() < ELSEWHERE {
        if selector || (rng.rand() >= ABROAD && !any_hiring(state, world)?) {
            Search::National
        } else {
            Search::Foreign
        }
    } else if selector {
        return Ok(());
    } else {
        Search::Domestic
    };
    let found = match search {
        Search::Domestic => match search_domestic(state, (reader, world), window, rng)? {
            Some(team) => Some(team),
            None if sacked => search_foreign(state, (params, reader, world), window, rng)?,
            None => None,
        },
        Search::Foreign => search_foreign(state, (params, reader, world), window, rng)?,
        Search::National => {
            if let Some(team) = search_national(state, world, window, rng)? {
                return add_new(state, params, (team, NATIONAL_FUNDS));
            }
            None
        }
        Search::Sacked => search_sacked(state, (reader, world), window, rng)?,
    };
    if let Some(team) = found {
        let funds = starting_balance(state, (params, reader), team, rng)?;
        add_new(state, params, (team, funds))?;
    }
    Ok(())
}

/// The reputation's window (`repLow`, `repHigh`): a sacked national manager's reputation, a
/// national manager's, else the club's (its trophy bonus's 75 to 150 percent by its league's
/// place, kept as both); the params' window of it unless sacked (the original's 75 to 100
/// percent), a sacked manager's from none.
fn window<O, C, P>(
    state: &mut CareerState,
    params: &CareerParams,
    world: &JobWorld<'_, O, C, P>,
) -> Result<(u16, u16), JobOfferError>
where
    P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
{
    let scalars = &state.scalars;
    let (sacked, selector) = (scalars.youre_sacked != 0, scalars.is_national_selector != 0);
    let reputation = if sacked && selector {
        scalars.sacked_reputation_score
    } else if selector {
        scalars.national_selector_reputation_points
    } else {
        let bytes = &scalars.primary_competition_context;
        let image: &[u8; SLOT_LEN] = bytes
            .as_slice()
            .try_into()
            .map_err(|_| JobOfferError::Slot(bytes.len()))?;
        let league = SlotBuffer::from_image(image).competition();
        let bonus = u16::from(league.avg_skill());
        let low = bonus.wrapping_mul(LOW_PERCENT) / PERCENT;
        let high = bonus.wrapping_mul(HIGH_PERCENT) / PERCENT;
        let place = (world.place)(state, state.scalars.sel_team_number)?;
        let places = league.num_teams().cast_unsigned().wrapping_sub(1);
        if places == 0 {
            return Err(JobOfferError::Teams);
        }
        let ahead = PERCENT.wrapping_sub(place.wrapping_mul(PERCENT) / places);
        let reputation = (high.wrapping_sub(low).wrapping_mul(ahead) / PERCENT).wrapping_add(low);
        let scalars = &mut state.scalars;
        scalars.sacked_reputation_score = reputation;
        scalars.national_selector_reputation_points = reputation;
        reputation
    };
    let (high_pct, low_pct) = (
        params.unsigned(UnsignedKnob::JobOfferRepHighPct),
        params.unsigned(UnsignedKnob::JobOfferRepLowPct),
    );
    Ok(
        if !sacked && (high_pct != PERCENT || low_pct != LOW_PERCENT) {
            let share =
                |pct: u16| low_word(u32::from(reputation) * u32::from(pct) / u32::from(PERCENT));
            (share(low_pct), share(high_pct))
        } else if !sacked {
            (reputation.wrapping_mul(LOW_PERCENT) / PERCENT, reputation)
        } else {
            (0, reputation)
        },
    )
}

/// A draw below `count` (`(Rand() × count) >> 8`, in a word).
fn draw(rng: &mut Rng, count: u16) -> usize {
    usize::from(scaled_word(rng.rand(), count))
}

/// Whether `record`'s team may offer the job: in its league, of a worth within `window`, no
/// offer of it queued.
fn offers<O, C, P>(
    state: &CareerState,
    world: &JobWorld<'_, O, C, P>,
    record: &[u8; RECORD_LEN],
    (low, high): (u16, u16),
) -> Result<Option<u16>, JobOfferError>
where
    O: Fn(u8, u8) -> bool,
{
    let team = record_number(record);
    let team_record = MatchTeam::selected(record);
    let prices = std::array::from_fn(|slot| team_record.price(slot).cast_unsigned());
    let worth = average_price(&prices);
    Ok((!(world.outside_league)(record[0], record[team_at::LEAGUE])
        && (low..=high).contains(&worth)
        && !holds(state, Queue::New, team)?
        && !holds(state, Queue::Shown, team)?)
    .then_some(team))
}

/// A club of the club's league's country among the selected teams, a hundred draws at most: in
/// its league, of the club's file country, not the club, its worth within the window, no offer
/// of it queued; another division's, or one of the club's league past its promotion's and
/// play-offs' places (the slot's `minDivisionIndex + maxDivisionOffset`).
///
/// Not the original's: a club of the division by its record alone, not in the league, offers as
/// another division's, where the original halts. Only a save of upstream's holds such a club,
/// pooled in an earlier season (`Scratch::move_pooled`). Corrected alike in the oracle's copy
/// of the C.
fn search_domestic<F, O, C, P>(
    state: &CareerState,
    (reader, world): (&TeamReader<'_, F>, &JobWorld<'_, O, C, P>),
    window: (u16, u16),
    rng: &mut Rng,
) -> Result<Option<u16>, JobOfferError>
where
    O: Fn(u8, u8) -> bool,
    P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
{
    let scalars = &state.scalars;
    let club = scalars.sel_team_number;
    let country = reader
        .numbering
        .file_country(TeamFileNumber(club.to_be_bytes()[0]));
    let division = scalars.current_division_index;
    for _ in 0..TRIES {
        let at = draw(rng, scalars.num_selected_teams_inner);
        let record = state
            .teams
            .selected
            .get(at)
            .ok_or(JobOfferError::Team(at))?;
        if reader.numbering.file_country(TeamFileNumber(record[0])) != country
            || record_number(record) == club
        {
            continue;
        }
        let Some(team) = offers(state, world, record, window)? else {
            continue;
        };
        if division.to_le_bytes()[0] != record[team_at::LEAGUE] {
            return Ok(Some(team));
        }
        let bytes = &scalars.primary_competition_context;
        let image: &[u8; SLOT_LEN] = bytes
            .as_slice()
            .try_into()
            .map_err(|_| JobOfferError::Slot(bytes.len()))?;
        let league = SlotBuffer::from_image(image).competition();
        let least = league
            .round_complete()
            .cast_unsigned()
            .wrapping_add(league.competition_finished().cast_unsigned());
        let place = match (world.place)(state, team) {
            Ok(place) => place,
            Err(PlaceError::Halt(_)) => NOT_FOUND,
            Err(error) => return Err(error.into()),
        };
        if place >= least {
            return Ok(Some(team));
        }
    }
    Ok(None)
}

/// A club abroad among the transfer market's teams, a hundred draws at most (none drawn when
/// the market holds none and a Career+ route came here): in its league, of another file country
/// than the club's (any, for a national manager the params let clubs offer), not the club, its
/// worth within the window, no offer of it queued.
fn search_foreign<F, O, C, P>(
    state: &CareerState,
    (params, reader, world): (&CareerParams, &TeamReader<'_, F>, &JobWorld<'_, O, C, P>),
    window: (u16, u16),
    rng: &mut Rng,
) -> Result<Option<u16>, JobOfferError>
where
    O: Fn(u8, u8) -> bool,
{
    let scalars = &state.scalars;
    let selector_clubs = params.unsigned(UnsignedKnob::JobOfferSelectorClubs);
    let count = scalars.tmd_team_count;
    if count == 0
        && (selector_clubs != 0 || params.unsigned(UnsignedKnob::JobOfferAbroadChance) != 0)
    {
        return Ok(None);
    }
    let club = scalars.sel_team_number;
    let country = reader
        .numbering
        .file_country(TeamFileNumber(club.to_be_bytes()[0]));
    let any_country = selector_clubs != 0 && scalars.is_national_selector != 0;
    for _ in 0..TRIES {
        let at = draw(rng, count);
        let record = state.teams.tmd.get(at).ok_or(JobOfferError::Team(at))?;
        let same = reader.numbering.file_country(TeamFileNumber(record[0])) == country;
        if (!any_country && same) || record_number(record) == club {
            continue;
        }
        if let Some(team) = offers(state, world, record, window)? {
            return Ok(Some(team));
        }
    }
    Ok(None)
}

/// A national team among the world's, a hundred draws at a time: its skill within the window,
/// not the club, not the manager's own nation's, its selector hiring, no offer of it queued;
/// none found, the window's least lowered by 8 (to none) and drawn again, until it is none.
fn search_national<O, C, P>(
    state: &CareerState,
    world: &JobWorld<'_, O, C, P>,
    (mut low, high): (u16, u16),
    rng: &mut Rng,
) -> Result<Option<u16>, JobOfferError> {
    let scalars = &state.scalars;
    loop {
        for _ in 0..TRIES {
            let at = usize::try_from(scaled(rng.rand(), u32::from(world.picks))).expect("a draw");
            let job = world.national.get(at).ok_or(JobOfferError::Team(at))?;
            if !(low..=high).contains(&job.skill)
                || job.team == scalars.sel_team_number
                || job.team == scalars.last_nationality_call
                || !hiring(state, world, job.team.to_be_bytes()[0])?
                || holds(state, Queue::New, job.team)?
                || holds(state, Queue::Shown, job.team)?
            {
                continue;
            }
            return Ok(Some(job.team));
        }
        if low == 0 {
            return Ok(None);
        }
        low = widened(low);
    }
}

/// The window's least lowered by 8 (`repLow -= 8`), none below none. Faithful to the original:
/// a least of a word's sign bit (0x8008 and more) reads as below none and becomes none at once.
fn widened(low: u16) -> u16 {
    let lowered = low.wrapping_sub(WIDEN);
    if lowered.cast_signed() < 0 {
        0
    } else {
        lowered
    }
}

/// A club of the national teams' file's country for a sacked national manager
/// (`_nationalTeamFileCode`'s file loaded), a hundred draws at a time from half the window's
/// most: in its league, its worth within the window, no offer of it queued; none found, the
/// window's least lowered by 8 (to none) and drawn again, until it is none.
fn search_sacked<F, O, C, P>(
    state: &mut CareerState,
    (reader, world): (&TeamReader<'_, F>, &JobWorld<'_, O, C, P>),
    (_, high): (u16, u16),
    rng: &mut Rng,
) -> Result<Option<u16>, JobOfferError>
where
    F: TeamFiles,
    O: Fn(u8, u8) -> bool,
{
    load_team_file(state, reader, state.scalars.national_team_file_code)?;
    let records = state
        .teams
        .file
        .as_ref()
        .map(|file| file.records.clone())
        .unwrap_or_default();
    let count = u16::try_from(records.len()).map_err(|_| JobOfferError::Team(records.len()))?;
    let mut low = high >> 1;
    loop {
        for _ in 0..TRIES {
            let at = draw(rng, count);
            let record = records.get(at).ok_or(JobOfferError::Team(at))?;
            if let Some(team) = offers(state, world, record, (low, high))? {
                return Ok(Some(team));
            }
        }
        if low == 0 {
            return Ok(None);
        }
        low = widened(low);
    }
}

/// A club's funds for its job (`CalculateStartingBalance`): its team read, its players' average
/// price's value base, times the params' multiple (in a word), times a drawn percent (the
/// params' least and range, by the second generator), a 100th (in a word), times the params'
/// scale.
///
/// # Errors
///
/// [`JobOfferError::Value`] for an average past the value indices; a team read's.
pub fn starting_balance<F: TeamFiles>(
    state: &mut CareerState,
    (params, reader): (&CareerParams, &TeamReader<'_, F>),
    team: u16,
    rng: &mut Rng,
) -> Result<u32, JobOfferError> {
    let held = team_pointer(state, reader, team)?;
    let record = MatchTeam::selected(state.held_record(held).expect("the team read"));
    let prices = std::array::from_fn(|slot| record.price(slot).cast_unsigned());
    let average = average_price(&prices);
    let step = average.to_le_bytes()[0];
    let index = VALUE_INDICES
        .get(usize::from(step))
        .filter(|_| step.cast_signed() >= 0)
        .ok_or(JobOfferError::Value(average))?;
    let base = VALUE_BASES[usize::from(index.cast_unsigned())];
    let knob = |knob| params.unsigned(knob);
    let multiple = base.wrapping_mul(knob(UnsignedKnob::StartBalanceValueMult));
    let drawn = scaled_word(rng.rand2(), knob(UnsignedKnob::StartBalancePctRange));
    let percent = drawn.wrapping_add(knob(UnsignedKnob::StartBalancePctMin));
    let funds = low_word(u32::from(percent) * u32::from(multiple) / u32::from(PERCENT));
    Ok(u32::from(funds).wrapping_mul(u32::from(knob(UnsignedKnob::StartBalanceScale))))
}

/// Whether national team file `file`'s selector hires this season
/// (`IsTeamCodeOkForNationalSelector`): none before the third but when looking for one; by the
/// file's mask (file 0x50's the first).
fn hiring<O, C, P>(
    state: &CareerState,
    world: &JobWorld<'_, O, C, P>,
    file: u8,
) -> Result<bool, JobOfferError> {
    let scalars = &state.scalars;
    let season = scalars.current_season_showing;
    if season < FIRST_NATIONAL_SEASON {
        return Ok(false);
    }
    let (first, others) = world.hiring;
    let mask = if file == FIRST_MASK_FILE {
        first
    } else {
        others
    };
    bit(mask, season)
}

/// Whether any national selector hires this season (`IsPlayerOkForNationalSelector`).
fn any_hiring<O, C, P>(
    state: &CareerState,
    world: &JobWorld<'_, O, C, P>,
) -> Result<bool, JobOfferError> {
    let scalars = &state.scalars;
    let season = scalars.current_season_showing;
    if season < FIRST_NATIONAL_SEASON {
        return Ok(false);
    }
    let (first, others) = world.hiring;
    Ok(bit(first, season)? || bit(others, season)?)
}

/// Bit `season` of `mask`.
fn bit(mask: u32, season: u16) -> Result<bool, JobOfferError> {
    let shifted = mask
        .checked_shr(u32::from(season))
        .ok_or(JobOfferError::Season(season))?;
    Ok(shifted & 1 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_stats::Game;
    use crate::roster::tests::{career, fixed, numbering};
    use crate::state::JOB_OFFER_LEN;
    use openswos_competition::team_pool::TeamPools;

    /// The selected team the shared career holds, a national team.
    const SELECTED: u16 = 0x0A02;

    /// See [`SELECTED`].
    const NATIONAL: u16 = 0x5005;

    /// A world without files, amending none.
    struct NoFiles;

    impl TeamFiles for NoFiles {
        fn records(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// The board's confidence a national offer needs (200), and one short of it.
    const TRUSTED: i16 = 200;

    /// See [`TRUSTED`].
    const DOUBTED: i16 = 199;

    /// The national teams of the tests.
    const JOBS: [NationalTeam; 1] = [NationalTeam {
        team: NATIONAL,
        nationality: 0,
        club_file: 0,
        skill: 0,
    }];

    /// The tests' world: no club outside its league, a board's confidence, the club's place.
    type TestWorld = JobWorld<
        'static,
        fn(u8, u8) -> bool,
        Box<dyn Fn(&CareerState) -> Result<i16, BoardError>>,
        fn(&CareerState, u16) -> Result<u16, PlaceError>,
    >;

    /// Upstream's halt for a team not in the competition its place is looked for in.
    const HALT: u16 = 0x6006;

    /// The world's national teams hiring every season, a board of `confidence`, every club in
    /// its league, the club's place first, no other's known.
    fn world(confidence: i16) -> TestWorld {
        JobWorld {
            national: &JOBS,
            picks: 1,
            hiring: (u32::MAX, u32::MAX),
            outside_league: |_, _| false,
            confidence: Box::new(move |_: &CareerState| Ok(confidence)),
            place: |state: &CareerState, team| {
                if team == state.scalars.sel_team_number {
                    Ok(0)
                } else {
                    Err(PlaceError::Halt(HALT))
                }
            },
            test_national: None,
        }
    }

    /// The shared career past its phase gate (a phase of 3, a divisor of 4), in its fourth season.
    fn open() -> CareerState {
        let mut state = career();
        state.scalars.team_no_offer_accepted = NONE;
        state.scalars.last_nationality_call = NONE;
        state.scalars.view_random_phase = 3;
        state.scalars.wage_scaling_divisor = 4;
        state.scalars.current_season_showing = FIRST_NATIONAL_SEASON;
        state
    }

    /// `maybe_offer` on `state` with the default params, `world`, every draw `draw`.
    fn offer<O, C, P>(
        state: &mut CareerState,
        world: &JobWorld<'_, O, C, P>,
        draw: u8,
    ) -> Result<(), JobOfferError>
    where
        O: Fn(u8, u8) -> bool,
        C: Fn(&CareerState) -> Result<i16, BoardError>,
        P: Fn(&CareerState, u16) -> Result<u16, PlaceError>,
    {
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &NoFiles,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        };
        maybe_offer(
            state,
            (&CareerParams::default(), &reader),
            world,
            &mut fixed(draw),
        )
    }

    /// The first new offer's club and funds.
    fn first(state: &CareerState) -> (u16, u32) {
        let offer: &[u8; JOB_OFFER_LEN] = &state.markets.new_job_offers[0];
        let funds = u32::from_le_bytes(offer[20..24].try_into().expect("a word"));
        (u16::from_le_bytes([offer[0], offer[1]]), funds)
    }

    #[test]
    fn no_offer_once_one_is_accepted_or_off_the_phase() {
        let mut accepted = open();
        accepted.scalars.team_no_offer_accepted = SELECTED;
        let before = accepted.clone();
        offer(&mut accepted, &world(0), 0x20).expect("none");
        assert_eq!(accepted, before);
        let mut phase = open();
        phase.scalars.view_random_phase = 4;
        let before = phase.clone();
        offer(&mut phase, &world(0), 0x20).expect("none");
        assert_eq!(phase, before);
    }

    #[test]
    fn a_trusted_manager_is_offered_his_own_nation_s_job() {
        let mut state = open();
        state.scalars.last_nationality_call = NATIONAL;
        state.scalars.board_confidence_score = 1;
        offer(&mut state, &world(TRUSTED), 0x20).expect("offered");
        assert_eq!(state.scalars.num_new_job_offers, 1);
        assert_eq!(first(&state), (NATIONAL, NATIONAL_FUNDS));
        // Not trusted enough: a club's search instead.
        let mut doubted = open();
        doubted.scalars.last_nationality_call = NATIONAL;
        doubted.scalars.board_confidence_score = 1;
        offer(&mut doubted, &world(DOUBTED), 0x20).expect("searched");
        assert_eq!(first(&doubted).0, SELECTED);
    }

    #[test]
    fn a_club_of_his_league_s_country_within_his_window_offers_its_funds() {
        // Of his division by its record, though not in his league: as another division's.
        let mut state = open();
        let record = &state.teams.selected[0];
        assert_eq!(
            u16::from(record[team_at::LEAGUE]),
            state.scalars.current_division_index
        );
        offer(&mut state, &world(0), 0x20).expect("offered");
        assert_eq!(state.scalars.num_new_job_offers, 1);
        let (team, funds) = first(&state);
        assert_eq!(team, SELECTED);
        // Its players' average price 0: the least value base, times 3, at 80 percent and a
        // draw's (0x20 of 40: 5), a 100th, in thousands.
        let base = u32::from(VALUE_BASES[usize::from(VALUE_INDICES[0].cast_unsigned())]);
        assert_eq!(funds, base * 3 * 85 / 100 * 1000);
    }

    #[test]
    fn a_club_of_his_league_offers_past_its_promotion_s_and_play_offs_places() {
        // Two promoted, three in the play-offs: the first five places.
        let placed = |at: Result<u16, PlaceError>, division: u16| {
            let mut state = open();
            let bytes = &state.scalars.primary_competition_context;
            let image: &[u8; SLOT_LEN] = bytes.as_slice().try_into().expect("a slot");
            let mut league = SlotBuffer::from_image(image).competition();
            league.set_round_complete(2);
            league.set_competition_finished(3);
            let image = league.image();
            state.scalars.primary_competition_context[..image.len()].copy_from_slice(image);
            state.scalars.current_division_index = division;
            state.teams.selected[0][team_at::LEAGUE] = division.to_le_bytes()[0];
            let world = JobWorld {
                place: move |state: &CareerState, team| {
                    if team == state.scalars.sel_team_number {
                        Ok(0)
                    } else {
                        at
                    }
                },
                national: &JOBS,
                picks: 1,
                hiring: (u32::MAX, u32::MAX),
                outside_league: |_, _| false,
                confidence: |_: &CareerState| Ok(0),
                test_national: None,
            };
            offer(&mut state, &world, 0x20).map(|()| state.scalars.num_new_job_offers)
        };
        assert_eq!(placed(Ok(4), 0), Ok(0), "in the play-offs");
        assert_eq!(placed(Ok(5), 0), Ok(1), "past them");
        // His division's index is not looked at.
        assert_eq!(
            placed(Ok(4), 9),
            Ok(0),
            "in the play-offs of a low division"
        );
        assert_eq!(placed(Err(PlaceError::Halt(HALT)), 0), Ok(1), "not in it");
        assert_eq!(
            placed(Err(PlaceError::PastImage), 0),
            Err(JobOfferError::Place(PlaceError::PastImage))
        );
    }

    #[test]
    fn a_season_past_the_hiring_masks_is_refused() {
        let mut state = open();
        state.scalars.current_season_showing = 32;
        state.scalars.last_nationality_call = NATIONAL;
        state.scalars.board_confidence_score = 1;
        let before = state.clone();
        assert_eq!(
            offer(&mut state, &world(TRUSTED), 0x20),
            Err(JobOfferError::Season(32))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn the_golden_national_coach_is_offered_his_nation_s_job_first_and_once() {
        let test = TestNationalJob::default();
        let golden = JobWorld {
            test_national: Some(&test),
            ..world(0)
        };
        // Off the phase, untrusted, the hiring seasons not yet: his nation's offer all the same,
        // no draw taken.
        let mut state = open();
        state.scalars.view_random_phase = 4;
        state.scalars.current_season_showing = 0;
        state.scalars.last_nationality_call = NATIONAL;
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &NoFiles,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        };
        let mut rng = Rng::default();
        let drawn = rng.clone();
        maybe_offer(
            &mut state,
            (&CareerParams::default(), &reader),
            &golden,
            &mut rng,
        )
        .expect("offered");
        assert_eq!(rng, drawn);
        assert_eq!(state.scalars.num_new_job_offers, 1);
        assert_eq!(first(&state), (NATIONAL, NATIONAL_FUNDS));
        assert!(test.offered());
        // Once made, the game's offers: off the phase, none.
        let before = state.clone();
        offer(&mut state, &golden, 0x20).expect("none");
        assert_eq!(state, before);
    }

    #[test]
    fn the_golden_national_coach_s_switch_holds_off_the_clubs_until_his_offer() {
        let test = TestNationalJob::default();
        let golden = JobWorld {
            test_national: Some(&test),
            ..world(0)
        };
        // No nation to call him: no offer, and no club's either.
        let mut state = open();
        let before = state.clone();
        offer(&mut state, &golden, 0x20).expect("none");
        assert_eq!(state, before);
        assert!(!test.offered());
        // His nation's offer held already: none again.
        state.scalars.last_nationality_call = NATIONAL;
        state.scalars.board_confidence_score = 1;
        offer(&mut state, &world(TRUSTED), 0x20).expect("offered");
        assert_eq!(first(&state).0, NATIONAL);
        let held = state.clone();
        offer(&mut state, &golden, 0x20).expect("none");
        assert_eq!(state, held);
        assert!(!test.offered());
        // A national coach already: the game's offers.
        let mut selector = open();
        selector.scalars.is_national_selector = 1;
        offer(&mut selector, &golden, 0x20).expect("searched");
        assert!(!test.offered());
    }

    #[test]
    fn the_window_widens_by_eight_to_none_a_signed_word_at_once() {
        assert_eq!(widened(100), 92);
        assert_eq!(widened(5), 0);
        assert_eq!(widened(8), 0);
        assert_eq!(widened(0x8007), 0x7FFF);
        // Faithful to the original: past a word's sign bit, none at once.
        assert_eq!(widened(0x8008), 0);
        assert_eq!(widened(0x9C40), 0);
    }
}
