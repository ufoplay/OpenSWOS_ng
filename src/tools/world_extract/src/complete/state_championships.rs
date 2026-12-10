//! A completed world's state championships (`rules/state_championships.json`): its baked
//! states (src/world_data.c `WorldData2627_States`), each contest field for field, and its
//! simulation and pools tables (the Mod's statespec sim_table and ripool table_bytes) read as
//! src/state_sim.c `ss_season` and src/state_pool.c `ri_season` walk them.

use openswos_oracle::tables::{BakedStateContest, BakedStates};
use openswos_world_rules_resource::{
    ContestCalendar, ContestDraw, ContestStage, DrawKind, PoolClub, PoolSlot, Relegation,
    RoundSides, SimulatedClub, SimulatedStage, State, StateChampionships, StateContest,
    StateCountry, StatePool, StatePoolFile, StateSimulation,
};

use crate::error::ExtractError;

/// The stages a contest has room for (include/world.h `WorldStateContest.stage[5]`).
const CONTEST_STAGES: usize = 5;

/// A fixed draw's groups byte of pairs (src/states.c `States_KnockoutStart`).
const DRAW_PAIRS: u8 = 0;

/// A fixed draw's groups byte of merit positions.
const DRAW_MERIT: u8 = 255;

/// A fixed draw's flags byte's size bits.
const DRAW_SIZE: u8 = 0x3F;

/// A fixed draw's flags byte's host bit.
const DRAW_HOST: u8 = 0x80;

/// A fixed draw's flags byte's two legs' bit.
const DRAW_TWO_LEGS: u8 = 0x40;

/// A relegation phase's type: the bottom (src/state_sim.c `ss_season`).
const RELEGATION_BOTTOM: u8 = 0;

/// A relegation phase's type: ties.
const RELEGATION_TIES: u8 = 1;

/// A relegation phase's type: a group.
const RELEGATION_GROUP: u8 = 2;

/// A relegation phase's type: a play-off between two places.
const RELEGATION_PLAY_OFF: u8 = 3;

/// A later stage's kind: a group stage (src/state_sim.c `knockouts`).
const GROUP_STAGE: u8 = 1;

/// A later stage's kind the tables give a knockout round (upstream reads any but a group
/// stage's so).
const ROUND_STAGE: u8 = 2;

/// A knockout round's mode byte's host bit.
const ROUND_HOST: u8 = 0x80;

/// A knockout round's mode byte's sides bits.
const ROUND_SIDES: u8 = 0x7F;

/// A round's sides: labels over the order before.
const SIDES_LABELS: u8 = 0;

/// A round's sides: the previous round's winners, then its byes.
const SIDES_WINNERS_AND_BYES: u8 = 1;

/// A round's sides: the previous round's winners.
const SIDES_WINNERS: u8 = 2;

/// A round's sides: positions in the order before.
const SIDES_MERIT: u8 = 3;

/// A pools table pool's kind: a state's (src/state_pool.c `ri_pool`: any other a league's).
const STATE_POOL: u8 = 1;

/// A pool slot's bytes: its ordinal, two the pools never read, its strength.
const POOL_SLOT: usize = 4;

/// See [`POOL_SLOT`]: the bytes never read.
const POOL_SLOT_UNREAD: usize = 2;

/// The world's state championships, none for none.
///
/// # Errors
///
/// [`ExtractError::StateChampionship`] for a table that does not read as the Mod's.
pub(super) fn state_championships(
    baked: &[BakedStates],
) -> Result<Option<StateChampionships>, ExtractError> {
    if baked.is_empty() {
        return Ok(None);
    }
    Ok(Some(StateChampionships {
        countries: baked.iter().map(country).collect::<Result<_, _>>()?,
    }))
}

