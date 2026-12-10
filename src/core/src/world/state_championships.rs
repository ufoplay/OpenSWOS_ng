//! A world's state championships (`rules/state_championships.json`, optional), checked as
//! upstream's season end and the career club's contest read them (src/states.c,
//! src/state_sim.c, src/state_pool.c): no more states than its tables keep, a state of no more
//! clubs than a simulation's, its groups, matches, places and codes within them, its table no
//! longer than upstream copies, its pools' identities within the pools' map.

use openswos_world_rules_resource::{
    ContestDraw, DrawKind, Relegation, SimulatedStage, State, StateChampionships, StateContest,
    StateCountry, StatePoolFile, StateSimulation,
};

use super::competitions::{Resolver, TournamentRef};
use super::rules::at;
use crate::validation::{Field, Problem, Problems, StateLimit};

/// The states a country's season end keeps (include/state_sim.h `STATE_SIM_STATES`).
pub(crate) const STATES: usize = 13;

/// A simulated state's clubs at most (`STATE_SIM_CLUBS`, state_sim.c `MAXN`).
pub(crate) const CLUBS: usize = 16;

/// The bytes of the simulation table upstream copies at most (src/states.c `s_tab`).
pub(crate) const SIMULATION_BYTES: usize = 4096;

/// The pools' identities (include/state_pool.h `STATE_POOL_MAP`).
pub(crate) const POOL_MAP: usize = 640;

/// The identities a pool file's slots reach from its first: a team word's ordinal byte's.
const FILE_SLOTS: usize = 256;

/// A contest's stages (`WorldStateContest.stage`).
const CONTEST_STAGES: std::ops::RangeInclusive<usize> = 1..=5;

/// A contest's clubs at most (its record's `teamSeedList`).
const CONTEST_CLUBS: usize = 32;

/// A fixed draw's list at most (src/states.c `States_KnockoutStart`'s `t[32]`).
const DRAW_CLUBS: usize = 32;

/// The round's list and its ties' winners a pairs' draw reads (`s_sb[48]`): a code below the
/// byes reads past the 16 of the list.
const PAIRS_ROOM: usize = 48;

/// See [`PAIRS_ROOM`]: where its ties' winners start.
const PAIRS_WINNERS: usize = 16;

/// A contest's calendar's matches at most (`LEAGUE_PHASE_MATCHES`: the rows of a league
/// phase's matches it is written in; upstream's `States_StageStart` leaves a longer one
/// unwritten, which `States_Pair` then reads past).
const MATCHES: usize = 144;

/// The merit order's places a merit draw reads (`s_merit[64]`).
const MERIT_ROOM: usize = 64;

/// A simulation table's bytes before its states: their count.
const TABLE_HEADER: usize = 1;

/// A simulated state's bytes before its clubs: its key, clubs, groups, size, relegated,
/// qualifiers.
const STATE_HEADER: usize = 7;

/// A simulated state's club's bytes: its word and strength.
const CLUB_BYTES: usize = 4;

/// The bytes of a simulated state's matches' count, and of its later stages' count.
const COUNTS: usize = 3;

/// A relegation phase's bytes past its type and lists: of ties, their legs and count; of a
/// group, its meetings, members' and candidates' counts, bonus, extra place and strength; of
/// a play-off, its places and gap.
const TIES_BYTES: usize = 2;

/// See [`TIES_BYTES`].
const GROUP_BYTES: usize = 6;

/// See [`TIES_BYTES`].
const PLAY_OFF_BYTES: usize = 3;

/// A later stage's bytes past its codes: of a group stage, its kind, groups, size, meetings,
/// cross and clubs; of a round, its kind, clubs, byes, legs and mode.
const GROUP_STAGE_BYTES: usize = 6;

/// See [`GROUP_STAGE_BYTES`].
const ROUND_BYTES: usize = 5;

