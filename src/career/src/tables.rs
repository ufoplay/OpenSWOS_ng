//! The career's tables (upstream's data, the original's): a price step's value index
//! (`_avgTeamValues`), a value index's base in thousands of pounds (`_avgTeamValueBases`), a
//! price step's form divisor (`kPlayerAgeToFormDivisorTable`); a trialist's skills
//! (`_trialistSkillDistribution`, `_trialistSkillTemplates`, `_trialistSkillBitMasks`); a new
//! trialist's position (`trialPlayerPositionTable`), the positions a leaving player's place is
//! taken by (`replPosSearchOrderTable`); a starter's form's changes after a match
//! (`_playerFormDeltaRandomTable`).

/// Each price step's value index (src/swos_data_bulk_imports.c `_avgTeamValues`, signed
/// bytes): the original's 50 steps, then a team's average's further ones.
pub const VALUE_INDICES: [i8; 131] = [
    5, 5, 6, 8, 10, 13, 15, 17, 20, 21, 23, 25, 26, 28, 30, 32, 34, 35, 37, 38, 39, 40, 41, 42, 43,
    44, 45, 47, 48, 49, 51, 53, 54, 56, 57, 58, 59, 61, 62, 63, 65, 66, 67, 68, 69, 70, 71, 73, 76,
    76, 0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12,
    12, 13, 13, 14, 15, 16, 17, 17, 18, 18, 19, 20, 21, 22, 23, 24, 25, 25, 26, 27, 27, 28, 29, 30,
    31, 31, 32, 33, 34, 34, 35, 36, 37, 38, 38, 39, 39, 40, 41, 42, 43, 44, 45, 46, 47, 47, 48, 48,
    49, 49, 49, 49, 49,
];

/// Each value index's base, in thousands of pounds (src/swos_amiga_data_imports.c
/// `_avgTeamValueBases`).
pub const VALUE_BASES: [u16; 92] = [
    0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100, 110, 120,
    130, 140, 150, 160, 170, 180, 190, 200, 225, 250, 275, 300, 350, 400, 450, 500, 550, 600, 650,
    700, 750, 800, 850, 900, 950, 1000, 1100, 1200, 1300, 1400, 1500, 1600, 1700, 1800, 1900, 2000,
    2250, 2500, 2750, 3000, 3500, 4000, 4500, 5000, 6000, 7000, 8000, 9000, 10_000, 11_000, 12_000,
    13_000, 14_000, 15_000, 16_000, 17_000, 18_000, 19_000, 20_000, 21_000, 22_000, 23_000, 24_000,
    25_000, 26_000, 27_000, 28_000, 29_000, 30_000,
];

/// Each price step's form divisor (src/career_status.c `kPlayerAgeToFormDivisorTable`, which
/// upstream indexes by the price byte, its name notwithstanding): a dearer player's form moves
/// his value less.
pub const FORM_DIVISORS: [u8; 50] = [
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 6, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 8, 8, 8,
    8, 8, 8, 9, 9, 9, 10, 10, 12, 12, 12, 15, 15, 15, 15, 15, 15, 15,
];

/// A trialist's skill's draw: the chance in 100 of each step, from -90 % (src/swos_data_bulk_imports.c
/// `_trialistSkillDistribution`, its last a stop).
pub(crate) const TRIALIST_DISTRIBUTION: [u8; 20] = [
    1, 1, 2, 2, 3, 4, 5, 8, 14, 20, 14, 8, 5, 4, 3, 2, 2, 1, 1, 0,
];

