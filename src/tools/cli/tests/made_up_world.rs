//! Careers on the committed World 1996-97 package (`data/worlds/1996-97/`) with made-up clubs:
//! no game data is needed, so these run everywhere. What a season does is checked against
//! upstream by the oracle and by the golden careers; here whole seasons, the world's competitions
//! and a friendly are played through, the same each time, and as far whether a career is saved
//! between its seasons or not.

use std::collections::BTreeMap;

use openswos_career_params_json_resource::{CareerParamsDocument, Member, UnsignedKnob};
use openswos_cli::career::{Career, CareerOptions, CareerStart, Ending, Said, play};
use openswos_cli::friendly::{FriendlyPitch, MatchOptions, play_match};
use openswos_cli::game::Game;
use openswos_cli::manager::Manager;
use openswos_cli::report::report;
use openswos_cli::save::{read_save, save_bytes, write_save};
use openswos_cli::season::{Outcome, SeasonOptions, play_season};
use openswos_common::json::TrailingNewline;
use openswos_common::{BugFixes, Importer, TeamFileNumber, TeamId};
use openswos_core::World;
use openswos_core::career::chairman::ChairmanMessage;
use openswos_core::career::options::GameOptions;
use openswos_core::career::params::CareerParams;
use openswos_core::career::world_components::CareerSettings;
use openswos_core::data::CpuTactics;
use openswos_core::match_engine::rules::PitchSurface;
use openswos_core::world::CompetitionRef;
use openswos_game_style::{Amiga50Hz, Release};
use openswos_poolplyr_resource::{PoolFile, PoolPlayer};
use openswos_team_json_resource::{
    EntryIds, TeamJsonDocument, TeamJsonFile, WORLD_1996_97_TAG, WORLD_PACKAGE_INDENT,
    WORLD_PACKAGE_NON_ASCII, WORLD_PACKAGE_TRAILING_NEWLINE,
};
use openswos_team_resource::{Team, TeamFile, TeamFileFormat};
use openswos_test_utils::{tactics_path, world_1996_97_path};
use openswos_tmd_resource::TmdFile;
use openswos_world_package_resource::{PackageFiles, WorldPackage};

/// The package's `WORLD.ini`, which the repository does not hold (its fingerprint covers the
/// real clubs; it is not checked here).
const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

/// The game's clock the careers run on.
const TICK: u16 = 0x1996;

/// The managers' country.
const ENGLAND: u8 = 8;

/// The clubs of the file whose global numbers are the last.
const LAST_FILE_CLUBS: usize = 8;

/// The players of the transfer pool, as the game's has.
const POOL_PLAYERS: usize = 900;

/// A squad's positions, in squad order: goalkeeper 0, the defenders 1 to 3, the midfielders 4 to
/// 6, the attacker 7.
const POSITIONS: [u8; 16] = [0, 1, 2, 3, 3, 4, 5, 6, 6, 7, 7, 0, 3, 6, 7, 1];

/// A made-up squad's record: club `ordinal` of file `file`, of its league's division `division`,
/// its players of nationality `nationality`: the better the division, the better its players, its
/// first clubs' the best.
fn club_record(file: u8, ordinal: usize, division: usize, nationality: u8) -> Vec<u8> {
    let ordinal = u8::try_from(ordinal).expect("a file's clubs fit a byte");
    let division = u8::try_from(division).expect("a few divisions");
    let best = 7 - division.min(4) - ordinal % 20 / 7;
    let mut record = vec![file, ordinal, 0, ordinal, 0];
    let field = |text: String, length: usize, record: &mut Vec<u8>| {
        let end = record.len() + length;
        record.extend(text.bytes());
        assert!(record.len() < end, "{text} is too long");
        record.resize(end, 0);
    };
    field(format!("CLUB {file} {ordinal}"), 17, &mut record);
    // No own goals nor match flags, tactics 4-4-2, the division, both kits.
    record.extend([0, 0, 0, division, 0, 1, 2, 3, 4, 1, 5, 6, 7, 8]);
    field(format!("COACH {file} {ordinal}"), 23, &mut record);
    record.push(0);
    record.extend(0..16);
    for (at, position) in (0_u8..).zip(POSITIONS) {
        record.extend([nationality, 0, at + 1]);
        field(format!("P {file} {ordinal} {at}"), 23, &mut record);
        record.extend([position << 5, 0]);
        let skill = best - (ordinal + at) % 2;
        record.extend([skill * 0x11; 4]);
        record.push(skill * 4 + (ordinal + at) % 5);
        record.extend([0; 5]);
    }
    record
}

