//! The draws of a world's national and league cups (`rules/national_cups.json`, docs/PLAN.md M5
//! #9b7): each cup's record one of the world's cups, its slot 1 or 2, round 1's places as many
//! as its clubs after round 1, a flip mask for each later round. Optional: a world without the
//! file plays its cups' records as they are.

use openswos_common::TeamFileNumber;
use openswos_world_rules_resource::{NationalCup as CupFile, NationalCups};

use super::competitions::CupRef;
use super::ids::Ids;
use super::rules::at;
use crate::competition::national_cups::{CupSlot, NationalCup, Quota};
use crate::validation::{Expected, Field, Kind, Problem, Problems};

/// The draws of `file` (none without one): `None` (each fault reported) when a cup's record is
/// not one of the world's cups, its slot is neither 1 nor 2, its round 1's places are not its
/// clubs after round 1, or its flips are fewer than its later rounds.
pub(crate) fn national_cups(
    file: Option<&NationalCups>,
    ids: &Ids,
    problems: &mut Problems,
) -> Option<Vec<NationalCup>> {
    let Some(file) = file else {
        return Some(Vec::new());
    };
    let mut cups = Vec::with_capacity(file.cups.len());
    let mut valid = true;
    for (index, cup) in file.cups.iter().enumerate() {
        let field = Field::key("cups").index(index);
        match national_cup(cup, ids, &field, problems) {
            Some(cup) => cups.push(cup),
            None => valid = false,
        }
    }
    valid.then_some(cups)
}

/// `cup` checked (at `field`).
fn national_cup(
    cup: &CupFile,
    ids: &Ids,
    field: &Field,
    problems: &mut Problems,
) -> Option<NationalCup> {
    let id = openswos_competitions_json_resource::SymbolId(cup.id.clone());
    let record = ids.resolve(
        &id,
        Expected::CUP,
        || at::<NationalCups>(&field.then("id")),
        problems,
    );
    let mut valid = record.is_some();
    let slot = CupSlot::try_from(cup.slot).ok();
    if slot.is_none() {
        problems.push(
            at::<NationalCups>(&field.then("slot")),
            Problem::CupSlot(cup.slot),
        );
        valid = false;
    }
    if let Some(order1) = &cup.order1 {
        let expected = usize::from(cup.clubs.saturating_sub(cup.ties));
        if order1.len() != expected {
            problems.push(
                at::<NationalCups>(&field.then("order1")),
                Problem::WrongCount {
                    expected,
                    found: order1.len(),
                },
            );
            valid = false;
        }
    }
    let later = usize::from(cup.rounds.saturating_sub(1));
    if cup.flips.len() < later {
        problems.push(
            at::<NationalCups>(&field.then("flips")),
            Problem::WrongCount {
                expected: later,
                found: cup.flips.len(),
            },
        );
        valid = false;
    }
    let (Some(record), Some(slot), true) = (record, slot, valid) else {
        return None;
    };
    debug_assert_eq!(record.kind, Kind::Cup);
    Some(NationalCup {
        cup: CupRef(record.index),
        country: TeamFileNumber(cup.country),
        slot,
        clubs: cup.clubs,
        ties: cup.ties,
        europe: cup.europe,
        rounds: cup.rounds,
        flips: cup.flips.clone(),
        quotas: cup
            .quotas
            .iter()
            .map(|&[division, clubs, byes]| Quota {
                division,
                clubs,
                byes,
            })
            .collect(),
        order1: cup.order1.clone(),
        numbered_from: cup.numbered_from,
    })
}
