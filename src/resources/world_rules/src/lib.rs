#![doc = include_str!("../readme.md")]
// Resource crates handle untrusted data: every access is checked.
#![deny(clippy::indexing_slicing)]

pub mod benches;
pub mod calendar;
pub mod competition_classes;
pub mod continental_cups;
pub mod corrections;
pub mod country_details;
pub mod cup_clubs;
pub mod draws;
pub mod europe;
pub mod european_knockouts;
pub mod file;
pub mod finance;
pub mod fixtures;
pub mod league_groups;
pub mod league_phases;
pub mod league_playoffs;
pub mod league_splits;
pub mod match_rules;
pub mod national_competitions;
pub mod national_cups;
pub mod national_seasons;
pub mod rules;
pub mod season;
pub mod simulated_cups;
pub mod state_championships;
pub mod strings;
pub mod super_cups;
pub mod team_files;
pub mod team_pools;
pub mod transfer_market;
pub mod uefa_seeds;

pub use benches::{Benches, DivisionBench, TitleBench};
pub use calendar::Calendar;
pub use competition_classes::{AdvancedFrom, CompetitionClasses, JudgedQualifier, TrophyClasses};
pub use continental_cups::{
    AccessClub, AccessEntrant, AccessPlace, Association, AssociationRule, Confederation,
    ContinentalClub, ContinentalCup, ContinentalCups, ContinentalRound, Draw, ForcedEntry,
    ForcedPlaces, ForcedRound, GuestClub, HolderOf, HolderPlace, RankedClub, RoundKind, Route,
    TieLevel,
};
pub use corrections::{Corrections, DivisionCorrection, LeagueCorrection};
pub use country_details::{CountryDetail, CountryDetails};
pub use cup_clubs::CupClubs;
pub use draws::{
    BestPlaced, Draws, OwnDraw, Pattern, REGION_WEIGHTS, Ranking, RegionWeights, StageDraw,
};
pub use europe::{Europe, FirstSeasonFile};
pub use european_knockouts::{EuropeanKnockouts, KNOCKOUT_CUPS, KnockoutPlaces};
pub use file::{RulesFile, read, write};
pub use finance::{CupPrizes, Finance, FinanceSettings};
pub use fixtures::{CompetitionSchedule, Fixtures, Schedule};
pub use league_groups::{GroupClub, GroupLeague, GroupLevel, LeagueGroups};
pub use league_phases::{LeaguePhases, PhaseContest, TieContest};
pub use league_playoffs::{
    ContestNames, FixedTiers, LeaguePlayoffs, PlayOffTexts, PlayoffContests, PlayoffLeague,
    PromedioClub, SecondTeam, WinnersLine, WinnersSource, WinnersSourceError,
};
pub use league_splits::{LeagueSplit, LeagueSplits, PointsRule, SplitGroup, SplitPair, SplitStage};
pub use match_rules::{MatchRules, RuleSettings, StoppageEra};
pub use national_competitions::{CompetitionCycle, CycleGroup, NationalCompetitions};
pub use national_cups::{NationalCup, NationalCups};
pub use national_seasons::{
    ContinentalCompetitions, GroupedCompetitions, NationalCycle, NationalFriendlies,
    NationalRegion, NationalSeasons, PICKS, Pick, PickList, PickMark, QualifyingCount,
    RegionCompetitions, RegionQualifying, RegionTour, WorldCupQualifying,
};
pub use rules::{Rules, RulesError, RulesFileKind};
pub use season::{
    CopaQualifying, EuropeanEnd, FinalsQualifier, FinalsQualifying, Season, SeasonEnd, SeedGroup,
};
pub use simulated_cups::{
    BeforeLine, Club, ClubStrength, FirstSeasonCup, FirstSeasonRound, LevelCup, LevelCupRound,
    LevelCupTie, RoundHost, SimulatedCups, TieSide, TieWinner,
};
pub use state_championships::{
    ContestCalendar, ContestDraw, ContestStage, DrawKind, PoolClub, PoolSlot, Relegation,
    RoundSides, SimulatedClub, SimulatedStage, State, StateChampionships, StateContest,
    StateCountry, StatePool, StatePoolFile, StateSimulation,
};
pub use strings::Strings;
pub use super_cups::{EntrantRule, SuperCup, SuperCupEntrant, SuperCupLeague, SuperCups};
pub use team_files::{GuestFile, SecondFile, TeamFiles, TodaysName, TodaysNames};
pub use team_pools::{TeamPool, TeamPools};
pub use transfer_market::{BidRule, TransferMarket};
pub use uefa_seeds::{UEFA_SEASONS, UefaAssociation, UefaClub, UefaSeeds};
