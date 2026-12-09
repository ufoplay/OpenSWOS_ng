//! A competition's save (docs/PLAN.md M8 #4c; upstream src/save_format_json.c
//! `write_competition_buf`, `load_competition_mem`: `SaveJson_WritePreset`, `SaveJson_WriteDIY`,
//! `SaveJson_LoadPreset`, `SaveJson_LoadDIY`): the career's state's primary competition, its
//! teams and the scalars a competition save holds, to and from the save's model
//! (`openswos_competition_save_resource::CompetitionSave`).

use openswos_competition_save_resource::{CompetitionKind, CompetitionSave, CompetitionScalars};
use openswos_save_json_resource::{SaveString, SchemaVersion};

use super::records::team_record;
use super::slots::{comp_slot, competition_overrides, load_primary_standings, primary_stage};
use super::{LoadError, SLOT_NAME, SaveError, cleared, marked, team_written, teams};
use crate::career::slots::{CareerSlot, SlotError};
use crate::career::state::CareerState;
use crate::competition::slot::{SLOT_LEN, SlotBuffer};

/// The competition as upstream's writer leaves it (`write_competition_buf`). Faithful to the
/// original: writing a string clears its bytes past its NUL in memory (`jb_key_str`, the
/// scalars' `FLD_STR`), so a save changes the career: the primary's name (written before its
/// image, which the save then holds so) and the competition's teams' names.
fn written(state: &mut CareerState, teams: usize) {
    if let Some(name) = state.scalars.primary_competition_context.get_mut(SLOT_NAME) {
        cleared(name);
    }
    state
        .teams
        .selected
        .iter_mut()
        .take(teams)
        .for_each(|record| team_written(record));
}

/// The career's state's primary competition as a competition save of kind `kind` (a preset's or
/// a DIY competition's) in the world of tag `tag`: its scalars (the primary's image's name
/// pointers as marks), its slot's typed fields and league table by identity, a tournament's
/// stage, its teams (the header's count of the selection's records). Another world's countries
/// its teams are from (`world_packs`) none: a world's own (#6).
///
/// # Errors
///
/// A [`SaveError`]: [`SaveError::Teams`] for a negative count of teams (upstream writes it as
/// an unsigned number the save's format does not hold).
pub fn to_competition_save(
    state: &mut CareerState,
    kind: CompetitionKind,
    tag: &[u8],
) -> Result<CompetitionSave, SaveError> {
    let count = CareerSlot::Primary.buffer(state)?.competition().num_teams();
    let num_diy_teams = u16::try_from(count).map_err(|_| SaveError::Teams(count))?;
    let teams_saved = usize::from(num_diy_teams);
    if teams_saved > state.teams.selected.len() {
        return Err(SaveError::Counted("diy_teams"));
    }
    written(state, teams_saved);
    let state = &*state;
    let primary = CareerSlot::Primary.buffer(state)?;
    let view = primary.competition();
    let (comp_slot_stage, comp_slot_stage_cupfull, stage_standings, scores) =
        match primary_stage(&primary) {
            Some(stage) => (
                Some(stage.slot),
                Some(stage.cupfull),
                stage.standings,
                stage.scores,
            ),
            None => (None, None, None, None),
        };
    let [stage_score_tab, stage_score_agg, stage_score_pen] = match scores {
        Some([tab, agg, pen]) => [Some(tab), Some(agg), Some(pen)],
        None => [None, None, None],
    };
    Ok(CompetitionSave {
        schema_version: SchemaVersion,
        file_kind: kind,
        world: Some(SaveString(tag.to_vec())),
        num_diy_teams,
        comp_scalars: saved_scalars(state),
        comp_slot: comp_slot(&view),
        competition_overrides: competition_overrides(&view),
        comp_slot_stage,
        comp_slot_stage_cupfull,
        stage_standings,
        stage_score_tab,
        stage_score_agg,
        stage_score_pen,
        world_packs: None,
        diy_teams: teams(&state.teams.selected, teams_saved, "diy_teams")?,
    })
}

