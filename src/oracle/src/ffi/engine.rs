//! What the match engine's units reference outside the engine and the oracle does not compile:
//! the platform, rendering, audio output, input, netplay, the rigs, mods' hooks and the career's
//! globals the engine reads. A stub function does nothing and answers 0 (on the oracle's x86-64
//! and aarch64 targets, 0 in the return register is any integer's or pointer's 0, and a void
//! function's caller reads nothing); a global is zeroed, as large as upstream's.

use super::bindings::camera_c as camera;
use super::bindings::fade_c as fade;
use super::bindings::game_loop_c as game_loop;
use super::bindings::highlight_c as highlight;
use super::bindings::sfx_crowd_c as sfx;
use super::bindings::swos_amiga_data_imports_c as data;
use crate::match_call::AudioCall;

/// The highlight ring's bytes (`GOAL_RING_BYTES`, the SDL build's).
const GOAL_RING_BYTES: usize = 38_000;

/// The pitch's tiles (`PITCH_POINTER_COUNT`).
const PITCH_POINTERS: usize = 2310;

/// src/swos_amiga_data_stubs.c `_goalBase`: the highlight ring.
#[unsafe(no_mangle)]
pub(crate) static mut _goalBase: [u8; GOAL_RING_BYTES] = [0; GOAL_RING_BYTES];

/// src/pitch.c `_s_pitchFullPtrs`: the renderer's mirror of the pitch's tiles.
#[unsafe(no_mangle)]
pub(crate) static mut _s_pitchFullPtrs: [*mut u8; PITCH_POINTERS] =
    [std::ptr::null_mut(); PITCH_POINTERS];

/// A world's match rules on (`WRULE_*` bits), as a test sets them.
static mut WORLD_RULES: u32 = 0;

/// The world a match is played in, by its first season's year, none for 1996-97's game, as a
/// test sets it.
static mut WORLD: Option<u16> = None;

/// The world `world` (its first year, none for 1996-97's game) as [`WorldRules_World`] and
/// [`World_FirstYear`] answer it.
pub(crate) fn set_world(world: Option<u16>) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { WORLD = world };
}

/// Whether the match is played in a world other than 1996-97's (src/world_rules.c
/// `WorldRules_World`): the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_World() -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    i32::from(unsafe { WORLD }.is_some())
}

/// The world's first season's year (src/world.c `World_FirstYear`): the test's, 1996-97's
/// game's 1996.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_FirstYear() -> u16 {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { WORLD }.unwrap_or(GAME_FIRST_YEAR)
}

/// 1996-97's game's first year.
const GAME_FIRST_YEAR: u16 = 1996;

/// The century the season's byte counts its years from (src/world.c `World_SeasonYear`).
const CENTURY: u16 = 1900;

/// A century's years.
const CENTURY_YEARS: u16 = 100;

/// The year of the season of byte `season_playing` (src/world.c `World_SeasonYear`, which the
/// oracle does not compile): upstream's, of [`World_FirstYear`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn World_SeasonYear(season_playing: u8) -> u16 {
    let year = CENTURY + u16::from(season_playing);
    let year = if year < GAME_FIRST_YEAR {
        year + CENTURY_YEARS
    } else {
        year
    };
    year.wrapping_add(World_FirstYear())
        .wrapping_sub(GAME_FIRST_YEAR)
}

/// The camera set at (`x`, `y`) (src/display.c `SetCameraCoordinates`, which the oracle does not
/// compile): upstream's simulation half, its whole parts set, x kept within the Amiga's pan of
/// 336; the scroll's counters, render state, left alone.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SetCameraCoordinates(x: i16, y: i16) {
    /// The Amiga's pan (`0x2A0 - SCREEN_WIDTH`).
    const PAN: i16 = 336;
    /// A whole part's shift in 16.16.
    const WHOLE: u32 = 16;
    /// A fraction's bits.
    const FRACTION: u32 = 0xFFFF;
    let whole = |raw: i32, whole: i16| {
        ((u32::from(whole.cast_unsigned()) << WHOLE) | (raw.cast_unsigned() & FRACTION))
            .cast_signed()
    };
    // SAFETY: plain reads and writes of the union's whole word.
    unsafe {
        camera::_cameraX.raw = whole(camera::_cameraX.raw, x.clamp(0, PAN));
        camera::_cameraY.raw = whole(camera::_cameraY.raw, y);
    }
}

/// The pitch's file fixed up and its fans coloured (src/pitch.c `FixupAndColorPitchFile`, which
/// the oracle does not compile): its pictures' work the view's; its simulation half upstream's:
/// the camera's whole parts at the pitch's corner, the fans' sides swapped when the top team's
/// name's first byte is odd.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn FixupAndColorPitchFile() {
    /// A 16.16 value's fraction's bits.
    const FRACTION: i32 = 0xFFFF;
    // SAFETY: plain reads and writes of globals the lock's holder owns.
    unsafe {
        camera::_cameraX.raw &= FRACTION;
        camera::_cameraY.raw &= FRACTION;
        let first = super::bindings::sim_state_c::_topTeamInGame.teamName[0];
        data::_fansSidesSwapped = [u16::from(first.cast_unsigned() & 1)];
    }
}

