//! The career club's wages (docs/PLAN.md M7 #2c; upstream src/career_status.c, src/teams.c): a
//! club player's age-adjusted form (`GetAgeAdjustedPlayerFormFactor`) and displayed value
//! (`GetDisplayedPlayerValue`, the club's path), his value's base
//! (`GetAvgTeamValueBaseForCurrentPlayer`), his weekly wage (`Career_UpdatePlayerWeeklyWageCache`:
//! a trialist's and a reserve's share, the scale, the career params' percent), the club's total
//! (`recalcTotalWeeklyWages`) and a player's wage removed
//! (`Career_RemovePlayerWeeklyWageAndRecalcWeeklyWages`).
//!
//! The club is the career's (`_selTeamNumber`'s record, `_careerTeam`, and its line-up,
//! `_currentMatchPlayers`). A wage reckoned reads the player where upstream's `GetPlayer`
//! reaches him (`CareerState::club_players`: the menus' current team's copy when it is the
//! club, `_currentTeamNumber`, `_currentTeam`); the other functions take the club's players
//! their caller reads.

use thiserror::Error;

use openswos_career_params_json_resource::UnsignedKnob;

use super::params::CareerParams;
use super::state::{CareerState, CareerStateError};
use super::tables::{FORM_DIVISORS, VALUE_BASES, VALUE_INDICES};
use openswos_sim::{CAREER_LINE_UP, IN_FORM, MatchTeam, RESERVE, TRIALIST};

/// The fewest a displayed value is.
const FEWEST_VALUE: i16 = 1;

/// The most a displayed value is (`0x50`).
const MOST_VALUE: u16 = 80;

/// A value base's unit, in pounds (thousands).
const THOUSAND: u32 = 1000;

/// The divisor of a wage's scale (`768`: the original's 96 a 768th of the value).
const WAGE_DIVISOR: u32 = 768;

/// A percent's whole.
const PERCENT: u32 = 100;

/// What a world's components say of a player's wage (src/squad_extras.c, src/bteam.c): none in
/// a world without them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WageFacts {
    /// One of a world club's own players past its 16 while he is its
    /// (`SquadExtras_IsOwnExtra`): a reserve's share.
    pub own_extra: bool,
    /// Called up to the club's B team for one match (`BTeam_CalledKind` 1): no wage.
    pub match_call_up: bool,
}

/// Why a wage cannot be reckoned (upstream reads past its tables and arrays, or divides by
/// zero).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum WageError {
    /// A player's record past the club's 32.
    #[error("the player of record {0} is past the club's")]
    Player(usize),
    /// A player's price past the form divisors' steps.
    #[error("the player of record {slot} has a price {price} past the steps")]
    Price {
        /// The player's record.
        slot: usize,
        /// His price byte.
        price: u8,
    },
    /// The club's form modifiers (`_playerFormModifiers`) or wages
    /// (`_weeklyWageByPlayerIndex`) not of the club's records.
    #[error("the club's form modifiers or wages hold {0} entries")]
    Entries(usize),
    /// The wages' scale's divisor (`_wageScalingDivisor`) is zero.
    #[error("the wages' divisor is zero")]
    Divisor,
    /// The club holds more players than its line-up's places (`_careerNumPlayers`).
    #[error("the club holds {0} players")]
    Players(u16),
    /// A line-up place's player record past the club's wages.
    #[error("line-up place {place} fields record {record}")]
    LineUp {
        /// The place.
        place: usize,
        /// The record it fields.
        record: u8,
    },
    /// A trialist's or a reserve's wage while the menus show the club: upstream reads his form
    /// modifier by the distance of the current team's copy of him from the club's record (an
    /// address of the build's layout).
    #[error("the player of record {0} shown: his form modifier is the build's layout's")]
    ShownModifier(usize),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// The age-adjusted form of the club's player of record `slot`
