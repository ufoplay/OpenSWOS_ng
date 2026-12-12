//! `openswos_core::career::job_offers` against upstream's src/job_offers.c: random queues of new
//! and shown job offers (their records a few clubs' (held, or only in a world file), their names
//! mostly a name or unset, now and then without an end; their funds mostly some, now and then
//! none; their counts mostly within their records), random params (the queues' capacity, whether
//! a new offer may be withdrawn), a season's game now and then, the second generator random; a
//! random call (whether a queue holds a club's offer, a new one added, one removed, the new ones
//! withdrawn now and then, their names given, the withdrawn ones removed, a new one shown): the
//! answer, the career and the generator after alike. Cases ours refuses (a queue counted past
//! its records, a name past its record, a club with no new offer to show, a team the world has
//! none of: upstream reads or writes past them, takes a stale name or loads a file of its own)
//! are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::{Importer, TeamFileNumber};
use openswos_core::career::job_offers::{
    JobOfferError, Queue, add_new, fill_names, holds, maybe_withdraw, remove, remove_withdrawn,
    show,
};
use openswos_core::career::match_stats::Game;
use openswos_core::career::params::CareerParams;
use openswos_core::career::state::{
    CareerState, Contests, JOB_OFFER_LEN, Markets, SeasonTotals, Teams,
};
use openswos_core::career::team_file::{TeamFileError, TeamFiles, TeamReader};
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_core::world::TEAM_FILES;
use openswos_oracle::Oracle;
use openswos_oracle::career::JobOfferCall;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use squad_names::{COUNTRY, WORLD, team};
use std::path::PathBuf;

/// A job offer's record's offsets: its name, its funds.
const NAME_AT: usize = 2;

/// See [`NAME_AT`].
const AMOUNT_AT: usize = 20;

/// A team record's name's offset and bytes.
const TEAM_NAME_AT: usize = 5;

/// See [`TEAM_NAME_AT`].
const TEAM_NAME_LEN: usize = 17;

/// An offer's name unset.
const UNSET: u8 = 0xFF;

/// The ordinals of the selected teams, of the world file's others.
const SELECTED: std::ops::Range<u8> = 2..6;

/// See [`SELECTED`].
const FILED: std::ops::Range<u8> = 0x20..0x24;

/// The records each queue holds at most.
const MOST_RECORDS: usize = 8;

/// A team of the club's country, its ordinal in `ordinals`, its name drawn (now and then of 17
/// letters, no end).
fn club(ordinals: std::ops::Range<u8>) -> impl Strategy<Value = [u8; RECORD_LEN]> {
    let name = prop_oneof![
        2 => prop::collection::vec(b'A'..=b'Z', 1..TEAM_NAME_LEN),
        1 => prop::collection::vec(b'A'..=b'Z', TEAM_NAME_LEN),
    ];
    (team(Just(COUNTRY)), ordinals, name).prop_map(|(mut record, ordinal, name)| {
        record[1] = ordinal;
        record[TEAM_NAME_AT..TEAM_NAME_AT + TEAM_NAME_LEN].fill(0);
        record[TEAM_NAME_AT..TEAM_NAME_AT + name.len()].copy_from_slice(&name);
        record
    })
}

/// A job offer of one of the clubs drawn: its name a name, unset, or without an end; its funds
/// mostly some.
fn offer() -> impl Strategy<Value = [u8; JOB_OFFER_LEN]> {
    (
        prop::collection::vec(any::<u8>(), JOB_OFFER_LEN),
        prop_oneof![2 => SELECTED, 2 => FILED, 1 => 0..u8::MAX],
        prop_oneof![
            3 => prop::collection::vec(b'A'..=b'Z', 0..=TEAM_NAME_LEN).prop_map(Some),
            2 => Just(None),
            1 => Just(Some(vec![b'X'; JOB_OFFER_LEN])),
        ],
        prop_oneof![4 => 1..=u32::MAX, 1 => Just(0u32)],
    )
        .prop_map(|(bytes, ordinal, name, funds)| {
            let mut offer: [u8; JOB_OFFER_LEN] = bytes.try_into().expect("a record");
            offer[..NAME_AT].copy_from_slice(&u16::from_be_bytes([COUNTRY, ordinal]).to_le_bytes());
            match name {
                Some(name) if name.len() <= TEAM_NAME_LEN => {
                    offer[NAME_AT..NAME_AT + name.len()].copy_from_slice(&name);
                    offer[NAME_AT + name.len()] = 0;
                }
                Some(_) => offer[NAME_AT..].fill(b'X'),
                None => offer[NAME_AT] = UNSET,
            }
            offer[AMOUNT_AT..AMOUNT_AT + 4].copy_from_slice(&funds.to_le_bytes());
            offer
        })
}

