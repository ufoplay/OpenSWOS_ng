//! The season's money at its start (docs/PLAN.md M7 #9b1; upstream src/career_status.c
//! `Career_InitializeNewSeasonFinances`, `careerWeeksOfWages`): the players' wages reckoned
//! again, the old balance the new one, the world's period begun, the season's totals cleared;
//! the sponsor (the params' weeks of wages, or the original's random one by the club's value
//! base); the competition bonuses (the European cup's and the league's trophy points by their
//! pounds, the params' league money); the bonuses and the starting balance into the balance.

use openswos_career_params_json_resource::{PerDivisionKnob, UnsignedKnob};
use openswos_rng::Rng;

use super::{SeasonMoneyError, THOUSAND, slot, value_base};
use crate::finances::WorldMoney;
use crate::gate::saturating_add;
use crate::params::{CareerParams, DIVISIONS};
use crate::roster::WorldSquad;
use crate::state::CareerState;
use crate::wages::update_wage;
use openswos_competition::value::average_price;

/// The sponsor's mode of the params' weeks of wages every season (`sponsorship_mode` 1).
const WEEKS_SPONSOR: u16 = 1;

/// The most a sponsor of the params' weeks pays, in pounds.
const WEEKS_SPONSOR_MOST: i32 = 10_000_000;

/// The most the params' league money pays, in pounds.
const LEAGUE_MONEY_MOST: i32 = 12_000_000;

/// The draw (`Rand2()`) below which a club of no sponsor finds one (`< 0x20`: 1 in 8).
const NEW_SPONSOR: u16 = 0x20;

/// A new sponsor's level's most (`0x10`).
const NEW_SPONSOR_LEVEL: u16 = 0x10;

/// A sponsor's level's draw's bits (`& 0x1F`), plus one: 1 to 32.
const LEVEL_BITS: u16 = 0x1F;

/// The most a sponsor's value base by its level pays, in thousands, and the steps of a hundred
/// a draw (`& 0xF`) takes off it.
const SPONSOR_MOST: u32 = 10_000;

/// See [`SPONSOR_MOST`].
const SPONSOR_STEP: u32 = 100;

/// See [`SPONSOR_MOST`].
const SPONSOR_STEP_BITS: u16 = 0xF;

/// The European slot's index of another confederation's cups, of a world's group contest, of
/// another confederation's tie (`_euroCupSlotIndex` 7, 9, 8); a world's qualifying ties' first
/// (4: 4 to 6 a qualifying tie into the cup of index 0 to 2).
const OTHER_CUPS: u16 = 7;

/// See [`OTHER_CUPS`].
const GROUP_CONTEST: u16 = 9;

/// See [`OTHER_CUPS`].
const CONTI_TIE: u16 = 8;

/// See [`OTHER_CUPS`].
const QUALIFYING_TIES: u16 = 4;

/// The European cups' tiers: the Cup Winners' Cup's, the UEFA Cup's (the European Cup's and
/// the Copa Libertadores' any other).
const CUP_WINNERS_TIER: u16 = 1;

/// See [`CUP_WINNERS_TIER`].
const UEFA_TIER: u16 = 2;

/// A European cup's trophy points' pounds: the Cup Winners' Cup's, the UEFA Cup's (twice), the
/// European Cup's (by twice the points).
const EUROPEAN_POUNDS: (u32, u32, u32) = (62_644, 41_668, 50_011);

/// The league's trophy points' pounds by the club's division: the top's (by twice the points,
/// `0x84D0`), the second's (`0x7E61`), the third's, the rest's.
const LEAGUE_POUNDS: [u32; DIVISIONS] = [34_000, 32_353, 16_667, 11_112];

/// What a world says of the season's European term (`Career_InitializeNewSeasonFinances`'s
/// European cup's bonus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EuropeanTerm {
    /// Whether the club plays a continental cup this season (`_quaternaryCompetitionPtr`).
    pub playing: bool,
    /// Whether a world's UEFA prizes pay it instead (`UefaPrize_SkipSeasonStartTerm`).
    pub prizes_pay: bool,
    /// The trophy tier of another confederation's tie (`Conti_TrophyTier`: none for -1).
    pub conti_tier: Option<u16>,
}

