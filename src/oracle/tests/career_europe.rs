//! `openswos_core::career::europe` against upstream's src/career_season.c
//! `Career_PrepareEuropeanCupQualificationState`: random seed groups (upstream's, each group in a
//! random order, its countries now and then the club's, now and then a list's end in the UEFA
//! Cup's), a random club (of a country European or not), a national team's manager now and then, a
//! job accepted now and then (of a national teams' file or a club's), the second generator random:
//! each cup's countries and clubs qualified alike, the seed groups' orders after and the generator
//! after alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod squad_names;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::europe::{
    EuropeWorld, EuropeanSeeds, Qualification, SeedGroup, prepare_qualification,
};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_oracle::tables;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;

/// The countries a club or a seed is drawn of: European ones (England, Italy, Spain, Germany),
/// others (Brazil, Japan).
const COUNTRIES: [u8; 6] = [0x0A, 0x0E, 0x14, 0x08, 0x2A, 0x3C];

/// The national teams' files (upstream's 0x50 to 0x55).
const NATIONAL: std::ops::RangeInclusive<u8> = 0x50..=0x55;

/// A list's end.
const END: u8 = 0xFF;

/// None (no job accepted).
const NONE: u16 = u16::MAX;

/// A team's number of one of [`COUNTRIES`] or a national teams' file, its ordinal random.
fn team() -> impl Strategy<Value = u16> {
    (
        prop_oneof![5 => prop::sample::select(COUNTRIES.to_vec()), 1 => NATIONAL],
        any::<u8>(),
    )
        .prop_map(|(file, ordinal)| u16::from_be_bytes([file, ordinal]))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_european_cups_qualification_is_upstream_s(
        (club, selector, accepted) in (team(), prop::bool::weighted(0.2), prop::option::weighted(0.2, team())),
        (orders, swaps, rand2) in (
            prop::collection::vec(any::<prop::sample::Index>(), 12),
            prop::collection::vec((any::<prop::sample::Index>(), prop_oneof![4 => prop::sample::select(COUNTRIES.to_vec()), 1 => Just(END)]), 0..6),
            any::<(u8, u8, u8)>(),
        ),
    ) {
        // Each country's continent, read before the oracle is held (its table's reader holds it).
        let european: Vec<bool> = (0..=u8::MAX)
            .map(|file| tables::country(file).expect("the oracle").is_some_and(|country| country.continent == 0))
            .collect();
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        // Upstream's seed groups, each rotated by a draw, a few of their countries changed.
        let upstream = oracle.european_seeds();
        let mut draws = orders.iter();
        let mut cups: [Vec<SeedGroup>; 3] = upstream.map(|groups| {
            groups
                .into_iter()
                .map(|(mut countries, take)| {
                    let turn = draws.next().map_or(0, |at| at.index(countries.len().max(1)));
                    countries.rotate_left(turn);
                    SeedGroup { countries, take }
                })
                .collect()
        });
        for (at, country) in swaps {
            let cup = at.index(3);
            let groups = &mut cups[cup];
            let group = at.index(groups.len());
            let place = at.index(groups[group].countries.len());
            // A list's end only in the UEFA Cup's groups, as upstream scans their bytes.
            let byte = if country == END && cup != 2 { COUNTRIES[0] } else { country };
            groups[group].countries[place] = byte;
        }
        let orders: [Vec<Vec<u8>>; 3] = cups.clone().map(|groups| groups.into_iter().map(|group| group.countries).collect());
        oracle.set_european_seeds(&orders);
        let scalars = CareerScalars {
            sel_team_number: club,
            is_national_selector: u16::from(selector),
            team_no_offer_accepted: accepted.unwrap_or(NONE),
            current_match_players: (0..32).collect(),
            ..CareerScalars::default()
        };
        let drawn = CareerState { scalars, club: Box::new([0; CAREER_RECORD_LEN]), season: SeasonTotals::default(), markets: Markets::default(), teams: Teams::default(), contests: Contests::default(), seasons: Vec::new().into(), world: Default::default() };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let numbering = squad_names::WORLD.team_numbering().clone();
        let world = EuropeWorld {
            national: |file: u8| NATIONAL.contains(&file),
            european: |file: u8| european[usize::from(file)],
            numbering: &numbering,
        };
        let mut seeds = EuropeanSeeds { cups };
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let Qualification { eligible, qualified } = prepare_qualification(&state, &mut seeds, &world, &mut rng);
        prop_assert_eq!(oracle.career_prepare_qualification(), Ok((eligible, qualified)), "each cup's countries");
        let after: [Vec<Vec<u8>>; 3] = seeds.cups.map(|groups| groups.into_iter().map(|group| group.countries).collect());
        let theirs: [Vec<Vec<u8>>; 3] = oracle.european_seeds().map(|groups| groups.into_iter().map(|(countries, _)| countries).collect());
        prop_assert_eq!(theirs, after, "the seed groups' orders");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        prop_assert_eq!(oracle.rand2_state(), RandState { seed, xor_index, xor_key }, "the second generator");
        let mut ours = state;
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours, "the career left");
    }
}
