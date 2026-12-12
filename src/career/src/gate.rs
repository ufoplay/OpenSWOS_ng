//! The match's money (docs/PLAN.md M7 #2d; upstream src/career_status.c
//! `UpdateCareerFinancesAfterMatch`, `calcLeagueMatchGateReceiptsFactor`,
//! `calcCupMatchGateReceiptsFactor`; src/teams.c `CalcGateReceiptsBaseFromTeamValue`): the gate
//! receipts of a match the career club plays, by its competition (a league's by the club's
//! division and standing and the crowd, a cup's by its round, a tournament's by its stage),
//! into the balance, the season's bills and totals.

use thiserror::Error;

use openswos_career_params_json_resource::UnsignedKnob;

use super::finances::{WorldMoney, clamp_balance, clear_overdraft_if_recovered};
use super::params::CareerParams;
use super::state::{CareerState, CareerStateError};
use super::tables::{VALUE_BASES, VALUE_INDICES};
use openswos_competition::running::RunningCompetition;
use openswos_competition::tournament::TournamentState;
use openswos_competition::value::{Prices, average_price};
use openswos_sim::MatchTeam;

/// A competition's type word a league's match carries (`compSlot`'s word).
const LEAGUE: i16 = 0;

/// A cup's.
const CUP: i16 = 1;

/// A cup's, or a world's state championship's when it has groups.
const SECOND_CUP: i16 = 2;

/// A tournament's.
const TOURNAMENT: i16 = 3;

/// A cup's, its competition's type unchecked.
const FOURTH_CUP: i16 = 4;

/// A competition's type: a league (`competitionType`).
const LEAGUE_TYPE: i16 = 0;

/// A competition's type: a cup.
const CUP_TYPE: i16 = 1;

/// A stage's or a round's legs when it plays two.
const TWO_LEGS: u16 = 2;

/// Upstream's halt for an unknown competition's type word, its low byte or'ed in.
const UNKNOWN_TYPE_HALT: u16 = 0x9200;

/// Upstream's halt for a gate's factor past a word, or a zero team value divisor.
const FACTOR_HALT: u16 = 0x9232;

/// Upstream's halt for a league's match in a competition that is not a league.
const NOT_A_LEAGUE_HALT: u16 = 0x9235;

/// Upstream's halt for a cup's match in a competition that is not a cup.
const NOT_A_CUP_HALT: u16 = 0x9236;

/// Upstream's halt for a tournament's match in a competition neither a league nor a cup.
const NEITHER_HALT: u16 = 0x9239;

/// A league's receipts' index, by the club's division (the top first, the fourth and below
/// the last's): at the bottom of the table, and at its top.
const LEAGUE_RECEIPTS: [(i16, i16); 4] = [(0x52, 0x7D), (0x55, 0x81), (0x59, 0x78), (0x58, 0x71)];

/// A league cup's round's gate, in percent, by its rounds to the final (the final first)
/// (`leagueMatchReceiptsMultiplierTable`).
const LEAGUE_ROUND_PERCENTS: [u16; 6] = [400, 300, 200, 150, 125, 100];

/// A tournament's or a cup's round's gate, in percent, as [`LEAGUE_ROUND_PERCENTS`]
/// (`cupMatchReceiptsMultiplierTable`).
const CUP_ROUND_PERCENTS: [u16; 6] = [800, 600, 400, 300, 250, 200];

/// A percent's whole.
const PERCENT: u32 = 100;

/// The shift of a gate's factor (`lsr.l #4`) and of its receipts (`<<= 4`).
const GATE_SHIFT: u32 = 4;

/// The most a gate's factor is (a word).
const MOST_FACTOR: u32 = 0xFFFF;

/// A value base's unit, in pounds.
const THOUSAND: u32 = 1000;

/// The divisor and the multiplier of a team's gate base (`divu.w #768`, `mulu.w #1536`).
const GATE_BASE: (u32, u32) = (768, 1536);

/// A standings row's bytes, which the league's places by standing count in
/// (`teamEntryOffsets`).
const ROW_LEN: u32 = 18;

/// A team in the match, home or away: the career club (`&_careerTeam`) or another's record.
#[derive(Debug, Clone, Copy)]
pub enum Side<'a> {
    /// The career club: its value the career's (`_totalTeamValue`).
    Club,
    /// Another team: its value its record's players' average price's.
    Team(&'a MatchTeam),
}

