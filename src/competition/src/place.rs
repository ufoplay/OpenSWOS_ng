//! A team's place in a competition and the teams dearer than it (docs/PLAN.md M7 #2d2; upstream
//! src/diy_competition.c `FindTeamInDIY`, `GetMoreExpensiveTeamsCount`), every competition's
//! path: a league's place by its standing, a cup's by its bracket, a tournament's by its stage
//! (a group stage's searched in its current stage's competition); the teams of a higher average
//! price. A world's league in zones, the career league's slot, ranks within the club's zone
//! (`LeagueSplit_ZoneFind`, `LeagueSplit_ZoneOfTeam`, `LeagueSplit_ZoneScale`).

use thiserror::Error;

use super::league::PlayError;
use super::league::split::zones::{zone_find, zone_of_team, zone_scale};
use super::league::split::{Split, SplitState};
use super::league_phase::{PhaseContests, awaits_round_of_16};
use super::running::{RunningCompetition, TeamBytes};
use super::slot::SlotBuffer;
use super::tournament::TournamentState;
use super::value::{Prices, average_price};
use openswos_competitions_json_resource::CompetitionType;
use openswos_math::low_word;

/// A standings row's bytes, which a league's places by standing count in.
pub const ROW_LEN: u32 = 18;

/// The place a national team's manager's lookup gives a team not in the competition.
pub const NOT_FOUND: u16 = 0xFFFF;

/// Upstream's halt for a team not in the competition.
const NOT_FOUND_HALT: u16 = 0x6006;

/// The bracket a cup's knockout place is found from (`bracket = 32`).
const BRACKET: u16 = 32;

/// The places of a doubled tournament's stage a team keeps as its place.
const DOUBLED_PLACES: [u16; 2] = [3, 4];

/// The competition searched: a career's slot (the career league's, its zones with it, or
/// another's), or the working tournament (`_diyFileBufferCopy`) with its current stage
/// (`_diyCompetitionStart`).
#[derive(Debug, Clone, Copy)]
pub enum Searched<'a> {
    /// A career's slot.
    Slot(&'a SlotBuffer),
    /// The working tournament and its current stage.
    Working {
        /// The tournament's state.
        tournament: &'a TournamentState,
        /// Its current stage's competition.
        stage: &'a RunningCompetition,
    },
}

/// A team's place, and what the search leaves for its callers: whether the team was found in
/// a cup's knockout or past a tournament's first stage (`_diyFoundTeamIndex`), whether the
/// competition had a group stage (`_diyCompHasGroupStage`, by its type's flag).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    /// The place.
    pub place: u16,
    /// `_diyFoundTeamIndex`.
    pub found_index: bool,
    /// `_diyCompHasGroupStage`.
    pub group_stage: bool,
}

/// Why a team's place or its dearer teams cannot be found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlaceError {
    /// Upstream halts (`PanicHaltLoop`) with this reason: the team is not in the competition.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// A team not loaded (upstream's `VerifyTeamLoaded` halts).
    #[error("team {0:#06x} is not loaded")]
    NotLoaded(u16),
    /// An index past the competition's image (upstream reads the memory past it).
    #[error("an index past the competition")]
    PastImage,
    /// A league's or a cup's view of the working tournament (upstream reads past its state).
    #[error("the working tournament read as a league or a cup")]
    Working,
    /// A zone's row past the zones'.
    #[error(transparent)]
    Zones(#[from] PlayError),
}

/// What of a world a career's slots' places are found by: its zones of the career league (a
/// league searched in a slot is its: upstream's `comp == &_primaryCompetitionBuf`) and their
/// state, its league phases.
#[derive(Debug)]
pub struct Zones<'a> {
    /// The world's split leagues.
    pub splits: &'a [Split],
    /// The splits' state.
    pub state: &'a mut SplitState,
    /// The contests the world plays as league phases.
    pub phases: &'a PhaseContests,
}

