//! The chairman (docs/PLAN.md M7 #3c; upstream src/career_status.c
//! `MaybeSackManagerAfterSeasonReview`, `UpdateCareerChairmanWarningsAfterMatch`,
//! `setOverdraftWarningCooldown`, `setPerformanceWarningCooldown`): a contract not renewed after a
//! poor season's review, by chance; after a match, the warnings over the league position and the
//! overdraft, each on its cooldown, each escalating to the sack. Each returns the message the
//! chairman gives (`_currentMessage`), which the view shows (`ShowChairmanMessage`).

use thiserror::Error;

use openswos_rng::Rng;

use super::finances::clear_overdraft_if_recovered;
use super::job_offers::generate::TestNationalJob;
use super::state::CareerState;
use openswos_competition::place::{PlaceError, Searched, Zones, find_team};
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_competition::value::Prices;

/// A message of the chairman's (`_currentMessage`, the chairman's messages' codes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChairmanMessage {
    /// No further player sales this season (4).
    NoFurtherSales,
    /// The bank balance is overdrawn (5).
    BankBalanceOverdraft,
    /// The overdraft's last warning (6).
    OverdraftLastWarning,
    /// Clear the overdraft immediately (7).
    ClearOverdraftImmediately,
    /// Sacked for the overdraft (8).
    YoureSacked,
    /// Improve the league position (9).
    ImproveLeaguePosition,
    /// Improve the league position soon (10).
    ImproveLeaguePositionSoon,
    /// Three more matches (11).
    ThreeMoreMatches,
    /// Sacked for the league position (12).
    YoureSackedForPosition,
    /// The chairman's opinion of the club's season: excellent (13), good (14), average (15),
    /// poor (16), terrible (17).
    OpinionExcellent,
    /// See [`Self::OpinionExcellent`].
    OpinionGood,
    /// See [`Self::OpinionExcellent`].
    OpinionAverage,
    /// See [`Self::OpinionExcellent`].
    OpinionPoor,
    /// See [`Self::OpinionExcellent`].
    OpinionTerrible,
    /// A trialist left the club (24).
    TrialPlayerLeft,
    /// A reserve left the club (25).
    ReservePlayerLeft,
    /// A player joined the club on trial (26).
    PlayerJoinedOnTrial,
    /// A national team's season: an excellent job (27), a good season (28), up and down (29), not
    /// a very good one (30), a very disappointing one (31).
    ExcellentJobThisSeason,
    /// See [`Self::ExcellentJobThisSeason`].
    GoodSeason,
    /// See [`Self::ExcellentJobThisSeason`].
    UpAndDownSeason,
    /// See [`Self::ExcellentJobThisSeason`].
    NotAVeryGoodSeason,
    /// See [`Self::ExcellentJobThisSeason`].
    VeryDisappointingSeason,
    /// The contract not renewed (38).
    ContractNotRenewed,
    /// Leaving the club for another (18; a national team's 32: `ShowLeavingMessage`).
    Leaving {
        /// To a national team's manager.
        national: bool,
    },
    /// A new club's welcome (19; 33: `ShowGreetingMessage`).
    Greeting {
        /// To a national team's manager.
        national: bool,
    },
    /// A new club's welcome in the career's last season (20; 34: `ShowLastSeasonMessage`).
    LastSeason {
        /// To a national team's manager.
        national: bool,
    },
    /// Another season at the club (21; 35: `ShowWishYouSuccessMessage`).
    WishYouSuccess {
        /// To a national team's manager.
        national: bool,
    },
    /// The career's last season at the club (22; 36: `ShowEnjoyLastSeasonMessage`).
    EnjoyLastSeason {
        /// To a national team's manager.
        national: bool,
    },
    /// The manager retired (23; 37: `ShowRetirementMessage`).
    Retirement {
        /// To a national team's manager.
        national: bool,
    },
}

/// What a season's message's code is past its club's for a national team's manager.
const NATIONAL_MESSAGES: u16 = 14;

