//! The European cups' entrants at a season's end (docs/PLAN.md M7 #8e; upstream
//! src/career_eurocups.c `Career_ProcessCompetitionForEuropeanCupQualification`,
//! `Career_DrawEuropeanCupTeamsAndCopyGrids` and their helpers, src/career_teams.c
//! `Career_AppendTeamToTmdTeamPool`, `Career_RemoveTeamFromTmdTeamPool`): each European country's
//! qualified clubs into the cups' lists and the transfer market's pool (its champion the
//! champions' cup's, its cup's finalist not its champion the cup winners', its next places the
//! UEFA Cup's, as many as the country's places, a title holder skipped), then each cup's title
//! holder swapped by a draw for one of its entrants of another country.
//!
//! A world's league phases (`UefaQual_Country`: the qualifying rounds), a classic world's
//! knockouts (`WorldEurope_Places`) and its other confederations' cups (`Conti_Country`) are their
//! components' (none in World 1996-97).

use openswos_sim::record_number;
use std::ops::Range;

use thiserror::Error;

use openswos_common::TeamFileNumber;
use openswos_rng::{Rng, scaled};

use super::europe::{CUPS, Qualification};
use super::pool::{PoolError, patch_pooled};
use super::state::CareerState;
use crate::state::NONE;
use openswos_competition::cup::{CupPlayError, winners_first};
use openswos_competition::place::ROW_LEN;
use openswos_competition::running::RunningCompetition;
use openswos_competition::uefa_access::{ALL_CUPS, Cup, HOLDER_LISTS};
use openswos_competition::uefa_coef::Holders;
use openswos_sim::RECORD_LEN;
use openswos_world::TeamNumbering;

/// An eligible country's place once taken (`0xFE`).
const TAKEN: u8 = 0xFE;

/// The qualified teams' records the season end holds (upstream's run from
/// `_primaryQualifiedTeamGrids`): the league's top nine, the cup's three, two unnamed, the
/// tertiary's, each cup's title holder.
pub const GRIDS: usize = 16;

/// The league's qualified teams (`_cachedPrimaryQualifiedTeamIds[9]`).
pub const PRIMARY: usize = 9;

/// The cup's qualified teams (`_cachedSecondaryQualifiedTeamIds[3]`).
pub const SECONDARY: usize = 3;

/// The first record the cup winners' cup's entrant is looked for at (slot 9: past the league's).
const CUP_FIRST: usize = 9;

/// The tertiary's record (`_tertiaryQualifiedTeamGrid`), the first title holder's
/// (`_euroCupTitleHolderGrid`), where the UEFA Cup's walk wraps to the league's second.
const TERTIARY: usize = 12;

/// See [`TERTIARY`].
const HOLDERS: usize = 13;

/// The UEFA Cup's walk's first record when no tertiary qualified (the league's second).
const LEAGUE_SECOND: usize = 1;

/// The transfer market's pool's records (`TMD_POOL_RECORDS`, a worlds' build's).
pub const TMD_POOL: usize = 160;

/// Upstream's halts: a team in the pool already, the pool full, a holder's swap that changed
/// the pool's count.
const IN_POOL: u16 = 0x3443;

/// See [`IN_POOL`].
const POOL_FULL: u16 = 0x3444;

/// See [`IN_POOL`].
const SWAP_COUNT: u16 = 0x8997;

/// A team's number's bytes in a list.
pub(crate) const TEAM_BYTES: usize = 2;

/// The season end's European entrants: the qualified teams' records by place and their numbers
/// (the cups' title holders the career's world's: `WorldState::title_holders`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entrants {
    /// The qualified teams' records ([`GRIDS`]).
    pub records: Vec<[u8; RECORD_LEN]>,
    /// The league's qualified teams' numbers.
    pub primary: [u16; PRIMARY],
    /// The cup's qualified teams' numbers.
    pub secondary: [u16; SECONDARY],
    /// The tertiary's qualified team's number, [`NONE`].
    pub tertiary: u16,
}

/// What the entrants read of the world: whether a country is European, its numbering, the cups'
/// contests (their copies' lists the entrants').
pub struct EntrantsWorld<'a, E> {
    /// Whether a country is European.
    pub european: E,
    /// The world's numbering.
    pub numbering: &'a TeamNumbering,
    /// The cups' contests, by their index in the career index.
    pub cups: [u8; CUPS],
}

