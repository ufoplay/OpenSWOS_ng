//! A completed world's simulated cups (`rules/simulated_cups.json`): its baked level cup
//! (src/world_data.c `WorldData2627_CupD`, the Coppa Italia Serie D), field for field.

use openswos_oracle::tables::BakedLevelCup;
use openswos_world_rules_resource::{
    LevelCup, LevelCupRound, LevelCupTie, RoundHost, SimulatedCups, TieSide, TieWinner,
};

use crate::error::ExtractError;

/// The competition ids of the level cup's tie and of its rest from the round of 64 (upstream
/// src/world_cupd.c `COMPID_worldCupD`, `COMPID_worldCupD64`: `#define`s the oracle cannot read).
const LEVEL_CUP_COMP_IDS: [u8; 2] = [201, 202];

/// A baked round's host: its first side (include/world_cupd.h's 0), drawn (2), alternate (4).
const HOST_LISTED: u8 = 0;

/// See [`HOST_LISTED`].
const HOST_DRAWN: u8 = 2;

/// See [`HOST_LISTED`].
const HOST_ALTERNATE: u8 = 4;

/// A baked round's flags: its pairs drawn (bit 0), penalties (bit 1).
const DRAWN_PAIRS: u8 = 1;

/// See [`DRAWN_PAIRS`].
const PENALTIES: u8 = 2;

/// A baked side's low byte of an earlier tie's winner (`CD_ISREF`).
const TIE_REF: u8 = 0xFF;

/// A baked side drawn from the previous round's winners (`CD_DRAWN`).
const DRAWN: u16 = 0xFEFF;

/// A baked side outside the team files.
const OUTSIDE: u16 = 0;

/// A baked slot of no division.
const NO_DIVISION: u8 = 0xFF;

/// A baked tie's real winner: none known, the first side, the second.
const NO_WINNER: u8 = 0;

/// See [`NO_WINNER`].
const FIRST_WON: u8 = 1;

/// See [`NO_WINNER`].
const SECOND_WON: u8 = 2;

/// The world's simulated cups, none for a world without any.
///
/// # Errors
///
/// [`ExtractError::SimulatedCup`] for a baked code the file has no name for.
pub(super) fn simulated_cups(
    level: Option<&BakedLevelCup>,
) -> Result<Option<SimulatedCups>, ExtractError> {
    let Some(level) = level else {
        return Ok(None);
    };
    Ok(Some(SimulatedCups {
        level_cup: Some(level_cup(level)?),
        first_season_cup: None,
    }))
}

/// The level cup, field for field.
fn level_cup(baked: &BakedLevelCup) -> Result<LevelCup, ExtractError> {
    let [tie_comp_id, round_of_64_comp_id] = LEVEL_CUP_COMP_IDS;
    Ok(LevelCup {
        country: baked.country,
        tie_comp_id,
        round_of_64_comp_id,
        names: baked.names.clone(),
        rounds: baked.rounds.iter().map(round).collect::<Result<_, _>>()?,
        ties: baked.ties.iter().map(tie).collect::<Result<_, _>>()?,
        first_division: baked.first,
        groups: baked.groups,
        base: baked
            .base
            .iter()
            .map(|&division| (division != NO_DIVISION).then_some(division))
            .collect(),
        strength: baked.strength.clone(),
        pool_strength: baked.pool_strength.clone(),
    })
}

/// A baked round.
fn round(
    &[week, second_week, legs, host, ties, flags, low, high]: &[u8; 8],
) -> Result<LevelCupRound, ExtractError> {
    let host = match host {
        HOST_LISTED => RoundHost::Listed,
        HOST_DRAWN => RoundHost::Drawn,
        HOST_ALTERNATE => RoundHost::Alternate,
        other => {
            return Err(ExtractError::SimulatedCup(format!(
                "a round's host {other}"
            )));
        }
    };
    if flags & !(DRAWN_PAIRS | PENALTIES) != 0 {
        return Err(ExtractError::SimulatedCup(format!(
            "a round's flags {flags}"
        )));
    }
    Ok(LevelCupRound {
        week,
        second_week,
        legs,
        host,
        ties,
        drawn_pairs: flags & DRAWN_PAIRS != 0,
        penalties: flags & PENALTIES != 0,
        first_tie: u16::from_le_bytes([low, high]),
    })
}

