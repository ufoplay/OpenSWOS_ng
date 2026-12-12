//! The game's options (upstream src/menus.c `SetDefaultOptions`, the OPTIONS screen): the
//! game's length, the pitch, the automatic replays, all teams equal, the highlights saved
//! automatically, the menus' music. A career's save keeps them with its scalars; its
//! competitions play on the options' pitch.

use openswos_career_save_resource::CareerScalars;

use openswos_competition::start::Pitch;

/// The game's options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOptions {
    /// The game's length (`_gameLength`: 0 the shortest).
    pub game_length: u16,
    /// The pitch (`_pitchType`).
    pub pitch: Pitch,
    /// The replays shown automatically (`_autoReplays`).
    pub auto_replays: bool,
    /// All the players' teams equal (`_allPlayerTeamsEqual`).
    pub all_teams_equal: bool,
    /// The highlights saved automatically (`_autoSaveHighlights`).
    pub auto_save_highlights: bool,
    /// The menus' music (`_menuMusic`).
    pub menu_music: bool,
}

impl Default for GameOptions {
    /// The game's (`SetDefaultOptions`, as a game starts): the shortest game, the season's
    /// pitch, the replays shown and the highlights saved automatically, the menus' music, the
    /// teams as they are. Upstream's SDL build then applies SWOS.ini's `[options]`, the
    /// front end's.
    fn default() -> Self {
        Self {
            game_length: 0,
            pitch: Pitch::Seasonal,
            auto_replays: true,
            all_teams_equal: false,
            auto_save_highlights: true,
            menu_music: true,
        }
    }
}

impl GameOptions {
    /// The options in the career's `scalars`, as upstream's globals hold them.
    pub fn apply(self, scalars: &mut CareerScalars) {
        let Self {
            game_length,
            pitch,
            auto_replays,
            all_teams_equal,
            auto_save_highlights,
            menu_music,
        } = self;
        scalars.game_length = game_length;
        scalars.pitch_type = pitch.code();
        scalars.auto_replays = u16::from(auto_replays);
        scalars.all_player_teams_equal = u16::from(all_teams_equal);
        scalars.auto_save_highlights = u16::from(auto_save_highlights);
        scalars.menu_music = u16::from(menu_music);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream's `SEASONAL` pitch (src/menus.c).
    const SEASONAL: u16 = 0xFFFE;

    /// A pitch's type and a game's length set apart from the defaults.
    const TYPE: i16 = 2;

    /// See [`TYPE`].
    const LENGTH: u16 = 3;

    #[test]
    fn the_default_options_are_the_game_s_as_it_starts() {
        let mut scalars = CareerScalars {
            game_length: u16::MAX,
            all_player_teams_equal: u16::MAX,
            ..CareerScalars::default()
        };
        GameOptions::default().apply(&mut scalars);
        assert_eq!(
            (
                scalars.game_length,
                scalars.pitch_type,
                scalars.auto_replays,
                scalars.all_player_teams_equal,
                scalars.auto_save_highlights,
                scalars.menu_music,
            ),
            (0, SEASONAL, 1, 0, 1, 1)
        );
    }

    #[test]
    fn the_options_chosen_are_the_scalars_upstream_keeps() {
        let mut scalars = CareerScalars::default();
        let options = GameOptions {
            game_length: LENGTH,
            pitch: Pitch::Type(TYPE),
            auto_replays: false,
            all_teams_equal: true,
            auto_save_highlights: false,
            menu_music: false,
        };
        options.apply(&mut scalars);
        assert_eq!(
            (
                scalars.game_length,
                scalars.pitch_type,
                scalars.auto_replays,
                scalars.all_player_teams_equal,
                scalars.auto_save_highlights,
                scalars.menu_music,
            ),
            (LENGTH, TYPE.cast_unsigned(), 0, 1, 0, 0)
        );
    }
}
