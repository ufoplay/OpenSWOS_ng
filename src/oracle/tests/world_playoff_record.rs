//! The contest's titles in the career's season record (docs/PLAN.md M8 #6i7:
//! `PlayoffState::stage_wins`, `title_won`, `record_lines`, `is_title_line`; the career's
//! `write_record_lines`) against upstream's src/world_playoff.c (`WorldPlayoff_StageWins`,
//! `…TitleWon`, `…RecordLines`, `…IsTitleLine`), over World 2026-27's leagues' play-offs: random
//! contests under way (a spec's, a group contest's, another kind's; this season's or a past
//! one's), stage titles, Super Cups won, season records and extra lines; the answers, the
//! season records and the extra lines compared.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_career_save_resource::{CareerScalars, SeasonInformation};
use openswos_core::career::record_lines::write_record_lines;
use openswos_core::career::season_extra::SeasonExtras;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::competition::league_playoffs::PlayoffRules;
use openswos_core::competition::world_playoff::{
    ContestKind, Entrant, NO_ENTRANT, PlayoffState, StageTitle, StageTitles, TieResult, TitlesRead,
    is_title_line,
};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_core::world::World;
use openswos_oracle::Oracle;
use openswos_oracle::first_season_cup::{EXTRA_LINES, EXTRA_SEASONS, ExtraLineRaw};
use openswos_oracle::world_playoff::TitleAfter;
use openswos_oracle::world_playoff_hooks::{PlayState, ROUND_TIES};
use openswos_oracle::world_playoff_record::{RecordAfter, RecordOp, RecordSetup};
use openswos_save_json_resource::SaveString;
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use proptest::collection::vec;
use proptest::prelude::*;

/// The career club's team word.
const CLUB: u16 = 0x0150;

/// The world's seasons ended.
const SEASONS: u8 = 4;

/// The Super Cups' record lines (the oracle's).
const SUPER_CUPS: [&str; 2] = ["SUPER CUP", "UEFA SUPER CUP"];

/// The result codes drawn: none, won, a place to play for, the finals' and places', a round's.
const CODES: [i8; 13] = [
    0, 1, 2, -100, -101, -102, -103, -104, -105, -106, -110, -111, -113,
];

/// The season rows set.
const ROWS: usize = 2;

/// The contest's entrants at most.
const ENTRANTS: u8 = 8;

/// The ties drawn.
const TIES: usize = 16;

/// World 2026-27, completed, none without the package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// The world's leagues with play-offs.
fn leagues(world: &World) -> Vec<&PlayoffRules> {
    world
        .play_off_rules()
        .iter()
        .filter(|rules| !rules.data().play_offs.is_empty())
        .collect()
}

/// The world's leagues with stage titles' lines won together (Apertura, Clausura).
fn stage_leagues(world: &World) -> Vec<&PlayoffRules> {
    leagues(world)
        .into_iter()
        .filter(|rules| {
            rules
                .data()
                .combined
                .as_ref()
                .is_some_and(|combined| combined.iter().any(Option::is_some))
        })
        .collect()
}

/// The names a case draws its lines from: `rules`' play-offs' names and record lines, its
/// combined lines, the Super Cups', others, none.
fn names(rules: &PlayoffRules) -> Vec<String> {
    let data = rules.data();
    let mut names: Vec<String> = data
        .play_offs
        .iter()
        .flat_map(|texts| std::iter::once(texts.name.clone()).chain(texts.record.clone()))
        .collect();
    names.extend(data.combined.iter().flatten().flatten().cloned());
    names.extend(SUPER_CUPS.map(str::to_owned));
    names.extend(["LEAGUE".to_owned(), "CUP".to_owned(), String::new()]);
    names
}

/// A stage title drawn: past or this season's, done, the club's result's code (an index),
/// its play-off's number + 1.
type TitleDraw = (bool, bool, usize, u8);

