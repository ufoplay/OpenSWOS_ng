//! A national coach's seasons (docs/PLAN.md M7 #9b3): `rules/national_seasons.json` and
//! `competitions/national_teams.json`. Upstream compiles the tables (src/competition_data.c,
//! src/swos_data_bulk_imports.c, src/swos_amiga_data_imports.c, src/swos_amiga_ptr_imports.c),
//! read through the oracle; which region each of its lists and qualifications is, and the
//! friendlies' copies, are its code's (src/career_season.c `Career_SetCupPickList_ForSelectedRegion`,
//! `setupWorldCupQualifyingGroups`, `setupFriendlyCupTeams`), stated here.

use std::collections::BTreeMap;

use openswos_common::TeamFileNumber;
use openswos_common::json::TrailingNewline;
use openswos_competitions_json_resource::{CompetitionsDocument, CompetitionsFile, SymbolId};
use openswos_national_teams_json_resource::{
    DATA_JSON_INDENT, JobOfferPick, ManagerNationality, NationalTeamRecord, NationalTeams,
    NationalTeamsDocument,
};
use openswos_oracle::tables::CompiledNational;
use openswos_world_rules_resource::{
    ContinentalCompetitions, GroupedCompetitions, NationalCycle, NationalFriendlies,
    NationalRegion, NationalSeasons, PICKS, Pick, PickList, PickMark, QualifyingCount,
    RegionCompetitions, RegionQualifying, RegionTour, WorldCupQualifying,
};

use crate::error::ExtractError;

/// The career index's file.
const CAREER: &str = "career.json";

/// The grouped region's national teams' file (Europe's, upstream `0x50`): its lists the
/// table's first eight (`setCupPickList_Europe`), its World Cup's groups'.
const GROUPED: u8 = 0x50;

/// The grouped region's lists.
const GROUPED_LISTS: usize = 8;

/// The other regions' files in the table's order of their lists, six each
/// (`setCupPickListCommon`'s callers): South America's, Africa's, Asia's, North America's,
/// Oceania's.
const CONTINENTS: [u8; 5] = [0x52, 0x51, 0x54, 0x53, 0x55];

/// Another region's lists.
const CONTINENTAL_LISTS: usize = 6;

/// The regions' first file: the season kinds' table is by region from it.
const FIRST_REGION: u8 = 0x50;

/// The other regions' qualifications of the World Cup in the order upstream fills them, their
/// copies, files and counts (`setupWorldCupQualifyingGroups`: Oceania's its hosts').
const QUALIFICATIONS: [(&str, u8, QualifyingCount); 5] = [
    (
        "_northAmericaWorldCupQualificationCopy",
        0x53,
        QualifyingCount::Record,
    ),
    (
        "_southAmericaWorldCupQualificationCopy",
        0x52,
        QualifyingCount::Record,
    ),
    (
        "_africaWorldCupQualificationCopy",
        0x51,
        QualifyingCount::Record,
    ),
    (
        "_asiaWorldCupQualificationCopy",
        0x54,
        QualifyingCount::Record,
    ),
    (
        "_oceaniaWorldCupQualificationCopy",
        0x55,
        QualifyingCount::Hosts,
    ),
];

/// The friendlies' copies: the friendly's, the invitation tournament's, the tour's
/// (`setupFriendlyCupTeams`, `setupInvitationTournamentTeams`, `setupTourCupTeams`).
const FRIENDLIES: [&str; 3] = ["_friendlyCopy", "_invitationTournamentCopy", "_tourCopy"];

/// The regions a tour is of, in the order of the tours' names (`_tourStringTable`: the draw's
/// region is its first file's, `randRegion + 0x50`).
const TOURS: [u8; 6] = [0x50, 0x51, 0x52, 0x53, 0x54, 0x55];

/// A list's saved ids of the marks (upstream's oracle's: the end -1, the division's mark -2,
/// none -3).
const END_ID: i32 = -1;

/// See [`END_ID`].
const DIVISION_ID: i32 = -2;

/// See [`END_ID`].
const NONE_ID: i32 = -3;

/// A cycle's World Cup's qualifying team of none (`-1`).
const NO_TEAM: i16 = -1;

