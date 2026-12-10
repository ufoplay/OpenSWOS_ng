//! A completed world's Super Cups (`rules/super_cups.json`): its baked table (src/world_data.c
//! `WorldData2627_SuperCups`, the SWOS 96/97 Mod's `GP_SCT`), field for field. A one match's
//! third and fourth entrants' bytes are no entrant's (src/world_supercup.c reads a cup's `n`
//! first): they are left out.

use openswos_oracle::tables::BakedSuperCup;
use openswos_world_rules_resource::{
    Club, EntrantRule, SuperCup, SuperCupEntrant, SuperCupLeague, SuperCups,
};

use crate::error::ExtractError;

/// The competition id of the career club's tie's contest (upstream include/comp_identity.h
/// `COMPID_worldSuperCup`: an enumerator the oracle cannot read).
const COMP_ID: u8 = 249;

/// A baked cup's country of the UEFA Super Cup (`WORLD_SUPERCUP_UEFA`).
const UEFA: u8 = 0xFF;

/// A baked cup's first season: the world's first (`fromSeason` 1), its second (2).
const FROM_FIRST_SEASON: u8 = 1;

/// See [`FROM_FIRST_SEASON`].
const FROM_SECOND_SEASON: u8 = 2;

/// A baked cup's entrants: one match's (`n` 2), a final four's (4).
const ONE_MATCH: u8 = 2;

/// See [`ONE_MATCH`].
const FINAL_FOUR: u8 = 4;

/// A baked rule's fallback's shift (`rule`: an `SC_*` code, its fallback's `<< 4`).
const FALLBACK_SHIFT: u32 = 4;

/// A baked rule's own code's bits.
const RULE_MASK: u8 = 0x0F;

/// A baked rule's code of none.
const NO_RULE: u8 = 0;

/// The baked rules' codes from 1 (`SC_CHAMPION` to `SC_UEFA_ECL`), in their order.
const RULES: [EntrantRule; 11] = [
    EntrantRule::Champion,
    EntrantRule::Second,
    EntrantRule::CupWinner,
    EntrantRule::CupFinalist,
    EntrantRule::Third,
    EntrantRule::Fourth,
    EntrantRule::FirstTitle,
    EntrantRule::SecondTitle,
    EntrantRule::ChampionsLeague,
    EntrantRule::EuropaLeague,
    EntrantRule::ConferenceLeague,
];

/// The world's Super Cups, none for a world without any.
///
/// # Errors
///
/// [`ExtractError::SuperCup`] for a baked code the file has no name for.
pub(super) fn super_cups(baked: &[BakedSuperCup]) -> Result<Option<SuperCups>, ExtractError> {
    if baked.is_empty() {
        return Ok(None);
    }
    Ok(Some(SuperCups {
        comp_id: COMP_ID,
        cups: baked.iter().map(super_cup).collect::<Result<_, _>>()?,
    }))
}

/// A baked cup, field for field.
fn super_cup(baked: &BakedSuperCup) -> Result<SuperCup, ExtractError> {
    let entrants = match baked.n {
        ONE_MATCH => usize::from(ONE_MATCH),
        FINAL_FOUR => usize::from(FINAL_FOUR),
        other => return Err(error(&format!("{other} entrants"))),
    };
    let from_second_season = match baked.from_season {
        FROM_FIRST_SEASON => false,
        FROM_SECOND_SEASON => true,
        other => return Err(error(&format!("a first season {other}"))),
    };
    Ok(SuperCup {
        league: match baked.country {
            UEFA => SuperCupLeague::Uefa,
            country => SuperCupLeague::Country(country),
        },
        seed: baked.seed,
        from_second_season,
        early: flag(baked.early, "early")?,
        week: baked.week,
        final_week: baked.final_week,
        extra_time: flag(baked.level, "level")?,
        entrants: baked
            .rules
            .iter()
            .zip(baked.first)
            .take(entrants)
            .map(|(&rule, [file, ordinal])| {
                Ok(SuperCupEntrant {
                    rule: entrant_rule(rule & RULE_MASK)?.ok_or_else(|| error("a rule of none"))?,
                    fallback: entrant_rule(rule >> FALLBACK_SHIFT)?,
                    first_season: Club { file, ordinal },
                })
            })
            .collect::<Result<_, ExtractError>>()?,
        titles: baked.titles,
        names: baked.names.clone(),
        record: baked.record.clone(),
    })
}

/// A baked rule's code: none for none.
fn entrant_rule(code: u8) -> Result<Option<EntrantRule>, ExtractError> {
    if code == NO_RULE {
        return Ok(None);
    }
    RULES
        .get(usize::from(code - 1))
        .copied()
        .map(Some)
        .ok_or_else(|| error(&format!("a rule {code}")))
}