impl ChairmanMessage {
    /// Its code (`CHAIRMAN_*`).
    #[must_use]
    pub fn code(self) -> u16 {
        match self {
            Self::NoFurtherSales => 4,
            Self::BankBalanceOverdraft => 5,
            Self::OverdraftLastWarning => 6,
            Self::ClearOverdraftImmediately => 7,
            Self::YoureSacked => 8,
            Self::ImproveLeaguePosition => 9,
            Self::ImproveLeaguePositionSoon => 10,
            Self::ThreeMoreMatches => 11,
            Self::YoureSackedForPosition => 12,
            Self::OpinionExcellent => 13,
            Self::OpinionGood => 14,
            Self::OpinionAverage => 15,
            Self::OpinionPoor => 16,
            Self::OpinionTerrible => 17,
            Self::TrialPlayerLeft => 24,
            Self::ReservePlayerLeft => 25,
            Self::PlayerJoinedOnTrial => 26,
            Self::ExcellentJobThisSeason => 27,
            Self::GoodSeason => 28,
            Self::UpAndDownSeason => 29,
            Self::NotAVeryGoodSeason => 30,
            Self::VeryDisappointingSeason => 31,
            Self::ContractNotRenewed => 38,
            Self::Leaving { national } => season_code(18, national),
            Self::Greeting { national } => season_code(19, national),
            Self::LastSeason { national } => season_code(20, national),
            Self::WishYouSuccess { national } => season_code(21, national),
            Self::EnjoyLastSeason { national } => season_code(22, national),
            Self::Retirement { national } => season_code(23, national),
        }
    }
}

/// A season's message's code: its club's `club`, a national team manager's past it.
fn season_code(club: u16, national: bool) -> u16 {
    if national {
        club + NATIONAL_MESSAGES
    } else {
        club
    }
}

/// The review from which a contract may not be renewed (average: 2).
const POOR_REVIEW: u16 = 2;

/// The chance in 65,536 (`Rand()` at most) a contract is not renewed, by the review: average,
/// poor, terrible.
const NOT_RENEWED: [u16; 3] = [0x20, 0x55, 0xAA];

/// A cooldown's draw (`Rand2() × 5 >> 8`) and its least (4 to 8 matches).
const COOLDOWN: (u32, u16) = (5, 4);

/// A draw's shift.
const DRAW_SHIFT: u32 = 8;

/// A tournament's type (`competitionType`): its league's warnings always apply.
const TOURNAMENT: i16 = 2;

/// How far below the expected rank a club is warned, in percent of its league's teams.
const WARNED_BELOW: i32 = -25;

/// A percent's whole.
const PERCENT: i32 = 100;

/// The warning state from which the countdown to the sack runs.
const COUNTDOWN: u16 = 3;

/// The warning state at which the club sacks its manager.
const SACKED: u16 = 6;

/// The game tick's bit that decides a warning escalated or let be (`_currentGameTick & 4`).
const TICK_BIT: u16 = 0x04;

/// Why the chairman cannot judge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ChairmanError {
    /// A slot's image is not a slot's.
    #[error("a competition slot of {0} bytes")]
    Slot(usize),
    /// The club's place cannot be found.
    #[error(transparent)]
    Place(#[from] PlaceError),
    /// The wages' divisor is zero (upstream divides by it).
    #[error("the wages' divisor is zero")]
    Divisor,
    /// The club's league has no teams (upstream divides by them).
    #[error("a league of no teams")]
    Teams,
}

/// A slot of the state's.
fn slot(bytes: &[u8]) -> Result<SlotBuffer, ChairmanError> {
    let image: &[u8; SLOT_LEN] = bytes
        .try_into()
        .map_err(|_| ChairmanError::Slot(bytes.len()))?;
    Ok(SlotBuffer::from_image(image))
}

/// A warning's cooldown, drawn from the second generator: 4 to 8 matches.
fn cooldown(rng: &mut Rng) -> u16 {
    let (range, least) = COOLDOWN;
    let [low, high, _, _] = ((u32::from(rng.rand2()) * range) >> DRAW_SHIFT).to_le_bytes();
    u16::from_le_bytes([low, high]) + least
}

