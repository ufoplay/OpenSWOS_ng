//! A country's competitions at the season's end (docs/PLAN.md M7 #8h2; upstream
//! src/career_season.c `Career_ProcessCompetitionForNextSeason` and its parts): the promotion
//! play-off a league's division leads to (`processDiyLeagueQualificationEntry`'s walk: its
//! play-off and its link, the qualified teams' indices then the weights its places move them
//! by); a country's competitions advanced ([`end_country`]); the European cups' slots
//! ([`update_european_cup`]); a national coach's finals' qualifiers ([`update_championship`],
//! [`update_world_cup`]); the Copa Libertadores ([`update_copa`]); the season's update of them
//! all ([`update_season`]).

mod copa;
mod country;
mod europe;
mod menus;
mod national;
mod update;

use openswos_common::json::JsonByte;

pub use copa::{CopaQualification, CopaWorld, expected_entrants, update_copa};
pub(crate) use country::with_cup_record;
pub use country::{
    CountryEnd, EndRecords, Finished, FinishedKind, NoSeasonEndComponents, Own, QUALIFIED_INDICES,
    SeasonEndComponents, SeasonEndError, end_country,
};
pub use europe::{EuropeanSlot, update_european_cup};
pub use national::{Finals, NationalEnd, Qualifier, update_championship, update_world_cup};
pub use update::{InPlay, Quaternary, SeasonUpdate, UpdateRecords, update_season};

use openswos_world::{LeagueBlock, LeagueLink, LeagueRef, PlayoffRef, World};

/// The bytes of a division's record (upstream `Division`): the step from one division's
/// qualification link to the next's.
const DIVISION_BYTES: u8 = 6;

/// The divisions upstream's walk reaches a play-off of: the second (the league's own link),
/// the third and the fourth (its blocks' play-offs, the first block's and the next's).
const SECOND: usize = 1;

/// See [`SECOND`].
const THIRD: usize = 2;

/// See [`SECOND`].
const FOURTH: usize = 3;

/// A division's promotion play-off: the play-off, and its link (its qualified teams' indices
/// among those the season's divisions gathered, a big-endian word each, then its weights: a
/// row of its teams a place).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DivisionPlayoff {
    /// The play-off.
    pub playoff: PlayoffRef,
    /// Its link's bytes.
    pub link: Vec<u8>,
}