/// The teams' colours turned into the match's sprites (src/color_sprites.c
/// `ConvertColorsAndTextSprites`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ConvertColorsAndTextSprites(
    _team1: *mut std::ffi::c_void,
    _team2: *mut std::ffi::c_void,
) {
}

/// The audio's active flag cleared after a match (src/audio.c `ClearAudioActiveFlag`): the
/// view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ClearAudioActiveFlag() {}

/// The match's sounds loaded and started (src/audio.c `EnsureSfxLoadedAndStart`): the view's,
/// nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn EnsureSfxLoadedAndStart() {}

/// The audio stopped (src/audio.c `StopAudioAndClearFlags`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn StopAudioAndClearFlags() {}

/// The mods' entries after a match (src/mod_entries.c `ModEntries_AfterMatch`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModEntries_AfterMatch() {}

/// Whether a mod's match starts at the top goal (src/mod_match.c `ModMatch_CameraTop`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_CameraTop() -> i32 {
    0
}

/// Whether a mod's match skips the replay's menu (src/mod_match.c `ModMatch_SkipReplayMenu`): no
/// mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_SkipReplayMenu() -> i32 {
    0
}

/// A netplay match's frame (src/netplay_match.c `NetplayMatch_Frame`): never reached here (no
/// netplay match).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn NetplayMatch_Frame() -> i32 {
    unreachable!("a netplay match's frame");
}

/// A live online match's outcome (src/netplay_match.c `NetplayMatch_LiveOutcome`): none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn NetplayMatch_LiveOutcome(_why: *mut *const u8) -> i32 {
    0
}

/// The quick access after a match (src/quick_access.c `QuickAccess_AfterMatch`): the view's,
/// nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn QuickAccess_AfterMatch() {}

/// The replay or exit menu after a friendly (src/menus.c `ReplayExitMenuAfterFriendly`): never
/// reached here (the whole match unwinds at its end).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayExitMenuAfterFriendly() {
    unreachable!("a match's end");
}

/// The match's recording started (src/replay_v2.c `ReplayRec_MatchStart`): the view's, nothing
/// in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayRec_MatchStart() {}

/// The match's recording ended (src/replay_v2.c `ReplayRec_MatchEnd`): the view's, nothing in
/// the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayRec_MatchEnd() {}

/// The menus' music loaded (src/audio.c `InitMenuMusic`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn InitMenuMusic() {}

/// The music stopped (src/audio.c `StopMusic`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn StopMusic() {}

/// The music played (src/audio.c `TryPlayMusic`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn TryPlayMusic() {}

/// The menu made ready to fade in (src/string_utils.c `PrepareMenuForFadeIn`): the view's,
/// nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn PrepareMenuForFadeIn() {}

/// Whether the match's shirt numbers 17 to 99 have sprites, as a test sets it.
static mut SHIRT_NUMBERS_MADE: bool = false;

/// `made` as [`ShirtNumber_Sprite`] answers it.
pub(crate) fn set_shirt_numbers_made(made: bool) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { SHIRT_NUMBERS_MADE = made };
}

/// The sprite of a shirt number in a match (src/shirt_numbers.c `ShirtNumber_Sprite`, which the
/// oracle does not compile: its sprites are the view's): upstream's, the game's for 1 to 16, the
/// made ones' for 17 to 99 when the test says they were made (`s_match.ok`), none otherwise.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ShirtNumber_Sprite(number: i8) -> i16 {
    /// The game's sprites before number 1 (`MATCH_BASE`).
    const BASE: i16 = 1073;
    /// The first number made (`s_match.first`).
    const FIRST: i8 = 17;
    /// Its sprite (`SHIRT_NUMBER_SPRITE_17`).
    const FIRST_SPRITE: i16 = 1310;
    /// The last number with a sprite.
    const LAST: i8 = 99;
    // SAFETY: a plain read of a global the lock's holder owns.
    let made = unsafe { SHIRT_NUMBERS_MADE };
    if (1..FIRST).contains(&number) {
        BASE + i16::from(number)
    } else if (FIRST..=LAST).contains(&number) && made {
        FIRST_SPRITE + i16::from(number - FIRST)
    } else {
        -1
    }
}

/// A gameplay mod's offset of the player mark (src/mod_match.c `ModMatch_MarkOffset`): no mod
/// plays in the oracle, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_MarkOffset() -> i16 {
    0
}

/// Whether `--contest-log` writes its log (src/contest_log.c `g_contestLogOn`): never in the
/// oracle.
#[unsafe(no_mangle)]
pub(crate) static mut g_contestLogOn: i32 = 0;

/// The contest log's line for a tackler down (src/contest_log.c `ContestLog_Down`): never
/// written, the log off.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ContestLog_Down(
    _team: *const std::ffi::c_void,
    _player: *const std::ffi::c_void,
    _ticks: i32,
) {
}

/// A gameplay mod's keeper's dive speed (src/mod_match.c `ModMatch_KeeperDiveSpeed`): no mod,
/// the speed unchanged.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_KeeperDiveSpeed(
    _team: *const std::ffi::c_void,
    speed: i16,
) -> i16 {
    speed
}

/// A gameplay mod's keeper's high dive (`ModMatch_KeeperHighDive`): no mod, -1 (the ball's
/// height decides).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_KeeperHighDive(
    _team: *const std::ffi::c_void,
    _ball_not_high_z: i16,
) -> i16 {
    -1
}