/// The clubs of each division of country `country`'s league in `world`, the top's first; none
/// for a country of no league.
fn divisions(world: &World, country: TeamFileNumber) -> Vec<usize> {
    world
        .leagues()
        .iter()
        .find(|league| league.record.comp.team_number.byte() == country.0)
        .map(|league| {
            league
                .record
                .divisions
                .iter()
                .map(|division| usize::from(division.teams.byte()))
                .collect()
        })
        .unwrap_or_default()
}

/// The clubs of file `file` in `world`: as many as its global numbers leave room for before the
/// next file's, as the game's has.
fn club_count(world: &World, file: TeamFileNumber) -> usize {
    let numbering = world.team_numbering();
    let base = numbering.base(file);
    (file.0..=u8::MAX)
        .map(|later| numbering.base(TeamFileNumber(later)))
        .find(|&next| next > base)
        .map_or(LAST_FILE_CLUBS, |next| usize::from(next - base))
}

/// Country `country`'s made-up clubs: its league's, the top division's first, then those
/// outside it.
fn clubs(world: &World, country: TeamFileNumber) -> TeamFile {
    let divisions = divisions(world, country);
    let outside = divisions.len();
    let places: Vec<usize> = divisions
        .iter()
        .enumerate()
        .flat_map(|(division, &clubs)| std::iter::repeat_n(division, clubs))
        .collect();
    let count = club_count(world, country);
    let nationality = world
        .national_teams()
        .into_iter()
        .flat_map(|teams| teams.records())
        .find(|record| record.club_file == Some(country))
        .map_or(0, |record| record.nationality.0);
    let mut file = u16::try_from(count)
        .expect("a file's clubs")
        .to_be_bytes()
        .to_vec();
    for ordinal in 0..count {
        let division = places.get(ordinal).copied().unwrap_or(outside);
        file.extend(club_record(country.0, ordinal, division, nationality));
    }
    TeamFileFormat::import(&file).expect("the made-up clubs read")
}

/// `clubs` as the package holds them.
fn document(clubs: &TeamFile) -> TeamJsonDocument {
    let ids = |team: &Team| EntryIds::derived(WORLD_1996_97_TAG, team);
    TeamJsonDocument {
        file: TeamJsonFile::from_team_file(clubs, None, ids),
        indent: WORLD_PACKAGE_INDENT,
        non_ascii: WORLD_PACKAGE_NON_ASCII,
        trailing_newline: WORLD_PACKAGE_TRAILING_NEWLINE,
    }
}

/// The first season's clubs of each of `world`'s European cups, by its file: those its
/// competition lists, of the clubs `made`.
fn first_season(world: &World, made: &[Team]) -> BTreeMap<String, TmdFile> {
    let files = world.first_season_files().expect("its first season's");
    files
        .iter()
        .map(|first| {
            let seeds = match world.competition(&first.cup) {
                Some(CompetitionRef::Cup(cup)) => &world.cup(cup).seeds,
                Some(CompetitionRef::Tournament(tournament)) => &world.tournament(tournament).seeds,
                Some(CompetitionRef::League(_) | CompetitionRef::Playoff(_)) | None => {
                    panic!("{} is no cup", first.cup.as_str())
                }
            };
            let club = |id: &TeamId| made.iter().find(|team| team.id == *id).cloned();
            let teams = seeds
                .iter()
                .map(|id| club(id).expect("a club made up"))
                .collect();
            (first.file.clone(), TmdFile { teams })
        })
        .collect()
}

