//! A case's career as upstream's writer saves it (src/save_format_json.c
//! `SaveJson_WriteCareer`, on the oracle's globals) and as `openswos_core::career::save` saves
//! ours: alike, field by field; upstream's save loaded by upstream's loader (`SaveJson_LoadCareer`,
//! its rebuild apart) as ours loads it; the career loaded saved again by both alike.

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_career_save_resource::{CareerSave, CareerSaveFormat};
use openswos_common::Importer;
use openswos_competition_save_resource::{CompetitionKind, CompetitionSaveFormat};
use openswos_core::career::opening::template_contests;
use openswos_core::career::params::CareerParams;
use openswos_core::career::save::competition::{from_competition_save, to_competition_save};
use openswos_core::career::save::world_check::saved_national_files;
use openswos_core::career::save::{SaveWorld, career_years, from_save, to_save};
use openswos_core::career::state::{CareerState, Contests};
use openswos_core::sim::{ModRules, RECORD_LEN};
use openswos_core::world::World;
use openswos_oracle::Oracle;

use super::{load, mask_slot_pointers, read};

/// Upstream's save of the oracle's career: its bytes, read.
fn upstream_save(oracle: &mut Oracle, id: &str) -> (Vec<u8>, CareerSave) {
    let bytes = oracle
        .write_career_save()
        .unwrap_or_else(|error| panic!("{id}: upstream's save: {error:?}"));
    let save =
        CareerSaveFormat::import(&bytes).unwrap_or_else(|error| panic!("{id}: its save: {error}"));
    (bytes, save)
}

/// The career contests' copies as world `world`'s templates make them.
fn templates(world: &World) -> Contests {
    template_contests(world).expect("the templates")
}

/// Upstream's loader of upstream's save `bytes` (read: `save`) on the oracle's globals: the
/// career ours' loader makes of it in world `world`.
fn assert_loaded(
    (oracle, world): (&mut Oracle, &World),
    id: &str,
    (bytes, save): (&[u8], &CareerSave),
) {
    let result = oracle
        .load_career_save(bytes)
        .unwrap_or_else(|code| panic!("{id}: upstream's load halts with {code:#06x}"));
    assert_eq!(result, 0, "{id}: upstream's load");
    assert_eq!(
        oracle.career_years(),
        career_years(save),
        "{id}: the career's seasons loaded"
    );
    let mut ours = from_save(save, templates(world))
        .unwrap_or_else(|error| panic!("{id}: ours' load: {error}"));
    let fields = oracle.career_scalar_fields();
    let mut theirs = read(oracle, &fields).expect("the career read");
    mask_slot_pointers(&mut theirs.scalars, &ours.scalars);
    // What the save does not hold upstream's loader leaves as the memory held it: the season's
    // totals, the transfer market's pool, the selected, parked and market's teams past their
    // counts.
    ours.season = theirs.season;
    ours.markets
        .transfer_pool
        .clone_from(&theirs.markets.transfer_pool);
    // The oracle reads as many of a list's entries as the case set: ours' past them unread.
    ours.teams.tmd.truncate(theirs.teams.tmd.len());
    ours.teams
        .parked
        .records
        .truncate(theirs.teams.parked.records.len());
    ours.contests
        .team_lists
        .truncate(theirs.contests.team_lists.len());
    ours.seasons.truncate(theirs.seasons.len());
    // The world's parts upstream's globals past the career's buffer (the read reads none): the
    // career loaded saved again compares them.
    ours.world = theirs.world.clone();
    let past = |ours: &mut [[u8; RECORD_LEN]], theirs: &[[u8; RECORD_LEN]], count: u16| {
        for (record, held) in ours.iter_mut().zip(theirs).skip(usize::from(count)) {
            *record = *held;
        }
    };
    let selected = ours.scalars.num_selected_teams_inner;
    past(&mut ours.teams.selected, &theirs.teams.selected, selected);
    let tmd = ours.scalars.tmd_team_count;
    past(&mut ours.teams.tmd, &theirs.teams.tmd, tmd);
    let parked = ours.teams.parked.count;
    past(
        &mut ours.teams.parked.records,
        &theirs.teams.parked.records,
        parked,
    );
    assert!(
        theirs == ours,
        "{id}: the career loaded: {}",
        differing(&theirs, &ours)
    );
}

