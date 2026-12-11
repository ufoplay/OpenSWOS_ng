//! A career save's continental cups' sections (docs/PLAN.md M8 #6k3b; upstream
//! src/save_format_json.c `SaveJson_WriteCareer`'s and `SaveJson_LoadCareer`'s `conti_holders`,
//! `conti_edition`): the other confederations' cups' holders and the edition under way, with
//! the cup whose main round is in the European cups' slot, to and from the save's model. Written
//! together once either is valid; loaded over a new career's (upstream's `Conti_Reset`), the
//! lists as far as they reach within their storage, each number cut to its field's width.

use openswos_career_save_resource::{ContiEdition, ContiHolders};

use crate::career::conti_season::ContiSeason;
use crate::competition::conti::{
    EDITION_ENTRANTS, EDITION_MARK, EditionEntrant, EditionResult, HOLDERS_MARK, RESULTS, SeenClub,
};

/// The continental season `season`'s cups' holders and edition as the save's `conti_holders`
/// and `conti_edition`; none while neither holds its mark.
#[must_use]
pub fn conti(season: &ContiSeason) -> Option<(ContiHolders, ContiEdition)> {
    let holders = &season.conti.holders;
    let edition = &season.conti.edition;
    (holders.mark == HOLDERS_MARK || edition.mark == EDITION_MARK).then(|| {
        (
            ContiHolders {
                mark: holders.mark,
                season: holders.season,
                holders: holders
                    .hold
                    .iter()
                    .map(|club| {
                        [
                            u32::from(club.id),
                            u32::from(club.association),
                            club.strength,
                            club.points,
                        ]
                    })
                    .collect(),
            },
            ContiEdition {
                mark: edition.mark,
                seed: edition.seed,
                manager_club: edition.manager,
                results_count: edition.results_count,
                main_cup: season.main_cup,
                flags: Some(edition.rules),
                entrants: edition
                    .entrants
                    .iter()
                    .take(EDITION_ENTRANTS)
                    .map(|entrant| {
                        [
                            entrant.id,
                            u16::from(entrant.place.byte()),
                            entrant.strength_word(),
                        ]
                    })
                    .collect(),
                results: edition
                    .results
                    .iter()
                    .map(|result| {
                        [
                            u16::from(result.cup),
                            u16::from(result.round),
                            u16::from(result.value),
                        ]
                    })
                    .collect(),
            },
        )
    })
}

/// The continental season of the save's `conti_holders` and `conti_edition` (each none: a new
/// career's): the holders of the first cups, the edition's first [`EDITION_ENTRANTS`] entrants
/// and [`RESULTS`] results, its results' count at most theirs, its flags 0 in a save before them.
#[must_use]
pub fn load_conti(holders: Option<&ContiHolders>, edition: Option<&ContiEdition>) -> ContiSeason {
    let mut season = ContiSeason::new();
    if let Some(saved) = holders {
        let kept = &mut season.conti.holders;
        kept.mark = saved.mark;
        kept.season = saved.season;
        for (club, &[id, association, strength, points]) in kept.hold.iter_mut().zip(&saved.holders)
        {
            // Faithful to the original: each number cut to its field's width.
            let [id_low, id_high, ..] = id.to_le_bytes();
            let [association, ..] = association.to_le_bytes();
            *club = SeenClub {
                id: u16::from_le_bytes([id_low, id_high]),
                association,
                strength,
                points,
            };
        }
    }
    if let Some(saved) = edition {
        let kept = &mut season.conti.edition;
        kept.mark = saved.mark;
        kept.seed = saved.seed;
        kept.manager = saved.manager_club;
        kept.results_count = saved.results_count.min(results_count());
        kept.rules = saved.flags.unwrap_or(0);
        season.main_cup = saved.main_cup;
        kept.entrants = saved
            .entrants
            .iter()
            .take(EDITION_ENTRANTS)
            .map(|&[id, place, word]| EditionEntrant::of_words(id, low_byte(place), word))
            .collect();
        for (result, &[cup, round, value]) in kept.results.iter_mut().zip(&saved.results) {
            *result = EditionResult {
                cup: low_byte(cup),
                round: low_byte(round),
                value: low_byte(value),
            };
        }
    }
    season
}

