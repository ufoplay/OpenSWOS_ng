//! The teams' kits in the match (upstream src/team_colors.c's simulation half): each team file's
//! kits measured against the other's (`GetTeamKitsSimilarityFactor`, its stripes' look-alikes
//! measured again as a plain shirt), the first pair of kits not too alike worn
//! (`SetInGameTeamsPrimaryColors`: both first kits, the second team's second, the first's
//! second, both second), else the second team in one colour of its own, else in the first of
//! the tie-break colours unlike the first team's kit, else red against blue; a kit chosen
//! before the match worn as chosen (`SetInGameTeamsFirstKits`). The colours turned into the
//! match's (`ConvertTeamColor`). The purple kit's palette is the view's.

use thiserror::Error;

use openswos_hil_resource::DosKit;

use crate::sim::RECORD_LEN;

/// The shirts' patterns (`SHIRT_*`): plain, coloured sleeves, vertical and horizontal stripes.
const SHIRT_ORDINARY: u8 = 0;

/// See [`SHIRT_ORDINARY`].
const SHIRT_COLORED_SLEEVES: u8 = 1;

/// See [`SHIRT_ORDINARY`].
const SHIRT_VERTICAL_STRIPES: u8 = 2;

/// See [`SHIRT_ORDINARY`].
const SHIRT_HORIZONTAL_STRIPES: u8 = 3;

/// A team file's first kit's first byte, then its second kit's (`prShirtType`, `secShirtType`).
const KITS_AT: [usize; 2] = [26, 31];

/// The match's colour of each team colour (`_shirtColorTable`).
const SHIRT_COLOURS: [u8; 11] = [1, 2, 3, 6, 10, 11, 12, 13, 14, 15, 12];

/// Each colour's basic colours it clashes with, a bit a colour
/// (`_conflictingBasicTeamColorsTable`).
const BASIC_CLASHES: [u16; 11] = [
    0x01A1, 0x0002, 0x0164, 0x0218, 0x0058, 0x00A5, 0x0454, 0x00A1, 0x0105, 0x0208, 0x0440,
];

/// Each colour's shorts and stripes colours it clashes with (`_conflictingShortsTeamColorsTable`).
const SHORTS_CLASHES: [u16; 11] = [
    0x01A3, 0x0283, 0x0164, 0x0218, 0x0058, 0x00E5, 0x0474, 0x00A3, 0x0105, 0x020A, 0x0440,
];

/// Stripes measured as a plain shirt: their two colours (either way round) and the plain
/// colour (`_kitsSimilarityLookupTable`).
const STRIPES_AS_PLAIN: [[u8; 3]; 15] = [
    [1, 5, 7],
    [1, 2, 0],
    [4, 5, 6],
    [4, 9, 3],
    [1, 9, 9],
    [1, 7, 7],
    [1, 0, 0],
    [4, 3, 3],
    [4, 6, 6],
    [4, 2, 6],
    [0, 5, 7],
    [6, 3, 4],
    [2, 7, 5],
    [9, 5, 8],
    [9, 7, 8],
];

/// The colours the second team is tried in, in turn, when no kit will do
/// (`_teamKitTieBreakColors`).
const TIE_BREAK_COLOURS: [u8; 10] = [0x4, 0x5, 0x1, 0x7, 0x9, 0x0, 0x3, 0x6, 0x8, 0x2];

/// The last resort: the first team in red with white shorts, the second in blue with white.
const RED: u8 = 4;

/// See [`RED`].
const BLUE: u8 = 5;

/// See [`RED`].
const WHITE: u8 = 1;

/// Kits this alike or more clash (`11`).
const TOO_ALIKE: i16 = 11;

/// The likeness of kits whose shirts' two colours both clash, crossed or not: not alike at all.
const UNLIKE: u16 = 99;

/// The likeness of a plain shirt against sleeves, shorts and stripes crossing.
const SLEEVES_CROSSED: u16 = 88;

