//! A friendly between two team files kicked off for the match engine with the computer on both
//! sides (src/game_init.c `InitAndPlayGame`'s game once its line-ups' menu is left:
//! `InitializeInGameTeamsAndStartGame`, `StartMatchSequence`, `GameLoop`'s start), as a headless
//! run plays one: each team's own line-up, name and tactics (as `SetupPlayers` leaves the
//! computer's sides), no kit chosen before the match, the
//! stadium's wait, the pitch's fans' tiles the state's (the pitch's picture is the view's), the
//! goalkeepers' faces as the sprites' colouring finds them at the start (src/color_sprites.c
//! `DetermineGoalieFaces`), no team's standing counting.

use openswos_game_style::GameStyle;
use openswos_tac_resource::TeamTactics;
use openswos_team_resource::TeamControls;
use thiserror::Error;

use super::FixtureGame;
use crate::match_engine::form::{FormRoll, GameTeam};
use crate::match_engine::game_loop::{FrameError, Match, MatchSetUp};
use crate::match_engine::input::Controls;
use crate::match_engine::keys::KeyQueue;
use crate::match_engine::kits::FileKits;
use crate::match_engine::player_positioning::{TACTICS_SLOTS, TacticsTable};
use crate::match_engine::player_sprites::{Faces, FacesError, goalie_faces};
use crate::match_engine::rules::MatchRules;
use crate::match_engine::start::{
    Pitch, PitchFans, StartError, StartTeam, TeamsStart, set_up_teams, stadium, start_sequence,
};
use crate::match_engine::state::{Generators, MatchState, Shape};
use crate::match_engine::team_set_up::{NONE_PICKED, TeamSetUp};
use crate::sim::{Day, MatchTeam, RECORD_LEN};

/// The offset of a team record's controls (`teamControls`).
const CONTROLS_AT: usize = 4;

/// The offset of a team record's tactics (`tactics`).
const TACTICS_AT: usize = 24;

/// The offset of a team record's name (`teamName[17]`).
const NAME_AT: usize = 5;

/// A team record's name's bytes, its end included.
const NAME_LEN: usize = 17;

/// The offset of a team record's line-up (`playerNumbers[16]`).
const LINE_UP_AT: usize = 60;

/// The line-up's places.
const PLACES: usize = 16;

/// The vertical blanks the stadium's screen waits before the match (src/game_init.c
/// `InitializeInGameTeamsAndStartGame`'s 150, none when a mod or the no-load-pause option skips
/// it).
const STADIUM_BLANKS: u16 = 150;

/// The audio's flag while the game starts: no sample under way.
const NO_AUDIO: u8 = 0;

/// The mode a player's availability is read in outside the tactics editor (`_inEditTactics` 0).
const OUTSIDE_EDITOR: i16 = 0;

/// A friendly's standing's move of a team's strength: none (`_isGameFriendly`).
const NO_PRICE_RANK: i16 = 0;

/// The face 3's frame offsets as the view's copy of its frames starts them.
const FACE3: [i16; 2] = [0, 0];

/// A friendly to kick off.
#[derive(Debug, Clone, Copy)]
pub struct Friendly<'a> {
    /// The teams' records (their players' with them), the game's first's first: each plays
    /// under its own name with its own line-up, the computer at its controls.
    pub teams: [&'a [u8; RECORD_LEN]; 2],
    /// The game ([`super::friendly_game`]'s).
    pub game: FixtureGame,
    /// The game's length (`_gameLength`: 0 the shortest).
    pub game_length: u16,
    /// The goals' replays (`_autoReplays`) and highlights (`_autoSaveHighlights`) kept.
    pub replays_highlights: (bool, bool),
    /// Each player drawn in his own skin (`_useIndividualPlayerSkinColor`, the game's 1 as it
    /// starts: `InitSkinAndDefaultPointers`).
    pub individual_faces: bool,
    /// The session's tactics (`_teamTacticsTable`).
    pub tactics: &'a [TeamTactics],
    /// The game style.
    pub style: &'static dyn GameStyle,
    /// The generators the match starts from.
    pub generators: Generators,
    /// The day each player's form is seeded by, and the session's seed (`_randomSeed`).
    pub day: (Day, u16),
}

