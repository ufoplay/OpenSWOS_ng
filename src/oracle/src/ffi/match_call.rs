//! The engine's functions run on a loaded match state (`crate::match_call`).

use super::bindings::adverts_c as adverts;
use super::bindings::ai_c as ai;
use super::bindings::animated_patterns_c as patterns;
use super::bindings::ball_physics_c as ball;
use super::bindings::ball_possession_c as possession;
use super::bindings::bench_subs_c as bench;
use super::bindings::camera_c as camera;
use super::bindings::career_status_c as status;
use super::bindings::diy_competition_c as diy;
use super::bindings::fade_c as fade;
use super::bindings::game_hud_c as hud;
use super::bindings::game_init_c as game_init;
use super::bindings::game_loop_c as game_loop;
use super::bindings::game_state_c as game_state;
use super::bindings::game_timers_c as timers;
use super::bindings::game_utils_c as game_utils;
use super::bindings::goal_scored_c as goal;
use super::bindings::goalkeeper_c as keeper;
use super::bindings::headers_c as headers;
use super::bindings::highlight_c as highlight;
use super::bindings::input_c as input;
use super::bindings::kit_variants_c as kit_variants;
use super::bindings::match_setup_c as setup;
use super::bindings::match_sim_c as match_sim;
use super::bindings::match_step_c as match_step;
use super::bindings::menu_system_c as menu_system;
use super::bindings::menus_c as menus;
use super::bindings::move_camera_c as move_camera;
use super::bindings::player_anim_c as player_anim;
use super::bindings::player_positioning_c as positioning;
use super::bindings::player_sprites_c as player_sprites;
use super::bindings::referee_c as referee;
use super::bindings::sfx_crowd_c as sfx;
use super::bindings::sim_state_c as sim;
use super::bindings::sprites_c as sprites;
use super::bindings::statistics_c as statistics;
use super::bindings::stoppage_c as stoppage;
use super::bindings::swos_amiga_data_imports_c as data;
use super::bindings::swos_data_bulk_imports_c as bulk;
use super::bindings::swos_globals_c as globals;
use super::bindings::tackle_foul_c as tackle;
use super::bindings::team_colors_c as colors;
use super::bindings::team_control_c as control;
use super::bindings::teams_c as teams_db;
use super::bindings::test_rules_c as test_rules;
use super::bindings::update_players_c as players;
use super::{engine, sim_state, stubs, style, world_rules};
use std::panic::panic_any;

use crate::match_call::{
    AfterMatch, BenchSetup, EndBuild, FILE_KITS, FacesSetup, FormSetup, FramesKept, GAME_TEXT_LEN,
    GOALIE_FACES, HIL_SCENES_LEN, KeyQueueSetup, KickOffSetup, MatchExtra, MatchFn, MatchSetup,
    PICTURES, PLAYER_FILE, PictureGeometry, STEP_PAUSED, StartBuild, TACTICS_RECORD, TACTICS_SLOTS,
    TEAM_GAME, TEAM_RECORD, TeamBuild, started,
};

/// Both tiers of the match state (`SIM_TIER_ALL`).
const ALL_TIERS: u32 = 3;

/// The channel the match's sound effects play on.
const SFX_CHANNEL: u16 = 3;

/// A team's game record's players.
const TEAM_PLACES: i64 = 16;

/// Upstream's none for a sprite (`(Sprite *)0xFFFFFFFF`).
const NO_SPRITE: usize = 0xFFFF_FFFF;

/// The slots of `_teamSpritesTable` before its sentinel.
const TABLE_SLOTS: u16 = 104;

/// `_team1Computer`'s and `_team2Computer`'s value for a team the computer plays.
const COMPUTER_TEAM: u16 = 0x00FF;

/// The places of a team's code in [`record_place`]'s answer.
const TEAM_CODE_PLACES: i64 = 256;

/// The pictures `_spriteGraphicsPtr` points at through [`PICTURE_TABLE`]: each with the call's
/// geometry.
static mut PICTURE_GRAPHICS: [players::SpriteGraphics; PICTURES] =
    // SAFETY: a picture of no graphics, all zeros, is a valid value.
    unsafe { std::mem::zeroed() };

/// The table of [`PICTURE_GRAPHICS`] (`_spriteGraphics`' layout: a pointer each).
static mut PICTURE_TABLE: [*mut players::SpriteGraphics; PICTURES] =
    [std::ptr::null_mut(); PICTURES];

/// The tactics records `_teamTacticsTable` points at while a call sets its own.
static mut TACTICS: [[u8; TACTICS_RECORD]; TACTICS_SLOTS] = [[0; TACTICS_RECORD]; TACTICS_SLOTS];

/// The addresses `_teamTacticsTable` holds as compiled, kept the first time a call sets its
/// own.
static COMPILED_TACTICS: std::sync::OnceLock<[usize; TACTICS_SLOTS]> = std::sync::OnceLock::new();

/// `_spriteGraphicsPtr` pointed at the game's pictures, each of width `widths`'.
///
/// # Safety
///
/// Plain writes of globals the lock's holder owns.
unsafe fn set_pictures(pictures: &[PictureGeometry; PICTURES]) {
    // SAFETY: the caller's; each index is within the arrays.
    unsafe {
        let graphics = (&raw mut PICTURE_GRAPHICS).cast::<players::SpriteGraphics>();
        let table = (&raw mut PICTURE_TABLE).cast::<*mut players::SpriteGraphics>();
        for (ordinal, (at, &[width, height, center_x, center_y])) in
            (0..).zip(pictures.iter().enumerate())
        {
            let picture = graphics.add(at);
            (*picture).pixWidth = width;
            (*picture).nlines = height;
            (*picture).centerX = center_x;
            (*picture).centerY = center_y;
            (*picture).ordinal = ordinal;
            table.add(at).write(picture);
        }
        players::_spriteGraphicsPtr = table.cast();
    }
}

/// The game's two teams' records the form is rolled from (`_gameTeam1`, `_gameTeam2` point at
/// them; `GetPlayer` finds them by their numbers).
pub(crate) static mut FORM_TEAMS: [[u8; TEAM_RECORD]; 2] = [[0; TEAM_RECORD]; 2];

/// The players' form's globals set to `form`'s, the competition cleared.
///
/// # Safety
///
/// Plain writes of globals the lock's holder owns.
unsafe fn set_form(form: &FormSetup) {
    // SAFETY: the caller's; the records outlive the call.
    unsafe {
        FORM_TEAMS = form.teams;
        let teams = &raw mut FORM_TEAMS;
        match_sim::_gameTeam1 = (&raw mut (*teams)[0]).cast();
        match_sim::_gameTeam2 = (&raw mut (*teams)[1]).cast();
        [match_sim::_team1AppPercent, match_sim::_team2AppPercent] = form.appearances;
        match_sim::_gameRandValue = form.game_draw;
        match_sim::_isGameFriendly = u16::from(form.friendly);
        match_sim::_plgD0Param = u16::from(form.random_pitch);
        (stubs::_currentSeasonShowing, stubs::_newRandomSeedCopy) = form.day;
        game_utils::_randomSeed = form.random_seed;
        let competition = &raw mut diy::_diyCompetitionStart;
        competition
            .cast::<u8>()
            .write_bytes(0, std::mem::size_of_val(&*competition));
    }
}

/// Each team's face 3's frame offset the oracle's `Face3_FrameOffset` answers.
pub(crate) static mut FACE3_OFFSETS: [i16; 2] = [0; 2];

/// The faces' globals set to `faces`'.
///
/// # Safety
///
/// Plain writes of globals the lock's holder owns.
unsafe fn set_faces(faces: &FacesSetup) {
    // SAFETY: the caller's; the faces' state is its 10 bytes.
    unsafe {
        player_sprites::_useIndividualPlayerSkinColor = u16::from(faces.individual);
        let goalkeepers = (&raw mut player_sprites::_goalieFaces).cast::<u8>();
        goalkeepers.copy_from_nonoverlapping(faces.goalkeepers.as_ptr(), faces.goalkeepers.len());
        FACE3_OFFSETS = faces.face3;
    }
}

/// [`MatchFn::Kits`]: two team files of `kits` (zeroed but for them), each in-game team's second
/// kit its file's first, then the kits worn.
///
/// # Safety
///
/// Upstream's calls, on globals the lock's holder owns.
unsafe fn kits(kits: [[u8; FILE_KITS]; 2], chosen: bool) {
    /// The kits' first byte in a team file (`prShirtType`).
    const KITS_AT: usize = 26;
    // SAFETY: the caller's; a team file is plain bytes, its kits within it.
    unsafe {
        let mut files: [colors::TeamFile; 2] = std::mem::zeroed();
        for (file, kit) in files.iter_mut().zip(kits) {
            (&raw mut *file)
                .cast::<u8>()
                .add(KITS_AT)
                .copy_from_nonoverlapping(kit.as_ptr(), FILE_KITS);
        }
        let teams = [
            (&raw mut sim::_topTeamInGame).cast(),
            (&raw mut sim::_bottomTeamInGame).cast(),
        ];
        for (file, team) in files.iter().zip(teams) {
            colors::SetTeamSecondaryColors(
                u16::from(file.prShirtType),
                file.prStripesColor,
                file.prBasicColor,
                file.prShortsColor,
                file.prSocksColor,
                team,
            );
        }
        let [top, bottom] = &mut files;
        if chosen {
            colors::SetInGameTeamsFirstKits(top, bottom);
        } else {
            colors::SetInGameTeamsPrimaryColors(top, bottom);
        }
    }
}