/// A baked flag: 0 or 1.
fn flag(value: u8, name: &str) -> Result<bool, ExtractError> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(error(&format!("{name} {other}"))),
    }
}

/// The error of a baked code the file has no name for.
fn error(what: &str) -> ExtractError {
    ExtractError::SuperCup(what.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spain's final four (its rules 1, 0x54, 0x53, 0x52) and the UEFA Super Cup (9, 0xBA).
    fn baked() -> Vec<BakedSuperCup> {
        vec![
            BakedSuperCup {
                country: 35,
                seed: 132,
                from_season: 1,
                early: 1,
                week: 104,
                final_week: 105,
                level: 0,
                n: 4,
                rules: [1, 0x54, 0x53, 0x52],
                first: [[35, 0], [35, 3], [35, 9], [35, 1]],
                titles: [0, 0],
                names: ["SPANISH SUPER CUP".to_owned(), "SUPER CUP".to_owned()],
                record: "SPANISH SUPER CUP".to_owned(),
            },
            BakedSuperCup {
                country: 0xFF,
                seed: 0,
                from_season: 2,
                early: 1,
                week: 58,
                final_week: 58,
                level: 1,
                n: 2,
                rules: [9, 0xBA, 0, 0],
                first: [[13, 0], [8, 3], [0, 0], [0, 0]],
                titles: [0, 1],
                names: ["UEFA SUPER CUP".to_owned(), "UEFA S. CUP".to_owned()],
                record: "UEFA SUPER CUP".to_owned(),
            },
        ]
    }

    #[test]
    fn a_baked_cup_is_its_file_field_for_field() {
        let cups = super_cups(&baked()).expect("named").expect("cups");
        assert_eq!(cups.comp_id, 249);
        let [spain, uefa] = cups.cups.as_slice() else {
            panic!("two cups: {cups:?}");
        };
        assert_eq!(spain.league, SuperCupLeague::Country(35));
        assert_eq!(
            (spain.seed, spain.from_second_season, spain.early),
            (132, false, true)
        );
        assert_eq!(
            (spain.week, spain.final_week, spain.extra_time),
            (104, 105, false)
        );
        let rules: Vec<_> = spain
            .entrants
            .iter()
            .map(|entrant| (entrant.rule, entrant.fallback, entrant.first_season))
            .collect();
        assert_eq!(
            rules,
            [
                (
                    EntrantRule::Champion,
                    None,
                    Club {
                        file: 35,
                        ordinal: 0
                    }
                ),
                (
                    EntrantRule::CupFinalist,
                    Some(EntrantRule::Third),
                    Club {
                        file: 35,
                        ordinal: 3
                    }
                ),
                (
                    EntrantRule::CupWinner,
                    Some(EntrantRule::Third),
                    Club {
                        file: 35,
                        ordinal: 9
                    }
                ),
                (
                    EntrantRule::Second,
                    Some(EntrantRule::Third),
                    Club {
                        file: 35,
                        ordinal: 1
                    }
                ),
            ]
        );
        assert_eq!(spain.names[0], spain.record);
        assert_eq!(uefa.league, SuperCupLeague::Uefa);
        assert_eq!((uefa.from_second_season, uefa.extra_time), (true, true));
        assert_eq!(uefa.titles, [0, 1]);
        let rules: Vec<_> = uefa
            .entrants
            .iter()
            .map(|entrant| (entrant.rule, entrant.fallback))
            .collect();
        assert_eq!(
            rules,
            [
                (EntrantRule::ChampionsLeague, None),
                (
                    EntrantRule::EuropaLeague,
                    Some(EntrantRule::ConferenceLeague)
                ),
            ],
            "one match's spare entrants left out"
        );
    }

    #[test]
    fn a_world_without_any_has_no_file() {
        assert_eq!(super_cups(&[]).expect("none"), None);
    }

    #[test]
    fn a_code_the_file_has_no_name_for_is_refused() {
        let spoilt: [fn(&mut BakedSuperCup); 6] = [
            |cup| cup.n = 3,
            |cup| cup.from_season = 0,
            |cup| cup.early = 2,
            |cup| cup.level = 2,
            |cup| cup.rules[1] = 0x5C,
            |cup| cup.rules[0] = 0x20,
        ];
        for spoil in spoilt {
            let mut cups = baked();
            if let Some(cup) = cups.first_mut() {
                spoil(cup);
            }
            assert!(matches!(super_cups(&cups), Err(ExtractError::SuperCup(_))));
        }
    }
}
