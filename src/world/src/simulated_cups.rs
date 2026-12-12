//! A world's simulated cups (`rules/simulated_cups.json`, optional): its level cup checked as
//! upstream's step reads it (src/world_cupd.c), so a step never reads past its tables nor
//! follows a tie back without end; its first season's cup's rounds its state's (src/ic2026.c).

use openswos_world_rules_resource::{FirstSeasonCup, LevelCup, SimulatedCups, TieSide};

use super::competitions::{Playoff, PlayoffRef, Resolver};
use super::rules::at;
use crate::validation::{Field, Problem, Problems};
use openswos_competition::cup::CupRecord;
use openswos_competition::first_season_cup::ROUNDS as FIRST_SEASON_ROUNDS;

/// A level cup's rounds: 2 to 8 (the rules library's `sr_cupd_make`).
const ROUNDS: std::ops::RangeInclusive<usize> = 2..=8;

/// The divisions a league's levels are read for (`SR_DIVS`).
const DIVISIONS: usize = 16;

/// The ties a season's cup holds at most (`WORLD_CUPD_TIES`).
const TIES: usize = 168;

/// A country's slots (`WORLD_SLOTS`).
const SLOTS: usize = 512;

/// The ties a round of drawn pairs holds at most (its pairs are the previous round's 4 at
/// most, `sd[4]`).
const DRAWN_TIES: u8 = 2;

/// The world's simulated cups, each checked: none for none, the file's own when valid.
pub(crate) fn simulated_cups(
    file: Option<&SimulatedCups>,
    problems: &mut Problems,
) -> Option<Option<SimulatedCups>> {
    let Some(file) = file else {
        return Some(None);
    };
    let level = file
        .level_cup
        .as_ref()
        .is_none_or(|cup| level_cup(cup, problems));
    let first_season = file
        .first_season_cup
        .as_ref()
        .is_none_or(|cup| first_season_cup(cup, problems));
    (level && first_season).then(|| Some(file.clone()))
}

/// The play-off the slots' cups' records are written over (`slot_header`): none for a world of
/// no such cup (no level cup, first season's cup nor Super Cups, `super_cups`); a world of one
/// names a play-off of a knockout's type among `playoffs`.
pub(crate) fn slot_header(
    (file, super_cups): (Option<&SimulatedCups>, bool),
    playoffs: Option<&[Playoff]>,
    resolver: &mut Resolver<'_>,
) -> Option<Option<PlayoffRef>> {
    let location = || at::<SimulatedCups>(&Field::key("slot_header"));
    let needed = super_cups
        || file.is_some_and(|file| file.level_cup.is_some() || file.first_season_cup.is_some());
    let Some(id) = file.and_then(|file| file.slot_header.as_ref()) else {
        if needed {
            resolver.problems.push(location(), Problem::NoSlotHeader);
            return None;
        }
        return Some(None);
    };
    let playoff = resolver.playoff(id, location)?;
    let knockout = playoffs
        .and_then(|playoffs| playoffs.get(playoff.0))
        .is_none_or(|found| CupRecord::from_playoff(&found.record).is_ok());
    if !knockout {
        resolver
            .problems
            .push(location(), Problem::SlotHeaderNoKnockout);
        return None;
    }
    Some(Some(playoff))
}

/// Whether the first season's cup's rounds are 1 to its state's winners' 3.
fn first_season_cup(cup: &FirstSeasonCup, problems: &mut Problems) -> bool {
    let rounds = cup.rounds.len();
    let valid = (1..=FIRST_SEASON_ROUNDS).contains(&rounds);
    if !valid {
        problems.push(
            at::<SimulatedCups>(&Field::key("first_season_cup").then("rounds")),
            Problem::FirstSeasonCupRounds(rounds),
        );
    }
    valid
}

