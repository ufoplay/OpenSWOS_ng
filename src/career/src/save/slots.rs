//! The career's competition slots as the save writes them through their typed fields (upstream
//! src/save_format_json.c `emit_comp_slot`, `emit_competition_overrides`,
//! `emit_ctx_league_standings`, `emit_stage_cupfull`, `emit_ctx_stage` and the primary's stage
//! in `SaveJson_WriteCareer`): each slot's header and its type's fields, a tournament's current
//! stage, the league tables by their teams' identities, a world league's split. And what of them
//! upstream's loader lays over the slots' images other than as they were
//! (`apply_semantic_load`): the primary's stage's standings.

use openswos_career_save_resource::{
    CompSlots, CompetitionOverrides, CompetitionSlot, CupSlot, LeagueRow, LeagueSlot, LeagueSplit,
    OtherSlot, SlotData, SlotHeader, StageRow, StageStandingsRow, TournamentSlot, TournamentStage,
};
use openswos_competitions_json_resource::CompetitionType;
use openswos_save_json_resource::SaveString;

use crate::slots::{CareerSlot, SlotError};
use crate::state::CareerState;
use openswos_competition::league::split::SPLIT_MAGIC;
use openswos_competition::running::{RunningCompetition, STANDINGS_ROWS, StandingsRow};
use openswos_competition::slot::SlotBuffer;
use openswos_competition::table::Line;
use openswos_competition::tournament::{STAGES, STATE_LEN, TournamentState};

/// The match data's bytes (`matchData`, the union of a league's and a cup's views: 0xEA) and
/// their offset in a competition's image (a 64-bit build's, past the name's pointer).
const MATCH_DATA: std::ops::Range<usize> = 108..108 + 0xEA;

/// The teams a slot's lists hold at most (upstream's runaway guard on `numTeams`).
const MOST_TEAMS: i16 = 64;

/// A cup's bracket's teams' identities and grid pairings (`teamOffsetTable[64]`,
/// `teamGridPairings[64]`).
const BRACKET: usize = 64;

/// A cup's scores' words the save keeps of each of its three tables (`cupRoundResults + 0x40`,
/// `cupAggregateScores`, the shoot-outs').
const SCORES: usize = 18;

/// A league's phases' first months (`phaseStartMonths[128]`).
const PHASE_MONTHS: usize = 128;

/// A cup's rounds' settings (`roundLegs[6]`, `roundExtraTime[6]`, `roundPenalties[6]`).
const ROUNDS: usize = 6;

/// The teams a tournament's stage's cup list carries at most (`emit_stage_cupfull`'s clamp:
/// the overlay's 51).
const STAGE_CUP_TEAMS: i16 = 51;

/// The rows of a world league's split (`LEAGUE_SPLIT_MAX_CLUBS`).
const SPLIT_ROWS: usize = 32;

