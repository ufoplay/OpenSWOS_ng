//! A world's state championships at the season end (upstream src/states.c `States_SeasonEnd`
//! over src/state_sim.c and src/state_pool.c): a country's states simulated and its state pools
//! run, World 2026-27's tables answering (`World_States`, `World_TeamPools`: its tables,
//! `World_Current` answering it for each call alone); what the season end leaves read back.

use crate::Oracle;
use crate::ffi;
use crate::season_end::PoolSetup;
use crate::tables::BakedStates;

/// The state pools' state as upstream keeps it (include/state_pool.h `StatePoolState`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatePoolsSetup {
    /// `init`.
    pub started: [u8; 8],
    /// `qn`.
    pub queued: [u8; 20],
    /// `q`.
    pub queues: [u16; 192],
    /// `ovr`.
    pub overrides: [[u16; 16]; 20],
    /// `maps`.
    pub identities: [u16; 640],
}

/// A career's state championships as upstream keeps them: the pools, `g_stateChampions`,
/// `g_stateSeasons`, `g_stateCup`, `g_stateRank0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatesSetup {
    /// `RI_STATE`.
    pub pools: StatePoolsSetup,
    /// `g_stateChampions`.
    pub champions: [u16; 13],
    /// `g_stateSeasons`.
    pub seasons: u16,
    /// `g_stateCup`.
    pub played: u8,
    /// `g_stateRank0`.
    pub played_ranking: [u8; 36],
}

/// A country's season end of the state championships: the career's states, the team pools'
/// states (`g_teamPool`'s, each started), the season's league offsets
/// (`_diyLeagueSeasonStateTable`), the career club's team word (`_selTeamNumber`) and global
/// number (`_careerTeam`'s), the country.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonEndSetup {
    /// The career's states.
    pub states: StatesSetup,
    /// The team pools' states.
    pub team_pools: Vec<PoolSetup>,
    /// The season's league offsets.
    pub offsets: Vec<u8>,
    /// The career club's team word.
    pub career_team: u16,
    /// Its global number.
    pub career_global: u16,
    /// The country.
    pub country: u8,
}

/// What a season end of the state championships left: the career's states, the team pools'
/// started states, the rankings (`s_rank`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonEnded {
    /// The career's states.
    pub states: StatesSetup,
    /// The team pools' started states.
    pub team_pools: Vec<PoolSetup>,
    /// The rankings' bytes.
    pub rankings: Vec<u8>,
}

/// The career club's state contest asked for (`States_SlotContest`, or `States_RestoreContest`
/// for a loaded career's): the state pools' overrides (`RI_STATE.ovr`), the state the career
/// plays (`g_stateCup`), the career club's team word (`_selTeamNumber`), whether a national
/// coach's career, which of the two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestSetup {
    /// `RI_STATE.ovr`.
    pub overrides: [[u16; 16]; 20],
    /// `g_stateCup`.
    pub played: u8,
    /// `_selTeamNumber`.
    pub career_team: u16,
    /// `_isNationalSelector`.
    pub national: bool,
    /// `States_RestoreContest`, else `States_SlotContest`.
    pub restore: bool,
}

/// A state contest's record (`s_state`, a `CompetitionTournament`): its header's bytes
/// (`CompTournamentHeader`), its round rules, its names, its seeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestRecord {
    /// `header`, its 34 bytes.
    pub header: Vec<u8>,
    /// `roundRuleFlags`.
    pub round_rules: [u8; 6],
    /// `name`.
    pub names: [String; 2],
    /// `teamSeedList`: each its country's byte, its ordinal.
    pub seeds: Vec<[u8; 2]>,
}

/// What a contest asked for answers: its record (none for none), the state the career then
/// plays (`g_stateCup`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestRead {
    /// The record.
    pub record: Option<ContestRecord>,
    /// `g_stateCup`.
    pub played: u8,
}

/// One of the state contest's hooks in the engine (src/states.c's S2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContestHook {
    /// `States_StageDays` of a stage of `groups` groups of `per_group`, the tournament's id
    /// its competition's.
    StageDays {
        /// `groups`.
        groups: u16,
        /// `perGroup`.
        per_group: u16,
    },
    /// `States_StageStart`.
    StageStart,
    /// `States_Pair`.
    Pair,
    /// `States_GroupsEnd` of the tournament (`after` 1).
    GroupsEnd,
    /// `States_KnockoutStart`.
    KnockoutStart,
    /// `States_KnockoutEnd`.
    KnockoutEnd,
}

