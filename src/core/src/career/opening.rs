//! A career's opening as a world's data (docs/PLAN.md M7 #9c4): the career contests' copies as
//! their templates make them (upstream `InitCareer`'s copies of `_careerContests`' records: each
//! its record's teams' list, the two counts the career keeps its qualifiers' records'), and the
//! first season's clubs (the European cups' `.TMD`s' records, `LoadSomeEuroCup`: the world's
//! `rules/europe.json` names each cup's file, which the assembled package holds).

use thiserror::Error;

use super::init_career::CareerOpening;
use super::state::{Contests, CupPick};
use crate::sim::RECORD_LEN;
use crate::world::{CompetitionRef, World};

/// A copy's teams' list's bytes (`teamSeedList[32]`'s pairs), its seeds' and zeros past them.
const SEED_LIST_ROOM: usize = 64;

/// Why a world's career opening is not the career's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OpeningError {
    /// A qualifier the career keeps a count of is no career contest's, or its record no cup's.
    #[error("the career's counted qualifier {0}: no cup's career contest")]
    Counted(String),
    /// The world names no first season's clubs (no `rules/europe.json`).
    #[error("the world names no first season's clubs (rules/europe.json)")]
    NoFirstSeason,
    /// A first season's file the package does not hold (your copy of the game's).
    #[error("the first season's file {0} is not in the package (the assembled one holds it)")]
    NoFile(String),
}

/// A world's career opening, as the career reads it ([`CareerOpening`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningData {
    /// The first season's clubs' records, in their files' order.
    first_season: Vec<[u8; RECORD_LEN]>,
    /// The career contests' copies, as their templates.
    contests: Contests,
}

impl OpeningData {
    /// The career opening of `world`.
    ///
    /// # Errors
    ///
    /// An [`OpeningError`].
    pub fn of_world(world: &World) -> Result<Self, OpeningError> {
        Ok(Self {
            first_season: first_season(world)?,
            contests: template_contests(world)?,
        })
    }

    /// The career's opening of club `team` at tick `tick`.
    #[must_use]
    pub fn opening(&self, team: u16, tick: u16) -> CareerOpening<'_> {
        CareerOpening {
            team,
            tick,
            first_season: &self.first_season,
            contests: &self.contests,
        }
    }
}

/// The career contests' copies as their templates make them: each its record's teams' list
/// (`{country, ordinal}` pairs, zeros past them to the list's room; none for a record of no
/// list, its `team_list_offset` none), up to the index's end (a contest of no competition); the
/// counts the career keeps of its
/// qualifiers (the season's end's `counted`) their cups' round captions' base (byte 13 of the
/// copy, as upstream reads it); no national coach's season's competitions.
///
/// # Errors
///
/// [`OpeningError::Counted`] for a counted qualifier of no cup's career contest.
pub fn template_contests(world: &World) -> Result<Contests, OpeningError> {
    let team_lists = world
        .career()
        .iter()
        .take_while(|contest| contest.competition.is_some())
        .map(|contest| {
            let seeds: &[openswos_common::TeamId] = match contest.competition {
                Some(CompetitionRef::Cup(cup)) => &world.cup(cup).seeds,
                Some(CompetitionRef::Tournament(tournament)) => &world.tournament(tournament).seeds,
                Some(CompetitionRef::League(_) | CompetitionRef::Playoff(_)) | None => &[],
            };
            let listed = contest
                .competition
                .is_some_and(|competition| world.header(competition).team_list_offset.byte() != 0);
            if !listed {
                return Vec::new();
            }
            let mut list: Vec<u8> = seeds.iter().flat_map(|team| team.to_bytes()).collect();
            list.resize(SEED_LIST_ROOM.max(list.len()), 0);
            list
        })
        .collect();
    let mut dynamic = [0; 2];
    let end = world.season_end();
    let qualifiers = [&end.championship, &end.world_cup]
        .into_iter()
        .flatten()
        .flat_map(|finals| &finals.qualifiers);
    for qualifier in qualifiers {
        let Some(counted) = qualifier.counted else {
            continue;
        };
        let refused = || OpeningError::Counted(qualifier.competition.as_str().to_owned());
        let slot = dynamic.get_mut(usize::from(counted)).ok_or_else(refused)?;
        *slot = match world.competition(&qualifier.competition) {
            Some(CompetitionRef::Cup(cup)) => world.cup(cup).record.round_string_base.byte(),
            Some(
                CompetitionRef::League(_)
                | CompetitionRef::Tournament(_)
                | CompetitionRef::Playoff(_),
            )
            | None => return Err(refused()),
        };
    }
    Ok(Contests {
        team_lists,
        dynamic,
        pick_list: [CupPick::Empty; super::state::PICK_LIST_LEN],
    })
}