/// A country's state championships.
fn country(baked: &BakedStates) -> Result<StateCountry, ExtractError> {
    let simulations = simulations(&baked.sim)?;
    if simulations.len() != baked.contests.len() || baked.words_at.len() != simulations.len() {
        return Err(error(format!(
            "country {}: {} simulated states, {} contests",
            baked.country,
            simulations.len(),
            baked.contests.len()
        )));
    }
    let states = simulations
        .into_iter()
        .zip(&baked.contests)
        .zip(&baked.words_at)
        .enumerate()
        .map(
            |(index, (((words_at, key, simulation), contest), &stated))| {
                if usize::from(stated) != words_at || contest.key != key {
                    return Err(error(format!(
                        "country {}: state {index}'s words or key out of step",
                        baked.country
                    )));
                }
                Ok(State {
                    key,
                    contest: state_contest(contest)?,
                    simulation,
                })
            },
        )
        .collect::<Result<_, _>>()?;
    Ok(StateCountry {
        country: baked.country,
        states_file: baked.states_file,
        first_state: baked.first_state,
        states,
        pool_files: pool_files(&baked.pools, baked.world)?,
    })
}

/// A state's contest.
fn state_contest(baked: &BakedStateContest) -> Result<StateContest, ExtractError> {
    let stages = usize::from(baked.stages);
    if stages > CONTEST_STAGES {
        return Err(error(format!("{}: {stages} stages", baked.names[0])));
    }
    let stages: Vec<ContestStage> = baked
        .stage
        .iter()
        .zip(baked.stage_bytes)
        .take(stages)
        .map(|(&[groups, clubs, qualifiers], round)| ContestStage {
            groups,
            clubs,
            qualifiers,
            round,
        })
        .collect();
    let calendar = match &baked.cal {
        None => None,
        Some(matches) => {
            let first = stages.first();
            if first.map(|stage| [stage.groups, stage.clubs])
                != Some([baked.cal_groups, baked.cal_size])
            {
                return Err(error(format!(
                    "{}: its calendar is not its first stage's",
                    baked.names[0]
                )));
            }
            Some(ContestCalendar {
                days: baked.cal_days,
                matches: matches.clone(),
            })
        }
    };
    let mut draws = Reader::new(&baked.draw, "a contest's draws");
    let draws = (0..baked.draws)
        .map(|_| contest_draw(&mut draws))
        .collect::<Result<_, _>>()?;
    Ok(StateContest {
        names: baked.names.clone(),
        begin_month: baked.begin_month,
        end_month: baked.end_month,
        win_points: baked.win_points,
        meetings: baked.meetings,
        stages,
        teams: baked.teams.clone(),
        calendar,
        draws,
    })
}

/// A fixed draw's entry.
fn contest_draw(reader: &mut Reader<'_>) -> Result<ContestDraw, ExtractError> {
    let clubs = reader.byte()?;
    let byes = reader.byte()?;
    let kind = match reader.byte()? {
        DRAW_PAIRS => DrawKind::Pairs,
        DRAW_MERIT => DrawKind::Merit,
        groups => DrawKind::Labels(groups),
    };
    let flags = reader.byte()?;
    Ok(ContestDraw {
        byes,
        kind,
        size: flags & DRAW_SIZE,
        host: flags & DRAW_HOST != 0,
        two_legs: flags & DRAW_TWO_LEGS != 0,
        codes: reader.bytes(clubs)?,
    })
}

/// The simulation table's states: each one's words' offset, key and simulation.
fn simulations(table: &[u8]) -> Result<Vec<(usize, u16, StateSimulation)>, ExtractError> {
    let mut reader = Reader::new(table, "the simulation table");
    let states = (0..reader.byte()?)
        .map(|_| simulation(&mut reader))
        .collect::<Result<_, _>>()?;
    reader.ended()?;
    Ok(states)
}

/// A state's simulation, its words' offset and key.
fn simulation(reader: &mut Reader<'_>) -> Result<(usize, u16, StateSimulation), ExtractError> {
    let key = reader.word()?;
    let [clubs, groups, group_size, relegated, qualifiers] = reader.array()?;
    let words_at = reader.at;
    let words = reader.words(u16::from(clubs))?;
    let strengths = reader.words(u16::from(clubs))?;
    let matches = reader.word()?;
    let matches = reader.pairs(matches)?;
    let relegation = relegation(reader)?;
    let knockouts = (0..reader.byte()?)
        .map(|_| simulated_stage(reader))
        .collect::<Result<_, _>>()?;
    Ok((
        words_at,
        key,
        StateSimulation {
            groups,
            group_size,
            relegated,
            qualifiers,
            clubs: words
                .into_iter()
                .zip(strengths)
                .map(|(word, strength)| SimulatedClub { word, strength })
                .collect(),
            matches,
            relegation,
            knockouts,
        },
    ))
}

