//! The career's calendar (docs/PLAN.md M7 #8j; upstream src/career_teams.c's team selection key
//! cache: `TeamSelectionKeyCache_InsertSpaceSorted`, `TeamSelectionKeyCache_BuildFromCompetitionBlock`
//! and its entries' builders, `TeamSelectionKeyCache_GetListPtr`, `…GetListElementPtr`,
//! `…GetCurrentListPtr`, `…GetCurrentSelectedElementPtr`, `Career_UpdateCareerFinishedFlag`,
//! `Career_AdvanceToNextTeamSelectionKeyCacheEntry`, `Career_RetireSlotCalendarEntries`): the
//! season's days, each an entry of its competition slot's matches sorted by its day's key (its
//! month), built from each slot's competition; the entries in turn, the season's end after the
//! last; a split league's days told again as its stage starts ([`split_days`]).
//!
//! The cache is the scalars' `team_selection_key_cache` (the save's 1870 bytes), grown to
//! upstream's buffer ([`KEY_CACHE_LEN`]) when an entry needs the room; its entries' count, the
//! current one's place and offset the scalars'.
//!
//! An entry: its slot, its key, its stride (a word), its phase's flag (0 not yet played), its
//! matches and those left (a signed byte), its round, its legs (0 one, 1 and 2 a tie's, 3 a
//! replay), its round's name; then its matches, 12 bytes each.

use openswos_career_save_resource::CareerScalars;
use openswos_common::code_enum;
use openswos_competitions_json_resource::CompetitionType;
use openswos_rng::Rng;
use thiserror::Error;

mod later;
mod progress;
mod split;

pub use later::change_later;
pub(crate) use progress::record_bracket;
pub use progress::{record_league, reset_progress};
pub use split::{DayTeam, rewrite_split_days, split_days};

use super::finances::{FinanceError, WorldMoney, deduct_weeks};
use super::match_stats::Game;
use super::round_names::RoundNames;
use super::season_record::SeasonRecordError;
use super::squads::BTeamError;
use super::state::CareerState;
use super::world_calendar::WorldDayError;
use openswos_competition::cup::{round_name, stage_name};
use openswos_competition::league::PlayError;
use openswos_competition::running::{
    CUP_ROUND_LEGS, CUP_ROUND_PENALTIES, PHASE_START_MONTHS, PROG_TABLE, RunningCompetition,
};
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_competition::tournament::TournamentState;
use openswos_sim::SimError;

/// Upstream's key cache's bytes (src/career_key_cache.c `KEY_CACHE_BUF_SIZE`): no entry past
/// them.
pub const KEY_CACHE_LEN: usize = 8192;

/// The key cache's bytes a career's save holds (src/save_format_json.c's
/// `team_selection_key_cache` field, `TSKC_SIZE`): a career's cache until an entry needs more
/// room ([`KEY_CACHE_LEN`]).
pub const KEY_CACHE_SAVED: usize = 1870;

/// An entry's fields' offsets: its slot, its key, its stride (a word), its phase's flag, its
/// matches, those left, its round, its legs, its round's name.
const COMP_SLOT: usize = 0;

/// See [`COMP_SLOT`].
const SORT_KEY: usize = 1;

/// See [`COMP_SLOT`].
const STRIDE: usize = 2;

/// See [`COMP_SLOT`].
const PHASE: usize = 4;

/// See [`COMP_SLOT`].
const TOTAL: usize = 5;

/// See [`COMP_SLOT`].
const REMAINING: usize = 6;

/// See [`COMP_SLOT`].
const ROUND: usize = 7;

/// See [`COMP_SLOT`].
const LEGS: usize = 8;

/// See [`COMP_SLOT`].
const ROUND_NAME: usize = 9;

/// The most entries a walk counted in a signed word walks (`count - 1` from `0x7FFF` down).
const SIGNED_WALK: u16 = 0x8000;

/// An entry's header's bytes, before its matches (`KEYCACHE_STRIDE_MIN`).
const HEADER: u16 = 10;

/// A match's bytes in an entry (`TeamSelectionKeyCacheMatchSlot`).
const MATCH_LEN: u16 = 12;

/// The most matches an entry holds (a round's 24); a stride past them, or below the header,
/// is no entry's (`KEYCACHE_STRIDE_MAX`): the walkers stop there.
const MOST_MATCHES: u16 = 24;

/// The stride a walker trusts at most (`KEYCACHE_STRIDE_MAX`).
const STRIDE_MAX: u16 = HEADER + MOST_MATCHES * MATCH_LEN;

/// A career's entry's stride: one match, the club's (`0x16`).
const CAREER_STRIDE: u16 = HEADER + MATCH_LEN;

code_enum! {
    /// An entry's legs.
    enum EntryLeg: u8 {
        /// A single match.
        Single = 0,
        /// A tie's first leg.
        First = 1,
        /// A tie's second leg.
        Second = 2,
        /// A replay.
        Replay = 3,
    }
}

/// A round's legs when a tie (`roundLegs` 2); its penalties when no replay follows a draw
/// (`roundPenalties` 1).
const TIE_LEGS: u16 = 2;

/// See [`TIE_LEGS`].
const NO_REPLAY: u16 = 1;

/// The round a retired entry takes (its slot's next contest's not its).
const RETIRED: u8 = 0xFF;

/// Upstream's halt for an entry past the cache (`0x8889`).
const OVERFLOW: u16 = 0x8889;

