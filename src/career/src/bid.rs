//! The club's bid for another club's players (docs/PLAN.md M7 #6g; upstream
//! src/transfer_market.c `EvaluateTransferOfferNegotiation`,
//! `RemoveNegotiatedOfferPlayersFromMarkets`, `RemoveOfferPlayerFromMarketsAndCount`; src/teams.c
//! `SnapUpToAvgTeamValueBase`): none past 30 players; the second generator saved and reseeded by
//! the player wanted and the month; the club's players offered valued at a draw's share; the
//! selling club's asking price by its players' worth (dearer from a club of another country for a
//! player above the club's level, cheaper for one on the markets, dearer for one listed); the bid
//! accepted, countered (within a fifth, three tries at most) or refused, a refusal of a player off
//! the markets taking him off them. What the selling club says; the screen that shows it is the
//! view's.
//!
//! Upstream's `ApplyOfferDemandMultipliersForSwapAndExtraPlayers` is never called: not ported.

use thiserror::Error;

use openswos_math::{PERCENT, low_word};
use openswos_rng::{NothingSaved, Rng, SaveStackFull, scaled_word};

use super::market::{List, MarketError, in_either, remaining_swap_slots, remove};
use super::offers::{OfferError, snap, value_of};
use super::params::CareerParams;
use super::state::CareerState;
use super::tables::VALUE_BASES;
use openswos_competition::value::average_price;
use openswos_match_engine::form::player_draw;
use openswos_sim::{Day, MatchTeam, RECORD_LEN};

/// The players the club may hold after a deal (`> 30` none).
const MOST_PLAYERS: u16 = 30;

/// The chairman's message of a squad past its most (`_currentMessage` 2).
pub const TOO_MANY_PLAYERS: u16 = 2;

/// The month's reseed: 96 over a draw of 16 and one (`0x60 / (Rand2() × 16 >> 8 + 1)`).
const MONTH_RESEED: (u16, u32) = (0x60, 0x10);

/// The share an offered player is valued at, in percent: the first 50 and a draw of 75, the
/// second 50 and a draw of 50.
const OFFERED_SHARES: [(u32, u16); 2] = [(0x4B, 0x32), (0x32, 0x32)];

/// The draws before the offered players' shares: the C's first reading's three and its second's
/// one.
const ABANDONED_DRAWS: usize = 4;

/// The club's level a club abroad asks more above: 140 percent of its average price.
const LEVEL_SHARE: u32 = 0x8C;

/// The asking price's share of the players' worth, in percent, by its case: a player above the
/// club's level from abroad (100 and a draw of 50), all on the markets (87 and 38), listed (150
/// and 150), not listed by a draw past 153 (95 and 40) or else (150 and 100).
const ASKING: [(u32, u16); 5] = [
    (0x32, 0x64),
    (0x26, 0x57),
    (0x96, 0x96),
    (0x28, 0x5F),
    (0x64, 0x96),
];

/// The draw a player not listed is asked his cheaper price at or past (`>= 0x99`).
const CHEAPER_DRAW: u16 = 0x99;

/// A player's statuses' bit of being transfer-listed by his club (`cardsInjuries & 0x04`).
const LISTED_BIT: u8 = 0x04;

/// The tries a bid is countered for at most (`> 3` refused), the share short of the price it is
/// countered within (`< 20` percent).
const MOST_TRIES: u16 = 3;

/// See [`MOST_TRIES`].
const COUNTER_WITHIN: u16 = 20;

/// A counter-offer's share of the asking price, in percent: 100 and a draw of 10.
const COUNTER_SHARE: (u32, u16) = (0xA, 0x64);

/// The club's bid: the selling club, the players wanted (a second now and then), the club's
/// own offered in part exchange, the cash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bid {
    /// The selling club's number.
    pub seller: u16,
    /// The players wanted, of its records.
    pub wanted: (u8, Option<u8>),
    /// The club's players offered, of its records.
    pub offered: (Option<u8>, Option<u8>),
    /// The cash, in value bases.
    pub amount: u16,
}

/// Why a bid is refused (`_teamWillingToSellOrExchange` 1 to 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The player wanted, alone, not on the markets (1).
    Unlisted,
    /// Both players wanted not on the markets, and refused (2).
    BothUnlisted,
    /// The player wanted, alone, on the markets (3): he is taken off them.
    Listed,
    /// Two players wanted, the first on the markets or the second (4): they are taken off them.
    PairListed,
}

