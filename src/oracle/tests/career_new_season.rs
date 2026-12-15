//! `openswos_core::career::new_season::new_season` against upstream's src/career_init.c
//! `InitializeNewSeason`: a club of England's top division (a synthetic team file's) at the
//! start of a season, a new club's or its own still, its league's top division or the second's,
//! its move of the season's scratch none or down; its slots empty, its calendar none, the
//! transfer pool loaded, two clubs of the second division pooled (the one promoted now and then
//! among them), now and then the Cup Winners' Cup's or the UEFA Cup's copy holding it: the
//! competition, the tournament's state, the career (its slots, its calendar, its season's
//! row, its markets, its money, its trialists), the chairman's message and both generators after
//! alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
#[path = "career_new_season/loaded.rs"]
mod loaded;
#[path = "career_new_season/national.rs"]
mod national;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use openswos_career_save_resource::SeasonInformation;
use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};
use openswos_core::career::european_entries::TMD_POOL;
use openswos_core::career::finances::NoWorldMoney;
use openswos_core::career::match_stats::Game;
use openswos_core::career::national::NationalTeam;
use openswos_core::career::new_season::{
    NewSeason, NewSeasonError, NewSeasonWorld, NoNewSeasonComponents, new_season,
};
use openswos_core::career::params::CareerParams;
use openswos_core::career::roster::NoWorldSquad;
use openswos_core::career::round_names::engine_names;
use openswos_core::career::season_scratch::{GLOBAL_TEAM_NUMBERS, Scratch};
use openswos_core::career::season_start::StartPlay;
use openswos_core::career::selection::SELECTED_TEAMS;
use openswos_core::career::slots::CareerSlot;
use openswos_core::career::state::{CareerState, Contests, POOL_RECORD_LEN, POOL_RECORDS};
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::start::Pitch;
use openswos_core::sim::{MatchTeam, RECORD_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::rng::RandState;
use openswos_rng::Generator;
use openswos_save_json_resource::SaveString;
use season_harness::{
    ORDINAL_OFFSET, Ours, Setting, WORLD, compare, files_of, no_adjust, play_prepared,
};

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// England's team file.
const ENGLAND: u8 = 8;

/// Another country's file, the transfer pool's players'.
const ABROAD: u8 = 9;

/// The cases.
const CASES: usize = 6;

/// The clubs of the top division the cases' clubs are among.
const CLUBS: usize = 20;

/// The clubs pooled, their division.
const POOLED: usize = 2;

/// See [`POOLED`].
const SECOND_DIVISION: u8 = 1;

/// A new club (`_stayingInOldClub` the season's start takes to 0), one staying.
const NEW_CLUB: u16 = u16::MAX;

/// See [`NEW_CLUB`].
const STAYING: u16 = 1;

/// The club's records, its line-up's places.
const LINE_UP: usize = 32;

/// The club's players.
const PLAYERS: u16 = 16;

/// The arrays' bytes upstream holds: the unavailable players' list, their lookup, the
/// competitions' last matches, the calendar.
const UNAVAILABLE_LIST: usize = 16;

/// See [`UNAVAILABLE_LIST`].
const UNAVAILABLE_LOOKUP: usize = 80;

/// See [`UNAVAILABLE_LIST`].
const LAST_MATCHES: usize = 256;

/// See [`UNAVAILABLE_LIST`].
const KEY_CACHE: usize = 8192;

/// The training match's saved tactics' bytes.
const SAVED_TACTICS: usize = 2;

/// A pool record's player's price's offset (his record at 20, its price at 32); the steps.
const POOL_PRICE_AT: usize = 52;

/// See [`POOL_PRICE_AT`].
const STEPS: u8 = 50;

/// The European cups' copies a case's club may be in: the Cup Winners' Cup's, the UEFA Cup's
/// (their index among the season's European cups).
const EUROPEAN: [usize; 2] = [1, 2];

/// The club of case `index`: one of the top division's.
fn club_of(index: usize) -> u16 {
    let ordinal = u8::try_from(index * 7 % CLUBS).expect("a club") + ORDINAL_OFFSET;
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// The case's European cup holding the club (its index among the season's), none.
fn european_of(index: usize) -> Option<usize> {
    match index % 3 {
        0 => None,
        rank => Some(EUROPEAN[rank - 1]),
    }
}

/// The transfer pool of case `index`: records of a seeded draw, of another country, their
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

/// The season's European cups' career contests.
fn european_contests() -> Vec<usize> {
    WORLD
        .season_end()
        .european
        .iter()
        .flat_map(|european| european.cups.iter())
        .map(|id| WORLD.career_contest(id).expect("a career contest"))
        .collect()
}

/// The career's contests' copies of case `index`: each list of its length, empty, but the
/// case's European cup's: England's clubs, the club among them.
fn contests_of(oracle: &mut Oracle, index: usize) -> Contests {
    let lengths = oracle.career_contest_list_lengths();
    let mut team_lists: Vec<Vec<u8>> = lengths
        .iter()
        .map(|len| vec![0; len.unwrap_or_default()])
        .collect();
    if let Some(rank) = european_of(index) {
        let contest = european_contests()[rank];
        let list = &mut team_lists[contest];
        let teams = list.len() / 2;
        let club = index % teams.max(1);
        for at in 0..teams {
            let team = if at == club {
                club_of(index)
            } else {
                let ordinal = u8::try_from(at + CLUBS).expect("a club") + ORDINAL_OFFSET;
                u16::from_be_bytes([ENGLAND, ordinal])
            };
            list[at * 2..at * 2 + 2].copy_from_slice(&team.to_be_bytes());
        }
    }
    Contests {
        team_lists: team_lists.into(),
        ..Contests::default()
    }
}

/// The season's scratch of case `index`: no move, but now and then the club's down one, the
/// second division's first club's up one (the divisions' counts kept), by their global numbers.
fn scratch_of(index: usize, (club, up): (u16, u16)) -> Vec<u8> {
    let mut scratch = vec![0; GLOBAL_TEAM_NUMBERS];
    if index % 4 == 3 {
        scratch[usize::from(club)] = 1;
        scratch[usize::from(up)] = (-1i8).cast_unsigned();
    }
    scratch
}

/// The second division's first two clubs (the first [`scratch_of`]'s `up`) in the transfer
/// market's teams, of the club's players.
fn pool_clubs(state: &mut CareerState) {
    let numbering = squad_names::WORLD.team_numbering();
    let first = ORDINAL_OFFSET + u8::try_from(CLUBS).expect("few");
    let players = state.club.first_chunk().expect("a record");
    let club = MatchTeam::selected(players);
    for (at, ordinal) in (first..).take(POOLED).enumerate() {
        let mut team = club.clone();
        let id = TeamId {
            file: TeamFileNumber(ENGLAND),
            ordinal: TeamOrdinal(ordinal),
        };
        team.set_ordinal(ordinal);
        team.set_global_number(numbering.global_number(id).cast_signed());
        team.set_league(SECOND_DIVISION);
        let mut record: [u8; RECORD_LEN] = team.image().try_into().expect("a record");
        record[..2].copy_from_slice(&[ENGLAND, ordinal]);
        state.teams.tmd[at] = record;
    }
    state.scalars.tmd_team_count = u16::try_from(POOLED).expect("few");
}

/// The career of case `index` prepared on ours for the season's start.
fn prepare(ours: &mut Ours<'_, '_>, index: usize) {
    let showing = u16::try_from(index).expect("a season");
    ours.state.seasons = vec![SeasonInformation::default(); ROWS].into();
    ours.state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL].into();
    ours.state.teams.parked.records = vec![[0; RECORD_LEN]; SELECTED_TEAMS].into();
    ours.state.teams.file = None;
    let club = *ours.state.club;
    ours.state.teams.selected[0].copy_from_slice(&club[..RECORD_LEN]);
    pool_clubs(&mut ours.state);
    ours.state.markets.transfer_pool = pool_of(index);
    let scalars = &mut ours.state.scalars;
    scalars.current_season_showing = showing;
    scalars.staying_in_old_club = if index.is_multiple_of(2) {
        NEW_CLUB
    } else {
        STAYING
    };
    scalars.career_team_league = u16::from(index % 3 == 2);
    scalars.team_no_offer_accepted = 0;
    scalars.num_selected_teams_inner = 1;
    scalars.career_num_players = PLAYERS;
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
    scalars.wage_scaling_divisor = 1;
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

/// Ours' new season of case `index`, the national teams `national`, its scratch `scratch`.
fn on_ours(
    ours: &mut Ours<'_, '_>,
    national: &[NationalTeam],
    scratch: &[u8],
) -> Result<NewSeason, NewSeasonError> {
    let params = CareerParams::default();
    let world = NewSeasonWorld {
        world: &WORLD,
        params: &params,
        pitch: Pitch::Seasonal,
        national: |country: u8| (0x50..=0x55).contains(&country),
        national_teams: national,
        national_tables: None,
        pool: &[],
        splits: WORLD.splits(),
        phases: WORLD.league_phases(),
    };
    let mut play = StartPlay {
        play: &mut *ours.play,
        round_names: &engine_names,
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
fn a_new_season_begins_as_upstream_s() {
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
    let numbering = squad_names::WORLD.team_numbering().clone();
    for index in 0..CASES {
        let club = club_of(index);
        let [file, ordinal] = club.to_be_bytes();
        let base = numbering.base(TeamFileNumber(file));
        let up = u16::from(ORDINAL_OFFSET) + u16::try_from(CLUBS).expect("few");
        let scratch = scratch_of(index, (base + u16::from(ordinal), base + up));
        let setting = Setting {
            files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
            index,
            club,
            contests: contests_of(&mut oracle, index),
            adjust: no_adjust,
        };
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting,
            |ours| prepare(ours, index),
            |ours| on_ours(ours, &national, &scratch),
        );
        let id = format!("case {index}");
        let begun = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let (advanced, shown) = oracle
            .career_new_season(&scratch)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        assert_eq!(
            shown,
            vec![(begun.message.code(), Vec::new())],
            "{id}: the chairman's message"
        );
        let divisions = played.state.teams.tmd.iter().take(POOLED);
        let divisions: Vec<u8> = divisions
            .map(|record| MatchTeam::selected(record).league())
            .collect();
        let moved = if scratch.iter().all(|&moved| moved == 0) {
            SECOND_DIVISION
        } else {
            0
        };
        assert_eq!(
            divisions,
            [moved, SECOND_DIVISION],
            "{id}: the pooled clubs'"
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
