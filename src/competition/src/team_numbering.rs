//! How a world numbers its clubs across its team files (upstream src/teams.c
//! `SetTeamGlobalNumbers`, src/world.c `World_SecondFile`, `World_FileCountry`, `World_Slot`,
//! `World_SlotTeam`).

use openswos_common::{TeamFileNumber, TeamId};
use openswos_world_rules_resource::{GuestFile, SecondFile};

/// The team files a world numbers its clubs over: one a file number.
pub const TEAM_FILES: usize = 256;

/// How the world numbers its clubs across its team files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamNumbering {
    /// Each team file's first global team number, by file number, never going down.
    bases: [u16; TEAM_FILES],
    /// The countries over two team files.
    pub second_files: Vec<SecondFile>,
    /// Whether players keep their own squad numbers.
    pub squad_numbers: bool,
    /// Whether a career's save names the national teams' files' sizes.
    pub national_files: bool,
    /// The team files of numbers no country has, each its roster.
    pub guest_files: Vec<GuestFile>,
}

impl TeamNumbering {
    /// The first global team number of team file `file`.
    #[must_use]
    pub fn base(&self, file: TeamFileNumber) -> u16 {
        self.bases[usize::from(file.0)]
    }

    /// The global team number of `team`: its file's base plus its place in the file
    /// (upstream `SetTeamGlobalNumbers`). Faithful to the original: it wraps as a 16-bit
    /// word.
    #[must_use]
    pub fn global_number(&self, team: TeamId) -> u16 {
        self.base(team.file).wrapping_add(u16::from(team.ordinal.0))
    }

    /// The second team file of `country`, none for a country of one (upstream
    /// `World_SecondFile`: the first listed).
    #[must_use]
    pub fn second_file(&self, country: TeamFileNumber) -> Option<TeamFileNumber> {
        self.second_files
            .iter()
            .find(|second| second.country == country)
            .map(|second| second.file)
    }

    /// The roster of team file `file` of no country (a guest file's, upstream
    /// `World_CountryTeamFile`), none for another.
    #[must_use]
    pub fn guest_roster(&self, file: TeamFileNumber) -> Option<&str> {
        self.guest_files
            .iter()
            .find(|guest| guest.number == file)
            .map(|guest| guest.roster.as_str())
    }

    /// The country of team file `file`: a second file's its country's, else its own (upstream
    /// `World_FileCountry`).
    #[must_use]
    pub fn file_country(&self, file: TeamFileNumber) -> TeamFileNumber {
        self.second_files
            .iter()
            .find(|second| second.file == file)
            .map_or(file, |second| second.country)
    }

    /// The slot of `team` in its country (upstream `World_Slot`): its ordinal, 256 past it in a
    /// second file.
    #[must_use]
    pub fn slot(&self, team: TeamId) -> u16 {
        let ordinal = u16::from(team.ordinal.0);
        if self.file_country(team.file) == team.file {
            ordinal
        } else {
            SECOND_FILE_SLOTS + ordinal
        }
    }

    /// The team word of `country`'s slot `slot` (upstream `World_SlotTeam`): past 256 its second
    /// file's, else its own file's (a slot past 256 of a country of one file its low byte).
    #[must_use]
    pub fn slot_team(&self, country: TeamFileNumber, slot: u16) -> u16 {
        let second = (slot >= SECOND_FILE_SLOTS)
            .then(|| self.second_file(country))
            .flatten();
        match second {
            Some(file) => u16::from(file.0) << u8::BITS | slot.wrapping_sub(SECOND_FILE_SLOTS),
            None => u16::from(country.0) << u8::BITS | (slot & LOW_BYTE),
        }
    }

    /// The numbering of `bases`, each team file's first global team number by file number, the
    /// countries over two team files `second_files` and the team files of no country's
    /// `guest_files`: no squad numbers, no national teams' files named.
    #[must_use]
    pub fn new(
        bases: [u16; TEAM_FILES],
        second_files: Vec<SecondFile>,
        guest_files: Vec<GuestFile>,
    ) -> Self {
        Self {
            bases,
            second_files,
            squad_numbers: false,
            national_files: false,
            guest_files,
        }
    }

    /// A numbering of every file from 0 with `second_files`, as a test reads it.
    #[cfg(any(test, feature = "testing"))]
    #[must_use]
    pub fn of_second_files(second_files: Vec<SecondFile>) -> Self {
        Self::new([0; TEAM_FILES], second_files, Vec::new())
    }

    /// Team file `file`'s first global team number set to `base`, for a test.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_base(&mut self, file: TeamFileNumber, base: u16) {
        self.bases[usize::from(file.0)] = base;
    }
}

/// The slots of a country's own file, before its second file's (upstream `World_Slot`,
/// src/team_pool.c's 256: an ordinal is a byte).
pub const SECOND_FILE_SLOTS: u16 = 256;

/// A word's low byte.
const LOW_BYTE: u16 = 0xFF;
