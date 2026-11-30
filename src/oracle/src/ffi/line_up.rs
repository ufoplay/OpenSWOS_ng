//! src/game_init.c `SetupPlayers` (upstream's, renamed), its menu (`ShowPlayMatchMenu`) the
//! oracle's script.

use std::collections::VecDeque;

use super::bindings::bench_subs_c as bench;
use super::bindings::career_team_buffers_c as career;
use super::bindings::game_init_c as game_init;
use super::bindings::swos_amiga_data_imports_c as data;
use super::stubs;
use crate::line_up::{LineUpSetup, LineUpWords, MenuPrompt, MenuReply};
use crate::match_call::TEAM_RECORD;

/// A team's whole record (`TeamFileEx`, `_careerTeam`'s size).
const TEAM_FILE_EX: usize = 1292;

/// A career's game (`GAME_TYPE_CAREER`).
const CAREER_GAME: u16 = 4;

/// A DIY competition's game (`GAME_TYPE_DIY`).
const DIY_GAME: u16 = 1;

unsafe extern "C" {
    /// `_exitGameFlag`.
    static mut _exitGameFlag: u16;
    /// `_careerTeamCoachOnly`.
    static mut _careerTeamCoachOnly: u16;
    /// `_twoPlayers`.
    static mut _twoPlayers: u16;
    /// `_pl1Tactics`.
    static mut _pl1Tactics: u16;
    /// `_pl2Tactics`.
    static mut _pl2Tactics: u16;
    /// `_gameCanceled`.
    static mut _gameCanceled: u16;
}

/// The sides' records not the career club's.
static mut SIDES: [[u8; TEAM_FILE_EX]; 2] = [[0; TEAM_FILE_EX]; 2];

/// The game's first side's record, as the line-up was called (its prompts' side by it).
static mut FIRST: *const u8 = std::ptr::null();

/// The menu's answers left.
static mut REPLIES: VecDeque<MenuReply> = VecDeque::new();

/// The prompts the menu was asked.
static mut PROMPTS: Vec<MenuPrompt> = Vec::new();

/// The line-up's menu (src/play_match_menu.c `ShowPlayMatchMenu`): the prompt recorded, the
/// script's next answer given (a game left sets `_exitGameFlag`; a side taken its player, the
/// career's club coached only or not).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ShowPlayMatchMenu(
    flags: i16,
    max_subs: i16,
    exclude: i16,
    first: i16,
    changes: i16,
    team1: *const u8,
    _team2: *const u8,
) -> i16 {
    // SAFETY: plain reads and writes of globals the lock's holder owns, upstream's call.
    unsafe {
        let side = usize::from(team1 != FIRST);
        let prompts = &raw mut PROMPTS;
        (*prompts).push((flags, max_subs, exclude, first, changes, side));
        let replies = &raw mut REPLIES;
        match (*replies).pop_front().expect("a scripted answer") {
            MenuReply::Left => {
                _exitGameFlag = 1;
                0
            }
            MenuReply::Taken(player, coach_only) => {
                _careerTeamCoachOnly = u16::from(coach_only);
                player.cast_signed()
            }
        }
    }
}

/// A mod's match's sides (src/mod_match.c `ModMatch_SetupPlayers`): none.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ModMatch_SetupPlayers(_team1: *mut u8, _team2: *mut u8) -> i32 {
    0
}

/// A recording's sides (src/replay_test.c `ReplayTest_SetupPlayers`): never, no recording
/// armed.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn ReplayTest_SetupPlayers(_team1: *mut u8, _team2: *mut u8) {
    unreachable!("no recording is armed");
}

/// The globals `SetupPlayers` writes set to `words`.
///
/// # Safety
///
/// Plain writes of globals the lock's holder owns.
unsafe fn write(words: &LineUpWords) {
    // SAFETY: the caller's.
    unsafe {
        let (player, coach, coaches) = words.top;
        data::_topTeamPlayerNo = [player];
        data::_topTeamCoachNo = [coach];
        data::_pl1Coach = [coaches];
        let (player, coach, coaches) = words.bottom;
        data::_bottomTeamPlayerNo = [player];
        data::_bottomTeamCoachNo = [coach];
        data::_pl2Coach = [coaches];
        _twoPlayers = words.two_players;
        [_pl1Tactics, _pl2Tactics] = words.tactics;
        [
            bench::_aiInjurySubsTeam1Allowed,
            bench::_aiInjurySubsTeam2Allowed,
        ] = words.ai_injury_subs;
        _careerTeamCoachOnly = words.coach_only;
        stubs::_isCareer = words.is_career;
        _exitGameFlag = words.exit;
        _gameCanceled = words.canceled;
        [
            game_init::_team1SelectedPlayerIndex,
            game_init::_team2SelectedPlayerIndex,
        ] = words.picked;
    }
}

/// The globals `SetupPlayers` writes.
///
/// # Safety
///
/// Plain reads of globals the lock's holder owns.
unsafe fn read() -> LineUpWords {
    // SAFETY: the caller's.
    unsafe {
        let [top_player] = data::_topTeamPlayerNo;
        let [top_coach] = data::_topTeamCoachNo;
        let [top_coaches] = data::_pl1Coach;
        let [bottom_player] = data::_bottomTeamPlayerNo;
        let [bottom_coach] = data::_bottomTeamCoachNo;
        let [bottom_coaches] = data::_pl2Coach;
        LineUpWords {
            top: (top_player, top_coach, top_coaches),
            bottom: (bottom_player, bottom_coach, bottom_coaches),
            two_players: _twoPlayers,
            tactics: [_pl1Tactics, _pl2Tactics],
            ai_injury_subs: [
                bench::_aiInjurySubsTeam1Allowed,
                bench::_aiInjurySubsTeam2Allowed,
            ],
            coach_only: _careerTeamCoachOnly,
            is_career: stubs::_isCareer,
            exit: _exitGameFlag,
            canceled: _gameCanceled,
            picked: [
                game_init::_team1SelectedPlayerIndex,
                game_init::_team2SelectedPlayerIndex,
            ],
        }
    }
}

/// `SetupPlayers` of `setup` (upstream's): the globals after, the prompts asked.
pub(crate) fn set_up_players(setup: &LineUpSetup) -> (LineUpWords, Vec<MenuPrompt>) {
    // SAFETY: plain reads and writes of globals the lock's holder owns; the records are written
    // within their buffers, upstream reads them as its team records.
    unsafe {
        let sides: [*mut u8; 2] = std::array::from_fn(|at| {
            let buffer = if setup.career_club == Some(at) {
                (&raw mut career::_careerTeam).cast::<u8>()
            } else {
                (&raw mut SIDES)
                    .cast::<[u8; TEAM_FILE_EX]>()
                    .add(at)
                    .cast::<u8>()
            };
            let record = setup.records.get(at).expect("two sides");
            buffer.copy_from_nonoverlapping(record.as_ptr(), TEAM_RECORD);
            buffer
        });
        FIRST = sides[0];
        write(&setup.before);
        stubs::_gameType = if setup.career_game {
            CAREER_GAME
        } else {
            DIY_GAME
        };
        stubs::_isNationalSelector = 0;
        stubs::_selTeamNumber = setup.sel_team_number;
        REPLIES = setup.replies.iter().copied().collect();
        PROMPTS = Vec::new();
        let (bench_size, exclude, changes, mode) = setup.params;
        game_init::upstream_SetupPlayers(
            sides[0].cast(),
            sides[1].cast(),
            bench_size,
            exclude,
            changes,
            mode,
        );
        let prompts = &raw mut PROMPTS;
        (read(), std::mem::take(&mut *prompts))
    }
}
