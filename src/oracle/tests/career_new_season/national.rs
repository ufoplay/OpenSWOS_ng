//! `openswos_core::career::new_season::new_season` of a national coach against upstream's
//! src/career_init.c `InitializeNewSeason`, World 1996-97's national tables its data's
//! (`career::national_data`): national coaches of Europe's, South America's and Oceania's files,
//! over the seasons of their regions' kinds, the regions' files synthetic, the contests' lists
//! the national teams in turn: the competition, the
//! tournament's state, the career, the chairman's message and both generators after alike; each
//! halt alike.

use std::collections::BTreeMap;

use openswos_core::career::national_data::NationalData;
use openswos_core::career::season_start::SeasonStartError;
use openswos_core::career::selection::SelectionError;
use openswos_core::world::TableContent;
use season_harness::{FileClubs, add_listed};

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

/// Ours' new season of a national coach, the world's national tables `data`.
fn on_ours_national(
    ours: &mut Ours<'_, '_>,
    data: &NationalData,
    scratch: &[u8],
) -> Result<NewSeason, NewSeasonError> {
    let params = CareerParams::default();
    let world = NewSeasonWorld {
        world: &WORLD,
        params: &params,
        pitch: Pitch::Seasonal,
        national: |country: u8| NATIONAL_FILES.contains(&country),
        national_teams: data.teams(),
        national_tables: Some(data.tables()),
        pool: &[],
        splits: WORLD.splits(),
    };
    let friendly = |competition: &RunningCompetition| data.is_friendly(competition);
    let mut play = StartPlay {
        play: &mut *ours.play,
        cups: &[],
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
            &mut NoNewSeasonComponents,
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
    let data = NationalData::of_world(&WORLD).expect("its national seasons");
    let scratch = vec![0; GLOBAL_TEAM_NUMBERS];
    let mut halted = 0;
    for (at, &file) in COACHES.iter().enumerate() {
        let coaches = coaches_of(&data, file);
        assert!(!coaches.is_empty(), "file {file:#04x}'s coaches");
        for season in 0..SEASONS {
            let index = at * SEASONS + season;
            let coach = coaches[season % coaches.len()];
            let club = coach.team;
            let setting = Setting {
                files: national_files(&data, coach.club_file),
                index,
                club,
                contests: national_contests(&mut oracle, &data),
                adjust: no_adjust,
            };
            reset_primary(&mut oracle);
            let (outcome, played) = play_prepared(
                &mut oracle,
                &setting,
                |ours| {
                    prepare(ours, index);
                    let scalars = &mut ours.state.scalars;
                    scalars.is_national_selector = NATIONAL_SELECTOR;
                    // A national team plays no division.
                    scalars.career_team_league = 0;
                    scalars.current_season_showing = u16::try_from(season).expect("a season");
                },
                |ours| on_ours_national(ours, &data, &scratch),
            );
            let id = format!("case {index} (file {file:#04x}, season {season})");
            if let Some(code) = outcome.as_ref().err().and_then(halt_of) {
                assert_eq!(
                    oracle.career_new_season(&scratch).err(),
                    Some(code),
                    "{id}: upstream's halt"
                );
                halted += 1;
                continue;
            }
            let begun = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
            let (advanced, shown) = oracle
                .career_new_season(&scratch)
                .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
            assert_eq!(
                shown,
                vec![(begun.message.code(), Vec::new())],
                "{id}: the chairman's message"
            );
            let primary = played.rng.primary;
            compare(&mut oracle, &id, played, advanced);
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
