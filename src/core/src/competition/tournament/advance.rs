//! A tournament's stage ended and the next loaded (docs/PLAN.md M5 #7: upstream
//! src/career_teams.c `DIY_AdvanceToNextCompetitionSlot`): a stage of groups' teams ranked
//! into the order the next stage draws from (diy_competition.c
//! `DIY_BuildSeededBracketAndUpdateScores`, or a world's ranking:
//! `DIY_AdjustWorldCupBracketScores`), a knockout's winners first
//! (`DIY_CopyTeamGridFromCompToDIY`), then the next stage loaded ([`super::stage`]), or the
//! tournament ended after its last. A world's league phase ends its stage its own way: its final
//! table before the ranking, the knockouts' ties and seeds from it after
//! ([`league_phase`](crate::competition::league_phase), `LeaguePhase_GroupsEnd`, M5 #9b6b);
//! other confederations' main rounds and state championships (`Conti_GroupsEnd`,
//! `States_GroupsEnd`, `States_KnockoutEnd`) join with their components (M5 #9). The career then records the new stage into its calendar
//! (`DIY_PostLoadCompetitionDispatch`, M7).

use openswos_rng::Rng;
use thiserror::Error;

use super::TournamentState;
use super::own_draw::Ranking;
use super::stage::{LoadError, StageRules, load, slot};
use crate::competition::cup::{CupPlayError, winners_first};
use crate::competition::league::LeagueRules;
use crate::competition::league::{PlayError, place_row, sort_table};
use crate::competition::league_phase::{self, PhaseError, PhaseHost};
use crate::competition::running::{RunningCompetition, TeamBytes};
use crate::competition::start::LoadedTeam;
use crate::competition::table::TableTeams;

/// The state's `isActive` once its last stage is played.
const ENDED: u16 = 2;

/// The bonus of a group's winner, ranked by place (upstream's `0x7D00`): a group's next
/// places 1000 less each, a group's 100 less than the one before.
const PLACE_FIRST: i16 = 0x7D00;

/// What each place below a group's winner takes less, ranked by place.
const PLACE_STEP: i16 = 1000;

/// What each group takes less than the one before, ranked by place.
const GROUP_STEP: i16 = 100;

/// The bonus of the place only some go through on, ranked by place (upstream's `0x7D0`).
const PLACE_THROUGH: u16 = 2000;

/// The group a best placed team's bonus counts down from, ranked by place (upstream's
/// `(8 - group) * 25`).
const PLACE_GROUPS: i16 = 8;

/// What each group before a best placed team's adds, ranked by place.
const PLACE_GROUP_BONUS: i16 = 25;

/// The bonus of the first qualifier, ranked by group (upstream's `0x2328`): each next one
/// 100 less.
const GROUP_FIRST: i16 = 9000;

/// What each next qualifier takes less, ranked by group.
const GROUP_QUALIFIER_STEP: i16 = 100;

/// The bonus of the place only some go through on, ranked by group (upstream's `0x3E8`).
const GROUP_THROUGH: u16 = 1000;

/// The first place of the best placed, ranked by group (upstream reads the sorted entries
/// from the image's 0x86: the table's place 12).
const GROUP_BEST_FIRST: usize = 12;

/// The best placed ranked by their group (upstream's four).
const GROUP_BEST: usize = 4;

/// The group a best placed team's bonus counts down from, ranked by group (upstream's
/// `(6 - group) * 100`).
const GROUP_GROUPS: i16 = 6;

/// What each group before a best placed team's adds, ranked by group.
const GROUP_GROUP_BONUS: i16 = 100;

/// The bytes of a standings row: a place's entry offset counts in them.
const ROW_BYTES: u16 = 18;

/// The teams that go through on a stage of one: a final's (upstream compares the teams
/// through with 1).
const ONE: u16 = 1;

/// Where a tournament is after [`next_stage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Advance {
    /// It had ended before: nothing changes.
    Over,
    /// Its last stage was played: it ends (its state's `isActive` 2).
    Ended,
    /// Its next stage is loaded into the competition under way.
    Loaded,
}

