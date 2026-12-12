//! The season's money (docs/PLAN.md M7 #2d2b; upstream src/career_status.c
//! `InitializeCareerSeasonFinancials`, `getExpectedLeagueRankIndex`, `careerRunningCosts`,
//! `InitializeStartingBalanceForNewSeason`): at a season's start, the club's expected rank by
//! price, the team value divisor (the matches its competitions are expected to play), the club's
//! value and its weekly running costs, the season's totals cleared; the starting balance (the
//! club's value base by its rank against the expected, a random part, its trophies' and its
//! promotion's bonuses).

pub mod budget;
pub mod new_season;

use thiserror::Error;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_rng::Rng;

use super::gate::{GateError, gate_base};
use super::params::CareerParams;
use super::state::{CareerState, CareerStateError, SeasonTotals};
use super::tables::{VALUE_BASES, VALUE_INDICES};
use super::wages::WageError;
use openswos_competition::league::split::Split;
use openswos_competition::place::{PlaceError, Searched, Zones, dearer_teams, find_team};
use openswos_competition::running::RunningCompetition;
use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_competition::tournament::TournamentState;
use openswos_competition::value::{Prices, average_price};

/// A competition's type: a league.
const LEAGUE: i16 = 0;

/// A competition's type: a cup.
const CUP: i16 = 1;

/// A round's or a stage's legs when it plays two.
const TWO_LEGS: u16 = 2;

/// A value's unit (thousands of pounds) and the running costs' steps (`divu #$3E8`, `mulu
/// #$CF`, `divu #$1800`, `mulu #$60`).
const THOUSAND: u32 = 1000;

/// See [`THOUSAND`].
const RUNNING_COSTS: (u32, u32, u32) = (207, 6144, 96);

/// A percent's whole.
const PERCENT: i64 = 100;

/// The running costs' mode that halves them and takes the part above
/// [`RUNNING_COSTS_FREE`] progressively less (benefactorr's Career+).
const HALVED_COSTS: u16 = 1;

/// The running costs taken whole in that mode.
const RUNNING_COSTS_FREE: i64 = 20_000;

/// That mode's brackets above them: each one's width and percent taken.
const RUNNING_COSTS_BRACKETS: [(i64, i64); 4] =
    [(80_000, 90), (200_000, 70), (300_000, 55), (1 << 40, 45)];

/// The starting balance's random part's percents: from, and its range (`Rand2() × 20 >> 8`).
const RANDOM_PERCENT: (u16, u32) = (90, 20);

/// A draw's shift (`>> 8`).
const DRAW_SHIFT: u32 = 8;

/// A cup won's bonus a trophy point, by the club's division (the top's twice): the top,
/// the second, the third, below.
const CUP_WIN_BONUS: [u32; 4] = [0xEDC8, 0xB720, 0x7FDD, 0x61A8];

/// A promotion's bonus a trophy point, by the club's new division: the second, the third,
/// below (none to the top).
const PROMOTION_BONUS: [u32; 3] = [0x6DE0, 0x4709, 0x30D4];

/// The minor trophy's, the league title's, the major trophy's, the first and second cup
/// bonuses' a trophy point (the last three twice).
const BONUSES: [u32; 5] = [0xCED0, 0x44F1, 0xF426, 0x7A14, 0xB190];

/// Upstream's halt for a promotion to the top division.
const PROMOTED_TO_TOP_HALT: u16 = 0x1782;

/// The career's competitions in play besides its league (`_secondaryCompetitionPtr`,
/// `_tertiaryCompetitionPtr`, `_quaternaryCompetitionPtr`): which slots are counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InPlay {
    /// The secondary slot (`_competitionContextBuf`).
    pub secondary: bool,
    /// The tertiary slot (`_tertiaryCompetitionContextBuf`).
    pub tertiary: bool,
    /// The European cups' slot (`_euroCupsCompetitionContextBuf`).
    pub european: bool,
}

