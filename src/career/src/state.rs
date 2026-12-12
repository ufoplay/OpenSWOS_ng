//! The career's state (docs/PLAN.md M7 #1): what upstream's career globals hold, as the save's
//! schema types it (D4, §3): the save's scalar table (`career_save::CareerScalars`, upstream
//! `s_career_scalars`) and the career club's record with its reserves (`_careerTeam`), fielding
//! its match line-up (the scalars' `_currentMatchPlayers`, `_careerNumPlayers`); its markets and
//! offers, upstream's records (the save's sections); the manager's record of each season (the
//! save's `season_informations`); the season's totals upstream keeps outside the save; and a
//! world's own parts (its components' states).

mod fresh;

use thiserror::Error;

use openswos_career_save_resource::{CareerScalars, SeasonInformation};
use openswos_common::Shared;
use openswos_competition::codes::GameKind;

use super::conti_season::ContiSeason;
use super::cup_record::CupSummary;
use super::retired_rows::RetiredRows;
use super::season_extra::SeasonExtras;
use super::selection::SELECTED_TEAMS;
use super::squads::SquadsState;
use super::uefa_qualifying::UefaQualifying;
use super::world_components::WorldSession;
use super::world_money::MoneyState;
use openswos_competition::league::split::SplitState;
use openswos_competition::league_playoffs::season_end::SeasonEndState;
use openswos_competition::national_cups::CupsState;
use openswos_competition::slot_cups::SlotCupsState;
use openswos_competition::states::StatesState;
use openswos_competition::team_pool::TeamPools;
use openswos_competition::uefa_coef::{Coefficients, Holders};
use openswos_competition::value::Prices;
use openswos_competition::world_playoff::{PlayoffState, StageTitles};
use openswos_sim::{
    CAREER_LINE_UP, CAREER_RECORD_LEN, CareerLineUp, KeeperDraws, MatchTeam, RECORD_LEN,
};

/// The career's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CareerState {
    /// The save's scalars (upstream's career globals the table names).
    pub scalars: CareerScalars,
    /// The career club's record and its 32 players' (`_careerTeam`, `CareerTeamEx`).
    pub club: Box<[u8; CAREER_RECORD_LEN]>,
    /// The season's totals, not saved.
    pub season: SeasonTotals,
    /// The markets and the offers.
    pub markets: Markets,
    /// The career's other teams.
    pub teams: Teams,
    /// The career's contests' copies as it changes them.
    pub contests: Contests,
    /// The manager's record of each season (`_seasonInformationsArray`, `CAREER_MAX_SEASONS`
    /// rows as upstream holds them; the save's `season_informations`), the season shown's the
    /// scalars' `current_season_showing`. A competition's name a row's lines give is empty for
    /// none (upstream's pointer null, as its loader makes an empty one).
    pub seasons: Shared<Vec<SeasonInformation>>,
    /// A world's own parts.
    pub world: WorldParts,
}

/// A world's own parts of the career (World 2026-27's components' states; the save's world
/// members): each pooled country's identities (`g_teamPool`), the keepers' injuries' generator
/// (`g_gkInjurySeed`), the club money, the squads past the 16, the state championships; the
/// career club's play-off and its stage titles, the leagues' stage tables, the season end's
/// state; the world's cups (its seasons, national cups, level's cup, Super Cups, summary, title
/// holders, first season's cup).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorldParts {
    /// The pools' identities.
    pub pools: TeamPools,
    /// The keepers' injuries' generator.
    pub keepers: KeeperDraws,
    /// Its club money's state.
    pub money: MoneyState,
    /// Its squads beyond the 16.
    pub squads: SquadsState,
    /// Its state championships.
    pub states: StatesState,
    /// The career club's own play-off (`g_worldPlayoff`).
    pub play_off: PlayoffState,
    /// The stage titles its division decided mid-season (`g_worldStageTitle`).
    pub stage_titles: StageTitles,
    /// Its split leagues' state: the leagues' stage tables (`g_leagueStages`, the only part
    /// saved), the head-to-head points, the stage due, the career league's stage knockout due
    /// (`s_pendStage`). A session's step lends it to the play apart
    /// ([`state_hooks`](super::state_hooks)), the state's own then empty.
    pub split: SplitState,
    /// The season end's knockouts, the promedio's history and the SEASON WINNERS page's
    /// record (`s_rules`, `g_promedio`, `g_leagueWinners`).
    pub season_end: SeasonEndState,
    /// The world's seasons and its national cups' state (`g_worldCups`).
    pub cups: CupsState,
    /// Its cups of the play-offs' slot: its level's cup, its Super Cups, its first season's cup
    /// (`g_worldCupD`, `g_worldSuperCup`, `g_ic2026`).
    pub slot_cups: SlotCupsState,
    /// The cups' summary (`g_cupRecord`).
    pub summary: CupSummary,
    /// The European cups' title holders (`_euroCupTitleHolderTeamId`,
    /// `_cupWinnersCupTitleHolderTeamId`, `_uefaCupTitleHolderTeamId`): the season end's
    /// (`Career_CopyEuroCupTeamGridAndTitleHolder`), saved in a world's own save alone.
    pub title_holders: Holders,
    /// Its other confederations' cups (`CT_ST`, `CT_ED`, `g_contiMainCup` and the engine's
    /// session state).
    pub conti: ContiSeason,
    /// Its UEFA coefficients (`g_uefaCoef`).
    pub coefficients: Coefficients,
    /// Its UEFA qualifying rounds (`g_uqState` and the season end's session state).
    pub qualifying: UefaQualifying,
    /// Its seasons' competition lines past the record's four (`s_extra`).
    pub season_extras: SeasonExtras,
    /// Its calendar's retired rows' contest names (`s_retired`).
    pub retired_rows: RetiredRows,
    /// What its components keep between a session's calls, never saved (upstream's statics a
    /// load leaves).
    pub session: WorldSession,
}

