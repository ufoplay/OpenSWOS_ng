//! `openswos_core::career::form` against upstream's src/career_status.c: a random career club (its
//! records' forms now and then a trialist's or a reserve's, in form or not, its prices mostly
//! within the steps; its form modifiers, wages, line-up and players random; a national team's
//! manager now and then), random world facts of each record's wage (the oracle's stubs), the
//! first generator at a random state: a player's form after a match
//! (`Career_UpdateSinglePlayerPostMatchStats`), any record his line-up fields and any modifier;
//! and the line-up's (`Career_ApplyPostMatchPlayerStatModsIfCareerTeam`, the club or another
//! team), its line-up an order of the records and its stand-ins its bench's, as a match's are
//! (each player's form changed once): the career, its wages and the generator after alike. Cases
//! ours refuses (a record past the club's, a wage past its tables or its divisor zero: upstream
//! reads or writes past them, or divides by zero) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::form::{FormError, club_after_match, update_after_match};
use openswos_core::career::params::CareerParams;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::wages::{ClubWages, WageError, WageFacts, update_wage};
use openswos_core::sim::{
    CAREER_LINE_UP, CAREER_RECORD_LEN, NONE, PLAYER_LEN, SimError, line_up_form,
};
use openswos_oracle::Oracle;
use openswos_oracle::career;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;

/// A player record's offsets: his position and face, his price, his form.
const FACE: usize = 26;

/// See [`FACE`].
const PRICE: usize = 32;

/// See [`FACE`].
const FORM: usize = 37;

/// The first player's record in the club's.
const FIRST: usize = 76;

/// The line-up's places a match's form changes.
const ELEVEN: usize = 11;

/// A trialist's and a reserve's form bytes.
const TRIAL_FORMS: [u8; 2] = [0x9B, 0x9A];

/// The club's record: its forms now and then a trialist's or a reserve's, its prices mostly
/// within the steps.
fn club() -> impl Strategy<Value = Vec<u8>> {
    (
        prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN),
        prop::collection::vec((prop_oneof![30 => 0..50u8, 1 => any::<u8>()], prop_oneof![2 => any::<u8>(), 1 => prop::sample::select(TRIAL_FORMS.to_vec()), 1 => 90..128u8], any::<bool>()), CAREER_LINE_UP),
    )
        .prop_map(|(mut club, players)| {
            for (slot, (price, form, in_form)) in players.into_iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN;
                club[at + PRICE] = price;
                club[at + FORM] = form;
                club[at + FACE] = (club[at + FACE] & !1) | u8::from(in_form);
            }
            club
        })
}

/// The career's club state.
fn scalars() -> impl Strategy<Value = CareerScalars> {
    let places = u8::try_from(CAREER_LINE_UP).expect("32");
    (
        (
            prop::bool::weighted(0.2),
            prop::collection::vec(any::<u8>(), CAREER_LINE_UP),
        ),
        (
            prop::collection::vec(prop_oneof![-5000..5000i32, any::<i32>()], CAREER_LINE_UP),
            prop::collection::vec(
                prop_oneof![60 => 0..places, 1 => any::<u8>()],
                CAREER_LINE_UP,
            ),
        ),
        (
            prop_oneof![30 => 0..=u16::from(places), 1 => any::<u16>()],
            prop_oneof![30 => 1..=u16::MAX, 1 => Just(0)],
        ),
    )
        .prop_map(
            |((national, modifiers), (wages, line_up), (players, divisor))| CareerScalars {
                is_national_selector: u16::from(national),
                player_form_modifiers: modifiers,
                weekly_wage_by_player_index: wages,
                current_match_players: line_up,
                career_num_players: players,
                wage_scaling_divisor: divisor,
                sel_team_number: 0xFF01,
                ..CareerScalars::default()
            },
        )
}

/// Each record's world facts.
fn facts() -> impl Strategy<Value = [career::WageFacts; CAREER_LINE_UP]> {
    let fact = (
        prop::bool::weighted(0.2),
        prop_oneof![4 => Just(0u8), 1 => 0..4u8],
    );
    prop::collection::vec(fact, CAREER_LINE_UP).prop_map(|facts| {
        let facts: Vec<career::WageFacts> = facts
            .into_iter()
            .map(|(own_extra, call_up)| career::WageFacts { own_extra, call_up })
            .collect();
        facts.try_into().expect("a fact a record")
    })
}

