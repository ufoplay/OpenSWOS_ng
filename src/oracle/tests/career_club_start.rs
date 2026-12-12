//! `openswos_core::career::career_start` against upstream's src/menus.c `InitUserTactics`,
//! `InitCareerVariables`, src/career_teams.c `GetTeamLeague`, src/career_init.c
//! `Career_InitializeSelectedTeamAndStartingBalance`, `Career_ContinueToNextSeasonInitTeamAndFunds`
//! and src/transfer_market.c `Career_BuildForeignMarketPoolFromSelectedTeam`; and
//! `openswos_core::career::options` against src/menus.c `SetDefaultOptions`: the user tactics
//! begun on the compiled tactics; a game's variables begun over random careers, ticks and
//! second generators; the game's options as it starts; over England's clubs of a synthetic team
//! file, a club's division read, a club taken on, the next season's club and funds, the old
//! club's players into the career pool (the club in the transfer market's pool now and then, its
//! line-up a turn of its own): the career, the tactics and both generators after alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use career_harness::{load, read};
use openswos_career_save_resource::CareerScalars;
use openswos_common::TeamFileNumber;
use openswos_core::career::career_start::{
    CareerStartError, next_club, pool_from_club, start_variables, take_club, team_league,
};
use openswos_core::career::european_entries::TMD_POOL;
use openswos_core::career::options::GameOptions;
use openswos_core::career::roster::NoWorldSquad;
use openswos_core::career::selection::SELECTED_TEAMS;
use openswos_core::career::state::{
    CareerState, Contests, MARKET_PLAYER_LEN, Markets, ORIGINAL_FOREIGN_POOL, SeasonTotals, Teams,
};
use openswos_core::sim::user_tactics::user_tactics;
use openswos_core::sim::{CAREER_RECORD_LEN, RECORD_LEN};
use openswos_oracle::Oracle;
use openswos_oracle::career::ClubCall;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use proptest::prelude::*;
use season_harness::{
    ORDINAL_OFFSET, Ours, Setting, WORLD, compare, files_of, no_adjust, play_prepared,
};
use sim_setup::core_tactics;

/// England's team file.
const ENGLAND: u8 = 8;

/// The cases over England's clubs.
const CASES: usize = 8;

/// The clubs of the top division the cases' clubs are among.
const CLUBS: usize = 20;

/// A team record's line-up's offset; a team's players.
const LINE_UP_AT: usize = 60;

/// See [`LINE_UP_AT`].
const PLAYERS: u8 = 16;

/// A team record's players' offset; a player's bytes, his position and face's offset, his cards
/// and injuries', his form's.
const PLAYERS_AT: usize = 76;

/// See [`PLAYERS_AT`].
const PLAYER_LEN: usize = 38;

/// See [`PLAYERS_AT`].
const FACE_AT: usize = 26;

/// See [`PLAYERS_AT`].
const CARDS_AT: usize = 27;

/// See [`PLAYERS_AT`].
const FORM_AT: usize = 37;

/// A player's flags: on loan, in form; a card's bits; a form.
const LOAN: u8 = 0x02;

/// See [`LOAN`].
const IN_FORM: u8 = 0x01;

/// See [`LOAN`].
const CARDS: u8 = 0x05;

/// See [`LOAN`].
const FORM: u8 = 7;

