//! The Mod's state championships' tables (upstream src/world_data.c `kWorld2627StatesSim46`,
//! `kWorld2627StatesPools46`, a contest's draws: compiled by its scripts/world_states.py from
//! the Mod's statespec and ripool): read as upstream's src/state_sim.c `ss_season`, src/
//! state_pool.c `ri_season` and src/states.c `States_KnockoutStart` walk them, their words
//! little-endian.
//!
//! - The simulation table ([`simulations`]): its states' count; each state its key, clubs,
//!   groups, group size, relegated and qualifiers, its clubs' words then strengths, its
//!   matches' count and pairs, its relegation phase (a type byte, then its own bytes), its
//!   later stages' count and stages (a kind byte, then its own bytes).
//! - The pools table ([`pool_files`]): its files' count; each file its world, file byte, pools,
//!   base, map's offset and length, spares' count and spares, then its pools: a kind and clubs,
//!   a state's its key, relegated, slots' count, slots (ordinal, two bytes never read,
//!   strength), clubs' strengths, entries' count and entries, the clubs' first order; a
//!   league's a byte, its slots' word count, its slots and two bytes a club, never read.
//! - A contest's draws ([`draws`]): each its clubs, byes, groups, size and flags, codes.
//!
//! The layouts are the Mod's tools/statesim.c and tools/gplay.c ri_pool readers', ported:
//! Copyright (c) 2026 Davide Lorigliola. MIT licence (`LICENSE-MIT` beside this module); the
//! port, part of OpenSWOS_ng, is GPL-3.0-or-later like the rest of the game.

use thiserror::Error;

use super::{
    ContestDraw, DrawKind, PoolClub, PoolSlot, Relegation, RoundSides, SimulatedClub,
    SimulatedStage, StatePool, StatePoolFile, StateSimulation,
};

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

/// A table that does not read as the Mod's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{table}: {what}")]
pub struct TableError {
    /// The table.
    pub table: &'static str,
    /// What does not read.
    pub what: String,
}

/// A simulated state as its table has it: its words' offset in the table, its key, its
/// simulation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableState {
    /// Its clubs' words' first byte in the table (upstream's `wordsAt`).
    pub words_at: usize,
    /// Its key.
    pub key: u16,
    /// Its simulation.
    pub simulation: StateSimulation,
}

/// A fixed draw's entry.
fn contest_draw(reader: &mut Reader<'_>) -> Result<ContestDraw, TableError> {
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

/// A contest's `count` draws from `bytes`.
///
/// # Errors
///
/// A [`TableError`] for bytes short or past the draws'.
pub fn draws(bytes: &[u8], count: u8) -> Result<Vec<ContestDraw>, TableError> {
    let mut reader = Reader::new(bytes, "a contest's draws");
    let draws = (0..count)
        .map(|_| contest_draw(&mut reader))
        .collect::<Result<_, _>>()?;
    reader.ended()?;
    Ok(draws)
}

/// The simulation table's states.
///
/// # Errors
///
/// A [`TableError`] for a table short or long, or a phase's, stage's or sides' code unknown.
pub fn simulations(table: &[u8]) -> Result<Vec<TableState>, TableError> {
    let mut reader = Reader::new(table, "the simulation table");
    let states = (0..reader.byte()?)
        .map(|_| simulation(&mut reader))
        .collect::<Result<_, _>>()?;
    reader.ended()?;
    Ok(states)
}

/// A simulated state.
fn simulation(reader: &mut Reader<'_>) -> Result<TableState, TableError> {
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
    Ok(TableState {
        words_at,
        key,
        simulation: StateSimulation {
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
    })
}

/// A state's relegation phase.
fn relegation(reader: &mut Reader<'_>) -> Result<Relegation, TableError> {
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
        other => return Err(reader.error(format!("a relegation phase of type {other}"))),
    })
}

/// A state's stage after the first.
fn simulated_stage(reader: &mut Reader<'_>) -> Result<SimulatedStage, TableError> {
    match reader.byte()? {
        GROUP_STAGE => {
            let [groups, size, meetings, cross, clubs] = reader.array()?;
            if cross > 1 {
                return Err(reader.error(format!("a group stage's cross byte {cross}")));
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
                other => return Err(reader.error(format!("a knockout round's sides {other}"))),
            };
            Ok(SimulatedStage::Round {
                byes,
                legs,
                sides,
                host: mode & ROUND_HOST != 0,
                codes: reader.bytes(clubs)?,
            })
        }
        other => Err(reader.error(format!("a later stage of kind {other}"))),
    }
}

