//! The match from its two teams (upstream src/game_init.c `InitializeInGameTeamsAndStartGame`'s
//! simulation half, src/highlight.c `SetPitchTypeAndNumber`, src/game_init.c
//! `InitGameSaveTeams` and src/pitch.c `FixupAndColorPitchFile`'s simulation halves, as
//! src/game_loop.c `StartMatchSequence` runs them): the teams' kits and records for the match,
//! the injuries each may suffer, the pitch drawn, the teams kept as they kick off, the pitch's
//! fans, the fire released, the screen faded out. The match is then set up and its loop started
//! ([`super::game_loop::Match::kick_off`]).
//!
//! The view's and the session's: the menus before it (the line-ups, who plays whom:
//! `SetupPlayers`), the stadium's screen and its waits (what they fade the fade-out finishes),
//! the pitch's files and pictures, the music, the game's length played (`_gameLengthInGame`:
//! the options' for a friendly or a DIY competition's, the shortest otherwise).

use thiserror::Error;

use openswos_hil_resource::TeamGame;
use openswos_team_resource::TeamControls;

use super::camera::set_camera_coordinates;
use super::fade::{FadeError, fade_in_tick, fade_out_to_black};
use super::form::CELLS_BYTE;
use super::input::{Controls, Player, player_status};
use super::kits::{FileKits, in_game_kits};
use super::match_setup::KickOff;
use super::portable::{Pointer, TacticsByte, TeamSide, TileSlot};
use super::random::rand;
use super::rules::{MatchRules, PitchSurface};
use super::state::{
    LB_EXTRA_LEN, MatchState, PITCH_DAT_BUFFER_BOTTOM_FANS_LEN, PITCH_DAT_BUFFER_TOP_FANS_LEN,
};
use super::team_set_up::{
    LONG_BENCH_PLACES, TeamSetUp, TeamSetUpError, TeamSource, init_in_game_team, init_long_bench,
};
use crate::sim::{MatchTeam, SimError, StatusRules, available_players, strength_and_sum};

/// A team's line-up places (`playerNumbers[16]`).
const LINE_UP: usize = 16;

/// A team's name's bytes (`teamName[17]`).
const TEAM_NAME: usize = 17;

/// The injuries a team may suffer in a career's match, less its players out.
const CAREER_INJURIES: i16 = 4;

/// The injuries a team may suffer in another match, less its players out.
const OTHER_INJURIES: i16 = 2;

/// The injuries a team may suffer in a friendly, whatever its players out.
const FRIENDLY_INJURIES: u16 = 4;

/// Both injuries and cards keep a player out (`GetNumberOfAvailablePlayers`' mode -1: any below
/// 0 alike).
const ALL_STATUS: i16 = -1;

/// The surfaces a pitch can have.
const SURFACES: usize = 7;

/// The months a season's odds are kept for.
const MONTHS: usize = 12;

/// The surfaces' odds, percent, by month (upstream `pitchTypeSeasonalProbs`): frozen to hard.
const SEASON_ODDS: [[u8; SURFACES]; MONTHS] = [
    [30, 20, 30, 20, 0, 0, 0],
    [20, 30, 20, 20, 10, 0, 0],
    [10, 30, 10, 30, 20, 0, 0],
    [0, 10, 10, 30, 40, 10, 0],
    [0, 0, 0, 10, 40, 40, 10],
    [0, 0, 0, 0, 40, 40, 20],
    [0, 0, 0, 0, 30, 30, 40],
    [0, 0, 0, 0, 50, 30, 20],
    [0, 0, 0, 20, 40, 30, 10],
    [0, 20, 0, 40, 30, 10, 0],
    [10, 30, 10, 40, 10, 0, 0],
    [20, 30, 20, 30, 0, 0, 0],
];

/// The surfaces' odds, percent, out of season (upstream `pitchTypeProbs`: frozen to hard, and
/// an eighth of none). A draw's percent is below 100: the last surface takes the rest, the
/// eighth is never reached.
const STANDARD_ODDS: [u8; SURFACES + 1] = [5, 5, 10, 20, 30, 20, 10, 0];

/// The odds' scale: a draw's byte taken to a percent.
const PERCENT: u32 = 100;

/// See [`PERCENT`]: a draw's byte's range.
const BYTE_RANGE: u32 = 256;

