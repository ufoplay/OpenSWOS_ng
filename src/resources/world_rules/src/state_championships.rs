//! `rules/state_championships.json`: a world's state championships (upstream include/world.h
//! `WorldStates`, src/states.c, src/state_sim.c, src/state_pool.c; World 2026-27's Brazil,
//! `kWorld2627States46`, generated from the SWOS 96/97 Mod's statespec and ripool tables: MIT,
//! Davide Lorigliola). Each country's states, each with the contest the career club plays in
//! its own (its stages, its first stage's calendar, its knockouts' draws, its clubs) and the
//! season end's simulation of it (the Mod's statesim: its first stage's matches, its relegation
//! phase, its knockouts), and the state pools below them (the Mod's ripool: the clubs that come
//! in for the relegated).
//!
//! A team word is the Mod's (`file | ordinal << 8`: a league club its country's file and
//! ordinal, a state-only club the states' file and its ordinal among them), but for a contest's
//! clubs, which are ours (`country << 8 | ordinal`, a state-only club's ordinal the first
//! state's + its own). Optional: a world without the file has none.

use openswos_competitions_json_resource::SymbolId;
use serde::{Deserialize, Serialize};

use crate::file::RulesFile;

pub mod tables;

/// `rules/state_championships.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateChampionships {
    /// The competition id of the career club's state contest (a free one, upstream
    /// include/comp_identity.h's 162 to 255: `COMPID_stateContest`).
    pub comp_id: u8,
    /// The tournament whose record a contest's is written over, its substitutes and its teams'
    /// list kept (upstream `make_contest`'s `_euroCup`).
    pub template: SymbolId,
    /// The countries with state championships.
    pub countries: Vec<StateCountry>,
}

/// A country's state championships (`WorldStates`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateCountry {
    /// Its team file (`country`).
    pub country: u8,
    /// The Mod's file byte of its state-only clubs (`statesFile`).
    pub states_file: u8,
    /// The ordinal in its team file of its first state-only club (`firstState`).
    pub first_state: u8,
    /// Its states, in the tables' order (`states`; `contest` and the simulation table's).
    pub states: Vec<State>,
    /// Its state pools' files, in the pools table's order (`pools`).
    pub pool_files: Vec<StatePoolFile>,
}

/// A state: its contest and its simulation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    /// Its first club's word, the Mod's: its rankings' block's key (`key`).
    pub key: u16,
    /// The contest the career club plays (`WorldStateContest`).
    pub contest: StateContest,
    /// The season end's simulation (a state of the simulation table).
    pub simulation: StateSimulation,
}

/// A state's contest as the career club plays it (`WorldStateContest`; the Mod's
/// statecup.contest_bytes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateContest {
    /// Its long and short names (`name`, `shortName`).
    pub names: [String; 2],
    /// The month it begins (`beginMonth`).
    pub begin_month: u8,
    /// The month it ends (`endMonth`).
    pub end_month: u8,
    /// A win's points (`winPoints`).
    pub win_points: u8,
    /// How many times its groups' clubs meet (`meetings`).
    pub meetings: u8,
    /// Its stages (`stage`, `stageByte`: `stages` of them).
    pub stages: Vec<ContestStage>,
    /// Its clubs, ours, in its list's order (`teams`: `clubs` of them).
    pub teams: Vec<u16>,
    /// Its first stage's fixed calendar, none for the game's own round robin (`cal`).
    pub calendar: Option<ContestCalendar>,
    /// Its knockout stages' fixed draws (`draw`: `draws` of them).
    pub draws: Vec<ContestDraw>,
}

/// A contest's stage (`stage[k]`, `stageByte[k]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContestStage {
    /// Its groups, 0 for a knockout.
    pub groups: u8,
    /// A group's clubs; a knockout's, its clubs.
    pub clubs: u8,
    /// Its qualifiers.
    pub qualifiers: u8,
    /// Its round's rule byte.
    pub round: u8,
}

/// A contest's first stage's fixed calendar (`calDays`, `calMatches`, `cal`; the Mod's
/// lp36.FIXTURES).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContestCalendar {
    /// Its days (`calDays`).
    pub days: u8,
    /// Its matches, in its order: each its two clubs' indices in the contest's list.
    pub matches: Vec<[u8; 2]>,
}