/// A slot's typed fields (`emit_comp_slot`) of the competition image `view` (a slot's first
/// bytes, or a tournament's stage): its header, a league's or a cup's teams (`numTeams` of
/// them, 0 to 64), the match data but a tournament's; a league's progress and places, a cup's
/// bracket and scores, a tournament's stages' slots.
#[must_use]
pub fn comp_slot(view: &RunningCompetition) -> CompetitionSlot {
    let kind = view.kind();
    let teams = usize::try_from(view.num_teams().clamp(0, MOST_TEAMS)).expect("0 to 64");
    let team_ids = match kind {
        Some(CompetitionType::League) => (0..teams).flat_map(|at| view.league_team(at)).collect(),
        Some(CompetitionType::Cup) => (0..teams).flat_map(|at| view.cup_team(at)).collect(),
        Some(CompetitionType::Tournament) | None => Vec::new(),
    };
    let [comp_slot, slot_id] = [view.comp_slot(), view.slot_id()];
    let header = SlotHeader {
        competition_type: view.competition_type(),
        is_active: view.activity().into(),
        comp_slot,
        slot_id,
        field_2e: view.comp_id(),
        view_phase: view.view_random_phase(),
        avg_skill: view.avg_skill(),
        str_tier: view.strength_tier(),
        num_teams: view.num_teams(),
        pitch_type_or_season: view.pitch_type_or_season(),
        pitch_type: view.pitch_type(),
        start_month: view.start_month(),
        end_month: view.end_month(),
        result_code: view.result_code(),
        subs_count: view.substitutes_count(),
        slot_state_a: view.slot_state_a(),
        slot_state_b: view.slot_state_b(),
        slot_state_c: view.slot_state_c(),
        match_started: view.match_started(),
        career_team_involved: view.career_team_involved(),
        has_groups: view.has_groups().into(),
        menu_state: view.menu_state().into(),
        round_iterator: view.round_iterator(),
        num_teams_in_stage: view.num_teams_in_stage(),
        match_pairs_per_round: view.match_pairs_per_round(),
        total_matches_in_round: view.total_matches_in_round(),
        round_complete: view.round_complete(),
        competition_finished: view.competition_finished(),
        current_round_index: view.current_round_index(),
        num_rounds: view.num_rounds(),
        sub_round_counter: view.sub_round_counter(),
        play_each_team: view.play_each_team(),
        min_subs: view.min_substitutes(),
        points_for_win: view.points_for_win(),
        comp_slot_word: u16::from_le_bytes([comp_slot, slot_id]),
        name: name_of(&view.name()),
        team_ids,
    };
    let matchdata_raw = view.image()[MATCH_DATA].to_vec();
    let data = match kind {
        Some(CompetitionType::League) => SlotData::League(league(view, teams, matchdata_raw)),
        Some(CompetitionType::Cup) => SlotData::Cup(cup(view, matchdata_raw)),
        Some(CompetitionType::Tournament) => SlotData::Tournament(tournament(view)),
        None => SlotData::Other(OtherSlot { matchdata_raw }),
    };
    CompetitionSlot { header, data }
}

/// A fixed-width name's bytes up to its first NUL (`emit_string_field`).
fn name_of(bytes: &[u8]) -> SaveString {
    let len = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    SaveString(bytes[..len].to_vec())
}

/// A league's fields of `view`, its `teams` places.
fn league(view: &RunningCompetition, teams: usize, matchdata_raw: Vec<u8>) -> LeagueSlot {
    LeagueSlot {
        matchdata_raw,
        team_entry_offsets: (0..teams).map(|at| view.team_entry_offset(at)).collect(),
        matches_played_count: view.matches_played_count(),
        league_current_slot: view.league_current_slot(),
        league_match_progress: view.league_match_progress(),
        league_total_matches: view.league_total_matches(),
        section_half_group_count: view.half_group_count(),
        section_matches_per_half: view.matches_per_half(),
        section_half_groups_counter: view.half_groups_counter(),
        section_matches_progress: view.section_matches_progress(),
        phase_start_months: (0..PHASE_MONTHS)
            .map(|at| view.phase_start_month(at))
            .collect(),
        league_min_substitutes: view.league_min_substitutes(),
        league_max_substitutes: view.league_max_substitutes(),
        league_has_groups_diy: view.has_groups_diy(),
        league_matches_per_section: view.total_matches_per_section(),
        league_matches_per_section_live: view.total_matches_per_section_live(),
    }
}

/// A cup's fields of `view`: its bracket, its three scores' tables as signed words, its
/// rounds' settings.
fn cup(view: &RunningCompetition, matchdata_raw: Vec<u8>) -> CupSlot {
    let signed = |word: fn(&RunningCompetition, usize) -> u16| {
        (0..SCORES).map(|at| word(view, at).cast_signed()).collect()
    };
    let rounds = |word: fn(&RunningCompetition, usize) -> u16| {
        (0..ROUNDS).map(|at| word(view, at)).collect()
    };
    CupSlot {
        matchdata_raw,
        team_offset_table: (0..BRACKET).map(|at| view.team_offset(at)).collect(),
        team_grid_pairings: (0..BRACKET).map(|at| view.grid_pairing(at)).collect(),
        cup_score_tab: signed(RunningCompetition::cup_round_score),
        cup_score_agg: signed(RunningCompetition::cup_aggregate_score),
        cup_score_pen: signed(RunningCompetition::cup_penalty_score),
        cup_current_match_index: view.cup_current_match_index(),
        cup_competition_format: view.competition_format(),
        cup_round_format: view.round_format(),
        cup_second_leg_counter: view.second_leg_counter(),
        cup_group_section_flag: view.group_section_flag(),
        cup_match_count: view.match_count(),
        cup_total_matches: view.total_matches(),
        cup_cur_month_idx: view.cur_month_idx(),
        cup_round_legs: rounds(RunningCompetition::cup_round_legs),
        cup_round_extra_time: rounds(RunningCompetition::cup_round_extra_time),
        cup_round_penalties: rounds(RunningCompetition::cup_round_penalties),
    }
}

