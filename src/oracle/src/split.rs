//! A world league's split (upstream src/league_split.c): the world's split divisions a test
//! sets, and what the file keeps outside the competition, read and written.

use crate::Oracle;
use crate::ffi;
use crate::knockouts::BankSetup;
use crate::running::IMAGE_LEN;

/// The bytes of a split's head-to-head points (`LEAGUE_SPLIT_H2H`).
pub const HEAD_TO_HEAD: usize = 64;

/// What src/league_split.c keeps outside the competition, for every league of the process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitStatics {
    /// The career league's head-to-head points (`g_leagueSplitH2H`).
    pub career: [u8; HEAD_TO_HEAD],
    /// A simulated league's (`s_simH2H`).
    pub simulated: [u8; HEAD_TO_HEAD],
    /// The day (+ 1) whose stage starts once a match's result is in (`s_pend`).
    pub pending: u8,
    /// The day (+ 1) a stage ended on, its table kept once a match's result is in (`s_end`).
    pub ended: u8,
    /// The career calendar's walk (`s_walking`).
    pub walking: u8,
}

impl Default for SplitStatics {
    /// Upstream's at the process's start: all 0.
    fn default() -> Self {
        Self {
            career: [0; HEAD_TO_HEAD],
            simulated: [0; HEAD_TO_HEAD],
            pending: 0,
            ended: 0,
            walking: 0,
        }
    }
}

impl Oracle {
    /// The world's split divisions upstream's `World_LeagueSplits` gives from now on, until
    /// the lock is dropped (none by default): each its country, its league record's division
    /// and its table (the Mod's `SP_TAB` entry's bytes).
    pub fn set_league_splits(&mut self, splits: &[(u8, u8, Vec<u8>)]) {
        ffi::stubs::set_league_splits(splits);
    }

    /// What src/league_split.c keeps outside the competition now (all 0 after the lock).
    #[must_use]
    pub fn split_statics(&mut self) -> SplitStatics {
        ffi::league_split::statics()
    }

    /// What src/league_split.c keeps outside the competition, set to `statics`.
    pub fn set_split_statics(&mut self, statics: &SplitStatics) {
        ffi::league_split::set_statics(statics);
    }

    /// Every league's stage tables now (src/league_playoffs.c `g_leagueStages`), bank by bank;
    /// all free after the lock.
    #[must_use]
    pub fn stage_banks(&mut self) -> Vec<BankSetup> {
        ffi::league_playoffs::stage_banks()
    }

    /// What a career league's freeze reads as it tells the career calendar's days again
    /// (`calendar`), besides the calendar's buffer ([`Oracle::set_calendar`]): its entries'
    /// count `count`, the selected teams' controls `selected` by ordinal, the career club's
    /// `career`.
    pub fn set_split_calendar_reads(&mut self, count: u16, selected: &[u8], career: u8) {
        ffi::league_split::set_calendar_reads(count, selected, career);
    }

    /// The last stage knockout due (`WorldPlayoff_StageEnded`'s arguments, its stub's: the
    /// country, division, play-off and week), none after the lock.
    #[must_use]
    pub fn stage_knockout_due(&mut self) -> Option<(u8, u16, i32, u8)> {
        ffi::stubs::stage_ended()
    }

    /// `LeagueSplit_ZoneFind` of `image` (written as the competition under way), place
    /// `place`: the place as the career judges it, and the zone place it noted (its place and
    /// scaled place, none unless it gave one).
    #[must_use]
    pub fn zone_find(&mut self, image: &[u8; IMAGE_LEN], place: u16) -> (u16, Option<(u16, u16)>) {
        let found = ffi::league_split::zone_find(image, place);
        (found, ffi::league_split::zone_state())
    }

    /// `LeagueSplit_ZoneOfTeam` of `image`, team `team` (its team word): its row and the
    /// zones, when it is in zones.
    #[must_use]
    pub fn zone_of_team(&mut self, image: &[u8; IMAGE_LEN], team: u16) -> Option<(i32, Vec<u8>)> {
        ffi::league_split::zone_of_team(image, team)
    }

    /// `LeagueSplit_ZoneScale` of `zones`, row `row` (one of them), count `count`.
    #[must_use]
    pub fn zone_scale(&mut self, zones: &[u8], row: i32, count: u16) -> u16 {
        ffi::league_split::zone_scale(zones, row, count)
    }

    /// `LeagueSplit_ZoneRecord` of code `code`, after the last zone place found.
    #[must_use]
    pub fn zone_record(&mut self, code: i8) -> i8 {
        ffi::league_split::zone_record(code)
    }

    /// `LeagueSplit_InZones` of `image`.
    #[must_use]
    pub fn in_zones(&mut self, image: &[u8; IMAGE_LEN]) -> bool {
        ffi::league_split::in_zones(image)
    }

    /// World 2026-27's split divisions as upstream compiles them (`WorldData2627_LeagueSplits`,
    /// `World_Current` answering World 2026-27 for the read alone: nothing installed), each its
    /// country, its league record's division and its table.
    #[must_use]
    pub fn world_2627_league_splits(&mut self) -> Vec<(u8, u8, Vec<u8>)> {
        ffi::league_split::world_2627_tables()
    }
}
