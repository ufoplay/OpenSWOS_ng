//! The C side, and the workspace's only `unsafe` (D3): upstream's units as bindgen declares
//! them, the Rust stubs of the externs they reference, and safe functions over both, one
//! module a unit. Every function here touches process-wide C globals: they are called only by
//! the holder of the oracle's lock ([`crate::Oracle`]).
#![allow(unsafe_code)]

mod appended;
pub(crate) mod b_team;
pub(crate) mod calendar;
pub(crate) mod call_up;
pub(crate) mod career;
pub(crate) mod classic_world;
pub(crate) mod conti;
pub(crate) mod conti_save;
pub(crate) mod conti_season;
pub(crate) mod cup;
pub(crate) mod cup_play;
pub(crate) mod cup_record;
pub(crate) mod cups_save;
pub(crate) mod draw;
pub(crate) mod engine;
pub(crate) mod first_season_cup;
pub(crate) mod league;
pub(crate) mod league_phase;
pub(crate) mod league_playoffs;
pub(crate) mod league_split;
pub(crate) mod level_cup;
pub(crate) mod line_up;
pub(crate) mod long_bench;
pub(crate) mod match_call;
pub(crate) mod match_day;
pub(crate) mod math;
pub(crate) mod national_cups;
pub(crate) mod national_job;
pub(crate) mod play;
pub(crate) mod played;
pub(crate) mod pools_save;
pub(crate) mod rng;
pub(crate) mod rows_save;
pub(crate) mod rules_library;
pub(crate) mod running;
pub(crate) mod save;
pub(crate) mod season_record;
pub(crate) mod season_start;
pub(crate) mod sim;
pub(crate) mod sim_play;
pub(crate) mod sim_result;
pub(crate) mod sim_state;
pub(crate) mod slot_cups;
pub(crate) mod squad_extras;
pub(crate) mod stage;
pub(crate) mod states;
pub(crate) mod stubs;
pub(crate) mod style;
pub(crate) mod super_cup;
pub(crate) mod table;
pub(crate) mod tables;
pub(crate) mod team_pool;
pub(crate) mod tournament;
pub(crate) mod uefa_access;
pub(crate) mod uefa_coef;
pub(crate) mod uefa_qual;
pub(crate) mod uefa_save;
pub(crate) mod unpack;
pub(crate) mod world_career_save;
pub(crate) mod world_check;
pub(crate) mod world_finance;
pub(crate) mod world_playoff;
pub(crate) mod world_rules;
pub(crate) mod world_winners;

use std::hint::black_box;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use stubs::UpstreamPanic;

/// Upstream's units and headers, as bindgen declares them (`<file name>`, its dot an
/// underscore).
#[allow(
    non_upper_case_globals,
    non_camel_case_types,
    non_snake_case,
    dead_code,
    missing_docs,
    clippy::all,
    clippy::pedantic
)]
mod bindings {
    /// src/random.c.
    pub(crate) mod random_c {
        include!(concat!(env!("OUT_DIR"), "/random_c.rs"));
    }

    /// src/game_utils.c.
    pub(crate) mod game_utils_c {
        include!(concat!(env!("OUT_DIR"), "/game_utils_c.rs"));
    }

    /// src/math68k.c.
    pub(crate) mod math68k_c {
        include!(concat!(env!("OUT_DIR"), "/math68k_c.rs"));
    }

    /// include/math68k.h, its `static inline` functions through their wrappers.
    pub(crate) mod math68k_h {
        include!(concat!(env!("OUT_DIR"), "/math68k_h.rs"));
    }

    /// src/dos_gameplay.c.
    pub(crate) mod dos_gameplay_c {
        include!(concat!(env!("OUT_DIR"), "/dos_gameplay_c.rs"));
    }

    /// src/strings_data.c (data): the countries' table.
    pub(crate) mod strings_data_c {
        include!(concat!(env!("OUT_DIR"), "/strings_data_c.rs"));
    }

    /// src/swos_amiga_data_imports.c (data): the team files' global numbers.
    pub(crate) mod swos_amiga_data_imports_c {
        include!(concat!(env!("OUT_DIR"), "/swos_amiga_data_imports_c.rs"));
    }

    /// src/competition_data.c (data): the season end's countries.
    pub(crate) mod competition_data_c {
        include!(concat!(env!("OUT_DIR"), "/competition_data_c.rs"));
    }

    /// src/world_data.c: World 2026-27's baked tables.
    pub(crate) mod world_data_c {
        include!(concat!(env!("OUT_DIR"), "/world_data_c.rs"));
    }

    /// src/world_data_8485.c: Europe 1984-85's baked tables.
    pub(crate) mod world_data_8485_c {
        include!(concat!(env!("OUT_DIR"), "/world_data_8485_c.rs"));
    }

    /// src/world_europe.c: a classic world's European cups as knockouts.
    pub(crate) mod world_europe_c {
        include!(concat!(env!("OUT_DIR"), "/world_europe_c.rs"));
    }

