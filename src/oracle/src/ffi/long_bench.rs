//! src/long_bench.c's bench of a match (M8 #6d4a) over the globals the test sets: World
//! 2026-27's compiled benches (src/world_benches.c), the game, the career's club, the
//! competition's name, a league's match (its static), the teams made from a club
//! ([`stubs::set_edited_teams`]).

use super::bindings::career_team_buffers_c as buffers;
use super::bindings::diy_competition_c as diy;
use super::bindings::long_bench_c as bench;
use super::bindings::swos_amiga_data_imports_c as data;
use super::stubs;
use crate::long_bench::{BenchNamed, BenchSetup, BenchSide, TEAM_FILE_BYTES, TITLE_BYTES};

/// The competition's name's offset in its record (`competitionName@0x04`).
const TITLE_AT: usize = 4;

unsafe extern "C" {
    /// The address of src/long_bench.c's `s_places` (`uint16_t`).
    #[link_name = "oracle_static_long_bench_s_places"]
    fn places() -> *mut std::ffi::c_void;
    /// The address of src/long_bench.c's `s_et` (`uint8_t`).
    #[link_name = "oracle_static_long_bench_s_et"]
    fn extra_time() -> *mut std::ffi::c_void;
    /// The address of src/long_bench.c's `league_match` (`int32_t`).
    #[link_name = "oracle_static_long_bench_league_match"]
    fn league_match() -> *mut std::ffi::c_void;
}

/// Upstream's bench of the match `setup`, its state cleared after.
pub(crate) fn match_bench(setup: &BenchSetup) -> BenchNamed {
    let mut own = setup.teams.map(|side| match side {
        BenchSide::Career => None,
        BenchSide::Own(bytes) => Some(bytes),
    });
    stubs::set_second_files(&setup.second_files);
    stubs::set_edited_teams(&setup.edited);
    // SAFETY: plain writes of globals the lock's holder owns, each of its size; the teams'
    // pointers are the career club's buffer or the test's records, alive through the calls.
    let named = unsafe {
        stubs::WORLD = if setup.world_2627 {
            stubs::WORLD_2627
        } else {
            stubs::WORLD_9697
        };
        stubs::_gameType = setup.game_type;
        stubs::_isNationalSelector = u16::from(setup.national_selector);
        data::_trainingGame = [u16::from(setup.training)];
        (&raw mut buffers::_careerTeam)
            .cast::<u8>()
            .copy_from_nonoverlapping(setup.career.as_ptr(), TEAM_FILE_BYTES);
        (&raw mut diy::_diyCompetitionStart)
            .cast::<u8>()
            .add(TITLE_AT)
            .copy_from_nonoverlapping(setup.title.as_ptr(), TITLE_BYTES);
        league_match()
            .cast::<i32>()
            .write(i32::from(setup.league_match));
        let career = (&raw const buffers::_careerTeam).cast::<bench::TeamFile>();
        let [first, second] = own.each_mut().map(|own| match own {
            None => career,
            Some(bytes) => bytes.as_ptr().cast::<bench::TeamFile>(),
        });
        let shown = bench::LongBench_PreMatch(first, second);
        let (mut changes, mut named) = setup.game_subs;
        bench::LongBench_MatchStart(first, second, &raw mut changes, &raw mut named);
        let answer = BenchNamed {
            shown,
            subs: (changes, named),
            places: places().cast::<u16>().read(),
            extra_time_sub: extra_time().cast::<u8>().read(),
        };
        bench::LongBench_MatchEnd();
        league_match().cast::<i32>().write(0);
        stubs::WORLD = stubs::WORLD_9697;
        answer
    };
    stubs::set_edited_teams(&[]);
    stubs::set_second_files(&[]);
    named
}

unsafe extern "C" {
    /// The address of src/long_bench.c's `s_fr` (`FrOrder[4]`).
    #[link_name = "oracle_static_long_bench_s_fr"]
    fn own_orders_kept() -> *mut std::ffi::c_void;
    /// Its size in bytes.
    #[link_name = "oracle_static_size_long_bench_s_fr"]
    fn own_orders_kept_size() -> usize;
    /// The address of src/long_bench.c's `s_frNext` (`uint8_t`).
    #[link_name = "oracle_static_long_bench_s_frNext"]
    fn own_orders_next() -> *mut std::ffi::c_void;
}

