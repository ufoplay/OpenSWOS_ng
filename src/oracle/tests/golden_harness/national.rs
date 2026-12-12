//! A golden national coach's steps at the hubs (upstream's autopilot, src/career_autopilot.c,
//! under `SWOS_TEST_NATIONAL_JOB`): his nation's offer considered in the season
//! (`national_offer`), accepted at its end (`at_hub`; a sacked manager's first offer too), his
//! squad called up (`national_callups`), on both sides, compared.

use openswos_core::career::autopilot::{OfferRow, national_call_ups, offer_row, take_offer};
use openswos_core::career::job_offers::{self, JobOfferError, Queue};
use openswos_core::career::state::CareerState;
use openswos_core::career::team_file::team_pointer;
use openswos_oracle::career::{JobOfferCall, TeamLookup};

use super::career::autopiloted;
use super::*;

/// The menu's choice of no new offer (`_jobOfferOrdinal` `0xFFFF`).
const NO_NEW_OFFER: u16 = u16::MAX;

/// Upstream's `outcome` of case `id`: its value, or its halt failing the case.
fn upstream<T>(id: &str, outcome: Result<T, u16>) -> T {
    outcome.unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"))
}

/// Ours `played` compared with upstream's career in world `world`, case `id`.
fn compared((oracle, world): (&mut Oracle, &World), id: &str, played: &Played) {
    compare_career_in(
        (oracle, world),
        id,
        (played.state.clone(), &played.rng, played.entrants.clone()),
    );
}

/// Case `id`'s offers considered at the season's hub (`national_offer`: JOB OFFERS, whose
/// screen fills the new offers' names; each new offer's row it can fire in turn, its screen
/// reading its club, CONSIDER; then EXIT, the withdrawn ones removed) on both sides (ours
/// `carried`, its setting `setting`), compared: ours after.
pub fn considered(
    oracle: &mut Oracle,
    (golden, setting): (&Golden, &Setting),
    (carried, id): (&Played, &str),
) -> Played {
    let params = CareerParams::default();
    let mut rows = Vec::new();
    let (outcome, after) = play_continued_in(
        (oracle, &golden.world),
        setting,
        carried,
        autopiloted,
        |ours| consider_on_ours(ours, &params, &mut rows),
    );
    outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
    assert!(!rows.is_empty(), "{id}: an offer considered");
    upstream(id, oracle.career_job_offers(JobOfferCall::FillNames, false));
    for OfferRow { team, funds, .. } in rows {
        upstream(
            id,
            oracle.career_team_lookup(TeamLookup::Pointer(team), (false, false)),
        );
        upstream(
            id,
            oracle.career_job_offers(JobOfferCall::Show(team, funds), false),
        );
    }
    upstream(
        id,
        oracle.career_job_offers(JobOfferCall::RemoveWithdrawn, false),
    );
    compared((oracle, &golden.world), id, &after);
    after
}

/// Ours' offers considered (see [`considered`]), the rows fired told `rows`.
fn consider_on_ours(
    ours: &mut Ours<'_, '_>,
    params: &CareerParams,
    rows: &mut Vec<OfferRow>,
) -> Result<(), JobOfferError> {
    let reader = ours.play.reader;
    job_offers::fill_names(&mut ours.state, reader)?;
    while let Some(row) = offer_row(&ours.state, false)? {
        team_pointer(&mut ours.state, reader, row.team)?;
        job_offers::show(&mut ours.state, params, (row.team, row.funds))?;
        rows.push(row);
    }
    job_offers::remove_withdrawn(&mut ours.state)
}

/// Which offer is accepted at a season's end's hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taking {
    /// The national team's (`SWOS_TEST_NATIONAL_JOB`).
    National,
    /// The first the autopilot can fire, a sacked manager's ([`take_offer`]).
    First,
}