    /// src/rnc.c: the RNC unpacker.
    pub(crate) mod rnc_c {
        include!(concat!(env!("OUT_DIR"), "/rnc_c.rs"));
    }

    /// src/diy_competition.c: the DIY competition engine's functions M5 ports.
    pub(crate) mod diy_competition_c {
        include!(concat!(env!("OUT_DIR"), "/diy_competition_c.rs"));
    }

    /// src/match_sim.c: the simulation of a match nobody plays.
    pub(crate) mod match_sim_c {
        include!(concat!(env!("OUT_DIR"), "/match_sim_c.rs"));
    }

    /// src/menus.c: the formations' players by how defensive they are.
    pub(crate) mod menus_c {
        include!(concat!(env!("OUT_DIR"), "/menus_c.rs"));
    }

    /// src/swos_rules_post.c (src/rules/sr_post.c): the season's moves.
    pub(crate) mod swos_rules_post_c {
        include!(concat!(env!("OUT_DIR"), "/swos_rules_post_c.rs"));
    }

    /// src/swos_rules_cups.c (src/rules/sr_cups.c): a cup's clubs.
    pub(crate) mod swos_rules_cups_c {
        include!(concat!(env!("OUT_DIR"), "/swos_rules_cups_c.rs"));
    }

    /// src/swos_rules_groups.c (src/rules/sr_groups.c): parallel groups.
    pub(crate) mod swos_rules_groups_c {
        include!(concat!(env!("OUT_DIR"), "/swos_rules_groups_c.rs"));
    }

    /// src/swos_rules_cupd.c (src/rules/sr_cupd.c): the grouped cup's later rounds.
    pub(crate) mod swos_rules_cupd_c {
        include!(concat!(env!("OUT_DIR"), "/swos_rules_cupd_c.rs"));
    }

    /// src/swos_rules_dplay.c (src/rules/sr_dplay.c): the fixed tiers' brackets.
    pub(crate) mod swos_rules_dplay_c {
        include!(concat!(env!("OUT_DIR"), "/swos_rules_dplay_c.rs"));
    }

    /// src/swos_rules_check.c (src/rules/sr_check.c): the checks of a league's rules.
    pub(crate) mod swos_rules_check_c {
        include!(concat!(env!("OUT_DIR"), "/swos_rules_check_c.rs"));
    }

    /// src/swos_rules_gplay.c (src/rules/sr_gplay.c): the pack's knockouts.
    pub(crate) mod swos_rules_gplay_c {
        include!(concat!(env!("OUT_DIR"), "/swos_rules_gplay_c.rs"));
    }

    /// src/career_status.c: whether a player is available.
    pub(crate) mod career_status_c {
        include!(concat!(env!("OUT_DIR"), "/career_status_c.rs"));
    }

    /// src/test_rules.c: the testers' rule.
    pub(crate) mod test_rules_c {
        include!(concat!(env!("OUT_DIR"), "/test_rules_c.rs"));
    }

    /// src/career_finances.c (data): the career's balance.
    pub(crate) mod career_finances_c {
        include!(concat!(env!("OUT_DIR"), "/career_finances_c.rs"));
    }

    /// src/swos_competition_slots.c (data): the career's slots.
    pub(crate) mod swos_competition_slots_c {
        include!(concat!(env!("OUT_DIR"), "/swos_competition_slots_c.rs"));
    }

    /// src/transfer_market.c: the transfer market's lists.
    pub(crate) mod transfer_market_c {
        include!(concat!(env!("OUT_DIR"), "/transfer_market_c.rs"));
    }

    /// src/job_offers.c: the job offers' queues.
    pub(crate) mod job_offers_c {
        include!(concat!(env!("OUT_DIR"), "/job_offers_c.rs"));
    }

    /// src/career_season.c: the season's review, the European cups' qualification, a national
    /// coach's season.
    pub(crate) mod career_season_c {
        include!(concat!(env!("OUT_DIR"), "/career_season_c.rs"));
    }

    /// src/career_copa.c: the Copa Libertadores' entrants at a season's end and its slot.
    pub(crate) mod career_copa_c {
        include!(concat!(env!("OUT_DIR"), "/career_copa_c.rs"));
    }

    /// src/career_eurocups.c: the European cups' entrants at a season's end.
    pub(crate) mod career_eurocups_c {
        include!(concat!(env!("OUT_DIR"), "/career_eurocups_c.rs"));
    }

    /// src/career_init.c: a national coach's season's invitation tournament.
    pub(crate) mod career_init_c {
        include!(concat!(env!("OUT_DIR"), "/career_init_c.rs"));
    }

    /// src/world_nationals.c: a classic world's qualifying groups.
    pub(crate) mod world_nationals_c {
        include!(concat!(env!("OUT_DIR"), "/world_nationals_c.rs"));
    }

    /// src/career_transfer_market.c (data): the career's offers.
    pub(crate) mod career_transfer_market_c {
        include!(concat!(env!("OUT_DIR"), "/career_transfer_market_c.rs"));
    }

