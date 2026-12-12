//! A training game's line-ups (docs/PLAN.md M8 #3d2; upstream src/training_match.c
//! `TrainingMatch_SaveLastMatchState`, `TrainingMatch_RestoreLastMatchState`,
//! `TrainingMatch_RestoreSavedTeamSelectionState`, `CheckIfTeamIsChanged`): the club's line-up
//! the last match left kept around a training game and given back after it, the training game's
//! own line-up (saved by `super::roster::save_team_selection`) given back before it, and
//! whether the club's line-up changed since the last match. Each the career's own scalars.

use thiserror::Error;

pub mod b_team;
pub mod game;

pub use b_team::{SIDE_NAME_LEN, SideNames, build_b_team};
pub use game::{TrainingPlayer, play_training_game};

use super::state::{CareerState, CareerStateError};
use openswos_sim::CAREER_LINE_UP;

/// The starters a line-up's change is checked by (`CheckIfTeamIsChanged`: places 0 to 10).
const STARTERS: usize = 11;

/// Why a training game's line-ups cannot be kept or given back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TrainingError {
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// A kept line-up's array not of the club's places (its length), or no saved tactics.
    #[error("a kept line-up of {0} entries")]
    Entries(usize),
    /// Upstream halts (its reason): a B team's position order run out.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// Tactics past the session's table, or a position map past the maps (the index).
    #[error("tactics or a position map {0} past the tables")]
    Tactics(usize),
    /// A player past the team's records (the place).
    #[error("player {0} past the records")]
    Player(u8),
    /// The club's name of no end within a side's name (upstream writes past it).
    #[error("the club's name has no end within a side's name")]
    Name,
    /// The club's trialists cannot be counted, or the training's line-up saved.
    #[error(transparent)]
    Roster(#[from] super::roster::RosterError),
    /// The friendly's game cannot be set up.
    #[error(transparent)]
    Game(#[from] openswos_played::PlayedError),
}

/// `entries` checked of the club's places.
fn places(entries: usize) -> Result<(), TrainingError> {
    if entries == CAREER_LINE_UP {
        Ok(())
    } else {
        Err(TrainingError::Entries(entries))
    }
}

/// The club's line-up kept before a training game (`TrainingMatch_SaveLastMatchState`): each
/// record's shirt where upstream's `GetPlayer` reaches it (`_lastMatchSavedShirtNums`), the
/// line-up's places (`_lastMatchPlayers`), the club's tactics (`_currentTactics`), the selected
/// player's place, the club's controls, the manager's coaching or playing.
///
/// # Errors
///
/// [`TrainingError`] for a kept line-up's array not of the club's places; as the club's team's.
/// The state is left then.
pub fn save_last_match(state: &mut CareerState) -> Result<(), TrainingError> {
    let scalars = &state.scalars;
    places(scalars.last_match_saved_shirt_nums.len())?;
    places(scalars.last_match_players.len())?;
    places(scalars.current_match_players.len())?;
    let players = state.club_players()?;
    let club = state.club_team()?;
    let scalars = &mut state.scalars;
    for (record, shirt) in scalars
        .last_match_saved_shirt_nums
        .iter_mut()
        .enumerate()
        .rev()
    {
        *shirt = players.shirt(record).cast_unsigned();
    }
    scalars
        .last_match_players
        .copy_from_slice(&scalars.current_match_players);
    scalars.current_tactics = club.tactics();
    scalars.last_match_saved_player_pos = scalars.sel_team_selected_player_position;
    scalars.last_match_saved_team_controls = club.controls();
    scalars.last_match_saved_coach_or_player = scalars.coach_or_player;
    Ok(())
}

/// The club's line-up kept given back after a training game
/// (`TrainingMatch_RestoreLastMatchState`): the manager's coaching or playing, the club's
/// controls, the selected player's place, the club's tactics, the line-up's places, then each
/// record's shirt where `GetPlayer` reaches it by the line-up given back.
///
/// # Errors
///
/// [`TrainingError`] for a kept line-up's array not of the club's places; as the club's team's.
/// The state is left then.
pub fn restore_last_match(state: &mut CareerState) -> Result<(), TrainingError> {
    let scalars = &state.scalars;
    places(scalars.last_match_saved_shirt_nums.len())?;
    places(scalars.last_match_players.len())?;
    places(scalars.current_match_players.len())?;
    let mut club = state.club_team()?;
    club.set_controls(scalars.last_match_saved_team_controls);
    club.set_tactics(scalars.current_tactics);
    state.set_club(&club)?;
    let scalars = &mut state.scalars;
    scalars.coach_or_player = scalars.last_match_saved_coach_or_player;
    scalars.sel_team_selected_player_position = scalars.last_match_saved_player_pos;
    scalars
        .current_match_players
        .copy_from_slice(&scalars.last_match_players);
    let shirts = scalars.last_match_saved_shirt_nums.clone();
    let mut players = state.club_players()?;
    for (record, &shirt) in shirts.iter().enumerate().rev() {
        players.set_shirt(record, shirt.cast_signed());
    }
    state.set_club_players(&players)?;
    Ok(())
}

/// The training game's own line-up given back before it
/// (`TrainingMatch_RestoreSavedTeamSelectionState`): its places, the club's tactics, the selected
/// player's place, then each record's shirt where `GetPlayer` reaches it by those places.
///
/// # Errors
///
/// [`TrainingError::Entries`] for a saved line-up not of the club's places, or no saved tactics;
/// as the club's team's. The state is left then.
pub fn restore_team_selection(state: &mut CareerState) -> Result<(), TrainingError> {
    let scalars = &state.scalars;
    places(scalars.training_match_saved_players.len())?;
    places(scalars.training_match_saved_shirt_nums.len())?;
    places(scalars.current_match_players.len())?;
    let tactics = *scalars
        .training_match_saved_tactics
        .first()
        .ok_or(TrainingError::Entries(
            scalars.training_match_saved_tactics.len(),
        ))?;
    let mut club = state.club_team()?;
    club.set_tactics(tactics);
    state.set_club(&club)?;
    let scalars = &mut state.scalars;
    scalars
        .current_match_players
        .copy_from_slice(&scalars.training_match_saved_players);
    scalars.sel_team_selected_player_position = scalars.training_match_saved_player_pos;
    let shirts = scalars.training_match_saved_shirt_nums.clone();
    let mut players = state.club_players()?;
    for (record, &shirt) in shirts.iter().enumerate().rev() {
        players.set_shirt(record, shirt.cast_signed());
    }
    state.set_club_players(&players)?;
    Ok(())
}

/// Whether the club's line-up changed since the last match (`CheckIfTeamIsChanged`): its
/// starters' places, the club's tactics, or the selected player's place, against those kept.
///
/// # Errors
///
/// [`TrainingError`] for a line-up short of the starters; as the club's team's.
pub fn team_changed(state: &CareerState) -> Result<bool, TrainingError> {
    let scalars = &state.scalars;
    let (Some(now), Some(then)) = (
        scalars.current_match_players.get(..STARTERS),
        scalars.last_match_players.get(..STARTERS),
    ) else {
        return Err(TrainingError::Entries(
            scalars
                .current_match_players
                .len()
                .min(scalars.last_match_players.len()),
        ));
    };
    Ok(now != then
        || scalars.current_tactics != state.club_team()?.tactics()
        || scalars.last_match_saved_player_pos != scalars.sel_team_selected_player_position)
}
