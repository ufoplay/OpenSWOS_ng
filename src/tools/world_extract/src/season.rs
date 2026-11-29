//! A world's season update (docs/PLAN.md M7 #8i3a): `rules/season.json`'s European cups and
//! their seed groups, a national coach's finals' qualifiers. Upstream's code names the cups and
//! the qualifiers by their career copies (src/career_eurocups.c), each the copy the career index
//! makes of its record; its seed groups are compiled tables, read through the oracle.

use std::collections::BTreeMap;

use openswos_common::TeamFileNumber;
use openswos_competitions_json_resource::{CompetitionsDocument, CompetitionsFile, SymbolId};
use openswos_oracle::tables::SeedGroups;
use openswos_world_rules_resource::{EuropeanEnd, FinalsQualifier, FinalsQualifying, SeedGroup};

use crate::error::ExtractError;

/// The career index's file.
const CAREER: &str = "career.json";

/// The European cups' copies, in upstream's order: the champions' cup, the cup winners' cup,
/// the UEFA Cup (career_eurocups.c `_euroCupCopy`, `_cupWinnersCupCopy`, `_uefaCupCopy`).
const EUROPEAN_CUPS: [&str; 3] = ["_euroCupCopy", "_cupWinnersCupCopy", "_uefaCupCopy"];

/// The national teams' file whose coach plays the European Championship's qualifiers
/// (career_season.c `Career_AdvanceToNextSeason_UpdateCompetitions`: `_selTeamNumber >> 8` 0x50,
/// Europe's).
const CHAMPIONSHIP_FILE: u8 = 0x50;

/// A qualifier as upstream's code lists it: its copy, the teams it qualifies, the career's own
/// count of its teams (save_format_json.c `emit_comp_copy_dynamic`'s index), when it keeps one.
type Listed = (&'static str, u16, Option<u8>);

/// The European Championship's finals' copy and its qualifiers
/// (`Career_UpdateEuropeanChampionshipCompetitions`).
const CHAMPIONSHIP: (&str, [Listed; 8]) = (
    "_europeanChampionships2Copy",
    [
        ("_ecQualifyingGroup1Copy", 2, None),
        ("_ecQualifyingGroup2Copy", 2, None),
        ("_ecQualifyingGroup3Copy", 2, None),
        ("_ecQualifyingGroup4Copy", 2, None),
        ("_ecQualifyingGroup5Copy", 2, None),
        ("_ecQualifyingGroup6Copy", 2, None),
        ("_ecQualifyingGroup7Copy", 2, None),
        ("_ecQualifyingGroup8Copy", 1, None),
    ],
);

/// The World Cup's finals' copy and its qualifiers (`Career_UpdateWorldCupCompetitions`): its
/// group 8's and Oceania's teams the counts the career keeps (`comp_copy_dynamic` 0 and 1).
const WORLD_CUP: (&str, [Listed; 13]) = (
    "_worldCup2Copy",
    [
        ("_worldCupQualifyingGroup1Copy", 2, None),
        ("_worldCupQualifyingGroup2Copy", 2, None),
        ("_worldCupQualifyingGroup3Copy", 2, None),
        ("_worldCupQualifyingGroup4Copy", 2, None),
        ("_worldCupQualifyingGroup5Copy", 2, None),
        ("_worldCupQualifyingGroup6Copy", 2, None),
        ("_worldCupQualifyingGroup7Copy", 2, None),
        ("_worldCupQualifyingGroup8Copy", 2, Some(0)),
        ("_northAmericaWorldCupQualificationCopy", 3, None),
        ("_southAmericaWorldCupQualificationCopy", 4, None),
        ("_africaWorldCupQualificationCopy", 5, None),
        ("_asiaWorldCupQualificationCopy", 2, None),
        ("_oceaniaWorldCupQualificationCopy", 1, Some(1)),
    ],
);

/// The season update's rules of `competitions`: its European cups with `seeds` (each cup's
/// groups, their countries and how many each takes, as upstream compiles them), its finals'
/// qualifiers; each copy upstream names the record the career index copies into it.
///
/// # Errors
///
/// When `competitions` has no career index, or the index makes none of the copies named.
pub(crate) fn season_update(
    competitions: &BTreeMap<String, CompetitionsDocument>,
    seeds: &[SeedGroups; 3],
) -> Result<(EuropeanEnd, FinalsQualifying, FinalsQualifying), ExtractError> {
    let Some(CompetitionsFile::Career(career)) =
        competitions.get(CAREER).map(|document| &document.file)
    else {
        return Err(ExtractError::NoCompetitionFile(CAREER));
    };
    let record_of = |copy: &str| -> Result<SymbolId, ExtractError> {
        career
            .contests
            .iter()
            .find(|contest| {
                contest
                    .competition_copy
                    .as_ref()
                    .is_some_and(|named| named.as_str() == copy)
            })
            .and_then(|contest| contest.competition.clone())
            .ok_or_else(|| ExtractError::NoCareerCopy(copy.to_owned()))
    };
    let european = EuropeanEnd {
        cups: EUROPEAN_CUPS
            .iter()
            .map(|copy| record_of(copy))
            .collect::<Result<_, _>>()?,
        seeds: seeds
            .iter()
            .map(|groups| {
                groups
                    .iter()
                    .map(|(countries, take)| SeedGroup {
                        countries: countries.iter().copied().map(TeamFileNumber).collect(),
                        take: *take,
                    })
                    .collect()
            })
            .collect(),
    };
    let finals = |file: Option<u8>, (finals, qualifiers): (&str, &[Listed])| {
        Ok::<_, ExtractError>(FinalsQualifying {
            file: file.map(TeamFileNumber),
            finals: record_of(finals)?,
            qualifiers: qualifiers
                .iter()
                .map(|&(copy, places, counted)| {
                    Ok(FinalsQualifier {
                        competition: record_of(copy)?,
                        places,
                        counted,
                    })
                })
                .collect::<Result<_, ExtractError>>()?,
        })
    };
    let championship = finals(Some(CHAMPIONSHIP_FILE), (CHAMPIONSHIP.0, &CHAMPIONSHIP.1))?;
    let world_cup = finals(None, (WORLD_CUP.0, &WORLD_CUP.1))?;
    Ok((european, championship, world_cup))
}