    /// src/career_foreign_market.c (data): the foreign market's pool.
    pub(crate) mod career_foreign_market_c {
        include!(concat!(env!("OUT_DIR"), "/career_foreign_market_c.rs"));
    }

    /// src/career_key_cache.c (data): the career's calendar's buffer.
    pub(crate) mod career_key_cache_c {
        include!(concat!(env!("OUT_DIR"), "/career_key_cache_c.rs"));
    }

    /// src/career_season_info.c (data): the manager's record of each season.
    pub(crate) mod career_season_info_c {
        include!(concat!(env!("OUT_DIR"), "/career_season_info_c.rs"));
    }

    /// src/career_selector_state.c: the wages' divisor.
    pub(crate) mod career_selector_state_c {
        include!(concat!(env!("OUT_DIR"), "/career_selector_state_c.rs"));
    }

    /// src/career_status_flags.c.
    pub(crate) mod career_status_flags_c {
        include!(concat!(env!("OUT_DIR"), "/career_status_flags_c.rs"));
    }

    /// src/career_params.c (data): the career's params.
    pub(crate) mod career_params_c {
        include!(concat!(env!("OUT_DIR"), "/career_params_c.rs"));
    }

    /// src/career_team_buffers.c (data): the career club's record.
    pub(crate) mod career_team_buffers_c {
        include!(concat!(env!("OUT_DIR"), "/career_team_buffers_c.rs"));
    }

    /// src/save_format_json.c: the career's scalars' table.
    pub(crate) mod save_format_json_c {
        include!(concat!(env!("OUT_DIR"), "/save_format_json_c.rs"));
    }

    /// src/tactics_data.c (data): the tactics table and the price tables.
    pub(crate) mod tactics_data_c {
        include!(concat!(env!("OUT_DIR"), "/tactics_data_c.rs"));
    }

    /// src/career_team_scalars.c (data): the career club's players.
    pub(crate) mod career_team_scalars_c {
        include!(concat!(env!("OUT_DIR"), "/career_team_scalars_c.rs"));
    }

    /// src/career_teams.c: a tournament's next stage.
    pub(crate) mod career_teams_c {
        include!(concat!(env!("OUT_DIR"), "/career_teams_c.rs"));
    }

    /// src/fixture_rounds.c: a world's odd round robins as real rounds.
    pub(crate) mod fixture_rounds_c {
        include!(concat!(env!("OUT_DIR"), "/fixture_rounds_c.rs"));
    }

    /// src/fixture_data.c (data): the original's round robins.
    pub(crate) mod fixture_data_c {
        include!(concat!(env!("OUT_DIR"), "/fixture_data_c.rs"));
    }

    /// src/swos_data_typed_stubs.c (data): the match's money's writes nothing reads.
    pub(crate) mod swos_data_typed_stubs_c {
        include!(concat!(env!("OUT_DIR"), "/swos_data_typed_stubs_c.rs"));
    }

    /// src/career_comp_copies.c (data): the career's contests' copies the season changes.
    pub(crate) mod career_comp_copies_c {
        include!(concat!(env!("OUT_DIR"), "/career_comp_copies_c.rs"));
    }

    /// src/swos_amiga_ptr_imports.c (data): the round robins by size, the divisions' default
    /// names, the lists of records, the tournament's state.
    pub(crate) mod swos_amiga_ptr_imports_c {
        include!(concat!(env!("OUT_DIR"), "/swos_amiga_ptr_imports_c.rs"));
    }

    /// src/string_symbols.c (data): the compiled strings by name.
    pub(crate) mod string_symbols_c {
        include!(concat!(env!("OUT_DIR"), "/string_symbols_c.rs"));
    }

    /// src/swos_amiga_strings.c (data): the name a running competition's reset writes.
    pub(crate) mod swos_amiga_strings_c {
        include!(concat!(env!("OUT_DIR"), "/swos_amiga_strings_c.rs"));
    }

    /// src/swos_data_bulk_imports.c (data): the European Championships' round robin.
    pub(crate) mod swos_data_bulk_imports_c {
        include!(concat!(env!("OUT_DIR"), "/swos_data_bulk_imports_c.rs"));
    }

    /// src/league_split.c.
    pub(crate) mod league_split_c {
        include!(concat!(env!("OUT_DIR"), "/league_split_c.rs"));
    }

    /// src/league_playoffs.c.
    pub(crate) mod league_playoffs_c {
        include!(concat!(env!("OUT_DIR"), "/league_playoffs_c.rs"));
    }

    /// src/team_pool.c.
    pub(crate) mod team_pool_c {
        include!(concat!(env!("OUT_DIR"), "/team_pool_c.rs"));
    }

    /// src/squad_extras.c.
    pub(crate) mod squad_extras_c {
        include!(concat!(env!("OUT_DIR"), "/squad_extras_c.rs"));
    }

    /// src/cpu_repl.c.
    pub(crate) mod cpu_repl_c {
        include!(concat!(env!("OUT_DIR"), "/cpu_repl_c.rs"));
    }

