//! A play-off's spec as the contest reads it (upstream src/world_playoff.c `k_round`, `k_t0`):
//! its rounds, each round's bytes and first tie. The bytes from the play-off's header on
//! (`LeaguePlayoffs_SpecAt`); past them none (upstream reads on: a checked spec never ends
//! early).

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

/// The play-off's rounds (`s[2]`), none past its bytes.
#[must_use]
pub fn rounds(spec: &[u8]) -> Option<u8> {
    spec.get(ROUNDS_AT).copied()
}

/// Round `round`'s bytes' offset (`k_round`): after the header and the entrants, each round
/// before its header and its ties' members; none past the bytes.
#[must_use]
pub fn round_at(spec: &[u8], round: i32) -> Option<usize> {
    let mut at = HEADER + ENTRANT * usize::from(*spec.get(ENTRANTS_AT)?);
    for _ in 0..round {
        at += HEADER + PAIR * usize::from(*spec.get(at)?);
    }
    Some(at)
}

/// Round `round`'s ties (`k_round(s, r)[0]`), none past the bytes.
#[must_use]
pub fn round_ties(spec: &[u8], round: i32) -> Option<u8> {
    spec.get(round_at(spec, round)?).copied()
}

/// Round `round`'s first tie's index (`k_t0`): the ties of the rounds before; none past the
/// bytes.
#[must_use]
pub fn first_tie(spec: &[u8], round: i32) -> Option<i32> {
    (0..round).try_fold(0, |ties, before| {
        Some(ties + i32::from(round_ties(spec, before)?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A play-off of 2 entrants, rounds of 3, 1 and 2 ties.
    fn spec() -> Vec<u8> {
        let mut spec = vec![1, 2, 3, 0, 0, 0];
        spec.extend([0; 8]);
        for ties in [3_u8, 1, 2] {
            spec.extend([ties, 0, 0, 0, 0, 0]);
            spec.extend(vec![0; 2 * usize::from(ties)]);
        }
        spec
    }

    #[test]
    fn rounds_follow_the_entrants_and_the_rounds_before() {
        let spec = spec();
        assert_eq!(rounds(&spec), Some(3));
        assert_eq!(round_at(&spec, 0), Some(14));
        assert_eq!(round_at(&spec, 1), Some(26));
        assert_eq!(round_at(&spec, 2), Some(34));
        assert_eq!(round_at(&spec, -1), Some(14), "no round before");
        assert_eq!(round_ties(&spec, 2), Some(2));
        assert_eq!(first_tie(&spec, 0), Some(0));
        assert_eq!(first_tie(&spec, 2), Some(4));
    }

    #[test]
    fn past_the_bytes_is_none() {
        let spec = spec();
        assert_eq!(round_ties(&spec, 3), None);
        assert_eq!(first_tie(&spec, 4), None);
        assert_eq!(rounds(&[1, 2]), None);
        assert_eq!(round_at(&[1], 0), None);
    }
}
