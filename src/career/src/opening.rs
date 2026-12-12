//! A career's opening as a world's data (docs/PLAN.md M7 #9c4): the career contests' copies as
//! their templates make them (upstream `InitCareer`'s copies of `_careerContests`' records: each
//! its record's teams' list, the two counts the career keeps its qualifiers' records'), and the
//! first season's clubs (the European cups' `.TMD`s' records, `LoadSomeEuroCup`: the world's
//! `rules/europe.json` names each cup's file, which the assembled package holds; in a world
//! without it, its European knockouts' clubs or its league phases', `Career_LoadWorldEuropeTmd`,
//! M8 #6l14, #7c).

use thiserror::Error;

use super::init_career::CareerOpening;
use super::state::{Contests, CupPick};
use openswos_competition::league_phase::CLUBS as LEAGUE_PHASE_CLUBS;
use openswos_sim::RECORD_LEN;
use openswos_world::{CompetitionRef, World};

/// A copy's teams' list's bytes (`teamSeedList[32]`'s pairs), its seeds' and zeros past them.
const SEED_LIST_ROOM: usize = 64;

/// Why a world's career opening is not the career's.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OpeningError {
    /// A qualifier the career keeps a count of is no career contest's, or its record no cup's.
    #[error("the career's counted qualifier {0}: no cup's career contest")]
    Counted(String),
    /// The world names no first season's clubs (no `rules/europe.json`, no knockouts, no league
    /// phase).
    #[error(
        "the world names no first season's clubs (rules/europe.json, its knockouts, a league phase)"
    )]
    NoFirstSeason,
    /// A European knockout cup, by id, no cup of a career contest that lists as many clubs as it
    /// plays (upstream reads on past its list).
    #[error("the knockout cup {0}: no career contest's cup listing the clubs it plays")]
    Knockout(String),
    /// A league phase of competition id `0` no career contest of its clubs plays (upstream's
    /// own list is of its 36).
    #[error("league phase {0}: no career contest of its {LEAGUE_PHASE_CLUBS} clubs plays it")]
    LeaguePhase(u8),
    /// A first season's file the package does not hold (your copy of the game's).
    #[error("the first season's file {0} is not in the package (the assembled one holds it)")]
    NoFile(String),
}

/// A world's first season's clubs, the transfer market's pool's at a career's start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirstSeason {
    /// The European cups' files' records, in their files' order, as they are (`LoadSomeEuroCup`:
    /// `rules/europe.json`'s files).
    Records(Vec<[u8; RECORD_LEN]>),
    /// The clubs of the world's European knockouts or league phases, in their lists' order
    /// (`Career_LoadWorldEuropeTmd`), each's record its team file's as the career loads it.
    Clubs(Vec<u16>, ClubsOf),
}

/// Whose clubs a world's first season's are ([`FirstSeason::Clubs`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClubsOf {
    /// Its European knockouts' (`World_EuropeKnockouts`' cups: each its first as many as it
    /// plays).
    Knockouts,
    /// Its league phases' (`World_LeaguePhaseCups`' lists: each its first 36).
    LeaguePhases,
}

/// A world's career opening, as the career reads it ([`CareerOpening`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpeningData {
    /// The first season's clubs.
    first_season: FirstSeason,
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
        .collect::<Vec<_>>();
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
        team_lists: team_lists.into(),
        dynamic,
        pick_list: [CupPick::Empty; super::state::PICK_LIST_LEN],
    })
}

