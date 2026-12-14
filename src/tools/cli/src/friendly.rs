//! A match on the CLI (docs/PLAN.md M8 #5d): a friendly between two clubs played by the match
//! engine with the computer on both sides (core's [`kick_off_friendly`], upstream's
//! `InitAndPlayGame` past its line-ups' menu), no stick moved, to its end; its result reported,
//! its highlights kept as upstream saves them (`SaveJson_WriteHighlights`).

use std::fmt::Write as _;
use std::path::Path;

use openswos_common::Exporter;
use openswos_core::career::options::GameOptions;
use openswos_core::competition::results::Played;
use openswos_core::data::CpuTactics;
use openswos_core::match_engine::input::PlayerInput;
use openswos_core::match_engine::rules::PitchSurface;
use openswos_core::match_engine::state::Generators;
use openswos_core::played::friendly::{Friendly, kick_off_friendly};
use openswos_core::played::highlights::highlights;
use openswos_core::played::{friendly_game, play_within, played_result};
use openswos_core::sim::{Day, GameType, ModRules, RECORD_LEN};
use openswos_game_style::GameStyle;
use openswos_hil_resource::{JsonHilFile, JsonHilFormat};
use openswos_rng::Generator;

use crate::error::CliError;
use crate::game::{Game, team_name};

/// A friendly's name (upstream `_aFriendly_1`, the game's English text,
/// src/swos_amiga_strings.c), and its round's (`_gameRound` 0: none).
const FRIENDLY: (&[u8], &[u8]) = (b"FRIENDLY", b"");

/// The most frames a match takes: past the longest game's (ten minutes), its extra time and
/// shoot-out at the DOS release's 70 frames a second. No match of the game's clubs is known to
/// pass them: the original's bugs that leave one without an end are fixed (docs/PLAN.md §5.5).
const MOST_FRAMES: usize = 400_000;

/// A friendly's pitch's globals when chosen by the season (`_pitchTypeOrSeason` 1).
const BY_SEASON: u16 = 1;

/// A friendly's pitch type drawn by the standard odds (`_friendlyPitchType` below 0).
const DRAWN: i16 = -1;

/// The pitch a friendly is played on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendlyPitch {
    /// Drawn by the standard odds.
    Drawn,
    /// A surface chosen.
    Surface(PitchSurface),
    /// Drawn by a month's odds (0 January to 11).
    Month(u16),
}

impl FriendlyPitch {
    /// The pitch's globals (`_pitchTypeOrSeason`, `_friendlySeason`, `_friendlyPitchType`).
    fn globals(self) -> (u16, u16, i16) {
        match self {
            Self::Drawn => (0, 0, DRAWN),
            Self::Surface(surface) => (
                0,
                0,
                i16::try_from(surface.index()).expect("seven surfaces"),
            ),
            Self::Month(month) => (BY_SEASON, month, 0),
        }
    }
}

/// How a friendly is played.
#[derive(Debug, Clone)]
pub struct MatchOptions {
    /// Each club's country and name (or its start), the game's first's first.
    pub teams: [(String, String); 2],
    /// The pitch.
    pub pitch: FriendlyPitch,
    /// The substitutes a side may make, and its bench (`_minSubstitutes`, `_maxSubstitutes`).
    pub substitutes: (u16, u16),
    /// The session's seed (`_randomSeed`), which also seeds the match's first generator (its
    /// counter its high byte, its key's index its low byte, as `Randomize2` seeds one).
    pub seed: u16,
    /// The game style.
    pub style: &'static dyn GameStyle,
    /// The game's options: its length, the goals' replays and highlights.
    pub game: GameOptions,
    /// The SWOS 96/97 Mod's rules the world plays (the computer's line-ups and cards, the
    /// stoppage time).
    pub mod_rules: ModRules,
    /// The built-in formations the teams play: the game's own or SWOS 2020's improved set
    /// (upstream's `[gameplay] cpu_tactics`, a match off line).
    pub cpu_tactics: CpuTactics,
}

/// A friendly played.
#[derive(Debug, Clone)]
pub struct MatchPlayed {
    /// The teams' names, the game's first's first.
    pub names: [String; 2],
    /// The result; none when the game was cancelled.
    pub result: Option<Played>,
    /// The frames played.
    pub frames: usize,
    /// The highlights, as upstream saves them.
    pub highlights: JsonHilFile,
}

