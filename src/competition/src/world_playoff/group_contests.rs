//! A group's contests the career club is in at its league's end, from the league's spec
//! (upstream src/world_playoff.c `group_tie`, `group_placement`, `round_flags`, `level_name`):
//! a play-out tie of two, a placement play-off of four. Each is built into a reset state; the
//! spec's play-offs are walked as upstream walks them (every kind's rounds counted).

use super::state::{ContestKind, PlayoffState};
use openswos_world_rules_resource::GroupLeague;

/// The bytes of a play-off's header, and of a round's.
const HEADER: usize = 6;

/// The bytes of an entrant.
const ENTRANT: usize = 4;

/// The bytes of a tie among a round's members.
const PAIR: usize = 2;

/// The header's byte of the play-off's entrants.
const ENTRANTS_AT: usize = 1;

/// The header's byte of its rounds.
const ROUNDS_AT: usize = 2;

/// An entrant's byte of its source, 0 by place.
const SOURCE_AT: usize = 0;

/// An entrant's byte of its division.
const DIVISION_AT: usize = 1;

/// An entrant's byte of its place, from 1.
const PLACE_AT: usize = 2;

/// A round's byte of its legs.
const LEGS_AT: usize = 1;

/// A round's byte of its host.
const HOST_AT: usize = 2;

/// A round's byte of its level tie's rule.
const LEVEL_AT: usize = 3;

/// An entrant by place (gplay.c's source 0).
const BY_PLACE: u8 = 0;

/// A placement play-off's kind (the pack's kind 3).
const PLACEMENT_KIND: u8 = 3;

/// A play-out's kind (the pack's kind 4).
const PLAY_OUT_KIND: u8 = 4;

/// A play-out's entrants at most that its tie is taken from.
const PLAY_OUT_ENTRANTS: u8 = 16;

/// A placement play-off's entrants.
const PLACEMENT_ENTRANTS: u8 = 4;

/// A placement play-off's rounds.
const PLACEMENT_ROUNDS: u8 = 2;

/// Its first round's ties.
const PLACEMENT_TIES: u8 = 2;

/// The host's bits of a round's host byte (bit 7 another flag).
const HOST_MASK: u8 = 0x7F;

/// The better placed hosts the single match, the worse the first leg (gplay.c `HOST_BETTER`).
const HOST_BETTER: u8 = 1;

/// Two legs.
const TWO_LEGS: u8 = 2;

/// A level tie: extra time, then penalties (gplay.c `LV_ET_PENS`).
const LEVEL_EXTRA_TIME_PENALTIES: u8 = 1;

/// A level tie: extra time, then the better placed (gplay.c `LV_ET_BETTER`).
const LEVEL_EXTRA_TIME_BETTER: u8 = 2;

/// A level tie: penalties (gplay.c `LV_PENS`).
const LEVEL_PENALTIES: u8 = 3;

/// A cup record's round flag: two legs (bits 7-6).
const FLAG_TWO_LEGS: u8 = 0x80;

/// Its flag: extra time (bits 5-4).
const FLAG_EXTRA_TIME: u8 = 0x10;

/// Its flag: penalties (bits 3-2).
const FLAG_PENALTIES: u8 = 0x04;

/// A contest's name's bytes at most (`s_tieName`, `s_pName`: 24 with the closing 0).
pub const NAME_BYTES: usize = 23;

/// The career club's division's final table as its contests read it (upstream `team`, `pts`,
/// `mine`): each place's team word and points, the club's place (from 0), none for none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinalPlaces<'a> {
    /// Each place's team word.
    pub teams: &'a [u16],
    /// Each place's points.
    pub points: &'a [u16],
    /// The career club's place, none for none.
    pub mine: Option<usize>,
}

impl FinalPlaces<'_> {
    /// The places.
    fn count(&self) -> usize {
        self.teams.len().min(self.points.len())
    }

    /// Whether `place` is the career club's.
    fn is_mine(&self, place: usize) -> bool {
        self.mine == Some(place)
    }
}

/// A round's rules as the cup record's flag byte (`round_flags`): its legs and its level tie's
/// rule.
#[must_use]
pub(crate) fn round_flags(legs: u8, level: u8) -> u8 {
    let mut flags = 0;
    if legs == TWO_LEGS {
        flags |= FLAG_TWO_LEGS;
    }
    if level == LEVEL_EXTRA_TIME_PENALTIES || level == LEVEL_EXTRA_TIME_BETTER {
        flags |= FLAG_EXTRA_TIME;
    }
    if level == LEVEL_EXTRA_TIME_PENALTIES || level == LEVEL_PENALTIES {
        flags |= FLAG_PENALTIES;
    }
    flags
}

