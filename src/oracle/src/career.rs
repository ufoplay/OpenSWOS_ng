//! The career's state (M7 #1): upstream's career globals set and read by its save's scalar table
//! (src/save_format_json.c `s_career_scalars`), each field as the save writes and loads it.

use openswos_career_save_resource::SeasonInformation;
use openswos_competition_save_resource::CompetitionKind;

use crate::Oracle;
use crate::ffi;

/// The career club's record's bytes (`_careerTeam`: a team file's header and 32 players').
pub const CLUB_RECORD: usize = 1292;

/// A career scalar's kind (the table's field type).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalarKind {
    /// `FLD_U8`.
    U8,
    /// `FLD_S8`.
    S8,
    /// `FLD_U16`.
    U16,
    /// `FLD_S16`.
    S16,
    /// `FLD_U32`.
    U32,
    /// `FLD_S32`.
    S32,
    /// `FLD_STR`: a string ended within its bytes.
    Text,
    /// `FLD_BYTES`: its bytes.
    Bytes,
    /// `FLD_U16_ARRAY`: words of 16 bits.
    Words16,
    /// `FLD_U32_ARRAY`: words of 32 bits.
    Words32,
}

/// A career scalar's field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScalarField {
    /// Its name (the save's).
    pub name: String,
    /// Its kind.
    pub kind: ScalarKind,
    /// Its bytes: a string's, a buffer's, an array's.
    pub size: usize,
}

/// A career scalar's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScalarValue {
    /// A number's.
    Number(i64),
    /// A string's (to its end) or a buffer's.
    Bytes(Vec<u8>),
    /// An array's words.
    Words(Vec<u32>),
}

/// The career's markets' records: the foreign market's pool, the transfer offers, the job
/// offers not yet shown, the job offers (upstream's `MarketPlayer`, `TransferOfferEntry`,
/// `JobOffer` records).
pub type MarketRecords = ffi::career::MarketRecords;

/// The career's other teams' records: the selected teams, the transfer market's, the current
/// team (upstream's `TeamFileEx` records, the current team a career club's buffer), the team
/// file loaded.
pub type TeamRecords = ffi::career::TeamRecords;

/// The season's totals upstream keeps outside the save (src/swos_amiga_data_imports.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeasonTotals {
    /// `_seasonWeeksDeducted`.
    pub weeks_deducted: u16,
    /// `_seasonRunningCostsAccum`.
    pub running_costs: i32,
    /// `_seasonRunningCostsAccum2`.
    pub running_costs_again: i32,
    /// `_seasonWagesAccum`.
    pub wages: i32,
    /// `_seasonGateReceiptsAccum`.
    pub gate_receipts: i32,
    /// `_seasonGateReceiptsAccum2`.
    pub gate_receipts_again: i32,
    /// `_seasonMatchReceiptsCount`.
    pub match_receipts: u16,
}

/// A career function of upstream's (src/career_status.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CareerFn {
    /// `ClampNewBalanceAndUpdateClubStatus`.
    ClampBalance,
    /// `ClearOverdraftStateIfRecovered`.
    ClearOverdraft,
    /// `ApplyWeeklyFinancialDeductions`, a world's weekly income crediting `credit` each week.
    DeductWeeks {
        /// The weekly income's credit.
        credit: i32,
    },
    /// `Career_UpdatePlayerWeeklyWageCache` of the club's player of record `slot`.
    UpdateWage {
        /// The player's record.
        slot: u16,
    },
    /// `Career_RemovePlayerWeeklyWageAndRecalcWeeklyWages` of the club's player of record
    /// `slot`.
    RemoveWage {
        /// The player's record.
        slot: u16,
    },
    /// `Career_CommitNewBalanceAndResetFinanceTotals`, a world's period start crediting
    /// `credit`.
    CommitBalance {
        /// The period start's credit.
        credit: i32,
    },
}

/// Upstream's national teams (each's number, nationality, clubs' team file and skill), the first
/// drawn's count and those counted, the seasons they hire in.
pub type NationalJobs = (Vec<(u16, u8, u8, u16)>, (u16, u16), (u32, u32));

/// The career's contests' copies' team lists, the two copies' team counts, a national coach's
/// season's competitions (the save's ids).
pub type ContestRecords = (Vec<Vec<u8>>, [u8; 2], [i32; 5]);

/// Upstream's national coach's seasons' tables, as the save's ids of the career contests: the
/// regions' competitions' lists (Europe's eight in `setCupPickList_Europe`'s order, then South
/// America's, Africa's, Asia's, North America's and Oceania's six each in
/// `setCupPickListCommon`'s), the World Cup's and the European Championship's qualifying groups,
/// the national teams the friendlies are drawn among (`_natTeamsRandLimit2`), the tours' names
/// (`_tourStringTable`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NationalTables {
    /// The regions' competitions' lists.
    pub picks: Vec<[i32; 5]>,
    /// The World Cup's qualifying groups.
    pub world_groups: [i32; 8],
    /// The European Championship's qualifying groups.
    pub championship_groups: [i32; 8],
    /// The national teams drawn among.
    pub drawn: u16,
    /// The tours' names, by the regions' files from 0x50.
    pub tours: [String; 6],
}

/// A competition's teams selected: the competition under way and the tournament's state after.
pub type SelectedCompetition = (
    Box<[u8; crate::running::IMAGE_LEN]>,
    Box<[u8; crate::tournament::STATE_LEN]>,
);

/// A unit of upstream's European cups' entrants (src/career_eurocups.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntrantsCall {
    /// `Career_ProcessCompetitionForEuropeanCupQualification` of a country
    /// (`_currentCompetitionIndex`).
    Qualify(u8),
    /// `Career_DrawEuropeanCupTeamsAndCopyGrids`.
    Draw,
    /// `Career_ProcessCompetitionForEuropeanCupQualification` of a country in Europe 1984-85's
    /// knockouts (`WorldEurope_Active`), the competition under way of so many teams
    /// (`_diyCompetitionStart.base.numTeams`).
    QualifyKnockouts(u8, i16),
    /// `Career_DrawEuropeanCupTeamsAndCopyGrids` in Europe 1984-85's knockouts.
    DrawKnockouts,
}

/// The season end's European entrants: the qualified teams' records, the league's numbers, the
/// cup's, the tertiary's, the cups' title holders.
pub type EntrantRecords = ffi::career::EntrantRecords;

/// A unit of upstream's season's review (src/career_season.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewCall {
    /// `SeasonFinished_ComputeSeasonReview`.
    Review,
    /// `ShowChairmanOpinionAboutTheSeason`.
    Opinion,
    /// `Career_UpdateLastNationalityCall`.
    NationalityCall,
}

/// Upstream's golden careers' national coach (`SWOS_TEST_NATIONAL_JOB`): off, on before its
/// offer, on after it (`s_testNationalOffered`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NationalSwitch {
    /// Off.
    Off,
    /// On, its offer not made.
    Waiting,
    /// On, its offer made.
    Offered,
}