/// A contract not renewed after the season's review (`MaybeSackManagerAfterSeasonReview`): a
/// manager staying at his club, without a world or continental cup or a qualification, after an
/// average review or worse, by a draw of the first generator under the review's chance; a
/// national coach kept all the same with the golden careers' `test` (the draw taken).
pub fn maybe_not_renewed(
    state: &mut CareerState,
    test: Option<&TestNationalJob>,
    rng: &mut Rng,
) -> Option<ChairmanMessage> {
    let scalars = &mut state.scalars;
    if scalars.staying_in_old_club == 0
        || scalars.won_world_cup != 0
        || scalars.won_continental_cup != 0
        || scalars.qualifying_stage_1_pending_flag0 != 0
        || scalars.qualifying_stage_1_pending_flag1 != 0
        || scalars.season_review < POOR_REVIEW
    {
        return None;
    }
    let drawn = rng.rand();
    let chance = NOT_RENEWED[usize::from(scalars.season_review - POOR_REVIEW).min(2)];
    if drawn > chance || (test.is_some() && scalars.is_national_selector != 0) {
        return None;
    }
    scalars.youre_sacked = 1;
    Some(ChairmanMessage::ContractNotRenewed)
}

/// The competitions in play besides the league whose being finished hastens the warnings
/// (`_secondaryCompetitionPtr`, `_tertiaryCompetitionPtr`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Others {
    /// The secondary slot is in play.
    pub secondary: bool,
    /// The tertiary slot is in play.
    pub tertiary: bool,
}

/// The chairman's warnings after a match (`UpdateCareerChairmanWarningsAfterMatch`): none for a
/// national team's manager; the cooldowns counted down; the league position's (when the
/// pressure of the season's month counts: in the relegation places, or a quarter below the
/// expected rank) escalating on its cooldown to three more matches and the sack; the
/// overdraft's (while the balance is below zero) the same. `tick` is the game's
/// (`_currentGameTick`); the second generator draws the cooldowns.
///
/// # Errors
///
/// A [`ChairmanError`]; the state and the generator are left.
pub fn warnings_after_match(
    state: &mut CareerState,
    (others, tick): (Others, u16),
    rng: &mut Rng,
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<Option<ChairmanMessage>, ChairmanError> {
    if state.scalars.is_national_selector != 0 {
        return Ok(None);
    }
    let primary = slot(&state.scalars.primary_competition_context)?;
    let tournament = primary.tournament();
    let finished = |bytes: &[u8]| -> Result<bool, ChairmanError> {
        Ok(slot(bytes)?.tournament().round_iterator() != 0)
    };
    let others_finished = (others.secondary && finished(&state.scalars.competition_context)?)
        || (others.tertiary && finished(&state.scalars.tertiary_competition_context)?);
    let scalars = &state.scalars;
    let place = find_team(
        Searched::Slot(&primary),
        scalars.sel_team_number,
        (false, false),
        Some(zones),
        prices,
    )?
    .place;
    let divisor = i32::from(scalars.wage_scaling_divisor);
    if divisor == 0 {
        return Err(ChairmanError::Divisor);
    }
    let phase = i16::from(scalars.view_random_phase.cast_signed());
    // The job offers' bias a signed byte (`int8_t _careerJobOfferPhaseBias`), the month not.
    let bias = i16::from(scalars.career_job_offer_phase_bias.cast_signed());
    let delta = phase.wrapping_sub(bias);
    let pressure = low_half((i32::from(delta) << 2) / divisor);
    let teams = tournament.num_teams();
    let league = tournament.competition_type() != TOURNAMENT;
    let warnings = !league || tournament.league_warnings_enabled() != 0;
    let below = if pressure == 0 || !warnings {
        Below::Skip
    } else if league {
        let relegation = match tournament
            .current_round_index()
            .cast_unsigned()
            .wrapping_add(tournament.num_rounds().cast_unsigned())
        {
            0 => 1,
            places => places,
        };
        if place < teams.cast_unsigned().wrapping_sub(relegation) {
            let lead = low_half(
                i32::from(scalars.expected_league_rank_index.cast_signed())
                    - i32::from(place.cast_signed()),
            );
            if teams == 0 {
                return Err(ChairmanError::Teams);
            }
            if i32::from(lead) * PERCENT / i32::from(teams) > WARNED_BELOW {
                Below::Clear
            } else {
                Below::Warned
            }
        } else {
            Below::Warned
        }
    } else {
        Below::Warned
    };
    let scalars = &mut state.scalars;
    scalars.overdraft_warning_cooldown = scalars.overdraft_warning_cooldown.saturating_sub(1);
    scalars.performance_warning_cooldown = scalars.performance_warning_cooldown.saturating_sub(1);
    let judged = Judged {
        place,
        others_finished,
        tick,
    };
    if let Some(message) = position_warning(state, below, &judged, rng) {
        return Ok(Some(message));
    }
    Ok(overdraft_warning(state, (warnings, &judged), rng))
}

/// How the club stands to its league position's warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Below {
    /// No warning is judged (no pressure, or the league's warnings off).
    Skip,
    /// The club is above a quarter below its expected rank: the warning cleared.
    Clear,
    /// The club is in the relegation places, or a quarter below: warned.
    Warned,
}

