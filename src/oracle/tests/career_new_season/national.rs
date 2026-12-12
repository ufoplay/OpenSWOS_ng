//! `openswos_core::career::new_season::new_season` of a national coach against upstream's
//! src/career_init.c `InitializeNewSeason`, World 1996-97's national tables its data's
//! (`career::national_data`): national coaches of Europe's, South America's and Oceania's files,
//! over the seasons of their regions' kinds, the regions' files synthetic, the contests' lists
//! the national teams in turn: the competition, the
//! tournament's state, the career, the chairman's message and both generators after alike; each
//! halt alike. Europe 1984-85's own cycles too (`World_Nationals`): its groups filled from the
//! season's cycle, each coach one its cycle lists.

use std::collections::BTreeMap;

use openswos_core::career::national_data::NationalData;
use openswos_core::career::round_names::engine_names;
use openswos_core::career::season_start::SeasonStartError;
use openswos_core::career::selection::SelectionError;
use openswos_core::career::world_components::{CareerSettings, WorldComponents};
use openswos_core::world::TableContent;
use openswos_core::world::World;
use openswos_world_rules_resource::{CompetitionCycle, CycleGroup};
use season_harness::{FileClubs, add_listed, play_prepared_in, world_with};

use super::*;

/// The coaches' files: Europe's, South America's, Oceania's.
const COACHES: [u8; 3] = [0x50, 0x52, 0x55];

/// The seasons of each coach's cases (a cycle of the season kinds and more).
const SEASONS: usize = 6;

/// The national teams' files (upstream 0x50 to 0x55).
const NATIONAL_FILES: std::ops::RangeInclusive<u8> = 0x50..=0x55;

/// The cases that halt alike, at most (a selected division's file of another count of clubs).
const HALTED: usize = 6;

/// A national coach's career.
const NATIONAL_SELECTOR: u16 = 1;

/// The files of a national coach's case, his nation's clubs' file `clubs`: its clubs', the
/// regions' (each past its national teams' ordinals).
fn national_files(data: &NationalData, clubs: u8) -> BTreeMap<u8, FileClubs> {
    let mut files = files_of(&WORLD, TeamFileNumber(clubs));
    let teams: Vec<u16> = data.world().national.iter().map(|team| team.team).collect();
    add_listed(&mut files, &teams);
    files
}

/// The career's contests' copies' lists, each of its length, the national teams in turn (as a
/// career's seasons fill them).
fn national_contests(oracle: &mut Oracle, data: &NationalData) -> Contests {
    let mut teams = data
        .teams()
        .iter()
        .flat_map(|team| team.team.to_be_bytes())
        .cycle();
    let team_lists = oracle
        .career_contest_list_lengths()
        .iter()
        .map(|len| teams.by_ref().take(len.unwrap_or_default()).collect())
        .collect();
    Contests {
        team_lists,
        ..Contests::default()
    }
}

/// The national teams of file `file` whose nations' clubs play a league of the world's.
fn coaches_of(data: &NationalData, file: u8) -> Vec<NationalTeam> {
    data.teams()
        .iter()
        .filter(|team| team.team.to_be_bytes()[0] == file)
        .filter(|team| {
            WORLD.country_tables().iter().any(|table| {
                table.number.0 == team.club_file
                    && matches!(
                        &table.content,
                        TableContent::Own { leagues, .. } if !leagues.is_empty()
                    )
            })
        })
        .copied()
        .collect()
}

/// The coaches of `coaches` a season of `cycle` can play (all, of a world of no cycles): upstream
/// reads no competition for a team of a grouped region its cycle lists in no group of each
/// finals'.
fn cycle_coaches(coaches: &[NationalTeam], cycle: Option<&CompetitionCycle>) -> Vec<NationalTeam> {
    let Some(cycle) = cycle else {
        return coaches.to_vec();
    };
    let file = |team: u16| team.to_be_bytes()[0];
    let listed =
        |groups: &[CycleGroup], team: u16| groups.iter().any(|group| group.teams.contains(&team));
    let grouped = |team: u16| {
        cycle
            .world_cup_groups
            .iter()
            .chain(&cycle.championship_groups)
            .flat_map(|group| &group.teams)
            .any(|&listed| file(listed) == file(team))
    };
    coaches
        .iter()
        .filter(|coach| {
            !grouped(coach.team)
                || (listed(&cycle.world_cup_groups, coach.team)
                    && listed(&cycle.championship_groups, coach.team))
        })
        .copied()
        .collect()
}

