//! The clubs' offers for the career club's players (docs/PLAN.md M7 #6f; upstream
//! src/transfer_market.c `ProcessOfferExpiryCountdown`, `UpdateAndExpireTransferOffers`,
//! `GenerateRandomTransferOffers`, `CreateRandomTransferOfferForPlayer`,
//! `IsOfferTeamPlayerPairUnique`, `IsTeamEligibleForOfferByRefSkill`, `domesticBuyerEligible`,
//! `offerRuleA`, `PickRandomEligibleExtraPlayerOrdinal`,
//! `PickRandomEligibleSwapPlayerOrdinalFromTeam`, `CheckForTransferOffers`; src/teams.c
//! `SnapToNearestAvgTeamValueBase`, `Team_IsOutsideLeague`, `GetDisplayedPlayerValue`'s other
//! clubs' path): each week the offers' lives counted down and the expired gone; then, by the
//! second generator, from a drawn player of the club's on, each of its players (a listed one
//! more likely) may draw an offer from a club of its country or abroad that has his price among
//! its players' (a second player of the club's wanted, its own players offered in part
//! exchange, the cash its value's share, two raises to haggle to).
//!
//! Upstream keeps an offer's working values in globals (`_offerOrdinals`, `_offerValueBaseSum`,
//! `_offerTargetValueBase`, `_offerSwapValueBaseSum`, `_offerNegotiationStep2Amount`, the
//! position masks, the candidates' buffer) and counts its draws (`_offerSearchRetryCount`,
//! `_homeMarketRandomPickRetries`), which none of these units reads again: not kept.

use thiserror::Error;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_rng::Rng;
use openswos_world_rules_resource::BidRule;

use super::market::transfer_list::{self, TransferListError};
use super::market::{MarketError, remaining_pool_slots, remaining_swap_slots, remove_offer};
use super::params::CareerParams;
use super::state::{CareerState, CareerStateError, TRANSFER_OFFER_LEN, TRANSFER_OFFERS};
use super::tables::{VALUE_BASES, VALUE_INDICES};
use super::wages::{WageError, value_base};
use openswos_sim::{CAREER_LINE_UP, MatchTeam, PLAYERS, RECORD_LEN, StatusRules, unavailable};

/// The availability's mode of an offer's players (`IsPlayerInjured(…, -1)`): injuries and cards.
const OFFER_MODE: i16 = -1;

/// A player's position-and-face bit of being on loan (`PF_LOAN`).
const ON_LOAN: u8 = 0x02;

/// A trialist's form byte, a reserve's.
const TRIAL_FORMS: [u8; 2] = [0x9B, 0x9A];

/// The chance in 256 of an unlisted player's offer (`threshold = 1`).
const UNLISTED_CHANCE: u16 = 1;

/// A draw's shift.
const DRAW_SHIFT: u32 = 8;

/// The chance in 256 an offer wants another player, offers one in part exchange, offers a
/// second (`< 0x19`).
const MORE_CHANCE: u16 = 0x19;

/// The swap slots an offer of two wanted needs, the pool slots one of two offered.
const TWO_SLOTS: u16 = 2;

/// An offer's value's share, in percent: 85 and a draw of 35 (`× 0x23 >> 8 + 0x55`).
const SHARE: (u32, u16) = (0x23, 0x55);

/// A raise's share, in percent: 105 and a draw of 20 (`× 0x14 >> 8 + 0x69`).
const RAISE: (u32, u16) = (0x14, 0x69);

/// A percent's whole.
const PERCENT: u32 = 100;

/// The share of an offer's value its cash is at least, in percent, else none.
const CASH_FLOOR: u16 = 15;

/// The players the club may hold after a deal (`> 30` none).
const MOST_PLAYERS: i16 = 30;

/// The draws a pick of a player makes (`retries = 15`, one more).
const PICK_DRAWS: u16 = 16;

/// An offer's lives, by a draw of 16 (src/swos_data_bulk_imports.c `_offerLifespanTable`).
const LIFESPANS: [u8; 16] = [1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 4, 5, 6];

/// A draw of 16's mask.
const SIXTEENTHS: u16 = 0xF;

/// An offer record's offsets: the offering team (host word), the wanted players, the offered,
/// the cash and the raises (host words), its lives, its seen flag.
const PRIMARY_AT: usize = 2;

/// See [`PRIMARY_AT`].
const SECOND_AT: usize = 3;

/// See [`PRIMARY_AT`].
const SWAP_AT: usize = 4;

/// See [`PRIMARY_AT`].
const EXTRA_AT: usize = 5;

/// See [`PRIMARY_AT`].
const AMOUNT_AT: usize = 6;

/// See [`PRIMARY_AT`].
const STEP1_AT: usize = 8;

/// See [`PRIMARY_AT`].
const STEP2_AT: usize = 10;