/// The world's state championships, checked: none for none, the file's own when valid.
pub(crate) fn state_championships(
    file: Option<&StateChampionships>,
    resolver: &mut Resolver<'_>,
) -> Option<Option<(StateChampionships, StateContests)>> {
    let Some(file) = file else {
        return Some(None);
    };
    let template = resolver.tournament(&file.template, || {
        at::<StateChampionships>(&Field::key("template"))
    });
    let valid = countries(file, resolver.problems);
    let contests = StateContests {
        comp_id: file.comp_id,
        template: template?,
    };
    valid.then(|| Some((file.clone(), contests)))
}

/// Whether each of `file`'s countries is within upstream's tables, each one that is not a
/// problem.
fn countries(file: &StateChampionships, problems: &mut Problems) -> bool {
    let mut valid = true;
    for (index, country) in file.countries.iter().enumerate() {
        if let Err((field, limit)) = state_country(&Field::key("countries").index(index), country) {
            problems.push(
                at::<StateChampionships>(&field),
                Problem::StateChampionship(limit),
            );
            valid = false;
        }
    }
    valid
}

/// A world's state contests' record (`rules/state_championships.json`): their competition id
/// and the tournament whose record each one's is written over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateContests {
    /// The competition id (upstream `COMPID_stateContest`).
    pub comp_id: u8,
    /// The tournament whose record a contest's is written over (upstream `_euroCup`).
    pub template: TournamentRef,
}

/// A country's limit broken, where, if any.
type Checked = Result<(), (Field, StateLimit)>;

/// A country's states and pools within upstream's tables, `field` its place.
fn state_country(field: &Field, country: &StateCountry) -> Checked {
    let states = field.then("states");
    if country.states.len() > STATES {
        return Err((states, StateLimit::States(country.states.len())));
    }
    let bytes = TABLE_HEADER
        + country
            .states
            .iter()
            .map(|state| simulation_bytes(&state.simulation))
            .sum::<usize>();
    if bytes > SIMULATION_BYTES {
        return Err((states, StateLimit::Table(bytes)));
    }
    for (index, state) in country.states.iter().enumerate() {
        check_state(&states.index(index), state)?;
    }
    let files = field.then("pool_files");
    if country.pool_files.is_empty() {
        return Err((files, StateLimit::NoPoolFile));
    }
    for (index, file) in country.pool_files.iter().enumerate() {
        pool_file(&files.index(index), file)?;
    }
    Ok(())
}

/// A state's simulation and contest, `field` its place.
fn check_state(field: &Field, state: &State) -> Checked {
    simulation(&field.then("simulation"), &state.simulation)?;
    contest(&field.then("contest"), &state.contest)
}

/// A simulated state: its clubs a simulation's, its groups holding them, its matches, places
/// and stages within them; `field` its place.
fn simulation(field: &Field, simulation: &StateSimulation) -> Checked {
    let clubs = simulation.clubs.len();
    if !(1..=CLUBS).contains(&clubs) {
        return Err((field.then("clubs"), StateLimit::Clubs(clubs)));
    }
    if !grouped(clubs, simulation.groups, simulation.group_size) {
        return Err((field.then("groups"), StateLimit::Groups));
    }
    if simulation
        .matches
        .iter()
        .flatten()
        .any(|&club| usize::from(club) >= clubs)
    {
        return Err((field.then("matches"), StateLimit::Match));
    }
    if !relegation(&simulation.relegation, clubs) {
        return Err((field.then("relegation"), StateLimit::Places));
    }
    for (index, stage) in simulation.knockouts.iter().enumerate() {
        if !later_stage(stage) {
            return Err((field.then("knockouts").index(index), StateLimit::Stage));
        }
    }
    Ok(())
}

/// Whether `clubs` in their list's order fall in `groups` groups of `size` (0: all in one).
fn grouped(clubs: usize, groups: u8, size: u8) -> bool {
    groups != 0
        && (size == 0 || (clubs.saturating_sub(1)) / usize::from(size) < usize::from(groups))
}