/// World 1996-97 with made-up clubs as the game is played: the original's bugs fixed.
fn game() -> Game {
    game_of(BugFixes::default())
}

/// World 1996-97 with made-up clubs, and a pool of the players of its clubs outside the leagues,
/// without the original's bugs `fixes`.
fn game_of(fixes: BugFixes) -> Game {
    let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    files
        .insert("WORLD.ini", WORLD_INI.as_bytes().to_vec())
        .expect("a safe path");
    let mut package = WorldPackage::from_files(&files)
        .expect("the package opens")
        .package;
    let world = World::from_package(&package).expect("the world");
    let mut teams = BTreeMap::new();
    let mut pool = Vec::new();
    let mut made = Vec::new();
    for country in world.countries().iter() {
        let Some(roster) = &country.roster else {
            continue;
        };
        let clubs = clubs(&world, country.number);
        if let Some(last) = clubs.teams.last() {
            pool.extend(
                (0_u8..)
                    .zip(&last.players)
                    .map(|(player_ordinal, player)| PoolPlayer {
                        team: last.id,
                        player_ordinal,
                        team_name: last.name,
                        player: *player,
                    }),
            );
        }
        teams.insert(roster.clone(), document(&clubs));
        made.extend(clubs.teams);
    }
    pool.truncate(POOL_PLAYERS);
    assert_eq!(pool.len(), POOL_PLAYERS, "enough clubs outside the leagues");
    package.first_season = first_season(&world, &made);
    package.teams = teams;
    package.pool = Some(PoolFile { players: pool });
    Game::of_package(&package, &tactics_path(), fixes).expect("the made-up world opens")
}

/// A career of `seasons` seasons beginning at `start`.
fn options(game: &Game, start: CareerStart, seasons: usize) -> CareerOptions {
    let world = game.data.world();
    CareerOptions {
        start,
        seasons,
        tick: TICK,
        formations: Release::Amiga,
        manager: Manager::of_country(ENGLAND),
        game: GameOptions::default(),
        mod_rules: world.mod_rules(&[]).expect("no setting changed"),
        settings: CareerSettings::of_world(world),
        exact: true,
        national_job: false,
    }
}

/// The first English club's number: the Premier League's.
const CLUB: u16 = 0x0800;

/// The seasons played straight on.
const SEASONS: usize = 3;

/// An English club whose manager is offered a national team's job and still has it at the end
/// of every season after, and the seasons played with him.
const COACH_CLUB: u16 = 0x0807;

/// See [`COACH_CLUB`].
const COACH_SEASONS: usize = 6;

/// A friendly's substitutes a side may make, and its bench.
const SUBSTITUTES: (u16, u16) = (2, 5);

/// `career`'s save.
fn saved(career: &mut Career, game: &Game) -> Vec<u8> {
    save_bytes(career.saving(), game).expect("the save")
}

#[test]
fn a_career_is_played_for_seasons_alike_each_time_and_reported() {
    let game = game();
    let options = options(&game, CareerStart::New(CLUB), SEASONS);
    let mut career = play(&game, &options).expect("the seasons played");
    assert_eq!(career.ending, Ending::Seasons);
    assert_eq!(career.seasons, SEASONS);
    let text = report(&career, game.data.world().first_year());
    assert!(text.starts_with("1996-97  "), "{text}");
    for season in ["\n1997-98  ", "\n1998-99  "] {
        assert!(text.contains(season), "{text}");
    }
    let mut again = play(&game, &options).expect("the seasons played again");
    assert_eq!(saved(&mut again, &game), saved(&mut career, &game));
}

