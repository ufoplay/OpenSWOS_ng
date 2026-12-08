//! A competition's fixture played, its match the oracle's stand-in.

use super::bindings::diy_competition_c as diy;
use super::bindings::match_sim_c as match_sim;
use super::bindings::swos_amiga_data_imports_c as data;
use super::league::image;
use super::running::IMAGE_LEN;
use super::stubs;
use super::tournament::{STATE_LEN, read};
use crate::cup_play::CupMatchSetup;
use crate::play::ResultSetup;
use crate::played::{CupPlayed, GameCall, StandIn};

/// The cache's word for no result.
const NONE: u16 = u16::MAX;

unsafe extern "C" {
    /// `_extraTimeState`.
    static mut _extraTimeState: u16;
    /// `_penaltiesState`.
    static mut _penaltiesState: u16;
    /// `_gameCanceled`.
    static mut _gameCanceled: u16;
    /// `_exitGameFlag`.
    static mut _exitGameFlag: u16;
    /// `_statsTeam1GoalsCopy`.
    static mut _statsTeam1GoalsCopy: u16;
    /// `_statsTeam2GoalsCopy`.
    static mut _statsTeam2GoalsCopy: u16;
    /// `_statsTeam1Goals`.
    static mut _statsTeam1Goals: u16;
    /// `_statsTeam2Goals`.
    static mut _statsTeam2Goals: u16;
    /// `_team1PenaltyGoals`.
    static mut _team1PenaltyGoals: u16;
    /// `_team2PenaltyGoals`.
    static mut _team2PenaltyGoals: u16;
}

/// The stand-in's result for the next match, none outside a played fixture.
static mut STAND_IN: Option<StandIn> = None;

/// What the last match was started with.
static mut GAME_CALL: Option<GameCall> = None;

/// What a scripted run's played matches were started with, in turn.
static mut SCRIPTED: Vec<GameCall> = Vec::new();

/// The games a scripted run's played matches were started with, taken.
pub(crate) fn take_scripted() -> Vec<GameCall> {
    // SAFETY: a global the lock's holder owns, not borrowed elsewhere.
    unsafe {
        let scripted = &raw mut SCRIPTED;
        std::mem::take(&mut *scripted)
    }
}

/// A scripted menu's played entry: `handler` of upstream's run with the stand-in `stand_in`
/// armed, the game it started kept ([`take_scripted`]).
pub(crate) fn scripted(stand_in: StandIn, handler: impl FnOnce()) {
    // SAFETY: plain reads and writes of globals the lock's holder owns.
    unsafe {
        arm(stand_in);
        handler();
        if let Some(call) = called() {
            let scripted = &raw mut SCRIPTED;
            (*scripted).push(call);
        }
    }
}

/// A played match (src/game_init.c `InitializeInGameTeamsAndStartGame`): in a played fixture,
/// what the competition set recorded and the stand-in's result left; never otherwise, the
/// oracle's other matches simulated.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn InitializeInGameTeamsAndStartGame(
    randomize_pitch: i16,
    min_subs: i16,
    max_subs: i16,
    d3: i16,
    d7: i16,
    _team1: *mut u8,
    _team2: *mut u8,
) {
    // SAFETY: plain reads and writes of globals the lock's holder owns, upstream's call.
    unsafe {
        let armed = &raw mut STAND_IN;
        let stand_in = (*armed)
            .take()
            .expect("the oracle's other matches are simulated");
        let ([pitch_or_season], [season], [pitch]) = (
            data::_gamePitchTypeOrSeason,
            data::_gameSeason,
            data::_gamePitchType,
        );
        let ([first1], [first2]) = (data::_team1GoalsFirstLeg, data::_team2GoalsFirstLeg);
        let ([second], [playing]) = (data::_secondLeg, data::_playing2ndGame);
        GAME_CALL = Some(GameCall {
            params: [randomize_pitch, min_subs, max_subs, d3, d7],
            pitch: [pitch_or_season, season, pitch],
            first_leg: [first1, first2],
            states: [_extraTimeState, _penaltiesState],
            second_leg: [second, playing],
            friendly: match_sim::_isGameFriendly,
            is_career: stubs::_isCareer,
        });
        match stand_in {
            StandIn::Canceled => _gameCanceled = 1,
            StandIn::Played {
                normal,
                total,
                penalties,
                states,
            } => {
                _gameCanceled = 0;
                [_statsTeam1GoalsCopy, _statsTeam2GoalsCopy] = normal;
                [_statsTeam1Goals, _statsTeam2Goals] = total;
                [_team1PenaltyGoals, _team2PenaltyGoals] = penalties;
                [_extraTimeState, _penaltiesState] = states;
            }
        }
    }
}

/// The stand-in armed with `stand_in`, the game neither left nor canceled, the caches empty.
///
/// # Safety
///
/// Plain writes of globals the lock's holder owns.
unsafe fn arm(stand_in: StandIn) {
    // SAFETY: the caller's.
    unsafe {
        STAND_IN = Some(stand_in);
        GAME_CALL = None;
        stubs::GAME_TEXT_LEFT = true;
        _exitGameFlag = 0;
        _gameCanceled = 0;
        data::_cachedViewResultTeam1Goals = [NONE];
        data::_cachedExtraTimeTeam1Goals = [NONE];
        data::_cachedPenaltyShootoutTeam1Score = [NONE];
    }
}

/// What the match was started with, the stand-in disarmed.
///
/// # Safety
///
/// Plain reads and writes of globals the lock's holder owns.
unsafe fn called() -> Option<GameCall> {
    // SAFETY: the caller's.
    unsafe {
        STAND_IN = None;
        stubs::GAME_TEXT_LEFT = false;
        let call = &raw mut GAME_CALL;
        (*call).take()
    }
}

/// `DIY_PlayOrSimulateLeagueFixture(squad_changes, selector)` of `setup`, its match `stand_in`.
pub(crate) fn league(
    setup: &ResultSetup,
    (squad_changes, selector): (i16, i16),
    stand_in: StandIn,
) -> (Box<[u8; IMAGE_LEN]>, Box<[u8; STATE_LEN]>, Option<GameCall>) {
    super::play::set_up_result(setup);
    // SAFETY: plain writes of globals the lock's holder owns; the function reads and writes the
    // globals set, its externs the compiled data's and the stubs.
    unsafe {
        arm(stand_in);
        let played = super::halting(|| {
            diy::DIY_PlayOrSimulateLeagueFixture(squad_changes, selector);
        });
        played.expect("a league match does not halt");
        (image(), read(), called())
    }
}

/// `DIY_PlayCupMatchAndAdvance(squad_changes, mode)` of `setup`, its match `stand_in`.
pub(crate) fn cup(
    setup: &CupMatchSetup,
    (squad_changes, mode): (i16, i16),
    stand_in: StandIn,
) -> CupPlayed {
    super::cup_play::set_up_play(setup);
    // SAFETY: as `league`'s.
    unsafe {
        arm(stand_in);
        let played = super::halting(|| {
            diy::DIY_PlayCupMatchAndAdvance(squad_changes, mode);
        });
        played.expect("a cup match does not halt");
        let taken = super::cup_play::taken();
        (image(), read(), taken, called())
    }
}