/// What the warnings are judged by: the club's place, whether the other competitions in play
/// are finished, the game's tick.
struct Judged {
    /// The club's place.
    place: u16,
    /// Whether the secondary or the tertiary competition in play is finished.
    others_finished: bool,
    /// The game's tick.
    tick: u16,
}

/// The league position's warning, when one is given.
fn position_warning(
    state: &mut CareerState,
    below: Below,
    judged: &Judged,
    rng: &mut Rng,
) -> Option<ChairmanMessage> {
    let scalars = &mut state.scalars;
    match below {
        Below::Skip | Below::Clear => {
            if below == Below::Clear {
                scalars.performance_warning_state = 0;
            }
            scalars.performance_warning_cooldown = cooldown(rng);
            return None;
        }
        Below::Warned => {}
    }
    let waiting = scalars.performance_warning_cooldown != 0;
    match scalars.performance_warning_state {
        0..=2 if waiting => None,
        0 => {
            scalars.performance_warning_state = 1;
            scalars.performance_warning_cooldown = cooldown(rng);
            Some(ChairmanMessage::ImproveLeaguePosition)
        }
        1 => {
            scalars.performance_warning_state = 2;
            scalars.performance_warning_cooldown = cooldown(rng);
            Some(ChairmanMessage::ImproveLeaguePositionSoon)
        }
        2 => {
            if scalars.overdraft_warning_state >= COUNTDOWN
                || judged.place == 0
                || scalars.career_team_lost_match != 0
                || judged.others_finished
            {
                return escalated(state, judged.tick, rng);
            }
            scalars.performance_warning_state = COUNTDOWN;
            scalars.performance_warning_cooldown = cooldown(rng);
            Some(ChairmanMessage::ThreeMoreMatches)
        }
        _ => {
            if judged.place == 0 {
                scalars.performance_warning_state = COUNTDOWN;
                return None;
            }
            scalars.performance_warning_state = scalars.performance_warning_state.wrapping_add(1);
            if scalars.performance_warning_state < SACKED
                || scalars.career_team_lost_match != 0
                || scalars.competition_slot_updated_flag != 0
            {
                return None;
            }
            scalars.youre_sacked = 1;
            Some(ChairmanMessage::YoureSackedForPosition)
        }
    }
}

/// The league position's warning given again, or let be, by the game's tick.
fn escalated(state: &mut CareerState, tick: u16, rng: &mut Rng) -> Option<ChairmanMessage> {
    if tick & TICK_BIT != 0 {
        return None;
    }
    state.scalars.performance_warning_cooldown = cooldown(rng);
    Some(ChairmanMessage::ImproveLeaguePositionSoon)
}

