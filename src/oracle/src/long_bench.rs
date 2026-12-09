//! A world's long benches (upstream src/long_bench.c, M8 #6d4a): upstream's bench of a match
//! (`LongBench_MatchStart`, `LongBench_PreMatch`) over World 2026-27's compiled benches
//! (src/world_benches.c), the game, the teams and the career's club the test sets; whether a
//! team was made from a club (`CustomTeam_IsEdited`) the test's answer, a second team file's
//! country the test's (`World_FileCountry`). A friendly club's own order (M8 #6d4b:
//! `LongBench_FrActivate`, `_FrOrder`, `_FrSwap`, `_FrRotate`, `LongBench_MatchEnd`) and a long
//! bench's place past the 16 (`LongBench_InitPlace`) over the test's clubs: their records, their
//! players past their 16 (`GetTeamPointer`, `SquadExtras_BenchPlayer`, `_BenchRecord` the
//! oracle's stubs), in World 2026-27.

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

/// A team record's bytes with its players' (`TeamFileEx`).
pub const TEAM_RECORD: usize = 684;

/// The career club's record's bytes (`CAREER_TEAM_BUF_SIZE`: its 16 reserves after them).
pub const CAREER_RECORD: usize = 1292;

/// A player's file record's bytes (`sizeof(PlayerFile)`).
pub const PLAYER_FILE: usize = 38;

/// A player's in-game record's bytes (`sizeof(PlayerInfo)`).
pub const PLAYER_INFO: usize = 61;

/// The career club's order's places (`_currentMatchPlayers[32]`).
pub const CAREER_ORDER: usize = 32;

/// A club the test holds: its record (its number its first two bytes), its players past its 16
/// (each one's index and record, in order), whether it was made from a club
/// (`CustomTeam_IsEdited`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldClub {
    /// Its record.
    pub record: [u8; TEAM_RECORD],
    /// Its players past its 16.
    pub extras: Vec<(u16, [u8; PLAYER_FILE])>,
    /// Made from a club.
    pub edited: bool,
}

/// A side of a match whose own orders are turned on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderSide {
    /// No team (a null pointer).
    None,
    /// The held club of this index.
    Club(usize),
    /// The held club of this index as the career club (`&_careerTeam`, its record copied in).
    Career(usize),
}

/// A step of the clubs' own orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderStep {
    /// `LongBench_FrActivate` of the two sides, with a long bench or not.
    Activate([OrderSide; 2], bool),
    /// `LongBench_FrOrder` of the team number.
    Order(u16),
    /// `LongBench_FrSwap` of the team number's two places.
    Swap(u16, i16, i16),
    /// `LongBench_FrRotate` of the team number from the place.
    Rotate(u16, u16),
    /// `LongBench_MatchEnd`.
    End,
}

/// What a step answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderAnswer {
    /// Nothing.
    Nothing,
    /// An own order, none for none.
    Order(Option<Vec<u8>>),
    /// A swap's or a rotation's answer.
    Done(bool),
}

/// The clubs' own orders' steps in a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderScript {
    /// The clubs held.
    pub clubs: Vec<HeldClub>,
    /// `_gameType`.
    pub game_type: u16,
    /// `_trainingGame`.
    pub training: bool,
    /// The steps.
    pub steps: Vec<OrderStep>,
}

/// The team a long bench's place is built for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceTeam {
    /// The career club (`_careerTeam`): its record, its order and its players
    /// (`_currentMatchPlayers`, `_careerNumPlayers`; `_selTeamNumber` its number).
    Career {
        /// Its record.
        record: Box<[u8; CAREER_RECORD]>,
        /// Its order.
        order: [u8; CAREER_ORDER],
        /// Its players.
        players: u16,
    },
    /// Another club held, its own order turned on (a friendly's) or not.
    Club {
        /// The club.
        club: Box<HeldClub>,
        /// Its own order on (`LongBench_FrActivate` in a friendly with a long bench).
        own_order: bool,
    },
}

/// A long bench's place built (`LongBench_InitPlace`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceSetup {
    /// The place (16..).
    pub place: u16,
    /// The place's in-game record before (`g_lbExtra`'s, the top team's).
    pub player: [u8; PLAYER_INFO],
    /// The team.
    pub team: PlaceTeam,
    /// `_plgD3Param`.
    pub cards_track: u16,
    /// `_gameMaxSubstitutes`.
    pub bench_size: u16,
    /// `_trainingGame`.
    pub training: bool,
    /// The testers' rule (`TestRules_Force`).
    pub no_injuries_cards: bool,
}

impl Oracle {
    /// Upstream's bench of the match `setup`: the pre-match screen's, then the kick-off's (the
    /// state cleared after, `LongBench_MatchEnd`).
    pub fn match_bench(&mut self, setup: &BenchSetup) -> BenchNamed {
        ffi::long_bench::match_bench(setup)
    }

    /// Upstream's clubs' own orders through `script`'s steps, from none kept: each step's answer,
    /// then each club's line-up after (its record's `playerNumbers`).
    pub fn own_orders(&mut self, script: &OrderScript) -> (Vec<OrderAnswer>, Vec<[u8; 16]>) {
        ffi::long_bench::own_orders(script)
    }

    /// Upstream's long bench's place `setup` asks for, built into the top team's: its in-game
    /// record after.
    pub fn long_bench_place(&mut self, setup: &PlaceSetup) -> [u8; PLAYER_INFO] {
        ffi::long_bench::long_bench_place(setup)
    }
}
