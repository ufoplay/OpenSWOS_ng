//! A world's long benches (upstream src/long_bench.c, M8 #6d4a): upstream's bench of a match
//! (`LongBench_MatchStart`, `LongBench_PreMatch`) over World 2026-27's compiled benches
//! (src/world_benches.c), the game, the teams and the career's club the test sets; whether a
//! team was made from a club (`CustomTeam_IsEdited`) the test's answer, a second team file's
//! country the test's (`World_FileCountry`).

use crate::Oracle;
use crate::ffi;

/// A team record's bytes as the bench reads them (`TeamFile`, its players' none).
pub const TEAM_FILE_BYTES: usize = 76;

/// The competition's name's bytes (`competitionName[36]`).
pub const TITLE_BYTES: usize = 36;

/// Which record a side of the match is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchSide {
    /// The career club's (`&_careerTeam`).
    Career,
    /// A record of its own, these bytes.
    Own([u8; TEAM_FILE_BYTES]),
}

/// The match whose bench upstream names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchSetup {
    /// World 2026-27 (its benches), else 1996-97's game.
    pub world_2627: bool,
    /// Each country over two team files, and its second file.
    pub second_files: Vec<(u8, u8)>,
    /// `_gameType`.
    pub game_type: u16,
    /// `_trainingGame`.
    pub training: bool,
    /// `_isNationalSelector`.
    pub national_selector: bool,
    /// The career club's record (`_careerTeam`'s team file).
    pub career: [u8; TEAM_FILE_BYTES],
    /// The competition's name (`_diyCompetitionStart.base.competitionName`).
    pub title: [u8; TITLE_BYTES],
    /// A league's match (`league_match`, `LongBench_LeagueMatch`'s).
    pub league_match: bool,
    /// The match's teams, the game's first's first.
    pub teams: [BenchSide; 2],
    /// The teams made from a club (`CustomTeam_IsEdited`), by number.
    pub edited: Vec<u16>,
    /// The competition's changes and substitutes named (`minSubs`, `maxSubs`).
    pub game_subs: (i16, i16),
}

/// What upstream named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchNamed {
    /// `LongBench_PreMatch`'s answer.
    pub shown: u16,
    /// `LongBench_MatchStart`'s `minSubs`, `maxSubs`.
    pub subs: (i16, i16),
    /// `s_places`.
    pub places: u16,
    /// `s_et`.
    pub extra_time_sub: u8,
}

impl Oracle {
    /// Upstream's bench of the match `setup`: the pre-match screen's, then the kick-off's (the
    /// state cleared after, `LongBench_MatchEnd`).
    pub fn match_bench(&mut self, setup: &BenchSetup) -> BenchNamed {
        ffi::long_bench::match_bench(setup)
    }
}