/// A team file's bytes before its players' records (`sizeof(TeamFile)`): upstream's player
/// pointers point this far before the record.
const TEAM_FILE: usize = 76;

/// The top in-game team's player at line-up `place` (of its 16), as `PlayerInfo`.
///
/// # Safety
///
/// `place` within the 16; the pointer to a global the lock's holder owns.
unsafe fn top_player<T>(place: u16) -> *mut T {
    // SAFETY: the caller's; the players are the record's array.
    unsafe {
        (&raw mut sim::_topTeamInGame.players)
            .cast::<sim::PlayerInfo>()
            .add(usize::from(place))
            .cast()
    }
}

/// A player's file `record` behind upstream's player pointer: a team file's bytes before it.
fn player_base(record: [u8; PLAYER_FILE]) -> [u8; TEAM_FILE + PLAYER_FILE] {
    let mut base = [0; TEAM_FILE + PLAYER_FILE];
    base[TEAM_FILE..].copy_from_slice(&record);
    base
}

/// [`MatchFn::InGameTeam`]: `build`'s record the form's first team's, its number the menus'
/// current team's, its line-up their order; copied into `_currentTeam` when it is that team's
/// own; the picks, the equal teams, a training game's names; the formations from the tactics;
/// then `InitInGameTeamStructure` into the side's in-game team. Answers the appearance.
///
/// # Safety
///
/// Upstream's calls, on globals the lock's holder owns.
unsafe fn in_game_team(build: &TeamBuild) -> i64 {
    // SAFETY: the caller's; `_currentTeam` holds a career club's record, past a team's.
    unsafe {
        let teams = &raw mut FORM_TEAMS;
        (*teams)[0] = build.record;
        let [country, ordinal, ..] = build.record;
        teams_db::_currentTeamNumber = u16::from_be_bytes([country, ordinal]);
        (&raw mut teams_db::_playerPositions)
            .cast::<u8>()
            .copy_from_nonoverlapping(build.order.as_ptr(), build.order.len());
        let file = if build.current {
            let current = (&raw mut game_init::_currentTeam).cast::<u8>();
            current.copy_from_nonoverlapping(build.record.as_ptr(), TEAM_RECORD);
            current
        } else {
            (&raw mut (*teams)[0]).cast()
        };
        let [top, bottom, current] = build.picked;
        game_init::_team1SelectedPlayerIndex = top;
        game_init::_team2SelectedPlayerIndex = bottom;
        stubs::_currentTeamSelectedPlayerPosition = current;
        let [a, b] = build.names;
        (&raw mut game_init::_teamAName)
            .cast::<u8>()
            .copy_from_nonoverlapping(a.as_ptr(), a.len());
        (&raw mut game_init::_teamBName)
            .cast::<u8>()
            .copy_from_nonoverlapping(b.as_ptr(), b.len());
        stubs::_allPlayerTeamsEqual = u16::from(build.equal_teams.is_some());
        game_init::_avgSelectedTeamsPlayerPrice = build.equal_teams.unwrap_or(0);
        menus::InitializeTacticsPositions();
        let team = if build.bottom {
            (&raw mut sim::_bottomTeamInGame).cast()
        } else {
            (&raw mut sim::_topTeamInGame).cast()
        };
        let mut appearance: i16 = 0;
        game_init::InitInGameTeamStructure(file.cast(), team, &raw mut appearance);
        i64::from(appearance.cast_unsigned())
    }
}

/// What the oracle's match sequence unwinds with once the teams are kept (the oracle's code,
/// `MS`).
const SEQUENCE_STARTED: u16 = 0x4D53;

/// No team's number (the menus' current team's, the career club's: neither of the game's).
const NO_TEAM: u16 = 0xFFFF;

/// [`MatchFn::StartMatch`]: `build`'s records the form's teams, the menus' current team and the
/// career club neither; the picks, a training game's names, the selected teams, the pitch's
/// choice, the game's length, the sticks held; then upstream's
/// `InitializeInGameTeamsAndStartGame` (no post-match processing) to the match's sequence
/// ([`ShowMatchSequence`], which unwinds). Answers [`started`]'s packing.
///
/// # Safety
///
/// Upstream's calls, on globals the lock's holder owns.
unsafe fn start_match(build: &StartBuild, cards_track: u16) -> i64 {
    // SAFETY: the caller's; each copy is its global's size.
    unsafe {
        FORM_TEAMS = build.records;
        teams_db::_currentTeamNumber = NO_TEAM;
        stubs::_selTeamNumber = NO_TEAM;
        [
            game_init::_team1SelectedPlayerIndex,
            game_init::_team2SelectedPlayerIndex,
        ] = build.picked;
        let [a, b] = build.names;
        (&raw mut game_init::_teamAName)
            .cast::<u8>()
            .copy_from_nonoverlapping(a.as_ptr(), a.len());
        (&raw mut game_init::_teamBName)
            .cast::<u8>()
            .copy_from_nonoverlapping(b.as_ptr(), b.len());
        let (prices, count, equal) = build.selected;
        for (ordinal, prices) in prices.iter().enumerate() {
            super::draw::set_prices(super::draw::loaded(ordinal), prices);
        }
        stubs::_numSelectedTeams = count;
        stubs::_allPlayerTeamsEqual = u16::from(equal);
        let (by_month, month, pitch_type, random_pitch) = build.pitch;
        data::_gamePitchTypeOrSeason = [by_month];
        data::_gameSeason = [month];
        data::_gamePitchType = [pitch_type.cast_unsigned()];
        stubs::_gameLength = build.game_length;
        set_sticks(build.held);
        data::_inEditTactics = [build.value_mode.cast_unsigned()];
        game_init::_gNoLoadPause = std::ffi::c_int::from(build.no_load_pause);
        let teams = &raw mut FORM_TEAMS;
        let (team1, team2) = ((&raw mut (*teams)[0]).cast(), (&raw mut (*teams)[1]).cast());
        let (min_subs, max_subs) = build.subs;
        let code = super::halting(|| {
            game_init::upstream_InitializeInGameTeamsAndStartGame(
                i16::from(random_pitch),
                min_subs.cast_signed(),
                max_subs.cast_signed(),
                cards_track.cast_signed(),
                -1,
                team1,
                team2,
            );
        });
        match code {
            Err(SEQUENCE_STARTED) => {}
            Err(code) => panic_any(stubs::UpstreamPanic(code)),
            Ok(()) => unreachable!("the match's sequence not reached"),
        }
        started(
            [match_sim::_team1AppPercent, match_sim::_team2AppPercent],
            data::_pitchNumberAndType[0],
            data::_fansSidesSwapped[0] != 0,
            (
                [data::_team1Computer[0] != 0, data::_team2Computer[0] != 0],
                tackle::_gameLengthInGame.cast_unsigned(),
            ),
        )
    }
}

/// The match's sequence (src/highlights_menu.c `ShowMatchSequence`, `StartMatchSequence` over
/// the menus): the oracle's: the match on (`_playGame`), its pitch chosen
/// (`SetPitchTypeAndNumber`), the teams kept (`InitGameSaveTeams`); in a whole match then played
/// (`InitGameRestoreTeams`, `GameLoop`, which the frames' hooks unwind), else unwound
/// ([`SEQUENCE_STARTED`]). The sounds' loading and the view's sizes are the view's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ShowMatchSequence() {
    // SAFETY: upstream's calls, on globals the lock's holder owns.
    unsafe {
        game_loop::_playGame = 1;
        highlight::SetPitchTypeAndNumber();
        game_init::InitGameSaveTeams(
            (&raw mut sim::_topTeamInGame).cast(),
            (&raw mut sim::_bottomTeamInGame).cast(),
        );
        if whole_match() {
            setup::InitGameRestoreTeams();
            game_loop::GameLoop();
        }
    }
    panic_any(stubs::UpstreamPanic(SEQUENCE_STARTED));
}

/// What the match's frames' hooks unwind with once the script is played out (the oracle's
/// code, `MP`).
const SCRIPT_PLAYED: u16 = 0x4D50;

/// What the match's end's hook unwinds with (the oracle's code, `MO`).
const MATCH_OVER: u16 = 0x4D4F;

/// A whole match under way ([`MatchFn::WholeMatch`]): the script's inputs, the next one's
/// index, whether a frame was stepped since its state was kept; none outside one.
static mut WHOLE_MATCH: Option<(usize, bool)> = None;

/// The inputs a whole match plays its frames by.
static mut SCRIPT: Vec<[(u8, u8); 2]> = Vec::new();