/// The likeness of two striped shirts whose shorts clash with the other's shirt.
const STRIPES_CROSSED: u16 = 77;

/// The likeness of two sleeved shirts whose stripes clash.
const SLEEVES_CLASH: u16 = 66;

/// The likeness's steps: patterns different, a plain shirt, a plain one-colour kit against
/// sleeves, a plain shirt against sleeves, a shirt's colours alike, a colour alike the shorts.
const PATTERNS_DIFFER: u16 = 4;

/// See [`PATTERNS_DIFFER`].
const PLAIN_SHIRT: u16 = 2;

/// See [`PATTERNS_DIFFER`].
const ONE_COLOUR: u16 = 6;

/// See [`PATTERNS_DIFFER`].
const PLAIN_AGAINST_SLEEVES: u16 = 1;

/// See [`PATTERNS_DIFFER`].
const SHIRTS_ALIKE: u16 = 5;

/// See [`PATTERNS_DIFFER`].
const SHORTS_ALIKE: u16 = 2;

/// The bits of a clash's mask a colour can index (`int`'s: past them the shift is undefined).
const CLASH_BITS: u8 = 32;

/// A team file's kit: its shirt's pattern, its colours (stripes, basic, shorts, socks).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileKit {
    /// The shirt's pattern (`SHIRT_*`).
    pub shirt_type: u8,
    /// The stripes' (a plain shirt's) colour.
    pub stripes: u8,
    /// The shirt's basic colour.
    pub basic: u8,
    /// The shorts' colour.
    pub shorts: u8,
    /// The socks' colour.
    pub socks: u8,
}

/// A team file's two kits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileKits {
    /// The first kit.
    pub primary: FileKit,
    /// The second.
    pub secondary: FileKit,
}

impl FileKits {
    /// The kits of a team file's record.
    #[must_use]
    pub fn of_record(record: &[u8; RECORD_LEN]) -> Self {
        let kit = |at: usize| FileKit {
            shirt_type: record[at],
            stripes: record[at + 1],
            basic: record[at + 2],
            shorts: record[at + 3],
            socks: record[at + 4],
        };
        Self {
            primary: kit(KITS_AT[0]),
            secondary: kit(KITS_AT[1]),
        }
    }
}

/// An in-game team's two kits, the match's colours (`TeamGame`'s `pr*` and `sec*`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GameKits {
    /// The kit worn.
    pub primary: DosKit,
    /// The other.
    pub secondary: DosKit,
}

/// Why the kits cannot be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum KitError {
    /// A colour past the colours' tables (upstream reads past them).
    #[error("colour {0} is past the kits' colours")]
    PastColours(u8),
}

/// Both in-game teams' kits from their files' (upstream `InitializeInGameTeamsAndStartGame`'s:
/// each team's second kit from its file's first, `SetTeamSecondaryColors`; then the kits worn,
/// `SetInGameTeamsPrimaryColors`, or a kit chosen before the match, `SetInGameTeamsFirstKits`).
///
/// # Errors
///
/// [`KitError`] when a colour upstream reads is past the colours' tables.
pub fn in_game_kits(
    top: &FileKits,
    bottom: &FileKits,
    chosen: bool,
) -> Result<[GameKits; 2], KitError> {
    let secondary = [game_kit(top.primary)?, game_kit(bottom.primary)?];
    let worn = if chosen {
        measure(top, bottom)?;
        [game_kit(top.primary)?, game_kit(bottom.primary)?]
    } else {
        worn_kits(top, bottom)?
    };
    Ok([0, 1].map(|at| GameKits {
        primary: worn[at],
        secondary: secondary[at],
    }))
}

