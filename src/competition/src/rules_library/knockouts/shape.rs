//! A league's play-offs as the career club plays them (upstream src/rules/sr_gplay.c
//! `sr_spec_at`, `gp_playable`, `sr_group_shape_of`; the Mod's gplay.c `playable`, `t2_shape`):
//! a play-off's bytes by its number; whether the club plays it as a knockout contest; the shape
//! of a title of groups then knockouts (the Poule Scudetto), played as a group contest.
//!
//! Copyright (c) 2026 Davide Lorigliola, Ben Baker. MIT licence (`LICENSE-MIT` beside this
//! module).

use super::{BEST_LOSER, ENTRANT, GROUP, HEADER, LOW_BITS, PAIR, SUPERCUP, WINNERS_OF};
use crate::round_rules::{EXTRA_TIME, ONE_MATCH_EXTRA_TIME, ONE_MATCH_PENALTIES, TWO_LEGS};
use crate::rules_library::codes::{EntrantSource, PlayOffKind, TieLegs, TieLevel};
use crate::rules_library::layout::{LEGS_AT, LEVEL_AT};
use crate::rules_library::league::League;
use crate::rules_library::table::RulesError;

/// The kinds a career club plays as a knockout contest: promotion, placement, play-out, title,
/// continental, stage title.
const PLAYABLE: [PlayOffKind; 6] = [
    PlayOffKind::Promotion,
    PlayOffKind::Placement,
    PlayOffKind::PlayOut,
    PlayOffKind::Title,
    PlayOffKind::Continental,
    PlayOffKind::Stage,
];

/// The entrant types a knockout contest takes: by place, a stage table's place, the stage
/// titles' finalists, a kept stage's title decider's seeds.
const CONTEST_ENTRANTS: [EntrantSource; 4] = [
    EntrantSource::Place,
    EntrantSource::StagePlace,
    EntrantSource::Finalist,
    EntrantSource::SplitSeed,
];

/// A knockout contest's entrants, rounds and ties at most.
const CONTEST_ENTRANTS_MAX: usize = 24;
/// See [`CONTEST_ENTRANTS_MAX`].
const CONTEST_ROUNDS: u8 = 8;
/// See [`CONTEST_ENTRANTS_MAX`].
const CONTEST_TIES: usize = 24;

/// A tie's clubs, and a group's qualifiers at most (its winner, a runner-up).
const TIE_CLUBS: u8 = 2;

/// A group contest's rounds at least: a group, a knockout.
const GROUP_CONTEST_ROUNDS: u8 = 2;

/// A group contest's knockout stages at most, and its groups' entrants in all.
const STAGES: usize = 4;
/// See [`STAGES`].
const GROUP_CONTEST_CLUBS: u32 = 24;

/// A group contest's knockout stage of one leg in its round byte (`kb`).
const ROUND_ONE_LEG: u8 = 0x01;

/// Byte `at` of `bytes`.
///
/// # Errors
///
/// [`RulesError::PlayOffPastBytes`] past them (upstream reads past them).
fn byte(bytes: &[u8], at: usize) -> Result<u8, RulesError> {
    bytes
        .get(at)
        .copied()
        .ok_or(RulesError::PlayOffPastBytes(at))
}

/// Play-off `index` of `league`'s spec (upstream `sr_spec_at`): its bytes on, none past the
/// play-offs or below 0.
///
/// # Errors
///
/// [`RulesError::PlayOffPastBytes`] when the spec's bytes end before the play-off is found
/// (upstream reads past them; a checked spec never does, [`league_check`]).
///
/// [`league_check`]: crate::rules_library::league_check
pub fn spec_at(league: &League, index: i32) -> Result<Option<&[u8]>, RulesError> {
    let Some(spec) = league.spec.as_deref() else {
        return Ok(None);
    };
    if index < 0 {
        return Ok(None);
    }
    let mut at = 0;
    let mut play_off = 0;
    while play_off < index && byte(spec, at)? != 0 {
        let mut next = at + HEADER + ENTRANT * usize::from(byte(spec, at + 1)?);
        if PlayOffKind::from(byte(spec, at)?) != PlayOffKind::Promedio {
            for _ in 0..byte(spec, at + 2)? {
                next += HEADER + PAIR * usize::from(byte(spec, next)?);
            }
        }
        at = next;
        play_off += 1;
    }
    Ok((byte(spec, at)? != 0).then(|| &spec[at..]))
}