/// The career's contests' copies as the career changes them (upstream `_careerContests`' copies,
/// the rest of each its world's record): each copy's team list (`comp_copy_teamlists`: its
/// `{country, ordinal}` byte pairs, empty for a copy without one, in the contests' order), the
/// team counts the career sets in two copies (`comp_copy_dynamic`: World Cup qualifying group
/// 8's and Oceania's qualification's byte 13); a national coach's season's competitions
/// (`_careerCupPickList`, the save's `cup_pick_list`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Contests {
    /// Each copy's team list.
    pub team_lists: Shared<Vec<Vec<u8>>>,
    /// The two copies' team counts.
    pub dynamic: [u8; 2],
    /// A national coach's season's competitions.
    pub pick_list: [CupPick; PICK_LIST_LEN],
}

/// The entries of a national coach's season's competitions (upstream `_careerCupPickList[5]`).
pub const PICK_LIST_LEN: usize = 5;

/// An entry of a season's competitions, as a country's competition table lists them (upstream's
/// `_competitionsTable` rows and `_cupPick…` tables: the primary, its division's mark, the
/// secondary and tertiary, the end).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CupPick {
    /// None (a null pointer; the save's -3).
    #[default]
    Empty,
    /// A career contest's copy, by its index in the career index.
    Contest(u8),
    /// The primary's division mark (`-2`).
    Division,
    /// The list's end (`-1`).
    End,
}

/// The save's id of a [`CupPick::Division`] (`-2`).
const DIVISION_ID: i32 = -2;

/// The save's id of a [`CupPick::End`] (`-1`).
const END_ID: i32 = -1;

/// The save's id of a [`CupPick::Empty`] (`-3`).
const EMPTY_ID: i32 = -3;

impl CupPick {
    /// Its id in the save (`cup_pick_id`: a contest's index, -1 the end, -2 the division's mark,
    /// -3 none).
    #[must_use]
    pub fn id(self) -> i32 {
        match self {
            Self::Empty => EMPTY_ID,
            Self::Contest(index) => i32::from(index),
            Self::Division => DIVISION_ID,
            Self::End => END_ID,
        }
    }

    /// The entry of save id `id` (`cup_pick_ptr`), none for an id the save does not give a
    /// contest's index or a mark (upstream's -4, a pointer of no contest's copy, among them).
    #[must_use]
    pub fn of_id(id: i32) -> Option<Self> {
        match id {
            END_ID => Some(Self::End),
            DIVISION_ID => Some(Self::Division),
            EMPTY_ID => Some(Self::Empty),
            index => u8::try_from(index).ok().map(Self::Contest),
        }
    }
}

