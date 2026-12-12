//! A competition's teams selected (docs/PLAN.md M7 #8g1; upstream src/career_teams.c
//! `Career_InitCompetitionTeamSelection_Dispatch` and its three specs' functions,
//! `AppendTeamsToSelectionFromTmdOrTeamFile`, `fillLeagueTeamSelectionFromFile`,
//! `fillCupTeamSelectionFromFile`, `fillTournamentTeamSelectionFromFile`,
//! `tryAddRandomTeamByRegion_Cup`; src/diy_competition.c
//! `Career_IsTeamIdNotInListOrReturnSentinel`): a competition's teams, its record's listed ones
//! or its team file's (a league's division's clubs, a cup's and a tournament's drawn by the second
//! generator, region by region), their records put among the career's selected teams when the
//! career holds none of them (the transfer market's or the team file's record, the computer's to
//! play), the teams' numbers the competition's list.
//!
//! A world's cups with byes listing fewer clubs than their brackets (`WorldCups_Entrants`,
//! `WorldCups_Padded`) are their component's (none in World 1996-97).

use openswos_common::Shared;
use thiserror::Error;

use openswos_rng::Rng;

use super::match_stats::Game;
use super::state::CareerState;
use super::team_file::{TeamFileError, TeamFiles, TeamReader, load_team_file};
use openswos_competition::national_cups::NationalCup;
use openswos_sim::RECORD_LEN;

/// The teams the competitions' selection holds (`SELECTED_TEAMS_MAX`).
pub const SELECTED_TEAMS: usize = 160;

/// The teams a record lists at most (`teamIdsLE[64]`).
const MOST_LISTED: usize = 64;

/// A team record's controls' offset (`team.teamControls`), the computer's (`1`).
const CONTROLS_AT: usize = 4;

/// See [`CONTROLS_AT`].
const COMPUTER: u8 = 1;

/// A team record's league's offset (`team.league`).
const LEAGUE_AT: usize = 25;

/// The draws a pick tries (`for (tries = 0x3E8; tries >= 0; tries--)`).
const TRIES: usize = 0x3E8;

/// The regions' weights' draws (`Rand2() & 0x1F`): their tables' size.
pub const WEIGHTS: usize = 32;

/// See [`WEIGHTS`].
const WEIGHT_MASK: u16 = 0x1F;

/// A cup's teams past which the selected teams all enter, the teams from which two rounds of
/// region picks come first, three.
const ALL_SELECTED: u16 = 0x20;

/// See [`ALL_SELECTED`].
const THREE_ROUNDS: u16 = 0x40;

/// The region picks' rounds of a cup of [`ALL_SELECTED`] teams or more, of [`THREE_ROUNDS`].
const TWO: u16 = 2;

/// See [`TWO`].
const THREE: u16 = 3;

/// A draw's shift.
const DRAW_SHIFT: u32 = 8;

/// Upstream's halt for a division whose team file holds another count of its clubs.
const DIVISION_COUNT: u16 = 0x8885;

/// Where a competition's teams come from (its record's spec).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spec<'a> {
    /// The record's listed teams (`spec[7]` not none): as many as it counts.
    Listed(&'a [u16]),
    /// A world's cup's record (`spec[7]` not none, `WorldCups_Entrants`): its season's clubs
    /// listed in its stead, its bracket past them padded once they are placed
    /// ([`padded`](openswos_competition::national_cups::padded)).
    WorldCup {
        /// Its season's clubs.
        clubs: &'a [u16],
        /// The cup.
        cup: &'a NationalCup,
    },
    /// A league's division (`spec[7]` none, a league): its team file's clubs of the division,
    /// as many as the division counts (`(int8)spec[13 + division * 6]`).
    Division {
        /// The team file.
        file: u8,
        /// The division.
        division: u8,
        /// Its clubs.
        teams: i16,
    },
    /// A cup's (`spec[7]` none, a cup): its team file's clubs drawn, as many as it counts
    /// (`(int8)spec[10]`).
    Cup {
        /// The team file.
        file: u8,
        /// Its clubs.
        teams: i16,
    },
    /// A tournament's (`spec[7]` none, a tournament): drawn as a cup's (`(int8)spec[15]`).
    Tournament {
        /// The team file.
        file: u8,
        /// Its clubs.
        teams: i16,
    },
}