/// The pools table's files; a file runs when its world byte is `world`.
///
/// # Errors
///
/// A [`TableError`] for a table short or long.
pub fn pool_files(table: &[u8], world: u8) -> Result<Vec<StatePoolFile>, TableError> {
    let mut reader = Reader::new(table, "the pools table");
    let files = (0..reader.byte()?)
        .map(|_| pool_file(&mut reader, world))
        .collect::<Result<_, _>>()?;
    reader.ended()?;
    Ok(files)
}

/// A file of the pools table. Its base is left out: upstream's season end gives its own
/// (src/states.c `States_SeasonEnd`'s `baseOverride`).
fn pool_file(reader: &mut Reader<'_>, world: u8) -> Result<StatePoolFile, TableError> {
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
fn state_pool(reader: &mut Reader<'_>) -> Result<StatePool, TableError> {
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
        .collect::<Result<_, TableError>>()?;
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
    fn take(&mut self, count: usize) -> Result<&'a [u8], TableError> {
        let taken = self
            .bytes
            .get(self.at..self.at + count)
            .ok_or_else(|| self.error(format!("it ends at {}", self.bytes.len())))?;
        self.at += count;
        Ok(taken)
    }

    /// Past the next `count` bytes.
    fn skip(&mut self, count: usize) -> Result<(), TableError> {
        self.take(count).map(|_| ())
    }

    /// The next byte.
    fn byte(&mut self) -> Result<u8, TableError> {
        let [byte] = self.array()?;
        Ok(byte)
    }

    /// The next `N` bytes.
    fn array<const N: usize>(&mut self) -> Result<[u8; N], TableError> {
        let bytes = self.take(N)?;
        let mut array = [0; N];
        array.copy_from_slice(bytes);
        Ok(array)
    }

    /// The next `count` bytes, owned.
    fn bytes(&mut self, count: u8) -> Result<Vec<u8>, TableError> {
        self.take(usize::from(count)).map(<[u8]>::to_vec)
    }

    /// The next word.
    fn word(&mut self) -> Result<u16, TableError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    /// The next `count` words.
    fn words(&mut self, count: u16) -> Result<Vec<u16>, TableError> {
        (0..count).map(|_| self.word()).collect()
    }

    /// The next `count` pairs of bytes.
    fn pairs(&mut self, count: u16) -> Result<Vec<[u8; 2]>, TableError> {
        (0..count).map(|_| self.array()).collect()
    }

    /// Whether the walk read the whole table.
    fn ended(&self) -> Result<(), TableError> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(self.error(format!(
                "{} bytes past its end at {}",
                self.bytes.len() - self.at,
                self.at
            )))
        }
    }

    /// The table's error `what`.
    fn error(&self, what: String) -> TableError {
        TableError {
            table: self.table,
            what,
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
        let [
            TableState {
                words_at,
                key,
                simulation,
            },
        ] = states.as_slice()
        else {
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
        assert!(simulations(table.get(..table.len() - 1).expect("short")).is_err());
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
        assert!(
            pool_files(&POOLS, 2)
                .expect("read")
                .iter()
                .all(|file| !file.runs)
        );
    }

    #[test]
    fn a_draw_s_flags_split_into_its_size_host_and_legs() {
        assert_eq!(
            draws(&[2, 2, 0, 0xC4, 0, 1], 1).expect("read"),
            [ContestDraw {
                byes: 2,
                kind: DrawKind::Pairs,
                size: 4,
                host: true,
                two_legs: true,
                codes: vec![0, 1],
            }]
        );
        assert_eq!(
            draws(&[1, 0, 255, 0, 3], 1)
                .ok()
                .and_then(|draws| draws.first().map(|draw| draw.kind)),
            Some(DrawKind::Merit)
        );
        assert!(draws(&[1, 0, 255, 0, 3, 9], 1).is_err(), "a byte past");
    }

    #[test]
    fn an_unknown_phase_or_stage_does_not_read() {
        let mut table = table();
        *table.get_mut(SIM_RELEGATION).expect("its phase") = 4;
        assert!(simulations(&table).is_err());
        let mut table = self::table();
        *table.get_mut(SIM_KNOCKOUT).expect("its stage") = 3;
        assert!(simulations(&table).is_err());
    }
}