/// A state's relegation phase.
fn relegation(reader: &mut Reader<'_>) -> Result<Relegation, ExtractError> {
    Ok(match reader.byte()? {
        RELEGATION_BOTTOM => Relegation::Bottom,
        RELEGATION_TIES => {
            let legs = reader.byte()?;
            let ties = reader.byte()?;
            Relegation::Ties {
                legs,
                ties: reader.pairs(u16::from(ties))?,
            }
        }
        RELEGATION_GROUP => {
            let meetings = reader.byte()?;
            let members = reader.byte()?;
            let members = reader.bytes(members)?;
            let bonus_to = reader.byte()?;
            let bonus_to = reader.bytes(bonus_to)?;
            let [bonus, extra, extra_strength] = reader.array()?;
            Relegation::Group {
                meetings,
                members,
                bonus_to,
                bonus,
                extra,
                extra_strength,
            }
        }
        RELEGATION_PLAY_OFF => {
            let [first, second, gap] = reader.array()?;
            Relegation::PlayOff { first, second, gap }
        }
        other => return Err(error(format!("a relegation phase of type {other}"))),
    })
}

/// A state's stage after the first.
fn simulated_stage(reader: &mut Reader<'_>) -> Result<SimulatedStage, ExtractError> {
    match reader.byte()? {
        GROUP_STAGE => {
            let [groups, size, meetings, cross, clubs] = reader.array()?;
            if cross > 1 {
                return Err(error(format!("a group stage's cross byte {cross}")));
            }
            Ok(SimulatedStage::Groups {
                groups,
                size,
                meetings,
                cross: cross != 0,
                codes: reader.bytes(clubs)?,
            })
        }
        ROUND_STAGE => {
            let [clubs, byes, legs, mode] = reader.array()?;
            let sides = match mode & ROUND_SIDES {
                SIDES_LABELS => RoundSides::Labels,
                SIDES_WINNERS_AND_BYES => RoundSides::WinnersAndByes,
                SIDES_WINNERS => RoundSides::Winners,
                SIDES_MERIT => RoundSides::Merit,
                other => return Err(error(format!("a knockout round's sides {other}"))),
            };
            Ok(SimulatedStage::Round {
                byes,
                legs,
                sides,
                host: mode & ROUND_HOST != 0,
                codes: reader.bytes(clubs)?,
            })
        }
        other => Err(error(format!("a later stage of kind {other}"))),
    }
}

/// The pools table's files; a file runs when its world byte is `world`.
fn pool_files(table: &[u8], world: u8) -> Result<Vec<StatePoolFile>, ExtractError> {
    let mut reader = Reader::new(table, "the pools table");
    let files = (0..reader.byte()?)
        .map(|_| pool_file(&mut reader, world))
        .collect::<Result<_, _>>()?;
    reader.ended()?;
    Ok(files)
}

/// A file of the pools table. Its base is left out: upstream's season end gives its own
/// (src/states.c `States_SeasonEnd`'s `baseOverride`).
fn pool_file(reader: &mut Reader<'_>, world: u8) -> Result<StatePoolFile, ExtractError> {
    let [file_world, file, pools] = reader.array()?;
    let _base = reader.word()?;
    let map_at = reader.word()?;
    let map_len = reader.word()?;
    let spares = reader.byte()?;
    let spares = reader.bytes(spares)?;
    Ok(StatePoolFile {
        runs: file_world == world,
        file,
        map_at,
        map_len,
        spares,
        pools: (0..pools)
            .map(|_| state_pool(reader))
            .collect::<Result<_, _>>()?,
    })
}