/// (`GetAgeAdjustedPlayerFormFactor`): his form (a trialist's and a reserve's the club's
/// modifier for him, twice; another's twice when he is in form) over his price step's divisor,
/// towards zero.
///
/// # Errors
///
/// [`WageError::Player`], [`WageError::Price`] past the steps, [`WageError::Entries`] when
/// the modifiers are not the club's.
pub fn age_adjusted_form(
    state: &CareerState,
    club: &MatchTeam,
    slot: usize,
) -> Result<i16, WageError> {
    let price = step(club, slot)?;
    let divisor = FORM_DIVISORS[usize::from(price)];
    let form = club.form(slot).cast_unsigned();
    let value = if form == TRIALIST || form == RESERVE {
        let modifiers = &state.scalars.player_form_modifiers;
        let modifier = modifiers
            .get(slot)
            .filter(|_| modifiers.len() == CAREER_LINE_UP)
            .ok_or(WageError::Entries(modifiers.len()))?;
        i16::from(modifier.cast_signed()) << 1
    } else if club.position_and_face(slot) & IN_FORM != 0 {
        i16::from(form.cast_signed()) << 1
    } else {
        i16::from(form.cast_signed())
    };
    Ok(value / i16::from(divisor))
}

/// The displayed value of the club's player of record `slot` (`GetDisplayedPlayerValue`, a
/// player of the career club's: 1 to 80): his price step's value index, plus his age-adjusted
/// form.
///
/// # Errors
///
/// As [`age_adjusted_form`].
pub fn displayed_value(
    state: &CareerState,
    club: &MatchTeam,
    slot: usize,
) -> Result<u16, WageError> {
    let form = age_adjusted_form(state, club, slot)?;
    let index = VALUE_INDICES[usize::from(step(club, slot)?)];
    let value = i16::from(index.cast_unsigned()).wrapping_add(form);
    if value < FEWEST_VALUE {
        return Ok(FEWEST_VALUE.cast_unsigned());
    }
    Ok(value.cast_unsigned().min(MOST_VALUE))
}

/// The base of the club's player of record `slot`'s value, in thousands of pounds
/// (`GetAvgTeamValueBaseForCurrentPlayer`): his displayed value's.
///
/// # Errors
///
/// As [`displayed_value`].
pub fn value_base(state: &CareerState, club: &MatchTeam, slot: usize) -> Result<u16, WageError> {
    let value = displayed_value(state, club, slot)?;
    Ok(VALUE_BASES[usize::from(value)])
}

/// The club's player of record `slot`'s price step, within the form divisors'.
fn step(club: &MatchTeam, slot: usize) -> Result<u8, WageError> {
    if slot >= CAREER_LINE_UP {
        return Err(WageError::Player(slot));
    }
    let price = club.price(slot).cast_unsigned();
    if usize::from(price) >= FORM_DIVISORS.len() {
        return Err(WageError::Price { slot, price });
    }
    Ok(price)
}

/// What reckons the career club's players' wages again as their matches change them: the career's
/// params, and what its world says of each ([`WageFacts`]).
pub trait ClubWages {
    /// The weekly wage of the club's player of record `slot` reckoned again ([`update_wage`]).
    ///
    /// # Errors
    ///
    /// As [`update_wage`].
    fn reckon(&self, state: &mut CareerState, slot: usize) -> Result<(), WageError>;
}

/// The wages of a world that says nothing of its players.
impl ClubWages for CareerParams {
    fn reckon(&self, state: &mut CareerState, slot: usize) -> Result<(), WageError> {
        update_wage(state, self, slot, WageFacts::default())
    }
}

