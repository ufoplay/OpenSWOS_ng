//! A world's national and league cups as the SWOS 96/97 Mod's packs have them (upstream
//! src/world_cups.c, include/world_cups.h; docs/PLAN.md M5 #9b7). Each cup (`WorldCup`,
//! `rules/national_cups.json`) is its country's national cup (slot 1) or league cup (slot 2):
//! its clubs and round 1's real ties (the byes after them), whether its winner takes the
//! country's league-cup European place, the first season's real bracket (its rounds, each later
//! round's ties played the other way round, where round 1's winners go), from the second season
//! each division's quota of the real list, its rounds' names by number from a round.
//!
//! The first season plays each cup's real list and bracket; from the second, its clubs are
//! taken from the league's table by the rules library ([`cup_entrants`]: the clubs' divisions
//! after the season's moves, last season's places kept at the season end, [`keep_place`]), the
//! career club in a cup open to its level. In the engine ([`CupHooks`]): the byes and a later
//! season's draw at the cup's start, the real bracket's next rounds, the league cup's winner.

use crate::codes::GameKind;
use openswos_common::{Shared, TeamFileNumber, TeamId, TeamOrdinal};
use openswos_rng::Rng;
use openswos_world_rules_resource::GroupLeague;
use thiserror::Error;

use super::cup::{CupHooks, DecidedTie, shuffle_pairings};
use super::rules_library::{CupClubs, Quota, RulesError, cup_entrants};
use super::running::RunningCompetition;
use crate::refs::CupRef;
use crate::team_numbering::TeamNumbering;

/// A country's slots: its two team files' (`WORLD_SLOTS`).
pub const SLOTS: usize = 512;

/// A cup's clubs at most (`WORLD_CUP_CLUBS`).
pub const CUP_CLUBS: usize = 64;

/// The divisions a league's levels are read for (`LEAGUE_MAX_DIVISIONS`).
const DIVISIONS: usize = 16;

/// A kept place's largest (its 5 bits).
const PLACE_MAX: u8 = 31;

/// How far a kept place's division's level is shifted.
const LEVEL_SHIFT: u8 = 5;

/// The seasons counted at most (255: and more).
const SEASONS_MAX: u8 = u8::MAX;

/// The division of a quota of a cup-only club (`255`): its cup keeps its real list.
const CUP_ONLY: u8 = 255;

/// A level past every cup's (`99`), the lowest's start.
const NO_LEVEL: i32 = 99;

/// A club below the lowest level's start (`-2`).
const BELOW_LEVELS: i32 = -2;

/// The rounds the engine names itself at a cup's end: the last three.
const ENGINE_NAMED: u16 = 3;

/// A round's name's index: the round of 16 (`_cupRoundStringTable`'s 12).
const ROUND_OF_16: i32 = 12;

/// The rounds named by number at most (FIRST to SIXTH ROUND: index 5 the last).
const NUMBERED_LAST: i32 = 5;

/// The rounds before the engine's names the round of 16 is (`round + 4 == rounds`).
const ROUND_OF_16_BEFORE: u16 = 4;

/// A tie's places in the grid: its two sides.
const TIE_SIDES: usize = 2;

/// The clubs of a cup the career club can be placed in, at least.
const MIN_CLUBS: usize = 2;

/// A cup's slot in its country's table (`WorldCup.slot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CupSlot {
    /// Slot 1: the national cup.
    National = 1,
    /// Slot 2: the league cup.
    League = 2,
}

/// A slot that is neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidCupSlot(pub u8);

openswos_common::byte_enum!(CupSlot, InvalidCupSlot, [National, League]);

/// A world's national or league cup's draw.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NationalCup {
    /// Its record.
    pub cup: CupRef,
    /// Its record's competition id.
    pub comp_id: u8,
    /// Its record's bracket's teams (`CompCupHeader.teams`).
    pub bracket: u8,
    /// Its real list, as installed (each club's team word).
    pub real: Vec<u16>,
    /// Its country.
    pub country: TeamFileNumber,
    /// Its slot.
    pub slot: CupSlot,
    /// Its clubs, listed in its record.
    pub clubs: u8,
    /// Round 1's real ties (the byes after them).
    pub ties: u8,
    /// Its winner takes the country's league-cup European place.
    pub europe: bool,
    /// The rounds of the first season's real bracket.
    pub rounds: u8,
    /// Each later round's ties played the other way round (bit `k` tie `k`).
    pub flips: Vec<u16>,
    /// Each division's quota of the real list, from the second season.
    pub quotas: Vec<Quota>,
    /// Round 1's ties' places in the bracket, where each winner goes; none for the bracket's.
    pub order1: Option<Vec<u8>>,
    /// The round its rounds are named by number from, none for the engine's names.
    pub numbered_from: Option<u8>,
}

/// The career's seasons in the world and its cups' state (`WorldCupsState`, saved with it),
/// and each cup's list as its record holds it now (upstream writes a season's clubs into the
/// record: not saved).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CupsState {
    /// The seasons ended (255: and more).
    pub seasons: u8,
    /// The season the league cup's winner is of.
    pub league_cup_season: u8,
    /// The league cup's winner, 0 not decided yet.
    pub league_cup_winner: u16,
    /// The season the places are of.
    pub places_season: u8,
    /// Their country, 0 none kept.
    pub places_country: u8,
    /// Each slot's final place (1 to 31) and its division's level shifted by 5.
    pub places: Vec<u8>,
    /// Each cup's list now, by its index among the world's; none its real list.
    listed: Shared<Vec<Option<Vec<u16>>>>,
}

impl Default for CupsState {
    fn default() -> Self {
        Self {
            seasons: 0,
            league_cup_season: 0,
            league_cup_winner: 0,
            places_season: 0,
            places_country: 0,
            places: vec![0; SLOTS],
            listed: Vec::new().into(),
        }
    }
}

impl CupsState {
    /// A new career's (upstream `WorldCups_Reset`).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The season end's competitions done: the next is not the first (upstream
    /// `WorldCups_SeasonEnded`).
    pub fn season_ended(&mut self) {
        if self.seasons < SEASONS_MAX {
            self.seasons += 1;
        }
    }

    /// Whether the season is the world's first (its cups' real draws).
    #[must_use]
    pub fn first_season(&self) -> bool {
        self.seasons == 0
    }

    /// The clubs of the world's cup under way in a loaded career, `competition`, its record's
    /// again: its own, as it was started from them ([`enter`]). The original never saves them:
    /// a league cup won after a load had no winner, and its European place none, unless both
    /// finalists were in its real list. Nothing for a competition none of `cups`.
    pub fn restore_listed(&mut self, cups: &[NationalCup], competition: &RunningCompetition) {
        let Some((index, cup)) = under_way(cups, competition.comp_id()) else {
            return;
        };
        let clubs = (0..usize::from(cup.clubs))
            .map(|place| u16::from_be_bytes(competition.cup_team(place)))
            .collect();
        self.keep_listed(cups, index, clubs);
    }

