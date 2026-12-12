//! The world's corrections of its leagues (`rules/corrections.json`): each one's rounds and its
//! divisions' clubs promoted and relegated, put over the league's own. Optional: a world without
//! the file corrects none.

use openswos_competition::refs::LeagueRef;
use openswos_world_rules_resource::Corrections;

use super::competitions::{League, Resolver};
use super::rules::at;
use crate::validation::{Field, Problem};

/// `leagues` as `file` corrects them (as they are without one). A correction of no league of the
/// world's, or of no division of its, is reported.
pub(crate) fn corrected(
    leagues: &[League],
    file: Option<&Corrections>,
    resolver: &mut Resolver<'_>,
) -> Vec<League> {
    let mut leagues = leagues.to_vec();
    let corrections = file.map(|file| file.leagues.as_slice()).unwrap_or_default();
    for (index, correction) in corrections.iter().enumerate() {
        let field = Field::key("leagues").record(index, &correction.league);
        let location = || at::<Corrections>(&field.then("league"));
        let Some(LeagueRef(league)) = resolver.league(&correction.league, location) else {
            continue;
        };
        let record = &mut leagues[league].record;
        if let Some(rounds) = correction.rounds {
            record.rounds = rounds;
        }
        for (index, change) in correction.divisions.iter().enumerate() {
            let count = record.divisions.len();
            let Some(division) = record.divisions.get_mut(usize::from(change.division)) else {
                let field = field.then("divisions").index(index).then("division");
                resolver.problems.push(
                    at::<Corrections>(&field),
                    Problem::NoDivision {
                        division: change.division,
                        count,
                    },
                );
                continue;
            };
            division.promoted = change.promoted.unwrap_or(division.promoted);
            division.relegated = change.relegated.unwrap_or(division.relegated);
        }
    }
    leagues
}

#[cfg(test)]
mod tests {
    use openswos_common::BugFixes;
    use openswos_common::json::JsonByte;
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world_rules_resource::{DivisionCorrection, LeagueCorrection};

    use super::*;
    use crate::World;
    use crate::fixture::package;

    /// The small world's league corrected.
    const LEAGUE: &str = "_englishLeague";

    /// What the corrections put in it.
    const CORRECTED: u8 = 7;

    /// The correction of `league`: its rounds, and its division `division`'s clubs relegated.
    fn correction(league: &str, division: u8) -> Corrections {
        Corrections {
            leagues: vec![LeagueCorrection {
                league: SymbolId(league.to_owned()),
                rounds: Some(JsonByte::from(CORRECTED)),
                divisions: vec![DivisionCorrection {
                    division,
                    promoted: None,
                    relegated: Some(JsonByte::from(CORRECTED)),
                }],
            }],
        }
    }

    /// `world`'s [`LEAGUE`].
    fn league(world: &World) -> &League {
        let id = SymbolId(LEAGUE.to_owned());
        world
            .leagues()
            .iter()
            .find(|league| league.record.id == id)
            .expect("the league")
    }

    #[test]
    fn the_corrections_are_played_unless_the_original_s_leagues_are_asked_for() {
        let plain = World::from_package(&package()).expect("a valid world");
        let mut package = package();
        package.rules.corrections = Some(correction(LEAGUE, 0));
        let world = World::from_package(&package).expect("a valid world");
        let (was, now) = (&league(&plain).record, &league(&world).record);
        assert_eq!(now.rounds.byte(), CORRECTED);
        assert_eq!(now.divisions[0].relegated.byte(), CORRECTED);
        assert_eq!(now.divisions[0].promoted, was.divisions[0].promoted, "kept");
        assert_eq!(now.divisions[1..], was.divisions[1..]);
        let original = World::with_fixes(&package, BugFixes::all() - BugFixes::LEAGUES)
            .expect("a valid world");
        assert_eq!(original, plain);
    }

    #[test]
    fn a_correction_of_no_league_or_division_is_refused() {
        for (wrong, problem) in [
            (correction("_noLeague", 0), "no league is called _noLeague"),
            (correction(LEAGUE, u8::MAX), "no division 255"),
        ] {
            for fixes in [BugFixes::default(), BugFixes::empty()] {
                let mut package = package();
                package.rules.corrections = Some(wrong.clone());
                let invalid = World::with_fixes(&package, fixes).expect_err("no such one");
                let text = invalid.to_string();
                assert!(text.contains(problem), "{text}");
                assert!(text.contains("rules/corrections.json"), "{text}");
            }
        }
    }
}