/// `what` then the name of division `division`'s level among `groups`' (the last level whose
/// groups it is in; none, nothing), [`NAME_BYTES`] at most (`level_name`).
#[must_use]
pub fn level_name(groups: Option<&GroupLeague>, division: u16, what: &str) -> String {
    let level = groups.and_then(|league| {
        league.levels.iter().rev().find(|level| {
            let first = u16::from(level.first);
            let count = u16::try_from(level.sizes.len()).unwrap_or(u16::MAX);
            division >= first && division < first.saturating_add(count)
        })
    });
    let mut name = String::new();
    let level_text = level.and_then(|level| level.name.as_deref()).unwrap_or("");
    for character in what.chars().chain(level_text.chars()) {
        if name.len() + character.len_utf8() > NAME_BYTES {
            break;
        }
        name.push(character);
    }
    name
}

/// The spec's play-offs, each its bytes from its header on (`while (s && *s)`: every kind's
/// rounds counted), to the closing 0 or the end of the bytes.
fn play_offs(spec: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = Some(spec);
    std::iter::from_fn(move || {
        let play_off = rest.take()?;
        if *play_off.first()? == 0 {
            return None;
        }
        rest = play_off_end(play_off).and_then(|end| play_off.get(end..));
        Some(play_off)
    })
}

/// The offset of the byte after `play_off`'s last round, none past the bytes.
fn play_off_end(play_off: &[u8]) -> Option<usize> {
    let rounds = *play_off.get(ROUNDS_AT)?;
    let mut at = first_round(play_off)?;
    for _ in 0..rounds {
        at += HEADER + PAIR * usize::from(*play_off.get(at)?);
    }
    Some(at)
}

/// The offset of `play_off`'s first round: after its header and its entrants.
fn first_round(play_off: &[u8]) -> Option<usize> {
    Some(HEADER + ENTRANT * usize::from(*play_off.get(ENTRANTS_AT)?))
}

/// Entrant `index`'s place (from 0) when it is one by place of `division` within `places`' table,
/// none else (or past the bytes).
fn place_of(play_off: &[u8], index: u8, division: u16, places: &FinalPlaces<'_>) -> Option<usize> {
    let entrant = play_off
        .get(HEADER + ENTRANT * usize::from(index)..)?
        .first_chunk::<ENTRANT>()?;
    if entrant[SOURCE_AT] != BY_PLACE || u16::from(entrant[DIVISION_AT]) != division {
        return None;
    }
    usize::from(entrant[PLACE_AT])
        .checked_sub(1)
        .filter(|&place| place < places.count())
}

/// The tie's host and its visitor between places `a` and `b` (the list's first `a`): the better
/// placed hosts the single match, the worse the first leg, when the round's host is the better
/// placed's; else `a`.
fn host_and_visitor(a: usize, b: usize, host: u8, legs: u8) -> (usize, usize) {
    let (better, worse) = (a.min(b), a.max(b));
    let host = if host & HOST_MASK == HOST_BETTER {
        if legs == TWO_LEGS { worse } else { better }
    } else {
        a
    };
    (host, if host == a { b } else { a })
}

/// Entrant `index` of `state` set to place `place`'s club of `places`: its team word, its place
/// its priority, its points.
pub(super) fn set_entrant(
    state: &mut PlayoffState,
    index: usize,
    places: &FinalPlaces<'_>,
    place: usize,
) {
    let entrant = &mut state.entrants[index];
    entrant.team = places.teams[place];
    entrant.priority = u8::try_from(place).expect("a place of 32 at most");
    entrant.points = places.points[place];
}