/// A case: the league (an index; among the stage leagues or all), the contest's country another
/// league's, its kind (0 none,
/// a spec's, a group contest's, an upper play-off's), its entrants (the club or another each),
/// its ties' winners and losers (0xFF none), its play-off, a past season's; the stage titles;
/// the Super Cups won; the rows' lines (names and codes, indices), the season shown, the extra
/// lines (name, code, frozen); the club's file another league's; a line asked of a league.
#[derive(Debug, Clone)]
struct Case {
    league: usize,
    stages: bool,
    count: u8,
    elsewhere: bool,
    kind: u8,
    clubs: Vec<bool>,
    ties: Vec<(u8, u8)>,
    play_off: u8,
    past: bool,
    titles: [TitleDraw; 3],
    super_cups: [bool; 2],
    rows: Vec<[(usize, usize); 4]>,
    showing: u16,
    extras: Vec<(usize, usize, bool)>,
    club_elsewhere: bool,
    line: usize,
}

/// A tie's side drawn: an entrant (sometimes past them) or none.
fn side() -> impl Strategy<Value = u8> {
    prop_oneof![6 => 0..ENTRANTS, 1 => Just(NO_ENTRANT), 1 => ENTRANTS..2 * ENTRANTS]
}

/// A stage title drawn, mostly this season's and decided, often won (code 1).
fn title() -> impl Strategy<Value = TitleDraw> {
    (
        prop::bool::weighted(0.2),
        prop::bool::weighted(0.8),
        prop_oneof![2 => Just(1usize), 3 => 0..CODES.len()],
        prop_oneof![1 => Just(0u8), 6 => 1..=6u8],
    )
}

/// A case.
fn case() -> impl Strategy<Value = Case> {
    (
        (
            (0..64usize, any::<bool>(), 1..=ENTRANTS),
            prop::bool::weighted(0.1),
            prop_oneof![1 => Just(0u8), 4 => Just(6u8), 2 => Just(7u8), 1 => Just(2u8)],
            vec(prop::bool::weighted(0.4), usize::from(ENTRANTS)),
            vec((side(), side()), TIES),
            0..12u8,
            prop::bool::weighted(0.15),
        ),
        (
            [title(), title(), title()],
            [any::<bool>(), any::<bool>()],
            vec(
                std::array::from_fn::<_, 4, _>(|_| (0..64usize, 0..CODES.len())),
                ROWS,
            ),
            0..=1u16,
            vec(
                (0..64usize, 0..CODES.len(), prop::bool::weighted(0.6)),
                0..=3,
            ),
            prop::bool::weighted(0.1),
            0..64usize,
        ),
    )
        .prop_map(
            |(
                ((league, stages, count), elsewhere, kind, clubs, ties, play_off, past),
                (titles, super_cups, rows, showing, extras, club_elsewhere, line),
            )| Case {
                league,
                stages,
                count,
                elsewhere,
                kind,
                clubs,
                ties,
                play_off,
                past,
                titles,
                super_cups,
                rows,
                showing,
                extras,
                club_elsewhere,
                line,
            },
        )
}

/// Everything a case sets, ours.
struct Drawn {
    state: PlayoffState,
    titles: StageTitles,
    country: u8,
    rows: Vec<SeasonInformation>,
    extras: Vec<(i32, Vec<u8>, i8, bool)>,
    line: (u8, Vec<u8>),
}