/// The parts of two careers that differ, by name (the scalars' by theirs), each but the scalars
/// with where it first differs.
fn differing(theirs: &CareerState, ours: &CareerState) -> String {
    let scalars = |state: &CareerState| {
        serde_json::to_value(&state.scalars)
            .ok()
            .and_then(|value| value.as_object().cloned())
            .unwrap_or_default()
    };
    let (their_scalars, our_scalars) = (scalars(theirs), scalars(ours));
    let mut parts: Vec<String> = their_scalars
        .iter()
        .filter(|&(name, value)| our_scalars.get(name) != Some(value))
        .map(|(name, _)| format!("scalars.{name}"))
        .collect();
    let mut differs = |name: &str, (their, our): (String, String)| {
        if their != our {
            parts.push(format!("{name}{}", first_difference(&our, &their)));
        }
    };
    let forms = |their: &dyn std::fmt::Debug, our: &dyn std::fmt::Debug| {
        (format!("{their:?}"), format!("{our:?}"))
    };
    differs("club", forms(&theirs.club, &ours.club));
    differs("season", forms(&theirs.season, &ours.season));
    differs("markets", forms(&theirs.markets, &ours.markets));
    differs(
        "teams.selected",
        forms(&theirs.teams.selected, &ours.teams.selected),
    );
    differs("teams.tmd", forms(&theirs.teams.tmd, &ours.teams.tmd));
    differs(
        "teams.current",
        forms(&theirs.teams.current, &ours.teams.current),
    );
    differs("teams.file", forms(&theirs.teams.file, &ours.teams.file));
    differs(
        "teams.parked",
        forms(&theirs.teams.parked, &ours.teams.parked),
    );
    differs("contests", forms(&theirs.contests, &ours.contests));
    differs("seasons", forms(&theirs.seasons, &ours.seasons));
    differs("world", forms(&theirs.world, &ours.world));
    parts.join(", ")
}

/// Where two values' debug forms `ours` and `theirs` part: their tails from shortly before.
fn first_difference(ours: &str, theirs: &str) -> String {
    /// The characters shown of each form before the first that differs.
    const BEFORE: usize = 120;
    /// The characters shown of each form from the first that differs.
    const AFTER: usize = 200;
    let at = ours
        .chars()
        .zip(theirs.chars())
        .take_while(|(our, their)| our == their)
        .count();
    let tail = |form: &str| -> String {
        form.chars()
            .skip(at.saturating_sub(BEFORE))
            .take(BEFORE + AFTER)
            .collect()
    };
    format!("\n  ours   …{}\n  theirs …{}", tail(ours), tail(theirs))
}

