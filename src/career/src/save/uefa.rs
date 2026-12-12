//! A career save's UEFA sections (docs/PLAN.md M8 #6k3c; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`'s and `SaveJson_LoadCareer`'s `uefa_coef`, `uefa_qualifying`): the
//! world's UEFA coefficients and its qualifying rounds' bracket, to and from the save's model.
//! Each is loaded over a new career's (upstream's `UefaCoef_Reset`), its lists as far as they
//! reach within their storage. The previous rounds', finals' and qualifying lists' numbers a
//! save leaves out are 0 (upstream reads them from its stack).

use openswos_career_save_resource::{UefaCoef, UefaQualifying as SavedQualifying};

use super::{LoadError, flag};
use openswos_competition::uefa_access::{BRACKET_TIES, Cup, QualifyingState, Round, Tie};
use openswos_competition::uefa_coef::{CLUBS, ClubCoef, Coefficients, KNOCKOUT_CLUBS, SEASONS};

/// The coefficients `coefficients` as the save's `uefa_coef`; none before their first use.
#[must_use]
pub fn uefa_coef(coefficients: &Coefficients) -> Option<UefaCoef> {
    (coefficients.init != 0).then(|| UefaCoef {
        ring: coefficients.ring,
        season_closed: coefficients.done,
        association_clubs: coefficients.teams.to_vec(),
        association_points: coefficients.points.to_vec(),
        association_seasons: coefficients.seasons.to_vec(),
        clubs: coefficients
            .clubs
            .iter()
            .take(CLUBS)
            .map(|club| {
                let [first, second, third, fourth, fifth] = club.seasons;
                [club.team, club.points, first, second, third, fourth, fifth]
            })
            .collect(),
        previous_counts: coefficients.previous_counts.to_vec(),
        previous: coefficients.previous.to_vec(),
        finals: coefficients.finals.to_vec(),
        phase_ended: coefficients.phase_ended.to_vec(),
    })
}

/// The coefficients of the save's `uefa_coef` (none: made from the seeds at their first use):
/// made, the ring's season within the ring, the first [`CLUBS`] clubs, each cup's previous
/// round's count at most [`KNOCKOUT_CLUBS`].
#[must_use]
pub fn load_uefa_coef(saved: Option<&UefaCoef>) -> Coefficients {
    let mut coefficients = Coefficients::new();
    let Some(saved) = saved else {
        return coefficients;
    };
    coefficients.init = 1;
    coefficients.ring = saved.ring % ring_seasons();
    coefficients.done = saved.season_closed;
    prefix(&mut coefficients.teams, &saved.association_clubs);
    prefix(&mut coefficients.points, &saved.association_points);
    prefix(&mut coefficients.seasons, &saved.association_seasons);
    coefficients.clubs = saved
        .clubs
        .iter()
        .take(CLUBS)
        .map(
            |&[team, points, first, second, third, fourth, fifth]| ClubCoef {
                team,
                points,
                seasons: [first, second, third, fourth, fifth],
            },
        )
        .collect();
    prefix(&mut coefficients.previous_counts, &saved.previous_counts);
    let most = u8::try_from(KNOCKOUT_CLUBS).expect("16");
    for count in &mut coefficients.previous_counts {
        *count = (*count).min(most);
    }
    prefix(&mut coefficients.previous, &saved.previous);
    prefix(&mut coefficients.finals, &saved.finals);
    prefix(&mut coefficients.phase_ended, &saved.phase_ended);
    coefficients
}

/// The qualifying rounds' state `state` as the save's `uefa_qualifying`; none before the
/// coefficients' first use, and while it has neither its mark nor a tie.
#[must_use]
pub fn uefa_qualifying(
    coefficients: &Coefficients,
    state: &QualifyingState,
) -> Option<SavedQualifying> {
    (coefficients.init != 0 && (!state.bracket.is_empty() || state.mark != 0)).then(|| {
        SavedQualifying {
            mark: state.mark,
            manager_club: state.manager,
            stand_in: state.stand_in,
            stand_in_cup: cup_byte(state.stand_in_cup),
            ties_played: state.ties_played,
            results: state.results,
            list_counts: state.list_counts.to_vec(),
            lists: state.lists.to_vec(),
            bracket: state
                .bracket
                .iter()
                .take(BRACKET_TIES)
                .map(|tie| {
                    [
                        u16::try_from(tie.round.index()).expect("a round"),
                        u16::from(tie.first_through),
                        tie.first,
                        tie.second,
                    ]
                })
                .collect(),
        }
    })
}

