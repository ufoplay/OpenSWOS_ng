//! The career club's own state contest over its world's template (upstream src/states.c's
//! `make_contest`, `States_SlotContest`): its record
//! ([`StatesState::contest_record`]) written over the league cup's slot's template's.

use openswos_world_rules_resource::StateCountry;

use super::tournament::WorldTournament;
use crate::World;
use openswos_competition::slot::HeldNames;
use openswos_competition::states::StatesState;
use openswos_competition::tournament::{RecordError, SeedRoom, TournamentRecord};

/// The career club's state contest for the league cup's slot: its tournament, its clubs as
/// listed, and what its template's header says of them (their team file; whether listed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestSlot {
    /// Its tournament.
    pub tournament: WorldTournament,
    /// Its clubs, as many as its first stage counts.
    pub teams: Vec<u16>,
    /// Its template's team file (`teamNumber`).
    pub file: u8,
    /// Whether its template lists its teams (`teamListOffset` not none).
    pub listed: bool,
    /// Its record's names, long and short (`make_contest`'s `name[0]`, `name[1]`).
    pub names: HeldNames,
}

impl ContestSlot {
    /// The contest of state `state` of the career's states' state `career`, its club's, for the
    /// league cup's slot in `world`: its
    /// record over the world's state contests' template, its first name, its clubs, its names;
    /// none for a world of no state contests.
    ///
    /// # Errors
    ///
    /// [`RecordError`] when the template's record is no tournament's.
    ///
    /// # Panics
    ///
    /// As [`StatesState::contest_record`].
    pub fn resolve(
        world: &World,
        career: &StatesState,
        states: &StateCountry,
        state: u8,
    ) -> Result<Option<Self>, RecordError> {
        let Some(contests) = world.state_contests() else {
            return Ok(None);
        };
        let template = world.tournament(contests.template);
        let substitutes =
            TournamentRecord::from_tournament(&template.record, &[], SeedRoom::Tournament)?
                .substitutes;
        let record = career.contest_record(states, state, (contests.comp_id, substitutes));
        let contest = &states.states[usize::from(state)].contest;
        let [name, short] = &contest.names;
        let teams = record
            .seeds
            .iter()
            .take(contest.teams.len())
            .map(|&seed| u16::from_be_bytes(seed))
            .collect();
        let header = &template.record.comp;
        Ok(Some(Self {
            tournament: WorldTournament::written_over(
                world,
                contests.template,
                record,
                (name.as_bytes(), false),
            ),
            teams,
            file: header.team_number.byte(),
            listed: header.team_list_offset.byte() != 0,
            names: HeldNames::of_pair(name, short),
        }))
    }
}

#[cfg(test)]
mod tests {
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world_rules_resource::{
        ContestStage, Relegation, SimulatedClub, State, StateChampionships, StateContest,
        StatePoolFile, StateSimulation,
    };

    use super::*;
    use crate::fixture::package;

    /// The test's country.
    const COUNTRY: u16 = 30;

    /// Its state-only clubs' file.
    const FILE: u8 = 0xC8;

    /// A club of the country, ours.
    fn club(ordinal: u16) -> u16 {
        COUNTRY << 8 | ordinal
    }

    /// The country's one state: its contest of two clubs (one state-only) in one stage.
    fn country() -> StateCountry {
        StateCountry {
            country: 30,
            states_file: FILE,
            first_state: 100,
            states: vec![State {
                key: 1,
                contest: StateContest {
                    names: ["PAULISTA A1".to_owned(), "PAULISTA".to_owned()],
                    begin_month: 1,
                    end_month: 4,
                    win_points: 3,
                    meetings: 1,
                    stages: vec![ContestStage {
                        groups: 1,
                        clubs: 2,
                        qualifiers: 1,
                        round: 0x30,
                    }],
                    teams: vec![club(3), club(101)],
                    calendar: None,
                    draws: Vec::new(),
                },
                simulation: StateSimulation {
                    groups: 1,
                    group_size: 2,
                    relegated: 0,
                    qualifiers: 0,
                    clubs: [club(3), club(101)]
                        .map(|word| SimulatedClub {
                            word,
                            strength: 100,
                        })
                        .to_vec(),
                    matches: Vec::new(),
                    relegation: Relegation::Bottom,
                    knockouts: Vec::new(),
                },
            }],
            pool_files: vec![StatePoolFile {
                runs: true,
                file: FILE,
                map_at: 0,
                map_len: 0,
                spares: Vec::new(),
                pools: Vec::new(),
            }],
        }
    }

    #[test]
    fn a_contests_slot_is_written_over_the_worlds_template() {
        let states = country();
        let career = StatesState::default();
        let mut package = package();
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(ContestSlot::resolve(&world, &career, &states, 0), Ok(None));
        package.rules.state_championships = Some(StateChampionships {
            comp_id: 247,
            template: SymbolId("_euroCup".to_owned()),
            countries: vec![states.clone()],
        });
        let world = World::from_package(&package).expect("a valid world");
        let template = world.state_contests().expect("its contests").template;
        let substitutes = TournamentRecord::from_tournament(
            &world.tournament(template).record,
            &[],
            SeedRoom::Tournament,
        )
        .expect("a tournament")
        .substitutes;
        let slot = ContestSlot::resolve(&world, &career, &states, 0)
            .expect("a tournament")
            .expect("the world's contests");
        assert_eq!(slot.teams, vec![club(3), club(101)]);
        assert_eq!(
            slot.tournament.record(),
            &career.contest_record(&states, 0, (247, substitutes))
        );
        assert!(slot.listed, "the European Cup's teams are listed");
        assert_eq!(slot.file, 0xFF, "of no file");
    }
}