/// Whether a checked play-off (`spec`: from its header) is a knockout contest the career club
/// can play (upstream `gp_playable`): a playable kind, no supercup; 24 entrants at most, each
/// by place, a stage table's, a finalist or a title decider's seed; 1 to 8 rounds of 1 to 3
/// legs, no best of three last, members entrants, winners or losers (none of round 1's a tie's),
/// 24 ties at most; no group round.
pub(super) fn playable(spec: &[u8]) -> bool {
    let (kind, entrants, rounds) = (PlayOffKind::from(spec[0]), usize::from(spec[1]), spec[2]);
    if !PLAYABLE.contains(&kind)
        || entrants > CONTEST_ENTRANTS_MAX
        || !(1..=CONTEST_ROUNDS).contains(&rounds)
    {
        return false;
    }
    if spec[HEADER - 1] & SUPERCUP != 0 {
        return false;
    }
    if (0..entrants)
        .any(|entrant| !CONTEST_ENTRANTS.contains(&spec[HEADER + ENTRANT * entrant].into()))
    {
        return false;
    }
    let (mut at, mut ties) = (HEADER + ENTRANT * entrants, 0);
    for round in 0..rounds {
        let (count, legs) = (usize::from(spec[at]), TieLegs::from(spec[at + 1]));
        match legs {
            TieLegs::One | TieLegs::Two => {}
            TieLegs::Series if round != rounds - 1 => {}
            TieLegs::Series | TieLegs::Other(_) => return false,
        }
        let members = &spec[at + HEADER..at + HEADER + PAIR * count];
        if members.iter().any(|&member| {
            (BEST_LOSER..WINNERS_OF).contains(&member) || (round == 0 && member >= WINNERS_OF)
        }) {
            return false;
        }
        ties += count;
        at += HEADER + PAIR * count;
    }
    ties <= CONTEST_TIES
}

/// A group contest's knockout stage's legs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageLegs {
    /// A single match.
    One,
    /// Two legs.
    Two,
}

/// How a group contest's knockout stage's tie level after its time is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageLevel {
    /// The better placed through (the spec's other levels too).
    Better,
    /// Penalties.
    Penalties,
    /// Extra time, then penalties.
    ExtraTimePenalties,
    /// Extra time, then the better placed.
    ExtraTimeBetter,
}

/// A group contest's knockout stage: its ties, legs and level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KnockoutStage {
    /// Its ties.
    pub ties: u8,
    /// Its legs.
    pub legs: StageLegs,
    /// Its level.
    pub level: StageLevel,
}

impl KnockoutStage {
    /// Its round byte (`kb`), as the game's contest reads it.
    #[must_use]
    pub fn round_byte(&self) -> u8 {
        let legs = match self.legs {
            StageLegs::One => ROUND_ONE_LEG,
            StageLegs::Two => TWO_LEGS,
        };
        let level = match self.level {
            StageLevel::Better => 0,
            StageLevel::Penalties => ONE_MATCH_PENALTIES,
            StageLevel::ExtraTimePenalties => ONE_MATCH_EXTRA_TIME,
            StageLevel::ExtraTimeBetter => EXTRA_TIME,
        };
        legs | level
    }
}

/// A title of groups then knockouts played as a group contest (`sr_group_shape`): its groups
/// of as many entrants each, their meetings, the knockout stages after them (the first taking
/// the groups' winners and best runners-up, `qualified`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GroupShape {
    /// Its groups (`g`).
    pub groups: u8,
    /// Each group's entrants (`m`).
    pub members: u8,
    /// Their meetings (`meet`).
    pub meetings: u8,
    /// The clubs the first knockout stage takes (`q`).
    pub qualified: u8,
    /// The knockout stages, 1 to 4 (`kt`, `kb`).
    pub stages: Vec<KnockoutStage>,
}

