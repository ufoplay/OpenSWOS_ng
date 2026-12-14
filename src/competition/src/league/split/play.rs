//! A split league's days (upstream src/league_split.c, after the SWOS 96/97 Mod's design:
//! tools/split.py, MIT, Davide Lorigliola; docs/PLAN.md M5 #9b2b): from the split on, each
//! match's rows from
//! the split's days ([`pair`], `LeagueSplit_Pair`), the days counted ([`count`],
//! `LeagueSplit_Count`), the table frozen into a stage's groups as the stage starts (`freeze`),
//! the head-to-head points before the split ([`after_result`], `LeagueSplit_AfterResult`), the
//! table's order in its groups ([`sort`], `LeagueSplit_Sort`). The career calendar's days after
//! a freeze (`calendar`) noted for the career to write ([`SplitDays`]); the table a stage keeps
//! and its stage title
//! (`LeaguePlayoffs_KeepStage`, `LeaguePlayoffs_StageTable`, `WorldPlayoff_StageEnded`) come
//! with M5 #9b3.

use openswos_competitions_json_resource::CompetitionType;
use openswos_math::walked;
use openswos_world_rules_resource::{PointsRule, SplitPair, SplitStage};

use super::super::play::{PlayError, entry_row, sort_split_table};
use super::calendar::{SplitDays, days};
use super::zones::ZonePlace;
use super::{SPLIT_CLUBS, SPLIT_MAGIC, Split};
use crate::codes::CAREER_CLUB;
use crate::league::place_row;
use crate::league_playoffs::StageBanks;
use crate::rules_library::{CLUBS, STAGE_TABLES};
use crate::running::{RunningCompetition, STANDINGS_ROWS};
use crate::table::{Line, ROW_BYTES, Score, TableTeams};
use crate::world_playoff::{StageKnockout, stage_ended};

/// A split's head-to-head points, each pair of rows' (`row * clubs + other`): those of a split
/// of 8 clubs at most (`LEAGUE_SPLIT_H2H`).
pub const HEAD_TO_HEAD: usize = 64;

/// A row's group before the freeze gives it one: none.
const NO_GROUP: u8 = 0xFF;

/// A match's sides: a day every club plays is the clubs halved.
const SIDES: u8 = 2;

/// The day before the split's first (its last match's result brings the split).
const DAY_BEFORE_SPLIT: i32 = -1;

/// What upstream's split keeps outside the competition, for every league of the session
/// (src/league_split.c's globals): the head-to-head points, the career league's and a simulated
/// league's; between a match's progress and its result, the stage due and the stage ended; the
/// career calendar's walk; what its stages' ends keep: every league's stage tables
/// (league_playoffs.c's), the career league's stage knockout due (world_playoff.c's); the career
/// club's last zone place found; the career calendar's days a career league's freeze told again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitState {
    /// The career league's head-to-head points (`g_leagueSplitH2H`). The original keeps them in
    /// no save: a career loaded before its split had none of those won before, and half of too
    /// few after it. Ours does while the split is to come ([`Self::head_to_head_to_come`]).
    pub career: [u8; HEAD_TO_HEAD],
    /// A simulated league's (`s_simH2H`).
    pub simulated: [u8; HEAD_TO_HEAD],
    /// The day (+ 1) whose stage starts once the match's result is in (`s_pend`).
    pub pending: u8,
    /// The day (+ 1) a stage ended on, its table kept once the match's result is in (`s_end`).
    pub ended: u8,
    /// The career calendar's walk of the season (`s_walking`): no stage starts in it, and the
    /// places are the rows until the stage is played.
    pub walking: bool,
    /// Every league's stage tables (`g_leagueStages`, saved with the career).
    pub stages: StageBanks,
    /// The career league's stage knockout due (`s_pendStage`), for the career's calendar to
    /// build (M7).
    pub stage_knockout: Option<StageKnockout>,
    /// The career club's place in its zone, as the last zone place found left it (`s_zone`:
    /// none when it was not in zones).
    pub zone: Option<ZonePlace>,
    /// The career calendar's days the career league's last freeze told again, for the career to
    /// write as soon as the call that froze it returns (upstream's freeze writes them:
    /// `calendar`); none once written.
    pub calendar: Option<SplitDays>,
}

impl Default for SplitState {
    /// Upstream's at the session's start: all 0.
    fn default() -> Self {
        Self {
            career: [0; HEAD_TO_HEAD],
            simulated: [0; HEAD_TO_HEAD],
            pending: 0,
            ended: 0,
            walking: false,
            stages: StageBanks::default(),
            stage_knockout: None,
            zone: None,
            calendar: None,
        }
    }
}

impl SplitState {
    /// The career league `competition`'s head-to-head points, each pair of its rows', while the
    /// split they count for is to come: what a career saved then is played on with. None for a
    /// league no split of `splits` takes them in, one with no result yet (the first starts them
    /// from 0), one already split, nor one the career club is not in.
    #[must_use]
    pub fn head_to_head_to_come(
        &self,
        splits: &[Split],
        competition: &RunningCompetition,
    ) -> Option<&[u8]> {
        let split = active(competition, splits)?;
        let to_come = matches!(counts_head_to_head(split), Ok(true))
            && competition.split_frozen() == 0
            && competition.matches_played_count() != 0
            && matches!(career_league(competition), Ok(true));
        let clubs = usize::from(split.clubs());
        self.career.get(..clubs * clubs).filter(|_| to_come)
    }

    /// A loaded career's stage knockout under way, play-off `play_off` of country `country`'s
    /// league, as its stage's end left it once built: the league `competition`'s, its stage's
    /// table the one its end kept ([`stages`](Self::stages), saved with the career). The
    /// original does not save it: the play-off that is built when this one ends ('then_build')
    /// never was after a load. Nothing for a play-off no stage of `splits` ends with, nor for
    /// a stage that keeps no table.
    pub fn restore_stage_knockout(
        &mut self,
        splits: &[Split],
        competition: &RunningCompetition,
        (country, play_off): (u8, u8),
    ) {
        let ends_with = |stage: &SplitStage| stage.stage_title == Some(play_off);
        let Some((split, at)) = splits
            .iter()
            .filter(|split| split.country().0 == country)
            .find_map(|split| Some((split, split.stages().iter().position(ends_with)?)))
        else {
            return;
        };
        let Some((bank, table)) = self
            .stages
            .bank(country)
            .zip(split.stages()[at].table.map(usize::from))
            .filter(|&(_, table)| table < STAGE_TABLES)
        else {
            return;
        };
        let after = split
            .stages()
            .get(at + 1)
            .map_or_else(|| split.days().len(), |next| usize::from(next.first_day));
        let last_day = (usize::from(split.days_before()) + after).saturating_sub(1);
        self.stage_knockout = Some(StageKnockout {
            due: false,
            country,
            division: split.division(),
            play_off,
            week: competition.phase_start_month(last_day),
            table: bank.tables[table][..usize::from(bank.counts[table]).min(CLUBS)].to_vec(),
        });
    }
}

/// The split `competition` plays now, of `splits` (upstream `active_of`): a league's, its state
/// marked, its number one of `splits`, its league's id and clubs the competition's.
pub(super) fn active<'a>(
    competition: &RunningCompetition,
    splits: &'a [Split],
) -> Option<&'a Split> {
    if competition.kind() != Some(CompetitionType::League)
        || competition.split_magic() != SPLIT_MAGIC
        || competition.split_comp_id() != competition.comp_id()
        || i16::from(competition.split_clubs()) != competition.num_teams()
    {
        return None;
    }
    usize::from(competition.split_entry())
        .checked_sub(1)
        .and_then(|index| splits.get(index))
}

/// The day after the split the league plays: below 0, a day before it.
pub(super) fn day_of(competition: &RunningCompetition, split: &Split) -> i32 {
    i32::from(competition.league_match_progress()) - i32::from(split.days_before())
}

