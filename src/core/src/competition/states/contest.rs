//! The career club's own state contest (upstream src/states.c's S2: `States_SlotContest`,
//! `States_RestoreContest`, `make_contest`, `entry_team`; the SWOS 96/97 Mod's statecup). The
//! state whose contest holds the career club (its clubs as the contest has them now: an entry a
//! spare took over its own) plays it in the league cup's slot, a tournament of the world's
//! state contests' id written over their template's record (its substitutes and its teams'
//! list kept): its stages, round bytes, months, a win's points, meetings, its clubs in a fixed
//! list.

use openswos_world_rules_resource::StateCountry;

use super::{ENTRIES, POOLS, StatesState, ours};
use crate::competition::running::TeamBytes;
use crate::competition::slot::HeldNames;
use crate::competition::tournament::{
    ROUND_RULES, RecordError, SEEDS, STAGES_BYTES, SeedRoom, TournamentRecord, WorldTournament,
};
use crate::world::World;

/// The bytes of a stage in a record: its teams, its groups, its teams a group.
const STAGE_BYTES: usize = 3;

/// The stages of a contest its record writes at most (`k < 5`).
const CONTEST_STAGES: usize = 5;

/// A contest's seeds order its first stage (`seedReorderFlag` 1: a fixed list).
const SEEDS_KEPT: i8 = 1;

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

impl StatesState {
    /// The state whose contest holds the career club `career_team` among `states`' (`States_SlotContest`: its
    /// clubs as the contest has them now), which it then plays; none when no state's contest
    /// holds it.
    pub fn slot_contest(&mut self, states: &StateCountry, career_team: u16) -> Option<u8> {
        let played = states.states.iter().enumerate().position(|(state, held)| {
            (0..held.contest.teams.len())
                .any(|entry| entry_team(states, &self.pools.overrides, state, entry) == career_team)
        })?;
        let played = u8::try_from(played).expect("13 states at most");
        self.played = Some(played);
        Some(played)
    }

    /// The state whose contest the career club plays, when one of `states`'
    /// (`States_RestoreContest`).
    #[must_use]
    pub fn restore_contest(&self, states: &StateCountry) -> Option<u8> {
        self.played
            .filter(|&state| usize::from(state) < states.states.len())
    }

    /// The record of state `state`'s contest (`make_contest`), of the world's state contests'
    /// id `comp_id`, its template's `substitutes`: its months, meetings, a win's points, stages
    /// and their round bytes the contest's, its seeds in order (no shuffle, no seeding, no away
    /// goals) its clubs as it has them now.
    ///
    /// # Panics
    ///
    /// When `state` is not one of `states`', or its contest has no stage (a world's check).
    #[must_use]
    pub fn contest_record(
        &self,
        states: &StateCountry,
        state: u8,
        (comp_id, substitutes): (u8, u8),
    ) -> TournamentRecord {
        let index = usize::from(state);
        let contest = &states.states[index].contest;
        let clubs = u8::try_from(contest.teams.len()).expect("32 clubs at most");
        let count = contest.stages.len();
        let mut stages = [0; STAGES_BYTES];
        for (at, stage) in contest.stages.iter().enumerate().take(CONTEST_STAGES) {
            let teams = match at.checked_sub(1) {
                None => clubs,
                Some(before) => contest.stages[before].qualifiers,
            };
            stages[STAGE_BYTES * at..STAGE_BYTES * (at + 1)].copy_from_slice(&[
                teams,
                stage.groups,
                stage.clubs,
            ]);
        }
        let last = contest.stages.last().expect("a contest's stage");
        // Faithful to the original: past its stages, the teams its last one sends through.
        stages[STAGE_BYTES * count] = last.qualifiers;
        let mut round_rules = [0; ROUND_RULES];
        for (rule, stage) in round_rules.iter_mut().zip(&contest.stages) {
            *rule = stage.round;
        }
        let seeds: Vec<TeamBytes> = (0..SEEDS)
            .map(|entry| {
                if entry < contest.teams.len() {
                    entry_team(states, &self.pools.overrides, index, entry).to_be_bytes()
                } else {
                    [0; 2]
                }
            })
            .collect();
        TournamentRecord {
            comp_id,
            begin_month: contest.begin_month.cast_signed(),
            end_month: contest.end_month.cast_signed(),
            seed_reorder: SEEDS_KEPT,
            seeding_type: 0,
            menu_state: 0,
            play_each_team: contest.meetings.cast_signed(),
            away_goals_mode: contest.win_points.cast_signed(),
            substitutes,
            stage_count: i8::try_from(count).expect("5 stages at most"),
            stages,
            round_rules,
            seeds,
        }
    }