    /// src/bteam.c.
    pub(crate) mod bteam_c {
        include!(concat!(env!("OUT_DIR"), "/bteam_c.rs"));
    }

    /// src/long_bench.c.
    pub(crate) mod long_bench_c {
        include!(concat!(env!("OUT_DIR"), "/long_bench_c.rs"));
    }

    /// src/world_benches.c.
    pub(crate) mod world_benches_c {
        include!(concat!(env!("OUT_DIR"), "/world_benches_c.rs"));
    }

    /// src/world_finance.c.
    pub(crate) mod world_finance_c {
        include!(concat!(env!("OUT_DIR"), "/world_finance_c.rs"));
    }

    /// src/world_cupd.c: a world's level cup, renamed `upstream_*`.
    pub(crate) mod world_cupd_c {
        include!(concat!(env!("OUT_DIR"), "/world_cupd_c.rs"));
    }

    /// src/season_extra.c: a season's lines past the record's four, renamed `upstream_*`.
    pub(crate) mod season_extra_c {
        include!(concat!(env!("OUT_DIR"), "/season_extra_c.rs"));
    }

    /// src/ic2026.c: a world's first season's cup, renamed `upstream_*`.
    pub(crate) mod ic2026_c {
        include!(concat!(env!("OUT_DIR"), "/ic2026_c.rs"));
    }

    /// src/world_supercup.c: a world's Super Cups, renamed `upstream_*`.
    pub(crate) mod world_supercup_c {
        include!(concat!(env!("OUT_DIR"), "/world_supercup_c.rs"));
    }

    /// src/state_sim.c: the Mod's states simulated.
    pub(crate) mod state_sim_c {
        include!(concat!(env!("OUT_DIR"), "/state_sim_c.rs"));
    }

    /// src/state_pool.c: the Mod's state pools.
    pub(crate) mod state_pool_c {
        include!(concat!(env!("OUT_DIR"), "/state_pool_c.rs"));
    }

    /// src/states.c: a world's state championships.
    pub(crate) mod states_c {
        include!(concat!(env!("OUT_DIR"), "/states_c.rs"));
    }

    /// src/world_rules.c.
    pub(crate) mod world_rules_c {
        include!(concat!(env!("OUT_DIR"), "/world_rules_c.rs"));
    }

    /// src/league_groups.c.
    pub(crate) mod league_groups_c {
        include!(concat!(env!("OUT_DIR"), "/league_groups_c.rs"));
    }

    /// src/league_phase.c.
    pub(crate) mod league_phase_c {
        include!(concat!(env!("OUT_DIR"), "/league_phase_c.rs"));
    }

    /// src/world_cups.c.
    pub(crate) mod world_cups_c {
        include!(concat!(env!("OUT_DIR"), "/world_cups_c.rs"));
    }

    /// src/game_state.c.
    pub(crate) mod game_state_c {
        include!(concat!(env!("OUT_DIR"), "/game_state_c.rs"));
    }

    /// src/match_setup.c.
    pub(crate) mod match_setup_c {
        include!(concat!(env!("OUT_DIR"), "/match_setup_c.rs"));
    }

    /// src/referee.c.
    pub(crate) mod referee_c {
        include!(concat!(env!("OUT_DIR"), "/referee_c.rs"));
    }

    /// src/headers.c.
    pub(crate) mod headers_c {
        include!(concat!(env!("OUT_DIR"), "/headers_c.rs"));
    }

    /// src/goalkeeper.c.
    pub(crate) mod goalkeeper_c {
        include!(concat!(env!("OUT_DIR"), "/goalkeeper_c.rs"));
    }

    /// src/game_hud.c.
    pub(crate) mod game_hud_c {
        include!(concat!(env!("OUT_DIR"), "/game_hud_c.rs"));
    }

    /// src/game_init.c.
    pub(crate) mod game_init_c {
        include!(concat!(env!("OUT_DIR"), "/game_init_c.rs"));
    }

    /// src/game_timers.c.
    pub(crate) mod game_timers_c {
        include!(concat!(env!("OUT_DIR"), "/game_timers_c.rs"));
    }

    /// src/adverts.c.
    pub(crate) mod adverts_c {
        include!(concat!(env!("OUT_DIR"), "/adverts_c.rs"));
    }

    /// src/input.c.
    pub(crate) mod input_c {
        include!(concat!(env!("OUT_DIR"), "/input_c.rs"));
    }

    /// src/animated_patterns.c.
    pub(crate) mod animated_patterns_c {
        include!(concat!(env!("OUT_DIR"), "/animated_patterns_c.rs"));
    }

    /// src/goal_scored.c.
    pub(crate) mod goal_scored_c {
        include!(concat!(env!("OUT_DIR"), "/goal_scored_c.rs"));
    }

    /// src/update_players.c.
    pub(crate) mod update_players_c {
        include!(concat!(env!("OUT_DIR"), "/update_players_c.rs"));
    }

    /// src/player_positioning.c.
    pub(crate) mod player_positioning_c {
        include!(concat!(env!("OUT_DIR"), "/player_positioning_c.rs"));
    }

