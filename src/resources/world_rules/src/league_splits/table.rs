//! The Mod's split tables (`SP_TAB` entries: upstream's `kWorld2627Splits`, compiled by its
//! scripts/world_split.py from the Mod's tools/split.py and mkseason.py; MIT, Davide
//! Lorigliola): a [`LeagueSplit`] read from its bytes ([`decode`]) and written as the compiler
//! lays them out ([`encode`]), so a table reads and writes back byte for byte. Its words are
//! little-endian:
//!
//! - `+0` the world, `+1` the country, `+2` the division, `+3` the clubs, `+4` the cycles, `+5`
//!   the days before the split, `+6` the days after, `+7` the stages; `+8` the word offset of the
//!   days' match counts, `+10` of each day's first pair, `+12` of the pairs (home, away, flags:
//!   1 the host from the matrix), `+14` the table's length;
//! - `+16` the stages, 28 bytes each: `+0` its first day, `+1` its groups, `+2` its flags (1
//!   reset, 2 keep, 4 the pairs are rows, 8 groups by membership, 16 the wins tie-break, 20h
//!   explicit places), `+4` four groups' first place, size and points rule, `+16` the offset of
//!   its host matrix, `+18` of its places, `+20` of its rows' groups, `+22` its after-stage
//!   play-off (+ 1), `+23` its stage table (+ 1), `+24` annual, `+26` the offset of the days'
//!   weeks (the first stage's);
//! - then the counts (padded to a word), the first pairs, the pairs, each stage's matrix,
//!   places, groups and the weeks, the table padded to 4 bytes.
//!
//! The layout is upstream's scripts/world_split.py `entry`, a port of the Mod's tools/split.py:
//! Copyright (c) 2026 Davide Lorigliola. MIT licence (`LICENSE-MIT` beside this module); the
//! port, part of OpenSWOS_ng, is GPL-3.0-or-later like the rest of the game.

use thiserror::Error;

use super::{LeagueSplit, PointsRule, SplitGroup, SplitPair, SplitStage};

/// The header's bytes; its fields.
const HEADER: usize = 16;
/// See [`HEADER`].
const COUNTRY: usize = 1;
/// See [`HEADER`].
const DIVISION: usize = 2;
/// See [`HEADER`].
const CLUBS: usize = 3;
/// See [`HEADER`].
const CYCLES: usize = 4;
/// See [`HEADER`].
const BEFORE: usize = 5;
/// See [`HEADER`].
const AFTER: usize = 6;
/// See [`HEADER`].
const STAGES: usize = 7;
/// See [`HEADER`].
const COUNTS: usize = 8;
/// See [`HEADER`].
const FIRSTS: usize = 10;
/// See [`HEADER`].
const PAIRS: usize = 12;
/// See [`HEADER`].
const LENGTH: usize = 14;

/// A stage record's bytes; its fields.
const STAGE: usize = 28;
/// See [`STAGE`].
const GROUP_COUNT: usize = 1;
/// See [`STAGE`].
const FLAGS: usize = 2;
/// See [`STAGE`].
const RESERVED: usize = 3;
/// See [`STAGE`].
const GROUP_BYTES: usize = 4;
/// See [`STAGE`].
const HOSTS: usize = 16;
/// See [`STAGE`].
const PLACES: usize = 18;
/// See [`STAGE`].
const MEMBERS: usize = 20;
/// See [`STAGE`].
const STAGE_TITLE: usize = 22;
/// See [`STAGE`].
const TABLE: usize = 23;
/// See [`STAGE`].
const ANNUAL: usize = 24;
/// See [`STAGE`].
const SECOND_RESERVED: usize = 25;
/// See [`STAGE`].
const WEEKS: usize = 26;

/// A stage's groups, and a group's bytes (its first place, size, points rule).
const GROUPS: usize = 4;
/// See [`GROUPS`].
const GROUP: usize = 3;

/// A stage's flags.
const FLAG_RESET: u8 = 1;
/// See [`FLAG_RESET`].
const FLAG_KEEP: u8 = 2;
/// See [`FLAG_RESET`].
const FLAG_ROWS: u8 = 4;
/// See [`FLAG_RESET`].
const FLAG_MEMBERS: u8 = 8;
/// See [`FLAG_RESET`].
const FLAG_WINS: u8 = 16;
/// See [`FLAG_RESET`].
const FLAG_PLACES: u8 = 0x20;
/// Every flag a stage may have.
const FLAG_ALL: u8 = FLAG_RESET | FLAG_KEEP | FLAG_ROWS | FLAG_MEMBERS | FLAG_WINS | FLAG_PLACES;

