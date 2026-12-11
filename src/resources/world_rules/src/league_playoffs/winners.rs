//! Where a SEASON WINNERS title's winner comes from (upstream src/world_winners.c's sources, the
//! SWOS 96/97 Mod's `fmtgame.win_lines` codes as scripts/world_import.py bakes them: a letter,
//! then upper-case hexadecimal digits, one a digit, two a byte).

use std::fmt;

use thiserror::Error;

/// A source's letter: the table's 1st (`'L' hh dd`).
const TABLE: u8 = b'L';
/// A stage table's 1st (`'S' k hh dd`).
const STAGE_TABLE: u8 = b'S';
/// A play-off's contest (`'K' pi`).
const PLAY_OFF: u8 = b'K';
/// A stage title decided mid-season (`'D' s pi ss`).
const STAGE_TITLE: u8 = b'D';
/// A title seed's play-off (`'Q' r pi`).
const TITLE_SEED: u8 = b'Q';
/// A play-off's tie (`'T' pi tt`).
const TIE: u8 = b'T';
/// The Italian rules' contest (`'P' k`).
const ITALIAN: u8 = b'P';
/// The state championship (`'C'`).
const STATE_CHAMPIONSHIP: u8 = b'C';

/// A hexadecimal digit's value range: `0`..`9` from 0, `A`..`F` from 10 (upstream `hex`).
const DECIMAL_DIGITS: u8 = 10;
/// A digit's bits (`hex2`: the high digit shifted by them).
const DIGIT_BITS: u32 = 4;

/// A SEASON WINNERS title's source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WinnersSource {
    /// The table's 1st once it has played `matches` (`'L' hh dd`); last season's, the entry of
    /// a division's 1st of index `index`.
    Table {
        /// `hh`.
        matches: u8,
        /// `dd`.
        index: u8,
    },
    /// Stage table `table`'s 1st once the league has played `days` (`'S' k hh dd`, the stage
    /// bank); last season's as [`Self::Table`].
    StageTable {
        /// `k`, a digit.
        table: u8,
        /// `hh`.
        days: u8,
        /// `dd`.
        index: u8,
    },
    /// Play-off `play_off`'s contest of the career club, its last tie's winner (`'K' pi`).
    PlayOff {
        /// `pi`.
        play_off: u8,
    },
    /// Stage title `stage` decided mid-season, else as [`Self::PlayOff`]; in progress after
    /// `days` days, 255 never (`'D' s pi ss`).
    StageTitle {
        /// `s`, a digit.
        stage: u8,
        /// `pi`.
        play_off: u8,
        /// `ss`.
        days: u8,
    },
    /// A title seed's play-off, as [`Self::PlayOff`], or its champion when one club won both
    /// tournaments under rule `rule` (`'Q' r pi`).
    TitleSeed {
        /// `r`, a digit.
        rule: u8,
        /// `pi`.
        play_off: u8,
    },
    /// Tie `tie`'s winner of play-off `play_off` (`'T' pi tt`: the MLS's conference finals).
    Tie {
        /// `pi`.
        play_off: u8,
        /// `tt`.
        tie: u8,
    },
    /// The Italian rules' contest `contest` of the career club (`'P' k`: 1, 2 the club
    /// relegated, 3).
    Italian {
        /// `k`, a digit.
        contest: u8,
    },
    /// The state championship's winner (`'C'`).
    StateChampionship,
}

/// A source that is not one.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error(
    "\"{0}\" is not a SEASON WINNERS source (a letter of LSKDQTPC, then its hexadecimal digits)"
)]
pub struct WinnersSourceError(pub String);

/// The digits after a source's letter, read in turn.
struct Digits<'a>(&'a [u8]);

impl Digits<'_> {
    /// The next digit's value (upstream `hex`), none for no upper-case hexadecimal digit.
    fn digit(&mut self) -> Option<u8> {
        let (&first, rest) = self.0.split_first()?;
        self.0 = rest;
        match first {
            b'0'..=b'9' => Some(first - b'0'),
            b'A'..=b'F' => Some(first - b'A' + DECIMAL_DIGITS),
            _ => None,
        }
    }

    /// The next two digits' byte (upstream `hex2`).
    fn byte(&mut self) -> Option<u8> {
        Some(self.digit()? << DIGIT_BITS | self.digit()?)
    }
}