/// The frames a whole match played: each one's state after it (the last alone when
/// [`KEPT`] says so).
static mut PLAYED: Vec<(Vec<u8>, MatchExtra)> = Vec::new();

/// Which frames' states the next whole match keeps.
static mut KEPT: FramesKept = FramesKept::Every;

/// The frames the whole match under way played.
static mut FRAMES_PLAYED: usize = 0;

/// Whether a whole match is under way.
fn whole_match() -> bool {
    // SAFETY: a plain read of a global the lock's holder owns.
    let whole = unsafe { WHOLE_MATCH };
    whole.is_some()
}

/// The frames a whole match played, as kept so far.
///
/// # Safety
///
/// A global the lock's holder owns, not borrowed elsewhere.
unsafe fn played() -> &'static mut Vec<(Vec<u8>, MatchExtra)> {
    let played = &raw mut PLAYED;
    // SAFETY: the caller's.
    unsafe { &mut *played }
}

/// The script a whole match plays its frames by set to `script`.
pub(crate) fn set_match_script(script: &[[(u8, u8); 2]]) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { SCRIPT = script.to_vec() };
}

/// Which frames' states the next whole match keeps set to `kept`.
pub(crate) fn set_frames_kept(kept: FramesKept) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { KEPT = kept };
}

/// The game's name and round and its bench the next highlights saved take.
static mut HIGHLIGHTS_GAME: ([[u8; GAME_TEXT_LEN]; 2], u16) = ([[0; GAME_TEXT_LEN]; 2], 0);

/// The game's name and round and its bench the next highlights saved take set.
pub(crate) fn set_highlights_game(names: [[u8; GAME_TEXT_LEN]; 2], bench: u16) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { HIGHLIGHTS_GAME = (names, bench) };
}

/// The frames the last whole match played to its end, its halt or the script's end.
pub(crate) fn frames_played() -> usize {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { FRAMES_PLAYED }
}

/// The frames the last whole match played, taken.
pub(crate) fn played_frames() -> Vec<(Vec<u8>, MatchExtra)> {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { std::mem::take(played()) }
}

/// The last frame's state kept, if a frame was stepped since.
///
/// # Safety
///
/// Plain reads and writes of globals the lock's holder owns.
unsafe fn keep_frame() {
    // SAFETY: the caller's.
    unsafe {
        if let Some((next, true)) = WHOLE_MATCH {
            WHOLE_MATCH = Some((next, false));
            FRAMES_PLAYED += 1;
            if let Some((state, extra, _)) = answered(0) {
                if KEPT == FramesKept::Last {
                    played().clear();
                }
                played().push((state, extra));
            }
        }
    }
}

/// A recording's frame's start (src/replay_test.c `ReplayTest_FrameStart`): in a whole match,
/// the last frame's state kept (after its end), then the script's next inputs applied
/// (`MatchStep_ApplyInput`), the match unwound once the script is played out
/// ([`SCRIPT_PLAYED`]); nothing otherwise.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayTest_FrameStart() {
    // SAFETY: plain reads and writes of globals the lock's holder owns, upstream's call.
    unsafe {
        let Some((next, _)) = WHOLE_MATCH else {
            return;
        };
        keep_frame();
        let script = &raw const SCRIPT;
        let script: &Vec<[(u8, u8); 2]> = &*script;
        let Some(&drawn) = script.get(next) else {
            panic_any(stubs::UpstreamPanic(SCRIPT_PLAYED));
        };
        WHOLE_MATCH = Some((next + 1, true));
        let inputs = drawn.map(|(controls, key)| match_step::MatchPlayerInput { controls, key });
        match_step::MatchStep_ApplyInput(inputs.as_ptr(), -1);
    }
}

/// A recording's frame played or held (`ReplayTest_FrameEnd`): in a whole match, the frame's
/// ticks (`MatchStep_AdvanceClock`, as a frame step's); nothing otherwise.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayTest_FrameEnd() {
    // SAFETY: a plain read of a global the lock's holder owns, upstream's call.
    unsafe {
        if whole_match() {
            match_step::MatchStep_AdvanceClock();
        }
    }
}

/// The match over, its mods told (src/mod_match.c `ModMatch_Ended`): in a whole match, its last
/// frame's state kept and the match unwound ([`MATCH_OVER`]); no mod otherwise.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_Ended() {
    // SAFETY: plain reads and writes of globals the lock's holder owns.
    unsafe {
        if whole_match() {
            keep_frame();
            panic_any(stubs::UpstreamPanic(MATCH_OVER));
        }
    }
}

/// [`MatchFn::AfterMatch`]: `build`'s files the form's teams, the computer's statuses kept and
/// the cards drawn as it says; then upstream's step on them, in its world when it plays one.
///
/// # Safety
///
/// Upstream's calls, on globals the lock's holder owns.
unsafe fn after_match(build: &EndBuild, step: AfterMatch) {
    if let Some(world) = build.world {
        world_rules::enter_world(world);
    }
    // SAFETY: the caller's; the files and the in-game teams are the C's own records.
    unsafe {
        FORM_TEAMS = build.files;
        stubs::COMPUTER_STATUSES = build.computer;
        stubs::STATUSES_APPLY = build.drawn_cards;
        let teams = &raw mut FORM_TEAMS;
        let files: [*mut game_init::TeamFileEx; 2] =
            [(&raw mut (*teams)[0]).cast(), (&raw mut (*teams)[1]).cast()];
        let games: [*mut game_init::TeamGame; 2] = [
            (&raw mut sim::_topTeamInGame).cast(),
            (&raw mut sim::_bottomTeamInGame).cast(),
        ];
        match step {
            AfterMatch::Countdown => status::InitInGameTeams_PlayerControlled(
                files[0].cast(),
                files[1].cast(),
                tackle::_plgD3Param.cast_unsigned(),
            ),
            AfterMatch::Goals(column) => {
                for (game, file) in games.into_iter().zip(files) {
                    game_init::AccumulateMatchGoalsIntoTeamFile(game, file, column);
                }
            }
            AfterMatch::Injuries => {
                for (game, file) in games.into_iter().zip(files) {
                    game_init::UpdatePlayerInjuries(game, file);
                }
            }
            AfterMatch::Status => {
                for (game, file) in games.into_iter().zip(files) {
                    game_init::ApplyPlayerStatusAfterSim(game, file);
                }
            }
            AfterMatch::Keepers => {
                for (game, file) in games.into_iter().zip(files) {
                    stubs::WorldRules_GkAfterMatch(game.cast(), file.cast());
                }
            }
        }
    }
    if build.world.is_some() {
        world_rules::leave_world();
    }
}

/// The form's teams' records as upstream has them.
pub(crate) fn form_teams() -> [[u8; TEAM_RECORD]; 2] {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { FORM_TEAMS }
}

/// The teams as they kicked off as upstream has them, the C struct's layout.
pub(crate) fn kick_off_teams() -> [[u8; TEAM_GAME]; 2] {
    let mut teams = [[0; TEAM_GAME]; 2];
    // SAFETY: plain reads of globals the lock's holder owns, each its record's size.
    unsafe {
        (&raw const setup::_topTeamSaved)
            .cast::<u8>()
            .copy_to_nonoverlapping(teams[0].as_mut_ptr(), TEAM_GAME);
        (&raw const setup::_bottomTeamSaved)
            .cast::<u8>()
            .copy_to_nonoverlapping(teams[1].as_mut_ptr(), TEAM_GAME);
    }
    teams
}

/// The goalkeepers' faces as upstream has them.
pub(crate) fn goalie_faces() -> [u8; GOALIE_FACES] {
    let mut bytes = [0; GOALIE_FACES];
    // SAFETY: a plain read of a global the lock's holder owns, its 10 bytes.
    unsafe {
        (&raw const player_sprites::_goalieFaces)
            .cast::<u8>()
            .copy_to_nonoverlapping(bytes.as_mut_ptr(), GOALIE_FACES);
    }
    bytes
}

unsafe extern "C" {
    /// The address of src/bench_subs.c's `s_opponentPage` (`uint16_t`).
    #[link_name = "oracle_static_bench_subs_s_opponentPage"]
    fn bench_opponent_page() -> *mut std::ffi::c_void;
    /// The address of src/long_bench.c's `s_places` (`uint16_t`).
    #[link_name = "oracle_static_long_bench_s_places"]
    fn long_bench_places() -> *mut std::ffi::c_void;
    /// The address of src/long_bench.c's `s_et` (`uint8_t`).
    #[link_name = "oracle_static_long_bench_s_et"]
    fn long_bench_extra_time() -> *mut std::ffi::c_void;
}

