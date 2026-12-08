//! A training game (upstream src/training_match.c `PlayTrainingGame`, docs/PLAN.md M8 #3d2c):
//! the club's trialists counted for it, its line-ups kept and given back around a friendly of
//! the club against its B team, the friendly the player's.

use openswos_rng::Rng;
use openswos_tac_resource::TeamTactics;

use super::{
    SideNames, TrainingError, build_b_team, restore_last_match, restore_team_selection,
    save_last_match,
};
use crate::career::roster::season_trialists::save_team_selection;
use crate::career::roster::{Roster, WorldSquad, adjust_for_trialists};
use crate::career::state::{CareerState, HeldTeam};
use crate::career::team_file::{TeamFiles, TeamReader};
use crate::played::selector::LineUpAsked;
use crate::played::{FixtureGame, friendly_game, friendly_line_up};
use crate::sim::StatusRules;

/// A training game's trialists' count's mode (`TrainingMatch_AdjustSelectedTeamRosterForTrialists`'
/// `excludeFlags` 1), its bench (2).
const TRIALS_MODE: i16 = 1;

/// A training game's benches: two substitutes a side, two named (`_minSubstitutes`,
/// `_maxSubstitutes`).
const TRAINING_BENCH: u16 = 2;

/// A training game's pitch: by type (`_pitchTypeOrSeason` 0), the season the eighth month's
/// (`_friendlySeason` 8, unread), drawn (`_friendlyPitchType` 0xFFFF).
const TRAINING_PITCH: (u16, u16, i16) = (0, 8, -1);

/// The menus' current team none after it (`_currentTeamNumber` 0xFFFF).
const NO_TEAM: u16 = u16::MAX;

/// Who plays a training game's friendly (the line-up's menu, the match, its end kept in the
/// club's record and the B team's): the view's player, or a driver's.
pub trait TrainingPlayer {
    /// The friendly `game` of the club against its B team (the menus' current team), the
    /// line-up asked `line_up`, the sides named `names`, played on `state`.
    fn play(
        &mut self,
        asked: (&FixtureGame, &LineUpAsked),
        names: &SideNames,
        state: &mut CareerState,
    );
}

/// A training game (`PlayTrainingGame`), its players' availability `rules`' but for a training
/// game's: the club's trialists counted for it (a training game's count, its bench of two); the
/// club's line-up kept ([`save_last_match`]); the training's own given back
/// ([`restore_team_selection`]); the B team built ([`build_b_team`]); the friendly of the club
/// against it ([`friendly_game`]: a drawn pitch, two substitutes a side) played by `player`;
/// no menus' current team; the training's line-up saved ([`save_team_selection`]); the club's
/// given back ([`restore_last_match`]). Answers the sides' names.
///
/// # Errors
///
/// [`TrainingError`] as each step's; the state is left part changed (upstream halts).
pub fn play_training_game<W: WorldSquad, F: TeamFiles>(
    state: &mut CareerState,
    (roster, reader, tactics): (&mut Roster<'_, W>, &TeamReader<'_, F>, &[TeamTactics]),
    (rules, player): (&StatusRules, &mut dyn TrainingPlayer),
    rng: &mut Rng,
) -> Result<SideNames, TrainingError> {
    let training = StatusRules {
        training: true,
        ..*rules
    };
    adjust_for_trialists(
        state,
        roster,
        (
            HeldTeam::Club,
            StatusRules {
                mode: TRIALS_MODE,
                ..training
            },
            TRAINING_BENCH,
        ),
        rng,
    )?;
    save_last_match(state)?;
    restore_team_selection(state)?;
    let names = build_b_team(state, (reader, tactics), &training)?;
    let game = friendly_game(TRAINING_PITCH, (TRAINING_BENCH, TRAINING_BENCH))?;
    player.play((&game, &friendly_line_up(TRAINING_BENCH)), &names, state);
    state.scalars.current_team_number = NO_TEAM;
    save_team_selection(state)?;
    restore_last_match(state)?;
    Ok(names)
}
