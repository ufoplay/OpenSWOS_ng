//! A case's career as upstream's writer saves it (src/save_format_json.c
//! `SaveJson_WriteCareer`, on the oracle's globals) and as `openswos_core::career::save` saves
//! ours: alike, field by field; ours loaded and saved again alike.

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_career_save_resource::{CareerSave, CareerSaveFormat};
use openswos_common::Importer;
use openswos_core::career::params::CareerParams;
use openswos_core::career::save::{SaveWorld, from_save, to_save};
use openswos_core::career::state::CareerState;
use openswos_oracle::Oracle;

/// World 1996-97's tag (`World_Tag`).
const WORLD_1996_97: &[u8] = b"9697";

/// Upstream's save of the oracle's career.
fn upstream_save(oracle: &mut Oracle, id: &str) -> CareerSave {
    let bytes = oracle
        .write_career_save()
        .unwrap_or_else(|error| panic!("{id}: upstream's save: {error:?}"));
    CareerSaveFormat::import(&bytes).unwrap_or_else(|error| panic!("{id}: its save: {error}"))
}

/// Ours' save of `state` and upstream's alike, field by field; the current competition's
/// country upstream's (its record's: the world's, which the career's state does not hold).
pub fn assert_saved(oracle: &mut Oracle, id: &str, state: &CareerState) {
    let theirs = upstream_save(oracle, id);
    let world = SaveWorld {
        tag: WORLD_1996_97,
        national_files: None,
        country: Some(theirs.primary_country_code),
        seasons: CareerParams::default().unsigned(UnsignedKnob::NumSeasons),
    };
    // A case of fewer seasons' rows than the save's (the harness's): upstream's past them.
    let mut padded = state.clone();
    if let Some(rest) = theirs.season_informations.get(state.seasons.len()..) {
        padded.seasons.extend_from_slice(rest);
    }
    let mut ours =
        to_save(&mut padded, &world).unwrap_or_else(|error| panic!("{id}: ours' save: {error}"));
    if state.contests.team_lists.is_empty() {
        // A case of no contests' lists of its own (the harness's default): upstream's copies
        // hold their templates'.
        ours.comp_copy_teamlists
            .clone_from(&theirs.comp_copy_teamlists);
    }
    macro_rules! alike {
        ($($field:ident),* $(,)?) => {
            $(assert!(ours.$field == theirs.$field, "{id}: the save's {}", stringify!($field));)*
        };
    }
    alike!(
        world,
        num_selected_teams,
        national_files,
        season_informations,
        career_years,
        career_scalars,
        competition_overrides,
        comp_copy_dynamic,
        comp_copy_teamlists,
        comp_slots,
        comp_slot_stage,
        comp_slot_stage_cupfull,
        stage_standings,
        stage_score_tab,
        stage_score_agg,
        stage_score_pen,
        secondary_comp_slot_stage,
        secondary_comp_slot_stage_cupfull,
        secondary_comp_slot_stage_standings,
        tertiary_comp_slot_stage,
        tertiary_comp_slot_stage_cupfull,
        tertiary_comp_slot_stage_standings,
        diy_comp_slot_stage,
        diy_comp_slot_stage_cupfull,
        diy_comp_slot_stage_standings,
        euro_comp_slot_stage,
        euro_comp_slot_stage_cupfull,
        euro_comp_slot_stage_standings,
        secondary_league_rows,
        tertiary_league_rows,
        diy_league_rows,
        euro_league_rows,
        cache_strides,
        cache_scores,
        career_team,
        current_team,
        selected_teams,
        selected_teams_parked,
        tmd_teams,
        cup_pick_list,
        career_foreign_market_players,
        transfer_offer_table,
        new_job_offers,
        job_offers,
        career_team_reserves,
        current_team_reserves,
        primary_country_code,
        team_pools,
        world_cups,
        world_cupd,
        world_supercup,
        cup_record,
        world_playoff,
        stage_titles,
        euro_title_holders,
        season_winners,
        ic2026,
        retired_rows,
        season_extra_lines,
        uefa_coef,
        uefa_prizes,
        ffp,
        cpu_replacements,
        squad_extras,
        b_team,
        world_rules,
        exact_continuation,
        uefa_qualifying,
        league_stages,
        state_pools,
        promedio,
        conti_holders,
        conti_edition,
        mods,
    );
    assert!(ours == theirs, "{id}: the save");
    let mut loaded = from_save(&ours).unwrap_or_else(|error| panic!("{id}: ours' load: {error}"));
    let again = to_save(&mut loaded, &world).unwrap_or_else(|error| panic!("{id}: again: {error}"));
    assert!(again == ours, "{id}: the career loaded saves alike");
}