/// The qualifying rounds' state of the save's `uefa_qualifying` (none: none yet): the first
/// [`BRACKET_TIES`] ties.
///
/// # Errors
///
/// [`LoadError::Code`] for a stand-in's list of no cup, a tie's round of none, a tie's
/// "went through" neither 0 nor 1.
pub fn load_uefa_qualifying(saved: Option<&SavedQualifying>) -> Result<QualifyingState, LoadError> {
    let mut state = QualifyingState::default();
    let Some(saved) = saved else {
        return Ok(state);
    };
    state.mark = saved.mark;
    state.manager = saved.manager_club;
    state.stand_in = saved.stand_in;
    state.stand_in_cup = Cup::try_from(saved.stand_in_cup).map_err(|_| LoadError::Code {
        what: "uefa_qualifying.stand_in_cup",
        code: saved.stand_in_cup,
    })?;
    state.ties_played = saved.ties_played;
    state.results = saved.results;
    prefix(&mut state.list_counts, &saved.list_counts);
    prefix(&mut state.lists, &saved.lists);
    state.bracket = saved
        .bracket
        .iter()
        .take(BRACKET_TIES)
        .map(|&[round, through, first, second]| {
            // Faithful to the original: the round and the flag each a byte.
            let round = low_byte(round);
            Ok::<_, LoadError>(Tie {
                round: Round::try_from(round).map_err(|_| LoadError::Code {
                    what: "uefa_qualifying.bracket's round",
                    code: round,
                })?,
                first_through: flag(low_byte(through), "uefa_qualifying.bracket's went through")?,
                first,
                second,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(state)
}

/// `cup`'s byte (its index).
fn cup_byte(cup: Cup) -> u8 {
    u8::try_from(cup.index()).expect("3 cups")
}

/// [`SEASONS`] as the ring's byte.
fn ring_seasons() -> u8 {
    u8::try_from(SEASONS).expect("5")
}

/// `word`'s low byte (upstream's `(uint8_t)` of a word).
fn low_byte(word: u16) -> u8 {
    let [low, _] = word.to_le_bytes();
    low
}

/// `storage` from `saved`, as far as either reaches.
fn prefix<T: Copy>(storage: &mut [T], saved: &[T]) {
    for (value, &held) in storage.iter_mut().zip(saved) {
        *value = held;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_competition::uefa_access::{CUPS, LEAGUE_PHASE_CLUBS, MARK};
    use openswos_competition::uefa_coef::{ASSOCIATIONS, CUPS as COEF_CUPS, FINALISTS};

    /// Coefficients made, a club and a cup's final kept.
    fn coefficients() -> Coefficients {
        let mut coefficients = Coefficients::new();
        coefficients.init = 1;
        coefficients.ring = 3;
        coefficients.teams[ASSOCIATIONS - 1] = 4;
        coefficients.seasons[SEASONS - 1][7] = 12_500;
        coefficients.clubs = vec![ClubCoef {
            team: 575,
            points: 10,
            seasons: [1, 2, 3, 4, 5],
        }];
        coefficients.previous_counts[1] = 2;
        coefficients.finals[COEF_CUPS - 1] = [9, 8];
        coefficients
    }

    /// A state of a tie played.
    fn qualifying() -> QualifyingState {
        let mut lists = [[0; LEAGUE_PHASE_CLUBS]; CUPS];
        lists[CUPS - 1][LEAGUE_PHASE_CLUBS - 1] = 6;
        QualifyingState {
            mark: MARK,
            stand_in_cup: Cup::Conference,
            bracket: vec![Tie {
                round: Round::ElQ2,
                first_through: true,
                first: 5123,
                second: 7000,
            }],
            lists,
            ..QualifyingState::default()
        }
    }

    #[test]
    fn the_coefficients_round_trip_once_made() {
        assert_eq!(uefa_coef(&Coefficients::new()), None);
        let coefficients = coefficients();
        let saved = uefa_coef(&coefficients).expect("made");
        assert_eq!(saved.clubs, vec![[575, 10, 1, 2, 3, 4, 5]]);
        assert_eq!(saved.association_seasons.len(), SEASONS);
        assert_eq!(load_uefa_coef(Some(&saved)), coefficients);
        assert_eq!(load_uefa_coef(None), Coefficients::new());
    }

    #[test]
    fn the_coefficients_keep_what_their_storage_holds() {
        let saved = UefaCoef {
            ring: 7,
            season_closed: 1,
            association_clubs: vec![2; ASSOCIATIONS + 1],
            association_points: vec![3],
            association_seasons: vec![[4; ASSOCIATIONS]; SEASONS + 1],
            clubs: vec![[1, 2, 3, 4, 5, 6, 7]; CLUBS + 1],
            previous_counts: vec![40, 3],
            previous: vec![[5; KNOCKOUT_CLUBS]],
            finals: vec![[6; FINALISTS]; COEF_CUPS + 1],
            phase_ended: Vec::new(),
        };
        let coefficients = load_uefa_coef(Some(&saved));
        assert_eq!(coefficients.ring, 2);
        assert_eq!(coefficients.points[..2], [3, 0]);
        assert_eq!(coefficients.clubs.len(), CLUBS);
        assert_eq!(coefficients.previous_counts, [16, 3, 0]);
        assert_eq!(coefficients.previous[1], [0; KNOCKOUT_CLUBS]);
        assert_eq!(coefficients.finals, [[6; FINALISTS]; COEF_CUPS]);
    }

    #[test]
    fn the_qualifying_state_round_trips_with_a_tie_or_its_mark() {
        let made = coefficients();
        let state = qualifying();
        assert_eq!(uefa_qualifying(&Coefficients::new(), &state), None);
        assert_eq!(uefa_qualifying(&made, &QualifyingState::default()), None);
        let saved = uefa_qualifying(&made, &state).expect("a tie");
        assert_eq!(saved.bracket, vec![[12, 1, 5123, 7000]]);
        assert_eq!(saved.stand_in_cup, 2);
        assert_eq!(load_uefa_qualifying(Some(&saved)).ok(), Some(state));
        assert_eq!(
            load_uefa_qualifying(None).ok(),
            Some(QualifyingState::default())
        );
    }

    #[test]
    fn a_qualifying_state_of_no_code_is_refused() {
        let saved = uefa_qualifying(&coefficients(), &qualifying()).expect("a tie");
        let mut cup = saved.clone();
        cup.stand_in_cup = 3;
        assert!(matches!(
            load_uefa_qualifying(Some(&cup)),
            Err(LoadError::Code { code: 3, .. })
        ));
        let mut round = saved.clone();
        round.bracket[0][0] = 0x0116;
        assert!(matches!(
            load_uefa_qualifying(Some(&round)),
            Err(LoadError::Code { code: 0x16, .. })
        ));
        let mut through = saved;
        through.bracket[0][1] = 2;
        assert!(matches!(
            load_uefa_qualifying(Some(&through)),
            Err(LoadError::Code { code: 2, .. })
        ));
    }
}
