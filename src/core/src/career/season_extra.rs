//! A season's competition lines past the record's four (upstream src/season_extra.c): a world's
//! contests a season's record (the league and three) has no room for, kept beside it by season
//! and shown with it; a contest's line frozen when another contest took its slot mid-season.

use super::params::SEASONS;

/// The lines a season keeps past its record's four (`SEASON_EXTRA_LINES`).
pub const LINES: usize = 2;

/// The longest name a line keeps, in bytes (`SEASON_EXTRA_NAME`, 32, less its terminator).
pub const NAME_LEN: usize = 31;

/// A season's line past its record's four (`SeasonExtraLine`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ExtraLine {
    /// Its competition's name, at most [`NAME_LEN`] bytes; empty: unused.
    pub name: Vec<u8>,
    /// Its result's code, as the record's lines' (`comp1Result`..`comp4Result`).
    pub code: i8,
    /// Kept when another contest took its slot: not cleared with the titles' lines.
    pub frozen: bool,
}

/// Every season's lines past its record's four (`s_extra`), a career's most seasons'.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SeasonExtras {
    /// Each season's lines.
    seasons: Vec<[ExtraLine; LINES]>,
}

impl Default for SeasonExtras {
    /// None (`SeasonExtra_Reset`), for a career's most seasons (`CAREER_MAX_SEASONS`).
    fn default() -> Self {
        Self {
            seasons: vec![Default::default(); usize::from(SEASONS.1)],
        }
    }
}

/// A name as upstream's C string reads it: up to its first zero byte.
pub(crate) fn c_name(name: &[u8]) -> &[u8] {
    name.split(|&byte| byte == 0).next().unwrap_or_default()
}

impl SeasonExtras {
    /// Season `season`'s lines, but the frozen ones, cleared (`SeasonExtra_Clear`); none past
    /// the seasons.
    pub fn clear(&mut self, season: usize) {
        let Some(lines) = self.seasons.get_mut(season) else {
            return;
        };
        for line in lines.iter_mut().filter(|line| !line.frozen) {
            line.name.clear();
            line.code = 0;
        }
    }

    /// Whether season `season` has a line named `name` (`SeasonExtra_Has`).
    #[must_use]
    pub fn has(&self, season: usize, name: &[u8]) -> bool {
        let name = c_name(name);
        self.seasons.get(season).is_some_and(|lines| {
            lines
                .iter()
                .any(|line| !line.name.is_empty() && line.name == name)
        })
    }

    /// `name`'s line in season `season` written with `code` (`SeasonExtra_Add`): the first line
    /// unused or of that name, its name cut to [`NAME_LEN`] bytes, a line taken fresh not frozen.
    /// False for no room, an empty name or a season past the seasons.
    ///
    /// Faithful to the original: an unused line before the name's own takes the name again, and
    /// a name longer than [`NAME_LEN`] never matches its cut copy (each add takes a line).
    pub fn add(&mut self, season: usize, name: &[u8], code: i8) -> bool {
        let name = c_name(name);
        if name.is_empty() {
            return false;
        }
        let Some(lines) = self.seasons.get_mut(season) else {
            return false;
        };
        let Some(line) = lines
            .iter_mut()
            .find(|line| line.name.is_empty() || line.name == name)
        else {
            return false;
        };
        if line.name.is_empty() {
            line.frozen = false;
        }
        line.name = name[..name.len().min(NAME_LEN)].to_vec();
        line.code = code;
        true
    }

    /// `name`'s line added (as [`Self::add`]) and every line of that name frozen
    /// (`SeasonExtra_Freeze`): a contest's line kept when another contest took its slot.
    pub fn freeze(&mut self, season: usize, name: &[u8], code: i8) -> bool {
        if !self.add(season, name, code) {
            return false;
        }
        let name = c_name(name);
        if let Some(lines) = self.seasons.get_mut(season) {
            for line in lines.iter_mut().filter(|line| line.name == name) {
                line.frozen = true;
            }
        }
        true
    }

    /// Season `season`'s lines in use (`SeasonExtra_Count`).
    #[must_use]
    pub fn count(&self, season: usize) -> usize {
        self.seasons.get(season).map_or(0, |lines| {
            lines.iter().filter(|line| !line.name.is_empty()).count()
        })
    }

    /// Season `season`'s line `index`, none unused (`SeasonExtra_Get`).
    #[must_use]
    pub fn get(&self, season: usize, index: usize) -> Option<&ExtraLine> {
        self.seasons
            .get(season)?
            .get(index)
            .filter(|line| !line.name.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name past [`NAME_LEN`].
    const LONG: &[u8] = b"A NAME OF MORE THAN THIRTY-ONE BYTES";

    #[test]
    fn a_line_is_added_once_by_name_and_cleared_unless_frozen() {
        let mut extras = SeasonExtras::default();
        assert!(extras.add(3, b"SUPER CUP", 1));
        assert!(extras.add(3, b"SUPER CUP", -100));
        assert_eq!(extras.count(3), 1);
        assert_eq!(extras.get(3, 0).map(|line| line.code), Some(-100));
        assert!(extras.freeze(3, b"RECOPA\0IGNORED", 2));
        assert!(extras.has(3, b"RECOPA"));
        assert!(!extras.add(3, b"THIRD", 1), "no room");
        extras.clear(3);
        assert_eq!(extras.get(3, 0), None);
        assert_eq!(
            extras.get(3, 1),
            Some(&ExtraLine {
                name: b"RECOPA".to_vec(),
                code: 2,
                frozen: true,
            })
        );
    }

    #[test]
    fn a_season_past_the_career_s_or_an_empty_name_is_refused() {
        let mut extras = SeasonExtras::default();
        let past = usize::from(SEASONS.1);
        assert!(!extras.add(past, b"CUP", 1));
        assert!(!extras.freeze(past, b"CUP", 1));
        assert!(!extras.add(0, b"", 1));
        assert!(!extras.add(0, b"\0CUP", 1));
        assert!(!extras.has(past, b"CUP"));
        assert_eq!(extras.count(past), 0);
        assert_eq!(extras.get(past, 0), None);
        assert_eq!(extras.get(0, LINES), None);
        extras.clear(past);
        assert_eq!(extras, SeasonExtras::default());
    }

    #[test]
    fn an_unused_line_before_the_name_s_takes_it_again() {
        let mut extras = SeasonExtras::default();
        assert!(extras.add(0, b"FIRST", 1));
        assert!(extras.freeze(0, b"SECOND", 1));
        extras.clear(0);
        assert!(extras.add(0, b"SECOND", 5));
        let names: Vec<_> = (0..LINES)
            .filter_map(|index| extras.get(0, index))
            .map(|line| (line.name.as_slice(), line.code, line.frozen))
            .collect();
        assert_eq!(
            names,
            [(&b"SECOND"[..], 5, false), (&b"SECOND"[..], 1, true)]
        );
    }

    #[test]
    fn a_long_name_is_cut_and_never_matches_its_copy() {
        let mut extras = SeasonExtras::default();
        assert!(extras.freeze(1, LONG, 1));
        assert_eq!(
            extras.get(1, 0).map(|line| (line.name.len(), line.frozen)),
            Some((NAME_LEN, false))
        );
        assert!(!extras.has(1, LONG));
        assert!(extras.add(1, LONG, 2));
        assert_eq!(extras.count(1), LINES);
    }
}