    /// Cup `index`'s list now `clubs`.
    fn keep_listed(&mut self, cups: &[NationalCup], index: usize, clubs: Vec<u16>) {
        if self.listed.len() < cups.len() {
            self.listed.resize(cups.len(), None);
        }
        self.listed[index] = Some(clubs);
    }

    /// Cup `index`'s list now (its record's): this season's clubs once entered, else its real
    /// list.
    fn listed<'a>(&'a self, cups: &'a [NationalCup], index: usize) -> &'a [u16] {
        self.listed
            .get(index)
            .and_then(Option::as_deref)
            .unwrap_or(&cups[index].real)
    }
}

/// Why a cup's clubs cannot be found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CupsError {
    /// A club's global number past the season's table (upstream reads past it).
    #[error("global number {0} is past the season's table")]
    GlobalPastTable(u16),
    /// The rules library refuses the entrants.
    #[error(transparent)]
    Entrants(#[from] RulesError),
}

/// A country's clubs as its cups see them: its league with groups (upstream
/// `LeagueGroups_ForCountry`), else its cup clubs (`World_CupClubs`: a classic world's).
#[derive(Debug, Clone, Copy, Default)]
pub struct CountryClubs<'a> {
    /// Its league with groups.
    pub groups: Option<&'a GroupLeague>,
    /// Its cup clubs, a classic world's.
    pub cup_clubs: Option<&'a GroupLeague>,
}

impl<'a> CountryClubs<'a> {
    /// Its divisions as the cups see them: its groups, else its cup clubs' (upstream
    /// `cup_groups`).
    fn divisions(self) -> Option<&'a GroupLeague> {
        self.groups.or(self.cup_clubs)
    }
}

/// The season around a country's cups: its first global number (`_teamsCountryNumbers`), the
/// season's offsets by global number (`_diyLeagueSeasonStateTable`), the world's numbering.
#[derive(Debug, Clone, Copy)]
pub struct CupSeason<'a> {
    /// The country's first global number.
    pub base: u16,
    /// The season's offsets, by global number.
    pub table: &'a [i8],
    /// The world's numbering (a file's country, a club's slot).
    pub numbering: &'a TeamNumbering,
}

/// The career club as its cups see it: its team word, its league's division
/// (`_currentDivisionIndex`), the game (`_gameType`: a career's 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CareerClub {
    /// Its team word.
    pub word: u16,
    /// Its league's division.
    pub division: u16,
    /// The game type.
    pub game: GameKind,
}

impl CareerClub {
    /// Its team: its word's file and ordinal.
    fn team(self) -> TeamId {
        let [file, ordinal] = self.word.to_be_bytes();
        TeamId {
            file: TeamFileNumber(file),
            ordinal: TeamOrdinal(ordinal),
        }
    }
}

/// Division `division`'s level among `groups`' levels (upstream `level_of`): the level whose
/// groups it is in, else the division itself.
fn level_of(groups: Option<&GroupLeague>, division: i32) -> i32 {
    groups
        .and_then(|league| {
            league.levels.iter().position(|level| {
                let first = i32::from(level.first);
                let count = i32::try_from(level.sizes.len()).expect("9 groups");
                division >= first && division < first + count
            })
        })
        .map_or(division, |level| i32::try_from(level).expect("8 levels"))
}

/// The division a club of `groups` plays in this season: its base moved by the season's
/// offset.
fn division_now(season: &CupSeason<'_>, base_division: u8, slot: u16) -> Result<i32, CupsError> {
    let global = season.base.wrapping_add(slot);
    let offset = season
        .table
        .get(usize::from(global))
        .copied()
        .ok_or(CupsError::GlobalPastTable(global))?;
    Ok(i32::from(base_division) + i32::from(offset))
}

/// Last season's place `place` (from 0) of `team` in `country`'s division `division`, kept for
/// the cups (upstream `WorldCups_KeepPlace`): nothing unless the country has a cup of `cups` and
/// the team is its; a new season's or country's places cleared first.
pub fn keep_place(
    (cups, state): (&[NationalCup], &mut CupsState),
    (numbering, groups): (&TeamNumbering, Option<&GroupLeague>),
    (country, division): (TeamFileNumber, u16),
    team: u16,
    place: u8,
) {
    let [file, ordinal] = team.to_be_bytes();
    if !cups.iter().any(|cup| cup.country == country)
        || numbering.file_country(TeamFileNumber(file)) != country
    {
        return;
    }
    if state.places_country != country.0 || state.places_season != state.seasons {
        state.places.fill(0);
        state.places_country = country.0;
        state.places_season = state.seasons;
    }
    let slot = numbering.slot(TeamId {
        file: TeamFileNumber(file),
        ordinal: TeamOrdinal(ordinal),
    });
    let level = level_of(groups, i32::from(division));
    let [level_byte, ..] = (level << LEVEL_SHIFT).to_le_bytes();
    if let Some(kept) = state.places.get_mut(usize::from(slot)) {
        *kept = place.min(PLACE_MAX) | level_byte;
    }
}

/// This season's clubs of `cup` by the rules library (upstream `build`, `sr_cup_entrants`):
/// none when it plays its real list (the first season, no league for it, more quotas than
/// divisions or clubs than slots, a division with fewer clubs than its quota).
fn built(
    (cup, state): (&NationalCup, &CupsState),
    clubs: CountryClubs<'_>,
    season: &CupSeason<'_>,
    career: Option<CareerClub>,
) -> Result<Option<Vec<u16>>, CupsError> {
    let league = clubs.groups.or_else(|| {
        // A classic world's country without groups: its cup clubs, unless a cup-only club plays
        // (the cup keeps its real list).
        clubs
            .cup_clubs
            .filter(|_| !cup.quotas.iter().any(|quota| quota.division == CUP_ONLY))
    });
    let ranked = state.places_country == cup.country.0
        && state.places_season.wrapping_add(1) == state.seasons;
    let Some(league) = league else {
        return Ok(None);
    };
    if state.first_season()
        || cup.quotas.is_empty()
        || cup.quotas.len() > DIVISIONS
        || league.clubs.len() > SLOTS
    {
        return Ok(None);
    }
    let levels: Vec<u8> = (0..DIVISIONS)
        .map(|division| {
            let level = level_of(Some(league), i32::try_from(division).expect("16"));
            level.to_le_bytes()[0]
        })
        .collect();
    let slots: Vec<u16> = league.clubs.iter().map(|club| club.slot).collect();
    let divisions = league
        .clubs
        .iter()
        .map(|club| {
            division_now(season, club.division, club.slot).map(|division| division.to_le_bytes()[0])
        })
        .collect::<Result<Vec<_>, _>>()?;
    let career_slot = career
        .filter(|career| season.numbering.file_country(career.team().file) == cup.country)
        .map_or(-1, |career| i32::from(season.numbering.slot(career.team())));
    let entrants = cup_entrants(
        &cup.quotas,
        i32::from(cup.clubs),
        &CupClubs {
            slots: &slots,
            divisions: &divisions,
            places: ranked.then_some(state.places.as_slice()),
            levels: &levels,
        },
        career_slot,
    )?;
    Ok(entrants.map(|list| {
        list.iter()
            .take(CUP_CLUBS)
            .map(|&slot| season.numbering.slot_team(cup.country, slot))
            .collect()
    }))
}