/// Ours' new season of a national coach in `world`, its national tables `data`, its
/// components' (World 1996-97's none).
fn on_ours_national(
    ours: &mut Ours<'_, '_>,
    (world, data): (&World, &NationalData),
    scratch: &[u8],
) -> Result<NewSeason, NewSeasonError> {
    let params = CareerParams::default();
    let mut components = WorldComponents {
        world,
        params: &params,
        settings: CareerSettings::of_world(world),
        extras: &(),
    };
    let world = NewSeasonWorld {
        world,
        params: &params,
        pitch: Pitch::Seasonal,
        national: |country: u8| NATIONAL_FILES.contains(&country),
        national_teams: data.teams(),
        national_tables: Some(data.tables()),
        pool: &[],
        splits: world.splits(),
    };
    let friendly = |competition: &RunningCompetition| data.is_friendly(competition);
    let mut play = StartPlay {
        play: &mut *ours.play,
        round_names: &engine_names,
        friendly: &friendly,
    };
    let mut scratch = Scratch {
        moves: scratch.to_vec(),
    };
    new_season(
        &mut ours.state,
        (&mut ours.competition, &mut ours.tournament),
        &world,
        (
            &mut play,
            &mut NoWorldSquad,
            &mut NoWorldMoney,
            &mut components,
        ),
        (&mut scratch, Game::Career),
        &mut ours.rng,
    )
}

/// The reason upstream halts with that `error` stands for, none for a refusal of ours.
fn halt_of(error: &NewSeasonError) -> Option<u16> {
    if let NewSeasonError::Halt(code)
    | NewSeasonError::SeasonStart(
        SeasonStartError::Halt(code) | SeasonStartError::Selection(SelectionError::Halt(code)),
    ) = error
    {
        return Some(*code);
    }
    None
}

#[test]
fn a_national_coach_s_new_season_begins_as_upstream_s() {
    let mut oracle = Oracle::lock();
    national_seasons(&mut oracle, &WORLD, false);
}

#[test]
fn a_classic_world_s_national_coach_s_new_season_begins_as_upstream_s() {
    let mut oracle = Oracle::lock();
    let classic = oracle.classic_nationals().expect("Europe 1984-85's");
    // Its groups of an odd number of teams play real rounds, as its install makes them.
    let world = world_with(&oracle.install_fixture_rounds(), Some(classic));
    national_seasons(&mut oracle, &world, true);
}

/// The national coaches' new seasons of `world` on both sides, Europe 1984-85 upstream's world
/// played if `classic`.
fn national_seasons(oracle: &mut Oracle, world: &World, classic: bool) {
    let data = NationalData::of_world(world).expect("its national seasons");
    let cycles = data.cycles();
    assert_eq!(cycles.is_some(), classic, "its own cycles");
    let scratch = vec![0; GLOBAL_TEAM_NUMBERS];
    let mut halted = 0;
    for (at, &file) in COACHES.iter().enumerate() {
        let all = coaches_of(&data, file);
        for season in 0..SEASONS {
            let index = at * SEASONS + season;
            let showing = u16::try_from(season).expect("a season");
            let cycle = cycles.as_ref().and_then(|cycles| cycles.cycle(showing));
            let coaches = cycle_coaches(&all, cycle);
            assert!(!coaches.is_empty(), "file {file:#04x}'s coaches");
            let coach = coaches[season % coaches.len()];
            let club = coach.team;
            let setting = Setting {
                files: national_files(&data, coach.club_file),
                index,
                club,
                contests: national_contests(oracle, &data),
                adjust: no_adjust,
            };
            reset_primary(oracle);
            let (outcome, played) = play_prepared_in(
                (&mut *oracle, world),
                &setting,
                |ours| {
                    prepare(ours, index);
                    let scalars = &mut ours.state.scalars;
                    scalars.is_national_selector = NATIONAL_SELECTOR;
                    // A national team plays no division.
                    scalars.career_team_league = 0;
                    scalars.current_season_showing = showing;
                },
                |ours| on_ours_national(ours, (world, &data), &scratch),
            );
            let id = format!("case {index} (file {file:#04x}, season {season})");
            oracle.play_classic_nationals(classic);
            let upstream = oracle.career_new_season(&scratch);
            oracle.play_classic_nationals(false);
            if let Some(code) = outcome.as_ref().err().and_then(halt_of) {
                assert_eq!(upstream.err(), Some(code), "{id}: upstream's halt");
                halted += 1;
                continue;
            }
            let begun = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
            let (advanced, shown) =
                upstream.unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
            assert_eq!(
                shown,
                vec![(begun.message.code(), Vec::new())],
                "{id}: the chairman's message"
            );
            let primary = played.rng.primary;
            compare(oracle, &id, played, advanced);
            assert_eq!(
                oracle.rand_state(),
                RandState {
                    seed: primary.seed,
                    xor_index: primary.xor_index,
                    xor_key: primary.xor_key,
                },
                "{id}: the first generator"
            );
        }
    }
    assert!(halted <= HALTED, "{halted} cases halted");
}