/// A unit of upstream's job offers' queues (src/job_offers.c); a queue the new offers (`new`)
/// or the shown ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobOfferCall {
    /// `IsNewJobOffer` or `IsOldJobOffer` of this club.
    Holds(bool, u16),
    /// `AddJobOffer` of this club and funds.
    Add(u16, u32),
    /// `RemoveJobOffer` or `JobOffers_RemoveOffer` of this club.
    Remove(bool, u16),
    /// `JobOffers_MaybeExpireSomeNewOffers`.
    MaybeWithdraw,
    /// `JobOffers_FillMissingNewOfferTeamNames`.
    FillNames,
    /// `JobOffers_RemoveExpiredOffers`.
    RemoveWithdrawn,
    /// `JobOffers_ConvertNewOfferToOffer` of this club and funds.
    Show(u16, u32),
}

/// A unit of upstream's buying and selling (src/transfer_market.c), its deal set in
/// `_offerOrdinals` when it reads one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferCall {
    /// `Career_RemovePlayerFromTeamInternal` of this team and player.
    RemoveFromTeam(u16, u16),
    /// `Career_ConvertPlayerToTrialistFromName` of this team and record.
    Convert(u16, u16),
    /// `Career_RemovePlayerAndAddAsTrialist` of this team and record.
    Buy(u16, u16),
    /// `Career_TransferPlayerAndAddReplacedToMarketPool` of this team and the club's record.
    Sell(u16, u16),
    /// `Career_AcceptOffer_SellPlayer` of this deal, a world's period start crediting this.
    AcceptSale(BidOrdinals, i32),
    /// `Career_AcceptOffer_BuyPlayer` of this deal, a world's period start crediting this.
    AcceptPurchase(BidOrdinals, i32),
}

/// A lookup of upstream's among the career's teams (src/career_teams.c, src/teams.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamLookup {
    /// `GetTeamPointer` of this team's number.
    Pointer(u16),
    /// `LoadTeamFile` of this team file's number.
    Load(u8),
    /// `GetPlayerAtIndex` of this team's number and this place.
    PlayerAt(u16, u16),
}

/// What a [`TransferCall`] did besides the career: the chairman's messages shown, the world's
/// calls (the extras bought, the sales), each's team and player.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TransferOutcome {
    /// The messages shown.
    pub shown: Vec<u16>,
    /// The players past their team's 16 bought (`SquadExtras_Bought` of one past 16).
    pub extras: Vec<(u16, u16)>,
    /// The players sold to the club (`CpuRepl_AfterSale`).
    pub sales: Vec<(u16, u16)>,
    /// The club's records the world was told left (`SquadExtras_OwnLeaving`).
    pub leaving: Vec<u16>,
}

/// A unit of upstream's career pool (src/transfer_market.c).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoolCall {
    /// `AddCareerPoolPlayer` of this team's player in this place, his record.
    Add(u16, u8, [u8; POOL_PLAYER_LEN]),
    /// `Career_PatchTeamWithForeignMarketPlayers` of this team's record.
    Patch(Box<[u8; POOL_TEAM_LEN]>),
    /// This team's record entering the transfer market's pool (src/career_teams.c
    /// `Career_AppendTeamToTmdTeamPool`'s tail): patched when it lacks the career's changes
    /// (`lacksCareerChanges`).
    Pooled(Box<[u8; POOL_TEAM_LEN]>),
    /// `Career_ApplyForeignMarketPlayersToSelectedTeams`.
    ApplyAll,
    /// `Career_ApplyPendingForeignMarketPlayersToSelectedTeams`.
    ApplySettled,
    /// `DIY_AdvanceFixtureIndex` of these phases.
    ApplyPending(u16, u16),
}

/// The bytes of a player's record (`sizeof(PlayerFile)`).
pub const POOL_PLAYER_LEN: usize = 38;

/// The bytes of a team's record (`sizeof(TeamFileEx)`).
pub const POOL_TEAM_LEN: usize = 684;

/// What a world's components answer the season's record with (World 2026-27's; World
/// 1996-97's none): the Super Cups won this season (the national one, the UEFA one:
/// `SuperCup_RecordLine`), a title won after the league (`WorldPlayoff_TitleWon`), the European
/// cups' league phases (`LeaguePhase_IsCup`), another confederation's trophy's bit
/// (`Conti_TrophyBit`, -1 none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordHooks {
    /// The Super Cups won: the national one, the UEFA one.
    pub super_cups: [bool; 2],
    /// A title won after the league.
    pub title_won: bool,
    /// The European cups' league phases.
    pub league_phases: bool,
    /// Another confederation's trophy's bit, -1 none.
    pub trophy_bit: i32,
}

/// A unit of upstream's moving the career club's players (src/career_status.c, src/teams.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RosterCall {
    /// `CheckPlayersLeavingComing`.
    LeavingComing,
    /// `AddTrialPlayer`.
    AddTrialPlayer,
    /// `TrainingMatch_AddTrialPlayerAtPosition` of this position.
    AddTrialPlayerAt(u16),
    /// `RemovePlayerFromTeam` of the club's player of this record.
    Remove(u16),
    /// `AddCareerTeamPlayer`.
    PickContestPlayer,
    /// `TrainingMatch_AddTrialPlayerToSelectedTeam` of this position.
    AddMatchTrialist(u16),
    /// `TrainingMatch_AdjustSelectedTeamRosterForTrialists`.
    Adjust {
        /// The players' availability's mode (`excludeFlags`).
        mode: i16,
        /// The match's bench (`baseCount`).
        bench: u16,
        /// The team counted (`teamPtr`): 0 the career club, 1 the menus' current team, 2 + its
        /// place a selected team.
        team: u16,
        /// A training game (`_trainingGame`).
        training: bool,
    },
    /// `Career_NewPlayerSquadPos`.
    NewPlayerPlace,
    /// `TrainingMatch_TryAddTrialPlayerAtPosition` of this position.
    TryAddTrialPlayerAt(u16),
    /// `TrainingMatch_ApplyUseMatchTeamAndSwapSubs`.
    UseMatchTeam,
    /// `TrainingMatch_AddTrialPlayersForNewSeason`.
    SeasonTrialists,
    /// `Career_InitInternationalSquadAndLookupTablesForNewSeason`.
    EmptyNationalSquad,
    /// `TrainingMatch_SaveLastMatchState`.
    SaveLastMatch,
    /// `TrainingMatch_RestoreLastMatchState`.
    RestoreLastMatch,
    /// `TrainingMatch_RestoreSavedTeamSelectionState`.
    RestoreTeamSelection,
    /// `CheckIfTeamIsChanged`: answers 1 when changed.
    TeamChanged,
    /// `TrainingMatch_BuildCurrentTeamFromCareerTeam`, in a training game (`_trainingGame`) or
    /// not: the sides' names read with [`Oracle::training_names`].
    BuildTrainingTeam(bool),
    /// `PlayTrainingGame`, its friendly the oracle's stand-in: what it was set up with read with
    /// [`Oracle::training_friendly`].
    PlayTraining,
}