/// The tournament's state over the first bytes of `view` (a slot's: its `tourn`).
fn state_of(view: &RunningCompetition) -> TournamentState {
    let (bytes, _) = view
        .image()
        .split_first_chunk::<STATE_LEN>()
        .expect("a state within an image");
    TournamentState::from_image(bytes)
}

/// A tournament's fields of `view`: its stages' slots, as the state over its bytes reads them.
fn tournament(view: &RunningCompetition) -> TournamentSlot {
    let state = state_of(view);
    TournamentSlot {
        tournament_slots: (0..STAGES)
            .map(|stage| TournamentStage {
                double_count: state.slot_double_count(stage),
                is_league: state.slot_is_league_format(stage),
                seeding: state.slot_seeding_type(stage),
                num_teams: state.slot_num_teams(stage),
                division_factor: state.slot_division_factor(stage),
                play_each_team: state.slot_play_each_team(stage),
                init_168: state.slot_points_for_win(stage),
                groups: state.slot_groups(stage),
                teams_per_group: state.slot_teams_per_group(stage),
                format_16e: state.slot_legs(stage),
                init_170: state.slot_extra_time(stage),
                format_172: state.slot_penalties(stage),
                matches_per_slot: state.slot_matches(stage),
            })
            .collect(),
    }
}

/// The five slots of `state` (`comp_slots`), each its first bytes' typed fields.
///
/// # Errors
///
/// [`SlotError`] for a slot of another length.
pub fn comp_slots(state: &CareerState) -> Result<CompSlots, SlotError> {
    let slot = |slot: CareerSlot| -> Result<CompetitionSlot, SlotError> {
        Ok(comp_slot(&slot.buffer(state)?.competition()))
    };
    Ok(CompSlots {
        comp_slots_present: 1,
        primary: slot(CareerSlot::Primary)?,
        secondary: slot(CareerSlot::Secondary)?,
        tertiary: slot(CareerSlot::Tertiary)?,
        diy: slot(CareerSlot::Diy)?,
        euro: slot(CareerSlot::EuroCups)?,
    })
}

/// The 64 standings rows of `view` by their teams' identities (`diy_ovr_row`).
fn league_rows_of(view: &RunningCompetition) -> Vec<LeagueRow> {
    (0..STANDINGS_ROWS)
        .map(|at| {
            let row = view.row(at);
            let line = row.line;
            LeagueRow {
                id: row.team,
                gp: line.played,
                w: line.won,
                d: line.drawn,
                l: line.lost,
                gf: line.goals_for,
                ga: line.goals_against,
                pts: line.points,
            }
        })
        .collect()
}

/// The primary's league table by identity (`emit_competition_overrides`): its type; a league's
/// 64 rows and its split while one is marked.
#[must_use]
pub fn competition_overrides(primary: &RunningCompetition) -> CompetitionOverrides {
    let kind = primary.competition_type();
    if primary.kind() != Some(CompetitionType::League) {
        return CompetitionOverrides {
            competition_type: kind,
            league_rows: None,
            league_split: None,
        };
    }
    let split = (primary.split_magic() == SPLIT_MAGIC).then(|| LeagueSplit {
        entry: primary.split_entry(),
        frozen: primary.split_frozen(),
        n: primary.split_clubs(),
        comp: primary.split_comp_id(),
        place_row: (0..SPLIT_ROWS)
            .map(|at| primary.split_place_row(at))
            .collect(),
        group: (0..SPLIT_ROWS).map(|at| primary.split_group(at)).collect(),
        pre: (0..SPLIT_ROWS).map(|at| primary.split_pre(at)).collect(),
    });
    CompetitionOverrides {
        competition_type: kind,
        league_rows: Some(league_rows_of(primary)),
        league_split: split,
    }
}