/// A gameplay mod's keeper played by hand (src/mod_match.c `ModMatch_ManualKeeper`): no mod,
/// -1 (the game's keeper).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_ManualKeeper(_team: *const std::ffi::c_void) -> i16 {
    -1
}

/// A gameplay mod's keeper's dive's side (`ModMatch_KeeperDiveSide`): no mod, the game's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_KeeperDiveSide(
    _team: *const std::ffi::c_void,
    direction: i16,
) -> i16 {
    direction
}

/// A gameplay mod's keeper's dive or not (`ModMatch_KeeperDive`): no mod, the game's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_KeeperDive(
    _team: *const std::ffi::c_void,
    dive: i16,
) -> i16 {
    dive
}

/// A gameplay mod's header event (src/mod_match.c `ModMatch_Header`): no mod, nothing.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_Header(_player: *const std::ffi::c_void) {}

/// Whether an online match is played, for the contest's ratings (src/netplay_match.c
/// `NetplayMatch_Enabled`): never in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn NetplayMatch_Enabled() -> i32 {
    0
}

/// An online match's CALL BENCH of a player (src/netplay_setup.c `NetplaySetup_BenchTapsOff`):
/// never asked in the oracle (no online match).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn NetplaySetup_BenchTapsOff(_player: i32) -> i32 {
    0
}

/// An online match's kits' rule (src/netplay_setup.c `NetplaySetup_KitRule`): never asked in
/// the oracle (no online match).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn NetplaySetup_KitRule() -> i32 {
    0
}

/// The contest log's lines (src/contest_log.c `ContestLog_NoRoll`, `_Roll`, `_Turn`): never
/// written, the log off.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ContestLog_NoRoll() {}

/// See [`ContestLog_NoRoll`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ContestLog_Roll() {}

/// See [`ContestLog_NoRoll`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ContestLog_Turn() {}

/// See [`ContestLog_NoRoll`] (`ContestLog_Tackle`).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ContestLog_Tackle() {}

/// See [`ContestLog_NoRoll`] (`ContestLog_TrapBefore`).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ContestLog_TrapBefore() {}

/// See [`ContestLog_NoRoll`] (`ContestLog_Trap`).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ContestLog_Trap() {}

/// A player's look noted for his drawing (src/player_looks.c `PlayerLooks_NotePlayer`): the
/// view's, nothing.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn PlayerLooks_NotePlayer(
    _player: *const std::ffi::c_void,
    _file: *const std::ffi::c_void,
) {
}

/// A gameplay mod's match without injuries (src/mod_match.c `ModMatch_NoInjuries`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_NoInjuries() -> i32 {
    0
}

/// A gameplay mod's match of straight reds (`ModMatch_StraightReds`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_StraightReds() -> i32 {
    0
}

/// A gameplay mod's match without tackles (`ModMatch_NoTackles`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_NoTackles() -> i32 {
    0
}

/// The pitch drawn (src/pitch.c `DrawChunkyPitch`): nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DrawChunkyPitch() {}

/// The platform's clock (src/platform_sdl.c `Platform_NowMs`): 0 in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Platform_NowMs() -> u64 {
    0
}

/// Whether a `.SRP` replay is loaded (src/replay_v2.c `ReplayV2_Loaded`): never in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayV2_Loaded() -> i32 {
    0
}

/// The minute a loaded `.SRP` replay's frame holds (src/replay_v2.c `ReplayV2_FrameMinute`):
/// none (no replay loaded in the oracle).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayV2_FrameMinute() -> i32 {
    -1
}

/// Two places of a team swapped, for the match's recording (src/replay_rec.c `ReplayRec_Swap`):
/// nothing recorded in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayRec_Swap(_team: i32, _first: i32, _second: i32) {}

/// The kit variants' palette entries for a pitch (src/kit_palette.c `KitPalette_PitchApplied`):
/// the view's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn KitPalette_PitchApplied() {}

/// The kit variants' palette entries for a new match (src/kit_palette.c `KitPalette_NewMatch`):
/// the view's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn KitPalette_NewMatch() {}

/// Whether the kit variants draw in palette entries of their own (src/kit_palette.c
/// `KitPalette_Active`): never in the oracle (the view's).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn KitPalette_Active() -> i32 {
    0
}

/// The keepers and the referee dressed for a match played again on a new pitch (src/clash_kits.c
/// `ClashKits_Apply`): their sprites' pixels, the view's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ClashKits_Apply(_top: *const u8, _bottom: *const u8) {}

/// The audio's calls the match made since the last match call began.
static AUDIO_CALLS: std::sync::Mutex<Vec<AudioCall>> = std::sync::Mutex::new(Vec::new());

/// An audio call recorded.
fn record(call: AudioCall) {
    AUDIO_CALLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(call);
}

/// The audio's calls recorded, oldest first, the record emptied.
pub(crate) fn audio_calls() -> Vec<AudioCall> {
    std::mem::take(
        &mut *AUDIO_CALLS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

/// A wave queued on a channel (src/audio.c `AudioChannelQueueNextWaveIfEnabled`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn AudioChannelQueueNextWaveIfEnabled(channel: u16, wave: u16) {
    record(AudioCall::Wave { channel, wave });
}

/// A preset applied (src/audio.c `AudioApplyPresetToChannels`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn AudioApplyPresetToChannels(preset: u16) {
    record(AudioCall::Preset(preset));
}