    /// The career club's contest of state `state` for the league cup's slot in `world`: its
    /// record over the world's state contests' template, its first name, its clubs, its names;
    /// none for a world of no state contests.
    ///
    /// # Errors
    ///
    /// [`RecordError`] when the template's record is no tournament's.
    ///
    /// # Panics
    ///
    /// As [`Self::contest_record`].
    pub fn contest_slot(
        &self,
        world: &World,
        states: &StateCountry,
        state: u8,
    ) -> Result<Option<ContestSlot>, RecordError> {
        let Some(contests) = world.state_contests() else {
            return Ok(None);
        };
        let template = world.tournament(contests.template);
        let substitutes =
            TournamentRecord::from_tournament(&template.record, &[], SeedRoom::Tournament)?
                .substitutes;
        let record = self.contest_record(states, state, (contests.comp_id, substitutes));
        let contest = &states.states[usize::from(state)].contest;
        let [name, short] = &contest.names;
        let teams = record
            .seeds
            .iter()
            .take(contest.teams.len())
            .map(|&seed| u16::from_be_bytes(seed))
            .collect();
        let header = &template.record.comp;
        Ok(Some(ContestSlot {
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

/// The contest of state `state`'s club `entry` now (`entry_team`): the override of a spare that
/// came in for it (ours), else its own.
pub(super) fn entry_team(
    states: &StateCountry,
    overrides: &[[u16; ENTRIES]; POOLS],
    state: usize,
    entry: usize,
) -> u16 {
    match overrides.get(state).and_then(|row| row.get(entry)) {
        Some(&over) if over != 0 => ours(states, over),
        Some(_) | None => states.states[state].contest.teams[entry],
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

    /// Its states' file.
    const FILE: u16 = 0xC8;

    /// Its first state-only club's slot.
    const FIRST: u8 = 100;

    /// A club of the country, ours.
    fn club(ordinal: u16) -> u16 {
        COUNTRY << 8 | ordinal
    }

    /// A state of contest clubs `teams` and stages `stages` (groups, clubs, qualifiers, round).
    fn state(teams: Vec<u16>, stages: &[[u8; 4]]) -> State {
        State {
            key: 1,
            contest: StateContest {
                names: ["PAULISTA A1".to_owned(), "PAULISTA".to_owned()],
                begin_month: 1,
                end_month: 4,
                win_points: 3,
                meetings: 1,
                stages: stages
                    .iter()
                    .map(|&[groups, clubs, qualifiers, round]| ContestStage {
                        groups,
                        clubs,
                        qualifiers,
                        round,
                    })
                    .collect(),
                teams: teams.clone(),
                calendar: None,
                draws: Vec::new(),
            },
            simulation: StateSimulation {
                groups: 1,
                group_size: u8::try_from(teams.len()).expect("a few"),
                relegated: 0,
                qualifiers: 0,
                clubs: teams
                    .iter()
                    .map(|&word| SimulatedClub {
                        word,
                        strength: 100,
                    })
                    .collect(),
                matches: Vec::new(),
                relegation: Relegation::Bottom,
                knockouts: Vec::new(),
            },
        }
    }

    /// Two states: the first of 3 clubs (one state-only) in a group stage and a final, the
    /// second of 2 in one stage.
    fn country() -> StateCountry {
        StateCountry {
            country: 30,
            states_file: 0xC8,
            first_state: FIRST,
            states: vec![
                state(
                    vec![club(1), club(2), club(100)],
                    &[[1, 3, 2, 0x10], [0, 2, 1, 0x20]],
                ),
                state(vec![club(3), club(101)], &[[1, 2, 1, 0x30]]),
            ],
            pool_files: vec![StatePoolFile {
                runs: true,
                file: 0xC8,
                map_at: 0,
                map_len: 0,
                spares: Vec::new(),
                pools: Vec::new(),
            }],
        }
    }

    #[test]
    fn the_state_played_is_the_first_whose_contest_holds_the_club_now() {
        let states = country();
        let mut career = StatesState::default();
        assert_eq!(career.slot_contest(&states, club(3)), Some(1));
        assert_eq!(career.played, Some(1));
        assert_eq!(career.slot_contest(&states, club(9)), None);
        assert_eq!(career.played, Some(1), "none found: unchanged");
        // A spare (the states' file's 5th) in the first state's third entry's place.
        career.pools.overrides[0][2] = FILE | 5 << 8;
        assert_eq!(career.slot_contest(&states, club(105)), Some(0));
        assert_eq!(career.slot_contest(&states, club(100)), None);
        career.pools.overrides[1][0] = club(2).swap_bytes();
        assert_eq!(
            career.slot_contest(&states, club(2)),
            Some(0),
            "the first state's"
        );
    }

    #[test]
    fn a_loaded_careers_state_is_the_one_it_plays_when_a_state() {
        let states = country();
        let mut career = StatesState::default();
        assert_eq!(career.restore_contest(&states), None);
        career.played = Some(1);
        assert_eq!(career.restore_contest(&states), Some(1));
        career.played = Some(2);
        assert_eq!(career.restore_contest(&states), None);
    }

    #[test]
    fn a_contests_record_is_its_stages_and_its_clubs_now() {
        let states = country();
        let mut career = StatesState::default();
        career.pools.overrides[0][1] = FILE | 7 << 8;
        let record = career.contest_record(&states, 0, (247, 0x35));
        let mut stages = [0; STAGES_BYTES];
        stages[..7].copy_from_slice(&[3, 1, 3, 2, 0, 2, 1]);
        let mut seeds = vec![[0; 2]; SEEDS];
        seeds[..3].copy_from_slice(&[
            club(1).to_be_bytes(),
            club(107).to_be_bytes(),
            club(100).to_be_bytes(),
        ]);
        assert_eq!(
            record,
            TournamentRecord {
                comp_id: 247,
                begin_month: 1,
                end_month: 4,
                seed_reorder: 1,
                seeding_type: 0,
                menu_state: 0,
                play_each_team: 1,
                away_goals_mode: 3,
                substitutes: 0x35,
                stage_count: 2,
                stages,
                round_rules: [0x10, 0x20, 0, 0, 0, 0],
                seeds,
            }
        );
    }

    #[test]
    fn a_contests_slot_is_written_over_the_worlds_template() {
        let states = country();
        let career = StatesState::default();
        let mut package = package();
        let world = World::from_package(&package).expect("a valid world");
        assert_eq!(career.contest_slot(&world, &states, 1), Ok(None));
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
        let slot = career
            .contest_slot(&world, &states, 1)
            .expect("a tournament")
            .expect("the world's contests");
        assert_eq!(slot.teams, vec![club(3), club(101)]);
        assert_eq!(
            slot.tournament.record(),
            &career.contest_record(&states, 1, (247, substitutes))
        );
        assert!(slot.listed, "the European Cup's teams are listed");
        assert_eq!(slot.file, 0xFF, "of no file");
    }
}
