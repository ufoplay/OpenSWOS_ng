//! A match's result as a competition asks for it (docs/PLAN.md M5 #8d): a league's match its
//! normal time, a cup's tie each part as it needs it (upstream diy_competition.c
//! `getCachedOrCalcViewResult`, `getCachedOrCalcExtraTimeResult`, `getCachedOrCalcPenaltyResult`),
//! from a source: the simulation (`Simulation`, M5 #8) or the match
//! engine (M6). A match's setup is the competition's: where it is played, its benches, the
//! players' goals' column.

use openswos_rng::Rng;
use thiserror::Error;

use super::running::{RunningCompetition, TeamBytes};
use super::table::Score;

/// Why a value, or a simulated result, cannot be reckoned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SimError {
    /// A line-up place past the team's line-up (upstream reads past it).
    #[error("line-up place {0} is past the team's")]
    LineUpPastOrder(usize),
    /// A line-up place naming no record of the team (upstream reads past it).
    #[error("player {0} is past the team's records")]
    PlayerPastTeam(i8),
    /// A record past the team's.
    #[error("record {0} is past the team's")]
    RecordPastTeam(usize),
    /// A ball area past the pitch's 35.
    #[error("area {0} is past the pitch's")]
    AreaPastPitch(usize),
    /// A price whose rise is past the table's (a price past the steps: upstream reads past
    /// it).
    #[error("a value {0} steps above the price")]
    RisePastTable(u8),
    /// Tactics past the session's table (upstream reads past it).
    #[error("tactics {0} are past the table")]
    TacticsPastTable(i8),
    /// A place the tactics put no outfield player in (upstream reads past them).
    #[error("place {0} has no outfield player in the tactics")]
    PlayerPastTactics(usize),
    /// A spot past the pitch grid's rows (upstream reads past its map).
    #[error("spot {0:#04x} is past the pitch")]
    SpotPastPitch(u8),
    /// No substitute counted where the team has some (upstream divides by 0).
    #[error("{0} substitutes counted to no weight")]
    NoWeight(u16),
    /// A league's place or team past the competition's image (upstream reads past it).
    #[error("index {0} is past the competition's")]
    IndexPastCompetition(usize),
    /// A team not in its league (upstream halts, 0x6006).
    #[error("team {0:?} is not in its league (upstream halts, 0x6006)")]
    NotInCompetition(TeamBytes),
    /// A team that is not loaded.
    #[error("team {0:?} is not loaded")]
    UnknownTeam(TeamBytes),
    /// A record the stand-ins' table does not hold (upstream reads past it).
    #[error("record {0} is past the stand-ins' table")]
    StandInPastTable(i8),
    /// Substitutes past the stand-ins' tables (upstream reads past them).
    #[error("{0} substitutes are past the stand-ins' tables")]
    SubstitutesPastTable(u16),
    /// A player's goals past the team's record (upstream writes past it).
    #[error("goal column {0} is past the team's record")]
    ColumnPastTeam(u16),
    /// A career club's player's form asked of another team.
    #[error("another team than the career club")]
    NotCareerClub,
    /// A side whose identity names no squad (upstream reads past its loaded teams).
    #[error("side {0} names no squad")]
    NoSquad(i32),
    /// Extra time asked of a simulation before any normal time.
    #[error("extra time before a normal time")]
    NoNormalTime,
}

/// Where a match is played (upstream's mode flag: 0 the home side's ground, 0xFF neutral).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Venue {
    /// The home side's ground: its advantage counts.
    Home,
    /// Neutral: a single-leg final's, a league's played once each way round.
    Neutral,
}

/// A match's two sides, the home side first, each its identity: -1 (any below 0) the career
/// club, otherwise its index among the selected teams (upstream `diy_resolve_team`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Sides {
    /// The home side's identity.
    pub home: i32,
    /// The away side's identity.
    pub away: i32,
}

/// A match's setup: where it is played, its benches, its goals' column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MatchSetup {
    /// Where it is played.
    pub venue: Venue,
    /// The fewest substitutes and the most (upstream passes a league's
    /// `leagueMinSubstitutes`, `leagueMaxSubstitutes`, a cup's `minSubstitutes`,
    /// `pointsForAWin`).
    pub substitutes: (u16, u16),
    /// The players' goals' column its goals count in (upstream's word of the competition's
    /// `compSlot` and `slotId`).
    pub column: u16,
}

impl MatchSetup {
    /// The setup of a match of `competition` at `venue`, its benches `substitutes`: the goals'
    /// column the competition's.
    #[must_use]
    pub fn of(competition: &RunningCompetition, venue: Venue, substitutes: (u16, u16)) -> Self {
        Self {
            venue,
            substitutes,
            column: u16::from_le_bytes([competition.comp_slot(), competition.slot_id()]),
        }
    }
}

/// A match the engine played, its result as its competition keeps it until asked (upstream
/// `PlayDIYLeagueMatchAndCacheResult`, `PlayDIYCupFixtureAndCacheResult`: the caches
/// `_cachedViewResultTeam1Goals`, `_cachedExtraTimeTeam1Goals`,
/// `_cachedPenaltyShootoutTeam1Score` and their second teams'), the game's first team the home
/// side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Played {
    /// Normal time's goals.
    pub normal_time: Score,
    /// Extra time's own goals, when it was played.
    pub extra_time: Option<Score>,
    /// The shoot-out's penalties, when one was taken.
    pub penalties: Option<Score>,
}

/// What a match's result is made of, each asked for only when the competition needs it, in
/// upstream's order: normal time, then extra time, then penalties; each drawn by `rng` as a
/// source draws.
pub trait MatchResults {
    /// The goals of normal time of the match between `sides` in `competition`, set up as
    /// `setup`.
    ///
    /// # Errors
    ///
    /// [`SimError`] when the source cannot give them.
    fn normal_time(
        &mut self,
        competition: &RunningCompetition,
        sides: Sides,
        setup: &MatchSetup,
        rng: &mut Rng,
    ) -> Result<Score, SimError>;

    /// The goals of the extra time alone of the match between `sides` (its normal time the
    /// last asked).
    ///
    /// # Errors
    ///
    /// [`SimError`] when the source cannot give them.
    fn extra_time(&mut self, sides: Sides, rng: &mut Rng) -> Result<Score, SimError>;

    /// The shoot-out's penalties of the match between `sides`.
    ///
    /// # Errors
    ///
    /// [`SimError`] when the source cannot give them.
    fn penalties(&mut self, sides: Sides, rng: &mut Rng) -> Result<Score, SimError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_goals_column_is_the_word_of_the_slots() {
        let mut competition = RunningCompetition::default();
        competition.set_comp_slot(2);
        competition.set_slot_id(1);
        let setup = MatchSetup::of(&competition, Venue::Neutral, (3, 5));
        assert_eq!(
            setup,
            MatchSetup {
                venue: Venue::Neutral,
                substitutes: (3, 5),
                column: 0x0102,
            }
        );
    }
}