/// The career's other teams, upstream's records as the save writes them: the competitions'
/// selected teams (`_selectedTeams`, the scalars' `num_selected_teams_inner` of them counted),
/// the selection parked while a season's end plays others' (`savedTeamsBackupBuffer`),
/// the transfer market's (the TMD pool, `_tmdFileBuffer`, the scalars' `tmd_team_count` of them
/// counted), the menus' current team (`_currentTeam`, a career club's buffer: its record and 16
/// reserves); the world's team file loaded (`_teamFileBuffer`, not saved).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teams {
    /// The selected teams.
    pub selected: Shared<Vec<[u8; RECORD_LEN]>>,
    /// The transfer market's teams.
    pub tmd: Shared<Vec<[u8; RECORD_LEN]>>,
    /// The current team.
    pub current: Box<[u8; CAREER_RECORD_LEN]>,
    /// The team file loaded: none when none is, or when the career pool changed since
    /// (`_teamsLoaded`, `_lastLoadedExtNumber`'s 255).
    pub file: Option<TeamFile>,
    /// The selection parked.
    pub parked: Parked,
}

impl Default for Teams {
    /// None, the current team cleared, no team file loaded, none parked.
    fn default() -> Self {
        Self {
            selected: Shared::default(),
            tmd: Shared::default(),
            current: Box::new([0; CAREER_RECORD_LEN]),
            file: None,
            parked: Parked::default(),
        }
    }
}

/// The selection parked (upstream `savedTeamsBackupBuffer`, `SaveSelectedTeams`'): the teams
/// counted then, and the selected teams' records (upstream parks the whole array: past these
/// records, none's).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Parked {
    /// The selected teams counted.
    pub count: u16,
    /// The selected teams' records.
    pub records: Shared<Vec<[u8; RECORD_LEN]>>,
}

/// A world's team file as the career loaded it (`_teamFileBuffer`): its number
/// (`_lastLoadedExtNumber`), its records (each's global number set, the career's changes to its
/// teams on them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamFile {
    /// Its number.
    pub number: u8,
    /// Its records.
    pub records: Shared<Vec<[u8; RECORD_LEN]>>,
}

/// A team the career holds: the menus' current team, the career club, a selected team (its
/// place among them), a transfer market's team (its place in the pool).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HeldTeam {
    /// The menus' current team (`_currentTeam`).
    Current,
    /// The career club (`_careerTeam`).
    Club,
    /// A selected team.
    Selected(usize),
    /// A transfer market's team.
    Tmd(usize),
    /// A record of the team file loaded.
    File(usize),
}

/// A selected team's number when none is (`_selTeamNumber` 0xFFFF).
const NO_TEAM: u16 = u16::MAX;

/// The bytes of a foreign market player's record (`sizeof(MarketPlayer)`: his team's number,
/// his place in it, a pad byte, his player record).
pub const MARKET_PLAYER_LEN: usize = 42;

/// The foreign market's records in the original game (`CAREER_ORIG_FOREIGN_POOL`).
pub const ORIGINAL_FOREIGN_POOL: usize = 432;

/// The bytes of a transfer pool's record (`sizeof(PoolPlayer)`: his team's number, his place in
/// it, his team's name, his player record), the records of its file (`POOLPLAYER_COUNT`).
pub const POOL_RECORD_LEN: usize = 58;

/// See [`POOL_RECORD_LEN`].
pub const POOL_RECORDS: usize = 900;

/// The bytes of a transfer offer's record (`TransferOfferEntry`).
pub const TRANSFER_OFFER_LEN: usize = 14;

/// The transfer offers the table holds (`_transferOfferTable[70]`).
pub const TRANSFER_OFFERS: usize = 5;

/// The bytes of a job offer's record (`sizeof(JobOffer)`, `JOB_OFFER_BYTES`).
pub const JOB_OFFER_LEN: usize = 26;

/// The job offers each queue holds in the original game (`CAREER_ORIG_JOB_OFFERS`).
pub const ORIGINAL_JOB_OFFERS: usize = 5;

/// The career's markets and offers, upstream's records as the save writes them: the foreign
/// market's pool (`_careerForeignMarketPlayers`, as many records as the save's, the original's
/// 432 at least), the clubs' offers for the club's players (`_transferOfferTable`), the job
/// offers not yet shown and those shown (`_newJobOffers`, `_jobOffers`, the original's 5 at
/// least); the world's transfer pool as the career holds it (`_poolplyrDatBuffer`: its file's
/// records, none until loaded, `_poolplyrLoaded`; not saved).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Markets {
    /// The foreign market's pool.
    pub foreign_pool: Vec<[u8; MARKET_PLAYER_LEN]>,
    /// The transfer pool: none until loaded, then its file's records, the foreign market's
    /// players' records copied in.
    pub transfer_pool: Vec<[u8; POOL_RECORD_LEN]>,
    /// The transfer offers.
    pub transfer_offers: [[u8; TRANSFER_OFFER_LEN]; TRANSFER_OFFERS],
    /// The job offers not yet shown.
    pub new_job_offers: Vec<[u8; JOB_OFFER_LEN]>,
    /// The job offers.
    pub job_offers: Vec<[u8; JOB_OFFER_LEN]>,
}