/// `team`'s place in `searched` (`FindTeamInDIY`): a league's its first place by standing
/// whose row's team is it (in zones, the career league's slot, its zone's place scaled); a
/// cup's in its bracket (a finished cup's first two its winner 0, the other 1; before the
/// knockout its pairs less one; in it by its round); a tournament's by its stage (in a group
/// stage of the current stage, searched in that stage's competition; before it, its first
/// stage's half less one, a league phase's seed awaiting the round of 16 alike; past it, by the
/// stages its index passes, its rank by price when `ranked` and within them). A team not found
/// is [`NOT_FOUND`] for a national team's manager.
///
/// # Errors
///
/// A [`PlaceError`].
pub fn find_team(
    searched: Searched<'_>,
    team: u16,
    (national_selector, ranked): (bool, bool),
    zones: Option<Zones<'_>>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<Found, PlaceError> {
    let (header_type, finished, round) = match searched {
        Searched::Slot(slot) => {
            let tournament = slot.tournament();
            (
                tournament.kind(),
                tournament.competition_finished(),
                tournament.current_round_index(),
            )
        }
        Searched::Working { tournament, .. } => (
            tournament.kind(),
            tournament.competition_finished(),
            tournament.current_round_index(),
        ),
    };
    let mut found = Found {
        place: 0,
        found_index: false,
        group_stage: false,
    };
    let place = match header_type {
        Some(CompetitionType::Cup) => {
            found.group_stage = finished != 0;
            cup_search(&competition_view(searched)?, team, &mut found)?
        }
        Some(CompetitionType::Tournament) => {
            found.group_stage = round != 0;
            let phases = zones.map(|zones| zones.phases);
            tournament_search(searched, (team, ranked), phases, &mut found, prices)?
        }
        Some(CompetitionType::League) | None => {
            let competition = competition_view(searched)?;
            found.group_stage = competition.min_substitutes() == 0;
            league_search(&competition, team, zones)?
        }
    };
    found.place = match place {
        Some(place) => place,
        None if national_selector => NOT_FOUND,
        None => return Err(PlaceError::Halt(NOT_FOUND_HALT)),
    };
    Ok(found)
}

/// The competition view of `searched`: a slot's.
fn competition_view(searched: Searched<'_>) -> Result<RunningCompetition, PlaceError> {
    match searched {
        Searched::Slot(slot) => Ok(slot.competition()),
        Searched::Working { .. } => Err(PlaceError::Working),
    }
}

/// A league's search: the first of its places by standing whose row's team is `team`, in zones
/// its zone's place scaled.
fn league_search(
    competition: &RunningCompetition,
    team: u16,
    zones: Option<Zones<'_>>,
) -> Result<Option<u16>, PlaceError> {
    for place in 0..competition.num_teams().cast_unsigned() {
        if league_row_team(competition, usize::from(place))? == team.to_be_bytes() {
            return Ok(Some(match zones {
                Some(Zones { splits, state, .. }) => zone_find(competition, splits, state, place)?,
                None => place,
            }));
        }
    }
    Ok(None)
}

/// The team of the row a league's place `place` by standing points at (the entry
/// sign-extended, then divided as unsigned, as upstream's).
fn league_row_team(
    competition: &RunningCompetition,
    place: usize,
) -> Result<TeamBytes, PlaceError> {
    if !RunningCompetition::has_team_entry(place) {
        return Err(PlaceError::PastImage);
    }
    let entry = i32::from(competition.team_entry_offset(place).cast_signed()).cast_unsigned();
    let row = usize::from(low_word(entry / ROW_LEN));
    if !RunningCompetition::has_league_team(row) {
        return Err(PlaceError::PastImage);
    }
    Ok(competition.league_team(row))
}

/// A cup's search: its grid's places (`teamGridPairings`, signed) in turn, the first whose team
/// is `team`.
fn cup_search(
    competition: &RunningCompetition,
    team: u16,
    found: &mut Found,
) -> Result<Option<u16>, PlaceError> {
    let teams = competition.num_teams().cast_unsigned();
    let Some(place) = (0..teams)
        .map(|place| {
            let index = grid_index(competition, usize::from(place))?;
            Ok((place, cup_team(competition, index)? == team.to_be_bytes()))
        })
        .find_map(|result: Result<(u16, bool), PlaceError>| match result {
            Ok((place, true)) => Some(Ok(place)),
            Ok((_, false)) => None,
            Err(error) => Some(Err(error)),
        })
        .transpose()?
    else {
        return Ok(None);
    };
    if competition.competition_finished() != 0 && place < 2 {
        let winner = competition.result_code().cast_unsigned();
        return Ok(Some(u16::from(team != winner)));
    }
    let pairs = competition.match_pairs_per_round().cast_unsigned();
    if place < pairs << 1 {
        return Ok(Some(pairs.wrapping_sub(1)));
    }
    found.found_index = true;
    let mut bracket = BRACKET;
    while place < bracket {
        bracket >>= 1;
    }
    Ok(Some((bracket + (bracket >> 1)).wrapping_sub(1)))
}