/// The career `options` asks for played straight on, and again saved and loaded after its first
/// `before` seasons: both saves the same at its end.
fn saved_or_not(game: &Game, options: &CareerOptions, before: usize) -> Career {
    let mut straight = play(game, options).expect("the seasons played");
    let first = CareerOptions {
        seasons: before,
        ..options.clone()
    };
    let mut first = play(game, &first).expect("the first seasons played");
    // The golden coach's offer (`national_job`) is the test's, in no save: one not made yet, or
    // whose job he has left, is made anew after a load.
    let job = |career: &Career| career.state.scalars.is_national_selector;
    assert_eq!(job(&first), job(&straight), "the job at the save and after");
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("CAREER.json");
    write_save(&mut first, game, &path).expect("the save written");
    let save = read_save(game, &path).expect("the save read");
    let rest = CareerOptions {
        start: CareerStart::Load(Box::new(save)),
        seasons: options.seasons - before,
        ..options.clone()
    };
    let mut resumed = play(game, &rest).expect("the next seasons played");
    assert!(
        saved(&mut resumed, game) == saved(&mut straight, game),
        "the loaded career's save is not the straight one's"
    );
    straight
}

#[test]
fn a_career_saved_between_its_seasons_plays_on_as_it_would_have() {
    let game = game();
    let options = options(&game, CareerStart::New(CLUB), SEASONS);
    let career = saved_or_not(&game, &options, 1);
    assert_eq!(career.seasons, SEASONS);
}

#[test]
fn a_career_of_one_season_retires_its_manager_unless_the_run_ends_there() {
    let mut game = game();
    let one_season = CareerParamsDocument {
        members: vec![Member::Unsigned(UnsignedKnob::NumSeasons, 1)],
        trailing_newline: TrailingNewline::Absent,
    };
    game.params = CareerParams::of(Some(&one_season));
    let retired = |said: &Said| matches!(said.message, ChairmanMessage::Retirement { .. });
    // More seasons asked than the career has: CONTINUE CAREER at its last hub retires him.
    let career = play(&game, &options(&game, CareerStart::New(CLUB), 2)).expect("played");
    assert_eq!(career.ending, Ending::Retired);
    assert_eq!(career.seasons, 1);
    assert!(career.said.last().is_some_and(retired), "{:?}", career.said);
    // As many as it has: done at that hub, as upstream's autopilot is, before he retires.
    let career = play(&game, &options(&game, CareerStart::New(CLUB), 1)).expect("played");
    assert_eq!(career.ending, Ending::Seasons);
    assert_eq!(career.seasons, 1);
    assert!(!career.said.iter().any(retired), "{:?}", career.said);
}

#[test]
fn a_season_is_played_in_every_country() {
    let game = game();
    let world = game.data.world();
    for country in world.countries().iter() {
        let divisions = divisions(world, country.number);
        let Some((&top, _)) = divisions.split_first() else {
            continue;
        };
        // The top division's last club: one that a season may relegate.
        let ordinal = u8::try_from(top - 1).expect("a division's clubs");
        let club = u16::from_be_bytes([country.number.0, ordinal]);
        let career = play(&game, &options(&game, CareerStart::New(club), 1))
            .unwrap_or_else(|error| panic!("{}: {error}", country.name));
        assert_eq!(career.seasons, 1, "{}", country.name);
        assert_eq!(career.country, Some(country.number.0), "{}", country.name);
    }
}

#[test]
fn a_national_team_s_coach_plays_on_from_his_save() {
    let game = game();
    let options = CareerOptions {
        national_job: true,
        ..options(&game, CareerStart::New(COACH_CLUB), COACH_SEASONS)
    };
    let career = saved_or_not(&game, &options, COACH_SEASONS - 1);
    assert_ne!(career.state.scalars.is_national_selector, 0);
    let greeted = |said: &Said| said.message == ChairmanMessage::Greeting { national: true };
    assert!(career.said.iter().any(greeted), "{:?}", career.said);
}