/// What a training game's friendly was set up with (`InitAndPlayGame`'s sides and the globals
/// it reads), as the oracle's stand-in recorded it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrainingFriendly {
    /// Its first side the club (`_careerTeam`), its second the menus' current team.
    pub sides: (bool, bool),
    /// `_pitchTypeOrSeason`, `_friendlySeason`, `_friendlyPitchType`.
    pub pitch: (u16, u16, u16),
    /// `_minSubstitutes`, `_maxSubstitutes`.
    pub substitutes: (u16, u16),
    /// `_trainingGame`.
    pub training: u16,
    /// `_currentTeamNumber`.
    pub current_team: u16,
    /// The sides' names (`_teamAName`, `_teamBName`).
    pub names: [[u8; 17]; 2],
}

/// Upstream's unit of a club taken on (M7 #9c1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClubCall {
    /// `InitUserTactics`.
    UserTactics,
    /// `InitCareerVariables` of this game, at this tick.
    Variables(u16, u16),
    /// `GetTeamLeague` of this team.
    League(u16),
    /// `Career_InitializeSelectedTeamAndStartingBalance` of this team and balance.
    Take(u16, i32),
    /// `Career_ContinueToNextSeasonInitTeamAndFunds` of this team and funds.
    Next(u16, u32),
    /// `Career_BuildForeignMarketPoolFromSelectedTeam`.
    Pool,
    /// `SetDefaultOptions`.
    DefaultOptions,
}

/// A unit of upstream's moving the clubs' offers for the career club's players and its transfer
/// list (src/transfer_market.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferCall {
    /// `ProcessOfferExpiryCountdown`.
    CountDown,
    /// `UpdateAndExpireTransferOffers`.
    Update,
    /// `GenerateRandomTransferOffers`.
    Generate,
    /// `CreateRandomTransferOfferForPlayer` for the club's player of this record.
    Create(u16),
    /// `CheckForTransferOffers`: 0 an unseen offer, 1 none.
    HasUnseen,
    /// `FindPlayerOnTransferMarket` of this record: 0 listed, 1 not.
    FindListed(u16),
    /// `AddPlayerToTransferMarket` of this record.
    AddListed(u16),
}

/// The club's bid as upstream's screens set it (`_offerOrdinals`): the selling club, the players
/// wanted (the second -1 for none), the club's offered (-1 for none), the cash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BidOrdinals {
    /// The selling club's number (`teamOffering`).
    pub seller: u16,
    /// The player wanted (`offerPrimaryPlayerOrdinal`).
    pub primary: u16,
    /// The second wanted (`numExtraPlayersWanted`).
    pub second: i16,
    /// The club's player offered (`offerSwapPlayerOrdinal`).
    pub swap: i16,
    /// The club's second offered (`offerExtraPlayerOrdinal`).
    pub extra: i16,
    /// The cash (`offerAmount`).
    pub amount: u16,
}

/// A unit of upstream's filling or updating the career's markets (src/transfer_market.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillCall {
    /// `FillCareerTeamPlayers`.
    FillHome,
    /// `UpdateHomeMarketPlayers`.
    UpdateHome,
    /// `LoadPoolplyrDat` (the pool loaded: its foreign players copied in).
    LoadPool,
    /// `FindPoolplyrDatPlayer` of this team and player.
    FindPool(u16, u8),
    /// `AddRandomForeignMarketPlayer`.
    AddForeign,
    /// `FillForeignMarketPlayers`.
    FillForeign,
    /// `UpdateForeignMarketPlayers`.
    UpdateForeign,
}

/// What a [`RosterCall`] did besides the career, and what it returns: the chairman's messages shown (each's code,
/// `_currentMessage`, and the name it shows, `_plNameForMessage`'s to its 0, at most 23 bytes),
/// the records the world was told left (`SquadExtras_OwnLeaving`, the oracle's stub).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RosterOutcome {
    /// The messages shown.
    pub shown: Vec<(u16, Vec<u8>)>,
    /// The records told left.
    pub leaving: Vec<u16>,
    /// What the call returns, if anything (`Career_NewPlayerSquadPos`'s place).
    pub answer: Option<u16>,
}

/// A transfer market's list's function of upstream's (src/transfer_market.c); a list is the
/// career contest's (`contest`) or the foreign market's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketFn {
    /// `GetRemainingTransferPoolSlots`.
    PoolSlots,
    /// `GetRemainingOfferSwapSlots`.
    SwapSlots,
    /// `RemoveTransferOfferAtIndex(index)`.
    RemoveOffer(u16),
    /// `PrunePlayerOffersAgainstRosterLimits`.
    Prune,
    /// `IsPlayerInCareerContest` or `FindForeignMarketPlayer` (its index, -1 none, as a word).
    Find {
        /// The career contest's list, else the foreign market's.
        contest: bool,
        /// The player's team.
        team: u16,
        /// His place in it.
        ordinal: u16,
    },
    /// `AddPlayerToCareerContest` or `AddForeignMarketPlayer`.
    Add {
        /// See [`MarketFn::Find`].
        contest: bool,
        /// See [`MarketFn::Find`].
        team: u16,
        /// See [`MarketFn::Find`].
        ordinal: u16,
    },
    /// `RemovePlayerFromCareerContest` or `RemoveForeignMarketPlayer`.
    Remove {
        /// See [`MarketFn::Find`].
        contest: bool,
        /// See [`MarketFn::Find`].
        team: u16,
        /// See [`MarketFn::Find`].
        ordinal: u16,
    },
    /// `FindPlayerInCareerOrForeignMarket` (0 found).
    InEither(u16, u16),
    /// `RemovePlayerFromTransferOffers(team, ordinal)`.
    RemoveFromOffers(u16, u16),
}

/// A squad's function of upstream's (src/career_status.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SquadFn {
    /// `IsMajorInternationalTournament`: the major tournament's slot (1 the league's, 2 the
    /// secondary, 0 none).
    Major,
    /// `IsMajorTournamentAllowingRandomStatus`.
    RandomStatus,
    /// `IsMajorTournamentAllowingSquadChanges`.
    SquadChanges,
    /// `IsTournamentAllowingSquadChangesIfNotCareer`.
    SquadChangesOutside,
    /// `ShouldSetupPlayers`, in a career.
    SetsUpPlayers,
    /// `BuildCareerTeamUnavailablePlayerList`.
    BuildUnavailable,
    /// `ClearCareerMatchPlayerStatusBucket`.
    ClearBuckets,
}

/// A board's function of upstream's (src/career_status.c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardFn {
    /// `GetBoardConfidenceScore`.
    Score,
    /// `UpdateBoardConfidenceScore`.
    UpdateScore,
    /// `PushBoardConfidenceHistory`.
    PushHistory,
}

/// A world's facts of a club player's wage, as the oracle's stubs give them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WageFacts {
    /// One of a world club's own extras (`SquadExtras_IsOwnExtra`).
    pub own_extra: bool,
    /// His B team call-up's kind (`BTeam_CalledKind`: 1 for a match).
    pub call_up: u8,
}

/// Upstream's reckoning of a club player's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerValue {
    /// `GetAgeAdjustedPlayerFormFactor`.
    pub form: i16,
    /// `GetDisplayedPlayerValue`.
    pub displayed: u16,
    /// `GetAvgTeamValueBaseForCurrentPlayer`.
    pub base: u16,
}

