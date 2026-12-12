//! A friendly between two team files kicked off for the match engine with the computer on both
//! sides (src/game_init.c `InitAndPlayGame`'s game once its line-ups' menu is left:
//! `InitializeInGameTeamsAndStartGame`, `StartMatchSequence`, `GameLoop`'s start), as a headless
//! run plays one: each team's own line-up, name and tactics (as `SetupPlayers` leaves the
//! computer's sides), no kit chosen before the match, the
//! stadium's wait, the pitch's fans' tiles the state's (the pitch's picture is the view's), the
//! goalkeepers' faces as the sprites' colouring finds them at the start (src/color_sprites.c
//! `DetermineGoalieFaces`), no team's standing counting. In a world that plays the SWOS 96/97
//! Mod's rules (M8 #6b), each side's unavailable starters change places with its substitutes
//! (src/world_rules.c `WorldRules_CpuLineupsBegin`: the teams' copies, the records the caller's
//! left as they were, as `WorldRules_CpuLineupsEnd` puts them back), the computer's players are
//! booked and stoppage time added as the world's rules say. A world's long bench (M8 #6d4b:
//! src/long_bench.c `LongBench_MatchStart`, `LongBench_InitPlace`) names its substitutes and
//! changes, and seats each club's players past its 16 after its own: a club's own order is the
//! pre-match screen's (the view's), its record's line-up then its players past it without one.

use openswos_common::BugFixes;
use openswos_game_style::GameStyle;
use openswos_tac_resource::TeamTactics;
use openswos_team_resource::layout::team_at;
use openswos_team_resource::{TEAM_NAME_LEN, TeamControls};
use thiserror::Error;

use super::FixtureGame;
use super::long_bench::{WorldBench, club_seats, record_order, squad};
use openswos_match_engine::form::{FormRoll, GameTeam};
use openswos_match_engine::game_loop::{FrameError, Match, MatchSetUp};
use openswos_match_engine::input::Controls;
use openswos_match_engine::keys::KeyQueue;
use openswos_match_engine::kits::FileKits;
use openswos_match_engine::player_positioning::{TACTICS_SLOTS, TacticsTable};
use openswos_match_engine::player_sprites::{Faces, FacesError, goalie_faces};
use openswos_match_engine::rules::GAME_PLACES;
use openswos_match_engine::rules::{MatchRules, StoppageEra};
use openswos_match_engine::start::{
    Pitch, PitchFans, StartError, StartTeam, TeamsStart, set_up_teams, stadium, start_sequence,
};
use openswos_match_engine::state::{Generators, MatchState, Shape};
use openswos_match_engine::team_set_up::{LONG_BENCH_PLACES, NONE_PICKED, TeamSetUp};
use openswos_sim::{Day, MatchTeam, ModRules, PLAYER_LEN, RECORD_LEN, StatusMode, field_available};

/// The line-up's places.
const PLACES: usize = 16;

/// The vertical blanks the stadium's screen waits before the match (src/game_init.c
/// `InitializeInGameTeamsAndStartGame`'s 150, none when a mod or the no-load-pause option skips
/// it).
const STADIUM_BLANKS: u16 = 150;

/// The audio's flag while the game starts: no sample under way.
const NO_AUDIO: u8 = 0;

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
    /// The SWOS 96/97 Mod's rules the world plays (the computer's line-ups and cards).
    pub mod_rules: ModRules,
    /// The stoppage time's era, none without (the world's STOPPAGE TIME rule:
    /// `Stoppage_Wanted`, a friendly's era `Stoppage_Reset`'s).
    pub stoppage: Option<StoppageEra>,
    /// The world's long bench, none in a world without benches.
    pub long_bench: Option<FriendlyBench<'a>>,
    /// The original's bugs the match is played without.
    pub fixes: BugFixes,
}