/// The first season's clubs' records: each file the world names, in its order, its records as
/// they are.
///
/// # Errors
///
/// [`OpeningError::NoFirstSeason`], [`OpeningError::NoFile`].
fn first_season(world: &World) -> Result<Vec<[u8; RECORD_LEN]>, OpeningError> {
    let files = world
        .first_season_files()
        .ok_or(OpeningError::NoFirstSeason)?;
    let mut records = Vec::new();
    for first in files {
        let clubs = world
            .first_season_clubs(&first.file)
            .ok_or_else(|| OpeningError::NoFile(first.file.clone()))?;
        records.extend_from_slice(clubs);
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::package;
    use openswos_common::Importer;
    use openswos_test_utils::assets_path;
    use openswos_tmd_resource::TmdFileFormat;
    use openswos_world_rules_resource::{Europe, FirstSeasonFile};

    /// The committed European Cup's first season's file (the PC game's) and its name.
    const EUROCUP: &str = "EUROCUP.TMD";

    /// A fixture's club and tick.
    const CLUB: u16 = 0x0801;

    /// See [`CLUB`].
    const TICK: u16 = 0x1234;

    /// The committed `.TMD`'s bytes.
    fn eurocup() -> Vec<u8> {
        std::fs::read(assets_path().join("TMD").join(EUROCUP)).expect("the fixture")
    }

    /// The fixture world, its first season's file named, held or not.
    fn world_with(named: bool, held: bool) -> World {
        let mut package = package();
        if named {
            package.rules.europe = Some(Europe {
                first_season: vec![FirstSeasonFile {
                    cup: openswos_competitions_json_resource::SymbolId("_euroCup".to_owned()),
                    file: EUROCUP.to_owned(),
                }],
            });
        }
        if held {
            let clubs = TmdFileFormat::import(&eurocup()).expect("a pool");
            package.first_season.insert(EUROCUP.to_owned(), clubs);
        }
        World::from_package(&package).expect("a valid world")
    }

    #[test]
    fn the_contests_are_their_records_lists_to_the_index_s_end() {
        let world = world_with(false, false);
        let contests = template_contests(&world).expect("the templates");
        let [euro_cup, friendly] = contests.team_lists.as_slice() else {
            panic!("the index's two contests before its end");
        };
        assert_eq!(
            (euro_cup.len(), friendly.len()),
            (SEED_LIST_ROOM, SEED_LIST_ROOM)
        );
        assert!(
            friendly.iter().all(|&byte| byte == 0),
            "the friendly seeds none"
        );
        assert_eq!(contests.dynamic, [0, 0], "no counted qualifier");
        assert_eq!(
            contests.pick_list,
            [CupPick::Empty; super::super::state::PICK_LIST_LEN]
        );
    }

    #[test]
    fn the_first_season_is_its_files_records_as_they_are() {
        let data = OpeningData::of_world(&world_with(true, true)).expect("an opening");
        let opening = data.opening(CLUB, TICK);
        let bytes = eurocup();
        let (records, _) = bytes.as_chunks::<RECORD_LEN>();
        assert_eq!(opening.first_season, records);
        assert_eq!((opening.team, opening.tick), (CLUB, TICK));
        assert_eq!(
            OpeningData::of_world(&world_with(true, false)),
            Err(OpeningError::NoFile(EUROCUP.to_owned())),
            "the committed package holds no file"
        );
        assert_eq!(
            OpeningData::of_world(&world_with(false, true)),
            Err(OpeningError::NoFirstSeason)
        );
    }
}