/// A match the career club played, for upstream's money of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchMoneySetup {
    /// The competition's image (`diyCompetitionStart`, `DIYCompetitionEx`).
    pub competition: Box<[u8; 2640]>,
    /// The tournament's state (`_diyFileBufferCopy`, `DIYTournamentState`).
    pub tournament: Vec<u8>,
    /// The home side's record (`TeamFileEx`): none the career club's.
    pub home: Option<[u8; 684]>,
    /// The opponent's, as the home side's.
    pub opponent: Option<[u8; 684]>,
    /// Whether a world's gate saturates (`WorldFinance_On`).
    pub saturates: bool,
    /// The receipts' index and the gate's factor before (`_ballSpeed`, `_gateReceiptsFactor`).
    pub trace: (u16, u16),
}

/// Upstream's money of a match: its halt, the receipts' index and the gate's factor after,
/// the gates financial fair play counted (`Ffp_Gate`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchMoneyOutcome {
    /// The halt's reason, if it halted.
    pub halt: Option<u16>,
    /// `_ballSpeed`, `_gateReceiptsFactor` after.
    pub trace: (u16, u16),
    /// The gates counted.
    pub gates: Vec<i32>,
}

/// A competition a team is searched in: a career slot's image (not the career league's), or the
/// working tournament's state and its current stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Searched {
    /// A slot's image (`CompetitionSlotBuffer`).
    Slot(Vec<u8>),
    /// The working tournament's state (`_diyFileBufferCopy`) and its stage
    /// (`_diyCompetitionStart`).
    Working(Vec<u8>, Vec<u8>),
}

impl Searched {
    /// The buffers.
    fn buffer(&self) -> ffi::career::SearchedBuffer<'_> {
        match self {
            Self::Slot(image) => ffi::career::SearchedBuffer::Slot(image),
            Self::Working(state, stage) => ffi::career::SearchedBuffer::Working(state, stage),
        }
    }
}

/// Upstream's place of a team: its place or its halt's reason, `_diyFoundTeamIndex` and
/// `_diyCompHasGroupStage` after (each 0xAAAA before).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamPlace {
    /// The place, or the halt's reason.
    pub place: Result<u16, u16>,
    /// `_diyFoundTeamIndex`.
    pub found_index: u16,
    /// `_diyCompHasGroupStage`.
    pub group_stage: u16,
}

/// Upstream's career tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CareerTables {
    /// `_avgTeamValues`.
    pub value_indices: Vec<i8>,
    /// `_avgTeamValueBases`.
    pub value_bases: Vec<u16>,
    /// `kPlayerAgeToFormDivisorTable`.
    pub form_divisors: Vec<u8>,
    /// `_playerFormDeltaRandomTable`.
    pub form_deltas: Vec<u8>,
}

/// A match's sides for upstream's statistics: the club on the first side or the second (the
/// other team's number and controls given), or neither (both teams').
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatsSides {
    /// The club first, the other second.
    ClubFirst((u16, u8)),
    /// The club second, the other first.
    ClubSecond((u16, u8)),
    /// Neither the club.
    Neither([(u16, u8); 2]),
}

impl Oracle {
    /// The career's scalar table's fields, in its order.
    #[must_use]
    pub fn career_scalar_fields(&mut self) -> Vec<ScalarField> {
        ffi::career::fields()
    }

    /// Each named career scalar set (a string, a buffer or an array its bytes past `values`'
    /// none).
    ///
    /// # Errors
    ///
    /// A name the table does not hold, or a value not of its field's kind or past its size.
    pub fn set_career_scalars(&mut self, values: &[(String, ScalarValue)]) -> Result<(), String> {
        ffi::career::set(values)
    }

    /// Every career scalar as upstream has it: a string to its end, a buffer and an array whole.
    #[must_use]
    pub fn career_scalars(&mut self) -> Vec<(String, ScalarValue)> {
        ffi::career::get()
    }

    /// The career club's record set to `club` (`_careerTeam`).
    pub fn set_career_club(&mut self, club: &[u8; CLUB_RECORD]) {
        ffi::career::set_club(club);
    }

    /// The career club's record as upstream has it.
    #[must_use]
    pub fn career_club(&mut self) -> [u8; CLUB_RECORD] {
        ffi::career::club()
    }

    /// The season's totals the save leaves set (`_seasonWeeksDeducted`, the totals of the
    /// running costs and the wages).
    pub fn set_career_season(&mut self, totals: SeasonTotals) {
        ffi::career::set_season(totals);
    }

    /// The season's totals as upstream has them.
    #[must_use]
    pub fn career_season(&mut self) -> SeasonTotals {
        ffi::career::season()
    }

    /// Upstream's `function` on the career's globals: the times a world's weekly income was
    /// charged or its period begun (`WorldFinance_Charge`, `WorldFinance_PeriodStart`, the
    /// oracle's stubs crediting the balance).
    pub fn call_career(&mut self, function: CareerFn) -> u32 {
        ffi::career::call(function)
    }

    /// The club's 32 records' wage facts the stubs of a world's components give
    /// (`SquadExtras_IsOwnExtra`, `BTeam_CalledKind`).
    pub fn set_wage_facts(&mut self, facts: [WageFacts; 32]) {
        ffi::career::set_wage_facts(facts.map(|facts| (facts.own_extra, facts.call_up)));
    }

    /// Upstream's reckoning of the club's player of record `slot` (of its 32).
    #[must_use]
    pub fn career_player_value(&mut self, slot: u16) -> PlayerValue {
        let (form, displayed, base) = ffi::career::player_value(slot);
        PlayerValue {
            form,
            displayed,
            base,
        }
    }

    /// Upstream's money of a match the career club played (`UpdateCareerFinancesAfterMatch`).
    #[must_use]
    pub fn career_match_money(&mut self, setup: &MatchMoneySetup) -> MatchMoneyOutcome {
        let sides = [setup.home.as_ref(), setup.opponent.as_ref()];
        let (halt, trace, gates) = ffi::career::match_money(
            (&setup.competition, &setup.tournament),
            sides,
            setup.saturates,
            setup.trace,
        );
        MatchMoneyOutcome {
            halt: halt.err(),
            trace,
            gates,
        }
    }

    /// Upstream's place of `team` in `searched` (`FindTeamInDIY`), the selected teams `teams`
    /// (each its number and record; `VerifyTeamLoaded` gives the others by their ordinals), a
    /// national team's manager or not, ranked or not (`_findTeamInDIY_SuppressSideEffectsFlag`).
    #[must_use]
    pub fn find_team_in_competition(
        &mut self,
        searched: &Searched,
        team: u16,
        teams: &[([u8; 2], [u8; 684])],
        (national_selector, ranked): (bool, bool),
    ) -> TeamPlace {
        let (place, found_index, group_stage) =
            ffi::career::find_team(&searched.buffer(), team, teams, (national_selector, ranked));
        TeamPlace {
            place,
            found_index,
            group_stage,
        }
    }

    /// Upstream's count of `searched`'s teams dearer than `team` (`GetMoreExpensiveTeamsCount`),
    /// the selected teams `teams`: its count, or its halt's reason.
    ///
    /// # Errors
    ///
    /// Upstream's halt.
    pub fn dearer_teams(
        &mut self,
        searched: &Searched,
        team: u16,
        teams: &[([u8; 2], [u8; 684])],
    ) -> Result<u16, u16> {
        ffi::career::dearer_teams(&searched.buffer(), team, teams)
    }

