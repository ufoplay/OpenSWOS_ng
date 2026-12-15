//! The foreign market (docs/PLAN.md M7 #6e; upstream src/transfer_market.c `LoadPoolplyrDat`,
//! `FillForeignMarketPlayersData`, `FindPoolplyrDatPlayer`, `AddRandomForeignMarketPlayer`,
//! `FillForeignMarketPlayers`, `UpdateForeignMarketPlayers`): the world's transfer pool as the
//! career holds it (its file's records once loaded, the foreign pool's players' records copied
//! in), its players of other countries drawn into the foreign market by the second generator (in
//! the club's price range, mostly), the market filled each season and updated.
//!
//! Upstream counts the unchecked draws (`_foreignMarketRandomPickRetries`), which nothing reads:
//! not kept.

use openswos_sim::record_number;
use thiserror::Error;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_rng::{Rng, scaled};
use openswos_team_resource::layout::player_at;

use super::fill::{CHANGE_ROUND, CHANGE_SHIFT};
use super::{ENTRY_LEN, List, MarketError, add, find, remove};
use crate::contest::{Checks, DEARER, MOST_DRAWS, PickError, price_range};
use crate::match_stats::Game;
use crate::params::CareerParams;
use crate::state::{CareerState, MARKET_PLAYER_LEN, POOL_RECORD_LEN, POOL_RECORDS};

/// A transfer pool record's offsets: his place in his team, his player record.
const POOL_ORDINAL_AT: usize = 2;

/// See [`POOL_ORDINAL_AT`].
const POOL_PLAYER_AT: usize = 20;

/// A foreign pool record's offsets: his place in his team, his player record.
pub(crate) const MARKET_ORDINAL_AT: usize = 2;

/// See [`MARKET_ORDINAL_AT`].
pub(crate) const MARKET_PLAYER_AT: usize = 4;

/// A pick's attempts (`0xB4`), the last unchecked, when its first draw is a quarter's (`& 3`
/// none), else the one unchecked.
const ATTEMPTS: u16 = 0xB4;

/// See [`ATTEMPTS`].
const QUARTER_MASK: u16 = 3;

/// A word's draw's shift (`mulu #900; lsr.l #16`).
const WORD_SHIFT: u32 = 16;

/// A fill's players at most, and its draw's cut (`15 - (Rand2() & 7)`).
const FILL_MOST: u16 = 15;

/// See [`FILL_MOST`].
const FILL_CUT_MASK: u16 = 7;