/// The group contest of play-off `spec` (from its header; upstream `sr_group_shape_of`, the
/// Mod's `t2_shape`), if it is one: a title of entrants by place or team word; groups of as many
/// entrants each, in entrant order, the same meetings; ranking rounds left out; then 1 to 4
/// knockout stages of one or two legs; the first stage taking every group's winner and at most
/// as many runners-up; 24 entrants at most in the groups.
///
/// # Errors
///
/// [`RulesError::PlayOffPastBytes`] when its bytes end before what upstream reads.
pub fn group_shape_of(spec: &[u8]) -> Result<Option<GroupShape>, RulesError> {
    let (entrants, rounds) = (byte(spec, 1)?, byte(spec, 2)?);
    if PlayOffKind::from(byte(spec, 0)?) != PlayOffKind::Title || rounds < GROUP_CONTEST_ROUNDS {
        return Ok(None);
    }
    for entrant in 0..usize::from(entrants) {
        let kind = EntrantSource::from(byte(spec, HEADER + ENTRANT * entrant)?);
        if kind != EntrantSource::Place && kind != EntrantSource::Team {
            return Ok(None);
        }
    }
    let mut at = HEADER + ENTRANT * usize::from(entrants);
    let (mut groups, mut members, mut meetings, mut placed) = (0u8, 0u8, 0u8, 0i32);
    let mut round = 0;
    while round < rounds {
        let legs = byte(spec, at + 1)?;
        if legs & GROUP == 0 || legs & LOW_BITS == 0 {
            break;
        }
        let count = byte(spec, at)?;
        if groups != 0 && (count != members || legs & LOW_BITS != meetings) {
            return Ok(None);
        }
        (members, meetings) = (count, legs & LOW_BITS);
        groups += 1;
        for member in 0..usize::from(count) {
            if i32::from(byte(spec, at + HEADER + member)?) != placed {
                return Ok(None);
            }
            placed += 1;
        }
        at += HEADER + PAIR * usize::from(count);
        round += 1;
    }
    while round < rounds && byte(spec, at + 1)? == GROUP {
        at += HEADER + PAIR * usize::from(byte(spec, at)?);
        round += 1;
    }
    let mut stages: Vec<KnockoutStage> = Vec::with_capacity(STAGES);
    let mut qualified = 0u8;
    while round < rounds {
        let legs = byte(spec, at + LEGS_AT)?;
        let legs = match TieLegs::from(legs) {
            TieLegs::One => StageLegs::One,
            TieLegs::Two => StageLegs::Two,
            TieLegs::Series | TieLegs::Other(_) => return Ok(None),
        };
        if stages.len() >= STAGES {
            return Ok(None);
        }
        let ties = byte(spec, at)?;
        if stages.is_empty() {
            // Faithful to the original: a byte, wrapping.
            qualified = ties.wrapping_mul(TIE_CLUBS);
        }
        let level = match TieLevel::from(byte(spec, at + LEVEL_AT)?) {
            TieLevel::Penalties => StageLevel::Penalties,
            TieLevel::ExtraTimePenalties => StageLevel::ExtraTimePenalties,
            TieLevel::ExtraTimeBetter => StageLevel::ExtraTimeBetter,
            TieLevel::Better
            | TieLevel::AwayPenalties
            | TieLevel::AwayBetter
            | TieLevel::Other(_) => StageLevel::Better,
        };
        stages.push(KnockoutStage { ties, legs, level });
        at += HEADER + PAIR * usize::from(ties);
        round += 1;
    }
    if groups < 1
        || stages.is_empty()
        || placed != i32::from(entrants)
        || qualified < groups
        || u16::from(qualified) > u16::from(TIE_CLUBS) * u16::from(groups)
        || u32::from(groups) * u32::from(members) > GROUP_CONTEST_CLUBS
    {
        return Ok(None);
    }
    Ok(Some(GroupShape {
        groups,
        members,
        meetings,
        qualified,
        stages,
    }))
}

#[cfg(test)]
mod tests {
    use super::super::fixture::league;
    use super::*;

    /// A play-off of `kind` and `flags`: its entrants, rounds.
    fn play_off(
        kind: PlayOffKind,
        flags: u8,
        entrants: &[[u8; ENTRANT]],
        rounds: &[Vec<u8>],
    ) -> Vec<u8> {
        let count = |len: usize| u8::try_from(len).expect("a few");
        let mut bytes = vec![
            kind.into(),
            count(entrants.len()),
            count(rounds.len()),
            0,
            0,
            flags,
        ];
        bytes.extend(entrants.iter().flatten());
        bytes.extend(rounds.iter().flatten());
        bytes
    }