    /// Upstream's season's financials (`InitializeCareerSeasonFinancials`) on the career's
    /// globals, the secondary, tertiary and European slots in play or not (their pointers), the
    /// selected teams `teams`.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_season_finances(
        &mut self,
        in_play: [bool; 3],
        teams: &[([u8; 2], [u8; 684])],
    ) -> Result<(), u16> {
        ffi::career::season_finances(in_play, teams)
    }

    /// Upstream's markets at a career's start (`Career_InitTransferMarketState`) or, with
    /// `season`, at a season's (`Career_InitSeasonTransferMarketState`) on the career's globals.
    pub fn career_start_markets(&mut self, season: bool) {
        ffi::season_start::markets(season);
    }

    /// Upstream's season's money at its start (`Career_InitializeNewSeasonFinances`) on the
    /// career's globals: the club playing a continental cup or not (its pointer), the world's
    /// UEFA prizes paying its term or not, another confederation's tie's trophy tier (-1 none).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_new_season_finances(&mut self, european: (bool, bool, i32)) -> Result<(), u16> {
        ffi::season_start::new_season_finances(european)
    }

    /// Upstream's teams' budget ranks (`InitializeNewSeason_BuildTeamBudgetRankTable`) on the
    /// career's globals, the selected teams `teams` the stubbed loader gives.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_budget_ranks(&mut self, teams: &[([u8; 2], [u8; 684])]) -> Result<(), u16> {
        ffi::season_start::budget_ranks(teams)
    }

    /// Upstream's nationality and clubs' team file of the national team of number `team`
    /// (`GetNationalityAndTeamFile`).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason (a team it holds not).
    pub fn national_team_nationality(&mut self, team: u16) -> Result<(u8, u8), u16> {
        ffi::season_start::nationality_and_file(team)
    }

    /// Upstream's starting balance (`InitializeStartingBalanceForNewSeason`) on the career's
    /// globals, the selected teams `teams`.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_starting_balance(&mut self, teams: &[([u8; 2], [u8; 684])]) -> Result<(), u16> {
        ffi::career::starting_balance(teams)
    }

    /// Upstream's board's `function` on the career's globals, the selected teams `teams`.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_board(
        &mut self,
        function: BoardFn,
        teams: &[([u8; 2], [u8; 684])],
    ) -> Result<i16, u16> {
        ffi::career::board(function, teams)
    }

    /// Upstream's season's trophies (`UpdateBoardConfidenceModifiers`) or reputation
    /// (`UpdateCareerReputationBonuses`, when `reputation`) on the career's globals: the current,
    /// secondary, tertiary and European competitions' ids (none: not in play), a world's other
    /// confederation's trophy tier (`Conti_TrophyTier`, -1 none), the selected teams `teams`.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_trophies(
        &mut self,
        reputation: bool,
        (ids, tier): ([Option<u8>; 4], i32),
        teams: &[([u8; 2], [u8; 684])],
    ) -> Result<(), u16> {
        ffi::career::trophies(reputation, (ids, tier), teams)
    }

    /// The manager's record of each season set (`_seasonInformationsArray`: `seasons`, the rest
    /// none), each name of a competition a pointer at its own copy (none for an empty one).
    ///
    /// # Panics
    ///
    /// Past upstream's 40 rows.
    pub fn set_season_records(&mut self, seasons: &[SeasonInformation]) {
        ffi::season_record::set_seasons(seasons);
    }

    /// The manager's record of each season as upstream holds it, as many rows as the last set.
    #[must_use]
    pub fn season_records(&mut self) -> Vec<SeasonInformation> {
        ffi::season_record::seasons()
    }

    /// Upstream's `Career_FillCurrentSeasonInfo` on the career's globals: a career's game, or
    /// `game`'s type; the competitions in play of `ids` and the other confederation's trophy
    /// tier as [`Oracle::career_trophies`]'s; the world components' answers `hooks`; the
    /// selected teams `teams`.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn fill_season_record(
        &mut self,
        (game, ids, tier): (Option<u16>, [Option<u8>; 4], i32),
        hooks: RecordHooks,
        teams: &[([u8; 2], [u8; 684])],
    ) -> Result<(), u16> {
        ffi::season_record::fill((game, ids, tier), hooks, teams)
    }

    /// Upstream's `Career_StorePromotionRelegationInSeasonInfo` on the career's globals.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn store_promotion_record(&mut self) -> Result<(), u16> {
        ffi::season_record::store_promotion()
    }

    /// Upstream's golden careers' national coach switched as `switch` says (off again at the
    /// next lock).
    pub fn set_national_switch(&mut self, switch: NationalSwitch) {
        ffi::national_job::set(switch);
    }

    /// Upstream's golden careers' national coach's switch: off, or on, its offer made or not.
    #[must_use]
    pub fn national_switch(&mut self) -> NationalSwitch {
        ffi::national_job::switch()
    }

    /// Upstream's golden careers' autopilot's national call-ups (src/career_autopilot.c
    /// `national_callups`) on the career's globals, a career's game, its teams upstream's
    /// `GetTeamPointer`'s and the test's world files: whether it called some up.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn national_call_ups(&mut self) -> Result<bool, u16> {
        ffi::call_up::national_call_ups()
    }

    /// Upstream's `AcceptJobOffer` on the career's globals: the menu's choice the new offer of
    /// its place `new` (below 0x8000), or with none the old one of place `old`.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn accept_job_offer(&mut self, (new, old): (Option<u16>, u16)) -> Result<(), u16> {
        ffi::season_record::accept_job_offer(new, old)
    }

    /// Upstream's chairman (`MaybeSackManagerAfterSeasonReview` when `sack`, else
    /// `UpdateCareerChairmanWarningsAfterMatch`) on the career's globals: the secondary and
    /// tertiary slots in play or not, the game's tick (`_currentGameTick`), the selected teams
    /// `teams`; the messages shown (`ShowChairmanMessage`, the oracle's stub).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_chairman(
        &mut self,
        sack: bool,
        (others, tick): ([bool; 2], u16),
        teams: &[([u8; 2], [u8; 684])],
    ) -> Result<Vec<u16>, u16> {
        ffi::career::chairman(sack, (others, tick), teams)
    }

    /// Upstream's squad's `function` on the career's globals (a career's game): the current
    /// and the secondary competitions' ids (none: not in play), whether a simulated match's
    /// statuses apply (`ShouldApplyRandomPlayerStatusAfterSim`, the oracle's stub); what it
    /// returns.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_squad(
        &mut self,
        function: SquadFn,
        ids: [Option<u8>; 2],
        statuses: bool,
    ) -> Result<u32, u16> {
        ffi::career::squad(function, ids, statuses)
    }

    /// Upstream's form after a match on the career's globals: the club's player of record `slot`
    /// (`Career_UpdateSinglePlayerPostMatchStats`), or, `stand_ins` given, its line-up's eleven
    /// (`Career_ApplyPostMatchPlayerStatModsIfCareerTeam`, its team the club's or, `club` not,
    /// another's).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_form(
        &mut self,
        slot: u16,
        stand_ins: Option<[u8; 32]>,
        club: bool,
    ) -> Result<(), u16> {
        ffi::career::form(slot, stand_ins, club)
    }

    /// The career's markets and offers set (`_careerForeignMarketPlayers`, its records past
    /// `pool`'s cleared; `_transferOfferTable`; `_newJobOffers`, `_jobOffers`, past theirs
    /// cleared): upstream's records.
    pub fn set_career_markets(&mut self, markets: &MarketRecords) {
        ffi::career::set_markets(markets);
    }

    /// The career's markets and offers as upstream has them, as many records as the last set.
    #[must_use]
    pub fn career_markets(&mut self) -> MarketRecords {
        ffi::career::markets()
    }

    /// Upstream's transfer market's list's `function` on the career's globals: what it returns.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_market(&mut self, function: MarketFn) -> Result<u32, u16> {
        ffi::career::market(function)
    }

    /// The career's contests' copies set (`_careerContests`' copies: when any team list is, each
    /// made from its template, then the lists over theirs; World Cup qualifying group 8's and
    /// Oceania's copies' team counts) and a national coach's season's competitions
    /// (`_careerCupPickList`, by the save's ids).
    pub fn set_career_contests(&mut self, contests: &ContestRecords) {
        ffi::career::set_contests(contests);
    }

    /// The career's contests' copies as upstream has them: as many team lists as the last set,
    /// the two copies' team counts, the season's competitions (the save's ids).
    #[must_use]
    pub fn career_contests(&mut self) -> ContestRecords {
        ffi::career::contests()
    }

    /// The career contests' templates' records (`_careerContests`' `competition`, each its
    /// template's size).
    #[must_use]
    pub fn career_contest_templates(&mut self) -> Vec<Vec<u8>> {
        ffi::career::contest_templates()
    }

    /// Upstream's national coach's seasons' tables (src/competition_data.c): each region's
    /// competitions' lists, the qualifying groups', the national teams drawn among.
    #[must_use]
    pub fn national_season_tables(&mut self) -> NationalTables {
        ffi::career::national_tables()
    }

    /// Upstream's cache of competition `image`'s qualified teams (`call`: 0 the league's
    /// `DIY_CachePrimaryQualifiedTeamsGrid`, 1 the cup's, 2 the tertiary's, 3 to 5 a cup's title
    /// holder's `Career_Copy…TeamGridAndTitleHolder`), the career's held teams its loads: the
    /// competition after.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn cache_entrants(
        &mut self,
        image: &[u8; crate::running::IMAGE_LEN],
        call: u8,
    ) -> Result<Box<[u8; crate::running::IMAGE_LEN]>, u16> {
        ffi::career::cache_entrants(image, call)
    }

    /// Upstream's competition's teams readied (`InitTeams`) on the career's globals.
    pub fn career_init_teams(&mut self) {
        ffi::career::init_teams();
    }

    /// The regions' weights of a cup's and a tournament's clubs drawn from a team file.
    #[must_use]
    pub fn region_weights(&mut self) -> ([u8; 32], [u8; 32]) {
        ffi::career::region_weights()
    }

    /// Upstream's competition's teams selected (`Career_InitCompetitionTeamSelection_Dispatch`)
    /// of record `spec`'s bytes and division `index`, in a game of `game_type`, the career
    /// `loaded` or not, an automatic advance running or not: the competition under way and the
    /// tournament's state after (both cleared first).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn select_competition_teams(
        &mut self,
        spec: &[u8],
        index: u16,
        session: (u16, bool, bool),
    ) -> Result<SelectedCompetition, u16> {
        ffi::career::select_teams(spec, index, session)
    }

    /// The season end's European entrants set (`_primaryQualifiedTeamGrids`' run, the rest of
    /// it cleared; the qualified teams' numbers, the title holders).
    pub fn set_european_entrants(&mut self, entrants: &EntrantRecords) {
        ffi::career::set_entrants(entrants);
    }

    /// The season end's European entrants as upstream has them.
    #[must_use]
    pub fn european_entrants(&mut self) -> EntrantRecords {
        ffi::career::entrants()
    }

    /// The European cups' qualification under way set: each cup's eligible countries, its
    /// entrants' count (its list's places in its copy's, the career contests' first three).
    pub fn set_european_qualification(&mut self, qualification: &([Vec<u8>; 3], [u16; 3])) {
        ffi::career::set_european_qualification(qualification);
    }

    /// The European cups' qualification under way as upstream has it (the eligible countries as
    /// many as set last).
    #[must_use]
    pub fn european_qualification(&mut self) -> ([Vec<u8>; 3], [u16; 3]) {
        ffi::career::european_qualification()
    }

    /// Upstream's `call` on the European cups' entrants, on the career's globals.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_european_entrants(&mut self, call: EntrantsCall) -> Result<(), u16> {
        ffi::career::european_entrants(call)
    }

    /// Europe 1984-85's knockouts' places (upstream `kWorld8485EuropeKO`'s, its baked install not
    /// run): each country's in the three cups, in the table's order.
    #[must_use]
    pub fn european_knockout_places(&mut self) -> Vec<(u8, [u8; 3])> {
        ffi::classic_world::knockout_places()
    }

    /// Europe 1984-85's national competitions (upstream `kWorld8485Nationals`, its baked install
    /// not run).
    #[must_use]
    pub fn classic_nationals(
        &mut self,
    ) -> Option<openswos_world_rules_resource::NationalCompetitions> {
        ffi::classic_world::classic_nationals()
    }

    /// Europe 1984-85's national competitions played while `on` (`World_Nationals` answering
    /// them; the world played and its tables left), none else.
    pub fn play_classic_nationals(&mut self, on: bool) {
        ffi::classic_world::play_classic_nationals(on);
    }

    /// Upstream's real rounds for leagues of an odd number of clubs installed
    /// (`FixtureRounds_Install`, as a classic world's install runs it; for the process: its flag
    /// stays set), the round robins after.
    pub fn install_fixture_rounds(&mut self) -> Vec<crate::tables::FixtureSchedule> {
        ffi::tables::install_fixture_rounds()
    }

    /// The bytes `range` of career contest `contest`'s copy, within its template's size.
    #[must_use]
    pub fn career_copy_bytes(&mut self, contest: usize, range: std::ops::Range<usize>) -> Vec<u8> {
        ffi::career::copy_bytes(contest, range)
    }

    /// Upstream's national coach's season set up (`Career_SetCupPickList_ForSelectedRegion`) on
    /// the career's globals: the tour's region (its copy's name's index among the tours' names),
    /// none for another name.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_national_season(&mut self) -> Result<Option<usize>, u16> {
        ffi::career::national_season()
    }

    /// Upstream's national coach's pick list restored without a draw, as a load whose save keeps
    /// none restores it (`Career_RestoreCupPickListWithoutDraw`), on the career's globals.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_restore_pick_list(&mut self) -> Result<(), u16> {
        ffi::career::restore_pick_list()
    }

    /// The team lists' lengths of the career's contests' copies made from their templates (none
    /// for a copy without one).
    #[must_use]
    pub fn career_contest_list_lengths(&mut self) -> Vec<Option<usize>> {
        ffi::career::contest_list_lengths()
    }

    /// The career's other teams set (`_selectedTeams`, `_tmdFileBuffer`, each past its records
    /// cleared; `_currentTeam`).
    pub fn set_career_teams(&mut self, teams: &TeamRecords) {
        ffi::career::set_teams(teams);
    }

    /// The career's other teams as upstream has them, as many records as the last set.
    #[must_use]
    pub fn career_teams(&mut self) -> TeamRecords {
        ffi::career::teams()
    }

    /// The selection parked set (`savedTeamsBackupBuffer`: the teams counted, the records, past
    /// them cleared).
    pub fn set_parked_teams(&mut self, parked: &(u16, Vec<[u8; POOL_TEAM_LEN]>)) {
        ffi::career::set_parked(parked);
    }

    /// The selection parked as upstream has it, as many records as the last set.
    #[must_use]
    pub fn parked_teams(&mut self) -> (u16, Vec<[u8; POOL_TEAM_LEN]>) {
        ffi::career::parked()
    }

    /// Upstream's `SaveSelectedTeams` (`restore` false) or `RestoreSelectedTeams` on the career
    /// set.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn park_selected_teams(&mut self, restore: bool) -> Result<(), u16> {
        ffi::career::park_selected(restore)
    }

    /// Upstream's cached team of number `number` (`CareerTeams_FindInCache`, during an
    /// automatic advance or not): 0 the current team, 1 the career club, 2 + its place a selected
    /// team; none when the cache holds none.
    #[must_use]
    pub fn career_cached_team(&mut self, number: u16, auto_advance: bool) -> Option<usize> {
        ffi::career::cached_team(number, auto_advance)
    }

    /// Upstream's transfer market's team of number `number` (`findTeamInTmdBuffer`): its place
    /// in the pool; none.
    #[must_use]
    pub fn career_tmd_team(&mut self, number: u16) -> Option<usize> {
        ffi::career::tmd_team(number)
    }

    /// Upstream's trialist of the club's player of record `slot` on the career's globals: made
    /// one (`Career_GenerateTrialistForTeamPlayer`) or, `convert`, made one of his own club
    /// (`Career_ConvertPlayerToTrialistFromName`).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_trialist(&mut self, slot: u16, convert: bool) -> Result<(), u16> {
        ffi::career::trialist(slot, convert)
    }

    /// Upstream's `call` of a club taken on on the career's globals (its teams upstream's own
    /// loader's): a club's division (`GetTeamLeague`), none for the rest.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_club_call(&mut self, call: ClubCall) -> Result<Option<i16>, u16> {
        ffi::season_start::club_call(call)
    }

    /// Upstream's `call` moving the club's players on the career's globals, the world's own
    /// squad numbers `squad_numbers` (src/world_baked.c `World_SquadNumbers`, the oracle's stub).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_roster(
        &mut self,
        call: RosterCall,
        squad_numbers: bool,
    ) -> Result<RosterOutcome, u16> {
        ffi::career::roster(call, squad_numbers)
    }

    /// The training game's sides' names (`_teamAName`, `_teamBName`).
    #[must_use]
    pub fn training_names(&mut self) -> [[u8; 17]; 2] {
        ffi::career::training_names()
    }

    /// What the last training game's friendly was set up with, taken (none: none played).
    #[must_use]
    pub fn training_friendly(&mut self) -> Option<TrainingFriendly> {
        ffi::career::training_friendly()
    }

    /// Upstream's `call` on the job offers' queues on the career's globals (its teams upstream's
    /// `GetTeamPointer`'s, a season's game or a career's): what it returns, if anything.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_job_offers(
        &mut self,
        call: JobOfferCall,
        season: bool,
    ) -> Result<Option<i16>, u16> {
        ffi::career::job_offers(call, season)
    }

    /// The European cups' seed groups as upstream has them (each cup's, each group's countries
    /// in their order and how many are taken).
    #[must_use]
    pub fn european_seeds(&mut self) -> [Vec<(Vec<u8>, u16)>; 3] {
        ffi::career::european_seeds()
    }

    /// The European cups' seed groups set (each group's countries in order).
    pub fn set_european_seeds(&mut self, cups: &[Vec<Vec<u8>>; 3]) {
        ffi::career::set_european_seeds(cups);
    }

    /// Upstream's European cups' qualification set up
    /// (`Career_PrepareEuropeanCupQualificationState`) on the career's globals: each cup's
    /// countries, its clubs qualified.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_prepare_qualification(&mut self) -> Result<([Vec<u8>; 3], [u16; 3]), u16> {
        ffi::career::prepare_qualification()
    }

    /// Upstream's `call` on the season's review on the career's globals: the current, secondary,
    /// tertiary and European competitions' ids (none: not in play), the club's stage titles
    /// (`WorldPlayoff_StageWins`, the oracle's stub), the selected teams `teams`; what it returns,
    /// if anything, and the chairman's messages shown.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_review(
        &mut self,
        call: ReviewCall,
        (ids, stage_wins): ([Option<u8>; 4], i32),
        teams: &[([u8; 2], [u8; POOL_TEAM_LEN])],
    ) -> Result<(Option<u16>, Vec<u16>), u16> {
        ffi::career::review(call, (ids, stage_wins), teams)
    }

    /// Upstream's job offer made now and then (`Career_MaybeGenerateJobOffer`) on the career's
    /// globals, the selected teams `teams` (each's number for the stubbed loader, its record),
    /// its teams upstream's `GetTeamPointer`'s, a season's game or a career's.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_job_offer(
        &mut self,
        teams: &[([u8; 2], [u8; POOL_TEAM_LEN])],
        season: bool,
    ) -> Result<(), u16> {
        ffi::career::job_offer(teams, season)
    }

    /// Upstream's career save of the career's globals (src/save_format_json.c
    /// `SaveJson_WriteCareer`): the save's bytes, as the writer writes its file.
    ///
    /// # Errors
    ///
    /// The writer's failure.
    pub fn write_career_save(&mut self) -> Result<Vec<u8>, i16> {
        ffi::save::write_career()
    }

    /// Upstream's competition save of the career's globals' primary competition
    /// (src/save_format_json.c `SaveJson_WritePreset`, `SaveJson_WriteDIY` by `kind`): the save's
    /// bytes, as the writer writes its file.
    ///
    /// # Errors
    ///
    /// The writer's failure.
    pub fn write_competition_save(&mut self, kind: CompetitionKind) -> Result<Vec<u8>, i16> {
        ffi::save::write_competition(kind)
    }

    /// Upstream's competition loader (src/save_format_json.c `SaveJson_LoadPreset`,
    /// `SaveJson_LoadDIY` by `kind`) of the save `bytes` on the career's globals: its result, 0
    /// loaded, 1 refused.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn load_competition_save(
        &mut self,
        bytes: &[u8],
        kind: CompetitionKind,
    ) -> Result<i16, u16> {
        ffi::save::load_competition(bytes, kind)
    }

    /// Upstream's career loader (src/save_format_json.c `SaveJson_LoadCareer`) of the save
    /// `bytes` on the career's globals, the loaded career's rebuild not run (its own:
    /// [`Oracle::rebuild_after_load`]): its result, 0 loaded, 1 refused.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn load_career_save(&mut self, bytes: &[u8]) -> Result<i16, u16> {
        ffi::save::load_career(bytes)
    }

    /// The career's seasons upstream plays (`_careerParams.num_seasons`, which its career loader
    /// sets).
    #[must_use]
    pub fn career_years(&mut self) -> u16 {
        ffi::career::career_years()
    }

    /// Sets the career's seasons upstream plays (`_careerParams.num_seasons`) to `years`.
    pub fn set_career_years(&mut self, years: u16) {
        ffi::career::set_career_years(years);
    }

    /// The national teams upstream holds (`_nationalTeams`: each's number, nationality, clubs' team
    /// file and skill; the first `_nat_teams_rand_limit1` drawn for jobs), the seasons they hire in
    /// (`_nationalSelectorSeasonMaskA`, `…MaskB`).
    #[must_use]
    pub fn national_jobs(&mut self) -> NationalJobs {
        ffi::career::national_jobs()
    }

    /// Upstream's `call` buying or selling on the career's globals (its teams upstream's
    /// `GetTeamPointer`'s, a season's game or a career's): the chairman's messages shown, the
    /// world's calls (the players past a team's 16 listed as gone, `SquadExtras_Bought`; the
    /// sales, `CpuRepl_AfterSale`: each's team and player).
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_transfer(
        &mut self,
        call: TransferCall,
        season: bool,
    ) -> Result<TransferOutcome, u16> {
        ffi::career::transfer(call, season)
    }

    /// The world's team files upstream's loader reads (each's number and records) and each team
    /// file's first global number, by file number (`DataJson_LoadTeamFileForCountry`,
    /// `World_GlobalBase`, the oracle's stubs).
    pub fn set_world_team_files(
        &mut self,
        files: Vec<(u8, Vec<[u8; POOL_TEAM_LEN]>)>,
        bases: Vec<u16>,
    ) {
        ffi::career::set_world_files(files, bases);
    }

    /// Upstream's `lookup` among the career's teams (`GetTeamPointer` its own: the team files
    /// loaded; an automatic advance or not, a season's game or a career's): the team reached (0
    /// the current team, 1 the career club, 2 + its place a selected team, 1000 + its place a
    /// transfer market's, 2000 + its place the team file's) and the player's record in it; or,
    /// for a file's load, its result.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_team_lookup(
        &mut self,
        lookup: TeamLookup,
        (auto_advance, season): (bool, bool),
    ) -> Result<(usize, usize), u16> {
        ffi::career::team_lookup(lookup, (auto_advance, season))
    }

    /// Upstream's `call` on the career pool, on the career's globals, a season's game or a
    /// career's: the record patched (`Patch`, `Pooled`), else none.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_pool(
        &mut self,
        call: PoolCall,
        season: bool,
    ) -> Result<Option<Box<[u8; POOL_TEAM_LEN]>>, u16> {
        ffi::career::pool(call, season)
    }

    /// Upstream's `call` filling or updating the career's markets on the career's globals, a
    /// season's game or a career's: the pool's record found (`FindPool`), else none.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_market_fill(
        &mut self,
        call: FillCall,
        season: bool,
    ) -> Result<Option<usize>, u16> {
        ffi::career::market_fill(call, season)
    }

    /// Upstream's `call` on the clubs' offers or the transfer list, on the career's globals and
    /// the career's held teams (`GetTeamPointer` upstream's), rule A's world or 96/97
    /// (`World_Current`), a training game or not: what it returns, if anything.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_offers(
        &mut self,
        call: OfferCall,
        (rule_a, training): (bool, bool),
    ) -> Result<Option<i16>, u16> {
        ffi::career::offers(call, (rule_a, training))
    }

    /// Upstream's weighing of the club's `bid` (`EvaluateTransferOfferNegotiation`, its screen
    /// the oracle's none) on the career's globals and its held teams: what the selling club says
    /// (`_teamWillingToSellOrExchange`, none when the call leaves it), the chairman's messages
    /// shown.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_bid(&mut self, bid: BidOrdinals) -> Result<(Option<i16>, Vec<u16>), u16> {
        ffi::career::bid(bid)
    }

    /// Whether upstream holds a club of `country` in division `league` outside its country's
    /// league (src/teams.c `Team_IsOutsideLeague`, by the compiled competitions).
    #[must_use]
    pub fn outside_league(&mut self, country: u8, league: u8) -> bool {
        ffi::career::outside_league(country, league)
    }

    /// Upstream's career after a match (`UpdateCareerAfterMatch`) on the career's globals, the
    /// secondary and tertiary slots in play or not, the game's tick, the selected teams `teams`
    /// (each its number and record: the chairman's loader gives their prices), the world's own
    /// squad numbers `squad_numbers`: the messages shown (each name its own only for the squad's
    /// news) and the records told left.
    ///
    /// # Errors
    ///
    /// Upstream's halt's reason.
    pub fn career_after_match(
        &mut self,
        in_play: ([bool; 2], u16),
        teams: &[([u8; 2], [u8; 684])],
        squad_numbers: bool,
    ) -> Result<RosterOutcome, u16> {
        ffi::career::after_match(in_play, teams, squad_numbers)
    }

    /// Upstream's career tables.
    #[must_use]
    pub fn career_tables(&mut self) -> CareerTables {
        let (value_indices, value_bases, form_divisors, form_deltas) = ffi::career::tables();
        CareerTables {
            value_indices,
            value_bases,
            form_divisors,
            form_deltas,
        }
    }

    /// Upstream's club's form after a match by its score (`UpdateCareerPlayersFormAfterMatch`)
    /// on the career's globals: the competition `competition` (its 2640 bytes) the working one
    /// or another (`working`), the club the first side or not, the sides' goals and goals by
    /// player record (`_team1GoalCounterByPlayer`, `_team2GoalCounterByPlayer`), a training
    /// game or not.
    pub fn career_form_after_match(
        &mut self,
        competition: (&[u8], bool),
        club_first: bool,
        score: ([u16; 2], [[u8; 32]; 2]),
        training: bool,
    ) {
        ffi::career::form_after_match(competition, club_first, score, training);
    }

    /// Upstream's career's statistics after a match (`Career_UpdateStatsAfterMatch`) on the
    /// career's globals: the working competition (its 2640 bytes; its name a tour's or none),
    /// the sides, the competition's type, the packed score, aggregate, shoot-out and flags, a
    /// season's game or a career's.
    pub fn career_stats_after_match(
        &mut self,
        working: (&[u8], bool),
        sides: StatsSides,
        played: (u16, [u16; 4]),
        season: bool,
    ) {
        ffi::career::stats_after_match(working, sides, played, season);
    }

    /// Upstream's career params loaded from a world's file `text` over its compiled defaults
    /// (`DataJson_LoadCareerParams`, the file put in `folder`, which it reads from): each field
    /// by name, in the struct's order (a per-division knob's as `name[division]`).
    #[must_use]
    pub fn load_career_params(
        &mut self,
        folder: &std::path::Path,
        text: &[u8],
    ) -> Vec<(&'static str, i64)> {
        ffi::career::load_params(folder, text)
    }
}