/// The bench's globals set to `bench`'s, its opponent's squad's page `page`.
///
/// # Safety
///
/// Plain writes of globals the lock's holder owns; the accessors give the statics' addresses.
unsafe fn set_bench(bench_setup: &BenchSetup, page: u16) {
    // SAFETY: the caller's.
    unsafe {
        bench::_gBenchTapsOff = bench_setup.taps_off.map(i32::from);
        bench::_maxSubsPerTeam = bench_setup.max_subs;
        bench::_gameMaxSubstitutes = bench_setup.bench_size;
        bench::_aiInjurySubsTeam1Allowed = u8::from(bench_setup.ai_injury_subs[0]);
        bench::_aiInjurySubsTeam2Allowed = u8::from(bench_setup.ai_injury_subs[1]);
        if let Some(places) = bench_setup.places {
            long_bench_places().cast::<u16>().write(places);
        }
        long_bench_extra_time()
            .cast::<u8>()
            .write(u8::from(bench_setup.extra_time_sub));
        bench_opponent_page().cast::<u16>().write(page);
    }
}

unsafe extern "C" {
    /// The address of src/long_bench.c's `s_kickoff` (`uint8_t[2][610]`).
    #[link_name = "oracle_static_long_bench_s_kickoff"]
    fn long_bench_kick_off() -> *mut std::ffi::c_void;
}

/// The teams' kick-off copies set to `kick_off`'s.
///
/// # Safety
///
/// Plain writes of globals the lock's holder owns; the accessor gives the static's address.
unsafe fn set_kick_off(kick_off: &KickOffSetup) {
    // SAFETY: the caller's; each copy is its record's size.
    unsafe {
        (&raw mut setup::_topTeamSaved)
            .cast::<u8>()
            .copy_from_nonoverlapping(kick_off.top.as_ptr(), kick_off.top.len());
        (&raw mut setup::_bottomTeamSaved)
            .cast::<u8>()
            .copy_from_nonoverlapping(kick_off.bottom.as_ptr(), kick_off.bottom.len());
        long_bench_kick_off()
            .cast::<u8>()
            .copy_from_nonoverlapping(kick_off.long_bench.as_ptr(), kick_off.long_bench.len());
    }
}

/// The keyboard's queue as upstream has it.
pub(crate) fn key_queue() -> KeyQueueSetup {
    // SAFETY: plain reads of globals the lock's holder owns.
    unsafe {
        KeyQueueSetup {
            buffer: bulk::_keyBuffer,
            count: data::_keyCount[0],
        }
    }
}

/// The .HIL file's scenes' bytes (`_hilStartOfGoalsBuffer` on: `_inGameHilBuffer` follows it).
pub(crate) fn hil_scenes() -> Vec<u8> {
    // SAFETY: the scenes are the file buffer's last `HIL_SCENES_LEN` bytes (src/swos_globals.c).
    unsafe {
        std::slice::from_raw_parts(
            (&raw const highlight::_hilStartOfGoalsBuffer).cast::<u8>(),
            HIL_SCENES_LEN,
        )
        .to_vec()
    }
}

/// The .HIL file's scenes' bytes set to `scenes`' first [`HIL_SCENES_LEN`].
pub(crate) fn set_hil_scenes(scenes: &[u8]) {
    let length = scenes.len().min(HIL_SCENES_LEN);
    // SAFETY: as `hil_scenes`; a plain write of a global the lock's holder owns.
    unsafe {
        std::ptr::copy_nonoverlapping(
            scenes.as_ptr(),
            (&raw mut highlight::_hilStartOfGoalsBuffer).cast::<u8>(),
            length,
        );
    }
}

/// `_teamTacticsTable`'s first 18 pointed at `records`, or back at the compiled tactics.
///
/// # Safety
///
/// Plain reads and writes of globals the lock's holder owns.
unsafe fn set_tactics(records: Option<&[[u8; TACTICS_RECORD]; TACTICS_SLOTS]>) {
    // SAFETY: the caller's; the table holds 19 pointers, each index within the arrays.
    unsafe {
        let table = (&raw mut positioning::_teamTacticsTable).cast::<*mut std::ffi::c_void>();
        let compiled = COMPILED_TACTICS
            .get_or_init(|| std::array::from_fn(|slot| table.add(slot).read().expose_provenance()));
        let own = (&raw mut TACTICS).cast::<[u8; TACTICS_RECORD]>();
        for slot in 0..TACTICS_SLOTS {
            let tactic = match records {
                Some(records) => {
                    own.add(slot).write(records[slot]);
                    own.add(slot).cast()
                }
                None => std::ptr::with_exposed_provenance_mut(compiled[slot]),
            };
            table.add(slot).write(tactic);
        }
    }
}

/// The sprite at slot `slot` of `_teamSpritesTable`.
///
/// # Safety
///
/// `slot` is within the table.
unsafe fn sprite(slot: u16) -> *mut sprites::Sprite {
    // SAFETY: the caller's; the table holds a sprite at each slot before its sentinel.
    unsafe {
        (&raw const sim::_teamSpritesTable)
            .cast::<*mut sprites::Sprite>()
            .add(usize::from(slot))
            .read()
    }
}

/// The animation table of index `table` of the 33 (`SIM_ANIM_TABLES`).
///
/// # Safety
///
/// A plain address of a global.
unsafe fn anim_table(table: u8) -> *mut u8 {
    match table {
        0 => (&raw mut sim::_aboutToThrowInAnimTable).cast(),
        1 => (&raw mut sim::_goalieCatchingBallAnimTable).cast(),
        2 => (&raw mut sim::_goalieDeflectBallAnimTable).cast(),
        3 => (&raw mut sim::_goalieDiveHighHoldAnimTable).cast(),
        4 => (&raw mut sim::_goalieDiveLandAnimTable).cast(),
        5 => (&raw mut sim::_goalieGoalKickAnimTable).cast(),
        6 => (&raw mut sim::_jumpHeaderAttemptAnimTable).cast(),
        7 => (&raw mut sim::_jumpHeaderHitAnimTable).cast(),
        8 => (&raw mut sim::_leftGoalieJumpingHighAnimTable).cast(),
        9 => (&raw mut sim::_leftGoalieJumpingLowAnimTable).cast(),
        10 => (&raw mut sim::_plGetting2ndYellowCardAnimTable).cast(),
        11 => (&raw mut sim::_plGettingRedCardAnimTable).cast(),
        12 => (&raw mut sim::_plGettingYellowCardAnimTable).cast(),
        13 => (&raw mut sim::_plInjuredAnimTable).cast(),
        14 => (&raw mut sim::_plTacklingAnimTable).cast(),
        15 => (&raw mut sim::_plTacklingAnimTable_2).cast(),
        16 => (&raw mut sim::_playerLosingReactionAnimTable).cast(),
        17 => (&raw mut sim::_playerNormalStandingAnimTable).cast(),
        18 => (&raw mut sim::_playerRunningAnimTable).cast(),
        19 => (&raw mut sim::_playerTackledAnimTable).cast(),
        20 => (&raw mut sim::_playerWinningReactionAnimTable).cast(),
        21 => (&raw mut sim::_refComingAnimTable).cast(),
        22 => (&raw mut sim::_refRedCardAnimTable).cast(),
        23 => (&raw mut sim::_refSecondYellowAnimTable).cast(),
        24 => (&raw mut sim::_refWaitingAnimTable).cast(),
        25 => (&raw mut sim::_refYellowCardAnimTable).cast(),
        26 => (&raw mut sim::_rightGoalieJumpingHighAnimTable).cast(),
        27 => (&raw mut sim::_rightGoalieJumpingLowAnimTable).cast(),
        28 => (&raw mut sim::_staticHeaderAimAnimTable).cast(),
        29 => (&raw mut sim::_staticHeaderAttemptAnimTable).cast(),
        30 => (&raw mut sim::_staticHeaderHitAnimTable).cast(),
        31 => (&raw mut sim::_throwInKickAnimTable).cast(),
        32 => (&raw mut sim::_throwInPassAnimTable).cast(),
        _ => panic!("no animation table {table}"),
    }
}

