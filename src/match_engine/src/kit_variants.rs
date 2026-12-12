//! The kit colours' variants as the match reads them (upstream src/kit_variants.c; its tables
//! src/kit_variants_table.inc, generated from scripts/kit_variants/kit_variants.json): a colour
//! byte's base colour (its low nibble, 0 to 9) and variant (its high nibble, 1 to 15, none 0; the
//! World 2026-27 data's 10 the purple variant of burgundy), a shirt's pattern's base (its low
//! nibble, 0 to 3), and the two rules of a clash: the original's tables, read by each colour's
//! legacy colour, or the extended rule's likeness of every colour. The variants' colours, names,
//! menus and palette entries are the view's.

/// The base colours (`KIT_BASE_COLOURS`): grey to yellow.
const BASE_COLOURS: u8 = 10;

/// The variants (`KIT_VARIANT_COUNT`).
const VARIANT_COUNT: usize = 40;

/// The colour indices: the base colours, then the variants (`KIT_COLOUR_COUNT`).
const COLOUR_COUNT: usize = 50;

/// The World 2026-27 data's purple (colour 10, the SWOS 96/97 Mod's), the legacy purple; as a
/// variant, burgundy's fifth (`KIT_LEGACY_PURPLE_BASE`, `KIT_LEGACY_PURPLE_VAR`).
const LEGACY_PURPLE: u8 = 10;

/// See [`LEGACY_PURPLE`].
const PURPLE_VARIANT: (u8, u8) = (6, 5);

/// A colour byte's low nibble (its base colour), a shirt type's (its pattern's).
const LOW_NIBBLE: u8 = 0x0F;

/// A nibble's bits.
const NIBBLE_BITS: u8 = 4;

/// The original's patterns: plain to hoops (`KitPattern_Base`: a low nibble past them plain).
const LAST_PATTERN: u8 = 3;

/// A team record's first kit's first byte, then its second kit's (`prShirtType`, `secShirtType`):
/// each its shirt type, then its colours ([`KIT_COLOURS`]).
pub(crate) const KITS_AT: [usize; 2] = [26, 31];

/// A kit's colour bytes, after its shirt type: its stripes', main colour's, shorts', socks'.
const KIT_COLOURS: usize = 4;

/// The variants, in their colour indices' order (from [`BASE_COLOURS`] on): each one's base
/// colour and its number within it (`kKitVariants`' `base`, `var`; their colours and names the
/// view's).
const VARIANTS: [(u8, u8); VARIANT_COUNT] = [
    (0, 1), // silver
    (0, 2), // dark grey
    (1, 1), // cream
    (2, 1), // anthracite
    (2, 2), // graphite
    (3, 1), // neon orange
    (3, 2), // copper
    (3, 3), // light orange
    (3, 4), // apricot
    (4, 1), // coral
    (4, 2), // salmon
    (4, 3), // carmine
    (4, 4), // dark red
    (5, 1), // royal blue
    (5, 2), // steel blue
    (5, 3), // teal
    (5, 4), // azure
    (5, 5), // navy
    (6, 1), // chocolate
    (6, 2), // brown
    (6, 3), // fuchsia
    (6, 4), // purple
    (6, 5), // violet
    (6, 6), // neon pink
    (6, 7), // lilac
    (6, 8), // pink
    (7, 1), // sky blue
    (7, 2), // cyan
    (8, 1), // neon green
    (8, 2), // lime
    (8, 3), // mint
    (8, 4), // turquoise
    (8, 5), // emerald
    (8, 6), // dark green
    (9, 1), // neon yellow
    (9, 2), // lemon
    (9, 3), // beige
    (9, 4), // mustard
    (9, 5), // gold
    (9, 6), // olive
];