/// The promotion play-off division `division` of league `league` leads to at the season's end
/// (upstream `processDiyLeagueQualificationEntry`'s walk): none for a league the world plays
/// none of (`World::promotion_play_offs`; upstream's English league alone), a division of no
/// qualification link, or one whose link is its next's plus a division's record (the league's
/// last division aside); the second division the league's own (its first link a play-off, its
/// promotion links' bytes), the third the block of its second link's, the fourth that block's
/// next's (a block's play-off and its qualifier pairs); none past them.
#[must_use]
pub fn division_playoff(
    world: &World,
    league: LeagueRef,
    division: usize,
) -> Option<DivisionPlayoff> {
    if !world.promotion_play_offs(league) {
        return None;
    }
    let league_record = world.league(league);
    let record = &league_record.record;
    let link = record.divisions.get(division)?.qualifier_link_offset.byte();
    if link == 0 {
        return None;
    }
    let next = division + 1;
    if u8::try_from(next).ok() != Some(record.divisions_count.byte())
        && record.divisions.get(next).is_some_and(|following| {
            following
                .qualifier_link_offset
                .byte()
                .wrapping_add(DIVISION_BYTES)
                == link
        })
    {
        return None;
    }
    let links = league_record.playoff_links.as_deref()?;
    let block = |hops: usize| -> Option<&LeagueBlock> {
        let Some(Some(LeagueLink::Block(first))) = links.get(1) else {
            return None;
        };
        let mut block = world.league_block(*first);
        for _ in 0..hops {
            block = world.league_block(block.next?);
        }
        Some(block)
    };
    let (playoff, bytes): (PlayoffRef, &[JsonByte]) = match division {
        SECOND => {
            let Some(Some(LeagueLink::Playoff(playoff))) = links.first() else {
                return None;
            };
            (*playoff, record.promotion_link_data.as_deref()?)
        }
        THIRD | FOURTH => {
            let block = block(division - THIRD)?;
            (block.playoffs?, block.qualifier_index_pairs.as_deref()?)
        }
        _ => return None,
    };
    Some(DivisionPlayoff {
        playoff,
        link: bytes.iter().map(|byte| byte.byte()).collect(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use openswos_common::json::JsonByte;
    use openswos_competitions_json_resource::{CompetitionsFile, SymbolId};

    use super::*;
    use openswos_world::CompetitionRef;
    use openswos_world::fixture::package;
    use openswos_world_package_resource::WorldPackage;

    /// The small world's competition file `name`.
    fn file<'p>(package: &'p mut WorldPackage, name: &str) -> &'p mut CompetitionsFile {
        &mut package
            .competitions
            .get_mut(name)
            .unwrap_or_else(|| panic!("the small world's {name}"))
            .file
    }

    /// The small world's English league of four divisions, their links' offsets `links`, its
    /// promotion links' bytes 0 1 2 3; its first block's play-off and pairs 9 8, its second's
    /// none; its divisions' play-offs played when `played`.
    pub(crate) fn world(links: [i16; 4], played: bool) -> World {
        let mut package = package();
        let byte = |byte: i16| JsonByte::try_from(byte).expect("a byte");
        let bytes = |bytes: &[i16]| bytes.iter().map(|&value| byte(value)).collect();
        let CompetitionsFile::Leagues(leagues) = file(&mut package, "leagues.json") else {
            panic!("the leagues");
        };
        let league = leagues
            .leagues
            .iter_mut()
            .find(|league| league.id.as_str() == "_englishLeague")
            .expect("England's league");
        let division = league.divisions[0].clone();
        league.divisions = links
            .iter()
            .map(|&link| {
                let mut division = division.clone();
                division.qualifier_link_offset = byte(link);
                division
            })
            .collect();
        league.divisions_count = byte(4);
        league.promotion_link_data = Some(bytes(&[0, 1, 2, 3]));
        let CompetitionsFile::LeagueBlocks(blocks) = file(&mut package, "league_blocks.json")
        else {
            panic!("the league blocks");
        };
        blocks.groups[0].qualifier_index_pairs = Some(bytes(&[9, 8]));
        if played {
            package
                .rules
                .competition_classes
                .as_mut()
                .expect("the classes")
                .promotion_play_offs
                .push(SymbolId("_englishLeague".to_owned()));
        }
        World::from_package(&package).expect("a valid world")
    }

    /// The small world's English league.
    pub(crate) fn england(world: &World) -> LeagueRef {
        let Some(CompetitionRef::League(league)) =
            world.competition(&SymbolId("_englishLeague".to_owned()))
        else {
            panic!("England's league");
        };
        league
    }

    /// The small world's play-off.
    pub(crate) fn playoff(world: &World) -> PlayoffRef {
        let Some(CompetitionRef::Playoff(playoff)) =
            world.competition(&SymbolId("_div1Playoffs".to_owned()))
        else {
            panic!("the play-off");
        };
        playoff
    }

    /// Each division's play-off of `world`'s English league.
    fn playoffs(world: &World) -> Vec<Option<DivisionPlayoff>> {
        (0..5)
            .map(|division| division_playoff(world, england(world), division))
            .collect()
    }

    #[test]
    fn the_second_and_third_divisions_lead_to_their_links_play_offs() {
        let world = world([0, 46, 120, -62], true);
        let playoff = playoff(&world);
        assert_eq!(
            playoffs(&world),
            [
                None,
                Some(DivisionPlayoff {
                    playoff,
                    link: vec![0, 1, 2, 3]
                }),
                Some(DivisionPlayoff {
                    playoff,
                    link: vec![9, 8]
                }),
                None,
                None,
            ],
            "the first of no link, the fourth's block of no play-off, none past them"
        );
    }

    #[test]
    fn a_league_the_world_plays_none_of_or_a_division_of_no_link_leads_to_none() {
        let world = world([0, 46, 120, -62], false);
        assert_eq!(playoffs(&world), [None, None, None, None, None]);
        let world = self::world([0, 0, 120, -62], true);
        assert_eq!(playoffs(&world)[1], None, "the second of no link");
    }

    #[test]
    fn a_link_its_nexts_plus_a_division_leads_to_none_but_the_last_divisions() {
        // The second's link the third's plus 6 (wrapping): none; the third's its last's plus
        // 6: none; the last's, of no next, its own.
        let world = world([0, 132, 126, 120], true);
        assert_eq!(playoffs(&world)[1..3], [None, None]);
        let world = self::world([0, 2, 8, 3], true);
        assert!(playoffs(&world)[1].is_some() && playoffs(&world)[2].is_some());
    }
}