    /// src/sfx_crowd.c.
    pub(crate) mod sfx_crowd_c {
        include!(concat!(env!("OUT_DIR"), "/sfx_crowd_c.rs"));
    }

    /// src/player_anim.c.
    pub(crate) mod player_anim_c {
        include!(concat!(env!("OUT_DIR"), "/player_anim_c.rs"));
    }

    /// src/camera.c.
    pub(crate) mod camera_c {
        include!(concat!(env!("OUT_DIR"), "/camera_c.rs"));
    }

    /// src/move_camera.c.
    pub(crate) mod move_camera_c {
        include!(concat!(env!("OUT_DIR"), "/move_camera_c.rs"));
    }

    /// src/stoppage.c.
    pub(crate) mod stoppage_c {
        include!(concat!(env!("OUT_DIR"), "/stoppage_c.rs"));
    }

    /// src/ai.c.
    pub(crate) mod ai_c {
        include!(concat!(env!("OUT_DIR"), "/ai_c.rs"));
    }

    /// src/ball_possession.c.
    pub(crate) mod ball_possession_c {
        include!(concat!(env!("OUT_DIR"), "/ball_possession_c.rs"));
    }

    /// src/ball_physics.c.
    pub(crate) mod ball_physics_c {
        include!(concat!(env!("OUT_DIR"), "/ball_physics_c.rs"));
    }

    /// src/team_control.c.
    pub(crate) mod team_control_c {
        include!(concat!(env!("OUT_DIR"), "/team_control_c.rs"));
    }

    /// src/tackle_foul.c.
    pub(crate) mod tackle_foul_c {
        include!(concat!(env!("OUT_DIR"), "/tackle_foul_c.rs"));
    }

    /// src/sprites.c.
    pub(crate) mod sprites_c {
        include!(concat!(env!("OUT_DIR"), "/sprites_c.rs"));
    }

    /// src/game_loop.c.
    pub(crate) mod game_loop_c {
        include!(concat!(env!("OUT_DIR"), "/game_loop_c.rs"));
    }

    /// src/menu_system.c.
    pub(crate) mod menu_system_c {
        include!(concat!(env!("OUT_DIR"), "/menu_system_c.rs"));
    }

    /// src/match_step.c.
    pub(crate) mod match_step_c {
        include!(concat!(env!("OUT_DIR"), "/match_step_c.rs"));
    }

    /// src/bench_subs.c.
    pub(crate) mod bench_subs_c {
        include!(concat!(env!("OUT_DIR"), "/bench_subs_c.rs"));
    }

    /// src/player_sprites.c.
    pub(crate) mod player_sprites_c {
        include!(concat!(env!("OUT_DIR"), "/player_sprites_c.rs"));
    }

    /// src/teams.c.
    pub(crate) mod teams_c {
        include!(concat!(env!("OUT_DIR"), "/teams_c.rs"));
    }

    /// src/training_match.c: the club's trialists at a season's start.
    pub(crate) mod training_match_c {
        include!(concat!(env!("OUT_DIR"), "/training_match_c.rs"));
    }

    /// src/highlight.c.
    pub(crate) mod highlight_c {
        include!(concat!(env!("OUT_DIR"), "/highlight_c.rs"));
    }

    /// src/kit_variants.c.
    pub(crate) mod kit_variants_c {
        include!(concat!(env!("OUT_DIR"), "/kit_variants_c.rs"));
    }

    /// src/team_colors.c.
    pub(crate) mod team_colors_c {
        include!(concat!(env!("OUT_DIR"), "/team_colors_c.rs"));
    }

    /// src/fade.c.
    pub(crate) mod fade_c {
        include!(concat!(env!("OUT_DIR"), "/fade_c.rs"));
    }

    /// src/statistics.c.
    pub(crate) mod statistics_c {
        include!(concat!(env!("OUT_DIR"), "/statistics_c.rs"));
    }

    /// src/sim_state.c.
    pub(crate) mod sim_state_c {
        include!(concat!(env!("OUT_DIR"), "/sim_state_c.rs"));
    }

    /// src/uefa_coef.c.
    pub(crate) mod uefa_coef_c {
        include!(concat!(env!("OUT_DIR"), "/uefa_coef_c.rs"));
    }

    /// src/uefa_access.c.
    pub(crate) mod uefa_access_c {
        include!(concat!(env!("OUT_DIR"), "/uefa_access_c.rs"));
    }

    /// src/world_conti.c.
    pub(crate) mod world_conti_c {
        include!(concat!(env!("OUT_DIR"), "/world_conti_c.rs"));
    }

    /// src/conti_season.c.
    pub(crate) mod conti_season_c {
        include!(concat!(env!("OUT_DIR"), "/conti_season_c.rs"));
    }

    /// src/cup_record.c.
    pub(crate) mod cup_record_c {
        include!(concat!(env!("OUT_DIR"), "/cup_record_c.rs"));
    }