/// The kits worn (upstream `SetInGameTeamsPrimaryColors`): the first pair not too alike, else the
/// second team in one colour of its own (its first kit's stripes, basic, shorts, its second's),
/// else the tie-break's.
fn worn_kits(top: &FileKits, bottom: &FileKits) -> Result<[DosKit; 2], KitError> {
    let alike = measure(top, bottom)?;
    let pairs = [
        (top.primary, bottom.primary),
        (top.primary, bottom.secondary),
        (top.secondary, bottom.primary),
        (top.secondary, bottom.secondary),
    ];
    for (likeness, (first, second)) in alike.into_iter().zip(pairs) {
        if likeness < TOO_ALIKE {
            return Ok([game_kit(first)?, game_kit(second)?]);
        }
    }
    let own = |kit: FileKit| {
        let mut colours = vec![kit.stripes];
        // Faithful to the original: the basic colour tried only after a stripes' colour not 0.
        if kit.stripes != 0 {
            colours.push(kit.basic);
        }
        colours.push(kit.shorts);
        colours
    };
    for colour in own(bottom.primary).into_iter().chain(own(bottom.secondary)) {
        if one_colour_likeness(colour, top.primary)? < TOO_ALIKE {
            return Ok([game_kit(top.primary)?, game_kit(one_colour(colour))?]);
        }
    }
    for colour in TIE_BREAK_COLOURS {
        if one_colour_likeness(colour, top.primary)? < TOO_ALIKE {
            return Ok([game_kit(top.primary)?, game_kit(one_colour(colour))?]);
        }
    }
    let plain = |colour: u8| FileKit {
        shirt_type: SHIRT_ORDINARY,
        stripes: colour,
        basic: colour,
        shorts: WHITE,
        socks: colour,
    };
    Ok([game_kit(plain(RED))?, game_kit(plain(BLUE))?])
}

/// A kit all in `colour` (plain, its socks too).
const fn one_colour(colour: u8) -> FileKit {
    FileKit {
        shirt_type: SHIRT_ORDINARY,
        stripes: colour,
        basic: colour,
        shorts: colour,
        socks: colour,
    }
}

/// The likeness of a kit all in `colour` against `kit` (upstream `isSingleColorKitSimilar`).
fn one_colour_likeness(colour: u8, kit: FileKit) -> Result<i16, KitError> {
    likeness(one_colour(colour), kit)
}

/// The four pairs' likeness (upstream `MeasureTeamKitsSimilarity`, `_teamKitsSimilarity`): both
/// first kits, the first's against the second's second, the first's second against the
/// second's first, both seconds.
fn measure(top: &FileKits, bottom: &FileKits) -> Result<[i16; 4], KitError> {
    Ok([
        likeness(top.primary, bottom.primary)?,
        likeness(top.primary, bottom.secondary)?,
        likeness(top.secondary, bottom.primary)?,
        likeness(top.secondary, bottom.secondary)?,
    ])
}

/// How alike two kits are (upstream `GetTeamKitsSimilarityFactor`), 0 up; a striped shirt whose
/// colours look like a plain one measured again as it, until neither does.
fn likeness(first: FileKit, second: FileKit) -> Result<i16, KitError> {
    let (mut first, mut second) = (first, second);
    loop {
        let factor = raw_likeness(first, second)?;
        if factor.cast_signed() < TOO_ALIKE {
            let (first_plain, second_plain) = (as_plain(first), as_plain(second));
            if first_plain.is_some() || second_plain.is_some() {
                first = first_plain.unwrap_or(first);
                second = second_plain.unwrap_or(second);
                continue;
            }
        }
        return Ok(factor.cast_signed().max(0));
    }
}

/// A striped `kit`'s look-alike plain shirt, if its colours are a look-alike's.
fn as_plain(kit: FileKit) -> Option<FileKit> {
    if kit.shirt_type != SHIRT_VERTICAL_STRIPES && kit.shirt_type != SHIRT_HORIZONTAL_STRIPES {
        return None;
    }
    STRIPES_AS_PLAIN
        .iter()
        .find(|&&[one, two, _]| {
            (kit.stripes == one && kit.basic == two) || (kit.stripes == two && kit.basic == one)
        })
        .map(|&[_, _, plain]| FileKit {
            shirt_type: SHIRT_ORDINARY,
            stripes: plain,
            basic: plain,
            ..kit
        })
}