/// A match the career club played: its competition (`diyCompetitionStart`), the tournament's
/// state its stages are read from (`_diyFileBufferCopy`), its home side and its opponent.
#[derive(Debug, Clone, Copy)]
pub struct Match<'a> {
    /// The competition.
    pub competition: &'a RunningCompetition,
    /// The tournament's state.
    pub tournament: &'a TournamentState,
    /// The home side.
    pub home: Side<'a>,
    /// The opponent.
    pub opponent: Side<'a>,
}

/// What upstream writes and never reads: a league's receipts' index (`_ballSpeed`) and the
/// gate's factor (`_gateReceiptsFactor`), a non-group league's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GateTrace {
    /// The receipts' index.
    pub receipts_index: Option<u16>,
    /// The gate's factor.
    pub gate_factor: Option<i16>,
}

/// Why a match's money cannot be reckoned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GateError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// The value divisor (`gate_value_divisor`) is zero: upstream divides by it.
    #[error("the gate's value divisor is zero")]
    ValueDivisor,
    /// A team's average price past the value indices' steps (upstream reads before the table).
    #[error("an average price of {0} is past the steps")]
    Price(u16),
    /// A round's gate percent past its table (upstream reads past it).
    #[error("round {0} to the final is past the gate's table")]
    Round(i16),
    /// A cup's round below zero or past the competition's image.
    #[error("cup round {0} is past the competition")]
    CupRound(i16),
    /// A tournament's stage past the competition's image.
    #[error("stage {0} is past the competition")]
    Stage(u16),
    /// The career club is not in the league's places within the competition's image.
    #[error("the club has no place in the league")]
    Standing,
    /// A league of one team (upstream divides by its teams less one).
    #[error("a league of {0} teams")]
    Teams(i16),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// The money of a match the career club played (`UpdateCareerFinancesAfterMatch`): none for a
/// national team's manager. Its gate's factor by its competition's type word: a league's
/// (`calcLeagueMatchGateReceiptsFactor`, a group's stage's paid when it is a league's or plays two
/// legs; another league's by the club's division and standing, the crowd and the club's
/// average price), a cup's or a tournament's (`calcCupMatchGateReceiptsFactor`, by its round's
/// percent; paid on a round of two legs, a tournament's stage's as a league's). A paid gate is
/// twice the factor when the club is at home and counts a match twice, none away; an unpaid
/// one is the factor, counted once. Then saturated (a world's) or cut to a word, by 16, into
/// the gate receipts, the balance and the season's totals (a league's home gate times
/// `league_gate_mult`, saturating), counted by the world's financial fair play; the balance
/// clamped and the overdraft's warning lifted if recovered.
///
/// # Errors
///
/// A [`GateError`]; the state is left.
pub fn match_money(
    state: &mut CareerState,
    params: &CareerParams,
    world: &mut impl WorldMoney,
    played: &Match<'_>,
) -> Result<GateTrace, GateError> {
    if state.scalars.is_national_selector != 0 {
        return Ok(GateTrace::default());
    }
    let competition = played.competition;
    let kind = i16::from_le_bytes([competition.comp_slot(), competition.slot_id()]);
    let groups = competition.has_groups() != 0;
    let mut trace = GateTrace::default();
    let (factor, paid, league_gate) = match kind {
        LEAGUE => {
            let factor = league_factor(state, params, played)?;
            if groups {
                (
                    factor,
                    stage_paid(competition, tournament_stage(played))?,
                    false,
                )
            } else {
                if competition.competition_type() != LEAGUE_TYPE {
                    return Err(GateError::Halt(NOT_A_LEAGUE_HALT));
                }
                let (index, gate) = league_gate(state, competition, factor)?;
                trace = GateTrace {
                    receipts_index: Some(index),
                    gate_factor: Some(gate),
                };
                (u32::from(gate.cast_unsigned()), true, true)
            }
        }
        SECOND_CUP if groups => tournament_gate(state, params, played)?,
        CUP | SECOND_CUP | FOURTH_CUP => {
            let factor = cup_factor(state, params, played)?;
            if kind != FOURTH_CUP && competition.competition_type() != CUP_TYPE {
                return Err(GateError::Halt(NOT_A_CUP_HALT));
            }
            cup_round(competition, factor, &LEAGUE_ROUND_PERCENTS)?
        }
        TOURNAMENT => tournament_gate(state, params, played)?,
        _ => {
            let low = kind.to_le_bytes()[0];
            return Err(GateError::Halt(UNKNOWN_TYPE_HALT | u16::from(low)));
        }
    };
    let club_home = matches!(played.home, Side::Club);
    let season = &mut state.season;
    let gate = if paid {
        if club_home {
            season.match_receipts = season.match_receipts.wrapping_add(1);
            season.match_receipts = season.match_receipts.wrapping_add(1);
            factor << 1
        } else {
            0
        }
    } else {
        season.match_receipts = season.match_receipts.wrapping_add(1);
        factor
    };
    let gate = if world.gate_saturates() {
        gate.min(MOST_FACTOR)
    } else {
        gate
    };
    let gate = (gate & MOST_FACTOR) << GATE_SHIFT;
    let times = params.unsigned(UnsignedKnob::LeagueGateMult);
    if league_gate && times > 1 && club_home {
        let credit = i64::from(gate) * i64::from(times);
        let scalars = &mut state.scalars;
        scalars.gate_receipts = saturating_add(scalars.gate_receipts, credit);
        scalars.new_balance = saturating_add(scalars.new_balance, credit);
        let season = &mut state.season;
        season.gate_receipts_again = saturating_add(season.gate_receipts_again, credit);
        season.gate_receipts = saturating_add(season.gate_receipts, credit);
        let counted = i32::try_from(credit).unwrap_or(i32::MAX);
        world.count_gate(state, counted);
    } else {
        let gate = gate.cast_signed();
        world.count_gate(state, gate);
        let scalars = &mut state.scalars;
        scalars.gate_receipts = scalars.gate_receipts.wrapping_add(gate);
        scalars.new_balance = scalars.new_balance.wrapping_add(gate);
        let season = &mut state.season;
        season.gate_receipts_again = season.gate_receipts_again.wrapping_add(gate);
        season.gate_receipts = season.gate_receipts.wrapping_add(gate);
    }
    clamp_balance(&mut state.scalars);
    clear_overdraft_if_recovered(&mut state.scalars);
    Ok(trace)
}

