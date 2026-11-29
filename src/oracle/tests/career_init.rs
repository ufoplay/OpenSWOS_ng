//! `openswos_core::career::init_career::init_career` against upstream's src/career_init.c
//! `InitCareer`, and `openswos_core::career::new_season::season_game` against its
//! `InitNewSeason`: a new career of a club of England's top division (a synthetic team file's),
//! a coach or a player-coach, at a tick of its own; the first season's transfer market's pool the
//! European cups' templates' clubs (upstream's `.TMD`s, given), the foreign players' pool given;
//! the career's contests their templates. A season game of England's league, its selected teams
//! the top division's. The competition, the tournament's state, the career (its slots, its
//! calendar, its season's row, its markets, its money), the chairman's message and both
//! generators after alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use openswos_career_save_resource::SeasonInformation;
use openswos_common::TeamFileNumber;
use openswos_core::career::european_entries::TMD_POOL;
use openswos_core::career::finances::NoWorldMoney;
use openswos_core::career::init_career::{CareerOpening, NoCareerComponents, init_career};
use openswos_core::career::national::NationalTeam;
use openswos_core::career::new_season::{NewSeasonWorld, NoNewSeasonComponents};
use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::NoWorldSquad;
use openswos_core::career::season_start::StartPlay;
use openswos_core::career::selection::SELECTED_TEAMS;
use openswos_core::career::slots::CareerSlot;
use openswos_core::career::state::{
    Contests, CupPick, MARKET_PLAYER_LEN, ORIGINAL_FOREIGN_POOL, POOL_RECORD_LEN, POOL_RECORDS,
};
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::start::Pitch;
use openswos_core::sim::RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_rng::Generator;
use openswos_save_json_resource::SaveString;
use season_harness::{
    ORDINAL_OFFSET, Ours, Setting, WORLD, compare, files_of, no_adjust, play_prepared,
};
use sim_setup::core_tactics;

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// England's team file.
const ENGLAND: u8 = 8;

/// The cases.
const CASES: usize = 4;

/// The clubs of the top division the cases' clubs are among.
const CLUBS: usize = 20;

/// The arrays' bytes upstream holds: the unavailable players' list, their lookup, the
/// competitions' last matches, the calendar.
const UNAVAILABLE_LIST: usize = 16;

/// See [`UNAVAILABLE_LIST`].
const UNAVAILABLE_LOOKUP: usize = 80;

/// See [`UNAVAILABLE_LIST`].
const LAST_MATCHES: usize = 256;

/// See [`UNAVAILABLE_LIST`].
const KEY_CACHE: usize = 8192;

/// The club's line-up's places; the training match's saved tactics' bytes.
const LINE_UP: usize = 32;

/// See [`LINE_UP`].
const SAVED_TACTICS: usize = 2;

/// A pool record's player's price's offset; the steps; another country's file.
const POOL_PRICE_AT: usize = 52;

/// See [`POOL_PRICE_AT`].
const STEPS: u8 = 50;

/// See [`POOL_PRICE_AT`].
const ABROAD: u8 = 9;

/// The European cups' templates' files upstream loads their first season's clubs from
/// (`LoadSomeEuroCup`), each its cup's contest.
const FIRST_SEASON_FILES: [(&str, usize); 3] = [
    ("data/eurocup.tmd", 0),
    ("data/eurocwc.tmd", 1),
    ("data/uefacup.tmd", 2),
];

/// The session's built-in tactics (before the user slots).
const BUILT_IN: usize = 12;

/// The foreign players' pool's file (`LoadPoolplyrDat`).
const POOL_FILE: &str = "data/poolplyr.dat";