/// A slot's league table by identity (`emit_ctx_league_standings`): a league's of teams only.
#[must_use]
pub fn league_rows(view: &RunningCompetition) -> Option<Vec<LeagueRow>> {
    (view.kind() == Some(CompetitionType::League) && view.num_teams() > 0)
        .then(|| league_rows_of(view))
}

/// A tournament's current stage as the save writes it: its typed fields, its cup teams, and its
/// standings (`rows`, a stage of groups') or its knockout's scores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage<R> {
    /// Its typed fields.
    pub slot: CompetitionSlot,
    /// Its cup teams, `{country, ordinal}` pairs, the tournament's count (0 to 51).
    pub cupfull: Vec<u8>,
    /// Its standings, a stage of groups'.
    pub standings: Option<Vec<R>>,
    /// Its knockout's scores, packed goals, aggregates and shoot-outs (18 each): the primary's
    /// only.
    pub scores: Option<[Vec<u16>; 3]>,
}

/// Whether the tournament's current stage (`roundComplete`, the stage's index) is one of groups
/// (`diy_stage_is_league_master`): an index outside the six slots is.
pub(crate) fn stage_of_groups(state: &TournamentState) -> bool {
    match usize::try_from(state.round_complete()) {
        Ok(stage) if stage < STAGES => state.slot_is_league_format(stage) != 0,
        Ok(_) | Err(_) => true,
    }
}

/// The tournament's stage's rows, the tournament's teams (0 to 64).
fn stage_rows<R>(
    stage: &RunningCompetition,
    teams: i16,
    row: impl Fn(&RunningCompetition, usize) -> R,
) -> Vec<R> {
    let rows = usize::from(teams.cast_unsigned()).min(STANDINGS_ROWS);
    (0..rows).map(|at| row(stage, at)).collect()
}

/// The stage's cup teams, the tournament's count `teams` (`emit_stage_cupfull`).
fn cupfull(stage: &RunningCompetition, teams: i16) -> Vec<u8> {
    let count = usize::try_from(teams.clamp(0, STAGE_CUP_TEAMS)).expect("0 to 51");
    (0..count).flat_map(|at| stage.cup_team(at)).collect()
}

/// The primary's stage (`comp_slot_stage`, a tournament primary's only): its standings when
/// the stage is of groups, else its knockout's scores.
#[must_use]
pub(crate) fn primary_stage(buffer: &SlotBuffer) -> Option<Stage<StageRow>> {
    let view = buffer.competition();
    if view.kind() != Some(CompetitionType::Tournament) {
        return None;
    }
    let stage = buffer.stage();
    let teams = view.num_teams();
    let (standings, scores) = if stage_of_groups(&buffer.tournament()) {
        let row = |stage: &RunningCompetition, at: usize| {
            let line = stage.row(at).line;
            StageRow {
                gp: line.played,
                w: line.won,
                d: line.drawn,
                l: line.lost,
                gf: line.goals_for,
                ga: line.goals_against,
                pts: line.points,
            }
        };
        (Some(stage_rows(&stage, teams, row)), None)
    } else {
        let words = |word: fn(&RunningCompetition, usize) -> u16| {
            (0..SCORES).map(|at| word(&stage, at)).collect()
        };
        let scores = [
            words(RunningCompetition::cup_round_score),
            words(RunningCompetition::cup_aggregate_score),
            words(RunningCompetition::cup_penalty_score),
        ];
        (None, Some(scores))
    };
    Some(Stage {
        slot: comp_slot(&stage),
        cupfull: cupfull(&stage, teams),
        standings,
        scores,
    })
}