/// The scalars a competition save holds (`emit_scalar_table_comp`), the primary's image's name
/// pointers as marks.
fn saved_scalars(state: &CareerState) -> CompetitionScalars {
    let scalars = &state.scalars;
    let mut primary_competition_context = scalars.primary_competition_context.clone();
    marked(&mut primary_competition_context);
    CompetitionScalars {
        tmd_team_count: scalars.tmd_team_count,
        primary_slot_type: scalars.primary_slot_type,
        competition_over: scalars.competition_over,
        diy_preset_name_of_competition: scalars.diy_preset_name_of_competition.clone(),
        major_trophy_bonus_value: scalars.major_trophy_bonus_value,
        num_diy_teams: scalars.num_diy_teams,
        primary_comp_winner_team: scalars.primary_comp_winner_team,
        primary_comp_squad_view_param: scalars.primary_comp_squad_view_param,
        primary_comp_slot_state_a: scalars.primary_comp_slot_state_a,
        primary_comp_slot_state_b: scalars.primary_comp_slot_state_b,
        primary_comp_slot_state_c: scalars.primary_comp_slot_state_c,
        diy_team_min_division_index: scalars.diy_team_min_division_index,
        diy_team_max_division_offset: scalars.diy_team_max_division_offset,
        league_promotion_count: scalars.league_promotion_count,
        league_relegation_count: scalars.league_relegation_count,
        league_warnings_enabled: scalars.league_warnings_enabled,
        game_length: scalars.game_length,
        auto_replays: scalars.auto_replays,
        menu_music: scalars.menu_music,
        auto_save_highlights: scalars.auto_save_highlights,
        all_player_teams_equal: scalars.all_player_teams_equal,
        pitch_type: scalars.pitch_type,
        save_file_version: scalars.save_file_version,
        save_file_amiga_type: scalars.save_file_amiga_type,
        num_selected_teams_inner: scalars.num_selected_teams_inner,
        diy_team_id_list_type_0: scalars.diy_team_id_list_type_0.clone(),
        diy_team_id_list_type_1: scalars.diy_team_id_list_type_1.clone(),
        diy_team_id_list_type_2: scalars.diy_team_id_list_type_2.clone(),
        primary_competition_context,
        team_tactics_user_a: scalars.team_tactics_user_a.clone(),
        team_tactics_user_b: scalars.team_tactics_user_b.clone(),
        team_tactics_user_c: scalars.team_tactics_user_c.clone(),
        team_tactics_user_d: scalars.team_tactics_user_d.clone(),
        team_tactics_user_e: scalars.team_tactics_user_e.clone(),
        team_tactics_user_f: scalars.team_tactics_user_f.clone(),
    }
}