/// A group's play-out the career club is in (`group_tie`): the first play-out of the spec (16
/// entrants at most, a round at least) whose first round has a tie of two places of
/// `division`, one the club's; a contest of the two with that round's rules, the better placed
/// hosting the single match or the return. False for none, or when the first such tie's places
/// are the round's gap or more points apart (unless `test_held`): the better placed through.
///
/// # Panics
///
/// On a final table of more than 255 places (a division's: 32 at most).
pub fn group_tie(
    state: &mut PlayoffState,
    spec: &[u8],
    division: u16,
    places: &FinalPlaces<'_>,
    test_held: bool,
) -> bool {
    for play_off in play_offs(spec) {
        let Some(&[kind, entrants, rounds]) = play_off.first_chunk::<3>() else {
            return false;
        };
        if kind != PLAY_OUT_KIND || rounds < 1 || entrants > PLAY_OUT_ENTRANTS {
            continue;
        }
        let Some(first) = first_round(play_off).and_then(|at| play_off.get(at..)) else {
            return false;
        };
        // Its ties, legs, host, level tie's rule, a byte unread, the points gap that cancels
        // its tie (0 none).
        let Some(&[ties, legs, host, level, _, gap]) = first.first_chunk::<HEADER>() else {
            return false;
        };
        for tie in 0..usize::from(ties) {
            let Some(&[first_index, second_index]) = first
                .get(HEADER + PAIR * tie..)
                .and_then(<[u8]>::first_chunk::<PAIR>)
            else {
                return false;
            };
            if first_index >= entrants || second_index >= entrants {
                continue;
            }
            let (Some(a), Some(b)) = (
                place_of(play_off, first_index, division, places),
                place_of(play_off, second_index, division, places),
            ) else {
                continue;
            };
            if !(places.is_mine(a) || places.is_mine(b)) {
                continue;
            }
            let difference = i32::from(places.points[a]) - i32::from(places.points[b]);
            let gap = i32::from(gap);
            if gap != 0 && (difference >= gap || -difference >= gap) && !test_held {
                return false;
            }
            let (host, visitor) = host_and_visitor(a, b, host, legs);
            state.kind = Some(ContestKind::GroupTie);
            state.count = 2;
            set_entrant(state, 0, places, host);
            set_entrant(state, 1, places, visitor);
            state.penalties =
                u8::from(level == LEVEL_EXTRA_TIME_PENALTIES || level == LEVEL_PENALTIES);
            state.rules = round_flags(legs, level);
            return true;
        }
    }
    false
}

