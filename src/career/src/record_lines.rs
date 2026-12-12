//! The titles of the career club's league won after the league written into the season's record
//! (upstream src/world_playoff.c `WorldPlayoff_RecordLines`' writing, its `rl_rank` and
//! `same_text`): each line into its own line when the record has it, else the first free of the
//! record's last three lines (the last first), else a line of its own past them
//! ([`SeasonExtras`]); with those full, a title won takes the line of least worth not won and
//! not under way.

use openswos_career_save_resource::SeasonInformation;
use openswos_common::until_nul;
use openswos_save_json_resource::SaveString;

use super::season_extra::SeasonExtras;
use super::state::{CareerState, CareerStateError};
use openswos_competition::world_playoff::{RESULT_KNOCKED_OUT, RESULT_WINNERS, RecordLine};

/// The codes of the record's lines a title never takes past the rounds': a competition not
/// begun (`-106`), the club still in one under way (`-104`).
const NOT_BEGUN: i8 = -106;

/// See [`NOT_BEGUN`].
const UNDER_WAY: i8 = -104;

/// The codes worth more than a round's, in turn (`rl_rank`'s `ord`): not begun, under way, a
/// fourth place, a third, a quarter-final, a semi-final, a final lost, a place still to play for.
const RANKED: [i8; 8] = [-106, -104, -105, -103, -102, -101, -100, 2];

/// The worth of the first of [`RANKED`] (`40`); of any code not among them (`48`).
const RANKED_FIRST: i32 = 40;

/// See [`RANKED_FIRST`].
const OTHER_WORTH: i32 = 48;

/// A worth past any line's (`best = 99`).
const PAST_WORTH: i32 = 99;

/// One of the record's three lines past its league's (`strPtr1`..`strPtr3`, `comp2Result`..
/// `comp4Result`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    /// The first.
    First,
    /// The second.
    Second,
    /// The third.
    Third,
}

impl Line {
    /// The lines from the last (`o` 3 down to 1).
    const FROM_LAST: [Self; 3] = [Self::Third, Self::Second, Self::First];

    /// The line's name and code in `row`.
    fn of(self, row: &SeasonInformation) -> (&[u8], i8) {
        let (name, code) = match self {
            Self::First => (&row.cup_1, row.comp_2_result),
            Self::Second => (&row.cup_2, row.comp_3_result),
            Self::Third => (&row.cup_3, row.comp_4_result),
        };
        (until_nul(name.as_bytes()), code)
    }

    /// The line in `row` set to `name`, of `code`.
    fn set(self, row: &mut SeasonInformation, name: &str, code: i8) {
        let (line, result) = match self {
            Self::First => (&mut row.cup_1, &mut row.comp_2_result),
            Self::Second => (&mut row.cup_2, &mut row.comp_3_result),
            Self::Third => (&mut row.cup_3, &mut row.comp_4_result),
        };
        *line = SaveString::from(name);
        *result = code;
    }
}

/// A line's worth to keep by its result's `code` (`rl_rank`; lower: taken first by a title
/// won): a round's elimination its round, then [`RANKED`]'s from [`RANKED_FIRST`], any other
/// [`OTHER_WORTH`].
fn worth(code: i8) -> i32 {
    if code <= RESULT_KNOCKED_OUT {
        return i32::from(RESULT_KNOCKED_OUT) - i32::from(code);
    }
    RANKED
        .iter()
        .position(|&ranked| ranked == code)
        .and_then(|at| i32::try_from(at).ok())
        .map_or(OTHER_WORTH, |at| RANKED_FIRST + at)
}