    /// A round of `members` (a knockout's two a tie), `legs` (a group's meetings with its flag),
    /// `level`; a group's bonus bytes after its members.
    fn round(members: &[u8], legs: impl Into<u8>, level: impl Into<u8>) -> Vec<u8> {
        let (legs, level) = (legs.into(), level.into());
        let group = legs & GROUP != 0;
        let ties = if group {
            members.len()
        } else {
            members.len() / usize::from(TIE_CLUBS)
        };
        let mut bytes = vec![u8::try_from(ties).expect("a few"), legs, 0, level, 0, 0];
        bytes.extend(members);
        if group {
            bytes.extend(vec![0; members.len()]);
        }
        bytes
    }

    /// Entrant by place `place` of division 0.
    fn place(place: u8) -> [u8; ENTRANT] {
        [EntrantSource::Place.into(), 0, place, 0]
    }

    /// A title of six: two groups of three meeting twice, a ranking round, semi-finals over two
    /// legs (extra time and penalties), a final (penalties).
    fn poule() -> Vec<u8> {
        let entrants: Vec<[u8; ENTRANT]> = (1..=6).map(place).collect();
        play_off(
            PlayOffKind::Title,
            0,
            &entrants,
            &[
                round(&[0, 1, 2], GROUP | 2, 0),
                round(&[3, 4, 5], GROUP | 2, 0),
                round(&[0x40, 0x43], GROUP, 0),
                round(
                    &[0x40, 0x43, 0x41, 0x44],
                    TieLegs::Two,
                    TieLevel::ExtraTimePenalties,
                ),
                round(
                    &[WINNERS_OF, WINNERS_OF | 1],
                    TieLegs::One,
                    TieLevel::Penalties,
                ),
            ],
        )
    }

    #[test]
    fn a_play_off_s_bytes_are_found_by_its_number() {
        let first = play_off(
            PlayOffKind::Promotion,
            0,
            &[place(1), place(2)],
            &[round(&[0, 1], 1, 0)],
        );
        let promedio = vec![PlayOffKind::Promedio.into(), 0, 0, 30, 1, 0];
        let mut spec = [first.clone(), promedio.clone(), poule()].concat();
        spec.push(0);
        let with = league(2, Some(spec.clone()));
        assert_eq!(spec_at(&with, 0), Ok(Some(&spec[..])));
        assert_eq!(spec_at(&with, 1), Ok(Some(&spec[first.len()..])));
        assert_eq!(
            spec_at(&with, 2),
            Ok(Some(&spec[first.len() + promedio.len()..]))
        );
        assert_eq!(spec_at(&with, 3), Ok(None));
        assert_eq!(spec_at(&with, -1), Ok(None));
        assert_eq!(spec_at(&league(2, None), 0), Ok(None));
        // Cut inside the promedio: the next play-off's first byte read past the bytes.
        let cut = league(2, Some(spec[..first.len() + 2].to_vec()));
        let next = first.len() + promedio.len();
        assert_eq!(spec_at(&cut, 2), Err(RulesError::PlayOffPastBytes(next)));
    }