/// A pool of the pools table.
fn state_pool(reader: &mut Reader<'_>) -> Result<StatePool, ExtractError> {
    let kind = reader.byte()?;
    let clubs = reader.byte()?;
    if kind != STATE_POOL {
        let _level = reader.byte()?;
        let slots = reader.word()?;
        reader.skip(usize::from(slots) * POOL_SLOT + 2 * usize::from(clubs))?;
        return Ok(StatePool::League { queue: clubs });
    }
    let key = reader.word()?;
    let relegated = reader.byte()?;
    let slots = (0..reader.byte()?)
        .map(|_| {
            let ordinal = reader.byte()?;
            reader.skip(POOL_SLOT_UNREAD)?;
            let strength = reader.byte()?;
            Ok(PoolSlot { ordinal, strength })
        })
        .collect::<Result<_, ExtractError>>()?;
    let strengths = reader.bytes(clubs)?;
    let entries = reader.byte()?;
    let entries = reader.words(u16::from(entries))?;
    let order = reader.bytes(clubs)?;
    Ok(StatePool::State {
        key,
        relegated,
        slots,
        entries,
        clubs: order
            .into_iter()
            .zip(strengths)
            .map(|(club, strength)| PoolClub { club, strength })
            .collect(),
    })
}

/// A table's error.
fn error(what: String) -> ExtractError {
    ExtractError::StateChampionship(what)
}

/// A walk over a table's bytes, little-endian.
struct Reader<'a> {
    /// The table.
    bytes: &'a [u8],
    /// The next byte's offset.
    at: usize,
    /// The table's name, for errors.
    table: &'static str,
}

impl<'a> Reader<'a> {
    /// A walk from `bytes`' start.
    fn new(bytes: &'a [u8], table: &'static str) -> Self {
        Self {
            bytes,
            at: 0,
            table,
        }
    }