/// Why a tournament's next stage cannot be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum NextStageError {
    /// A stage whose slot, or the next one's, is past the tournament's state (upstream reads
    /// past it).
    #[error("stage {0} is past the tournament's state")]
    StagePastState(u16),
    /// A stage ranked by its groups, of no groups (upstream divides by 0).
    #[error("stage {0} is ranked by groups and has none")]
    NoGroups(usize),
    /// More teams than the state's order holds (upstream writes past it).
    #[error("{0} teams, more than the tournament's order holds")]
    TeamsPastState(usize),
    /// A stage of groups whose table cannot be ranked.
    #[error(transparent)]
    Table(#[from] PlayError),
    /// A knockout whose winners cannot be put first.
    #[error(transparent)]
    Ties(#[from] CupPlayError),
    /// The next stage does not load.
    #[error(transparent)]
    Load(#[from] LoadError),
    /// A league phase's final table cannot be ranked.
    #[error(transparent)]
    Phase(#[from] PhaseError),
}

/// The tournament of `state` moved on after its current stage (upstream
/// `DIY_AdvanceToNextCompetitionSlot`): nothing once it has ended; ended after its last stage;
/// otherwise the stage's teams ranked (a stage of groups, by the own draw's ranking of `rules`,
/// else by place; the tables sorted by `table_teams`' names, by the team's identity) or its winners put
/// first (a knockout), into the order the next stage draws from (a league phase's final table
/// told to `host` before, its knockouts' ties and seeds after), then that stage loaded into
/// `competition` (its draw from `rng`, its teams found by `teams`). The career copies the
/// stage's progress into `state` before (`Career_UpdateHybridCompetitionProgressAndMaybeAdvanceSlot`,
/// M7).
///
/// # Errors
///
/// [`NextStageError`] when a stage is past the state, a table cannot be ranked, a knockout's
/// winners cannot be put first, or the next stage does not load.
pub fn next_stage(
    state: &mut TournamentState,
    competition: &mut RunningCompetition,
    rules: &StageRules<'_>,
    teams: impl Fn(TeamBytes) -> Option<LoadedTeam>,
    table_teams: &impl TableTeams,
    host: &mut dyn PhaseHost,
    rng: &mut Rng,
) -> Result<Advance, NextStageError> {
    if state.current_round_index() != 0 {
        return Ok(Advance::Over);
    }
    let current = state.round_complete().cast_unsigned();
    if current.wrapping_add(1) == state.total_matches_in_round().cast_unsigned() {
        state.set_is_active(ENDED);
        state.set_current_round_index(1);
        return Ok(Advance::Ended);
    }
    end_stage(state, competition, rules, (table_teams, host), rng)?;
    state.set_round_complete(current.wrapping_add(1).cast_signed());
    load(state, competition, rules, (&teams, table_teams), host, rng)?;
    Ok(Advance::Loaded)
}

/// The tournament's current stage ended (upstream `DIY_SyncCompetitionTeamGridOrBuildBracket`,
/// [`next_stage`]'s own part): a stage of groups' teams ranked, a knockout's winners put first,
/// into the order the next stage draws from (as [`next_stage`]); a stage of groups told to the
/// host before and after ([`PhaseHost::groups_ending`], [`PhaseHost::groups_ended`]: another
/// confederation's main round's), the state contest's merit order and played ranking kept
/// after it, its ties' winners before a knockout's are put first; the stage's progress kept,
/// nothing loaded.
///
/// # Errors
///
/// As [`next_stage`]'s but a load's.
pub fn end_stage(
    state: &mut TournamentState,
    competition: &mut RunningCompetition,
    rules: &StageRules<'_>,
    (table_teams, host): (&impl TableTeams, &mut dyn PhaseHost),
    rng: &mut Rng,
) -> Result<(), NextStageError> {
    let current = state.round_complete().cast_unsigned();
    let stage = slot(current).map_err(|_| NextStageError::StagePastState(current))?;
    let ranking = rules
        .own_draws
        .of(state.comp_id())
        .map_or(Ranking::ByPlace, |draw| draw.ranking());
    let league = rules.league();
    if state.slot_is_league_format(stage) != 0 {
        let final_table = league_phase::final_table(competition, rules.phases, table_teams, host)?;
        host.groups_ending(competition, table_teams)?;
        groups_end(state, competition, stage, ranking, &league, table_teams)?;
        if let Some(final_table) = final_table {
            league_phase::seed_knockouts(state, &final_table, rng);
        }
        host.groups_ended(competition.comp_id(), state);
        if let Some(contest) = host.state_contest() {
            let world = contest.world(state.comp_id());
            contest.career.groups_end(&world, state, competition);
        }
    } else {
        if let Some(contest) = host.state_contest() {
            let world = contest.world(state.comp_id());
            contest.career.knockout_end(&world, competition);
        }
        knockout_end(state, competition, stage, ranking, &league, table_teams)?;
    }
    Ok(())
}

/// A count as upstream walks it: a word that, as a signed one, below 1 walks none.
fn walked(count: i16) -> usize {
    usize::try_from(count).unwrap_or_default()
}

/// The next stage's slot's doubled bracket (`s[1].doubleCount`).
fn next_doubled(state: &TournamentState, stage: usize) -> Result<u16, NextStageError> {
    let next = stage + 1;
    if !TournamentState::has_slot(next) {
        return Err(NextStageError::StagePastState(
            u16::try_from(next).expect("a stage within the state's"),
        ));
    }
    Ok(state.slot_double_count(next))
}

/// `bonus` added to standings row `row`'s points (a word, wrapping).
fn add_points(competition: &mut RunningCompetition, row: usize, bonus: u16) {
    let mut standing = competition.row(row);
    standing.line.points = standing.line.points.wrapping_add(bonus);
    competition.set_row(row, standing);
}

/// The teams that go through a stage of groups on their place, a group (the stage's teams
/// through over its groups), and the rest of the division.
fn through(state: &TournamentState, stage: usize) -> Result<(u16, u16), NextStageError> {
    let groups = state.slot_groups(stage);
    if groups == 0 {
        return Err(NextStageError::NoGroups(stage));
    }
    let teams = state.slot_division_factor(stage);
    Ok((teams / groups, teams % groups))
}

/// The table made one group of every team, then sorted.
fn sort_as_one(
    competition: &mut RunningCompetition,
    league: &LeagueRules<'_>,
    teams: &impl TableTeams,
) -> Result<(), NextStageError> {
    competition.set_match_pairs_per_round(1);
    competition.set_total_matches_in_round(competition.num_teams());
    sort_table(competition, league, teams)?;
    Ok(())
}

/// A bonus by the group of the team at each of `count` places from `first`: the group's
/// distance from `groups`, times `step` (a team's group, by its row, from the state's map).
fn group_bonuses(
    state: &TournamentState,
    competition: &mut RunningCompetition,
    (first, count): (usize, usize),
    groups: i16,
    step: i16,
) -> Result<(), NextStageError> {
    for place in first..first + count {
        let row = place_row(competition, place)?;
        let group = i16::from(state.group(row).cast_signed());
        add_points(competition, row, ((groups - group) * step).cast_unsigned());
    }
    Ok(())
}

/// A stage of groups' end (upstream `DIY_BuildSeededBracketAndUpdateScores`): its teams ranked
/// by `ranking`, the ranked places' teams (their rows) the order the next stage draws from,
/// the first two swapped when the next stage's bracket is doubled.
fn groups_end(
    state: &mut TournamentState,
    competition: &mut RunningCompetition,
    stage: usize,
    ranking: Ranking,
    league: &LeagueRules<'_>,
    teams: &impl TableTeams,
) -> Result<(), NextStageError> {
    match ranking {
        Ranking::ByPlace => by_place(state, competition, stage, league, teams)?,
        Ranking::ByGroup => by_group(state, competition, stage, league, teams)?,
    }
    let count = walked(competition.num_teams());
    if count > 0 && !TournamentState::has_team_index(count - 1) {
        return Err(NextStageError::TeamsPastState(count));
    }
    for place in 0..count {
        // Faithful to the original: the entry's row as a byte, the places' bytes written as
        // the entries are read (more than 64 places read the bytes just written).
        let [row, _] = (competition.team_entry_offset(place) / ROW_BYTES).to_le_bytes();
        competition.set_shuffle_and_pad(place, row);
    }
    for place in 0..count {
        state.set_team_index(place, competition.shuffle_and_pad(place));
    }
    if state.slot_division_factor(stage) != ONE && next_doubled(state, stage)? != 0 {
        let (first, second) = (state.team_index(0), state.team_index(1));
        state.set_team_index(0, second);
        state.set_team_index(1, first);
    }
    Ok(())
}

/// The engine's ranking: each group's places a bonus down from its winner's (the groups'
/// winners first, in the groups' order, then their runners-up), the place only some go
/// through on a smaller one, every team then one table sorted; those of that place who go
/// through a bonus by their group, sorted again.
fn by_place(
    state: &TournamentState,
    competition: &mut RunningCompetition,
    stage: usize,
    league: &LeagueRules<'_>,
    teams: &impl TableTeams,
) -> Result<(), NextStageError> {
    let (quotient, remainder) = through(state, stage)?;
    let groups = walked(competition.match_pairs_per_round());
    let per_group = walked(competition.total_matches_in_round());
    let mut place = 0;
    let mut first = PLACE_FIRST;
    for _ in 0..groups {
        let mut bonus = first;
        for position in 0..per_group {
            let row = place_row(competition, place)?;
            place += 1;
            if position == usize::from(quotient) {
                add_points(competition, row, PLACE_THROUGH);
            } else if position < usize::from(quotient) {
                add_points(competition, row, bonus.cast_unsigned());
                bonus = bonus.wrapping_sub(PLACE_STEP);
            }
        }
        first = first.wrapping_sub(GROUP_STEP);
    }
    sort_as_one(competition, league, teams)?;
    if remainder != 0 {
        let skipped = usize::from(quotient.wrapping_mul(state.slot_groups(stage)));
        group_bonuses(
            state,
            competition,
            (skipped, walked(remainder.cast_signed())),
            PLACE_GROUPS,
            PLACE_GROUP_BONUS,
        )?;
        sort_table(competition, league, teams)?;
    }
    Ok(())
}

/// A world's ranking, of the first stage only: its qualifiers group by group, a bonus down
/// from the first's, the place only some go through on a smaller one, every team then one
/// table sorted; its best four a bonus by their group, sorted again. A later stage's tables
/// are kept as they are.
fn by_group(
    state: &TournamentState,
    competition: &mut RunningCompetition,
    stage: usize,
    league: &LeagueRules<'_>,
    teams: &impl TableTeams,
) -> Result<(), NextStageError> {
    if state.round_complete() != 0 {
        return Ok(());
    }
    let (quotient, _) = through(state, stage)?;
    let groups = walked(competition.match_pairs_per_round());
    let per_group = walked(competition.total_matches_in_round());
    let mut place = 0;
    let mut bonus = GROUP_FIRST;
    for _ in 0..groups {
        for position in 0..per_group {
            let row = place_row(competition, place)?;
            place += 1;
            if position == usize::from(quotient) {
                add_points(competition, row, GROUP_THROUGH);
            } else if position < usize::from(quotient) {
                add_points(competition, row, bonus.cast_unsigned());
                bonus = bonus.wrapping_sub(GROUP_QUALIFIER_STEP);
            }
        }
    }
    sort_as_one(competition, league, teams)?;
    group_bonuses(
        state,
        competition,
        (GROUP_BEST_FIRST, GROUP_BEST),
        GROUP_GROUPS,
        GROUP_GROUP_BONUS,
    )?;
    sort_table(competition, league, teams)?;
    Ok(())
}

/// A knockout's end (upstream `DIY_CopyTeamGridFromCompToDIY`): its winners put first, the
/// first two ties swapped when the bracket or the next stage's is doubled, a world's ranking
/// applied (upstream ranks the competition's table whatever its stage); then the bracket's
/// places (doubled, a doubled bracket) the order the next stage draws from.
fn knockout_end(
    state: &mut TournamentState,
    competition: &mut RunningCompetition,
    stage: usize,
    ranking: Ranking,
    league: &LeagueRules<'_>,
    teams: &impl TableTeams,
) -> Result<(), NextStageError> {
    let through = state.slot_division_factor(stage);
    if !(through == ONE && state.current_round_index() != 0) {
        winners_first(competition)?;
        let doubled = state.slot_double_count(stage) != 0
            || (through != ONE && next_doubled(state, stage)? != 0);
        if doubled {
            for place in 0..2 {
                let (first, second) = (
                    competition.grid_pairing(place),
                    competition.grid_pairing(place + 2),
                );
                competition.set_grid_pairing(place, second);
                competition.set_grid_pairing(place + 2, first);
            }
        }
        if ranking == Ranking::ByGroup {
            by_group(state, competition, stage, league, teams)?;
        }
    }
    let mut count = competition.num_teams().cast_unsigned();
    if state.slot_double_count(stage) != 0 {
        count <<= 1;
    }
    let count = walked(count.cast_signed());
    if count > 0 && !TournamentState::has_team_index(count - 1) {
        return Err(NextStageError::TeamsPastState(count));
    }
    for place in 0..count {
        state.set_team_index(place, competition.grid_pairing(place));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{
        LeagueSplit, PointsRule, SplitGroup, SplitPair, SplitStage,
    };

    use super::*;
    use crate::competition::league::split::SPLIT_MAGIC;
    use crate::competition::league::split::Split;
    use crate::competition::league_phase::PhaseContests;
    use crate::competition::league_phase::testing::Quiet;
    use crate::competition::running::StandingsRow;
    use crate::competition::table::Line;
    use crate::competition::tournament::OwnDraws;

    /// The names of the teams of identity 0 up: `A`, `B`, ...
    fn name(identity: i32) -> Option<Vec<u8>> {
        let index = u8::try_from(identity).ok()?;
        Some(vec![b'A' + index])
    }

    /// Rules of the engine's draw, its resets' names.
    fn rules() -> StageRules<'static> {
        StageRules {
            reset_names: super::super::ResetNames {
                tournament: b"T",
                league: b"L",
                cup: b"C",
            },
            own_draws: NO_DRAWS,
            splits: &[],
            phases: NO_PHASES,
        }
    }

    /// No league phase.
    const NO_PHASES: &PhaseContests = &PhaseContests::none();

    /// No own draw.
    const NO_DRAWS: &OwnDraws = &OwnDraws::none();

    /// The league rules of `splits`, no league phase.
    fn league(splits: &[Split]) -> LeagueRules<'_> {
        LeagueRules {
            schedule: None,
            splits,
            phases: NO_PHASES,
        }
    }

    #[test]
    fn an_ended_tournament_stays_and_its_last_stage_ends_it() {
        let (mut state, mut competition) =
            (TournamentState::default(), RunningCompetition::default());
        let mut rng = Rng::default();
        state.set_total_matches_in_round(1);
        let advanced = next_stage(
            &mut state,
            &mut competition,
            &rules(),
            |_| None,
            &name,
            &mut Quiet,
            &mut rng,
        );
        assert_eq!(advanced, Ok(Advance::Ended));
        assert_eq!((state.is_active(), state.current_round_index()), (ENDED, 1));
        let advanced = next_stage(
            &mut state,
            &mut competition,
            &rules(),
            |_| None,
            &name,
            &mut Quiet,
            &mut rng,
        );
        assert_eq!(advanced, Ok(Advance::Over));
    }

    #[test]
    fn a_stage_past_the_state_or_of_no_groups_is_refused() {
        let (mut state, mut competition) =
            (TournamentState::default(), RunningCompetition::default());
        let mut rng = Rng::default();
        state.set_round_complete(7);
        let advanced = next_stage(
            &mut state,
            &mut competition,
            &rules(),
            |_| None,
            &name,
            &mut Quiet,
            &mut rng,
        );
        assert_eq!(advanced, Err(NextStageError::StagePastState(7)));
        state.set_round_complete(0);
        state.set_total_matches_in_round(2);
        state.set_slot_is_league_format(0, 1);
        let advanced = next_stage(
            &mut state,
            &mut competition,
            &rules(),
            |_| None,
            &name,
            &mut Quiet,
            &mut rng,
        );
        assert_eq!(advanced, Err(NextStageError::NoGroups(0)));
    }

    #[test]
    fn groups_rank_by_place_their_winners_first() {
        // Two groups of two, two through: one a group.
        let mut state = TournamentState::default();
        state.set_slot_groups(0, 2);
        state.set_slot_division_factor(0, 2);
        let mut competition = RunningCompetition::default();
        competition.set_match_pairs_per_round(2);
        competition.set_total_matches_in_round(2);
        competition.set_num_teams(4);
        for row in 0..4u16 {
            let place = usize::from(row);
            competition.set_team_entry_offset(place, row * ROW_BYTES);
            let line = Line {
                played: 0,
                won: 0,
                drawn: 0,
                lost: 0,
                goals_for: 0,
                goals_against: 0,
                points: u16::from(row == 3),
            };
            competition.set_row(
                place,
                StandingsRow {
                    team: i32::from(row),
                    line,
                },
            );
        }
        by_place(&state, &mut competition, 0, &league(&[]), &name).expect("ranked");
        let order: Vec<u16> = (0..4)
            .map(|place| competition.team_entry_offset(place) / ROW_BYTES)
            .collect();
        // The winners (rows 0, 2) in their groups' order, then the runners-up by their record.
        assert_eq!(order, [0, 2, 3, 1]);
        assert_eq!(competition.row(0).line.points, 32_000);
        assert_eq!(competition.row(3).line.points, 2001);
    }

    /// Two groups of two, `through` of them through, row `r` the team `r`, row 3 a point;
    /// marked as a split league of four would leave it (its stage frozen: rows 1 and 2 its
    /// first group) when `marked`.
    fn groups_of_two(through: u16, marked: bool) -> (TournamentState, RunningCompetition) {
        let mut state = TournamentState::default();
        state.set_slot_groups(0, 2);
        state.set_slot_division_factor(0, through);
        let mut competition = RunningCompetition::default();
        competition.set_comp_id(40);
        competition.set_match_pairs_per_round(2);
        competition.set_total_matches_in_round(2);
        competition.set_num_teams(4);
        for row in 0..4u16 {
            let place = usize::from(row);
            competition.set_team_entry_offset(place, row * ROW_BYTES);
            let line = Line {
                played: 0,
                won: 0,
                drawn: 0,
                lost: 0,
                goals_for: 0,
                goals_against: 0,
                points: u16::from(row == 3),
            };
            competition.set_row(
                place,
                StandingsRow {
                    team: i32::from(row),
                    line,
                },
            );
        }
        if marked {
            competition.set_split_magic(SPLIT_MAGIC);
            competition.set_split_entry(1);
            competition.set_split_clubs(4);
            competition.set_split_comp_id(40);
            competition.set_split_frozen(1);
            for (row, group) in [1, 0, 0, 1].into_iter().enumerate() {
                competition.set_split_group(row, group);
            }
        }
        (state, competition)
    }

    #[test]
    fn a_split_s_state_left_in_the_competition_orders_a_stage_s_tables() {
        let group = |first| SplitGroup {
            first,
            size: 2,
            points: PointsRule::Kept,
        };
        let split = Split::new(LeagueSplit {
            country: 0,
            division: 0,
            clubs: 4,
            cycles: 1,
            days_before: 1,
            days: vec![vec![SplitPair {
                home: 0,
                away: 1,
                matrix: false,
            }]],
            weeks: None,
            stages: vec![SplitStage {
                first_day: 0,
                groups: vec![group(0), group(2)],
                reset: false,
                keep: false,
                rows: false,
                wins: false,
                hosts: None,
                places: None,
                members: Some(vec![1, 0, 0, 1]),
                stage_title: None,
                table: None,
                annual: false,
            }],
        })
        .expect("a split");
        let splits = [split];
        let first_two = |competition: &RunningCompetition| {
            let mut rows: Vec<u16> = (0..2)
                .map(|place| competition.team_entry_offset(place) / ROW_BYTES)
                .collect();
            rows.sort_unstable();
            rows
        };
        // By place (two through: one sort; three: a second for the place some go through on),
        // and by group (two sorts): each sort the split's, rows 1 and 2 its first group.
        for (through, ranking) in [
            (2, Ranking::ByPlace),
            (3, Ranking::ByPlace),
            (2, Ranking::ByGroup),
        ] {
            let ranked = |marked: bool| {
                let (state, mut competition) = groups_of_two(through, marked);
                match ranking {
                    Ranking::ByPlace => {
                        by_place(&state, &mut competition, 0, &league(&splits), &name)
                    }
                    Ranking::ByGroup => {
                        by_group(&state, &mut competition, 0, &league(&splits), &name)
                    }
                }
                .expect("ranked");
                first_two(&competition)
            };
            assert_eq!(ranked(true), [1, 2], "{through} through, {ranking:?}");
            assert_ne!(
                ranked(false),
                [1, 2],
                "{through} through, {ranking:?}: no split"
            );
        }
    }

    #[test]
    fn a_knockout_s_winners_come_first() {
        let mut state = TournamentState::default();
        state.set_slot_division_factor(0, 2);
        let mut competition = RunningCompetition::default();
        competition.set_match_pairs_per_round(2);
        competition.set_num_teams(4);
        for place in 0..4u8 {
            competition.set_grid_pairing(usize::from(place), place);
        }
        competition.set_cup_round_result(0, crate::competition::cup::ResultFlags::AWAY_WON);
        knockout_end(
            &mut state,
            &mut competition,
            0,
            Ranking::ByPlace,
            &league(&[]),
            &name,
        )
        .expect("ended");
        let order: Vec<u8> = (0..4).map(|place| state.team_index(place)).collect();
        assert_eq!(order, [1, 2, 0, 3]);
        // A doubled next bracket swaps the first two ties.
        state.set_slot_double_count(1, 1);
        for place in 0..4u8 {
            competition.set_grid_pairing(usize::from(place), place);
        }
        knockout_end(
            &mut state,
            &mut competition,
            0,
            Ranking::ByPlace,
            &league(&[]),
            &name,
        )
        .expect("ended");
        let order: Vec<u8> = (0..4).map(|place| state.team_index(place)).collect();
        assert_eq!(order, [0, 3, 1, 2]);
    }
}