/// The likeness before the look-alikes (`_similarityFactor`, a word that wraps).
fn raw_likeness(first: FileKit, second: FileKit) -> Result<u16, KitError> {
    let (st1, st2) = (first.shirt_type, second.shirt_type);
    let (d1, d3) = (first.stripes, first.shorts);
    let d2 = if st1 == SHIRT_ORDINARY {
        d1
    } else {
        first.basic
    };
    let (d5, d7) = (second.stripes, second.shorts);
    let d6 = if st2 == SHIRT_ORDINARY {
        d5
    } else {
        second.basic
    };
    let basic = |one: u8, two: u8| clash(&BASIC_CLASHES, one, two);
    let shorts = |one: u8, two: u8| clash(&SHORTS_CLASHES, one, two);
    if (basic(d1, d5)? && basic(d2, d6)?) || (basic(d1, d6)? && basic(d2, d5)?) {
        return Ok(UNLIKE);
    }
    let plain_against_sleeves = (st1 == SHIRT_COLORED_SLEEVES && st2 == SHIRT_ORDINARY)
        || (st1 == SHIRT_ORDINARY && st2 == SHIRT_COLORED_SLEEVES);
    if plain_against_sleeves && shorts(d1, d7)? && shorts(d3, d5)? {
        return Ok(SLEEVES_CROSSED);
    }
    let striped = |st: u8| st == SHIRT_VERTICAL_STRIPES || st == SHIRT_HORIZONTAL_STRIPES;
    if striped(st1)
        && striped(st2)
        && (basic(d3, d5)? || basic(d3, d6)?)
        && (basic(d7, d1)? || basic(d7, d2)?)
    {
        return Ok(STRIPES_CROSSED);
    }
    if st1 == SHIRT_COLORED_SLEEVES && st2 == SHIRT_COLORED_SLEEVES && basic(d1, d5)? {
        return Ok(SLEEVES_CLASH);
    }
    let mut factor: u16 = 0;
    if st1 != st2 {
        factor = factor.wrapping_sub(PATTERNS_DIFFER);
    }
    for (st, other, (one, two, three)) in [(st1, st2, (d1, d2, d3)), (st2, st1, (d5, d6, d7))] {
        if st == SHIRT_ORDINARY {
            factor = factor.wrapping_sub(PLAIN_SHIRT);
            if other == SHIRT_COLORED_SLEEVES && one == two && one == three {
                factor = factor.wrapping_sub(ONE_COLOUR);
            }
        }
    }
    if plain_against_sleeves {
        factor = factor.wrapping_add(PLAIN_AGAINST_SLEEVES);
    }
    for (one, two, weight) in [
        (d1, d5, SHIRTS_ALIKE),
        (d1, d6, SHIRTS_ALIKE),
        (d1, d7, SHORTS_ALIKE),
        (d2, d5, SHIRTS_ALIKE),
        (d2, d6, SHIRTS_ALIKE),
        (d2, d7, SHORTS_ALIKE),
        (d3, d5, SHORTS_ALIKE),
        (d3, d6, SHORTS_ALIKE),
        (d3, d7, SHIRTS_ALIKE),
    ] {
        if basic(one, two)? {
            factor = factor.wrapping_add(weight);
        }
    }
    Ok(factor)
}

/// Whether colour `one` clashes with `two` by `table` (upstream `AreBasicColorsConflicting`,
/// `AreShortsAndStripeColorsConflicting`).
fn clash(table: &[u16; 11], one: u8, two: u8) -> Result<bool, KitError> {
    let mask = *table
        .get(usize::from(one))
        .ok_or(KitError::PastColours(one))?;
    if two >= CLASH_BITS {
        return Err(KitError::PastColours(two));
    }
    Ok((u32::from(mask) >> two) & 1 != 0)
}

