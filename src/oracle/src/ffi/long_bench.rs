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
