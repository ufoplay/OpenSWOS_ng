//! The job offers' queues (docs/PLAN.md M7 #7a; upstream src/job_offers.c `IsOldJobOffer`,
//! `IsNewJobOffer`, `AddJobOffer`, `RemoveJobOffer`, `JobOffers_RemoveOffer`,
//! `JobOffers_MaybeExpireSomeNewOffers`, `JobOffers_FillMissingNewOfferTeamNames`,
//! `JobOffers_RemoveExpiredOffers`, `JobOffers_ConvertNewOfferToOffer`, `AcceptJobOffer`): the
//! clubs' offers of a job, new ones first in their queue (`Markets::new_job_offers`), shown ones
//! after (`Markets::job_offers`), each a club's number, its name and its funds; a new one
//! withdrawn now and then, the withdrawn ones removed, a new one made a shown one; one accepted.

use thiserror::Error;

pub mod generate;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_rng::Rng;

use super::board::BoardError;
use super::params::CareerParams;
use super::state::{CareerState, CareerStateError, JOB_OFFER_LEN};
use super::team_file::{TeamFileError, TeamFiles, TeamReader, team_pointer};
use openswos_competition::place::PlaceError;

/// A job offer's record's offsets: its club's number (host order), its name (`teamName[18]`, the
/// first byte 0xFF unset), its funds.
const NAME_AT: usize = 2;

/// See [`NAME_AT`].
const AMOUNT_AT: usize = 20;

/// See [`NAME_AT`].
const AMOUNT_END: usize = 24;

/// An offer's name unset (`0xFF`).
const UNSET: u8 = 0xFF;

/// A team record's name's offset and bytes (`teamName[17]`, `SWOS_TEAM_NAME_BYTES`).
const TEAM_NAME_AT: usize = 5;

/// See [`TEAM_NAME_AT`].
const TEAM_NAME_LEN: usize = 17;

/// The manager's status in the season's record once he accepts a job (`managerStatus` 1).
const ACCEPTED: i8 = 1;

/// The draw below which a new offer is withdrawn (`Rand2() < 0x20`).
const WITHDRAWN: u16 = 0x20;

/// A job offer's queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Queue {
    /// The new offers (`_newJobOffers`, `_numNewJobOffers`).
    New,
    /// The offers shown (`_jobOffers`, `_numJobOffers`).
    Shown,
}