/// The first season's clubs: each file the world names, in its order, its records as they are;
/// else the world's league phases' clubs ([`league_phase_clubs`]).
///
/// # Errors
///
/// [`OpeningError::NoFirstSeason`], [`OpeningError::NoFile`], [`OpeningError::LeaguePhase`].
fn first_season(world: &World) -> Result<FirstSeason, OpeningError> {
    let Some(files) = world.first_season_files() else {
        if world.european_knockouts().is_some() {
            return knockout_clubs(world)
                .map(|clubs| FirstSeason::Clubs(clubs, ClubsOf::Knockouts));
        }
        if !world.league_phases().plays_any() {
            return Err(OpeningError::NoFirstSeason);
        }
        return league_phase_clubs(world)
            .map(|clubs| FirstSeason::Clubs(clubs, ClubsOf::LeaguePhases));
    };
    let mut records = Vec::new();
    for first in files {
        let clubs = world
            .first_season_clubs(&first.file)
            .ok_or_else(|| OpeningError::NoFile(first.file.clone()))?;
        records.extend_from_slice(clubs);
    }
    Ok(FirstSeason::Records(records))
}

/// The clubs of `world`'s European knockouts (upstream `World_EuropeKnockouts`' cups, the
/// season end's European cups, `rules/season.json`): for each, in their order, the first of its
/// list as many as it plays (its record's `teams`).
///
/// # Errors
///
/// [`OpeningError::NoFirstSeason`] when the season end names no European cups,
/// [`OpeningError::Knockout`] for one that is no cup's, or lists fewer clubs.
fn knockout_clubs(world: &World) -> Result<Vec<u16>, OpeningError> {
    let european = world
        .season_end()
        .european
        .as_ref()
        .ok_or(OpeningError::NoFirstSeason)?;
    let mut clubs = Vec::new();
    for id in &european.cups {
        let refused = || OpeningError::Knockout(id.as_str().to_owned());
        let cup = match world.competition(id) {
            Some(CompetitionRef::Cup(cup)) => world.cup(cup),
            Some(
                CompetitionRef::League(_)
                | CompetitionRef::Tournament(_)
                | CompetitionRef::Playoff(_),
            )
            | None => return Err(refused()),
        };
        let seeds = cup
            .seeds
            .get(..usize::from(cup.record.teams.byte()))
            .ok_or_else(refused)?;
        clubs.extend(
            seeds
                .iter()
                .map(|team| u16::from_be_bytes([team.file.0, team.ordinal.0])),
        );
    }
    Ok(clubs)
}