/// A pair's bytes; its flag of a host from the matrix.
const PAIR: usize = 3;
/// See [`PAIR`].
const PAIR_MATRIX: u8 = 1;

/// The points rules' bytes.
const POINTS: [PointsRule; 5] = [
    PointsRule::Kept,
    PointsRule::HalfUp,
    PointsRule::HalfDown,
    PointsRule::FromZero,
    PointsRule::HeadToHeadHalf,
];

/// A table's length is a multiple of it.
const ALIGN: usize = 4;

/// A table that is not one the compiler writes, or a split it cannot write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TableError {
    /// A byte read past the table.
    #[error("byte {at} past the table's {len}")]
    PastBytes {
        /// The byte.
        at: usize,
        /// The table's bytes.
        len: usize,
    },
    /// The table's stated length is not its bytes'.
    #[error("the table states {stated} bytes, it has {len}")]
    Length {
        /// Its stated length.
        stated: usize,
        /// Its bytes.
        len: usize,
    },
    /// A byte the compiler never writes so.
    #[error("byte {at}: {value} ({what})")]
    Unexpected {
        /// The byte.
        at: usize,
        /// Its value.
        value: u8,
        /// What it should be.
        what: &'static str,
    },
    /// A split the table cannot hold: a count past a byte or a word, more than four groups,
    /// weeks without a stage to hold them.
    #[error("the split cannot be a table: {0}")]
    Unwritable(&'static str),
}

/// A table's bytes, read with every read checked.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    /// Byte `at`.
    fn byte(&self, at: usize) -> Result<u8, TableError> {
        self.0.get(at).copied().ok_or(TableError::PastBytes {
            at,
            len: self.0.len(),
        })
    }

    /// The little-endian word at `at`, as an offset.
    fn word(&self, at: usize) -> Result<usize, TableError> {
        Ok(usize::from(self.byte(at)?) | usize::from(self.byte(at + 1)?) << u8::BITS)
    }

    /// `count` bytes from `at`.
    fn run(&self, at: usize, count: usize) -> Result<Vec<u8>, TableError> {
        (at..at + count).map(|at| self.byte(at)).collect()
    }

    /// Byte `at`, which must be `expected`.
    fn expect(&self, at: usize, expected: u8, what: &'static str) -> Result<(), TableError> {
        let value = self.byte(at)?;
        if value == expected {
            Ok(())
        } else {
            Err(TableError::Unexpected { at, value, what })
        }
    }
}