/// Why a friendly cannot be kicked off as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FriendlyError {
    /// The teams' set-up or the match's start.
    #[error(transparent)]
    Start(#[from] StartError),
    /// The goalkeepers' faces.
    #[error(transparent)]
    Faces(#[from] FacesError),
    /// The match's set-up.
    #[error(transparent)]
    KickOff(#[from] FrameError),
    /// The session's tactics are not a table's slots.
    #[error("{0} tactics are not the session's table")]
    Tactics(usize),
}

/// The friendly `friendly` kicked off: the match at its first frame, the pitch it is played on.
///
/// # Errors
///
/// [`FriendlyError`]: the teams cannot be set up or the match started (a record the engine
/// refuses), the goalkeepers' faces past their entries, the session's tactics not a table.
pub fn kick_off_friendly(friendly: &Friendly<'_>) -> Result<(Match, Pitch), FriendlyError> {
    let table: [TeamTactics; TACTICS_SLOTS] = friendly
        .tactics
        .to_vec()
        .try_into()
        .map_err(|tactics: Vec<TeamTactics>| FriendlyError::Tactics(tactics.len()))?;
    let mut state = MatchState::at_start(Shape::default());
    state.generators = friendly.generators;
    // The game played, as the menus set it before the set-up.
    state.clock.play_game = 1;
    // Each side's tactics its file's (`SetupPlayers`: `(int16_t)(int8_t)team->tactics`).
    let [top_tactics, bottom_tactics] = friendly
        .teams
        .map(|record| i16::from(record[TACTICS_AT].cast_signed()).cast_unsigned());
    state.teams.pl1_tactics = top_tactics;
    state.teams.pl2_tactics = bottom_tactics;
    let mut rules = MatchRules::default();
    friendly.game.set_up_match(&mut state, &mut rules);
    rules.game_length = friendly.game_length;
    (rules.auto_replays, rules.auto_save_highlights) = friendly.replays_highlights;
    let (_, bench) = friendly.game.substitutes;
    let mut start = TeamsStart {
        teams: friendly.teams.map(start_team),
        kits_chosen: false,
        set_up: TeamSetUp {
            cards_track: rules.cards_track,
            bench_size: bench,
            training: false,
            no_injuries_cards: false,
            equal_teams: None,
            tactics: friendly.tactics,
        },
        value_mode: OUTSIDE_EDITOR,
        friendly: true,
        career: false,
    };
    let appearances = set_up_teams(&mut state, &mut rules, &mut start)?;
    stadium(&mut state, STADIUM_BLANKS, NO_AUDIO);
    let fans = PitchFans {
        top: state.animation.pitch_dat_buffer_top_fans,
        bottom: state.animation.pitch_dat_buffer_bottom_fans,
    };
    let (pitch, kick_off) = start_sequence(
        &mut state,
        &mut rules,
        (friendly.game.pitch, friendly.game.random_picture),
        (|_| fans, [Controls(0); 2], NO_AUDIO),
    )?;
    let goalkeepers = goalie_faces(
        &state.teams.top_team_in_game,
        &state.teams.bottom_team_in_game,
    )?;
    let faces = Faces {
        individual: friendly.individual_faces,
        goalkeepers,
        face3: FACE3,
    };
    let [top, bottom] = start.teams;
    let [top_appearance, bottom_appearance] = appearances;
    let game_team = |team: StartTeam, appearance: u16| GameTeam {
        record: team.file,
        price_rank: NO_PRICE_RANK,
        appearance,
    };
    let (day, random_seed) = friendly.day;
    let form = FormRoll {
        teams: [
            game_team(top, top_appearance),
            game_team(bottom, bottom_appearance),
        ],
        game_draw: 0,
        friendly: true,
        random_pitch: friendly.game.random_picture,
        day,
        random_seed,
    };
    let set_up = MatchSetUp {
        rules,
        form,
        faces,
        tactics: TacticsTable(table),
    };
    let game = Match::kick_off(
        state,
        friendly.style,
        set_up,
        (&kick_off, KeyQueue::default()),
    )?;
    Ok((game, pitch))
}

/// What the team of `record` brings to a friendly: its record, the computer at its controls,
/// its own line-up and name, nobody picked, its file's kits.
fn start_team(record: &[u8; RECORD_LEN]) -> StartTeam {
    let mut record = *record;
    record[CONTROLS_AT] = TeamControls::Computer.into();
    let mut order = [0; PLACES];
    order.copy_from_slice(&record[LINE_UP_AT..LINE_UP_AT + PLACES]);
    let mut name = [0; NAME_LEN];
    name.copy_from_slice(&record[NAME_AT..NAME_AT + NAME_LEN]);
    StartTeam {
        file: MatchTeam::selected(&record),
        order,
        picked: [NONE_PICKED; 2],
        name,
        training_own: false,
        kits: FileKits::of_record(&record),
    }
}

#[cfg(test)]
mod tests {
    use openswos_common::{ByteWriter, Importer};
    use openswos_game_style::{Amiga50Hz, Release};
    use openswos_team_resource::TeamFileFormat;
    use openswos_test_utils::assets_path;

    use super::*;
    use crate::data::PresetTactics;
    use crate::fixture::tactics;
    use crate::match_engine::input::PlayerInput;
    use crate::match_engine::rules::PitchSurface;
    use crate::match_engine::start::PitchChoice;
    use crate::played::{friendly_game, play_within, played_result};

    /// Two of England's clubs in the PC game's `TEAM.008`.
    const CLUBS: [usize; 2] = [0, 1];

    /// The pitch chosen: not by season, its type normal's (4).
    const NORMAL: (u16, u16, i16) = (0, 0, 4);

    /// The substitutes a side may make and its bench.
    const SUBSTITUTES: (u16, u16) = (2, 5);

    /// The most frames a match takes: past a three-minute match's, its extra time and shoot-out.
    const FRAMES: usize = 60_000;

    /// The session's seed and the generators' counter and key's index.
    const SEED: u16 = 0x1996;

    /// The session's tactics as the game starts them, the Amiga's formations.
    fn session_table() -> Vec<TeamTactics> {
        PresetTactics::new(tactics())
            .expect("every preset")
            .session_table(Release::Amiga)
    }

    /// The records of England's clubs `CLUBS`.
    fn clubs() -> [[u8; RECORD_LEN]; 2] {
        let bytes = std::fs::read(assets_path().join("TEAM/TEAM.008")).expect("the fixture");
        let file = TeamFileFormat::import(&bytes).expect("a team file");
        CLUBS.map(|at| {
            let mut writer = ByteWriter::with_capacity(RECORD_LEN);
            file.teams.get(at).expect("a club").write(&mut writer);
            writer.into_bytes().try_into().expect("a team record")
        })
    }

    /// A friendly of `teams` on the built-in tactics `tactics`.
    fn friendly<'a>(teams: &'a [[u8; RECORD_LEN]; 2], tactics: &'a [TeamTactics]) -> Friendly<'a> {
        let [first, second] = teams;
        Friendly {
            teams: [first, second],
            game: friendly_game(NORMAL, SUBSTITUTES).expect("a pitch"),
            game_length: 0,
            replays_highlights: (true, true),
            individual_faces: true,
            tactics,
            style: &Amiga50Hz,
            generators: Generators::default(),
            day: (
                Day {
                    season: 0,
                    seed: 0,
                    phase: 0,
                },
                SEED,
            ),
        }
    }

    #[test]
    fn a_friendly_kicks_off_with_the_computer_on_both_sides() {
        let teams = clubs();
        let tactics = session_table();
        let (game, pitch) = kick_off_friendly(&friendly(&teams, &tactics)).expect("kicked off");
        assert_eq!(pitch.surface, PitchSurface::Normal);
        let rules = &game.set_up.rules;
        assert!(rules.team1_computer && rules.team2_computer);
        assert_eq!(
            (rules.max_subs, rules.bench_size),
            SUBSTITUTES,
            "the friendly's benches"
        );
        assert!(rules.auto_save_highlights);
        assert!(game.set_up.form.friendly);
        assert!(game.set_up.faces.individual);
        assert_eq!(
            friendly(&teams, &tactics).game.pitch,
            PitchChoice::Surface(PitchSurface::Normal)
        );
    }

    #[test]
    fn a_friendly_is_played_to_its_end_alike_each_time() {
        let teams = clubs();
        let tactics = session_table();
        let within = |most: usize| {
            let (mut game, _) = kick_off_friendly(&friendly(&teams, &tactics)).expect("kicked off");
            let frames =
                play_within(&mut game, |_| [PlayerInput::default(); 2], most).expect("played");
            (frames, played_result(&game.state))
        };
        let (frames, result) = within(FRAMES);
        let frames = frames.expect("ended");
        assert!(result.is_some(), "not cancelled");
        assert_eq!(within(FRAMES), (Some(frames), result));
        assert_eq!(within(frames).0, Some(frames), "its last frame within");
        assert_eq!(within(frames - 1).0, None, "its last frame past");
    }

    #[test]
    fn tactics_that_are_not_a_table_are_refused() {
        let teams = clubs();
        let tactics = session_table();
        let short = tactics.get(..1).expect("a slot");
        assert!(matches!(
            kick_off_friendly(&friendly(&teams, short)),
            Err(FriendlyError::Tactics(1))
        ));
    }
}