/// A friendly's long bench: the world's bench and each club's players past its 16.
#[derive(Debug, Clone, Copy)]
pub struct FriendlyBench<'a> {
    /// The bench the world names for the friendly
    /// ([`LongBenches::match_bench`](super::long_bench::LongBenches::match_bench)).
    pub bench: WorldBench,
    /// Each club's players past its 16 a long bench seats, their indices and records
    /// (`SquadExtras_BenchPlayer`'s, in order), the game's first's first.
    pub extras: [&'a [(u16, [u8; PLAYER_LEN])]; 2],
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
    let bench = friendly
        .long_bench
        .map(|long| long.bench)
        .unwrap_or_default()
        .start(friendly.game.substitutes);
    let long_bench = bench.places.0 > GAME_PLACES;
    let mut state = MatchState::at_start(Shape {
        long_bench,
        ..Shape::default()
    });
    state.generators = friendly.generators;
    // The game played, as the menus set it before the set-up.
    state.clock.play_game = 1;
    // Each side's tactics its file's (`SetupPlayers`: `(int16_t)(int8_t)team->tactics`).
    let [top_tactics, bottom_tactics] = friendly
        .teams
        .map(|record| i16::from(record[team_at::TACTICS].cast_signed()).cast_unsigned());
    state.teams.pl1_tactics = top_tactics;
    state.teams.pl2_tactics = bottom_tactics;
    let mut rules = MatchRules {
        fixes: friendly.fixes,
        ..MatchRules::default()
    };
    friendly.game.set_up_match(&mut state, &mut rules);
    rules.max_subs = bench.changes;
    rules.bench_size = bench.named;
    rules.bench_places = bench.places;
    rules.extra_time_sub = bench.extra_time_sub;
    rules.game_length = friendly.game_length;
    (rules.auto_replays, rules.auto_save_highlights) = friendly.replays_highlights;
    rules.cpu_cards = friendly.mod_rules.cpu_cards;
    rules.stoppage = friendly.stoppage;
    let mode = StatusMode::from(rules.cards_track.cast_signed());
    let teams = friendly
        .teams
        .map(|record| fielded(record, mode, &friendly.mod_rules));
    let extras = friendly
        .long_bench
        .filter(|_| long_bench)
        .map_or([&[][..]; 2], |long| long.extras);
    let [top, bottom] = &teams;
    let mut start = TeamsStart {
        teams: [start_team(top, extras[0]), start_team(bottom, extras[1])],
        kits_chosen: false,
        set_up: TeamSetUp {
            cards_track: rules.cards_track,
            bench_size: bench.named,
            training: false,
            no_injuries_cards: false,
            equal_teams: None,
            tactics: friendly.tactics,
        },
        counted_bench: bench.counted,
        value_mode: StatusMode::Injuries,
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

/// `record` the computer's, its unavailable starters changed places with its substitutes by
/// card mode `mode` where `rules` keep a computer club's statuses ([`field_available`]).
fn fielded(record: &[u8; RECORD_LEN], mode: StatusMode, rules: &ModRules) -> [u8; RECORD_LEN] {
    let mut record = *record;
    record[team_at::CONTROLS] = TeamControls::Computer.into();
    let mut file = MatchTeam::selected(&record);
    if field_available(&mut file, mode, rules).is_some() {
        record.copy_from_slice(file.image());
    }
    record
}

/// What the team of `record` brings to a friendly: its record, its own line-up and name, nobody
/// picked, its file's kits; with players past its 16 (`extras`: a long bench's), its squad, a
/// long bench's seats past the 16 its line-up then they.
fn start_team(record: &[u8; RECORD_LEN], extras: &[(u16, [u8; PLAYER_LEN])]) -> StartTeam {
    let record = *record;
    let mut order = [0; PLACES];
    order.copy_from_slice(&record[team_at::LINE_UP..team_at::LINE_UP + PLACES]);
    let mut name = [0; TEAM_NAME_LEN];
    name.copy_from_slice(&record[team_at::NAME..team_at::NAME + TEAM_NAME_LEN]);
    let (file, bench) = if extras.is_empty() {
        (MatchTeam::selected(&record), [None; LONG_BENCH_PLACES])
    } else {
        let file = squad(&record, extras);
        let bench = club_seats(&file, &record_order(&order, extras));
        (file, bench)
    };
    StartTeam {
        file,
        squad: None,
        order,
        picked: [NONE_PICKED; 2],
        name,
        training_own: false,
        bench,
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
    use crate::{friendly_game, play_within, played_result};
    use openswos_match_engine::bench::place_player;
    use openswos_match_engine::input::PlayerInput;
    use openswos_match_engine::portable::TeamSide;
    use openswos_match_engine::rules::PitchSurface;
    use openswos_match_engine::start::PitchChoice;
    use openswos_world::data::{CpuTactics, PresetTactics};
    use openswos_world::fixture::tactics;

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
            .session_table(Release::Amiga, CpuTactics::Normal, BugFixes::default())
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
            mod_rules: ModRules::NONE,
            stoppage: None,
            long_bench: None,
            fixes: BugFixes::default(),
        }
    }

    #[test]
    fn a_world_s_long_bench_seats_a_club_s_players_past_its_16() {
        let teams = clubs();
        let tactics = session_table();
        let mut extra = [0; PLAYER_LEN];
        extra[3..8].copy_from_slice(b"EXTRA");
        let extras = [(17, extra)];
        let long = Friendly {
            long_bench: Some(FriendlyBench {
                bench: WorldBench {
                    named: 7,
                    extra_time_sub: true,
                },
                extras: [&extras, &[]],
            }),
            ..friendly(&teams, &tactics)
        };
        let (game, _) = kick_off_friendly(&long).expect("kicked off");
        let rules = &game.set_up.rules;
        assert_eq!(
            (rules.max_subs, rules.bench_size, rules.bench_places.0),
            (5, 7, 18)
        );
        assert!(rules.extra_time_sub);
        let seat = |side, place| place_player(&game.state, side, place).expect("a place");
        let first = seat(TeamSide::Top, 16);
        assert_eq!(first.player_index, 17);
        assert_eq!(first.full_name.text_bytes(), b"EXTRA");
        assert_eq!(seat(TeamSide::Top, 17).skip, 1, "an empty seat");
        assert_eq!(seat(TeamSide::Bottom, 16).skip, 1, "none past its 16");
        // A short bench: the game's places.
        let short = Friendly {
            long_bench: Some(FriendlyBench {
                bench: WorldBench {
                    named: 3,
                    extra_time_sub: true,
                },
                extras: [&extras, &[]],
            }),
            ..friendly(&teams, &tactics)
        };
        let (game, _) = kick_off_friendly(&short).expect("kicked off");
        let rules = &game.set_up.rules;
        assert_eq!(
            (rules.max_subs, rules.bench_size, rules.bench_places.0),
            (3, 3, 16)
        );
        assert!(game.state.long_bench.is_none());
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

    /// A status that keeps a player out by card mode 0: a moderate injury.
    const INJURED: u8 = 0x0C;

    /// A line-up place's bits that name its record.
    const RECORD_BITS: u8 = 0x0F;

    /// A world's friendly's stoppage era (World 2026-27's `kEra1996`).
    const ERA: StoppageEra = StoppageEra {
        caps: [2, 3, 1],
        base: 1,
        dead_ball_ticks: 0,
    };

    #[test]
    fn a_world_s_rules_field_the_computer_s_available_players_and_book_them() {
        let teams = clubs();
        let tactics = session_table();
        let mut injured = teams;
        let mut first = MatchTeam::selected(&injured[0]);
        let starter = usize::from(first.player_number(1) & RECORD_BITS);
        first.set_cards_injuries(starter, INJURED);
        injured[0].copy_from_slice(first.image());
        let all = ModRules {
            stoppage: true,
            cpu_cards: true,
            cpu_injuries: true,
            keeper_injuries: true,
        };
        let number = |record: &[u8; RECORD_LEN]| MatchTeam::selected(record).player_number(1);
        assert_ne!(
            number(&fielded(&injured[0], StatusMode::Injuries, &all)),
            number(&injured[0]),
            "the injured out"
        );
        assert_eq!(
            number(&fielded(&injured[0], StatusMode::Injuries, &ModRules::NONE)),
            number(&injured[0]),
            "no rules: he plays"
        );
        let world = Friendly {
            mod_rules: all,
            stoppage: Some(ERA),
            ..friendly(&injured, &tactics)
        };
        let (game, _) = kick_off_friendly(&world).expect("kicked off");
        assert!(game.set_up.rules.cpu_cards);
        assert_eq!(game.set_up.rules.stoppage, Some(ERA));
        let (game, _) = kick_off_friendly(&friendly(&injured, &tactics)).expect("kicked off");
        assert!(!game.set_up.rules.cpu_cards);
        assert_eq!(game.set_up.rules.stoppage, None);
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

    #[test]
    fn a_friendly_is_played_without_the_bugs_it_is_told() {
        let teams = clubs();
        let tactics = session_table();
        for fixes in [
            BugFixes::default(),
            BugFixes::UPSTREAM_RIGS,
            BugFixes::empty(),
        ] {
            let told = Friendly {
                fixes,
                ..friendly(&teams, &tactics)
            };
            let (game, _) = kick_off_friendly(&told).expect("kicked off");
            assert_eq!(game.set_up.rules.fixes, fixes);
        }
    }
}
