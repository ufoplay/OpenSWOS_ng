//! The access list (upstream src/uefa_access.c `AL`, `ROW_CUPONLY`, `ROW_44`,
//! `UefaAccess_PlaceColours`): each association rank's places, 2026-27's (Kassies' matrix, the
//! European Performance Spots' places removed).

use super::Round::{
    self, ClLs, ClPo, ClQ1, ClQ2, ClQ2Nc, ClQ3Nc, CoPo, CoQ1, CoQ2, ElLs, ElPo, ElQ1, ElQ2, ElQ3,
};
use super::{Cup, RANK_SLOTS};

/// A place of the access list: its round, its code (0 the champion, 1 the cup winner, k the k-th
/// place).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Place {
    /// Its round.
    pub round: Round,
    /// Its code.
    pub code: u8,
}

/// A place's code: the champion.
pub(super) const CHAMPION: u8 = 0;

/// A place's code: the cup winner.
pub(super) const CUP_WINNER: u8 = 1;

/// A place of `round` and `code`.
const fn p(round: Round, code: u8) -> Place {
    Place { round, code }
}

/// The access list's rows by rank (rank 1 first).
pub(super) const ACCESS_LIST: [&[Place]; RANK_SLOTS - 1] = [
    // Rank 1.
    &[
        p(ClLs, 0),
        p(ClLs, 2),
        p(ClLs, 3),
        p(ClLs, 4),
        p(CoPo, 6),
        p(ElLs, 1),
        p(ElLs, 5),
    ],
    // Rank 2.
    &[
        p(ClLs, 0),
        p(ClLs, 2),
        p(ClLs, 3),
        p(ClLs, 4),
        p(CoPo, 6),
        p(ElLs, 1),
        p(ElLs, 5),
    ],
    // Rank 3.
    &[
        p(ClLs, 0),
        p(ClLs, 2),
        p(ClLs, 3),
        p(ClLs, 4),
        p(CoPo, 6),
        p(ElLs, 1),
        p(ElLs, 5),
    ],
    // Rank 4.
    &[
        p(ClLs, 0),
        p(ClLs, 2),
        p(ClLs, 3),
        p(ClLs, 4),
        p(CoPo, 6),
        p(ElLs, 1),
        p(ElLs, 5),
    ],
    // Rank 5.
    &[
        p(ClLs, 0),
        p(ClLs, 2),
        p(ClLs, 3),
        p(ClQ3Nc, 4),
        p(CoPo, 6),
        p(ElLs, 1),
        p(ElLs, 5),
    ],
    // Rank 6.
    &[
        p(ClLs, 0),
        p(ClLs, 2),
        p(ClQ3Nc, 3),
        p(CoQ2, 5),
        p(ElLs, 1),
        p(ElQ2, 4),
    ],
    // Rank 7.
    &[p(ClLs, 0), p(ClQ3Nc, 2), p(CoQ2, 4), p(ElLs, 1), p(ElQ2, 3)],
    // Rank 8.
    &[p(ClLs, 0), p(ClQ3Nc, 2), p(CoQ2, 4), p(ElPo, 1), p(ElQ2, 3)],
    // Rank 9.
    &[p(ClLs, 0), p(ClQ3Nc, 2), p(CoQ2, 4), p(ElPo, 1), p(ElQ2, 3)],
    // Rank 10.
    &[p(ClLs, 0), p(ClQ2Nc, 2), p(CoQ2, 4), p(ElPo, 1), p(ElQ2, 3)],
    // Rank 11.
    &[p(ClPo, 0), p(ClQ2Nc, 2), p(CoQ2, 4), p(ElPo, 1), p(ElQ2, 3)],
    // Rank 12.
    &[p(ClPo, 0), p(ClQ2Nc, 2), p(CoQ2, 4), p(ElPo, 1), p(ElQ2, 3)],
    // Rank 13.
    &[p(ClPo, 0), p(ClQ2Nc, 2), p(CoQ2, 3), p(CoQ2, 4), p(ElQ3, 1)],
    // Rank 14.
    &[p(ClPo, 0), p(ClQ2Nc, 2), p(CoQ2, 3), p(CoQ2, 4), p(ElQ3, 1)],
    // Rank 15.
    &[p(ClQ2, 0), p(ClQ2Nc, 2), p(CoQ2, 3), p(CoQ2, 4), p(ElQ3, 1)],
    // Rank 16.
    &[p(ClQ2, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 17.
    &[p(ClQ2, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 18.
    &[p(ClQ2, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 19.
    &[p(ClQ2, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 20.
    &[p(ClQ2, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 21.
    &[p(ClQ2, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 22.
    &[p(ClQ2, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 23.
    &[p(ClQ1, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 24.
    &[p(ClQ1, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 25.
    &[p(ClQ1, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 26.
    &[p(ClQ1, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 27.
    &[p(ClQ1, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 28.
    &[p(ClQ1, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 29.
    &[p(ClQ1, 0), p(CoQ2, 2), p(CoQ2, 3), p(ElQ1, 1)],
    // Rank 30.
    &[p(ClQ1, 0), p(CoQ1, 3), p(CoQ2, 2), p(ElQ1, 1)],
    // Rank 31.
    &[p(ClQ1, 0), p(CoQ1, 3), p(CoQ2, 2), p(ElQ1, 1)],
    // Rank 32.
    &[p(ClQ1, 0), p(CoQ1, 3), p(CoQ2, 2), p(ElQ1, 1)],
    // Rank 33.
    &[p(ClQ1, 0), p(CoQ1, 3), p(CoQ2, 2), p(ElQ1, 1)],
    // Rank 34.
    &[p(ClQ1, 0), p(CoQ1, 2), p(CoQ1, 3), p(CoQ2, 1)],
    // Rank 35.
    &[p(ClQ1, 0), p(CoQ1, 2), p(CoQ1, 3), p(CoQ2, 1)],
    // Rank 36.
    &[p(ClQ1, 0), p(CoQ1, 2), p(CoQ1, 3), p(CoQ2, 1)],
    // Rank 37.
    &[p(ClQ1, 0), p(CoQ1, 2), p(CoQ1, 3), p(CoQ2, 1)],
    // Rank 38.
    &[p(ClQ1, 0), p(CoQ1, 2), p(CoQ1, 3), p(CoQ2, 1)],
    // Rank 39.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 40.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 41.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 42.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 43.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 44.
    &[p(CoQ1, 1)],
    // Rank 45.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 46.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 47.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 48.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 49.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 50.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2), p(CoQ1, 3)],
    // Rank 51.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2)],
    // Rank 52.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2)],
    // Rank 53.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2)],
    // Rank 54.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2)],
    // Rank 55.
    &[p(ClQ1, 0), p(CoQ1, 1), p(CoQ1, 2)],
];

/// The row of the association with a cup winner and no league (Liechtenstein, rank 44 in the
/// real list), wherever it ranks (`ROW_CUPONLY`).
pub(super) const ROW_CUP_ONLY: &[Place] = &[p(CoQ1, CUP_WINNER)];

/// The rank whose row is the cup-only association's (`ROW_44`'s rank).
pub(super) const CUP_ONLY_RANK: usize = 44;

/// The row a 44th association with a league takes: the regular row of ranks 43 and 45
/// (`ROW_44`; the Mod's 4.0, data's uefa401 diagnosis).
pub(super) const ROW_44: &[Place] = &[
    p(ClQ1, CHAMPION),
    p(CoQ1, CUP_WINNER),
    p(CoQ1, 2),
    p(CoQ1, 3),
];

/// A Champions League place's colour (`0Dh`).
const CHAMPIONS_COLOUR: u8 = 0x0D;

/// A Europa League place's colour (`0Eh`).
const EUROPA_COLOUR: u8 = 0x0E;

/// A Conference League place's colour (`08h`).
const CONFERENCE_COLOUR: u8 = 0x08;

/// A league table's European places (`UefaAccess_PlaceColours`; the Mod's zones.py
/// `rank_colours`): the colour of places 1 to `places` of association rank `rank` by its access
/// list's row, 0 none, the cup winner's place left out; none when the rank has no row.
#[must_use]
pub fn place_colours(rank: u8, places: usize) -> Option<Vec<u8>> {
    let row = ACCESS_LIST.get(usize::from(rank).checked_sub(1)?)?;
    let mut colours = vec![0; places];
    for place in *row {
        let at = usize::from(place.code.max(CUP_WINNER));
        if place.code == CUP_WINNER || at > places {
            continue;
        }
        colours[at - 1] = match place.round.cup() {
            Cup::Champions => CHAMPIONS_COLOUR,
            Cup::Europa => EUROPA_COLOUR,
            Cup::Conference => CONFERENCE_COLOUR,
        };
    }
    Some(colours)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rank_has_a_row() {
        assert_eq!(ACCESS_LIST.len(), 55);
        assert!(ACCESS_LIST.iter().all(|row| !row.is_empty()));
        assert_eq!(ACCESS_LIST[CUP_ONLY_RANK - 1], ROW_CUP_ONLY);
    }

    #[test]
    fn the_top_rank_s_places_are_coloured_by_cup() {
        let colours = place_colours(1, 7).expect("a row");
        assert_eq!(
            colours,
            [
                CHAMPIONS_COLOUR,
                CHAMPIONS_COLOUR,
                CHAMPIONS_COLOUR,
                CHAMPIONS_COLOUR,
                EUROPA_COLOUR,
                CONFERENCE_COLOUR,
                0
            ]
        );
        assert_eq!(place_colours(1, 3), Some(vec![CHAMPIONS_COLOUR; 3]));
    }

    #[test]
    fn the_cup_winner_s_place_is_left_out() {
        assert_eq!(
            place_colours(CUP_ONLY_RANK.try_into().expect("44"), 2),
            Some(vec![0, 0])
        );
    }

    #[test]
    fn a_rank_of_no_row_has_none() {
        assert_eq!(place_colours(0, 3), None);
        assert_eq!(place_colours(56, 3), None);
    }
}