/// A knockout stage's fixed draw (a `draw` entry: its clubs N, byes b, groups g, size and
/// flags, N codes; the Mod's st_ko).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContestDraw {
    /// Of labels, the last of its list who wait, the ties alone played; of pairs, the ties of
    /// the stage before (`b`).
    pub byes: u8,
    /// What its codes name (`g`).
    pub kind: DrawKind,
    /// A group's clubs in the contest's list, 0 read as 1 (the flags byte's low 6 bits).
    pub size: u8,
    /// The better placed of the first stage hosts (flag 80h).
    pub host: bool,
    /// Its ties of two legs: the better placed at home second (flag 40h).
    pub two_legs: bool,
    /// Its list's codes, one a club (N of them).
    pub codes: Vec<u8>,
}

/// What a fixed draw's codes name (its groups byte).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawKind {
    /// A code below the stage before's ties is a tie's winner, any other a bye (`g` 0).
    Pairs,
    /// Positions in the group stage's merit order (`g` 255).
    Merit,
    /// Labels: a code is `place * groups + group`, the club of that place in that group in the
    /// merit order (any other `g`, the groups).
    Labels(u8),
}

/// A state's season end simulation (a state of the simulation table, the Mod's statespec
/// sim_table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateSimulation {
    /// Its first stage's groups (`g`).
    pub groups: u8,
    /// A group's clubs, by their place in the list, 0 for one group (`size`).
    pub group_size: u8,
    /// Its clubs relegated (`ndown`).
    pub relegated: u8,
    /// Its first stage's qualifiers (`q`).
    pub qualifiers: u8,
    /// Its clubs, in the list's order.
    pub clubs: Vec<SimulatedClub>,
    /// Its first stage's matches: each its home and away club's index in the list.
    pub matches: Vec<[u8; 2]>,
    /// Its relegation phase.
    pub relegation: Relegation,
    /// Its stages after the first (the Mod's ko_program).
    pub knockouts: Vec<SimulatedStage>,
}

/// A simulated state's club.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulatedClub {
    /// Its word, the Mod's.
    pub word: u16,
    /// Its strength (its best 11's prices).
    pub strength: u16,
}

/// A simulated state's relegation phase (its type byte). A code names a club by its place in
/// its group in the first stage's order: `place * groups + group`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relegation {
    /// The last of the first stage's order go down (0).
    Bottom,
    /// Ties, each one's loser down (1).
    Ties {
        /// Their legs.
        legs: u8,
        /// Each tie's two codes.
        ties: Vec<[u8; 2]>,
    },
    /// A group of its own, its last down, then perhaps a tie against an outside club (2).
    Group {
        /// How many times its clubs meet.
        meetings: u8,
        /// Its clubs' codes.
        members: Vec<u8>,
        /// The codes of the clubs the first of which in the order starts with the bonus.
        bonus_to: Vec<u8>,
        /// The bonus's points.
        bonus: u8,
        /// The group's place that plays the outside club, 0 for none.
        extra: u8,
        /// The outside club's strength, a quarter of it.
        extra_strength: u8,
    },
    /// The last below the second place go down, and of the two places' clubs one more: the
    /// tie's loser when their points are close enough, else the second's (3).
    PlayOff {
        /// The first place, from 1 (0: none).
        first: u8,
        /// The second place, from 1.
        second: u8,
        /// The points' gap that still plays the tie.
        gap: u8,
    },
}

/// A simulated state's stage after the first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimulatedStage {
    /// A later group stage (kind 1).
    Groups {
        /// Its groups.
        groups: u8,
        /// A group's clubs, by their place in its list, 0 read as 1.
        size: u8,
        /// How many times its clubs meet.
        meetings: u8,
        /// Its clubs meet those of the other groups, not their own.
        cross: bool,
        /// Its clubs' codes over the order before (place × groups + group).
        codes: Vec<u8>,
    },
    /// A knockout round (any other kind).
    Round {
        /// The last of its list who wait.
        byes: u8,
        /// Its ties' legs.
        legs: u8,
        /// What its codes name.
        sides: RoundSides,
        /// The better placed of the first stage hosts.
        host: bool,
        /// Its list's codes.
        codes: Vec<u8>,
    },
}

/// What a simulated knockout round's codes name (its mode byte, but for its host flag).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundSides {
    /// Labels over the order before (0).
    Labels,
    /// The previous round's winners, then its byes (1).
    WinnersAndByes,
    /// The previous round's winners (2).
    Winners,
    /// Positions in the order before (3).
    Merit,
}

/// A file of the state pools (an entry of the Mod's ripool table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatePoolFile {
    /// The season end runs it: its world byte is the states' own.
    pub runs: bool,
    /// The Mod's file byte of its clubs.
    pub file: u8,
    /// Its identities' first entry in the pools' state's map.
    pub map_at: u16,
    /// Its identities: one a slot of its clubs.
    pub map_len: u16,
    /// Its spare slots, by ordinal: those a league club's place in a state takes.
    pub spares: Vec<u8>,
    /// Its pools, one a state (or a league's).
    pub pools: Vec<StatePool>,
}