/// No team (`0xFFFF`): the menus' current team and the career club's number none of the test's.
const NO_TEAM: u16 = 0xFFFF;

/// A friendly's game (`GAME_TYPE_NO_GAME`).
const NO_GAME: u16 = 0;

/// A team record's line-up (`playerNumbers[16]`).
const LINE_UP: std::ops::Range<usize> = 60..76;

/// The clubs' own orders kept forgotten (`s_fr`, `s_frNext`), none on
/// (`LongBench_MatchEnd`).
fn forget_own_orders() {
    // SAFETY: the accessors give the statics' addresses and sizes; plain writes of globals the
    // lock's holder owns.
    unsafe {
        own_orders_kept()
            .cast::<u8>()
            .write_bytes(0, own_orders_kept_size());
        own_orders_next().cast::<u8>().write(0);
        bench::LongBench_MatchEnd();
    }
}

/// The test's clubs held by the stubs, the ones made from a club edited.
fn hold(clubs: &[crate::long_bench::HeldClub]) {
    stubs::set_bench_clubs(
        clubs
            .iter()
            .map(|club| (Box::new(club.record), club.extras.clone()))
            .collect(),
    );
    let edited: Vec<u16> = clubs
        .iter()
        .filter(|club| club.edited)
        .map(|club| u16::from_be_bytes([club.record[0], club.record[1]]))
        .collect();
    stubs::set_edited_teams(&edited);
}

/// The held clubs let go, the world 1996-97's game again.
fn let_go() {
    forget_own_orders();
    stubs::set_bench_clubs(Vec::new());
    stubs::set_edited_teams(&[]);
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        stubs::WORLD = stubs::WORLD_9697;
        stubs::_gameType = NO_GAME;
        data::_trainingGame = [0];
    }
}

/// The record of the held club of team number `team` (`GetTeamPointer`'s), none for none.
fn held_record(team: u16) -> *mut bench::TeamFile {
    stubs::GetTeamPointer(team).cast()
}

/// Upstream's clubs' own orders through `script`'s steps.
pub(crate) fn own_orders(
    script: &crate::long_bench::OrderScript,
) -> (Vec<crate::long_bench::OrderAnswer>, Vec<[u8; 16]>) {
    use crate::long_bench::{OrderAnswer, OrderSide, OrderStep};
    forget_own_orders();
    hold(&script.clubs);
    let number = |at: usize| {
        let record = &script.clubs[at].record;
        u16::from_be_bytes([record[0], record[1]])
    };
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        stubs::WORLD = stubs::WORLD_2627;
        stubs::_gameType = script.game_type;
        data::_trainingGame = [u16::from(script.training)];
    }
    let answers = script
        .steps
        .iter()
        .map(|step| {
            // SAFETY: the teams' pointers are the held clubs' records or the career club's
            // buffer, alive through the calls; upstream writes an order's count into `count` and
            // answers its order's bytes, `count` of them.
            unsafe {
                match *step {
                    OrderStep::Activate(sides, on) => {
                        let [first, second] = sides.map(|side| match side {
                            OrderSide::None => std::ptr::null(),
                            OrderSide::Club(at) => held_record(number(at)).cast_const(),
                            OrderSide::Career(at) => {
                                (&raw mut buffers::_careerTeam)
                                    .cast::<u8>()
                                    .copy_from_nonoverlapping(
                                        script.clubs[at].record.as_ptr(),
                                        TEAM_FILE_BYTES,
                                    );
                                (&raw const buffers::_careerTeam).cast::<bench::TeamFile>()
                            }
                        });
                        bench::LongBench_FrActivate(first, second, i32::from(on));
                        OrderAnswer::Nothing
                    }
                    OrderStep::Order(team) => {
                        let mut count = 0;
                        let order = bench::upstream_LongBench_FrOrder(team, &raw mut count);
                        OrderAnswer::Order((!order.is_null()).then(|| {
                            std::slice::from_raw_parts(order, usize::from(count)).to_vec()
                        }))
                    }
                    OrderStep::Swap(team, a, b) => {
                        OrderAnswer::Done(bench::LongBench_FrSwap(team, a, b) != 0)
                    }
                    OrderStep::Rotate(team, from) => {
                        OrderAnswer::Done(bench::LongBench_FrRotate(team, from) != 0)
                    }
                    OrderStep::End => {
                        bench::LongBench_MatchEnd();
                        OrderAnswer::Nothing
                    }
                }
            }
        })
        .collect();
    let line_ups = (0..script.clubs.len())
        .map(|at| {
            let record = held_record(number(at)).cast::<u8>();
            let mut line_up = [0; 16];
            // SAFETY: the held club's record, alive until let go.
            unsafe {
                record
                    .add(LINE_UP.start)
                    .copy_to_nonoverlapping(line_up.as_mut_ptr(), LINE_UP.len());
            }
            line_up
        })
        .collect();
    let_go();
    (answers, line_ups)
}

