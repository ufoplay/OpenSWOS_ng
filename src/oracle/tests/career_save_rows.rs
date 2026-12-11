//! The career save's calendar and record rows (M8 #6k3e; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `retired_rows`, `season_extra_lines`): ours'
//! writer against upstream's over the same rows added, ours' loader against upstream's of the
//! same sections in upstream's save.
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::{
    CareerSave, CareerSaveFormat, RetiredRow as SavedRow, SeasonExtraLine,
};
use openswos_common::{Exporter, Importer};
use openswos_core::career::retired_rows::RetiredRows;
use openswos_core::career::save::rows::{
    load_retired_rows, load_season_extra_lines, retired_rows, season_extra_lines,
};
use openswos_core::career::season_extra::{LINES, SeasonExtras};
use openswos_oracle::Oracle;
use openswos_oracle::first_season_cup::{EXTRA_SEASONS, ExtraLineRaw};
use openswos_oracle::rows_save::{ExtraAdd, RetiredAdd, RetiredRaw, RowsParts};
use openswos_save_json_resource::SaveString;
use proptest::collection::vec;
use proptest::prelude::*;

/// The cases each property runs: each a whole save written or loaded.
const CASES: u32 = 64;

/// The retired rows a case adds at most: past the list's 96 now and then.
const RETIRED_ADDS: usize = 110;

/// The seasons' lines a case adds at most.
const EXTRA_ADDS: usize = 12;

/// A name's longest a case holds (past upstream's buffer of 32).
const LONGEST_NAME: usize = 34;

/// The seasons a case's lines take, past the career's 40 now and then.
const SEASONS: u8 = 42;

/// A name: printable (upstream's loader refuses a save of a zero byte in a string, its writer
/// writes none), of any length up to past upstream's buffer.
fn name_bytes() -> impl Strategy<Value = Vec<u8>> {
    vec(0x20..=0x7Eu8, 0..=LONGEST_NAME)
}

/// The rows added: few keys, so a row is added twice now and then.
fn parts() -> impl Strategy<Value = RowsParts> {
    (
        vec(
            (
                0..5u8,
                0..3u8,
                0..12u8,
                name_bytes(),
                proptest::option::of(name_bytes()),
            ),
            0..=RETIRED_ADDS,
        ),
        vec(
            (0..SEASONS, name_bytes(), any::<i8>(), any::<bool>()),
            0..=EXTRA_ADDS,
        ),
    )
        .prop_map(|(retired, extras)| RowsParts {
            retired: retired
                .into_iter()
                .map(|(slot, season, key, long, short)| RetiredAdd {
                    slot,
                    season,
                    key,
                    long,
                    short,
                })
                .collect(),
            extras: extras
                .into_iter()
                .map(|(season, name, code, freeze)| ExtraAdd {
                    season: i32::from(season),
                    name,
                    code,
                    freeze,
                })
                .collect(),
        })
}

/// `parts`' rows added to ours.
fn ours(parts: &RowsParts) -> (RetiredRows, SeasonExtras) {
    let mut rows = RetiredRows::default();
    for row in &parts.retired {
        rows.add(
            (row.slot, row.season, row.key),
            &row.long,
            row.short.as_deref(),
        );
    }
    let mut extras = SeasonExtras::default();
    for line in &parts.extras {
        let season = usize::try_from(line.season).expect("a season");
        if line.freeze {
            extras.freeze(season, &line.name, line.code);
        } else {
            extras.add(season, &line.name, line.code);
        }
    }
    (rows, extras)
}

/// Our retired rows as upstream's.
fn retired_raw(rows: &RetiredRows) -> Vec<RetiredRaw> {
    rows.rows()
        .iter()
        .map(|row| RetiredRaw {
            slot: row.slot,
            season: row.season,
            key: row.key,
            long: row.long.clone(),
            short: row.short.clone(),
        })
        .collect()
}

/// Our seasons' lines as upstream's.
fn lines_raw(extras: &SeasonExtras) -> Vec<[ExtraLineRaw; LINES]> {
    (0..EXTRA_SEASONS)
        .map(|season| {
            std::array::from_fn(|index| {
                extras
                    .get(season, index)
                    .map_or_else(ExtraLineRaw::default, |line| ExtraLineRaw {
                        name: line.name.clone(),
                        code: line.code,
                        frozen: u8::from(line.frozen),
                    })
            })
        })
        .collect()
}

/// The sections a save holds.
type Sections = (Option<Vec<SavedRow>>, Option<Vec<SeasonExtraLine>>);

/// The sections of `save`.
fn sections_of(save: &CareerSave) -> Sections {
    (save.retired_rows.clone(), save.season_extra_lines.clone())
}

/// The sections, anything.
fn sections() -> impl Strategy<Value = Sections> {
    (
        proptest::option::of(vec(
            (0..5u8, 0..3u8, 0..12u8, name_bytes(), name_bytes()).prop_map(
                |(slot, season, key, long, short)| {
                    SavedRow(slot, season, key, SaveString(long), SaveString(short))
                },
            ),
            0..=RETIRED_ADDS,
        )),
        proptest::option::of(vec(
            (
                0..SEASONS,
                name_bytes(),
                any::<i8>(),
                proptest::option::of(prop_oneof![Just(0u8), Just(1u8), any::<u8>()]),
            )
                .prop_map(|(season, name, code, frozen)| SeasonExtraLine {
                    season,
                    name: SaveString(name),
                    code,
                    frozen,
                }),
            0..=EXTRA_ADDS,
        )),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    #[test]
    fn ours_saves_the_rows_as_upstream(parts in parts()) {
        let mut oracle = Oracle::lock();
        let bytes = oracle.write_rows_save(&parts).expect("written");
        let save = CareerSaveFormat::import(&bytes).expect("a career save");
        let (rows, extras) = ours(&parts);
        prop_assert_eq!(
            sections_of(&save),
            (retired_rows(&rows), season_extra_lines(&extras))
        );
    }

    #[test]
    fn ours_loads_the_rows_as_upstream(sections in sections()) {
        let mut oracle = Oracle::lock();
        let written = oracle.write_career_save().expect("written");
        let mut save = CareerSaveFormat::import(&written).expect("a career save");
        (save.retired_rows, save.season_extra_lines) = sections.clone();
        let bytes = CareerSaveFormat::export(&save).expect("written back");
        let (result, theirs) = oracle.load_rows_save(&bytes).expect("loaded");
        prop_assert_eq!(result, 0, "upstream's load");
        let (rows, lines) = sections;
        prop_assert_eq!(retired_raw(&load_retired_rows(rows.as_deref())), theirs.retired);
        prop_assert_eq!(lines_raw(&load_season_extra_lines(lines.as_deref())), theirs.lines);
    }
}
