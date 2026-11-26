//! The match's HUD sprites the match itself decides (upstream src/game_hud.c, src/shirt_numbers.c
//! `ShirtNumber_Sprite`): the number over each team's controlled player, the mark over a
//! team's marked player, the player's name in a corner (`name`). Their pictures and places are
//! the state's; drawing them is the view's.

mod name;

pub use name::*;

use thiserror::Error;

use super::game_types::PlayerState;
use super::portable::{Pointer, TeamSide};
use super::rules::MatchRules;
use super::sprites::SpriteId;
use super::state::MatchState;
use openswos_hil_resource::TeamGame;

/// The match's first shirt number sprite, less 1: numbers 1 to 16 are the game's own
/// (`MATCH_BASE`, `SPR_CORNER_FLAG_FRAME_3`).
const NUMBERS_BASE: i16 = 1073;

/// The first shirt number the game has no sprite for (`s_match.first`).
const FIRST_MADE: i8 = 17;

/// The sprite of number 17, the first made (`SHIRT_NUMBER_SPRITE_17`).
const FIRST_MADE_SPRITE: i16 = 1310;

/// The highest shirt number with a sprite.
const LAST_NUMBER: i8 = 99;

/// No picture (`-1`).
const NO_PICTURE: i16 = -1;

/// The player mark's picture.
const MARK_PICTURE: i16 = 0x442;

/// How high over a player his number or mark is drawn.
const ABOVE_PLAYER: i16 = 20;

/// The tick's bit the numbers and the mark blink by.
const BLINK_BIT: u16 = 0x10;

/// A team's players on the pitch, the marked player's places.
const ON_PITCH: i16 = 11;

/// Why a HUD sprite cannot be placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum HudError {
    /// A team's game record or sprites' table is not the team's (upstream reads through it).
    #[error("a team's record or sprites' table points nowhere")]
    NoTeam,
    /// A player pointer upstream reads through is the -1 sentinel.
    #[error("a player pointer is the -1 sentinel")]
    SentinelPlayer,
    /// A player pointer upstream reads through is null.
    #[error("a player pointer is null")]
    NullPlayer,
    /// A player's ordinal is no place of his team's 16.
    #[error("player ordinal {0} is no place of a team's 16")]
    NoPlace(i16),
}

/// The sprite of shirt number `number` in a match (upstream `ShirtNumber_Sprite`): the game's for
/// 1 to 16, the made ones for 17 to 99 when the view made them, none otherwise.
#[must_use]
pub fn shirt_number_sprite(rules: &MatchRules, number: i8) -> i16 {
    if (1..FIRST_MADE).contains(&number) {
        NUMBERS_BASE + i16::from(number)
    } else if (FIRST_MADE..=LAST_NUMBER).contains(&number) && rules.shirt_numbers_made {
        FIRST_MADE_SPRITE + i16::from(number - FIRST_MADE)
    } else {
        NO_PICTURE
    }
}

/// The game record of `team`'s match info.
fn record(state: &MatchState, team: TeamSide) -> Result<&TeamGame, HudError> {
    let info = match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    };
    match info.in_game_team {
        Pointer::To(TeamSide::Top) => Ok(&state.teams.top_team_in_game),
        Pointer::To(TeamSide::Bottom) => Ok(&state.teams.bottom_team_in_game),
        Pointer::Null | Pointer::Sentinel => Err(HudError::NoTeam),
    }
}

/// `sprite` drawn over `player`: his place, `ABOVE_PLAYER` higher.
fn over(state: &mut MatchState, sprite: SpriteId, player: SpriteId, picture: i16) {
    let (x, y, z) = {
        let player = &state.sprites[player];
        (player.x.whole(), player.y.whole(), player.z.whole())
    };
    let hud = &mut state.sprites[sprite];
    hud.image_index = picture;
    hud.x = hud.x.with_whole(x);
    hud.z = hud.z.with_whole(z.wrapping_add(ABOVE_PLAYER));
    hud.y = hud.y.with_whole(y);
}

/// The number over each team's controlled player (upstream `UpdateControlledPlayerNumbers`): a
/// human's team or a coach's, or any in training; blinking, the top team's and the bottom's in
/// turn, while he is the marked player; hidden otherwise.
///
/// # Errors
///
/// [`HudError`] when a team's record, its controlled player or his ordinal is not upstream's (the
/// top team's number placed when the bottom's fails).
pub fn update_controlled_player_numbers(
    state: &mut MatchState,
    rules: &MatchRules,
) -> Result<(), HudError> {
    let blink = state.clock.current_game_tick & BLINK_BIT != 0;
    for (sprite, team, shown_on_blink) in [
        (SpriteId::Team1CurPlayerNum, TeamSide::Top, true),
        (SpriteId::Team2CurPlayerNum, TeamSide::Bottom, false),
    ] {
        let info = match team {
            TeamSide::Top => &state.teams.top_team_data,
            TeamSide::Bottom => &state.teams.bottom_team_data,
        };
        let human = info.is_pl_coach != 0 || info.player_number != 0 || rules.training;
        let controlled = info.controlled_player;
        let picture = match (human, controlled) {
            (false, _) | (true, Pointer::Null) => None,
            (true, Pointer::Sentinel) => return Err(HudError::SentinelPlayer),
            (true, Pointer::To(player)) => {
                let game = record(state, team)?;
                let ordinal = state.sprites[player].player_ordinal;
                let place = ordinal.wrapping_sub(1);
                if place == game.marked_player && blink != shown_on_blink {
                    None
                } else {
                    let number = usize::try_from(place)
                        .ok()
                        .and_then(|place| game.players.get(place))
                        .ok_or(HudError::NoPlace(ordinal))?
                        .shirt_number;
                    Some((player, shirt_number_sprite(rules, number)))
                }
            }
        };
        match picture {
            Some((player, picture)) => over(state, sprite, player, picture),
            None => state.sprites[sprite].image_index = NO_PICTURE,
        }
    }
    Ok(())
}

