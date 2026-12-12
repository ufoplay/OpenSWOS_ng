//! A split league's days told again in the calendar as a stage starts (upstream
//! src/league_split.c `calendar`, the SWOS 96/97 Mod's `sp_calendar`; MIT, Davide Lorigliola):
//! the career walked its league's season with the places as the rows
//! ([`record_league`](super::record_league)), so once the table is frozen into a stage's groups,
//! each of the league's entries of a day from the stage's first holds the day's match of a team
//! the player controls as the frozen table has it, or none (a day it does not play).

use super::progress::{
    FIRST_AT, MARKER_AT, NUMBER_LEN, PLAYER_FIRST, PLAYER_SECOND, SECOND_AT, ZERO_AT,
    number_and_controls, put, team_of,
};
use super::{COMP_SLOT, CalendarError, HEADER, KEY_CACHE_LEN, MATCH_LEN, REMAINING, STRIDE, TOTAL};
use crate::state::CareerState;
use openswos_competition::league::split::SplitDays;
use openswos_team_resource::TeamControls;

/// A team's record as the calendar reads it: its number (its record's first bytes) and its
/// controls.
pub type DayTeam = ([u8; NUMBER_LEN], u8);

/// The career's calendar's days told again from `days` ([`rewrite_split_days`]), its teams'
/// records the career's.
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk or a write past the cache's bytes,
/// [`CalendarError::NoTeam`] for a side of no record.
pub fn split_days(state: &mut CareerState, days: &SplitDays) -> Result<(), CalendarError> {
    let count = state.scalars.team_selection_key_cache_count;
    let mut cache = std::mem::take(&mut state.scalars.team_selection_key_cache);
    let written = rewrite_split_days(&mut cache, count, days, &|identity| {
        number_and_controls(team_of(state, identity)?)
    });
    state.scalars.team_selection_key_cache = cache;
    written
}

/// The calendar `cache` of `count` entries, its days of `days` told again (upstream
/// `calendar`): its entries walked in turn (a count below 0 as a signed word, none), each of the
/// league's key `days.slot` its day after the split (the league's entries counted, less the
/// days before it); each from the stage's first day on emptied (no match, its first match's
/// bytes 0), then the day's first match of a team the player controls (`team`'s records: its
/// controls not the computer's) written into it, its side's marker (the player's team the first
/// side, the second), its teams' numbers, its one match left. The cache's bytes past `cache`'s
/// are upstream's buffer's, none.
///
/// Faithful to the original: an entry's first match is written whatever its stride (an entry
/// of no match: the next one's first bytes).
///
/// # Errors
///
/// [`CalendarError::Past`] for a walk or a write past upstream's buffer; `team`'s.
pub fn rewrite_split_days(
    cache: &mut Vec<u8>,
    count: u16,
    days: &SplitDays,
    team: &dyn Fn(i32) -> Result<DayTeam, CalendarError>,
) -> Result<(), CalendarError> {
    let mut at = 0;
    let mut block = 0;
    for _ in 0..count.cast_signed().max(0) {
        if read(cache, at + COMP_SLOT)? == days.slot {
            let day = block - i32::from(days.before) - i32::from(days.from);
            block += 1;
            if let Some(matches) = usize::try_from(day).ok().and_then(|day| days.days.get(day)) {
                rewrite_day(cache, at, matches, team)?;
            }
        }
        at += usize::from(u16::from_le_bytes([
            read(cache, at + STRIDE)?,
            read(cache, at + STRIDE + 1)?,
        ]));
    }
    Ok(())
}

/// The cache's byte at `at`: past `cache`'s bytes upstream's buffer's (none), past it refused.
fn read(cache: &[u8], at: usize) -> Result<u8, CalendarError> {
    if at >= KEY_CACHE_LEN {
        return Err(CalendarError::Past);
    }
    Ok(cache.get(at).copied().unwrap_or(0))
}