/// The stage of day `day` after the split: the last whose first day it has reached.
pub(super) fn stage_of(split: &Split, day: usize) -> usize {
    let stages = split.stages();
    (1..stages.len())
        .rev()
        .find(|&stage| day >= usize::from(stages[stage].first_day))
        .unwrap_or(0)
}

/// Stage `stage` of `split`.
fn stage(split: &Split, stage: usize) -> Result<&SplitStage, PlayError> {
    split
        .stages()
        .get(stage)
        .ok_or(PlayError::SplitStage(stage))
}

/// Whether `split` takes the points its clubs won against each other before it: a group of its
/// first stage starts from half of them.
fn counts_head_to_head(split: &Split) -> Result<bool, PlayError> {
    Ok(stage(split, 0)?
        .groups
        .iter()
        .any(|group| group.points == PointsRule::HeadToHeadHalf))
}

/// Whether the competition is the career league: the career club in one of its rows
/// (upstream `is_career_league`).
fn career_league(competition: &RunningCompetition) -> Result<bool, PlayError> {
    for row in 0..walked(competition.num_teams()) {
        if row >= STANDINGS_ROWS {
            return Err(PlayError::RowPastTable(row));
        }
        if competition.row(row).team == CAREER_CLUB {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The slot of `row` among the first `clubs` places (upstream `slot_of`: the place the pairs
/// before the split knew it by), 0 when none.
fn slot_of(competition: &RunningCompetition, row: usize, clubs: usize) -> usize {
    (0..clubs)
        .find(|&slot| usize::try_from(competition.shuffle_and_pad(slot).cast_signed()) == Ok(row))
        .unwrap_or(0)
}

/// Match `number` of day `day` after the split. Faithful to the original: the split's pairs are
/// one list from the day's first, so a match past the day's is the next day's.
fn pair_at(split: &Split, day: usize, number: usize) -> Result<SplitPair, PlayError> {
    let first: usize = split.days().iter().take(day).map(Vec::len).sum();
    split
        .days()
        .iter()
        .flatten()
        .nth(first + number)
        .copied()
        .ok_or(PlayError::SplitPairPastDays { day, pair: number })
}

/// Match `number` of day `day` after the split: its home row and its away row (upstream
/// `rows`). Its places are the table's frozen for the day's stage (rows already in a fixture
/// list's, and before the stage is played); its host, for a pair that says so, from the
/// stage's matrix of the slots before the split.
pub(super) fn rows(
    competition: &RunningCompetition,
    split: &Split,
    day: usize,
    number: usize,
) -> Result<(usize, usize), PlayError> {
    let index = stage_of(split, day);
    let stage = stage(split, index)?;
    let pair = pair_at(split, day, number)?;
    let (mut home, mut away) = (usize::from(pair.home), usize::from(pair.away));
    if usize::from(competition.split_frozen()) == index + 1 && !stage.rows {
        home = usize::from(competition.split_place_row(home));
        away = usize::from(competition.split_place_row(away));
    }
    if pair.matrix
        && let Some(hosts) = &stage.hosts
    {
        let clubs = usize::from(split.clubs());
        if hosts[slot_of(competition, home, clubs)][slot_of(competition, away, clubs)] == 0 {
            std::mem::swap(&mut home, &mut away);
        }
    }
    Ok((home, away))
}

/// `points` as a byte: past 255, 255.
fn clamped(points: u32) -> u8 {
    u8::try_from(points).unwrap_or(u8::MAX)
}

/// `points` as upstream writes them back, a word: its low one.
fn word(points: u32) -> u16 {
    let [low, high, ..] = points.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// Stage `index` of `split` starts (upstream `freeze`): the table sorted (the last results in
/// its order); a 'keep' stage's table kept in `state`'s stage tables (Malta's Opening Round);
/// every figure from 0 for a stage that resets; the table's places now its rows'
/// (in the stage's order of them); each row's group (by place, or by membership), its points
/// before (the first tie-break) and its points by its group's rule (kept, halved up or down,
/// from 0, half those won against the group's clubs before the split, the career league's or a
/// simulated one's, from `state`); the stage frozen, the table sorted in its groups; in the
/// career league, the career calendar's days from the stage's first noted in `state`
/// ([`SplitDays`]).
fn freeze(
    competition: &mut RunningCompetition,
    splits: &[Split],
    split: &Split,
    index: usize,
    state: &mut SplitState,
    teams: &impl TableTeams,
) -> Result<(), PlayError> {
    let stage = stage(split, index)?;
    let clubs = usize::from(split.clubs());
    let career = career_league(competition)?;
    sort_split_table(competition, splits, teams)?;
    if stage.keep {
        state
            .stages
            .keep_stage(competition, teams, split.country().0, split.division())?;
    }
    let head_to_head = if career {
        &state.career
    } else {
        &state.simulated
    };
    if stage.reset {
        for row in 0..clubs {
            let mut standings = competition.row(row);
            standings.line = Line::default();
            competition.set_row(row, standings);
        }
    }
    for place in 0..clubs {
        // Faithful to the original: the entry's row as a byte.
        let [row, ..] = (competition.team_entry_offset(place) / ROW_BYTES).to_le_bytes();
        competition.set_split_place_row(place, row);
    }
    if let Some(places) = &stage.places {
        let before: Vec<u8> = (0..clubs)
            .map(|place| competition.split_place_row(place))
            .collect();
        for (place, &from) in places.iter().enumerate() {
            competition.set_split_place_row(place, before[usize::from(from)]);
        }
    }
    for row in 0..SPLIT_CLUBS {
        competition.set_split_group(row, NO_GROUP);
    }
    if let Some(members) = &stage.members {
        for (row, &group) in members.iter().enumerate() {
            let points = competition.row(row).line.points;
            competition.set_split_group(row, group);
            competition.set_split_pre(row, clamped(u32::from(points)));
        }
    } else {
        for (index, group) in stage.groups.iter().enumerate() {
            let first = usize::from(group.first);
            let places = first..first + usize::from(group.size);
            for place in places.clone() {
                let row = usize::from(competition.split_place_row(place));
                if row >= STANDINGS_ROWS {
                    return Err(PlayError::RowPastTable(row));
                }
                let mut standings = competition.row(row);
                let before = u32::from(standings.line.points);
                competition.set_split_group(row, u8::try_from(index).expect("4 groups"));
                competition.set_split_pre(row, clamped(before));
                let after = match group.points {
                    PointsRule::Kept => before,
                    PointsRule::HalfUp => (before + 1) >> 1,
                    PointsRule::HalfDown => before >> 1,
                    PointsRule::FromZero => {
                        competition.set_split_pre(row, 0);
                        0
                    }
                    PointsRule::HeadToHeadHalf => {
                        let mut won = 0;
                        for other in places.clone() {
                            let at = row * clubs + usize::from(competition.split_place_row(other));
                            let points =
                                head_to_head.get(at).ok_or(PlayError::HeadToHeadPast(at))?;
                            won += u32::from(*points);
                        }
                        competition.set_split_pre(row, clamped(won));
                        won >> 1
                    }
                };
                standings.line.points = word(after);
                competition.set_row(row, standings);
            }
        }
    }
    // Faithful to the original: the stage (+ 1) a byte.
    let [frozen, ..] = (index + 1).to_le_bytes();
    competition.set_split_frozen(frozen);
    sort_split_table(competition, splits, teams)?;
    if career {
        state.calendar = Some(days(competition, split, stage.first_day)?);
    }
    Ok(())
}

/// Day `day`'s stage frozen, unless it is or the calendar walks the season (upstream
/// `stage_due`).
fn stage_due(
    competition: &mut RunningCompetition,
    splits: &[Split],
    split: &Split,
    day: usize,
    state: &mut SplitState,
    teams: &impl TableTeams,
) -> Result<(), PlayError> {
    let index = stage_of(split, day);
    if usize::from(competition.split_frozen()) != index + 1 && !state.walking {
        freeze(competition, splits, split, index, state, teams)?;
    }
    Ok(())
}

/// The rest of the split's day once the career club may play no more of it (upstream
/// `LeagueSplit_RestOfDayWithoutCareerClub`'s test): none but a split of `splits` running and a
/// day after it; its stage frozen when due, then the day's matches left (from its first once a
/// day's matches are done, else from the group's counter), each its home row and away row. The
/// caller plays the day's rest when no team a player controls is in them.
///
/// # Errors
///
/// [`PlayError`] when the stage cannot freeze, or a match is past the split's pairs or its row
/// past the table.
pub fn day_left(
    competition: &mut RunningCompetition,
    splits: &[Split],
    state: &mut SplitState,
    teams: &impl TableTeams,
) -> Result<Option<Vec<(usize, usize)>>, PlayError> {
    let Some(split) = active(competition, splits) else {
        return Ok(None);
    };
    let Ok(day) = usize::try_from(day_of(competition, split)) else {
        return Ok(None);
    };
    let Some(today) = split.days().get(day).map(Vec::len) else {
        return Ok(None);
    };
    stage_due(competition, splits, split, day, state, teams)?;
    let first = if competition.league_current_slot() != 0 {
        0
    } else {
        usize::from(competition.half_groups_counter())
    };
    let mut left = Vec::new();
    for number in first..today {
        let (home, away) = rows(competition, split, day, number)?;
        if let Some(row) = [home, away].into_iter().find(|&row| row >= STANDINGS_ROWS) {
            return Err(PlayError::RowPastTable(row));
        }
        left.push((home, away));
    }
    Ok(Some(left))
}

/// The match's rows from the split on (upstream `LeagueSplit_Pair`), home first; none for the
/// engine's pairing (no split of `splits` running, a day before the split, which marks a new
/// season's table not frozen, or past its days). The day's stage frozen first when it is due.
///
/// # Errors
///
/// [`PlayError`] when a stage cannot freeze, the match is past the split's pairs or its row
/// past the table.
pub(in crate::league) fn pair(
    competition: &mut RunningCompetition,
    splits: &[Split],
    state: &mut SplitState,
    teams: &impl TableTeams,
) -> Result<Option<(usize, usize)>, PlayError> {
    let Some(split) = active(competition, splits) else {
        return Ok(None);
    };
    let Ok(day) = usize::try_from(day_of(competition, split)) else {
        competition.set_split_frozen(0);
        return Ok(None);
    };
    if day >= split.days().len() {
        return Ok(None);
    }
    stage_due(competition, splits, split, day, state, teams)?;
    let number = if competition.league_current_slot() != 0 {
        0
    } else {
        usize::from(competition.half_groups_counter())
    };
    let (home, away) = rows(competition, split, day, number)?;
    if let Some(row) = [home, away].into_iter().find(|&row| row >= STANDINGS_ROWS) {
        return Err(PlayError::RowPastTable(row));
    }
    Ok(Some((home, away)))
}

/// The league's day after a match from the split on (upstream `LeagueSplit_Count`): the day's
/// matches counted, at its end the next day and its month, the stage due and the stage ended
/// noted in `state` (unless the calendar walks the season), and after the last the league over.
/// Before the split, its last day's last match notes the split due. Whether it counted the
/// match: if not, the engine counts it.
pub(in crate::league) fn count(
    competition: &mut RunningCompetition,
    splits: &[Split],
    state: &mut SplitState,
) -> bool {
    let Some(split) = active(competition, splits) else {
        return false;
    };
    let slot = competition.league_current_slot();
    let day = day_of(competition, split);
    let Ok(day) = usize::try_from(day) else {
        let number = if slot != 0 {
            0
        } else {
            competition.half_groups_counter()
        };
        if day == DAY_BEFORE_SPLIT
            && !state.walking
            && u32::from(number) + 1 == u32::from(competition.matches_per_half())
        {
            state.pending = 1;
        }
        return false;
    };
    let days = split.days();
    if day >= days.len() {
        return false;
    }
    let mut played = competition.half_groups_counter();
    if slot != 0 {
        competition.set_league_current_slot(0);
        played = 0;
    }
    played = played.wrapping_add(1);
    competition.set_half_groups_counter(played);
    let matches = |day: &Vec<SplitPair>| u16::from(u8::try_from(day.len()).expect("255 a day"));
    let today = matches(&days[day]);
    let next = days
        .get(day + 1)
        .map_or(u16::from(split.clubs() / SIDES), matches);
    competition.set_matches_per_half(today);
    if played < today {
        return true;
    }
    competition.set_league_current_slot(1);
    competition.set_matches_per_half(next);
    let progress = competition.league_match_progress().wrapping_add(1);
    competition.set_league_match_progress(progress);
    competition.set_view_random_phase(competition.phase_start_month(usize::from(progress)));
    if !state.walking {
        // Faithful to the original: the next day (+ 1) a byte.
        let [pending, ..] = (day + 1 + 1).to_le_bytes();
        state.pending = pending;
        let next_stage = split
            .stages()
            .get(stage_of(split, day) + 1)
            .map_or(days.len(), |stage| usize::from(stage.first_day));
        if day + 1 == next_stage {
            let [ended, ..] = (day + 1).to_le_bytes();
            state.ended = ended;
        }
    }
    if day + 1 >= days.len() {
        competition.set_min_substitutes(0);
    }
    true
}

/// After a match's result is in the table (upstream `LeagueSplit_AfterResult`): before the
/// split, in a split of head-to-head points (its first stage's), the points the match's rows
/// `(home, away)` won against each other added (the career league's, or a simulated one's;
/// from 0 at the season's first result); the table of the stage that ended sorted and kept as
/// its stage table, in the career league its stage knockout due (in `state`); the stage due
/// frozen.
///
/// # Errors
///
/// [`PlayError`] when the split has no stage, a row is past the table, a stage's table cannot
/// be kept (a team without its numbers in `teams`), or a stage cannot freeze.
pub(in crate::league) fn after_result(
    competition: &mut RunningCompetition,
    splits: &[Split],
    state: &mut SplitState,
    (home, away): (usize, usize),
    score: Score,
    teams: &impl TableTeams,
) -> Result<(), PlayError> {
    let Some(split) = active(competition, splits) else {
        return Ok(());
    };
    let clubs = usize::from(split.clubs());
    // (Upstream's check that `clubs * clubs` points fit in theirs: a split of head-to-head
    // points has 8 clubs at most, `Split::new`.)
    if counts_head_to_head(split)? && competition.split_frozen() == 0 && !state.walking {
        let points = if career_league(competition)? {
            &mut state.career
        } else {
            &mut state.simulated
        };
        if competition.matches_played_count() == 1 {
            *points = [0; HEAD_TO_HEAD];
        }
        if home < clubs && away < clubs {
            let [win, ..] = competition.points_for_win().to_le_bytes();
            let mut add = |winner: usize, loser: usize, gained: u8| {
                let at = winner * clubs + loser;
                points[at] = points[at].wrapping_add(gained);
            };
            if score.home == score.away {
                add(home, away, 1);
                add(away, home, 1);
            } else if score.home > score.away {
                add(home, away, win);
            } else {
                add(away, home, win);
            }
        }
    }
    if let Some(day) = state.ended.checked_sub(1) {
        let ended = stage(split, stage_of(split, usize::from(day)))?;
        state.ended = 0;
        let country = split.country().0;
        if let Some(table) = ended.table {
            sort_split_table(competition, splits, teams)?;
            state.stages.stage_table(
                competition,
                teams,
                country,
                usize::from(table),
                ended.annual,
            )?;
        }
        if let Some(play_off) = ended.stage_title
            && career_league(competition)?
        {
            // The week of the day just played (of the first, before any).
            let day = competition.league_match_progress().saturating_sub(1);
            let week = competition.phase_start_month(usize::from(day));
            if let Some(knockout) = stage_ended(
                competition,
                teams,
                country,
                split.division(),
                play_off,
                week,
            )? {
                state.stage_knockout = Some(knockout);
            }
        }
    }
    if let Some(day) = state.pending.checked_sub(1) {
        let day = usize::from(day);
        state.pending = 0;
        if day < split.days().len()
            && usize::from(stage(split, stage_of(split, day))?.first_day) == day
        {
            stage_due(competition, splits, split, day, state, teams)?;
        }
    }
    Ok(())
}

/// The table in its groups after the engine's sort (upstream `LeagueSplit_Sort`), once a stage
/// is frozen: the places of each group in turn, each in the table's order (a place of no group
/// left where it was); then, in a group, equal points ordered by the points before rounding,
/// or by the wins (a stage that says so), the table's order kept otherwise.
///
/// # Errors
///
/// [`PlayError`] when the frozen stage is not the split's, or a place is past the order or its
/// entry no row's.
pub(in crate::league) fn sort(
    competition: &mut RunningCompetition,
    splits: &[Split],
) -> Result<(), PlayError> {
    let Some(split) = active(competition, splits) else {
        return Ok(());
    };
    let Some(frozen) = usize::from(competition.split_frozen()).checked_sub(1) else {
        return Ok(());
    };
    let stage = stage(split, frozen)?;
    let clubs = usize::from(split.clubs());
    let rows = (0..clubs)
        .map(|place| place_row(competition, place))
        .collect::<Result<Vec<_>, _>>()?;
    let mut grouped = Vec::with_capacity(clubs);
    for group in 0..stage.groups.len() {
        for (place, &row) in rows.iter().enumerate() {
            if usize::from(competition.split_group(row)) == group {
                grouped.push(competition.team_entry_offset(place));
            }
        }
    }
    for (place, entry) in grouped.into_iter().enumerate() {
        competition.set_team_entry_offset(place, entry);
    }
    for _ in 0..clubs {
        for place in 0..clubs.saturating_sub(1) {
            let first = entry_row(competition.team_entry_offset(place))?;
            let second = entry_row(competition.team_entry_offset(place + 1))?;
            let (above, below) = (competition.row(first).line, competition.row(second).line);
            if above.points != below.points
                || competition.split_group(first) != competition.split_group(second)
            {
                continue;
            }
            let behind = if stage.wins {
                above.won < below.won
            } else {
                competition.split_pre(first) < competition.split_pre(second)
            };
            if behind {
                let entry = competition.team_entry_offset(place);
                competition.set_team_entry_offset(place, competition.team_entry_offset(place + 1));
                competition.set_team_entry_offset(place + 1, entry);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{LeagueSplit, SplitGroup};

    use super::*;
    use crate::running::StandingsRow;

    /// A match of places (or rows) `home` and `away`, its host the pair's.
    fn match_of(home: u8, away: u8) -> SplitPair {
        SplitPair {
            home,
            away,
            matrix: false,
        }
    }

    /// A group of `size` places from `first`, its points by `points`.
    fn group(first: u8, size: u8, points: PointsRule) -> SplitGroup {
        SplitGroup {
            first,
            size,
            points,
        }
    }

    /// A stage from day `first_day` of `groups`, no flag, no matrix, places or members.
    fn stage_of_groups(first_day: u8, groups: Vec<SplitGroup>) -> SplitStage {
        SplitStage {
            first_day,
            groups,
            reset: false,
            keep: false,
            rows: false,
            wins: false,
            hosts: None,
            places: None,
            members: None,
            stage_title: None,
            table: None,
            annual: false,
        }
    }

    /// Four clubs, two days before the split; after it a day of each group's pair, the pairs
    /// the other way round, a day of one match; one stage of two groups of two.
    fn four() -> LeagueSplit {
        LeagueSplit {
            country: 31,
            division: 0,
            clubs: 4,
            cycles: 2,
            days_before: 2,
            days: vec![
                vec![match_of(0, 1), match_of(2, 3)],
                vec![match_of(1, 0), match_of(3, 2)],
                vec![match_of(0, 2)],
            ],
            weeks: None,
            stages: vec![stage_of_groups(
                0,
                vec![group(0, 2, PointsRule::Kept), group(2, 2, PointsRule::Kept)],
            )],
        }
    }

    /// `split` checked.
    fn checked(split: LeagueSplit) -> Split {
        Split::new(split).expect("a split")
    }

    /// League 40 of `split`'s clubs, the split's state marked (its first of the world's): each
    /// row the team of its number, in place and slot order, no point yet; 3 points a win.
    fn league(split: &LeagueSplit) -> RunningCompetition {
        let clubs = split.clubs;
        let mut competition = RunningCompetition::default();
        competition.set_comp_id(40);
        competition.set_num_teams(i16::from(clubs));
        competition.set_match_pairs_per_round(1);
        competition.set_total_matches_in_round(i16::from(clubs));
        competition.set_points_for_win(3);
        competition.set_min_substitutes(1);
        competition.set_split_magic(SPLIT_MAGIC);
        competition.set_split_entry(1);
        competition.set_split_clubs(clubs);
        competition.set_split_comp_id(40);
        for row in 0..clubs {
            let index = usize::from(row);
            competition.set_shuffle_and_pad(index, row);
            competition.set_team_entry_offset(index, u16::from(row) * ROW_BYTES);
            competition.set_row(
                index,
                StandingsRow {
                    team: i32::from(row),
                    line: Line::default(),
                },
            );
        }
        competition
    }

    /// Row `row`'s points set.
    fn set_points(competition: &mut RunningCompetition, row: usize, points: u16) {
        let mut standings = competition.row(row);
        standings.line.points = points;
        competition.set_row(row, standings);
    }

    /// The rows' points.
    fn points(competition: &RunningCompetition, clubs: usize) -> Vec<u16> {
        (0..clubs)
            .map(|row| competition.row(row).line.points)
            .collect()
    }

    /// The rows of the table's places.
    fn order(competition: &RunningCompetition, clubs: usize) -> Vec<u16> {
        (0..clubs)
            .map(|place| competition.team_entry_offset(place) / ROW_BYTES)
            .collect()
    }

    /// Each team's name: its number's digits.
    fn name(identity: i32) -> Option<Vec<u8>> {
        Some(identity.to_string().into_bytes())
    }

    /// The teams named by [`name`], team `n` of team file 31 its `n`th, its global number 100
    /// past it (the career club 99).
    struct Numbered;

    impl TableTeams for Numbered {
        fn name(&self, identity: i32) -> Option<Vec<u8>> {
            name(identity)
        }

        fn numbers(&self, identity: i32) -> Option<crate::table::TeamNumbers> {
            let ordinal = u16::try_from(identity).unwrap_or(99);
            Some(crate::table::TeamNumbers {
                word: u16::from_be_bytes([31, u8::try_from(ordinal).ok()?]),
                global: 100 + ordinal,
            })
        }
    }

    #[test]
    fn a_split_runs_in_its_league_marked_and_of_its_clubs() {
        let splits = [checked(four())];
        assert!(active(&league(&four()), &splits).is_some());
        let changes: [fn(&mut RunningCompetition); 6] = [
            |competition| competition.set_kind(CompetitionType::Cup),
            |competition| competition.set_split_magic(SPLIT_MAGIC + 1),
            |competition| competition.set_split_entry(0),
            |competition| competition.set_split_entry(2),
            |competition| competition.set_split_comp_id(41),
            |competition| competition.set_split_clubs(5),
        ];
        for (index, change) in changes.into_iter().enumerate() {
            let mut competition = league(&four());
            change(&mut competition);
            assert!(active(&competition, &splits).is_none(), "change {index}");
        }
    }

    #[test]
    fn a_day_s_stage_is_the_last_it_has_reached() {
        let mut split = four();
        split.stages = [0, 3, 5]
            .into_iter()
            .map(|first| stage_of_groups(first, Vec::new()))
            .collect();
        let split = checked(split);
        let stages: Vec<usize> = (0..7).map(|day| stage_of(&split, day)).collect();
        assert_eq!(stages, [0, 0, 0, 1, 1, 2, 2]);
        assert_eq!(stage(&split, 3), Err(PlayError::SplitStage(3)));
        let mut none = four();
        none.stages.clear();
        assert_eq!(stage_of(&checked(none), 9), 0);
    }

    #[test]
    fn a_match_past_its_day_s_is_the_next_day_s() {
        let mut split = four();
        split.days = vec![
            vec![match_of(0, 1)],
            Vec::new(),
            vec![match_of(2, 3), match_of(1, 0)],
        ];
        let split = checked(split);
        assert_eq!(pair_at(&split, 1, 0), Ok(match_of(2, 3)));
        assert_eq!(pair_at(&split, 0, 1), Ok(match_of(2, 3)));
        assert_eq!(pair_at(&split, 2, 1), Ok(match_of(1, 0)));
        assert_eq!(
            pair_at(&split, 2, 2),
            Err(PlayError::SplitPairPastDays { day: 2, pair: 2 })
        );
    }

    #[test]
    fn a_match_s_places_are_the_frozen_table_s_and_its_host_the_matrix_s() {
        let split = checked(four());
        let mut competition = league(&four());
        for (place, row) in [3, 2, 1, 0].into_iter().enumerate() {
            competition.set_split_place_row(place, row);
        }
        assert_eq!(rows(&competition, &split, 0, 0), Ok((0, 1)), "not frozen");
        competition.set_split_frozen(1);
        assert_eq!(rows(&competition, &split, 0, 1), Ok((1, 0)), "frozen");
        let mut fixture_list = four();
        fixture_list.stages[0].rows = true;
        let fixture_list = checked(fixture_list);
        assert_eq!(rows(&competition, &fixture_list, 0, 0), Ok((0, 1)), "rows");
        // The host from the matrix, by the slots before the split (row 0 in slot 1).
        let mut hosted = four();
        hosted.days[0][0].matrix = true;
        let mut hosts = vec![vec![1; 4]; 4];
        hosts[1][0] = 0;
        hosted.stages[0].hosts = Some(hosts);
        let hosted = checked(hosted);
        let mut competition = league(&four());
        competition.set_shuffle_and_pad(0, 1);
        competition.set_shuffle_and_pad(1, 0);
        assert_eq!(rows(&competition, &hosted, 0, 0), Ok((1, 0)), "swapped");
        competition.set_shuffle_and_pad(0, 0);
        competition.set_shuffle_and_pad(1, 1);
        assert_eq!(rows(&competition, &hosted, 0, 0), Ok((0, 1)), "kept");
        // A row in no slot: slot 0's.
        competition.set_shuffle_and_pad(0, 0xFF);
        assert_eq!(slot_of(&competition, 0, 4), 0);
        assert_eq!(slot_of(&competition, 3, 4), 3);
    }

    #[test]
    fn the_freeze_groups_the_table_by_place_and_rounds_each_group_s_points() {
        let mut split = four();
        split.stages[0].groups = vec![
            group(0, 1, PointsRule::HalfUp),
            group(1, 1, PointsRule::HalfDown),
            group(2, 1, PointsRule::FromZero),
            group(3, 1, PointsRule::Kept),
        ];
        let splits = [checked(split)];
        let mut competition = league(&four());
        // Rows by points the other way round: the table's places by the sort, rows 3 to 0.
        for (row, points) in [3, 7, 9, 300].into_iter().enumerate() {
            set_points(&mut competition, row, points);
        }
        freeze(
            &mut competition,
            &splits,
            &splits[0],
            0,
            &mut SplitState::default(),
            &name,
        )
        .expect("frozen");
        let place_rows: Vec<u8> = (0..4)
            .map(|place| competition.split_place_row(place))
            .collect();
        assert_eq!(place_rows, [3, 2, 1, 0]);
        // Row 3 (300) halved up, row 2 (9) down, row 1 from 0, row 0 kept.
        assert_eq!(points(&competition, 4), [3, 0, 4, 150]);
        let groups: Vec<u8> = (0..4).map(|row| competition.split_group(row)).collect();
        assert_eq!(groups, [3, 2, 1, 0]);
        let pre: Vec<u8> = (0..4).map(|row| competition.split_pre(row)).collect();
        assert_eq!(
            pre,
            [3, 0, 9, u8::MAX],
            "row 1's from 0; row 3's 255 at most"
        );
        assert_eq!(competition.split_frozen(), 1);
        assert_eq!(order(&competition, 4), [3, 2, 1, 0], "in its groups");
        assert_eq!(competition.split_group(4), NO_GROUP);
    }

    #[test]
    fn a_stage_may_reset_reorder_its_places_or_group_by_membership() {
        let mut split = four();
        split.stages[0].reset = true;
        split.stages[0].places = Some(vec![1, 0, 3, 2]);
        let splits = [checked(split)];
        let mut competition = league(&four());
        for (row, points) in [3, 7, 9, 12].into_iter().enumerate() {
            set_points(&mut competition, row, points);
        }
        freeze(
            &mut competition,
            &splits,
            &splits[0],
            0,
            &mut SplitState::default(),
            &name,
        )
        .expect("frozen");
        assert_eq!(points(&competition, 4), [0; 4], "every figure from 0");
        let place_rows: Vec<u8> = (0..4)
            .map(|place| competition.split_place_row(place))
            .collect();
        assert_eq!(place_rows, [2, 3, 0, 1], "place p the table's places[p]");
        let mut split = four();
        split.stages[0].members = Some(vec![1, 0, 1, 0]);
        let splits = [checked(split)];
        let mut competition = league(&four());
        set_points(&mut competition, 2, 8);
        freeze(
            &mut competition,
            &splits,
            &splits[0],
            0,
            &mut SplitState::default(),
            &name,
        )
        .expect("frozen");
        let groups: Vec<u8> = (0..4).map(|row| competition.split_group(row)).collect();
        assert_eq!(groups, [1, 0, 1, 0]);
        assert_eq!(
            (competition.split_pre(2), competition.row(2).line.points),
            (8, 8),
            "its points kept"
        );
        assert_eq!(order(&competition, 4), [1, 3, 2, 0], "its groups in turn");
    }

    #[test]
    fn a_career_league_s_freeze_tells_the_calendar_s_days_from_the_stage_s_first_again() {
        let mut split = four();
        split
            .stages
            .push(stage_of_groups(2, vec![group(0, 4, PointsRule::Kept)]));
        let splits = [checked(split)];
        let mut competition = league(&four());
        competition.set_comp_slot(9);
        // Rows by points the other way round: the table's places by the sort, rows 3 to 0.
        for (row, points) in [3, 7, 9, 300].into_iter().enumerate() {
            set_points(&mut competition, row, points);
        }
        let mut state = SplitState::default();
        freeze(&mut competition, &splits, &splits[0], 1, &mut state, &name).expect("frozen");
        assert_eq!(state.calendar, None, "not the career league's: none");
        competition.set_row(
            3,
            StandingsRow {
                team: CAREER_CLUB,
                line: competition.row(3).line,
            },
        );
        freeze(&mut competition, &splits, &splits[0], 1, &mut state, &name).expect("frozen");
        // Day 2's match of places 0 and 2: rows 3 (the career club) and 1.
        assert_eq!(
            state.calendar,
            Some(SplitDays {
                slot: 9,
                before: 2,
                from: 2,
                days: vec![vec![[CAREER_CLUB, 1]]],
            })
        );
    }

    #[test]
    fn head_to_head_points_are_half_those_won_against_the_group() {
        let mut split = four();
        split.stages[0].groups = vec![group(0, 4, PointsRule::HeadToHeadHalf)];
        let splits = [checked(split)];
        let mut state = SplitState::default();
        // Row r won r + q against row q (a simulated league's).
        for row in 0..4 {
            for other in 0..4 {
                state.simulated[row * 4 + other] = u8::try_from(row + other).expect("6");
            }
        }
        let mut competition = league(&four());
        freeze(&mut competition, &splits, &splits[0], 0, &mut state, &name).expect("frozen");
        // Row r: 4r + 6 won, its points half.
        assert_eq!(points(&competition, 4), [3, 5, 7, 9]);
        let pre: Vec<u8> = (0..4).map(|row| competition.split_pre(row)).collect();
        assert_eq!(pre, [6, 10, 14, 18]);
        // The career league's, the career club among its rows.
        let mut competition = league(&four());
        competition.set_row(
            0,
            StandingsRow {
                team: CAREER_CLUB,
                line: Line::default(),
            },
        );
        freeze(
            &mut competition,
            &splits,
            &splits[0],
            0,
            &mut state,
            &|_| Some(b"C".to_vec()),
        )
        .expect("frozen");
        assert_eq!(points(&competition, 4), [0; 4], "the career's: none won");
        // A place's row past the points: refused.
        let mut competition = league(&four());
        competition.set_team_entry_offset(0, 63 * ROW_BYTES);
        competition.set_row(
            63,
            StandingsRow {
                team: 3,
                line: Line::default(),
            },
        );
        competition.set_team_entry_offset(3, 0);
        competition.set_match_pairs_per_round(0);
        assert_eq!(
            freeze(&mut competition, &splits, &splits[0], 0, &mut state, &name),
            Err(PlayError::HeadToHeadPast(63 * 4 + 63))
        );
    }

    #[test]
    fn a_frozen_place_s_row_past_the_table_is_refused() {
        let splits = [checked(four())];
        let mut competition = league(&four());
        // No group to sort: the places' entries unchecked.
        competition.set_match_pairs_per_round(0);
        competition.set_team_entry_offset(0, 64 * ROW_BYTES);
        assert_eq!(
            freeze(
                &mut competition,
                &splits,
                &splits[0],
                0,
                &mut SplitState::default(),
                &name
            ),
            Err(PlayError::RowPastTable(64))
        );
    }

    #[test]
    fn the_career_league_is_the_career_club_s() {
        let mut competition = league(&four());
        assert_eq!(career_league(&competition), Ok(false));
        competition.set_row(
            3,
            StandingsRow {
                team: CAREER_CLUB,
                line: Line::default(),
            },
        );
        assert_eq!(career_league(&competition), Ok(true));
        let mut competition = league(&four());
        competition.set_num_teams(65);
        assert_eq!(
            career_league(&competition),
            Err(PlayError::RowPastTable(64))
        );
    }

    #[test]
    fn the_split_pairs_its_days_freezing_each_stage_as_it_starts() {
        let splits = [checked(four())];
        let mut state = SplitState::default();
        let mut competition = league(&four());
        competition.set_split_frozen(2);
        competition.set_league_match_progress(1);
        assert_eq!(pair(&mut competition, &splits, &mut state, &name), Ok(None));
        assert_eq!(
            competition.split_frozen(),
            0,
            "before the split: a new season's"
        );
        competition.set_league_match_progress(5);
        assert_eq!(
            pair(&mut competition, &splits, &mut state, &name),
            Ok(None),
            "past its days"
        );
        // Its first day: the stage frozen (row 3 first), its places the table's.
        set_points(&mut competition, 3, 3);
        competition.set_league_match_progress(2);
        competition.set_league_current_slot(1);
        assert_eq!(
            pair(&mut competition, &splits, &mut state, &name),
            Ok(Some((3, 0)))
        );
        assert_eq!(competition.split_frozen(), 1);
        competition.set_league_current_slot(0);
        competition.set_half_groups_counter(1);
        assert_eq!(
            pair(&mut competition, &splits, &mut state, &name),
            Ok(Some((1, 2)))
        );
        // In the calendar's walk: no stage frozen, the places the rows.
        let mut walked = league(&four());
        walked.set_league_match_progress(2);
        let mut walking = SplitState {
            walking: true,
            ..SplitState::default()
        };
        assert_eq!(
            pair(&mut walked, &splits, &mut walking, &name),
            Ok(Some((0, 1)))
        );
        assert_eq!(walked.split_frozen(), 0);
        // No split running: the engine's.
        let mut other = league(&four());
        other.set_split_magic(0);
        assert_eq!(pair(&mut other, &splits, &mut state, &name), Ok(None));
        // A frozen place's row past the table: refused.
        competition.set_split_place_row(2, 64);
        assert_eq!(
            pair(&mut competition, &splits, &mut state, &name),
            Err(PlayError::RowPastTable(64))
        );
    }

    #[test]
    fn the_day_left_is_its_matches_from_the_group_s_counter_or_its_first() {
        let splits = [checked(four())];
        let mut state = SplitState::default();
        let mut competition = league(&four());
        competition.set_league_match_progress(1);
        assert_eq!(
            day_left(&mut competition, &splits, &mut state, &name),
            Ok(None),
            "before the split"
        );
        competition.set_league_match_progress(5);
        assert_eq!(
            day_left(&mut competition, &splits, &mut state, &name),
            Ok(None),
            "past its days"
        );
        // Its first day, one match of it done: the other; the stage frozen.
        competition.set_league_match_progress(2);
        competition.set_half_groups_counter(1);
        assert_eq!(
            day_left(&mut competition, &splits, &mut state, &name),
            Ok(Some(vec![(2, 3)]))
        );
        assert_eq!(competition.split_frozen(), 1);
        // A day's matches done: the day's from its first.
        competition.set_league_current_slot(1);
        assert_eq!(
            day_left(&mut competition, &splits, &mut state, &name),
            Ok(Some(vec![(0, 1), (2, 3)]))
        );
        let mut other = league(&four());
        other.set_split_magic(0);
        assert_eq!(
            day_left(&mut other, &splits, &mut state, &name),
            Ok(None),
            "no split running"
        );
        competition.set_split_place_row(2, 64);
        assert_eq!(
            day_left(&mut competition, &splits, &mut state, &name),
            Err(PlayError::RowPastTable(64))
        );
    }

    #[test]
    fn the_split_counts_its_days_and_notes_what_is_due() {
        let mut split = four();
        split.stages.push(stage_of_groups(1, Vec::new()));
        let splits = [checked(split)];
        let mut state = SplitState::default();
        let mut competition = league(&four());
        // The last day before the split, its last match: the split due.
        competition.set_league_match_progress(1);
        competition.set_half_groups_counter(1);
        competition.set_matches_per_half(2);
        assert!(!count(&mut competition, &splits, &mut state));
        assert_eq!(state.pending, 1);
        state.pending = 0;
        state.walking = true;
        assert!(!count(&mut competition, &splits, &mut state));
        assert_eq!(state.pending, 0, "not in the walk");
        state.walking = false;
        competition.set_half_groups_counter(0);
        assert!(!count(&mut competition, &splits, &mut state));
        assert_eq!(state.pending, 0, "not its last match");
        competition.set_league_match_progress(0);
        competition.set_half_groups_counter(1);
        assert!(!count(&mut competition, &splits, &mut state));
        assert_eq!(state.pending, 0, "not the last day");
        // A day of one match, its slot set: its match the first.
        competition.set_league_match_progress(1);
        competition.set_league_current_slot(1);
        competition.set_matches_per_half(1);
        assert!(!count(&mut competition, &splits, &mut state));
        assert_eq!(state.pending, 1, "the slot's: its first match");
        state.pending = 0;
        competition.set_league_current_slot(0);
        // The split's first day: its first match, then its second.
        competition.set_league_match_progress(2);
        competition.set_league_current_slot(1);
        competition.set_half_groups_counter(7);
        assert!(count(&mut competition, &splits, &mut state));
        assert_eq!(
            (
                competition.league_current_slot(),
                competition.half_groups_counter(),
                competition.matches_per_half()
            ),
            (0, 1, 2)
        );
        competition.set_phase_start_month(3, 0x44);
        assert!(count(&mut competition, &splits, &mut state));
        assert_eq!(
            (
                competition.league_current_slot(),
                competition.matches_per_half(),
                competition.league_match_progress(),
                competition.view_random_phase()
            ),
            (1, 2, 3, 0x44)
        );
        // Tomorrow's stage due, today's ended.
        assert_eq!((state.pending, state.ended), (2, 1));
        assert_eq!(competition.min_substitutes(), 1);
        // The last day: the league over, the next day's matches the clubs halved.
        let mut state = SplitState::default();
        competition.set_league_match_progress(4);
        competition.set_league_current_slot(1);
        assert!(count(&mut competition, &splits, &mut state));
        assert_eq!(competition.matches_per_half(), 2);
        assert_eq!(competition.min_substitutes(), 0);
        assert_eq!((state.pending, state.ended), (4, 3));
        // In the walk, nothing noted; past the days, the engine's.
        let mut walking = SplitState {
            walking: true,
            ..SplitState::default()
        };
        competition.set_league_match_progress(2);
        competition.set_league_current_slot(0);
        competition.set_half_groups_counter(1);
        assert!(count(&mut competition, &splits, &mut walking));
        assert_eq!((walking.pending, walking.ended), (0, 0));
        competition.set_league_match_progress(5);
        assert!(!count(&mut competition, &splits, &mut walking));
    }

    #[test]
    fn head_to_head_points_are_kept_while_their_split_is_to_come() {
        let mut split = four();
        split.stages[0].groups = vec![group(0, 4, PointsRule::HeadToHeadHalf)];
        let splits = [checked(split)];
        let mut state = SplitState::default();
        state.career[1] = 3;
        let mut competition = league(&four());
        let seat = |competition: &mut RunningCompetition, team| {
            let line = Line::default();
            competition.set_row(3, StandingsRow { team, line });
        };
        seat(&mut competition, CAREER_CLUB);
        assert_eq!(
            state.head_to_head_to_come(&splits, &competition),
            None,
            "no result yet: the first starts them from 0"
        );
        competition.set_matches_played_count(1);
        let mut points = [0; 16];
        points[1] = 3;
        assert_eq!(
            state.head_to_head_to_come(&splits, &competition),
            Some(&points[..]),
            "each pair of the four clubs'"
        );
        // Another split's points, another league, a league the career club is not in: none.
        assert_eq!(
            state.head_to_head_to_come(&[checked(four())], &competition),
            None
        );
        assert_eq!(state.head_to_head_to_come(&[], &competition), None);
        seat(&mut competition, 3);
        assert_eq!(state.head_to_head_to_come(&splits, &competition), None);
        seat(&mut competition, CAREER_CLUB);
        competition.set_split_frozen(1);
        assert_eq!(
            state.head_to_head_to_come(&splits, &competition),
            None,
            "already taken"
        );
    }

    #[test]
    fn head_to_head_points_count_before_the_split() {
        let mut split = four();
        split.stages[0].groups = vec![group(0, 4, PointsRule::HeadToHeadHalf)];
        let splits = [checked(split)];
        let mut state = SplitState::default();
        state.simulated[5] = 9;
        let mut competition = league(&four());
        let score = |home, away| Score { home, away };
        // The season's first result: the points from 0.
        competition.set_matches_played_count(1);
        after_result(
            &mut competition,
            &splits,
            &mut state,
            (0, 1),
            score(2, 0),
            &name,
        )
        .expect("noted");
        assert_eq!((state.simulated[1], state.simulated[5]), (3, 0));
        competition.set_matches_played_count(2);
        after_result(
            &mut competition,
            &splits,
            &mut state,
            (0, 1),
            score(1, 1),
            &name,
        )
        .expect("noted");
        assert_eq!((state.simulated[1], state.simulated[4]), (4, 1));
        after_result(
            &mut competition,
            &splits,
            &mut state,
            (2, 3),
            score(0, 1),
            &name,
        )
        .expect("noted");
        assert_eq!((state.simulated[11], state.simulated[14]), (0, 3));
        // A row past the clubs: none.
        let before = state.clone();
        after_result(
            &mut competition,
            &splits,
            &mut state,
            (4, 0),
            score(1, 0),
            &name,
        )
        .expect("noted");
        assert_eq!(state, before);
        // The career league's, frozen, or in the walk: not the simulated's.
        competition.set_row(
            3,
            StandingsRow {
                team: CAREER_CLUB,
                line: Line::default(),
            },
        );
        after_result(
            &mut competition,
            &splits,
            &mut state,
            (0, 2),
            score(1, 0),
            &name,
        )
        .expect("noted");
        assert_eq!((state.career[2], state.simulated[2]), (3, 0));
        competition.set_split_frozen(1);
        let before = state.clone();
        after_result(
            &mut competition,
            &splits,
            &mut state,
            (0, 2),
            score(1, 0),
            &name,
        )
        .expect("noted");
        assert_eq!(state, before, "after the split");
        competition.set_split_frozen(0);
        state.walking = true;
        after_result(
            &mut competition,
            &splits,
            &mut state,
            (0, 2),
            score(1, 0),
            &name,
        )
        .expect("noted");
        assert_eq!(state.career[2], 3, "in the walk");
        // A split of none: none.
        let plain = [checked(four())];
        let mut state = SplitState::default();
        after_result(
            &mut league(&four()),
            &plain,
            &mut state,
            (0, 1),
            score(1, 0),
            &name,
        )
        .expect("noted");
        assert_eq!(state, SplitState::default());
    }

    #[test]
    fn a_stage_s_end_sorts_a_kept_table_and_its_start_freezes() {
        let mut split = four();
        split.stages[0].table = Some(0);
        split
            .stages
            .push(stage_of_groups(2, vec![group(0, 4, PointsRule::Kept)]));
        let splits = [checked(split)];
        let mut competition = league(&four());
        set_points(&mut competition, 3, 3);
        let mut state = SplitState {
            ended: 2,
            ..SplitState::default()
        };
        assert_eq!(
            after_result(
                &mut competition.clone(),
                &splits,
                &mut state.clone(),
                (0, 1),
                Score { home: 0, away: 0 },
                &name,
            ),
            Err(PlayError::UnknownTeam(3)),
            "a kept table's teams need their numbers"
        );
        after_result(
            &mut competition,
            &splits,
            &mut state,
            (0, 1),
            Score { home: 0, away: 0 },
            &Numbered,
        )
        .expect("noted");
        assert_eq!(state.ended, 0);
        assert_eq!(
            order(&competition, 4)[0],
            3,
            "the stage's table kept: sorted"
        );
        let bank = state.stages.bank(31).expect("its bank");
        assert_eq!((bank.counts[0], bank.fresh), (4, 1));
        assert_eq!(
            (
                bank.tables[0][0].team,
                bank.tables[0][0].glob,
                bank.tables[0][0].points
            ),
            (0x1F03, 103, 3)
        );
        assert_eq!(state.stage_knockout, None, "no title: none due");
        // A stage that keeps none: not sorted.
        let mut competition = league(&four());
        set_points(&mut competition, 3, 3);
        state.ended = 3;
        after_result(
            &mut competition,
            &splits,
            &mut state,
            (0, 1),
            Score { home: 0, away: 0 },
            &name,
        )
        .expect("noted");
        assert_eq!(order(&competition, 4), [0, 1, 2, 3]);
        // The day a stage starts on: frozen; another day, or past the days: not.
        for (pending, frozen) in [(3, 2), (2, 0), (9, 0)] {
            let mut competition = league(&four());
            state.pending = pending;
            after_result(
                &mut competition,
                &splits,
                &mut state,
                (0, 1),
                Score { home: 0, away: 0 },
                &name,
            )
            .expect("noted");
            assert_eq!(state.pending, 0);
            assert_eq!(competition.split_frozen(), frozen, "pending {pending}");
        }
        // A split running without a stage: refused.
        let mut stageless = four();
        stageless.stages.clear();
        let stageless = [checked(stageless)];
        assert_eq!(
            after_result(
                &mut league(&four()),
                &stageless,
                &mut state,
                (0, 1),
                Score { home: 0, away: 0 },
                &name
            ),
            Err(PlayError::SplitStage(0))
        );
    }

    #[test]
    fn a_loaded_career_s_stage_knockout_is_its_stage_s_kept_table_s() {
        let mut split = four();
        split.stages[0].stage_title = Some(5);
        split.stages[0].table = Some(1);
        split
            .stages
            .push(stage_of_groups(2, vec![group(0, 4, PointsRule::Kept)]));
        split.division = 2;
        let splits = [checked(split)];
        let mut competition = league(&four());
        let career_row = competition.row(1);
        competition.set_row(
            1,
            StandingsRow {
                team: CAREER_CLUB,
                ..career_row
            },
        );
        set_points(&mut competition, 3, 3);
        // The split's second day, its stage's last, just played: in its week.
        competition.set_league_match_progress(4);
        competition.set_phase_start_month(3, 0x47);
        let mut played = SplitState {
            ended: 2,
            ..SplitState::default()
        };
        after_result(
            &mut competition,
            &splits,
            &mut played,
            (0, 1),
            Score { home: 0, away: 0 },
            &Numbered,
        )
        .expect("noted");
        let mut built = played.stage_knockout.clone().expect("due");
        built.due = false;
        let mut loaded = SplitState {
            stages: played.stages.clone(),
            ..SplitState::default()
        };
        for other in [(31, 4), (30, 5)] {
            loaded.restore_stage_knockout(&splits, &competition, other);
            assert_eq!(loaded.stage_knockout, None, "no stage's: {other:?}");
        }
        loaded.restore_stage_knockout(&splits, &competition, (31, 5));
        assert_eq!(loaded.stage_knockout, Some(built));
        // A league of no tables kept.
        let mut bare = SplitState::default();
        bare.restore_stage_knockout(&splits, &competition, (31, 5));
        assert_eq!(bare.stage_knockout, None);
        // The last stage's: the week of the split's last day.
        let mut last = four();
        (last.stages[0].stage_title, last.stages[0].table) = (Some(5), Some(1));
        competition.set_phase_start_month(4, 0x49);
        loaded.restore_stage_knockout(&[checked(last)], &competition, (31, 5));
        let week = loaded.stage_knockout.map(|knockout| knockout.week);
        assert_eq!(week, Some(0x49));
    }

    #[test]
    fn a_stage_title_is_due_in_the_career_league_and_a_keep_stage_s_table_kept() {
        let mut split = four();
        split.stages[0].stage_title = Some(5);
        split.stages[0].keep = true;
        split.division = 2;
        let splits = [checked(split)];
        let mut state = SplitState {
            ended: 2,
            ..SplitState::default()
        };
        // Not the career league: none due.
        let mut competition = league(&four());
        competition.set_league_match_progress(3);
        competition.set_phase_start_month(2, 0x47);
        after_result(
            &mut competition.clone(),
            &splits,
            &mut state,
            (0, 1),
            Score { home: 0, away: 0 },
            &Numbered,
        )
        .expect("noted");
        assert_eq!(state.stage_knockout, None);
        // The career league's: its table, the week of the day just played.
        competition.set_row(
            1,
            StandingsRow {
                team: CAREER_CLUB,
                line: Line::default(),
            },
        );
        state.ended = 2;
        after_result(
            &mut competition,
            &splits,
            &mut state,
            (0, 1),
            Score { home: 0, away: 0 },
            &Numbered,
        )
        .expect("noted");
        let knockout = state.stage_knockout.clone().expect("due");
        assert_eq!(
            (
                knockout.country,
                knockout.division,
                knockout.play_off,
                knockout.week
            ),
            (31, 2, 5, 0x47)
        );
        assert_eq!(knockout.table.len(), 4);
        assert_eq!(knockout.table[1].glob, 199, "the career club's");
        // Before any day: the first day's week.
        let mut first = competition.clone();
        first.set_league_match_progress(0);
        first.set_phase_start_month(0, 0x41);
        state.ended = 2;
        after_result(
            &mut first,
            &splits,
            &mut state,
            (0, 1),
            Score { home: 0, away: 0 },
            &Numbered,
        )
        .expect("noted");
        assert_eq!(
            state.stage_knockout.as_ref().map(|due| due.week),
            Some(0x41)
        );
        // A 'keep' stage's table kept as it starts: places and points alone.
        let mut competition = league(&four());
        set_points(&mut competition, 2, 7);
        let mut standings = competition.row(2);
        standings.line.won = 2;
        competition.set_row(2, standings);
        let mut state = SplitState::default();
        freeze(
            &mut competition,
            &splits,
            &splits[0],
            0,
            &mut state,
            &Numbered,
        )
        .expect("frozen");
        let bank = state.stages.bank(31).expect("its bank");
        assert_eq!((bank.kept_division, bank.kept_count), (2, 4));
        assert_eq!(
            (bank.kept[0].glob, bank.kept[0].points, bank.kept[0].won),
            (102, 7, 0)
        );
    }

    #[test]
    fn the_table_is_ordered_in_its_groups_then_by_points_before_or_wins() {
        let mut split = four();
        split.stages[0].members = Some(vec![1, 0, 1, 0]);
        let splits = [checked(split.clone())];
        let mut competition = league(&four());
        for row in 0..4 {
            competition.set_split_group(row, [1, 0, 1, 0][row]);
            competition.set_split_pre(row, [5, 1, 3, 2][row]);
        }
        sort(&mut competition, &splits).expect("not frozen");
        assert_eq!(
            order(&competition, 4),
            [0, 1, 2, 3],
            "not frozen: the engine's"
        );
        competition.set_split_frozen(1);
        sort(&mut competition, &splits).expect("sorted");
        // Group 0 (rows 1, 3), then group 1 (rows 0, 2); equal points: more before first.
        assert_eq!(order(&competition, 4), [3, 1, 0, 2]);
        // By wins, a stage that says so.
        split.stages[0].wins = true;
        let by_wins = [checked(split)];
        let mut competition = league(&four());
        competition.set_split_frozen(1);
        for row in 0..4 {
            competition.set_split_group(row, 0);
            let mut standings = competition.row(row);
            standings.line.won = [0, 2, 1, 0][row];
            competition.set_row(row, standings);
        }
        set_points(&mut competition, 3, 1);
        sort(&mut competition, &by_wins).expect("sorted");
        assert_eq!(order(&competition, 4), [1, 2, 0, 3], "row 3's points apart");
        // A place of no group stays where it was.
        let mut competition = league(&four());
        competition.set_split_frozen(1);
        for (row, group) in [0, 0xFF, 1, 0].into_iter().enumerate() {
            competition.set_split_group(row, group);
        }
        sort(&mut competition, &by_wins).expect("sorted");
        assert_eq!(
            order(&competition, 4),
            [0, 3, 2, 3],
            "group 0, group 1, place 3 left"
        );
        // A frozen stage the split does not have: refused.
        competition.set_split_frozen(2);
        assert_eq!(
            sort(&mut competition, &by_wins),
            Err(PlayError::SplitStage(1))
        );
    }
}