/// The season shown's record written with `lines` (the titles' lines,
/// [`openswos_competition::world_playoff::PlayoffState::record_lines`]): its extra lines cleared
/// first (but the frozen ones: [`SeasonExtras::clear`]), then each line in turn into its own
/// line when the record has it and this write has not taken it, else the first free of the
/// last three (the last first), else an extra line of its own; with those full, a title won
/// takes the line of least worth (`worth`) not taken by this write, not won and not of a
/// competition not begun or under way. A line with no room is left out.
///
/// # Errors
///
/// [`CareerStateError::SeasonPast`] when the season shown is past the seasons' rows and there
/// are lines to write (its extra lines cleared all the same).
pub fn write_record_lines(
    state: &mut CareerState,
    extras: &mut SeasonExtras,
    lines: &[RecordLine<'_>],
) -> Result<(), CareerStateError> {
    let season = usize::from(state.scalars.current_season_showing);
    extras.clear(season);
    if lines.is_empty() {
        return Ok(());
    }
    let row = state.current_season_mut()?;
    let mut ours = Vec::new();
    for &RecordLine { name, code } in lines {
        let bytes = name.as_bytes();
        let mut at = Line::FROM_LAST.into_iter().find(|line| {
            let (held, _) = line.of(row);
            !ours.contains(line) && !held.is_empty() && held == bytes
        });
        if at.is_none() {
            at = Line::FROM_LAST
                .into_iter()
                .find(|line| line.of(row).0.is_empty());
        }
        if at.is_none() && extras.add(season, bytes, code) {
            continue;
        }
        if at.is_none() && code == RESULT_WINNERS {
            let mut best = PAST_WORTH;
            for line in Line::FROM_LAST {
                let (_, held) = line.of(row);
                if ours.contains(&line)
                    || held == RESULT_WINNERS
                    || held == UNDER_WAY
                    || held == NOT_BEGUN
                    || worth(held) >= best
                {
                    continue;
                }
                best = worth(held);
                at = Some(line);
            }
        }
        let Some(at) = at else {
            continue;
        };
        at.set(row, name, code);
        ours.push(at);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::career;
    use openswos_competition::world_playoff::{RESULT_FINALIST, RESULT_SEMI_FINAL};

    /// The season shown.
    const SEASON: usize = 1;

    /// A competition's code: the club out of one under way.
    const OUT: i8 = UNDER_WAY;

    /// A career showing season 1, its record's lines `names` (the league's, then three) and
    /// their codes.
    fn state(names: [&str; 4], codes: [i8; 4]) -> CareerState {
        let mut state = career();
        state.seasons = vec![SeasonInformation::default(); 2].into();
        state.scalars.current_season_showing = 1;
        let row = &mut state.seasons[SEASON];
        [row.league, row.cup_1, row.cup_2, row.cup_3] = names.map(SaveString::from);
        [
            row.comp_1_result,
            row.comp_2_result,
            row.comp_3_result,
            row.comp_4_result,
        ] = codes;
        state
    }

    /// The season shown's lines and codes.
    fn written(state: &CareerState) -> ([&str; 4], [i8; 4]) {
        let row = &state.seasons[SEASON];
        fn name(line: &SaveString) -> &str {
            std::str::from_utf8(line.as_bytes()).expect("text")
        }
        (
            [
                name(&row.league),
                name(&row.cup_1),
                name(&row.cup_2),
                name(&row.cup_3),
            ],
            [
                row.comp_1_result,
                row.comp_2_result,
                row.comp_3_result,
                row.comp_4_result,
            ],
        )
    }

    /// A line `name` of `code`.
    fn line(name: &str, code: i8) -> RecordLine<'_> {
        RecordLine { name, code }
    }

    #[test]
    fn a_lines_worth_is_its_round_then_its_rank() {
        assert_eq!(worth(RESULT_KNOCKED_OUT), 0);
        assert_eq!(worth(RESULT_KNOCKED_OUT - 3), 3);
        assert_eq!(worth(NOT_BEGUN), RANKED_FIRST);
        assert_eq!(worth(RESULT_FINALIST), RANKED_FIRST + 6);
        assert_eq!(worth(2), RANKED_FIRST + 7);
        assert_eq!(worth(RESULT_WINNERS), OTHER_WORTH);
        assert_eq!(worth(0), OTHER_WORTH);
    }

    #[test]
    fn a_line_takes_its_own_then_the_last_free() {
        let mut state = state(["LEAGUE", "CUP", "", "MLS CUP"], [3, 1, 0, -101]);
        let mut extras = SeasonExtras::default();
        write_record_lines(
            &mut state,
            &mut extras,
            &[
                line("MLS CUP", RESULT_WINNERS),
                line("APERTURA", RESULT_FINALIST),
            ],
        )
        .expect("written");
        assert_eq!(
            written(&state),
            (
                ["LEAGUE", "CUP", "APERTURA", "MLS CUP"],
                [3, 1, RESULT_FINALIST, RESULT_WINNERS]
            )
        );
        // Written again: each its own line, not one taken twice.
        write_record_lines(
            &mut state,
            &mut extras,
            &[line("MLS CUP", RESULT_WINNERS), line("MLS CUP", 2)],
        )
        .expect("written");
        assert_eq!(
            written(&state),
            (
                ["LEAGUE", "CUP", "APERTURA", "MLS CUP"],
                [3, 1, RESULT_FINALIST, RESULT_WINNERS]
            ),
            "the second with no free line: an extra line"
        );
        assert_eq!(extras.count(SEASON), 1);
        assert_eq!(extras.get(SEASON, 0).map(|line| line.code), Some(2));
    }

    #[test]
    fn a_full_record_takes_extra_lines_then_a_title_the_least_worth() {
        let mut state = state(
            ["LEAGUE", "CUP", "EUROPE", "SUPER"],
            [
                3,
                RESULT_SEMI_FINAL,
                RESULT_KNOCKED_OUT - 2,
                RESULT_FINALIST,
            ],
        );
        let mut extras = SeasonExtras::default();
        write_record_lines(
            &mut state,
            &mut extras,
            &[
                line("ONE", RESULT_FINALIST),
                line("TWO", RESULT_FINALIST),
                line("LOST", RESULT_SEMI_FINAL),
                line("WON", RESULT_WINNERS),
            ],
        )
        .expect("written");
        assert_eq!(extras.count(SEASON), 2);
        assert_eq!(
            written(&state),
            (
                ["LEAGUE", "CUP", "WON", "SUPER"],
                [3, RESULT_SEMI_FINAL, RESULT_WINNERS, RESULT_FINALIST]
            ),
            "a lost line left out, the title over the round's"
        );
    }

    #[test]
    fn a_title_never_takes_a_line_won_or_under_way() {
        let mut state = state(
            ["LEAGUE", "CUP", "EUROPE", "SUPER"],
            [3, RESULT_WINNERS, OUT, NOT_BEGUN],
        );
        let mut extras = SeasonExtras::default();
        assert!(extras.add(SEASON, b"KEPT", 1));
        assert!(extras.freeze(SEASON, b"FROZEN", 1));
        write_record_lines(
            &mut state,
            &mut extras,
            &[line("A", RESULT_WINNERS), line("B", RESULT_WINNERS)],
        )
        .expect("written");
        assert_eq!(
            written(&state),
            (
                ["LEAGUE", "CUP", "EUROPE", "SUPER"],
                [3, RESULT_WINNERS, OUT, NOT_BEGUN]
            )
        );
        assert_eq!(
            extras.count(SEASON),
            2,
            "the cleared line taken again, the frozen kept"
        );
        assert_eq!(
            extras.get(SEASON, 0).map(|line| line.name.clone()),
            Some(b"A".to_vec())
        );
    }

    #[test]
    fn the_extra_lines_are_cleared_even_with_no_line() {
        let mut state = state(["LEAGUE", "", "", ""], [3, 0, 0, 0]);
        let mut extras = SeasonExtras::default();
        assert!(extras.add(SEASON, b"OLD", 1));
        write_record_lines(&mut state, &mut extras, &[]).expect("nothing to write");
        assert_eq!(extras.count(SEASON), 0);
        state.scalars.current_season_showing = 9;
        assert_eq!(write_record_lines(&mut state, &mut extras, &[]), Ok(()));
        assert!(write_record_lines(&mut state, &mut extras, &[line("A", 1)]).is_err());
    }
}
