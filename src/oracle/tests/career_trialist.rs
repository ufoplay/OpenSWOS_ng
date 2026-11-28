//! `openswos_core::career::trialist` against upstream's src/transfer_market.c: a random career
//! (its selected and transfer market's teams mostly of the club's country, their players' names
//! one to three words, now and then long, a removed player's or led by a space; the club's
//! records random, its players' prices mostly within the steps; the menus' current team now and
//! then the club, its buffer the one upstream's `GetPlayer` writes the trialist in), the second
//! generator at a random state: the club's player made a trialist
//! (`Career_GenerateTrialistForTeamPlayer`) or one of his own club
//! (`Career_ConvertPlayerToTrialistFromName`, the club its team): the career and the generator
//! after alike. World 1996-97's numbering (no second files: upstream's `World_FileCountry`).
//! Cases ours refuses (no players to price by, no selected team of the club's country, no name
//! made: upstream divides by zero or draws for ever) are left out.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_core::career::state::{CareerState, Markets, SeasonTotals, Teams};
use openswos_core::career::trialist::{TrialistError, convert_to_trialist, generate_trialist};
use openswos_core::sim::{CAREER_RECORD_LEN, PLAYER_LEN, RECORD_LEN};
use openswos_core::world::World;
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_test_utils::world_1996_97_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use proptest::prelude::*;
use std::sync::LazyLock;

/// The club's country, and another.
const COUNTRY: u8 = 0x0A;

/// See [`COUNTRY`].
const OTHER: u8 = 0x0B;

/// A player record's offsets: his name, its bytes (its end's 0 among them), his price.
const NAME_AT: usize = 3;

/// See [`NAME_AT`].
const NAME_LEN: usize = 23;

/// See [`NAME_AT`].
const PRICE_AT: usize = 32;

/// The first player's record in a team's.
const FIRST: usize = 76;

/// A `WORLD.ini` for the committed package (its fingerprint not read here).
const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

/// World 1996-97, from its committed package.
static WORLD: LazyLock<World> = LazyLock::new(|| {
    let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    files
        .insert("WORLD.ini", WORLD_INI.as_bytes().to_vec())
        .expect("a safe path");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    World::from_package(&opened.package).expect("a valid world")
});

/// A name: one to three words of two to six capitals (now and then of up to eleven, or past a
/// name's bytes), now and then a removed player's mark or a leading space; its bytes at most a
/// name's.
fn name() -> impl Strategy<Value = Vec<u8>> {
    let word = prop_oneof![8 => 2..=6usize, 2 => 7..=11usize, 1 => 21..=26usize]
        .prop_flat_map(|letters| prop::collection::vec(b'A'..=b'Z', letters));
    (
        prop::collection::vec(word, 1..=3),
        prop_oneof![18 => Just(None), 1 => Just(Some(b'*')), 1 => Just(Some(b' '))],
    )
        .prop_map(|(words, lead)| {
            let mut name = words.join(&b' ');
            if let Some(lead) = lead {
                name.insert(0, lead);
            }
            name.truncate(NAME_LEN - 1);
            name
        })
}

/// A team's record: its country, its players' names.
fn team(country: impl Strategy<Value = u8>) -> impl Strategy<Value = [u8; RECORD_LEN]> {
    (
        prop::collection::vec(any::<u8>(), RECORD_LEN),
        country,
        any::<u8>(),
        prop::collection::vec(name(), 16),
    )
        .prop_map(|(bytes, country, ordinal, names)| {
            let mut record: [u8; RECORD_LEN] = bytes.try_into().expect("a record");
            record[0] = country;
            record[1] = ordinal;
            for (slot, name) in names.iter().enumerate() {
                let at = FIRST + slot * PLAYER_LEN + NAME_AT;
                record[at..at + NAME_LEN].fill(0);
                record[at..at + name.len()].copy_from_slice(name);
            }
            record
        })
}

/// A country: mostly the club's.
fn country() -> impl Strategy<Value = u8> {
    prop_oneof![4 => Just(COUNTRY), 1 => Just(OTHER)]
}

/// Whether ours refuses for a reason upstream divides by zero or draws for ever for (the counts
/// are the teams held: no draw is past them).
fn legitimate(error: TrialistError, state: &CareerState) -> bool {
    match error {
        TrialistError::NoPlayers => state.scalars.career_num_players == 0,
        TrialistError::NoCountryTeam => !state
            .teams
            .selected
            .iter()
            .any(|record| record[0] == COUNTRY),
        TrialistError::NoName => true,
        TrialistError::Team(_)
        | TrialistError::Name
        | TrialistError::Record(_)
        | TrialistError::State(_) => false,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_club_s_trialists_are_upstream_s(
        (selected, tmd) in (prop::collection::vec(team(country()), 1..8), prop::collection::vec(team(country()), 0..4)),
        (club, prices) in (prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN), prop::collection::vec(prop_oneof![10 => 0..50u8, 1 => any::<u8>()], 32)),
        (slot, players, convert) in (0..32u16, prop_oneof![10 => 1..=32u16, 1 => Just(0)], any::<bool>()),
        (rand2, current, shown) in (any::<(u8, u8, u8)>(), prop::collection::vec(any::<u8>(), CAREER_RECORD_LEN), prop_oneof![3 => Just(false), 1 => Just(true)]),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let mut club: [u8; CAREER_RECORD_LEN] = club.try_into().expect("the club's bytes");
        club[0] = COUNTRY;
        for (record, price) in prices.iter().enumerate() {
            club[FIRST + record * PLAYER_LEN + PRICE_AT] = *price;
        }
        let club_number = u16::from_be_bytes([COUNTRY, 1]);
        let scalars = CareerScalars {
            sel_team_number: club_number,
            current_team_number: if shown { club_number } else { u16::from_be_bytes([OTHER, 1]) },
            num_selected_teams_inner: u16::try_from(selected.len()).expect("few"),
            tmd_team_count: u16::try_from(tmd.len()).expect("few"),
            career_num_players: players,
            current_match_players: (0..32).collect(),
            ..CareerScalars::default()
        };
        let current = Box::new(current.try_into().expect("the current team's bytes"));
        let drawn = CareerState {
            scalars,
            club: Box::new(club),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams { selected, tmd, current },
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed, xor_index, xor_key });
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut rng = Rng::default();
        rng.secondary = Generator { seed, xor_index, xor_key };
        let mut ours = state.clone();
        let numbering = WORLD.team_numbering();
        let outcome = if convert {
            convert_to_trialist(&mut ours, numbering, usize::from(slot), &mut rng)
        } else {
            generate_trialist(&mut ours, numbering, usize::from(slot), &mut rng)
        };
        if let Err(error) = outcome {
            prop_assert!(legitimate(error, &state), "refused: {}", error);
            return Ok(());
        }
        prop_assert_eq!(oracle.career_trialist(slot, convert), Ok(()));
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
    }
}