/// A queue: its records (5 to 8) and its count, mostly within them.
fn queue() -> impl Strategy<Value = (Vec<[u8; JOB_OFFER_LEN]>, u16)> {
    prop::collection::vec(offer(), 5..=MOST_RECORDS).prop_flat_map(|records| {
        let len = u16::try_from(records.len()).expect("few");
        (
            Just(records),
            prop_oneof![8 => 0..=len, 1 => len + 1..=len + 3],
        )
    })
}

/// A call, its club one of those drawn.
fn call() -> impl Strategy<Value = JobOfferCall> {
    let team = prop_oneof![2 => SELECTED, 2 => FILED, 1 => 0..u8::MAX]
        .prop_map(|ordinal| u16::from_be_bytes([COUNTRY, ordinal]));
    let funds = prop_oneof![3 => 1..=u32::MAX, 1 => Just(0u32)];
    prop_oneof![
        1 => (any::<bool>(), team.clone()).prop_map(|(new, team)| JobOfferCall::Holds(new, team)),
        2 => (team.clone(), funds.clone()).prop_map(|(team, funds)| JobOfferCall::Add(team, funds)),
        2 => (any::<bool>(), team.clone()).prop_map(|(new, team)| JobOfferCall::Remove(new, team)),
        2 => Just(JobOfferCall::MaybeWithdraw),
        2 => Just(JobOfferCall::FillNames),
        2 => Just(JobOfferCall::RemoveWithdrawn),
        3 => (team, funds).prop_map(|(team, funds)| JobOfferCall::Show(team, funds)),
    ]
}

/// Random params: the queues' capacity, whether a new offer may be withdrawn.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (5..=MOST_RECORDS + 1, 0..=1u16).prop_map(|(capacity, expiry)| {
        format!("{{\"job_offers_capacity\": {capacity}, \"job_offer_expiry\": {expiry}}}")
            .into_bytes()
    })
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_job_offers")
}

/// A world of the test's files, amending none.
struct Files(Vec<(u8, Vec<[u8; RECORD_LEN]>)>);

impl TeamFiles for Files {
    fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
        self.0
            .iter()
            .find(|(file, _)| *file == number)
            .map(|(_, records)| records.clone())
    }

    fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
}