/// `function` run on the state `state` and `extra`: its bytes and extra after and its answer,
/// none when upstream refuses it.
pub(crate) fn call(
    (state, extra): (&[u8], MatchExtra),
    setup: MatchSetup,
    function: MatchFn,
) -> Option<(Vec<u8>, MatchExtra, i64)> {
    style::set_style(i32::from(setup.style));
    style::set_tweaks(setup.tweaks);
    style::apply_game_style();
    engine::set_world_rules(setup.world_rules);
    engine::set_world(setup.world);
    engine::set_shirt_numbers_made(setup.shirt_numbers_made);
    engine::set_scorer_font(setup.scorer_font);
    // SAFETY: plain reads and writes of globals the lock's holder owns; the pitch's type is one
    // of the tables' 7.
    unsafe {
        let pitch = usize::from(setup.pitch);
        data::_pitchBallSpeedFactor = [data::_kPitchBallSpeedInfluence[pitch]];
        data::_ballSpeedBounceFactor = [data::_kBallSpeedBounceFactorTable[pitch]];
        data::_ballBounceFactor = [data::_kBallBounceFactorTable[pitch]];
        data::_pitchNumberAndType = [u16::from(setup.pitch)];
        // No fade-out under way between frames: the match waits for each it asks for.
        fade::_fadeCommand = u16::try_from(fade::FADE_SENTINEL).expect("a word");
        // The clock's step by the game's length (`InitGameRestoreTeams`), the screen the view
        // the match is simulated in.
        let steps = data::_gameLenSecondsTable;
        if let Some(&step) = steps.get(usize::from(setup.game_length)) {
            data::_timeDelta = [step];
        }
        globals::_screen_width = std::ffi::c_int::from(setup.view.0);
        globals::_screen_height = std::ffi::c_int::from(setup.view.1);
        bulk::_plNamesLengthTable = setup.name_widths;
        data::_team1NameLength = [setup.team1_name_width];
        let (second, (playing, (first1, first2))) = match setup.second_leg {
            Some(leg) => (1, leg),
            None => (0, (false, (0, 0))),
        };
        data::_secondLeg = [second];
        data::_playing2ndGame = [u16::from(playing)];
        data::_team1GoalsFirstLeg = [first1];
        data::_team2GoalsFirstLeg = [first2];
    }
    engine::set_dos_view(setup.dos_view);
    // SAFETY: plain reads and writes of globals the lock's holder owns.
    unsafe {
        set_pictures(&setup.pictures);
        set_tactics(setup.tactics.as_ref());
        if let Some(form) = &setup.form {
            set_form(form);
        }
        if let Some(faces) = &setup.faces {
            set_faces(faces);
        }
        engine::_autoSaveHighlights = u16::from(setup.highlights.0);
        engine::_autoReplays = u16::from(setup.highlights.1);
        control::_gOriginalFireHoldLockout = std::ffi::c_int::from(setup.fire_hold_lockout);
    }
    engine::set_online(setup.online);
    let rule = if setup.extended_kits {
        kit_variants::KIT_RULE_EXTENDED
    } else {
        kit_variants::KIT_RULE_ORIGINAL
    };
    // SAFETY: upstream's setter of a global the lock's holder owns.
    unsafe { kit_variants::KitVariants_SetRule(rule.cast_signed()) };
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { data::_fansSidesSwapped = [u16::from(setup.fans_sides_swapped)] };
    engine::audio_calls();
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        test_rules::TestRules_Force(i32::from(setup.no_injuries_cards));
        tackle::_plgD3Param = setup.cards_track.cast_signed();
        tackle::_gameLengthInGame = setup.game_length.cast_signed();
        tackle::_playerCardChance = setup.card_chance;
        stubs::_gameType = setup.game_type;
        data::_trainingGame = [u16::from(setup.training)];
        (data::_team1Computer, data::_team2Computer) = (
            [computer_flag(setup.computer_teams.0)],
            [computer_flag(setup.computer_teams.1)],
        );
        let [(player1, coach1, coaches1), (player2, coach2, coaches2)] = setup.team_controls;
        (
            data::_topTeamPlayerNo,
            data::_topTeamCoachNo,
            data::_pl1Coach,
        ) = ([player1], [coach1], [coaches1]);
        (
            data::_bottomTeamPlayerNo,
            data::_bottomTeamCoachNo,
            data::_pl2Coach,
        ) = ([player2], [coach2], [coaches2]);
        // The game's first team's record is the top's (`StartMatchSequence`).
        data::_topTeamPtr = [(&raw const sim::_topTeamInGame).addr()];
        data::_bottomTeamPtr = [(&raw const sim::_bottomTeamInGame).addr()];
        stubs::_replayFixedRandom = setup
            .fixed_random
            .map_or(stubs::NO_FIXED_RANDOM, std::ffi::c_int::from);
        (
            camera::_sim_view_width,
            camera::_sim_view_height,
            camera::_sim_draw_width,
        ) = setup.view;
    }
    sim_state::load(state, ALL_TIERS, setup.shape)?;
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe { set_bench(&setup.bench, extra.opponent_page) };
    if let Some(kick_off) = &setup.kick_off {
        // SAFETY: plain writes of globals the lock's holder owns, each of the records' sizes;
        // the accessor gives the static's address.
        unsafe { set_kick_off(kick_off) };
    }
    if let Some(keys) = &setup.keys {
        // SAFETY: plain writes of globals the lock's holder owns.
        unsafe {
            bulk::_keyBuffer = keys.buffer;
            data::_keyCount = [keys.count];
        }
    }
    // SAFETY: upstream's functions over the globals the load wrote; a plain write of a global.
    let answer = unsafe {
        game_state::_overlayActiveFlag = extra.overlay_active;
        tackle::_lastTeamBooked = team_pointer(extra.last_team_booked).cast();
        sfx::_audioDbgFlagA = extra.audio_flag;
        match function {
            MatchFn::ResetGoalAttempt => game_state::ResetGoalAttempt(),
            MatchFn::AllowStatistics => game_state::AllowStatistics(),
            MatchFn::StatisticsOff => game_state::StatisticsOff(),
            MatchFn::ClearSaveFlagForGoalSprites => game_state::ClearSaveFlagForGoalSprites(),
            MatchFn::BumpPlayersAtHalfStart => {
                game_state::BumpPlayersLastPlayedHalfAtHalfStart();
            }
            MatchFn::BumpPlayersAtHalfEnd => game_state::BumpPlayersLastPlayedHalfAtHalfEnd(),
            MatchFn::InitCurrentGoalHighlight => game_state::InitCurrentGoalHighlight(),
            MatchFn::SortSprites => sprites::SortSprites(),
            MatchFn::InitDisplaySprites => sprites::InitDisplaySprites(),
            MatchFn::DrawSprites(then_empty) => {
                sprites::_renderStackPtr = (&raw mut sprites::_renderStackBase).cast();
                sprites::_plane01RenderStackPtr =
                    (&raw mut sprites::_plane01RenderStackBase).cast();
                sprites::_plane23RenderStackPtr =
                    (&raw mut sprites::_plane23RenderStackBase).cast();
                sprites::DrawSprites();
                if then_empty {
                    sprites::_numSpritesToRender = 0;
                    sprites::DrawSprites();
                }
            }
            MatchFn::SpriteAnimVisible(slot) => {
                return answered(i64::from(sprites::Sprite_AnimVisible(sprite(slot))));
            }
            MatchFn::SetBallPosition(x, y) => setup::SetBallPosition(x, y),
            MatchFn::ResetBothTeamsPassingKicking => setup::ResetBothTeamsPlayerPassingKicking(),
            MatchFn::StopAllPlayers => setup::StopAllPlayers(),
            MatchFn::RemoveReferee => setup::RemoveReferee(),
            MatchFn::InitAnimatedPatterns => setup::InitAnimatedPatterns(),
            MatchFn::InitRefereeAnimationTable(table) => {
                referee::InitRefereeAnimationTable(anim_table(table));
            }
            MatchFn::TryBookingThePlayer(slot, team) => {
                return answered(i64::from(tackle::TryBookingThePlayer(
                    sprite(slot).cast(),
                    team_pointer(team + 1).cast(),
                )));
            }
            MatchFn::TrySendingOffThePlayer(slot, team) => {
                return answered(i64::from(tackle::TrySendingOffThePlayer(
                    sprite(slot).cast(),
                    team_pointer(team + 1).cast(),
                )));
            }
            MatchFn::SendPlayerAway(slot, team) => {
                tackle::SendPlayerAway(sprite(slot).cast(), team_pointer(team + 1).cast());
            }
            MatchFn::UpdateControlledPlayer(team) => {
                control::UpdateControlledPlayer(team_pointer(team + 1).cast());
            }
            MatchFn::UpdatePlayerBeingPassedTo(team) => {
                control::UpdatePlayerBeingPassedTo(team_pointer(team + 1).cast());
            }
            MatchFn::ResetBothTeamSpinTimers => ball::ResetBothTeamSpinTimers(),
            MatchFn::PlayerRecord(slot, team) => {
                let record = ball::GetPlayerPointerFromShirtNumber(
                    sprite(slot).cast(),
                    team_pointer(team + 1).cast(),
                );
                return answered(record_place(record.addr()));
            }
            MatchFn::UpdateControllingPlayer(slot) => {
                ball::UpdateControllingPlayer(sprite(slot).cast());
            }
            MatchFn::UpdateBallWithControllingGoalkeeper(slot) => {
                ball::UpdateBallWithControllingGoalkeeper(sprite(slot).cast());
            }
            MatchFn::UpdatePlayerWithBall(slot) => ball::UpdatePlayerWithBall(sprite(slot).cast()),
            MatchFn::SetThrowInPlayerDestination(slot) => {
                ball::SetThrowInPlayerDestinationCoordinates(sprite(slot).cast());
            }
            MatchFn::CalculateNextBallPosition => ball::CalculateNextBallPosition(),
            MatchFn::UpdateBallVariables(keeper, ball_slot, team) => ball::UpdateBallVariables(
                sprite(keeper).cast(),
                sprite(ball_slot).cast(),
                team_pointer(team + 1).cast(),
            ),
            MatchFn::CalculateBallNextGround(ball_slot) => {
                ball::CalculateBallNextGroundXYPositions(sprite(ball_slot).cast());
            }
            MatchFn::ApplyBallAfterTouch(team) => {
                ball::ApplyBallAfterTouch(team_pointer(team + 1).cast());
            }
            MatchFn::AiSetDirectionTowardOpponentsGoal(team) => {
                ai::AI_SetDirectionTowardOpponentsGoal(team_pointer(team + 1).cast());
            }
            MatchFn::AiKick(slot, team) => {
                ai::AI_Kick(sprite(slot).cast(), team_pointer(team + 1).cast());
            }
            MatchFn::AiDecideWhetherToTriggerFire(slot, team, direction) => {
                return answered(i64::from(ai::AI_DecideWhetherToTriggerFire(
                    sprite(slot).cast(),
                    team_pointer(team + 1).cast(),
                    direction,
                )));
            }
            MatchFn::AiSetControlsDirection(team) => {
                ai::AI_SetControlsDirection(team_pointer(team + 1).cast());
            }
            MatchFn::FindClosestPlayerToBallFacing(full, team) => {
                let found = ai::FindClosestPlayerToBallFacing(full, team_pointer(team + 1).cast());
                return answered(sprite_answer(found.addr()));
            }
            MatchFn::BallDestTable => {
                let table = possession::GetBallDestCoordinatesTable().addr();
                return answered(dest_table_answer(table));
            }
            MatchFn::ClosestNonControlledInDirection(direction, team) => {
                let found = possession::GetClosestNonControlledPlayerInDirection(
                    direction,
                    team_pointer(team + 1).cast(),
                );
                return answered(sprite_answer(found.addr()));
            }
            MatchFn::StoppageReset => stoppage::Stoppage_Reset(),
            MatchFn::StoppageDelta(delta) => {
                return answered(i64::from(stoppage::Stoppage_Delta(delta)));
            }
            MatchFn::StoppageMinuteRoll => {
                return answered(i64::from(stoppage::Stoppage_MinuteRoll()));
            }
            MatchFn::StoppageCheck => return answered(i64::from(stoppage::Stoppage_Check())),
            MatchFn::StoppageWhistle => stoppage::Stoppage_Whistle(),
            MatchFn::StoppageDeadBall(ticks) => stoppage::Stoppage_DeadBall(ticks),
            MatchFn::StoppageClockOnes(ones) => {
                return answered(i64::from(stoppage::Stoppage_ClockOnes(ones)));
            }
            MatchFn::StoppageClockPlus => {
                return answered(i64::from(stoppage::Stoppage_ClockPlus()));
            }
            MatchFn::StoppageGoalMinute => {
                return answered(i64::from(stoppage::Stoppage_GoalMinute()));
            }
            MatchFn::SimDrawCameraX => return answered(i64::from(camera::Sim_DrawCameraX())),
            MatchFn::SimDrawHeight => return answered(i64::from(camera::Sim_DrawHeight())),
            MatchFn::SimDrawCameraY => return answered(i64::from(camera::Sim_DrawCameraY())),
            MatchFn::SetCameraCoordinates(x, y) => engine::SetCameraCoordinates(x, y),
            MatchFn::MoveCamera => move_camera::MoveCamera(),
            MatchFn::SetPlayerAnimationTable(table, slot) => {
                player_anim::SetPlayerAnimationTable(anim_table(table).cast(), sprite(slot).cast());
            }
            MatchFn::SetPlayerAnimationTableAndPicture(table, slot) => {
                player_anim::SetPlayerAnimationTableAndPictureIndex(
                    anim_table(table).cast(),
                    sprite(slot).cast(),
                );
            }
            MatchFn::MovePlayers => player_anim::MovePlayers(),
            MatchFn::Sound(index) => sound(index),
            MatchFn::Possession(index, slot, team) => {
                let functions: [unsafe extern "C-unwind" fn(
                    *mut possession::Sprite,
                    *mut possession::TeamGeneralInfo,
                ); 4] = [
                    possession::DoPass,
                    possession::PlayerKickingBall,
                    possession::UpdatePlayerSpeed,
                    possession::UpdatePlayerShotChanceTable,
                ];
                functions[usize::from(index)](sprite(slot).cast(), team_pointer(team + 1).cast());
            }
            MatchFn::CalculateIfPlayerWinsBall(direction, slot, team) => {
                possession::CalculateIfPlayerWinsBall(
                    direction,
                    sprite(slot).cast(),
                    team_pointer(team + 1).cast(),
                );
            }
            MatchFn::SetJumpHeaderHitAnimTable(slot) => {
                headers::SetJumpHeaderHitAnimTable(sprite(slot).cast())
            }
            MatchFn::PlayerHittingJumpHeader(slot, team) => {
                headers::PlayerHittingJumpHeader(
                    sprite(slot).cast(),
                    team_pointer(team + 1).cast(),
                );
            }
            MatchFn::SetStaticHeaderDirection(slot, team) => {
                headers::SetStaticHeaderDirection(
                    sprite(slot).cast(),
                    team_pointer(team + 1).cast(),
                );
            }
            MatchFn::PlayerHittingStaticHeader(slot, team) => {
                headers::PlayerHittingStaticHeader(
                    sprite(slot).cast(),
                    team_pointer(team + 1).cast(),
                );
            }
            MatchFn::AttemptStaticHeader(slot, direction) => {
                headers::AttemptStaticHeader(sprite(slot).cast(), direction);
            }
            MatchFn::PlayerAttemptingJumpHeader(direction, slot) => {
                headers::PlayerAttemptingJumpHeader(direction, sprite(slot).cast());
            }
            MatchFn::ShouldGoalkeeperDive(slot, ball_slot, team) => {
                return answered(i64::from(keeper::ShouldGoalkeeperDive(
                    sprite(slot).cast(),
                    sprite(ball_slot).cast(),
                    team_pointer(team + 1).cast(),
                )));
            }
            MatchFn::GoalkeeperDeflectedBall(ball_slot, team) => {
                keeper::GoalkeeperDeflectedBall(
                    sprite(ball_slot).cast(),
                    team_pointer(team + 1).cast(),
                );
            }
            MatchFn::GoalkeeperClaimedTheBall(slot, ball_slot, team) => {
                keeper::GoalkeeperClaimedTheBall(
                    sprite(slot).cast(),
                    sprite(ball_slot).cast(),
                    team_pointer(team + 1).cast(),
                )
            }
            MatchFn::CheckIfGoalkeeperClaimedTheBall => keeper::CheckIfGoalkeeperClaimedTheBall(),
            MatchFn::GoalkeeperJumping((dive, variant, dest), slot, ball_slot, team) => {
                keeper::GoalkeeperJumping(
                    dive,
                    variant,
                    dest,
                    sprite(slot).cast(),
                    sprite(ball_slot).cast(),
                    team_pointer(team + 1).cast(),
                );
            }
            MatchFn::Tackle(index, slot, team) => {
                let functions: [unsafe extern "C-unwind" fn(
                    *mut tackle::Sprite,
                    *mut tackle::TeamGeneralInfo,
                ); 7] = [
                    tackle::PlayerTackledTheBallWeak,
                    tackle::PlayerTackledTheBallStrong,
                    tackle::SetPlayerDowntimeAfterTackle,
                    tackle::PlayerTackled,
                    tackle::PlayerTacklingTestFoul,
                    tackle::GoalkeeperCaughtTheBall,
                    tackle::TestFoulForPenaltyAndFreeKick,
                ];
                functions[usize::from(index)](sprite(slot).cast(), team_pointer(team + 1).cast());
            }
            MatchFn::BeginTackling(direction, slot, team) => {
                tackle::PlayerBeginTackling(
                    direction,
                    sprite(slot).cast(),
                    team_pointer(team + 1).cast(),
                );
            }
            MatchFn::ActivateReferee => referee::ActivateReferee(),
            MatchFn::SetRefereeToLeavingState => referee::SetRefereeToLeavingState(),
            MatchFn::UpdateReferee => referee::UpdateReferee(),
            MatchFn::UpdateBookedPlayerNumberSprite => referee::UpdateBookedPlayerNumberSprite(),
            MatchFn::UpdateControlledPlayerNumbers => hud::UpdateControlledPlayerNumbers(),
            MatchFn::MarkPlayer => hud::MarkPlayer(),
            MatchFn::SetCurrentPlayerName => hud::SetCurrentPlayerName(),
            MatchFn::HandleKickSample(wave) => {
                return answered(i64::from(sfx::HandleKickSampleAndCrowd(SFX_CHANNEL, wave)));
            }
            MatchFn::Transition(index) => {
                let functions: [unsafe extern "C-unwind" fn(); 14] = [
                    game_init::InitTeamsData,
                    setup::InitPlayersBeforeEnteringPitch,
                    setup::StartingMatch,
                    setup::SetCameraMovingToShowerState,
                    setup::EndFirstHalf,
                    setup::FirstHalfJustEnded,
                    setup::EndOfGame,
                    setup::PlayersLeavingPitch,
                    setup::GoToHalftime,
                    setup::StartFirstExtraTime,
                    setup::EndFirstExtraTime,
                    setup::PrepareForInitialKick,
                    keeper::NextPenalty,
                    setup::StartPenalties,
                ];
                functions[usize::from(index)]();
            }
            MatchFn::GoalScored(team, slot) => goal::GoalScored(team, sprite(slot).cast()),
            MatchFn::CheckIfBallOutOfPlay => timers::CheckIfBallOutOfPlay(),
            MatchFn::GameTimers(controls) => {
                set_sticks(controls);
                timers::UpdateGameTimersAndCameraBreakMode();
            }
            MatchFn::TeamControls(controls) => {
                set_sticks(controls);
                control::UpdateAndApplyTeamControls();
            }
            MatchFn::Statistics(controls) => {
                set_sticks(controls);
                statistics::UpdateAndDrawStatistics();
            }
            MatchFn::SaveCoordinates(marker, x, y) => {
                highlight::SaveCoordinatesForHighlights(marker, x, y);
            }
            MatchFn::SaveHighlightScene => highlight::SaveHighlightScene(),
            MatchFn::ReplaySwitch => highlight::HandleInstantReplayStateSwitch(),
            MatchFn::InitializePlayerSpriteFrameIndices => {
                player_sprites::InitializePlayerSpriteFrameIndices();
            }
            MatchFn::DrawBenchAndSubsMenu => bench::DrawBenchAndSubsMenu(),
            MatchFn::BenchCheckControls(controls) => {
                set_sticks(controls);
                bench::BenchCheckControls();
            }
            MatchFn::MainKeysCheck(key) => {
                menus::InitializeTacticsPositions();
                highlight::_normalReplayRunning = 0;
                highlight::_goIntoHighlightsLoop = 0;
                engine::take_fades();
                game_loop::MainKeysCheck(key);
                let highlights = i64::from(highlight::_goIntoHighlightsLoop != 0);
                let fades = i64::from(engine::take_fades() != 0);
                return answered(highlights | fades << 1);
            }
            MatchFn::GetKey => return answered(i64::from(menu_system::GetKey())),
            MatchFn::ApplyInput(inputs) => {
                let inputs =
                    inputs.map(|(controls, key)| match_step::MatchPlayerInput { controls, key });
                match_step::MatchStep_ApplyInput(inputs.as_ptr(), -1);
            }
            MatchFn::AdvanceClock => match_step::MatchStep_AdvanceClock(),
            MatchFn::ReadTimerDelta => return answered(i64::from(game_utils::ReadTimerDelta())),
            MatchFn::Step(inputs) => return answered(step(inputs, setup.go_into_highlights)),
            MatchFn::Kits(top, bottom, chosen) => kits([top, bottom], chosen),
            MatchFn::DetermineGoalieFaces => {
                let faces = &raw mut player_sprites::_goalieFaces;
                player_sprites::DetermineGoalieFaces(
                    (&raw mut sim::_topTeamInGame).cast(),
                    (&raw mut (*faces).team1FaceToPosition).cast(),
                    (&raw mut (*faces).team1Faces).cast(),
                );
                player_sprites::DetermineGoalieFaces(
                    (&raw mut sim::_bottomTeamInGame).cast(),
                    (&raw mut (*faces).team2FaceToPosition).cast(),
                    (&raw mut (*faces).team2Faces).cast(),
                );
            }
            MatchFn::InGamePlayer(record, place, index) => {
                let mut base = player_base(record);
                game_init::InitInGamePlayer(index, place, base.as_mut_ptr(), top_player(place));
            }
            MatchFn::InGameTeam => {
                let build = setup.team_build.as_ref().expect("a team to build");
                return answered(in_game_team(build));
            }
            MatchFn::AfterMatch(step) => {
                let build = setup.end_build.as_ref().expect("a match's end to keep");
                after_match(build, step);
            }
            MatchFn::WholeMatch => {
                let build = setup.start_build.as_ref().expect("a match to play");
                match_sim::_isGameFriendly = u16::from(build.friendly);
                stubs::KITS_CHOSEN = build.kits_chosen;
                played().clear();
                FRAMES_PLAYED = 0;
                WHOLE_MATCH = Some((0, false));
                let code = super::halting(|| {
                    start_match(build, setup.cards_track);
                });
                WHOLE_MATCH = None;
                KEPT = FramesKept::Every;
                match code {
                    Err(SCRIPT_PLAYED | MATCH_OVER) => {}
                    Err(_) => return None,
                    Ok(()) => unreachable!("the match not played"),
                }
                return answered(i64::try_from(FRAMES_PLAYED).expect("frames"));
            }
            MatchFn::StartMatch => {
                let build = setup.start_build.as_ref().expect("a match to start");
                match_sim::_isGameFriendly = u16::from(build.friendly);
                stubs::KITS_CHOSEN = build.kits_chosen;
                return answered(start_match(build, setup.cards_track));
            }
            MatchFn::PlayerNameAndFace(record, place) => {
                let mut base = player_base(record);
                game_init::SetPlayerNameAndFace(base.as_mut_ptr(), top_player(place));
            }
            MatchFn::FadeOutToBlack => {
                fade::upstream_FadeOutToBlack();
                return answered(i64::from(fade::_fadeCommand));
            }
            MatchFn::FadeIn => {
                fade::upstream_FadeIn();
                return answered(i64::from(fade::_fadeCommand));
            }
            MatchFn::Highlights => {
                let (names, bench) = HIGHLIGHTS_GAME;
                let [name, round] = names;
                (&raw mut super::stubs::_gameName)
                    .cast::<[u8; GAME_TEXT_LEN]>()
                    .write(name);
                (&raw mut super::stubs::_gameRound)
                    .cast::<[u8; GAME_TEXT_LEN]>()
                    .write(round);
                bench::_gameMaxSubstitutes = bench;
                highlight::SetHilFileHeader();
                return answered(i64::from(super::save::write_highlights()));
            }
            MatchFn::FadeOutAndIn => {
                fade::upstream_FadeOutAndIn();
                return answered(i64::from(fade::_fadeCommand));
            }
            MatchFn::FadeVBlank => {
                fade::FadeOutTick();
                fade::FadeInTick();
                return answered(i64::from(fade::_fadeCommand));
            }
            MatchFn::InitGameRestoreTeams => {
                setup::InitGameRestoreTeams();
                let chance = i64::from(setup::_playerCardChance);
                return answered(chance << 16 | i64::from(match_sim::_gameRandValue));
            }
            MatchFn::ApplyTeamTactics(team) => {
                let game = if team == 0 {
                    (&raw mut sim::_topTeamInGame).cast()
                } else {
                    (&raw mut sim::_bottomTeamInGame).cast()
                };
                match_sim::ApplyTeamTactics(game);
            }
            MatchFn::Adverts(index) => {
                let functions: [unsafe extern "C-unwind" fn(); 6] = [
                    adverts::InitAdvertisements,
                    adverts::SetAdvertisementsVisible,
                    adverts::SetAdvertisementsInvisible,
                    adverts::ManageAdvertisements,
                    adverts::UpdateCornerFlagSprite,
                    adverts::SpinBig_S_Sprite,
                ];
                functions[usize::from(index)]();
            }
            MatchFn::GameOver => setup::GameOver(),
            MatchFn::ResetAnimatedPatterns => patterns::ResetAnimatedPatternsForBothTeams(),
            MatchFn::DrawAnimatedPatterns => patterns::DrawAnimatedPatterns(),
            MatchFn::PlayerStatus(player, controls) => {
                set_sticks(controls);
                if player == 0 {
                    input::Player1StatusProc();
                } else {
                    input::Player2StatusProc();
                }
            }
            MatchFn::UpdatePlayers(team) => {
                players::UpdatePlayers(team_pointer(team + 1).cast());
            }
            MatchFn::SetPlayerWithNoBallDestination(slot, team, (x, y)) => {
                positioning::SetPlayerWithNoBallDestination(
                    sprite(slot).cast(),
                    team_pointer(team + 1).cast(),
                    x,
                    y,
                );
            }
            MatchFn::UpdateBall => ball::UpdateBall(),
            MatchFn::Result(index) => {
                let functions: [unsafe extern "C-unwind" fn(); 5] = [
                    game_state::ResetTime,
                    game_state::ResetResultSprites,
                    game_state::CopyPlayerNameLengths,
                    game_state::ShowResult,
                    game_state::UpdateTime,
                ];
                functions[usize::from(index)]();
            }
            MatchFn::DoGoalkeeperSprites => ball::DoGoalkeeperSprites(),
            MatchFn::SpriteWalkedOff(slot) => {
                return answered(i64::from(sprites::Sprite_WalkedOff(
                    sprite(slot),
                    std::ptr::null(),
                )));
            }
        }
        0
    };
    answered(answer)
}