/// Whether a relegation phase's places fall within `clubs` and its group within a
/// simulation's.
fn relegation(relegation: &Relegation, clubs: usize) -> bool {
    match relegation {
        Relegation::Bottom | Relegation::Ties { .. } => true,
        Relegation::Group { members, .. } => members.len() <= CLUBS,
        Relegation::PlayOff { first, second, .. } => {
            let (first, second) = (usize::from(*first), usize::from(*second));
            first <= clubs && second <= clubs && (first == 0 || second != 0)
        }
    }
}

/// Whether a later stage's list is a simulation's, its groups holding it and its byes within
/// it.
fn later_stage(stage: &SimulatedStage) -> bool {
    match stage {
        SimulatedStage::Groups {
            groups,
            size,
            codes,
            ..
        } => codes.len() <= CLUBS && grouped(codes.len(), *groups, (*size).max(1)),
        SimulatedStage::Round { byes, codes, .. } => {
            codes.len() <= CLUBS && usize::from(*byes) <= codes.len()
        }
    }
}

/// A contest: 1 to 5 stages, its clubs a record's, its calendar's and draws' within them;
/// `field` its place.
fn contest(field: &Field, contest: &StateContest) -> Checked {
    if !CONTEST_STAGES.contains(&contest.stages.len()) {
        return Err((
            field.then("stages"),
            StateLimit::Stages(contest.stages.len()),
        ));
    }
    let clubs = contest.teams.len();
    if !(1..=CONTEST_CLUBS).contains(&clubs) {
        return Err((field.then("teams"), StateLimit::ContestClubs(clubs)));
    }
    if let Some(calendar) = &contest.calendar {
        if calendar.matches.len() > MATCHES {
            return Err((
                field.then("calendar"),
                StateLimit::Calendar(calendar.matches.len()),
            ));
        }
        if calendar
            .matches
            .iter()
            .flatten()
            .any(|&club| usize::from(club) >= clubs)
        {
            return Err((field.then("calendar"), StateLimit::Match));
        }
    }
    for (index, draw) in contest.draws.iter().enumerate() {
        if !fixed_draw(draw) {
            return Err((field.then("draws").index(index), StateLimit::Draw));
        }
    }
    Ok(())
}

/// Whether a fixed draw's list and codes fall within what its draw reads.
fn fixed_draw(draw: &ContestDraw) -> bool {
    let byes = usize::from(draw.byes);
    draw.codes.len() <= DRAW_CLUBS
        && draw.codes.iter().all(|&code| {
            let code = usize::from(code);
            match draw.kind {
                DrawKind::Pairs if code < byes => PAIRS_WINNERS + code < PAIRS_ROOM,
                DrawKind::Pairs => code + byes < PAIRS_ROOM,
                DrawKind::Merit => code < MERIT_ROOM,
                DrawKind::Labels(groups) => groups != 0 && groups != u8::MAX,
            }
        })
}

/// A pool file that runs: its slots' identities within the pools' map; `field` its place.
fn pool_file(field: &Field, file: &StatePoolFile) -> Checked {
    if file.runs && usize::from(file.map_at) + FILE_SLOTS > POOL_MAP {
        return Err((field.then("map_at"), StateLimit::PoolMap));
    }
    Ok(())
}

/// A simulated state's bytes in the Mod's table.
fn simulation_bytes(simulation: &StateSimulation) -> usize {
    let relegation = match &simulation.relegation {
        Relegation::Bottom => 0,
        Relegation::Ties { ties, .. } => TIES_BYTES + 2 * ties.len(),
        Relegation::Group {
            members, bonus_to, ..
        } => GROUP_BYTES + members.len() + bonus_to.len(),
        Relegation::PlayOff { .. } => PLAY_OFF_BYTES,
    };
    let stages: usize = simulation
        .knockouts
        .iter()
        .map(|stage| match stage {
            SimulatedStage::Groups { codes, .. } => GROUP_STAGE_BYTES + codes.len(),
            SimulatedStage::Round { codes, .. } => ROUND_BYTES + codes.len(),
        })
        .sum();
    STATE_HEADER
        + CLUB_BYTES * simulation.clubs.len()
        + COUNTS
        + 2 * simulation.matches.len()
        + 1
        + relegation
        + stages
}