/// Why the season's money cannot be reckoned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SeasonMoneyError {
    /// A slot's image is not a slot's.
    #[error("a competition slot of {0} bytes")]
    Slot(usize),
    /// The search of a competition's teams fails.
    #[error(transparent)]
    Place(#[from] PlaceError),
    /// A stage past the slot.
    #[error("a stage past the slot")]
    Stage,
    /// The wages' scale's divisor (`_wageScalingDivisor`) is zero: upstream divides by it.
    #[error("the wages' divisor is zero")]
    Divisor,
    /// The club's value past a 32-bit word (upstream's signed overflow).
    #[error("the club's value overflows")]
    Overflow,
    /// The club's teams in the league are none (upstream divides by them).
    #[error("a league of no teams")]
    Teams,
    /// A value past the tables' steps.
    #[error(transparent)]
    Gate(#[from] GateError),
    /// Upstream halts with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
    /// A player's wage reckoned again.
    #[error(transparent)]
    Wage(#[from] WageError),
    /// A competition's teams past its index table, or a team's index below zero or past the
    /// budget ranks' table (upstream reads or writes past them).
    #[error("a budget rank's teams or index {0} past its table")]
    Ranks(u16),
}

/// A slot of the state's.
fn slot(bytes: &[u8]) -> Result<SlotBuffer, SeasonMoneyError> {
    let image: &[u8; SLOT_LEN] = bytes
        .try_into()
        .map_err(|_| SeasonMoneyError::Slot(bytes.len()))?;
    Ok(SlotBuffer::from_image(image))
}

/// The season's financials (`InitializeCareerSeasonFinancials`): the club's expected rank, its
/// league's teams dearer than it (in zones, its zone's); the team value divisor, the matches each
/// competition in play is expected to give it (`getExpectedLeagueRankIndex`); the club's value,
/// its weekly wages (by `team_value_wage_pct`, saturating) times the wages' divisor; its weekly
/// running costs from it (by `running_cost_mode` and `running_cost_pct` when not the original's);
/// the season's totals cleared; a new club's starting balance and bonuses into the old balance;
/// the warnings reset. `prices` gives each team's.
///
/// # Errors
///
/// A [`SeasonMoneyError`]; the state is left.
pub fn season_finances(
    state: &mut CareerState,
    params: &CareerParams,
    (in_play, splits): (InPlay, &[Split]),
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<(), SeasonMoneyError> {
    let scalars = &state.scalars;
    let club = scalars.sel_team_number;
    let primary = slot(&scalars.primary_competition_context)?;
    let expected = dearer_teams(Searched::Slot(&primary), club, Some(splits), prices)?;
    let mut divisor = expected_matches(&primary, expected)?;
    for (counted, bytes) in [
        (in_play.secondary, &scalars.competition_context),
        (in_play.tertiary, &scalars.tertiary_competition_context),
        (in_play.european, &scalars.euro_cups_competition_context),
    ] {
        if counted {
            let other = slot(bytes)?;
            let dearer = dearer_teams(Searched::Slot(&other), club, None, prices)?;
            divisor = divisor.wrapping_add(expected_matches(&other, dearer)?);
        }
    }
    let value = club_value(state, params)?;
    let costs = running_costs(state, params, value)?;
    let scalars = &mut state.scalars;
    scalars.expected_league_rank_index = expected;
    scalars.team_value_divisor = divisor;
    scalars.total_team_value = value;
    scalars.weekly_running_costs = costs.cast_unsigned();
    state.season = SeasonTotals::default();
    if scalars.staying_in_old_club == 0 {
        let brought = scalars
            .starting_balance_copy
            .wrapping_add(scalars.competition_bonuses);
        scalars.old_balance = scalars.old_balance.wrapping_add(brought);
        scalars.starting_balance_copy = 0;
        scalars.competition_bonuses = 0;
    }
    scalars.overdraft_streak = 0;
    scalars.overdraft_warning_state = 0;
    scalars.performance_warning_state = 0;
    scalars.overdraft_warning_cooldown = 0;
    scalars.performance_warning_cooldown = 0;
    Ok(())
}

/// The matches `slot`'s competition is expected to give the club, its `dearer` teams dearer
/// than it (`getExpectedLeagueRankIndex`): a league's its teams less one each time it meets
/// them; a cup's its rounds (a two legs' twice) until the dearer teams fill the rest; a
/// tournament's its stages' (a league stage's its group less one each meeting, another's one
/// or two) until its dearer teams reach a stage's division factor.
fn expected_matches(slot: &SlotBuffer, dearer: u16) -> Result<u16, SeasonMoneyError> {
    let tournament = slot.tournament();
    let teams = tournament.num_teams().cast_unsigned();
    match tournament.competition_type() {
        LEAGUE => Ok(teams
            .wrapping_sub(1)
            .wrapping_mul(tournament.play_each_team().cast_unsigned())),
        CUP => Ok(cup_matches(&slot.competition(), teams, dearer)),
        _ => tournament_matches(&tournament, dearer),
    }
}

/// A cup's expected matches: a round each (a two legs' two) while its teams halve, until the
/// dearer teams reach them or one is left.
fn cup_matches(cup: &RunningCompetition, mut teams: u16, dearer: u16) -> u16 {
    let mut matches: u16 = 0;
    for round in 0.. {
        matches = matches.wrapping_add(1);
        if cup.cup_round_legs(round) == TWO_LEGS {
            matches = matches.wrapping_add(1);
        }
        teams >>= 1;
        if dearer >= teams || teams == 1 {
            break;
        }
    }
    matches
}

/// A tournament's expected matches: each stage's (`totalMatchesInRound` of them) until the
/// dearer teams reach its division factor.
fn tournament_matches(tournament: &TournamentState, dearer: u16) -> Result<u16, SeasonMoneyError> {
    let stages = tournament.total_matches_in_round().cast_unsigned();
    let mut matches: u16 = 0;
    for stage in 0..usize::from(stages) {
        if !TournamentState::has_slot(stage) {
            return Err(SeasonMoneyError::Stage);
        }
        if tournament.slot_is_league_format(stage) != 0 {
            let meetings = tournament
                .slot_teams_per_group(stage)
                .wrapping_sub(1)
                .wrapping_mul(tournament.slot_play_each_team(stage));
            matches = matches.wrapping_add(meetings);
        } else {
            matches = matches.wrapping_add(1);
            if tournament.slot_legs(stage) == TWO_LEGS {
                matches = matches.wrapping_add(1);
            }
        }
        if dearer >= tournament.slot_division_factor(stage) {
            break;
        }
    }
    Ok(matches)
}

/// The club's value: its weekly wages (by `team_value_wage_pct` when not 100, saturating), times
/// the wages' divisor (a raised value saturating).
fn club_value(state: &CareerState, params: &CareerParams) -> Result<i32, SeasonMoneyError> {
    let percent = params.unsigned(UnsignedKnob::TeamValueWagePct);
    let original = i64::from(percent) == PERCENT;
    let wages = state.scalars.weekly_player_wages.cast_signed();
    let wages = if original {
        wages
    } else {
        // Faithful to the original: saturated above, cut to 32 bits below.
        let scaled = i64::from(wages) * i64::from(percent) / PERCENT;
        if scaled > i64::from(i32::MAX) {
            i32::MAX
        } else {
            low_i32(scaled)
        }
    };
    let mut value: i32 = 0;
    for _ in 0..state.scalars.wage_scaling_divisor {
        if !original {
            let room = i32::MAX
                .checked_sub(value)
                .ok_or(SeasonMoneyError::Overflow)?;
            if wages > room {
                value = i32::MAX;
                break;
            }
        }
        value = value.checked_add(wages).ok_or(SeasonMoneyError::Overflow)?;
    }
    Ok(value)
}

/// The weekly running costs of the club's `value`: its thousands by 207 over 6144, by 96 over
/// the wages' divisor, in thousands, each step a word; then `careerRunningCosts` when the
/// params are not the original's.
fn running_costs(
    state: &CareerState,
    params: &CareerParams,
    value: i32,
) -> Result<i32, SeasonMoneyError> {
    let divisor = u32::from(state.scalars.wage_scaling_divisor);
    if divisor == 0 {
        return Err(SeasonMoneyError::Divisor);
    }
    let (times, over, scale) = RUNNING_COSTS;
    let step = |value: u32| u32::from(low_word(value));
    let costs = step(value.cast_unsigned() / THOUSAND) * times;
    let costs = step(costs / over) * scale;
    let costs = step(costs / divisor) * THOUSAND;
    let costs = costs.cast_signed();
    let mode = params.unsigned(UnsignedKnob::RunningCostMode);
    let percent = params.unsigned(UnsignedKnob::RunningCostPct);
    if mode == 0 && i64::from(percent) == PERCENT {
        return Ok(costs);
    }
    let mut cost = i64::from(costs);
    if mode == HALVED_COSTS {
        cost /= 2;
        if cost > RUNNING_COSTS_FREE {
            let mut rest = cost - RUNNING_COSTS_FREE;
            let mut sum = RUNNING_COSTS_FREE;
            for (width, taken) in RUNNING_COSTS_BRACKETS {
                if rest <= 0 {
                    break;
                }
                let part = rest.min(width);
                sum += part * taken / PERCENT;
                rest -= part;
            }
            cost = sum;
        }
    }
    let cost = cost * i64::from(percent) / PERCENT;
    Ok(i32::try_from(cost).unwrap_or(i32::MAX))
}

/// The starting balance (`InitializeStartingBalanceForNewSeason`): the club's value base, by
/// half its rank's lead over the expected (in percent of its league's teams) plus 100, by a
/// random 90 to 109 percent (the second generator), in thousands; then each bonus active, its
/// slot's trophy points by its pounds (a cup won by the club's division, a promotion's only
/// without one).
///
/// Faithful to the original: the value base is the base of the club's gate base
/// (`GetTeamValueBase(getTeamValueForGateReceipts(&_careerTeam))`), not of its average price.
///
/// # Errors
///
/// A [`SeasonMoneyError`] (a promotion to the top division halts upstream); the state and the
/// generator are left.
pub fn starting_balance(
    state: &mut CareerState,
    rng: &mut Rng,
    zones: Zones<'_>,
    prices: &impl Fn(u16) -> Option<Prices>,
) -> Result<(), SeasonMoneyError> {
    let scalars = &state.scalars;
    let club = state.club_team()?;
    let gate = gate_base(average_price(&std::array::from_fn(|slot| {
        club.price(slot).cast_unsigned()
    })))?;
    let base = value_base(gate)?;
    let primary = slot(&scalars.primary_competition_context)?;
    let national = scalars.is_national_selector != 0;
    let rank = find_team(
        Searched::Slot(&primary),
        scalars.sel_team_number,
        (national, false),
        Some(zones),
        prices,
    )?
    .place;
    let teams = i32::from(primary.tournament().num_teams());
    if teams == 0 {
        return Err(SeasonMoneyError::Teams);
    }
    let lead = low_half(
        i32::from(scalars.expected_league_rank_index.cast_signed()) - i32::from(rank.cast_signed()),
    );
    let percent = (low_half(i32::from(lead) * 100 / teams) >> 1).wrapping_add(100);
    let adjusted = low_word(u32::from(percent.cast_unsigned()) * u32::from(base) / 100);
    if scalars.play_win_cup_animation == 0
        && scalars.play_promoted_animation != 0
        && scalars.current_division_index == 0
    {
        return Err(SeasonMoneyError::Halt(PROMOTED_TO_TOP_HALT));
    }
    let (from, range) = RANDOM_PERCENT;
    let drawn = low_word((u32::from(rng.rand2()) * range) >> DRAW_SHIFT) + from;
    let balance = (u32::from(low_word(u32::from(drawn) * u32::from(adjusted) / 100)) * THOUSAND)
        .cast_signed();
    state.scalars.starting_balance = bonuses(state, balance)?;
    Ok(())
}

/// `balance` with each bonus active: its slot's trophy points (a signed byte, as a word) by its
/// pounds.
fn bonuses(state: &CareerState, balance: i32) -> Result<i32, SeasonMoneyError> {
    let scalars = &state.scalars;
    let points = |bytes: &[u8]| -> Result<u32, SeasonMoneyError> {
        let slot = slot(bytes)?;
        let points = slot.tournament().avg_skill().cast_signed();
        Ok(u32::from(i16::from(points).cast_unsigned()))
    };
    let add = |balance: i32, points: u32, pounds: u32| {
        balance.wrapping_add(points.wrapping_mul(pounds).cast_signed())
    };
    let division = usize::from(scalars.current_division_index);
    let mut balance = balance;
    if scalars.play_win_cup_animation != 0 {
        let league = points(&scalars.primary_competition_context)?;
        let pounds = CUP_WIN_BONUS[division.min(CUP_WIN_BONUS.len() - 1)];
        balance = add(balance, league, pounds);
        if division == 0 {
            balance = add(balance, league, pounds);
        }
    }
    let [minor, title, major, first, second] = BONUSES;
    if scalars.minor_trophy_bonus_active != 0 {
        balance = add(balance, points(&scalars.competition_context)?, minor);
    }
    if scalars.league_title_bonus_active != 0 {
        balance = add(
            balance,
            points(&scalars.tertiary_competition_context)?,
            title,
        );
    }
    let european = &scalars.euro_cups_competition_context;
    for (active, pounds) in [
        (scalars.major_trophy_bonus_active, major),
        (scalars.cup_bonus_1_active, first),
        (scalars.cup_bonus_2_active, second),
    ] {
        if active != 0 {
            let points = points(european)?;
            balance = add(add(balance, points, pounds), points, pounds);
        }
    }
    if scalars.play_win_cup_animation == 0 && scalars.play_promoted_animation != 0 {
        let league = points(&scalars.primary_competition_context)?;
        let pounds = PROMOTION_BONUS[(division - 1).min(PROMOTION_BONUS.len() - 1)];
        balance = add(balance, league, pounds);
    }
    Ok(balance)
}

/// A gate base's value base (`GetTeamValueBase`, its low byte a signed step).
fn value_base(gate: u16) -> Result<u16, SeasonMoneyError> {
    let step = gate.to_le_bytes()[0];
    let index = VALUE_INDICES
        .get(usize::from(step))
        .filter(|_| step.cast_signed() >= 0)
        .ok_or(GateError::Price(gate))?;
    Ok(VALUE_BASES[usize::from(index.cast_unsigned())])
}

/// The low word of `value`.
fn low_word(value: u32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// The low 32 bits of `value`, signed (a C cast to `int32_t`).
fn low_i32(value: i64) -> i32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

/// The low half of `value`, signed.
fn low_half(value: i32) -> i16 {
    low_word(value.cast_unsigned()).cast_signed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Contests, Markets, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_competition::league::split::SplitState;
    use openswos_competition::running::IMAGE_LEN;
    use openswos_sim::CAREER_RECORD_LEN;

    /// The params a world's file `text` sets.
    fn params_of(text: &[u8]) -> CareerParams {
        use openswos_career_params_json_resource::CareerParamsJsonFormat;
        use openswos_common::Importer;
        CareerParams::of(Some(&CareerParamsJsonFormat::import(text).expect("params")))
    }

    /// The club's number.
    const CLUB: u16 = 0xFF01;

    /// A league slot of four, the club and three of `prices` each.
    fn league() -> Vec<u8> {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(4);
        competition.set_play_each_team(2);
        for at in 0..4u8 {
            let index = usize::from(at);
            competition.set_team_entry_offset(index, u16::from(at) * 18);
            let number = if at == 2 { CLUB } else { u16::from(at + 1) };
            competition.set_league_team(index, number.to_be_bytes());
        }
        let mut image = vec![0; SLOT_LEN];
        image[..IMAGE_LEN].copy_from_slice(competition.image());
        image
    }

    fn state() -> CareerState {
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            primary_competition_context: league(),
            current_match_players: (0..32).collect(),
            weekly_player_wages: 10_000,
            wage_scaling_divisor: 4,
            overdraft_streak: 3,
            ..CareerScalars::default()
        };
        CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals {
                weeks_deducted: 9,
                ..SeasonTotals::default()
            },
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new().into(),
            world: Default::default(),
        }
    }

    /// Prices: team 4 dearer than the club's, the others not.
    fn prices(number: u16) -> Option<Prices> {
        Some([if number == 4 { 9 } else { 0 }; 16])
    }

    #[test]
    fn a_season_s_finances_are_its_expectations() {
        let mut state = state();
        let params = CareerParams::default();
        season_finances(&mut state, &params, (InPlay::default(), &[]), &prices).expect("set");
        let scalars = &state.scalars;
        assert_eq!(scalars.expected_league_rank_index, 1, "one dearer");
        assert_eq!(scalars.team_value_divisor, 6, "three others twice");
        assert_eq!(scalars.total_team_value, 40_000);
        // 40,000: 40 × 207 / 6144 = 1, × 96 / 4 = 24 thousand.
        assert_eq!(scalars.weekly_running_costs, 24_000);
        assert_eq!(state.season, SeasonTotals::default());
        assert_eq!(scalars.overdraft_streak, 0);
    }

    #[test]
    fn the_halved_costs_take_less_above_twenty_thousand() {
        let mut state = state();
        state.scalars.weekly_player_wages = 2_000_000;
        state.scalars.wage_scaling_divisor = 1;
        let params = params_of(br#"{"running_cost_mode": 1}"#);
        let costs = running_costs(&state, &params, 2_000_000).expect("costs");
        // 2000 × 207 / 6144 = 67, × 96 = 6432 thousand, halved 3,216,000: 20,000, 90 % of
        // 80,000, 70 % of 200,000, 55 % of 300,000, 45 % of the rest.
        let rest = 3_216_000 - 20_000 - 80_000 - 200_000 - 300_000;
        let expected = 20_000 + 72_000 + 140_000 + 165_000 + rest * 45 / 100;
        assert_eq!(costs, expected);
        assert_eq!(
            running_costs(
                &CareerState {
                    scalars: CareerScalars::default(),
                    ..state.clone()
                },
                &params,
                1
            ),
            Err(SeasonMoneyError::Divisor)
        );
    }

    #[test]
    fn a_club_s_value_saturates_only_when_raised() {
        let mut state = state();
        state.scalars.weekly_player_wages = i32::MAX.cast_unsigned();
        let params = CareerParams::default();
        assert_eq!(club_value(&state, &params), Err(SeasonMoneyError::Overflow));
        let raised = params_of(br#"{"team_value_wage_pct": 200}"#);
        assert_eq!(club_value(&state, &raised), Ok(i32::MAX));
        state.scalars.weekly_player_wages = 5;
        assert_eq!(club_value(&state, &raised), Ok(40));
    }

    #[test]
    fn a_starting_balance_is_the_base_by_rank_and_chance() {
        let mut state = state();
        state.scalars.expected_league_rank_index = 2;
        let mut rng = Rng::default();
        let mut split = SplitState::default();
        let zones = Zones {
            splits: &[],
            state: &mut split,
        };
        starting_balance(&mut state, &mut rng, zones, &prices).expect("set");
        // The base 25 (the gate base's step 0); 2 places ahead of the club's: (0 × 100 / 4) >>
        // 1 + 100 = 100 %; the draw's percent.
        let balance = state.scalars.starting_balance;
        assert!((25 * 90 / 100 * 1000..=25 * 110 / 100 * 1000).contains(&balance));
        state.scalars.play_promoted_animation = 1;
        let mut split = SplitState::default();
        let zones = Zones {
            splits: &[],
            state: &mut split,
        };
        assert_eq!(
            starting_balance(&mut state, &mut rng, zones, &prices),
            Err(SeasonMoneyError::Halt(PROMOTED_TO_TOP_HALT)),
            "promoted to the top"
        );
    }

    #[test]
    fn a_cup_s_expected_matches_are_its_rounds() {
        let mut cup = RunningCompetition::default();
        cup.set_cup_round_legs(0, TWO_LEGS);
        assert_eq!(
            cup_matches(&cup, 16, 0),
            5,
            "four rounds, the first of two legs"
        );
        assert_eq!(
            cup_matches(&cup, 16, 4),
            3,
            "until four dearer fill the rest"
        );
    }
}