/// The controls' bits (include/match_step.h `MATCH_UP`, `MATCH_DOWN`, `MATCH_LEFT`,
/// `MATCH_RIGHT`, `MATCH_FIRE`).
const CONTROLS: (u8, u8, u8, u8, u8) = (0x01, 0x02, 0x04, 0x08, 0x20);

/// A stick register's bits of right, its down's partner, left and its up's partner
/// (src/match_step.c `encodeJoy`).
const STICK_BITS: (u16, u16, u16, u16) = (1 << 1, 1 << 0, 1 << 9, 1 << 8);

/// The fire buttons' bits of `_ciaa_pra`, the first player's and the second's (active low).
const FIRE_BITS: (u8, u8) = (1 << 7, 1 << 6);

/// The stick register of `controls` (src/match_step.c `encodeJoy`).
fn encode_stick(controls: u8) -> u16 {
    let (up, down, left, right, _) = CONTROLS;
    let held = |bit: u8| controls & bit != 0;
    let (right_bit, down_bit, left_bit, up_bit) = STICK_BITS;
    let mut stick = 0;
    if held(right) {
        stick |= right_bit;
    }
    if held(right) ^ held(down) {
        stick |= down_bit;
    }
    if held(left) {
        stick |= left_bit;
    }
    if held(left) ^ held(up) {
        stick |= up_bit;
    }
    stick
}