/// See [`PRIMARY_AT`].
const LIFESPAN_AT: usize = 12;

/// See [`PRIMARY_AT`].
const SEEN_AT: usize = 13;

/// A team record's division (`league`).
const LEAGUE_AT: usize = 25;

/// The fewest and most a displayed value is.
const VALUE_RANGE: (i16, u16) = (1, 80);

/// None (an offer's player, `-1`).
const NONE: i16 = -1;

/// What the offers take of the world: the career's params, whether a club is outside its
/// country's league (`Team_IsOutsideLeague`: by its country and division, the world's leagues'
/// divisions), which players its clubs bid for (the world's [`bid_rule`], none whoever else a
/// club has), the availability's rules (their mode the offers').
///
/// [`bid_rule`]: openswos_world::World::bid_rule
pub struct OfferWorld<'a, F> {
    /// The career's params.
    pub params: &'a CareerParams,
    /// Whether a club of a country and a division is outside the country's league.
    pub outside_league: F,
    /// Which players a club bids for.
    pub bids: Option<BidRule>,
    /// The availability's rules.
    pub rules: StatusRules,
}

/// Why the offers cannot change as upstream's (upstream reads or writes past its arrays or
/// tables, or loads a team's file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum OfferError {
    /// The offers counted past the table (`_numOffers`).
    #[error("{0} offers past the table's")]
    Offers(u16),
    /// The club's players past its line-up's places (`_careerNumPlayers`).
    #[error("the club's {0} players past its line-up's places")]
    Players(u16),
    /// A place of the club's order fielding a record past the club's 32.
    #[error("record {0} past the club's")]
    Record(usize),
    /// A team the career does not hold (upstream loads its team file).
    #[error("team {0:#06x} not held")]
    NotHeld(u16),
    /// A candidate's index (a byte) past the teams held.
    #[error("candidate {0} past the teams held")]
    Candidate(usize),
    /// A value past the bases' table.
    #[error("value {0} past the bases'")]
    Value(u16),
    /// A player's value.
    #[error(transparent)]
    Wage(#[from] WageError),
    /// The offers' table.
    #[error(transparent)]
    Market(#[from] MarketError),
    /// The transfer list.
    #[error(transparent)]
    TransferList(#[from] TransferListError),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// The offers counted down after each week (`ProcessOfferExpiryCountdown`): none for a national
/// team's manager; for each week left (`_offerExpiryIterationsRemaining`), one fewer and the
/// offers updated ([`update_offers`]).
///
/// # Errors
///
/// An [`OfferError`]; the state is left (the generator moved).
pub fn count_down<F: Fn(u8, u8) -> bool>(
    state: &mut CareerState,
    world: &OfferWorld<'_, F>,
    rng: &mut Rng,
) -> Result<(), OfferError> {
    let mut next = state.clone();
    if next.scalars.is_national_selector == 0 {
        while next.scalars.offer_expiry_iterations_remaining != 0 {
            next.scalars.offer_expiry_iterations_remaining -= 1;
            update_offers(&mut next, world, rng)?;
        }
    }
    *state = next;
    Ok(())
}

/// The offers updated (`UpdateAndExpireTransferOffers`): none without swap slots left; each
/// offer's lives one fewer, those of none removed; new ones drawn ([`generate_offers`]).
///
/// # Errors
///
/// An [`OfferError`]; the state is left (the generator moved).
pub fn update_offers<F: Fn(u8, u8) -> bool>(
    state: &mut CareerState,
    world: &OfferWorld<'_, F>,
    rng: &mut Rng,
) -> Result<(), OfferError> {
    if remaining_swap_slots(state, world.params) == 0 {
        return Ok(());
    }
    let mut next = state.clone();
    let mut at = 0;
    while at < next.scalars.num_offers {
        let index = usize::from(at);
        let offer = next
            .markets
            .transfer_offers
            .get_mut(index)
            .ok_or(OfferError::Offers(next.scalars.num_offers))?;
        offer[LIFESPAN_AT] = offer[LIFESPAN_AT].wrapping_sub(1);
        if offer[LIFESPAN_AT] == 0 {
            remove_offer(&mut next, at)?;
        } else {
            at += 1;
        }
    }
    generate_offers(&mut next, world, rng)?;
    *state = next;
    Ok(())
}

/// New offers drawn (`GenerateRandomTransferOffers`): from a drawn place of the club's order on,
/// round its players once while the table has room: each not on loan, nor a trialist or a
/// reserve, draws below 1 in 256 (a listed player's the params' `listed_bid_chance`) an offer
/// ([`create_offer`]).
///
/// # Errors
///
/// An [`OfferError`]; the state is left (the generator moved).
pub fn generate_offers<F: Fn(u8, u8) -> bool>(
    state: &mut CareerState,
    world: &OfferWorld<'_, F>,
    rng: &mut Rng,
) -> Result<(), OfferError> {
    let mut next = state.clone();
    let players = next.scalars.career_num_players;
    if usize::from(players) > CAREER_LINE_UP {
        return Err(OfferError::Players(players));
    }
    let mut place = low_word((u32::from(rng.rand2()) * u32::from(players)) >> DRAW_SHIFT);
    for _ in 0..players {
        if usize::from(next.scalars.num_offers) == TRANSFER_OFFERS {
            break;
        }
        let record = ordered(&next, usize::from(place))?;
        let team = next.club_players()?;
        let form = team.form(record).cast_unsigned();
        if team.position_and_face(record) & ON_LOAN == 0 && !TRIAL_FORMS.contains(&form) {
            let slot = u16::try_from(record).expect("a record");
            let chance = if transfer_list::find(&next, slot)? {
                world.params.unsigned(UnsignedKnob::ListedBidChance)
            } else {
                UNLISTED_CHANCE
            };
            if rng.rand2() < chance {
                create_offer(&mut next, world, record, rng)?;
            }
        }
        place += 1;
        if place == players {
            place = 0;
        }
    }
    *state = next;
    Ok(())
}

/// An offer for the club's player of record `slot` (`CreateRandomTransferOfferForPlayer`):
/// none for an unavailable player; its club drawn among the selected teams of the club's
/// country that may bid for his price (`domesticBuyerEligible`), or by a draw below the params'
/// `foreign_bid_chance` among the transfer market's of other countries
/// (`IsTeamEligibleForOfferByRefSkill`), rule A's where the world plays it; none twice for a
/// player; now and then a second player of the club's wanted, its own players offered in part
/// exchange; its value 85 to 119 percent of theirs, the cash the rest past the exchange's (none
/// below 15 percent), snapped to the values' bases; now and then two raises of 105 to 124
/// percent; none past 30 players; its lives drawn. Whether one was made.
///
/// # Errors
///
/// An [`OfferError`]; the state is left (the generator moved).
pub fn create_offer<F: Fn(u8, u8) -> bool>(
    state: &mut CareerState,
    world: &OfferWorld<'_, F>,
    slot: usize,
    rng: &mut Rng,
) -> Result<bool, OfferError> {
    let club = state.scalars.sel_team_number;
    let rules = StatusRules {
        mode: OFFER_MODE,
        ..world.rules
    };
    let mut sum = value_of(state, club, slot)?;
    let (price, cards) = club_player(state, slot)?;
    if unavailable(cards, &rules) {
        return Ok(false);
    }
    let [country, _] = club.to_be_bytes();
    let teams = &state.teams;
    let (pool, counted, home) =
        if rng.rand2() >= world.params.unsigned(UnsignedKnob::ForeignBidChance) {
            (
                &teams.selected,
                state.scalars.num_selected_teams_inner,
                true,
            )
        } else {
            (&teams.tmd, state.scalars.tmd_team_count, false)
        };
    let candidates: Vec<u8> = (0..usize::from(counted))
        .map(|at| {
            let record = pool.get(at).ok_or(OfferError::Candidate(at))?;
            let fits = if home {
                record[0] == country && domestic_eligible(record, price, (club, world))
            } else {
                record[0] != country && eligible(record, price, (club, &world.outside_league))
            };
            Ok((fits && among_its_best(record, price, world.bids)).then(|| at.to_le_bytes()[0]))
        })
        .filter_map(Result::transpose)
        .collect::<Result<_, OfferError>>()?;
    if candidates.is_empty() {
        return Ok(false);
    }
    let count = u32::try_from(candidates.len()).expect("few");
    let drawn = usize::from(low_word(u32::from(rng.rand2()) * count) >> DRAW_SHIFT);
    let index = usize::from(*candidates.get(drawn).ok_or(OfferError::Candidate(drawn))?);
    let record = *pool.get(index).ok_or(OfferError::Candidate(index))?;
    let team = u16::from_be_bytes([record[0], record[1]]);
    let primary = u8::try_from(slot).expect("a record");
    if !unique(state, team, primary)? {
        return Ok(false);
    }
    let mut second = NONE;
    if remaining_swap_slots(state, world.params) >= TWO_SLOTS && rng.rand2() < MORE_CHANCE {
        second = pick_extra(state, (price, slot), rng)?;
        if let Ok(extra) = usize::try_from(second) {
            if unique(state, team, u8::try_from(extra).expect("a record"))? {
                sum = sum.wrapping_add(value_of(state, club, extra)?);
                if unavailable(club_player(state, extra)?.1, &rules) {
                    return Ok(false);
                }
            } else {
                second = NONE;
            }
        }
    }
    let (draws, least) = SHARE;
    let share = (low_word(u32::from(rng.rand2()) * draws) >> DRAW_SHIFT) + least;
    let target = low_word(u32::from(share) * u32::from(sum) / PERCENT);
    let (mut swap, mut extra_swap, mut swapped) = (NONE, NONE, 0u16);
    if remaining_pool_slots(state, world.params) != 0 && rng.rand2() < MORE_CHANCE {
        swap = pick_swap(state, &record, NONE, rng)?;
        if let Ok(offered) = usize::try_from(swap) {
            let value = value_of(state, team, offered)?;
            if value <= target {
                swapped = value;
                if remaining_pool_slots(state, world.params) >= TWO_SLOTS
                    && rng.rand2() < MORE_CHANCE
                {
                    let more = pick_swap(state, &record, swap, rng)?;
                    if let Ok(another) = usize::try_from(more) {
                        let value = value_of(state, team, another)?;
                        if value.wrapping_add(swapped) <= target {
                            swapped = swapped.wrapping_add(value);
                            extra_swap = more;
                        }
                    }
                }
            } else {
                swap = NONE;
            }
        }
    }
    let amount = cash_of(target, swapped)?;
    let (step1, step2) = raises(amount, rng)?;
    let mut change: i16 = -1;
    if second >= 0 {
        change -= 1;
    }
    if swap >= 0 {
        change += 1;
        if extra_swap >= 0 {
            change += 1;
        }
    }
    if change + state.scalars.career_num_players.cast_signed() > MOST_PLAYERS {
        return Ok(false);
    }
    let mut next = state.clone();
    let at = usize::from(next.scalars.num_offers);
    let offer = next
        .markets
        .transfer_offers
        .get_mut(at)
        .ok_or(OfferError::Offers(next.scalars.num_offers))?;
    let mut bytes = [0; TRANSFER_OFFER_LEN];
    bytes[..PRIMARY_AT].copy_from_slice(&team.to_le_bytes());
    bytes[PRIMARY_AT] = primary;
    for (at, player) in [(SECOND_AT, second), (SWAP_AT, swap), (EXTRA_AT, extra_swap)] {
        bytes[at] = player.to_le_bytes()[0];
    }
    bytes[AMOUNT_AT..STEP1_AT].copy_from_slice(&amount.to_le_bytes());
    bytes[STEP1_AT..STEP2_AT].copy_from_slice(&step1.to_le_bytes());
    bytes[STEP2_AT..LIFESPAN_AT].copy_from_slice(&step2.to_le_bytes());
    bytes[LIFESPAN_AT] = LIFESPANS[usize::from(rng.rand2() & SIXTEENTHS)];
    bytes[SEEN_AT] = 0;
    *offer = bytes;
    next.scalars.num_offers += 1;
    *state = next;
    Ok(true)
}

/// An offer's cash: its value `target` past the players offered's `swapped`, none below 15
/// percent of it (in a word), snapped.
fn cash_of(target: u16, swapped: u16) -> Result<u16, OfferError> {
    let cash = target - swapped;
    let floor = low_word(u32::from(target) * u32::from(CASH_FLOOR)) / low_word(PERCENT);
    snap(if cash < floor { 0 } else { cash })
}

/// An offer's raises (its negotiation's steps): on an odd draw, 105 to 124 percent of the
/// amount snapped (none when the same), and on another odd draw the same of it.
fn raises(amount: u16, rng: &mut Rng) -> Result<(u16, u16), OfferError> {
    let draw = rng.rand2();
    if draw & 1 == 0 {
        return Ok((0, 0));
    }
    let step1 = raise(amount, draw)?;
    if step1 == amount {
        return Ok((0, 0));
    }
    let draw = rng.rand2();
    if draw & 1 == 0 {
        return Ok((step1, 0));
    }
    let step2 = raise(step1, draw)?;
    Ok((step1, if step2 == step1 { 0 } else { step2 }))
}

/// `amount` raised by the draw `draw`'s share, snapped.
fn raise(amount: u16, draw: u16) -> Result<u16, OfferError> {
    let (draws, least) = RAISE;
    let share = (low_word(u32::from(draw) * draws) >> DRAW_SHIFT) + least;
    snap(low_word(u32::from(share) * u32::from(amount) / PERCENT))
}

/// Whether no offer of team `team` wants the club's player `player` already
/// (`IsOfferTeamPlayerPairUnique`: the offering team's host word, the wanted players' bytes).
fn unique(state: &CareerState, team: u16, player: u8) -> Result<bool, OfferError> {
    let count = state.scalars.num_offers;
    let offers = state
        .markets
        .transfer_offers
        .get(..usize::from(count))
        .ok_or(OfferError::Offers(count))?;
    Ok(!offers.iter().any(|offer| {
        u16::from_le_bytes([offer[0], offer[1]]) == team
            && (offer[PRIMARY_AT] == player || offer[SECOND_AT] == player)
    }))
}

/// Whether a club may bid for a player of price `price` (`IsTeamEligibleForOfferByRefSkill`): not
/// the career's, not outside its country's league, and one of its 16 of his price, or some
/// dearer and some cheaper.
fn eligible(
    record: &[u8; RECORD_LEN],
    price: u8,
    (club, outside_league): (u16, &impl Fn(u8, u8) -> bool),
) -> bool {
    if u16::from_be_bytes([record[0], record[1]]) == club
        || outside_league(record[0], record[LEAGUE_AT])
    {
        return false;
    }
    let team = MatchTeam::selected(record);
    let (mut cheaper, mut dearer) = (false, false);
    for slot in (0..PLAYERS).rev() {
        let own = team.price(slot).cast_unsigned();
        if own == price {
            return true;
        }
        cheaper |= price > own;
        dearer |= price < own;
        if cheaper && dearer {
            return true;
        }
    }
    false
}

/// Whether a club of the club's country may bid for a player of price `price`
/// (`domesticBuyerEligible`): as [`eligible`], or (the params' `domestic_buyer_mode` 1) a club of
/// its league, not the career's, with a player of half his price or more.
fn domestic_eligible<F: Fn(u8, u8) -> bool>(
    record: &[u8; RECORD_LEN],
    price: u8,
    (club, world): (u16, &OfferWorld<'_, F>),
) -> bool {
    if eligible(record, price, (club, &world.outside_league)) {
        return true;
    }
    if world.params.unsigned(UnsignedKnob::DomesticBuyerMode) != 1
        || u16::from_be_bytes([record[0], record[1]]) == club
        || (world.outside_league)(record[0], record[LEAGUE_AT])
    {
        return false;
    }
    let least = u16::from(price).div_ceil(2);
    let team = MatchTeam::selected(record);
    (0..PLAYERS).any(|slot| u16::from(team.price(slot).cast_unsigned()) >= least)
}

/// Whether a club bids for a player of price `price` under the world's rule (`offerRuleA`): fewer
/// than `best` of its 16 priced above his price and `margin`; any player where the world has none.
fn among_its_best(record: &[u8; RECORD_LEN], price: u8, rule: Option<BidRule>) -> bool {
    let Some(BidRule { best, margin }) = rule else {
        return true;
    };
    let team = MatchTeam::selected(record);
    let above = u32::from(price) + u32::from(margin);
    (0..PLAYERS)
        .filter(|&slot| u32::from(team.price(slot).cast_unsigned()) > above)
        .count()
        < usize::from(best)
}

/// A second player of the club's an offer wants (`PickRandomEligibleExtraPlayerOrdinal`): of 16
/// draws of the club's order, the first not the wanted one (`primary`), not on loan, nor a
/// trialist or a reserve, priced at most `price`; none.
fn pick_extra(
    state: &CareerState,
    (price, primary): (u8, usize),
    rng: &mut Rng,
) -> Result<i16, OfferError> {
    let players = u32::from(state.scalars.career_num_players);
    let team = state.club_players()?;
    for _ in 0..PICK_DRAWS {
        let place =
            usize::try_from((u32::from(rng.rand2()) * players) >> DRAW_SHIFT).expect("a word");
        let record = ordered(state, place)?;
        let form = team.form(record).cast_unsigned();
        if record == primary
            || team.position_and_face(record) & ON_LOAN != 0
            || TRIAL_FORMS.contains(&form)
            || team.price(record).cast_unsigned() > price
        {
            continue;
        }
        return Ok(i16::try_from(record).expect("a record"));
    }
    Ok(NONE)
}

/// One of the offering club's players offered in part exchange
/// (`PickRandomEligibleSwapPlayerOrdinalFromTeam`): of 16 draws of its 16, the first not
/// `excluded`, not on loan, nor a trialist or a reserve, within the club's players' prices; none.
fn pick_swap(
    state: &CareerState,
    record: &[u8; RECORD_LEN],
    excluded: i16,
    rng: &mut Rng,
) -> Result<i16, OfferError> {
    let players = usize::from(state.scalars.career_num_players);
    let club = state.club_players()?;
    let (mut cheapest, mut dearest) = (u8::MAX, 0);
    for place in 0..players {
        let price = club.price(ordered(state, place)?).cast_unsigned();
        cheapest = cheapest.min(price);
        dearest = dearest.max(price);
    }
    let team = MatchTeam::selected(record);
    let sixteen = u32::try_from(PLAYERS).expect("16");
    for _ in 0..PICK_DRAWS {
        let slot =
            usize::try_from((u32::from(rng.rand2()) * sixteen) >> DRAW_SHIFT).expect("a word");
        let form = team.form(slot).cast_unsigned();
        let price = team.price(slot).cast_unsigned();
        if i16::try_from(slot).expect("16") == excluded
            || team.position_and_face(slot) & ON_LOAN != 0
            || TRIAL_FORMS.contains(&form)
            || !(cheapest..=dearest).contains(&price)
        {
            continue;
        }
        return Ok(i16::try_from(slot).expect("16"));
    }
    Ok(NONE)
}

/// The value base of team `team`'s player of record `slot` (`GetAvgTeamValueBaseForCurrentPlayer`
/// through `GetPlayer`): the menus' current team's or the club's by the club's path
/// (`GetDisplayedPlayerValue`'s, with his form), another's by his price alone.
pub(crate) fn value_of(state: &CareerState, team: u16, slot: usize) -> Result<u16, OfferError> {
    let scalars = &state.scalars;
    if team == scalars.current_team_number || team == scalars.sel_team_number {
        let players = if team == scalars.current_team_number {
            current_team(state)?
        } else {
            state.club_team()?
        };
        if team == scalars.current_team_number
            && slot < CAREER_LINE_UP
            && TRIAL_FORMS.contains(&players.form(slot).cast_unsigned())
        {
            return Err(WageError::ShownModifier(slot).into());
        }
        return Ok(value_base(state, &players, slot)?);
    }
    let held = state
        .held_team(team, false)
        .ok_or(OfferError::NotHeld(team))?;
    let record = state.held_record(held).ok_or(OfferError::NotHeld(team))?;
    let price = MatchTeam::selected(record).price(slot);
    let displayed = if price < 0 {
        VALUE_RANGE.0.cast_unsigned()
    } else {
        let index = i16::from(VALUE_INDICES[usize::from(price.cast_unsigned())].cast_unsigned());
        if index < VALUE_RANGE.0 {
            VALUE_RANGE.0.cast_unsigned()
        } else {
            index.cast_unsigned().min(VALUE_RANGE.1)
        }
    };
    Ok(VALUE_BASES[usize::from(displayed)])
}

/// The menus' current team (`_currentTeam`) as a career club's buffer, fielding the scalars'
/// line-up.
fn current_team(state: &CareerState) -> Result<MatchTeam, OfferError> {
    let club = state.club_team()?;
    let line_up = *club.career_line_up().expect("the club's");
    Ok(MatchTeam::career(&state.teams.current, line_up))
}

/// The club's player of record `slot` where upstream's `GetPlayer` reaches him: his price, his
/// statuses.
fn club_player(state: &CareerState, slot: usize) -> Result<(u8, u8), OfferError> {
    if slot >= CAREER_LINE_UP {
        return Err(OfferError::Record(slot));
    }
    let players = state.club_players()?;
    Ok((
        players.price(slot).cast_unsigned(),
        players.cards_injuries(slot),
    ))
}

/// The record place `place` of the club's order fields (`GetPlayerAtIndex`'s).
fn ordered(state: &CareerState, place: usize) -> Result<usize, OfferError> {
    let order = state.club_order();
    let record = usize::from(
        *order
            .get(place)
            .ok_or(OfferError::Players(state.scalars.career_num_players))?,
    );
    if record >= CAREER_LINE_UP {
        return Err(OfferError::Record(record));
    }
    Ok(record)
}

/// `value` snapped to the nearest value base (`SnapToNearestAvgTeamValueBase`: none for none, a
/// midpoint's the higher).
pub(crate) fn snap(value: u16) -> Result<u16, OfferError> {
    if value == 0 {
        return Ok(0);
    }
    let at = VALUE_BASES
        .iter()
        .position(|&base| value <= base)
        .ok_or(OfferError::Value(value))?;
    let (upper, lower) = (VALUE_BASES[at], VALUE_BASES[at - 1]);
    let midpoint = ((upper - lower) >> 1) + lower;
    Ok(if value < midpoint { lower } else { upper })
}

/// Whether an offer has not been seen (`CheckForTransferOffers`).
///
/// # Errors
///
/// [`OfferError::Offers`] past the table.
pub fn has_unseen_offer(state: &CareerState) -> Result<bool, OfferError> {
    let count = state.scalars.num_offers;
    let offers = state
        .markets
        .transfer_offers
        .get(..usize::from(count))
        .ok_or(OfferError::Offers(count))?;
    Ok(offers.iter().any(|offer| offer[SEEN_AT] == 0))
}

/// The low word of `value`.
fn low_word(value: u32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::{CLUB, COUNTRY, career, fixed};

    /// A selected team of the club's country (another club), its players priced `price`.
    fn team(price: u8) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[0] = COUNTRY;
        record[1] = 2;
        let mut team = MatchTeam::selected(&record);
        for slot in 0..PLAYERS {
            team.set_price(slot, price.cast_signed());
        }
        team.image().try_into().expect("a record")
    }

    /// No club outside its league.
    fn inside(_: u8, _: u8) -> bool {
        false
    }

    /// The SWOS 96/97 Mod's bids: for a player among a club's 12 best, by 2 above his price.
    const BIDS: BidRule = BidRule {
        best: 12,
        margin: 2,
    };

    /// The offers' world of `params`, no club outside its league, its clubs bidding by `bids`.
    fn world(params: &CareerParams, bids: Option<BidRule>) -> OfferWorld<'_, fn(u8, u8) -> bool> {
        OfferWorld {
            params,
            outside_league: inside,
            bids,
            rules: StatusRules {
                mode: 0,
                training: false,
                no_injuries_cards: false,
            },
        }
    }

    #[test]
    fn a_value_snaps_to_the_nearest_base_a_midpoint_up() {
        assert_eq!(snap(0), Ok(0));
        // Between 5 and 10: their midpoint 7 the higher's.
        assert_eq!((snap(6), snap(7), snap(66)), (Ok(5), Ok(10), Ok(65)));
        let most = *VALUE_BASES.last().expect("bases");
        assert_eq!(snap(most), Ok(most));
        assert_eq!(snap(most + 1), Err(OfferError::Value(most + 1)));
    }

    #[test]
    fn a_club_bids_for_a_price_it_holds_or_spans() {
        let outside = |_: u8, league: u8| league == 4;
        let mut record = team(5);
        assert!(eligible(&record, 5, (CLUB, &outside)));
        assert!(!eligible(&record, 6, (CLUB, &outside)));
        let mut spanning = MatchTeam::selected(&record);
        spanning.set_price(3, 9);
        let spanning: [u8; RECORD_LEN] = spanning.image().try_into().expect("a record");
        assert!(eligible(&spanning, 6, (CLUB, &outside)));
        record[LEAGUE_AT] = 4;
        assert!(!eligible(&record, 5, (CLUB, &outside)));
        let mut own = team(5);
        own[..2].copy_from_slice(&CLUB.to_be_bytes());
        assert!(!eligible(&own, 5, (CLUB, &outside)));
    }

    #[test]
    fn a_club_bids_by_the_rule_for_a_player_among_its_best() {
        let mut team = MatchTeam::selected(&team(20));
        for slot in 0..11 {
            team.set_price(slot, 30);
        }
        let record: [u8; RECORD_LEN] = team.image().try_into().expect("a record");
        assert!(among_its_best(&record, 20, Some(BIDS)));
        let mut team = MatchTeam::selected(&record);
        team.set_price(11, 30);
        let record: [u8; RECORD_LEN] = team.image().try_into().expect("a record");
        assert!(!among_its_best(&record, 20, Some(BIDS)));
        assert!(among_its_best(&record, 20, None));
    }

    #[test]
    fn an_offer_is_made_by_a_club_that_holds_his_price() {
        let mut state = career();
        state.teams.selected = vec![team(5)].into();
        let params = CareerParams::default();
        // A draw of 128: past the foreign bids' 8, the home's; its share 102 percent.
        assert_eq!(
            create_offer(&mut state, &world(&params, None), 5, &mut fixed(0x80)),
            Ok(true)
        );
        assert_eq!(state.scalars.num_offers, 1);
        let offer = state.markets.transfer_offers[0];
        assert_eq!(offer[..2], 0x0A02u16.to_le_bytes());
        assert_eq!(offer[PRIMARY_AT..AMOUNT_AT], [5, 0xFF, 0xFF, 0xFF]);
        // His value's base 65 (price step 5): 102 percent of it 66, snapped to 65.
        assert_eq!(offer[AMOUNT_AT..STEP1_AT], 65u16.to_le_bytes());
        assert_eq!((offer[LIFESPAN_AT], offer[SEEN_AT]), (LIFESPANS[0], 0));
        assert_eq!(has_unseen_offer(&state), Ok(true));
        // The same again: none twice for a player.
        assert_eq!(
            create_offer(&mut state, &world(&params, None), 5, &mut fixed(0x80)),
            Ok(false)
        );
    }

    #[test]
    fn no_offer_for_an_unavailable_player_or_without_a_club_or_past_30() {
        let params = CareerParams::default();
        let mut hurt = career();
        hurt.teams.selected = vec![team(5)].into();
        let mut club = hurt.club_team().expect("the club");
        club.set_cards_injuries(5, 1);
        hurt.set_club(&club).expect("the club set");
        assert_eq!(
            create_offer(&mut hurt, &world(&params, None), 5, &mut fixed(0x80)),
            Ok(false)
        );
        let mut none = career();
        none.teams.selected = vec![team(40)].into();
        assert_eq!(
            create_offer(&mut none, &world(&params, None), 5, &mut fixed(0x80)),
            Ok(false)
        );
        let mut full = career();
        full.teams.selected = vec![team(5)].into();
        full.scalars.career_num_players = 32;
        assert_eq!(
            create_offer(&mut full, &world(&params, None), 5, &mut fixed(0x80)),
            Ok(false)
        );
        assert_eq!(full.scalars.num_offers, 0);
    }

    #[test]
    fn the_offers_lives_count_down_and_the_spent_go() {
        let mut state = career();
        state.teams.selected = vec![team(5)].into();
        state.scalars.offer_swap_slot_limit = 4;
        state.scalars.num_offers = 2;
        state.markets.transfer_offers[0][LIFESPAN_AT] = 1;
        state.markets.transfer_offers[1][LIFESPAN_AT] = 3;
        state.markets.transfer_offers[1][PRIMARY_AT] = 9;
        let params = CareerParams::default();
        // The draws all 255: no new offer.
        update_offers(&mut state, &world(&params, None), &mut fixed(u8::MAX)).expect("updated");
        assert_eq!(state.scalars.num_offers, 1);
        assert_eq!(state.markets.transfer_offers[0][PRIMARY_AT], 9);
        assert_eq!(state.markets.transfer_offers[0][LIFESPAN_AT], 2);
        let mut weeks = state.clone();
        weeks.scalars.offer_expiry_iterations_remaining = 2;
        count_down(&mut weeks, &world(&params, None), &mut fixed(u8::MAX)).expect("counted");
        assert_eq!(weeks.scalars.offer_expiry_iterations_remaining, 0);
        assert_eq!(weeks.scalars.num_offers, 0);
        let mut national = state.clone();
        national.scalars.is_national_selector = 1;
        national.scalars.offer_expiry_iterations_remaining = 2;
        let before = national.clone();
        count_down(&mut national, &world(&params, None), &mut fixed(u8::MAX)).expect("none");
        assert_eq!(national, before);
    }

    #[test]
    fn a_full_table_draws_no_offer_and_one_past_it_is_refused() {
        let mut state = career();
        state.scalars.num_offers = 5;
        let before = state.clone();
        let params = CareerParams::default();
        generate_offers(&mut state, &world(&params, None), &mut fixed(0)).expect("none");
        assert_eq!(state.scalars.num_offers, before.scalars.num_offers);
        state.scalars.num_offers = 6;
        assert_eq!(has_unseen_offer(&state), Err(OfferError::Offers(6)));
    }

    #[test]
    fn an_offer_s_cash_is_none_below_15_percent() {
        // 100 of value, 86 offered: 14 left, below 15, none; 85: 15 left, kept.
        assert_eq!(cash_of(100, 86), Ok(0));
        assert_eq!(cash_of(100, 85), Ok(15));
    }

    #[test]
    fn a_domestic_buyer_of_the_league_holds_half_his_price_rounded_up() {
        let mut params = CareerParams::default();
        let mut cheap = MatchTeam::selected(&team(0));
        cheap.set_price(0, 3);
        let record: [u8; RECORD_LEN] = cheap.image().try_into().expect("a record");
        assert!(!domestic_eligible(
            &record,
            6,
            (CLUB, &world(&params, None))
        ));
        params = CareerParams::of(Some(
            &<openswos_career_params_json_resource::CareerParamsJsonFormat as openswos_common::Importer>::import(
                b"{\"domestic_buyer_mode\": 1}",
            )
            .expect("params"),
        ));
        // Half of 6: 3, held; of 7: 4, not.
        assert!(domestic_eligible(&record, 6, (CLUB, &world(&params, None))));
        assert!(!domestic_eligible(
            &record,
            7,
            (CLUB, &world(&params, None))
        ));
    }

    #[test]
    fn an_offer_wanting_him_second_stops_another() {
        let mut state = career();
        state.teams.selected = vec![team(5)].into();
        state.scalars.num_offers = 1;
        state.markets.transfer_offers[0][..2].copy_from_slice(&0x0A02u16.to_le_bytes());
        state.markets.transfer_offers[0][PRIMARY_AT] = 9;
        state.markets.transfer_offers[0][SECOND_AT] = 5;
        let params = CareerParams::default();
        assert_eq!(
            create_offer(&mut state, &world(&params, None), 5, &mut fixed(0x80)),
            Ok(false)
        );
    }

    #[test]
    fn a_swap_pick_leaves_the_one_excluded() {
        let state = career();
        let record = team(5);
        // A draw of 0x80: the 9th of 16, ever.
        assert_eq!(pick_swap(&state, &record, NONE, &mut fixed(0x80)), Ok(8));
        assert_eq!(pick_swap(&state, &record, 8, &mut fixed(0x80)), Ok(NONE));
    }

    #[test]
    fn another_club_s_player_s_value_is_his_price_s() {
        let mut state = career();
        state.teams.selected = vec![team(0)].into();
        // Price step 0: value index 5, its base 25; a price past 127: the least, 1's 5.
        assert_eq!(value_of(&state, 0x0A02, 0), Ok(VALUE_BASES[5]));
        state.teams.selected = vec![team(0x90)].into();
        assert_eq!(value_of(&state, 0x0A02, 0), Ok(VALUE_BASES[1]));
        assert_eq!(
            value_of(&state, 0x0C03, 0),
            Err(OfferError::NotHeld(0x0C03))
        );
    }
}