/// The primary's stage's standings as upstream's loader lays the save's over its image
/// (`apply_semantic_load`'s `stage_standings`): a tournament primary whose current stage is of
/// groups, each of its first rows (as many as the tournament's teams, none below one, at most 64,
/// and the save's) the save's line, its team the row's index; whether they were laid.
/// Faithful to the original: the row's index is taken for its team (`identity = selTeamsPtr team
/// index i`), though the stage's table may have been sorted since, its rows then naming other
/// teams than they did.
pub(crate) fn load_primary_standings(buffer: &mut SlotBuffer, rows: &[StageRow]) -> bool {
    let (view, state) = (buffer.competition(), buffer.tournament());
    if view.kind() != Some(CompetitionType::Tournament) || !stage_of_groups(&state) {
        return false;
    }
    let teams = usize::try_from(view.num_teams())
        .unwrap_or_default()
        .min(STANDINGS_ROWS);
    let mut stage = buffer.stage();
    for (at, row) in rows.iter().take(teams).enumerate() {
        let &StageRow {
            gp,
            w,
            d,
            l,
            gf,
            ga,
            pts,
        } = row;
        let line = Line {
            played: gp,
            won: w,
            drawn: d,
            lost: l,
            goals_for: gf,
            goals_against: ga,
            points: pts,
        };
        let team = i32::try_from(at).expect("at most 64 rows");
        stage.set_row(at, StandingsRow { team, line });
    }
    buffer.store(&stage, &state);
    true
}