/// A tournament's gate (its match's type word 3, or 2 with groups): its cup factor, then, a
/// competition without groups, a league's paid, a cup's by its round (`cupMatch` percents);
/// with groups, by its stage's round to the final, paid as its stage is.
fn tournament_gate(
    state: &CareerState,
    params: &CareerParams,
    played: &Match<'_>,
) -> Result<(u32, bool, bool), GateError> {
    let competition = played.competition;
    let factor = cup_factor(state, params, played)?;
    if competition.has_groups() == 0 {
        return match competition.competition_type() {
            LEAGUE_TYPE => Ok((factor, true, false)),
            CUP_TYPE => cup_round(competition, factor, &CUP_ROUND_PERCENTS),
            _ => Err(GateError::Halt(NEITHER_HALT)),
        };
    }
    let tournament = played.tournament;
    let stages = i32::from(tournament.total_matches_in_round().cast_unsigned());
    let stage = tournament_stage(played);
    let to_final = low_half(stages - 1 - i32::from(stage));
    let factor = by_percent(factor, &CUP_ROUND_PERCENTS, to_final)?;
    Ok((factor, stage_paid(competition, stage)?, false))
}

/// The tournament's current stage (`roundComplete`, read as a word).
fn tournament_stage(played: &Match<'_>) -> u16 {
    played.tournament.round_complete().cast_unsigned()
}

/// Whether stage `stage`'s gate is paid: a league's stage, or one of two legs.
fn stage_paid(competition: &RunningCompetition, stage: u16) -> Result<bool, GateError> {
    let at = usize::from(stage);
    let format = competition.stage_is_league_format(at);
    let legs = competition.stage_legs(at);
    match (format, legs) {
        (Some(format), Some(legs)) => Ok(format != 0 || legs == TWO_LEGS),
        (None, _) | (_, None) => Err(GateError::Stage(stage)),
    }
}

