//! The calendar's retired rows' contest names (upstream src/career_teams.c `RetiredRows_*`): a
//! season's list names a slot's rows by the contest the slot holds now, so a row retired when
//! another contest took its slot mid-season keeps the names of the contest it was played in,
//! by its slot, season and date key (`sortKey`), and the list asks for them. A slot's contest's
//! names are kept as the slot takes it ([`SlotNames`], upstream's held pointers'
//! `comp_name_table`).

use openswos_common::until_nul;
pub use openswos_competition::slot::HeldNames;

/// The career's slots (upstream's held pointers, `_currentCompetitionPtr` to
/// `_diyCompetitionPtr`).
pub const SLOTS: usize = 5;

/// The most rows kept (`RETIRED_ROWS_MAX`): a full list forgets its oldest first.
pub const ROWS: usize = 96;

/// The longest name a row keeps, in bytes (`RETIRED_ROW_NAME`, 32, less its terminator).
pub const NAME_LEN: usize = 31;

/// A retired row: its slot, season and date key, its contest's long and short names
/// (`RetiredRow`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct RetiredRow {
    /// Its career slot.
    pub slot: u8,
    /// The season it was retired in.
    pub season: u8,
    /// Its date key (the calendar entry's `sortKey`).
    pub key: u8,
    /// Its contest's long name, at most [`NAME_LEN`] bytes.
    pub long: Vec<u8>,
    /// Its contest's short name, at most [`NAME_LEN`] bytes.
    pub short: Vec<u8>,
}

/// Which of a row's names (`RetiredRows_Name`'s `shortName`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NameForm {
    /// The long name.
    Long,
    /// The short name.
    Short,
}

/// The names of the contests the career's slots hold, by slot: none for a slot of none, or of a
/// record of the default names (upstream's held pointers: null, or `comp_name_table`'s null). Set
/// as a slot takes a contest, again on a load; cleared at a new season. Never saved.
pub(crate) type SlotNames = [Option<HeldNames>; SLOTS];

/// A career's retired rows (`s_retired`), oldest first; none at a career's start
/// (`RetiredRows_Reset`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct RetiredRows {
    /// The rows.
    rows: Vec<RetiredRow>,
}

/// A name as a row keeps it (`copy_name`): to its first zero byte, at most [`NAME_LEN`] bytes.
fn kept(name: &[u8]) -> Vec<u8> {
    let name = until_nul(name);
    name[..name.len().min(NAME_LEN)].to_vec()
}

impl RetiredRows {
    /// The row of slot `slot`, season `season` and key `key` kept with the names `long` and
    /// `short` (`long` for none) (`RetiredRows_Add`): none for a row already kept (the first
    /// contest it was retired from), the oldest forgotten when the list is full.
    pub fn add(&mut self, (slot, season, key): (u8, u8, u8), long: &[u8], short: Option<&[u8]>) {
        if self
            .rows
            .iter()
            .any(|row| row.slot == slot && row.season == season && row.key == key)
        {
            return;
        }
        if self.rows.len() >= ROWS {
            self.rows.remove(0);
        }
        self.rows.push(RetiredRow {
            slot,
            season,
            key,
            long: kept(long),
            short: kept(short.unwrap_or(long)),
        });
    }

    /// The `form` name of slot `slot`'s row of key `key` in season `season` (the season shown,
    /// its low byte), none for no such row or an empty name (`RetiredRows_Name`).
    #[must_use]
    pub fn name(&self, (slot, season, key): (u8, u8, u8), form: NameForm) -> Option<&[u8]> {
        let row = self
            .rows
            .iter()
            .find(|row| row.slot == slot && row.key == key && row.season == season)?;
        let name = match form {
            NameForm::Long => &row.long,
            NameForm::Short => &row.short,
        };
        (!name.is_empty()).then_some(name.as_slice())
    }

    /// Slot `slot`'s row of key `key` in season `season` kept with the names `names` of the
    /// contest the slot held ([`Self::add`]).
    pub(crate) fn add_held(&mut self, (slot, season, key): (u8, u8, u8), names: &HeldNames) {
        self.add((slot, season, key), &names.long, names.short.as_deref());
    }

    /// The rows, oldest first (`RetiredRows_Count`, `RetiredRows_At`).
    #[must_use]
    pub fn rows(&self) -> &[RetiredRow] {
        &self.rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_keeps_its_first_contest_s_names() {
        let mut rows = RetiredRows::default();
        rows.add((4, 2, 0x31), b"SUPER CUP", Some(b"S. CUP"));
        rows.add((4, 2, 0x31), b"LEAGUE CUP", None);
        rows.add((4, 3, 0x31), b"LEAGUE CUP", None);
        assert_eq!(rows.rows().len(), 2);
        assert_eq!(
            rows.name((4, 2, 0x31), NameForm::Long),
            Some(&b"SUPER CUP"[..])
        );
        assert_eq!(
            rows.name((4, 2, 0x31), NameForm::Short),
            Some(&b"S. CUP"[..])
        );
        assert_eq!(
            rows.name((4, 3, 0x31), NameForm::Short),
            Some(&b"LEAGUE CUP"[..])
        );
        assert_eq!(rows.name((3, 2, 0x31), NameForm::Long), None);
    }

    #[test]
    fn names_are_cut_and_an_empty_one_is_none() {
        let mut rows = RetiredRows::default();
        rows.add((1, 0, 9), &[b'L'; NAME_LEN + 4], Some(b"\0HIDDEN"));
        let [row] = rows.rows() else {
            panic!("one row");
        };
        assert_eq!(row.long, vec![b'L'; NAME_LEN]);
        assert_eq!(rows.name((1, 0, 9), NameForm::Short), None);
    }

    #[test]
    fn a_row_kept_of_held_names_keeps_both() {
        let mut rows = RetiredRows::default();
        rows.add_held((3, 1, 7), &HeldNames::of_pair("TIE", "T."));
        assert_eq!(rows.name((3, 1, 7), NameForm::Short), Some(&b"T."[..]));
    }

    #[test]
    fn a_full_list_forgets_its_oldest() {
        let mut rows = RetiredRows::default();
        for key in 0..=u8::try_from(ROWS).expect("a byte") {
            rows.add((2, 0, key), b"CUP", None);
        }
        assert_eq!(rows.rows().len(), ROWS);
        assert_eq!(rows.rows()[0].key, 1);
        assert_eq!(rows.name((2, 0, 0), NameForm::Long), None);
    }
}