/// A cup's grid's index at place `place` (a signed byte).
fn grid_index(competition: &RunningCompetition, place: usize) -> Result<i8, PlaceError> {
    if !RunningCompetition::has_grid_pairing(place) {
        return Err(PlaceError::PastImage);
    }
    Ok(competition.grid_pairing(place).cast_signed())
}

/// A cup's team `index` (signed: below zero, the bytes before the cup's teams).
fn cup_team(competition: &RunningCompetition, index: i8) -> Result<TeamBytes, PlaceError> {
    competition
        .cup_team_signed(i16::from(index))
        .ok_or(PlaceError::PastImage)
}

/// A tournament's search: its order's places (`teamIndexOrder`, signed) in turn, the first whose
/// team (`teamIds`) is `team`, then its place by its stage, `phases` the world's league phases.
fn tournament_search(
    searched: Searched<'_>,
    (team, ranked): (u16, bool),
    phases: Option<&PhaseContests>,
    found: &mut Found,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<Option<u16>, PlaceError> {
    let tournament = match searched {
        Searched::Slot(slot) => slot.tournament(),
        Searched::Working { tournament, .. } => tournament.clone(),
    };
    let teams = tournament.num_teams().cast_unsigned();
    let mut position = None;
    for place in 0..teams {
        let at = usize::from(place);
        if !TournamentState::has_team_index(at) {
            return Err(PlaceError::PastImage);
        }
        let index = i16::from(tournament.team_index(at).cast_signed());
        let other = tournament.team_signed(index).ok_or(PlaceError::PastImage)?;
        if other == team.to_be_bytes() {
            position = Some(place);
            break;
        }
    }
    let Some(place) = position else {
        return Ok(None);
    };
    let stage = usize::from(tournament.round_complete().cast_unsigned());
    if !TournamentState::has_slot(stage) {
        return Err(PlaceError::PastImage);
    }
    let threshold = tournament.slot_num_teams(stage);
    if tournament.current_round_index() != 0 && place < threshold {
        let stage_competition = match searched {
            Searched::Slot(slot) => slot.stage(),
            Searched::Working { stage, .. } => stage.clone(),
        };
        return if tournament.slot_is_league_format(stage) == 0 {
            cup_search(&stage_competition, team, found)
        } else {
            league_search(&stage_competition, team, None)
        };
    }
    if place < threshold
        || phases.is_some_and(|phases| awaits_round_of_16(&tournament, phases, place))
    {
        return Ok(Some((threshold / 2).wrapping_sub(1)));
    }
    found.found_index = true;
    if tournament.slot_pad(0) != 0 && DOUBLED_PLACES.contains(&place) {
        return Ok(Some(place));
    }
    let mut passed = 0;
    let stage_threshold = loop {
        passed += 1;
        if !TournamentState::has_slot(passed) {
            return Err(PlaceError::PastImage);
        }
        let teams = tournament.slot_num_teams(passed);
        if place >= teams {
            break teams;
        }
    };
    let stage_teams = tournament.slot_num_teams(passed - 1);
    if ranked {
        let rank = dearer_teams(searched, team, None, prices)?;
        if rank >= stage_threshold && rank < stage_teams {
            return Ok(Some(rank));
        }
    }
    let half = (i32::from(stage_teams) - i32::from(stage_threshold)) / 2;
    Ok(Some(low_word(
        (i32::from(stage_threshold) + half - 1).cast_unsigned(),
    )))
}

/// The teams of `searched` of a higher average price than `team`'s
/// (`GetMoreExpensiveTeamsCount`): a league's, a cup's or a tournament's teams in turn, but
/// itself; in zones (the career league's slot), its zone's only, the count scaled to the
/// league. Each team's prices are `prices`'.
///
/// # Errors
///
/// [`PlaceError::NotLoaded`] for a team `prices` does not give, [`PlaceError::PastImage`] for
/// a team past the image, [`PlaceError::Working`].
pub fn dearer_teams(
    searched: Searched<'_>,
    team: u16,
    zones: Option<&[Split]>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<u16, PlaceError> {
    let price = |number: u16| {
        prices(number)
            .map(|prices| average_price(&prices))
            .ok_or(PlaceError::NotLoaded(number))
    };
    let tournament = match searched {
        Searched::Slot(slot) => slot.tournament(),
        Searched::Working { tournament, .. } => tournament.clone(),
    };
    let teams = match tournament.kind() {
        Some(CompetitionType::League) => Teams::League(competition_view(searched)?),
        Some(CompetitionType::Cup) => Teams::Cup(competition_view(searched)?),
        Some(CompetitionType::Tournament) | None => Teams::Tournament(tournament.clone()),
    };
    let own = price(team)?;
    let zoned = match (&teams, zones) {
        (Teams::League(league), Some(splits)) => zone_of_team(league, splits, team.to_be_bytes()),
        (Teams::League(_) | Teams::Cup(_) | Teams::Tournament(_), _) => None,
    };
    let mut count: u16 = 0;
    for index in 0..usize::from(tournament.num_teams().cast_unsigned()) {
        let other = u16::from_be_bytes(teams.team(index)?);
        if other == team {
            continue;
        }
        if let Some((row, zones)) = zoned
            && index < zones.len()
            && zones[index] != zones[row]
        {
            continue;
        }
        if price(other)? > own {
            count += 1;
        }
    }
    Ok(match zoned {
        Some((row, zones)) => zone_scale(zones, row, count),
        None => count,
    })
}

/// The teams a competition counts its dearer ones in, by its type: a league's
/// (`leagueTeamIds`), a cup's (`cupTeamIds`), a tournament's (any other type: its state's
/// `teamIds`).
enum Teams {
    /// A league's.
    League(RunningCompetition),
    /// A cup's.
    Cup(RunningCompetition),
    /// A tournament's.
    Tournament(TournamentState),
}

impl Teams {
    /// Team `index`.
    fn team(&self, index: usize) -> Result<TeamBytes, PlaceError> {
        let team = match self {
            Self::League(league) => {
                RunningCompetition::has_league_team(index).then(|| league.league_team(index))
            }
            Self::Cup(cup) => i16::try_from(index)
                .ok()
                .and_then(|index| cup.cup_team_signed(index)),
            Self::Tournament(tournament) => i16::try_from(index)
                .ok()
                .and_then(|index| tournament.team_signed(index)),
        };
        team.ok_or(PlaceError::PastImage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::league_phase::Format;
    use crate::slot::SLOT_LEN;
    use crate::tournament::STATE_LEN;

    /// A slot of `kind` whose teams are numbers 1 to 4, in order.
    fn slot_of(kind: CompetitionType, set: impl Fn(&mut RunningCompetition)) -> SlotBuffer {
        let mut competition = RunningCompetition::default();
        competition.set_kind(kind);
        competition.set_num_teams(4);
        for at in 0..4u8 {
            let index = usize::from(at);
            competition.set_team_entry_offset(index, u16::from(at) * 18);
            competition.set_league_team(index, [0, at + 1]);
            competition.set_grid_pairing(index, at);
            competition.set_cup_team(index, [0, at + 1]);
        }
        set(&mut competition);
        let mut image = [0; SLOT_LEN];
        image[..crate::running::IMAGE_LEN].copy_from_slice(competition.image());
        SlotBuffer::from_image(&image)
    }

    /// Team `number`'s prices: its number each.
    fn prices(number: u16) -> Option<Prices> {
        Some([number.to_be_bytes()[1]; 16])
    }

    fn find(slot: &SlotBuffer, team: u16) -> Result<Found, PlaceError> {
        find_team(Searched::Slot(slot), team, (false, false), None, &prices)
    }

    #[test]
    fn a_league_s_place_is_its_standing() {
        let slot = slot_of(CompetitionType::League, |_| {});
        assert_eq!(find(&slot, 3).map(|found| found.place), Ok(2));
        assert_eq!(find(&slot, 9), Err(PlaceError::Halt(NOT_FOUND_HALT)));
        let national = find_team(Searched::Slot(&slot), 9, (true, false), None, &prices);
        assert_eq!(national.map(|found| found.place), Ok(NOT_FOUND));
        assert!(find(&slot, 1).expect("found").group_stage, "no substitutes");
    }

    #[test]
    fn a_cup_s_place_is_its_bracket_s() {
        let slot = slot_of(CompetitionType::Cup, |cup| cup.set_match_pairs_per_round(1));
        let found = find(&slot, 1).expect("found");
        assert_eq!(
            (found.place, found.found_index),
            (0, false),
            "the pairs less one"
        );
        let found = find(&slot, 4).expect("found");
        assert_eq!(
            (found.place, found.found_index),
            (2, true),
            "the knockout's"
        );
        let finished = slot_of(CompetitionType::Cup, |cup| {
            cup.set_competition_finished(1);
            cup.set_result_code(2);
        });
        assert_eq!(
            find(&finished, 2).map(|found| found.place),
            Ok(0),
            "the winner"
        );
        assert_eq!(
            find(&finished, 1).map(|found| found.place),
            Ok(1),
            "the runner-up"
        );
    }

    #[test]
    fn the_dearer_teams_are_counted_but_the_team() {
        let slot = slot_of(CompetitionType::League, |_| {});
        let count = dearer_teams(Searched::Slot(&slot), 2, None, &prices);
        assert_eq!(count, Ok(2));
        let missing = |number: u16| (number != 4).then_some([0; 16]);
        assert_eq!(
            dearer_teams(Searched::Slot(&slot), 2, None, &missing),
            Err(PlaceError::NotLoaded(4))
        );
    }

    #[test]
    fn a_working_tournament_is_no_league() {
        let mut tournament = TournamentState::from_image(&[0; STATE_LEN]);
        tournament.set_num_teams(2);
        let stage = RunningCompetition::default();
        let working = Searched::Working {
            tournament: &tournament,
            stage: &stage,
        };
        assert_eq!(
            find_team(working, 1, (false, false), None, &prices),
            Err(PlaceError::Working)
        );
        tournament.set_kind(CompetitionType::Tournament);
        tournament.set_team(0, [0, 1]);
        tournament.set_team_index(0, 0);
        tournament.set_slot_num_teams(0, 2);
        let working = Searched::Working {
            tournament: &tournament,
            stage: &stage,
        };
        let found = find_team(working, 1, (false, false), None, &prices).expect("found");
        assert_eq!(found.place, 0, "the first stage's half less one");
    }

    #[test]
    fn a_league_phase_s_seeds_are_in_while_the_play_offs_are_played() {
        /// The clubs of a league phase, then of its knockout rounds.
        const STAGE_TEAMS: [u16; 3] = [36, 16, 16];
        let phases = PhaseContests::new(vec![(2, Format::SixPots)]);
        let mut tournament = TournamentState::from_image(&[0; STATE_LEN]);
        tournament.set_kind(CompetitionType::Tournament);
        tournament.set_comp_id(2);
        tournament.set_num_teams(STAGE_TEAMS[0].cast_signed());
        for (at, place) in (0..u8::try_from(STAGE_TEAMS[0]).expect("36")).enumerate() {
            tournament.set_team(at, [0, place]);
            tournament.set_team_index(at, place);
        }
        for (stage, teams) in STAGE_TEAMS.into_iter().enumerate() {
            tournament.set_slot_num_teams(stage, teams);
        }
        tournament.set_slot_groups(0, 2);
        tournament.set_slot_teams_per_group(0, 18);
        let found = |tournament: &TournamentState, team, phases: &PhaseContests| {
            let searched = Searched::Working {
                tournament,
                stage: &RunningCompetition::default(),
            };
            let zones = Zones {
                splits: &[],
                state: &mut SplitState::default(),
                phases,
            };
            let found = find_team(searched, team, (false, false), Some(zones), &prices);
            let found = found.expect("found");
            (found.place, found.found_index)
        };
        tournament.set_round_complete(1);
        for (team, place) in [(15, (7, false)), (16, (7, false)), (23, (7, false))] {
            assert_eq!(found(&tournament, team, &phases), place, "club {team}");
        }
        let (_, out) = found(&tournament, 24, &phases);
        assert!(out, "past the seeds: out");
        let (_, out) = found(&tournament, 16, &PhaseContests::none());
        assert!(out, "no league phase's");
        tournament.set_round_complete(2);
        let (_, out) = found(&tournament, 16, &phases);
        assert!(out, "out of the round of 16");
    }
}