/// The overdraft's warning, when one is given.
fn overdraft_warning(
    state: &mut CareerState,
    (warnings, judged): (bool, &Judged),
    rng: &mut Rng,
) -> Option<ChairmanMessage> {
    let scalars = &mut state.scalars;
    clear_overdraft_if_recovered(scalars);
    if scalars.new_balance >= 0 {
        scalars.overdraft_warning_cooldown = cooldown(rng);
        return None;
    }
    if !warnings {
        return None;
    }
    let waiting = scalars.overdraft_warning_cooldown != 0;
    let last_warning = |scalars: &mut openswos_career_save_resource::CareerScalars,
                        rng: &mut Rng| {
        scalars.overdraft_warning_state = 2;
        scalars.overdraft_warning_cooldown = cooldown(rng);
        Some(ChairmanMessage::OverdraftLastWarning)
    };
    match scalars.overdraft_warning_state {
        0..=2 if waiting => None,
        0 => {
            scalars.overdraft_warning_state = 1;
            scalars.overdraft_warning_cooldown = cooldown(rng);
            Some(ChairmanMessage::BankBalanceOverdraft)
        }
        1 => last_warning(scalars, rng),
        2 => {
            if scalars.performance_warning_state >= COUNTDOWN
                || judged.place == 0
                || scalars.career_team_lost_match != 0
                || judged.others_finished
            {
                return last_warning(scalars, rng);
            }
            scalars.overdraft_warning_state = COUNTDOWN;
            scalars.overdraft_warning_cooldown = cooldown(rng);
            Some(ChairmanMessage::ClearOverdraftImmediately)
        }
        _ => {
            if judged.place == 0 {
                scalars.overdraft_warning_state = COUNTDOWN;
                return None;
            }
            scalars.overdraft_warning_state = scalars.overdraft_warning_state.wrapping_add(1);
            if scalars.overdraft_warning_state < SACKED
                || scalars.career_team_lost_match != 0
                || scalars.competition_slot_updated_flag != 0
            {
                return None;
            }
            scalars.youre_sacked = 1;
            Some(ChairmanMessage::YoureSacked)
        }
    }
}

