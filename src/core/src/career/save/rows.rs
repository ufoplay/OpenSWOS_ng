//! A career save's calendar and record rows (docs/PLAN.md M8 #6k3e; upstream
//! src/save_format_json.c `SaveJson_WriteCareer`'s and `SaveJson_LoadCareer`'s `retired_rows`,
//! `season_extra_lines`): the retired rows' contest names and the seasons' competition lines past
//! the record's four, to and from the save's model. Each is written when it holds any; a save
//! without it loads none (`RetiredRows_Reset`, `SeasonExtra_Reset`).

use openswos_career_save_resource::{RetiredRow as SavedRow, SeasonExtraLine};
use openswos_save_json_resource::SaveString;

use crate::career::params::SEASONS;
use crate::career::retired_rows::RetiredRows;
use crate::career::season_extra::{LINES, SeasonExtras};

/// The bytes upstream's loader reads a name into (`RETIRED_ROW_NAME`, `SEASON_EXTRA_NAME`: 32,
/// its NUL's included): a longer name is none.
const NAME_BUFFER: usize = 32;

/// The retired rows `rows` as the save's `retired_rows`, none without any.
#[must_use]
pub fn retired_rows(rows: &RetiredRows) -> Option<Vec<SavedRow>> {
    let rows = rows.rows();
    (!rows.is_empty()).then(|| {
        rows.iter()
            .map(|row| {
                SavedRow(
                    row.slot,
                    row.season,
                    row.key,
                    SaveString(row.long.clone()),
                    SaveString(row.short.clone()),
                )
            })
            .collect()
    })
}

/// A name upstream's loader reads (`mjson_get_string` into [`NAME_BUFFER`] bytes): none for an
/// empty one or one past the buffer.
fn read_name(text: &SaveString) -> Option<&[u8]> {
    let bytes = text.as_bytes();
    (!bytes.is_empty() && bytes.len() < NAME_BUFFER).then_some(bytes)
}

/// The save's `retired_rows` `saved` loaded (none without it): a row without a long name upstream
/// reads is left out, one without such a short name takes its long one.
#[must_use]
pub fn load_retired_rows(saved: Option<&[SavedRow]>) -> RetiredRows {
    let mut rows = RetiredRows::default();
    for SavedRow(slot, season, key, long, short) in saved.unwrap_or_default() {
        let Some(long) = read_name(long) else {
            continue;
        };
        let short = read_name(short).filter(|short| short.first() != Some(&0));
        rows.add((*slot, *season, *key), long, Some(short.unwrap_or(long)));
    }
    rows
}

/// The seasons' extra lines `extras` as the save's `season_extra_lines`, none without any.
#[must_use]
pub fn season_extra_lines(extras: &SeasonExtras) -> Option<Vec<SeasonExtraLine>> {
    let lines: Vec<_> = (0..SEASONS.1)
        .filter_map(|season| u8::try_from(season).ok())
        .flat_map(|season| {
            (0..LINES).filter_map(move |index| {
                let line = extras.get(usize::from(season), index)?;
                Some(SeasonExtraLine {
                    season,
                    name: SaveString(line.name.clone()),
                    code: line.code,
                    frozen: Some(u8::from(line.frozen)),
                })
            })
        })
        .collect();
    (!lines.is_empty()).then_some(lines)
}

/// The save's `season_extra_lines` `saved` loaded (none without it): each line added, frozen
/// when saved so ([`SeasonExtras::freeze`]), one of a name upstream does not read left out.
#[must_use]
pub fn load_season_extra_lines(saved: Option<&[SeasonExtraLine]>) -> SeasonExtras {
    let mut extras = SeasonExtras::default();
    for line in saved.unwrap_or_default() {
        let Some(name) = read_name(&line.name) else {
            continue;
        };
        let season = usize::from(line.season);
        if line.frozen.unwrap_or(0) != 0 {
            extras.freeze(season, name, line.code);
        } else {
            extras.add(season, name, line.code);
        }
    }
    extras
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::retired_rows::NameForm;

    fn text(bytes: &[u8]) -> SaveString {
        SaveString(bytes.to_vec())
    }

    #[test]
    fn the_retired_rows_round_trip() {
        assert_eq!(retired_rows(&RetiredRows::default()), None);
        let mut rows = RetiredRows::default();
        rows.add((4, 2, 0x31), b"SUPER CUP", Some(b"S. CUP"));
        rows.add((3, 2, 0x40), b"T. CHAMPIONS", None);
        let saved = retired_rows(&rows).expect("rows");
        assert_eq!(saved[1].4, text(b"T. CHAMPIONS"));
        assert_eq!(load_retired_rows(Some(&saved)), rows);
        assert_eq!(load_retired_rows(None), RetiredRows::default());
    }

    #[test]
    fn a_retired_row_s_names_load_as_upstream_reads_them() {
        let row = |long: &[u8], short: &[u8]| SavedRow(1, 0, 7, text(long), text(short));
        let loaded = load_retired_rows(Some(&[
            row(b"", b"S"),
            row(&[b'L'; NAME_BUFFER], b"S"),
            row(b"LONG", &[b'S'; NAME_BUFFER]),
            SavedRow(2, 0, 7, text(b"LONG"), text(b"\0S")),
            SavedRow(3, 0, 7, text(b"LONG"), text(b"")),
        ]));
        assert_eq!(loaded.rows().len(), 3);
        for slot in 1..=3 {
            assert_eq!(
                loaded.name((slot, 0, 7), NameForm::Short),
                Some(&b"LONG"[..])
            );
        }
    }

    #[test]
    fn the_season_extra_lines_round_trip() {
        assert_eq!(season_extra_lines(&SeasonExtras::default()), None);
        let mut extras = SeasonExtras::default();
        extras.add(0, b"CLAUSURA", 1);
        extras.freeze(0, b"SUPER CUP", -2);
        extras.add(39, b"PLAY-OFF", 3);
        let saved = season_extra_lines(&extras).expect("lines");
        assert_eq!(saved.len(), 3);
        assert_eq!(saved[1].frozen, Some(1));
        assert_eq!(saved[2].season, 39);
        assert_eq!(load_season_extra_lines(Some(&saved)), extras);
    }

    #[test]
    fn a_season_extra_line_upstream_does_not_read_is_left_out() {
        let line = |season: u8, name: &[u8], frozen: Option<u8>| SeasonExtraLine {
            season,
            name: text(name),
            code: 1,
            frozen,
        };
        let loaded = load_season_extra_lines(Some(&[
            line(0, b"", None),
            line(0, &[b'N'; NAME_BUFFER], None),
            line(40, b"PAST", Some(1)),
            line(1, b"OLDER", None),
            line(1, b"KEPT", Some(9)),
        ]));
        assert_eq!(loaded.count(0), 0);
        assert_eq!(loaded.count(1), 2);
        assert!(loaded.get(1, 1).expect("kept").frozen);
        assert!(!loaded.get(1, 0).expect("older").frozen);
    }
}