/// The bytes of the played ranking (`g_stateRank0`).
pub const RANKING_LEN: usize = 36;

/// The merit order's rows (`s_merit`).
pub const MERIT_LEN: usize = 64;

/// The round's list (`s_sb`).
pub const ROUND_LEN: usize = 48;

/// The contest's state around a hook: src/states.c's globals and statics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestLists {
    /// `g_stateRank0`.
    pub ranking: [u8; RANKING_LEN],
    /// `s_merit`.
    pub merit: [u8; MERIT_LEN],
    /// `s_meritN`.
    pub merit_count: u8,
    /// `s_sb`.
    pub round: [u8; ROUND_LEN],
}

/// What a hook runs over.
#[derive(Debug, Clone)]
pub struct HookSetup {
    /// `RI_STATE.ovr`.
    pub overrides: [[u16; 16]; 20],
    /// `g_stateCup`.
    pub played: u8,
    /// The lists.
    pub lists: ContestLists,
    /// `_selTeamNumber`.
    pub career_team: u16,
    /// `_isNationalSelector`.
    pub national: bool,
    /// `_diyFileBufferCopy`'s image.
    pub tournament: Box<[u8; crate::tournament::STATE_LEN]>,
    /// `_diyCompetitionStart`'s image.
    pub competition: Box<[u8; crate::running::IMAGE_LEN]>,
    /// The hook.
    pub hook: ContestHook,
}

/// What a hook leaves: its answer (`States_StageDays`' days, `States_Pair`'s 1 or 0; 0 of the
/// others), `States_Pair`'s rows when it answered, the lists, `_diyCompetitionStart`'s image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookRead {
    /// The answer.
    pub answer: i32,
    /// The pair's rows.
    pub rows: Option<(usize, usize)>,
    /// The lists.
    pub lists: ContestLists,
    /// `_diyCompetitionStart`'s image.
    pub competition: Box<[u8; crate::running::IMAGE_LEN]>,
}

/// The career club's state contest the engine plays (src/states.c's globals as a career that
/// plays it sets them; its lists a new session's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineSetup {
    /// `RI_STATE.ovr`.
    pub overrides: [[u16; 16]; 20],
    /// `g_stateCup`.
    pub played: u8,
    /// `_selTeamNumber` while a hook runs.
    pub career_team: u16,
}

impl Oracle {
    /// The engine's state-contest hooks (`States_StageDays`, `States_StageStart`, `States_Pair`,
    /// `States_GroupsEnd`, `States_KnockoutStart`, `States_KnockoutEnd`) upstream's from now on,
    /// under `setup`'s globals and World 2026-27's tables (the lock's reset: none again).
    pub fn set_state_contest(&mut self, setup: &EngineSetup) {
        ffi::states::set_engine(setup);
    }

    /// The state contest's lists now: the played ranking, the merit order, the round's list.
    #[must_use]
    pub fn state_contest_lists(&mut self) -> ContestLists {
        ffi::states::lists()
    }

    /// `setup`'s hook of the state contest, World 2026-27's tables answering.
    #[must_use]
    pub fn states_hook(&mut self, setup: &HookSetup) -> HookRead {
        ffi::states::hook(setup)
    }

    /// `setup`'s state contest (`States_SlotContest` or `States_RestoreContest`), World
    /// 2026-27's tables answering, upstream's `_euroCup` its template.
    #[must_use]
    pub fn states_contest(&mut self, setup: &ContestSetup) -> ContestRead {
        ffi::states::contest(setup)
    }

    /// World 2026-27's state championships as compiled, by country (`World_Current` answering
    /// it for the read alone: nothing installed).
    #[must_use]
    pub fn world_2627_states(&mut self) -> Vec<BakedStates> {
        ffi::states::world_2627_states()
    }

    /// `setup`'s season end of the state championships (`States_SeasonEnd`), World 2026-27's
    /// tables answering.
    #[must_use]
    pub fn states_season_end(&mut self, setup: &SeasonEndSetup) -> SeasonEnded {
        ffi::states::season_end(setup)
    }
}