/// The season's money at its start (`Career_InitializeNewSeasonFinances`): each of the club's
/// players' wage reckoned again, the last first ([`update_wage`]); the old balance the new
/// one, the world's period begun ([`WorldMoney::start_period`]), the season's purchases, sales,
/// wages, running costs, gates and sponsorship cleared. The sponsor: under the params' weeks
/// mode, its division's weeks of wages (at most 10,000,000) into the balance, saturating; else,
/// staying at the club, a sponsor of level 1 to 32 by the second generator (a club of none
/// finds one by 1 in 8, of level at most 16, an additional investment), none past its level,
/// the club's value base by it in thousands (past 10,000 thousand, 10,000 less a drawn
/// hundreds). The competition bonuses (staying at the club): the European cup's trophy points by
/// its tier's pounds, unless the world's prizes pay it; the league's by its division's; then
/// the params' league money, its division's weeks of wages (at most 12,000,000), saturating.
/// The bonuses and the starting balance into the balance; the totals to be reset, the club's
/// business clear.
///
/// Faithful to the original: the balance wraps but for the params' sums, and a sponsor's level
/// is kept as the factor even when it pays nothing.
///
/// # Errors
///
/// A [`SeasonMoneyError`] (a wage's, a slot's, the club's value past the steps'); the state is
/// left (the generator moved).
pub fn new_season_finances<M: WorldMoney, W: WorldSquad>(
    state: &mut CareerState,
    params: &CareerParams,
    (money, squad): (&mut M, &mut W),
    european: EuropeanTerm,
    rng: &mut Rng,
) -> Result<(), SeasonMoneyError> {
    let mut next = state.clone();
    let [low, high] = next
        .scalars
        .career_num_players
        .wrapping_sub(1)
        .to_le_bytes();
    let last = i16::from_le_bytes([low, high]);
    for slot in (0..=last).rev() {
        let slot = usize::try_from(slot).expect("not below zero");
        let facts = squad.wage_facts(&next, slot);
        update_wage(&mut next, params, slot, facts)?;
    }
    next.scalars.old_balance = next.scalars.new_balance;
    money.start_period(&mut next);
    let scalars = &mut next.scalars;
    scalars.player_purchases = 0;
    scalars.player_sales = 0;
    scalars.player_wages_bill = 0;
    scalars.general_running_costs = 0;
    scalars.gate_receipts = 0;
    scalars.sensisoft_plc_sponsorship = 0;
    let division = usize::from(scalars.current_division_index).min(DIVISIONS - 1);
    let wages = scalars.weekly_player_wages.cast_signed();
    if params.unsigned(UnsignedKnob::SponsorshipMode) == WEEKS_SPONSOR {
        let weeks = params.per_division(PerDivisionKnob::SponsorshipWeeks)[division];
        let sponsorship = weeks_of_wages(wages, weeks, WEEKS_SPONSOR_MOST);
        scalars.additional_investments = 0;
        scalars.sensisoft_plc_sponsorship = sponsorship;
        scalars.sensisoft_plc_sponsorship_factor = u16::from(sponsorship > 0);
        scalars.new_balance = saturating_add(scalars.new_balance, i64::from(sponsorship));
    } else if scalars.staying_in_old_club != 0 {
        sponsor(&mut next, rng)?;
    }
    bonuses(&mut next, params, european)?;
    *state = next;
    Ok(())
}

