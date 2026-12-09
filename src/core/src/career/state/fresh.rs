//! A new career's storage (docs/PLAN.md M8 #5c): upstream's career globals as a process starts
//! them, before its first career: every array its size, every byte zero (C's statics), no team
//! file loaded, the transfer pool not loaded. A career begins on it (`InitCareer`).

use openswos_career_save_resource::{CareerScalars, SeasonInformation};

use super::{CareerState, Contests, Markets, Parked, SeasonTotals, Teams, WorldParts};
use crate::career::calendar::KEY_CACHE_SAVED;
use crate::career::european_entries::TMD_POOL;
use crate::career::params::{FOREIGN_LISTING, SEASONS, TRANSFER_LIST};
use crate::career::season_scratch::GLOBAL_TEAM_NUMBERS;
use crate::career::selection::SELECTED_TEAMS;
use crate::competition::slot::SLOT_LEN;
use crate::sim::{CAREER_LINE_UP, CAREER_RECORD_LEN, RECORD_LEN};

/// The club's line-up's places, and each array upstream keeps a place of (`_currentMatchPlayers`,
/// `_playerPositions`, `_weeklyWageByPlayerIndex`, …: 32).
const PLACES: usize = CAREER_LINE_UP;

/// The board's confidence's last reviews (`_boardConfidenceHistory[4]`).
const CONFIDENCE_HISTORY: usize = 4;

/// The players' statistics removed with them (`_removedPlayerStatAccum`: one word).
const REMOVED_STATS: usize = 1;

/// The unavailable players' list's bytes (`_careerUnavailablePlayerList[16]`).
const UNAVAILABLE_LIST: usize = 16;

/// A season game's squads' team numbers (`_seasonSquadTeamNumbers[24]`).
const SEASON_SQUADS: usize = 24;

/// The training match's saved tactics' bytes (`_trainingMatchSavedTactics[2]`).
const SAVED_TACTICS: usize = 2;

/// The competitions' slots' last matches' bytes (`_careerLastMatchIndexByCompetitionSlot[256]`).
const LAST_MATCHES: usize = 256;

/// The teams' budget ranks' bytes (`_teamBudgetRankTable[128]`).
const BUDGET_RANKS: usize = 128;

/// The bytes of a foreign listing's entry (`CAREER_MARKET_ENTRY_SIZE`).
const LISTING_ENTRY: usize = 4;

/// The home market's bytes (`_homeMarketPlayers[100]`).
const HOME_MARKET: usize = 100;

/// The primary competition's league's team ids' bytes (`leagueTeamIds`, 288).
const LEAGUE_TEAM_IDS: usize = 288;

/// The primary competition's cup's team ids' bytes (`cupTeamIds`, 2310).
const CUP_TEAM_IDS: usize = 2310;

/// The primary competition's tournament's team ids' bytes (`tourn.teamIds`, 148).
const TOURNAMENT_TEAM_IDS: usize = 148;

/// The unavailable players' lookup's bytes (`_careerUnavailablePlayerLookupTable[80]`).
const UNAVAILABLE_LOOKUP: usize = 80;

/// The unavailable players' names' bytes (`_careerUnavailablePlayerNames[340]`).
const UNAVAILABLE_NAMES: usize = 340;

