//! The career's globals by upstream's save's scalar table (src/save_format_json.c
//! `s_career_scalars`, through the oracle's accessor of it: `units.toml`'s `statics`): each field
//! set and read where the table says it lies, as its type says.

use std::ffi::{CStr, c_void};

use super::bindings::career_team_buffers_c as buffers;
use super::bindings::save_format_json_c as save;
use crate::career::{CLUB_RECORD, ScalarField, ScalarKind, ScalarValue};

unsafe extern "C" {
    /// The address of `s_career_scalars` (`FieldDesc[]`, ended by `FLD_END`).
    #[link_name = "oracle_static_save_format_json_s_career_scalars"]
    fn career_scalars_table() -> *const c_void;
}

/// The table's entries, in its order, to its end.
fn entries() -> Vec<save::FieldDesc> {
    let mut entries = Vec::new();
    // SAFETY: the table is upstream's static array, ended by an entry of type `FLD_END`; each
    // entry is read by value.
    unsafe {
        let table = career_scalars_table().cast::<save::FieldDesc>();
        let mut at = 0;
        loop {
            let entry = table.add(at).read();
            if entry.type_ == save::FieldType_FLD_END {
                return entries;
            }
            entries.push(entry);
            at += 1;
        }
    }
}

/// `entry`'s kind, none for a type the career's table does not use.
fn kind(entry: &save::FieldDesc) -> Option<ScalarKind> {
    Some(match entry.type_ {
        save::FieldType_FLD_U8 => ScalarKind::U8,
        save::FieldType_FLD_S8 => ScalarKind::S8,
        save::FieldType_FLD_U16 => ScalarKind::U16,
        save::FieldType_FLD_S16 => ScalarKind::S16,
        save::FieldType_FLD_U32 => ScalarKind::U32,
        save::FieldType_FLD_S32 => ScalarKind::S32,
        save::FieldType_FLD_STR => ScalarKind::Text,
        save::FieldType_FLD_BYTES => ScalarKind::Bytes,
        save::FieldType_FLD_U16_ARRAY => ScalarKind::Words16,
        save::FieldType_FLD_U32_ARRAY => ScalarKind::Words32,
        _ => return None,
    })
}

/// `entry`'s name.
fn name(entry: &save::FieldDesc) -> String {
    // SAFETY: the table's names are string literals.
    unsafe { CStr::from_ptr(entry.name) }
        .to_string_lossy()
        .into_owned()
}

/// The table's fields.
pub(crate) fn fields() -> Vec<ScalarField> {
    entries()
        .iter()
        .filter_map(|entry| {
            Some(ScalarField {
                name: name(entry),
                kind: kind(entry)?,
                size: usize::try_from(entry.size).expect("a field's size"),
            })
        })
        .collect()
}

/// Each named field of `values` set, in the table's order as upstream's loader sets them (a
/// string, a buffer or an array its bytes past the value's none).
///
/// # Errors
///
/// A name the table does not hold, or a value not of its field's kind or past its size.
pub(crate) fn set(values: &[(String, ScalarValue)]) -> Result<(), String> {
    let entries = entries();
    if let Some((field, _)) = values
        .iter()
        .find(|(field, _)| !entries.iter().any(|entry| name(entry) == *field))
    {
        return Err(format!("no career scalar {field}"));
    }
    for entry in &entries {
        let field = name(entry);
        let Some((_, value)) = values.iter().find(|(name, _)| *name == field) else {
            continue;
        };
        let kind = kind(entry).ok_or_else(|| format!("{field}: a type of no scalar"))?;
        let size = usize::try_from(entry.size).expect("a field's size");
        // SAFETY: the address is the global's the table names, of its type's width or `size`
        // bytes; the lock's holder owns it.
        unsafe { write(entry.addr, (kind, size), value) }
            .map_err(|error| format!("{field}: {error}"))?;
    }
    Ok(())
}