/// A cup's levels (its quotas' divisions'): the lowest and the highest, -1 none (upstream
/// `cup_levels`).
fn cup_levels(cup: &NationalCup, clubs: CountryClubs<'_>) -> (i32, i32) {
    cup.quotas
        .iter()
        .map(|quota| level_of(clubs.divisions(), i32::from(quota.division)))
        .fold((NO_LEVEL, -1), |(low, high), level| {
            (low.min(level), high.max(level))
        })
}

/// Whether `cup` takes a club of `level` its list leaves out (upstream `cup_open_to`): a level
/// between its own, or the one just below a cup of the whole country from the top, unless a
/// league cup of the top flight alone, or that level has a lower league's own cup.
fn cup_open_to(
    cups: &[NationalCup],
    cup: &NationalCup,
    clubs: CountryClubs<'_>,
    level: i32,
) -> bool {
    let (low, high) = cup_levels(cup, clubs);
    if level < 0 || high < 0 {
        return false;
    }
    if (low..=high).contains(&level) {
        return true;
    }
    if low != 0 || level != high + 1 {
        return false;
    }
    if cup.slot == CupSlot::League && high == 0 {
        return false;
    }
    !cups.iter().any(|other| {
        if other.country != cup.country || std::ptr::eq(other, cup) {
            return false;
        }
        let (other_low, other_high) = cup_levels(other, clubs);
        other_low > 0 && (other_low..=other_high).contains(&level)
    })
}

/// A club's level this season (its league's moves), none when it is not known (upstream
/// `club_level`).
fn club_level(
    clubs: CountryClubs<'_>,
    season: &CupSeason<'_>,
    team: u16,
) -> Result<Option<i32>, CupsError> {
    let Some(league) = clubs.divisions() else {
        return Ok(None);
    };
    let [file, ordinal] = team.to_be_bytes();
    let slot = season.numbering.slot(TeamId {
        file: TeamFileNumber(file),
        ordinal: TeamOrdinal(ordinal),
    });
    let Some(club) = league.clubs.iter().find(|club| club.slot == slot) else {
        return Ok(None);
    };
    Ok(Some(level_of(
        Some(league),
        division_now(season, club.division, slot)?,
    )))
}

/// This season's clubs of the world's cup `index` (upstream `entrants`), in its record's order
/// (round 1's, then the byes): the rules library's from the second season, else its real list;
/// in a career, the career club of the cup's country placed in a cup open to its level that
/// leaves it out, in round 1's place of the club from the lowest level (the last of them).
///
/// # Errors
///
/// [`CupsError`] when a club's global number is past the season's table, or the rules library
/// refuses the entrants.
pub fn entrants(
    (cups, state): (&[NationalCup], &CupsState),
    index: usize,
    clubs: CountryClubs<'_>,
    season: &CupSeason<'_>,
    career: CareerClub,
) -> Result<Vec<u16>, CupsError> {
    let cup = &cups[index];
    let got = match built((cup, state), clubs, season, Some(career))? {
        Some(list) => list,
        None => cup.real.clone(),
    };
    let count = usize::from(cup.clubs);
    if career.game != GameKind::Career
        || season.numbering.file_country(career.team().file) != cup.country
        || !(MIN_CLUBS..=CUP_CLUBS).contains(&count)
        || got.iter().take(count).any(|&team| team == career.word)
    {
        return Ok(got);
    }
    // Faithful to the original: a level below 0 (not known, or a division moved below the
    // first) is the career club's league's division's.
    let known = club_level(clubs, season, career.word)?.unwrap_or(-1);
    let mine = if known < 0 {
        level_of(clubs.divisions(), i32::from(career.division))
    } else {
        known
    };
    if !cup_open_to(cups, cup, clubs, mine) {
        return Ok(got);
    }
    let mut list = got;
    let ties = usize::from(cup.ties);
    let round_one = if ties > 0 && TIE_SIDES * ties <= count {
        TIE_SIDES * ties
    } else {
        count
    };
    let (mut at, mut low) = (round_one - 1, BELOW_LEVELS);
    for (place, &team) in list.iter().enumerate().take(round_one) {
        let level = club_level(clubs, season, team)?.unwrap_or(-1);
        if level >= low {
            low = level;
            at = place;
        }
    }
    if let Some(slot) = list.get_mut(at) {
        *slot = career.word;
    }
    Ok(list)
}

/// This season's clubs written into the world's cup `index`'s record (upstream
/// `WorldCups_Entrants`): its clubs' count, its list now these.
///
/// # Errors
///
/// As [`entrants`].
pub fn enter(
    (cups, state): (&[NationalCup], &mut CupsState),
    index: usize,
    clubs: CountryClubs<'_>,
    season: &CupSeason<'_>,
    career: CareerClub,
) -> Result<Vec<u16>, CupsError> {
    let mut list = entrants((cups, state), index, clubs, season, career)?;
    list.truncate(usize::from(cups[index].clubs));
    state.keep_listed(cups, index, list.clone());
    Ok(list)
}

/// Whether the career club plays the world's cup `index` (upstream `WorldCups_Plays`): it is
/// among this season's clubs.
///
/// # Errors
///
/// As [`entrants`].
pub fn plays(
    (cups, state): (&[NationalCup], &CupsState),
    index: usize,
    clubs: CountryClubs<'_>,
    season: &CupSeason<'_>,
    career: CareerClub,
) -> Result<bool, CupsError> {
    let list = entrants((cups, state), index, clubs, season, career)?;
    Ok(list
        .iter()
        .take(usize::from(cups[index].clubs))
        .any(|&team| team == career.word))
}

/// The cup's bracket past its clubs padded with its first (upstream `WorldCups_Padded`).
pub fn padded(competition: &mut RunningCompetition, cup: &NationalCup) {
    let first = competition.cup_team(0);
    for team in usize::from(cup.clubs)..usize::from(cup.bracket) {
        competition.set_cup_team(team, first);
    }
}

/// The world's cup of competition id `comp_id`, by its index (upstream `cup_under_way`).
fn under_way(cups: &[NationalCup], comp_id: u8) -> Option<(usize, &NationalCup)> {
    cups.iter()
        .enumerate()
        .find(|(_, cup)| cup.comp_id == comp_id)
}

/// The country's league cup's winner this season, 0 none yet (upstream
/// `WorldCups_LeagueCupWinner`).
#[must_use]
pub fn league_cup_winner(cups: &[NationalCup], state: &CupsState, country: TeamFileNumber) -> u16 {
    let has_league_cup = cups
        .iter()
        .any(|cup| cup.country == country && cup.slot == CupSlot::League);
    if !has_league_cup || state.league_cup_season != state.seasons {
        return 0;
    }
    state.league_cup_winner
}