/// A group's placement play-off the career club is in (`group_placement`): the first placement
/// play-off of the spec of four entrants, each by place of `division` within its table, one of
/// them the club's, in two rounds of two ties then one; a contest of the four, each first-round
/// tie's host first, with the rounds' rules. False for none (a tie's member past the four:
/// upstream reads past its places, a spec no pack compiles).
///
/// # Panics
///
/// On a final table of more than 255 places (a division's: 32 at most).
pub fn group_placement(
    state: &mut PlayoffState,
    spec: &[u8],
    division: u16,
    places: &FinalPlaces<'_>,
) -> bool {
    for play_off in play_offs(spec) {
        let (Some(&[kind, entrants, rounds]), Some(first_at)) =
            (play_off.first_chunk::<3>(), first_round(play_off))
        else {
            return false;
        };
        let Some(first) = play_off
            .get(first_at..)
            .and_then(<[u8]>::first_chunk::<HEADER>)
        else {
            return false;
        };
        let second_at = first_at + HEADER + PAIR * usize::from(first[0]);
        let Some(second) = play_off
            .get(second_at..)
            .and_then(<[u8]>::first_chunk::<HEADER>)
        else {
            return false;
        };
        if kind != PLACEMENT_KIND
            || entrants != PLACEMENT_ENTRANTS
            || rounds != PLACEMENT_ROUNDS
            || first[0] != PLACEMENT_TIES
            || second[0] != 1
        {
            continue;
        }
        let entrant_places: Vec<Option<usize>> = (0..PLACEMENT_ENTRANTS)
            .map(|index| place_of(play_off, index, division, places))
            .collect();
        let mine = entrant_places
            .iter()
            .filter(|place| place.is_some_and(|place| places.is_mine(place)))
            .count();
        let Some(entrant_places) = entrant_places.into_iter().collect::<Option<Vec<usize>>>()
        else {
            continue;
        };
        if mine != 1 {
            continue;
        }
        let members = &play_off[first_at + HEADER..second_at];
        let ties: Option<Vec<(usize, usize)>> = members
            .as_chunks::<PAIR>()
            .0
            .iter()
            .map(|&[a, b]| {
                Some((
                    *entrant_places.get(usize::from(a))?,
                    *entrant_places.get(usize::from(b))?,
                ))
            })
            .collect();
        let Some(ties) = ties else {
            continue;
        };
        for (tie, (a, b)) in ties.into_iter().enumerate() {
            let (host, visitor) = host_and_visitor(a, b, first[HOST_AT], first[LEGS_AT]);
            set_entrant(state, 2 * tie, places, host);
            set_entrant(state, 2 * tie + 1, places, visitor);
        }
        state.kind = Some(ContestKind::Placement);
        state.count = PLACEMENT_ENTRANTS;
        state.rules = round_flags(first[LEGS_AT], first[LEVEL_AT]);
        state.final_rules = round_flags(second[LEGS_AT], second[LEVEL_AT]);
        state.penalties = 0;
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_world_rules_resource::GroupLevel;

    /// A league of levels: division 0 alone, then 2 groups named `SERIE C` (1, 2), then 3
    /// named `SERIE D` (3 to 5), then one unnamed (6).
    fn groups() -> GroupLeague {
        let level = |first: u8, groups: usize, name: Option<&str>| GroupLevel {
            first,
            sizes: vec![18; groups],
            name: name.map(str::to_owned),
        };
        GroupLeague {
            country: 14,
            levels: vec![
                level(0, 1, None),
                level(1, 2, Some("SERIE C")),
                level(3, 3, Some("SERIE D")),
                level(6, 1, None),
            ],
            clubs: Vec::new(),
        }
    }

    /// A play-off of `kind`: its entrants (source, division, place from 1), its rounds (legs,
    /// host, level, gap, members).
    fn play_off(
        kind: u8,
        entrants: &[(u8, u8, u8)],
        rounds: &[(u8, u8, u8, u8, &[u8])],
    ) -> Vec<u8> {
        let mut bytes = vec![
            kind,
            u8::try_from(entrants.len()).expect("a few"),
            u8::try_from(rounds.len()).expect("a few"),
            0,
            0,
            0,
        ];
        for &(source, division, place) in entrants {
            bytes.extend([source, division, place, 0]);
        }
        for &(legs, host, level, gap, members) in rounds {
            let ties = u8::try_from(members.len() / 2).expect("a few");
            bytes.extend([ties, legs, host, level, 0, gap]);
            bytes.extend(members);
        }
        bytes
    }

    /// A table of 18 places, place `n`'s team word `0x0E00 + n`, its points `40 - 2n`.
    fn table() -> (Vec<u16>, Vec<u16>) {
        (0..18u16)
            .map(|place| (0x0E00 + place, 40 - 2 * place))
            .unzip()
    }

    #[test]
    fn a_round_s_flags_are_its_legs_and_its_level_tie_s_rule() {
        assert_eq!(round_flags(1, 0), 0);
        assert_eq!(round_flags(2, 0), 0x80);
        assert_eq!(round_flags(2, 1), 0x94);
        assert_eq!(round_flags(1, 2), 0x10);
        assert_eq!(round_flags(3, 3), 0x04);
        assert_eq!(round_flags(2, 4), 0x80, "no other level's");
    }

    #[test]
    fn a_level_s_name_follows_the_text_within_its_room() {
        let groups = groups();
        assert_eq!(
            level_name(Some(&groups), 4, "PLAY-OUT "),
            "PLAY-OUT SERIE D"
        );
        assert_eq!(
            level_name(Some(&groups), 2, "PLAY-OFF "),
            "PLAY-OFF SERIE C"
        );
        assert_eq!(
            level_name(Some(&groups), 6, "PLAY-OFF "),
            "PLAY-OFF ",
            "unnamed"
        );
        assert_eq!(level_name(Some(&groups), 7, "X"), "X", "no level");
        assert_eq!(level_name(None, 4, "X"), "X");
        let long = level_name(Some(&groups), 4, "A PLAY-OUT OF A LEVEL ");
        assert_eq!(long, "A PLAY-OUT OF A LEVEL S", "23 bytes");
        let mut overlapping = groups;
        overlapping.levels[3] = GroupLevel {
            first: 5,
            sizes: vec![18],
            name: Some("LAST".to_owned()),
        };
        assert_eq!(
            level_name(Some(&overlapping), 5, ""),
            "LAST",
            "the last level whose groups it is in"
        );
    }

    #[test]
    fn a_group_s_play_out_is_the_club_s_tie_hosted_by_its_rule() {
        let (teams, points) = table();
        let play_outs = |legs: u8, host: u8, gap: u8| {
            let mut spec = play_off(2, &[(0, 4, 1)], &[(1, 0, 0, 0, &[0, 0])]);
            spec.extend(play_off(
                4,
                &[(0, 4, 14), (0, 4, 17), (0, 4, 15), (0, 4, 16)],
                &[(legs, host, 1, gap, &[1, 0, 3, 2])],
            ));
            spec.push(0);
            spec
        };
        let built = |spec: &[u8], mine: usize, test_held: bool| {
            let mut state = PlayoffState::default();
            let places = FinalPlaces {
                teams: &teams,
                points: &points,
                mine: Some(mine),
            };
            group_tie(&mut state, spec, 4, &places, test_held).then_some(state)
        };
        let state = built(&play_outs(1, 1, 0), 16, false).expect("the club's tie");
        assert_eq!(state.kind, Some(ContestKind::GroupTie));
        assert_eq!(state.count, 2);
        assert_eq!(
            [state.entrants[0].priority, state.entrants[1].priority],
            [13, 16],
            "a single match at the better placed's"
        );
        assert_eq!(state.entrants[0].team, 0x0E0D);
        assert_eq!(state.entrants[1].points, 40 - 32);
        assert_eq!((state.penalties, state.rules), (1, 0x14));
        let state = built(&play_outs(2, 0x81, 0), 13, false).expect("the club's tie");
        assert_eq!(
            [state.entrants[0].priority, state.entrants[1].priority],
            [16, 13],
            "the first leg at the worse placed's"
        );
        let state = built(&play_outs(2, 0, 0), 14, false).expect("the club's tie");
        assert_eq!(
            [state.entrants[0].priority, state.entrants[1].priority],
            [15, 14],
            "the list's first hosts"
        );
        assert!(
            built(&play_outs(1, 1, 0), 3, false).is_none(),
            "not the club's"
        );
        assert!(
            built(&play_outs(1, 1, 6), 16, false).is_none(),
            "6 points apart"
        );
        assert!(
            built(&play_outs(1, 1, 6), 16, true).is_some(),
            "held for a test"
        );
        assert!(
            built(&play_outs(1, 1, 7), 16, false).is_some(),
            "within the gap"
        );
        let mut other_division = play_outs(1, 1, 0);
        other_division[18 + 6 + 4 + 1] = 3;
        assert!(built(&other_division, 16, false).is_none());
        assert!(
            built(&play_outs(1, 1, 0)[..20], 16, false).is_none(),
            "cut short"
        );
    }

    #[test]
    fn a_group_s_placement_play_off_is_its_four_by_their_ties() {
        let (teams, points) = table();
        let spec = |division: u8| {
            let mut spec = play_off(
                3,
                &[(0, division, 2), (0, 4, 5), (0, 4, 3), (0, 4, 4)],
                &[(1, 1, 2, 0, &[0, 1, 2, 3]), (2, 1, 1, 0, &[0, 1])],
            );
            spec.push(0);
            spec
        };
        let built = |spec: &[u8], mine: Option<usize>| {
            let mut state = PlayoffState::default();
            let places = FinalPlaces {
                teams: &teams,
                points: &points,
                mine,
            };
            group_placement(&mut state, spec, 4, &places).then_some(state)
        };
        let state = built(&spec(4), Some(4)).expect("the club's");
        assert_eq!(state.kind, Some(ContestKind::Placement));
        assert_eq!(state.count, 4);
        let priorities: Vec<u8> = state.entrants[..4].iter().map(|e| e.priority).collect();
        assert_eq!(priorities, [1, 4, 2, 3]);
        assert_eq!((state.rules, state.final_rules), (0x10, 0x94));
        assert!(built(&spec(4), Some(7)).is_none(), "not the club's");
        assert!(built(&spec(4), None).is_none());
        assert!(
            built(&spec(3), Some(4)).is_none(),
            "an entrant of another division"
        );
        let mut past = spec(4);
        past[6 + 2] = 19;
        assert!(built(&past, Some(4)).is_none(), "a place past the table");
        let mut stray = spec(4);
        stray[6 + 16 + 6] = 4;
        assert!(built(&stray, Some(4)).is_none(), "a member past the four");
    }

    #[test]
    fn the_spec_s_play_offs_end_at_their_closing_zero() {
        let mut spec = play_off(4, &[(0, 4, 1)], &[]);
        spec.extend(play_off(4, &[], &[(1, 0, 0, 0, &[0, 0])]));
        spec.push(0);
        spec.extend([4, 0, 0, 0, 0, 0]);
        assert_eq!(play_offs(&spec).count(), 2);
        assert_eq!(
            play_offs(&spec[..spec.len() - 7]).count(),
            2,
            "no closing 0"
        );
        assert_eq!(play_offs(&[]).count(), 0);
        assert_eq!(play_offs(&[4, 3]).count(), 1, "its end past the bytes");
    }
}