/// A channel's volume (src/audio.c `AudioSetChannelVolume`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn AudioSetChannelVolume(channel: u16, volume: u16) {
    record(AudioCall::Volume { channel, volume });
}

/// The DOS release's sound event (src/audio_dos.c `Audio_DosEvent`): recorded.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Audio_DosEvent(event: u8, arg: u16) {
    record(AudioCall::Dos { event, arg });
}

/// Whether the arcade's attract music silences the match's sounds (`_gArcadeSfxSuppressed`):
/// never in the oracle.
#[unsafe(no_mangle)]
pub(crate) static mut _gArcadeSfxSuppressed: std::ffi::c_int = 0;

/// Whether the arcade's match is played (src/arcade.c `_gArcadeMode`): never in the oracle.
#[unsafe(no_mangle)]
pub(crate) static mut _gArcadeMode: std::ffi::c_int = 0;

/// Whether the match is played online, as a test sets it.
static mut ONLINE: bool = false;

/// `online` as [`NetplayMatch_IsLive`] answers it.
pub(crate) fn set_online(online: bool) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { ONLINE = online };
}

/// Whether an online match is played (src/netplay_match.c `NetplayMatch_IsLive`): as the test
/// sets it.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn NetplayMatch_IsLive() -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    i32::from(unsafe { ONLINE })
}

/// The setting that saves each goal's highlight (`_autoSaveHighlights`, in the options the
/// oracle does not compile), as the test sets it.
#[unsafe(no_mangle)]
pub(crate) static mut _autoSaveHighlights: u16 = 0;

/// The setting that replays each goal (`_autoReplays`), as the test sets it.
#[unsafe(no_mangle)]
pub(crate) static mut _autoReplays: u16 = 0;

/// A screenshot asked for (src/platform `Platform_RequestScreenshot`: the long bench's test
/// shows a substitute's name from place 17 on): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Platform_RequestScreenshot() {}

/// A sprite blitted, queued masked (src/sprites.c `QueueMaskedSpriteBlitClipped`): the view's,
/// nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn QueueMaskedSpriteBlitClipped(
    _picture: *mut std::ffi::c_void,
    _x: i16,
    _y: i16,
) {
}

/// A saved sprite drawn (src/sprites.c `DrawSprite_entry2`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DrawSprite_entry2(
    _picture: *mut std::ffi::c_void,
    _x: i16,
    _y: i16,
) {
}

/// A sprite drawn clipped (src/sprites.c `DrawSpriteClipped`): the view's, nothing in the
/// oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DrawSpriteClipped(
    _picture: *mut std::ffi::c_void,
    _x: i16,
    _y: i16,
) {
}

/// The Amiga's sprite bands into the copper lists (src/sprites.c `RenderSpriteBandsToCopperLists`:
/// the SDL build queues none to them): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn RenderSpriteBandsToCopperLists() {}

/// The form's team while no test sets one: no team's, its number 0 included.
const BLANK_TEAM: [u8; super::stubs::TEAM_RECORD] = [0; super::stubs::TEAM_RECORD];

/// A team's player's record, less its team's header (src/teams.c `GetPlayer`): the form's team
/// of that number (the first's when both are, none's while blank), its base and the player's
/// index's records (a word's bytes); else, as upstream's, the menus' current team's when it is its number
/// (`_currentTeamNumber`: `_currentTeam`), the career club's when it is the career's
/// (`_selTeamNumber`: `_careerTeam`), another's by `GetTeamPointer` when a career test asks
/// (`stubs::CAREER_TEAMS`) or a long bench's test holds clubs; none for another team else.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn GetPlayer(team: u16, player: u16) -> *mut u8 {
    let offset = usize::from(player.wrapping_mul(PLAYER_RECORD));
    // SAFETY: plain reads of globals the lock's holder owns; the address is the C's, for it to
    // read through.
    unsafe {
        let teams = &raw mut super::match_call::FORM_TEAMS;
        for at in 0..2 {
            let record = (&raw mut (*teams)[at]).cast::<u8>();
            let number = u16::from_be_bytes([record.read(), record.add(1).read()]);
            let held = (*teams)[at] != BLANK_TEAM;
            if held && number == team {
                return record.wrapping_add(offset);
            }
        }
        let buffers = if team == super::stubs::_currentTeamNumber {
            (&raw mut super::bindings::career_team_buffers_c::_currentTeam).cast::<u8>()
        } else if team == super::stubs::_selTeamNumber {
            (&raw mut super::bindings::career_team_buffers_c::_careerTeam).cast::<u8>()
        } else if super::stubs::CAREER_TEAMS || super::stubs::bench_club_record(team).is_some() {
            super::stubs::GetTeamPointer(team).cast::<u8>()
        } else {
            return std::ptr::null_mut();
        };
        buffers.wrapping_add(offset)
    }
}

/// The words of the Amiga's custom chip's registers (`struct Custom`, 0x1C0 bytes).
const CUSTOM_WORDS: usize = 0xE0;

/// The oracle's storage of the custom chip's registers, which the code writes (a keyboard
/// interrupt masked) and nothing reads.
static mut CUSTOM: [u16; CUSTOM_WORDS] = [0; CUSTOM_WORDS];