    /// The next `count` bytes, past them.
    fn take(&mut self, count: usize) -> Result<&'a [u8], ExtractError> {
        let taken = self
            .bytes
            .get(self.at..self.at + count)
            .ok_or_else(|| error(format!("{} ends at {}", self.table, self.bytes.len())))?;
        self.at += count;
        Ok(taken)
    }

    /// Past the next `count` bytes.
    fn skip(&mut self, count: usize) -> Result<(), ExtractError> {
        self.take(count).map(|_| ())
    }

    /// The next byte.
    fn byte(&mut self) -> Result<u8, ExtractError> {
        let [byte] = self.array()?;
        Ok(byte)
    }

    /// The next `N` bytes.
    fn array<const N: usize>(&mut self) -> Result<[u8; N], ExtractError> {
        let bytes = self.take(N)?;
        let mut array = [0; N];
        array.copy_from_slice(bytes);
        Ok(array)
    }

    /// The next `count` bytes, owned.
    fn bytes(&mut self, count: u8) -> Result<Vec<u8>, ExtractError> {
        self.take(usize::from(count)).map(<[u8]>::to_vec)
    }

    /// The next word.
    fn word(&mut self) -> Result<u16, ExtractError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    /// The next `count` words.
    fn words(&mut self, count: u16) -> Result<Vec<u16>, ExtractError> {
        (0..count).map(|_| self.word()).collect()
    }

    /// The next `count` pairs of bytes.
    fn pairs(&mut self, count: u16) -> Result<Vec<[u8; 2]>, ExtractError> {
        (0..count).map(|_| self.array()).collect()
    }

    /// Whether the walk read the whole table.
    fn ended(&self) -> Result<(), ExtractError> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(error(format!(
                "{}: {} bytes past its end at {}",
                self.table,
                self.bytes.len() - self.at,
                self.at
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table of one state of 2 clubs: its header (key 162Eh, 2 clubs, a group of 2, one
    /// relegated, 2 qualifiers), words, strengths, one match, a play-off phase, a knockout of
    /// labels hosted.
    const SIM: [u8; 32] = [
        1, 0x2E, 0x16, 2, 1, 2, 1, 2, 0x2E, 0x16, 0xFE, 0x03, 100, 0, 44, 1, 1, 0, 0, 1, 3, 1, 2,
        6, 1, 2, 2, 0, 2, 0x80, 0, 1,
    ];

    /// [`SIM`]'s relegation phase's type byte.
    const SIM_RELEGATION: usize = 20;

    /// [`SIM`]'s knockout's kind byte.
    const SIM_KNOCKOUT: usize = 25;

    /// A pools table of one file of world 1: a state's pool and a league's.
    const POOLS: [u8; 43] = [
        1, 1, 254, 2, 0, 0, 0, 0, 119, 0, 2, 106, 107, // the file
        1, 2, 0x2E, 0x16, 2, 1, 3, 3, 0, 235, 111, 162, 2, 0x2E, 0x16, 0xFE, 0x03, 0,
        1, // a state's
        0, 1, 7, 1, 0, 9, 9, 9, 9, 5, 5, // a league's: its slot, its club
    ];

    fn table() -> Vec<u8> {
        SIM.to_vec()
    }

    #[test]
    fn a_simulation_table_reads_as_the_mod_s() {
        let states = simulations(&table()).expect("read");
        let [(words_at, key, simulation)] = states.as_slice() else {
            panic!("one state");
        };
        assert_eq!((*words_at, *key), (8, 0x162E));
        assert_eq!(
            simulation.clubs,
            [
                SimulatedClub {
                    word: 0x162E,
                    strength: 100
                },
                SimulatedClub {
                    word: 0x03FE,
                    strength: 300
                }
            ]
        );
        assert_eq!(simulation.matches, [[0, 1]]);
        assert_eq!(
            simulation.relegation,
            Relegation::PlayOff {
                first: 1,
                second: 2,
                gap: 6
            }
        );
        assert_eq!(
            simulation.knockouts,
            [SimulatedStage::Round {
                byes: 0,
                legs: 2,
                sides: RoundSides::Labels,
                host: true,
                codes: vec![0, 1]
            }]
        );
    }

    #[test]
    fn a_table_short_or_long_does_not_read() {
        let table = table();
        assert!(simulations(&table[..table.len() - 1]).is_err());
        let mut long = table;
        long.push(0);
        assert!(simulations(&long).is_err());
    }

    #[test]
    fn a_pools_table_reads_its_states_pools_and_steps_over_a_league_s() {
        let files = pool_files(&POOLS, 1).expect("read");
        let [file] = files.as_slice() else {
            panic!("one file");
        };
        assert!(file.runs);
        assert_eq!((file.file, file.map_at, file.map_len), (254, 0, 119));
        assert_eq!(file.spares, [106, 107]);
        assert_eq!(
            file.pools,
            [
                StatePool::State {
                    key: 0x162E,
                    relegated: 2,
                    slots: vec![PoolSlot {
                        ordinal: 3,
                        strength: 235
                    }],
                    entries: vec![0x162E, 0x03FE],
                    clubs: vec![
                        PoolClub {
                            club: 0,
                            strength: 111
                        },
                        PoolClub {
                            club: 1,
                            strength: 162
                        }
                    ],
                },
                StatePool::League { queue: 1 },
            ]
        );
        assert!(!pool_files(&POOLS, 2).expect("read")[0].runs);
    }

    #[test]
    fn a_draw_s_flags_split_into_its_size_host_and_legs() {
        let mut reader = Reader::new(&[2, 2, 0, 0xC4, 0, 1], "draws");
        assert_eq!(
            contest_draw(&mut reader).expect("read"),
            ContestDraw {
                byes: 2,
                kind: DrawKind::Pairs,
                size: 4,
                host: true,
                two_legs: true,
                codes: vec![0, 1],
            }
        );
        let mut merit = Reader::new(&[1, 0, 255, 0, 3], "draws");
        assert_eq!(
            contest_draw(&mut merit).ok().map(|draw| draw.kind),
            Some(DrawKind::Merit)
        );
    }

    #[test]
    fn an_unknown_phase_or_stage_does_not_read() {
        let mut table = table();
        table[SIM_RELEGATION] = 4;
        assert!(simulations(&table).is_err());
        let mut table = self::table();
        table[SIM_KNOCKOUT] = 3;
        assert!(simulations(&table).is_err());
    }
}
