//! The season's review and the chairman's opinion (docs/PLAN.md M7 #8a; upstream
//! src/career_season.c `Career_UpdateLastNationalityCall`, `SeasonFinished_ComputeSeasonReview`
//! and its helpers, `ShowSeasonOpinion`, `ShowChairmanOpinionAboutTheSeason`): the national team
//! that may call the manager; how the club's season went in each competition it played (its place
//! against its rank by price, in categories from excellent to terrible), weighted by the
//! competitions' classes; what the chairman says of it.

use thiserror::Error;

use openswos_career_params_json_resource::{SignedKnob, UnsignedKnob};
use openswos_common::TeamFileNumber;
use openswos_math::PERCENT;

use super::chairman::ChairmanMessage;
use super::national::{NationalTeam, of_club_file, of_nationality};
use super::params::CareerParams;
use super::state::CareerState;
use super::trophies::{Class, Played};
use openswos_competition::league::split::Split;
use openswos_competition::league::split::zones::in_zones;
use openswos_competition::place::{PlaceError, Searched, Zones, dearer_teams, find_team};
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_competition::value::Prices;
use openswos_world::TeamNumbering;

/// None (no national call, `0xFFFF`; no nationality, `0xFF`).
const NONE: u16 = u16::MAX;

/// See [`NONE`].
const NO_NATIONALITY: u8 = 0xFF;

/// The review's lead thresholds, in percent of the teams: good, average, poor, terrible.
const LEADS: (i16, i16, i16, i16) = (30, 10, -10, -30);

/// The worst category (terrible).
const WORST: u16 = 4;

/// The places, in percent of the teams, a category is raised within and lowered from.
const PERCENTILES: (u16, u16) = (25, 75);

/// Each class's weight: the World Cup's, a continental cup's, a World Cup qualifier's, another's
/// (a friendly, a tour or the invitation weigh 1, their category not counted).
const WEIGHTS: (u16, u16, u16, u16) = (8, 6, 4, 3);

/// See [`WEIGHTS`].
const LIGHT: u16 = 1;

/// The review's improvement a continental cup won gives.
const CONTINENTAL_BONUS: u16 = 2;

/// The opinion's stage titles' bonus each (`2 * titles`).
const TITLE_BONUS: i16 = 2;

/// The places in a competition a top finish is (`< 2`).
const TOP: u16 = 2;

/// Why the season cannot be reviewed as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ReviewError {
    /// A slot's bytes not a slot's.
    #[error("a slot of {0} bytes")]
    Slot(usize),
    /// A competition of no teams (upstream divides by them).
    #[error("a competition of no teams")]
    Teams,
    /// A team's place or its dearer teams.
    #[error(transparent)]
    Place(#[from] PlaceError),
}

/// The national team that may call the manager (`Career_UpdateLastNationalityCall`): his
/// nationality's (`_plNationality`), else (but for a national team's manager) his club's file
/// country's clubs'; none when it is his club. Kept as the last call.
pub fn update_nationality_call(
    state: &mut CareerState,
    (teams, numbering): (&[NationalTeam], &TeamNumbering),
) -> u16 {
    let scalars = &state.scalars;
    let nationality = scalars.pl_nationality;
    // Faithful to the original: a national team numbered 0xFFFF is taken for none.
    let by_nationality = (nationality != NO_NATIONALITY)
        .then(|| of_nationality(teams, nationality))
        .flatten()
        .filter(|&team| team != NONE);
    let call = match by_nationality {
        Some(team) => team,
        None if scalars.is_national_selector != 0 => NONE,
        None => {
            let [country, _] = scalars.sel_team_number.to_be_bytes();
            let file = numbering.file_country(TeamFileNumber(country));
            of_club_file(teams, file.0).unwrap_or(NONE)
        }
    };
    let call = if call == scalars.sel_team_number {
        NONE
    } else {
        call
    };
    state.scalars.last_nationality_call = call;
    call
}