/// Whether a cup's winner takes its country's league-cup European place (upstream
/// `WorldCups_LeagueCupEurope`): a cup of none of the world's always.
#[must_use]
pub fn league_cup_europe(cups: &[NationalCup], cup: CupRef) -> bool {
    cups.iter()
        .find(|national| national.cup == cup)
        .is_none_or(|national| national.europe)
}

/// The index of a world cup's round's name (upstream `WorldCups_RoundStringIndex`'s own part):
/// none for a competition of none of the world's cups, or one of its last three rounds (the
/// engine's names); a cup named by number its round from its first numbered (at most the
/// sixth); the round of 16; else its round.
#[must_use]
pub fn round_name_index(cups: &[NationalCup], comp_id: u8, round: u16, rounds: u16) -> Option<i32> {
    under_way(cups, comp_id)?;
    if u32::from(round) + u32::from(ENGINE_NAMED) >= u32::from(rounds) {
        return None;
    }
    if let Some(first) = cups
        .iter()
        .filter(|cup| cup.comp_id == comp_id)
        .find_map(|cup| cup.numbered_from)
    {
        return Some((i32::from(round) + i32::from(first) - 1).min(NUMBERED_LAST));
    }
    if u32::from(round) + u32::from(ROUND_OF_16_BEFORE) == u32::from(rounds) {
        return Some(ROUND_OF_16);
    }
    Some(i32::from(round))
}

/// The world's national cups in the engine ([`CupHooks`]): the byes and a later season's draw
/// at a cup's start, the first season's real bracket at its next rounds, the league cup's
/// winner.
#[derive(Debug)]
pub struct NationalCupHooks<'a> {
    /// The world's cups.
    pub cups: &'a [NationalCup],
    /// Their state.
    pub state: &'a mut CupsState,
}