/// The sticks' registers of the two players' `controls`, as the frame step writes them
/// (`MatchStep_ApplyInput`: the first player's on port 1).
///
/// # Safety
///
/// Plain writes of globals the lock's holder owns.
unsafe fn set_sticks(controls: [u8; 2]) {
    let fire = CONTROLS.4;
    // SAFETY: the caller's.
    unsafe {
        input::_joy1Dat = encode_stick(controls[0]);
        input::_joy0Dat = encode_stick(controls[1]);
        let mut pra = u8::MAX;
        if controls[0] & fire != 0 {
            pra &= !FIRE_BITS.0;
        }
        if controls[1] & fire != 0 {
            pra &= !FIRE_BITS.1;
        }
        input::_ciaa_pra = pra;
    }
}

/// Upstream's flag of a team the computer plays (`seq`'s byte: `0x00FF`), 0 a human's.
fn computer_flag(computer: bool) -> u16 {
    if computer { COMPUTER_TEAM } else { 0 }
}

/// The team info of code `code`: 0 null, 1 the top team's, 2 the bottom's, 3 the -1 sentinel.
fn team_pointer(code: u8) -> *mut std::ffi::c_void {
    match code {
        0 => std::ptr::null_mut(),
        1 => (&raw mut sim::_topTeamData).cast(),
        2 => (&raw mut sim::_bottomTeamData).cast(),
        _ => std::ptr::without_provenance_mut(usize::MAX),
    }
}