/// What the selection reads of the world: the regions' weights of a cup's and a tournament's
/// draws (`_careerRegionPickWeightsTable`, `…2`), a country's second team file
/// (`World_SecondFile`, none).
pub struct SelectionWorld<'a, S> {
    /// A cup's regions' weights.
    pub cup_weights: &'a [u8; WEIGHTS],
    /// A tournament's.
    pub tournament_weights: &'a [u8; WEIGHTS],
    /// A country's second team file.
    pub second_file: S,
}

/// The session the selection is made in: the game, whether the career is loaded
/// (`_careerLoadedFlag`), whether an automatic advance runs (`_careerAutoAdvanceInProgress`,
/// the cache's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selecting {
    /// The game.
    pub game: Game,
    /// Whether the career is loaded.
    pub loaded: bool,
    /// Whether an automatic advance runs.
    pub auto_advance: bool,
}

/// Why a competition's teams cannot be selected as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SelectionError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// A team file.
    #[error(transparent)]
    TeamFile(#[from] TeamFileError),
    /// More selected teams than the selection holds (upstream writes past it).
    #[error("more selected teams than the selection holds")]
    Full,
    /// The selected teams' records fewer than their count (upstream's buffer holds them).
    #[error("the selected teams' records fewer than their count")]
    Records,
    /// No team left to draw (upstream draws forever).
    #[error("no team left to draw")]
    NoTeams,
}

/// The number of a team's `record`.
fn number_of(record: &[u8; RECORD_LEN]) -> u16 {
    u16::from_be_bytes([record[0], record[1]])
}

/// Whether the career's cache holds team `team` (`findTeamInCache`).
fn cached(state: &CareerState, team: u16, selecting: Selecting) -> bool {
    state.cached_team(team, selecting.auto_advance).is_some()
}

/// `record` put among the selected teams (`appendTeamToSelection`): the computer's to play.
fn append(state: &mut CareerState, record: &[u8; RECORD_LEN]) -> Result<(), SelectionError> {
    let count = usize::from(state.scalars.num_selected_teams_inner);
    if count >= SELECTED_TEAMS {
        return Err(SelectionError::Full);
    }
    let mut copy = *record;
    copy[CONTROLS_AT] = COMPUTER;
    let selected = &mut state.teams.selected;
    match selected.len().cmp(&count) {
        std::cmp::Ordering::Greater => selected[count] = copy,
        std::cmp::Ordering::Equal => selected.push(copy),
        std::cmp::Ordering::Less => return Err(SelectionError::Records),
    }
    state.scalars.num_selected_teams_inner += 1;
    Ok(())
}

/// The team file loaded's records.
fn file_records(state: &CareerState) -> Shared<Vec<[u8; RECORD_LEN]>> {
    state
        .teams
        .file
        .as_ref()
        .map(|file| file.records.clone())
        .unwrap_or_default()
}

/// A competition's teams selected (`Career_InitCompetitionTeamSelection_Dispatch`): its
/// spec's ([`Spec`]), the teams' numbers in the competition's order.
///
/// # Errors
///
/// Upstream's halts and [`SelectionError`]'s refusals: the state is left part changed, as
/// upstream's halts leave it.
pub fn select_teams<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    (reader, world): (&TeamReader<'_, F>, &SelectionWorld<'_, S>),
    spec: Spec<'_>,
    selecting: Selecting,
    rng: &mut Rng,
) -> Result<Vec<u16>, SelectionError> {
    match spec {
        Spec::Listed(teams) | Spec::WorldCup { clubs: teams, .. } => {
            listed(state, reader, teams, selecting)
        }
        Spec::Division {
            file,
            division,
            teams,
        } => division_teams(state, (reader, world), (file, division, teams), selecting),
        Spec::Cup { file, teams } => drawn(
            state,
            (reader, world.cup_weights),
            (file, teams),
            (selecting, true),
            rng,
        ),
        Spec::Tournament { file, teams } => drawn(
            state,
            (reader, world.tournament_weights),
            (file, teams),
            (selecting, false),
            rng,
        ),
    }
}