/// The pitch's picture by a draw's low nibble (upstream `pitchNumProbs`).
const PICTURES: [u8; 16] = [0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 4, 4, 2, 2, 3, 3];

/// A draw's low nibble.
const NIBBLE: u16 = 0xF;

/// A training game's pitch's picture (`0x500`'s 5).
const TRAINING_PICTURE: u8 = 5;

/// What a team brings to the match.
#[derive(Debug, Clone)]
pub struct StartTeam {
    /// Its file's record and its players' (`TeamFileEx`, `_gameTeam1`, `_gameTeam2`): its
    /// players' match values reckoned for the match.
    pub file: MatchTeam,
    /// The career team when `file` is the copy of it a competition plays with (upstream
    /// `CareerTeam_Is`: a national team in its competitions): its line-up's players' match
    /// values reckoned on it, kept in its records (the caller's to put back); none.
    pub squad: Option<MatchTeam>,
    /// The file index of the player each line-up place takes ([`TeamSource::order`]).
    pub order: [u8; LINE_UP],
    /// The players marked when picked ([`TeamSource::picked`]).
    pub picked: [u16; 2],
    /// The name it plays under ([`TeamSource::name`]).
    pub name: [u8; TEAM_NAME],
    /// A training game's own team ([`TeamSource::training_own`]).
    pub training_own: bool,
    /// A long bench's places past the 16, each one's player ([`TeamSource::bench`]).
    pub bench: [Option<u8>; LONG_BENCH_PLACES],
    /// Its file's kits, a kit chosen before the match over both (`Uniform_Kits`' copy).
    pub kits: FileKits,
}

impl StartTeam {
    /// What its record for the match is built from.
    fn source(&self) -> TeamSource<'_> {
        TeamSource {
            team: &self.file,
            order: self.order,
            picked: self.picked,
            name: self.name,
            training_own: self.training_own,
            bench: self.bench,
        }
    }
}

/// What the match's teams are set up by.
#[derive(Debug, Clone)]
pub struct TeamsStart<'a> {
    /// The game's first team (the top's), its second.
    pub teams: [StartTeam; 2],
    /// Whether a kit was chosen before the match (`Uniform_Kits`' answer, or a live online
    /// match): worn as chosen.
    pub kits_chosen: bool,
    /// How the teams' records are built.
    pub set_up: TeamSetUp<'a>,
    /// The substitutes the teams' strengths count (`_lbGameBench`: a long bench's game's bench,
    /// 5 at most; else the bench's size).
    pub counted_bench: u16,
    /// The mode a player's availability is read in as his match value is reckoned
    /// (`_inEditTactics`: the menus' last, 0 outside the tactics editor).
    pub value_mode: i16,
    /// A friendly (`_isGameFriendly`).
    pub friendly: bool,
    /// A career's match (`_gameType` `GAME_TYPE_CAREER`).
    pub career: bool,
}

/// What the teams' set-up answers: each team's players' appearance, percent (`_team1AppPercent`,
/// `_team2AppPercent`), the game's first team's first.
pub type Appearances = [u16; 2];

/// How the match's pitch is chosen (`_gamePitchTypeOrSeason`, `_gamePitchType`, `_gameSeason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PitchChoice {
    /// A surface chosen.
    Surface(PitchSurface),
    /// Drawn by the standard odds (`_gamePitchType` below 0).
    Drawn,
    /// Drawn by a month's odds (`_gameSeason`: 0 January to 11).
    Season(u16),
}

/// The match's pitch (`_pitchNumberAndType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pitch {
    /// Its picture (the high byte: the pitch file, the view's; a training game's 5).
    pub picture: u8,
    /// Its surface (the low byte).
    pub surface: PitchSurface,
}

/// The pitch's fans' tiles (`_pitchDatBuffer`'s fan rows: the pitch file's slots).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitchFans {
    /// The top stand's.
    pub top: [TileSlot; PITCH_DAT_BUFFER_TOP_FANS_LEN],
    /// The bottom stand's.
    pub bottom: [TileSlot; PITCH_DAT_BUFFER_BOTTOM_FANS_LEN],
}

