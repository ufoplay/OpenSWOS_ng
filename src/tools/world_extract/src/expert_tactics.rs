//! SWOS 2020's improved CPU tactics (upstream src/tactics_expert.c `k_expert`: SWOS 2020's
//! released src/tactics.h "mozq v3" set, the TeamTactics layout's first 370 bytes of each),
//! read from the upstream checkout's source as the built-in tactics' `<id>_expert.json` files
//! (`data/tactics/`, [`Release::Expert`]).

use std::collections::BTreeMap;
use std::path::Path;

use openswos_common::{ByteReader, Exporter};
use openswos_tac_resource::{TACTICS_RECORD_LEN, TeamTactics};
use openswos_tactics_json_resource::{Preset, PresetFile, Release, TacticsJson, TacticsJsonFormat};

use crate::error::ExtractError;

/// The file of upstream's that holds the set.
pub const SOURCE: &str = "src/tactics_expert.c";

/// The set's declaration, which opens its array.
const DECLARATION: &str = "static const uint8_t k_expert[kExpert][sizeof(TeamTactics)] = {";

/// What ends the array.
const END: &str = "};";

/// A byte as the array writes it: hexadecimal.
const HEX_PREFIX: &str = "0x";

/// See [`HEX_PREFIX`].
const HEX_RADIX: u32 = 16;

/// A comment's start and end.
const COMMENT: (&str, &str) = ("/*", "*/");

/// The depth of the braces of a formation's bytes in the array.
const RECORD_DEPTH: usize = 2;

/// The set's files, by file: each preset's in the table's order, its id and label the
/// preset's, its bytes upstream's (`<id>_expert.json`).
///
/// # Errors
///
/// [`ExtractError::Read`] when upstream's source does not read, [`ExtractError::Tactics`]
/// when its array is not twelve formations of a tactics record's bytes.
pub fn expert_tactics(checkout: &Path) -> Result<BTreeMap<PresetFile, Vec<u8>>, ExtractError> {
    let path = checkout.join(SOURCE);
    let source = std::fs::read_to_string(&path).map_err(|source| ExtractError::Read {
        path: path.clone(),
        source,
    })?;
    let invalid = |reason: String| ExtractError::Tactics {
        path: path.clone(),
        reason,
    };
    let records = records(&source).map_err(invalid)?;
    if records.len() != Preset::ALL.len() {
        return Err(invalid(format!("{} formations, not 12", records.len())));
    }
    Preset::ALL
        .into_iter()
        .zip(records)
        .map(|(preset, bytes)| {
            if bytes.len() != TACTICS_RECORD_LEN {
                return Err(invalid(format!("{preset:?}: {} bytes", bytes.len())));
            }
            let tactics = TeamTactics::read(&mut ByteReader::new(&bytes))
                .map_err(|error| invalid(format!("{preset:?}: {error}")))?;
            let json = TacticsJson {
                id: preset.id().to_owned(),
                label: preset.label().to_owned(),
                tactics,
            };
            let Ok(text) = TacticsJsonFormat::export(&json);
            let file = PresetFile {
                preset,
                release: Release::Expert,
            };
            Ok((file, text))
        })
        .collect()
}

/// The array's formations in `source`, each its bytes: the hexadecimal bytes within each
/// pair of inner braces, comments left out.
fn records(source: &str) -> Result<Vec<Vec<u8>>, String> {
    let (_, rest) = source.split_once(DECLARATION).ok_or("no k_expert array")?;
    let (array, _) = rest
        .split_once(END)
        .ok_or("k_expert's array does not end")?;
    let mut records = Vec::new();
    let mut depth = 1;
    let mut rest = array;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix(COMMENT.0) {
            let (_, after) = after
                .split_once(COMMENT.1)
                .ok_or("a comment that does not end")?;
            rest = after;
            continue;
        }
        let mut chars = rest.chars();
        let next = chars.next().ok_or("past the array")?;
        match next {
            '{' => {
                depth += 1;
                if depth == RECORD_DEPTH {
                    records.push(Vec::new());
                }
            }
            '}' => depth -= 1,
            '0' if depth == RECORD_DEPTH && rest.starts_with(HEX_PREFIX) => {
                let digits = &rest[HEX_PREFIX.len()..];
                let len = digits
                    .find(|c: char| !c.is_ascii_hexdigit())
                    .unwrap_or(digits.len());
                let byte = u8::from_str_radix(&digits[..len], HEX_RADIX)
                    .map_err(|error| format!("{}: {error}", &digits[..len]))?;
                records
                    .last_mut()
                    .ok_or("a byte before a formation")?
                    .push(byte);
                rest = &digits[len..];
                continue;
            }
            _ => {}
        }
        rest = chars.as_str();
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A source of `records`, each its bytes.
    fn source(records: &[&str]) -> String {
        let body: Vec<String> = records
            .iter()
            .map(|bytes| format!("    /* a {{ comment }} */\n    {{\n        {bytes}\n    }},\n"))
            .collect();
        format!(
            "int x;\n{DECLARATION}\n{}{END}\nint y = {{ 0x01 }};\n",
            body.concat()
        )
    }

    #[test]
    fn the_array_s_formations_are_its_inner_braces_bytes() {
        assert_eq!(
            records(&source(&["0x34, 0x0A,", "0xFF"])),
            Ok(vec![vec![0x34, 0x0A], vec![0xFF]])
        );
    }

    #[test]
    fn a_source_without_the_array_or_its_end_is_refused() {
        assert!(records("int x;").is_err());
        assert!(records(&format!("{DECLARATION} {{ 0x01 }}")).is_err());
        assert!(records(&format!("{DECLARATION} /* {END}")).is_err());
        assert!(records(&format!("{DECLARATION} {{ 0x1FF }} {END}")).is_err());
    }

    #[test]
    fn twelve_records_of_a_tactics_record_s_bytes_are_the_set() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let record = vec!["0x00"; TACTICS_RECORD_LEN].join(", ");
        let write = |count: usize| {
            let source = source(&vec![record.as_str(); count]);
            std::fs::create_dir_all(dir.path().join("src")).expect("the folder");
            std::fs::write(dir.path().join(SOURCE), source).expect("written");
        };
        write(Preset::ALL.len());
        let set = expert_tactics(dir.path()).expect("the set");
        assert_eq!(set.len(), Preset::ALL.len());
        let file = PresetFile {
            preset: Preset::Sweep,
            release: Release::Expert,
        };
        let text = String::from_utf8(set[&file].clone()).expect("UTF-8");
        assert!(text.contains("\"id\": \"Sweep\""), "{text}");
        write(Preset::ALL.len() - 1);
        assert!(matches!(
            expert_tactics(dir.path()),
            Err(ExtractError::Tactics { .. })
        ));
        assert!(matches!(
            expert_tactics(&dir.path().join("none")),
            Err(ExtractError::Read { .. })
        ));
    }
}