/// The original's random sponsor, staying at the club: of its level so far, else one found by
/// 1 in 8 of level at most 16 (an additional investment); a level drawn of 1 to 32, none past
/// the sponsor's; the club's value base (of its players' average price) by the level, in
/// thousands, a drawn 10,000 less hundreds past 10,000.
fn sponsor(state: &mut CareerState, rng: &mut Rng) -> Result<(), SeasonMoneyError> {
    state.scalars.additional_investments = 0;
    let mut level = state.scalars.sensisoft_plc_sponsorship_factor;
    if level == 0 {
        if rng.rand2() >= NEW_SPONSOR {
            return Ok(());
        }
        level = NEW_SPONSOR_LEVEL;
        state.scalars.additional_investments = 1;
    }
    let drawn = (rng.rand2() & LEVEL_BITS) + 1;
    state.scalars.sensisoft_plc_sponsorship_factor = 0;
    if drawn > level {
        return Ok(());
    }
    state.scalars.sensisoft_plc_sponsorship_factor = drawn;
    let club = state.club_team()?;
    let prices = std::array::from_fn(|slot| club.price(slot).cast_unsigned());
    let base = u32::from(value_base(average_price(&prices))?);
    let mut pounds = base * u32::from(drawn);
    if pounds > SPONSOR_MOST {
        pounds = SPONSOR_MOST - u32::from(rng.rand2() & SPONSOR_STEP_BITS) * SPONSOR_STEP;
    }
    let pounds = (pounds * THOUSAND).cast_signed();
    let scalars = &mut state.scalars;
    scalars.sensisoft_plc_sponsorship = pounds;
    scalars.new_balance = scalars.new_balance.wrapping_add(pounds);
    Ok(())
}

/// The season's competition bonuses into the balance with the starting balance (a copy kept);
/// the totals to be reset, the club's business clear.
fn bonuses(
    state: &mut CareerState,
    params: &CareerParams,
    european: EuropeanTerm,
) -> Result<(), SeasonMoneyError> {
    let scalars = &state.scalars;
    let staying = scalars.staying_in_old_club != 0;
    let points = |bytes: &[u8]| -> Result<u16, SeasonMoneyError> {
        Ok(i16::from(slot(bytes)?.tournament().avg_skill().cast_signed()).cast_unsigned())
    };
    let thousands = |pounds: u32| (pounds / THOUSAND * THOUSAND).cast_signed();
    let mut total: i32 = 0;
    if staying && european.playing && !european.prizes_pay {
        let points = points(&scalars.euro_cups_competition_context)?;
        let index = scalars.euro_cup_slot_index;
        let tier = match index {
            OTHER_CUPS => CUP_WINNERS_TIER,
            GROUP_CONTEST => UEFA_TIER,
            CONTI_TIE => european.conti_tier.unwrap_or(CUP_WINNERS_TIER),
            _ if index >= QUALIFYING_TIES => index - QUALIFYING_TIES,
            _ => index,
        };
        let (cup_winners, uefa, european_cup) = EUROPEAN_POUNDS;
        let pounds = match tier {
            CUP_WINNERS_TIER => u32::from(points) * cup_winners,
            UEFA_TIER => (u32::from(points) * uefa) << 1,
            _ => u32::from(points << 1) * european_cup,
        };
        total = total.wrapping_add(thousands(pounds));
    }
    let division = usize::from(scalars.current_division_index);
    if staying {
        let points = points(&scalars.primary_competition_context)?;
        let pounds = match division {
            0 => u32::from(points << 1) * LEAGUE_POUNDS[0],
            1..DIVISIONS => u32::from(points) * LEAGUE_POUNDS[division],
            _ => u32::from(points) * LEAGUE_POUNDS[DIVISIONS - 1],
        };
        total = total.wrapping_add(thousands(pounds));
    }
    let weeks =
        params.per_division(PerDivisionKnob::LeagueDistributionWeeks)[division.min(DIVISIONS - 1)];
    if weeks != 0 {
        let wages = scalars.weekly_player_wages.cast_signed();
        let money = weeks_of_wages(wages, weeks, LEAGUE_MONEY_MOST);
        total = saturating_add(total, i64::from(money));
    }
    let scalars = &mut state.scalars;
    scalars.competition_bonuses = total;
    scalars.new_balance = scalars.new_balance.wrapping_add(total);
    scalars.starting_balance_copy = scalars.starting_balance;
    scalars.new_balance = scalars
        .new_balance
        .wrapping_add(scalars.starting_balance_copy);
    scalars.finance_totals_need_reset_flag = 1;
    scalars.club_business_active = 0;
    Ok(())
}