/// Why the match cannot be started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum StartError {
    /// A team's record cannot be built.
    #[error("a team's record: {0}")]
    Team(TeamSetUpError),
    /// A team's players' values or its players out cannot be reckoned.
    #[error("a team's players: {0}")]
    Status(SimError),
    /// A month past the season's odds (upstream reads past them).
    #[error("month {0} is past the season's odds")]
    PastMonths(u16),
    /// A draw past the odds (upstream reads past them).
    #[error("a draw past the pitch's odds")]
    PastOdds,
    /// A player holds fire (upstream waits for its release for ever).
    #[error("a player holds fire, waited for ever")]
    FireHeld,
    /// The screen cannot be faded out.
    #[error("the fade-out: {0}")]
    Fade(FadeError),
}

/// The match's teams set up from their files (upstream `InitializeInGameTeamsAndStartGame`'s
/// simulation half): each team's strength reckoned for a simulated result (its values kept in
/// its file, the last price's areas' sum and tactics in the state, the result itself unused); who plays the computer's (`_team1Computer`,
/// `_team2Computer`, into `rules`), the kits worn, each team's record for the match, the
/// injuries each may suffer (in a friendly 4; in a career's match 4, else 2, less its players
/// out). Answers the appearances.
///
/// # Errors
///
/// [`StartError`] when a team's values cannot be reckoned, the kits cannot be worn, a team's
/// record cannot be built or its players out counted.
pub fn set_up_teams(
    state: &mut MatchState,
    rules: &mut MatchRules,
    start: &mut TeamsStart<'_>,
) -> Result<Appearances, StartError> {
    let values = StatusRules {
        mode: start.value_mode,
        training: start.set_up.training,
        no_injuries_cards: start.set_up.no_injuries_cards,
    };
    for team in &mut start.teams {
        let (_, skills_sum) = strength_and_sum(
            &mut team.file,
            team.squad.as_mut(),
            start.counted_bench,
            start.set_up.tactics,
            &values,
        )
        .map_err(StartError::Status)?;
        // Faithful to the original: a price leaves its sum and the tactics it read in the state.
        if let Some(sum) = skills_sum {
            state.ai.total_skills_factor_sum = sum;
            state.bench.pl_positions = Pointer::To(TacticsByte {
                tactics: team.file.tactics(),
                byte: CELLS_BYTE,
            });
        }
    }
    let [top, bottom] = &start.teams;
    let computer = |team: &StartTeam| team.file.controls() == u8::from(TeamControls::Computer);
    (rules.team1_computer, rules.team2_computer) = (computer(top), computer(bottom));
    let [top_kits, bottom_kits] =
        in_game_kits(&top.kits, &bottom.kits, (start.kits_chosen, rules.kit_rule));
    let teams = &mut state.teams;
    for (team, kits) in [&mut teams.top_team_in_game, &mut teams.bottom_team_in_game]
        .into_iter()
        .zip([top_kits, bottom_kits])
    {
        team.primary_kit = kits.primary;
        team.secondary_kit = kits.secondary;
    }
    let mut appearances = [0; 2];
    for ((at, team), team_side) in start
        .teams
        .iter()
        .enumerate()
        .zip([TeamSide::Top, TeamSide::Bottom])
    {
        let source = team.source();
        let game = side(state, at);
        appearances[at] =
            init_in_game_team(game, &source, &start.set_up).map_err(StartError::Team)?;
        init_long_bench(
            state,
            team_side,
            (&source, &start.set_up),
            rules.bench_places,
        )
        .map_err(StartError::Team)?;
    }
    let status = StatusRules {
        mode: ALL_STATUS,
        training: start.set_up.training,
        no_injuries_cards: start.set_up.no_injuries_cards,
    };
    let mut allowed = [0; 2];
    for (at, team) in start.teams.iter().enumerate() {
        let out = available_players(&team.file, 0, &status)
            .map_err(StartError::Status)?
            .out;
        let quota = if start.career {
            CAREER_INJURIES
        } else {
            OTHER_INJURIES
        };
        allowed[at] = quota.wrapping_sub(out.cast_signed()).max(0).cast_unsigned();
    }
    if start.friendly {
        allowed = [FRIENDLY_INJURIES; 2];
    }
    [
        state.bench.team1_num_allowed_injuries,
        state.bench.team2_num_allowed_injuries,
    ] = allowed;
    Ok(appearances)
}

/// The game's first team's record (`at` 0), its second's.
fn side(state: &mut MatchState, at: usize) -> &mut TeamGame {
    if at == 0 {
        &mut state.teams.top_team_in_game
    } else {
        &mut state.teams.bottom_team_in_game
    }
}