impl Default for Markets {
    /// The original's sizes, every record cleared; the transfer pool not loaded.
    fn default() -> Self {
        Self {
            foreign_pool: vec![[0; MARKET_PLAYER_LEN]; ORIGINAL_FOREIGN_POOL],
            transfer_pool: Vec::new(),
            transfer_offers: [[0; TRANSFER_OFFER_LEN]; TRANSFER_OFFERS],
            new_job_offers: vec![[0; JOB_OFFER_LEN]; ORIGINAL_JOB_OFFERS],
            job_offers: vec![[0; JOB_OFFER_LEN]; ORIGINAL_JOB_OFFERS],
        }
    }
}

/// The season's running totals upstream keeps outside the save (src/swos_amiga_data_imports.c),
/// zeroed at the season's start (`InitializeCareerSeasonFinancials`).
///
/// Faithful to the original: the save leaves them, so a career loaded in a new process starts
/// them at zero, its weeks deducted (which the job offers and the season's review read) with
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeasonTotals {
    /// The weeks whose wages and running costs were deducted (`_seasonWeeksDeducted`).
    pub weeks_deducted: u16,
    /// The running costs deducted (`_seasonRunningCostsAccum`; written, never read).
    pub running_costs: i32,
    /// The running costs deducted, a second total (`_seasonRunningCostsAccum2`; written, never
    /// read).
    pub running_costs_again: i32,
    /// The wages deducted (`_seasonWagesAccum`; written, never read).
    pub wages: i32,
    /// The gate receipts credited (`_seasonGateReceiptsAccum`; written, never read).
    pub gate_receipts: i32,
    /// The gate receipts credited, a second total (`_seasonGateReceiptsAccum2`; written, never
    /// read).
    pub gate_receipts_again: i32,
    /// The matches whose gates were counted (`_seasonMatchReceiptsCount`; written, never read).
    pub match_receipts: u16,
}

/// Why the career's state cannot give its club.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CareerStateError {
    /// The club's match line-up is not its places' length (`_currentMatchPlayers`).
    #[error("the club's line-up holds {0} places, not 32")]
    LineUpLength(usize),
    /// A record is not the club's length.
    #[error("a record of {0} bytes is not the club's")]
    RecordLength(usize),
    /// More selected teams counted than the selection holds (upstream halts in
    /// `RestoreSelectedTeams`).
    #[error("{0} selected teams counted, more than the selection holds")]
    SelectedPastTeams(u16),
    /// The season shown past the seasons' rows (upstream reads or writes past its array).
    #[error("season {0} past the seasons' records")]
    SeasonPast(u16),
}

impl CareerState {
    /// The season shown's record (upstream `GetCurrentSeasonPointer`: the scalars'
    /// `current_season_showing`'s row).
    ///
    /// # Errors
    ///
    /// [`CareerStateError::SeasonPast`] past the seasons' rows.
    pub fn current_season(&self) -> Result<&SeasonInformation, CareerStateError> {
        let showing = self.scalars.current_season_showing;
        self.seasons
            .get(usize::from(showing))
            .ok_or(CareerStateError::SeasonPast(showing))
    }

    /// The season shown's record, to change, as [`Self::current_season`]'s.
    ///
    /// # Errors
    ///
    /// [`CareerStateError::SeasonPast`] past the seasons' rows.
    pub fn current_season_mut(&mut self) -> Result<&mut SeasonInformation, CareerStateError> {
        let showing = self.scalars.current_season_showing;
        self.seasons
            .get_mut(usize::from(showing))
            .ok_or(CareerStateError::SeasonPast(showing))
    }

    /// The selection parked (upstream `SaveSelectedTeams`): the teams counted and every
    /// selected team's record, none counted after.
    pub fn park_selected(&mut self) {
        let teams = &mut self.teams;
        let len = teams.selected.len().max(teams.parked.records.len());
        let mut records = teams.selected.clone();
        records.resize(len, [0; RECORD_LEN]);
        teams.parked = Parked {
            count: self.scalars.num_selected_teams_inner,
            records,
        };
        self.scalars.num_selected_teams_inner = 0;
    }