impl WinnersSource {
    /// The source of letter `letter`, its digits read from `digits`: none for another letter
    /// or a digit missing.
    fn read(letter: u8, digits: &mut Digits<'_>) -> Option<Self> {
        Some(match letter {
            TABLE => Self::Table {
                matches: digits.byte()?,
                index: digits.byte()?,
            },
            STAGE_TABLE => Self::StageTable {
                table: digits.digit()?,
                days: digits.byte()?,
                index: digits.byte()?,
            },
            PLAY_OFF => Self::PlayOff {
                play_off: digits.byte()?,
            },
            STAGE_TITLE => Self::StageTitle {
                stage: digits.digit()?,
                play_off: digits.byte()?,
                days: digits.byte()?,
            },
            TITLE_SEED => Self::TitleSeed {
                rule: digits.digit()?,
                play_off: digits.byte()?,
            },
            TIE => Self::Tie {
                play_off: digits.byte()?,
                tie: digits.byte()?,
            },
            ITALIAN => Self::Italian {
                contest: digits.digit()?,
            },
            STATE_CHAMPIONSHIP => Self::StateChampionship,
            _ => return None,
        })
    }
}

impl TryFrom<&str> for WinnersSource {
    type Error = WinnersSourceError;

    /// The source `text` writes; refused when its letter is none of the codes', a digit is
    /// missing or not upper-case hexadecimal, or more follow.
    fn try_from(text: &str) -> Result<Self, Self::Error> {
        let fault = || WinnersSourceError(text.to_owned());
        let (&letter, rest) = text.as_bytes().split_first().ok_or_else(fault)?;
        let mut digits = Digits(rest);
        Self::read(letter, &mut digits)
            .filter(|_| digits.0.is_empty())
            .ok_or_else(fault)
    }
}

impl fmt::Display for WinnersSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let letter = |code: u8| char::from(code);
        match *self {
            Self::Table { matches, index } => {
                write!(f, "{}{matches:02X}{index:02X}", letter(TABLE))
            }
            Self::StageTable { table, days, index } => {
                write!(f, "{}{table:X}{days:02X}{index:02X}", letter(STAGE_TABLE))
            }
            Self::PlayOff { play_off } => write!(f, "{}{play_off:02X}", letter(PLAY_OFF)),
            Self::StageTitle {
                stage,
                play_off,
                days,
            } => write!(
                f,
                "{}{stage:X}{play_off:02X}{days:02X}",
                letter(STAGE_TITLE)
            ),
            Self::TitleSeed { rule, play_off } => {
                write!(f, "{}{rule:X}{play_off:02X}", letter(TITLE_SEED))
            }
            Self::Tie { play_off, tie } => write!(f, "{}{play_off:02X}{tie:02X}", letter(TIE)),
            Self::Italian { contest } => write!(f, "{}{contest:X}", letter(ITALIAN)),
            Self::StateChampionship => write!(f, "{}", letter(STATE_CHAMPIONSHIP)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_source_reads_back_as_written() {
        for (text, source) in [
            (
                "L2E01",
                WinnersSource::Table {
                    matches: 0x2E,
                    index: 1,
                },
            ),
            (
                "S22C00",
                WinnersSource::StageTable {
                    table: 2,
                    days: 0x2C,
                    index: 0,
                },
            ),
            ("K02", WinnersSource::PlayOff { play_off: 2 }),
            (
                "D205FF",
                WinnersSource::StageTitle {
                    stage: 2,
                    play_off: 5,
                    days: 0xFF,
                },
            ),
            (
                "Q103",
                WinnersSource::TitleSeed {
                    rule: 1,
                    play_off: 3,
                },
            ),
            (
                "T000E",
                WinnersSource::Tie {
                    play_off: 0,
                    tie: 0x0E,
                },
            ),
            ("P2", WinnersSource::Italian { contest: 2 }),
            ("C", WinnersSource::StateChampionship),
        ] {
            assert_eq!(WinnersSource::try_from(text), Ok(source), "{text}");
            assert_eq!(source.to_string(), text);
        }
    }

    #[test]
    fn a_source_outside_the_codes_is_refused() {
        for text in ["", "K0", "K000", "Kab", "X00", "L2e01", "C0", "P"] {
            assert_eq!(
                WinnersSource::try_from(text),
                Err(WinnersSourceError(text.to_owned())),
                "{text}"
            );
        }
    }
}