/// A cup's round's gate: `factor` by its round to the final's percent in `percents`, paid when
/// the round plays two legs.
fn cup_round(
    competition: &RunningCompetition,
    factor: u32,
    percents: &[u16; 6],
) -> Result<(u32, bool, bool), GateError> {
    let round = competition.current_round_index();
    let to_final = competition.num_rounds().wrapping_sub(1).wrapping_sub(round);
    let factor = by_percent(factor, percents, to_final)?;
    let at = usize::try_from(round)
        .ok()
        .filter(|&at| RunningCompetition::has_cup_round(at))
        .ok_or(GateError::CupRound(round))?;
    Ok((factor, competition.cup_round_legs(at) == TWO_LEGS, false))
}

/// `factor` by the percent of round `to_final` in `percents`, in a word.
fn by_percent(factor: u32, percents: &[u16; 6], to_final: i16) -> Result<u32, GateError> {
    let percent = usize::try_from(to_final)
        .ok()
        .and_then(|at| percents.get(at))
        .ok_or(GateError::Round(to_final))?;
    Ok(u32::from(low_word(
        factor.wrapping_mul(u32::from(*percent)) / PERCENT,
    )))
}

/// A non-group league's gate: the receipts' index by the club's division and standing, by the
/// crowd (`avgSkill`, signed) over the club's average price, times the league's `factor`, a
/// hundredth.
fn league_gate(
    state: &CareerState,
    competition: &RunningCompetition,
    factor: u32,
) -> Result<(u16, i16), GateError> {
    let division = usize::from(state.scalars.current_division_index);
    let (bottom, top) = LEAGUE_RECEIPTS[division.min(LEAGUE_RECEIPTS.len() - 1)];
    let rank = standing(state, competition)?;
    let teams = competition.num_teams();
    let below = i32::from(teams.wrapping_sub(rank).wrapping_sub(1).cast_unsigned());
    let others = u32::from(teams.wrapping_sub(1).cast_unsigned());
    if others == 0 {
        return Err(GateError::Teams(teams));
    }
    let percent = low_word((below * 100).cast_unsigned() / others);
    let range = i32::from(top - bottom);
    let part = low_word((i32::from(percent) * range).cast_unsigned() / PERCENT);
    let index = low_half(i32::from(bottom) + i32::from(part.cast_signed()));
    let crowd = i16::from(competition.avg_skill().cast_signed()).cast_unsigned();
    let product = u32::from(index.cast_unsigned()) * u32::from(crowd);
    let club = club_prices(state)?;
    let price = average_price(&club).max(1);
    let ratio = low_word(product / u32::from(price));
    let factor = i32::from(low_word(factor).cast_signed());
    let gate = low_half(factor * i32::from(ratio.cast_signed()) / 100);
    Ok((index.cast_unsigned(), gate))
}

/// The career club's place in the league's order by standing (`teamEntryOffsets`, each a
/// standings row's offset): the first whose row's team is the club.
fn standing(state: &CareerState, competition: &RunningCompetition) -> Result<i16, GateError> {
    let club = state.scalars.sel_team_number;
    let mut place = 0;
    loop {
        if !RunningCompetition::has_team_entry(place) {
            return Err(GateError::Standing);
        }
        let entry = competition.team_entry_offset(place).cast_signed();
        let row = usize::from(low_word(i32::from(entry).cast_unsigned() / ROW_LEN));
        if !RunningCompetition::has_league_team(row) {
            return Err(GateError::Standing);
        }
        if u16::from_be_bytes(competition.league_team(row)) == club {
            return i16::try_from(place).map_err(|_| GateError::Standing);
        }
        place += 1;
    }
}

/// A league's gate factor (`calcLeagueMatchGateReceiptsFactor`): the home side's value by
/// `gate_league_mult_home`, the opponent's by `gate_league_mult_away`.
fn league_factor(
    state: &CareerState,
    params: &CareerParams,
    played: &Match<'_>,
) -> Result<u32, GateError> {
    let home = side_value(state, params, played.home, UnsignedKnob::GateLeagueMultHome)?;
    let away = side_value(
        state,
        params,
        played.opponent,
        UnsignedKnob::GateLeagueMultAway,
    )?;
    factor(state, home.wrapping_add(away))
}

/// A cup's gate factor (`calcCupMatchGateReceiptsFactor`): both sides' values by
/// `gate_cup_mult`.
fn cup_factor(
    state: &CareerState,
    params: &CareerParams,
    played: &Match<'_>,
) -> Result<u32, GateError> {
    let home = side_value(state, params, played.home, UnsignedKnob::GateCupMult)?;
    let away = side_value(state, params, played.opponent, UnsignedKnob::GateCupMult)?;
    factor(state, home.wrapping_add(away))
}