    /// The parked selection put back (upstream `RestoreSelectedTeams`): the teams counted
    /// then, every selected team's record (the parked; past them, none's); it stays parked.
    ///
    /// # Errors
    ///
    /// [`CareerStateError::SelectedPastTeams`] when more teams are counted now than the
    /// selection holds: upstream halts.
    pub fn restore_selected(&mut self) -> Result<(), CareerStateError> {
        let counted = self.scalars.num_selected_teams_inner;
        if usize::from(counted) > SELECTED_TEAMS {
            return Err(CareerStateError::SelectedPastTeams(counted));
        }
        let teams = &mut self.teams;
        let len = teams.selected.len().max(teams.parked.records.len());
        let mut records = teams.parked.records.clone();
        records.resize(len, [0; RECORD_LEN]);
        teams.selected = records;
        self.scalars.num_selected_teams_inner = teams.parked.count;
        Ok(())
    }

    /// The team of number `number` the career's cache holds (`findTeamInCache`): the menus'
    /// current team when it is its number (`_currentTeamNumber`), the career club during an
    /// automatic advance (`auto_advance`, `_careerAutoAdvanceInProgress`) by its record's number
    /// or by the club's (`_selTeamNumber`), else the first selected team of that number among
    /// those counted.
    #[must_use]
    pub fn cached_team(&self, number: u16, auto_advance: bool) -> Option<HeldTeam> {
        let scalars = &self.scalars;
        if number == scalars.current_team_number {
            return Some(HeldTeam::Current);
        }
        if auto_advance && number == u16::from_be_bytes([self.club[0], self.club[1]]) {
            return Some(HeldTeam::Club);
        }
        if number == scalars.sel_team_number {
            return Some(HeldTeam::Club);
        }
        let counted = usize::from(scalars.num_selected_teams_inner);
        self.teams
            .selected
            .iter()
            .take(counted)
            .position(|record| u16::from_be_bytes([record[0], record[1]]) == number)
            .map(HeldTeam::Selected)
    }

    /// The team of number `number` the career holds (`GetTeamPointer`, but for a team file's,
    /// the world's): its cache's, else the first transfer market's team of that number among those
    /// counted (`findTeamInTmdBuffer`).
    #[must_use]
    pub fn held_team(&self, number: u16, auto_advance: bool) -> Option<HeldTeam> {
        self.cached_team(number, auto_advance).or_else(|| {
            let counted = usize::from(self.scalars.tmd_team_count);
            self.teams
                .tmd
                .iter()
                .take(counted)
                .position(|record| u16::from_be_bytes([record[0], record[1]]) == number)
                .map(HeldTeam::Tmd)
        })
    }

    /// The valued players' prices of the team of number `number` the cache holds
    /// (`VerifyTeamLoaded`, which halts for another): what the money's and the board's units
    /// take as their `prices`.
    #[must_use]
    pub fn cached_prices(&self, number: u16, auto_advance: bool) -> Option<Prices> {
        let record = self.held_record(self.cached_team(number, auto_advance)?)?;
        let team = MatchTeam::selected(record);
        Some(std::array::from_fn(|slot| team.price(slot).cast_unsigned()))
    }

    /// The record of `team`: a selected, a transfer market's or the team file's team's, or the
    /// first 684 bytes of the current team's or the club's buffer.
    #[must_use]
    pub fn held_record(&self, team: HeldTeam) -> Option<&[u8; RECORD_LEN]> {
        match team {
            HeldTeam::Current => self.teams.current.first_chunk::<RECORD_LEN>(),
            HeldTeam::Club => self.club.first_chunk::<RECORD_LEN>(),
            HeldTeam::Selected(at) => self.teams.selected.get(at),
            HeldTeam::Tmd(at) => self.teams.tmd.get(at),
            HeldTeam::File(at) => self.teams.file.as_ref()?.records.get(at),
        }
    }

    /// The record of `team` to change, as [`Self::held_record`]'s.
    #[must_use]
    pub fn held_record_mut(&mut self, team: HeldTeam) -> Option<&mut [u8; RECORD_LEN]> {
        match team {
            HeldTeam::Current => self.teams.current.first_chunk_mut::<RECORD_LEN>(),
            HeldTeam::Club => self.club.first_chunk_mut::<RECORD_LEN>(),
            HeldTeam::Selected(at) => self.teams.selected.get_mut(at),
            HeldTeam::Tmd(at) => self.teams.tmd.get_mut(at),
            HeldTeam::File(at) => self.teams.file.as_mut()?.records.get_mut(at),
        }
    }