/// The stadium's screen shown before the match (`InitializeInGameTeamsAndStartGame`'s waits:
/// 150 in the game, none when a mod or the no-load-pause option skips it): `blanks` vertical
/// blanks.
pub fn stadium(state: &mut MatchState, blanks: u16, audio_flag: u8) {
    for _ in 0..blanks {
        vertical_blank(state, audio_flag);
    }
}

/// A vertical blank waited for outside the match (upstream `WaitForVSync`): the camera set where
/// it is, the fade-in's tick, the audio's flag.
fn vertical_blank(state: &mut MatchState, audio_flag: u8) {
    let (x, y) = (state.camera.camera_x.whole(), state.camera.camera_y.whole());
    set_camera_coordinates(state, x, y);
    fade_in_tick(state);
    state.unregistered.audio_flag = audio_flag;
}

/// The match's sequence started (upstream `StartMatchSequence`'s simulation half, before the
/// match's set-up): the match on (`_playGame`), its pitch chosen (its surface into `rules`), the
/// pitch's fans' tiles `fans` gives for its picture, the teams kept as they kick off. Answers the
/// pitch and the kick-off's teams.
///
/// # Errors
///
/// [`StartError`] when the pitch cannot be chosen or the teams kept.
pub fn start_sequence(
    state: &mut MatchState,
    rules: &mut MatchRules,
    pitch: (PitchChoice, bool),
    (fans, held, audio_flag): (impl FnOnce(Pitch) -> PitchFans, [Controls; 2], u8),
) -> Result<(Pitch, KickOff), StartError> {
    state.clock.play_game = 1;
    let chosen = choose_pitch(state, rules, pitch)?;
    rules.pitch = chosen.surface;
    let kick_off = init_game_save_teams(state, rules, (&fans(chosen), held, audio_flag))?;
    Ok((chosen, kick_off))
}

/// The match's pitch chosen (upstream `SetPitchTypeAndNumber`): the .HIL's scenes none; its
/// surface chosen or drawn by the odds; its picture drawn when the pitch is (`_plgD0Param`),
/// else by the top team's name and kit, a training game's its own.
///
/// # Errors
///
/// [`StartError::PastMonths`] for a month past the season's odds, [`StartError::PastOdds`] for a
/// draw past them.
pub fn choose_pitch(
    state: &mut MatchState,
    rules: &MatchRules,
    (choice, random_picture): (PitchChoice, bool),
) -> Result<Pitch, StartError> {
    state.highlights.num_scenes_in_hil_file = 0;
    let surface = match choice {
        PitchChoice::Surface(surface) => surface,
        PitchChoice::Drawn => drawn_surface(state, rules, &STANDARD_ODDS)?,
        PitchChoice::Season(month) => {
            let odds = SEASON_ODDS
                .get(usize::from(month))
                .ok_or(StartError::PastMonths(month))?;
            drawn_surface(state, rules, odds)?
        }
    };
    let picture = if random_picture {
        rand(state, rules) & NIBBLE
    } else {
        let team = &state.teams.top_team_in_game;
        let [first, ..] = *team.name.as_bytes();
        // Faithful to the original: the name's first word read as the PC's is, its first byte
        // low.
        let word = u16::from(first)
            ^ team.primary_kit.shirt_colour.cast_unsigned()
            ^ team.primary_kit.shorts_colour.cast_unsigned();
        word & NIBBLE
    };
    let picture = if rules.training {
        TRAINING_PICTURE
    } else {
        PICTURES[usize::from(picture)]
    };
    Ok(Pitch { picture, surface })
}

/// A surface drawn by `odds`: a draw taken to a percent, each surface's odds passed over.
fn drawn_surface(
    state: &mut MatchState,
    rules: &MatchRules,
    odds: &[u8],
) -> Result<PitchSurface, StartError> {
    let [_, _, _, mut left] = (u32::from(rand(state, rules)) * PERCENT / BYTE_RANGE).to_be_bytes();
    for (index, &chance) in odds.iter().enumerate() {
        if left < chance {
            return SURFACES_BY_INDEX
                .get(index)
                .copied()
                .ok_or(StartError::PastOdds);
        }
        left -= chance;
    }
    Err(StartError::PastOdds)
}