/// The sides' values' `sum` by 16 over the team value divisor (`_teamValueDivisor`), a word.
fn factor(state: &CareerState, sum: u32) -> Result<u32, GateError> {
    let divisor = u32::from(state.scalars.team_value_divisor);
    if divisor == 0 {
        return Err(GateError::Halt(FACTOR_HALT));
    }
    let quotient = (sum >> GATE_SHIFT) / divisor;
    if quotient > MOST_FACTOR {
        return Err(GateError::Halt(FACTOR_HALT));
    }
    Ok(quotient)
}

/// A side's value over `gate_value_divisor`, a word, by `multiplier`: the career club's the
/// career's total value, another's its gate base.
fn side_value(
    state: &CareerState,
    params: &CareerParams,
    side: Side<'_>,
    multiplier: UnsignedKnob,
) -> Result<u32, GateError> {
    let value = match side {
        Side::Club => state.scalars.total_team_value.cast_unsigned(),
        Side::Team(team) => u32::from(gate_base(average_price(&prices(team)))?),
    };
    let divisor = u32::from(params.unsigned(UnsignedKnob::GateValueDivisor));
    if divisor == 0 {
        return Err(GateError::ValueDivisor);
    }
    Ok(u32::from(low_word(value / divisor)) * u32::from(params.unsigned(multiplier)))
}

/// A team's gate base by its average price (`CalcGateReceiptsBaseFromTeamValue`): its value
/// base, in pounds a 768th, by 1536, a word.
pub(super) fn gate_base(price: u16) -> Result<u16, GateError> {
    let step = price.to_le_bytes()[0];
    let index = VALUE_INDICES
        .get(usize::from(step))
        .filter(|_| step.cast_signed() >= 0)
        .ok_or(GateError::Price(price))?;
    let base = VALUE_BASES[usize::from(index.cast_unsigned())];
    let quotient = low_word(u32::from(base) * THOUSAND / GATE_BASE.0);
    Ok(low_word(u32::from(quotient) * GATE_BASE.1))
}

/// A team's valued players' prices.
fn prices(team: &MatchTeam) -> Prices {
    std::array::from_fn(|slot| team.price(slot).cast_unsigned())
}

/// The career club's valued players' prices.
fn club_prices(state: &CareerState) -> Result<Prices, GateError> {
    Ok(prices(&state.club_team()?))
}

/// `a` plus `b`, saturated to a 32-bit word (`careerSaturatingAdd`).
pub(crate) fn saturating_add(a: i32, b: i64) -> i32 {
    let sum = (i64::from(a) + b).clamp(i64::from(i32::MIN), i64::from(i32::MAX));
    i32::try_from(sum).expect("clamped to a word")
}