/// Competition `id`'s (a league's division `division`) played through.
fn season(game: &Game, id: &str, division: usize) -> Outcome {
    let options = SeasonOptions {
        competition: id.to_owned(),
        division: u8::try_from(division).expect("a few divisions"),
        seed: 0,
        formations: Release::Amiga,
        game: GameOptions::default(),
        mod_rules: game
            .data
            .world()
            .mod_rules(&[])
            .expect("no setting changed"),
    };
    play_season(game, &options).unwrap_or_else(|error| panic!("{id}, {division}: {error}"))
}

#[test]
fn every_country_s_leagues_are_played_through() {
    let game = game();
    let world = game.data.world();
    for league in world.leagues() {
        let record = &league.record;
        let country = TeamFileNumber(record.comp.team_number.byte());
        if world.countries().get(country).is_none() {
            continue;
        }
        let id = record.id.as_str();
        for (division, clubs) in divisions(world, country).into_iter().enumerate() {
            let Outcome::Table(table) = season(&game, id, division) else {
                panic!("{id}: a league's table");
            };
            assert_eq!(table.len(), clubs, "{id}");
            let played = usize::from(record.rounds.byte()) * (clubs - 1);
            assert!(
                table
                    .iter()
                    .all(|standing| usize::from(standing.line.played) == played),
                "{id}, {division}: {played} games each"
            );
        }
    }
}

#[test]
fn every_country_s_cups_are_won() {
    let game = game();
    let world = game.data.world();
    for cup in world.cups() {
        let record = &cup.record;
        let country = TeamFileNumber(record.comp.team_number.byte());
        // The confederations' files list cups that are no knockouts: their national teams'.
        if divisions(world, country).is_empty() {
            continue;
        }
        let id = record.id.as_str();
        let outcome = season(&game, id, 0);
        assert!(
            matches!(outcome, Outcome::Winner(Some(_))),
            "{id}: {outcome:?}"
        );
    }
}

#[test]
fn a_friendly_is_played_alike_each_time() {
    let game = game();
    let club = |ordinal: u8| ("england".to_owned(), format!("club {ENGLAND} {ordinal}"));
    let options = MatchOptions {
        teams: [club(1), club(2)],
        pitch: FriendlyPitch::Surface(PitchSurface::Normal),
        substitutes: SUBSTITUTES,
        seed: 0,
        style: &Amiga50Hz,
        game: GameOptions::default(),
        mod_rules: game
            .data
            .world()
            .mod_rules(&[])
            .expect("no setting changed"),
        cpu_tactics: CpuTactics::Normal,
    };
    let played = play_match(&game, &options).expect("a friendly played");
    let result = played.result.expect("not cancelled");
    let goals = [
        played.highlights.team_1_goals,
        played.highlights.team_2_goals,
    ];
    assert_eq!(goals, [result.normal_time.home, result.normal_time.away]);
    let again = play_match(&game, &options).expect("the friendly played again");
    assert_eq!((again.result, again.frames), (played.result, played.frames));
}

/// The leagues corrected: each one's id, its country and the games each of its top division's
/// clubs plays, corrected and as the original has them.
const CORRECTED: [(&str, u8, [u16; 2]); 3] = [
    ("_israeliLeague", 19, [30, 45]),
    ("_italianLeague", 20, [34, 34]),
    ("_scottishLeague", 33, [27, 36]),
];

#[test]
fn the_original_s_leagues_are_played_when_asked() {
    for (fixes, which) in [(BugFixes::default(), 0), (BugFixes::empty(), 1)] {
        let game = game_of(fixes);
        for (id, country, games) in CORRECTED {
            let Outcome::Table(table) = season(&game, id, 0) else {
                panic!("{id}: a league's table");
            };
            let played = games[which];
            assert!(
                table.iter().all(|standing| standing.line.played == played),
                "{id}: {played} games each"
            );
            let club = u16::from_be_bytes([country, 0]);
            let career = play(&game, &options(&game, CareerStart::New(club), 2))
                .unwrap_or_else(|error| panic!("{id}: {error}"));
            assert_eq!(career.seasons, 2, "{id}");
        }
    }
}