/// The competition save `save` loaded over the career's state (`load_competition_mem`, the
/// world's check the caller's): the scalars it holds in the loader's order (the market's team
/// count, the save's version, the match settings and the user's tactics as saved; the primary's
/// image, which, loaded after them, makes the header's fields and the team id lists its own:
/// `CareerSlot::store`); a tournament's stage of groups the save's lines, each row's team its
/// index ([`load_primary_standings`]); the competition's teams, as many as the header counts and
/// the save holds, the selection's count the header's. The slot's typed fields, its league table
/// and a stage's cup list and scores rewrite what the image holds. What the save does not hold
/// the career keeps: the other slots, the selection past the competition's teams. A knockout
/// stage's team offsets rebuilt from its teams' ids (`VerifyTeamLoaded`) are the load's
/// sequence's (#5).
///
/// # Errors
///
/// A [`LoadError`], the career unchanged: an image of another length than the slot's
/// ([`LoadError::Slot`]), more teams than the selection holds ([`LoadError::TooMany`]).
pub fn from_competition_save(
    save: &CompetitionSave,
    state: &mut CareerState,
) -> Result<(), LoadError> {
    let saved = &save.comp_scalars;
    let image = saved.primary_competition_context.as_slice();
    let image: &[u8; SLOT_LEN] = image.try_into().map_err(|_| SlotError::Len(image.len()))?;
    let mut primary = SlotBuffer::from_image(image);
    let count = primary.competition().num_teams();
    let teams = usize::try_from(count)
        .unwrap_or_default()
        .min(save.diy_teams.len());
    if teams > state.teams.selected.len() {
        return Err(LoadError::TooMany("diy_teams"));
    }
    if let Some(rows) = &save.stage_standings {
        load_primary_standings(&mut primary, rows);
    }
    let scalars = &mut state.scalars;
    scalars.tmd_team_count = saved.tmd_team_count;
    scalars.save_file_version = saved.save_file_version;
    scalars.save_file_amiga_type = saved.save_file_amiga_type;
    scalars.game_length = saved.game_length;
    scalars.auto_replays = saved.auto_replays;
    scalars.menu_music = saved.menu_music;
    scalars.auto_save_highlights = saved.auto_save_highlights;
    scalars.all_player_teams_equal = saved.all_player_teams_equal;
    scalars.pitch_type = saved.pitch_type;
    scalars
        .team_tactics_user_a
        .clone_from(&saved.team_tactics_user_a);
    scalars
        .team_tactics_user_b
        .clone_from(&saved.team_tactics_user_b);
    scalars
        .team_tactics_user_c
        .clone_from(&saved.team_tactics_user_c);
    scalars
        .team_tactics_user_d
        .clone_from(&saved.team_tactics_user_d);
    scalars
        .team_tactics_user_e
        .clone_from(&saved.team_tactics_user_e);
    scalars
        .team_tactics_user_f
        .clone_from(&saved.team_tactics_user_f);
    CareerSlot::Primary.store(state, &primary);
    for (record, team) in state
        .teams
        .selected
        .iter_mut()
        .zip(&save.diy_teams)
        .take(teams)
    {
        *record = team_record(team);
    }
    state.scalars.num_selected_teams_inner = count.cast_unsigned();
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_career_save_resource::SaveTactics;
    use openswos_common::FixedName;

    use super::*;
    use crate::career::roster::tests::career;
    use crate::career::save::records::save_team;
    use crate::career::save::slots::tests::tournament_slot;
    use crate::competition::running::{NAME_POINTER, NAMED};
    use crate::sim::RECORD_LEN;

    /// A team record's name (`teamName` at 5).
    const TEAM_NAME_AT: usize = 5;

    /// The fixtures' world's tag.
    const TAG: &[u8] = b"9697";

    /// The fixtures' match length (a setting the save carries).
    const GAME_LENGTH: u16 = 3;

    /// A name of two characters with a byte past its NUL.
    const NAME: &[u8; 4] = b"AB\0Z";

    /// The shared career, its primary a league of `teams` teams named [`NAME`], `selected`
    /// records selected (the fixture's first, the rest its copies of another first byte).
    fn league_career(teams: i16, selected: u8) -> CareerState {
        let mut state = career();
        state.scalars.primary_competition_context[SLOT_NAME.start..SLOT_NAME.start + NAME.len()]
            .copy_from_slice(NAME);
        let mut primary = CareerSlot::Primary.buffer(&state).expect("a slot");
        let mut league = primary.competition();
        league.set_num_teams(teams);
        primary.store(&league, &primary.tournament());
        CareerSlot::Primary.store(&mut state, &primary);
        state.scalars.game_length = GAME_LENGTH;
        let first = state.teams.selected[0];
        for other in 1..selected {
            let mut record = first;
            record[0] = other;
            state.teams.selected.push(record);
        }
        state
    }

    #[test]
    fn a_competition_saves_its_primary_its_teams_and_settings_and_loads_them_back() {
        let mut state = league_career(1, 2);
        let save = to_competition_save(&mut state, CompetitionKind::Diy, TAG).expect("a save");
        assert_eq!(save.file_kind, CompetitionKind::Diy);
        assert_eq!(save.world, Some(SaveString(TAG.to_vec())));
        assert_eq!((save.num_diy_teams, save.diy_teams.len()), (1, 1));
        assert_eq!(save.comp_scalars.game_length, GAME_LENGTH);
        assert_eq!(save.comp_slot_stage, None, "a league's");
        assert_eq!(
            &state.scalars.primary_competition_context[SLOT_NAME][..NAME.len()],
            b"AB\0\0",
            "the name's tail cleared in the career"
        );
        assert_eq!(
            save.comp_scalars.primary_competition_context,
            state.scalars.primary_competition_context,
            "the image as the career holds it"
        );
        let mut loaded = career();
        let kept = [1; RECORD_LEN];
        loaded.teams.selected.push(kept);
        from_competition_save(&save, &mut loaded).expect("loaded");
        assert_eq!(loaded.scalars.game_length, GAME_LENGTH);
        assert_eq!(
            loaded.scalars.primary_competition_context,
            state.scalars.primary_competition_context
        );
        assert_eq!(
            loaded.scalars.num_diy_teams, 1,
            "the header's, from the image"
        );
        assert_eq!(loaded.teams.selected[0], state.teams.selected[0]);
        assert_eq!(
            loaded.teams.selected[1], kept,
            "past the competition's teams"
        );
        assert_eq!(loaded.scalars.num_selected_teams_inner, 1);
    }

    #[test]
    fn a_load_takes_every_scalar_the_save_holds() {
        let mut state = league_career(1, 1);
        state.scalars.tmd_team_count = 2;
        state.scalars.save_file_version = 2;
        state.scalars.save_file_amiga_type = 2;
        state.scalars.auto_replays = 2;
        state.scalars.menu_music = 2;
        state.scalars.auto_save_highlights = 2;
        state.scalars.all_player_teams_equal = 2;
        state.scalars.pitch_type = 2;
        let mut tactics = SaveTactics::default();
        tactics.0.name = FixedName::from_text("USER").expect("a name");
        for user in [
            &mut state.scalars.team_tactics_user_a,
            &mut state.scalars.team_tactics_user_b,
            &mut state.scalars.team_tactics_user_c,
            &mut state.scalars.team_tactics_user_d,
            &mut state.scalars.team_tactics_user_e,
            &mut state.scalars.team_tactics_user_f,
        ] {
            user.clone_from(&tactics);
        }
        let save = to_competition_save(&mut state, CompetitionKind::Diy, TAG).expect("a save");
        let mut loaded = career();
        from_competition_save(&save, &mut loaded).expect("loaded");
        assert_eq!(saved_scalars(&loaded), save.comp_scalars);
    }

    #[test]
    fn the_writer_clears_the_teams_names_tails_and_marks_the_name_pointer() {
        let mut state = league_career(1, 1);
        let name = TEAM_NAME_AT..TEAM_NAME_AT + NAME.len();
        state.teams.selected[0][name.clone()].copy_from_slice(NAME);
        state.scalars.primary_competition_context[NAME_POINTER.start] = 1;
        state.scalars.primary_competition_context[NAME_POINTER.start + 1] = 1;
        let save = to_competition_save(&mut state, CompetitionKind::Diy, TAG).expect("a save");
        assert_eq!(&state.teams.selected[0][name], b"AB\0\0");
        assert_eq!(
            save.diy_teams[0],
            save_team(&state.teams.selected[0]).expect("a team")
        );
        let image = &save.comp_scalars.primary_competition_context;
        assert_eq!(&image[NAME_POINTER], &NAMED.to_le_bytes(), "a mark");
        assert_eq!(
            state.scalars.primary_competition_context[NAME_POINTER.start + 1],
            1,
            "the career's pointer kept"
        );
    }

    #[test]
    fn a_tournament_s_stage_of_groups_loads_the_save_s_lines() {
        let mut state = career();
        CareerSlot::Primary.store(&mut state, &tournament_slot(true, 0));
        let teams = CareerSlot::Primary
            .buffer(&state)
            .expect("a slot")
            .competition()
            .num_teams();
        let teams = usize::try_from(teams).expect("teams");
        state.teams.selected = vec![state.teams.selected[0]; teams];
        let mut save =
            to_competition_save(&mut state, CompetitionKind::Preset, TAG).expect("a save");
        let rows = save.stage_standings.as_mut().expect("a stage of groups'");
        rows[0].gp = GAME_LENGTH;
        let mut loaded = state.clone();
        from_competition_save(&save, &mut loaded).expect("loaded");
        let row = CareerSlot::Primary
            .buffer(&loaded)
            .expect("a slot")
            .stage()
            .row(0);
        assert_eq!((row.team, row.line.played), (0, GAME_LENGTH));
    }

    #[test]
    fn the_image_loaded_last_makes_the_header_s_fields_its_own() {
        let mut state = league_career(1, 1);
        let mut save =
            to_competition_save(&mut state, CompetitionKind::Preset, TAG).expect("a save");
        save.comp_scalars.num_diy_teams = 9;
        save.comp_scalars.diy_preset_name_of_competition = SaveString(b"ZZ".to_vec());
        save.comp_scalars.num_selected_teams_inner = 5;
        let mut loaded = career();
        from_competition_save(&save, &mut loaded).expect("loaded");
        assert_eq!(loaded.scalars.num_diy_teams, 1);
        assert_eq!(
            loaded.scalars.diy_preset_name_of_competition,
            SaveString(b"AB".to_vec())
        );
        assert_eq!(
            loaded.scalars.num_selected_teams_inner, 1,
            "the header's count"
        );
    }

    #[test]
    fn a_negative_count_saves_nothing_and_loads_no_team() {
        let mut state = league_career(-1, 1);
        let before = state.clone();
        assert!(matches!(
            to_competition_save(&mut state, CompetitionKind::Diy, TAG),
            Err(SaveError::Teams(-1))
        ));
        assert_eq!(state, before, "nothing written");
        let mut save = to_competition_save(&mut league_career(1, 1), CompetitionKind::Diy, TAG)
            .expect("a save");
        let mut image = SlotBuffer::from_image(
            save.comp_scalars
                .primary_competition_context
                .as_slice()
                .try_into()
                .expect("a slot's image"),
        );
        let mut league = image.competition();
        league.set_num_teams(-1);
        image.store(&league, &image.tournament());
        save.comp_scalars.primary_competition_context = image.image().to_vec();
        let mut loaded = career();
        loaded.teams.selected[0] = [1; RECORD_LEN];
        from_competition_save(&save, &mut loaded).expect("loaded");
        assert_eq!(loaded.teams.selected[0], [1; RECORD_LEN], "no team loaded");
        assert_eq!(loaded.scalars.num_selected_teams_inner, u16::MAX);
    }

    #[test]
    fn a_save_or_a_load_of_more_than_the_selection_holds_leaves_the_career() {
        let mut state = league_career(2, 1);
        let before = state.clone();
        assert!(matches!(
            to_competition_save(&mut state, CompetitionKind::Diy, TAG),
            Err(SaveError::Counted("diy_teams"))
        ));
        assert_eq!(state, before);
        let save = to_competition_save(&mut league_career(2, 2), CompetitionKind::Diy, TAG)
            .expect("a save");
        let mut loaded = career();
        let before = loaded.clone();
        assert_eq!(
            from_competition_save(&save, &mut loaded),
            Err(LoadError::TooMany("diy_teams"))
        );
        assert_eq!(loaded, before);
        let mut short = save;
        short.comp_scalars.primary_competition_context.pop();
        assert_eq!(
            from_competition_save(&short, &mut loaded),
            Err(LoadError::Slot(SlotError::Len(SLOT_LEN - 1)))
        );
        assert_eq!(loaded, before);
    }
}