    /// The career club as the match and the simulated results read it: its record, fielding
    /// the scalars' line-up and players.
    ///
    /// # Errors
    ///
    /// [`CareerStateError::LineUpLength`] when the scalars' line-up is not 32 places.
    pub fn club_team(&self) -> Result<MatchTeam, CareerStateError> {
        Ok(MatchTeam::career(&self.club, self.line_up()?))
    }

    /// The club's record set to `team`'s (the club after a match or a simulated result).
    ///
    /// # Errors
    ///
    /// [`CareerStateError::RecordLength`] when `team` is not a career club's record.
    pub fn set_club(&mut self, team: &MatchTeam) -> Result<(), CareerStateError> {
        *self.club = Self::record_of(team)?;
        Ok(())
    }

    /// The career team's number when a competition's copy of it plays as it (upstream
    /// src/teams.c `CareerTeam_Is` past its pointer test: a national team is its file's record
    /// in its competitions): a career's game (`_gameType`), a team selected (`_selTeamNumber`)
    /// that is not the menus' current one (`_currentTeamNumber`, whose record is `_currentTeam`);
    /// none.
    #[must_use]
    pub fn career_copy(&self) -> Option<u16> {
        let scalars = &self.scalars;
        let team = scalars.sel_team_number;
        (GameKind::from(scalars.game_type) == GameKind::Career
            && team != NO_TEAM
            && team != scalars.current_team_number)
            .then_some(team)
    }

    /// Whether upstream's `GetPlayer` reaches the club's players (`GetPlayer(_selTeamNumber, …)`)
    /// in the menus' current team: when it is the club (`_currentTeamNumber`); else in the club's
    /// record.
    #[must_use]
    pub fn club_players_in_current(&self) -> bool {
        self.scalars.current_team_number == self.scalars.sel_team_number
    }

    /// The order upstream's `GetPlayerAtIndex` reaches the club's players by
    /// (`GetPlayerAtIndex(_selTeamNumber, …)`): the menus' current team's positions
    /// (`_playerPositions`) when it is the club ([`Self::club_players_in_current`]), else the
    /// club's line-up (`_currentMatchPlayers`).
    #[must_use]
    pub fn club_order(&self) -> &[u8] {
        if self.club_players_in_current() {
            &self.scalars.player_positions
        } else {
            &self.scalars.current_match_players
        }
    }

    /// The club's players where upstream's `GetPlayer` reaches them
    /// ([`Self::club_players_in_current`]), fielding the scalars' line-up.
    ///
    /// # Errors
    ///
    /// [`CareerStateError::LineUpLength`] when the scalars' line-up is not 32 places.
    pub fn club_players(&self) -> Result<MatchTeam, CareerStateError> {
        let buffer = if self.club_players_in_current() {
            &self.teams.current
        } else {
            &self.club
        };
        Ok(MatchTeam::career(buffer, self.line_up()?))
    }

    /// The buffer [`Self::club_players`] reads set to `team`'s.
    ///
    /// # Errors
    ///
    /// [`CareerStateError::RecordLength`] when `team` is not a career club's record.
    pub fn set_club_players(&mut self, team: &MatchTeam) -> Result<(), CareerStateError> {
        let record = Self::record_of(team)?;
        if self.club_players_in_current() {
            *self.teams.current = record;
        } else {
            *self.club = record;
        }
        Ok(())
    }

    /// The scalars' line-up and players.
    fn line_up(&self) -> Result<CareerLineUp, CareerStateError> {
        let line_up = &self.scalars.current_match_players;
        let order: [u8; CAREER_LINE_UP] = line_up
            .as_slice()
            .try_into()
            .map_err(|_| CareerStateError::LineUpLength(line_up.len()))?;
        Ok(CareerLineUp {
            order,
            players: self.scalars.career_num_players,
            form_modifiers: self.form_modifiers(),
        })
    }

    /// The club's records' form modifiers (`_playerFormModifiers`): a record the state holds
    /// none for has 0, upstream's before any is set.
    pub(super) fn form_modifiers(&self) -> [u8; CAREER_LINE_UP] {
        let modifiers = &self.scalars.player_form_modifiers;
        std::array::from_fn(|slot| modifiers.get(slot).copied().unwrap_or_default())
    }