/// The custom chip's registers (src/display.c `_custom`, the SDL build's storage): the
/// oracle's.
#[unsafe(no_mangle)]
pub(crate) static mut _custom: *mut [u16; CUSTOM_WORDS] = &raw mut CUSTOM;

/// The fades asked since the last [`take_fades`].
static FADES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The fades asked since the last call, none after it.
pub(crate) fn take_fades() -> u32 {
    FADES.swap(0, std::sync::atomic::Ordering::Relaxed)
}

/// The screen faded out and in (src/fade.c `FadeOutAndIn`): counted, and upstream's waited
/// for.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn FadeOutAndIn() {
    FADES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // SAFETY: upstream's wait, on globals the lock's holder owns.
    unsafe { fade::upstream_FadeOutAndIn() };
}

/// The screen faded in (src/fade.c `FadeIn`): upstream's waited for.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn FadeIn() {
    // SAFETY: as [`FadeOutAndIn`].
    unsafe { fade::upstream_FadeIn() };
}

/// The window closed (`_quitToDos`, which cuts a fade's wait short): never in the oracle.
#[unsafe(no_mangle)]
pub(crate) static mut _quitToDos: u16 = 0;

/// What the pause's held frame unwinds with (the oracle's code, `PA`): upstream's pause waits
/// for the keyboard inside the frame.
pub(crate) const PAUSE_HELD: u16 = 0x5041;

/// Whether the next vertical blank is the pause's own wait (`pauseSpinWaitOneTick`'s, after
/// `Platform_KeepFrameFresh`).
static PAUSE_SPIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The vertical blanks waited for in the frame since [`reset_pause_passes`].
static PAUSE_PASSES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A frame's vertical blanks counted from none.
pub(crate) fn reset_pause_passes() {
    PAUSE_PASSES.store(0, std::sync::atomic::Ordering::Relaxed);
    PAUSE_SPIN.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// The vertical blank the pause and the statistics wait on a pass at a time (src/platform_sdl.c
/// `Platform_VBlank`, its `RunInt3HandlerThrottled`): its fade ticks and the audio's flag (no
/// audio). A pass of the frame's pause after the first with no key queued (its own wait's, an
/// instant replay under way or not; another's with no replay under way) unwinds the frame
/// ([`PAUSE_HELD`]): input a frame at a time, the frame is held paused.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Platform_VBlank() -> i32 {
    // SAFETY: plain reads and writes of globals the lock's holder owns, upstream's ticks.
    unsafe {
        let passes = PAUSE_PASSES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let spin = PAUSE_SPIN.swap(false, std::sync::atomic::Ordering::Relaxed);
        let waiting = passes > 0 && data::_keyCount == [0] && (spin || replay_over());
        if game_loop::_paused != 0 && waiting {
            std::panic::panic_any(super::stubs::UpstreamPanic(PAUSE_HELD));
        }
        fade::FadeOutTick();
        fade::FadeInTick();
        sfx::_audioDbgFlagA = 0;
    }
    0
}

/// The highlights' playback a frame leaves for (src/game_loop.c `PlayHighlightsLoop`): the
/// view's; its end's flags cleared (`RestoreHighlightPointers`'), the pointers as they were.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn PlayHighlightsLoop() {
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        highlight::_goIntoHighlightsLoop = 0;
        highlight::_normalReplayRunning = 0;
    }
}

/// The mouse's cursor hidden over the pitch (src/menu_mouse.c `MenuMouse_InMatch`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn MenuMouse_InMatch() {}

/// The last frame's sprites undrawn (src/display.c `ProcessSpriteBlitQueue`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ProcessSpriteBlitQueue() {}

/// The bench's panel copied back to the screen (src/display.c `BlitterCopyPanelToScreen`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn BlitterCopyPanelToScreen() {}

/// A mod's drawing over the pitch (src/mod_hooks.c `ModHooks_PitchDrawn`): no mod, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_PitchDrawn() {}

/// The recorder's frame begun (src/replay_v2.c `ReplayRec_FrameBegin`): no recording, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayRec_FrameBegin() {}

/// The recorder's sprites captured (src/replay_v2.c `ReplayRec_CaptureSprites`): no recording, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayRec_CaptureSprites() {}

/// The recorder's frame ended (src/replay_v2.c `ReplayRec_FrameEnd`): no recording, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayRec_FrameEnd() {}

/// The arcade cabinet's in-match key (src/arcade.c `Arcade_CabinetTick`): no cabinet, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Arcade_CabinetTick() {}

/// A gameplay mod's rules each frame (src/mod_hooks.c `ModHooks_MatchStep`): no mod, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_MatchStep() {}

/// A mod's match each frame (src/mod_match.c `ModMatch_Frame`): no mod's match, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_Frame() {}

/// A mod's drawing over the match (src/mod_hooks.c `ModHooks_MatchDrawn`): no mod, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_MatchDrawn() {}

/// The volume keys' readout drawn (src/platform_sdl.c `Platform_DrawVolumes`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Platform_DrawVolumes() {}

/// Whether no instant replay is under way (`_replayState` 0): a replay's pause waits inside it.
fn replay_over() -> bool {
    // SAFETY: a plain read of a global the lock's holder owns.
    unsafe { highlight::_replayState == 0 }
}