/// Why the entrants cannot be set as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EntrantsError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// A walk past the records (upstream reads past them).
    #[error("a walk past the qualified teams' records")]
    PastRecords,
    /// No record left the UEFA Cup's walk may take (upstream walks forever).
    #[error("no qualified team left for the UEFA Cup")]
    NoEntrant,
    /// No entrant a holder may swap with (upstream draws forever).
    #[error("no entrant a holder may swap with")]
    NoSwap,
    /// A cup's list too short for its entrants, or no contest's (upstream writes past it).
    #[error("contest {0}'s team list too short")]
    List(u8),
    /// The pool's records fewer than its count (upstream's buffer holds them).
    #[error("the pool's records fewer than its count")]
    Pool,
    /// A team the career holds none of (upstream halts in `VerifyTeamLoaded`).
    #[error("team {0:#06x} is not held")]
    NotHeld(u16),
    /// A place or a team past the competition's (upstream reads past it).
    #[error("a place past the competition's")]
    PastLeague,
    /// A cup's winners.
    #[error(transparent)]
    Cup(#[from] CupPlayError),
    /// The career pool's changes to a club entering the transfer market's pool.
    #[error(transparent)]
    Market(#[from] PoolError),
}

/// Team `team`'s place in the transfer market's pool (`SearchTeamInTmdFile`), none.
pub(crate) fn in_pool(state: &CareerState, team: u16) -> Option<usize> {
    let count = usize::from(state.scalars.tmd_team_count);
    state
        .teams
        .tmd
        .iter()
        .take(count)
        .position(|record| record_number(record) == team)
}

/// `record` appended to the transfer market's pool (`Career_AppendTeamToTmdTeamPool`), halting
/// when its team is in it already or the pool is full; the career's changes to the club put on
/// it when it lacks them ([`patch_pooled`]: a record added here is often its team file's as it
/// is, and a player the career club bought would be back at his old club).
///
/// # Errors
///
/// The halts; the pool's records fewer than its count; the career pool's ([`PoolError`]).
pub(crate) fn append_to_pool(
    state: &mut CareerState,
    record: &[u8; RECORD_LEN],
) -> Result<(), EntrantsError> {
    if in_pool(state, record_number(record)).is_some() {
        return Err(EntrantsError::Halt(IN_POOL));
    }
    let count = usize::from(state.scalars.tmd_team_count);
    if count >= TMD_POOL {
        return Err(EntrantsError::Halt(POOL_FULL));
    }
    let mut record = *record;
    patch_pooled(state, &mut record)?;
    let tmd = &mut state.teams.tmd;
    match tmd.len().cmp(&count) {
        std::cmp::Ordering::Greater => tmd[count] = record,
        std::cmp::Ordering::Equal => tmd.push(record),
        std::cmp::Ordering::Less => return Err(EntrantsError::Pool),
    }
    state.scalars.tmd_team_count += 1;
    Ok(())
}

/// Team `team` taken from the transfer market's pool (`Career_RemoveTeamFromTmdTeamPool`), the
/// records after it moved up (the last left as it was); nothing when it is not in it.
pub(crate) fn remove_from_pool(state: &mut CareerState, team: u16) {
    let Some(at) = in_pool(state, team) else {
        return;
    };
    let count = usize::from(state.scalars.tmd_team_count);
    state.teams.tmd.copy_within(at + 1..count, at);
    state.scalars.tmd_team_count -= 1;
}

impl Entrants {
    /// The caches as a process starts them (upstream's statics, zero): every record cleared,
    /// every number 0.
    #[must_use]
    pub fn fresh() -> Self {
        Self {
            records: vec![[0; RECORD_LEN]; GRIDS],
            primary: [0; PRIMARY],
            secondary: [0; SECONDARY],
            tertiary: 0,
        }
    }

    /// The record at `at`, refused past the records.
    fn record(&self, at: usize) -> Result<&[u8; RECORD_LEN], EntrantsError> {
        self.records.get(at).ok_or(EntrantsError::PastRecords)
    }
}

/// The title holder `team` is no more among the career's `holders`
/// (`Career_ClearEuropeanCupTitleHolderIfMatchTeam`: the first cup's it holds).
fn clear_holder(holders: &mut Holders, team: u16) {
    if let Some(holder) = holders.iter_mut().find(|holder| **holder == team) {
        *holder = NONE;
    }
}

/// Whether `team` is among a cup's list's first `count` (`isTeamInList`).
fn listed(list: &[u8], count: u16, team: u16) -> bool {
    let (teams, _) = list.as_chunks::<TEAM_BYTES>();
    teams
        .iter()
        .take(usize::from(count))
        .any(|&bytes| u16::from_be_bytes(bytes) == team)
}

/// Country `country` taken from a cup's eligible countries (`tryConsumeCompetitionIdFromList`:
/// its first place marked taken), whether it was there.
fn take(eligible: &mut [u8], country: u8) -> bool {
    eligible
        .iter_mut()
        .find(|place| **place == country)
        .map(|place| *place = TAKEN)
        .is_some()
}

/// The entrant of `record` appended to cup `cup`'s list (`appendTeamToList`) and to the pool.
fn enter(
    state: &mut CareerState,
    (qualification, contest, cup): (&mut Qualification, u8, usize),
    record: &[u8; RECORD_LEN],
) -> Result<(), EntrantsError> {
    let at = usize::from(qualification.qualified[cup]) * TEAM_BYTES;
    state
        .contests
        .team_lists
        .get_mut(usize::from(contest))
        .and_then(|list| list.get_mut(at..at + TEAM_BYTES))
        .ok_or(EntrantsError::List(contest))?
        .copy_from_slice(&record[..TEAM_BYTES]);
    qualification.qualified[cup] += 1;
    append_to_pool(state, record)
}

/// The cups' indices among [`CUPS`]: the champions', the cup winners', the UEFA Cup.
const CHAMPIONS: usize = 0;

/// See [`CHAMPIONS`].
const CUP_WINNERS: usize = 1;

/// See [`CHAMPIONS`].
const UEFA: usize = 2;

/// A country's entrants (`Career_ProcessCompetitionForEuropeanCupQualification`), a European
/// one's only: when the champions' cup takes it, its champion (the league's first record; a
/// title holder it is holds no more); when the cup winners' cup does, from the cup's records on
/// the first not the league's champion nor the champions' cup's holder; for each UEFA Cup place
/// it has, from the tertiary's record (when it qualified one) or the league's second on, wrapping
/// before the holders' to the league's second, the next not the league's nor the cup's champion,
/// nor the first two cups' holders, nor in the cup winners' or the UEFA Cup's list, a place
/// of no club ([`Entrants::clear_primary`]) passed over.
///
/// # Errors
///
/// The pool's halts, and [`EntrantsError`]'s refusals: the state is left part changed, as
/// upstream's halts leave it.
pub fn qualify_country<E: Fn(u8) -> bool>(
    state: &mut CareerState,
    (qualification, entrants): (&mut Qualification, &mut Entrants),
    country: u8,
    world: &EntrantsWorld<'_, E>,
) -> Result<(), EntrantsError> {
    if !(world.european)(country) {
        return Ok(());
    }
    let [champions, winners, uefa] = world.cups;
    if take(&mut qualification.eligible[CHAMPIONS], country) {
        let record = *entrants.record(0)?;
        clear_holder(&mut state.world.title_holders, record_number(record));
        enter(state, (qualification, champions, CHAMPIONS), &record)?;
    }
    if take(&mut qualification.eligible[CUP_WINNERS], country) {
        let mut at = CUP_FIRST;
        let record = loop {
            let record = *entrants.record(at)?;
            let team = record_number(record);
            if team != entrants.primary[0] && team != state.world.title_holders[CHAMPIONS] {
                break record;
            }
            at += 1;
        };
        clear_holder(&mut state.world.title_holders, record_number(record));
        enter(state, (qualification, winners, CUP_WINNERS), &record)?;
    }
    let mut at = if entrants.tertiary == NONE {
        LEAGUE_SECOND
    } else {
        TERTIARY
    };
    let mut first = true;
    while take(&mut qualification.eligible[UEFA], country) {
        let mut walked = 0;
        let record = loop {
            if first {
                first = false;
            } else {
                at += 1;
                if at == HOLDERS {
                    at = LEAGUE_SECOND;
                }
            }
            walked += 1;
            if walked > HOLDERS {
                return Err(EntrantsError::NoEntrant);
            }
            let record = *entrants.record(at)?;
            let team = record_number(record);
            let lists = &state.contests.team_lists;
            let list = |contest: u8| {
                lists
                    .get(usize::from(contest))
                    .map_or(&[][..], Vec::as_slice)
            };
            if team == NONE
                || team == entrants.primary[0]
                || team == entrants.secondary[0]
                || team == state.world.title_holders[CHAMPIONS]
                || team == state.world.title_holders[CUP_WINNERS]
                || listed(list(winners), qualification.qualified[CUP_WINNERS], team)
                || listed(list(uefa), qualification.qualified[UEFA], team)
            {
                continue;
            }
            break record;
        };
        clear_holder(&mut state.world.title_holders, record_number(record));
        enter(state, (qualification, uefa, UEFA), &record)?;
    }
    Ok(())
}

/// Each cup's title holder swapped in (`Career_DrawEuropeanCupTeamsAndCopyGrids`,
/// `drawRandomTeamFromPoolAndCopyGrid`): a cup with a holder, an entrant drawn by the second
/// generator among its list's, again while of the holder's country or of the club's (the job
/// accepted's when one was: the country of its team file), put out of the list and the pool for
/// the holder's record (halting when the pool's count changes: an entrant not in it).
///
/// # Errors
///
/// The halts, and [`EntrantsError`]'s refusals: the state is left part changed, as upstream's
/// halts leave it.
pub fn draw_holders<E>(
    state: &mut CareerState,
    (qualification, entrants): (&Qualification, &Entrants),
    world: &EntrantsWorld<'_, E>,
    rng: &mut Rng,
) -> Result<(), EntrantsError> {
    let scalars = &state.scalars;
    let club = if scalars.team_no_offer_accepted == NONE {
        scalars.sel_team_number
    } else {
        scalars.team_no_offer_accepted
    };
    let [club_file, _] = club.to_be_bytes();
    let club_country = world.numbering.file_country(TeamFileNumber(club_file)).0;
    let holders = state.world.title_holders;
    for (cup, (&holder, &contest)) in holders.iter().zip(&world.cups).enumerate() {
        if holder == NONE {
            continue;
        }
        let [holder_country, _] = holder.to_be_bytes();
        let count = qualification.qualified[cup];
        let list = state
            .contests
            .team_lists
            .get_mut(usize::from(contest))
            .ok_or(EntrantsError::List(contest))?;
        let entrants_of = |list: &[u8], at: usize| -> Result<u16, EntrantsError> {
            list.get(at * TEAM_BYTES..(at + 1) * TEAM_BYTES)
                .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
                .ok_or(EntrantsError::List(contest))
        };
        let swappable = |team: u16| {
            let [country, _] = team.to_be_bytes();
            country != holder_country && country != club_country
        };
        let mut any = false;
        for at in 0..usize::from(count) {
            any |= swappable(entrants_of(list, at)?);
        }
        if !any {
            return Err(EntrantsError::NoSwap);
        }
        let at = loop {
            let at = usize::try_from(scaled(rng.rand2(), u32::from(count))).expect("a place");
            if swappable(entrants_of(list, at)?) {
                break at;
            }
        };
        let removed = entrants_of(list, at)?;
        list[at * TEAM_BYTES..(at + 1) * TEAM_BYTES].copy_from_slice(&holder.to_be_bytes());
        let before = state.scalars.tmd_team_count;
        remove_from_pool(state, removed);
        append_to_pool(state, entrants.record(HOLDERS + cup)?)?;
        if state.scalars.tmd_team_count != before {
            return Err(EntrantsError::Halt(SWAP_COUNT));
        }
    }
    Ok(())
}

/// A world's qualifying rounds' entrants (`UefaQual_Fill`'s `Career_AppendTeamToEuroCupListN`):
/// each, in order, into its cup's list (`cups`: the cups' contests) and the pool.
///
/// # Errors
///
/// The pool's halts, a list too short: the state is left part changed, as upstream's halts
/// leave it.
pub(crate) fn enter_qualified(
    state: &mut CareerState,
    qualification: &mut Qualification,
    cups: [u8; CUPS],
    entrants: &[(Cup, [u8; RECORD_LEN])],
) -> Result<(), EntrantsError> {
    for (cup, record) in entrants {
        let at = cup.index();
        enter(state, (qualification, cups[at], at), record)?;
    }
    Ok(())
}

/// The title holders joining a world's league phases (`Career_DrawEuropeanCupTeamsAndCopyGrids`'
/// league-phase branch): none swapped, each holder's record into its list (the Champions
/// League's and the Europa League's the Champions League's, the Conference League's the Europa
/// League's: [`HOLDER_LISTS`]) and the pool; the Conference League's not when a list has it
/// already (`keeps_conference_holder`).
///
/// # Errors
///
/// The pool's halts, a list too short: the state is left part changed, as upstream's halts
/// leave it.
pub(crate) fn enter_holders(
    state: &mut CareerState,
    (qualification, entrants): (&mut Qualification, &Entrants),
    cups: [u8; CUPS],
    keeps_conference_holder: bool,
) -> Result<(), EntrantsError> {
    let holders = state.world.title_holders;
    for ((cup, &holder), list) in ALL_CUPS.iter().zip(&holders).zip(HOLDER_LISTS) {
        if holder == NONE || (*cup == Cup::Conference && keeps_conference_holder) {
            continue;
        }
        let record = *entrants.record(HOLDERS + cup.index())?;
        let at = list.index();
        enter(state, (qualification, cups[at], at), &record)?;
    }
    Ok(())
}

/// The cup's final's records a knockout cup winners' cup place looks at (slots 9 and 10).
const CUP_FINAL: usize = 2;

/// Whether `team` holds a cup or is in one of the cups' lists (`koTaken`).
fn taken(state: &CareerState, qualification: &Qualification, cups: [u8; CUPS], team: u16) -> bool {
    let lists = &state.contests.team_lists;
    state.world.title_holders.contains(&team)
        || cups
            .iter()
            .zip(qualification.qualified)
            .any(|(&contest, count)| {
                let list = lists
                    .get(usize::from(contest))
                    .map_or(&[][..], Vec::as_slice);
                listed(list, count, team)
            })
}

/// The first of the `count` records from `first` whose club is not taken (`koNext`), a place
/// of no club ([`Entrants::clear_primary`]) passed over, none.
fn next_free(
    state: &CareerState,
    (qualification, entrants): (&Qualification, &Entrants),
    cups: [u8; CUPS],
    (first, count): (usize, usize),
) -> Result<Option<[u8; RECORD_LEN]>, EntrantsError> {
    for at in first..first + count {
        let record = *entrants.record(at)?;
        let team = record_number(record);
        if team != NONE && !taken(state, qualification, cups, team) {
            return Ok(Some(record));
        }
    }
    Ok(None)
}

/// A classic world's country's entrants in its knockouts (`koQualify`, its places
/// `WorldEurope_Places`): for each of its champions' cup places the league's first club not
/// taken, for each cup winners' cup place the cup final's first (else the league's), for each
/// UEFA Cup place the league's, each into its cup's list and the pool. The league's records are
/// its first `league_teams` (nine at most). Faithful to the original: upstream counts them from
/// the competition under way's teams (`_diyCompetitionStart.base.numTeams`), whichever of the
/// country's it is. A club is taken when it holds a cup or is in a cup's list; a place no club
/// is left for stays empty, and no holder is cleared (a holder plays its own cup).
///
/// # Errors
///
/// The pool's halts, a list too short: the state is left part changed, as upstream's halts
/// leave it.
pub fn qualify_knockouts(
    state: &mut CareerState,
    (qualification, entrants): (&mut Qualification, &Entrants),
    (places, league_teams): (&[u8; CUPS], i16),
    cups: [u8; CUPS],
) -> Result<(), EntrantsError> {
    let top = usize::try_from(league_teams).map_or(0, |teams| teams.min(PRIMARY));
    let league = (0, top);
    let cup_final = (CUP_FIRST, CUP_FINAL);
    for (cup, &count) in places.iter().enumerate() {
        for _ in 0..count {
            let free = |range| next_free(state, (&*qualification, entrants), cups, range);
            let record = match cup {
                CUP_WINNERS => match free(cup_final)? {
                    Some(record) => Some(record),
                    None => free(league)?,
                },
                _ => free(league)?,
            };
            if let Some(record) = record {
                enter(state, (qualification, cups[cup], cup), &record)?;
            }
        }
    }
    Ok(())
}

/// The title holders of a classic world's knockouts (`Career_DrawEuropeanCupTeamsAndCopyGrids`'
/// knockouts branch): none swapped, each holder's record into its own cup's list and the pool.
///
/// # Errors
///
/// The pool's halts, a list too short: the state is left part changed, as upstream's halts
/// leave it.
pub fn enter_own_holders(
    state: &mut CareerState,
    (qualification, entrants): (&mut Qualification, &Entrants),
    cups: [u8; CUPS],
) -> Result<(), EntrantsError> {
    let holders = state.world.title_holders;
    for (cup, &holder) in holders.iter().enumerate() {
        if holder != NONE {
            let record = *entrants.record(HOLDERS + cup)?;
            enter(state, (qualification, cups[cup], cup), &record)?;
        }
    }
    Ok(())
}

/// The league's places cached (`DIY_CachePrimaryQualifiedTeamsGrid`: nine, fewer when the league
/// has fewer teams).
const PRIMARY_PLACES: u16 = 9;

/// The team number at a league's place `place` (from 0): its order's offset a row's (`divu
/// #18`), the league's team of that row.
fn place_team(competition: &RunningCompetition, place: usize) -> Result<u16, EntrantsError> {
    if !RunningCompetition::has_team_entry(place) {
        return Err(EntrantsError::PastLeague);
    }
    let offset = competition.team_entry_offset(place);
    let row = i32::from(offset.cast_signed()).cast_unsigned() / ROW_LEN;
    let row = usize::try_from(row).map_err(|_| EntrantsError::PastLeague)?;
    if !RunningCompetition::has_league_team(row) {
        return Err(EntrantsError::PastLeague);
    }
    Ok(u16::from_be_bytes(competition.league_team(row)))
}

/// The records the career holds of a league's places `places` (from 0; as many as it has
/// teams), each's team as [`Entrants::cache_primary`] finds it (upstream `UefaQual_KeepTable`'s
/// walk).
///
/// # Errors
///
/// As [`Entrants::cache_primary`]'s.
pub(crate) fn place_records(
    state: &CareerState,
    competition: &RunningCompetition,
    places: Range<usize>,
    auto_advance: bool,
) -> Result<Vec<[u8; RECORD_LEN]>, EntrantsError> {
    let teams = usize::try_from(competition.num_teams()).unwrap_or(0);
    (places.start..places.end.min(teams))
        .map(|place| held(state, place_team(competition, place)?, auto_advance))
        .collect()
}

/// The team of number `team`'s record the career holds (`VerifyTeamLoaded`: the cache's, its
/// first 684 bytes a club's).
fn held(
    state: &CareerState,
    team: u16,
    auto_advance: bool,
) -> Result<[u8; RECORD_LEN], EntrantsError> {
    state
        .cached_team(team, auto_advance)
        .and_then(|held| state.held_record(held))
        .copied()
        .ok_or(EntrantsError::NotHeld(team))
}

/// The record of a place no club has: no team's number, the rest cleared.
const NO_CLUB: [u8; RECORD_LEN] = {
    let mut record = [0; RECORD_LEN];
    let [file, ordinal] = NONE.to_be_bytes();
    record[0] = file;
    record[1] = ordinal;
    record
};

impl Entrants {
    /// The league's places each no club's, before a country's are cached: the places past the
    /// clubs of a league of fewer than nine stay so
    /// ([`SHORT_LEAGUES`](openswos_common::BugFixes::SHORT_LEAGUES); the original's keep the
    /// clubs of the country before).
    pub(crate) fn clear_primary(&mut self) {
        self.primary = [NONE; PRIMARY];
        self.records
            .iter_mut()
            .take(PRIMARY)
            .for_each(|record| *record = NO_CLUB);
    }

    /// The league's qualified teams cached (`DIY_CachePrimaryQualifiedTeamsGrid`): from its
    /// order's first places (nine, or as many as it has teams), each's team (its order's offset a
    /// row's, `divu #18`, the league's team of that row) its number and the record the career
    /// holds of it.
    ///
    /// # Errors
    ///
    /// [`EntrantsError::NotHeld`] for a team the career holds none of (upstream halts),
    /// [`EntrantsError::PastLeague`] for a place or row past the league; the entrants are left
    /// part changed.
    pub fn cache_primary(
        &mut self,
        state: &CareerState,
        competition: &RunningCompetition,
        auto_advance: bool,
    ) -> Result<(), EntrantsError> {
        let count = PRIMARY_PLACES.min(competition.num_teams().cast_unsigned());
        for place in 0..usize::from(count) {
            let team = place_team(competition, place)?;
            self.primary[place] = team;
            self.records[place] = held(state, team, auto_advance)?;
        }
        Ok(())
    }

    /// The cup's qualified teams cached (`DIY_CacheSecondaryQualifiedTeamsGrid`): its ties'
    /// winners put first ([`winners_first`]), then its grid's first three each's team (the cup's
    /// team of that place, signed) its number and the record the career holds of it.
    ///
    /// # Errors
    ///
    /// The winners' refusal, [`EntrantsError::NotHeld`], [`EntrantsError::PastLeague`] for a
    /// team past the cup; left part changed.
    pub fn cache_secondary(
        &mut self,
        state: &CareerState,
        competition: &mut RunningCompetition,
        auto_advance: bool,
    ) -> Result<(), EntrantsError> {
        winners_first(competition)?;
        for place in 0..SECONDARY {
            let team = grid_team(competition, place)?;
            self.secondary[place] = team;
            self.records[CUP_FIRST + place] = held(state, team, auto_advance)?;
        }
        Ok(())
    }

    /// The tertiary's qualified team cached (`DIY_CacheTertiaryQualifiedTeamGrid`): its winner
    /// put first, its team its number and its record.
    ///
    /// # Errors
    ///
    /// As [`Entrants::cache_secondary`]'s.
    pub fn cache_tertiary(
        &mut self,
        state: &CareerState,
        competition: &mut RunningCompetition,
        auto_advance: bool,
    ) -> Result<(), EntrantsError> {
        winners_first(competition)?;
        let team = grid_team(competition, 0)?;
        self.tertiary = team;
        self.records[TERTIARY] = held(state, team, auto_advance)?;
        Ok(())
    }

    /// Cup `cup`'s title holder copied (`Career_CopyEuroCupTeamGridAndTitleHolder`, `…CupWinners…`,
    /// `…Uefa…`): its winner put first, its team the career's holder and its record the holder's.
    ///
    /// # Errors
    ///
    /// As [`Entrants::cache_secondary`]'s.
    pub fn copy_holder(
        &mut self,
        state: &mut CareerState,
        (competition, cup): (&mut RunningCompetition, usize),
        auto_advance: bool,
    ) -> Result<(), EntrantsError> {
        winners_first(competition)?;
        let team = grid_team(competition, 0)?;
        state.world.title_holders[cup] = team;
        self.records[HOLDERS + cup] = held(state, team, auto_advance)?;
        Ok(())
    }
}

/// The team of a cup's grid's place `place` (`cupTeamIds[(int8)teamGridPairings[place]]`).
fn grid_team(competition: &RunningCompetition, place: usize) -> Result<u16, EntrantsError> {
    if !RunningCompetition::has_grid_pairing(place) {
        return Err(EntrantsError::PastLeague);
    }
    let index = competition.grid_pairing(place).cast_signed();
    competition
        .cup_team_signed(i16::from(index))
        .map(u16::from_be_bytes)
        .ok_or(EntrantsError::PastLeague)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::{career, fixed, numbering};

    /// The tests' countries: the club's (European), two others (European), one not.
    const HOME: u8 = 0x0A;

    /// See [`HOME`].
    const ITALY: u8 = 0x0E;

    /// See [`HOME`].
    const SPAIN: u8 = 0x14;

    /// See [`HOME`].
    const BRAZIL: u8 = 0x2A;

    /// A team of `country`'s `ordinal`.
    fn of(country: u8, ordinal: u8) -> u16 {
        u16::from_be_bytes([country, ordinal])
    }

    /// A record of team `team`, its other bytes `fill`.
    fn record(team: u16, fill: u8) -> [u8; RECORD_LEN] {
        let mut record = [fill; RECORD_LEN];
        record[..TEAM_BYTES].copy_from_slice(&team.to_be_bytes());
        record
    }

    /// Entrants of Italy's teams by place (ordinals 0 to 15), their numbers the records', no
    /// tertiary.
    fn italy() -> Entrants {
        let records: Vec<[u8; RECORD_LEN]> = (0..GRIDS)
            .map(|at| record(of(ITALY, u8::try_from(at).expect("few")), 1))
            .collect();
        Entrants {
            primary: std::array::from_fn(|at| record_number(records[at])),
            secondary: std::array::from_fn(|at| record_number(records[CUP_FIRST + at])),
            tertiary: NONE,
            records,
        }
    }

    /// A qualification of Italy's places: `places` of each cup's, none qualified.
    fn places_of(places: [usize; CUPS]) -> Qualification {
        Qualification {
            eligible: places.map(|count| {
                let mut eligible = vec![SPAIN];
                eligible.extend(std::iter::repeat_n(ITALY, count));
                eligible
            }),
            qualified: [0; CUPS],
        }
    }

    /// The tests' career: its cups' lists of 8 teams, an empty pool.
    fn pool_state() -> CareerState {
        let mut state = career();
        state.contests.team_lists = vec![vec![0; 8 * TEAM_BYTES]; CUPS].into();
        state.scalars.tmd_team_count = 0;
        state.teams.tmd = Vec::new().into();
        state.world.title_holders = [NONE; CUPS];
        state
    }

    /// `f` with the tests' world: European but Brazil, the cups' contests 0 to 2.
    fn with_world<T>(f: impl FnOnce(&EntrantsWorld<'_, fn(u8) -> bool>) -> T) -> T {
        let numbering = numbering(false);
        f(&EntrantsWorld {
            european: |country| country != BRAZIL,
            numbering: &numbering,
            cups: [0, 1, 2],
        })
    }

    /// Cup `cup`'s first `count` entrants.
    fn list(state: &CareerState, cup: usize, count: u16) -> Vec<u16> {
        let (teams, _) = state.contests.team_lists[cup].as_chunks::<TEAM_BYTES>();
        teams
            .iter()
            .take(usize::from(count))
            .map(|&bytes| u16::from_be_bytes(bytes))
            .collect()
    }

    /// Italy's knockout places `places`: none qualified yet.
    fn knockout_qualification() -> Qualification {
        Qualification {
            eligible: [Vec::new(), Vec::new(), Vec::new()],
            qualified: [0; CUPS],
        }
    }

    /// [`italy`]'s with a league of three clubs only, the places past them cleared.
    fn short_italy() -> Entrants {
        let mut entrants = italy();
        let league = entrants.records[..3].to_vec();
        entrants.clear_primary();
        for (at, record) in league.into_iter().enumerate() {
            entrants.primary[at] = record_number(record);
            entrants.records[at] = record;
        }
        entrants
    }

    #[test]
    fn the_league_s_places_are_cleared_the_cups_kept() {
        let mut entrants = italy();
        entrants.clear_primary();
        assert_eq!(entrants.primary, [NONE; PRIMARY]);
        assert!(
            entrants.records[..PRIMARY]
                .iter()
                .all(|record| record_number(record) == NONE)
        );
        assert_eq!(entrants.secondary, italy().secondary);
        assert_eq!(entrants.records[PRIMARY..], italy().records[PRIMARY..]);
    }

    #[test]
    fn a_short_league_s_places_past_its_clubs_enter_nobody() {
        let mut state = pool_state();
        let mut qualification = places_of([1, 1, 3]);
        with_world(|world| {
            qualify_country(
                &mut state,
                (&mut qualification, &mut short_italy()),
                ITALY,
                world,
            )
        })
        .expect("qualified");
        // Past the league's third the walk comes to the cup's, whose winner is in already.
        assert_eq!(
            list(&state, UEFA, 3),
            [of(ITALY, 1), of(ITALY, 2), of(ITALY, 10)]
        );
        let mut knockouts = pool_state();
        let mut qualification = knockout_qualification();
        qualify_knockouts(
            &mut knockouts,
            (&mut qualification, &short_italy()),
            (&[1, 0, 3], 18),
            [0, 1, 2],
        )
        .expect("qualified");
        assert_eq!(
            qualification.qualified,
            [1, 0, 2],
            "a place nobody is left for"
        );
        assert_eq!(list(&knockouts, UEFA, 2), [of(ITALY, 1), of(ITALY, 2)]);
    }

    #[test]
    fn a_knockout_country_s_places_take_its_league_and_cup_final_clubs() {
        let mut state = pool_state();
        let mut qualification = knockout_qualification();
        let mut entrants = italy();
        // The cup's final's first is the league's champion: the cup winners' cup takes its other
        // finalist; a holder (the league's third) is taken.
        entrants.records[CUP_FIRST] = record(of(ITALY, 0), 1);
        state.world.title_holders[UEFA] = of(ITALY, 2);
        qualify_knockouts(
            &mut state,
            (&mut qualification, &entrants),
            (&[1, 1, 3], 18),
            [0, 1, 2],
        )
        .expect("qualified");
        assert_eq!(qualification.qualified, [1, 1, 3]);
        assert_eq!(list(&state, CHAMPIONS, 1), [of(ITALY, 0)]);
        assert_eq!(list(&state, CUP_WINNERS, 1), [of(ITALY, 10)]);
        assert_eq!(
            list(&state, UEFA, 3),
            [of(ITALY, 1), of(ITALY, 3), of(ITALY, 4)]
        );
        assert_eq!(state.scalars.tmd_team_count, 5, "each into the pool");
        assert_eq!(
            state.world.title_holders[UEFA],
            of(ITALY, 2),
            "a holder kept"
        );
    }

    #[test]
    fn a_knockout_place_falls_back_on_the_league_and_may_stay_empty() {
        let mut state = pool_state();
        let mut qualification = knockout_qualification();
        let mut entrants = italy();
        // Both finalists are the league's first two.
        entrants.records[CUP_FIRST] = record(of(ITALY, 0), 1);
        entrants.records[CUP_FIRST + 1] = record(of(ITALY, 1), 1);
        qualify_knockouts(
            &mut state,
            (&mut qualification, &entrants),
            (&[1, 1, 2], 3),
            [0, 1, 2],
        )
        .expect("qualified");
        // The league of 3: its first the champions', its second the cup winners', its third
        // the UEFA Cup's; nobody for the UEFA Cup's second place.
        assert_eq!(qualification.qualified, [1, 1, 1]);
        assert_eq!(list(&state, CUP_WINNERS, 1), [of(ITALY, 1)]);
        assert_eq!(list(&state, UEFA, 1), [of(ITALY, 2)]);
        let mut none = knockout_qualification();
        let mut empty = pool_state();
        qualify_knockouts(
            &mut empty,
            (&mut none, &entrants),
            (&[1, 0, 1], -1),
            [0, 1, 2],
        )
        .expect("qualified");
        assert_eq!(
            none.qualified, [0; CUPS],
            "a competition of no teams: no league"
        );
    }

    #[test]
    fn a_knockout_holder_joins_its_own_cup() {
        let mut state = pool_state();
        let mut qualification = knockout_qualification();
        let mut entrants = italy();
        state.world.title_holders = [of(SPAIN, 0), NONE, of(ITALY, 7)];
        entrants.records[HOLDERS] = record(of(SPAIN, 0), 1);
        entrants.records[HOLDERS + UEFA] = record(of(ITALY, 7), 1);
        enter_own_holders(&mut state, (&mut qualification, &entrants), [0, 1, 2]).expect("entered");
        assert_eq!(qualification.qualified, [1, 0, 1]);
        assert_eq!(list(&state, CHAMPIONS, 1), [of(SPAIN, 0)]);
        assert_eq!(list(&state, UEFA, 1), [of(ITALY, 7)]);
        assert_eq!(state.scalars.tmd_team_count, 2);
    }

    #[test]
    fn a_new_process_s_caches_are_zero() {
        let fresh = Entrants::fresh();
        assert_eq!(fresh.records, vec![[0; RECORD_LEN]; GRIDS]);
        assert_eq!(fresh.primary, [0; PRIMARY]);
        assert_eq!(fresh.secondary, [0; SECONDARY]);
        assert_eq!(fresh.tertiary, 0);
    }

    #[test]
    fn the_pool_takes_a_team_once_to_its_size() {
        let mut state = pool_state();
        append_to_pool(&mut state, &record(of(ITALY, 1), 0)).expect("appended");
        assert_eq!(state.scalars.tmd_team_count, 1);
        assert_eq!(
            append_to_pool(&mut state, &record(of(ITALY, 1), 2)),
            Err(EntrantsError::Halt(IN_POOL))
        );
        // A record past the count overwritten.
        state.teams.tmd.push(record(of(SPAIN, 9), 0));
        state.teams.tmd.push(record(of(SPAIN, 8), 0));
        append_to_pool(&mut state, &record(of(ITALY, 2), 0)).expect("appended");
        assert_eq!(record_number(state.teams.tmd[1]), of(ITALY, 2));
        assert_eq!(state.teams.tmd.len(), 3);
        // Fewer records than counted: refused.
        state.scalars.tmd_team_count = 5;
        assert_eq!(
            append_to_pool(&mut state, &record(of(ITALY, 3), 0)),
            Err(EntrantsError::Pool)
        );
        state.scalars.tmd_team_count = u16::try_from(TMD_POOL).expect("a count");
        assert_eq!(
            append_to_pool(&mut state, &record(of(ITALY, 3), 0)),
            Err(EntrantsError::Halt(POOL_FULL))
        );
    }

    #[test]
    fn a_team_leaves_the_pool_the_rest_moved_up() {
        let mut state = pool_state();
        for ordinal in 0..3 {
            append_to_pool(&mut state, &record(of(ITALY, ordinal), 0)).expect("appended");
        }
        remove_from_pool(&mut state, of(SPAIN, 0));
        assert_eq!(state.scalars.tmd_team_count, 3);
        remove_from_pool(&mut state, of(ITALY, 0));
        assert_eq!(state.scalars.tmd_team_count, 2);
        let numbers: Vec<u16> = state.teams.tmd.iter().map(record_number).collect();
        // The last left as it was.
        assert_eq!(numbers, [of(ITALY, 1), of(ITALY, 2), of(ITALY, 2)]);
        // A team past the count is not in the pool.
        remove_from_pool(&mut state, of(ITALY, 2));
        remove_from_pool(&mut state, of(ITALY, 2));
        assert_eq!(state.scalars.tmd_team_count, 1);
    }

    #[test]
    fn the_qualifying_rounds_entrants_join_their_lists_in_order() {
        let mut state = pool_state();
        let mut qualification = places_of([0; CUPS]);
        let entrants = [
            (Cup::Europa, record(of(ITALY, 1), 1)),
            (Cup::Champions, record(of(SPAIN, 2), 1)),
            (Cup::Europa, record(of(HOME, 3), 1)),
        ];
        enter_qualified(&mut state, &mut qualification, [2, 0, 1], &entrants).expect("entered");
        assert_eq!(qualification.qualified, [1, 2, 0]);
        assert_eq!(list(&state, 2, 1), [of(SPAIN, 2)]);
        assert_eq!(list(&state, 0, 2), [of(ITALY, 1), of(HOME, 3)]);
        assert_eq!(state.scalars.tmd_team_count, 3);
        assert_eq!(
            enter_qualified(&mut state, &mut qualification, [2, 0, 1], &entrants[..1]),
            Err(EntrantsError::Halt(IN_POOL))
        );
    }

    #[test]
    fn the_holders_join_the_league_phases_none_swapped() {
        let mut entrants = italy();
        entrants.records[HOLDERS] = record(of(SPAIN, 1), 2);
        entrants.records[HOLDERS + 2] = record(of(HOME, 2), 2);
        let mut state = pool_state();
        state.world.title_holders = [of(SPAIN, 1), NONE, of(HOME, 2)];
        let mut qualification = places_of([0; CUPS]);
        enter_holders(
            &mut state,
            (&mut qualification, &entrants),
            [0, 1, 2],
            false,
        )
        .expect("entered");
        assert_eq!(
            qualification.qualified,
            [1, 1, 0],
            "the Conference's the Europa's"
        );
        assert_eq!(list(&state, 0, 1), [of(SPAIN, 1)]);
        assert_eq!(list(&state, 1, 1), [of(HOME, 2)]);
        assert_eq!(state.teams.tmd[1], entrants.records[HOLDERS + 2]);
        let mut state = pool_state();
        let mut qualification = places_of([0; CUPS]);
        state.world.title_holders = [of(SPAIN, 1), of(ITALY, 4), of(HOME, 2)];
        entrants.records[HOLDERS + 1] = record(of(ITALY, 4), 3);
        enter_holders(&mut state, (&mut qualification, &entrants), [0, 1, 2], true)
            .expect("entered");
        assert_eq!(qualification.qualified, [2, 0, 0], "the Conference's kept");
        assert_eq!(list(&state, 0, 2), [of(SPAIN, 1), of(ITALY, 4)]);
    }

    #[test]
    fn an_eligible_country_is_taken_once_a_place() {
        let mut eligible = vec![SPAIN, ITALY, ITALY];
        assert!(take(&mut eligible, ITALY));
        assert_eq!(eligible, [SPAIN, TAKEN, ITALY]);
        assert!(take(&mut eligible, ITALY));
        assert!(!take(&mut eligible, ITALY));
        assert!(!take(&mut eligible, HOME));
        assert!(listed(&[0x0E, 1, 0x0E, 2], 2, of(ITALY, 2)));
        assert!(!listed(&[0x0E, 1, 0x0E, 2], 1, of(ITALY, 2)));
    }

    #[test]
    fn a_country_s_champion_cup_winner_and_next_enter() {
        with_world(|world| {
            let mut state = pool_state();
            let mut qualification = places_of([1, 1, 2]);
            let mut entrants = italy();
            // The cup's first the league's champion, its second the champions' cup's holder.
            entrants.records[CUP_FIRST] = record(of(ITALY, 0), 1);
            entrants.records[CUP_FIRST + 1] = record(of(SPAIN, 5), 1);
            state.world.title_holders = [of(SPAIN, 5), of(ITALY, 0), NONE];
            qualify_country(
                &mut state,
                (&mut qualification, &mut entrants),
                ITALY,
                world,
            )
            .expect("entered");
            assert_eq!(qualification.qualified, [1, 1, 2]);
            assert_eq!(list(&state, 0, 1), [of(ITALY, 0)]);
            assert_eq!(list(&state, 1, 1), [of(ITALY, 11)]);
            // From the league's second, its champion and the cup's skipped.
            assert_eq!(list(&state, 2, 2), [of(ITALY, 1), of(ITALY, 2)]);
            // The champion held the cup winners' cup: no more.
            assert_eq!(state.world.title_holders, [of(SPAIN, 5), NONE, NONE]);
            assert_eq!(qualification.eligible[2], [SPAIN, TAKEN, TAKEN]);
            assert_eq!(state.scalars.tmd_team_count, 4);
        });
    }

    #[test]
    fn the_uefa_cup_s_walk_starts_at_the_tertiary_and_wraps() {
        with_world(|world| {
            let mut state = pool_state();
            let mut qualification = places_of([0, 0, 3]);
            let mut entrants = italy();
            entrants.tertiary = of(ITALY, 12);
            // The league's second the cup's champion.
            entrants.secondary[0] = of(ITALY, 1);
            qualify_country(
                &mut state,
                (&mut qualification, &mut entrants),
                ITALY,
                world,
            )
            .expect("entered");
            assert_eq!(
                list(&state, 2, 3),
                [of(ITALY, 12), of(ITALY, 2), of(ITALY, 3)]
            );
        });
    }

    #[test]
    fn walks_past_their_records_are_refused() {
        with_world(|world| {
            // Every cup record the league's champion's: the cup winners' walk past them.
            let mut state = pool_state();
            let mut qualification = places_of([0, 1, 0]);
            let mut entrants = italy();
            entrants.records[CUP_FIRST..GRIDS].fill(record(of(ITALY, 0), 1));
            let walked = qualify_country(
                &mut state,
                (&mut qualification, &mut entrants),
                ITALY,
                world,
            );
            assert_eq!(walked, Err(EntrantsError::PastRecords));
            // Every record of the UEFA Cup's walk listed already: none left.
            let mut state = pool_state();
            let mut qualification = places_of([0, 0, 2]);
            let mut entrants = italy();
            entrants.records[..GRIDS].fill(record(of(ITALY, 1), 1));
            entrants.primary[0] = of(ITALY, 1);
            let none = qualify_country(
                &mut state,
                (&mut qualification, &mut entrants),
                ITALY,
                world,
            );
            assert_eq!(none, Err(EntrantsError::NoEntrant));
            // Not European: nothing.
            let mut state = pool_state();
            let mut qualification = places_of([1, 1, 1]);
            let before = qualification.clone();
            let mut entrants = italy();
            qualify_country(
                &mut state,
                (&mut qualification, &mut entrants),
                BRAZIL,
                world,
            )
            .expect("none");
            assert_eq!(qualification, before);
        });
    }

    #[test]
    fn a_cup_s_list_too_short_is_refused() {
        with_world(|world| {
            let mut state = pool_state();
            state.contests.team_lists[0].clear();
            let mut qualification = places_of([1, 0, 0]);
            let mut entrants = italy();
            let refused = qualify_country(
                &mut state,
                (&mut qualification, &mut entrants),
                ITALY,
                world,
            );
            assert_eq!(refused, Err(EntrantsError::List(0)));
        });
    }

    #[test]
    fn a_holder_swaps_with_an_entrant_of_another_country() {
        with_world(|world| {
            let mut state = pool_state();
            state.scalars.sel_team_number = of(HOME, 1);
            state.scalars.team_no_offer_accepted = NONE;
            let mut qualification = places_of([0, 0, 0]);
            let mut entrants = italy();
            // The champions' cup's: of the holder's country, the club's, then Spain's.
            for team in [of(ITALY, 3), of(HOME, 2), of(SPAIN, 4)] {
                let entrant = record(team, 0);
                enter(&mut state, (&mut qualification, 0, 0), &entrant).expect("entered");
            }
            state.world.title_holders = [of(ITALY, 9), NONE, NONE];
            entrants.records[HOLDERS] = record(of(ITALY, 9), 7);
            // Draws of 200: the third of three (200 * 3 >> 8 = 2).
            draw_holders(
                &mut state,
                (&qualification, &entrants),
                world,
                &mut fixed(200),
            )
            .expect("swapped");
            assert_eq!(
                list(&state, 0, 3),
                [of(ITALY, 3), of(HOME, 2), of(ITALY, 9)]
            );
            let pooled: Vec<u16> = state.teams.tmd.iter().take(3).map(record_number).collect();
            assert_eq!(pooled, [of(ITALY, 3), of(HOME, 2), of(ITALY, 9)]);
            assert_eq!(state.teams.tmd[2][TEAM_BYTES], 7);
        });
    }

    #[test]
    fn a_holder_with_no_entrant_to_swap_is_refused_or_halts() {
        with_world(|world| {
            let mut state = pool_state();
            state.scalars.sel_team_number = of(HOME, 1);
            state.scalars.team_no_offer_accepted = of(SPAIN, 1);
            let mut qualification = places_of([0, 0, 0]);
            let entrant = record(of(SPAIN, 4), 0);
            enter(&mut state, (&mut qualification, 1, 1), &entrant).expect("entered");
            let entrants = italy();
            state.world.title_holders = [NONE, of(ITALY, 9), NONE];
            // The job accepted's country: none.
            let none = draw_holders(
                &mut state,
                (&qualification, &entrants),
                world,
                &mut fixed(0),
            );
            assert_eq!(none, Err(EntrantsError::NoSwap));
            // An entrant not in the pool: its count changed.
            state.scalars.team_no_offer_accepted = NONE;
            state.scalars.tmd_team_count = 0;
            let halted = draw_holders(
                &mut state,
                (&qualification, &entrants),
                world,
                &mut fixed(0),
            );
            assert_eq!(halted, Err(EntrantsError::Halt(SWAP_COUNT)));
        });
    }
}