/// A baked tie.
fn tie(
    &[a_low, a_high, b_low, b_high, winner, spare]: &[u8; 6],
) -> Result<LevelCupTie, ExtractError> {
    if spare != 0 {
        return Err(ExtractError::SimulatedCup(format!(
            "a tie's spare byte {spare}"
        )));
    }
    let winner = match winner {
        NO_WINNER => None,
        FIRST_WON => Some(TieWinner::First),
        SECOND_WON => Some(TieWinner::Second),
        other => {
            return Err(ExtractError::SimulatedCup(format!(
                "a tie's winner {other}"
            )));
        }
    };
    Ok(LevelCupTie {
        sides: [side(a_low, a_high), side(b_low, b_high)],
        winner,
    })
}

/// A baked side: a club's word (its file low), an earlier tie's winner, drawn or outside.
fn side(low: u8, high: u8) -> TieSide {
    let word = u16::from_le_bytes([low, high]);
    if word == DRAWN {
        TieSide::Drawn
    } else if low == TIE_REF {
        TieSide::WinnerOf(high)
    } else if word == OUTSIDE {
        TieSide::Outside
    } else {
        TieSide::Club {
            file: low,
            ordinal: high,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn baked() -> BakedLevelCup {
        BakedLevelCup {
            country: 20,
            rounds: vec![[61, 0, 1, 2, 2, 2, 0, 0], [100, 104, 2, 4, 1, 3, 2, 0]],
            ties: vec![
                [20, 133, 0, 0, 1, 0],
                [20, 197, 20, 198, 0, 0],
                [0xFF, 0, 0xFF, 0xFE, 0, 0],
            ],
            first: 5,
            groups: 9,
            base: vec![5, 0xFF],
            strength: vec![37, 8],
            pool_strength: vec![10],
            names: [
                "COPPA ITALIA SERIE D".to_owned(),
                "COPPA SERIE D".to_owned(),
            ],
        }
    }

    #[test]
    fn a_baked_cup_is_its_file_field_for_field() {
        let cups = simulated_cups(Some(&baked()))
            .expect("named")
            .expect("a cup");
        let cup = cups.level_cup.expect("the level cup");
        assert_eq!(
            (cup.country, cup.tie_comp_id, cup.round_of_64_comp_id),
            (20, 201, 202)
        );
        assert_eq!(
            cup.rounds[1],
            LevelCupRound {
                week: 100,
                second_week: 104,
                legs: 2,
                host: RoundHost::Alternate,
                ties: 1,
                drawn_pairs: true,
                penalties: true,
                first_tie: 2,
            }
        );
        assert_eq!(cup.rounds[0].host, RoundHost::Drawn);
        assert!(!cup.rounds[0].drawn_pairs);
        assert_eq!(
            cup.ties[0].sides,
            [
                TieSide::Club {
                    file: 20,
                    ordinal: 133
                },
                TieSide::Outside
            ]
        );
        assert_eq!(cup.ties[0].winner, Some(TieWinner::First));
        assert_eq!(cup.ties[1].winner, None);
        assert_eq!(cup.ties[2].sides, [TieSide::WinnerOf(0), TieSide::Drawn]);
        assert_eq!(cup.base, vec![Some(5), None]);
        assert_eq!((cup.strength, cup.pool_strength), (vec![37, 8], vec![10]));
        assert!(cups.first_season_cup.is_none());
        assert_eq!(simulated_cups(None).expect("none"), None);
    }

    #[test]
    fn a_code_the_file_has_no_name_for_is_refused() {
        let mut host = baked();
        host.rounds[0][3] = 3;
        let mut flags = baked();
        flags.rounds[0][5] = 4;
        let mut winner = baked();
        winner.ties[0][4] = 3;
        let mut spare = baked();
        spare.ties[0][5] = 1;
        for cup in [host, flags, winner, spare] {
            assert!(matches!(
                simulated_cups(Some(&cup)),
                Err(ExtractError::SimulatedCup(_))
            ));
        }
    }
}
