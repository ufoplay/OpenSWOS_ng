//! A completed world's simulated cups (`rules/simulated_cups.json`): its baked level cup
//! (src/world_data.c `WorldData2627_CupD`, the Coppa Italia Serie D), field for field, and its
//! first season's cup (src/ic2026.c, the 2026 FIFA Intercontinental Cup), from the file's
//! `#define`s and static tables.

use openswos_competitions_json_resource::SymbolId;
use openswos_oracle::tables::BakedLevelCup;
use openswos_world_rules_resource::{
    BeforeLine, Club, ClubStrength, FirstSeasonCup, FirstSeasonRound, LevelCup, LevelCupRound,
    LevelCupTie, RoundHost, SimulatedCups, TieSide, TieWinner,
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

/// The play-off whose record's header the slots' cups' records copy (src/world_cupd.c,
/// src/world_supercup.c and src/ic2026.c `make_record`, src/world_cupd.c `make_cup64`:
/// `_div1Playoffs.comp`, `_div1Playoffs.subsAndMaxSubs`).
const SLOT_HEADER: &str = "_div1Playoffs";

/// The first season's cup's competition id (include/comp_identity.h `COMPID_ic2026`).
const FIRST_SEASON_COMP_ID: u8 = 250;

/// Its names: long, short (src/ic2026.c `kName0`, `kName1`).
const FIRST_SEASON_NAMES: [&str; 2] = ["INTERCONTINENTAL CUP", "INTERC. CUP"];

/// Paris Saint-Germain (src/ic2026.c `IC_PSG`, 0x0D00: a team word, the file high).
const PSG: Club = Club {
    file: 0x0D,
    ordinal: 0x00,
};

/// Mamelodi Sundowns (`IC_SUN`, 0x4501).
const SUNDOWNS: Club = Club {
    file: 0x45,
    ordinal: 0x01,
};

/// Deportivo Toluca (`IC_TOL`, 0x3C04).
const TOLUCA: Club = Club {
    file: 0x3C,
    ordinal: 0x04,
};

/// Flamengo, the 2025 Copa Libertadores winner (`IC_LIB`, 0x2E00).
const FLAMENGO: Club = Club {
    file: 0x2E,
    ordinal: 0x00,
};

/// Al-Ahli SFC (`IC_AHLI`, 0x5902).
const AL_AHLI: Club = Club {
    file: 0x59,
    ordinal: 0x02,
};

/// Auckland FC (`IC_AUCK`, 0x2C02).
const AUCKLAND: Club = Club {
    file: 0x2C,
    ordinal: 0x02,
};

/// The rounds still to play: the week (`kWeek`: 9, 12 and 16 December), the name's index
/// (`kRound`: DERBY OF THE AMERICAS, CHALLENGER CUP, FINAL), the season record's line (`kLine`),
/// the first club (`pair`: none, the previous round's winner), the second.
const FIRST_SEASON_ROUNDS: [(u8, u8, &str, Option<Club>, Club); 3] = [
    (89, 25, "DERBY OF THE AMERICAS", Some(FLAMENGO), TOLUCA),
    (90, 26, "CHALLENGER CUP", None, SUNDOWNS),
    (91, 8, "INTERCONTINENTAL CUP", None, PSG),
];

/// The clubs' strengths for a tie decided by strength (`strength`).
const FIRST_SEASON_STRENGTHS: [(Club, u16); 4] =
    [(PSG, 92), (FLAMENGO, 80), (TOLUCA, 74), (SUNDOWNS, 72)];

/// Any other club's strength (`strength`'s default).
const OTHER_STRENGTH: u16 = 70;

/// The career club's lines of the rounds played before the season (`lines_before`): Sundowns
/// won the African-Asian-Pacific Cup, Al-Ahli lost it, Auckland lost its play-off.
const BEFORE_LINES: [(Club, &str, i8); 3] = [
    (SUNDOWNS, "AFR.-ASIA-PAC. CUP", 1),
    (AL_AHLI, "AFR.-ASIA-PAC. CUP", -100),
    (AUCKLAND, "AFR.-ASIA-PAC. CUP", -111),
];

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
        first_season_cup: Some(first_season_cup()),
        slot_header: Some(SymbolId(SLOT_HEADER.to_owned())),
    }))
}

/// The first season's cup, from src/ic2026.c's `#define`s and tables (the oracle cannot read
/// them; its test of the cup against ours checks them).
fn first_season_cup() -> FirstSeasonCup {
    FirstSeasonCup {
        comp_id: FIRST_SEASON_COMP_ID,
        names: FIRST_SEASON_NAMES.map(str::to_owned),
        rounds: FIRST_SEASON_ROUNDS
            .iter()
            .map(
                |&(week, round_name, line, first, second)| FirstSeasonRound {
                    week,
                    round_name,
                    line: line.to_owned(),
                    first,
                    second,
                },
            )
            .collect(),
        strengths: FIRST_SEASON_STRENGTHS
            .iter()
            .map(|&(club, strength)| ClubStrength { club, strength })
            .collect(),
        other_strength: OTHER_STRENGTH,
        continental: true,
        before: BEFORE_LINES
            .iter()
            .map(|&(club, line, code)| BeforeLine {
                club,
                line: line.to_owned(),
                code,
            })
            .collect(),
    }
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
        let first = cups.first_season_cup.expect("the first season's cup");
        assert_eq!(first.comp_id, FIRST_SEASON_COMP_ID);
        assert_eq!(first.rounds.len(), FIRST_SEASON_ROUNDS.len());
        assert_eq!(first.rounds[0].first, Some(FLAMENGO));
        assert_eq!(first.rounds[2].second, PSG);
        assert_eq!(first.before[2].code, -111);
        assert_eq!(
            cups.slot_header,
            Some(SymbolId("_div1Playoffs".to_owned())),
            "the slots' cups' header the first division's play-off's"
        );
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