/// The club of case `index` and another: of the top division.
fn club_of(index: usize) -> u16 {
    let ordinal = u8::try_from(index * 7 % CLUBS).expect("a club") + ORDINAL_OFFSET;
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// The career of case `index` prepared on ours: the club the first selected team, its line-up a
/// turn of its own; the foreign pool of its records, some players in it; the club in the
/// transfer market's pool now and then; a coach or a player-coach.
fn prepare(ours: &mut Ours<'_, '_>, index: usize) {
    let mut club = *ours.state.club;
    let turn = u8::try_from(index).expect("small");
    for (place, byte) in club[LINE_UP_AT..LINE_UP_AT + usize::from(PLAYERS)]
        .iter_mut()
        .enumerate()
    {
        *byte = (u8::try_from(place).expect("a place") + turn) % PLAYERS;
    }
    // Its players on loan, in form, of cards and a form, which the pool's clears.
    for slot in 0..usize::from(PLAYERS) {
        let at = PLAYERS_AT + slot * PLAYER_LEN;
        club[at + FACE_AT] |= LOAN | IN_FORM;
        club[at + CARDS_AT] = CARDS;
        club[at + FORM_AT] = FORM;
    }
    *ours.state.club = club;
    ours.state.teams.selected = vec![[0; RECORD_LEN]; SELECTED_TEAMS].into();
    ours.state.teams.selected[0].copy_from_slice(&club[..RECORD_LEN]);
    ours.state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL].into();
    if index % 2 == 1 {
        ours.state.teams.tmd[0].copy_from_slice(&club[..RECORD_LEN]);
        ours.state.scalars.tmd_team_count = 1;
    }
    ours.state.markets.foreign_pool = vec![[0; MARKET_PLAYER_LEN]; ORIGINAL_FOREIGN_POOL];
    let scalars = &mut ours.state.scalars;
    scalars.num_selected_teams_inner = 1;
    scalars.num_foreign_market_players_2 = u16::try_from(index).expect("small");
    scalars.coach_or_player = u16::from(index.is_multiple_of(3));
    scalars.career_num_players = u16::from(PLAYERS);
    scalars.player_positions = (0..32).collect();
}

/// Case `index`'s call: a division read, a club taken on, the next season's club, the pool.
fn call_of(index: usize) -> ClubCall {
    let other = club_of(index + 1);
    let funds = u32::try_from(index).expect("small") * 1_234_567;
    match index % 4 {
        0 => ClubCall::League(other),
        1 => ClubCall::Take(other, i32::try_from(funds).expect("funds")),
        2 => ClubCall::Next(other, funds),
        _ => ClubCall::Pool,
    }
}

/// Ours' `call`: the division read (as upstream's word), or none.
fn on_ours(ours: &mut Ours<'_, '_>, call: ClubCall) -> Result<Option<i16>, CareerStartError> {
    let reader = ours.play.reader;
    match call {
        ClubCall::League(team) => {
            team_league(&mut ours.state, reader, team).map(|league| Some(i16::from(league)))
        }
        ClubCall::Take(team, balance) => take_club(
            &mut ours.state,
            (reader, &mut NoWorldSquad),
            (team, balance),
        )
        .map(|()| None),
        ClubCall::Next(team, funds) => next_club(
            &mut ours.state,
            (reader, &mut NoWorldSquad),
            (team, funds),
            &mut ours.rng,
        )
        .map(|()| None),
        ClubCall::Pool => pool_from_club(&mut ours.state, &mut NoWorldSquad).map(|()| None),
        ClubCall::UserTactics | ClubCall::Variables(..) | ClubCall::DefaultOptions => {
            unreachable!("not a club's call")
        }
    }
}

#[test]
fn a_club_is_taken_on_as_upstream_s() {
    let mut oracle = Oracle::lock();
    for index in 0..CASES {
        let call = call_of(index);
        let setting = Setting {
            files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
            index,
            club: club_of(index),
            contests: Contests::default(),
            adjust: no_adjust,
        };
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting,
            |ours| prepare(ours, index),
            |ours| on_ours(ours, call),
        );
        let id = format!("case {index} ({call:?})");
        let ours = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let theirs = oracle
            .career_club_call(call)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        assert_eq!(ours, theirs, "{id}: the answer");
        let advanced = (
            Box::new(*played.competition.image()),
            Box::new(*played.tournament.image()),
            Vec::new(),
        );
        compare(&mut oracle, &id, played, advanced);
    }
}