#[cfg(test)]
mod tests {
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world_rules_resource::{
        ContestCalendar, ContestStage, PoolClub, RoundSides, SimulatedClub, StatePool,
    };

    use super::*;

    /// A state of `clubs` clubs in one group, a contest of them.
    fn state(clubs: u8) -> State {
        State {
            key: 0x162E,
            contest: StateContest {
                names: ["PAULISTA".to_owned(), "PAULISTA".to_owned()],
                begin_month: 0,
                end_month: 16,
                win_points: 3,
                meetings: 1,
                stages: vec![ContestStage {
                    groups: 1,
                    clubs,
                    qualifiers: 2,
                    round: 0,
                }],
                teams: (0..u16::from(clubs)).collect(),
                calendar: None,
                draws: Vec::new(),
            },
            simulation: StateSimulation {
                groups: 1,
                group_size: clubs,
                relegated: 1,
                qualifiers: 2,
                clubs: vec![
                    SimulatedClub {
                        word: 0x162E,
                        strength: 100
                    };
                    usize::from(clubs)
                ],
                matches: vec![[0, 1]],
                relegation: Relegation::Bottom,
                knockouts: vec![SimulatedStage::Round {
                    byes: 0,
                    legs: 1,
                    sides: RoundSides::Labels,
                    host: false,
                    codes: vec![0, 1],
                }],
            },
        }
    }

    /// A country of `states`, one running pool file of a state's pool.
    fn country(states: Vec<State>) -> StateChampionships {
        StateChampionships {
            comp_id: 247,
            template: SymbolId("_euroCup".to_owned()),
            countries: vec![StateCountry {
                country: 46,
                states_file: 254,
                first_state: 40,
                states,
                pool_files: vec![StatePoolFile {
                    runs: true,
                    file: 254,
                    map_at: 0,
                    map_len: 119,
                    spares: vec![106],
                    pools: vec![StatePool::State {
                        key: 0x162E,
                        relegated: 1,
                        slots: Vec::new(),
                        entries: vec![0x162E],
                        clubs: vec![PoolClub {
                            club: 0,
                            strength: 100,
                        }],
                    }],
                }],
            }],
        }
    }

    /// The problems of `file`, none when it is the world's own.
    fn problems(file: &StateChampionships) -> Vec<Problem> {
        let mut problems = Problems::default();
        let checked = countries(file, &mut problems).then_some(());
        match problems.finish(checked) {
            Ok(()) => Vec::new(),
            Err(invalid) => invalid.0.into_iter().map(|error| error.problem).collect(),
        }
    }

    /// `file` with its only state changed by `change`.
    fn changed(change: impl FnOnce(&mut State)) -> StateChampionships {
        let mut file = country(vec![state(4)]);
        change(&mut file.countries[0].states[0]);
        file
    }

    #[test]
    fn a_valid_countrys_states_are_no_problem() {
        assert_eq!(problems(&country(vec![state(4), state(16)])), []);
    }

    #[test]
    fn a_country_keeps_13_states_of_16_clubs() {
        assert_eq!(
            problems(&country(vec![state(4); STATES + 1])),
            [Problem::StateChampionship(StateLimit::States(STATES + 1))]
        );
        let mut seventeen = state(16);
        seventeen
            .simulation
            .clubs
            .push(seventeen.simulation.clubs[0]);
        seventeen.simulation.group_size = 0;
        assert_eq!(
            problems(&country(vec![seventeen])),
            [Problem::StateChampionship(StateLimit::Clubs(CLUBS + 1))]
        );
    }