/// Whether ours refuses for a reason upstream reads or writes past, or divides by zero for.
fn legitimate(error: FormError, state: &CareerState) -> bool {
    match error {
        FormError::Form(SimError::RecordPastTeam(slot)) => slot >= CAREER_LINE_UP,
        FormError::Form(_) => false,
        FormError::Wage(WageError::Price { price, .. }) => price >= 50,
        FormError::Wage(WageError::Divisor) => state.scalars.wage_scaling_divisor == 0,
        FormError::Wage(WageError::Players(players)) => usize::from(players) > CAREER_LINE_UP,
        FormError::Wage(WageError::LineUp { record, .. }) => usize::from(record) >= CAREER_LINE_UP,
        FormError::Wage(WageError::Player(slot)) => slot >= CAREER_LINE_UP,
        FormError::Wage(
            WageError::Entries(_) | WageError::ShownModifier(_) | WageError::State(_),
        )
        | FormError::State(_) => false,
    }
}

/// The wages of the records of `facts`.
struct Wages<'a> {
    params: &'a CareerParams,
    facts: [career::WageFacts; CAREER_LINE_UP],
}

impl ClubWages for Wages<'_> {
    fn reckon(&self, state: &mut CareerState, slot: usize) -> Result<(), WageError> {
        let career::WageFacts { own_extra, call_up } = self.facts[slot];
        let facts = WageFacts {
            own_extra,
            match_call_up: call_up == 1,
        };
        update_wage(state, self.params, slot, facts)
    }
}

/// A match's line-up and stand-ins: an order of the 32 records, some of its first eleven with a
/// stand-in each of its own from its bench.
fn match_line_up() -> impl Strategy<Value = ([u8; CAREER_LINE_UP], [u8; CAREER_LINE_UP])> {
    let places = u8::try_from(CAREER_LINE_UP).expect("32");
    (
        Just((0..places).collect::<Vec<_>>()).prop_shuffle(),
        prop::collection::vec(any::<bool>(), ELEVEN),
    )
        .prop_map(|(order, replaced)| {
            let mut stand_ins = [NONE; CAREER_LINE_UP];
            for (place, _) in replaced
                .iter()
                .enumerate()
                .filter(|&(_, &replaced)| replaced)
            {
                stand_ins[usize::from(order[place])] = order[ELEVEN + place];
            }
            (order.try_into().expect("32 places"), stand_ins)
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn the_club_s_form_after_a_match_is_upstream_s(
        (scalars, club, facts) in (scalars(), club(), facts()),
        slot in prop_oneof![20 => 0..32u16, 1 => 0..40u16],
        (match_line_up, of_club) in (prop::option::of(match_line_up()), prop::bool::weighted(0.9)),
        rand in any::<(u8, u8, u8)>(),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        let mut scalars = scalars;
        if let Some((order, _)) = match_line_up {
            scalars.current_match_players = order.to_vec();
        }
        let drawn = CareerState { scalars, club: Box::new(club), season: SeasonTotals::default(), markets: Markets::default(), teams: Teams::default(), contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        oracle.set_wage_facts(facts);
        let (seed, xor_index, xor_key) = rand;
        oracle.set_rand_state(RandState { seed, xor_index, xor_key });
        let mut rng = Rng::default();
        rng.primary = Generator { seed, xor_index, xor_key };
        let params = CareerParams::default();
        let wages = Wages { params: &params, facts };
        let mut ours = state.clone();
        let outcome = match match_line_up {
            None => update_after_match(&mut ours, &wages, usize::from(slot), &mut rng),
            // A national team's manager's and another team's: none, as the simulation asks.
            Some(_) if !of_club || ours.scalars.is_national_selector != 0 => Ok(()),
            Some((_, stand_ins)) => ours.club_team().map_err(FormError::from).and_then(|mut club| {
                line_up_form(&mut club, &stand_ins, &mut rng)?;
                club_after_match(&mut ours, &club, &wages)
            }),
        };
        if let Err(error) = outcome {
            prop_assert!(legitimate(error, &state), "refused: {}", error);
            return Ok(());
        }
        let stand_ins = match_line_up.map(|(_, stand_ins)| stand_ins);
        prop_assert_eq!(oracle.career_form(slot, stand_ins, of_club), Ok(()));
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
        let after = oracle.rand_state();
        prop_assert_eq!((after.seed, after.xor_index, after.xor_key), (rng.primary.seed, rng.primary.xor_index, rng.primary.xor_key), "the first generator");
    }
}