/// Case `id`'s offer `taking` accepted at the season's end's hub (`at_hub`: JOB OFFERS,
/// whose screen fills the new offers' names; the offer's row, its screen reading its club;
/// ACCEPT) on both sides (ours `carried`, its setting `setting`), compared: ours after.
///
/// Upstream's autopilot fires the screen's first row ([`offer_row`]), in its golden run the
/// national team's offer alone; in the lockstep (its clock pinned, its draws others) clubs'
/// offers come after it, new ones whose rows come first: the national team's is the one taken.
pub fn accepted(
    oracle: &mut Oracle,
    (golden, setting): (&Golden, &Setting),
    (carried, id): (&Played, &str),
    taking: Taking,
) -> Played {
    let mut taken = None;
    let (outcome, after) = play_continued_in(
        (oracle, &golden.world),
        setting,
        carried,
        autopiloted,
        |ours| accept_on_ours(ours, taking, &mut taken),
    );
    outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
    let row = taken.unwrap_or_else(|| panic!("{id}: an offer to accept"));
    upstream(id, oracle.career_job_offers(JobOfferCall::FillNames, false));
    upstream(
        id,
        oracle.career_team_lookup(TeamLookup::Pointer(row.team), (false, false)),
    );
    let ordinal = u16::try_from(row.ordinal).expect("an offer's place");
    let choice = match row.queue {
        Queue::New => (Some(ordinal), NO_NEW_OFFER),
        Queue::Shown => (None, ordinal),
    };
    upstream(id, oracle.accept_job_offer(choice));
    compared((oracle, &golden.world), id, &after);
    after
}

/// Ours' offer accepted (see [`accepted`]), the row fired told `taken`.
fn accept_on_ours(
    ours: &mut Ours<'_, '_>,
    taking: Taking,
    taken: &mut Option<OfferRow>,
) -> Result<(), JobOfferError> {
    let reader = ours.play.reader;
    if taking == Taking::First {
        *taken = take_offer(&mut ours.state, reader)?;
        return Ok(());
    }
    job_offers::fill_names(&mut ours.state, reader)?;
    let Some(row) = national_row(&ours.state)? else {
        return Ok(());
    };
    team_pointer(&mut ours.state, reader, row.team)?;
    job_offers::accept(&mut ours.state, (row.queue, row.ordinal))?;
    *taken = Some(row);
    Ok(())
}

/// The national team's offer's row (`_lastNationalityCall`'s, not withdrawn): a new offer's
/// before a shown one's.
fn national_row(state: &CareerState) -> Result<Option<OfferRow>, JobOfferError> {
    let national = state.scalars.last_nationality_call;
    for queue in [Queue::New, Queue::Shown] {
        let offers = job_offers::listed(state, queue)?;
        let found = offers
            .iter()
            .enumerate()
            .find(|&(_, &(team, funds))| team == national && funds != 0);
        if let Some((ordinal, &(team, funds))) = found {
            return Ok(Some(OfferRow {
                queue,
                ordinal,
                team,
                funds,
            }));
        }
    }
    Ok(None)
}

/// Case `id`'s national squad called up at the season's hub (`national_callups`, the session's
/// tactics upstream's) on both sides (ours `carried`, its setting `setting`, its world
/// `golden`'s), compared: ours after, and whether it called some up.
pub fn called_up(
    oracle: &mut Oracle,
    (golden, setting): (&Golden, &Setting),
    (carried, id): (&Played, &str),
) -> (Played, bool) {
    let tactics = core_tactics(&oracle.compiled_tactics());
    let (outcome, after) = play_continued_in(
        (oracle, &golden.world),
        setting,
        carried,
        autopiloted,
        |ours| national_call_ups(&mut ours.state, (ours.play.reader, &golden.world), &tactics),
    );
    let added = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}")) > 0;
    assert_eq!(
        upstream(id, oracle.national_call_ups()),
        added,
        "{id}: some called up"
    );
    compared((oracle, &golden.world), id, &after);
    (after, added)
}