    #[test]
    fn a_state_s_groups_hold_its_clubs_and_its_matches_and_places_are_within_them() {
        let limit = |change: fn(&mut State)| problems(&changed(change));
        assert_eq!(
            limit(|state| state.simulation.group_size = 1),
            [Problem::StateChampionship(StateLimit::Groups)]
        );
        assert_eq!(
            limit(|state| state.simulation.groups = 0),
            [Problem::StateChampionship(StateLimit::Groups)]
        );
        assert_eq!(limit(|state| state.simulation.group_size = 0), []);
        assert_eq!(
            limit(|state| state.simulation.matches = vec![[0, 4]]),
            [Problem::StateChampionship(StateLimit::Match)]
        );
        assert_eq!(
            limit(|state| {
                state.simulation.relegation = Relegation::PlayOff {
                    first: 5,
                    second: 4,
                    gap: 6,
                };
            }),
            [Problem::StateChampionship(StateLimit::Places)]
        );
        assert_eq!(
            limit(|state| {
                state.simulation.relegation = Relegation::PlayOff {
                    first: 3,
                    second: 0,
                    gap: 6,
                };
            }),
            [Problem::StateChampionship(StateLimit::Places)]
        );
        assert_eq!(
            limit(|state| {
                state.simulation.knockouts = vec![SimulatedStage::Round {
                    byes: 3,
                    legs: 1,
                    sides: RoundSides::Winners,
                    host: false,
                    codes: vec![0, 1],
                }];
            }),
            [Problem::StateChampionship(StateLimit::Stage)]
        );
    }

    #[test]
    fn a_contest_s_stages_clubs_and_draws_are_its_record_s() {
        let limit = |change: fn(&mut State)| problems(&changed(change));
        assert_eq!(
            limit(|state| state.contest.stages.clear()),
            [Problem::StateChampionship(StateLimit::Stages(0))]
        );
        assert_eq!(
            limit(|state| state.contest.teams = (0..33).collect()),
            [Problem::StateChampionship(StateLimit::ContestClubs(33))]
        );
        assert_eq!(
            limit(|state| {
                state.contest.draws = vec![ContestDraw {
                    byes: 2,
                    kind: DrawKind::Merit,
                    size: 0,
                    host: false,
                    two_legs: false,
                    codes: vec![64],
                }];
            }),
            [Problem::StateChampionship(StateLimit::Draw)]
        );
        let labels = |groups: u8| {
            problems(&changed(|state| {
                state.contest.draws = vec![ContestDraw {
                    byes: 0,
                    kind: DrawKind::Labels(groups),
                    size: 1,
                    host: false,
                    two_legs: false,
                    codes: vec![0, 1],
                }];
            }))
        };
        assert_eq!(labels(2), []);
        assert_eq!(labels(0), [Problem::StateChampionship(StateLimit::Draw)]);
        assert_eq!(
            labels(u8::MAX),
            [Problem::StateChampionship(StateLimit::Draw)]
        );
    }

    #[test]
    fn a_contest_s_calendar_is_within_a_league_phase_s_matches() {
        let calendar = |matches: Vec<[u8; 2]>| {
            problems(&changed(|state| {
                state.contest.calendar = Some(ContestCalendar { days: 1, matches });
            }))
        };
        assert_eq!(calendar(vec![[0, 1]; 144]), []);
        assert_eq!(
            calendar(vec![[0, 1]; 145]),
            [Problem::StateChampionship(StateLimit::Calendar(145))]
        );
        assert_eq!(
            calendar(vec![[0, 4]]),
            [Problem::StateChampionship(StateLimit::Match)]
        );
    }

    #[test]
    fn a_running_pool_file_s_slots_stay_within_the_pools_map() {
        let mut file = country(vec![state(4)]);
        file.countries[0].pool_files[0].map_at = 385;
        assert_eq!(
            problems(&file),
            [Problem::StateChampionship(StateLimit::PoolMap)]
        );
        file.countries[0].pool_files[0].runs = false;
        assert_eq!(problems(&file), []);
        file.countries[0].pool_files.clear();
        assert_eq!(
            problems(&file),
            [Problem::StateChampionship(StateLimit::NoPoolFile)]
        );
    }

    #[test]
    fn a_table_is_counted_in_the_mod_s_bytes() {
        // 7 + 4 × 4 + 3 + 2 + 1 + 5 + 2.
        assert_eq!(simulation_bytes(&state(4).simulation), 36);
    }
}