    #[test]
    fn a_knockout_the_club_can_play_has_no_group_supercup_or_odd_member() {
        let entrants = [place(1), place(2), place(3), place(4)];
        let semis = round(&[0, 3, 1, 2], TieLegs::Two, 0);
        let fine = play_off(
            PlayOffKind::Promotion,
            0,
            &entrants,
            &[
                semis.clone(),
                round(&[WINNERS_OF, WINNERS_OF | 1], TieLegs::One, 0),
            ],
        );
        assert!(playable(&fine));
        assert!(
            !playable(&play_off(
                PlayOffKind::Other(2),
                0,
                &entrants,
                std::slice::from_ref(&semis)
            )),
            "a kind not played"
        );
        assert!(!playable(&play_off(
            PlayOffKind::Promotion,
            SUPERCUP,
            &entrants,
            std::slice::from_ref(&semis)
        )));
        let by_team = [
            [EntrantSource::Team.into(), 0, 10, 1],
            place(2),
            place(3),
            place(4),
        ];
        assert!(!playable(&play_off(
            PlayOffKind::Promotion,
            0,
            &by_team,
            std::slice::from_ref(&semis)
        )));
        assert!(!playable(&play_off(
            PlayOffKind::Promotion,
            0,
            &entrants,
            &[round(&[0, 1, 2, 3], GROUP | 1, 0)]
        )));
        assert!(
            !playable(&play_off(
                PlayOffKind::Promotion,
                0,
                &entrants,
                &[round(&[0, 3, 1, 2], TieLegs::Series, 0)]
            )),
            "a best of three last"
        );
        assert!(playable(&play_off(
            PlayOffKind::Promotion,
            0,
            &entrants,
            &[
                round(&[0, 3, 1, 2], TieLegs::Series, 0),
                round(&[WINNERS_OF, WINNERS_OF | 1], 1, 0)
            ]
        )));
        assert!(
            !playable(&play_off(
                PlayOffKind::Promotion,
                0,
                &entrants,
                &[round(&[WINNERS_OF, 1], 1, 0)]
            )),
            "a winner in round 1"
        );
        assert!(!playable(&play_off(
            PlayOffKind::Promotion,
            0,
            &entrants,
            &[semis.clone(), round(&[BEST_LOSER, WINNERS_OF], 1, 0)]
        )));
        let many: Vec<u8> = (0..50).map(|at| at % 4).collect();
        assert!(
            !playable(&play_off(
                PlayOffKind::Promotion,
                0,
                &entrants,
                &[round(&many, 1, 0)]
            )),
            "25 ties"
        );
    }

    #[test]
    fn a_knockout_contest_s_entrants_rounds_and_ties_are_at_their_limits() {
        let pair = round(&[0, 1], TieLegs::One, 0);
        let entrants = |count: usize| vec![place(1); count];
        assert!(playable(&play_off(
            PlayOffKind::Promotion,
            0,
            &entrants(CONTEST_ENTRANTS_MAX),
            std::slice::from_ref(&pair)
        )));
        assert!(!playable(&play_off(
            PlayOffKind::Promotion,
            0,
            &entrants(CONTEST_ENTRANTS_MAX + 1),
            std::slice::from_ref(&pair)
        )));
        let rounds = |count: u8| vec![pair.clone(); usize::from(count)];
        assert!(playable(&play_off(
            PlayOffKind::Promotion,
            0,
            &entrants(2),
            &rounds(CONTEST_ROUNDS)
        )));
        assert!(!playable(&play_off(
            PlayOffKind::Promotion,
            0,
            &entrants(2),
            &rounds(CONTEST_ROUNDS + 1)
        )));
        let ties: Vec<u8> = (0..2 * CONTEST_TIES)
            .map(|at| u8::try_from(at % 2).expect("0 or 1"))
            .collect();
        assert!(playable(&play_off(
            PlayOffKind::Promotion,
            0,
            &entrants(2),
            &[round(&ties, TieLegs::One, 0)]
        )));
    }

    #[test]
    fn a_group_contest_s_stages_and_entrants_are_at_their_limits() {
        // One group of four, then 4 or 5 stages of a single tie.
        let entrants: Vec<[u8; ENTRANT]> = (1..=4).map(place).collect();
        let mut rounds = vec![
            round(&[0, 1, 2, 3], GROUP | 1, 0),
            round(&[0x40, 0x41], TieLegs::One, 0),
        ];
        for stage in 0..3 {
            rounds.push(round(
                &[WINNERS_OF | stage, WINNERS_OF | stage],
                TieLegs::One,
                0,
            ));
        }
        let four = group_shape_of(&play_off(PlayOffKind::Title, 0, &entrants, &rounds));
        assert_eq!(
            four.map(|shape| shape.map(|shape| shape.stages.len())),
            Ok(Some(STAGES))
        );
        rounds.push(round(&[WINNERS_OF | 3, WINNERS_OF | 3], TieLegs::One, 0));
        assert_eq!(
            group_shape_of(&play_off(PlayOffKind::Title, 0, &entrants, &rounds)),
            Ok(None)
        );
        // Groups of 24 entrants in all, or 25.
        let groups_of = |groups: u8, members: u8| {
            let entrants: Vec<[u8; ENTRANT]> = (1..=groups * members).map(place).collect();
            let mut rounds: Vec<Vec<u8>> = (0..groups)
                .map(|group| {
                    let first = group * members;
                    round(&(first..first + members).collect::<Vec<_>>(), GROUP | 1, 0)
                })
                .collect();
            let winners: Vec<u8> = (0..groups).map(|group| 0x40 | (group * members)).collect();
            rounds.push(round(
                &winners[..usize::from(groups / 2 * 2)],
                TieLegs::One,
                0,
            ));
            group_shape_of(&play_off(PlayOffKind::Title, 0, &entrants, &rounds))
        };
        assert!(matches!(groups_of(4, 6), Ok(Some(_))));
        assert_eq!(groups_of(5, 5), Ok(None));
        // One round: not one, nothing past it read.
        assert_eq!(
            group_shape_of(&[PlayOffKind::Title.into(), 40, 1]),
            Ok(None)
        );
    }