impl CareerState {
    /// A new career's storage: upstream's career globals as a process starts them (C's statics,
    /// zero), each array its size (the seasons' rows `CAREER_MAX_SEASONS`, the transfer market's
    /// and the selection's teams, the foreign market's original pool, the slots, the listings'
    /// largest; the calendar's key cache as a save holds it, grown when an entry needs the
    /// room), no team file loaded, the transfer pool not loaded, the contests' copies none (a
    /// career begun makes them its templates), no world part's state.
    #[must_use]
    pub fn fresh() -> Self {
        let slot = || vec![0; SLOT_LEN];
        let scalars = CareerScalars {
            weekly_wage_by_player_index: vec![0; PLACES],
            player_form_modifiers: vec![0; PLACES],
            board_confidence_history: vec![0; CONFIDENCE_HISTORY],
            removed_player_stat_accum: vec![0; REMOVED_STATS],
            career_unavailable_player_list: vec![0; UNAVAILABLE_LIST],
            current_match_players: vec![0; PLACES],
            season_squad_team_numbers: vec![0; SEASON_SQUADS],
            player_positions: vec![0; PLACES],
            training_match_saved_players: vec![0; PLACES],
            training_match_saved_shirt_nums: vec![0; PLACES],
            training_match_saved_tactics: vec![0; SAVED_TACTICS],
            last_match_players: vec![0; PLACES],
            last_match_saved_shirt_nums: vec![0; PLACES],
            career_last_match_index_by_competition_slot: vec![0; LAST_MATCHES],
            team_budget_rank_table: vec![0; BUDGET_RANKS],
            players_on_transfer_market: None,
            players_on_transfer_market_ids: Some(vec![0; usize::from(TRANSFER_LIST.1)]),
            foreign_market_players: vec![0; usize::from(FOREIGN_LISTING.1) * LISTING_ENTRY],
            home_market_players: vec![0; HOME_MARKET],
            diy_league_season_state_table: vec![0; GLOBAL_TEAM_NUMBERS],
            diy_team_id_list_type_0: vec![0; LEAGUE_TEAM_IDS],
            diy_team_id_list_type_1: vec![0; CUP_TEAM_IDS],
            diy_team_id_list_type_2: vec![0; TOURNAMENT_TEAM_IDS],
            primary_competition_context: slot(),
            competition_context: slot(),
            tertiary_competition_context: slot(),
            diy_competition_context: slot(),
            euro_cups_competition_context: slot(),
            team_selection_key_cache: vec![0; KEY_CACHE_SAVED],
            career_unavailable_player_lookup_table: vec![0; UNAVAILABLE_LOOKUP],
            career_unavailable_player_names: vec![0; UNAVAILABLE_NAMES],
            ..CareerScalars::default()
        };
        Self {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams {
                selected: vec![[0; RECORD_LEN]; SELECTED_TEAMS],
                tmd: vec![[0; RECORD_LEN]; TMD_POOL],
                parked: Parked {
                    count: 0,
                    records: vec![[0; RECORD_LEN]; SELECTED_TEAMS],
                },
                ..Teams::default()
            },
            contests: Contests::default(),
            seasons: vec![SeasonInformation::default(); usize::from(SEASONS.1)],
            world: WorldParts::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::slots::CareerSlot;

    #[test]
    fn a_new_career_s_storage_is_zero_and_holds_upstream_s_arrays() {
        let fresh = CareerState::fresh();
        assert_eq!(fresh.seasons.len(), usize::from(SEASONS.1));
        assert_eq!(fresh.teams.tmd.len(), TMD_POOL);
        assert_eq!(fresh.teams.selected.len(), SELECTED_TEAMS);
        assert_eq!(fresh.teams.file, None);
        assert!(
            fresh.markets.transfer_pool.is_empty(),
            "the pool not loaded"
        );
        assert!(fresh.club.iter().all(|&byte| byte == 0));
        let scalars = &fresh.scalars;
        assert_eq!(scalars.current_match_players, vec![0; PLACES]);
        assert_eq!(scalars.team_selection_key_cache.len(), KEY_CACHE_SAVED);
        assert_eq!(
            scalars.diy_league_season_state_table.len(),
            GLOBAL_TEAM_NUMBERS
        );
        for slot in [
            CareerSlot::Primary,
            CareerSlot::Secondary,
            CareerSlot::Tertiary,
            CareerSlot::EuroCups,
            CareerSlot::Diy,
        ] {
            let buffer = slot.buffer(&fresh).expect("a slot's image");
            assert!(buffer.image().iter().all(|&byte| byte == 0), "{slot:?}");
        }
    }
}
