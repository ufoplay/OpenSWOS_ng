//! The career save's continental cups' sections (M8 #6k3b; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `conti_holders`, `conti_edition`): ours'
//! writer against upstream's over the same holders and edition, ours' loader against upstream's
//! of the same sections in upstream's save.
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::{CareerSaveFormat, ContiEdition as SavedEdition, ContiHolders};
use openswos_common::{Exporter, Importer};
use openswos_core::career::conti_season::ContiSeason;
use openswos_core::career::save::conti::{conti, load_conti};
use openswos_core::competition::conti::{
    EDITION_ENTRANTS, EDITION_MARK, EditionEntrant, EditionResult, EntrantPlace, HOLDERS_MARK,
    RESULTS, SeenClub,
};
use openswos_oracle::Oracle;
use openswos_oracle::conti::{ContiClub, ContiEdition};
use openswos_oracle::conti_save::ContiParts;
use proptest::collection::vec;
use proptest::prelude::*;

/// The cases each property runs: each a whole save written or loaded.
const CASES: u32 = 64;

/// The cups (`CT_NCUP`).
const CUPS: usize = 16;

/// An entrant's strength's largest (12 bits).
const STRENGTH: u16 = 0x0FFF;

/// An entrant's slot's largest (4 bits).
const SLOT: u8 = 0x0F;

/// Our season's holders and edition as upstream's.
fn parts(season: &ContiSeason) -> ContiParts {
    let holders = &season.conti.holders;
    let edition = &season.conti.edition;
    ContiParts {
        holders_mark: holders.mark,
        season: holders.season,
        hold: holders
            .hold
            .iter()
            .map(|club| ContiClub {
                id: club.id,
                assoc: club.association,
                strength: club.strength,
                points: club.points,
            })
            .collect(),
        edition: ContiEdition {
            mark: edition.mark,
            seed: edition.seed,
            mgr: edition.manager,
            nf: edition.results_count,
            pad: edition.rules,
            f: edition
                .results
                .map(|result| [result.cup, result.round, result.value]),
            e: edition
                .entrants
                .iter()
                .map(|entrant| (entrant.id, entrant.place.byte(), entrant.strength_word()))
                .collect(),
        },
        main_cup: season.main_cup,
    }
}

/// A mark: its own now and then, else anything.
fn mark(own: u16) -> impl Strategy<Value = u16> {
    prop_oneof![Just(own), any::<u16>()]
}

/// A club held.
fn club() -> impl Strategy<Value = SeenClub> {
    (any::<u16>(), any::<u8>(), any::<[u32; 2]>()).prop_map(
        |(id, association, [strength, points])| SeenClub {
            id,
            association,
            strength,
            points,
        },
    )
}

/// An edition's entrant.
fn entrant() -> impl Strategy<Value = EditionEntrant> {
    (any::<u16>(), any::<u8>(), 0..=STRENGTH, 0..=SLOT).prop_map(|(id, place, strength, slot)| {
        EditionEntrant {
            id,
            place: EntrantPlace::of_byte(place),
            strength,
            slot,
        }
    })
}

/// Our continental season: its holders and edition anything.
fn season() -> impl Strategy<Value = ContiSeason> {
    (
        (mark(HOLDERS_MARK), any::<u16>(), vec(club(), CUPS)),
        (
            mark(EDITION_MARK),
            any::<u32>(),
            any::<u16>(),
            any::<[u8; 3]>(),
            vec(any::<[u8; 3]>(), RESULTS),
            vec(entrant(), 0..=EDITION_ENTRANTS),
        ),
    )
        .prop_map(
            |(
                (holders_mark, holders_season, hold),
                (edition_mark, seed, manager, [results_count, rules, main_cup], results, entrants),
            )| {
                let mut season = ContiSeason::new();
                let holders = &mut season.conti.holders;
                holders.mark = holders_mark;
                holders.season = holders_season;
                holders.hold.copy_from_slice(&hold);
                let edition = &mut season.conti.edition;
                edition.mark = edition_mark;
                edition.seed = seed;
                edition.manager = manager;
                edition.results_count = results_count;
                edition.rules = rules;
                for (kept, [cup, round, value]) in edition.results.iter_mut().zip(results) {
                    *kept = EditionResult { cup, round, value };
                }
                edition.entrants = entrants;
                season.main_cup = main_cup;
                season
            },
        )
}

/// A holders' section: its holders past their storage now and then.
fn holders_section() -> impl Strategy<Value = ContiHolders> {
    (any::<[u16; 2]>(), vec(any::<[u32; 4]>(), 0..=CUPS + 2)).prop_map(
        |([mark, season], holders)| ContiHolders {
            mark,
            season,
            holders,
        },
    )
}

/// An edition's section: its lists past their storage now and then, its flags absent now and
/// then.
fn edition_section() -> impl Strategy<Value = SavedEdition> {
    (
        any::<[u16; 2]>(),
        any::<u32>(),
        any::<[u8; 2]>(),
        proptest::option::of(any::<u8>()),
        vec(any::<[u16; 3]>(), 0..=EDITION_ENTRANTS + 3),
        vec(any::<[u16; 3]>(), 0..=RESULTS + 2),
    )
        .prop_map(
            |([mark, manager_club], seed, [results_count, main_cup], flags, entrants, results)| {
                SavedEdition {
                    mark,
                    seed,
                    manager_club,
                    results_count,
                    main_cup,
                    flags,
                    entrants,
                    results,
                }
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    #[test]
    fn ours_saves_the_continental_cups_as_upstream(season in season()) {
        let mut oracle = Oracle::lock();
        let bytes = oracle.write_conti_save(&parts(&season)).expect("written");
        let save = CareerSaveFormat::import(&bytes).expect("a career save");
        prop_assert_eq!(
            (save.conti_holders, save.conti_edition),
            conti(&season).unzip()
        );
    }

    #[test]
    fn ours_loads_the_continental_cups_as_upstream(
        holders in proptest::option::of(holders_section()),
        edition in proptest::option::of(edition_section()),
    ) {
        let mut oracle = Oracle::lock();
        let written = oracle.write_career_save().expect("written");
        let mut save = CareerSaveFormat::import(&written).expect("a career save");
        save.conti_holders = holders.clone();
        save.conti_edition = edition.clone();
        let bytes = CareerSaveFormat::export(&save).expect("written back");
        let (result, theirs) = oracle.load_conti_save(&bytes).expect("loaded");
        prop_assert_eq!(result, 0, "upstream's load");
        let ours = load_conti(holders.as_ref(), edition.as_ref());
        prop_assert_eq!(theirs, parts(&ours));
    }
}