/// Each colour index's likeness to every colour index under the extended rule (`kKitSimilar`:
/// bit `b` of row `a` set when their CIEDE2000 difference is below 36, `KIT_SIMILAR_BELOW`).
const SIMILAR: [u64; COLOUR_COUNT] = [
    0x0003_EFBE_C63F_9D9B, // grey
    0x0001_F3FC_001C_1783, // white
    0x0000_0801_3B40_6844, // black
    0x0001_C008_007F_8819, // orange
    0x0000_0008_607F_8859, // red
    0x0000_0003_CF80_6860, // blue
    0x0000_0001_F9E0_6874, // burgundy
    0x0000_023E_C680_0C83, // light blue
    0x0003_F7C0_0000_1303, // green
    0x0001_F1C0_0004_1302, // yellow
    0x0000_433E_841C_1C83, // silver
    0x0002_CE15_F7E9_ECFD, // dark grey
    0x0001_F7E0_0016_1703, // cream
    0x0002_0801_FF80_6864, // anthracite
    0x0000_0801_FFE0_6864, // graphite
    0x0000_C008_607F_8819, // neon orange
    0x0003_C000_307F_8819, // copper
    0x0001_E000_001F_9019, // light orange
    0x0001_F088_001F_961B, // apricot
    0x0001_C00C_407F_8C1B, // coral
    0x0001_C00E_403F_941B, // salmon
    0x0000_000F_F079_C859, // carmine
    0x0000_0001_7069_C85C, // dark red
    0x0000_0001_CF80_68E0, // royal blue
    0x0000_0001_9F80_6864, // steel blue
    0x0000_0A11_8F80_68A5, // teal
    0x0000_0234_8780_6CA1, // azure
    0x0000_0001_9B80_6064, // navy
    0x0000_0001_3961_6844, // chocolate
    0x0002_8800_3061_E854, // brown
    0x0000_000F_C0F8_E8F1, // fuchsia
    0x0000_000F_CFA0_6CE1, // purple
    0x0000_0003_DBE0_6864, // violet
    0x0000_000F_C030_04A1, // neon pink
    0x0000_001E_C438_0C83, // lilac
    0x0000_000E_C03C_849B, // pink
    0x0000_0234_0600_0C83, // sky blue
    0x0000_0330_0400_1483, // cyan
    0x0001_F5C0_0000_1302, // neon green
    0x0003_F7C0_0004_1303, // lime
    0x0000_77E0_0000_1703, // mint
    0x0002_4FB0_0600_1D83, // turquoise
    0x0002_FFC0_0000_1901, // emerald
    0x0002_0E00_2200_6805, // dark green
    0x0001_F5C0_0004_1302, // neon yellow
    0x0001_F5C0_0006_1303, // lemon
    0x0003_F7C0_001F_9F0B, // beige
    0x0003_F4C0_201F_9B0B, // mustard
    0x0003_F0C0_001F_130B, // gold
    0x0003_CE80_2001_2901, // olive
];

/// How two kits' colours are judged alike (`KitVariants_MatchRule`; the settings' `kit_colours`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum KitRule {
    /// The original's tables (`KIT_RULE_ORIGINAL`), by each colour's legacy colour.
    Original,
    /// Every colour by its CIEDE2000 likeness (`KIT_RULE_EXTENDED`), upstream's default.
    #[default]
    Extended,
}

/// Whether `colour` is the legacy purple, or its variant (upstream `is_purple`).
const fn is_purple(colour: u8) -> bool {
    colour == LEGACY_PURPLE
        || (colour & LOW_NIBBLE == PURPLE_VARIANT.0 && colour >> NIBBLE_BITS == PURPLE_VARIANT.1)
}

/// The base colour of colour byte `colour` (upstream `KitColour_Base`): its low nibble (the legacy
/// purple's burgundy), none past the base colours' grey.
#[must_use]
pub const fn base(colour: u8) -> u8 {
    let base = if colour == LEGACY_PURPLE {
        PURPLE_VARIANT.0
    } else {
        colour & LOW_NIBBLE
    };
    if base < BASE_COLOURS { base } else { 0 }
}

/// The original's colour of colour byte `colour` (upstream `KitColour_Legacy`): the legacy
/// purple for it or its variant, else its base colour; within the original's tables.
#[must_use]
pub(crate) const fn legacy(colour: u8) -> u8 {
    if is_purple(colour) {
        LEGACY_PURPLE
    } else {
        base(colour)
    }
}

/// The variant of colour byte `colour` (upstream `KitColour_Var`): its high nibble (the legacy
/// purple's burgundy's fifth), none past the base colours.
#[must_use]
pub const fn variant(colour: u8) -> u8 {
    if colour == LEGACY_PURPLE {
        PURPLE_VARIANT.1
    } else if colour & LOW_NIBBLE < BASE_COLOURS {
        colour >> NIBBLE_BITS
    } else {
        0
    }
}

/// The colour byte of base colour `base` and variant `variant` (upstream `KitColour_Make`): none
/// past the base colours.
#[must_use]
pub const fn make(base: u8, variant: u8) -> u8 {
    if base < BASE_COLOURS {
        base | (variant & LOW_NIBBLE) << NIBBLE_BITS
    } else {
        0
    }
}

/// Colour byte `colour` as it is kept (upstream `KitColour_Normal`): its base colour and variant
/// (the legacy purple as its variant).
#[must_use]
pub const fn normal(colour: u8) -> u8 {
    make(base(colour), variant(colour))
}

/// Team `record`'s kit bytes as they are kept once read from any file (upstream
/// `KitVariants_NormaliseTeam`): each colour [`normal`], each shirt type its original's pattern
/// and its extension (`KitPattern_Base`, `KitPattern_Ext`).
pub fn normalise_team(record: &mut [u8]) {
    for at in KITS_AT {
        let shirt_type = record[at];
        record[at] = pattern_base(shirt_type) | shirt_type >> NIBBLE_BITS << NIBBLE_BITS;
        for colour in &mut record[at + 1..=at + KIT_COLOURS] {
            *colour = normal(*colour);
        }
    }
}