/// A record's listed teams selected (`AppendTeamsToSelectionFromTmdOrTeamFile`): 64 at most;
/// those the cache holds left; of the others, from the first, the transfer market's record when
/// it holds one, else its team file loaded and each other of the file not yet done its record
/// (none when the file holds none); the numbers as listed.
fn listed<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    teams: &[u16],
    selecting: Selecting,
) -> Result<Vec<u16>, SelectionError> {
    let teams = &teams[..teams.len().min(MOST_LISTED)];
    let mut done: Vec<bool> = teams
        .iter()
        .map(|&team| cached(state, team, selecting))
        .collect();
    while let Some(first) = done.iter().position(|&done| !done) {
        let team = teams[first];
        let counted = usize::from(state.scalars.tmd_team_count);
        if let Some(record) = state
            .teams
            .tmd
            .iter()
            .take(counted)
            .find(|record| number_of(record) == team)
            .copied()
        {
            append(state, &record)?;
            done[first] = true;
            continue;
        }
        let [file, _] = team.to_be_bytes();
        load_team_file(state, reader, file)?;
        let records = file_records(state);
        for (at, &other) in teams.iter().enumerate() {
            if done[at] || other.to_be_bytes()[0] != file {
                continue;
            }
            if let Some(record) = records.iter().find(|record| number_of(record) == other) {
                append(state, record)?;
            }
            done[at] = true;
        }
    }
    Ok(teams.to_vec())
}

/// The loaded team file's clubs of `division` (`fillLeagueTeamsOfLoadedFile`): each one's
/// number, its record selected unless the cache holds it.
fn division_of_loaded(
    state: &mut CareerState,
    division: u8,
    selecting: Selecting,
) -> Result<Vec<u16>, SelectionError> {
    let mut numbers = Vec::new();
    for &record in &file_records(state) {
        if record[LEAGUE_AT] != division {
            continue;
        }
        let team = number_of(&record);
        numbers.push(team);
        if !cached(state, team, selecting) {
            append(state, &record)?;
        }
    }
    Ok(numbers)
}

/// A league's division's clubs (`fillLeagueTeamSelectionFromFile`): its team file loaded; its
/// clubs of the division counted, the country's second file's as well when they fall short (the
/// first loaded again after); another count than the division's halts; each club's number, its
/// record selected unless the cache holds it.
fn division_teams<F: TeamFiles, S: Fn(u8) -> Option<u8>>(
    state: &mut CareerState,
    (reader, world): (&TeamReader<'_, F>, &SelectionWorld<'_, S>),
    (file, division, teams): (u8, u8, i16),
    selecting: Selecting,
) -> Result<Vec<u16>, SelectionError> {
    load_team_file(state, reader, file)?;
    let counted = |state: &CareerState| {
        let count = file_records(state)
            .iter()
            .filter(|record| record[LEAGUE_AT] == division)
            .count();
        i16::try_from(count).unwrap_or(i16::MAX)
    };
    let mut actual = counted(state);
    if let Some(second) = (world.second_file)(file).filter(|_| actual < teams) {
        let mut numbers = division_of_loaded(state, division, selecting)?;
        load_team_file(state, reader, second)?;
        numbers.extend(division_of_loaded(state, division, selecting)?);
        actual = i16::try_from(numbers.len()).unwrap_or(i16::MAX);
        load_team_file(state, reader, file)?;
        if actual == teams {
            return Ok(numbers);
        }
    }
    if actual != teams {
        return Err(SelectionError::Halt(DIVISION_COUNT));
    }
    division_of_loaded(state, division, selecting)
}

/// A draw below `count` (`(Rand2() × count) >> 8`).
fn draw(rng: &mut Rng, count: usize) -> usize {
    let count = u32::try_from(count).expect("few teams");
    usize::try_from((u32::from(rng.rand2()) * count) >> DRAW_SHIFT).expect("a draw")
}