#[test]
fn the_game_s_options_begin_as_upstream_s() {
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    // Options apart from every default, so each one written is seen.
    let drawn = CareerState {
        scalars: CareerScalars {
            game_length: u16::MAX,
            pitch_type: 0,
            auto_replays: 0,
            all_player_teams_equal: u16::MAX,
            auto_save_highlights: 0,
            menu_music: 0,
            ..CareerScalars::default()
        },
        club: Box::new([0; CAREER_RECORD_LEN]),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams::default(),
        contests: Contests::default(),
        seasons: Vec::new().into(),
        world: Default::default(),
    };
    load(&mut oracle, &fields, &drawn).expect("the career");
    let mut ours = read(&mut oracle, &fields).expect("the career read");
    GameOptions::default().apply(&mut ours.scalars);
    assert_eq!(oracle.career_club_call(ClubCall::DefaultOptions), Ok(None));
    assert_eq!(read(&mut oracle, &fields).expect("the career read"), ours);
}

#[test]
fn the_user_tactics_begin_as_upstream_s() {
    let mut oracle = Oracle::lock();
    let fields = oracle.career_scalar_fields();
    let mut table = core_tactics(&oracle.compiled_tactics());
    let users = user_tactics(&mut table).expect("begun");
    oracle
        .career_club_call(ClubCall::UserTactics)
        .expect("upstream's");
    let theirs_table = core_tactics(&oracle.compiled_tactics());
    for (slot, (their, our)) in theirs_table.iter().zip(&table).enumerate() {
        for (player, (theirs, ours)) in their.players.iter().zip(&our.players).enumerate() {
            assert_eq!(theirs, ours, "tactic {slot}'s player {player}");
        }
        assert_eq!(their, our, "tactic {slot}");
    }
    let state = read(&mut oracle, &fields).expect("the career read");
    let scalars = &state.scalars;
    let theirs = [
        &scalars.team_tactics_user_a,
        &scalars.team_tactics_user_b,
        &scalars.team_tactics_user_c,
        &scalars.team_tactics_user_d,
        &scalars.team_tactics_user_e,
        &scalars.team_tactics_user_f,
    ];
    for (user, their) in users.iter().zip(theirs) {
        assert_eq!(&their.0, user, "a user's tactics");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_game_s_variables_begin_as_upstream_s(
        (game, tick, rand2) in (prop_oneof![Just(3u16), Just(4)], any::<u16>(), any::<(u8, u8, u8)>()),
        (seed, showing, club, current) in any::<(u16, u16, u16, u16)>(),
        (loaded, year, pool) in (any::<u16>(), any::<u8>(), 0..=u16::try_from(TMD_POOL).expect("a pool")),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let drawn = CareerState {
            scalars: CareerScalars {
                random_seed: seed,
                current_season_showing: showing,
                sel_team_number: club,
                current_team_number: current,
                career_loaded_flag: loaded,
                season_playing: year,
                tmd_team_count: pool,
                ..CareerScalars::default()
            },
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        let (seed2, xor_index, xor_key) = rand2;
        oracle.set_rand2_state(RandState { seed: seed2, xor_index, xor_key });
        let state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        let mut table = core_tactics(&oracle.compiled_tactics());
        let mut ours = state.clone();
        let mut rng = Rng::default();
        rng.secondary = Generator { seed: seed2, xor_index, xor_key };
        start_variables(&mut ours, (game.into(), tick), &mut table, &mut rng).map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(oracle.career_club_call(ClubCall::Variables(game, tick)), Ok(None));
        prop_assert_eq!(core_tactics(&oracle.compiled_tactics()), table, "the session's tactics");
        let Generator { seed, xor_index, xor_key } = rng.secondary;
        ours.scalars.seed_2 = seed;
        ours.scalars.rand_xor_index_2 = xor_index;
        ours.scalars.rand_xor_key_2 = xor_key;
        prop_assert_eq!(read(&mut oracle, &fields).map_err(TestCaseError::fail)?, ours);
        let after = oracle.rand2_state();
        prop_assert_eq!((after.seed, after.xor_index, after.xor_key), (seed, xor_index, xor_key), "the second generator");
    }
}