/// The weekly wage of the club's player of record `slot` reckoned, kept in the club's wages,
/// and the club's weekly wages totalled again (`Career_UpdatePlayerWeeklyWageCache`): his
/// displayed value's base (a trialist's `wage_trialist_pct` of it, a reserve's or a world
/// club's own extra's `wage_reserve_pct`), in pounds a 768th, by `wage_scale` over the
/// scale's divisor, in a word, by `wage_pct`; none when the B team calls him up for a match.
///
/// # Errors
///
/// As [`displayed_value`]; [`WageError::ShownModifier`], [`WageError::Divisor`], and as
/// [`total_wages`]. The state is left.
pub fn update_wage(
    state: &mut CareerState,
    params: &CareerParams,
    slot: usize,
    facts: WageFacts,
) -> Result<(), WageError> {
    let club = state.club_players()?;
    if slot >= CAREER_LINE_UP {
        return Err(WageError::Player(slot));
    }
    let form = club.form(slot).cast_unsigned();
    if state.club_players_in_current() && (form == TRIALIST || form == RESERVE) {
        return Err(WageError::ShownModifier(slot));
    }
    let base = value_base(state, &club, slot)?;
    let share = if form == TRIALIST {
        Some(UnsignedKnob::WageTrialistPct)
    } else if form == RESERVE || facts.own_extra {
        Some(UnsignedKnob::WageReservePct)
    } else {
        None
    };
    let base = share.map_or(base, |knob| {
        low_word(u32::from(base) * u32::from(params.unsigned(knob)) / PERCENT)
    });
    let divisor = u32::from(state.scalars.wage_scaling_divisor);
    if divisor == 0 {
        return Err(WageError::Divisor);
    }
    let scaled = u32::from(base) * THOUSAND / WAGE_DIVISOR;
    let scaled = scaled.wrapping_mul(u32::from(params.unsigned(UnsignedKnob::WageScale))) / divisor;
    // Upstream applies `wage_pct` only when it is not 100: the same, a word's by 100 fitting.
    let wage =
        u32::from(low_word(scaled)) * u32::from(params.unsigned(UnsignedKnob::WagePct)) / PERCENT;
    let wage = if facts.match_call_up { 0 } else { wage };
    set_wage(state, slot, wage.cast_signed())
}

/// The wage of the club's player of record `slot` removed, and the club's weekly wages
/// totalled again (`Career_RemovePlayerWeeklyWageAndRecalcWeeklyWages`).
///
/// # Errors
///
/// [`WageError::Player`] past the club's records, [`WageError::Entries`] when the wages are
/// not the club's; as [`total_wages`]. The state is left.
pub fn remove_wage(state: &mut CareerState, slot: usize) -> Result<(), WageError> {
    set_wage(state, slot, 0)
}

/// The wage of the club's player of record `slot` set to `wage`, and the club's weekly wages
/// totalled again; the state left on an error.
fn set_wage(state: &mut CareerState, slot: usize, wage: i32) -> Result<(), WageError> {
    if slot >= CAREER_LINE_UP {
        return Err(WageError::Player(slot));
    }
    let mut wages = state.scalars.weekly_wage_by_player_index.clone();
    let entries = wages.len();
    match wages.get_mut(slot) {
        Some(entry) if entries == CAREER_LINE_UP => *entry = wage,
        Some(_) | None => return Err(WageError::Entries(entries)),
    }
    let total = total_wages(state, &wages)?;
    state.scalars.weekly_wage_by_player_index = wages;
    state.scalars.weekly_player_wages = total;
    Ok(())
}

/// The club's weekly wages (`recalcTotalWeeklyWages`): the wages of the players the first
/// `_careerNumPlayers` places of its order field (upstream's `GetPlayerAtIndex`'s: its line-up,
/// the menus' positions when they show the club, `CareerState::club_order`), in a 32-bit word
/// that wraps.
///
/// # Errors
///
/// [`WageError::Players`] past the order's places, [`WageError::LineUp`] when a place fields a
/// record past the wages.
pub fn total_wages(state: &CareerState, wages: &[i32]) -> Result<u32, WageError> {
    let players = state.scalars.career_num_players;
    let line_up = state.club_order();
    let places = line_up
        .get(..usize::from(players))
        .ok_or(WageError::Players(players))?;
    places
        .iter()
        .enumerate()
        .try_fold(0i32, |total, (place, &record)| {
            let wage = wages
                .get(usize::from(record))
                .ok_or(WageError::LineUp { place, record })?;
            Ok(total.wrapping_add(*wage))
        })
        .map(i32::cast_unsigned)
}

