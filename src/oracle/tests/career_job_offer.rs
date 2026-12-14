//! `openswos_core::career::job_offers::generate` against upstream's src/job_offers.c
//! `Career_MaybeGenerateJobOffer`: a random career (its league's slot a random competition of
//! the club's, `slot_harness`, the stubbed loader giving its teams' records; its selected teams
//! those records, most of the club's country, the transfer market's of others; its queues; its
//! seasons, its sacking, its national calls, its board's confidence and history, its reputation,
//! a national team's manager now and then, the phase and its bias; a team file of the national
//! teams' country for a sacked national manager), random params of the job offers' knobs (their
//! defaults mostly), both generators random, a season's game now and then, upstream's national
//! teams and hiring seasons, the golden careers' national coach's switch now and then (its offer
//! made or not): each halt, the career, the generators and the switch after alike. Cases ours
//! refuses (a slot past its image, a league of one team, a wage divisor of none, a season past the
//! hiring masks, a team drawn past those held, a price past the value indices, a file or a team the
//! world has none of: upstream reads or shifts past them, divides by zero or loads a file of its
//! own) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod slot_harness;
mod squad_names;

use std::sync::OnceLock;

use career_harness::{load, read};
use openswos_career_params_json_resource::CareerParamsJsonFormat;
use openswos_career_save_resource::CareerScalars;
use openswos_common::{Importer, TeamFileNumber};
use openswos_core::career::board::{BoardError, confidence_score};
use openswos_core::career::job_offers::JobOfferError;
use openswos_core::career::job_offers::generate::{JobWorld, TestNationalJob, maybe_offer};
use openswos_core::career::match_stats::Game;
use openswos_core::career::national::NationalTeam;
use openswos_core::career::params::CareerParams;
use openswos_core::career::state::{
    CareerState, Contests, JOB_OFFER_LEN, Markets, ORIGINAL_JOB_OFFERS, SeasonTotals, Teams,
};
use openswos_core::career::team_file::{TeamFileError, TeamFiles, TeamReader};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league_phase::PhaseContests;
use openswos_core::competition::place::{PlaceError, Searched, Zones, find_team};
use openswos_core::competition::slot::SlotBuffer;
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_core::world::TEAM_FILES;
use openswos_oracle::Oracle;
use openswos_oracle::career::NationalSwitch;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use slot_harness::{drawn, loaded, record, searched};
use std::path::PathBuf;

/// The countries the career's teams are of (the club's first), whose clubs outside their
/// leagues upstream is asked of.
const COUNTRIES: [u8; 4] = [0x0A, 0x0B, 0x08, 0x14];

/// A team record's division's offset.
const LEAGUE_AT: usize = 25;

/// A job offer's record's offsets: its name, its funds.
const NAME_AT: usize = 2;

/// See [`NAME_AT`].
const AMOUNT_AT: usize = 20;

/// None (no offer accepted, no national call).
const NONE: u16 = u16::MAX;

/// The divisions a club's record may name (a byte's).
const DIVISIONS: usize = 256;

/// Upstream's clubs outside their countries' leagues, by country (of [`COUNTRIES`]) and division.
static OUTSIDE: OnceLock<Vec<bool>> = OnceLock::new();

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

/// A team's record of one of [`COUNTRIES`] (the club's mostly when `home`), a random ordinal,
/// its division small.
fn team(home: bool) -> impl Strategy<Value = [u8; RECORD_LEN]> {
    let country = if home {
        prop_oneof![4 => Just(COUNTRIES[0]), 1 => prop::sample::select(COUNTRIES.to_vec())].boxed()
    } else {
        prop::sample::select(COUNTRIES[1..].to_vec()).boxed()
    };
    (record(), country, any::<u8>(), 0..5u8).prop_map(|(mut record, country, ordinal, league)| {
        record[0] = country;
        record[1] = ordinal;
        record[LEAGUE_AT] = league;
        record
    })
}

/// A queue of job offers: its records (the original's 5), its count.
fn queue() -> impl Strategy<Value = (Vec<[u8; JOB_OFFER_LEN]>, u16)> {
    (
        prop::collection::vec(
            (
                prop::collection::vec(any::<u8>(), JOB_OFFER_LEN),
                any::<u16>(),
                1..=u32::MAX,
            ),
            ORIGINAL_JOB_OFFERS,
        ),
        prop_oneof![3 => Just(0u16), 2 => 1..=2u16, 1 => 3..=5u16],
    )
        .prop_map(|(records, count)| {
            let records = records
                .into_iter()
                .map(|(bytes, team, funds)| {
                    let mut offer: [u8; JOB_OFFER_LEN] = bytes.try_into().expect("a record");
                    offer[..NAME_AT].copy_from_slice(&team.to_le_bytes());
                    offer[AMOUNT_AT..AMOUNT_AT + 4].copy_from_slice(&funds.to_le_bytes());
                    offer
                })
                .collect();
            (records, count)
        })
}