/// Why a job offer's queue cannot change as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum JobOfferError {
    /// A queue's offers counted past its records (upstream reads or writes past them).
    #[error("{0} job offers past their queue's records")]
    Count(u16),
    /// A new offer's name runs past its record (upstream copies on).
    #[error("a new job offer's name past its record")]
    Name,
    /// No new offer of the club to make a shown one (upstream takes a stale name).
    #[error("no new job offer of club {0:#06x}")]
    NotOffered(u16),
    /// A club's team read.
    #[error(transparent)]
    TeamFile(#[from] TeamFileError),
    /// The wage divisor the phase gate divides by is none (upstream divides by zero).
    #[error("a wage divisor of none")]
    Divisor,
    /// A season past the hiring masks' bits (upstream shifts past them).
    #[error("season {0} past the national teams' hiring")]
    Season(u16),
    /// The club's league's slot not a slot's.
    #[error("a league's slot of {0} bytes")]
    Slot(usize),
    /// The club's league of one team (upstream divides by its places past the first).
    #[error("a league of one team")]
    Teams,
    /// A team drawn past those held (upstream reads past them).
    #[error("team {0} drawn past those held")]
    Team(usize),
    /// A team's average price past the value indices (upstream reads past them).
    #[error("an average price of {0} past the value indices")]
    Value(u16),
    /// The board's confidence.
    #[error(transparent)]
    Board(#[from] BoardError),
    /// The club's place in its league.
    #[error(transparent)]
    Place(#[from] PlaceError),
    /// An offer chosen past its queue's records (upstream reads past them).
    #[error("job offer {0} past its queue's records")]
    Offer(usize),
    /// The season shown past the seasons' records.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// A job offer's club's number.
fn team_of(offer: &[u8; JOB_OFFER_LEN]) -> u16 {
    u16::from_le_bytes([offer[0], offer[1]])
}

/// A job offer's funds.
fn amount_of(offer: &[u8; JOB_OFFER_LEN]) -> u32 {
    u32::from_le_bytes(offer[AMOUNT_AT..AMOUNT_END].try_into().expect("a word"))
}

/// `queue`'s count and its records.
fn queue_mut(state: &mut CareerState, queue: Queue) -> (&mut u16, &mut Vec<[u8; JOB_OFFER_LEN]>) {
    match queue {
        Queue::New => (
            &mut state.scalars.num_new_job_offers,
            &mut state.markets.new_job_offers,
        ),
        Queue::Shown => (
            &mut state.scalars.num_job_offers,
            &mut state.markets.job_offers,
        ),
    }
}

/// `queue`'s offers counted.
fn offers(state: &CareerState, queue: Queue) -> Result<&[[u8; JOB_OFFER_LEN]], JobOfferError> {
    let (count, records) = match queue {
        Queue::New => (
            state.scalars.num_new_job_offers,
            &state.markets.new_job_offers,
        ),
        Queue::Shown => (state.scalars.num_job_offers, &state.markets.job_offers),
    };
    records
        .get(..usize::from(count))
        .ok_or(JobOfferError::Count(count))
}

/// Whether `queue` holds an offer of club `team` (`IsNewJobOffer`, `IsOldJobOffer`).
///
/// # Errors
///
/// [`JobOfferError::Count`] when the queue counts past its records.
pub fn holds(state: &CareerState, queue: Queue, team: u16) -> Result<bool, JobOfferError> {
    Ok(offers(state, queue)?
        .iter()
        .any(|offer| team_of(offer) == team))
}

/// `queue`'s offers in their order, each its club's number and its funds (none: withdrawn).
///
/// # Errors
///
/// [`JobOfferError::Count`] when the queue counts past its records.
pub fn listed(state: &CareerState, queue: Queue) -> Result<Vec<(u16, u32)>, JobOfferError> {
    Ok(offers(state, queue)?
        .iter()
        .map(|offer| (team_of(offer), amount_of(offer)))
        .collect())
}

/// A new offer of club `team` with `funds` first in the new queue (`AddJobOffer`), none past the
/// params' capacity: the others moved on, its name unset (its record's other bytes the first's
/// before).
///
/// # Errors
///
/// [`JobOfferError::Count`] when the queue would run past its records; the state is left.
pub fn add_new(
    state: &mut CareerState,
    params: &CareerParams,
    (team, funds): (u16, u32),
) -> Result<(), JobOfferError> {
    let count = state.scalars.num_new_job_offers;
    if count >= params.unsigned(UnsignedKnob::JobOffersCapacity) {
        return Ok(());
    }
    let (counted, records) = queue_mut(state, Queue::New);
    let used = usize::from(count);
    if used >= records.len() {
        return Err(JobOfferError::Count(count));
    }
    records.copy_within(..used, 1);
    let first = &mut records[0];
    first[..NAME_AT].copy_from_slice(&team.to_le_bytes());
    first[AMOUNT_AT..AMOUNT_END].copy_from_slice(&funds.to_le_bytes());
    first[NAME_AT] = UNSET;
    *counted = count + 1;
    Ok(())
}

/// `queue`'s first offer of club `team` removed (`RemoveJobOffer`, `JobOffers_RemoveOffer`): the
/// later ones moved back (the last record left as it was).
///
/// # Errors
///
/// [`JobOfferError::Count`] when the queue counts past its records; the state is left.
pub fn remove(state: &mut CareerState, queue: Queue, team: u16) -> Result<(), JobOfferError> {
    let Some(at) = offers(state, queue)?
        .iter()
        .position(|offer| team_of(offer) == team)
    else {
        return Ok(());
    };
    let (counted, records) = queue_mut(state, queue);
    let used = usize::from(*counted);
    records.copy_within(at + 1..used, at);
    *counted -= 1;
    Ok(())
}

/// Offer `ordinal` of `queue` accepted (`AcceptJobOffer`, the menu's choice: a new offer by its
/// place, else a shown one): its club and its funds the accepted, both queues emptied, the
/// season shown's record marked accepted unless its manager was sacked (a status below zero).
///
/// # Errors
///
/// [`JobOfferError::Offer`] past the queue's records, [`JobOfferError::State`] past the
/// seasons'; the state is left.
pub fn accept(
    state: &mut CareerState,
    (queue, ordinal): (Queue, usize),
) -> Result<(), JobOfferError> {
    let records = match queue {
        Queue::New => &state.markets.new_job_offers,
        Queue::Shown => &state.markets.job_offers,
    };
    let offer = *records.get(ordinal).ok_or(JobOfferError::Offer(ordinal))?;
    let status = state.current_season()?.manager_status;
    let scalars = &mut state.scalars;
    scalars.team_no_offer_accepted = team_of(&offer);
    scalars.team_funds_accepted = amount_of(&offer).cast_signed();
    scalars.num_new_job_offers = 0;
    scalars.num_job_offers = 0;
    if status >= 0 {
        state.current_season_mut()?.manager_status = ACCEPTED;
    }
    Ok(())
}

/// The new offers withdrawn now and then (`JobOffers_MaybeExpireSomeNewOffers`, when the params
/// let them be): from the last, each by a draw below 32 of the second generator, its funds none.
///
/// # Errors
///
/// [`JobOfferError::Count`] when the queue counts past its records; the state is left.
pub fn maybe_withdraw(
    state: &mut CareerState,
    params: &CareerParams,
    rng: &mut Rng,
) -> Result<(), JobOfferError> {
    let count = offers(state, Queue::New)?.len();
    if count == 0 || params.unsigned(UnsignedKnob::JobOfferExpiry) == 0 {
        return Ok(());
    }
    for at in (0..count).rev() {
        if rng.rand2() < WITHDRAWN {
            state.markets.new_job_offers[at][AMOUNT_AT..AMOUNT_END].fill(0);
        }
    }
    Ok(())
}

/// The new offers' unset names given (`JobOffers_FillMissingNewOfferTeamNames`): from the last,
/// each club's team read (`GetTeamPointer`), its name's bytes up to its 0 or 17 then a 0.
///
/// # Errors
///
/// [`JobOfferError::Count`], a team read's; the state is left.
pub fn fill_names<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
) -> Result<(), JobOfferError> {
    let mut next = state.clone();
    let count = offers(&next, Queue::New)?.len();
    for at in (0..count).rev() {
        let offer = next.markets.new_job_offers[at];
        if offer[NAME_AT] != UNSET {
            continue;
        }
        let held = team_pointer(&mut next, reader, team_of(&offer))?;
        let record = next.held_record(held).expect("the team read");
        let name = &record[TEAM_NAME_AT..TEAM_NAME_AT + TEAM_NAME_LEN];
        let len = name
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(TEAM_NAME_LEN);
        let name = name[..len].to_vec();
        let target = &mut next.markets.new_job_offers[at][NAME_AT..];
        target[..len].copy_from_slice(&name);
        target[len] = 0;
    }
    *state = next;
    Ok(())
}

/// The withdrawn offers removed (`JobOffers_RemoveExpiredOffers`): the shown ones', then the new
/// ones', each queue from its last place, each of no funds by its club's first offer
/// ([`remove`]).
///
/// # Errors
///
/// [`JobOfferError::Count`]; the state is left.
pub fn remove_withdrawn(state: &mut CareerState) -> Result<(), JobOfferError> {
    let mut next = state.clone();
    for queue in [Queue::Shown, Queue::New] {
        // Faithful to the original: each place's record read as it lies, past the offers a
        // removal left.
        for at in (0..offers(&next, queue)?.len()).rev() {
            let (_, records) = queue_mut(&mut next, queue);
            let offer = records[at];
            if amount_of(&offer) == 0 {
                remove(&mut next, queue, team_of(&offer))?;
            }
        }
    }
    *state = next;
    Ok(())
}

/// Club `team`'s new offer made a shown one of `funds` (`JobOffers_ConvertNewOfferToOffer`): its
/// name kept, it out of the new queue ([`remove`]); last in the shown queue (none past the
/// params' capacity), its name's bytes to their 0 over the record's.
///
/// # Errors
///
/// [`JobOfferError::NotOffered`] without a new offer of the club, [`JobOfferError::Name`] when
/// its name runs past its record, [`JobOfferError::Count`]; the state is left.
pub fn show(
    state: &mut CareerState,
    params: &CareerParams,
    (team, funds): (u16, u32),
) -> Result<(), JobOfferError> {
    let mut next = state.clone();
    let offer = *offers(&next, Queue::New)?
        .iter()
        .find(|offer| team_of(offer) == team)
        .ok_or(JobOfferError::NotOffered(team))?;
    let name = &offer[NAME_AT..];
    let end = name
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(JobOfferError::Name)?;
    let name = name[..=end].to_vec();
    remove(&mut next, Queue::New, team)?;
    let count = next.scalars.num_job_offers;
    if count < params.unsigned(UnsignedKnob::JobOffersCapacity) {
        let (counted, records) = queue_mut(&mut next, Queue::Shown);
        let record = records
            .get_mut(usize::from(count))
            .ok_or(JobOfferError::Count(count))?;
        record[..NAME_AT].copy_from_slice(&team.to_le_bytes());
        record[AMOUNT_AT..AMOUNT_END].copy_from_slice(&funds.to_le_bytes());
        record[NAME_AT..NAME_AT + name.len()].copy_from_slice(&name);
        *counted = count + 1;
    }
    *state = next;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use openswos_career_save_resource::SeasonInformation;

    use super::*;
    use crate::match_stats::Game;
    use crate::roster::tests::{career, fixed, numbering};
    use openswos_competition::team_pool::TeamPools;
    use openswos_sim::RECORD_LEN;

    /// Clubs offering jobs: the shared career's selected team, two others.
    const SELECTED: u16 = 0x0A02;

    /// See [`SELECTED`].
    const OTHER: u16 = 0x0A05;

    /// See [`SELECTED`].
    const THIRD: u16 = 0x0A06;

    /// A world without files, amending none.
    struct NoFiles;

    impl TeamFiles for NoFiles {
        fn records(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// An offer of club `team` named `name` with `funds`.
    pub(crate) fn offer(team: u16, name: &[u8], funds: u32) -> [u8; JOB_OFFER_LEN] {
        let mut offer = [0; JOB_OFFER_LEN];
        offer[..NAME_AT].copy_from_slice(&team.to_le_bytes());
        offer[NAME_AT..NAME_AT + name.len()].copy_from_slice(name);
        offer[AMOUNT_AT..AMOUNT_END].copy_from_slice(&funds.to_le_bytes());
        offer
    }

    /// The shared career with `new` and `shown` offers.
    pub(crate) fn with_offers(
        new: &[[u8; JOB_OFFER_LEN]],
        shown: &[[u8; JOB_OFFER_LEN]],
    ) -> CareerState {
        let mut state = career();
        state.markets.new_job_offers[..new.len()].copy_from_slice(new);
        state.markets.job_offers[..shown.len()].copy_from_slice(shown);
        state.scalars.num_new_job_offers = u16::try_from(new.len()).expect("few");
        state.scalars.num_job_offers = u16::try_from(shown.len()).expect("few");
        state
    }

    #[test]
    fn a_new_offer_goes_first_its_name_unset_none_past_the_capacity() {
        let mut state = with_offers(&[offer(OTHER, b"OTHER\0", 7)], &[]);
        let params = CareerParams::default();
        add_new(&mut state, &params, (THIRD, 9)).expect("added");
        let new = &state.markets.new_job_offers;
        assert_eq!(
            (team_of(&new[0]), amount_of(&new[0]), new[0][NAME_AT]),
            (THIRD, 9, UNSET)
        );
        assert_eq!(team_of(&new[1]), OTHER);
        assert_eq!(holds(&state, Queue::New, OTHER), Ok(true));
        assert_eq!(holds(&state, Queue::Shown, OTHER), Ok(false));
        state.scalars.num_new_job_offers = 5;
        let full = state.clone();
        add_new(&mut state, &params, (SELECTED, 1)).expect("none past the capacity");
        assert_eq!(state, full);
        state.scalars.num_new_job_offers = 4;
        state.markets.new_job_offers.truncate(4);
        assert_eq!(
            add_new(&mut state, &params, (SELECTED, 1)),
            Err(JobOfferError::Count(4))
        );
    }

    #[test]
    fn the_offers_are_listed_in_their_order_none_past_the_count() {
        let state = with_offers(
            &[offer(OTHER, b"A\0", 7), offer(THIRD, b"B\0", 0)],
            &[offer(SELECTED, b"C\0", u32::MAX)],
        );
        assert_eq!(listed(&state, Queue::New), Ok(vec![(OTHER, 7), (THIRD, 0)]));
        assert_eq!(listed(&state, Queue::Shown), Ok(vec![(SELECTED, u32::MAX)]));
        let mut past = state;
        past.scalars.num_job_offers = 9;
        past.markets.job_offers.truncate(5);
        assert_eq!(listed(&past, Queue::Shown), Err(JobOfferError::Count(9)));
    }

    #[test]
    fn an_offer_removed_moves_the_later_back_the_last_record_left() {
        let offers = [
            offer(OTHER, b"A\0", 1),
            offer(THIRD, b"B\0", 2),
            offer(SELECTED, b"C\0", 3),
        ];
        let mut state = with_offers(&[], &offers);
        remove(&mut state, Queue::Shown, OTHER).expect("removed");
        assert_eq!(state.scalars.num_job_offers, 2);
        let shown = &state.markets.job_offers;
        assert_eq!(
            (team_of(&shown[0]), team_of(&shown[1]), team_of(&shown[2])),
            (THIRD, SELECTED, SELECTED)
        );
    }

    #[test]
    fn new_offers_are_withdrawn_by_the_draw_when_the_params_let_them() {
        let offers = [offer(OTHER, b"A\0", 1), offer(THIRD, b"B\0", 2)];
        let mut state = with_offers(&offers, &[]);
        maybe_withdraw(&mut state, &CareerParams::default(), &mut fixed(0)).expect("drawn");
        assert_eq!(amount_of(&state.markets.new_job_offers[1]), 0);
        let mut kept = with_offers(&offers, &[]);
        maybe_withdraw(&mut kept, &CareerParams::default(), &mut fixed(0x20)).expect("drawn");
        assert_eq!(amount_of(&kept.markets.new_job_offers[0]), 1);
        // Without funds: removed from both queues.
        remove_withdrawn(&mut state).expect("removed");
        assert_eq!(state.scalars.num_new_job_offers, 0);
    }

    #[test]
    fn a_new_offer_shown_keeps_its_name_last_in_the_shown_queue() {
        let mut state = with_offers(
            &[offer(OTHER, b"OTHER FC\0", 7)],
            &[offer(THIRD, b"B\0", 2)],
        );
        let params = CareerParams::default();
        show(&mut state, &params, (OTHER, 11)).expect("shown");
        assert_eq!(
            (
                state.scalars.num_new_job_offers,
                state.scalars.num_job_offers
            ),
            (0, 2)
        );
        let shown = state.markets.job_offers[1];
        assert_eq!((team_of(&shown), amount_of(&shown)), (OTHER, 11));
        assert_eq!(shown[NAME_AT..NAME_AT + 9], *b"OTHER FC\0");
        assert_eq!(
            show(&mut state, &params, (OTHER, 1)),
            Err(JobOfferError::NotOffered(OTHER))
        );
        let mut endless = with_offers(&[[b'X'; JOB_OFFER_LEN]], &[]);
        let team = u16::from_le_bytes(*b"XX");
        assert_eq!(
            show(&mut endless, &params, (team, 1)),
            Err(JobOfferError::Name)
        );
    }

    #[test]
    fn an_unset_name_is_its_club_s() {
        let mut state = with_offers(&[offer(SELECTED, &[UNSET], 3)], &[]);
        state.teams.selected[0][TEAM_NAME_AT..TEAM_NAME_AT + 4].copy_from_slice(b"ABC\0");
        let numbering = numbering(false);
        let reader = TeamReader {
            files: &NoFiles,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        };
        fill_names(&mut state, &reader).expect("named");
        assert_eq!(
            state.markets.new_job_offers[0][NAME_AT..NAME_AT + 4],
            *b"ABC\0"
        );
    }

    #[test]
    fn an_accepted_offer_empties_the_queues_and_marks_the_season() {
        let mut state = with_offers(&[offer(OTHER, b"OTHER\0", 7)], &[offer(THIRD, b"T\0", 9)]);
        state.seasons = vec![SeasonInformation::default(); 2].into();
        state.scalars.current_season_showing = 1;
        accept(&mut state, (Queue::Shown, 0)).expect("accepted");
        let scalars = &state.scalars;
        assert_eq!(
            (scalars.team_no_offer_accepted, scalars.team_funds_accepted),
            (THIRD, 9)
        );
        assert_eq!((scalars.num_new_job_offers, scalars.num_job_offers), (0, 0));
        assert_eq!(state.seasons[1].manager_status, ACCEPTED);
        let mut sacked = with_offers(&[offer(OTHER, b"OTHER\0", 7)], &[]);
        sacked.seasons = vec![SeasonInformation {
            manager_status: -1,
            ..SeasonInformation::default()
        }]
        .into();
        accept(&mut sacked, (Queue::New, 0)).expect("accepted");
        assert_eq!(sacked.scalars.team_no_offer_accepted, OTHER);
        assert_eq!(sacked.seasons[0].manager_status, -1);
        let past = sacked.markets.new_job_offers.len();
        assert_eq!(
            accept(&mut sacked, (Queue::New, past)),
            Err(JobOfferError::Offer(past))
        );
        sacked.scalars.current_season_showing = 1;
        let before = sacked.clone();
        assert_eq!(
            accept(&mut sacked, (Queue::New, 0)),
            Err(JobOfferError::State(CareerStateError::SeasonPast(1)))
        );
        assert_eq!(sacked, before);
    }
}