/// The slot image of `bytes`.
fn slot(bytes: &[u8]) -> Result<SlotBuffer, ReviewError> {
    let image: &[u8; SLOT_LEN] = bytes
        .try_into()
        .map_err(|_| ReviewError::Slot(bytes.len()))?;
    Ok(SlotBuffer::from_image(image))
}

/// The club's place in `slot` (`FindTeamInDIY`, ranked by price when `ranked`), in a signed
/// word.
fn place_in(
    state: &CareerState,
    slot: &SlotBuffer,
    (zones, ranked): (Zones<'_>, bool),
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<i16, ReviewError> {
    let scalars = &state.scalars;
    let selector = scalars.is_national_selector != 0;
    let found = find_team(
        Searched::Slot(slot),
        scalars.sel_team_number,
        (selector, ranked),
        Some(zones),
        prices,
    )?;
    Ok(found.place.cast_signed())
}

/// The club's lead in `slot` from `place` (its rank by price, `GetMoreExpensiveTeamsCount`,
/// less its place, in percent of the teams, in a signed word) and its place's percentile.
fn lead_of(
    state: &CareerState,
    slot: &SlotBuffer,
    (place, splits): (i16, &[Split]),
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<(i16, u16), ReviewError> {
    let club = state.scalars.sel_team_number;
    let rank = dearer_teams(Searched::Slot(slot), club, Some(splits), prices)?;
    let teams = slot.competition().num_teams();
    if teams == 0 {
        return Err(ReviewError::Teams);
    }
    let lead = i32::from(rank.cast_signed().wrapping_sub(place)) * PERCENT.cast_signed()
        / i32::from(teams);
    let lead = i16::from_le_bytes(lead.to_le_bytes()[..2].try_into().expect("a word"));
    let percentile = place.cast_unsigned().wrapping_mul(PERCENT_WORD) / teams.cast_unsigned();
    Ok((lead, percentile))
}

/// A percent's whole, in a word.
const PERCENT_WORD: u16 = 100;

/// The category of a lead from a place (0 excellent to 4 terrible): none at the top, else by the
/// thresholds.
fn category(place: i16, lead: i16, (ok, good, poor, terrible): (i16, i16, i16, i16)) -> u16 {
    if place == 0 || lead >= ok {
        0
    } else if lead >= good {
        1
    } else if lead > poor {
        2
    } else if lead > terrible {
        3
    } else {
        WORST
    }
}

/// The category of the club's season in `slot` (`computeCategoryForCompetition`): by its lead,
/// raised within the first quarter, lowered from the last three, within 0 to 4.
fn review_category(
    state: &CareerState,
    slot: &SlotBuffer,
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<Option<u16>, ReviewError> {
    let splits = zones.splits;
    let place = place_in(state, slot, (zones, true), prices)?;
    if place < 0 {
        return Ok(None);
    }
    let (lead, percentile) = lead_of(state, slot, (place, splits), prices)?;
    let mut category = category(place, lead, LEADS);
    let (top, bottom) = PERCENTILES;
    if percentile <= top && category != 0 {
        category -= 1;
    }
    if percentile >= bottom && category != WORST {
        category += 1;
    }
    Ok(Some(category))
}

/// A class's weight and its category's (`SeasonReview_AdjustWeightsForCompetition`).
fn weighted(class: Class, category: u16) -> (u16, u16) {
    let (world_cup, continental, qualifier, other) = WEIGHTS;
    let weight = match class {
        Class::WorldCup => world_cup,
        Class::Friendly | Class::Invitation | Class::Tour => return (LIGHT, category),
        Class::ContinentalCup => continental,
        Class::WorldCupQualifier(_) => qualifier,
        Class::ChampionshipQualifier(_) | Class::Other => other,
    };
    (weight, category.wrapping_mul(weight))
}

/// The season's review (`SeasonFinished_ComputeSeasonReview`): the club's categories in its
/// primary slot (by the current competition's class) and, in play, its secondary (by its class),
/// weighted, their rounded average (0 without any); the World Cup won the best, a continental cup
/// won two better; none below 0. Kept as the season's review.
///
/// # Errors
///
/// A [`ReviewError`]; the state is left.
pub fn season_review(
    state: &mut CareerState,
    played: &Played,
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<u16, ReviewError> {
    let Zones {
        splits,
        state: split,
    } = zones;
    let scalars = &state.scalars;
    let mut slots = vec![(slot(&scalars.primary_competition_context)?, played.current)];
    if let Some(class) = played.secondary {
        slots.push((slot(&scalars.competition_context)?, class));
    }
    let (mut weights, mut score): (u16, u16) = (0, 0);
    for (slot, class) in &slots {
        let zones = Zones {
            splits,
            state: &mut *split,
        };
        if let Some(category) = review_category(state, slot, zones, prices)? {
            let (weight, weighted) = weighted(*class, category);
            weights = weights.wrapping_add(weight);
            score = score.wrapping_add(weighted);
        }
    }
    let mut review = if weights == 0 {
        0
    } else {
        let rounded = score.wrapping_add(weights >> 1);
        let widened = i32::from(rounded.cast_signed()).cast_unsigned();
        u16::from_le_bytes(
            (widened / u32::from(weights)).to_le_bytes()[..2]
                .try_into()
                .expect("a word"),
        )
    };
    let scalars = &state.scalars;
    if scalars.won_world_cup != 0 {
        review = 0;
    } else if scalars.won_continental_cup != 0 {
        review = review.wrapping_sub(CONTINENTAL_BONUS);
    }
    if review.cast_signed() < 0 {
        review = 0;
    }
    state.scalars.season_review = review;
    Ok(review)
}

/// What the chairman says of a national team's season by its review (`ShowSeasonOpinion`).
#[must_use]
pub(crate) fn season_opinion(review: u16) -> ChairmanMessage {
    match review {
        0 => ChairmanMessage::ExcellentJobThisSeason,
        1 => ChairmanMessage::GoodSeason,
        2 => ChairmanMessage::UpAndDownSeason,
        3 => ChairmanMessage::NotAVeryGoodSeason,
        _ => ChairmanMessage::VeryDisappointingSeason,
    }
}

/// What the chairman says of the season (`ShowChairmanOpinionAboutTheSeason`): a national team's
/// manager's by his review; else the club's category in its primary slot by the params' leads,
/// lowered within the params' first places and raised from their last (unguarded), the params'
/// bonus for each top-two finish of the secondary, tertiary and European cups' slots in play, two
/// for each stage title of a league in zones (`stage_titles`: `WorldPlayoff_StageWins`, the
/// world's); none below 0.
///
/// # Errors
///
/// A [`ReviewError`].
pub fn chairman_opinion(
    state: &CareerState,
    (params, played, stage_titles): (&CareerParams, &Played, i16),
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<ChairmanMessage, ReviewError> {
    let scalars = &state.scalars;
    if scalars.is_national_selector != 0 {
        return Ok(season_opinion(scalars.season_review));
    }
    let Zones {
        splits,
        state: split,
    } = zones;
    let primary = slot(&scalars.primary_competition_context)?;
    let signed = |knob| params.signed(knob);
    let leads = (
        signed(SignedKnob::BoardRatioOk),
        signed(SignedKnob::BoardRatioGood),
        signed(SignedKnob::BoardRatioPoor),
        signed(SignedKnob::BoardRatioTerrible),
    );
    let zone = Zones {
        splits,
        state: &mut *split,
    };
    let place = place_in(state, &primary, (zone, false), prices)?;
    let (lead, percentile) = lead_of(state, &primary, (place, splits), prices)?;
    let mut verdict = category(place, lead, leads).cast_signed();
    let unsigned = |knob| params.unsigned(knob);
    if percentile <= unsigned(UnsignedKnob::BoardPercentileLow) {
        verdict -= 1;
    }
    if percentile >= unsigned(UnsignedKnob::BoardPercentileHigh) {
        verdict += 1;
    }
    let others = [
        (
            played.secondary.is_some(),
            &scalars.competition_context,
            UnsignedKnob::BoardSecondaryTop2Bonus,
        ),
        (
            played.tertiary.is_some(),
            &scalars.tertiary_competition_context,
            UnsignedKnob::BoardTertiaryTop2Bonus,
        ),
        (
            played.european.is_some(),
            &scalars.euro_cups_competition_context,
            UnsignedKnob::BoardEuroTop2Bonus,
        ),
    ];
    for (in_play, bytes, bonus) in others {
        if !in_play {
            continue;
        }
        let other = slot(bytes)?;
        let zone = Zones {
            splits,
            state: &mut *split,
        };
        let club = scalars.sel_team_number;
        let found = find_team(
            Searched::Slot(&other),
            club,
            (false, false),
            Some(zone),
            prices,
        )?;
        if found.place < TOP {
            verdict = verdict.wrapping_sub(unsigned(bonus).cast_signed());
        }
    }
    if in_zones(&primary.competition(), splits) {
        verdict = verdict.wrapping_sub(TITLE_BONUS.wrapping_mul(stage_titles));
    }
    Ok(match verdict.max(0).cast_unsigned() {
        0 => ChairmanMessage::OpinionExcellent,
        1 => ChairmanMessage::OpinionGood,
        2 => ChairmanMessage::OpinionAverage,
        3 => ChairmanMessage::OpinionPoor,
        _ => ChairmanMessage::OpinionTerrible,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::{career, numbering};

    /// The world's national teams of the tests: nationality 4's, of the club's file's clubs.
    const TEAMS: [NationalTeam; 2] = [
        NationalTeam {
            team: 0x5004,
            nationality: 4,
            club_file: 0x30,
            skill: 0,
        },
        NationalTeam {
            team: 0x500A,
            nationality: 9,
            club_file: 0x0A,
            skill: 0,
        },
    ];

    #[test]
    fn a_lead_s_category_is_by_its_thresholds_the_top_excellent() {
        assert_eq!(category(0, -100, LEADS), 0, "the top");
        let categories: Vec<u16> = [30, 29, 10, 9, -9, -10, -29, -30]
            .iter()
            .map(|&lead| category(1, lead, LEADS))
            .collect();
        assert_eq!(categories, [0, 1, 1, 2, 2, 3, 3, 4]);
    }

    #[test]
    fn a_class_weighs_its_category_a_friendly_s_not_counted() {
        assert_eq!(weighted(Class::WorldCup, 2), (8, 16));
        assert_eq!(weighted(Class::ContinentalCup, 2), (6, 12));
        assert_eq!(weighted(Class::WorldCupQualifier(2), 2), (4, 8));
        assert_eq!(weighted(Class::ChampionshipQualifier(2), 2), (3, 6));
        assert_eq!(weighted(Class::Other, 2), (3, 6));
        assert_eq!(weighted(Class::Friendly, 2), (1, 2));
    }

    #[test]
    fn a_national_team_s_season_has_its_review_s_word() {
        let words: Vec<u16> = (0..6).map(|review| season_opinion(review).code()).collect();
        assert_eq!(words, [27, 28, 29, 30, 31, 31]);
    }

    #[test]
    fn the_call_is_the_manager_s_nation_s_else_his_club_file_s() {
        let numbering = numbering(false);
        let mut state = career();
        state.scalars.pl_nationality = 4;
        assert_eq!(
            update_nationality_call(&mut state, (&TEAMS, &numbering)),
            0x5004
        );
        state.scalars.pl_nationality = NO_NATIONALITY;
        assert_eq!(
            update_nationality_call(&mut state, (&TEAMS, &numbering)),
            0x500A
        );
        assert_eq!(state.scalars.last_nationality_call, 0x500A);
        state.scalars.is_national_selector = 1;
        assert_eq!(
            update_nationality_call(&mut state, (&TEAMS, &numbering)),
            NONE
        );
        state.scalars.is_national_selector = 0;
        state.scalars.sel_team_number = 0x500A;
        assert_eq!(
            update_nationality_call(&mut state, (&TEAMS, &numbering)),
            NONE,
            "his own club"
        );
    }
}