/// The mark over a team's marked player (upstream `MarkPlayer`): the top team's and the bottom's
/// in turn, while he is on the pitch and in his normal state; hidden otherwise. A gameplay mod's
/// offset of it is the mods' (out of scope).
///
/// # Errors
///
/// [`HudError::NoTeam`] when the team's record or sprites' table is not upstream's (the mark
/// hidden).
pub fn mark_player(state: &mut MatchState) -> Result<(), HudError> {
    let team = if state.clock.current_game_tick & BLINK_BIT != 0 {
        TeamSide::Bottom
    } else {
        TeamSide::Top
    };
    state.sprites[SpriteId::PlayerMark].image_index = NO_PICTURE;
    let marked = record(state, team)?.marked_player;
    if !(0..ON_PITCH).contains(&marked) {
        return Ok(());
    }
    let info = match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    };
    let Pointer::To(first) = info.sprites_table else {
        return Err(HudError::NoTeam);
    };
    let player = first
        .players()
        .and_then(|players| players.get(usize::try_from(marked).ok()?).copied())
        .ok_or(HudError::NoTeam)?;
    if PlayerState::try_from(state.sprites[player].player_state) != Ok(PlayerState::Normal) {
        return Ok(());
    }
    over(state, SpriteId::PlayerMark, player, MARK_PICTURE);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_engine::portable::SpritesTableSlot;
    use crate::match_engine::sprites::TEAM_PLAYERS;
    use openswos_math::Fixed;

    #[test]
    fn a_shirt_number_s_sprite_is_the_game_s_or_a_made_one() {
        let made = MatchRules {
            shirt_numbers_made: true,
            ..MatchRules::default()
        };
        assert_eq!(shirt_number_sprite(&made, 1), 1074);
        assert_eq!(shirt_number_sprite(&made, 16), 1089);
        assert_eq!(shirt_number_sprite(&made, 17), 1310);
        assert_eq!(shirt_number_sprite(&made, 99), 1392);
        assert_eq!(shirt_number_sprite(&MatchRules::default(), 17), NO_PICTURE);
        assert_eq!(shirt_number_sprite(&made, 0), NO_PICTURE);
        assert_eq!(shirt_number_sprite(&made, 100), NO_PICTURE);
    }

    /// A state of the teams' records and tables, the top team human, controlling its fifth
    /// player at (100, 200).
    fn human_top() -> MatchState {
        let mut state = MatchState::default();
        let teams = &mut state.teams;
        teams.top_team_data.in_game_team = Pointer::To(TeamSide::Top);
        teams.bottom_team_data.in_game_team = Pointer::To(TeamSide::Bottom);
        teams.top_team_data.sprites_table = Pointer::To(SpritesTableSlot(0));
        teams.bottom_team_data.sprites_table = Pointer::To(SpritesTableSlot(TEAM_PLAYERS));
        teams.top_team_data.player_number = 1;
        teams.top_team_data.controlled_player = Pointer::To(SpriteId::Team1Player5);
        teams.top_team_in_game.players[4].shirt_number = 7;
        teams.top_team_in_game.marked_player = -1;
        teams.bottom_team_in_game.marked_player = -1;
        let player = &mut state.sprites[SpriteId::Team1Player5];
        player.player_ordinal = 5;
        player.x = Fixed::from_parts(100, 0);
        player.y = Fixed::from_parts(200, 0);
        state
    }

    #[test]
    fn a_human_team_s_controlled_player_shows_his_number() {
        let mut state = human_top();
        state.sprites[SpriteId::Team2CurPlayerNum].image_index = 5;
        assert_eq!(
            update_controlled_player_numbers(&mut state, &MatchRules::default()),
            Ok(())
        );
        let number = &state.sprites[SpriteId::Team1CurPlayerNum];
        assert_eq!(number.image_index, NUMBERS_BASE + 7);
        assert_eq!(
            (number.x.whole(), number.y.whole(), number.z.whole()),
            (100, 200, 20)
        );
        assert_eq!(
            state.sprites[SpriteId::Team2CurPlayerNum].image_index,
            NO_PICTURE,
            "the computer's"
        );
        state.teams.top_team_in_game.marked_player = 4;
        assert_eq!(
            update_controlled_player_numbers(&mut state, &MatchRules::default()),
            Ok(())
        );
        assert_eq!(
            state.sprites[SpriteId::Team1CurPlayerNum].image_index,
            NO_PICTURE,
            "marked: blinking, off at tick 0"
        );
    }

    #[test]
    fn the_mark_shows_over_a_team_s_marked_normal_player() {
        let mut state = human_top();
        state.teams.top_team_in_game.marked_player = 4;
        assert_eq!(mark_player(&mut state), Ok(()));
        assert_eq!(
            state.sprites[SpriteId::PlayerMark].image_index,
            MARK_PICTURE
        );
        state.clock.current_game_tick = BLINK_BIT;
        assert_eq!(mark_player(&mut state), Ok(()));
        assert_eq!(
            state.sprites[SpriteId::PlayerMark].image_index,
            NO_PICTURE,
            "the bottom team's turn, none marked"
        );
        state.teams.bottom_team_data.in_game_team = Pointer::Null;
        assert_eq!(mark_player(&mut state), Err(HudError::NoTeam));
    }
}