/// The surfaces by their index (upstream's pitch types 0 to 6).
const SURFACES_BY_INDEX: [PitchSurface; SURFACES] = [
    PitchSurface::Frozen,
    PitchSurface::Muddy,
    PitchSurface::Wet,
    PitchSurface::Soft,
    PitchSurface::Normal,
    PitchSurface::Dry,
    PitchSurface::Hard,
];

/// The teams kept as they kick off (upstream `InitGameSaveTeams`' simulation half): the in-game
/// teams copied (a long bench's places too); the pitch's fans' tiles (`LoadPitchMap`'s); the
/// camera at the pitch's corner and the fans' sides by the top team's name
/// (`FixupAndColorPitchFile`'s, into `rules`); the fire released (a vertical blank, each stick
/// read as `held`); the screen faded out. `audio_flag` is the vertical blank's.
///
/// # Errors
///
/// [`StartError::FireHeld`] when a player holds fire, [`StartError::Fade`] when the screen
/// cannot be faded out.
pub fn init_game_save_teams(
    state: &mut MatchState,
    rules: &mut MatchRules,
    (fans, held, audio_flag): (&PitchFans, [Controls; 2], u8),
) -> Result<KickOff, StartError> {
    let kick_off = KickOff {
        top: state.teams.top_team_in_game.clone(),
        bottom: state.teams.bottom_team_in_game.clone(),
        long_bench: state
            .long_bench
            .as_ref()
            .map_or([0; LB_EXTRA_LEN], |long| long.lb_extra),
    };
    state.animation.pitch_dat_buffer_top_fans = fans.top;
    state.animation.pitch_dat_buffer_bottom_fans = fans.bottom;
    state.camera.camera_x = state.camera.camera_x.with_whole(0);
    state.camera.camera_y = state.camera.camera_y.with_whole(0);
    let [first, ..] = *state.teams.top_team_in_game.name.as_bytes();
    rules.fans_sides_swapped = first & 1 != 0;
    // The wait for the fire's release: a vertical blank, each stick read.
    vertical_blank(state, audio_flag);
    player_status(state, Player::One, held[0]);
    if state.controls.pl1_fire != 0 {
        return Err(StartError::FireHeld);
    }
    player_status(state, Player::Two, held[1]);
    if state.controls.pl2_fire != 0 {
        return Err(StartError::FireHeld);
    }
    fade_out_to_black(state).map_err(StartError::Fade)?;
    Ok(kick_off)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_engine::rules::BenchPlaces;
    use crate::match_engine::state::Shape;
    use crate::match_engine::team_set_up::NONE_PICKED;
    use crate::sim::RECORD_LEN;
    use openswos_common::ByteReader;
    use openswos_tac_resource::{TACTICS_RECORD_LEN, TeamTactics};

    /// A team's file: its line-up in file order, its players goalkeepers of price 10 named
    /// `P<n>`, its kits plain; the computer's when `computer`.
    fn file(computer: bool) -> [u8; RECORD_LEN] {
        let mut image = [0; RECORD_LEN];
        image[4] = u8::from(if computer {
            TeamControls::Computer
        } else {
            TeamControls::PlayerCoach
        });
        for number in 0..16u8 {
            image[60 + usize::from(number)] = number;
            let record = 76 + usize::from(number) * 38;
            image[record + 3] = b'P';
            image[record + 32] = 10;
        }
        image
    }

    /// The teams of two files, one the computer's.
    fn teams(tactics: &[TeamTactics]) -> TeamsStart<'_> {
        let team = |computer: bool| {
            let record = file(computer);
            StartTeam {
                file: MatchTeam::selected(&record),
                squad: None,
                order: std::array::from_fn(|at| u8::try_from(at).expect("16")),
                picked: [NONE_PICKED; 2],
                name: *b"TEAM\0\0\0\0\0\0\0\0\0\0\0\0\0",
                training_own: false,
                bench: [None; LONG_BENCH_PLACES],
                kits: FileKits::of_record(&record),
            }
        };
        TeamsStart {
            teams: [team(false), team(true)],
            kits_chosen: false,
            set_up: TeamSetUp {
                cards_track: 0,
                bench_size: 3,
                training: false,
                no_injuries_cards: false,
                equal_teams: None,
                tactics,
            },
            counted_bench: 3,
            value_mode: 0,
            friendly: false,
            career: false,
        }
    }

    fn blank_tactics() -> [TeamTactics; 1] {
        let blank = [0; TACTICS_RECORD_LEN];
        [TeamTactics::read(&mut ByteReader::new(&blank)).expect("a tactics record")]
    }

    #[test]
    fn a_long_bench_s_places_are_seated_past_the_16() {
        let tactics = blank_tactics();
        let mut start = teams(&tactics);
        start.teams[0].bench[1] = Some(2);
        let mut rules = MatchRules {
            bench_places: BenchPlaces(18),
            ..MatchRules::default()
        };
        let mut state = MatchState::at_start(Shape {
            long_bench: true,
            ..Shape::default()
        });
        start.set_up.bench_size = 7;
        set_up_teams(&mut state, &mut rules, &mut start).expect("set up");
        let seat = |state: &MatchState, side, place| {
            crate::match_engine::bench::place_player(state, side, place).expect("a place")
        };
        let empty = seat(&state, TeamSide::Top, 16);
        assert_eq!((empty.player_index, empty.skip), (16, 1), "an empty seat");
        let seated = seat(&state, TeamSide::Top, 17);
        assert_eq!(
            (seated.player_index, seated.skip),
            (2, 0),
            "player 2 seated"
        );
        assert_eq!(seated.full_name.as_bytes()[0], b'P');
        assert_eq!(seat(&state, TeamSide::Bottom, 17).skip, 1, "none seated");
        // A match without a long bench has no places past the 16.
        let mut state = MatchState::at_start(Shape::default());
        assert_eq!(
            set_up_teams(&mut state, &mut rules, &mut start),
            Err(StartError::Team(TeamSetUpError::NoLongBench(16)))
        );
    }

    #[test]
    fn the_teams_are_set_up_their_injuries_allowed_by_the_match() {
        let tactics = blank_tactics();
        let mut start = teams(&tactics);
        let (mut state, mut rules) = (MatchState::default(), MatchRules::default());
        let appearances = set_up_teams(&mut state, &mut rules, &mut start).expect("set up");
        assert_eq!(appearances, [100, 100]);
        assert_eq!((rules.team1_computer, rules.team2_computer), (false, true));
        assert_eq!(state.teams.top_team_in_game.name.text_bytes(), b"TEAM");
        assert_eq!(state.bench.team1_num_allowed_injuries, 2, "nobody out");
        assert_eq!(start.teams[0].file.values_dirty(), 0, "the values reckoned");
        // A player out: one fewer, none below none.
        start.teams[0].file.set_cards_injuries(0, 0x08);
        set_up_teams(&mut state, &mut rules, &mut start).expect("set up");
        assert_eq!(state.bench.team1_num_allowed_injuries, 1);
        start.career = true;
        set_up_teams(&mut state, &mut rules, &mut start).expect("set up");
        assert_eq!(
            state.bench.team1_num_allowed_injuries, 3,
            "a career's 4, less one"
        );
        start.friendly = true;
        set_up_teams(&mut state, &mut rules, &mut start).expect("set up");
        assert_eq!(
            state.bench.team1_num_allowed_injuries, 4,
            "a friendly's, whoever is out"
        );
    }

    #[test]
    fn the_stadium_s_blanks_tick_the_fade_in() {
        let mut state = MatchState::default();
        state.flow.fade_init_flag = 0;
        state.camera.camera_x = state.camera.camera_x.with_whole(1000);
        stadium(&mut state, 3, 1);
        assert_eq!(state.camera.camera_x.whole(), 336, "kept within the pan");
        assert_eq!(state.unregistered.audio_flag, 1);
        assert_ne!(state.flow.fade_init_flag, 0, "the fade-in under way");
        let mut still = MatchState::default();
        stadium(&mut still, 0, 1);
        assert_eq!(still, MatchState::default(), "no blank, nothing");
    }

    #[test]
    fn the_pitch_is_chosen_or_drawn() {
        let mut state = MatchState::default();
        state.highlights.num_scenes_in_hil_file = 3;
        let rules = MatchRules::default();
        let pitch = choose_pitch(
            &mut state,
            &rules,
            (PitchChoice::Surface(PitchSurface::Wet), false),
        )
        .expect("chosen");
        assert_eq!(pitch.surface, PitchSurface::Wet);
        assert_eq!(state.highlights.num_scenes_in_hil_file, 0);
        // The name's first byte and the kit's colours, none: the first picture.
        assert_eq!(pitch.picture, 0);
        state.teams.top_team_in_game.primary_kit.shirt_colour = 10;
        let pitch = choose_pitch(
            &mut state,
            &rules,
            (PitchChoice::Surface(PitchSurface::Wet), false),
        )
        .expect("chosen");
        assert_eq!(pitch.picture, PICTURES[10]);
        assert_eq!(
            choose_pitch(&mut state, &rules, (PitchChoice::Season(12), false)),
            Err(StartError::PastMonths(12))
        );
        let training = MatchRules {
            training: true,
            ..MatchRules::default()
        };
        let pitch = choose_pitch(&mut state, &training, (PitchChoice::Drawn, true)).expect("drawn");
        assert_eq!(pitch.picture, TRAINING_PICTURE);
    }

    #[test]
    fn a_surface_is_drawn_by_the_odds() {
        // A fixed draw of 0: the first surface with odds; of 255, the last.
        for (draw, month, surface) in [
            (0, 4, PitchSurface::Soft),
            (255, 0, PitchSurface::Soft),
            (128, 6, PitchSurface::Dry),
            // 128 of 256 is 50 percent exactly: May's dry from 50 on.
            (128, 4, PitchSurface::Dry),
        ] {
            let mut state = MatchState::default();
            let rules = MatchRules {
                fixed_random: Some(draw),
                ..MatchRules::default()
            };
            let drawn = drawn_surface(&mut state, &rules, &SEASON_ODDS[month]);
            assert_eq!(drawn, Ok(surface), "draw {draw}, month {month}");
        }
        let mut state = MatchState::default();
        let rules = MatchRules {
            fixed_random: Some(0),
            ..MatchRules::default()
        };
        assert_eq!(
            drawn_surface(&mut state, &rules, &[0, 0]),
            Err(StartError::PastOdds)
        );
    }

    #[test]
    fn the_teams_are_kept_the_fans_set_the_fire_released() {
        let mut state = MatchState::default();
        state.teams.top_team_in_game.name =
            openswos_common::FixedName::from_bytes(*b"A\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
        state.camera.camera_x = state.camera.camera_x.with_whole(100);
        let mut rules = MatchRules::default();
        let fans = PitchFans {
            top: [TileSlot(Some(7)); PITCH_DAT_BUFFER_TOP_FANS_LEN],
            bottom: [TileSlot(Some(8)); PITCH_DAT_BUFFER_BOTTOM_FANS_LEN],
        };
        let held = [Controls(0), Controls(Controls::FIRE)];
        assert_eq!(
            init_game_save_teams(&mut state.clone(), &mut rules, (&fans, held, 0)),
            Err(StartError::FireHeld)
        );
        let kick_off = init_game_save_teams(&mut state, &mut rules, (&fans, [Controls(0); 2], 0))
            .expect("kept");
        assert_eq!(kick_off.top, state.teams.top_team_in_game);
        assert_eq!(
            state.animation.pitch_dat_buffer_top_fans[0],
            TileSlot(Some(7))
        );
        assert_eq!(
            state.animation.pitch_dat_buffer_bottom_fans[0],
            TileSlot(Some(8))
        );
        assert_eq!(state.camera.camera_x.whole(), 0, "the pitch's corner");
        assert!(rules.fans_sides_swapped, "'A' is odd");
    }

    #[test]
    fn the_sequence_plays_the_match_on_its_pitch() {
        let mut state = MatchState::default();
        let mut rules = MatchRules::default();
        let fans = PitchFans {
            top: [TileSlot(None); PITCH_DAT_BUFFER_TOP_FANS_LEN],
            bottom: [TileSlot(None); PITCH_DAT_BUFFER_BOTTOM_FANS_LEN],
        };
        let (pitch, _) = start_sequence(
            &mut state,
            &mut rules,
            (PitchChoice::Surface(PitchSurface::Dry), false),
            (|_| fans, [Controls(0); 2], 0),
        )
        .expect("started");
        assert_eq!(state.clock.play_game, 1);
        assert_eq!(
            (pitch.surface, rules.pitch),
            (PitchSurface::Dry, PitchSurface::Dry)
        );
    }
}