/// `case` in `world`'s leagues.
fn drawn(world: &World, case: &Case) -> Drawn {
    let leagues = if case.stages {
        stage_leagues(world)
    } else {
        leagues(world)
    };
    let rules = leagues[case.league % leagues.len()];
    let other = leagues[(case.league + 1) % leagues.len()];
    let names = names(rules);
    let name = |index: usize| names[index % names.len()].clone();
    let country = rules.country().0;
    let mut state = PlayoffState {
        kind: ContestKind::try_from(case.kind).ok(),
        count: case.count,
        country: if case.elsewhere {
            other.country().0
        } else {
            country
        },
        play_off: case.play_off % u8::try_from(rules.data().play_offs.len() + 1).expect("a few"),
        season: if case.past { SEASONS } else { SEASONS + 1 },
        ..PlayoffState::default()
    };
    for (index, (entrant, &club)) in state.entrants.iter_mut().zip(&case.clubs).enumerate() {
        *entrant = Entrant {
            team: if club {
                CLUB
            } else {
                0x0200 + u16::try_from(index).expect("8")
            },
            ..Entrant::default()
        };
    }
    for (result, &(winner, loser)) in state.results.iter_mut().zip(&case.ties) {
        *result = TieResult {
            winner,
            loser,
            series: 0,
        };
    }
    let mut titles = StageTitles::default();
    for (title, &(past, done, code, play_off)) in titles.iter_mut().zip(&case.titles) {
        *title = StageTitle {
            season: if past { SEASONS } else { SEASONS + 1 },
            done: u8::from(done),
            teams: [CLUB, 0x0201],
            globals: [100, 101],
            club_result: CODES[code],
            play_off,
        };
    }
    let rows = case
        .rows
        .iter()
        .map(|lines| {
            let [league, first, second, third] = lines.map(|(at, code)| (name(at), CODES[code]));
            SeasonInformation {
                league: SaveString::from(league.0.as_str()),
                cup_1: SaveString::from(first.0.as_str()),
                cup_2: SaveString::from(second.0.as_str()),
                cup_3: SaveString::from(third.0.as_str()),
                comp_1_result: league.1,
                comp_2_result: first.1,
                comp_3_result: second.1,
                comp_4_result: third.1,
                ..SeasonInformation::default()
            }
        })
        .collect();
    let extras = case
        .extras
        .iter()
        .map(|&(at, code, frozen)| {
            (
                i32::from(case.showing),
                name(at).into_bytes(),
                CODES[code],
                frozen,
            )
        })
        .collect();
    Drawn {
        state,
        titles,
        country: if case.club_elsewhere {
            other.country().0
        } else {
            country
        },
        rows,
        extras,
        line: (
            if case.club_elsewhere {
                other.country().0
            } else {
                country
            },
            name(case.line).into_bytes(),
        ),
    }
}

/// Our state as upstream's.
fn play_state(state: &PlayoffState) -> PlayState {
    let entrants = |field: fn(&Entrant) -> u16| state.entrants.map(|entrant| field(&entrant));
    let bytes = |field: fn(&Entrant) -> u8| state.entrants.map(|entrant| field(&entrant));
    let mut round = [[0u8; 3]; ROUND_TIES];
    for (slot, tie) in round.iter_mut().zip(&state.round) {
        *slot = [tie.first, tie.second, tie.tie];
    }
    PlayState {
        kind: ContestKind::byte(state.kind),
        count: state.count,
        penalties: state.penalties,
        rules: state.rules,
        final_rules: state.final_rules,
        teams: entrants(|entrant| entrant.team),
        priorities: bytes(|entrant| entrant.priority),
        points: entrants(|entrant| entrant.points),
        won: entrants(|entrant| entrant.won),
        scored: entrants(|entrant| entrant.scored),
        places: bytes(|entrant| entrant.place),
        groups: bytes(|entrant| entrant.group),
        cup: state.cup,
        ties: state.ties,
        round,
        winner: state.winner,
        country: state.country,
        play_off: state.play_off,
        stage: state.stage,
        season: state.season,
        week: state.week,
        winners: state.results.map(|result| result.winner),
        losers: state.results.map(|result| result.loser),
        globals: entrants(|entrant| entrant.global),
        first_game: state.first_game,
        skipped: state.skipped,
        part_end: state.part_end,
        more: state.more,
        series: state.results.map(|result| result.series),
    }
}

/// Our stage titles as upstream's.
fn titles(titles: &StageTitles) -> [TitleAfter; 3] {
    titles.map(|title| {
        (
            title.season,
            title.done,
            title.teams,
            title.globals,
            title.club_result,
            title.play_off,
        )
    })
}