    #[test]
    fn a_title_of_groups_then_knockouts_is_a_group_contest() {
        let shape = group_shape_of(&poule());
        assert_eq!(
            shape,
            Ok(Some(GroupShape {
                groups: 2,
                members: 3,
                meetings: 2,
                qualified: 4,
                stages: vec![
                    KnockoutStage {
                        ties: 2,
                        legs: StageLegs::Two,
                        level: StageLevel::ExtraTimePenalties
                    },
                    KnockoutStage {
                        ties: 1,
                        legs: StageLegs::One,
                        level: StageLevel::Penalties
                    },
                ],
            }))
        );
        let stages = shape.expect("read").expect("a group contest").stages;
        assert_eq!(
            stages
                .iter()
                .map(KnockoutStage::round_byte)
                .collect::<Vec<_>>(),
            [0x94, 0x05]
        );
        let better = KnockoutStage {
            ties: 1,
            legs: StageLegs::One,
            level: StageLevel::ExtraTimeBetter,
        };
        assert_eq!(better.round_byte(), 0x11);
        assert_eq!(
            KnockoutStage {
                level: StageLevel::Better,
                ..better
            }
            .round_byte(),
            0x01
        );
    }

    #[test]
    fn a_group_contest_s_groups_and_stages_must_fit() {
        let mut other = poule();
        other[0] = PlayOffKind::Stage.into();
        assert_eq!(group_shape_of(&other), Ok(None), "not a title");
        let entrants: Vec<[u8; ENTRANT]> = (1..=6).map(place).collect();
        let swapped = play_off(
            PlayOffKind::Title,
            0,
            &entrants,
            &[
                round(&[0, 2, 1], GROUP | 2, 0),
                round(&[3, 4, 5], GROUP | 2, 0),
                round(&[WINNERS_OF, 1], TieLegs::One, 0),
            ],
        );
        assert_eq!(group_shape_of(&swapped), Ok(None), "out of entrant order");
        let unequal = play_off(
            PlayOffKind::Title,
            0,
            &entrants,
            &[
                round(&[0, 1, 2, 3], GROUP | 2, 0),
                round(&[4, 5], GROUP | 2, 0),
                round(&[0x40, 0x44], TieLegs::One, 0),
            ],
        );
        assert_eq!(
            group_shape_of(&unequal),
            Ok(None),
            "groups of different sizes"
        );
        let too_many = play_off(
            PlayOffKind::Title,
            0,
            &entrants,
            &[
                round(&[0, 1, 2], GROUP | 2, 0),
                round(&[3, 4, 5], GROUP | 2, 0),
                round(&[0x40, 0x41, 0x42, 0x43, 0x44, 0x45], TieLegs::One, 0),
            ],
        );
        assert_eq!(
            group_shape_of(&too_many),
            Ok(None),
            "more qualified than two a group"
        );
        // Cut inside the first group's bonus bytes: the second group's legs read past them.
        let mut cut = poule();
        cut.truncate(40);
        assert_eq!(group_shape_of(&cut), Err(RulesError::PlayOffPastBytes(43)));
        assert_eq!(
            group_shape_of(&[PlayOffKind::Title.into()]),
            Err(RulesError::PlayOffPastBytes(1))
        );
    }
}