/// Ours' save `ours` and upstream's `theirs` alike, field by field (`what`: the saves').
fn assert_alike(id: &str, what: &str, ours: &CareerSave, theirs: &CareerSave) {
    macro_rules! alike {
        ($($field:ident),* $(,)?) => {
            $(assert!(
                ours.$field == theirs.$field,
                "{id}: {what}'s {}: {}",
                stringify!($field),
                first_difference(&format!("{:?}", ours.$field), &format!("{:?}", theirs.$field)),
            );)*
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
    assert!(ours == theirs, "{id}: {what}");
}

/// Ours' save of `state` and upstream's alike, field by field, in world `played` (what its
/// save holds of it as the command line's saves write it); the current competition's country
/// upstream's (its record's: the world's, which the career's state does not hold).
pub fn assert_saved((oracle, played): (&mut Oracle, &World), id: &str, state: &CareerState) {
    let (bytes, theirs) = upstream_save(oracle, id);
    let tag = played.tag().0.as_bytes();
    let world = SaveWorld {
        tag,
        national_files: saved_national_files(played.team_numbering()),
        country: Some(theirs.primary_country_code),
        seasons: CareerParams::default().unsigned(UnsignedKnob::NumSeasons),
        super_cups: played.super_cups().map_or(0, |cups| cups.cups.len()),
        level_cup: played
            .simulated_cups()
            .is_some_and(|cups| cups.level_cup.is_some()),
        // Upstream keeps no split's head-to-head points.
        splits: &[],
        rules: ModRules::NONE,
        exact: None,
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
    assert_alike(id, "the save", &ours, &theirs);
    let years = oracle.career_years();
    // The money's statics upstream's load resets (`WorldFinance_Loaded`): the next cases' as
    // they were.
    let money = oracle.world_money();
    assert_loaded((oracle, played), id, (&bytes, &theirs));
    let mut loaded = from_save(&ours, templates(played))
        .unwrap_or_else(|error| panic!("{id}: ours' load: {error}"));
    let world = SaveWorld {
        seasons: career_years(&ours),
        super_cups: 0,
        level_cup: false,
        ..world
    };
    let again = to_save(&mut loaded, &world).unwrap_or_else(|error| panic!("{id}: again: {error}"));
    let (_, theirs_again) = upstream_save(oracle, id);
    // The career's seasons upstream's loader set: the next cases' as they were.
    oracle.set_career_years(years);
    oracle.set_world_money(&money);
    assert_alike(id, "the career loaded saved", &again, &theirs_again);
    assert_competitions_saved(oracle, tag, id);
}

/// Upstream's competition saves of the career's primary (a preset's, then a DIY competition's)
/// as ours' of the career as read (its world's tag `tag`), the career after the writer alike; each loaded by upstream's
/// loader as ours' loads it over the same career, the next save of the career loaded; the career
/// as it was again after.
fn assert_competitions_saved(oracle: &mut Oracle, tag: &[u8], id: &str) {
    let fields = oracle.career_scalar_fields();
    let before = read(oracle, &fields).expect("the career read");
    let mut career = before.clone();
    for kind in [CompetitionKind::Preset, CompetitionKind::Diy] {
        let bytes = oracle
            .write_competition_save(kind)
            .unwrap_or_else(|error| panic!("{id}: upstream's {kind:?} save: {error}"));
        let theirs = CompetitionSaveFormat::import(&bytes)
            .unwrap_or_else(|error| panic!("{id}: its {kind:?} save: {error}"));
        let mut written = career;
        let ours = to_competition_save(&mut written, kind, tag)
            .unwrap_or_else(|error| panic!("{id}: ours' {kind:?} save: {error}"));
        assert!(
            ours == theirs,
            "{id}: the {kind:?} save: {}",
            first_difference(&format!("{ours:?}"), &format!("{theirs:?}"))
        );
        let mut theirs_written = read(oracle, &fields).expect("the career read");
        mask_slot_pointers(&mut theirs_written.scalars, &written.scalars);
        assert!(
            theirs_written == written,
            "{id}: the career {kind:?} saved: {}",
            differing(&theirs_written, &written)
        );
        let mut loaded = written;
        from_competition_save(&theirs, &mut loaded)
            .unwrap_or_else(|error| panic!("{id}: ours' {kind:?} load: {error}"));
        let result = oracle
            .load_competition_save(&bytes, kind)
            .unwrap_or_else(|code| panic!("{id}: upstream's {kind:?} load halts with {code:#06x}"));
        assert_eq!(result, 0, "{id}: upstream's {kind:?} load");
        let mut theirs_loaded = read(oracle, &fields).expect("the career read");
        mask_slot_pointers(&mut theirs_loaded.scalars, &loaded.scalars);
        assert!(
            theirs_loaded == loaded,
            "{id}: the career {kind:?} loaded: {}",
            differing(&theirs_loaded, &loaded)
        );
        career = loaded;
    }
    load(oracle, &fields, &before).expect("the career restored");
}