/// The low half of `value`, signed.
fn low_half(value: i32) -> i16 {
    let [low, high, _, _] = value.to_le_bytes();
    i16::from_le_bytes([low, high])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_competition::league::split::SplitState;
    use openswos_competition::running::{IMAGE_LEN, RunningCompetition};
    use openswos_sim::CAREER_RECORD_LEN;

    /// The club's number.
    const CLUB: u16 = 0xFF01;

    /// A league of 10 with its warnings on, the club at `place`, two relegated.
    fn league(place: u16) -> Vec<u8> {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(10);
        competition.set_num_rounds(2);
        for at in 0..10u16 {
            let index = usize::from(at);
            competition.set_team_entry_offset(index, at * 18);
            let number = if at == place { CLUB } else { at + 1 };
            competition.set_league_team(index, number.to_be_bytes());
        }
        let mut image = vec![0; SLOT_LEN];
        image[..IMAGE_LEN].copy_from_slice(competition.image());
        let mut tournament =
            SlotBuffer::from_image(image.as_slice().try_into().expect("a slot")).tournament();
        tournament.set_league_warnings_enabled(1);
        image[..tournament.image().len()].copy_from_slice(tournament.image());
        image
    }

    fn state(place: u16) -> CareerState {
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            primary_competition_context: league(place),
            current_match_players: (0..32).collect(),
            wage_scaling_divisor: 1,
            view_random_phase: 8,
            expected_league_rank_index: 2,
            ..CareerScalars::default()
        };
        CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        }
    }

    fn warn(
        state: &mut CareerState,
        rng: &mut Rng,
    ) -> Result<Option<ChairmanMessage>, ChairmanError> {
        let mut split = SplitState::default();
        let zones = Zones {
            splits: &[],
            state: &mut split,
        };
        warnings_after_match(state, (Others::default(), 0), rng, zones, &|_| {
            Some([0; 16])
        })
    }

    #[test]
    fn a_relegated_club_is_warned_then_warned_again() {
        let mut state = state(9);
        let mut rng = Rng::default();
        assert_eq!(
            warn(&mut state, &mut rng),
            Ok(Some(ChairmanMessage::ImproveLeaguePosition))
        );
        assert_eq!(state.scalars.performance_warning_state, 1);
        let cooldown = state.scalars.performance_warning_cooldown;
        assert!((4..=8).contains(&cooldown), "4 to 8 matches");
        for _ in 1..cooldown {
            assert_eq!(warn(&mut state, &mut rng), Ok(None), "on its cooldown");
        }
        assert_eq!(
            warn(&mut state, &mut rng),
            Ok(Some(ChairmanMessage::ImproveLeaguePositionSoon))
        );
    }

    #[test]
    fn a_club_above_its_expected_rank_is_cleared() {
        let mut state = state(1);
        state.scalars.performance_warning_state = 2;
        let mut rng = Rng::default();
        assert_eq!(warn(&mut state, &mut rng), Ok(None));
        assert_eq!(state.scalars.performance_warning_state, 0);
    }

    #[test]
    fn an_overdraft_runs_down_to_the_sack() {
        let mut state = state(1);
        state.scalars.new_balance = -1;
        state.scalars.overdraft_warning_state = 5;
        let mut rng = Rng::default();
        assert_eq!(
            warn(&mut state, &mut rng),
            Ok(Some(ChairmanMessage::YoureSacked))
        );
        assert_eq!(state.scalars.youre_sacked, 1);
        assert_eq!(ChairmanMessage::YoureSacked.code(), 8);
    }

    #[test]
    fn a_national_manager_is_not_warned_and_a_zero_divisor_refused() {
        let mut state = state(9);
        state.scalars.is_national_selector = 1;
        let mut rng = Rng::default();
        assert_eq!(warn(&mut state, &mut rng), Ok(None));
        let mut state = self::state(9);
        state.scalars.wage_scaling_divisor = 0;
        let before = state.clone();
        assert_eq!(warn(&mut state, &mut rng), Err(ChairmanError::Divisor));
        assert_eq!(state, before);
    }

    #[test]
    fn a_poor_season_may_end_the_contract() {
        let mut state = state(9);
        state.scalars.staying_in_old_club = 1;
        state.scalars.season_review = 1;
        let mut rng = Rng::default();
        assert_eq!(
            maybe_not_renewed(&mut state, None, &mut rng),
            None,
            "a good season"
        );
        state.scalars.season_review = 4;
        let mut sacked = 0;
        for _ in 0..512 {
            let mut trial = state.clone();
            if maybe_not_renewed(&mut trial, None, &mut rng)
                == Some(ChairmanMessage::ContractNotRenewed)
            {
                sacked += 1;
                assert_eq!(trial.scalars.youre_sacked, 1);
            }
        }
        assert!(sacked > 0 && sacked < 512, "by chance: {sacked}");
    }

    #[test]
    fn the_golden_national_coach_is_kept_the_draw_taken() {
        let test = TestNationalJob::default();
        let mut state = state(9);
        state.scalars.staying_in_old_club = 1;
        state.scalars.season_review = 4;
        state.scalars.is_national_selector = 1;
        let mut rng = Rng::default();
        for _ in 0..64 {
            let mut ours = rng.clone();
            let mut trial = state.clone();
            assert_eq!(maybe_not_renewed(&mut trial, Some(&test), &mut ours), None);
            assert_eq!(trial, state);
            rng.rand();
            assert_eq!(ours, rng, "the draw taken");
        }
        // A club's manager: the switch keeps none.
        state.scalars.is_national_selector = 0;
        let sacked = (0..64).any(|_| {
            maybe_not_renewed(&mut state.clone(), Some(&test), &mut rng)
                == Some(ChairmanMessage::ContractNotRenewed)
        });
        assert!(sacked);
    }
}
