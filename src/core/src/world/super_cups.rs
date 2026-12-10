//! A world's Super Cups (`rules/super_cups.json`, optional), checked as upstream's career reads
//! them (src/world_supercup.c): no more than its state keeps, each league's found by its league,
//! each one match or a final four.

use openswos_world_rules_resource::{SuperCup, SuperCups};

use super::rules::at;
use crate::validation::{Field, Problem, Problems};

/// The Super Cups a career keeps the season end's clubs of (`WORLD_SUPERCUPS_MAX`).
const MAX: usize = 16;

/// A Super Cup's entrants: one match's, a final four's (`WorldSuperCup` `n`).
const ENTRANTS: [usize; 2] = [2, 4];

/// The world's Super Cups, checked: none for none, the file's own when valid.
pub(crate) fn super_cups(
    file: Option<&SuperCups>,
    problems: &mut Problems,
) -> Option<Option<SuperCups>> {
    let Some(file) = file else {
        return Some(None);
    };
    let cups = file.cups.len();
    if cups > MAX {
        problems.push(
            at::<SuperCups>(&Field::key("cups")),
            Problem::SuperCups(cups),
        );
        return None;
    }
    let mut valid = true;
    for (index, cup) in file.cups.iter().enumerate() {
        valid &= super_cup(index, cup, &file.cups[..index], problems);
    }
    valid.then(|| Some(file.clone()))
}

/// Whether a Super Cup is one of 2 or 4 entrants, of a league no earlier one is of.
fn super_cup(index: usize, cup: &SuperCup, earlier: &[SuperCup], problems: &mut Problems) -> bool {
    let field = Field::key("cups").index(index);
    if earlier.iter().any(|other| other.league == cup.league) {
        problems.push(
            at::<SuperCups>(&field.then("league")),
            Problem::SuperCupLeagueTwice(index),
        );
        return false;
    }
    let entrants = cup.entrants.len();
    if !ENTRANTS.contains(&entrants) {
        problems.push(
            at::<SuperCups>(&field.then("entrants")),
            Problem::SuperCupEntrants(entrants),
        );
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{Club, EntrantRule, SuperCupEntrant, SuperCupLeague};

    use super::*;

    /// An entrant by `rule`.
    fn entrant(rule: EntrantRule) -> SuperCupEntrant {
        SuperCupEntrant {
            rule,
            fallback: None,
            first_season: Club {
                file: 20,
                ordinal: 0,
            },
        }
    }

    /// A one match's Super Cup of `league`.
    fn cup(league: SuperCupLeague) -> SuperCup {
        SuperCup {
            league,
            seed: 130,
            from_second_season: false,
            early: true,
            week: 93,
            final_week: 93,
            extra_time: false,
            entrants: vec![
                entrant(EntrantRule::Champion),
                entrant(EntrantRule::CupWinner),
            ],
            titles: [0, 0],
            names: ["SUPER CUP".to_owned(), "SUPER CUP".to_owned()],
            record: "SUPER CUP".to_owned(),
        }
    }

    /// Whether `cups` are the world's own, and the problems found.
    fn check(cups: Vec<SuperCup>) -> (bool, Vec<Problem>) {
        let file = SuperCups { comp_id: 249, cups };
        let mut problems = Problems::default();
        let checked = super_cups(Some(&file), &mut problems);
        match problems.finish(checked) {
            Ok(own) => (own == Some(file), Vec::new()),
            Err(invalid) => (
                false,
                invalid.0.into_iter().map(|error| error.problem).collect(),
            ),
        }
    }

    #[test]
    fn a_world_without_any_has_none() {
        let mut problems = Problems::default();
        let checked = super_cups(None, &mut problems);
        assert_eq!(problems.finish(checked).ok(), Some(None));
    }

    #[test]
    fn a_world_s_cups_of_their_own_leagues_are_its_own() {
        let mut final_four = cup(SuperCupLeague::Country(35));
        final_four
            .entrants
            .extend([entrant(EntrantRule::Second), entrant(EntrantRule::Third)]);
        let cups = vec![
            cup(SuperCupLeague::Country(20)),
            final_four,
            cup(SuperCupLeague::Uefa),
        ];
        assert_eq!(check(cups), (true, Vec::new()));
        let most = (0..MAX)
            .map(|file| {
                cup(SuperCupLeague::Country(
                    u8::try_from(file).unwrap_or_default(),
                ))
            })
            .collect();
        assert_eq!(check(most), (true, Vec::new()));
    }

    #[test]
    fn more_than_a_career_keeps_are_refused() {
        let cups = (0..=MAX)
            .map(|file| {
                cup(SuperCupLeague::Country(
                    u8::try_from(file).unwrap_or_default(),
                ))
            })
            .collect();
        assert_eq!(check(cups), (false, vec![Problem::SuperCups(MAX + 1)]));
    }

    #[test]
    fn a_league_s_second_cup_is_refused() {
        let cups = vec![
            cup(SuperCupLeague::Uefa),
            cup(SuperCupLeague::Country(20)),
            cup(SuperCupLeague::Uefa),
        ];
        assert_eq!(check(cups), (false, vec![Problem::SuperCupLeagueTwice(2)]));
    }

    #[test]
    fn a_cup_of_other_than_two_or_four_entrants_is_refused() {
        for entrants in [0, 1, 3, 5] {
            let mut odd = cup(SuperCupLeague::Country(20));
            odd.entrants = vec![entrant(EntrantRule::Champion); entrants];
            assert_eq!(
                check(vec![odd]),
                (false, vec![Problem::SuperCupEntrants(entrants)])
            );
        }
    }
}