    /// src/world_playoff.c.
    pub(crate) mod world_playoff_c {
        include!(concat!(env!("OUT_DIR"), "/world_playoff_c.rs"));
    }

    /// src/world_winners.c.
    pub(crate) mod world_winners_c {
        include!(concat!(env!("OUT_DIR"), "/world_winners_c.rs"));
    }

    /// src/swos_globals.c (data): the career's European candidates' grids.
    pub(crate) mod swos_globals_c {
        include!(concat!(env!("OUT_DIR"), "/swos_globals_c.rs"));
    }
}

/// Calls `call`, turning upstream's halt into its reason code.
fn halting(call: impl FnOnce()) -> Result<(), u16> {
    catch_unwind(AssertUnwindSafe(call)).map_err(|payload| {
        match payload.downcast::<UpstreamPanic>() {
            Ok(halt) => halt.0,
            Err(other) => resume_unwind(other),
        }
    })
}

/// Resets the globals the units touch to upstream's values, and keeps every stub linked.
pub(crate) fn reset() {
    appended::install();
    stubs::reset();
    conti::reset();
    league_split::reset();
    league_playoffs::reset();
    league_phase::reset();
    states::reset();
    uefa_coef::reset();
    sim_play::reset();
    rng::reset();
    style::reset();
    world_rules::reset();
    world_finance::reset();
    squad_extras::reset();
    national_job::reset();
    black_box(stubs::PanicHaltLoop as extern "C-unwind" fn() -> !);
    black_box(call_up::upstream_ContestMenuOnReturn as extern "C-unwind" fn());
    black_box(call_up::upstream_SetNationalSelectorButtons as extern "C-unwind" fn());
    black_box(call_up::DataJson_CountryHasTeamFile as extern "C-unwind" fn(_) -> _);
    call_up::keep_unreached();
    black_box(
        bindings::league_playoffs_c::LeaguePlayoffs_Decide as unsafe extern "C-unwind" fn(_, _, _),
    );
    black_box(bindings::team_pool_c::TeamPool_Area as unsafe extern "C-unwind" fn(_, _, _, _) -> _);
    black_box(bindings::league_groups_c::LeagueGroups_Apply as unsafe extern "C-unwind" fn(_, _));
    black_box(
        bindings::career_teams_c::DIY_AdvanceToNextCompetitionSlot
            as unsafe extern "C-unwind" fn(),
    );
    black_box(stubs::TacticsData_SelectRelease as extern "C-unwind" fn(_));
    black_box(stubs::Tweaks_On as extern "C-unwind" fn(_) -> _);
    black_box(stubs::World_Current as extern "C-unwind" fn() -> _);
    black_box(conti_season::World_ContiSpec as extern "C-unwind" fn() -> _);
    black_box(conti_season::World_ContiCups as unsafe extern "C-unwind" fn(_) -> _);
    black_box(conti_season::Ic2026_Winner as extern "C-unwind" fn() -> _);
    black_box(world_finance::Int2Pounds as unsafe extern "C-unwind" fn(_, _));
    black_box(
        squad_extras::DataJson_LoadTeamExtras as unsafe extern "C-unwind" fn(_, _, _, _) -> _,
    );
    black_box(squad_extras::BTeam_Holds as extern "C-unwind" fn(_, _) -> _);
    black_box(squad_extras::SquadExtras_Left as unsafe extern "C-unwind" fn(_, _, _));
    black_box(squad_extras::ModApi_Setting as extern "C-unwind" fn(_, _, _) -> _);
    black_box(squad_extras::SquadExtras_Count as extern "C-unwind" fn(_) -> _);
    black_box(b_team::DataJson_LoadTeamBorn as unsafe extern "C-unwind" fn(_, _, _, _) -> _);
    black_box(engine::World_SeasonYear as extern "C-unwind" fn(_) -> _);
    black_box(stubs::LeaguePhase_InstallCups as extern "C-unwind" fn(_));
    black_box(stubs::World_SyncSecondFiles as extern "C-unwind" fn());
    black_box(stubs::LeaguePhase_Sort as extern "C-unwind" fn() -> _);
    black_box(stubs::World_LeagueSplits as unsafe extern "C-unwind" fn(_) -> _);
    black_box(stubs::WorldPlayoff_StageEnded as extern "C-unwind" fn(_, _, _, _));
    black_box(stubs::VerifyTeamLoaded as extern "C-unwind" fn(_) -> _);
    black_box(stubs::SuperCup_UefaTie as extern "C-unwind" fn() -> _);
    black_box(stubs::WorldCups_CupMade as unsafe extern "C-unwind" fn(_));
    black_box(stubs::LeaguePhase_StageDays as extern "C-unwind" fn(_, _, _) -> _);
    black_box(stubs::States_StageDays as extern "C-unwind" fn(_, _, _) -> _);
    black_box(stubs::LeaguePhase_StageStart as extern "C-unwind" fn());
    black_box(stubs::LeaguePhase_KnockoutDraw as extern "C-unwind" fn(_, _) -> _);
    black_box(stubs::States_StageStart as extern "C-unwind" fn());
    black_box(stubs::States_KnockoutStart as extern "C-unwind" fn());
    black_box(stubs::InitInGameTeams_WithMatchParam as unsafe extern "C-unwind" fn(_, _));
    black_box(stubs::WorldRules_CpuCountdown as extern "C-unwind" fn(_) -> _);
    black_box(stubs::SetupPlayers as extern "C-unwind" fn(_, _, _, _, _, _));
    black_box(stubs::CupRecord_Match as extern "C-unwind" fn(_, _, _, _, _, _, _, _));
    black_box(
        stubs::UpdateCareerPlayersFormAfterMatch as unsafe extern "C-unwind" fn(_, _, _, _, _),
    );
    black_box(stubs::BeginContractNegotiationSequence as unsafe extern "C-unwind" fn(_, _, _));
    black_box(
        stubs::Career_UpdateStatsAfterMatch as unsafe extern "C-unwind" fn(_, _, _, _, _, _, _),
    );
    black_box(stubs::ModHooks_CareerEvent as extern "C-unwind" fn(_, _, _, _));
    black_box(stubs::LongBench_LeagueMatch as extern "C-unwind" fn(_));
    black_box(stubs::CalculateViewResult as unsafe extern "C-unwind" fn(_, _, _, _, _, _, _, _, _));
    black_box(
        played::InitializeInGameTeamsAndStartGame as extern "C-unwind" fn(_, _, _, _, _, _, _),
    );
    black_box(stubs::LeaguePhase_Pair as extern "C-unwind" fn(_, _) -> _);
    black_box(stubs::States_Pair as extern "C-unwind" fn(_, _) -> _);
    black_box(stubs::LeaguePhase_Result as extern "C-unwind" fn(_, _, _, _));
    black_box(stubs::ExtraTimeSecondPhaseScoring as unsafe extern "C-unwind" fn(_, _));
    black_box(stubs::PenaltyShootoutScorerPair as unsafe extern "C-unwind" fn(_, _));
    black_box(stubs::WorldPlayoff_LevelWinner as extern "C-unwind" fn(_, _) -> _);
    black_box(stubs::WorldPlayoff_TieDecided as extern "C-unwind" fn(_, _, _));
    black_box(stubs::WorldCups_TieDecided as extern "C-unwind" fn(_, _, _));
    black_box(stubs::CupD_TieDecided as extern "C-unwind" fn(_, _, _));
    black_box(stubs::SuperCup_TieDecided as extern "C-unwind" fn(_, _, _));
    black_box(stubs::UefaQual_TieDecided as extern "C-unwind" fn(_, _, _));
    black_box(stubs::Conti_TieDecided as extern "C-unwind" fn(_, _, _));
    black_box(stubs::UefaPrize_CupWon as extern "C-unwind" fn(_, _));
    black_box(stubs::WorldPlayoff_ArrangeNextRound as extern "C-unwind" fn());
    black_box(stubs::WorldCups_ArrangeNextRound as extern "C-unwind" fn());
    black_box(stubs::CupD_ArrangeNextRound as extern "C-unwind" fn());
    black_box(stubs::WorldPlayoff_RoundSize as extern "C-unwind" fn());
    black_box(stubs::WorldPlayoff_StageTitle as extern "C-unwind" fn(_) -> _);
    black_box(stubs::WorldPlayoff_WinnerOf as unsafe extern "C-unwind" fn(_, _, _) -> _);
    black_box(stubs::WorldPlayoff_ItalianResult as unsafe extern "C-unwind" fn(_, _) -> _);
    black_box(stubs::WorldCups_RoundStringIndex as extern "C-unwind" fn(_, _, _) -> _);
    black_box(stubs::WorldPlayoff_RoundName as extern "C-unwind" fn(_, _) -> _);
    black_box(stubs::WorldPlayoff_CareerLeagueEnded as extern "C-unwind" fn() -> _);
    black_box(stubs::CupD_InSlot4 as extern "C-unwind" fn() -> _);
    black_box(stubs::SuperCup_InSlot4 as extern "C-unwind" fn() -> _);
    black_box(stubs::DrawMenu as extern "C-unwind" fn());
    black_box(stubs::DrawMenuItem as extern "C-unwind" fn(_));
    black_box(stubs::CallDrawMultipleItems as extern "C-unwind" fn(_, _));
    black_box(stubs::CallDrawMenuItem as extern "C-unwind" fn(_));
    black_box(
        stubs::DIYLeagueTournament_EnsureCurrentFixtureVisible as extern "C-unwind" fn() -> _,
    );
    stubs::keep_menus_drawing();
    black_box(stubs::StringCopy as unsafe extern "C-unwind" fn(_, _) -> _);
    black_box(stubs::LeaguePhase_GroupsEnd as extern "C-unwind" fn(_, _));
    black_box(stubs::Conti_GroupsEnd as extern "C-unwind" fn(_, _));
    black_box(stubs::States_GroupsEnd as extern "C-unwind" fn(_, _));
    black_box(stubs::States_KnockoutEnd as extern "C-unwind" fn());
    black_box(stubs::LeaguePhase_Showing as extern "C-unwind" fn() -> _);
    black_box(bindings::match_sim_c::CalcTeamViewOffset as unsafe extern "C-unwind" fn(_) -> _);
    black_box(
        bindings::match_sim_c::CalcTeamPriceRankPercentOffset
            as unsafe extern "C-unwind" fn(_, _) -> _,
    );
    black_box(
        bindings::match_sim_c::InitPlayerRemapTableForTeam as unsafe extern "C-unwind" fn(_, _),
    );
    black_box(
        bindings::career_status_c::GetNumberOfAvailablePlayers
            as unsafe extern "C-unwind" fn(_, _, _) -> _,
    );
    black_box(
        bindings::career_status_c::GetNumberOfAvailableSubstitutes
            as unsafe extern "C-unwind" fn(_, _) -> _,
    );
    black_box(stubs::ReplayTest_Armed as extern "C-unwind" fn() -> _);
    black_box(stubs::ShouldApplyRandomPlayerStatusAfterSim as extern "C-unwind" fn() -> _);
    black_box(stubs::WorldRules_CpuLineupsBegin as extern "C-unwind" fn(_, _, _, _));
    black_box(stubs::WorldRules_CpuLineupsEnd as extern "C-unwind" fn(_));
    black_box(stubs::WorldRules_GkAfterSim as extern "C-unwind" fn(_, _));
    black_box(
        bindings::career_status_c::Career_ApplyPostMatchPlayerStatModsIfCareerTeam
            as unsafe extern "C-unwind" fn(_, _),
    );
    black_box(bindings::menus_c::InitializeTacticsPositions as unsafe extern "C-unwind" fn());
    black_box(stubs::LongBench_FrOrder as extern "C-unwind" fn(_, _) -> _);
    black_box(stubs::LongBench_InitPlace as extern "C-unwind" fn(_, _, _));
    black_box(stubs::GetTeamPointer as extern "C-unwind" fn(_) -> _);
    black_box(stubs::ShowMenu as extern "C-unwind" fn(_));
    black_box(stubs::Stadium_LongBenchPages as extern "C-unwind" fn(_));
    black_box(
        bindings::career_status_c::Career_UpdateSinglePlayerPostMatchStats
            as unsafe extern "C-unwind" fn(_),
    );
    black_box(stubs::SquadExtras_BenchRecord as extern "C-unwind" fn(_, _) -> _);
    black_box(stubs::WorldRules_CpuOpen as extern "C-unwind" fn(_) -> _);
    black_box(stubs::WorldRules_CpuAny as extern "C-unwind" fn() -> _);
    black_box(stubs::WorldRules_CpuDay as extern "C-unwind" fn());
    black_box(stubs::WorldRules_GkAfterMatch as extern "C-unwind" fn(_, _));
    black_box(level_cup::upstream_Career_RetireSlotCalendarEntries as extern "C-unwind" fn(_));
    black_box(
        uefa_qual::upstream_Career_AppendTeamToEuroCupListN as unsafe extern "C-unwind" fn(_, _),
    );
    black_box(uefa_qual::upstream_Career_AppendTeamToTmdTeamPool as unsafe extern "C-unwind" fn(_));
    black_box(
        uefa_qual::upstream_Career_SelectEuroCupSlotIfTeamParticipates
            as extern "C-unwind" fn(_, _) -> _,
    );
    black_box(
        level_cup::upstream_Career_SetCurrentCompetitionSlot
            as unsafe extern "C-unwind" fn(_, _, _, _),
    );
    black_box(
        level_cup::upstream_Career_LoadCompetitionSlotStateFromBuffer as extern "C-unwind" fn(_),
    );
    black_box(
        level_cup::upstream_Career_StoreCompetitionSlotStateToBuffer as extern "C-unwind" fn(_),
    );
    black_box(level_cup::upstream_DIY_BuildTeamSelectionPointerCache as extern "C-unwind" fn());
    black_box(
        level_cup::upstream_DIY_UpdateCompetitionProgressOrAdvanceSlot as extern "C-unwind" fn(_),
    );
    black_box(
        level_cup::upstream_AppendTeamsToSelectionFromTmdOrTeamFile
            as extern "C-unwind" fn(_, _, _),
    );
    black_box(level_cup::upstream_GetCurrentSeasonPointer as extern "C-unwind" fn() -> _);
    black_box(level_cup::upstream_Career_SlotInCalendar as extern "C-unwind" fn(_) -> _);
    black_box(stubs::ModApi_SettingInt as unsafe extern "C-unwind" fn(_, _, _) -> _);
    black_box(stubs::ModApi_SetSetting as extern "C-unwind" fn(_, _, _) -> _);
    black_box(stubs::ReplayTest_Running as extern "C-unwind" fn() -> _);
    black_box(stubs::Rollback_Enabled as extern "C-unwind" fn() -> _);
}