    /// `team`'s image as a career club's record.
    fn record_of(team: &MatchTeam) -> Result<[u8; CAREER_RECORD_LEN], CareerStateError> {
        let image = team.image();
        image
            .try_into()
            .map_err(|_| CareerStateError::RecordLength(image.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selection_parks_and_comes_back_whole() {
        let mut state = state();
        state.teams.selected = vec![[1; RECORD_LEN], [2; RECORD_LEN]].into();
        state.teams.parked = Parked {
            count: 9,
            records: vec![[7; RECORD_LEN]; 3].into(),
        };
        state.scalars.num_selected_teams_inner = 2;
        state.park_selected();
        assert_eq!(
            state.scalars.num_selected_teams_inner, 0,
            "none counted after"
        );
        assert_eq!(
            state.teams.parked,
            Parked {
                count: 2,
                records: vec![[1; RECORD_LEN], [2; RECORD_LEN], [0; RECORD_LEN]].into(),
            },
            "the whole selection, past it none's"
        );
        state.teams.selected = vec![[5; RECORD_LEN]; 4].into();
        state.scalars.num_selected_teams_inner = 4;
        state.restore_selected().expect("put back");
        assert_eq!(state.scalars.num_selected_teams_inner, 2);
        assert_eq!(
            *state.teams.selected,
            [
                [1; RECORD_LEN],
                [2; RECORD_LEN],
                [0; RECORD_LEN],
                [0; RECORD_LEN]
            ]
        );
        assert_eq!(state.teams.parked.count, 2, "it stays parked");
    }

    #[test]
    fn a_count_past_the_selection_does_not_come_back() {
        let mut state = state();
        let past = u16::try_from(SELECTED_TEAMS).expect("a word") + 1;
        state.scalars.num_selected_teams_inner = past - 1;
        assert_eq!(state.restore_selected(), Ok(()));
        state.scalars.num_selected_teams_inner = past;
        assert_eq!(
            state.restore_selected(),
            Err(CareerStateError::SelectedPastTeams(past))
        );
    }

    fn state() -> CareerState {
        let scalars = CareerScalars {
            current_match_players: (0..32).collect(),
            career_num_players: 20,
            ..CareerScalars::default()
        };
        let mut club = Box::new([0; CAREER_RECORD_LEN]);
        club[0] = 7;
        CareerState {
            scalars,
            club,
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: vec![SeasonInformation::default(); 2].into(),
            world: Default::default(),
        }
    }

    #[test]
    fn a_career_s_selected_team_not_the_menus_current_is_the_one_its_copy_plays_as() {
        let mut state = state();
        state.scalars.game_type = GameKind::Career.into();
        state.scalars.sel_team_number = 0x5004;
        state.scalars.current_team_number = 0x0A02;
        assert_eq!(state.career_copy(), Some(0x5004));
        state.scalars.current_team_number = 0x5004;
        assert_eq!(state.career_copy(), None, "the menus' current team");
        state.scalars.current_team_number = 0x0A02;
        state.scalars.sel_team_number = NO_TEAM;
        assert_eq!(state.career_copy(), None, "none selected");
        state.scalars.sel_team_number = 0x5004;
        state.scalars.game_type = GameKind::Season.into();
        assert_eq!(state.career_copy(), None, "a season's game");
    }

    #[test]
    fn the_season_shown_is_its_row() {
        let mut state = state();
        state.scalars.current_season_showing = 1;
        state.current_season_mut().expect("a row").club_no = 9;
        assert_eq!(state.seasons[1].club_no, 9);
        assert_eq!(state.current_season().expect("a row").club_no, 9);
        state.scalars.current_season_showing = 2;
        assert_eq!(state.current_season(), Err(CareerStateError::SeasonPast(2)));
        assert_eq!(
            state.current_season_mut().map(|_| ()),
            Err(CareerStateError::SeasonPast(2))
        );
    }

    #[test]
    fn the_club_fields_the_scalars_line_up() {
        let state = state();
        let team = state.club_team().expect("a club");
        assert_eq!(team.image()[0], 7);
        assert_eq!(
            team.career_line_up().map(|line_up| line_up.players),
            Some(20)
        );
        assert_eq!(team.line_up(31), Some(31));
        let mut short = state.clone();
        short.scalars.current_match_players.pop();
        assert_eq!(short.club_team(), Err(CareerStateError::LineUpLength(31)));
    }

    #[test]
    fn the_club_is_set_back_from_a_career_record() {
        let mut state = state();
        let mut image = [0; CAREER_RECORD_LEN];
        image[1] = 9;
        let team = MatchTeam::career(
            &image,
            CareerLineUp {
                order: [0; CAREER_LINE_UP],
                players: 1,
                form_modifiers: [0; CAREER_LINE_UP],
            },
        );
        state.set_club(&team).expect("a career's record");
        assert_eq!(state.club[1], 9);
        let selected = MatchTeam::selected(&[0; openswos_sim::RECORD_LEN]);
        assert_eq!(
            state.set_club(&selected),
            Err(CareerStateError::RecordLength(openswos_sim::RECORD_LEN))
        );
    }

    #[test]
    fn the_club_s_players_are_the_current_team_s_when_it_is_the_club() {
        let mut state = state();
        state.scalars.sel_team_number = 0x0B01;
        state.teams.current[0] = 8;
        let line_up = MatchTeam::career(&[0; CAREER_RECORD_LEN], state.line_up().expect("32"));
        assert!(!state.club_players_in_current());
        assert_eq!(state.club_players().map(|team| team.image()[0]), Ok(7));
        let mut changed = state.clone();
        changed
            .set_club_players(&line_up)
            .expect("a career's record");
        assert_eq!((changed.club[0], changed.teams.current[0]), (0, 8));
        state.scalars.player_positions = vec![9; CAREER_LINE_UP];
        assert_eq!(
            state.club_order(),
            state.scalars.current_match_players.as_slice()
        );
        state.scalars.current_team_number = 0x0B01;
        assert!(state.club_players_in_current());
        assert_eq!(state.club_order(), [9; CAREER_LINE_UP]);
        assert_eq!(state.club_players().map(|team| team.image()[0]), Ok(8));
        state.set_club_players(&line_up).expect("a career's record");
        assert_eq!((state.club[0], state.teams.current[0]), (7, 0));
        let selected = MatchTeam::selected(&[0; RECORD_LEN]);
        assert_eq!(
            state.set_club_players(&selected),
            Err(CareerStateError::RecordLength(RECORD_LEN))
        );
    }

    #[test]
    fn a_pick_s_save_id_round_trips() {
        for pick in [
            CupPick::Empty,
            CupPick::Contest(0),
            CupPick::Contest(47),
            CupPick::Division,
            CupPick::End,
        ] {
            assert_eq!(CupPick::of_id(pick.id()), Some(pick));
        }
        assert_eq!(CupPick::Contest(5).id(), 5);
        assert_eq!(CupPick::End.id(), -1);
        assert_eq!(CupPick::Division.id(), -2);
        assert_eq!(CupPick::Empty.id(), -3);
        assert_eq!(CupPick::of_id(-4), None);
        assert_eq!(CupPick::of_id(256), None);
        assert_eq!(
            Contests::default().pick_list,
            [CupPick::Empty; PICK_LIST_LEN]
        );
    }

    #[test]
    fn a_team_is_found_where_the_career_holds_it() {
        let mut state = state();
        state.scalars.sel_team_number = 0x0B01;
        state.scalars.current_team_number = 0x0C02;
        let mut selected = [0; RECORD_LEN];
        selected[..2].copy_from_slice(&[0x0A, 0x03]);
        selected[76 + 32] = 9;
        state.teams.selected = vec![[0; RECORD_LEN], selected].into();
        state.scalars.num_selected_teams_inner = 2;
        let mut tmd = [0; RECORD_LEN];
        tmd[..2].copy_from_slice(&[0x0D, 0x04]);
        state.teams.tmd = vec![tmd].into();
        state.scalars.tmd_team_count = 1;
        assert_eq!(state.cached_team(0x0C02, false), Some(HeldTeam::Current));
        assert_eq!(state.cached_team(0x0B01, false), Some(HeldTeam::Club));
        assert_eq!(
            state.cached_team(0x0A03, false),
            Some(HeldTeam::Selected(1))
        );
        assert_eq!(
            state.cached_team(0x0D04, false),
            None,
            "the market's: not cached"
        );
        assert_eq!(state.held_team(0x0D04, false), Some(HeldTeam::Tmd(0)));
        assert_eq!(
            state.cached_prices(0x0A03, false).map(|prices| prices[0]),
            Some(9)
        );
        state.scalars.num_selected_teams_inner = 1;
        assert_eq!(state.cached_team(0x0A03, false), None, "past those counted");
        state.club[..2].copy_from_slice(&[0x0E, 0x05]);
        assert_eq!(
            state.cached_team(0x0E05, true),
            Some(HeldTeam::Club),
            "by its record's"
        );
        assert_eq!(state.cached_team(0x0E05, false), None);
    }
}
