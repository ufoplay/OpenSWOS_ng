//! `openswos_core::career::european_entries` against upstream's src/career_eurocups.c
//! `Career_ProcessCompetitionForEuropeanCupQualification` and
//! `Career_DrawEuropeanCupTeamsAndCopyGrids`: a random qualification under way (each cup's
//! eligible countries, the country processed among them now and then; its list's entrants so
//! far, of other ordinals mostly), random qualified teams' records (their teams of a few countries
//! and ordinals, so that they repeat), their numbers (the records' mostly), the title holders (none
//! now and then, the records' teams mostly), the transfer market's pool (the cups' entrants so far,
//! now and then another team, now and then nearly full), a country (European mostly), the second
//! generator
//! random: each halt, the qualification, the holders, the generator and the career after alike.
//! Now and then in Europe 1984-85's knockouts (`WorldEurope_Active`: `qualify_knockouts` by its
//! places table's, the competition under way's teams random; `enter_own_holders`).
//! Cases ours refuses (a walk past the records, no entrant left, no entrant to swap: upstream
//! reads past them or walks or draws forever) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::europe::{CUPS, Qualification};
use openswos_core::career::european_entries::{
    Entrants, EntrantsError, EntrantsWorld, GRIDS, NONE, PRIMARY, SECONDARY, TMD_POOL,
    draw_holders, enter_own_holders, qualify_country, qualify_knockouts,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::career::EntrantsCall;
use openswos_oracle::rng::RandState;
use openswos_oracle::tables;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;

/// The countries the teams are of: European ones (England, Italy, Spain, Germany), Brazil.
const COUNTRIES: [u8; 5] = [0x0A, 0x0E, 0x14, 0x08, 0x2A];

/// The ordinals the teams are drawn among (few, so that they repeat).
const ORDINALS: u8 = 12;

/// The cups' contests (the career index's first three: the champions', the cup winners', the
/// UEFA Cup).
const CUP_CONTESTS: [u8; CUPS] = [0, 1, 2];

/// A team of [`COUNTRIES`], a small ordinal.
fn team() -> impl Strategy<Value = u16> {
    (prop::sample::select(COUNTRIES.to_vec()), 0..ORDINALS)
        .prop_map(|(country, ordinal)| u16::from_be_bytes([country, ordinal]))
}

/// The ordinals past [`ORDINALS`] a cup's entrant so far is mostly of.
const LISTED_ORDINALS: std::ops::Range<u8> = ORDINALS..60;

/// A cup's entrant so far: mostly of no qualified record's ordinals, now and then of theirs.
fn listed_team() -> impl Strategy<Value = u16> {
    prop_oneof![
        4 => (prop::sample::select(COUNTRIES.to_vec()), LISTED_ORDINALS)
            .prop_map(|(country, ordinal)| u16::from_be_bytes([country, ordinal])),
        1 => team(),
    ]
}

/// A team's record: its bytes random, its number `team`.
fn record_of(bytes: &[u8], team: u16) -> [u8; RECORD_LEN] {
    let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
    record[..2].copy_from_slice(&team.to_be_bytes());
    record
}

/// Random records of random teams.
fn records(
    count: impl Into<prop::collection::SizeRange>,
) -> impl Strategy<Value = Vec<[u8; RECORD_LEN]>> {
    prop::collection::vec(
        (prop::collection::vec(any::<u8>(), RECORD_LEN), team()),
        count,
    )
    .prop_map(|records| {
        records
            .iter()
            .map(|(bytes, team)| record_of(bytes, *team))
            .collect()
    })
}

/// A number among the records' (`Some(place)`), else any team.
fn number(places: usize) -> impl Strategy<Value = Result<usize, u16>> {
    prop_oneof![4 => (0..places).prop_map(Ok), 1 => team().prop_map(Err)]
}

/// Whether ours refuses for a reason upstream reads past its records or walks or draws forever
/// for.
fn legitimate(error: EntrantsError) -> bool {
    match error {
        EntrantsError::PastRecords | EntrantsError::NoEntrant | EntrantsError::NoSwap => true,
        EntrantsError::Halt(_)
        | EntrantsError::List(_)
        | EntrantsError::Pool
        | EntrantsError::NotHeld(_)
        | EntrantsError::PastLeague
        | EntrantsError::Cup(_)
        | EntrantsError::Market(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_european_entrants_are_upstream_s(
        (country, draw, eligible) in (
            prop_oneof![8 => prop::sample::select(COUNTRIES[..4].to_vec()), 1 => Just(COUNTRIES[4])],
            prop::bool::weighted(0.3),
            prop::array::uniform3(prop::collection::vec(prop::option::weighted(0.6, prop::sample::select(COUNTRIES.to_vec())), 0..10)),
        ),
        (grids, primary, secondary, tertiary, holders) in (
            records(GRIDS),
            prop::array::uniform9(number(PRIMARY)),
            prop::array::uniform3(number(SECONDARY)),
            prop::option::weighted(0.5, number(1)),
            prop::array::uniform3(prop::option::weighted(0.6, prop_oneof![3 => (0..GRIDS).prop_map(Ok), 1 => team().prop_map(Err)])),
        ),
        (listed, pooled, full) in (
            prop::array::uniform3(prop::collection::vec(listed_team(), 0..6)),
            (prop::collection::vec(any::<u8>(), RECORD_LEN), prop::option::weighted(0.1, records(1))),
            prop::option::weighted(0.05, records(TMD_POOL - 3..=TMD_POOL)),
        ),
        (club, accepted, rand2) in (team(), prop::option::weighted(0.2, team()), any::<(u8, u8, u8)>()),
        knockouts in prop::option::weighted(0.3, -2_i16..20),
    ) {
        // Each country's continent, read before the oracle is held (its table's reader holds it).
        let european: Vec<bool> = (0..=u8::MAX)
            .map(|file| tables::country(file).expect("the oracle").is_some_and(|country| country.continent == 0))
            .collect();
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let numbering = squad_names::WORLD.team_numbering().clone();
        // The cups' lists so far, the rest of their copies' lists the templates'.
        let lengths = oracle.career_contest_list_lengths();
        let mut team_lists: Vec<Vec<u8>> = lengths.iter().map(|len| vec![0; len.unwrap_or_default()]).collect();
        let qualified: [u16; CUPS] = std::array::from_fn(|cup| u16::try_from(listed[cup].len()).expect("few"));
        for (cup, teams) in listed.iter().enumerate() {
            for (at, team) in teams.iter().enumerate() {
                team_lists[cup][at * 2..at * 2 + 2].copy_from_slice(&team.to_be_bytes());
            }
        }
        let eligible: [Vec<u8>; CUPS] = eligible.map(|countries| countries.into_iter().map(|byte| byte.unwrap_or(country)).collect());
        let at_record = |pick: Result<usize, u16>, base: usize| pick.map_or_else(|team| team, |at| u16::from_be_bytes([grids[base + at][0], grids[base + at][1]]));
        let mut grids_set = grids.clone();
        let holders: [u16; CUPS] = holders.map(|holder| holder.map_or(NONE, |pick| at_record(pick, 0)));
        // A holder's record its own mostly, as the cups' ends copy it.
        for (cup, &holder) in holders.iter().enumerate() {
            if holder != NONE && cup != usize::from(rand2.0 % 4) {
                grids_set[13 + cup][..2].copy_from_slice(&holder.to_be_bytes());
            }
        }
        let primary = primary.map(|pick| at_record(pick, 0));
        let secondary = secondary.map(|pick| at_record(pick, 9));
        let tertiary = tertiary.map_or(NONE, |pick| at_record(pick, 12));
        // The pool: the cups' entrants so far (each once), now and then another team.
        let (bytes, extra) = pooled;
        let mut pool: Vec<[u8; RECORD_LEN]> = Vec::new();
        for &team in listed.iter().flatten() {
            if !pool.iter().any(|record| record[..2] == team.to_be_bytes()) {
                pool.push(record_of(&bytes, team));
            }
        }
        pool.extend(extra.into_iter().flatten());
        let mut tmd = full.unwrap_or(pool);
        let count = u16::try_from(tmd.len()).expect("a count");
        tmd.resize(TMD_POOL, [0; RECORD_LEN]);
        let scalars = CareerScalars {
            sel_team_number: club,
            team_no_offer_accepted: accepted.unwrap_or(NONE),
            tmd_team_count: count,
            current_match_players: (0..32).collect(),
            ..CareerScalars::default()
        };
        let drawn_state = CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams { tmd: tmd.into(), ..Teams::default() },
            contests: Contests { team_lists: team_lists.into(), ..Contests::default() }, seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn_state).map_err(TestCaseError::fail)?;
        oracle.set_european_qualification(&(eligible.clone(), qualified));
        oracle.set_european_entrants(&(grids_set.clone(), primary, secondary, tertiary, holders));
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let world = EntrantsWorld {
            european: |file: u8| european[usize::from(file)],
            numbering: &numbering,
            cups: CUP_CONTESTS,
        };
        let mut ours = state.clone();
        ours.world.title_holders = holders;
        let mut qualification = Qualification { eligible, qualified };
        let mut entrants = Entrants { records: grids_set, primary, secondary, tertiary };
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let table = oracle.european_knockout_places();
        let (call, outcome) = match (knockouts, draw) {
            (Some(_), true) => (
                EntrantsCall::DrawKnockouts,
                enter_own_holders(&mut ours, (&mut qualification, &entrants), CUP_CONTESTS),
            ),
            (Some(teams), false) => {
                let places = table
                    .iter()
                    .find(|(listed, _)| *listed == country)
                    .map(|(_, places)| *places)
                    .filter(|_| european[usize::from(country)]);
                let outcome = places.map_or(Ok(()), |places| {
                    qualify_knockouts(&mut ours, (&mut qualification, &entrants), (&places, teams), CUP_CONTESTS)
                });
                (EntrantsCall::QualifyKnockouts(country, teams), outcome)
            }
            (None, true) => (EntrantsCall::Draw, draw_holders(&mut ours, (&qualification, &entrants), &world, &mut rng)),
            (None, false) => (
                EntrantsCall::Qualify(country),
                qualify_country(&mut ours, (&mut qualification, &mut entrants), country, &world),
            ),
        };
        let expected = match outcome {
            Ok(()) => Ok(()),
            Err(EntrantsError::Halt(code)) => Err(code),
            Err(error) => {
                prop_assert!(legitimate(error), "refused: {}", error);
                return Ok(());
            }
        };
        let ok = expected.is_ok();
        prop_assert_eq!(oracle.career_european_entrants(call), expected, "the halt");
        if ok {
            let Generator { seed, xor_index, xor_key } = rng.secondary;
            prop_assert_eq!(oracle.rand2_state(), RandState { seed, xor_index, xor_key }, "the second generator");
            prop_assert_eq!(oracle.european_qualification(), (qualification.eligible, qualification.qualified), "the qualification");
            let Entrants { records, primary, secondary, tertiary } = entrants;
            // The holders upstream's globals, apart from the career's buffer the read reads.
            let holders = std::mem::take(&mut ours.world.title_holders);
            prop_assert_eq!(oracle.european_entrants(), (records, primary, secondary, tertiary, holders), "the entrants");
            ours.scalars.seed_2 = seed;
            ours.scalars.rand_xor_index_2 = xor_index;
            ours.scalars.rand_xor_key_2 = xor_key;
            prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours, "the career after");
        }
    }
}
