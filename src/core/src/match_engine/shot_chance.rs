//! The shot-chance tables a team's pointer reaches (upstream src/swos_globals.c
//! `_kGoalieSkill0Table` to `_kGoalieSkill7Table`, `_kGoalieSkillTables`; src/
//! swos_amiga_data_imports.c `_teamPlOfs24Table`): a goalkeeper's skill's, 0 to 7, or the
//! outfield players'. Each 30 words (upstream's `GoalieSkill`): its reach entries by a tick's
//! bits (`index`, from its sixth word) and its deflections' skill (`field_34`, `field_36`).

use super::portable::ShotChance;

/// A table's words.
pub const SHOT_CHANCE_WORDS: usize = 30;

/// The words before the reach entries (`GoalieSkill.index`).
pub const REACH_FIRST: usize = 5;

/// The reach entries.
pub const REACH_ENTRIES: usize = 16;

/// The word a deflection's strong speed is measured against (`field_34`).
pub const STRONG_DEFLECTION: usize = 26;

/// The word its medium speed is measured against (`field_36`).
pub const MEDIUM_DEFLECTION: usize = 27;

/// The outfield players' table (`_teamPlOfs24Table`).
const OUTFIELD: [i16; SHOT_CHANCE_WORDS] = [
    8, 0x400, 0x70, 0x320, 0x90, 7, 7, 7, 3, 4, 5, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 1, 6, 9, 4, 12, 1,
    6, 9, 4,
];

/// The goalkeepers' tables by skill (`_kGoalieSkillTables`).
const GOALIES: [[i16; SHOT_CHANCE_WORDS]; 8] = [
    [
        7, 0x1A8, -50, 0x340, 0xA0, 4, 5, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 3, 5, 8, 5, 11,
        2, 6, 8, 5,
    ],
    [
        6, 0x24C, -4, 0x360, 0xB0, 3, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 7, 7, 7, 4, 5, 7, 6, 10,
        3, 6, 7, 6,
    ],
    [
        5, 0x2F0, 0x2A, 0x380, 0xC0, 2, 3, 4, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 6, 7, 7, 5, 5, 6, 7, 9,
        4, 6, 6, 7,
    ],
    [
        4, 0x394, 0x58, 0x3A0, 0xD0, 1, 2, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5, 6, 7, 6, 5, 5, 8, 8,
        5, 6, 5, 8,
    ],
    [
        3, 0x438, 0x86, 0x3C0, 0xE0, 0, 1, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 5, 6, 6, 6, 4, 9, 7,
        6, 6, 4, 9,
    ],
    [
        2, 0x4DC, 0xB4, 0x3E0, 0xF0, 0, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 4, 5, 7, 6, 3, 10,
        6, 7, 6, 3, 10,
    ],
    [
        1, 0x580, 0xE2, 0x400, 0x100, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 3, 4, 8, 6, 2, 11,
        5, 8, 6, 2, 11,
    ],
    [
        0x63, 0x580, 0xE2, 0x400, 0x100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 9, 6, 1,
        12, 4, 9, 6, 1, 12,
    ],
];

impl ShotChance {
    /// Its words, none for a skill past the 8 tables.
    #[must_use]
    pub fn words(self) -> Option<&'static [i16; SHOT_CHANCE_WORDS]> {
        match self {
            Self::Outfield => Some(&OUTFIELD),
            Self::Goalie(skill) => GOALIES.get(usize::from(skill)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_are_the_skills_in_order() {
        assert_eq!(ShotChance::Goalie(0).words().map(|words| words[0]), Some(7));
        assert_eq!(
            ShotChance::Goalie(7).words().map(|words| words[0]),
            Some(0x63)
        );
        assert_eq!(
            ShotChance::Outfield.words().map(|words| words[REACH_FIRST]),
            Some(7)
        );
        assert_eq!(ShotChance::Goalie(8).words(), None);
    }
}