/// The friendly `options` asks for, of `game`'s clubs, played.
///
/// # Errors
///
/// A [`CliError`]: a club not found, the match not kicked off or a frame not played as
/// upstream's, a match that never ends.
pub fn play_match(game: &Game, options: &MatchOptions) -> Result<MatchPlayed, CliError> {
    let [first, second] = &options.teams;
    let records = [
        game.team(&first.0, &first.1)?,
        game.team(&second.0, &second.1)?,
    ];
    let tactics = game.data.tactics().session_table(
        options.style.formations(),
        options.cpu_tactics,
        game.fixes,
    );
    let fixture = friendly_game(options.pitch.globals(), options.substitutes)?;
    let [top, bottom] = &records;
    let friendly = Friendly {
        teams: [top, bottom],
        game: fixture,
        game_length: options.game.game_length,
        replays_highlights: (options.game.auto_replays, options.game.auto_save_highlights),
        individual_faces: true,
        tactics: &tactics,
        style: options.style,
        generators: generators(options.seed),
        day: (
            Day {
                season: 0,
                seed: 0,
                phase: 0,
            },
            options.seed,
        ),
        mod_rules: options.mod_rules,
        stoppage: game
            .data
            .world()
            .stoppage(&options.mod_rules, GameType::NoCompetition, false),
        // A world's long bench is the session's (M8 #6l).
        long_bench: None,
        fixes: game.fixes,
    };
    let (mut played, pitch) = kick_off_friendly(&friendly)?;
    let frames = play_within(&mut played, |_| [PlayerInput::default(); 2], MOST_FRAMES)?
        .ok_or(CliError::EndlessMatch(MOST_FRAMES))?;
    let (_, bench) = options.substitutes;
    let kept = highlights(
        &played.state,
        (&played.scenes, played.style),
        FRIENDLY,
        (pitch, bench),
    );
    Ok(MatchPlayed {
        names: records.map(|record| name_of(&record)),
        result: played_result(&played.state),
        frames,
        highlights: kept,
    })
}

/// The generators a match of seed `seed` starts from: the first's counter its high byte, its
/// key's index its low byte (as `Randomize2` seeds one); the second's the game's as it starts.
fn generators(seed: u16) -> Generators {
    let [high, low] = seed.to_be_bytes();
    Generators {
        primary: Generator::new(high, low),
        secondary: Generator::default(),
    }
}

/// A team record's name.
fn name_of(record: &[u8; RECORD_LEN]) -> String {
    String::from_utf8_lossy(&team_name(record)).into_owned()
}

/// The match of the teams `names` and its `result`, as text: its score (extra time's and the
/// shoot-out's after), or its cancellation.
#[must_use]
pub fn match_report(names: &[String; 2], result: Option<Played>) -> String {
    let [home, away] = names;
    let Some(result) = result else {
        return format!("{home} - {away}: cancelled\n");
    };
    let normal = result.normal_time;
    let mut text = format!("{home} {}-{} {away}", normal.home, normal.away);
    if let Some(extra) = result.extra_time {
        let _ = write!(text, ", extra time {}-{}", extra.home, extra.away);
    }
    if let Some(penalties) = result.penalties {
        let _ = write!(text, ", penalties {}-{}", penalties.home, penalties.away);
    }
    text.push('\n');
    text
}

/// The highlights of `played` written to `path`, as upstream saves them.
///
/// # Errors
///
/// [`CliError::Highlights`] when they do not encode; [`CliError::Write`] when the file cannot be
/// written.
pub fn write_highlights(played: &MatchPlayed, path: &Path) -> Result<(), CliError> {
    let bytes = JsonHilFormat::export(&played.highlights)?;
    std::fs::write(path, bytes).map_err(|source| CliError::Write {
        path: path.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use openswos_core::competition::table::Score;

    use super::*;

    /// A month's index.
    const MARCH: u16 = 2;

    /// A level score.
    const LEVEL: Score = Score { home: 1, away: 1 };

    /// No goal.
    const NIL: Score = Score { home: 0, away: 0 };

    /// A shoot-out the home side won.
    const SHOOT_OUT: Score = Score { home: 4, away: 3 };

    #[test]
    fn a_friendly_s_pitch_is_the_globals_the_menus_set() {
        assert_eq!(FriendlyPitch::Drawn.globals(), (0, 0, DRAWN));
        let hard = PitchSurface::Hard;
        let index = i16::try_from(hard.index()).expect("a surface");
        assert_eq!(FriendlyPitch::Surface(hard).globals(), (0, 0, index));
        assert_eq!(FriendlyPitch::Month(MARCH).globals(), (BY_SEASON, MARCH, 0));
    }

    /// A seed, its high byte and its low byte.
    const SEED: (u16, u8, u8) = (0x1996, 0x19, 0x96);

    #[test]
    fn a_match_s_first_generator_is_its_seed_s() {
        let (seed, high, low) = SEED;
        let started = generators(seed);
        assert_eq!(started.primary, Generator::new(high, low));
        assert_eq!(started.secondary, Generator::default());
    }

    #[test]
    fn a_report_is_the_score_then_extra_time_s_and_the_shoot_out_s() {
        let names = ["ARSENAL".to_owned(), "CHELSEA".to_owned()];
        let normal = Played {
            normal_time: LEVEL,
            extra_time: None,
            penalties: None,
        };
        assert_eq!(match_report(&names, Some(normal)), "ARSENAL 1-1 CHELSEA\n");
        let shoot_out = Played {
            normal_time: LEVEL,
            extra_time: Some(NIL),
            penalties: Some(SHOOT_OUT),
        };
        assert_eq!(
            match_report(&names, Some(shoot_out)),
            "ARSENAL 1-1 CHELSEA, extra time 0-0, penalties 4-3\n"
        );
        assert_eq!(match_report(&names, None), "ARSENAL - CHELSEA: cancelled\n");
    }
}