/// The original's pattern of shirt type `shirt_type` (upstream `KitPattern_Base`): its low nibble,
/// plain past hoops.
#[must_use]
pub(crate) const fn pattern_base(shirt_type: u8) -> u8 {
    let pattern = shirt_type & LOW_NIBBLE;
    if pattern <= LAST_PATTERN { pattern } else { 0 }
}

/// The colour index of colour byte `colour` (upstream `KitVariants_ColourIndex`): its base colour
/// with no variant, a known variant's index after the base colours, an unknown variant's base
/// colour; none for a low nibble past the base colours.
#[must_use]
pub(crate) fn colour_index(colour: u8) -> Option<usize> {
    let (base, variant) = if colour == LEGACY_PURPLE {
        PURPLE_VARIANT
    } else {
        (colour & LOW_NIBBLE, colour >> NIBBLE_BITS)
    };
    if base >= BASE_COLOURS {
        return None;
    }
    if variant == 0 {
        return Some(usize::from(base));
    }
    let known = VARIANTS
        .iter()
        .position(|&pair| pair == (base, variant))
        .map(|at| usize::from(BASE_COLOURS) + at);
    Some(known.unwrap_or(usize::from(base)))
}

/// Whether colour bytes `one` and `two` look alike under the extended rule (upstream
/// `KitVariants_Similar`): their colour indices' likeness, none for a colour of no index.
#[must_use]
pub(crate) fn similar(one: u8, two: u8) -> bool {
    match (colour_index(one), colour_index(two)) {
        (Some(one), Some(two)) => (SIMILAR[one] >> two) & 1 != 0,
        (None, _) | (_, None) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original's tables' purple and maroon, as colours (the purple's legacy colour 10).
    const BURGUNDY: u8 = 6;

    #[test]
    fn a_colour_byte_is_its_base_and_variant() {
        assert_eq!((base(0x23), legacy(0x23)), (3, 3), "copper: orange");
        assert_eq!(
            (base(LEGACY_PURPLE), legacy(LEGACY_PURPLE)),
            (BURGUNDY, LEGACY_PURPLE)
        );
        assert_eq!(legacy(0x56), LEGACY_PURPLE, "the purple variant");
        assert_eq!((base(0x0C), legacy(0x0C)), (0, 0), "past the base colours");
        assert_eq!(pattern_base(0x12), 2);
        assert_eq!(pattern_base(0x07), 0);
    }

    #[test]
    fn a_colour_byte_is_kept_as_its_base_and_variant() {
        assert_eq!(
            (variant(LEGACY_PURPLE), normal(LEGACY_PURPLE)),
            (5, 0x56),
            "the legacy purple: burgundy's fifth"
        );
        assert_eq!((variant(0x23), normal(0x23)), (2, 0x23), "copper");
        assert_eq!(
            (variant(0x1B), normal(0x1B)),
            (0, 0),
            "past the base colours"
        );
        assert_eq!(make(BURGUNDY, 0x15), 0x56, "a variant's nibble");
        assert_eq!(make(10, 1), 0, "past the base colours");
    }

    #[test]
    fn a_team_s_kits_are_kept_normal() {
        let mut record = [0xEE; 40];
        record[26..36].copy_from_slice(&[0x12, 10, 0x23, 0x0C, 4, 0x07, 1, 2, 3, 0x56]);
        normalise_team(&mut record);
        assert_eq!(
            record[26..36],
            [0x12, 0x56, 0x23, 0, 4, 0, 1, 2, 3, 0x56],
            "a pattern past hoops plain, its extension kept"
        );
        assert_eq!(
            (record[25], record[36]),
            (0xEE, 0xEE),
            "the kits' bytes alone"
        );
    }

    #[test]
    fn a_colour_s_index_is_its_base_s_or_its_variant_s() {
        assert_eq!(colour_index(5), Some(5));
        assert_eq!(colour_index(0x10), Some(10), "silver, the first variant");
        assert_eq!(colour_index(LEGACY_PURPLE), colour_index(0x56));
        assert_eq!(
            colour_index(0x56),
            Some(32),
            "the legacy purple: burgundy's fifth variant, upstream's violet"
        );
        assert_eq!(colour_index(0xF3), Some(3), "an unknown variant: its base");
        assert_eq!(colour_index(0x0B), None);
    }

    #[test]
    fn the_likeness_is_each_colour_s_own_and_both_ways() {
        for (one, row) in SIMILAR.iter().enumerate() {
            assert_eq!((row >> one) & 1, 1, "{one} like itself");
            for (two, other) in SIMILAR.iter().enumerate() {
                assert_eq!((row >> two) & 1, (other >> one) & 1, "{one}, {two}");
            }
        }
        assert!(similar(1, 0x21), "white and cream");
        assert!(!similar(2, 1), "black and white");
        assert!(!similar(0x0B, 0x0B), "no colour");
    }
}