/// The club of case `index`: one of the top division's.
fn club_of(index: usize) -> u16 {
    let ordinal = u8::try_from(index * 7 % CLUBS).expect("a club") + ORDINAL_OFFSET;
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// The foreign players' pool of case `index`: records of a seeded draw, of another country, their
/// prices within the steps.
fn pool_of(index: usize) -> Vec<[u8; POOL_RECORD_LEN]> {
    let mut seed = u64::try_from(index).expect("small") + 1;
    (0..POOL_RECORDS)
        .map(|_| {
            let mut record = [0; POOL_RECORD_LEN];
            for byte in &mut record {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                *byte = (seed >> 56).to_le_bytes()[0];
            }
            record[0] = ABROAD;
            record[POOL_PRICE_AT] %= STEPS;
            record
        })
        .collect()
}

/// The first season's clubs of a European cup's template list `list`: each team's record `club`'s
/// but for its number.
fn first_season_of(list: &[u8], club: &[u8; RECORD_LEN]) -> Vec<[u8; RECORD_LEN]> {
    let (pairs, _) = list.as_chunks::<2>();
    pairs
        .iter()
        .filter(|pair| **pair != [0, 0])
        .map(|pair| {
            let mut record = *club;
            record[..2].copy_from_slice(pair);
            record
        })
        .collect()
}

/// The career of case `index` prepared on ours for its start.
fn prepare(ours: &mut Ours<'_, '_>, index: usize) {
    ours.state.seasons = vec![SeasonInformation::default(); ROWS];
    ours.state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL];
    ours.state.teams.selected = vec![[0; RECORD_LEN]; SELECTED_TEAMS];
    ours.state.teams.parked.records = vec![[0; RECORD_LEN]; SELECTED_TEAMS];
    ours.state.teams.file = None;
    ours.state.markets.foreign_pool = vec![[0; MARKET_PLAYER_LEN]; ORIGINAL_FOREIGN_POOL];
    let scalars = &mut ours.state.scalars;
    scalars.coach_or_player = u16::from(index.is_multiple_of(2));
    scalars.board_confidence_history = vec![9; 4];
    scalars.career_unavailable_player_list = vec![0; UNAVAILABLE_LIST];
    scalars.career_unavailable_player_lookup_table = vec![0; UNAVAILABLE_LOOKUP];
    scalars.career_last_match_index_by_competition_slot = vec![0; LAST_MATCHES];
    scalars.removed_player_stat_accum = vec![0];
    scalars.team_selection_key_cache = vec![0; KEY_CACHE];
    scalars.player_positions = (0..32).collect();
    scalars.training_match_saved_players = (0..32).collect();
    scalars.training_match_saved_shirt_nums = (1..=32).collect();
    scalars.training_match_saved_tactics = vec![0; SAVED_TACTICS];
    scalars.weekly_wage_by_player_index = vec![0; LINE_UP];
    scalars.player_form_modifiers = vec![0; LINE_UP];
    scalars.manager_name_buffer = SaveString(b"ALEX".to_vec());
    scalars.manager_surname_buffer = SaveString(b"BROWN".to_vec());
    for slot in [
        CareerSlot::Primary,
        CareerSlot::Secondary,
        CareerSlot::Tertiary,
        CareerSlot::EuroCups,
        CareerSlot::Diy,
    ] {
        slot.store(&mut ours.state, &SlotBuffer::from_image(&[0; SLOT_LEN]));
    }
}

/// Upstream's first generator as ours starts (the harness sets the second).
fn reset_primary(oracle: &mut Oracle) {
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = Generator::default();
    oracle.set_rand_state(RandState {
        seed,
        xor_index,
        xor_key,
    });
}