/// The low word of `value`.
fn low_word(value: u32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// The low half of `value`, signed (a C cast to `int16_t`).
fn low_half(value: i32) -> i16 {
    low_word(value.cast_unsigned()).cast_signed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finances::NoWorldMoney;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_competition::tournament::STATE_LEN;
    use openswos_sim::CAREER_RECORD_LEN;

    fn state() -> CareerState {
        let scalars = CareerScalars {
            current_match_players: (0..32).collect(),
            total_team_value: 4_000_000,
            team_value_divisor: 10,
            new_balance: 100,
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

    fn cup(kind: i16, legs: u16) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        let [low, high] = kind.to_le_bytes();
        competition.set_comp_slot(low);
        competition.set_slot_id(high);
        competition.set_competition_type(CUP_TYPE);
        competition.set_num_rounds(3);
        competition.set_current_round_index(2);
        competition.set_cup_round_legs(2, legs);
        competition
    }

    fn money(
        state: &mut CareerState,
        competition: &RunningCompetition,
        (home, opponent): (Side<'_>, Side<'_>),
    ) -> Result<GateTrace, GateError> {
        let tournament = TournamentState::from_image(&[0; STATE_LEN]);
        let played = Match {
            competition,
            tournament: &tournament,
            home,
            opponent,
        };
        match_money(state, &CareerParams::default(), &mut NoWorldMoney, &played)
    }

    #[test]
    fn a_cup_final_s_home_gate_is_paid_twice() {
        let opponent = MatchTeam::selected(&[0; openswos_sim::RECORD_LEN]);
        let mut state = state();
        let competition = cup(CUP, TWO_LEGS);
        money(
            &mut state,
            &competition,
            (Side::Club, Side::Team(&opponent)),
        )
        .expect("paid");
        // The club's value 4,000,000 / 4000 × 6000, the opponent's base (price 0: 25
        // thousand, 32 × 1536 = 49,152) / 4000 × 6000; by 16 over 10; the final's 400 %, in
        // a word; twice, by 16.
        let club = 1000 * 6000;
        let other = 12 * 6000;
        let factor = (club + other) / 16 / 10;
        let round = factor * 400 / 100 % 0x1_0000;
        let gate = round * 2 * 16;
        assert_eq!(state.scalars.gate_receipts, gate);
        assert_eq!(state.scalars.new_balance, 100 + gate);
        assert_eq!(state.season.match_receipts, 2, "a paid gate counts twice");
    }

    #[test]
    fn an_away_gate_is_none_and_a_first_leg_s_the_factor() {
        let opponent = MatchTeam::selected(&[0; openswos_sim::RECORD_LEN]);
        let mut state = state();
        let competition = cup(CUP, TWO_LEGS);
        money(
            &mut state,
            &competition,
            (Side::Team(&opponent), Side::Club),
        )
        .expect("away");
        assert_eq!(state.scalars.gate_receipts, 0);
        assert_eq!(state.season.match_receipts, 0);
        let competition = cup(FOURTH_CUP, 1);
        money(
            &mut state,
            &competition,
            (Side::Team(&opponent), Side::Club),
        )
        .expect("unpaid");
        assert!(state.scalars.gate_receipts > 0, "the factor, home or not");
        assert_eq!(state.season.match_receipts, 1);
    }

    #[test]
    fn a_national_manager_s_match_moves_nothing() {
        let mut state = state();
        state.scalars.is_national_selector = 1;
        let before = state.clone();
        let competition = cup(0x77, TWO_LEGS);
        assert_eq!(
            money(&mut state, &competition, (Side::Club, Side::Club)),
            Ok(GateTrace::default())
        );
        assert_eq!(state, before);
    }

    #[test]
    fn upstream_s_halts_are_its_reasons() {
        let mut state = state();
        let competition = cup(0x177, TWO_LEGS);
        assert_eq!(
            money(&mut state, &competition, (Side::Club, Side::Club)),
            Err(GateError::Halt(0x9277)),
            "an unknown type, its low byte"
        );
        state.scalars.team_value_divisor = 0;
        let competition = cup(CUP, TWO_LEGS);
        assert_eq!(
            money(&mut state, &competition, (Side::Club, Side::Club)),
            Err(GateError::Halt(FACTOR_HALT)),
            "a zero divisor"
        );
        assert_eq!(
            money(&mut state, &cup(CUP, TWO_LEGS), (Side::Club, Side::Club)),
            Err(GateError::Halt(FACTOR_HALT)),
            "the club on both sides: past a word"
        );
        state.scalars.team_value_divisor = 10;
        let mut competition = cup(CUP, TWO_LEGS);
        competition.set_competition_type(LEAGUE_TYPE);
        let opponent = MatchTeam::selected(&[0; openswos_sim::RECORD_LEN]);
        assert_eq!(
            money(
                &mut state,
                &competition,
                (Side::Club, Side::Team(&opponent))
            ),
            Err(GateError::Halt(NOT_A_CUP_HALT))
        );
    }

    #[test]
    fn a_factor_of_a_word_is_kept_past_it_halts() {
        let mut state = state();
        state.scalars.team_value_divisor = 1;
        let word = u32::from(u16::MAX);
        assert_eq!(factor(&state, word << GATE_SHIFT), Ok(word));
        assert_eq!(
            factor(&state, (word + 1) << GATE_SHIFT),
            Err(GateError::Halt(FACTOR_HALT))
        );
    }

    #[test]
    fn a_gate_base_is_its_price_s_value() {
        assert_eq!(gate_base(0), Ok(49_152), "25 thousand");
        assert_eq!(gate_base(0x80), Err(GateError::Price(0x80)));
        assert_eq!(saturating_add(i32::MAX, 1), i32::MAX);
        assert_eq!(saturating_add(i32::MIN, -1), i32::MIN);
        assert_eq!(low_half(0x1_8000), i16::MIN);
    }
}
