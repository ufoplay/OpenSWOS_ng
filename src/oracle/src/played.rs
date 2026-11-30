//! A competition's fixture played (upstream src/diy_competition.c
//! `DIY_PlayOrSimulateLeagueFixture`, `DIY_PlayCupMatchAndAdvance` with a selector that plays
//! it): its match the oracle's stand-in (`InitializeInGameTeamsAndStartGame`), which records
//! what the competition set for it and leaves the result given.

use crate::Oracle;
use crate::cup_play::{CupMatchSetup, Taken};
use crate::ffi;
use crate::play::ResultSetup;
use crate::running::IMAGE_LEN;
use crate::tournament::STATE_LEN;

/// A cup's played match's outcome: the competition and the tournament's state after, the parts
/// asked of the simulation's stubs, what the match was started with.
pub type CupPlayed = (
    Box<[u8; IMAGE_LEN]>,
    Box<[u8; STATE_LEN]>,
    Taken,
    Option<GameCall>,
);

/// What the competition started its match with: `InitializeInGameTeamsAndStartGame`'s
/// parameters and the globals it set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameCall {
    /// `randomizePitch`, `minSubs`, `maxSubs`, `d3`, `d7`.
    pub params: [i16; 5],
    /// `_gamePitchTypeOrSeason`, `_gameSeason`, `_gamePitchType`.
    pub pitch: [u16; 3],
    /// `_team1GoalsFirstLeg`, `_team2GoalsFirstLeg`.
    pub first_leg: [u16; 2],
    /// `_extraTimeState`, `_penaltiesState`.
    pub states: [u16; 2],
    /// `_secondLeg`, `_playing2ndGame`.
    pub second_leg: [u16; 2],
    /// `_isGameFriendly`.
    pub friendly: u16,
    /// `_isCareer`.
    pub is_career: u16,
}

/// The result the stand-in's match leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandIn {
    /// The game canceled (`_gameCanceled`).
    Canceled,
    /// Played: normal time's goals (`_statsTeam1GoalsCopy`), the whole match's
    /// (`_statsTeam1Goals`), the shoot-out's (`_team1PenaltyGoals`), extra time's and the
    /// shoot-out's states after (`_extraTimeState`, `_penaltiesState`).
    Played {
        /// Normal time's goals.
        normal: [u16; 2],
        /// The whole match's.
        total: [u16; 2],
        /// The shoot-out's.
        penalties: [u16; 2],
        /// The states after.
        states: [u16; 2],
    },
}

impl Oracle {
    /// `DIY_PlayOrSimulateLeagueFixture(squad_changes, selector)` of `setup` (its goals none:
    /// the caches empty), its match `stand_in`: the competition and the tournament's state
    /// after, what the match was started with.
    #[must_use]
    pub fn play_league_fixture(
        &mut self,
        setup: &ResultSetup,
        selector: (i16, i16),
        stand_in: StandIn,
    ) -> (Box<[u8; IMAGE_LEN]>, Box<[u8; STATE_LEN]>, Option<GameCall>) {
        ffi::played::league(setup, selector, stand_in)
    }

    /// `DIY_PlayCupMatchAndAdvance(squad_changes, mode)` of `setup` (its results the
    /// simulation's stubs' for the parts not cached), its match `stand_in`: the competition and
    /// the tournament's state after, the parts asked of the stubs, what the match was started
    /// with.
    #[must_use]
    pub fn play_cup_fixture(
        &mut self,
        setup: &CupMatchSetup,
        mode: (i16, i16),
        stand_in: StandIn,
    ) -> CupPlayed {
        ffi::played::cup(setup, mode, stand_in)
    }
}