/// A pool of the state pools' table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatePool {
    /// A league's pool (src/team_pool.c's): its queue's room alone.
    League {
        /// Its queue's room.
        queue: u8,
    },
    /// A state's pool: the clubs that come in for its relegated.
    State {
        /// Its state's key.
        key: u16,
        /// Its relegated.
        relegated: u8,
        /// Its state-only clubs' slots.
        slots: Vec<PoolSlot>,
        /// Its contest's entries, the Mod's words, in its list's order.
        entries: Vec<u16>,
        /// Its clubs, in the queue's first order.
        clubs: Vec<PoolClub>,
    },
}

/// A state-only club's slot in a state's pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolSlot {
    /// Its ordinal among the state-only clubs.
    pub ordinal: u8,
    /// Its strength.
    pub strength: u8,
}

/// A club of a state's pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolClub {
    /// Its index among the pool clubs.
    pub club: u8,
    /// Its strength.
    pub strength: u8,
}

impl RulesFile for StateChampionships {
    const FILE_NAME: &'static str = "state_championships.json";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{read, write};

    fn championships() -> StateChampionships {
        StateChampionships {
            comp_id: 247,
            template: SymbolId("_euroCup".to_owned()),
            countries: vec![StateCountry {
                country: 46,
                states_file: 254,
                first_state: 40,
                states: vec![State {
                    key: 0x162E,
                    contest: StateContest {
                        names: ["CAMPEONATO PAULISTA".to_owned(), "PAULISTA".to_owned()],
                        begin_month: 0,
                        end_month: 16,
                        win_points: 3,
                        meetings: 1,
                        stages: vec![
                            ContestStage {
                                groups: 1,
                                clubs: 4,
                                qualifiers: 2,
                                round: 0,
                            },
                            ContestStage {
                                groups: 0,
                                clubs: 2,
                                qualifiers: 1,
                                round: 132,
                            },
                        ],
                        teams: vec![0x2E16, 0x2E01, 0x2E29, 0x2E2A],
                        calendar: Some(ContestCalendar {
                            days: 3,
                            matches: vec![[0, 1], [2, 3]],
                        }),
                        draws: vec![ContestDraw {
                            byes: 0,
                            kind: DrawKind::Labels(1),
                            size: 4,
                            host: true,
                            two_legs: false,
                            codes: vec![0, 1],
                        }],
                    },
                    simulation: StateSimulation {
                        groups: 1,
                        group_size: 4,
                        relegated: 1,
                        qualifiers: 2,
                        clubs: vec![SimulatedClub {
                            word: 0x162E,
                            strength: 300,
                        }],
                        matches: vec![[0, 1]],
                        relegation: Relegation::PlayOff {
                            first: 3,
                            second: 4,
                            gap: 6,
                        },
                        knockouts: vec![SimulatedStage::Round {
                            byes: 0,
                            legs: 2,
                            sides: RoundSides::Labels,
                            host: true,
                            codes: vec![0, 1],
                        }],
                    },
                }],
                pool_files: vec![StatePoolFile {
                    runs: true,
                    file: 254,
                    map_at: 0,
                    map_len: 119,
                    spares: vec![106, 107],
                    pools: vec![
                        StatePool::State {
                            key: 0x162E,
                            relegated: 2,
                            slots: vec![PoolSlot {
                                ordinal: 3,
                                strength: 235,
                            }],
                            entries: vec![0x162E, 0x03FE],
                            clubs: vec![PoolClub {
                                club: 0,
                                strength: 111,
                            }],
                        },
                        StatePool::League { queue: 4 },
                    ],
                }],
            }],
        }
    }

    #[test]
    fn it_reads_back_what_it_writes() {
        assert_eq!(
            read::<StateChampionships>(&write(&championships())).expect("read"),
            championships()
        );
    }

    #[test]
    fn its_phases_and_draws_are_named() {
        let text = String::from_utf8(write(&championships())).expect("text");
        for name in [
            "\"play_off\"",
            "\"labels\"",
            "\"round\"",
            "\"league\"",
            "\"state\"",
        ] {
            assert!(text.contains(name), "{name}");
        }
    }

    #[test]
    fn an_unknown_field_does_not_read() {
        let text = String::from_utf8(write(&championships()))
            .expect("text")
            .replace("\"states_file\"", "\"file_of_states\"");
        assert!(read::<StateChampionships>(text.as_bytes()).is_err());
    }
}