/// Random params of the job offers' knobs, their defaults mostly.
fn params() -> impl Strategy<Value = Vec<u8>> {
    (
        (
            prop_oneof![3 => Just(0u16), 1 => 1..20u16],
            0..=1u16,
            prop_oneof![3 => Just(0u16), 1 => Just(1)],
            0..=1u16,
        ),
        (
            prop_oneof![1 => Just(42u16), 2 => 128..256u16],
            prop_oneof![3 => Just((100u16, 75u16)), 1 => (50..200u16, 10..100u16), 1 => (100..200u16, 75..100u16)],
        ),
        (
            prop_oneof![2 => Just(0u16), 1 => 0..256u16],
            prop_oneof![2 => Just(0u16), 1 => 128..256u16],
            prop_oneof![3 => Just(0u16), 1 => 0..256u16],
        ),
        (5..=20u16, 5..=5u16),
    )
        .prop_map(
            |(
                (first, stop, gate, own),
                (pass, (high, low)),
                (clubs, national, abroad),
                (seasons, capacity),
            )| {
                format!(
                    "{{\"job_offer_first_week\": {first}, \"job_offer_stop_season7\": {stop}, \
                 \"job_offer_phase_gate\": {gate}, \"job_offer_own_national\": {own}, \
                 \"job_offer_pass\": {pass}, \"job_offer_rep_high_pct\": {high}, \
                 \"job_offer_rep_low_pct\": {low}, \"job_offer_selector_clubs\": {clubs}, \
                 \"job_offer_national_chance\": {national}, \"job_offer_abroad_chance\": {abroad}, \
                 \"num_seasons\": {seasons}, \"job_offers_capacity\": {capacity}}}"
                )
                .into_bytes()
            },
        )
}

/// The folder the oracle's params file is put in.
fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("career_job_offer")
}

/// The career's job offers' scalars: its standing, its board, its calls, its season.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    (
        (
            prop_oneof![10 => Just(NONE), 1 => any::<u16>()],
            0..=8u16,
            prop::bool::weighted(0.2),
            prop::bool::weighted(0.3),
            0..=8u16,
        ),
        (
            any::<u8>(),
            any::<u8>(),
            prop_oneof![10 => 1..8u16, 1 => Just(0u16)],
            prop::bool::weighted(0.2),
            prop_oneof![2 => -50..250i16, 1 => any::<i16>()],
        ),
        (
            prop::array::uniform4(prop_oneof![-100..100i16, any::<i16>()]),
            prop_oneof![10 => 0..30u16, 1 => any::<u16>()],
            // A reputation past a word's sign bit now and then (its window's widening at once
            // to none).
            (
                prop_oneof![6 => 0..60u16, 1 => any::<u16>(), 1 => 0x8000..=u16::MAX],
                prop_oneof![4 => 0..60u16, 1 => any::<u16>(), 2 => 0xC000..=u16::MAX],
            ),
            0..4u16,
        ),
    )
        .prop_map(
            |(
                (accepted, completed, sacked, selector, season),
                (phase, bias, divisor, same, score),
                (history, expected, (sacked_reputation, selector_reputation), division),
            )| CareerScalars {
                team_no_offer_accepted: accepted,
                career_seasons_completed: completed,
                youre_sacked: u16::from(sacked),
                is_national_selector: u16::from(selector),
                current_season_showing: season,
                view_random_phase: phase,
                career_job_offer_phase_bias: bias,
                wage_scaling_divisor: divisor,
                same_national_call_flag: u16::from(same),
                board_confidence_score: score.cast_unsigned(),
                board_confidence_history: history
                    .iter()
                    .map(|&season| season.cast_unsigned())
                    .collect(),
                expected_league_rank_index: expected,
                sacked_reputation_score: sacked_reputation,
                national_selector_reputation_points: selector_reputation,
                current_division_index: division,
                current_match_players: (0..32).collect(),
                ..CareerScalars::default()
            },
        )
}