/// Our seasons' extra lines as upstream holds them.
fn raw_lines(extras: &SeasonExtras) -> Vec<[ExtraLineRaw; EXTRA_LINES]> {
    (0..EXTRA_SEASONS)
        .map(|season| {
            std::array::from_fn(|index| {
                extras
                    .get(season, index)
                    .map(|line| ExtraLineRaw {
                        name: line.name.clone(),
                        code: line.code,
                        frozen: u8::from(line.frozen),
                    })
                    .unwrap_or_default()
            })
        })
        .collect()
}

/// A career of the season rows `rows`, showing `showing`.
fn career(rows: Vec<SeasonInformation>, showing: u16) -> CareerState {
    CareerState {
        scalars: CareerScalars {
            current_season_showing: showing,
            ..CareerScalars::default()
        },
        club: Box::new([0; CAREER_RECORD_LEN]),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams::default(),
        contests: Contests::default(),
        seasons: rows.into(),
        world: Default::default(),
    }
}

/// The extra lines `extras` written in turn after none, ours.
fn seeded(extras: &[(i32, Vec<u8>, i8, bool)]) -> SeasonExtras {
    let mut ours = SeasonExtras::default();
    for (season, name, code, frozen) in extras {
        let season = usize::try_from(*season).expect("a season");
        if *frozen {
            let _ = ours.freeze(season, name, *code);
        } else {
            let _ = ours.add(season, name, *code);
        }
    }
    ours
}

proptest! {
    #[test]
    fn the_contests_titles_are_upstreams(case in case()) {
        // Without the completed package: nothing to compare (the test below says so).
        let Some(world) = WORLD.as_ref() else {
            return Ok(());
        };
        let drawn = drawn(world, &case);
        let read = TitlesRead {
            leagues: world.play_off_rules(),
            club: CLUB,
            country: drawn.country,
            seasons: SEASONS,
            titles: &drawn.titles,
        };
        let setup = RecordSetup {
            state: play_state(&drawn.state),
            titles: titles(&drawn.titles),
            club: CLUB,
            club_file: drawn.country,
            seasons: SEASONS,
            super_cups: case.super_cups,
            rows: drawn.rows.clone(),
            showing: case.showing,
            extras: drawn.extras.clone(),
        };
        let mut oracle = Oracle::lock();
        let theirs = oracle.world_playoff_record(&setup, &RecordOp::StageWins);
        prop_assert_eq!(drawn.state.stage_wins(&read), theirs.result, "the stage titles won");
        let theirs = oracle.world_playoff_record(&setup, &RecordOp::TitleWon);
        prop_assert_eq!(i32::from(drawn.state.title_won(&read)), theirs.result, "a title won");
        let (country, line) = drawn.line.clone();
        let theirs = oracle.world_playoff_record(&setup, &RecordOp::IsTitleLine(country, line.clone()));
        prop_assert_eq!(i32::from(is_title_line(world.play_off_rules(), country, &line)), theirs.result, "a title's line");
        let RecordAfter { rows, extras, .. } = oracle.world_playoff_record(&setup, &RecordOp::RecordLines);
        let won = case.super_cups;
        let lines = drawn.state.record_lines(
            &read,
            [0, 1].map(|cup| won[cup].then_some(SUPER_CUPS[cup])),
        );
        let mut ours = career(drawn.rows.clone(), case.showing);
        let mut our_extras = seeded(&drawn.extras);
        write_record_lines(&mut ours, &mut our_extras, &lines).expect("written");
        prop_assert_eq!(&*ours.seasons, &rows, "the season record, of lines {:?}", lines);
        prop_assert_eq!(raw_lines(&our_extras), extras, "the extra lines");
    }
}

#[test]
fn the_completed_package_is_there_or_skipped() {
    openswos_test_utils::require!(world_2026_27_completed_path());
    let world = WORLD.as_ref().expect("the world");
    assert!(
        !leagues(world).is_empty(),
        "World 2026-27's leagues' play-offs"
    );
    assert!(
        !stage_leagues(world).is_empty(),
        "its stage titles' leagues"
    );
}