#[test]
fn a_new_career_begins_as_upstream_s() {
    let mut oracle = Oracle::lock();
    let (records, (_, counted), _) = oracle.national_jobs();
    let national: Vec<NationalTeam> = records
        .into_iter()
        .take(usize::from(counted))
        .map(|(team, nationality, club_file, skill)| NationalTeam {
            team,
            nationality,
            club_file,
            skill,
        })
        .collect();
    // The contests' copies their templates (as upstream makes them).
    let lengths = oracle.career_contest_list_lengths();
    let empty: Vec<Vec<u8>> = lengths
        .iter()
        .map(|len| vec![0; len.unwrap_or_default()])
        .collect();
    for index in 0..CASES {
        let club = club_of(index);
        let setting = Setting {
            files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
            index,
            club,
            contests: Contests {
                team_lists: empty.clone(),
                ..Contests::default()
            },
            adjust: no_adjust,
        };
        oracle.set_career_contests(&(empty.clone(), [0; 2], [CupPick::Empty.id(); 5]));
        let _ = oracle.career_contest_list_lengths();
        let (lists, dynamic, picks) = oracle.career_contests();
        let fresh = Contests {
            team_lists: lists.clone(),
            dynamic,
            pick_list: picks.map(|id| CupPick::of_id(id).expect("a pick")),
        };
        let pool = pool_of(index);
        let tick = u16::try_from(index * 4097).expect("a tick");
        let mut tactics = core_tactics(&oracle.compiled_tactics());
        reset_primary(&mut oracle);
        let mut first_season = Vec::new();
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting,
            |ours| {
                prepare(ours, index);
                // A league's states of an earlier career, which the new one clears.
                let table = &mut ours.state.scalars.diy_league_season_state_table;
                assert!(!table.is_empty(), "the DIY league's season states");
                table.fill(EARLIER_DIY_STATE);
            },
            |ours| {
                let template = ours.state.club[..RECORD_LEN].try_into().expect("a record");
                for (_, contest) in FIRST_SEASON_FILES {
                    first_season.push(first_season_of(&lists[contest], &template));
                }
                let all: Vec<[u8; RECORD_LEN]> = first_season.iter().flatten().copied().collect();
                let params = CareerParams::default();
                let world = NewSeasonWorld {
                    world: &WORLD,
                    params: &params,
                    pitch: Pitch::Seasonal,
                    national: |country: u8| (0x50..=0x55).contains(&country),
                    national_teams: &national,
                    national_tables: None,
                    pool: &pool,
                    splits: WORLD.splits(),
                };
                let none = |_: &RunningCompetition| false;
                let mut play = StartPlay {
                    play: &mut *ours.play,
                    cups: &[],
                    friendly: &none,
                };
                let opening = CareerOpening {
                    team: club,
                    tick,
                    first_season: &all,
                    contests: &fresh,
                };
                init_career(
                    &mut ours.state,
                    (&mut ours.competition, &mut ours.tournament),
                    (&world, &opening, &mut tactics),
                    (&mut play, &mut NoWorldSquad, &mut NoWorldMoney),
                    (&mut NoNewSeasonComponents, &mut NoCareerComponents),
                    &mut ours.rng,
                )
            },
        );
        let id = format!("case {index}");
        let begun = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let mut files: Vec<(String, Vec<u8>)> = FIRST_SEASON_FILES
            .iter()
            .zip(&first_season)
            .map(|(&(name, _), records)| (name.to_owned(), records.concat()))
            .collect();
        files.push((POOL_FILE.to_owned(), pool.concat()));
        oracle.set_loaded_files(files);
        let (advanced, shown) = oracle
            .career_init(club, tick)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        oracle.set_loaded_files(Vec::new());
        assert_eq!(
            shown,
            vec![(begun.message.code(), Vec::new())],
            "{id}: the chairman's message"
        );
        let primary = played.rng.primary;
        compare(&mut oracle, &id, played, advanced);
        // The built-in slots (the harness's session points the user slots at its own copies:
        // the career's user tactics, compared with it, are upstream's).
        assert_eq!(
            core_tactics(&oracle.compiled_tactics())[..BUILT_IN],
            tactics[..BUILT_IN],
            "{id}: the session's tactics"
        );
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

/// The top division's clubs England's synthetic file holds (its first `CLUBS`).
fn top_division() -> Vec<u16> {
    (0..CLUBS)
        .map(|at| {
            let ordinal = u8::try_from(at).expect("a club") + ORDINAL_OFFSET;
            u16::from_be_bytes([ENGLAND, ordinal])
        })
        .collect()
}

/// A team record's controls' offset; the computer's, a player's.
const CONTROLS_AT: usize = 4;

/// See [`CONTROLS_AT`].
const COMPUTER: u8 = 1;

/// See [`CONTROLS_AT`].
const PLAYER: u8 = 2;

/// The season game of case `index` prepared on ours: England's top division selected in an
/// order of the case's, now and then a club a player's; the season's squads' list of upstream's
/// length; a job offer's phase bias of the case's.
fn prepare_season(ours: &mut Ours<'_, '_>, index: usize) {
    use openswos_core::career::team_file::TeamFiles;
    prepare(ours, index);
    let file = ours
        .play
        .reader
        .files
        .records(ENGLAND)
        .expect("England's file");
    // In an order of the case's (its league's the selection's, not its spec's).
    let teams = {
        let mut teams = top_division();
        teams.rotate_left(index + 1);
        teams
    };
    for (place, team) in teams.iter().enumerate() {
        let record = file
            .iter()
            .find(|record| u16::from_be_bytes([record[0], record[1]]) == *team)
            .expect("a club of the file");
        let selected = &mut ours.state.teams.selected[place];
        *selected = *record;
        selected[CONTROLS_AT] = if place % 7 == index % 7 && index != 3 {
            PLAYER
        } else {
            COMPUTER
        };
    }
    let scalars = &mut ours.state.scalars;
    scalars.num_selected_teams_inner = u16::try_from(teams.len()).expect("few");
    scalars.season_squad_team_numbers = vec![0; SQUADS];
    scalars.game_type = SEASON_GAME;
    scalars.career_job_offer_phase_bias = PHASE_BIAS + u8::try_from(index).expect("small");
}

/// A job offer's phase bias the season games start with, which their view phase takes (no
/// competition's phase).
const PHASE_BIAS: u8 = 5;

/// A DIY league's season state (a group's) a new career finds of an earlier one.
const EARLIER_DIY_STATE: u8 = 3;

/// The season game's squads upstream lists; a season's game (`GAME_TYPE_SEASON`).
const SQUADS: usize = 64;

/// See [`SQUADS`].
const SEASON_GAME: u16 = 3;

/// The key cache's bytes a save holds (`team_selection_key_cache`'s 1870).
const SAVED_KEY_CACHE: usize = 1870;

#[test]
fn a_season_game_begins_as_upstream_s() {
    use openswos_core::career::from_record::RecordPlay;
    use openswos_core::career::match_stats::Game;
    use openswos_core::career::new_season::season_game;
    use openswos_core::career::team_file::TeamReader;
    use openswos_oracle::league::CompiledRecord;
    let mut oracle = Oracle::lock();
    for index in 0..CASES {
        let setting = Setting {
            files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
            index,
            club: club_of(index),
            contests: Contests::default(),
            adjust: no_adjust,
        };
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting,
            |ours| prepare_season(ours, index),
            |ours| {
                let params = CareerParams::default();
                let world = NewSeasonWorld {
                    world: &WORLD,
                    params: &params,
                    pitch: Pitch::Seasonal,
                    national: |country: u8| (0x50..=0x55).contains(&country),
                    national_teams: &[],
                    national_tables: None,
                    pool: &[],
                    splits: WORLD.splits(),
                };
                let reader = TeamReader {
                    game: Game::Season,
                    ..*ours.play.reader
                };
                let mut record_play = RecordPlay {
                    reader: &reader,
                    selection: ours.play.selection,
                    schedules: ours.play.schedules,
                    schedule: ours.play.schedule,
                    splits: ours.play.splits,
                    phases: ours.play.phases,
                    split: &mut *ours.play.split,
                    host: &mut *ours.play.host,
                    hooks: &mut *ours.play.hooks,
                };
                let none = |_: &RunningCompetition| false;
                let mut play = StartPlay {
                    play: &mut record_play,
                    cups: &[],
                    friendly: &none,
                };
                season_game(
                    &mut ours.state,
                    (&mut ours.competition, &mut ours.tournament),
                    &world,
                    (&mut play, &mut NoNewSeasonComponents),
                    (ENGLAND, 0),
                    &mut ours.rng,
                )
            },
        );
        let id = format!("case {index}");
        outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let advanced = oracle
            .season_game(CompiledRecord::CountryLeague(ENGLAND), 0)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        // The key cache the save holds (the original's bytes of upstream's buffer): a season's
        // league runs past it.
        let mut played = played;
        played
            .state
            .scalars
            .team_selection_key_cache
            .truncate(SAVED_KEY_CACHE);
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