/// The place of the player record at address `record` in a team's game record: its team's code
/// ([`team_pointer`]'s) times 256 plus the place, -1 when it is no place of either's 16.
fn record_place(record: usize) -> i64 {
    // SAFETY: plain addresses of globals.
    let teams = unsafe {
        [
            (1, (&raw const sim::_topTeamInGame.players).addr()),
            (2, (&raw const sim::_bottomTeamInGame.players).addr()),
        ]
    };
    let size = size_of::<sim::PlayerInfo>();
    teams
        .into_iter()
        .find_map(|(code, players)| {
            let offset = record.checked_sub(players)?;
            let place = offset / size;
            let place = i64::try_from(place).ok()?;
            (offset % size == 0 && place < TEAM_PLACES)
                .then_some(i64::from(code) * TEAM_CODE_PLACES + place)
        })
        .unwrap_or(-1)
}

/// The slot of the sprite at address `found` (its first of `_teamSpritesTable`), -1 for upstream's
/// none (`0xFFFFFFFF`), -2 another address.
fn sprite_answer(found: usize) -> i64 {
    if found == NO_SPRITE {
        return -1;
    }
    (0..TABLE_SLOTS)
        // SAFETY: each slot is within the table.
        .find(|&slot| unsafe { sprite(slot) }.addr() == found)
        .map_or(-2, i64::from)
}

/// The index of the ball's destination table at address `table`
/// ([`MatchFn::BallDestTable`]'s), -1 another.
fn dest_table_answer(table: usize) -> i64 {
    let tables = [
        (&raw const possession::_kDefaultDestinations).addr(),
        (&raw const possession::_kLeftThrowInBallDestDelta).addr(),
        (&raw const possession::_kRightThrowInBallDestDelta).addr(),
        (&raw const possession::_kPenaltyBallDestDelta).addr(),
        (&raw const possession::_kUpperLeftCornerBallDestDelta).addr(),
        (&raw const possession::_kUpperRightCornerBallDestDelta).addr(),
        (&raw const possession::_kLowerLeftCornerBallDestDelta).addr(),
        (&raw const possession::_kLowerRightCornerBallDestDelta).addr(),
    ];
    tables
        .iter()
        .position(|&address| address == table)
        .and_then(|index| i64::try_from(index).ok())
        .unwrap_or(-1)
}

/// The sound function of index `index` of `SOUND_FUNCTIONS` called.
///
/// # Safety
///
/// Upstream's functions over the globals the load wrote.
unsafe fn sound(index: u8) {
    let functions: [unsafe extern "C-unwind" fn(); 24] = [
        sfx::CrowdResetMatchState,
        sfx::TurnCrowdChantsOn,
        sfx::TurnCrowdChantsOff,
        sfx::PlayCrowdChants,
        sfx::PlayEnqueuedSamples,
        sfx::PlayPenaltySample,
        sfx::PlaySample7IfNotTraining,
        sfx::PlaySample1IfNotTraining,
        sfx::PlaySample1,
        sfx::PlaySample2IfNotTraining,
        sfx::PlaySample4IfNotTraining,
        sfx::PlaySample3IfNotTraining,
        sfx::PlaySfxSample16,
        sfx::PlayGoodPassSample,
        sfx::PlayKickSample,
        sfx::PlayRefereeWhistleSample,
        sfx::PlayFoulWhistleSample,
        sfx::PlayEndGameWhistleSample,
        sfx::PlayMissGoalSample,
        sfx::PlayPenalty,
        sfx::PlayGameStateWhistleSample,
        sfx::PlayGoalReplayBottomSample,
        sfx::PlayGoalKickOffSample,
        sfx::PlayCornerKickSample,
    ];
    // SAFETY: the caller's.
    unsafe { functions[usize::from(index)]() };
}

/// The code of team info `pointer` ([`team_pointer`]'s).
fn team_code(pointer: *const std::ffi::c_void) -> u8 {
    (0..=3)
        .find(|&code| std::ptr::eq(team_pointer(code), pointer))
        .unwrap_or(u8::MAX)
}

/// [`MatchFn::Step`]: the frame stepped as netplay's step steps it.
///
/// # Safety
///
/// Upstream's calls, on globals the lock's holder owns.
unsafe fn step(inputs: [(u8, u8); 2], go_into_highlights: bool) -> i64 {
    /// A frame played and one the statistics held (`GAME_FRAME_DONE`, `GAME_FRAME_HELD`).
    const ENDED: [u32; 2] = [0, 1];
    /// A whole part's shift in 16.16.
    const WHOLE: u32 = 16;
    // SAFETY: the caller's.
    unsafe {
        let inputs = inputs.map(|(controls, key)| match_step::MatchPlayerInput { controls, key });
        match_step::MatchStep_ApplyInput(inputs.as_ptr(), -1);
        game_loop::_gFrameStepInput = 1;
        engine::reset_pause_passes();
        highlight::_goIntoHighlightsLoop = u16::from(go_into_highlights);
        highlight::_normalReplayRunning = 0;
        // The render stack empty, as the DrawSprites arm leaves it (a match's draw list never
        // is).
        sprites::_renderStackPtr = (&raw mut sprites::_renderStackBase).cast();
        sprites::_plane01RenderStackPtr = (&raw mut sprites::_plane01RenderStackBase).cast();
        sprites::_plane23RenderStackPtr = (&raw mut sprites::_plane23RenderStackBase).cast();
        let mut result = None;
        match super::halting(|| result = Some(game_loop::GameLoop_Frame())) {
            Ok(()) => {}
            Err(engine::PAUSE_HELD) => return STEP_PAUSED,
            Err(code) => panic_any(super::stubs::UpstreamPanic(code)),
        }
        let result = result.expect("the frame returned");
        if ENDED.contains(&result) {
            match_step::MatchStep_AdvanceClock();
            let whole = |raw: i32| i16::try_from(raw >> WHOLE).expect("a whole part");
            engine::SetCameraCoordinates(whole(camera::_cameraX.raw), whole(camera::_cameraY.raw));
            fade::FadeOutTick();
            fade::FadeInTick();
            sfx::_audioDbgFlagA = 0;
        }
        i64::from(result)
    }
}

/// The state saved after a call, its extra and `answer`.
fn answered(answer: i64) -> Option<(Vec<u8>, MatchExtra, i64)> {
    // SAFETY: plain reads of globals; the accessor gives the static's address.
    let (overlay_active, last_team_booked, audio_flag, opponent_page) = unsafe {
        (
            game_state::_overlayActiveFlag,
            team_code(tackle::_lastTeamBooked.cast()),
            sfx::_audioDbgFlagA,
            bench_opponent_page().cast::<u16>().read(),
        )
    };
    Some((
        sim_state::save(ALL_TIERS),
        MatchExtra {
            overlay_active,
            last_team_booked,
            audio_flag,
            opponent_page,
        },
        answer,
    ))
}