/// The low word of `value`.
fn low_word(value: u32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Contests, Markets, SeasonTotals, Teams};
    use openswos_career_save_resource::CareerScalars;
    use openswos_sim::{CAREER_RECORD_LEN, PLAYER_LEN, RECORD_LEN};

    /// A player record's price and form bytes, and its position-and-face byte.
    const PRICE: usize = 32;
    const FORM: usize = 37;
    const FACE: usize = 26;

    /// The first player record's offset in the club's.
    const FIRST: usize = RECORD_LEN - PLAYER_LEN * 16;

    /// The club's number (the menus' current team none).
    const CLUB: u16 = 0x0B01;

    fn career(players: u16) -> CareerState {
        let scalars = CareerScalars {
            sel_team_number: CLUB,
            current_match_players: (0..32).collect(),
            player_positions: (0..32).collect(),
            career_num_players: players,
            player_form_modifiers: vec![0; 32],
            weekly_wage_by_player_index: vec![0; 32],
            wage_scaling_divisor: 1,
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

    fn set(state: &mut CareerState, slot: usize, at: usize, byte: u8) {
        state.club[FIRST + slot * PLAYER_LEN + at] = byte;
    }

    #[test]
    fn a_form_is_halved_or_more_by_the_price() {
        let mut state = career(2);
        set(&mut state, 0, FORM, 9);
        set(&mut state, 0, PRICE, 0);
        let club = state.club_team().expect("the club");
        assert_eq!(age_adjusted_form(&state, &club, 0), Ok(2), "9 / 4");
        set(&mut state, 0, FACE, IN_FORM);
        set(&mut state, 0, PRICE, 49);
        let club = state.club_team().expect("the club");
        assert_eq!(age_adjusted_form(&state, &club, 0), Ok(1), "18 / 15");
        set(&mut state, 0, FORM, (-9i8).cast_unsigned());
        let club = state.club_team().expect("the club");
        assert_eq!(age_adjusted_form(&state, &club, 0), Ok(-1), "towards zero");
        set(&mut state, 0, FORM, TRIALIST);
        state.scalars.player_form_modifiers[0] = 30;
        let club = state.club_team().expect("the club");
        assert_eq!(
            age_adjusted_form(&state, &club, 0),
            Ok(4),
            "the modifier, twice"
        );
    }

    #[test]
    fn a_price_past_the_steps_is_refused() {
        let mut state = career(2);
        set(&mut state, 3, PRICE, 50);
        let club = state.club_team().expect("the club");
        assert_eq!(
            displayed_value(&state, &club, 3),
            Err(WageError::Price { slot: 3, price: 50 })
        );
        assert_eq!(
            displayed_value(&state, &club, 32),
            Err(WageError::Player(32))
        );
    }

    #[test]
    fn a_displayed_value_is_within_1_and_80() {
        let mut state = career(2);
        set(&mut state, 0, PRICE, 49);
        set(&mut state, 0, FORM, 120);
        let club = state.club_team().expect("the club");
        assert_eq!(displayed_value(&state, &club, 0), Ok(MOST_VALUE));
        set(&mut state, 0, PRICE, 0);
        set(&mut state, 0, FORM, (-100i8).cast_unsigned());
        let club = state.club_team().expect("the club");
        assert_eq!(displayed_value(&state, &club, 0), Ok(1));
    }

    #[test]
    fn a_wage_is_its_value_s_base_scaled() {
        let mut state = career(3);
        state.scalars.current_match_players[0] = 5;
        set(&mut state, 5, PRICE, 10);
        state.scalars.weekly_wage_by_player_index[1] = 7;
        let params = CareerParams::default();
        update_wage(&mut state, &params, 5, WageFacts::default()).expect("a wage");
        // Value index 23: its base 130 (thousands), × 1000 / 768 × 96.
        let wage = 130 * 1000 / 768 * 96;
        assert_eq!(state.scalars.weekly_wage_by_player_index[5], wage);
        assert_eq!(
            state.scalars.weekly_player_wages,
            (wage + 7).cast_unsigned()
        );
        let facts = WageFacts {
            own_extra: true,
            match_call_up: false,
        };
        update_wage(&mut state, &params, 5, facts).expect("a wage");
        let reserve = 130 * 66 / 100 * 1000 / 768 * 96;
        assert_eq!(state.scalars.weekly_wage_by_player_index[5], reserve);
        let facts = WageFacts {
            own_extra: false,
            match_call_up: true,
        };
        update_wage(&mut state, &params, 5, facts).expect("a wage");
        assert_eq!(state.scalars.weekly_wage_by_player_index[5], 0);
        assert_eq!(state.scalars.weekly_player_wages, 7);
    }

    #[test]
    fn a_wage_reads_the_menus_copy_of_the_club_when_it_shows_it() {
        let mut state = career(3);
        state.scalars.current_team_number = CLUB;
        set(&mut state, 5, PRICE, 10);
        let params = CareerParams::default();
        update_wage(&mut state, &params, 5, WageFacts::default()).expect("a wage");
        // The copy's player: price 0, value index 5, its base 25 (thousands).
        let wage = 25 * 1000 / 768 * 96;
        assert_eq!(state.scalars.weekly_wage_by_player_index[5], wage);
        state.teams.current[FIRST + 5 * PLAYER_LEN + FORM] = TRIALIST;
        assert_eq!(
            update_wage(&mut state, &params, 5, WageFacts::default()),
            Err(WageError::ShownModifier(5))
        );
        assert_eq!(
            update_wage(&mut state, &params, 32, WageFacts::default()),
            Err(WageError::Player(32))
        );
        // The total by the menus' positions, not the line-up (its third place another's).
        state.scalars.player_positions = vec![5, 0, 0];
        state.scalars.current_match_players[2] = 9;
        state.scalars.weekly_wage_by_player_index[9] = 3;
        assert_eq!(
            total_wages(&state, &state.scalars.weekly_wage_by_player_index),
            Ok(wage.cast_unsigned())
        );
        state.scalars.current_team_number = 0;
        assert_eq!(
            total_wages(&state, &state.scalars.weekly_wage_by_player_index),
            Ok(3)
        );
    }

    #[test]
    fn a_wage_removed_leaves_the_others() {
        let mut state = career(2);
        state.scalars.weekly_wage_by_player_index[0] = 4;
        state.scalars.weekly_wage_by_player_index[1] = 6;
        remove_wage(&mut state, 1).expect("removed");
        assert_eq!(state.scalars.weekly_player_wages, 4);
        assert_eq!(remove_wage(&mut state, 32), Err(WageError::Player(32)));
    }

    #[test]
    fn a_line_up_past_the_wages_is_refused_and_the_state_left() {
        let mut state = career(33);
        let before = state.clone();
        assert_eq!(remove_wage(&mut state, 0), Err(WageError::Players(33)));
        assert_eq!(state, before);
        let mut state = career(2);
        state.scalars.current_match_players[1] = 40;
        state.scalars.wage_scaling_divisor = 0;
        let params = CareerParams::default();
        assert_eq!(
            update_wage(&mut state, &params, 0, WageFacts::default()),
            Err(WageError::Divisor)
        );
        state.scalars.wage_scaling_divisor = 1;
        assert_eq!(
            update_wage(&mut state, &params, 0, WageFacts::default()),
            Err(WageError::LineUp {
                place: 1,
                record: 40
            })
        );
    }
}