/// The league's entry at `at` holding the day of `matches`: emptied, then its first of a team
/// the player controls written.
fn rewrite_day(
    cache: &mut Vec<u8>,
    at: usize,
    matches: &[[i32; 2]],
    team: &dyn Fn(i32) -> Result<DayTeam, CalendarError>,
) -> Result<(), CalendarError> {
    put(cache, at + TOTAL, &[0])?;
    put(cache, at + REMAINING, &[0])?;
    let start = at + usize::from(HEADER);
    put(cache, start, &vec![0; usize::from(MATCH_LEN)])?;
    for &[home, away] in matches {
        let (first, first_controls) = team(home)?;
        let (second, second_controls) = team(away)?;
        let marker = match (
            first_controls == TeamControls::Computer,
            second_controls == TeamControls::Computer,
        ) {
            (true, true) => continue,
            (true, false) => PLAYER_SECOND,
            (false, true | false) => PLAYER_FIRST,
        };
        put(cache, start + MARKER_AT, &[marker])?;
        put(cache, start + ZERO_AT, &[0])?;
        put(cache, start + FIRST_AT, &first)?;
        put(cache, start + SECOND_AT, &second)?;
        put(cache, at + TOTAL, &[1])?;
        put(cache, at + REMAINING, &[1])?;
        break;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::career;
    use openswos_sim::RECORD_LEN;

    /// The league's key here; another slot's.
    const LEAGUE: u8 = 5;

    /// See [`LEAGUE`].
    const OTHER: u8 = 6;

    /// An entry of slot `slot`, its stride a header and one match, every other byte `fill`.
    fn entry(slot: u8, fill: u8) -> Vec<u8> {
        let mut bytes = vec![fill; usize::from(HEADER + MATCH_LEN)];
        bytes[COMP_SLOT] = slot;
        bytes[2..4].copy_from_slice(&(HEADER + MATCH_LEN).to_le_bytes());
        bytes
    }

    /// The league's entries for the days -1 to 2 after the split (1 before it), another slot's
    /// between the first two.
    fn calendar() -> Vec<u8> {
        [
            entry(LEAGUE, 0xA0),
            entry(OTHER, 0xB0),
            entry(LEAGUE, 0xA1),
            entry(LEAGUE, 0xA2),
            entry(LEAGUE, 0xA3),
        ]
        .concat()
    }

    /// The entry at place `index` of [`calendar`].
    fn at(cache: &[u8], index: usize) -> &[u8] {
        let len = usize::from(HEADER + MATCH_LEN);
        &cache[index * len..(index + 1) * len]
    }

    /// Identity `n`'s record: number `[n, n]`, the computer's controls for an odd one.
    fn team(identity: i32) -> Result<DayTeam, CalendarError> {
        let byte = u8::try_from(identity).map_err(|_| CalendarError::NoTeam(identity))?;
        Ok((
            [byte, byte],
            if byte % 2 == 1 {
                TeamControls::Computer.into()
            } else {
                2
            },
        ))
    }

    /// Days from day 1 after the split: day 1 a match of two computer's teams then one of the
    /// player's away, day 2 only computer's teams.
    fn days() -> SplitDays {
        SplitDays {
            slot: LEAGUE,
            before: 1,
            from: 1,
            days: vec![vec![[1, 3], [5, 4], [2, 7]], vec![[1, 3]]],
        }
    }

    #[test]
    fn the_days_from_the_stage_s_first_hold_the_player_s_first_match_or_none() {
        let mut cache = calendar();
        let before = cache.clone();
        rewrite_split_days(&mut cache, 5, &days(), &team).expect("written");
        for index in 0..3 {
            assert_eq!(
                at(&cache, index),
                at(&before, index),
                "entry {index} untouched"
            );
        }
        let day_one = at(&cache, 3);
        assert_eq!(
            &day_one[..TOTAL],
            &at(&before, 3)[..TOTAL],
            "its header kept"
        );
        assert_eq!((day_one[TOTAL], day_one[REMAINING]), (1, 1));
        assert_eq!(&day_one[7..10], &[0xA2; 3], "its round, legs and name kept");
        assert_eq!(
            &day_one[10..],
            &[PLAYER_SECOND, 0, 5, 5, 4, 4, 0, 0, 0, 0, 0, 0],
            "the first match of the player's: its team the second"
        );
        let day_two = at(&cache, 4);
        assert_eq!((day_two[TOTAL], day_two[REMAINING]), (0, 0), "none");
        assert_eq!(&day_two[10..], &[0; 12], "its match emptied");
    }

    #[test]
    fn an_entry_of_no_match_takes_its_match_into_the_next_one() {
        let mut cache = [entry(LEAGUE, 0xA0), entry(LEAGUE, 0xA1)].concat();
        cache[2..4].copy_from_slice(&HEADER.to_le_bytes());
        cache.truncate(usize::from(HEADER));
        let days = SplitDays {
            from: 0,
            before: 0,
            days: vec![vec![[2, 4]]],
            ..days()
        };
        rewrite_split_days(&mut cache, 2, &days, &team).expect("written");
        assert_eq!(cache.len(), KEY_CACHE_LEN, "grown to upstream's buffer");
        assert_eq!(&cache[10..16], &[PLAYER_FIRST, 0, 2, 2, 4, 4]);
        assert_eq!(&cache[16..22], &[0; 6]);
    }

    #[test]
    fn a_player_s_team_at_home_is_the_first_side() {
        let mut cache = calendar();
        let days = SplitDays {
            days: vec![vec![[2, 3]]],
            ..days()
        };
        rewrite_split_days(&mut cache, 5, &days, &team).expect("written");
        assert_eq!(&at(&cache, 3)[10..16], &[PLAYER_FIRST, 0, 2, 2, 3, 3]);
        assert_eq!(&at(&cache, 3)[16..], &[0; 6]);
    }

    #[test]
    fn only_the_entries_counted_are_walked() {
        for count in [3, 0, (-1_i16).cast_unsigned()] {
            let mut cache = calendar();
            let before = cache.clone();
            rewrite_split_days(&mut cache, count, &days(), &team).expect("written");
            assert_eq!(cache, before, "{count} entries");
        }
    }

    #[test]
    fn a_side_of_no_record_or_a_walk_past_the_cache_is_refused() {
        let mut cache = calendar();
        let days = SplitDays {
            days: vec![vec![[-1, 3]]],
            ..days()
        };
        assert_eq!(
            rewrite_split_days(&mut cache, 5, &days, &team),
            Err(CalendarError::NoTeam(-1))
        );
        // Past the cache's bytes, upstream's buffer's (none: an entry of slot 0, stride 0);
        // past the buffer, refused.
        let mut cache = calendar();
        rewrite_split_days(&mut cache, 7, &self::days(), &team).expect("walked");
        assert_eq!(cache.len(), 5 * 22, "nothing past its entries written");
        let mut cache = vec![0; KEY_CACHE_LEN];
        cache[2..4].copy_from_slice(&u16::MAX.to_le_bytes());
        assert_eq!(
            rewrite_split_days(&mut cache, 2, &self::days(), &team),
            Err(CalendarError::Past)
        );
    }

    #[test]
    fn the_career_s_days_are_its_records() {
        let mut state = career();
        state.scalars.team_selection_key_cache = calendar();
        state.scalars.team_selection_key_cache_count = 5;
        state.club[..NUMBER_LEN].copy_from_slice(&[9, 9]);
        state.club[4] = 2;
        state.teams.selected.clear();
        let days = SplitDays {
            days: vec![vec![[-1, 0]]],
            ..days()
        };
        assert_eq!(split_days(&mut state, &days), Err(CalendarError::NoTeam(0)));
        let mut computer = [0; RECORD_LEN];
        computer[..NUMBER_LEN].copy_from_slice(&[8, 8]);
        computer[4] = TeamControls::Computer.into();
        state.teams.selected.push(computer);
        split_days(&mut state, &days).expect("written");
        let cache = &state.scalars.team_selection_key_cache;
        assert_eq!(&at(cache, 3)[10..16], &[PLAYER_FIRST, 0, 9, 9, 8, 8]);
    }
}