/// A file's kit in the match's colours (upstream `ConvertTeamKitColors`,
/// `SetTeamSecondaryColors`): the shirt the stripes' colour, its stripes the basic one but on a
/// plain shirt.
fn game_kit(kit: FileKit) -> Result<DosKit, KitError> {
    let shirt_type = i16::from(kit.shirt_type.cast_signed());
    let shirt_colour = colour(kit.stripes)?;
    let stripes_colour = if shirt_type != i16::from(SHIRT_ORDINARY) {
        colour(kit.basic)?
    } else {
        shirt_colour
    };
    Ok(DosKit {
        shirt_type,
        shirt_colour,
        stripes_colour,
        shorts_colour: colour(kit.shorts)?,
        socks_colour: colour(kit.socks)?,
    })
}

/// A team colour as the match's (upstream `ConvertTeamColor`).
fn colour(team: u8) -> Result<i16, KitError> {
    SHIRT_COLOURS
        .get(usize::from(team))
        .map(|&colour| i16::from(colour))
        .ok_or(KitError::PastColours(team))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kit of one pattern and colours.
    const fn kit(shirt_type: u8, stripes: u8, basic: u8, shorts: u8) -> FileKit {
        FileKit {
            shirt_type,
            stripes,
            basic,
            shorts,
            socks: stripes,
        }
    }

    /// A team's kits.
    const fn kits(primary: FileKit, secondary: FileKit) -> FileKits {
        FileKits { primary, secondary }
    }

    #[test]
    fn unlike_first_kits_are_worn_each_second_kit_its_first() {
        // Red (4) against blue (5), white shorts each.
        let top = kits(kit(0, 4, 4, 1), kit(0, 1, 1, 1));
        let bottom = kits(kit(0, 5, 5, 1), kit(0, 0, 0, 0));
        let [first, second] = in_game_kits(&top, &bottom, false).expect("kits");
        assert_eq!(first.primary.shirt_colour, 10, "red's match colour");
        assert_eq!(second.primary.shirt_colour, 11, "blue's");
        assert_eq!(
            second.secondary, second.primary,
            "the second kit the file's first"
        );
    }

    #[test]
    fn a_clash_puts_on_the_second_team_s_second_kit() {
        let top = kits(kit(0, 4, 4, 1), kit(0, 4, 4, 1));
        let bottom = kits(kit(0, 4, 4, 1), kit(0, 5, 5, 0));
        let [_, second] = in_game_kits(&top, &bottom, false).expect("kits");
        assert_eq!(second.primary.shirt_colour, 11, "its blue second kit");
        let [_, chosen] = in_game_kits(&top, &bottom, true).expect("kits");
        assert_eq!(
            chosen.primary.shirt_colour, 10,
            "a chosen kit worn as chosen"
        );
    }

    #[test]
    fn colours_past_the_tables_are_refused() {
        let top = kits(kit(0, 11, 4, 1), kit(0, 4, 4, 1));
        assert_eq!(
            in_game_kits(&top, &top, false),
            Err(KitError::PastColours(11))
        );
        assert_eq!(clash(&BASIC_CLASHES, 0, 32), Err(KitError::PastColours(32)));
        assert_eq!(
            clash(&BASIC_CLASHES, 0, 31),
            Ok(false),
            "a shift within the word"
        );
    }

    #[test]
    fn look_alike_stripes_are_measured_as_their_plain_shirt() {
        // White-and-blue stripes (1, 5) look like light blue (7).
        let striped = kit(SHIRT_VERTICAL_STRIPES, 1, 5, 0);
        let plain = FileKit {
            socks: 1,
            ..kit(SHIRT_ORDINARY, 7, 7, 0)
        };
        assert_eq!(as_plain(striped), Some(plain), "the shorts and socks kept");
        assert_eq!(as_plain(kit(SHIRT_ORDINARY, 1, 5, 0)), None);
        assert_eq!(
            as_plain(kit(SHIRT_HORIZONTAL_STRIPES, 5, 1, 0)).map(|kit| kit.stripes),
            Some(7),
            "either way round"
        );
    }
}