/// Why the calendar cannot move on as upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CalendarError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// A read past the cache's or the slot's bytes (upstream reads the memory past them).
    #[error("past the calendar's bytes")]
    Past,
    /// The week's deductions.
    #[error(transparent)]
    Finance(#[from] FinanceError),
    /// The season's record at its end.
    #[error(transparent)]
    SeasonRecord(#[from] SeasonRecordError),
    /// A team of no record (upstream reads past the selection).
    #[error("no team of identity {0}")]
    NoTeam(i32),
    /// A league's fixture not walked.
    #[error(transparent)]
    League(#[from] PlayError),
    /// A league's walk that does not end (upstream walks on forever).
    #[error("a league's walk that does not end")]
    Endless,
    /// A computer club's countdown of the day.
    #[error(transparent)]
    Computer(#[from] SimError),
    /// The B team's call-ups back.
    #[error(transparent)]
    BTeam(#[from] BTeamError),
    /// A world's own components' day.
    #[error(transparent)]
    World(Box<WorldDayError>),
}

impl From<WorldDayError> for CalendarError {
    fn from(error: WorldDayError) -> Self {
        Self::World(Box::new(error))
    }
}

/// What a world's own components do as a day of the calendar passes (upstream World 2026-27's;
/// World 1996-97's none).
pub trait CalendarComponents {
    /// A world's B teams' call-ups for one match back (`BTeam_ReturnMatch`:
    /// [`WorldSquads::return_match`](super::squads::WorldSquads::return_match)), drawn by `rng`.
    ///
    /// # Errors
    ///
    /// The call-ups' [`BTeamError`].
    fn match_returned(&mut self, state: &mut CareerState, rng: &mut Rng) -> Result<(), BTeamError>;
    /// A world's computer clubs' injuries and suspensions counted down (`WorldRules_CpuDay`:
    /// [`computer_clubs_day`](super::mod_rules::computer_clubs_day)), drawn by `rng`.
    ///
    /// # Errors
    ///
    /// [`CalendarError::Computer`] when a club's line-up names no record of it.
    fn computer_day(&mut self, state: &mut CareerState, rng: &mut Rng)
    -> Result<(), CalendarError>;
    /// The day of key `key` played, the competition in play `playing` (the slots' writes go
    /// through it): a world's level cup's rounds, Super Cups, first season's cup, qualifying and
    /// other confederations' ties, play-offs (`CupD_Step`, `SuperCup_Step`, `Ic2026_Step`,
    /// `UefaQual_Daily`, `Conti_Daily`, `WorldPlayoff_Advance`), drawn by `rng`.
    ///
    /// # Errors
    ///
    /// [`CalendarError::World`] for a contest not written into its slot.
    fn day_played(
        &mut self,
        state: &mut CareerState,
        playing: (&mut RunningCompetition, &mut TournamentState),
        key: u8,
        rng: &mut Rng,
    ) -> Result<(), CalendarError>;
}

/// World 1996-97's calendar: none of a world's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NoCalendarComponents;

impl CalendarComponents for NoCalendarComponents {
    fn match_returned(&mut self, _: &mut CareerState, _: &mut Rng) -> Result<(), BTeamError> {
        Ok(())
    }

    fn computer_day(&mut self, _: &mut CareerState, _: &mut Rng) -> Result<(), CalendarError> {
        Ok(())
    }

    fn day_played(
        &mut self,
        _: &mut CareerState,
        _: (&mut RunningCompetition, &mut TournamentState),
        _: u8,
        _: &mut Rng,
    ) -> Result<(), CalendarError> {
        Ok(())
    }
}

/// The season's first and last keys (`InitializeNewSeason`'s walk): the first entry's key; the
/// key of the last of the entries counted, each reached by the one before's stride as it is
/// (none counted: 0).
///
/// Faithful to the original: the entries are counted down in a signed word, so a count past
/// `SIGNED_WALK` walks none.
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk past the cache's bytes.
pub(crate) fn season_keys(state: &CareerState) -> Result<(u8, u8), CalendarError> {
    let cache = &state.scalars.team_selection_key_cache;
    let first = byte(cache, SORT_KEY)?;
    let mut last = 0;
    let mut at = 0;
    let count = state.scalars.team_selection_key_cache_count;
    let walked = if count <= SIGNED_WALK { count } else { 0 };
    for _ in 0..walked {
        last = byte(cache, at + SORT_KEY)?;
        at += usize::from(stride(cache, at)?);
    }
    Ok((first, last))
}

/// Whether the season's calendar has a match of slot `slot` (`Career_SlotInCalendar`): its
/// entries counted, each reached by the one before's stride.
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk past the cache's bytes.
pub fn slot_in_calendar(state: &CareerState, slot: u8) -> Result<bool, CalendarError> {
    let cache = &state.scalars.team_selection_key_cache;
    let mut at = 0;
    for _ in 0..state.scalars.team_selection_key_cache_count {
        if byte(cache, at + COMP_SLOT)? == slot {
            return Ok(true);
        }
        at += usize::from(stride(cache, at)?);
    }
    Ok(false)
}

/// The byte at `at` of the cache.
fn byte(cache: &[u8], at: usize) -> Result<u8, CalendarError> {
    cache.get(at).copied().ok_or(CalendarError::Past)
}

/// The stride of the entry at `at`.
fn stride(cache: &[u8], at: usize) -> Result<u16, CalendarError> {
    let bytes = cache
        .get(at + STRIDE..at + STRIDE + 2)
        .ok_or(CalendarError::Past)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

/// The room for an entry of `bytes` before the first entry whose key is past `key`
/// (`TeamSelectionKeyCache_InsertSpaceSorted`): the entries from there moved on by `bytes`, its
/// offset; after the last entry, its end; the first byte of none. The cache grows to upstream's
/// buffer for the room.
///
/// # Errors
///
/// [`CalendarError::Halt`] past upstream's buffer, [`CalendarError::Past`] for a walk past the
/// cache's bytes.
pub fn insert_sorted(state: &mut CareerState, key: u8, bytes: u16) -> Result<usize, CalendarError> {
    let count = state.scalars.team_selection_key_cache_count.cast_signed();
    let cache = &mut state.scalars.team_selection_key_cache;
    if count == 0 {
        return Ok(0);
    }
    let mut left = count.wrapping_sub(1);
    let mut at = 0;
    while left >= 0 {
        if key < byte(cache, at + SORT_KEY)? {
            break;
        }
        at += usize::from(stride(cache, at)?);
        left -= 1;
    }
    if left < 0 {
        return if at > KEY_CACHE_LEN {
            Err(CalendarError::Halt(OVERFLOW))
        } else {
            Ok(at)
        };
    }
    let mut end = at;
    while left >= 0 {
        end += usize::from(stride(cache, end)?);
        left -= 1;
    }
    let new_end = end + usize::from(bytes);
    if new_end > KEY_CACHE_LEN {
        return Err(CalendarError::Halt(OVERFLOW));
    }
    if cache.len() < new_end {
        cache.resize(KEY_CACHE_LEN, 0);
    }
    // Faithful to the original: words moved from the end down, the room keeping the bytes it
    // held.
    let moved = end - at;
    let words = usize::from(u16::try_from(moved >> 1).unwrap_or(u16::MAX));
    let start = end.checked_sub(2 * words).ok_or(CalendarError::Past)?;
    cache.copy_within(start..end, new_end - 2 * words);
    Ok(at)
}

/// An entry of `bytes` added for key `key` of slot `slot` (its header but its round, legs and
/// round's name: none played, no matches), one more counted: its offset.
fn add_entry(
    state: &mut CareerState,
    (key, slot): (u8, u8),
    bytes: u16,
) -> Result<usize, CalendarError> {
    let at = insert_sorted(state, key, bytes)?;
    let scalars = &mut state.scalars;
    scalars.team_selection_key_cache_count = scalars.team_selection_key_cache_count.wrapping_add(1);
    let cache = &mut scalars.team_selection_key_cache;
    if at + usize::from(HEADER) > KEY_CACHE_LEN {
        return Err(CalendarError::Past);
    }
    if cache.len() < at + usize::from(HEADER) {
        cache.resize(KEY_CACHE_LEN, 0);
    }
    cache[at + SORT_KEY] = key;
    cache[at + COMP_SLOT] = slot;
    cache[at + STRIDE..at + STRIDE + 2].copy_from_slice(&bytes.to_le_bytes());
    cache[at + PHASE] = 0;
    cache[at + TOTAL] = 0;
    cache[at + REMAINING] = 0;
    Ok(at)
}

/// The stride of an entry of a round of `teams` (a career's one match's; else its matches', at
/// most 24).
fn entry_bytes(game: Game, teams: u16) -> u16 {
    match game {
        Game::Career => CAREER_STRIDE,
        Game::Season => HEADER + (teams >> 1).min(MOST_MATCHES) * MATCH_LEN,
    }
}

/// The byte at `at` of the slot.
fn slot_byte(image: &[u8; SLOT_LEN], at: usize) -> Result<u8, CalendarError> {
    image.get(at).copied().ok_or(CalendarError::Past)
}

/// The word at `at` of the slot.
fn slot_word(image: &[u8; SLOT_LEN], at: usize) -> Result<u16, CalendarError> {
    let bytes = image.get(at..at + 2).ok_or(CalendarError::Past)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

/// The calendar's entries of the competition in `slot`
/// (`TeamSelectionKeyCache_BuildFromCompetitionBlock`), each sorted in by its day's key: a
/// league's, one a match day (its phases' months); a cup's, one a round (its progression's
/// months), its round's name the contest's own (`names`) or the round's, a tie its second leg's, a round of replays its replay's (a replay its phase's flag set); a
/// tournament's, one a knockout stage's round as a cup's (its round's name the stage's), one a
/// league stage's match day. A career's entries hold one match.
///
/// # Errors
///
/// [`CalendarError`]'s: the cache is left part changed, as upstream's halts leave it.
pub fn build(
    state: &mut CareerState,
    slot: &SlotBuffer,
    (game, names): (Game, RoundNames<'_>),
) -> Result<(), CalendarError> {
    let image = slot.image();
    let competition = slot.competition();
    let kind = competition.kind();
    let comp_slot = competition.comp_slot();
    if kind == Some(CompetitionType::League) {
        let bytes = entry_bytes(game, competition.num_teams().cast_unsigned());
        for day in 0..usize::from(competition.league_total_matches()) {
            let key = slot_byte(image, PHASE_START_MONTHS + day)?;
            add_entry(state, (key, comp_slot), bytes)?;
        }
        return Ok(());
    }
    if kind == Some(CompetitionType::Cup) {
        let rounds = competition.num_rounds().cast_unsigned();
        let mut teams = competition.num_teams().cast_unsigned();
        let mut month = PROG_TABLE;
        let mut next = |state: &mut CareerState, round: u16, bytes: u16| {
            let key = slot_byte(image, month)?;
            month += 1;
            let at = add_entry(state, (key, comp_slot), bytes)?;
            let name = match names(state, competition.comp_id(), (round, rounds)) {
                Some(name) => name,
                None => {
                    let added = competition.sub_round_counter().cast_unsigned();
                    round_name(round, rounds, added).to_le_bytes()[0]
                }
            };
            let cache = &mut state.scalars.team_selection_key_cache;
            let [round, _] = round.to_le_bytes();
            cache[at + ROUND_NAME] = name;
            cache[at + ROUND] = round;
            Ok::<usize, CalendarError>(at)
        };
        let mut round: u16 = 0;
        while round != rounds {
            let half = teams >> 1;
            let bytes = entry_bytes(game, teams);
            let at = next(state, round, bytes)?;
            let legs = slot_word(image, CUP_ROUND_LEGS + 2 * usize::from(round))?;
            let penalties = slot_word(image, CUP_ROUND_PENALTIES + 2 * usize::from(round))?;
            if legs == TIE_LEGS {
                state.scalars.team_selection_key_cache[at + LEGS] = EntryLeg::First.into();
                let second = next(state, round, bytes)?;
                state.scalars.team_selection_key_cache[second + LEGS] = EntryLeg::Second.into();
            } else {
                state.scalars.team_selection_key_cache[at + LEGS] = EntryLeg::Single.into();
                if penalties != NO_REPLAY {
                    let replay = next(state, round, bytes)?;
                    let cache = &mut state.scalars.team_selection_key_cache;
                    cache[replay + LEGS] = EntryLeg::Replay.into();
                    cache[replay + PHASE] = 1;
                }
            }
            round = round.wrapping_add(1);
            teams = half;
        }
        return Ok(());
    }
    tournament_entries(state, (image, &slot.tournament()), game)
}

/// A tournament's entries (see [`build`]).
fn tournament_entries(
    state: &mut CareerState,
    (image, tournament): (&[u8; SLOT_LEN], &TournamentState),
    game: Game,
) -> Result<(), CalendarError> {
    let third_place = tournament.slot_pad(0) != 0;
    let comp_slot = tournament.comp_slot();
    let stages = tournament.total_matches_in_round().cast_unsigned();
    let mut stage: u16 = 0;
    while stage != stages {
        let at = usize::from(stage);
        if !TournamentState::has_slot(at) {
            return Err(CalendarError::Past);
        }
        let teams = tournament.slot_num_teams(at);
        let bytes = entry_bytes(game, teams);
        let format = tournament.slot_is_league_format(at);
        let mut month = 0;
        let mut next = |state: &mut CareerState| {
            let key = slot_byte(image, TournamentState::month_offset(at, month))?;
            month += 1;
            let entry = add_entry(state, (key, comp_slot), bytes)?;
            let name = stage_name(stage, format, stages, teams, third_place);
            let cache = &mut state.scalars.team_selection_key_cache;
            let [name, _] = name.to_le_bytes();
            let [round, _] = stage.to_le_bytes();
            cache[entry + ROUND_NAME] = name;
            cache[entry + ROUND] = round;
            Ok::<usize, CalendarError>(entry)
        };
        if format == 0 {
            let first = next(state)?;
            if tournament.slot_legs(at) == TIE_LEGS {
                state.scalars.team_selection_key_cache[first + LEGS] = EntryLeg::First.into();
                let second = next(state)?;
                state.scalars.team_selection_key_cache[second + LEGS] = EntryLeg::Second.into();
            } else {
                state.scalars.team_selection_key_cache[first + LEGS] = EntryLeg::Single.into();
                if tournament.slot_penalties(at) != NO_REPLAY {
                    let replay = next(state)?;
                    let cache = &mut state.scalars.team_selection_key_cache;
                    cache[replay + LEGS] = EntryLeg::Replay.into();
                    cache[replay + PHASE] = 1;
                }
            }
        } else {
            // Faithful to the original: its match days a signed word's count.
            let days = tournament.slot_matches(at).cast_signed().max(0);
            for _ in 0..days {
                let day = next(state)?;
                state.scalars.team_selection_key_cache[day + LEGS] = EntryLeg::Single.into();
            }
        }
        stage = stage.wrapping_add(1);
    }
    Ok(())
}

/// The offset of entry `index` (`TeamSelectionKeyCache_GetListPtr`: its index a byte): walked
/// from the first, a stride no entry's stopping the walk there.
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk past the cache's bytes.
pub fn list(state: &CareerState, index: u16) -> Result<usize, CalendarError> {
    let cache = &state.scalars.team_selection_key_cache;
    let [index, _] = index.to_le_bytes();
    let mut at = 0;
    for _ in 0..index {
        let stride = stride(cache, at)?;
        if !(HEADER..=STRIDE_MAX).contains(&stride) {
            return Ok(at);
        }
        at += usize::from(stride);
    }
    Ok(at)
}

/// The offset of entry `index`'s element `element` (`TeamSelectionKeyCache_GetListElementPtr`:
/// 12 bytes each from the entry's start, its index a byte).
///
/// # Errors
///
/// As [`list`]'s.
pub fn list_element(state: &CareerState, index: u16, element: u16) -> Result<usize, CalendarError> {
    let [element, _] = element.to_le_bytes();
    Ok(list(state, index)? + usize::from(element) * usize::from(MATCH_LEN))
}

/// The offset of the current entry's element of the match to play
/// (`TeamSelectionKeyCache_GetCurrentSelectedElementPtr`: its matches less those left, 12 bytes
/// each from the entry's start; the entry's own of none left below zero).
///
/// # Errors
///
/// [`CalendarError::Past`] past the cache's bytes.
pub fn current_element(state: &CareerState) -> Result<usize, CalendarError> {
    let cache = &state.scalars.team_selection_key_cache;
    let at = usize::from(state.scalars.team_selection_key_cache_offset);
    let remaining = byte(cache, at + REMAINING)?;
    if remaining.cast_signed() < 0 {
        return Ok(at);
    }
    let played = byte(cache, at + TOTAL)?.wrapping_sub(remaining);
    Ok(at + usize::from(played) * usize::from(MATCH_LEN))
}

/// The career's finished flag (`Career_UpdateCareerFinishedFlag`): finished once the season is;
/// not while the current entry has matches left; else whether no entry from it on, not yet
/// played, has matches left.
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk past the cache's bytes.
pub fn update_finished(state: &mut CareerState) -> Result<(), CalendarError> {
    let scalars = &state.scalars;
    if scalars.season_finished != 0 {
        state.scalars.career_finished = 1;
        return Ok(());
    }
    let cache = &scalars.team_selection_key_cache;
    let mut at = usize::from(scalars.team_selection_key_cache_offset);
    if byte(cache, at + REMAINING)? != 0 {
        state.scalars.career_finished = 0;
        return Ok(());
    }
    let mut index = scalars.team_selection_key_cache_index;
    let count = scalars.team_selection_key_cache_count;
    loop {
        if byte(cache, at + PHASE)? == 0 && byte(cache, at + REMAINING)? != 0 {
            state.scalars.career_finished = 0;
            return Ok(());
        }
        at += usize::from(stride(cache, at)?);
        index = index.wrapping_add(1);
        if index == count {
            break;
        }
    }
    state.scalars.career_finished = 1;
    Ok(())
}

/// The calendar's next day (`Career_AdvanceToNextTeamSelectionKeyCacheEntry`): the day just
/// played told to the world's components ([`day`]), then the calendar walked on ([`walk`]).
///
/// # Errors
///
/// [`CalendarError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn advance<M: WorldMoney>(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    (game, money, components): (Game, &mut M, &mut dyn CalendarComponents),
    fill: &mut dyn FnMut(&mut CareerState) -> Result<(), SeasonRecordError>,
    rng: &mut Rng,
) -> Result<(), CalendarError> {
    day(state, playing, components, rng)?;
    walk(state, (game, money), fill)
}

/// The day just played told to the world's components (`Career_AdvanceToNextTeamSelectionKeyCacheEntry`'s
/// first steps): its B teams' call-ups back, its computer clubs' countdown (drawn by `rng`),
/// then, the calendar's current entry's key known, its day (its contests written into their
/// slots through the competition in play `playing`). The key, none for a calendar of no
/// entries.
///
/// # Errors
///
/// [`CalendarError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn day(
    state: &mut CareerState,
    playing: (&mut RunningCompetition, &mut TournamentState),
    components: &mut dyn CalendarComponents,
    rng: &mut Rng,
) -> Result<Option<u8>, CalendarError> {
    components.match_returned(state, rng)?;
    components.computer_day(state, rng)?;
    if state.scalars.team_selection_key_cache_count == 0 {
        return Ok(None);
    }
    let at = usize::from(state.scalars.team_selection_key_cache_offset);
    let key = byte(&state.scalars.team_selection_key_cache, at + SORT_KEY)?;
    components.day_played(state, playing, key, rng)?;
    Ok(Some(key))
}

/// The calendar walked on after its day (`Career_AdvanceToNextTeamSelectionKeyCacheEntry`'s
/// rest): in a career, the markets' backlogs and the offers' countdown one more and the week's
/// deductions ([`deduct_weeks`]); the slot's processing and the season's flag none; then the
/// next entry not yet played the current one, else (past the last, or a stride no entry's)
/// the season and the career finished, the season's record filled (`fill`:
/// `Career_FillCurrentSeasonInfo`).
///
/// # Errors
///
/// [`CalendarError`]'s: the state is left part changed, as upstream's halts leave it.
pub fn walk<M: WorldMoney>(
    state: &mut CareerState,
    (game, money): (Game, &mut M),
    fill: &mut dyn FnMut(&mut CareerState) -> Result<(), SeasonRecordError>,
) -> Result<(), CalendarError> {
    match game {
        Game::Career => {
            let scalars = &mut state.scalars;
            scalars.home_market_update_backlog = scalars.home_market_update_backlog.wrapping_add(1);
            scalars.foreign_market_update_backlog =
                scalars.foreign_market_update_backlog.wrapping_add(1);
            scalars.offer_expiry_iterations_remaining =
                scalars.offer_expiry_iterations_remaining.wrapping_add(1);
            deduct_weeks(state, money)?;
        }
        Game::Season => {}
    }
    let scalars = &mut state.scalars;
    scalars.career_slot_processing_in_progress = 0;
    scalars.team_selection_key_cache_end = 0;
    let mut at = usize::from(scalars.team_selection_key_cache_offset);
    let mut index = scalars.team_selection_key_cache_index;
    loop {
        index = index.wrapping_add(1);
        let scalars = &state.scalars;
        let stride = if index == scalars.team_selection_key_cache_count {
            None
        } else {
            Some(stride(&scalars.team_selection_key_cache, at)?)
                .filter(|stride| (HEADER..=STRIDE_MAX).contains(stride))
        };
        let Some(stride) = stride else {
            state.scalars.season_finished = 1;
            state.scalars.career_finished = 1;
            fill(state)?;
            return Ok(());
        };
        at += usize::from(stride);
        if byte(&state.scalars.team_selection_key_cache, at + PHASE)? == 0 {
            let scalars = &mut state.scalars;
            scalars.team_selection_key_cache_index = index;
            scalars.team_selection_key_cache_offset =
                u16::try_from(at).map_err(|_| CalendarError::Past)?;
            return Ok(());
        }
    }
}

/// The calendar's current week: its current entry's key (upstream src/conti_season.c
/// `week_now`, `Conti_WeekNow`: eighths of a month from January, as a contest's months); 0 for
/// no entries.
///
/// # Errors
///
/// [`CalendarError::Past`] for a current entry past the cache's bytes.
pub fn week_now(scalars: &CareerScalars) -> Result<u8, CalendarError> {
    if scalars.team_selection_key_cache_count == 0 {
        return Ok(0);
    }
    let at = usize::from(scalars.team_selection_key_cache_offset);
    byte(&scalars.team_selection_key_cache, at + SORT_KEY)
}

/// The calendar's last week: the latest of its entries' keys (`cal_last`, the Mod 4.1.2's),
/// walked from the first as many as it counts (a signed word: none below zero), an entry of
/// no stride the walk's last; 0 for no entries.
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk past the cache's bytes.
pub fn last_week(scalars: &CareerScalars) -> Result<u8, CalendarError> {
    let cache = &scalars.team_selection_key_cache;
    let count = scalars.team_selection_key_cache_count.cast_signed();
    let mut last = 0;
    let mut at = 0;
    for _ in 0..count.max(0) {
        last = last.max(byte(cache, at + SORT_KEY)?);
        let stride = stride(cache, at)?;
        if stride == 0 {
            break;
        }
        at += usize::from(stride);
    }
    Ok(last)
}

/// Slot `slot`'s entries up to the current one retired (`Career_RetireSlotCalendarEntries`):
/// their round none of its next contest's. Each not retired before keeps the names of the
/// contest the slot holds, when they are known ([`SlotNames`]), by the season shown's low byte
/// and its date key ([`RetiredRows::add_held`]).
///
/// [`SlotNames`]: super::retired_rows::SlotNames
/// [`RetiredRows::add_held`]: super::retired_rows::RetiredRows::add_held
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk past the cache's bytes.
pub fn retire(state: &mut CareerState, slot: u8) -> Result<(), CalendarError> {
    let parts = &mut state.world;
    let names = parts
        .session
        .slot_names
        .get(usize::from(slot))
        .and_then(Option::as_ref);
    let rows = &mut parts.retired_rows;
    let scalars = &mut state.scalars;
    let season = scalars.current_season_showing.to_le_bytes()[0];
    let count = scalars.team_selection_key_cache_count;
    let current = scalars.team_selection_key_cache_index;
    let cache = &mut scalars.team_selection_key_cache;
    let mut at = 0;
    let mut index: u16 = 0;
    while index < count && index <= current {
        if byte(cache, at + COMP_SLOT)? == slot {
            if let Some(names) = names
                && byte(cache, at + ROUND)? != RETIRED
            {
                rows.add_held((slot, season, byte(cache, at + SORT_KEY)?), names);
            }
            *cache.get_mut(at + ROUND).ok_or(CalendarError::Past)? = RETIRED;
        }
        at += usize::from(stride(cache, at)?);
        index += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finances::NoWorldMoney;
    use crate::retired_rows::HeldNames;
    use crate::roster::tests::career;
    use crate::round_names::engine_names;
    use openswos_competition::running::{IMAGE_LEN, RunningCompetition};
    use openswos_competition::tournament::STATE_LEN;

    /// An entry's stride of one match, the tests' (a career's).
    const ONE: u16 = CAREER_STRIDE;

    /// A career of an empty calendar.
    fn state() -> CareerState {
        let mut state = career();
        state.scalars.team_selection_key_cache = vec![0; KEY_CACHE_LEN];
        state.scalars.team_selection_key_cache_count = 0;
        state.scalars.team_selection_key_cache_index = 0;
        state.scalars.team_selection_key_cache_offset = 0;
        state
    }

    #[test]
    fn a_slot_is_in_the_calendar_when_an_entry_counted_is_its() {
        let mut state = state();
        let [low, high] = ONE.to_le_bytes();
        let cache = &mut state.scalars.team_selection_key_cache;
        let second = usize::from(ONE);
        for (at, slot) in [(0, 1), (second, 4)] {
            cache[at + COMP_SLOT] = slot;
            cache[at + STRIDE] = low;
            cache[at + STRIDE + 1] = high;
        }
        assert_eq!(slot_in_calendar(&state, 4), Ok(false), "none counted");
        state.scalars.team_selection_key_cache_count = 1;
        assert_eq!(slot_in_calendar(&state, 1), Ok(true));
        assert_eq!(slot_in_calendar(&state, 4), Ok(false), "past the count");
        state.scalars.team_selection_key_cache_count = 2;
        assert_eq!(slot_in_calendar(&state, 4), Ok(true));
        assert_eq!(slot_in_calendar(&state, 2), Ok(false));
        state.scalars.team_selection_key_cache.truncate(second);
        assert_eq!(
            slot_in_calendar(&state, 4),
            Err(CalendarError::Past),
            "an entry past the cache"
        );
    }

    /// The keys of `state`'s entries, in order.
    fn keys(state: &CareerState) -> Vec<u8> {
        let cache = &state.scalars.team_selection_key_cache;
        let mut at = 0;
        (0..state.scalars.team_selection_key_cache_count)
            .map(|_| {
                let key = cache[at + SORT_KEY];
                at += usize::from(stride(cache, at).expect("a stride"));
                key
            })
            .collect()
    }

    /// The slot of `competition`.
    fn slot_of(competition: &RunningCompetition) -> SlotBuffer {
        let mut image = [0; SLOT_LEN];
        image[..IMAGE_LEN].copy_from_slice(competition.image());
        SlotBuffer::from_image(&image)
    }

    #[test]
    fn an_entry_goes_after_the_keys_up_to_its_own() {
        let mut state = state();
        for key in [5, 3, 9, 3] {
            add_entry(&mut state, (key, 0), ONE).expect("added");
        }
        assert_eq!(keys(&state), [3, 3, 5, 9]);
        state.scalars.team_selection_key_cache_count = 1;
        let full = u16::try_from(KEY_CACHE_LEN).expect("a word");
        assert_eq!(
            insert_sorted(&mut state, 0, full),
            Err(CalendarError::Halt(OVERFLOW))
        );
    }

    #[test]
    fn an_entry_may_go_at_the_buffer_s_very_end() {
        let mut state = state();
        // Entries filling the buffer whole: 8192 bytes of 32 strides of 256.
        let stride: u16 = 256;
        let entries = KEY_CACHE_LEN / usize::from(stride);
        for entry in 0..entries {
            let at = entry * usize::from(stride);
            let cache = &mut state.scalars.team_selection_key_cache;
            cache[at + STRIDE..at + STRIDE + 2].copy_from_slice(&stride.to_le_bytes());
        }
        state.scalars.team_selection_key_cache_count = u16::try_from(entries).expect("few");
        assert_eq!(insert_sorted(&mut state, 1, ONE), Ok(KEY_CACHE_LEN));
    }

    #[test]
    fn a_league_s_days_are_its_phases_months() {
        let mut state = state();
        let mut league = RunningCompetition::default();
        league.set_num_teams(4);
        league.set_comp_slot(2);
        league.set_league_total_matches(3);
        for (day, month) in [7, 1, 4].into_iter().enumerate() {
            league.set_phase_start_month(day, month);
        }
        build(&mut state, &slot_of(&league), (Game::Career, &engine_names)).expect("built");
        assert_eq!(keys(&state), [1, 4, 7]);
        assert_eq!(state.scalars.team_selection_key_cache[COMP_SLOT], 2);
        // A season's game: an entry of each match of the round (two of four teams).
        let mut season = self::state();
        build(
            &mut season,
            &slot_of(&league),
            (Game::Season, &engine_names),
        )
        .expect("built");
        assert_eq!(
            stride(&season.scalars.team_selection_key_cache, 0),
            Ok(HEADER + 2 * MATCH_LEN)
        );
    }

    #[test]
    fn a_cup_s_rounds_are_its_months_ties_and_replays() {
        let mut state = state();
        let mut cup = RunningCompetition::default();
        cup.set_kind(CompetitionType::Cup);
        cup.set_num_teams(4);
        cup.set_num_rounds(2);
        cup.set_sub_round_counter(1);
        for (at, month) in [2, 3, 6].into_iter().enumerate() {
            cup.set_prog_table(at, month);
        }
        // The first round a tie, the final a single match of no replay.
        cup.set_cup_round_legs(0, TIE_LEGS);
        cup.set_cup_round_penalties(1, NO_REPLAY);
        build(&mut state, &slot_of(&cup), (Game::Career, &engine_names)).expect("built");
        assert_eq!(keys(&state), [2, 3, 6]);
        let cache = &state.scalars.team_selection_key_cache;
        let one = usize::from(ONE);
        assert_eq!(
            [cache[LEGS], cache[one + LEGS], cache[2 * one + LEGS]].map(EntryLeg::from),
            [EntryLeg::First, EntryLeg::Second, EntryLeg::Single]
        );
        // The final has no replay (penalties none): its round's name the final's.
        assert_eq!(cache[2 * one + ROUND], 1);
        assert_eq!(cache[2 * one + ROUND_NAME], 8);
        assert_eq!(state.scalars.team_selection_key_cache_count, 3);
        // A contest's own names, for the rounds it names.
        let contest = cup.comp_id();
        let names = |_: &CareerState, comp_id, rounds| {
            (comp_id == contest && rounds == (0, 2)).then_some(5)
        };
        let mut named = self::state();
        build(&mut named, &slot_of(&cup), (Game::Career, &names)).expect("built");
        let cache = &named.scalars.team_selection_key_cache;
        let names = [0, one, 2 * one].map(|at| cache[at + ROUND_NAME]);
        assert_eq!(names, [5, 5, 8]);
    }

    #[test]
    fn a_tournament_s_stages_are_rounds_and_match_days() {
        let mut state = state();
        let mut tournament = TournamentState::default();
        tournament.set_kind(CompetitionType::Tournament);
        tournament.set_total_matches_in_round(2);
        tournament.set_slot_is_league_format(0, 1);
        tournament.set_slot_matches(0, 2);
        tournament.set_slot_num_teams(0, 8);
        tournament.set_slot_month(0, 0, 4);
        tournament.set_slot_month(0, 1, 5);
        tournament.set_slot_num_teams(1, 2);
        tournament.set_slot_penalties(1, 0);
        tournament.set_slot_month(1, 0, 9);
        tournament.set_slot_month(1, 1, 10);
        let mut image = [0; SLOT_LEN];
        image[..STATE_LEN].copy_from_slice(tournament.image());
        build(
            &mut state,
            &SlotBuffer::from_image(&image),
            (Game::Career, &engine_names),
        )
        .expect("built");
        assert_eq!(keys(&state), [4, 5, 9, 10]);
        let cache = &state.scalars.team_selection_key_cache;
        let one = usize::from(ONE);
        // The final and its replay.
        assert_eq!(
            [cache[2 * one + LEGS], cache[3 * one + LEGS]].map(EntryLeg::from),
            [EntryLeg::Single, EntryLeg::Replay]
        );
        assert_eq!(cache[3 * one + PHASE], 1);
        assert_eq!(cache[3 * one + ROUND_NAME], 8);
    }

    /// A career of three entries of one match each, the second's phase played.
    fn three() -> CareerState {
        let mut state = state();
        for key in [1, 2, 3] {
            add_entry(&mut state, (key, 4), ONE).expect("added");
        }
        state.scalars.team_selection_key_cache[usize::from(ONE) + PHASE] = 1;
        state
    }

    #[test]
    fn an_entry_and_its_elements_are_found() {
        let mut state = three();
        let one = usize::from(ONE);
        assert_eq!(list(&state, 2), Ok(2 * one));
        assert_eq!(list(&state, 0x102), Ok(2 * one));
        assert_eq!(list_element(&state, 1, 1), Ok(one + usize::from(MATCH_LEN)));
        // A stride no entry's stops the walk: none, past the most an entry holds.
        state.scalars.team_selection_key_cache[STRIDE] = 0;
        assert_eq!(list(&state, 2), Ok(0));
        let past = (STRIDE_MAX + 2).to_le_bytes();
        state.scalars.team_selection_key_cache[STRIDE..STRIDE + 2].copy_from_slice(&past);
        assert_eq!(list(&state, 2), Ok(0));
        let mut state = three();
        state.scalars.team_selection_key_cache[TOTAL] = 3;
        state.scalars.team_selection_key_cache[REMAINING] = 1;
        assert_eq!(current_element(&state), Ok(2 * usize::from(MATCH_LEN)));
        state.scalars.team_selection_key_cache[REMAINING] = 0xFF;
        assert_eq!(current_element(&state), Ok(0));
    }

    #[test]
    fn the_career_finishes_with_no_matches_left() {
        let mut state = three();
        update_finished(&mut state).expect("checked");
        assert_eq!(state.scalars.career_finished, 1);
        // The third's match left, not yet played.
        state.scalars.team_selection_key_cache[2 * usize::from(ONE) + REMAINING] = 1;
        update_finished(&mut state).expect("checked");
        assert_eq!(state.scalars.career_finished, 0);
        state.scalars.season_finished = 1;
        update_finished(&mut state).expect("checked");
        assert_eq!(state.scalars.career_finished, 1);
        // An entry played (its phase's flag set) whose matches are left counts none.
        let mut state = three();
        state.scalars.team_selection_key_cache[usize::from(ONE) + REMAINING] = 1;
        update_finished(&mut state).expect("checked");
        assert_eq!(state.scalars.career_finished, 1);
    }

    #[test]
    fn the_next_day_skips_those_played_and_ends_the_season() {
        let mut state = three();
        let mut filled = 0;
        let mut fill = |_: &mut CareerState| {
            filled += 1;
            Ok(())
        };
        advance(
            &mut state,
            (
                &mut RunningCompetition::default(),
                &mut TournamentState::default(),
            ),
            (Game::Season, &mut NoWorldMoney, &mut NoCalendarComponents),
            &mut fill,
            &mut Rng::default(),
        )
        .expect("advanced");
        assert_eq!(state.scalars.team_selection_key_cache_index, 2);
        assert_eq!(
            usize::from(state.scalars.team_selection_key_cache_offset),
            2 * usize::from(ONE)
        );
        advance(
            &mut state,
            (
                &mut RunningCompetition::default(),
                &mut TournamentState::default(),
            ),
            (Game::Season, &mut NoWorldMoney, &mut NoCalendarComponents),
            &mut fill,
            &mut Rng::default(),
        )
        .expect("advanced");
        assert_eq!(
            (state.scalars.season_finished, state.scalars.career_finished),
            (1, 1)
        );
        assert_eq!(filled, 1);
    }

    #[test]
    fn a_slot_s_entries_up_to_the_current_one_retire() {
        let mut state = three();
        state.scalars.team_selection_key_cache_index = 1;
        retire(&mut state, 4).expect("retired");
        let cache = &state.scalars.team_selection_key_cache;
        let one = usize::from(ONE);
        assert_eq!(
            [cache[ROUND], cache[one + ROUND], cache[2 * one + ROUND]],
            [RETIRED, RETIRED, 0]
        );
    }

    #[test]
    fn a_retired_entry_keeps_its_slot_s_contest_s_names() {
        let mut state = three();
        state.scalars.team_selection_key_cache_index = 1;
        state.scalars.current_season_showing = 0x0102;
        retire(&mut state, 4).expect("retired");
        assert!(state.world.retired_rows.rows().is_empty(), "no names held");
        let mut state = three();
        state.scalars.team_selection_key_cache_index = 2;
        state.scalars.current_season_showing = 0x0102;
        state.scalars.team_selection_key_cache[usize::from(ONE) + ROUND] = RETIRED;
        state.world.session.slot_names[4] = Some(HeldNames::of_pair("CUP", "C."));
        retire(&mut state, 4).expect("retired");
        let keys: Vec<_> = state
            .world
            .retired_rows
            .rows()
            .iter()
            .map(|row| (row.slot, row.season, row.key, row.short.clone()))
            .collect();
        assert_eq!(
            keys,
            [(4, 2, 1, b"C.".to_vec()), (4, 2, 3, b"C.".to_vec())],
            "the entries not retired before, by the season's low byte"
        );
        retire(&mut state, 3).expect("none of its slot");
        assert_eq!(state.world.retired_rows.rows().len(), 2);
    }

    #[test]
    fn the_current_week_is_the_current_entry_s_key_and_the_last_the_latest() {
        let mut empty = state();
        empty.scalars.team_selection_key_cache[SORT_KEY] = 5;
        assert_eq!(
            week_now(&empty.scalars),
            Ok(0),
            "no entries: a stale key unread"
        );
        assert_eq!(last_week(&empty.scalars), Ok(0));
        let mut state = three();
        let one = usize::from(ONE);
        assert_eq!(week_now(&state.scalars), Ok(1));
        state.scalars.team_selection_key_cache_offset = ONE;
        assert_eq!(week_now(&state.scalars), Ok(2));
        assert_eq!(last_week(&state.scalars), Ok(3));
        // The latest, wherever it is; an entry of no stride the walk's last.
        state.scalars.team_selection_key_cache[SORT_KEY] = 9;
        assert_eq!(last_week(&state.scalars), Ok(9));
        state.scalars.team_selection_key_cache[SORT_KEY] = 1;
        state.scalars.team_selection_key_cache[one + STRIDE..one + STRIDE + 2].fill(0);
        assert_eq!(last_week(&state.scalars), Ok(2));
        // As many as counted, none for a count past a signed word's.
        state.scalars.team_selection_key_cache_count = 1;
        assert_eq!(last_week(&state.scalars), Ok(1));
        state.scalars.team_selection_key_cache_count = 0x8000;
        assert_eq!(last_week(&state.scalars), Ok(0));
        state.scalars.team_selection_key_cache_offset = u16::MAX;
        assert_eq!(week_now(&state.scalars), Err(CalendarError::Past));
    }
}