/// The arcade's attract overlay over a replay (src/arcade.c `Arcade_DrawAttractOverlay`): no
/// cabinet, none (the replay not cut short).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Arcade_DrawAttractOverlay() -> i32 {
    0
}

/// A mod's replay frame begun (src/mod_hooks.c `ModHooks_ReplayFrameBegin`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_ReplayFrameBegin(_first: i32, _fresh: i32) {}

/// A mod's sight of a replayed sprite (src/mod_hooks.c `ModHooks_ReplaySprite`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_ReplaySprite(_image: u16, _left: i16, _top: i16) {}

/// A mod's drawing of a replayed sprite (src/mod_hooks.c `ModHooks_ReplaySpriteDraw`): no mod,
/// drawn as it is.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_ReplaySpriteDraw(
    _image: u16,
    _left: i16,
    _top: i16,
    _screen_x: i16,
    _screen_y: i16,
) -> i32 {
    0
}

/// A loaded .SRP's frame drawn (src/replay_v2.c `ReplayV2_DrawFrame`): none loaded, nothing.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayV2_DrawFrame() {}

/// Whether a loaded recording spans a widescreen (src/dos_replay_load.c
/// `_replayRecordingIsWide`): the oracle's storage, none loaded.
#[unsafe(no_mangle)]
pub(crate) static mut _replayRecordingIsWide: i32 = 0;

/// The paused frame kept on the screen (src/platform_sdl.c `Platform_KeepFrameFresh`): the
/// view's; the next vertical blank marked the pause's own wait (`pauseSpinWaitOneTick`'s).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Platform_KeepFrameFresh() {
    PAUSE_SPIN.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A wait's yield (SDL's `SDL_Delay`, a fade's wait's): nothing, the oracle's vertical blank is
/// run at once.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SDL_Delay(_ms: u32) {}

/// A fade's palettes at a level (src/fade.c `ApplyFadeStep`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ApplyFadeStep(_level: u16) {}

/// The vertical blank a fade waits on (src/platform_sdl.c `RunInt3HandlerThrottled`, its
/// `_Int3TimerHandler`): its fade ticks, every call (upstream's throttle only spaces them out);
/// the clocks left as the replay rig leaves them.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn RunInt3HandlerThrottled() {
    // SAFETY: upstream's ticks, on globals the lock's holder owns.
    unsafe {
        fade::FadeOutTick();
        fade::FadeInTick();
    }
}

/// The Jaguar sprites' shadow re-made from the pitch's grass (src/jag_graphics.c
/// `JagGfx_PitchApplied`, the view's): nothing.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn JagGfx_PitchApplied() {}

/// A mod's match's own sides (src/mod_match.c `ModMatch_Sides`): none, no mod's match running.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_Sides() {}

/// A mod's match's score and clock at the kick-off (src/mod_match.c `ModMatch_KickOff`): none,
/// no mod's match running.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_KickOff() {}

/// Whether the match's quit is confirmed first (src/esc_confirm.c `EscConfirm_Wanted`): no.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn EscConfirm_Wanted() -> i32 {
    0
}

/// The match's quit confirmed (src/esc_confirm.c `EscConfirm_Ask`): yes.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn EscConfirm_Ask() -> i32 {
    1
}

/// A team's face 3's frame offset (src/player_face3.c `Face3_FrameOffset`, the view's copy of its
/// frames): the call's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Face3_FrameOffset(team: i32) -> i16 {
    // SAFETY: a plain read of a global the lock's holder owns.
    let offsets = unsafe { super::match_call::FACE3_OFFSETS };
    usize::try_from(team)
        .ok()
        .and_then(|team| offsets.get(team).copied())
        .unwrap_or(0)
}

/// A player's record's bytes (`sizeof(PlayerFile)`).
const PLAYER_RECORD: u16 = 38;

/// A player's picture by his look (src/player_looks.c `PlayerLooks_Graphics`): no looks, his
/// own.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn PlayerLooks_Graphics(
    _sprite: *const std::ffi::c_void,
    picture: *const std::ffi::c_void,
) -> *const std::ffi::c_void {
    picture
}

/// A drawn sprite traced (src/replay_v2.c `ReplayTrace_LiveSprite`): no trace.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayTrace_LiveSprite(_ordinal: i16, _x: i16, _y: i16) {}

/// Whether a mod's match hides a sprite (src/mod_match.c `ModMatch_SpriteHidden`): no mod, no.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_SpriteHidden(_sprite: *const std::ffi::c_void) -> i32 {
    0
}

/// A mod's place of the bench on its pitch (src/mod_hooks.c `ModHooks_BenchPoint`): no mod,
/// the game's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_BenchPoint(
    _top: i32,
    _x: *mut i16,
    _y: *mut i16,
    _steps: *mut std::ffi::c_void,
) -> i32 {
    0
}

/// A mod's drawing of a sprite (src/mod_hooks.c `ModHooks_SpriteDraw`): no mod, drawn as it is.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_SpriteDraw(
    _sprite: *const std::ffi::c_void,
    _picture: *const std::ffi::c_void,
    _x: *mut i16,
    _y: *mut i16,
) -> i32 {
    0
}