/// The clubs of `world`'s league phases (upstream `World_LeaguePhaseCups`' records' lists): for
/// each league phase's competition id, in their order, the first career contest playing it, the
/// first 36 of its record's list.
///
/// # Errors
///
/// [`OpeningError::LeaguePhase`] for a league phase no career contest of 36 clubs plays.
fn league_phase_clubs(world: &World) -> Result<Vec<u16>, OpeningError> {
    let mut clubs = Vec::new();
    for id in world.league_phases().ids() {
        let seeds = world
            .career()
            .iter()
            .filter_map(|contest| contest.competition)
            .find(|&competition| world.header(competition).comp_id.byte() == id)
            .and_then(|competition| match competition {
                CompetitionRef::Cup(cup) => Some(&world.cup(cup).seeds),
                CompetitionRef::Tournament(tournament) => Some(&world.tournament(tournament).seeds),
                CompetitionRef::League(_) | CompetitionRef::Playoff(_) => None,
            })
            .and_then(|seeds| seeds.get(..LEAGUE_PHASE_CLUBS))
            .ok_or(OpeningError::LeaguePhase(id))?;
        clubs.extend(
            seeds
                .iter()
                .map(|team| u16::from_be_bytes([team.file.0, team.ordinal.0])),
        );
    }
    Ok(clubs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_common::Importer;
    use openswos_test_utils::assets_path;
    use openswos_tmd_resource::TmdFileFormat;
    use openswos_world::fixture::package;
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
        assert_eq!(
            opening.first_season,
            &FirstSeason::Records(records.to_vec())
        );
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

    /// The fixture world, its European Cup (competition id 0) a league phase's, its list of
    /// `listed` clubs of England's file.
    fn league_phase_world(listed: u8) -> World {
        let seeds: Vec<String> = (0..listed)
            .map(|ordinal| format!(r#"{{"country": 8, "ordinal": {ordinal}, "team": null}}"#))
            .collect();
        let list = format!(r#""team_seed_list": [{}]"#, seeds.join(", "));
        let mut package = openswos_world::fixture::package_with(&[(
            "tournaments.json",
            r#""team_seed_list": [{"country": "CN_ALBANIA", "ordinal": 0, "team": "TIRANA"}]"#,
            &list,
        )]);
        package.rules.league_phases = Some(openswos_world_rules_resource::LeaguePhases {
            contests: vec![openswos_world_rules_resource::PhaseContest {
                competition: 0,
                pots: 4,
            }],
            qualifying_ties: Vec::new(),
        });
        World::from_package(&package).expect("a valid world")
    }

    #[test]
    fn a_world_of_league_phases_opens_with_their_clubs() {
        let longest = u8::try_from(LEAGUE_PHASE_CLUBS).expect("a byte") + 1;
        let data = OpeningData::of_world(&league_phase_world(longest)).expect("an opening");
        let clubs = (0..LEAGUE_PHASE_CLUBS)
            .map(|ordinal| u16::from_be_bytes([8, u8::try_from(ordinal).expect("a byte")]))
            .collect();
        assert_eq!(
            data.opening(CLUB, TICK).first_season,
            &FirstSeason::Clubs(clubs, ClubsOf::LeaguePhases),
            "each list's first 36"
        );
        let short = u8::try_from(LEAGUE_PHASE_CLUBS).expect("a byte") - 1;
        assert_eq!(
            OpeningData::of_world(&league_phase_world(short)),
            Err(OpeningError::LeaguePhase(0))
        );
    }

    /// The fixture world playing its Cup Winners' Cup (its list `list`) as its three European
    /// knockouts, a career contest.
    fn knockout_world(list: &str) -> World {
        let mut package = openswos_world::fixture::package_with(&[
            ("career.json", r#""count": 3"#, r#""count": 4"#),
            (
                "career.json",
                r#"{"competition": null"#,
                r#"{"competition": "_cupWinnersCup", "competition_copy": "_cupWinnersCupCopy"},
            {"competition": null"#,
            ),
            (
                "cups.json",
                r#""team_seed_list": [{"country": "CN_ENGLAND", "ordinal": 0, "team": null}, {"country": 0, "ordinal": 1, "team": null}]"#,
                list,
            ),
        ]);
        let cup = openswos_competitions_json_resource::SymbolId("_cupWinnersCup".to_owned());
        let rules = &mut package.rules;
        rules.season.as_mut().expect("a season").end.european =
            Some(openswos_world_rules_resource::season::EuropeanEnd {
                cups: vec![cup.clone(), cup.clone(), cup],
                seeds: vec![Vec::new(); 3],
            });
        rules.european_knockouts =
            Some(openswos_world_rules_resource::EuropeanKnockouts { places: Vec::new() });
        World::from_package(&package).expect("a valid world")
    }

    #[test]
    fn a_world_of_knockouts_opens_with_their_clubs() {
        let list = r#""team_seed_list": [{"country": "CN_ENGLAND", "ordinal": 0, "team": null}, {"country": 0, "ordinal": 1, "team": null}, {"country": 0, "ordinal": 2, "team": null}]"#;
        let data = OpeningData::of_world(&knockout_world(list)).expect("an opening");
        let clubs = [0x0800, 0x0001].repeat(3);
        assert_eq!(
            data.opening(CLUB, TICK).first_season,
            &FirstSeason::Clubs(clubs, ClubsOf::Knockouts),
            "each cup's first as many as it plays"
        );
        let short = r#""team_seed_list": [{"country": "CN_ENGLAND", "ordinal": 0, "team": null}]"#;
        assert_eq!(
            OpeningData::of_world(&knockout_world(short)),
            Err(OpeningError::Knockout("_cupWinnersCup".to_owned()))
        );
    }
}