impl Refusal {
    /// Its code.
    #[must_use]
    pub fn code(self) -> i16 {
        match self {
            Self::Unlisted => 1,
            Self::BothUnlisted => 2,
            Self::Listed => 3,
            Self::PairListed => 4,
        }
    }
}

/// What the selling club says of a bid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The squad would pass 30 players: the chairman says so ([`TOO_MANY_PLAYERS`]).
    TooManyPlayers,
    /// Sold (`_teamWillingToSellOrExchange` 0).
    Accepted,
    /// The cash short of its counter-offer (`_teamWillingToSellOrExchange` its negation).
    Countered(u16),
    /// Refused.
    Refused(Refusal),
}

impl Verdict {
    /// What upstream keeps of it (`_teamWillingToSellOrExchange`): none past 30 players.
    #[must_use]
    pub fn willing(self) -> Option<i16> {
        match self {
            Self::TooManyPlayers => None,
            Self::Accepted => Some(0),
            Self::Countered(short) => Some(short.cast_signed().wrapping_neg()),
            Self::Refused(refusal) => Some(refusal.code()),
        }
    }
}

/// Why a bid cannot be weighed as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BidError {
    /// A player's value or record.
    #[error(transparent)]
    Offer(#[from] OfferError),
    /// The markets' lists.
    #[error(transparent)]
    Market(#[from] MarketError),
    /// The second generator's save stack full (upstream halts).
    #[error(transparent)]
    SaveStack(#[from] SaveStackFull),
    /// The second generator's save gone (never: it was saved).
    #[error(transparent)]
    NothingSaved(#[from] NothingSaved),
}

/// The club's bid weighed (`EvaluateTransferOfferNegotiation`, its screen aside). What the selling
/// club says.
///
/// # Errors
///
/// A [`BidError`]; the state is left (the generators as upstream's).
pub fn evaluate_bid(
    state: &mut CareerState,
    (params, bid): (&CareerParams, &Bid),
    rng: &mut Rng,
) -> Result<Verdict, BidError> {
    let (_, second) = bid.wanted;
    let (swap, extra) = bid.offered;
    let joining = 1 + u16::from(second.is_some());
    let leaving = u16::from(swap.is_some()) + u16::from(extra.is_some());
    // Faithful to the original: a word (`int16_t newTotal`), compared unsigned.
    if state
        .scalars
        .career_num_players
        .wrapping_add(joining)
        .wrapping_sub(leaving)
        > MOST_PLAYERS
    {
        return Ok(Verdict::TooManyPlayers);
    }
    rng.save_rand2_state()?;
    let mut next = state.clone();
    let verdict = weigh(&mut next, (params, bid), rng);
    rng.restore_rand2_state()?;
    let verdict = verdict?;
    *state = next;
    Ok(verdict)
}

/// The bid weighed on the reseeded second generator.
fn weigh(
    state: &mut CareerState,
    (params, bid): (&CareerParams, &Bid),
    rng: &mut Rng,
) -> Result<Verdict, BidError> {
    let Bid {
        seller,
        wanted: (primary, second),
        offered: (swap, extra),
        amount,
    } = *bid;
    let scalars = &state.scalars;
    let day = Day {
        season: scalars.current_season_showing,
        seed: scalars.new_random_seed_copy,
        phase: scalars.view_random_phase,
    };
    let random_seed = scalars.random_seed;
    let selling = seller_team(state, seller)?;
    rng.randomize2(
        player_draw(&selling, usize::from(primary), day),
        random_seed,
    );
    let kept = rng.rand2();
    let (most, draws) = MONTH_RESEED;
    let divisor = scaled_word(rng.rand2(), low_word(draws)) + 1;
    let month = u16::from(state.scalars.view_random_phase) % (most / divisor);
    rng.randomize2(month ^ kept, random_seed);
    let refused = swap.is_some()
        && (remaining_swap_slots(state, params) == 0
            || (extra.is_some() && remaining_swap_slots(state, params) < 2));
    if refused {
        return refusal(state, bid);
    }
    // Faithful to the original: upstream's C keeps its first reading of these draws (two
    // discarded, the offered player's share's overwritten) before its second (one discarded, the
    // two shares).
    for _ in 0..ABANDONED_DRAWS {
        rng.rand2();
    }
    let shares = [rng.rand2(), rng.rand2()];
    let mut worth = value_of(state, seller, usize::from(primary))?;
    if let Some(second) = second {
        worth = worth.wrapping_add(value_of(state, seller, usize::from(second))?);
    }
    let club = state.scalars.sel_team_number;
    let mut total = amount;
    for ((player, draw), (span, least)) in [swap, swap.and(extra)]
        .into_iter()
        .zip(shares)
        .zip(OFFERED_SHARES)
    {
        let Some(player) = player else {
            break;
        };
        let share = scaled_word(draw, low_word(span)) + least;
        let valued = low_word(
            u32::from(share) * u32::from(value_of(state, club, usize::from(player))?) / PERCENT,
        );
        total = total.wrapping_add(snap(valued)?);
    }
    let [country, _] = club.to_be_bytes();
    let [seller_country, _] = seller.to_be_bytes();
    let price = |slot: u8| selling.price(usize::from(slot)).cast_unsigned();
    let above_level = seller_country != country && {
        let record = state.club.first_chunk::<RECORD_LEN>().expect("a record");
        let club_team = MatchTeam::selected(record);
        let prices = std::array::from_fn(|slot| club_team.price(slot).cast_unsigned());
        let level = low_word(u32::from(average_price(&prices)) * LEVEL_SHARE) / low_word(PERCENT);
        level < u16::from(price(primary))
            || second.is_some_and(|second| level < u16::from(price(second)))
    };
    let case = if above_level {
        0
    } else {
        let on_markets = in_either(state, (seller, primary))?
            && match second {
                Some(second) => in_either(state, (seller, second))?,
                None => true,
            };
        if on_markets {
            1
        } else {
            let listed = |slot: u8| selling.cards_injuries(usize::from(slot)) & LISTED_BIT != 0;
            if listed(primary) || second.is_some_and(listed) {
                2
            } else if rng.rand2() >= CHEAPER_DRAW {
                3
            } else {
                4
            }
        }
    };
    let (span, least) = ASKING[case];
    let share = scaled_word(rng.rand2(), low_word(span)) + least;
    let asking = low_word(u32::from(share) * u32::from(worth) / PERCENT);
    if total >= asking {
        return Ok(Verdict::Accepted);
    }
    let short = asking - total;
    let short_share = low_word(u32::from(short) * PERCENT / u32::from(asking));
    if state.scalars.offer_negotiation_attempt_count > MOST_TRIES || short_share >= COUNTER_WITHIN {
        return refusal(state, bid);
    }
    let (span, least) = COUNTER_SHARE;
    let share = scaled_word(rng.rand2(), low_word(span)) + least;
    let counter = snap_up(low_word(u32::from(share) * u32::from(asking) / PERCENT))?;
    Ok(Verdict::Countered(counter.wrapping_sub(total)))
}

/// A refused bid's reason (`reject:`), a player of the markets wanted taken off them
/// (`RemoveNegotiatedOfferPlayersFromMarkets`).
///
/// Faithful to the original: upstream's comments read its markets' search's 0 as not found; it is
/// found, as the code takes it.
fn refusal(state: &mut CareerState, bid: &Bid) -> Result<Verdict, BidError> {
    let (primary, second) = bid.wanted;
    let seller = bid.seller;
    let refusal = if in_either(state, (seller, primary))? {
        if second.is_some() {
            Refusal::PairListed
        } else {
            Refusal::Listed
        }
    } else {
        match second {
            Some(second) if in_either(state, (seller, second))? => Refusal::PairListed,
            Some(_) => Refusal::BothUnlisted,
            None => Refusal::Unlisted,
        }
    };
    if matches!(refusal, Refusal::Listed | Refusal::PairListed) {
        for player in [Some(primary), second].into_iter().flatten() {
            take_off_markets(state, (seller, player))?;
        }
    }
    Ok(Verdict::Refused(refusal))
}

/// A player taken off both markets and counted (`RemoveOfferPlayerFromMarketsAndCount`: of the
/// club's country, or of others).
fn take_off_markets(state: &mut CareerState, (team, player): (u16, u8)) -> Result<(), BidError> {
    remove(state, List::Contest, (team, player))?;
    remove(state, List::Foreign, (team, player))?;
    let scalars = &mut state.scalars;
    let counted = if team >> u8::BITS == scalars.sel_team_number >> u8::BITS {
        &mut scalars.removed_offer_players_from_selected_team_count
    } else {
        &mut scalars.removed_offer_players_from_other_teams_count
    };
    *counted = counted.wrapping_add(1);
    Ok(())
}

/// The selling club's players where upstream's `GetPlayer` reaches them: the menus' current
/// team's copy when it is it, else its record the career holds.
fn seller_team(state: &CareerState, seller: u16) -> Result<MatchTeam, BidError> {
    if seller == state.scalars.current_team_number {
        let (bytes, _) = state
            .teams
            .current
            .split_first_chunk::<RECORD_LEN>()
            .expect("a record");
        return Ok(MatchTeam::selected(bytes));
    }
    let held = state
        .held_team(seller, false)
        .ok_or(OfferError::NotHeld(seller))?;
    let record = state.held_record(held).ok_or(OfferError::NotHeld(seller))?;
    Ok(MatchTeam::selected(record))
}

/// `value` raised to the first value base not below it (`SnapUpToAvgTeamValueBase`: none for
/// none).
fn snap_up(value: u16) -> Result<u16, BidError> {
    if value == 0 {
        return Ok(0);
    }
    VALUE_BASES
        .iter()
        .copied()
        .find(|&base| value <= base)
        .ok_or(OfferError::Value(value).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::career;
    use openswos_rng::Generator;

    /// The selling club (the career's selected team).
    const SELLER: u16 = 0x0A02;

    /// A bid for the selling club's player 3, `amount` in cash.
    fn bid(amount: u16) -> Bid {
        Bid {
            seller: SELLER,
            wanted: (3, None),
            offered: (None, None),
            amount,
        }
    }

    /// A generator at `seed`.
    fn seeded(seed: u8) -> Rng {
        let mut rng = Rng::default();
        rng.secondary = Generator::new(seed, seed);
        rng
    }

    #[test]
    fn a_squad_past_30_draws_the_chairman_s_word_alone() {
        let mut state = career();
        state.scalars.career_num_players = 30;
        let before = state.clone();
        let mut rng = seeded(1);
        let verdict = evaluate_bid(&mut state, (&CareerParams::default(), &bid(0)), &mut rng);
        assert_eq!(verdict, Ok(Verdict::TooManyPlayers));
        assert_eq!((state, rng), (before, seeded(1)));
        assert_eq!(Verdict::TooManyPlayers.willing(), None);
        let mut state = career();
        state.scalars.career_num_players = u16::MAX;
        let verdict = evaluate_bid(
            &mut state,
            (&CareerParams::default(), &bid(0)),
            &mut seeded(1),
        );
        assert_ne!(
            verdict,
            Ok(Verdict::TooManyPlayers),
            "a word's count wraps to 0"
        );
    }

    #[test]
    fn a_bid_worth_the_price_is_accepted_and_the_generator_restored() {
        let mut state = career();
        let most = *VALUE_BASES.last().expect("bases");
        let mut rng = seeded(2);
        let verdict = evaluate_bid(&mut state, (&CareerParams::default(), &bid(most)), &mut rng);
        assert_eq!(verdict, Ok(Verdict::Accepted));
        assert_eq!(rng.secondary, seeded(2).secondary);
        assert!(rng.saved().is_empty());
        assert_eq!(Verdict::Accepted.willing(), Some(0));
        assert_eq!(Verdict::Countered(150).willing(), Some(-150));
    }

    #[test]
    fn a_refusal_of_a_player_on_the_markets_takes_him_off_them() {
        let mut state = career();
        state.scalars.home_market_players = vec![0; 100];
        let [country, ordinal] = SELLER.to_be_bytes();
        state.scalars.home_market_players[..3].copy_from_slice(&[country, ordinal, 3]);
        state.scalars.num_home_market_players = 1;
        assert_eq!(
            refusal(&mut state, &bid(0)),
            Ok(Verdict::Refused(Refusal::Listed))
        );
        assert_eq!(state.scalars.num_home_market_players, 0);
        assert_eq!(
            state.scalars.removed_offer_players_from_selected_team_count,
            1
        );
        // Off the markets now: refused for being unlisted, nothing taken.
        assert_eq!(
            refusal(&mut state, &bid(0)),
            Ok(Verdict::Refused(Refusal::Unlisted))
        );
        let pair = Bid {
            wanted: (3, Some(4)),
            ..bid(0)
        };
        assert_eq!(
            refusal(&mut state, &pair),
            Ok(Verdict::Refused(Refusal::BothUnlisted))
        );
        assert_eq!(Refusal::PairListed.code(), 4);
    }

    #[test]
    fn a_counter_offer_rounds_up_to_a_value_base() {
        assert_eq!(snap_up(0), Ok(0));
        assert_eq!((snap_up(6), snap_up(10)), (Ok(10), Ok(10)));
        let most = *VALUE_BASES.last().expect("bases");
        assert_eq!(
            snap_up(most + 1),
            Err(BidError::Offer(OfferError::Value(most + 1)))
        );
    }
}
