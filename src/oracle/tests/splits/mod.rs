//! Splits for the checks of a split league (`league.rs`, `split.rs`): any stage and any split
//! of a division, as `rules/league_splits.json` holds them and its checks take them.
#![allow(dead_code, reason = "each check uses a part of it")]

use openswos_core::competition::league::split::HEAD_TO_HEAD;
use openswos_world_rules_resource::{LeagueSplit, PointsRule, SplitGroup, SplitPair, SplitStage};
use proptest::collection::vec;
use proptest::prelude::*;

/// A stage of a split of `clubs` clubs: any groups within them (their points any rule, its
/// head-to-head points only in a split of 8 clubs at most), its flags, a host matrix, a
/// permutation of its places, members of its groups, now and then.
pub(crate) fn split_stage(clubs: u8) -> impl Strategy<Value = SplitStage> {
    let rules = prop::sample::select(vec![
        PointsRule::Kept,
        PointsRule::HalfUp,
        PointsRule::HalfDown,
        PointsRule::FromZero,
        PointsRule::HeadToHeadHalf,
    ]);
    let n = usize::from(clubs);
    (
        (0..=10u8, vec((any::<u8>(), any::<u8>(), rules), 0..=4)),
        any::<[bool; 5]>(),
        proptest::option::weighted(0.4, vec(vec(0..=1u8, n), n)),
        proptest::option::weighted(0.3, Just((0..clubs).collect::<Vec<u8>>()).prop_shuffle()),
        (
            proptest::option::weighted(0.3, vec(any::<u8>(), n)),
            proptest::option::of(any::<u8>()),
        ),
        (proptest::option::of(0..4u8), any::<bool>()),
    )
        .prop_map(
            move |(
                (first_day, groups),
                [reset, keep, rows, wins, members_on],
                hosts,
                places,
                (members, stage_title),
                (table, annual),
            )| {
                let groups: Vec<SplitGroup> = groups
                    .into_iter()
                    .map(|(first, size, points)| {
                        let first = first % (clubs + 1);
                        let points = if points == PointsRule::HeadToHeadHalf && n * n > HEAD_TO_HEAD
                        {
                            PointsRule::Kept
                        } else {
                            points
                        };
                        SplitGroup {
                            first,
                            size: size % (clubs - first + 1),
                            points,
                        }
                    })
                    .collect();
                let count = u8::try_from(groups.len()).expect("4 groups");
                let members = members
                    .filter(|_| members_on && count > 0)
                    .map(|members| members.iter().map(|member| member % count).collect());
                SplitStage {
                    first_day,
                    groups,
                    reset,
                    keep,
                    rows,
                    wins,
                    hosts,
                    places,
                    members,
                    stage_title,
                    table,
                    annual,
                }
            },
        )
}

/// A split of `country`'s division `division` of `clubs` clubs (at most 32): its cycles, days
/// before the split and after it (their pairs within its clubs), their weeks now and then, up
/// to two stages. A split of stages has a day at least (upstream's months loop writes past its
/// memory for none).
pub(crate) fn split(country: u8, division: u8, clubs: u8) -> impl Strategy<Value = LeagueSplit> {
    (
        (1..=5u8, 0..=30u8),
        vec(vec((any::<u8>(), any::<u8>(), any::<bool>()), 0..=4), 0..=8),
        (prop::bool::weighted(0.3), vec(any::<u8>(), 48)),
        vec(split_stage(clubs), 0..=2),
    )
        .prop_map(
            move |((cycles, before), days, (weeks_on, week_values), stages)| {
                let days: Vec<Vec<SplitPair>> = days
                    .into_iter()
                    .map(|pairs| {
                        pairs
                            .into_iter()
                            .filter(|_| clubs > 0)
                            .map(|(home, away, matrix)| SplitPair {
                                home: home % clubs.max(1),
                                away: away % clubs.max(1),
                                matrix,
                            })
                            .collect()
                    })
                    .collect();
                let before = if !stages.is_empty() && usize::from(before) + days.len() == 0 {
                    1
                } else {
                    before
                };
                let total = usize::from(before) + days.len();
                let weeks = (weeks_on && !stages.is_empty()).then(|| week_values[..total].to_vec());
                LeagueSplit {
                    country,
                    division,
                    clubs,
                    cycles,
                    days_before: before,
                    days,
                    weeks,
                    stages,
                }
            },
        )
}