/// Ours: `call` on `state`, as the oracle's answer (`Is…JobOffer`'s 0 found, 1 not).
fn ours(
    state: &mut CareerState,
    (params, reader): (&CareerParams, &TeamReader<'_, Files>),
    call: JobOfferCall,
    rng: &mut Rng,
) -> Result<Option<i16>, JobOfferError> {
    let queue = |new: bool| if new { Queue::New } else { Queue::Shown };
    match call {
        JobOfferCall::Holds(new, team) => {
            return holds(state, queue(new), team).map(|held| Some(i16::from(!held)));
        }
        JobOfferCall::Add(team, funds) => add_new(state, params, (team, funds))?,
        JobOfferCall::Remove(new, team) => remove(state, queue(new), team)?,
        JobOfferCall::MaybeWithdraw => maybe_withdraw(state, params, rng)?,
        JobOfferCall::FillNames => fill_names(state, reader)?,
        JobOfferCall::RemoveWithdrawn => remove_withdrawn(state)?,
        JobOfferCall::Show(team, funds) => show(state, params, (team, funds))?,
    }
    Ok(None)
}

/// Whether ours refuses for a reason upstream reads or writes past, takes a stale name or loads
/// a file of its own for.
fn legitimate(error: JobOfferError) -> bool {
    match error {
        JobOfferError::Count(_) | JobOfferError::Name | JobOfferError::NotOffered(_) => true,
        JobOfferError::TeamFile(TeamFileError::NoFile(_) | TeamFileError::NotInFile(_)) => true,
        JobOfferError::TeamFile(_)
        | JobOfferError::Divisor
        | JobOfferError::Season(_)
        | JobOfferError::Slot(_)
        | JobOfferError::Teams
        | JobOfferError::Team(_)
        | JobOfferError::Value(_)
        | JobOfferError::Board(_)
        | JobOfferError::Place(_)
        | JobOfferError::Offer(_)
        | JobOfferError::State(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_job_offers_queues_are_upstream_s(
        ((new_records, new_count), (shown_records, shown_count)) in (queue(), queue()),
        (selected, filed) in (
            prop::collection::vec(club(SELECTED), 1..4),
            prop::collection::vec(club(FILED), 1..4),
        ),
        (call, text, season, rand2) in (call(), params(), prop::bool::weighted(0.1), any::<(u8, u8, u8)>()),
        offered in prop::option::weighted(0.7, any::<prop::sample::Index>()),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let numbering = WORLD.team_numbering().clone();
        let bases = (0..TEAM_FILES).map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file")))).collect();
        let world = vec![(COUNTRY, selected.iter().chain(&filed).copied().collect::<Vec<_>>())];
        oracle.set_world_team_files(world.clone(), bases);
        let scalars = CareerScalars {
            sel_team_number: 0x0A01,
            num_new_job_offers: new_count,
            num_job_offers: shown_count,
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            current_match_players: (0..32).collect(),
            ..CareerScalars::default()
        };
        let markets = Markets { new_job_offers: new_records, job_offers: shown_records, ..Markets::default() };
        let drawn = CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets,
            teams: Teams { selected: selected.into(), ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        // The call's club mostly one its queue holds an offer of.
        let club_of = |new: bool, team: u16| {
            let records = if new { &state.markets.new_job_offers } else { &state.markets.job_offers };
            let count = usize::from(if new { state.scalars.num_new_job_offers } else { state.scalars.num_job_offers }).min(records.len());
            match (offered, count) {
                (Some(at), 1..) => u16::from_le_bytes([records[at.index(count)][0], records[at.index(count)][1]]),
                _ => team,
            }
        };
        let call = match call {
            JobOfferCall::Holds(new, team) => JobOfferCall::Holds(new, club_of(new, team)),
            JobOfferCall::Add(team, funds) => JobOfferCall::Add(club_of(true, team), funds),
            JobOfferCall::Remove(new, team) => JobOfferCall::Remove(new, club_of(new, team)),
            JobOfferCall::Show(team, funds) => JobOfferCall::Show(club_of(true, team), funds),
            JobOfferCall::MaybeWithdraw | JobOfferCall::FillNames | JobOfferCall::RemoveWithdrawn => call,
        };
        let files = Files(world);
        let game = if season { Game::Season } else { Game::Career };
        let reader = TeamReader { files: &files, numbering: &numbering, game, auto_advance: false };
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let mut ours_state = state.clone();
        let answer = match ours(&mut ours_state, (&params, &reader), call, &mut rng) {
            Ok(answer) => answer,
            Err(error) => {
                prop_assert!(legitimate(error), "refused: {}", error);
                prop_assert_eq!(ours_state, state, "left");
                return Ok(());
            }
        };
        prop_assert_eq!(oracle.career_job_offers(call, season), Ok(answer), "the answer");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        prop_assert_eq!(oracle.rand2_state(), RandState { seed, xor_index, xor_key }, "the second generator");
        ours_state.scalars.seed_2 = seed;
        ours_state.scalars.rand_xor_index_2 = xor_index;
        ours_state.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours_state);
    }
}