/// A trialist's skills by his skill level (16) and position (8): four bytes each, his passing,
/// velocity and heading, tackling and control, speed and finishing, a goalkeeper's last his price
/// (`_trialistSkillTemplates`).
pub(crate) const TRIALIST_TEMPLATES: [u8; 512] = [
    0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 16, 0, 0, 1, 0,
    16, 0, 0, 0, 4, 0, 1, 17, 16, 1, 0, 32, 2, 0, 16, 33, 0, 0, 0, 16, 16, 1, 16, 16, 16, 2, 16,
    16, 0, 1, 2, 16, 1, 0, 0, 0, 6, 1, 1, 33, 17, 2, 16, 0, 16, 1, 18, 32, 16, 0, 1, 1, 65, 0, 0,
    33, 17, 3, 0, 1, 0, 0, 16, 17, 18, 0, 0, 0, 8, 1, 32, 33, 64, 1, 1, 49, 33, 2, 33, 16, 0, 1, 1,
    49, 33, 2, 33, 2, 16, 2, 33, 48, 1, 1, 19, 1, 17, 0, 0, 0, 11, 1, 2, 65, 19, 1, 16, 67, 64, 1,
    3, 18, 50, 2, 16, 49, 32, 1, 19, 3, 49, 2, 34, 32, 19, 1, 21, 18, 34, 0, 0, 0, 14, 1, 20, 66,
    49, 0, 16, 83, 50, 1, 34, 19, 50, 3, 34, 18, 48, 1, 19, 36, 20, 3, 17, 99, 32, 1, 34, 17, 38,
    0, 0, 0, 16, 1, 17, 99, 51, 2, 33, 50, 98, 3, 37, 65, 17, 1, 33, 21, 113, 3, 33, 51, 49, 4, 50,
    80, 20, 1, 50, 51, 36, 0, 0, 0, 19, 2, 33, 82, 114, 3, 53, 49, 65, 2, 51, 115, 19, 1, 36, 37,
    52, 2, 33, 22, 114, 6, 19, 65, 33, 2, 51, 67, 37, 0, 0, 0, 24, 3, 49, 82, 114, 3, 37, 98, 66,
    2, 51, 101, 51, 3, 49, 50, 98, 2, 53, 39, 68, 4, 34, 100, 66, 2, 38, 68, 38, 0, 0, 0, 28, 2,
    67, 116, 100, 4, 35, 66, 114, 2, 71, 115, 52, 4, 36, 51, 115, 2, 66, 55, 116, 7, 68, 97, 50, 4,
    55, 35, 53, 0, 0, 0, 31, 5, 67, 83, 115, 2, 66, 116, 116, 5, 55, 113, 53, 4, 53, 70, 98, 3, 65,
    87, 117, 7, 82, 115, 52, 2, 54, 52, 71, 0, 0, 0, 35, 5, 54, 115, 116, 4, 65, 116, 116, 3, 87,
    117, 85, 4, 84, 53, 115, 4, 50, 103, 117, 7, 83, 116, 68, 5, 71, 52, 55, 0, 0, 0, 38, 5, 84,
    117, 116, 5, 83, 117, 117, 4, 87, 117, 102, 5, 86, 55, 117, 4, 69, 87, 116, 7, 69, 117, 83, 5,
    87, 84, 87, 0, 0, 0, 41, 6, 102, 116, 118, 5, 86, 117, 115, 5, 71, 118, 69, 5, 70, 103, 118, 6,
    86, 87, 117, 7, 86, 118, 99, 5, 87, 102, 87, 0, 0, 0, 46, 6, 102, 118, 118, 6, 102, 118, 118,
    6, 103, 118, 102, 6, 102, 103, 118, 6, 102, 103, 118, 7, 102, 118, 102, 6, 103, 102, 103, 0, 0,
    0, 48, 7, 119, 118, 118, 7, 103, 119, 119, 7, 119, 118, 118, 7, 119, 119, 119, 7, 118, 119,
    119, 7, 119, 119, 102, 6, 119, 118, 103,
];

/// The bits a trialist's skills take besides his template's, by his position, as the template
/// (`_trialistSkillBitMasks`).
pub(crate) const TRIALIST_MASKS: [u8; 32] = [
    0, 0, 0, 0, 0, 0, 128, 128, 0, 0, 128, 128, 0, 8, 128, 0, 0, 0, 8, 128, 0, 0, 8, 128, 8, 0,
    128, 0, 0, 8, 0, 8,
];

/// A new trialist's position by a draw of 11 (src/career_status.c `trialPlayerPositionTable`:
/// 0 the goalkeeper to 7 the striker; its last never drawn).
pub(crate) const TRIAL_POSITIONS: [u8; 12] = [3, 3, 6, 6, 7, 7, 0, 1, 2, 4, 5, 0];

/// The positions, in turn, whose players take a leaving player's place, by his position
/// (src/teams.c `replPosSearchOrderTable`, each row's 0xFF end left out).
pub(crate) const REPLACEMENT_ORDERS: [[u8; 8]; 8] = [
    [0, 3, 6, 7, 1, 2, 4, 5],
    [1, 3, 2, 4, 6, 5, 7, 0],
    [2, 3, 1, 5, 6, 4, 7, 0],
    [3, 1, 2, 6, 4, 5, 7, 0],
    [4, 6, 5, 3, 1, 2, 7, 0],
    [5, 6, 4, 3, 2, 1, 7, 0],
    [6, 4, 5, 3, 1, 2, 7, 0],
    [7, 6, 4, 5, 3, 1, 2, 0],
];

/// The positions, in turn, whose cheapest player of a buying club takes the place of the club's
/// player it buys, by his position (src/player_data.c `_transferReplacementPriorityTable`, each
/// row's 0xFF end left out).
pub(crate) const TRANSFER_REPLACEMENT_ORDERS: [[u8; 8]; 8] = [
    [0, 3, 6, 7, 1, 2, 4, 5],
    [1, 3, 6, 7, 4, 2, 5, 0],
    [2, 3, 6, 7, 5, 1, 4, 0],
    [3, 6, 7, 1, 2, 4, 5, 0],
    [4, 6, 3, 7, 1, 5, 2, 0],
    [5, 6, 3, 7, 2, 4, 1, 0],
    [6, 3, 7, 4, 5, 1, 2, 0],
    [7, 6, 3, 4, 5, 1, 2, 0],
];

/// A starter's form's change after a match by how far his match value is off his expected one
/// (18 rows, 0 to 17 steps) and a draw of 8 (src/swos_data_bulk_imports.c
/// `_playerFormDeltaRandomTable`): up when above it, down when below.
pub const FORM_DELTAS: [u8; 144] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0,
    0, 1, 1, 1, 1, 0, 0, 0, 1, 1, 1, 1, 1, 0, 0, 0, 2, 1, 1, 1, 1, 0, 0, 0, 2, 1, 1, 1, 1, 1, 0, 0,
    2, 1, 1, 1, 1, 1, 0, 0, 2, 2, 1, 1, 1, 1, 0, 0, 2, 2, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 2, 2, 2,
    0, 0, 1, 1, 1, 2, 2, 2, 0, 1, 1, 1, 1, 2, 2, 2, 0, 1, 1, 1, 1, 2, 2, 2, 0, 1, 1, 1, 1, 2, 2, 3,
    0, 1, 1, 1, 1, 2, 2, 3, 0, 1, 1, 1, 2, 2, 2, 3,
];
