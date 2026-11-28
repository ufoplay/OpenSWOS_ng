//! The world's classes of competition (`rules/competition_classes.json`): the national teams'
//! competitions and the contests of the continental suspensions' track. Upstream's lists name
//! records by address, a competition's own record and the copy a career plays it in apart
//! (src/swos_amiga_ptr_imports.c): so does each class here.

use std::collections::{BTreeMap, BTreeSet};

use openswos_competitions_json_resource::SymbolId;
use openswos_world_rules_resource::CompetitionClasses;

use super::competitions::{CompetitionRef, CupRef, LeagueRef, Resolver, competition_ref};
use super::ids::Ids;
use super::rules::at;
use super::tables::CareerContest;
use crate::validation::{Field, Problem, Problems};

/// The record a competition is played from: its own, or the copy a career makes of it
/// (upstream `_careerContests`: a career plays its contests in copies).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// Its own record.
    Record,
    /// The career's copy of it.
    CareerCopy,
}

/// The classes, each the competitions in it with the record they are played from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Classes {
    /// The national teams' competitions.
    pub(crate) national_teams: BTreeSet<(CompetitionRef, Source)>,
    /// The contests of the continental suspensions' track.
    pub(crate) continental: BTreeSet<(CompetitionRef, Source)>,
}

/// The classes of `file`, each id a competition's, or the name of a copy `career` makes:
/// `None` (each reported) when one is neither.
pub(crate) fn classes(
    file: &CompetitionClasses,
    ids: &Ids,
    career: &[CareerContest],
    problems: &mut Problems,
) -> Option<Classes> {
    let mut class = |name: &str, listed: &[SymbolId]| {
        let resolved: Vec<Option<(CompetitionRef, Source)>> = listed
            .iter()
            .enumerate()
            .map(|(index, id)| {
                let found = contest(id, ids, career);
                if found.is_none() {
                    let location = at::<CompetitionClasses>(&Field::key(name).index(index));
                    problems.push(location, Problem::UnknownContest(id.clone()));
                }
                found
            })
            .collect();
        resolved.into_iter().collect::<Option<BTreeSet<_>>>()
    };
    let national_teams = class("national_teams", &file.national_teams);
    let continental = class("continental", &file.continental);
    Some(Classes {
        national_teams: national_teams?,
        continental: continental?,
    })
}

/// The season end's classes: the leagues whose divisions play their promotion play-offs, the
/// cups advanced from another record (by cup).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SeasonClasses {
    /// The leagues of promotion play-offs.
    pub(crate) promotion_play_offs: BTreeSet<LeagueRef>,
    /// Each cup advanced from another record, and that record.
    pub(crate) advanced_from: BTreeMap<CupRef, CupRef>,
}

/// The season end's classes of `file`, each id a league's or a cup's as its list wants:
/// `None` (each reported) when one is not.
pub(crate) fn season_classes(
    file: &CompetitionClasses,
    resolver: &mut Resolver<'_>,
) -> Option<SeasonClasses> {
    let mut valid = true;
    let mut promotion_play_offs = BTreeSet::new();
    for (index, id) in file.promotion_play_offs.iter().enumerate() {
        let field = Field::key("promotion_play_offs").index(index);
        match resolver.league(id, || at::<CompetitionClasses>(&field)) {
            Some(league) => {
                promotion_play_offs.insert(league);
            }
            None => valid = false,
        }
    }
    let mut advanced_from = BTreeMap::new();
    for (index, entry) in file.advanced_from.iter().enumerate() {
        let field = Field::key("advanced_from").index(index);
        let cup = resolver.cup(&entry.cup, || at::<CompetitionClasses>(&field.then("cup")));
        let record = resolver.cup(&entry.record, || {
            at::<CompetitionClasses>(&field.then("record"))
        });
        match (cup, record) {
            (Some(cup), Some(record)) => {
                advanced_from.insert(cup, record);
            }
            (None, _) | (_, None) => valid = false,
        }
    }
    valid.then_some(SeasonClasses {
        promotion_play_offs,
        advanced_from,
    })
}

/// The career index `career` with the tournaments `file` appends (`appended_contests`), each
/// a contest played in a copy of its own (`<id>Copy`), before the index's end (its first entry
/// of no competition; else after it): `None` (each reported) when one is no tournament.
pub(crate) fn appended(
    mut career: Vec<CareerContest>,
    file: &CompetitionClasses,
    resolver: &mut Resolver<'_>,
) -> Option<Vec<CareerContest>> {
    let mut valid = true;
    let mut end = career
        .iter()
        .position(|contest| contest.competition.is_none())
        .unwrap_or(career.len());
    for (index, id) in file.appended_contests.iter().enumerate() {
        let field = Field::key("appended_contests").index(index);
        let Some(tournament) = resolver.tournament(id, || at::<CompetitionClasses>(&field)) else {
            valid = false;
            continue;
        };
        career.insert(
            end,
            CareerContest {
                competition: Some(CompetitionRef::Tournament(tournament)),
                copy: Some(SymbolId(format!("{}{COPY_SUFFIX}", id.as_str()))),
            },
        );
        end += 1;
    }
    valid.then_some(career)
}

/// What a career's copy of a contest is named after its record's id (upstream's `*Copy`).
const COPY_SUFFIX: &str = "Copy";

/// What `id` names: a competition's own record, or the copy of the career contest whose copy
/// it names.
fn contest(id: &SymbolId, ids: &Ids, career: &[CareerContest]) -> Option<(CompetitionRef, Source)> {
    competition_ref(ids, id)
        .map(|competition| (competition, Source::Record))
        .or_else(|| {
            career
                .iter()
                .find(|contest| contest.copy.as_ref() == Some(id))
                .and_then(|contest| contest.competition)
                .map(|competition| (competition, Source::CareerCopy))
        })
}
