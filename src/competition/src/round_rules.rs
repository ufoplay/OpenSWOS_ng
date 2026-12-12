//! The byte of a round's rules in a competition's record (upstream `roundRuleFlags`): its
//! legs in bits 7-6, its extra time in bits 5-4, its penalties in bits 3-2.

use openswos_competitions_json_resource::RoundRules;

/// Two legs (legs 2).
pub(crate) const TWO_LEGS: u8 = 0x80;

/// Extra time when level (extra time 1).
pub(crate) const EXTRA_TIME: u8 = 0x10;

/// Penalties when level (penalties 1).
pub(crate) const PENALTIES: u8 = 0x04;

/// One match, a level match straight to penalties (`0x04`).
pub const ONE_MATCH_PENALTIES: u8 = PENALTIES;

/// One match, extra time then penalties (`0x14`).
pub const ONE_MATCH_EXTRA_TIME: u8 = EXTRA_TIME | PENALTIES;

/// Two legs, level after the second straight to penalties (`0x84`).
pub const TWO_LEGS_PENALTIES: u8 = TWO_LEGS | PENALTIES;

/// Two legs, level after the second extra time then penalties (`0x94`).
pub const TWO_LEGS_EXTRA_TIME: u8 = TWO_LEGS | EXTRA_TIME | PENALTIES;

/// A round's rules as a competition under way keeps them, a word each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RoundWords {
    /// Its legs.
    pub legs: u16,
    /// Its extra time.
    pub extra_time: u16,
    /// Its penalties.
    pub penalties: u16,
}

impl From<u8> for RoundWords {
    /// The words of the record's byte.
    fn from(byte: u8) -> Self {
        let rules = RoundRules::from(byte);
        Self {
            legs: rules.legs.value().into(),
            extra_time: rules.extra_time.value().into(),
            penalties: rules.penalties.value().into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_s_byte_splits_into_its_words() {
        let words = |legs, extra_time, penalties| RoundWords {
            legs,
            extra_time,
            penalties,
        };
        assert_eq!(RoundWords::from(TWO_LEGS), words(2, 0, 0));
        assert_eq!(RoundWords::from(ONE_MATCH_PENALTIES), words(0, 0, 1));
        assert_eq!(RoundWords::from(ONE_MATCH_EXTRA_TIME), words(0, 1, 1));
        assert_eq!(RoundWords::from(TWO_LEGS_PENALTIES), words(2, 0, 1));
        assert_eq!(RoundWords::from(TWO_LEGS_EXTRA_TIME), words(2, 1, 1));
        assert_eq!(RoundWords::from(0b1110_0111), words(3, 2, 1));
    }
}