/// Whether the level cup is one a step reads within its tables: 2 to 8 rounds over a level
/// within the league's divisions; its rounds' ties each following the round before's, 168 at
/// most; a round of drawn pairs one of the last two, not the first, of 2 ties at most; a drawn
/// side only in it; an earlier tie's winner of an earlier tie; a country's 512 slots' divisions
/// and strengths.
fn level_cup(cup: &LevelCup, problems: &mut Problems) -> bool {
    let field = Field::key("level_cup");
    let mut push = |key: &str, problem: Problem| {
        problems.push(at::<SimulatedCups>(&field.then(key)), problem);
        false
    };
    let rounds = cup.rounds.len();
    if !ROUNDS.contains(&rounds) {
        return push("rounds", Problem::LevelCupRounds(rounds));
    }
    if usize::from(cup.first_division) + usize::from(cup.groups) > DIVISIONS {
        return push(
            "groups",
            Problem::LevelCupLevel {
                first: cup.first_division,
                groups: cup.groups,
            },
        );
    }
    if cup.ties.len() > TIES {
        return push("ties", Problem::LevelCupTies(cup.ties.len()));
    }
    if cup.base.len() != SLOTS || cup.strength.len() != SLOTS {
        return push(
            "base",
            Problem::LevelCupSlots(cup.base.len().min(cup.strength.len())),
        );
    }
    let mut next = 0;
    let mut drawn_ties = Vec::new();
    for (index, round) in cup.rounds.iter().enumerate() {
        if usize::from(round.first_tie) != next {
            return push("rounds", Problem::LevelCupRoundTies(index));
        }
        next += usize::from(round.ties);
        let drawn_place = index >= 1 && index + 2 >= rounds && round.ties <= DRAWN_TIES;
        if round.drawn_pairs && !drawn_place {
            return push("rounds", Problem::LevelCupDrawnRound(index));
        }
        if round.drawn_pairs {
            drawn_ties.extend(usize::from(round.first_tie)..next);
        }
    }
    if next != cup.ties.len() {
        return push("ties", Problem::LevelCupRoundTies(rounds));
    }
    for (index, tie) in cup.ties.iter().enumerate() {
        for side in tie.sides {
            let valid = match side {
                TieSide::WinnerOf(earlier) => usize::from(earlier) < index,
                TieSide::Drawn => drawn_ties.contains(&index),
                TieSide::Club { .. } | TieSide::Outside => true,
            };
            if !valid {
                return push("ties", Problem::LevelCupSide(index));
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{LevelCupRound, LevelCupTie, RoundHost};

    use super::*;

    /// A round of `ties` ties from `first_tie`.
    fn round(ties: u8, first_tie: u16, drawn_pairs: bool) -> LevelCupRound {
        LevelCupRound {
            week: 61,
            second_week: 0,
            legs: 1,
            host: RoundHost::Listed,
            ties,
            drawn_pairs,
            penalties: true,
            first_tie,
        }
    }

    /// A club of file 20.
    fn club(ordinal: u8) -> TieSide {
        TieSide::Club { file: 20, ordinal }
    }

    /// A tie of `sides`.
    fn tie(sides: [TieSide; 2]) -> LevelCupTie {
        LevelCupTie {
            sides,
            winner: None,
        }
    }

    /// A cup of four clubs: two ties, then their winners drawn into the final.
    fn cup() -> LevelCup {
        LevelCup {
            country: 20,
            tie_comp_id: 201,
            round_of_64_comp_id: 202,
            names: ["CUP".to_owned(), "CUP".to_owned()],
            rounds: vec![round(2, 0, false), round(1, 2, true)],
            ties: vec![
                tie([club(1), club(2)]),
                tie([club(3), TieSide::Outside]),
                tie([TieSide::Drawn, TieSide::WinnerOf(1)]),
            ],
            first_division: 5,
            groups: 9,
            base: vec![None; SLOTS],
            strength: vec![5; SLOTS],
            pool_strength: Vec::new(),
        }
    }

    /// Whether `cup` is valid.
    fn valid(cup: LevelCup) -> bool {
        let file = SimulatedCups {
            level_cup: Some(cup),
            first_season_cup: None,
            slot_header: None,
        };
        let mut problems = Problems::default();
        simulated_cups(Some(&file), &mut problems).is_some()
    }

    #[test]
    fn a_cup_a_step_reads_within_its_tables_is_valid() {
        assert!(valid(cup()));
        let mut problems = Problems::default();
        assert_eq!(simulated_cups(None, &mut problems), Some(None));
    }

    #[test]
    fn a_cup_a_step_would_read_past_is_refused() {
        let mut one_round = cup();
        one_round.rounds.truncate(1);
        let mut past_divisions = cup();
        past_divisions.first_division = 8;
        let mut gap = cup();
        gap.rounds[1].first_tie = 3;
        let mut drawn_first = cup();
        drawn_first.rounds[0].drawn_pairs = true;
        let mut drawn_outside = cup();
        drawn_outside.ties[0].sides[1] = TieSide::Drawn;
        let mut later = cup();
        later.ties[1].sides[0] = TieSide::WinnerOf(2);
        let mut slots = cup();
        slots.strength.pop();
        let mut short = cup();
        short.ties.pop();
        for cup in [
            one_round,
            past_divisions,
            gap,
            drawn_first,
            drawn_outside,
            later,
            slots,
            short,
        ] {
            assert!(!valid(cup));
        }
    }

    #[test]
    fn a_first_season_cup_holds_1_to_3_rounds() {
        use openswos_world_rules_resource::{Club, FirstSeasonRound};
        let round = FirstSeasonRound {
            week: 89,
            round_name: 25,
            line: "DERBY".to_owned(),
            first: Some(Club {
                file: 46,
                ordinal: 0,
            }),
            second: Club {
                file: 60,
                ordinal: 4,
            },
        };
        let valid_rounds = |rounds: usize| {
            let file = SimulatedCups {
                level_cup: None,
                first_season_cup: Some(FirstSeasonCup {
                    comp_id: 250,
                    names: ["CUP".to_owned(), "CUP".to_owned()],
                    rounds: vec![round.clone(); rounds],
                    strengths: Vec::new(),
                    other_strength: 70,
                    continental: true,
                    before: Vec::new(),
                }),
                slot_header: None,
            };
            let mut problems = Problems::default();
            simulated_cups(Some(&file), &mut problems).is_some()
        };
        assert!(valid_rounds(1) && valid_rounds(FIRST_SEASON_ROUNDS));
        assert!(!valid_rounds(0));
        assert!(!valid_rounds(FIRST_SEASON_ROUNDS + 1));
    }
}