/// `weeks` weeks of `wages` weekly wages, in whole thousands, at most `most`
/// (`careerWeeksOfWages`): none for wages not above zero or no week.
fn weeks_of_wages(wages: i32, weeks: u16, most: i32) -> i32 {
    if wages <= 0 || weeks == 0 {
        return 0;
    }
    let weeks = i32::from(weeks);
    if wages > most / weeks {
        return most;
    }
    let thousand = i32::try_from(THOUSAND).expect("a thousand");
    wages * weeks / thousand * thousand
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finances::NoWorldMoney;
    use crate::roster::NoWorldSquad;
    use crate::roster::tests::{career, fixed};
    use openswos_career_params_json_resource::CareerParamsJsonFormat;
    use openswos_common::Importer;
    use openswos_competition::running::RunningCompetition;
    use openswos_competition::slot::{SLOT_LEN, SlotBuffer};
    use openswos_competition::tournament::TournamentState;
    use openswos_competitions_json_resource::CompetitionType;

    /// The params a world's file `text` sets.
    fn params_of(text: &[u8]) -> CareerParams {
        CareerParams::of(Some(&CareerParamsJsonFormat::import(text).expect("params")))
    }

    /// A slot whose trophy points are `points`.
    fn slot_of(points: u8) -> Vec<u8> {
        let mut tournament = TournamentState::default();
        tournament.set_avg_skill(points);
        let mut buffer = SlotBuffer::from_image(&[0; SLOT_LEN]);
        buffer.set_kind(CompetitionType::Tournament);
        buffer.store(&RunningCompetition::default(), &tournament);
        buffer.image().to_vec()
    }

    /// The fixture's club with `points` trophy points in its league and its European cup.
    fn club(points: u8) -> CareerState {
        let mut state = career();
        state.scalars.primary_competition_context = slot_of(points);
        state.scalars.euro_cups_competition_context = slot_of(points);
        state
    }

    /// `state`'s season money with the default world.
    fn run(
        state: &mut CareerState,
        params: &CareerParams,
        european: EuropeanTerm,
        rng: &mut Rng,
    ) -> Result<(), SeasonMoneyError> {
        new_season_finances(
            state,
            params,
            (&mut NoWorldMoney, &mut NoWorldSquad),
            european,
            rng,
        )
    }

    #[test]
    fn weeks_of_wages_are_whole_thousands_at_most_the_cap() {
        assert_eq!(weeks_of_wages(12_345, 3, WEEKS_SPONSOR_MOST), 37_000);
        assert_eq!(weeks_of_wages(0, 3, WEEKS_SPONSOR_MOST), 0);
        assert_eq!(weeks_of_wages(-5, 3, WEEKS_SPONSOR_MOST), 0);
        assert_eq!(weeks_of_wages(9, 0, WEEKS_SPONSOR_MOST), 0);
        assert_eq!(
            weeks_of_wages(5_000_001, 2, WEEKS_SPONSOR_MOST),
            WEEKS_SPONSOR_MOST
        );
    }

    #[test]
    fn the_params_sponsor_pays_its_division_s_weeks() {
        let mut state = club(0);
        state.scalars.current_division_index = 5;
        state.scalars.new_balance = 1_000;
        state.scalars.starting_balance = 2_000;
        state.scalars.player_sales = 7;
        let params = params_of(br#"{"sponsorship_mode": 1, "sponsorship_weeks": [1, 2, 3, 4]}"#);
        let mut rng = Rng::default();
        run(&mut state, &params, EuropeanTerm::default(), &mut rng).expect("the money");
        let scalars = &state.scalars;
        assert_eq!(scalars.old_balance, 1_000);
        let weeks = i32::try_from(scalars.weekly_player_wages).expect("wages") * 4 / 1_000 * 1_000;
        assert!(weeks > 0, "wages reckoned");
        assert_eq!(
            scalars.sensisoft_plc_sponsorship, weeks,
            "the last division's weeks of the wages reckoned again"
        );
        assert_eq!(scalars.sensisoft_plc_sponsorship_factor, 1);
        assert_eq!(scalars.new_balance, 1_000 + weeks + 2_000);
        assert_eq!(scalars.starting_balance_copy, 2_000);
        assert_eq!(
            (scalars.player_sales, scalars.finance_totals_need_reset_flag),
            (0, 1)
        );
        assert_eq!(rng, Rng::default(), "no draw");
    }

    #[test]
    fn a_club_of_no_sponsor_finds_one_by_a_draw() {
        let mut state = club(0);
        state.scalars.staying_in_old_club = 1;
        let params = CareerParams::default();
        let mut rng = fixed(NEW_SPONSOR.to_le_bytes()[0]);
        run(&mut state, &params, EuropeanTerm::default(), &mut rng).expect("the money");
        assert_eq!(
            (
                state.scalars.sensisoft_plc_sponsorship,
                state.scalars.additional_investments
            ),
            (0, 0),
            "a draw of 0x20 finds none"
        );
        let mut rng = fixed(0);
        run(&mut state, &params, EuropeanTerm::default(), &mut rng).expect("the money");
        assert_eq!(state.scalars.additional_investments, 1);
        assert_eq!(state.scalars.sensisoft_plc_sponsorship_factor, 1, "level 1");
        let club = state.club_team().expect("the club");
        let prices = std::array::from_fn(|slot| club.price(slot).cast_unsigned());
        let base = i32::from(value_base(average_price(&prices)).expect("a base"));
        assert_eq!(state.scalars.sensisoft_plc_sponsorship, base * 1_000);
    }

    #[test]
    fn the_bonuses_are_the_trophy_points_by_their_pounds() {
        let mut state = club(3);
        state.scalars.staying_in_old_club = 1;
        state.scalars.sensisoft_plc_sponsorship_factor = 1;
        state.scalars.current_division_index = 0;
        let params = CareerParams::default();
        let playing = EuropeanTerm {
            playing: true,
            ..EuropeanTerm::default()
        };
        let mut rng = fixed(u8::MAX);
        run(&mut state, &params, playing, &mut rng).expect("the money");
        // The European Cup's: 6 × 50,011 = 300,066; the top division's 6 × 34,000.
        assert_eq!(state.scalars.competition_bonuses, 300_000 + 204_000);
        state.scalars.euro_cup_slot_index = 5;
        state.scalars.current_division_index = 2;
        run(&mut state, &params, playing, &mut rng).expect("the money");
        // A qualifying tie into the Cup Winners' Cup: 3 × 62,644; the third division's.
        assert_eq!(state.scalars.competition_bonuses, 187_000 + 50_000);
        state.scalars.euro_cup_slot_index = CONTI_TIE;
        let tie = EuropeanTerm {
            conti_tier: Some(UEFA_TIER),
            ..playing
        };
        run(&mut state, &params, tie, &mut rng).expect("the money");
        assert_eq!(state.scalars.competition_bonuses, 250_000 + 50_000);
        let paid = EuropeanTerm {
            prizes_pay: true,
            ..playing
        };
        run(&mut state, &params, paid, &mut rng).expect("the money");
        assert_eq!(
            state.scalars.competition_bonuses, 50_000,
            "the prizes pay it"
        );
        state.scalars.staying_in_old_club = 0;
        run(&mut state, &params, playing, &mut rng).expect("the money");
        assert_eq!(state.scalars.competition_bonuses, 0, "a new club's none");
    }

    #[test]
    fn the_wages_are_reckoned_again_and_a_bad_slot_refused() {
        let mut state = club(0);
        state.scalars.primary_competition_context.clear();
        state.scalars.staying_in_old_club = 1;
        state.scalars.sensisoft_plc_sponsorship_factor = 1;
        let before = state.clone();
        let mut rng = fixed(u8::MAX);
        assert_eq!(
            run(
                &mut state,
                &CareerParams::default(),
                EuropeanTerm::default(),
                &mut rng
            ),
            Err(SeasonMoneyError::Slot(0))
        );
        assert_eq!(state, before, "left");
    }
}