impl CupHooks for NationalCupHooks<'_> {
    /// Upstream `WorldCups_CupMade`: a later season's draw of round 1's clubs only (the byes
    /// wait), then each waiting club's tie with itself after the real ties.
    fn cup_made(&mut self, competition: &mut RunningCompetition, rng: &mut Rng) {
        let Some((_, cup)) = under_way(self.cups, competition.comp_id()) else {
            return;
        };
        if !self.state.first_season() {
            let pairs = competition.match_pairs_per_round();
            competition.set_match_pairs_per_round(i16::from(cup.ties));
            shuffle_pairings(competition, rng);
            competition.set_match_pairs_per_round(pairs);
        }
        let (ties, clubs) = (usize::from(cup.ties), usize::from(cup.clubs));
        if TIE_SIDES * ties == clubs {
            return;
        }
        let pairs = usize::try_from(competition.match_pairs_per_round()).unwrap_or_default();
        for tie in ties..pairs {
            let entrant = (TIE_SIDES * ties + (tie - ties)).min(clubs.saturating_sub(1));
            let [entrant, ..] = entrant.to_le_bytes();
            competition.set_grid_pairing(TIE_SIDES * tie, entrant);
            competition.set_grid_pairing(TIE_SIDES * tie + 1, entrant);
        }
        competition.set_total_matches_in_round(i16::from(cup.ties));
    }

    /// Upstream `WorldCups_TieDecided`: the league cup's final's winner, when both sides are in
    /// its list.
    fn tie_decided(&mut self, competition: &RunningCompetition, tie: DecidedTie) {
        let Some((index, cup)) = under_way(self.cups, competition.comp_id()) else {
            return;
        };
        let listed = self.state.listed(self.cups, index);
        let lists = |team: u16| {
            listed
                .iter()
                .take(usize::from(cup.clubs))
                .any(|&listed| listed == team)
        };
        let final_round =
            i32::from(competition.current_round_index()) + 1 == i32::from(competition.num_rounds());
        if cup.slot != CupSlot::League || !final_round || !lists(tie.first) || !lists(tie.second) {
            return;
        }
        self.state.league_cup_winner = if tie.second_won {
            tie.second
        } else {
            tie.first
        };
        self.state.league_cup_season = self.state.seasons;
    }

    /// Upstream `WorldCups_ArrangeNextRound`: the first season's draw undone, the winners tie
    /// by tie; after round 1 to their bracket places; each tie its real side at home.
    fn round_arranged(&mut self, competition: &mut RunningCompetition) {
        let Some((_, cup)) = under_way(self.cups, competition.comp_id()) else {
            return;
        };
        let played = i32::from(competition.current_round_index());
        if !self.state.first_season() || played + 1 >= i32::from(cup.rounds) {
            return;
        }
        let count = usize::try_from(competition.match_pairs_per_round())
            .unwrap_or_default()
            .min(CUP_CLUBS);
        let mut winners = [0u8; CUP_CLUBS];
        for place in 0..count {
            if let Some(slot) = winners.get_mut(usize::from(competition.shuffle_order(place))) {
                *slot = competition.grid_pairing(place);
            }
        }
        for (place, &winner) in winners.iter().enumerate().take(count) {
            competition.set_grid_pairing(place, winner);
        }
        if let (0, Some(order)) = (played, &cup.order1) {
            let mut placed = [0u8; CUP_CLUBS];
            for place in 0..count {
                if let Some(slot) = order
                    .get(place)
                    .and_then(|&at| placed.get_mut(usize::from(at)))
                {
                    *slot = competition.grid_pairing(place);
                }
            }
            for (place, &winner) in placed.iter().enumerate().take(count) {
                competition.set_grid_pairing(place, winner);
            }
        }
        let flips = usize::try_from(played)
            .ok()
            .and_then(|played| cup.flips.get(played))
            .copied()
            .unwrap_or(0);
        let bits = usize::try_from(u16::BITS).expect("16 bits");
        for tie in (0..).take_while(|&tie: &usize| TIE_SIDES * tie + 1 < count) {
            if tie < bits && flips & (1 << tie) != 0 {
                let (home, away) = (
                    competition.grid_pairing(TIE_SIDES * tie),
                    competition.grid_pairing(TIE_SIDES * tie + 1),
                );
                competition.set_grid_pairing(TIE_SIDES * tie, away);
                competition.set_grid_pairing(TIE_SIDES * tie + 1, home);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{GroupClub, GroupLevel, SecondFile};

    use super::*;
    use crate::running::TeamBytes;

    /// England's team file.
    const ENGLAND: TeamFileNumber = TeamFileNumber(8);

    /// England's second team file (its bit 0 clear: a slot's 256 would show).
    const SECOND: TeamFileNumber = TeamFileNumber(198);

    /// The cups' competition id.
    const COMP_ID: u8 = 40;

    /// The career's game type.
    const CAREER: GameKind = GameKind::Career;

    /// A season's table long enough for both files' slots.
    const TABLE: usize = 600;

    fn numbering() -> TeamNumbering {
        TeamNumbering::of_second_files(vec![SecondFile {
            country: ENGLAND,
            file: SECOND,
        }])
    }

    /// England's team word of slot `slot`.
    fn word(slot: u16) -> u16 {
        numbering().slot_team(ENGLAND, slot)
    }

    /// Divisions 0 and 1 a level each, 2 and 3 the groups of level 2; two clubs a division
    /// (slots 0 to 7), and the second file's first club in division 3.
    fn league() -> GroupLeague {
        let level = |first, sizes: Vec<u8>| GroupLevel {
            first,
            sizes,
            name: None,
        };
        let club = |slot, division| GroupClub {
            slot,
            division,
            areas: [0; 2],
        };
        GroupLeague {
            country: ENGLAND.0,
            levels: vec![level(0, vec![2]), level(1, vec![2]), level(2, vec![2, 3])],
            clubs: [
                (0, 0),
                (1, 0),
                (2, 1),
                (3, 1),
                (4, 2),
                (5, 2),
                (6, 3),
                (7, 3),
                (256, 3),
            ]
            .into_iter()
            .map(|(slot, division)| club(slot, division))
            .collect(),
        }
    }

    fn quota(division: u8, clubs: u8, byes: u8) -> Quota {
        Quota {
            division,
            clubs,
            byes,
        }
    }

    /// England's cup in `slot` of six clubs (two ties, two byes) from divisions 0 (the byes), 1
    /// and 2; its real list the built one's slots 2, 3, 4, 5, then 0, 1.
    fn cup(slot: CupSlot) -> NationalCup {
        NationalCup {
            cup: CupRef(0),
            comp_id: COMP_ID,
            bracket: 8,
            real: [2, 3, 4, 5, 0, 1].into_iter().map(word).collect(),
            country: ENGLAND,
            slot,
            clubs: 6,
            ties: 2,
            europe: false,
            rounds: 3,
            flips: Vec::new(),
            quotas: vec![quota(0, 2, 2), quota(1, 2, 0), quota(2, 2, 0)],
            order1: None,
            numbered_from: None,
        }
    }

    fn second_season() -> CupsState {
        CupsState {
            seasons: 1,
            ..CupsState::new()
        }
    }

    fn career(slot: u16, division: u16) -> CareerClub {
        CareerClub {
            word: word(slot),
            division,
            game: CAREER,
        }
    }

    /// No career club: an exhibition's (its word a club's of none of the lists).
    fn no_career() -> CareerClub {
        CareerClub {
            game: GameKind::None,
            ..career(9, 0)
        }
    }

    fn groups(league: &GroupLeague) -> CountryClubs<'_> {
        CountryClubs {
            groups: Some(league),
            cup_clubs: None,
        }
    }

    /// The list of cup `index` of `cups` this season.
    fn list(
        (cups, state): (&[NationalCup], &CupsState),
        index: usize,
        (clubs, table): (CountryClubs<'_>, &[i8]),
        career: CareerClub,
    ) -> Vec<u16> {
        let numbering = numbering();
        let season = CupSeason {
            base: 0,
            table,
            numbering: &numbering,
        };
        entrants((cups, state), index, clubs, &season, career).expect("in the table")
    }

    fn slots(list: &[u16]) -> Vec<u16> {
        list.iter()
            .map(|&team| {
                let [file, ordinal] = team.to_be_bytes();
                numbering().slot(TeamId {
                    file: TeamFileNumber(file),
                    ordinal: TeamOrdinal(ordinal),
                })
            })
            .collect()
    }

    fn running(pairs: i16) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_comp_id(COMP_ID);
        competition.set_match_pairs_per_round(pairs);
        for place in 0..CUP_CLUBS {
            competition.set_grid_pairing(place, place.to_le_bytes()[0]);
        }
        competition
    }

    fn pairings(competition: &RunningCompetition, places: usize) -> Vec<u8> {
        (0..places)
            .map(|place| competition.grid_pairing(place))
            .collect()
    }

    #[test]
    fn the_seasons_are_counted_up_to_255() {
        let mut state = CupsState::new();
        assert!(state.first_season());
        state.season_ended();
        assert_eq!(state.seasons, 1);
        assert!(!state.first_season());
        state.seasons = SEASONS_MAX;
        state.season_ended();
        assert_eq!(state.seasons, SEASONS_MAX);
    }

    #[test]
    fn a_division_s_level_is_the_level_whose_groups_hold_it() {
        let league = league();
        assert_eq!(level_of(Some(&league), 1), 1);
        assert_eq!(level_of(Some(&league), 3), 2);
        assert_eq!(level_of(Some(&league), 4), 4, "past the levels: itself");
        assert_eq!(level_of(Some(&league), -1), -1);
        assert_eq!(level_of(None, 3), 3);
    }

    #[test]
    fn a_place_is_kept_for_a_club_of_a_country_with_a_cup() {
        let (cups, league, numbering) = ([cup(CupSlot::National)], league(), numbering());
        let mut state = CupsState::new();
        let keep = |state: &mut CupsState, (country, team): (TeamFileNumber, u16), place| {
            keep_place(
                (&cups, state),
                (&numbering, Some(&league)),
                (country, 3),
                team,
                place,
            );
        };
        keep(&mut state, (TeamFileNumber(0), 0x0001), 4);
        assert_eq!(state.places_country, 0, "a country without a cup");
        keep(&mut state, (ENGLAND, 0x0001), 4);
        assert_eq!(state.places_country, 0, "another country's club");
        keep(&mut state, (ENGLAND, word(256)), 40);
        assert_eq!(state.places_country, ENGLAND.0);
        assert_eq!(
            state.places[256],
            PLACE_MAX | 2 << LEVEL_SHIFT,
            "capped, at level 2"
        );
        keep(&mut state, (ENGLAND, word(7)), 4);
        assert_eq!(state.places[7], 4 | 2 << LEVEL_SHIFT);
        assert_eq!(state.places[256], PLACE_MAX | 2 << LEVEL_SHIFT, "kept");
        state.season_ended();
        keep(&mut state, (ENGLAND, word(7)), 5);
        assert_eq!(state.places_season, 1);
        assert_eq!(state.places[256], 0, "a new season's cleared");
        assert_eq!(state.places[7], 5 | 2 << LEVEL_SHIFT);
    }

    #[test]
    fn the_first_season_plays_the_real_list() {
        let (cups, league) = ([cup(CupSlot::National)], league());
        let got = list(
            (&cups, &CupsState::new()),
            0,
            (groups(&league), &[0; TABLE]),
            no_career(),
        );
        assert_eq!(got, cups[0].real);
    }

    #[test]
    fn a_later_season_takes_each_division_s_quota() {
        let (mut cups, league) = ([cup(CupSlot::National)], league());
        cups[0].real = vec![word(9); 6];
        let state = second_season();
        let got = list(
            (&cups, &state),
            0,
            (groups(&league), &[0; TABLE]),
            no_career(),
        );
        assert_eq!(slots(&got), [2, 3, 4, 5, 0, 1], "round 1's, then the byes");
        assert_eq!(got[0], 0x0802);
    }

    #[test]
    fn a_later_season_reads_the_divisions_after_the_moves() {
        let (cups, league) = ([cup(CupSlot::National)], league());
        let mut table = [0; TABLE];
        table[4] = -2;
        table[0] = 2;
        let got = list(
            (&cups, &second_season()),
            0,
            (groups(&league), &table),
            no_career(),
        );
        assert_eq!(slots(&got), [2, 3, 0, 5, 1, 4]);
        let numbering = numbering();
        let short = CupSeason {
            base: 0,
            table: &table[..3],
            numbering: &numbering,
        };
        assert_eq!(
            entrants(
                (&cups, &second_season()),
                0,
                groups(&league),
                &short,
                no_career()
            ),
            Err(CupsError::GlobalPastTable(3))
        );
    }

    #[test]
    fn last_season_s_places_order_a_division_s_clubs() {
        let (cups, league, numbering) = ([cup(CupSlot::National)], league(), numbering());
        let mut state = CupsState::new();
        for (slot, place) in [(2, 2), (3, 1)] {
            keep_place(
                (&cups, &mut state),
                (&numbering, Some(&league)),
                (ENGLAND, 1),
                word(slot),
                place,
            );
        }
        state.season_ended();
        let got = list(
            (&cups, &state),
            0,
            (groups(&league), &[0; TABLE]),
            no_career(),
        );
        assert_eq!(slots(&got), [3, 2, 4, 5, 0, 1]);
        state.season_ended();
        let got = list(
            (&cups, &state),
            0,
            (groups(&league), &[0; TABLE]),
            no_career(),
        );
        assert_eq!(slots(&got), [2, 3, 4, 5, 0, 1], "two seasons old: unranked");
    }

    #[test]
    fn a_later_season_keeps_the_real_list_when_it_cannot_be_built() {
        let (mut cups, league) = ([cup(CupSlot::National)], league());
        cups[0].real = vec![word(9); 6];
        let state = second_season();
        let real = cups[0].real.clone();
        let table = [0; TABLE];
        let got =
            |cups: &[NationalCup], clubs| list((cups, &state), 0, (clubs, &table), no_career());
        assert_eq!(got(&cups, CountryClubs::default()), real, "no league");
        let classic = CountryClubs {
            groups: None,
            cup_clubs: Some(&league),
        };
        assert_eq!(slots(&got(&cups, classic)), [2, 3, 4, 5, 0, 1]);
        cups[0].quotas.push(quota(CUP_ONLY, 0, 0));
        assert_eq!(got(&cups, classic), real, "a cup-only club");
        cups[0].quotas = vec![quota(0, 3, 0)];
        assert_eq!(got(&cups, groups(&league)), real, "too few clubs");
        cups[0].quotas = Vec::new();
        assert_eq!(got(&cups, groups(&league)), real, "no quotas");
        cups[0].quotas = cup(CupSlot::National).quotas;
        cups[0].quotas.resize(DIVISIONS + 1, quota(3, 0, 0));
        assert_eq!(got(&cups, groups(&league)), real, "too many quotas");
        cups[0].quotas.truncate(DIVISIONS);
        assert_eq!(slots(&got(&cups, groups(&league))), [2, 3, 4, 5, 0, 1]);
    }

    #[test]
    fn the_rules_library_puts_the_career_club_first_in_its_division() {
        let (cups, league) = ([cup(CupSlot::National)], league());
        let got = list(
            (&cups, &second_season()),
            0,
            (groups(&league), &[0; TABLE]),
            career(5, 2),
        );
        assert_eq!(slots(&got), [2, 3, 5, 4, 0, 1]);
        let abroad = CareerClub {
            word: 0x0005,
            ..career(5, 2)
        };
        let got = list(
            (&cups, &second_season()),
            0,
            (groups(&league), &[0; TABLE]),
            abroad,
        );
        assert_eq!(slots(&got), [2, 3, 4, 5, 0, 1], "another country's slot 5");
    }

    #[test]
    fn the_career_club_takes_the_last_lowest_club_s_place_in_round_one() {
        let (cups, league) = ([cup(CupSlot::National)], league());
        let state = CupsState::new();
        let got = list(
            (&cups, &state),
            0,
            (groups(&league), &[0; TABLE]),
            career(7, 3),
        );
        assert_eq!(slots(&got), [2, 3, 4, 7, 0, 1]);
        let mut table = [0; TABLE];
        table[5] = -1;
        let got = list((&cups, &state), 0, (groups(&league), &table), career(7, 3));
        assert_eq!(slots(&got), [2, 3, 7, 5, 0, 1], "slot 5 moved up a level");
        let mut lowest_waits = cups.clone();
        lowest_waits[0].real = [2, 3, 0, 1, 4, 5].into_iter().map(word).collect();
        let got = list(
            (&lowest_waits, &state),
            0,
            (groups(&league), &[0; TABLE]),
            career(7, 3),
        );
        assert_eq!(slots(&got), [2, 7, 0, 1, 4, 5], "round 1's lowest");
        lowest_waits[0].ties = 0;
        let got = list(
            (&lowest_waits, &state),
            0,
            (groups(&league), &[0; TABLE]),
            career(7, 3),
        );
        assert_eq!(slots(&got), [2, 3, 0, 1, 4, 7], "no ties: the whole list's");
    }

    #[test]
    fn the_career_club_is_placed_only_in_a_career_s_cup_of_its_country() {
        let (mut cups, league) = ([cup(CupSlot::National)], league());
        let state = CupsState::new();
        let table = [0; TABLE];
        let real = cups[0].real.clone();
        let place = |cups: &[NationalCup], career| {
            list((cups, &state), 0, (groups(&league), &table), career)
        };
        let exhibition = CareerClub {
            game: GameKind::None,
            ..career(7, 3)
        };
        assert_eq!(place(&cups, exhibition), real);
        let abroad = CareerClub {
            word: 0x0007,
            ..career(7, 3)
        };
        assert_eq!(place(&cups, abroad), real);
        assert_eq!(place(&cups, career(2, 1)), real, "already listed");
        cups[0].clubs = 5;
        assert_eq!(
            slots(&place(&cups, career(1, 0))),
            [2, 3, 4, 1, 0, 1],
            "listed past the clubs: placed"
        );
        cups[0].clubs = 1;
        assert_eq!(place(&cups, career(7, 3)), real, "a cup of one club");
    }

    #[test]
    fn a_career_club_s_level_below_0_is_its_league_division_s() {
        let (mut cups, league) = ([cup(CupSlot::National)], league());
        cups[0].quotas = vec![quota(2, 2, 0)];
        let state = CupsState::new();
        let mut table = [0; TABLE];
        table[7] = -4;
        let got = list((&cups, &state), 0, (groups(&league), &table), career(7, 2));
        assert_eq!(slots(&got), [2, 3, 4, 7, 0, 1], "division 3 down to -1");
        let got = list((&cups, &state), 0, (groups(&league), &table), career(7, 1));
        assert_eq!(got, cups[0].real, "its division 1: not open");
        let got = list(
            (&cups, &state),
            0,
            (groups(&league), &[0; TABLE]),
            career(9, 3),
        );
        assert_eq!(
            slots(&got),
            [2, 3, 4, 9, 0, 1],
            "a club not in the league: its division's"
        );
    }

    #[test]
    fn a_cup_is_open_to_its_levels_and_the_one_below_a_cup_from_the_top() {
        let league = league();
        let clubs = groups(&league);
        let mut top = cup(CupSlot::National);
        top.quotas = vec![quota(0, 2, 0)];
        let cups = [top.clone()];
        assert_eq!(cup_levels(&top, clubs), (0, 0));
        assert!(cup_open_to(&cups, &cups[0], clubs, 0));
        assert!(cup_open_to(&cups, &cups[0], clubs, 1), "just below");
        assert!(!cup_open_to(&cups, &cups[0], clubs, 2));
        assert!(!cup_open_to(&cups, &cups[0], clubs, -1));
        let league_cup = NationalCup {
            slot: CupSlot::League,
            ..top.clone()
        };
        assert!(
            !cup_open_to(std::slice::from_ref(&league_cup), &league_cup, clubs, 1),
            "the top flight's league cup"
        );
        let mut lower = cup(CupSlot::League);
        lower.quotas = vec![quota(1, 2, 0), quota(3, 2, 0)];
        assert_eq!(cup_levels(&lower, clubs), (1, 2));
        let both = [top, lower];
        assert!(
            !cup_open_to(&both, &both[0], clubs, 1),
            "a lower league's own cup"
        );
        assert!(cup_open_to(&both, &both[1], clubs, 2));
        assert!(!cup_open_to(&both, &both[1], clubs, 3), "not from the top");
        let mut from_top = cup(CupSlot::League);
        from_top.quotas = vec![quota(0, 2, 0), quota(1, 2, 0)];
        assert!(
            cup_open_to(std::slice::from_ref(&from_top), &from_top, clubs, 2),
            "a league cup of more than the top flight"
        );
        let mut abroad = both[1].clone();
        abroad.country = TeamFileNumber(0);
        for others in [from_top, abroad] {
            let cups = [both[0].clone(), others];
            assert!(
                cup_open_to(&cups, &cups[0], clubs, 1),
                "not a lower league's own cup"
            );
        }
        let mut none = cup(CupSlot::National);
        none.quotas = Vec::new();
        assert_eq!(cup_levels(&none, clubs), (NO_LEVEL, -1));
        assert!(!cup_open_to(std::slice::from_ref(&none), &none, clubs, 0));
    }

    #[test]
    fn a_club_s_level_is_its_division_s_after_the_moves() {
        let (league, numbering) = (league(), numbering());
        let mut table = [0; TABLE];
        table[256] = -2;
        let season = CupSeason {
            base: 0,
            table: &table,
            numbering: &numbering,
        };
        let level = |clubs, slot| club_level(clubs, &season, word(slot)).expect("in the table");
        assert_eq!(level(groups(&league), 6), Some(2));
        assert_eq!(level(groups(&league), 256), Some(1));
        assert_eq!(level(groups(&league), 9), None);
        assert_eq!(level(CountryClubs::default(), 6), None);
    }

    #[test]
    fn a_cup_s_entrants_are_written_into_its_record() {
        let (cups, league, numbering) = (
            [cup(CupSlot::National), cup(CupSlot::League)],
            league(),
            numbering(),
        );
        let mut state = CupsState::new();
        let table = [0; TABLE];
        let season = CupSeason {
            base: 0,
            table: &table,
            numbering: &numbering,
        };
        let clubs = groups(&league);
        assert!(!plays((&cups, &state), 1, clubs, &season, no_career()).expect("listed"));
        assert!(plays((&cups, &state), 1, clubs, &season, career(7, 3)).expect("placed"));
        assert!(plays((&cups, &state), 1, clubs, &season, career(2, 1)).expect("listed"));
        let entered = enter((&cups, &mut state), 1, clubs, &season, career(7, 3)).expect("listed");
        assert_eq!(slots(&entered), [2, 3, 4, 7, 0, 1]);
        assert_eq!(state.listed(&cups, 1), entered);
        assert_eq!(state.listed(&cups, 0), cups[0].real, "not entered yet");
        let mut long = cups.clone();
        long[0].real.push(word(6));
        long[0].quotas = vec![quota(0, 2, 0)];
        let entered = enter((&long, &mut state), 0, clubs, &season, no_career()).expect("listed");
        assert_eq!(slots(&entered), [2, 3, 4, 5, 0, 1], "the clubs alone");
        assert!(
            !plays((&long, &state), 0, clubs, &season, career(6, 3)).expect("listed"),
            "listed past the clubs, its level not open"
        );
    }

    #[test]
    fn a_loaded_career_s_cup_lists_the_clubs_it_is_played_by() {
        let cups = [
            NationalCup {
                comp_id: COMP_ID + 1,
                ..cup(CupSlot::National)
            },
            cup(CupSlot::League),
        ];
        let entered: Vec<u16> = (3..9).map(word).collect();
        let mut competition = running(1);
        for (place, club) in entered.iter().enumerate() {
            competition.set_cup_team(place, club.to_be_bytes());
        }
        competition.set_cup_team(entered.len(), word(9).to_be_bytes());
        let mut state = second_season();
        state.restore_listed(&cups, &competition);
        assert_eq!(state.listed(&cups, 1), entered, "its clubs alone");
        assert_eq!(state.listed(&cups, 0), cups[0].real, "the other cup's");
        let before = state.clone();
        competition.set_comp_id(COMP_ID + 2);
        state.restore_listed(&cups, &competition);
        assert_eq!(state, before, "no cup of the world's");
    }

    #[test]
    fn the_bracket_past_the_clubs_is_padded_with_the_first() {
        let cup = cup(CupSlot::National);
        let mut competition = running(4);
        for team in 0..8 {
            competition.set_cup_team(team, [team.to_le_bytes()[0], 1]);
        }
        padded(&mut competition, &cup);
        let teams: Vec<TeamBytes> = (0..8).map(|team| competition.cup_team(team)).collect();
        assert_eq!(
            teams,
            [
                [0, 1],
                [1, 1],
                [2, 1],
                [3, 1],
                [4, 1],
                [5, 1],
                [0, 1],
                [0, 1]
            ]
        );
    }

    #[test]
    fn the_byes_wait_after_the_real_ties() {
        let cups = [cup(CupSlot::National)];
        let mut state = CupsState::new();
        let mut competition = running(4);
        let mut rng = Rng::default();
        let mut hooks = NationalCupHooks {
            cups: &cups,
            state: &mut state,
        };
        hooks.cup_made(&mut competition, &mut rng);
        assert_eq!(pairings(&competition, 8), [0, 1, 2, 3, 4, 4, 5, 5]);
        assert_eq!(competition.total_matches_in_round(), 2);
        assert_eq!(rng, Rng::default(), "the first season's draw kept");
        let mut other = running(4);
        other.set_comp_id(COMP_ID + 1);
        hooks.cup_made(&mut other, &mut rng);
        assert_eq!(pairings(&other, 8), [0, 1, 2, 3, 4, 5, 6, 7], "not a cup");
        let mut short = cups.clone();
        short[0].clubs = 5;
        let mut competition = running(4);
        NationalCupHooks {
            cups: &short,
            state: &mut CupsState::new(),
        }
        .cup_made(&mut competition, &mut rng);
        assert_eq!(
            pairings(&competition, 8),
            [0, 1, 2, 3, 4, 4, 4, 4],
            "past the clubs: the last"
        );
    }

    #[test]
    fn a_later_season_draws_round_one_s_clubs_alone() {
        let cups = [cup(CupSlot::National)];
        let mut state = second_season();
        let mut competition = running(4);
        let mut rng = Rng::default();
        NationalCupHooks {
            cups: &cups,
            state: &mut state,
        }
        .cup_made(&mut competition, &mut rng);
        let mut drawn = running(2);
        let mut expected_rng = Rng::default();
        shuffle_pairings(&mut drawn, &mut expected_rng);
        assert_eq!(pairings(&competition, 4), pairings(&drawn, 4));
        assert_eq!(rng, expected_rng);
        assert_eq!(competition.match_pairs_per_round(), 4, "restored");
        assert_eq!(&pairings(&competition, 8)[4..], [4, 4, 5, 5]);
    }

    #[test]
    fn a_cup_of_only_real_ties_has_no_byes() {
        let mut cups = [cup(CupSlot::National)];
        cups[0].ties = 3;
        let mut state = CupsState::new();
        let mut competition = running(4);
        competition.set_total_matches_in_round(4);
        NationalCupHooks {
            cups: &cups,
            state: &mut state,
        }
        .cup_made(&mut competition, &mut Rng::default());
        assert_eq!(pairings(&competition, 8), [0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(competition.total_matches_in_round(), 4);
    }

    #[test]
    fn the_league_cup_s_final_names_its_winner() {
        let mut cups = [cup(CupSlot::National), cup(CupSlot::League)];
        cups[1].real.push(word(9));
        let mut state = second_season();
        let mut competition = running(1);
        competition.set_num_rounds(3);
        competition.set_current_round_index(2);
        let real = cups[1].real.clone();
        let tie = |first, second, second_won| DecidedTie {
            first,
            second,
            second_won,
        };
        let mut hooks = NationalCupHooks {
            cups: &cups[1..],
            state: &mut state,
        };
        hooks.tie_decided(&competition, tie(real[0], word(9), true));
        assert_eq!(
            hooks.state.league_cup_winner, 0,
            "a side listed past the clubs"
        );
        hooks.tie_decided(&competition, tie(real[0], real[1], true));
        assert_eq!(hooks.state.league_cup_winner, real[1]);
        assert_eq!(hooks.state.league_cup_season, 1);
        hooks.tie_decided(&competition, tie(real[0], real[1], false));
        assert_eq!(hooks.state.league_cup_winner, real[0]);
        competition.set_current_round_index(1);
        hooks.tie_decided(&competition, tie(real[2], real[3], false));
        assert_eq!(hooks.state.league_cup_winner, real[0], "not the final");
        assert_eq!(league_cup_winner(&cups, &state, ENGLAND), real[0]);
        assert_eq!(
            league_cup_winner(&cups[..1], &state, ENGLAND),
            0,
            "no league cup"
        );
        state.season_ended();
        assert_eq!(
            league_cup_winner(&cups, &state, ENGLAND),
            0,
            "last season's"
        );
        competition.set_current_round_index(2);
        NationalCupHooks {
            cups: &cups[..1],
            state: &mut state,
        }
        .tie_decided(&competition, tie(real[2], real[3], false));
        assert_eq!(state.league_cup_winner, real[0], "the national cup's");
    }

    #[test]
    fn the_first_season_s_winners_go_to_their_bracket_places() {
        let mut cups = [cup(CupSlot::National)];
        cups[0].order1 = Some(vec![1, 0, 3, 2]);
        cups[0].flips = vec![0b10, 0b1];
        let mut state = CupsState::new();
        let mut competition = running(4);
        for (place, (winner, order)) in [(10, 2), (11, 0), (12, 3), (13, 1)].into_iter().enumerate()
        {
            competition.set_grid_pairing(place, winner);
            competition.set_shuffle_order(place, order);
        }
        let mut arranged = competition.clone();
        let mut hooks = NationalCupHooks {
            cups: &cups,
            state: &mut state,
        };
        hooks.round_arranged(&mut arranged);
        assert_eq!(pairings(&arranged, 4), [13, 11, 10, 12]);
        let mut second_round = competition.clone();
        second_round.set_current_round_index(1);
        hooks.round_arranged(&mut second_round);
        assert_eq!(
            pairings(&second_round, 4),
            [13, 11, 10, 12],
            "the draw undone, tie 0 flipped"
        );
        let mut last = competition.clone();
        last.set_current_round_index(2);
        hooks.round_arranged(&mut last);
        assert_eq!(pairings(&last, 4), [10, 11, 12, 13], "the bracket's end");
        let mut later = competition.clone();
        NationalCupHooks {
            cups: &cups,
            state: &mut second_season(),
        }
        .round_arranged(&mut later);
        assert_eq!(
            pairings(&later, 4),
            [10, 11, 12, 13],
            "a later season's draw"
        );
    }

    #[test]
    fn a_cup_s_winner_takes_the_european_place_unless_the_world_says_not() {
        let cups = [cup(CupSlot::League)];
        assert!(!league_cup_europe(&cups, CupRef(0)));
        assert!(league_cup_europe(&cups, CupRef(1)));
        let mut european = cups.clone();
        european[0].europe = true;
        assert!(league_cup_europe(&european, CupRef(0)));
    }

    #[test]
    fn a_round_s_name_is_the_engine_s_at_the_end_else_by_number() {
        let mut cups = [cup(CupSlot::National)];
        assert_eq!(round_name_index(&cups, COMP_ID + 1, 0, 6), None);
        assert_eq!(round_name_index(&cups, COMP_ID, 3, 6), None);
        assert_eq!(round_name_index(&cups, COMP_ID, 2, 6), Some(ROUND_OF_16));
        assert_eq!(round_name_index(&cups, COMP_ID, 1, 6), Some(1));
        cups[0].numbered_from = Some(2);
        assert_eq!(round_name_index(&cups, COMP_ID, 2, 6), Some(3));
        assert_eq!(round_name_index(&cups, COMP_ID, 0, 6), Some(1));
        assert_eq!(round_name_index(&cups, COMP_ID, 6, 10), Some(NUMBERED_LAST));
    }
}