/// `value` written at `addr`, a field of `kind` and `size` bytes.
///
/// # Safety
///
/// `addr` holds such a field.
unsafe fn write(
    addr: *mut c_void,
    (kind, size): (ScalarKind, usize),
    value: &ScalarValue,
) -> Result<(), String> {
    // SAFETY: the caller's.
    unsafe {
        match (kind, value) {
            (ScalarKind::U8 | ScalarKind::S8, ScalarValue::Number(number)) => {
                addr.cast::<u8>().write(number.to_le_bytes()[0]);
            }
            (ScalarKind::U16 | ScalarKind::S16, ScalarValue::Number(number)) => {
                let [low, high, ..] = number.to_le_bytes();
                addr.cast::<u16>()
                    .write_unaligned(u16::from_le_bytes([low, high]));
            }
            (ScalarKind::U32 | ScalarKind::S32, ScalarValue::Number(number)) => {
                let [a, b, c, d, ..] = number.to_le_bytes();
                addr.cast::<u32>()
                    .write_unaligned(u32::from_le_bytes([a, b, c, d]));
            }
            (ScalarKind::Text, ScalarValue::Bytes(bytes)) => {
                // As upstream's `load_string_field`: the slot zeroed, at most its bytes but one.
                let kept = bytes.len().min(size.saturating_sub(1));
                addr.cast::<u8>().write_bytes(0, size);
                addr.cast::<u8>()
                    .copy_from_nonoverlapping(bytes.as_ptr(), kept);
            }
            (ScalarKind::Bytes, ScalarValue::Bytes(bytes)) => {
                if bytes.len() > size {
                    return Err(format!("{} bytes in {size}", bytes.len()));
                }
                addr.cast::<u8>().write_bytes(0, size);
                addr.cast::<u8>()
                    .copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            }
            (ScalarKind::Words16, ScalarValue::Words(words)) => {
                if words.len() * 2 > size {
                    return Err(format!("{} words in {size} bytes", words.len()));
                }
                addr.cast::<u8>().write_bytes(0, size);
                for (at, &word) in words.iter().enumerate() {
                    let word = u16::try_from(word).map_err(|_| format!("{word} past a word"))?;
                    addr.cast::<u16>().add(at).write_unaligned(word);
                }
            }
            (ScalarKind::Words32, ScalarValue::Words(words)) => {
                if words.len() * 4 > size {
                    return Err(format!("{} words in {size} bytes", words.len()));
                }
                addr.cast::<u8>().write_bytes(0, size);
                for (at, &word) in words.iter().enumerate() {
                    addr.cast::<u32>().add(at).write_unaligned(word);
                }
            }
            _ => return Err("a value of another kind".into()),
        }
    }
    Ok(())
}

/// Each field's value as upstream has it: a string to its end, a buffer and an array whole.
pub(crate) fn get() -> Vec<(String, ScalarValue)> {
    entries()
        .iter()
        .filter_map(|entry| {
            let kind = kind(entry)?;
            let size = usize::try_from(entry.size).expect("a field's size");
            // SAFETY: the address is the global's the table names, of its type's width or
            // `size` bytes; the lock's holder owns it.
            let value = unsafe { read(entry.addr, (kind, size)) };
            Some((name(entry), value))
        })
        .collect()
}

/// The value at `addr`, a field of `kind` and `size` bytes.
///
/// # Safety
///
/// `addr` holds such a field.
unsafe fn read(addr: *mut c_void, (kind, size): (ScalarKind, usize)) -> ScalarValue {
    // SAFETY: the caller's.
    unsafe {
        match kind {
            ScalarKind::U8 => ScalarValue::Number(i64::from(addr.cast::<u8>().read())),
            ScalarKind::S8 => ScalarValue::Number(i64::from(addr.cast::<i8>().read())),
            ScalarKind::U16 => ScalarValue::Number(i64::from(addr.cast::<u16>().read_unaligned())),
            ScalarKind::S16 => ScalarValue::Number(i64::from(addr.cast::<i16>().read_unaligned())),
            ScalarKind::U32 => ScalarValue::Number(i64::from(addr.cast::<u32>().read_unaligned())),
            ScalarKind::S32 => ScalarValue::Number(i64::from(addr.cast::<i32>().read_unaligned())),
            ScalarKind::Text => {
                let bytes = std::slice::from_raw_parts(addr.cast::<u8>(), size);
                let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(size);
                ScalarValue::Bytes(bytes[..end].to_vec())
            }
            ScalarKind::Bytes => {
                ScalarValue::Bytes(std::slice::from_raw_parts(addr.cast::<u8>(), size).to_vec())
            }
            ScalarKind::Words16 => ScalarValue::Words(
                (0..size / 2)
                    .map(|at| u32::from(addr.cast::<u16>().add(at).read_unaligned()))
                    .collect(),
            ),
            ScalarKind::Words32 => ScalarValue::Words(
                (0..size / 4)
                    .map(|at| addr.cast::<u32>().add(at).read_unaligned())
                    .collect(),
            ),
        }
    }
}

/// The career club's record set to `club` (`_careerTeam`).
pub(crate) fn set_club(club: &[u8; CLUB_RECORD]) {
    // SAFETY: a plain write of the club's buffer, a global the lock's holder owns, of its size.
    unsafe {
        (&raw mut buffers::_careerTeam)
            .cast::<u8>()
            .copy_from_nonoverlapping(club.as_ptr(), CLUB_RECORD);
    }
}

/// The career club's record as upstream has it.
pub(crate) fn club() -> [u8; CLUB_RECORD] {
    let mut club = [0; CLUB_RECORD];
    // SAFETY: a plain read of the club's buffer, a global the lock's holder owns, of its size.
    unsafe {
        (&raw const buffers::_careerTeam)
            .cast::<u8>()
            .copy_to_nonoverlapping(club.as_mut_ptr(), CLUB_RECORD);
    }
    club
}