/// [`RESULTS`] as the results' count's byte.
fn results_count() -> u8 {
    u8::try_from(RESULTS).expect("16")
}

/// `word`'s low byte (upstream's `(u8)` of a word).
fn low_byte(word: u16) -> u8 {
    let [low, _] = word.to_le_bytes();
    low
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::competition::conti::EntrantPlace;
    use crate::world::continental_cups::CUPS;

    /// A season with its holders and an edition under way.
    fn season() -> ContiSeason {
        let mut season = ContiSeason::new();
        season.conti.holders.mark = HOLDERS_MARK;
        season.conti.holders.season = 3;
        season.conti.holders.hold[CUPS - 1] = SeenClub {
            id: 0x0102,
            association: 7,
            strength: 70_000,
            points: 12,
        };
        season.conti.edition.mark = EDITION_MARK;
        season.conti.edition.seed = 0xDEAD_BEEF;
        season.conti.edition.manager = 0x0305;
        season.conti.edition.results_count = 2;
        season.conti.edition.rules = 6;
        season.conti.edition.results[1] = EditionResult {
            cup: 1,
            round: 2,
            value: 1,
        };
        season.conti.edition.entrants = vec![EditionEntrant {
            id: 0x0405,
            place: EntrantPlace::Reserve,
            strength: 0x0123,
            slot: 2,
        }];
        season.main_cup = 4;
        season
    }

    #[test]
    fn the_cups_round_trip_once_either_holds_its_mark() {
        assert_eq!(conti(&ContiSeason::new()), None);
        let season = season();
        let (holders, edition) = conti(&season).expect("marked");
        assert_eq!(holders.holders.len(), CUPS);
        assert_eq!(holders.holders[CUPS - 1], [0x0102, 7, 70_000, 12]);
        assert_eq!(edition.entrants, vec![[0x0405, 0xFF, 0x2123]]);
        assert_eq!(edition.results.len(), RESULTS);
        assert_eq!(edition.flags, Some(6));
        assert_eq!(load_conti(Some(&holders), Some(&edition)), season);
        let mut edition_only = ContiSeason::new();
        edition_only.conti.edition.mark = EDITION_MARK;
        assert!(conti(&edition_only).is_some());
        assert_eq!(load_conti(None, None), ContiSeason::new());
    }

    #[test]
    fn the_cups_keep_what_their_storage_holds() {
        let holders = ContiHolders {
            mark: 1,
            season: 2,
            holders: vec![[0x1_0102, 0x1FF, 3, 4]; CUPS + 1],
        };
        let edition = ContiEdition {
            mark: 1,
            seed: 2,
            manager_club: 3,
            results_count: 40,
            main_cup: 5,
            flags: None,
            entrants: vec![[1, 0x112, 0xF00F]; EDITION_ENTRANTS + 1],
            results: vec![[0x101, 2, 3]; RESULTS + 1],
        };
        let season = load_conti(Some(&holders), Some(&edition));
        let kept = &season.conti;
        assert_eq!(kept.holders.hold[CUPS - 1].id, 0x0102);
        assert_eq!(kept.holders.hold[0].association, 0xFF);
        assert_eq!(kept.edition.results_count, 16);
        assert_eq!(kept.edition.rules, 0);
        assert_eq!(kept.edition.entrants.len(), EDITION_ENTRANTS);
        assert_eq!(
            kept.edition.entrants[0],
            EditionEntrant {
                id: 1,
                place: EntrantPlace::Round { cup: 1, round: 2 },
                strength: 0x00F,
                slot: 0xF,
            }
        );
        assert_eq!(kept.edition.results[RESULTS - 1].cup, 1);
        assert_eq!(season.main_cup, 5);
    }
}