/// Another slot's tournament's stage (`emit_ctx_stage`): its standings by their teams' places
/// when the stage is of groups.
#[must_use]
pub(crate) fn context_stage(buffer: &SlotBuffer) -> Option<Stage<StageStandingsRow>> {
    let view = buffer.competition();
    if view.kind() != Some(CompetitionType::Tournament) {
        return None;
    }
    let stage = buffer.stage();
    let teams = view.num_teams();
    let standings = stage_of_groups(&buffer.tournament()).then(|| {
        let row = |stage: &RunningCompetition, at: usize| {
            let row = stage.row(at);
            let line = row.line;
            StageStandingsRow {
                so: row.team,
                gp: line.played,
                w: line.won,
                d: line.drawn,
                l: line.lost,
                gf: line.goals_for,
                ga: line.goals_against,
                pts: line.points,
            }
        };
        stage_rows(&stage, teams, row)
    });
    Some(Stage {
        slot: comp_slot(&stage),
        cupfull: cupfull(&stage, teams),
        standings,
        scores: None,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::auto_advance::tests::started;
    use crate::roster::tests::career;
    use openswos_competition::cup::fixture::started as cup_of;
    use openswos_competition::slot::SLOT_LEN;

    /// A cup's rounds' rules (one leg, extra time and penalties), the fixture's.
    const ONE_LEG: u8 = 0x15;

    /// The teams of the fixtures' cup and tournament.
    const CUP_TEAMS: i8 = 8;

    /// See [`CUP_TEAMS`].
    const TOURNAMENT_TEAMS: i16 = 60;

    /// A tournament's stage of groups' groups.
    const GROUPS: u16 = 8;

    /// A score's word, packed goals (the home side's high).
    const SCORE: u16 = 0x0201;

    #[test]
    fn a_league_s_slot_is_its_image_s_fields() {
        let league = started();
        let slot = comp_slot(&league);
        let header = &slot.header;
        assert_eq!(header.competition_type, 0);
        assert_eq!(header.num_teams, league.num_teams());
        assert_eq!(header.name, name_of(&league.name()));
        let teams = usize::try_from(league.num_teams()).expect("teams");
        assert_eq!(header.team_ids.len(), 2 * teams, "each team's two bytes");
        assert_eq!(
            header.comp_slot_word,
            u16::from_le_bytes([league.comp_slot(), league.slot_id()])
        );
        let SlotData::League(data) = &slot.data else {
            panic!("a league's: {:?}", slot.data);
        };
        assert_eq!(data.matchdata_raw, league.image()[MATCH_DATA]);
        assert_eq!(data.team_entry_offsets.len(), teams);
        assert_eq!(data.phase_start_months.len(), PHASE_MONTHS);
        assert_eq!(data.league_total_matches, league.league_total_matches());
        let rows = league_rows(&league).expect("a league's table");
        assert_eq!(rows.len(), STANDINGS_ROWS);
        assert_eq!(rows[0].id, league.row(0).team);
        let overrides = competition_overrides(&league);
        assert_eq!(overrides.league_rows.as_ref(), Some(&rows));
        assert_eq!(overrides.league_split, None, "no split marked");
    }

    #[test]
    fn a_split_league_s_table_carries_its_split() {
        let mut league = started();
        league.set_split_magic(SPLIT_MAGIC);
        league.set_split_clubs(20);
        league.set_split_place_row(3, 7);
        let split = competition_overrides(&league)
            .league_split
            .expect("a split marked");
        assert_eq!(
            (split.n, split.place_row[3], split.place_row.len()),
            (20, 7, SPLIT_ROWS)
        );
    }

    #[test]
    fn a_cup_s_slot_is_its_bracket_and_its_scores_signed() {
        let mut cup = cup_of(CUP_TEAMS, [ONE_LEG; ROUNDS]);
        cup.set_cup_round_score(0, SCORE);
        cup.set_cup_aggregate_score(1, u16::MAX);
        let slot = comp_slot(&cup);
        assert_eq!(
            slot.header.team_ids.len(),
            2 * usize::from(CUP_TEAMS.unsigned_abs())
        );
        let SlotData::Cup(data) = &slot.data else {
            panic!("a cup's: {:?}", slot.data);
        };
        assert_eq!(data.cup_score_tab[0], SCORE.cast_signed());
        assert_eq!(data.cup_score_agg[1], -1);
        assert_eq!(
            (data.team_offset_table.len(), data.cup_round_legs.len()),
            (BRACKET, ROUNDS)
        );
        assert_eq!(league_rows(&cup), None, "a cup's no table");
        assert_eq!(
            competition_overrides(&cup),
            CompetitionOverrides {
                competition_type: 1,
                league_rows: None,
                league_split: None,
            }
        );
    }

    /// A tournament's slot, its current stage `stage` of groups or a knockout: its state's
    /// first slot's.
    pub(crate) fn tournament_slot(groups: bool, round: i16) -> SlotBuffer {
        let mut state = TournamentState::from_image(&[0; STATE_LEN]);
        state.set_kind(CompetitionType::Tournament);
        state.set_num_teams(TOURNAMENT_TEAMS);
        state.set_round_complete(round);
        state.set_slot_is_league_format(0, u16::from(groups));
        state.set_slot_groups(0, GROUPS);
        let mut stage = started();
        stage.set_cup_round_score(0, SCORE);
        let mut buffer = SlotBuffer::from_image(&[0; SLOT_LEN]);
        buffer.set_kind(CompetitionType::Tournament);
        buffer.store(&stage, &state);
        buffer
    }

    #[test]
    fn a_tournament_s_slot_is_its_stages_and_its_stage_its_standings_or_scores() {
        let buffer = tournament_slot(true, 0);
        let slot = comp_slot(&buffer.competition());
        let SlotData::Tournament(data) = &slot.data else {
            panic!("a tournament's: {:?}", slot.data);
        };
        assert_eq!(data.tournament_slots.len(), STAGES);
        assert_eq!(
            (
                data.tournament_slots[0].is_league,
                data.tournament_slots[0].groups
            ),
            (1, GROUPS)
        );
        let primary = primary_stage(&buffer).expect("a tournament's stage");
        let rows = usize::try_from(TOURNAMENT_TEAMS).expect("rows");
        assert_eq!(primary.standings.map(|rows| rows.len()), Some(rows));
        assert_eq!(primary.scores, None);
        assert_eq!(
            primary.cupfull.len(),
            2 * usize::try_from(STAGE_CUP_TEAMS).expect("51"),
            "the tournament's teams, 51 at most"
        );
        assert_eq!(primary.slot, comp_slot(&buffer.stage()));
        let context = context_stage(&buffer).expect("a tournament's stage");
        let standings = context.standings.expect("a stage of groups'");
        assert_eq!(standings[0].so, buffer.stage().row(0).team);
        let knockout = tournament_slot(false, 0);
        let primary = primary_stage(&knockout).expect("a tournament's stage");
        assert_eq!(primary.standings, None);
        let [tab, agg, pen] = primary.scores.expect("a knockout's scores");
        assert_eq!((tab[0], agg.len(), pen.len()), (SCORE, SCORES, SCORES));
        assert_eq!(
            context_stage(&knockout).and_then(|stage| stage.standings),
            None
        );
        for round in [-1, i16::try_from(STAGES).expect("6")] {
            let out = tournament_slot(false, round);
            assert!(
                primary_stage(&out).is_some_and(|stage| stage.standings.is_some()),
                "a stage past the slots: of groups"
            );
        }
        let mut league = SlotBuffer::from_image(&[0; SLOT_LEN]);
        league.store(&started(), &TournamentState::from_image(&[0; STATE_LEN]));
        assert_eq!(primary_stage(&league), None);
        assert_eq!(context_stage(&league), None);
    }

    #[test]
    fn a_stage_of_groups_takes_the_save_s_lines_its_rows_teams_their_places() {
        let rows: Vec<StageRow> = (0..u16::try_from(STANDINGS_ROWS).expect("64"))
            .map(|at| StageRow {
                gp: at,
                w: at + 1,
                d: 2,
                l: 3,
                gf: at + 4,
                ga: 5,
                pts: 6,
            })
            .collect();
        let mut groups = tournament_slot(true, 0);
        let before = groups.stage();
        assert!(load_primary_standings(&mut groups, &rows));
        let stage = groups.stage();
        let teams = usize::try_from(TOURNAMENT_TEAMS).expect("60");
        for (at, row) in rows.iter().enumerate().take(teams) {
            let laid = stage.row(at);
            assert_eq!(laid.team, i32::try_from(at).expect("few"), "row {at}");
            assert_eq!(
                (laid.line.played, laid.line.won, laid.line.goals_for),
                (row.gp, row.w, row.gf),
                "row {at}"
            );
            assert_eq!(
                (laid.line.drawn, laid.line.lost, laid.line.goals_against),
                (2, 3, 5)
            );
            assert_eq!(laid.line.points, 6);
        }
        for at in teams..STANDINGS_ROWS {
            assert_eq!(stage.row(at), before.row(at), "row {at}, past the teams");
        }
        let mut short = tournament_slot(true, 0);
        assert!(load_primary_standings(
            &mut short,
            rows.get(..2).expect("rows")
        ));
        assert_eq!(short.stage().row(2), before.row(2), "past the save's rows");
        let mut none = tournament_slot(true, 0);
        let mut state = none.tournament();
        state.set_num_teams(-1);
        none.store(&none.stage(), &state);
        let unset = none.clone();
        assert!(load_primary_standings(&mut none, &rows));
        assert_eq!(none, unset, "no teams, no rows");
        for mut other in [tournament_slot(false, 0), {
            let mut league = SlotBuffer::from_image(&[0; SLOT_LEN]);
            league.store(&started(), &TournamentState::from_image(&[0; STATE_LEN]));
            league
        }] {
            let unset = other.clone();
            assert!(!load_primary_standings(&mut other, &rows));
            assert_eq!(other, unset, "a knockout stage or a league: left");
        }
    }

    #[test]
    fn the_five_slots_are_the_state_s_each_its_length() {
        let mut state = career();
        state.scalars.competition_context = Vec::new();
        assert_eq!(comp_slots(&state), Err(SlotError::Len(0)));
        for context in [
            &mut state.scalars.competition_context,
            &mut state.scalars.tertiary_competition_context,
            &mut state.scalars.diy_competition_context,
            &mut state.scalars.euro_cups_competition_context,
        ] {
            *context = vec![0; SLOT_LEN];
        }
        let slots = comp_slots(&state).expect("five slots");
        assert_eq!(slots.comp_slots_present, 1);
        assert_eq!(
            slots.primary,
            comp_slot(
                &CareerSlot::Primary
                    .buffer(&state)
                    .expect("a slot")
                    .competition()
            )
        );
    }
}