/// Whether ours refuses for a reason upstream reads or shifts past, divides by zero or loads a
/// file of its own for.
fn legitimate(error: JobOfferError, wild: bool) -> bool {
    match error {
        JobOfferError::Divisor
        | JobOfferError::Season(_)
        | JobOfferError::Team(_)
        | JobOfferError::Value(_)
        | JobOfferError::Count(_) => true,
        JobOfferError::Teams
        | JobOfferError::Board(BoardError::Teams | BoardError::Place(PlaceError::PastImage))
        | JobOfferError::Place(PlaceError::PastImage) => wild,
        JobOfferError::TeamFile(TeamFileError::NoFile(_) | TeamFileError::NotInFile(_)) => true,
        JobOfferError::Name
        | JobOfferError::NotOffered(_)
        | JobOfferError::Slot(_)
        | JobOfferError::TeamFile(_)
        | JobOfferError::Board(_)
        | JobOfferError::Place(_)
        | JobOfferError::Offer(_)
        | JobOfferError::State(_) => false,
    }
}

/// Upstream's halt ours refuses for, if any: a place's, the board's place's.
fn halt_of(error: JobOfferError) -> Option<u16> {
    match error {
        JobOfferError::Place(PlaceError::Halt(code))
        | JobOfferError::Board(BoardError::Place(PlaceError::Halt(code))) => Some(code),
        JobOfferError::Count(_)
        | JobOfferError::Name
        | JobOfferError::NotOffered(_)
        | JobOfferError::TeamFile(_)
        | JobOfferError::Divisor
        | JobOfferError::Season(_)
        | JobOfferError::Slot(_)
        | JobOfferError::Teams
        | JobOfferError::Team(_)
        | JobOfferError::Value(_)
        | JobOfferError::Board(_)
        | JobOfferError::Place(_)
        | JobOfferError::Offer(_)
        | JobOfferError::State(_) => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn a_job_offer_is_made_as_upstream_s(
        (scalars, club, (league, at)) in (scalars(), prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN), (drawn(), 0..24usize)),
        (records, homes, tmd, filed) in (
            prop::collection::vec(team(true), slot_harness::MOST_TEAMS),
            prop::collection::vec(any::<bool>(), slot_harness::MOST_TEAMS),
            prop::collection::vec(prop_oneof![3 => team(false), 1 => team(true)], 0..4),
            prop::collection::vec(team(true), 1..4),
        ),
        ((new_records, new_count), (shown_records, shown_count), call) in (queue(), queue(), prop::option::weighted(0.5, any::<prop::sample::Index>())),
        (text, season, weeks, (rand, rand2), file_code) in (params(), prop::bool::weighted(0.1), 0..40u16, any::<((u8, u8, u8), (u8, u8, u8))>(), prop::sample::select(COUNTRIES.to_vec())),
        switch in prop_oneof![6 => Just(NationalSwitch::Off), 1 => Just(NationalSwitch::Waiting), 1 => Just(NationalSwitch::Offered)],
    ) {
        let mut oracle = Oracle::lock();
        oracle.set_national_switch(switch);
        let test = match switch {
            NationalSwitch::Off | NationalSwitch::Waiting => TestNationalJob::default(),
            NationalSwitch::Offered => TestNationalJob::made(),
        };
        let fields = oracle.career_scalar_fields();
        let outside = OUTSIDE.get_or_init(|| {
            COUNTRIES.iter().flat_map(|&country| (0..=u8::MAX).map(move |league| (country, league))).map(|(country, league)| oracle.outside_league(country, league)).collect()
        });
        let (national, (picks, _), hiring) = oracle.national_jobs();
        let national: Vec<NationalTeam> = national.into_iter().map(|(team, nationality, club_file, skill)| NationalTeam { team, nationality, club_file, skill }).collect();
        let numbering = squad_names::WORLD.team_numbering().clone();
        let bases = (0..TEAM_FILES).map(|file| numbering.base(TeamFileNumber(u8::try_from(file).expect("a file")))).collect();
        let world = vec![(file_code, filed)];
        oracle.set_world_team_files(world.clone(), bases);
        // The club, its league's slot holding it; the league's teams the stubbed loader gives.
        let club_number = u16::from_be_bytes([COUNTRIES[0], 1]);
        let mut league = league;
        let place = at % league.numbers.len();
        league.numbers[place] = club_number.to_be_bytes();
        let (slot, _, _, _) = searched(&league, false);
        let teams: Vec<([u8; 2], [u8; RECORD_LEN])> = league
            .numbers
            .iter()
            .copied()
            .filter(|&number| number != club_number.to_be_bytes())
            .zip(records)
            .zip(homes)
            .map(|((number, mut record), home)| {
                // A selected team's own number: of the club's country now and then.
                if !home {
                    record[0] = COUNTRIES[usize::from(number[0]) % COUNTRIES.len()];
                }
                (number, record)
            })
            .collect();
        let mut scalars = scalars;
        scalars.sel_team_number = club_number;
        scalars.primary_competition_context = slot.image().to_vec();
        scalars.num_selected_teams_inner = u16::try_from(teams.len()).expect("few");
        scalars.tmd_team_count = u16::try_from(tmd.len()).expect("few");
        scalars.num_new_job_offers = new_count;
        scalars.num_job_offers = shown_count;
        scalars.national_team_file_code = file_code;
        scalars.last_nationality_call = call.map_or(NONE, |at| national[at.index(usize::from(picks).min(national.len()))].team);
        let mut club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        club[..2].copy_from_slice(&club_number.to_be_bytes());
        let selected: Vec<[u8; RECORD_LEN]> = teams.iter().map(|(_, record)| *record).collect();
        let markets = Markets { new_job_offers: new_records, job_offers: shown_records, ..Markets::default() };
        let drawn_state = CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals { weeks_deducted: weeks, ..SeasonTotals::default() },
            markets,
            teams: Teams { selected: selected.into(), tmd: tmd.into(), ..Teams::default() },
            contests: Contests::default(), seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        let ((seed, xor_index, xor_key), (seed2, xor_index2, xor_key2)) = (rand, rand2);
        oracle.set_rand_state(RandState { seed, xor_index, xor_key });
        oracle.set_rand2_state(RandState { seed: seed2, xor_index: xor_index2, xor_key: xor_key2 });
        let _ = oracle.load_career_params(&folder(), &text);
        let params = CareerParams::of(Some(&CareerParamsJsonFormat::import(&text).expect("params")));
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let prices = |number: u16| Some(loaded(&teams, number));
        let primary = SlotBuffer::from_image(slot.image());
        let job_world = JobWorld {
            national: &national,
            picks,
            hiring,
            outside_league: |country: u8, division: u8| {
                let at = COUNTRIES.iter().position(|&known| known == country).expect("a known country");
                outside[at * DIVISIONS + usize::from(division)]
            },
            confidence: |state: &CareerState| {
                let mut split = SplitState::default();
                confidence_score(state, Zones { splits: &[], state: &mut split, phases: &PhaseContests::none() }, &prices)
            },
            place: |_: &CareerState, team: u16| {
                let mut split = SplitState::default();
                let zones = Zones { splits: &[], state: &mut split, phases: &PhaseContests::none() };
                find_team(Searched::Slot(&primary), team, (false, false), Some(zones), &prices).map(|found| found.place)
            },
            test_national: (switch != NationalSwitch::Off).then_some(&test),
        };
        let files = Files(world);
        let game = if season { Game::Season } else { Game::Career };
        let reader = TeamReader { files: &files, numbering: &numbering, game, auto_advance: false };
        let mut rng = Rng::default();
        rng.primary = Generator { seed, xor_index, xor_key };
        rng.secondary = Generator { seed: seed2, xor_index: xor_index2, xor_key: xor_key2 };
        let mut ours = state.clone();
        match maybe_offer(&mut ours, (&params, &reader), &job_world, &mut rng) {
            Ok(()) => {}
            Err(error) if halt_of(error).is_some() => {
                prop_assert_eq!(oracle.career_job_offer(&teams, season), Err(halt_of(error).expect("a halt")), "the halt");
                return Ok(());
            }
            Err(error) => {
                prop_assert!(legitimate(error, league.wild), "refused: {}", error);
                return Ok(());
            }
        }
        prop_assert_eq!(oracle.career_job_offer(&teams, season), Ok(()), "no halt");
        let Generator { seed, xor_index, xor_key } = rng.primary;
        prop_assert_eq!(oracle.rand_state(), RandState { seed, xor_index, xor_key }, "the first generator");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        prop_assert_eq!(oracle.rand2_state(), RandState { seed, xor_index, xor_key }, "the second generator");
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(oracle.national_switch() == NationalSwitch::Offered, test.offered(), "the national offer made");
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