/// The split of table `bytes` (its world, byte 0, is no split's).
///
/// # Errors
///
/// [`TableError`] when the bytes are not a table the compiler writes: past their end, of
/// another length than they state, a byte the compiler never writes so.
pub fn decode(bytes: &[u8]) -> Result<LeagueSplit, TableError> {
    let table = Bytes(bytes);
    let stated = table.word(LENGTH)?;
    if stated != bytes.len() {
        return Err(TableError::Length {
            stated,
            len: bytes.len(),
        });
    }
    let clubs = table.byte(CLUBS)?;
    let days_before = table.byte(BEFORE)?;
    let (counts, firsts, pairs) = (table.word(COUNTS)?, table.word(FIRSTS)?, table.word(PAIRS)?);
    let days = (0..usize::from(table.byte(AFTER)?))
        .map(|day| {
            let first = table.word(firsts + 2 * day)?;
            (0..usize::from(table.byte(counts + day)?))
                .map(|match_| {
                    let at = pairs + PAIR * (first + match_);
                    let flags = table.byte(at + 2)?;
                    if flags & !PAIR_MATRIX != 0 {
                        return Err(TableError::Unexpected {
                            at: at + 2,
                            value: flags,
                            what: "a pair's flags: 0 or 1",
                        });
                    }
                    Ok(SplitPair {
                        home: table.byte(at)?,
                        away: table.byte(at + 1)?,
                        matrix: flags == PAIR_MATRIX,
                    })
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut weeks = None;
    let stages = (0..usize::from(table.byte(STAGES)?))
        .map(|stage| {
            let record = HEADER + STAGE * stage;
            let week_offset = table.word(record + WEEKS)?;
            if week_offset != 0 {
                if stage != 0 {
                    return Err(TableError::Unexpected {
                        at: record + WEEKS,
                        value: table.byte(record + WEEKS)?,
                        what: "the weeks: the first stage's",
                    });
                }
                weeks = Some(table.run(week_offset, usize::from(days_before) + days.len())?);
            }
            stage_of(&table, record, clubs)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(LeagueSplit {
        country: table.byte(COUNTRY)?,
        division: table.byte(DIVISION)?,
        clubs,
        cycles: table.byte(CYCLES)?,
        days_before,
        days,
        weeks,
        stages,
    })
}

/// The stage at `record` of a split of `clubs` clubs.
fn stage_of(table: &Bytes<'_>, record: usize, clubs: u8) -> Result<SplitStage, TableError> {
    let count = usize::from(table.byte(record + GROUP_COUNT)?);
    if count > GROUPS {
        return Err(TableError::Unexpected {
            at: record + GROUP_COUNT,
            value: table.byte(record + GROUP_COUNT)?,
            what: "groups: at most 4",
        });
    }
    let flags = table.byte(record + FLAGS)?;
    if flags & !FLAG_ALL != 0 {
        return Err(TableError::Unexpected {
            at: record + FLAGS,
            value: flags,
            what: "a stage's flags: 1, 2, 4, 8, 16, 20h",
        });
    }
    table.expect(record + RESERVED, 0, "a stage's reserved byte")?;
    table.expect(record + SECOND_RESERVED, 0, "a stage's reserved byte")?;
    let mut groups = Vec::with_capacity(count);
    for group in 0..GROUPS {
        let at = record + GROUP_BYTES + GROUP * group;
        if group >= count {
            for byte in at..at + GROUP {
                table.expect(byte, 0, "an unused group's bytes")?;
            }
            continue;
        }
        let rule = table.byte(at + 2)?;
        let points = *POINTS
            .get(usize::from(rule))
            .ok_or(TableError::Unexpected {
                at: at + 2,
                value: rule,
                what: "a points rule: 0 to 4",
            })?;
        groups.push(SplitGroup {
            first: table.byte(at)?,
            size: table.byte(at + 1)?,
            points,
        });
    }
    let n = usize::from(clubs);
    let hosts = match table.word(record + HOSTS)? {
        0 => None,
        at => Some(
            (0..n)
                .map(|slot| table.run(at + n * slot, n))
                .collect::<Result<Vec<_>, _>>()?,
        ),
    };
    let flagged = |flag: u8, field: usize, what| -> Result<Option<Vec<u8>>, TableError> {
        let at = table.word(record + field)?;
        match (flags & flag != 0, at) {
            (false, 0) => Ok(None),
            (true, at) if at != 0 => Ok(Some(table.run(at, n)?)),
            (true | false, _) => Err(TableError::Unexpected {
                at: record + FLAGS,
                value: flags,
                what,
            }),
        }
    };
    let places = flagged(FLAG_PLACES, PLACES, "the places' flag: with the places")?;
    let members = flagged(FLAG_MEMBERS, MEMBERS, "the members' flag: with the members")?;
    let numbered =
        |at: usize| -> Result<Option<u8>, TableError> { Ok(table.byte(at)?.checked_sub(1)) };
    let annual = table.byte(record + ANNUAL)?;
    if annual > 1 {
        return Err(TableError::Unexpected {
            at: record + ANNUAL,
            value: annual,
            what: "annual: 0 or 1",
        });
    }
    Ok(SplitStage {
        first_day: table.byte(record)?,
        groups,
        reset: flags & FLAG_RESET != 0,
        keep: flags & FLAG_KEEP != 0,
        rows: flags & FLAG_ROWS != 0,
        wins: flags & FLAG_WINS != 0,
        hosts,
        places,
        members,
        stage_title: numbered(record + STAGE_TITLE)?,
        table: numbered(record + TABLE)?,
        annual: annual == 1,
    })
}

/// A count as a byte.
fn byte_of(count: usize, what: &'static str) -> Result<u8, TableError> {
    u8::try_from(count).map_err(|_| TableError::Unwritable(what))
}

/// An offset as a little-endian word.
fn word_of(offset: usize) -> Result<[u8; 2], TableError> {
    u16::try_from(offset)
        .map(u16::to_le_bytes)
        .map_err(|_| TableError::Unwritable("an offset past a word"))
}

/// `split`'s table, of world `world`, as the compiler lays it out.
///
/// # Errors
///
/// [`TableError::Unwritable`] when the split cannot be a table: more than 255 days, stages or
/// a day's pairs, a stage of more than four groups, weeks without a stage to hold them, a table
/// past 64 KiB.
pub fn encode(split: &LeagueSplit, world: u8) -> Result<Vec<u8>, TableError> {
    if split.weeks.is_some() && split.stages.is_empty() {
        return Err(TableError::Unwritable("weeks without a stage"));
    }
    let counts: Vec<u8> = split
        .days
        .iter()
        .map(|day| byte_of(day.len(), "a day of more than 255 pairs"))
        .collect::<Result<_, _>>()?;
    let o_counts = HEADER + STAGE * split.stages.len();
    let o_firsts = o_counts + counts.len() + (counts.len() & 1);
    let mut firsts = Vec::with_capacity(2 * counts.len());
    let mut pairs = Vec::new();
    let mut first = 0;
    for day in &split.days {
        firsts.extend(word_of(first)?);
        for pair in day {
            pairs.extend([pair.home, pair.away, u8::from(pair.matrix)]);
        }
        first += day.len();
    }
    let o_pairs = o_firsts + firsts.len();
    let o = o_pairs + pairs.len();
    let mut records = Vec::with_capacity(STAGE * split.stages.len());
    let mut tail: Vec<u8> = Vec::new();
    for (index, stage) in split.stages.iter().enumerate() {
        if stage.groups.len() > GROUPS {
            return Err(TableError::Unwritable("a stage of more than four groups"));
        }
        let place = |bytes: Option<Vec<u8>>, tail: &mut Vec<u8>| -> Result<[u8; 2], TableError> {
            match bytes {
                Some(bytes) => {
                    let at = word_of(o + tail.len())?;
                    tail.extend(bytes);
                    Ok(at)
                }
                None => Ok([0; 2]),
            }
        };
        let hosts = place(stage.hosts.as_ref().map(|rows| rows.concat()), &mut tail)?;
        let places = place(stage.places.clone(), &mut tail)?;
        let flags = (u8::from(stage.reset) * FLAG_RESET)
            | (u8::from(stage.keep) * FLAG_KEEP)
            | (u8::from(stage.rows) * FLAG_ROWS)
            | (u8::from(stage.members.is_some()) * FLAG_MEMBERS)
            | (u8::from(stage.wins) * FLAG_WINS)
            | (u8::from(stage.places.is_some()) * FLAG_PLACES);
        records.extend([
            stage.first_day,
            byte_of(stage.groups.len(), "groups")?,
            flags,
            0,
        ]);
        for group in 0..GROUPS {
            match stage.groups.get(group) {
                Some(group) => {
                    let rule = POINTS
                        .iter()
                        .position(|&rule| rule == group.points)
                        .expect("every rule has its byte");
                    records.extend([group.first, group.size, byte_of(rule, "a rule")?]);
                }
                None => records.extend([0; GROUP]),
            }
        }
        records.extend(hosts);
        records.extend(places);
        let members = place(stage.members.clone(), &mut tail)?;
        let weeks = place(split.weeks.clone().filter(|_| index == 0), &mut tail)?;
        records.extend(members);
        // A number's byte is the number + 1 (0: none).
        let numbered = |number: Option<u8>, what| match number {
            Some(number) => number.checked_add(1).ok_or(TableError::Unwritable(what)),
            None => Ok(0),
        };
        records.extend([
            numbered(stage.stage_title, "a stage title of 255")?,
            numbered(stage.table, "a stage table of 255")?,
            u8::from(stage.annual),
            0,
        ]);
        records.extend(weeks);
    }
    let mut length = o + tail.len();
    length = length.next_multiple_of(ALIGN);
    let mut bytes = vec![
        world,
        split.country,
        split.division,
        split.clubs,
        split.cycles,
        split.days_before,
        byte_of(split.days.len(), "more than 255 days")?,
        byte_of(split.stages.len(), "more than 255 stages")?,
    ];
    for offset in [o_counts, o_firsts, o_pairs, length] {
        bytes.extend(word_of(offset)?);
    }
    bytes.extend(records);
    bytes.extend(&counts);
    bytes.resize(bytes.len() + (counts.len() & 1), 0);
    bytes.extend(firsts);
    bytes.extend(pairs);
    bytes.extend(tail);
    bytes.resize(length, 0);
    Ok(bytes)
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // fixed offsets into tables the tests hold
mod tests {
    use super::*;

    /// Upstream's World 2026-27 table of country 37 (`kWorld2627_split37_0`, src/world_data.c):
    /// 12 clubs, 3 meetings before the split, two groups of six playing a single round robin,
    /// their hosts by the matrix ("balance").
    const COUNTRY_37: [u8; 296] = [
        0, 37, 0, 12, 4, 33, 5, 1, 44, 0, 50, 0, 60, 0, 40, 1, 0, 2, 0, 0, 0, 6, 0, 6, 6, 0, 0, 0,
        0, 0, 0, 0, 150, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 6, 6, 6, 6, 6, 0, 0, 0, 6, 0, 12, 0, 18,
        0, 24, 0, 0, 5, 1, 1, 4, 1, 2, 3, 1, 6, 11, 1, 7, 10, 1, 8, 9, 1, 0, 4, 1, 5, 3, 1, 1, 2,
        1, 6, 10, 1, 11, 9, 1, 7, 8, 1, 3, 0, 1, 4, 2, 1, 5, 1, 1, 9, 6, 1, 10, 8, 1, 11, 7, 1, 2,
        0, 1, 1, 3, 1, 4, 5, 1, 8, 6, 1, 7, 9, 1, 10, 11, 1, 0, 1, 1, 2, 5, 1, 3, 4, 1, 6, 7, 1, 8,
        11, 1, 9, 10, 1, 0, 0, 0, 1, 0, 1, 1, 0, 1, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 1, 0, 1, 0, 1, 1,
        1, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 0, 1, 1, 0, 1, 0, 0, 1, 0, 0, 0, 1, 1, 0, 1, 0, 0, 0, 0,
        1, 1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 0, 0, 0, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 0, 0, 1, 0, 1, 1,
        0, 1, 0, 0, 1, 1, 0, 1, 0, 1, 0, 0, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 1, 1, 0, 1, 1, 1, 0, 0,
        1, 1, 0, 0, 0, 0, 1, 0, 1, 0, 1, 1, 0, 1, 1, 0, 0, 1, 0, 1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 0,
        0,
    ];

    #[test]
    fn a_real_table_reads_and_writes_back_byte_for_byte() {
        let split = decode(&COUNTRY_37).expect("a table");
        assert_eq!(
            (
                split.country,
                split.division,
                split.clubs,
                split.cycles,
                split.days_before
            ),
            (37, 0, 12, 4, 33)
        );
        assert_eq!(split.days.len(), 5);
        // The pairs from byte 60: 0 hosts 5 on the first day, by the matrix.
        assert_eq!(
            split.days[0][0],
            SplitPair {
                home: 0,
                away: 5,
                matrix: true
            }
        );
        let [stage] = split.stages.as_slice() else {
            panic!("one stage");
        };
        assert_eq!(
            stage.groups,
            [
                SplitGroup {
                    first: 0,
                    size: 6,
                    points: PointsRule::Kept
                },
                SplitGroup {
                    first: 6,
                    size: 6,
                    points: PointsRule::Kept
                },
            ]
        );
        assert_eq!(stage.hosts.as_ref().map(Vec::len), Some(12));
        assert_eq!(
            (
                stage.places.as_ref(),
                stage.members.as_ref(),
                split.weeks.as_ref()
            ),
            (None, None, None)
        );
        assert_eq!(encode(&split, 0).expect("a table"), COUNTRY_37);
    }

    #[test]
    fn every_field_writes_and_reads_back() {
        let split = LeagueSplit {
            country: 9,
            division: 1,
            clubs: 4,
            cycles: 3,
            days_before: 6,
            days: vec![
                vec![SplitPair {
                    home: 0,
                    away: 3,
                    matrix: false,
                }],
                vec![
                    SplitPair {
                        home: 1,
                        away: 2,
                        matrix: true,
                    },
                    SplitPair {
                        home: 3,
                        away: 0,
                        matrix: false,
                    },
                ],
                vec![],
            ],
            weeks: Some((0..9).collect()),
            stages: vec![
                SplitStage {
                    first_day: 0,
                    groups: vec![SplitGroup {
                        first: 0,
                        size: 4,
                        points: PointsRule::HeadToHeadHalf,
                    }],
                    reset: true,
                    keep: true,
                    rows: false,
                    wins: false,
                    hosts: Some(vec![vec![0, 1, 0, 1]; 4]),
                    places: Some(vec![3, 2, 1, 0]),
                    members: None,
                    stage_title: Some(0),
                    table: Some(2),
                    annual: true,
                },
                SplitStage {
                    first_day: 2,
                    groups: vec![
                        SplitGroup {
                            first: 0,
                            size: 2,
                            points: PointsRule::HalfDown,
                        },
                        SplitGroup {
                            first: 2,
                            size: 2,
                            points: PointsRule::FromZero,
                        },
                    ],
                    reset: false,
                    keep: false,
                    rows: true,
                    wins: true,
                    hosts: None,
                    places: None,
                    members: Some(vec![0, 1, 1, 0]),
                    stage_title: None,
                    table: None,
                    annual: false,
                },
            ],
        };
        let bytes = encode(&split, 7).expect("a table");
        assert_eq!(bytes.len() % ALIGN, 0);
        assert_eq!(bytes[0], 7);
        assert_eq!(decode(&bytes), Ok(split));
    }

    #[test]
    fn a_table_the_compiler_does_not_write_does_not_read() {
        let mut long = COUNTRY_37.to_vec();
        long.push(0);
        assert_eq!(
            decode(&long),
            Err(TableError::Length {
                stated: 296,
                len: 297
            })
        );
        assert!(matches!(
            decode(&COUNTRY_37[..10]),
            Err(TableError::PastBytes { at: 14, len: 10 })
        ));
        let changed = |at: usize, value: u8| {
            let mut bytes = COUNTRY_37;
            bytes[at] = value;
            decode(&bytes)
        };
        let unexpected = |at| {
            Err(TableError::Unexpected {
                at,
                value: 0,
                what: "",
            })
        };
        let what_free = |result: Result<LeagueSplit, TableError>| match result {
            Err(TableError::Unexpected { at, .. }) => unexpected(at),
            other => other,
        };
        // A stage's flags, groups, reserved bytes, a points rule, a pair's flags, annual.
        for (at, value) in [
            (18, 0x40),
            (17, 5),
            (19, 1),
            (41, 1),
            (22, 5),
            (62, 2),
            (40, 2),
        ] {
            assert_eq!(what_free(changed(at, value)), unexpected(at), "byte {at}");
        }
        // The places' flag without its places, and places without their flag.
        assert_eq!(what_free(changed(18, FLAG_PLACES)), unexpected(18));
        assert_eq!(what_free(changed(16 + PLACES, 60)), unexpected(18));
        let no_stage = LeagueSplit {
            stages: Vec::new(),
            ..decode(&COUNTRY_37).expect("a table")
        };
        assert_eq!(
            encode(
                &LeagueSplit {
                    weeks: Some(vec![0; 38]),
                    ..no_stage.clone()
                },
                0
            ),
            Err(TableError::Unwritable("weeks without a stage"))
        );
        let five_groups = LeagueSplit {
            stages: vec![SplitStage {
                groups: vec![
                    SplitGroup {
                        first: 0,
                        size: 1,
                        points: PointsRule::Kept,
                    };
                    5
                ],
                ..decode(&COUNTRY_37).expect("a table").stages[0].clone()
            }],
            ..no_stage
        };
        assert!(matches!(
            encode(&five_groups, 0),
            Err(TableError::Unwritable(_))
        ));
        // A stage title or table of 255: its byte (+ 1) none.
        let mut titled = decode(&COUNTRY_37).expect("a table");
        titled.stages[0].stage_title = Some(u8::MAX);
        assert_eq!(
            encode(&titled, 0),
            Err(TableError::Unwritable("a stage title of 255"))
        );
        titled.stages[0].stage_title = Some(u8::MAX - 1);
        assert!(encode(&titled, 0).is_ok());
        titled.stages[0].table = Some(u8::MAX);
        assert_eq!(
            encode(&titled, 0),
            Err(TableError::Unwritable("a stage table of 255"))
        );
    }
}