/// Why the foreign market cannot change as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ForeignError {
    /// The transfer pool not of its file's records (upstream reads its buffer's).
    #[error("a transfer pool of {0} records")]
    Pool(usize),
    /// The foreign pool's players counted past its records (`_numForeignMarketPlayers2`).
    #[error("{0} foreign pool players past its records")]
    ForeignPool(u16),
    /// The transfer pool has no player to pick (the original draws for ever).
    #[error("no player to pick")]
    NoPick,
    /// The club's price range.
    #[error(transparent)]
    Range(#[from] PickError),
    /// The foreign market's list.
    #[error(transparent)]
    Market(#[from] MarketError),
}

/// The transfer pool loaded (`LoadPoolplyrDat`): the world's `pool` file's records when none
/// are (`_poolplyrLoaded`), then the foreign pool's players' records copied into theirs
/// (`FillForeignMarketPlayersData`, a career's game only: each of another country than the
/// club's, by his first byte, into the first pool record of his team's word and place).
///
/// # Errors
///
/// [`ForeignError::Pool`] when the pool is not of its file's records,
/// [`ForeignError::ForeignPool`] when the foreign pool counts past its records; the state is
/// left.
pub fn load_pool(
    state: &mut CareerState,
    pool: &[[u8; POOL_RECORD_LEN]],
    game: Game,
) -> Result<(), ForeignError> {
    let mut next = state.clone();
    if next.markets.transfer_pool.is_empty() {
        next.markets.transfer_pool = pool.to_vec();
    }
    match game {
        Game::Career => refresh_pool(&mut next)?,
        Game::Season => {}
    }
    *state = next;
    Ok(())
}

/// The foreign pool's players' records copied into the transfer pool's
/// (`FillForeignMarketPlayersData`).
fn refresh_pool(state: &mut CareerState) -> Result<(), ForeignError> {
    let count = state.scalars.num_foreign_market_players_2;
    let [country, _] = state.scalars.sel_team_number.to_be_bytes();
    let markets = &mut state.markets;
    let listed = markets
        .foreign_pool
        .get(..usize::from(count))
        .ok_or(ForeignError::ForeignPool(count))?;
    if count != 0 && markets.transfer_pool.len() != POOL_RECORDS {
        return Err(ForeignError::Pool(markets.transfer_pool.len()));
    }
    for market in listed.iter().filter(|market| market[0] != country) {
        let player = &market[..=MARKET_ORDINAL_AT];
        if let Some(record) = markets
            .transfer_pool
            .iter_mut()
            .find(|record| record[..2] == player[..2] && record[POOL_ORDINAL_AT] == player[2])
        {
            record[POOL_PLAYER_AT..].copy_from_slice(&market[MARKET_PLAYER_AT..MARKET_PLAYER_LEN]);
        }
    }
    Ok(())
}

/// The transfer pool's record of `team`'s player `ordinal` (`FindPoolplyrDatPlayer`): the first
/// of the team's number (its file's bytes, the country first) and place; none.
#[must_use]
pub fn find_pool_player(state: &CareerState, (team, ordinal): (u16, u8)) -> Option<usize> {
    state
        .markets
        .transfer_pool
        .iter()
        .position(|record| record_number(record) == team && record[POOL_ORDINAL_AT] == ordinal)
}

/// A transfer pool's player into the foreign market (`AddRandomForeignMarketPlayer`): the
/// club's price range (its dearest three steps more, in a byte); no attempt with the range's
/// check, or (a quarter's first draw) 179 ([`Checks`]); each draw a pool record by a word's draw,
/// of another country than the club's (its first byte), within the range while the checks last,
/// not in the market already.
///
/// Not upstream's: its quarter's first draw is the unchecked one. Corrected alike in the oracle's
/// copy of the C.
///
/// # Errors
///
/// A [`ForeignError`]; the state is left (the generator moved).
pub fn add_foreign_market_player(
    state: &mut CareerState,
    params: &CareerParams,
    rng: &mut Rng,
) -> Result<(), ForeignError> {
    let (lowest, highest) = price_range(state)?;
    let highest = highest.wrapping_add(DEARER);
    let [home, _] = state.scalars.sel_team_number.to_be_bytes();
    let pool = &state.markets.transfer_pool;
    if pool.len() != POOL_RECORDS {
        return Err(ForeignError::Pool(pool.len()));
    }
    let records = u32::try_from(POOL_RECORDS).expect("900");
    let mut checks = Checks::new(if rng.rand2() & QUARTER_MASK == 0 {
        ATTEMPTS
    } else {
        1
    });
    for _ in 0..MOST_DRAWS {
        let at = usize::try_from((u32::from(rng.random_word()) * records) >> WORD_SHIFT)
            .expect("a word");
        let record = &state.markets.transfer_pool[at];
        if record[0] == home {
            continue;
        }
        let player = (record_number(record), record[POOL_ORDINAL_AT]);
        let price = record[POOL_PLAYER_AT + player_at::PRICE];
        if checks.checked() && !(lowest..=highest).contains(&price) {
            checks.refused();
            continue;
        }
        if find(state, List::Foreign, player)?.is_some() {
            continue;
        }
        let mut next = state.clone();
        add(&mut next, params, List::Foreign, player)?;
        *state = next;
        return Ok(());
    }
    Err(ForeignError::NoPick)
}

/// The foreign market filled (`FillForeignMarketPlayers`): the pool loaded ([`load_pool`]), the
/// market emptied; none for a national team's manager; 15 less a draw of 8, by the params'
/// `foreign_refill_mult` (in a word), picked ([`add_foreign_market_player`]).
///
/// # Errors
///
/// A [`ForeignError`]; the state is left (the generator moved).
pub fn fill_foreign_market(
    state: &mut CareerState,
    (params, pool): (&CareerParams, &[[u8; POOL_RECORD_LEN]]),
    game: Game,
    rng: &mut Rng,
) -> Result<(), ForeignError> {
    let mut next = state.clone();
    load_pool(&mut next, pool, game)?;
    next.scalars.num_foreign_market_players = 0;
    if next.scalars.is_national_selector == 0 {
        let drawn = FILL_MOST - (rng.rand2() & FILL_CUT_MASK);
        let count = drawn.wrapping_mul(params.unsigned(UnsignedKnob::ForeignRefillMult));
        if count.cast_signed() > 0 {
            for _ in 0..count {
                add_foreign_market_player(&mut next, params, rng)?;
            }
        }
    }
    *state = next;
    Ok(())
}

/// The foreign market's updates (`UpdateForeignMarketPlayers`): while the backlog lasts
/// (`_foreignMarketUpdateBacklog`), and for none of a national team's manager, one fewer and, of
/// a market of players, a sixteenth of them (rounded up) drawn out, then as many picked in while
/// it has room (the params' `foreign_listing_capacity`).
///
/// # Errors
///
/// A [`ForeignError`]; the state is left (the generator moved).
pub fn update_foreign_market(
    state: &mut CareerState,
    params: &CareerParams,
    rng: &mut Rng,
) -> Result<(), ForeignError> {
    let most = params.unsigned(UnsignedKnob::ForeignListingCapacity);
    let mut next = state.clone();
    while next.scalars.is_national_selector == 0 && next.scalars.foreign_market_update_backlog != 0
    {
        next.scalars.foreign_market_update_backlog -= 1;
        let changes = next
            .scalars
            .num_foreign_market_players
            .wrapping_add(CHANGE_ROUND)
            >> CHANGE_SHIFT;
        if next.scalars.num_foreign_market_players == 0 || changes == 0 {
            break;
        }
        for _ in 0..changes {
            let players = next.scalars.num_foreign_market_players;
            if players == 0 {
                break;
            }
            let at = usize::try_from(scaled(rng.rand2(), u32::from(players))).expect("a word")
                * ENTRY_LEN;
            let entry = next
                .scalars
                .foreign_market_players
                .get(at..at + ENTRY_LEN)
                .ok_or(MarketError::List(players))?;
            let player = (u16::from_be_bytes([entry[0], entry[1]]), entry[2]);
            remove(&mut next, List::Foreign, player)?;
        }
        for _ in 0..changes {
            if next.scalars.num_foreign_market_players >= most {
                break;
            }
            add_foreign_market_player(&mut next, params, rng)?;
        }
    }
    *state = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::tests::{COUNTRY, career, fixed};
    use openswos_rng::Generator;

    /// The foreign market's entries.
    const ENTRIES: usize = 45;

    /// A pool's records: of the club's country's neighbour, each of a team and place by its index,
    /// priced 5.
    fn pool() -> Vec<[u8; POOL_RECORD_LEN]> {
        (0..POOL_RECORDS)
            .map(|at| {
                let mut record = [0; POOL_RECORD_LEN];
                let [high, low] = u16::try_from(at).expect("a word").to_be_bytes();
                record[0] = COUNTRY + 1;
                record[1] = high;
                record[POOL_ORDINAL_AT] = low;
                record[POOL_PLAYER_AT + player_at::PRICE] = 5;
                record
            })
            .collect()
    }

    /// The club's career, the foreign market empty.
    fn state() -> CareerState {
        let mut state = career();
        state.scalars.foreign_market_players = vec![0; ENTRY_LEN * ENTRIES];
        state
    }

    /// A generator at `seed`.
    fn seeded(seed: u8) -> Rng {
        let mut rng = Rng::default();
        rng.secondary = Generator::new(seed, seed);
        rng
    }

    #[test]
    fn the_pool_is_loaded_once_and_the_foreign_pool_s_records_copied_in() {
        let mut state = state();
        let mut market = [0; MARKET_PLAYER_LEN];
        let record = pool()[3];
        market[..=MARKET_ORDINAL_AT].copy_from_slice(&record[..=POOL_ORDINAL_AT]);
        market[MARKET_PLAYER_AT..].fill(7);
        state.markets.foreign_pool[0] = market;
        state.scalars.num_foreign_market_players_2 = 1;
        load_pool(&mut state, &pool(), Game::Career).expect("loaded");
        assert_eq!(state.markets.transfer_pool[3][POOL_PLAYER_AT..], [7; 38]);
        assert_eq!(state.markets.transfer_pool[4], pool()[4]);
        // Loaded: a second pool's records not taken; a season's game copies none.
        let mut season = self::state();
        season.markets.foreign_pool[0] = market;
        season.scalars.num_foreign_market_players_2 = 1;
        load_pool(&mut season, &pool(), Game::Season).expect("loaded");
        load_pool(&mut season, &[], Game::Season).expect("kept");
        assert_eq!(season.markets.transfer_pool, pool());
        season.scalars.num_foreign_market_players_2 = 500;
        assert_eq!(
            load_pool(&mut season, &[], Game::Career),
            Err(ForeignError::ForeignPool(500))
        );
    }

    #[test]
    fn a_pool_s_player_is_found_by_his_team_s_number_and_place() {
        let mut state = state();
        load_pool(&mut state, &pool(), Game::Season).expect("loaded");
        let record = pool()[300];
        let team = record_number(record);
        assert_eq!(
            find_pool_player(&state, (team, record[POOL_ORDINAL_AT])),
            Some(300)
        );
        assert_eq!(find_pool_player(&state, (team.swap_bytes(), 0)), None);
    }

    #[test]
    fn a_foreign_player_is_picked_from_the_pool_once() {
        let mut state = state();
        let params = CareerParams::default();
        assert_eq!(
            add_foreign_market_player(&mut state, &params, &mut fixed(0)),
            Err(ForeignError::Pool(0))
        );
        load_pool(&mut state, &pool(), Game::Career).expect("loaded");
        add_foreign_market_player(&mut state, &params, &mut seeded(3)).expect("picked");
        assert_eq!(state.scalars.num_foreign_market_players, 1);
        // The draws all 0: the same player, ever in the market.
        add_foreign_market_player(&mut state, &params, &mut fixed(0)).expect("picked");
        assert_eq!(
            add_foreign_market_player(&mut state, &params, &mut fixed(0)),
            Err(ForeignError::NoPick)
        );
        // The club's country's players never.
        let mut home = self::state();
        let own: Vec<_> = pool()
            .into_iter()
            .map(|mut record| {
                record[0] = COUNTRY;
                record
            })
            .collect();
        load_pool(&mut home, &own, Game::Career).expect("loaded");
        assert_eq!(
            add_foreign_market_player(&mut home, &params, &mut fixed(0)),
            Err(ForeignError::NoPick)
        );
    }

    #[test]
    fn a_player_out_of_the_range_is_picked_once_the_attempts_are_used_up() {
        // Every other pool player of the club's country, the rest priced 5, the club's worth
        // nothing: at most 3 in its range.
        let mut state = state();
        state.scalars.current_match_players[..].fill(0);
        let params = CareerParams::default();
        let mut players = pool();
        for record in players.iter_mut().step_by(2) {
            record[0] = COUNTRY;
        }
        load_pool(&mut state, &players, Game::Career).expect("loaded");
        for seed in 1..=u8::MAX {
            let mut state = state.clone();
            let mut rng = seeded(seed);
            let mut expected = rng.clone();
            add_foreign_market_player(&mut state, &params, &mut rng).expect("picked");
            assert_eq!(state.scalars.num_foreign_market_players, 1);
            // A quarter's first draw: 180 attempts; else one. The club's country's take none.
            let quarter = expected.rand2() & QUARTER_MASK == 0;
            let mut attempts = if quarter { ATTEMPTS } else { 1 };
            while attempts > 0 {
                let at = (u32::from(expected.random_word()) * 900) >> WORD_SHIFT;
                attempts -= u16::from(at % 2 == 1);
            }
            assert_eq!(rng, expected, "seed {seed}");
        }
    }

    #[test]
    fn a_fill_picks_15_less_a_draw_and_an_update_changes_a_sixteenth() {
        let mut state = state();
        let params = CareerParams::default();
        let mut rng = seeded(5);
        let drawn = FILL_MOST - (rng.clone().rand2() & FILL_CUT_MASK);
        fill_foreign_market(&mut state, (&params, &pool()), Game::Career, &mut rng)
            .expect("filled");
        assert_eq!(state.scalars.num_foreign_market_players, drawn);
        let filled = state.clone();
        state.scalars.foreign_market_update_backlog = 1;
        update_foreign_market(&mut state, &params, &mut seeded(6)).expect("updated");
        assert_eq!(state.scalars.num_foreign_market_players, drawn);
        assert_ne!(
            state.scalars.foreign_market_players,
            filled.scalars.foreign_market_players
        );
        let mut national = self::state();
        national.scalars.is_national_selector = 1;
        national.scalars.num_foreign_market_players = 4;
        fill_foreign_market(
            &mut national,
            (&params, &pool()),
            Game::Career,
            &mut fixed(0),
        )
        .expect("emptied");
        assert_eq!(national.scalars.num_foreign_market_players, 0);
        assert_eq!(national.markets.transfer_pool.len(), POOL_RECORDS);
    }
}