/// The national coach's seasons and the national teams of `compiled`, the career index's copies
/// of `competitions` named.
///
/// # Errors
///
/// When `competitions` has no career index, a table names no copy of it, a region's lists are
/// not all there, or the national teams do not make a file.
pub(crate) fn national(
    competitions: &BTreeMap<String, CompetitionsDocument>,
    compiled: &CompiledNational,
) -> Result<(NationalSeasons, NationalTeamsDocument), ExtractError> {
    let Some(CompetitionsFile::Career(career)) =
        competitions.get(CAREER).map(|document| &document.file)
    else {
        return Err(ExtractError::NoCompetitionFile(CAREER));
    };
    let copy_of = |id: i32| -> Result<SymbolId, ExtractError> {
        usize::try_from(id)
            .ok()
            .and_then(|index| career.contests.get(index))
            .and_then(|contest| contest.competition_copy.clone())
            .ok_or(ExtractError::NationalTable(
                "a pick of no career contest's copy",
            ))
    };
    let pick = |id: i32| -> Result<Pick, ExtractError> {
        Ok(match id {
            END_ID => Pick::Mark(PickMark::End),
            DIVISION_ID => Pick::Mark(PickMark::Division),
            NONE_ID => Pick::Mark(PickMark::None),
            id => Pick::Contest(copy_of(id)?),
        })
    };
    let list = |ids: &[i32; PICKS]| -> Result<PickList, ExtractError> {
        let [a, b, c, d, e] = *ids;
        Ok([pick(a)?, pick(b)?, pick(c)?, pick(d)?, pick(e)?])
    };
    let groups = |ids: &[i32]| {
        ids.iter()
            .map(|&id| copy_of(id))
            .collect::<Result<Vec<_>, _>>()
    };
    let kinds = |file: u8| -> Result<Vec<u8>, ExtractError> {
        file.checked_sub(FIRST_REGION)
            .and_then(|at| compiled.kinds.get(usize::from(at)))
            .cloned()
            .ok_or(ExtractError::NationalTable("a region of no season kinds"))
    };
    let (grouped, continental) = compiled
        .picks
        .split_at(GROUPED_LISTS.min(compiled.picks.len()));
    let [
        world_cup,
        world_cup_invite,
        championship,
        championship_invite,
        world_qualifying_host,
        world_qualifying,
        qualifying_host,
        qualifying,
    ] = grouped
    else {
        return Err(ExtractError::NationalTable("the grouped region's lists"));
    };
    let mut regions = vec![NationalRegion {
        file: TeamFileNumber(GROUPED),
        season_kinds: kinds(GROUPED)?,
        competitions: RegionCompetitions::Grouped(Box::new(GroupedCompetitions {
            world_cup: list(world_cup)?,
            world_cup_invite: list(world_cup_invite)?,
            championship: list(championship)?,
            championship_invite: list(championship_invite)?,
            world_qualifying_host: list(world_qualifying_host)?,
            world_qualifying: list(world_qualifying)?,
            qualifying_host: list(qualifying_host)?,
            qualifying: list(qualifying)?,
            groups: groups(&compiled.championship_groups)?,
        })),
    }];
    let (lists, rest) = continental.as_chunks::<CONTINENTAL_LISTS>();
    if lists.len() != CONTINENTS.len() || !rest.is_empty() {
        return Err(ExtractError::NationalTable("the other regions' lists"));
    }
    for (&file, lists) in CONTINENTS.iter().zip(lists) {
        let [
            world_cup,
            world_cup_invite,
            cup_finalist,
            cup_non_finalist,
            cup,
            invite,
        ] = lists;
        regions.push(NationalRegion {
            file: TeamFileNumber(file),
            season_kinds: kinds(file)?,
            competitions: RegionCompetitions::Continental(Box::new(ContinentalCompetitions {
                world_cup: list(world_cup)?,
                world_cup_invite: list(world_cup_invite)?,
                cup_finalist: list(cup_finalist)?,
                cup_non_finalist: list(cup_non_finalist)?,
                cup: list(cup)?,
                invite: list(invite)?,
            })),
        });
    }
    let qualifications = QUALIFICATIONS
        .iter()
        .map(|&(copy, file, teams)| RegionQualifying {
            file: TeamFileNumber(file),
            contest: SymbolId(copy.to_owned()),
            teams,
        })
        .collect();
    let [friendly, invitation, tour] = FRIENDLIES.map(|copy| SymbolId(copy.to_owned()));
    let seasons = NationalSeasons {
        counted: Some(compiled.counted),
        drawn: Some(compiled.drawn),
        hiring: [compiled.hiring.0, compiled.hiring.1],
        regions,
        world_cup: WorldCupQualifying {
            file: TeamFileNumber(GROUPED),
            groups: groups(&compiled.world_groups)?,
            regions: qualifications,
        },
        friendlies: NationalFriendlies {
            friendly,
            invitation,
            tour,
            tours: TOURS
                .into_iter()
                .zip(&compiled.tours)
                .map(|(file, name)| RegionTour {
                    file: TeamFileNumber(file),
                    name: name.clone(),
                })
                .collect(),
        },
        cycles: compiled
            .cycles
            .iter()
            .map(|&(world_cup, championship)| NationalCycle {
                world_cup: (world_cup != NO_TEAM).then_some(world_cup.cast_unsigned()),
                championship,
            })
            .collect(),
    };
    Ok((seasons, national_teams(compiled)?))
}

/// The national teams of `compiled`: all its records, its manager's nationalities, its job
/// offers' pick.
pub(crate) fn national_teams(
    compiled: &CompiledNational,
) -> Result<NationalTeamsDocument, ExtractError> {
    let records = compiled
        .records
        .iter()
        .map(|&(team, nationality, club_file, skill)| {
            let [high, low] = skill.to_be_bytes();
            let [file, ordinal] = team.to_be_bytes();
            NationalTeamRecord::from_bytes([file, ordinal, nationality, club_file, high, low])
        })
        .collect();
    let nationalities = compiled
        .nationalities
        .iter()
        .map(|&code| ManagerNationality::try_from(code))
        .collect::<Result<_, _>>()
        .map_err(|_| ExtractError::NationalTable("OTHER among the nationalities"))?;
    let pick = JobOfferPick::try_from(compiled.job_offer_pick)
        .map_err(|_| ExtractError::NationalTable("the job offers' pick"))?;
    let teams = NationalTeams::new(records, Some(nationalities), Some(pick))
        .map_err(|_| ExtractError::NationalTable("the national teams"))?;
    Ok(NationalTeamsDocument {
        teams,
        indent: DATA_JSON_INDENT,
        trailing_newline: TrailingNewline::Absent,
    })
}