/// The sprites' drawing begun for the mods (src/mod_hooks.c `ModHooks_SpritesBegin`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_SpritesBegin() {}

/// A player drawn, for the mods (src/mod_hooks.c `ModHooks_PlayerDrawn`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_PlayerDrawn(
    _sprite: *const std::ffi::c_void,
    _picture: *const std::ffi::c_void,
    _x: i16,
    _y: i16,
) {
}

/// The sprites' drawing ended for the mods (src/mod_hooks.c `ModHooks_SpritesEnd`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_SpritesEnd() {}

/// The HUD's layer (src/platform_sdl.c `Platform_HudLayerBuffer`): none in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Platform_HudLayerBuffer() -> *mut u8 {
    std::ptr::null_mut()
}

/// A HUD sprite's place on its layer marked (src/platform_sdl.c `Platform_HudLayerMark`): no
/// layer.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Platform_HudLayerMark(_x: i32, _y: i32, _width: i32, _height: i32) {
}

/// The HUD's layer cleared for a frame (src/platform_sdl.c `Platform_HudLayerReset`): no layer.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Platform_HudLayerReset() {}

/// The statistics drawn (src/statistics.c `DrawStatistics`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DrawStatistics() {}

/// A 16-pixel sprite drawn (`DrawSprite16Pixels`, the crowd's tiles): the view's, nothing in the
/// oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DrawSprite16Pixels(_sprite: u16, _x: i16, _y: i16) {}

/// A rectangle filled (src/display.c `FillRectangle`, the bench's menus' boxes): the view's,
/// nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn FillRectangle(
    _x: u16,
    _y: u16,
    _width: u16,
    _height: u16,
    _colour: u16,
) {
}

/// A menu's text drawn (src/menu_draw.c `DrawMenuText`): the view's, nothing in the oracle; its
/// end's x answered none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DrawMenuText(
    _x: u16,
    _y: u16,
    _colour: u16,
    _text: *const u8,
    _chars: *const u8,
) -> u16 {
    0
}

/// A menu's text drawn centred (`DrawMenuTextCentered`): as [`DrawMenuText`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DrawMenuTextCentered(
    _x: u16,
    _y: u16,
    _colour: u16,
    _text: *const u8,
    _chars: *const u8,
) -> u16 {
    0
}

/// A player's best skills' text (`FormTopSkillsString`, a world's bench info strip's): drawn
/// only, nothing written in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn FormTopSkillsString(_text: *mut u8, _player: *const u8) {}

/// A text formatted (src/input_text.c `PrintFormatted`, the career's and the bench info
/// strip's): drawn only, nothing written in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn PrintFormatted(
    _format: *const u8,
    _out: *mut u8,
    _n0: u16,
    _n1: u16,
    _n2: u16,
    _n3: u16,
    _n4: u16,
    _n5: u16,
    _n6: u16,
    _a: *const u8,
    _b: *const u8,
    _c: *const u8,
) {
}

/// The career players' form changes (src/career_finance_tail.c `_playerFormModifiers`, the
/// career's): the oracle's storage, none.
#[unsafe(no_mangle)]
pub(crate) static mut _playerFormModifiers: [u8; FORM_MODIFIERS] = [0; FORM_MODIFIERS];

/// The players' form changes `_playerFormModifiers` keeps.
const FORM_MODIFIERS: usize = 32;

/// A mod's pitch tiles (src/mod_hooks.c `ModHooks_PitchTiles`): no mod, none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModHooks_PitchTiles() -> *const std::ffi::c_void {
    std::ptr::null()
}

/// The screen faded out (src/fade.c `FadeOutToBlack`): upstream's waited for.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn FadeOutToBlack() {
    // SAFETY: as [`FadeOutAndIn`].
    unsafe { fade::upstream_FadeOutToBlack() };
}

/// The planes' pointers and the blitter's parameters (`UpdatePlanePtrsAndBlitParams`): the
/// view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn UpdatePlanePtrsAndBlitParams() {}

/// The front buffer mirrored (`MirrorFrontbuffer`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn MirrorFrontbuffer() {}

/// The buffers swapped (`SwapBuffersAndCameraViewState`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn SwapBuffersAndCameraViewState() {}

/// A gameplay mod's quick restarts (src/mod_match.c `ModMatch_QuickRestarts`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_QuickRestarts() -> i32 {
    0
}

/// A gameplay mod's fire pressed for a player (`ModMatch_ForcedFire`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_ForcedFire(_player: i32) -> i32 {
    0
}

/// Whether an online match's frame is being simulated again (`NetplayMatch_Resimulating`): no.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn NetplayMatch_Resimulating() -> i32 {
    0
}

/// An online match's host's switches (`NetplayMatch_HostSwitches`): none, -1.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn NetplayMatch_HostSwitches() -> i32 {
    -1
}

/// `rules` (`WRULE_*` bits) as [`WorldRules_On`] answers them.
pub(crate) fn set_world_rules(rules: u32) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { WORLD_RULES = rules };
}

/// Whether a world's match rule `rule` is on (src/world_rules.c `WorldRules_On`): the test's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn WorldRules_On(rule: i32) -> i32 {
    // SAFETY: a plain read of a global the lock's holder owns.
    let rules = unsafe { WORLD_RULES };
    u32::try_from(rule)
        .ok()
        .and_then(|rule| rules.checked_shr(rule))
        .map_or(0, |bits| i32::from(bits & 1 != 0))
}

