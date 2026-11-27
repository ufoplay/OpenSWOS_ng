//! The career's tables (upstream's data, the original's): a price step's value index
//! (`_avgTeamValues`), a value index's base in thousands of pounds (`_avgTeamValueBases`), a
//! price step's form divisor (`kPlayerAgeToFormDivisorTable`).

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