/// A cup's or a tournament's clubs drawn (`fillCupTeamSelectionFromFile`,
/// `fillTournamentTeamSelectionFromFile`): its team file loaded; the career club first in a
/// career not loaded; in a season, a thousand and one draws among the selected teams (not one of
/// controls 1) not listed yet; a cup of more than 32 every selected team not listed;
/// then a cup's rounds of region picks (two from 32, three from 64: a thousand and one tries each,
/// region by the round's), and the weighted picks until it holds its teams (a region by a draw of
/// its weights, a club of the file by another, of the region and not listed yet), each club's
/// record selected unless the cache holds it.
fn drawn<F: TeamFiles>(
    state: &mut CareerState,
    (reader, weights): (&TeamReader<'_, F>, &[u8; WEIGHTS]),
    (file, teams): (u8, i16),
    (selecting, cup): (Selecting, bool),
    rng: &mut Rng,
) -> Result<Vec<u16>, SelectionError> {
    let mut remaining = teams;
    let initial = teams.cast_unsigned();
    let mut numbers = Vec::new();
    load_team_file(state, reader, file)?;
    if !selecting.loaded && matches!(selecting.game, Game::Career) {
        numbers.push(state.scalars.sel_team_number);
        remaining -= 1;
        if remaining == 0 {
            return Ok(numbers);
        }
    }
    let selected = usize::from(state.scalars.num_selected_teams_inner);
    if matches!(selecting.game, Game::Season) && selected != 0 {
        for _ in 0..=TRIES {
            let at = draw(rng, selected);
            let record = *state
                .teams
                .selected
                .get(at)
                .ok_or(SelectionError::Records)?;
            if record[CONTROLS_AT] == COMPUTER {
                continue;
            }
            let team = number_of(&record);
            if numbers.contains(&team) {
                continue;
            }
            numbers.push(team);
            remaining -= 1;
            if remaining == 0 {
                return Ok(numbers);
            }
        }
    }
    if cup {
        if initial > ALL_SELECTED && selected != 0 {
            let records = state
                .teams
                .selected
                .get(..selected)
                .ok_or(SelectionError::Records)?;
            for record in records {
                let team = number_of(record);
                if numbers.contains(&team) {
                    continue;
                }
                numbers.push(team);
                remaining -= 1;
                if remaining == 0 {
                    return Ok(numbers);
                }
            }
        }
        let rounds = if initial >= THREE_ROUNDS {
            THREE
        } else if initial >= ALL_SELECTED {
            TWO
        } else {
            0
        };
        for round in 0..rounds {
            for _ in 0..=TRIES {
                if remaining == 0 {
                    return Ok(numbers);
                }
                let region = round.to_le_bytes()[0];
                pick(
                    state,
                    (&mut numbers, &mut remaining),
                    region,
                    selecting,
                    rng,
                )?;
            }
        }
    }
    let regions: Vec<u8> = weights.to_vec();
    while remaining > 0 {
        let records = file_records(state);
        if !records.iter().any(|record| {
            regions.contains(&record[LEAGUE_AT]) && !numbers.contains(&number_of(record))
        }) {
            return Err(SelectionError::NoTeams);
        }
        let region = weights[usize::from(rng.rand2() & WEIGHT_MASK)];
        pick(
            state,
            (&mut numbers, &mut remaining),
            region,
            selecting,
            rng,
        )?;
    }
    Ok(numbers)
}

/// A club of the loaded file drawn for `region` (`tryAddRandomTeamByRegion_Cup`, the tournament's
/// inline one): when of the region and not listed yet, listed, its record selected unless the
/// cache holds it.
fn pick(
    state: &mut CareerState,
    (numbers, remaining): (&mut Vec<u16>, &mut i16),
    region: u8,
    selecting: Selecting,
    rng: &mut Rng,
) -> Result<(), SelectionError> {
    let records = file_records(state);
    let at = draw(rng, records.len());
    let Some(record) = records.get(at) else {
        return Err(SelectionError::NoTeams);
    };
    if record[LEAGUE_AT] != region {
        return Ok(());
    }
    let team = number_of(record);
    if numbers.contains(&team) {
        return Ok(());
    }
    numbers.push(team);
    *remaining -= 1;
    if cached(state, team, selecting) {
        return Ok(());
    }
    append(state, record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::{career, fixed, numbering};
    use crate::state::HeldTeam;
    use openswos_competition::team_pool::TeamPools;
    use openswos_world::fixture::national_cup;

    /// Whether `held` is a selected team's place.
    fn is_selected(held: Option<HeldTeam>) -> bool {
        matches!(held, Some(HeldTeam::Selected(_)))
    }

    /// The tests' team file and another.
    const FILE: u8 = 0x0E;

    /// See [`FILE`].
    const SECOND: u8 = 0x2A;

    /// A team of `file`'s `ordinal` in `league`.
    fn team(file: u8, ordinal: u8, league: u8) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[0] = file;
        record[1] = ordinal;
        record[LEAGUE_AT] = league;
        record
    }

    /// A world of the tests' files, amending none.
    struct Files(Vec<(u8, Vec<[u8; RECORD_LEN]>)>);

    impl TeamFiles for Files {
        fn records(&self, number: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            self.0
                .iter()
                .find(|(file, _)| *file == number)
                .map(|(_, records)| records.clone())
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// The tests' files: 6 clubs of division 0 and 4 of division 1, the second file's 2 of
    /// division 1.
    fn files() -> Files {
        let first = (0..10)
            .map(|at| team(FILE, at, u8::from(at >= 6)))
            .collect();
        let second = (0..2).map(|at| team(SECOND, at, 1)).collect();
        Files(vec![(FILE, first), (SECOND, second)])
    }

    /// The tests' weights: all region 0.
    const WEIGHTS_0: [u8; WEIGHTS] = [0; WEIGHTS];

    /// `f` with a reader of `files`, a world of `second`.
    fn with<T>(
        second: Option<u8>,
        f: impl FnOnce(&TeamReader<'_, Files>, &SelectionWorld<'_, Box<dyn Fn(u8) -> Option<u8>>>) -> T,
    ) -> T {
        let numbering = numbering(false);
        let files = files();
        let reader = TeamReader {
            files: &files,
            numbering: &numbering,
            game: Game::Career,
            auto_advance: false,
        };
        let world = SelectionWorld {
            cup_weights: &WEIGHTS_0,
            tournament_weights: &WEIGHTS_0,
            second_file: Box::new(move |_| second) as Box<dyn Fn(u8) -> Option<u8>>,
        };
        f(&reader, &world)
    }

    /// The tests' career: none selected, the club none of the files'.
    fn state() -> CareerState {
        let mut state = career();
        state.teams.selected.clear();
        state.scalars.num_selected_teams_inner = 0;
        state.scalars.tmd_team_count = 0;
        state
    }

    /// A loaded career's selection.
    const LOADED: Selecting = Selecting {
        game: Game::Career,
        loaded: true,
        auto_advance: false,
    };

    #[test]
    fn a_division_s_clubs_are_its_file_s_selected() {
        with(None, |reader, world| {
            let mut state = state();
            let spec = Spec::Division {
                file: FILE,
                division: 1,
                teams: 4,
            };
            let numbers = select_teams(&mut state, (reader, world), spec, LOADED, &mut fixed(0))
                .expect("selected");
            assert_eq!(numbers, [0x0E06, 0x0E07, 0x0E08, 0x0E09]);
            assert_eq!(state.scalars.num_selected_teams_inner, 4);
            assert_eq!(state.teams.selected[0][CONTROLS_AT], COMPUTER);
            // Another count than its file's: halts.
            let mut other = self::state();
            let wrong = Spec::Division {
                file: FILE,
                division: 1,
                teams: 5,
            };
            let halted = select_teams(&mut other, (reader, world), wrong, LOADED, &mut fixed(0));
            assert_eq!(halted, Err(SelectionError::Halt(DIVISION_COUNT)));
        });
        // Short: the second file's too.
        with(Some(SECOND), |reader, world| {
            let mut state = state();
            let spec = Spec::Division {
                file: FILE,
                division: 1,
                teams: 6,
            };
            let numbers = select_teams(&mut state, (reader, world), spec, LOADED, &mut fixed(0))
                .expect("selected");
            assert_eq!(numbers.len(), 6);
            assert_eq!(numbers[4..], [0x2A00, 0x2A01]);
            assert_eq!(
                state.teams.file.as_ref().map(|file| file.number),
                Some(FILE)
            );
        });
    }

    #[test]
    fn listed_teams_are_found_in_the_market_or_their_files() {
        with(None, |reader, world| {
            let mut state = state();
            // One in the transfer market, one in the file, one the file holds none of, one
            // cached (the club).
            state.teams.tmd = vec![team(SECOND, 9, 0)].into();
            state.scalars.tmd_team_count = 1;
            let club = state.scalars.sel_team_number;
            let teams = [0x2A09, 0x0E02, 0x0E20, club];
            let numbers = select_teams(
                &mut state,
                (reader, world),
                Spec::Listed(&teams),
                LOADED,
                &mut fixed(0),
            )
            .expect("selected");
            assert_eq!(numbers, teams);
            let selected: Vec<u16> = state.teams.selected.iter().map(number_of).collect();
            assert_eq!(selected, [0x2A09, 0x0E02]);
            assert!(is_selected(state.cached_team(0x0E02, false)));
        });
    }

    #[test]
    fn a_world_s_cup_s_clubs_are_selected_as_listed_ones() {
        with(None, |reader, world| {
            let teams = [0x0E02, 0x0E20];
            let cup = national_cup(2, 4);
            let mut listed = state();
            let mut entered = state();
            let as_listed = select_teams(
                &mut listed,
                (reader, world),
                Spec::Listed(&teams),
                LOADED,
                &mut fixed(0),
            )
            .expect("selected");
            let as_entered = select_teams(
                &mut entered,
                (reader, world),
                Spec::WorldCup {
                    clubs: &teams,
                    cup: &cup,
                },
                LOADED,
                &mut fixed(0),
            )
            .expect("selected");
            assert_eq!(
                as_entered, as_listed,
                "its clubs only: the bracket padded later"
            );
            assert_eq!(entered, listed);
        });
    }

    #[test]
    fn a_cup_s_clubs_are_drawn_region_by_region() {
        with(None, |reader, world| {
            let mut state = state();
            let spec = Spec::Cup {
                file: FILE,
                teams: 3,
            };
            let numbers = select_teams(
                &mut state,
                (reader, world),
                spec,
                LOADED,
                &mut Rng::default(),
            )
            .expect("selected");
            assert_eq!(numbers.len(), 3);
            assert!(numbers.iter().all(|&team| team < 0x0E06), "{numbers:x?}");
            // The career club first in a career not loaded.
            let mut unloaded = self::state();
            let first = Selecting {
                loaded: false,
                ..LOADED
            };
            let club = unloaded.scalars.sel_team_number;
            let drawn = select_teams(
                &mut unloaded,
                (reader, world),
                spec,
                first,
                &mut Rng::default(),
            )
            .expect("selected");
            assert_eq!(drawn[0], club);
            // More than the region holds: refused.
            let many = Spec::Tournament {
                file: FILE,
                teams: 7,
            };
            let refused = select_teams(
                &mut self::state(),
                (reader, world),
                many,
                LOADED,
                &mut Rng::default(),
            );
            assert_eq!(refused, Err(SelectionError::NoTeams));
        });
    }

    #[test]
    fn the_selection_holds_its_records_to_its_size() {
        let mut state = state();
        state.scalars.num_selected_teams_inner = u16::try_from(SELECTED_TEAMS).expect("160");
        assert_eq!(
            append(&mut state, &team(FILE, 0, 0)),
            Err(SelectionError::Full)
        );
        state.scalars.num_selected_teams_inner = 2;
        assert_eq!(
            append(&mut state, &team(FILE, 0, 0)),
            Err(SelectionError::Records)
        );
    }
}