/// A gameplay mod's event (src/mod_match.c `ModMatch_Event`): no mod plays in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_Event() {}

/// Whether the DOS release's view is played (src/dos_graphics.c `_gDosView`): the test's.
#[unsafe(no_mangle)]
pub(crate) static mut _gDosView: std::ffi::c_int = 0;

/// Sets whether the DOS release's view is played.
pub(crate) fn set_dos_view(dos_view: bool) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { _gDosView = std::ffi::c_int::from(dos_view) };
}

/// The `STOPPAGE_CLOCK_SPRITE` picture (src/stoppage.c).
const STOPPAGE_CLOCK_SPRITE: u16 = 1304;

/// The clock's picture (src/stoppage.c `Stoppage_ClockSprite`): its "+N" clock while a world's
/// added minutes show, its graphics the view's (they fit a match's clock); else `clock`.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn Stoppage_ClockSprite(clock: u16) -> u16 {
    // SAFETY: upstream's function over the globals the load wrote.
    if unsafe { super::bindings::stoppage_c::Stoppage_ClockPlus() } == 0 {
        clock
    } else {
        STOPPAGE_CLOCK_SPRITE
    }
}

/// A sprite's graphics copied into another's (src/sprites.c `CopySprite`): the view's, nothing.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn CopySprite() {}

/// A sprite's planes blitted (src/blitter.c `BlitSpritePlanar_Long_StridedDest`): the view's.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn BlitSpritePlanar_Long_StridedDest() {}

/// See [`BlitSpritePlanar_Long_StridedDest`].
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn BlitSpritePlanar_Word_StridedDest() {}

/// Whether a gameplay mod's match hides the clock (`ModMatch_HideClock`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_HideClock() -> i32 {
    0
}

/// Whether a gameplay mod's match is played (src/mod_match.c `ModMatch_Active`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_Active() -> i32 {
    0
}

/// A gameplay mod's challenge's short stoppages (src/mod_match.c `ModMatch_ShortStops`): no
/// mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_ShortStops() -> i32 {
    0
}

/// A gameplay mod's lines after the players entered (`ModMatch_PlayersEntered`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_PlayersEntered() {}

/// A gameplay mod's team taking every kick-off (`ModMatch_KickOffTeam`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_KickOffTeam() -> i16 {
    0
}

/// A gameplay mod's own break at the kick-off (`ModMatch_InitialKick`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_InitialKick() {}

/// A gameplay mod's shoot-out kick's event (`ModMatch_ShootoutKick`): no mod.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_ShootoutKick() {}

/// A gameplay mod's order of shoot-out takers (`ModMatch_ShootoutSlot`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_ShootoutSlot() -> i16 {
    0
}

/// The characters the scorers' font measures, from the space on.
pub(crate) const FONT_CHARS: usize = 224;

/// The scorers' font: each character's glyph's width from the space on, the glyphs' spacing,
/// a space's width, a row's width (`crate::match_call::MatchSetup::scorer_font`).
pub(crate) type ScorerFont = ([u16; FONT_CHARS], u16, u16, u16);

/// The scorers' font the test sets.
static mut SCORER_FONT: ScorerFont = ([0; FONT_CHARS], 0, 0, 0);

/// Sets the scorers' font.
pub(crate) fn set_scorer_font(font: ScorerFont) {
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { SCORER_FONT = font };
}

/// A text written into a sprite at `x` (src/blitter.c `Text2Sprite`): the drawing is the view's;
/// its width measured in the test's font, 1 when it does not fit the sprite's row (its width
/// unwritten), else 0 and its width through `total`.
///
/// # Safety
///
/// `text` is a NUL-terminated string; `total` is null or writable.
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C-unwind" fn Text2Sprite(
    x: u16,
    _y: u16,
    _sprite: u16,
    text: *const std::ffi::c_char,
    _chars: *const u8,
    _planes: u16,
    total: *mut u16,
) -> u16 {
    // SAFETY: a plain read of a global the lock's holder owns; the caller's string.
    let ((glyphs, spacing, space, row), text) =
        unsafe { (SCORER_FONT, std::ffi::CStr::from_ptr(text).to_bytes()) };
    let width = text.iter().fold(x, |width, &ch| {
        let glyph = match ch {
            b' ' | b'_' => space,
            _ => ch
                .checked_sub(b' ')
                .map_or(0, |index| glyphs[usize::from(index)].wrapping_add(spacing)),
        };
        width.wrapping_add(glyph)
    });
    if width > row {
        return 1;
    }
    if !total.is_null() {
        // SAFETY: the caller's.
        unsafe { total.write(width) };
    }
    0
}

/// A sprite's graphics loaded into a hardware sprite (src/display.c
/// `HWSprite_LoadFromSpriteGraphics`): the view's, nothing in the oracle.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn HWSprite_LoadFromSpriteGraphics() {}

/// Whether a gameplay mod's goal was a header (`ModMatch_WasHeader`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_WasHeader() -> i32 {
    0
}

/// A gameplay mod's player index (src/mod_match.c `ModMatch_PlayerIndex`): no mod, 0.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_PlayerIndex() -> i32 {
    0
}
