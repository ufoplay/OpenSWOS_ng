//! A world's season end of play-offs and play-outs (upstream src/league_playoffs.c
//! `LeaguePlayoffs_Begin`, `LeaguePlayoffs_KeepTable`, `LeaguePlayoffs_Decide`, with
//! src/team_pool.c and src/league_groups.c): a country's divisions' tables kept from league
//! images, then its decision, World 2026-27's rules answering (`World_LeaguePlayoffs` and the
//! others: its tables, `World_Current` answering it for each call alone); what the decision
//! changes and what it hands the other units read back. World 2026-27's play-offs, promedio,
//! groups and pools as its tables state them, for a test to build the port's from.

use crate::Oracle;
use crate::career::POOL_TEAM_LEN;
use crate::ffi;
use crate::knockouts::{PromedioSetup, WinnersSetup};
use crate::play::Teams;
use crate::running::IMAGE_LEN;
use crate::tables::{BakedGroups, BakedPlayoffs, BakedPool, BakedPromedio, WorldCupEntry};

/// The qualifiers' grid's clubs (the top division's top nine).
pub const GRID: usize = 9;

/// A country's season end: each division's league played out (its image, and its teams by
/// identity: names and global numbers, their team words given), the season's offsets and the
/// game's new ones (by global number), the career club (its team word, its global number), the
/// play-offs held whatever the points, its own contest (its kind, its winner, its first two
/// entrants), the league cup's winner, the qualifiers' grid's team words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecideSetup {
    /// The country.
    pub country: u8,
    /// Each division's league image and its teams, with each team's team word.
    pub divisions: Vec<(Box<[u8; IMAGE_LEN]>, Teams, Vec<u16>)>,
    /// The season's offsets, by global number.
    pub table: Vec<i8>,
    /// The game's new ones.
    pub scratch: Vec<i8>,
    /// The career club's team word (`_selTeamNumber`).
    pub manager: u16,
    /// Its global number (`_careerTeam`'s).
    pub career_global: u16,
    /// Every play-off held (`LeaguePlayoffs_TestHeld`).
    pub test_held: bool,
    /// The career club's own contest (`g_worldPlayoff`): its kind, its winner, its first two
    /// entrants.
    pub played: (u8, u16, [u16; 2]),
    /// The league cup's winner (`WorldCups_LeagueCupWinner`).
    pub cup_winner: u16,
    /// The qualifiers' grid's team words (`_cachedPrimaryQualifiedTeamIds`, its records'
    /// numbers likewise).
    pub grid: [u16; GRID],
}

/// A pool's state as upstream keeps it (`TeamPoolState`): its country, its queue, its map
/// (each slot's identity + 1, 0 its own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolSetup {
    /// `country`.
    pub country: u8,
    /// `queue`, `queued` of it.
    pub queue: Vec<u16>,
    /// `map`.
    pub map: Vec<u16>,
}

/// What a season end decided: the new offsets, the places kept (each country, division, team
/// word, place from 0, clubs), the qualifiers' grid's team words, the Serie D cup's arrivals,
/// the career club's animations, the promedio's history, the SEASON WINNERS page, the pools'
/// states (the started ones), the slots entering the groups, the top division's table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decided {
    /// The new offsets.
    pub scratch: Vec<i8>,
    /// The places kept.
    pub places: Vec<(u8, u16, u16, i32, i32)>,
    /// The grid after.
    pub grid: [u16; GRID],
    /// The arrivals.
    pub arrivals: Vec<(u8, u16)>,
    /// `_playPromotedAnimation`, `_playRelegatedAnimation`.
    pub animations: (bool, bool),
    /// `g_promedio`.
    pub promedio: PromedioSetup,
    /// `g_leagueWinners`.
    pub winners: WinnersSetup,
    /// `g_teamPool`'s started states.
    pub pools: Vec<PoolSetup>,
    /// The slots entering the groups from below (`s_enter`).
    pub entering: Vec<u16>,
    /// `LeaguePlayoffs_TopTable`'s team words.
    pub top: Vec<u16>,
    /// The new offsets after `LeagueGroups_Apply` (every league with groups, the decision's
    /// entering slots).
    pub applied: Vec<i8>,
}

/// World 2026-27's tables a season end reads: its leagues' play-offs, their promedio, its
/// leagues with groups, its pools, its national cups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonTables {
    /// `WorldData2627_LeaguePlayoffs`.
    pub playoffs: Vec<BakedPlayoffs>,
    /// `WorldData2627_Promedio`, by country.
    pub promedio: Vec<(u8, Vec<BakedPromedio>)>,
    /// `WorldData2627_LeagueGroups`.
    pub groups: Vec<BakedGroups>,
    /// `WorldData2627_TeamPools`.
    pub pools: Vec<BakedPool>,
    /// `WorldData2627_Cups`.
    pub cups: Vec<WorldCupEntry>,
}

/// A team file's load under the pools (`TeamPool_ApplyToFile`), World 2026-27's pools
/// answering: the pools' states (`g_teamPool`'s, each started, in order), the world's team files
/// and pool rosters served, its second files (the test's: `World_FileCountry`'s), the game, the
/// file and its records as loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplySetup {
    /// The pools' states.
    pub pools: Vec<PoolSetup>,
    /// The world's team files: each's number and records (`DataJson_LoadTeamFileForCountry`).
    pub files: Vec<(u8, Vec<[u8; POOL_TEAM_LEN]>)>,
    /// The world's rosters: each's name and records (`DataJson_LoadWorldTeamFile`).
    pub rosters: Vec<(String, Vec<[u8; POOL_TEAM_LEN]>)>,
    /// The second files: each country and its second.
    pub second_files: Vec<(u8, u8)>,
    /// `_gameType`: 4 a career.
    pub game: u16,
    /// The file loaded.
    pub file: u8,
    /// Its records.
    pub records: Vec<[u8; POOL_TEAM_LEN]>,
}

/// What a team file's load under the pools left: its records, the pools' started states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The file's records.
    pub records: Vec<[u8; POOL_TEAM_LEN]>,
    /// `g_teamPool`'s started states.
    pub pools: Vec<PoolSetup>,
}

impl Oracle {
    /// The load of `setup`'s file under its pools (`TeamPool_ApplyToFile`, from
    /// `TeamPool_Reset` and the states written).
    #[must_use]
    pub fn apply_to_file(&mut self, setup: &ApplySetup) -> Applied {
        ffi::team_pool::apply_to_file(setup)
    }

    /// World 2026-27's tables a season end reads (`World_Current` answering it for the read
    /// alone: nothing installed).
    #[must_use]
    pub fn world_2627_season_tables(&mut self) -> SeasonTables {
        ffi::league_playoffs::world_2627_season_tables()
    }

    /// Team file `country`'s first global number in this process (`_teamsCountryNumbers`).
    #[must_use]
    pub fn team_file_base(&mut self, country: u8) -> u16 {
        ffi::league_playoffs::team_file_base(country)
    }

    /// `country`'s season end of `setup` (`LeaguePlayoffs_Begin`, a `LeaguePlayoffs_KeepTable`
    /// a division, `LeaguePlayoffs_Decide`), World 2026-27's tables answering.
    #[must_use]
    pub fn decide(&mut self, setup: &DecideSetup) -> Decided {
        ffi::league_playoffs::decide(setup)
    }
}