/// Upstream's long bench's place `setup` asks for, built into the top team's.
pub(crate) fn long_bench_place(
    setup: &crate::long_bench::PlaceSetup,
) -> [u8; crate::long_bench::PLAYER_INFO] {
    use super::bindings::bench_subs_c as subs;
    use super::bindings::career_team_scalars_c as scalars;
    use super::bindings::match_sim_c as sim;
    use super::bindings::sim_state_c as state;
    use super::bindings::tackle_foul_c as tackle;
    use super::bindings::test_rules_c as test_rules;
    use crate::long_bench::{PLAYER_INFO, PlaceTeam};
    forget_own_orders();
    let seat = usize::from(setup.place) - usize::from(GAME_PLACES);
    // SAFETY: plain writes of globals the lock's holder owns, each of its size; the team's
    // pointer is the career club's buffer or the held club's record, the in-game team the top's,
    // alive through the call; the place's record is within `g_lbExtra`'s top team's.
    unsafe {
        test_rules::TestRules_Force(i32::from(setup.no_injuries_cards));
        tackle::_plgD3Param = setup.cards_track.cast_signed();
        subs::_gameMaxSubstitutes = setup.bench_size;
        data::_trainingGame = [u16::from(setup.training)];
        stubs::_currentTeamNumber = NO_TEAM;
        stubs::_selTeamNumber = NO_TEAM;
        let extra = (&raw mut bench::g_lbExtra).cast::<[u8; PLAYER_INFO]>();
        extra.add(seat).write(setup.player);
        let team = match &setup.team {
            PlaceTeam::Career {
                record,
                order,
                players,
            } => {
                (&raw mut buffers::_careerTeam)
                    .cast::<u8>()
                    .copy_from_nonoverlapping(record.as_ptr(), record.len());
                sim::_currentMatchPlayers = *order;
                scalars::_careerNumPlayers = *players;
                stubs::_selTeamNumber = u16::from_be_bytes([record[0], record[1]]);
                (&raw mut buffers::_careerTeam).cast::<bench::TeamFileEx>()
            }
            PlaceTeam::Club { club, own_order } => {
                hold(std::slice::from_ref(&**club));
                let team = u16::from_be_bytes([club.record[0], club.record[1]]);
                let record = held_record(team);
                if *own_order {
                    stubs::WORLD = stubs::WORLD_2627;
                    stubs::_gameType = NO_GAME;
                    bench::LongBench_FrActivate(record, std::ptr::null(), 1);
                }
                record.cast::<bench::TeamFileEx>()
            }
        };
        bench::upstream_LongBench_InitPlace(
            team,
            (&raw mut state::_topTeamInGame).cast(),
            setup.place,
        );
        let player = extra.add(seat).read();
        let_go();
        stubs::_selTeamNumber = 0;
        stubs::_currentTeamNumber = 0;
        player
    }
}

/// The game's places of a team (`LB_GAME_PLACES`).
const GAME_PLACES: u16 = 16;
