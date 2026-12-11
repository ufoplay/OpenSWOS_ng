//! Buying and selling (docs/PLAN.md M7 #6i; upstream src/transfer_market.c
//! `Career_RemovePlayerFromTeamInternal`, `Career_RemovePlayerAndAddAsTrialist`,
//! `Career_TransferPlayerAndAddReplacedToMarketPool`, `Career_AcceptOffer_SellPlayer`,
//! `Career_AcceptOffer_BuyPlayer`; src/teams.c `SetBenchPlayersNumbers`): a player bought from
//! another club (his record copied into the club's first free one, his place after the match's
//! bench, his team's record a new trialist of its own, into the career pool), a player sold to
//! another club (in the place of its cheapest of his position's order, into the career pool;
//! his record from the club's squad), a deal accepted (the money, then each player of it bought
//! or sold, the teams' values to be reckoned again, the offers pruned).
//!
//! Upstream's mods are told each move (`ModHooks_PlayerMoved`): the mods are not the game's.

use thiserror::Error;

use openswos_rng::Rng;

use super::chairman::ChairmanMessage;
use super::finances::{WorldMoney, clamp_balance, clear_overdraft_if_recovered, commit_balance};
use super::market::transfer_list::{self, TransferListError};
use super::market::{self, List, MarketError, prune_offers, remaining_swap_slots};
use super::match_stats::Game;
use super::pool::{PoolError, add_pool_player};
use super::roster::removal::remove_from_roster;
use super::roster::{
    Roster, RosterError, WorldSquad, checked, free_squad_number, insert_place, numbers_kept,
    record_of,
};
use super::state::{CareerState, CareerStateError, HeldTeam};
use super::tables::TRANSFER_REPLACEMENT_ORDERS;
use super::team_file::{
    PlayerRef, TeamFileError, TeamFiles, TeamReader, player_at, player_of, player_record,
    player_record_mut, team_pointer,
};
use super::trialist::{TrialistError, convert_other_to_trialist};
use super::wages::{WageError, update_wage};
use crate::sim::{MatchTeam, PLAYER_LEN, PLAYERS, RECORD_LEN};

/// A player record's offsets: his shirt, his position and face, his goals' columns, his form.
const SHIRT_AT: usize = 2;

/// See [`SHIRT_AT`].
const FACE_AT: usize = 26;

/// See [`SHIRT_AT`].
const GOALS_AT: usize = 33;

/// See [`SHIRT_AT`].
const FORM_AT: usize = 37;

/// A player's goals' columns (`goalStats[4]`).
const GOALS_COLUMNS: usize = 4;

/// A player's position and face's bits: a trialist's mark (`PF_TRIALIST`), in form
/// (`PF_INFORM`); the position's shift.
const TRIALIST_BIT: u8 = 0x04;

/// See [`TRIALIST_BIT`].
const IN_FORM: u8 = 0x01;

/// See [`TRIALIST_BIT`].
const POSITION_SHIFT: u8 = 5;

/// None (a selected player's place: `0xFFFF`).
const NONE: u16 = u16::MAX;

/// The bench's places, numbered past the starters (`SetBenchPlayersNumbers`: 11 to 15).
const BENCH: std::ops::Range<u16> = 11..16;

/// A buying club without a player of any position of the order (upstream halts).
pub const NO_REPLACEMENT: u16 = 0x7272;

/// A price no player is cheaper than, which a player of it is taken for none
/// (`bestPrice = 0xFF`).
const DEAREST: u8 = 0xFF;

/// A deal's thousands of pounds (`offerAmount * 1000`).
const THOUSAND: u32 = 1000;

/// A team's players' values to be reckoned again (`TEAM_VALUES_DIRTY`).
const VALUES_DIRTY: u8 = 1;

/// What buying and selling take: the roster's (the params, the numbering, the world's squad),
/// the world's team files, a career's game or a season's, whether an automatic advance is in
/// progress.
#[derive(Debug)]
pub struct Market<'a, F, W> {
    /// The roster's.
    pub roster: Roster<'a, W>,
    /// The world's team files.
    pub files: &'a F,
    /// A career's game or a season's.
    pub game: Game,
    /// Whether an automatic advance is in progress (`_careerAutoAdvanceInProgress`).
    pub auto_advance: bool,
}

impl<'a, F, W> Market<'a, F, W> {
    /// The reader of the career's teams.
    fn reader(&self) -> TeamReader<'a, F> {
        TeamReader {
            files: self.files,
            numbering: self.roster.numbering,
            game: self.game,
            auto_advance: self.auto_advance,
        }
    }
}

/// A deal (`_offerOrdinals`): the other team, the players of the side giving them (the first,
/// a second), the players the other side gives with them (a swap's, a second), the cash in
/// thousands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deal {
    /// The other team's number (`teamOffering`).
    pub team: u16,
    /// The player wanted (`offerPrimaryPlayerOrdinal`).
    pub primary: u8,
    /// A second wanted (`numExtraPlayersWanted`), none.
    pub second: Option<u8>,
    /// A player given in exchange (`offerSwapPlayerOrdinal`), none.
    pub swap: Option<u8>,
    /// A second given (`offerExtraPlayerOrdinal`), none.
    pub extra: Option<u8>,
    /// The cash, in thousands (`offerAmount`).
    pub amount: u16,
}

/// Why a player cannot be bought or sold as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TransferError {
    /// Upstream halts (`PanicHaltLoop`) with this reason.
    #[error("upstream halts with {0:#06x}")]
    Halt(u16),
    /// A player's record past his team's.
    #[error("record {0} past its team's")]
    Record(usize),
    /// A new player's place past the club's players (upstream writes before its line-up).
    #[error("place {place} past the club's {players} players")]
    Insert {
        /// The place.
        place: u16,
        /// The club's players.
        players: u16,
    },
    /// The transfer list's players past its entries.
    #[error("{0} players on the transfer list past its entries")]
    TransferList(u16),
    /// The markets' lists or offers.
    #[error(transparent)]
    Market(#[from] MarketError),
    /// A team read.
    #[error(transparent)]
    TeamFile(#[from] TeamFileError),
    /// A trialist made.
    #[error(transparent)]
    Trialist(#[from] TrialistError),
    /// The club's squad.
    #[error(transparent)]
    Roster(#[from] RosterError),
    /// The career pool.
    #[error(transparent)]
    Pool(#[from] PoolError),
    /// A wage reckoned.
    #[error(transparent)]
    Wage(#[from] WageError),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

impl From<TransferListError> for TransferError {
    fn from(TransferListError(count): TransferListError) -> Self {
        Self::TransferList(count)
    }
}

/// Team `team`'s player `ordinal` off the markets (`Career_RemovePlayerFromTeamInternal`): his
/// offers gone; the club's off its transfer list (the selected player's place none when his),
/// another's off the career contest and the foreign market.
///
/// # Errors
///
/// As the lists'; the state is left.
pub fn remove_from_team(
    state: &mut CareerState,
    (team, ordinal): (u16, u8),
) -> Result<(), TransferError> {
    let mut next = state.clone();
    market::remove_player_from_offers(&mut next, team, ordinal)?;
    if team == next.scalars.sel_team_number {
        transfer_list::remove(&mut next, u16::from(ordinal))?;
        if next.scalars.sel_team_selected_player_position == u16::from(ordinal) {
            next.scalars.sel_team_selected_player_position = NONE;
        }
    } else {
        market::remove(&mut next, List::Contest, (team, ordinal))?;
        market::remove(&mut next, List::Foreign, (team, ordinal))?;
    }
    *state = next;
    Ok(())
}

/// Team `team`'s player of record `ordinal` bought (`Career_RemovePlayerAndAddAsTrialist`): off
/// the markets, marked a trialist, his goals cleared (in his team's record); copied into the
/// club's first record its line-up does not field, kept for the training match, placed after
/// the starters and the primary slot's bench (at most last), the bench's numbers given
/// ([`set_bench_numbers`]); one more player, a free squad number, his wage. A world club's player
/// past its 16 listed as gone; else his team's record made a new trialist of its own, into the
/// career pool ([`convert_other_to_trialist`]), and the world told of the sale. The club's record.
///
/// # Errors
///
/// A [`TransferError`]; the state is left (the generator moved).
pub fn buy_player<F: TeamFiles, W: WorldSquad>(
    state: &mut CareerState,
    market: &mut Market<'_, F, W>,
    (team, ordinal): (u16, u8),
    rng: &mut Rng,
) -> Result<usize, TransferError> {
    let reader = market.reader();
    let mut next = state.clone();
    remove_from_team(&mut next, (team, ordinal))?;
    let other = team != next.scalars.current_team_number && team != next.scalars.sel_team_number;
    let source = if other && usize::from(ordinal) >= PLAYERS {
        let player = market
            .roster
            .world
            .extra_record(&next, team, u16::from(ordinal))
            .ok_or(TeamFileError::Record(usize::from(ordinal), team))?;
        Source::Extra(mark_bought(player))
    } else {
        Source::Held(player_of(&mut next, &reader, team, usize::from(ordinal))?)
    };
    let players = checked(&next)?;
    let fielded = &next.scalars.current_match_players[..players];
    let free = (0..=u8::MAX)
        .find(|record| !fielded.contains(record))
        .expect("a byte the line-up does not hold");
    let slot = record_of(free)?;
    let count = next.scalars.career_num_players;
    *next
        .scalars
        .training_match_saved_players
        .get_mut(players)
        .ok_or(RosterError::Players(count))? = free;
    let bytes = match source {
        Source::Held(source) => mark_bought(
            player_record_mut(&mut next, source).ok_or(TransferError::Record(source.record))?,
        ),
        Source::Extra(bytes) => bytes,
    };
    let own = PlayerRef {
        team: if next.club_players_in_current() {
            HeldTeam::Current
        } else {
            HeldTeam::Club
        },
        record: slot,
    };
    *player_record_mut(&mut next, own).ok_or(TransferError::Record(slot))? = bytes;
    let insert = insert_place(&next)?;
    let shift = count.wrapping_sub(insert).cast_signed();
    if shift > 0 && insert > count {
        return Err(TransferError::Insert {
            place: insert,
            players: count,
        });
    }
    let place = if shift > 0 {
        usize::from(insert)
    } else {
        players
    };
    let line_up = &mut next.scalars.current_match_players;
    line_up.copy_within(place..players, place + 1);
    line_up[place] = free;
    set_bench_numbers(&mut next, &reader)?;
    next.scalars.career_num_players = count + 1;
    free_squad_number(&mut next, reader.numbering, slot)?;
    let facts = market.roster.world.wage_facts(&next, slot);
    update_wage(&mut next, market.roster.params, slot, facts)?;
    if usize::from(ordinal) >= PLAYERS {
        let player = player_record(&next, own).ok_or(TransferError::Record(slot))?;
        let name: Vec<u8> = player[NAME_RANGE]
            .iter()
            .copied()
            .take_while(|&byte| byte != 0)
            .collect();
        market
            .roster
            .world
            .extra_left(&mut next, team, u16::from(ordinal), &name);
        *state = next;
        return Ok(slot);
    }
    convert_other_to_trialist(&mut next, &reader, (team, usize::from(ordinal)), rng)?;
    let params = market.roster.params;
    market
        .roster
        .world
        .after_sale(&mut next, (&reader, params), (team, u16::from(ordinal)))?;
    *state = next;
    Ok(slot)
}

/// Where a player bought is.
enum Source {
    /// In a record the career holds.
    Held(PlayerRef),
    /// A world club's player past its 16, already marked ([`mark_bought`]): his record's bytes.
    Extra([u8; PLAYER_LEN]),
}

/// The player record `player` of a player bought: marked a trialist, his goals cleared (where
/// his team holds him); its bytes.
fn mark_bought(player: &mut [u8; PLAYER_LEN]) -> [u8; PLAYER_LEN] {
    player[FACE_AT] |= TRIALIST_BIT;
    player[GOALS_AT..GOALS_AT + GOALS_COLUMNS].fill(0);
    *player
}

/// A player record's name's bytes (`playerName[23]`).
const NAME_RANGE: std::ops::Range<usize> = 3..26;

/// The club's player of record `ordinal` sold to team `team`
/// (`Career_TransferPlayerAndAddReplacedToMarketPool`): off the markets; by his position's order
/// (`TRANSFER_REPLACEMENT_ORDERS`), the buying team's last cheapest player of the first position
/// it has one of (a player priced 255 taken for none, as upstream's) gives him his place (his
/// shirt kept), marked a trialist, not in form, his form and goals cleared; that place off the
/// markets and into the career pool, one more of the offers' swap slots used; the club's record
/// out of its squad (`remove_from_roster`).
///
/// # Errors
///
/// [`TransferError::Halt`] when the buying team has no player of any position of the order
/// ([`NO_REPLACEMENT`]); as the others'. The state is left (the generator moved).
pub fn sell_player<F: TeamFiles, W: WorldSquad>(
    state: &mut CareerState,
    market: &mut Market<'_, F, W>,
    (team, ordinal): (u16, u8),
    rng: &mut Rng,
) -> Result<(), TransferError> {
    let reader = market.reader();
    let mut next = state.clone();
    let club = next.scalars.sel_team_number;
    remove_from_team(&mut next, (club, ordinal))?;
    let ours = player_of(&mut next, &reader, club, usize::from(ordinal))?;
    let sold = *player_record(&next, ours).ok_or(TransferError::Record(ours.record))?;
    let buyer = team_pointer(&mut next, &reader, team)?;
    let record: [u8; RECORD_LEN] = *next.held_record(buyer).ok_or(TransferError::Record(0))?;
    let players = MatchTeam::selected(&record);
    let position = usize::from(sold[FACE_AT] >> POSITION_SHIFT);
    let order = TRANSFER_REPLACEMENT_ORDERS
        .get(position)
        .ok_or(TransferError::Halt(NO_REPLACEMENT))?;
    let replaced = order
        .iter()
        .find_map(|&role| {
            let mut best = (None, DEAREST);
            for slot in 0..PLAYERS {
                let price = players.price(slot);
                if players.position_and_face(slot) >> POSITION_SHIFT == role
                    && i16::from(price) <= i16::from(best.1)
                {
                    best = (Some(slot), price.cast_unsigned());
                }
            }
            // Faithful to the original: a cheapest priced 255 is taken for none.
            best.0.filter(|_| best.1 != DEAREST)
        })
        .ok_or(TransferError::Halt(NO_REPLACEMENT))?;
    let place = PlayerRef {
        team: buyer,
        record: replaced,
    };
    let bytes = {
        let player = player_record_mut(&mut next, place).ok_or(TransferError::Record(replaced))?;
        let shirt = player[SHIRT_AT];
        *player = sold;
        player[SHIRT_AT] = shirt;
        player[FACE_AT] = (player[FACE_AT] | TRIALIST_BIT) & !IN_FORM;
        player[FORM_AT] = 0;
        player[GOALS_AT..GOALS_AT + GOALS_COLUMNS].fill(0);
        *player
    };
    let replaced = u8::try_from(replaced).expect("a team's record");
    remove_from_team(&mut next, (team, replaced))?;
    add_pool_player(&mut next, (team, replaced), &bytes)?;
    next.scalars.offer_swap_slots_used = next.scalars.offer_swap_slots_used.wrapping_add(1);
    remove_from_roster(&mut next, &mut market.roster, usize::from(ordinal), rng)?;
    *state = next;
    Ok(())
}

/// The bench's numbers (`SetBenchPlayersNumbers` of the club's record, `_careerTeam`): unless
/// its team keeps its numbers, the players of its number's places 11 to 15 numbered 12 to 16.
pub(crate) fn set_bench_numbers<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
) -> Result<(), TransferError> {
    if numbers_kept(state, reader.numbering)? {
        return Ok(());
    }
    let club = state.club_team()?;
    let number = u16::from_be_bytes([club.country(), club.ordinal()]);
    for place in BENCH {
        let player = player_at(state, reader, number, place)?;
        let shirt = u8::try_from(place + 1).expect("a shirt");
        player_record_mut(state, player).ok_or(TransferError::Record(player.record))?[SHIRT_AT] =
            shirt;
    }
    Ok(())
}

/// Team `team`'s values and the club's to be reckoned again: the team read again
/// (`GetTeamPointer`), then its record's flag and the club's record's (`_careerTeam`).
fn mark_values<F: TeamFiles>(
    state: &mut CareerState,
    reader: &TeamReader<'_, F>,
    team: u16,
) -> Result<(), TransferError> {
    let held = team_pointer(state, reader, team)?;
    let record = state
        .held_record_mut(held)
        .ok_or(TransferError::Record(0))?;
    let mut values = MatchTeam::selected(record);
    values.set_values_dirty(VALUES_DIRTY);
    *record = values.image().try_into().expect("a record");
    let mut club = state.club_team()?;
    club.set_values_dirty(VALUES_DIRTY);
    state.set_club(&club)?;
    Ok(())
}

/// The money of a deal of `amount` thousands: the season's totals committed when due
/// (`commit_balance`), then the balance moved by `signed` (in a 32-bit word that wraps, as
/// upstream's) and counted, clamped, the overdraft's warning lifted if recovered.
fn pay(state: &mut CareerState, money: &mut impl WorldMoney, (amount, sale): (u16, bool)) {
    commit_balance(state, money);
    let cash = (u32::from(amount) * THOUSAND).cast_signed();
    let scalars = &mut state.scalars;
    if sale {
        scalars.new_balance = scalars.new_balance.wrapping_add(cash);
        scalars.player_sales = scalars.player_sales.wrapping_add(cash);
    } else {
        scalars.new_balance = scalars.new_balance.wrapping_sub(cash);
        scalars.player_purchases = scalars.player_purchases.wrapping_add(cash);
    }
    clamp_balance(scalars);
    clear_overdraft_if_recovered(scalars);
}

/// Another club's offer for the club's players accepted (`Career_AcceptOffer_SellPlayer`): the
/// cash in; the player it gives in exchange bought, then the first wanted sold; with no second
/// wanted, the second it gives bought; else the second it gives bought and the second wanted
/// sold. The two teams' values to be reckoned again, the offers pruned; no swap slot left, the
/// offers gone and the chairman's word (`ChairmanMessage::NoFurtherSales`).
///
/// # Errors
///
/// A [`TransferError`]; the state is left (the generator moved).
pub fn accept_sale<F: TeamFiles, W: WorldSquad>(
    state: &mut CareerState,
    (market, money): (&mut Market<'_, F, W>, &mut impl WorldMoney),
    deal: &Deal,
    rng: &mut Rng,
) -> Result<Option<ChairmanMessage>, TransferError> {
    let mut next = state.clone();
    pay(&mut next, money, (deal.amount, true));
    let team = deal.team;
    if let Some(swap) = deal.swap {
        buy_player(&mut next, market, (team, swap), rng)?;
    }
    sell_player(&mut next, market, (team, deal.primary), rng)?;
    if let Some(extra) = deal.extra {
        buy_player(&mut next, market, (team, extra), rng)?;
    }
    if let Some(second) = deal.second {
        sell_player(&mut next, market, (team, second), rng)?;
    }
    mark_values(&mut next, &market.reader(), team)?;
    prune_offers(&mut next, market.roster.params)?;
    let mut word = None;
    if remaining_swap_slots(&next, market.roster.params) == 0 {
        next.scalars.num_offers = 0;
        word = Some(ChairmanMessage::NoFurtherSales);
    }
    *state = next;
    Ok(word)
}

/// The club's bid accepted (`Career_AcceptOffer_BuyPlayer`): the cash out; the first wanted
/// bought, then the club's player given in exchange sold; with no second wanted, the club's
/// second given sold; else the second wanted bought and the club's second given sold. The two
/// teams' values to be reckoned again, the offers pruned.
///
/// # Errors
///
/// A [`TransferError`]; the state is left (the generator moved).
pub fn accept_purchase<F: TeamFiles, W: WorldSquad>(
    state: &mut CareerState,
    (market, money): (&mut Market<'_, F, W>, &mut impl WorldMoney),
    deal: &Deal,
    rng: &mut Rng,
) -> Result<(), TransferError> {
    let mut next = state.clone();
    pay(&mut next, money, (deal.amount, false));
    let team = deal.team;
    buy_player(&mut next, market, (team, deal.primary), rng)?;
    if let Some(swap) = deal.swap {
        sell_player(&mut next, market, (team, swap), rng)?;
    }
    if let Some(second) = deal.second {
        buy_player(&mut next, market, (team, second), rng)?;
    }
    if let Some(extra) = deal.extra {
        sell_player(&mut next, market, (team, extra), rng)?;
    }
    mark_values(&mut next, &market.reader(), team)?;
    prune_offers(&mut next, market.roster.params)?;
    *state = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::finances::NoWorldMoney;
    use crate::career::params::CareerParams;
    use crate::career::roster::ExtraPlayer;
    use crate::career::roster::tests::{
        CLUB, COUNTRY, PLAYERS as CLUB_PLAYERS, career, fixed, numbering,
    };
    use crate::career::squads::{BTeamError, ReturnContext};
    use crate::career::wages::WageFacts;
    use crate::competition::team_pool::TeamPools;
    use crate::sim::PLAYER_LEN;

    /// The selected team of the club's country the shared career holds.
    const SELLER: u16 = 0x0A02;

    /// The offset of a team record's first player.
    const FIRST: usize = RECORD_LEN - PLAYER_LEN * PLAYERS;

    /// A world without files (the career's teams all held), amending none.
    struct NoFiles;

    impl TeamFiles for NoFiles {
        fn records(&self, _: u8) -> Option<Vec<[u8; RECORD_LEN]>> {
            None
        }

        fn amend(&self, _: u8, _: &mut [[u8; RECORD_LEN]], _: Game, _: &mut TeamPools) {}
    }

    /// A world told of the sales.
    #[derive(Default)]
    struct Sales(Vec<(u16, u16)>);

    impl WorldSquad for Sales {
        fn own_leaving(&mut self, _: &mut CareerState, _: usize) {}

        fn wage_facts(&mut self, _: &CareerState, _: usize) -> WageFacts {
            WageFacts::default()
        }

        fn market_pick(&mut self, _: &CareerState, _: u16, pick: u16, _: &mut Rng) -> u16 {
            pick
        }

        fn extra_player(&mut self, _: &CareerState, _: u16, _: u16) -> Option<ExtraPlayer> {
            None
        }

        fn extra_record(
            &mut self,
            _: &CareerState,
            _: u16,
            _: u16,
        ) -> Option<&mut [u8; PLAYER_LEN]> {
            None
        }

        fn called_up(&self, _: &CareerState, _: usize) -> bool {
            false
        }

        fn extra_left(&mut self, _: &mut CareerState, _: u16, _: u16, _: &[u8]) {}

        fn after_sale<F: TeamFiles>(
            &mut self,
            _: &mut CareerState,
            _: (&TeamReader<'_, F>, &CareerParams),
            player: (u16, u16),
        ) -> Result<(), TransferError> {
            self.0.push(player);
            Ok(())
        }

        fn take_added(&mut self, _: &mut CareerState) -> bool {
            false
        }

        fn club_loaded(&mut self, _: &mut CareerState) {}

        fn job_change(&mut self, _: &mut CareerState) {}

        fn career_started(&mut self, _: &mut CareerState) {}

        fn season_ended(
            &mut self,
            _: &mut CareerState,
            _: ReturnContext<'_>,
            _: &mut Rng,
        ) -> Result<(), BTeamError> {
            Ok(())
        }
    }

    /// `f` with a market of the default params, no second files, no files, `world`.
    fn with_market<T>(
        world: &mut Sales,
        f: impl FnOnce(&mut Market<'_, NoFiles, Sales>) -> T,
    ) -> T {
        let params = CareerParams::default();
        let numbering = numbering(false);
        let roster = Roster {
            params: &params,
            numbering: &numbering,
            world,
        };
        f(&mut Market {
            roster,
            files: &NoFiles,
            game: Game::Career,
            auto_advance: false,
        })
    }

    /// The seller's player of record `slot`'s bytes.
    fn seller_player(state: &CareerState, slot: usize) -> [u8; PLAYER_LEN] {
        let at = FIRST + slot * PLAYER_LEN;
        state.teams.selected[0][at..at + PLAYER_LEN]
            .try_into()
            .expect("a player")
    }

    #[test]
    fn a_player_off_the_markets_leaves_the_club_s_list_or_another_s() {
        let mut state = career();
        state.scalars.players_on_transfer_market_ids = Some(vec![4, 0, 0, 0, 0]);
        state.scalars.num_players_on_transfer_market = 1;
        state.scalars.sel_team_selected_player_position = 4;
        remove_from_team(&mut state, (CLUB, 4)).expect("removed");
        assert_eq!(state.scalars.num_players_on_transfer_market, 0);
        assert_eq!(state.scalars.sel_team_selected_player_position, NONE);
        let mut other = career();
        other.scalars.home_market_players = vec![0; 100];
        other.scalars.home_market_players[..3].copy_from_slice(&[COUNTRY, 2, 7]);
        other.scalars.num_home_market_players = 1;
        other.scalars.foreign_market_players = vec![0; 100];
        other.scalars.foreign_market_players[..3].copy_from_slice(&[COUNTRY, 2, 7]);
        other.scalars.num_foreign_market_players = 1;
        remove_from_team(&mut other, (SELLER, 7)).expect("removed");
        assert_eq!(
            (
                other.scalars.num_home_market_players,
                other.scalars.num_foreign_market_players
            ),
            (0, 0)
        );
    }

    #[test]
    fn a_player_bought_joins_after_the_bench_his_club_given_a_trialist() {
        let mut state = career();
        let bought = seller_player(&state, 3);
        let mut world = Sales::default();
        let record = with_market(&mut world, |market| {
            buy_player(&mut state, market, (SELLER, 3), &mut fixed(0))
        });
        assert_eq!(record, Ok(20));
        let scalars = &state.scalars;
        assert_eq!(scalars.career_num_players, CLUB_PLAYERS + 1);
        // Five legs past the eleven: his place 16.
        assert_eq!(scalars.current_match_players[16], 20);
        let club = state.club_team().expect("the club");
        assert_eq!(club.position_and_face(20) & TRIALIST_BIT, TRIALIST_BIT);
        assert_eq!(club.name_byte(20, 0), bought[NAME_RANGE.start]);
        // The bench numbered 12 to 16 by its places.
        let bench = usize::from(scalars.current_match_players[13]);
        assert_eq!(club.shirt(bench), 14);
        // His club's record a new trialist, into the career pool.
        assert_eq!(state.scalars.num_foreign_market_players_2, 1);
        assert_eq!(state.scalars.transfer_pool_slots_used, 1);
        assert_eq!(world.0, vec![(SELLER, 3)]);
    }

    #[test]
    fn a_player_sold_takes_the_buyer_s_cheapest_of_his_order_its_shirt_kept() {
        let mut state = career();
        let mut buyer = MatchTeam::selected(&state.teams.selected[0]);
        for slot in 0..PLAYERS {
            buyer.set_price(slot, 9);
            buyer.set_shirt(slot, 50);
        }
        // Two of the cheapest: the last taken.
        buyer.set_price(4, 2);
        buyer.set_price(9, 2);
        state.teams.selected[0] = buyer.image().try_into().expect("a record");
        let sold = *player_record(
            &state,
            PlayerRef {
                team: HeldTeam::Club,
                record: 5,
            },
        )
        .expect("ours");
        let mut world = Sales::default();
        with_market(&mut world, |market| {
            sell_player(&mut state, market, (SELLER, 5), &mut fixed(0))
        })
        .expect("sold");
        let taken = seller_player(&state, 9);
        assert_eq!(taken[NAME_RANGE], sold[NAME_RANGE]);
        assert_eq!(taken[SHIRT_AT], 50);
        assert_eq!(taken[FACE_AT] & TRIALIST_BIT, TRIALIST_BIT);
        assert_eq!(state.scalars.career_num_players, CLUB_PLAYERS - 1);
        assert_eq!(state.scalars.num_foreign_market_players_2, 1);
        assert_eq!(state.scalars.offer_swap_slots_used, 1);
    }

    #[test]
    fn a_buyer_with_only_players_priced_255_halts() {
        let mut state = career();
        let mut buyer = MatchTeam::selected(&state.teams.selected[0]);
        for slot in 0..PLAYERS {
            buyer.set_price(slot, -1);
        }
        state.teams.selected[0] = buyer.image().try_into().expect("a record");
        let before = state.clone();
        let mut world = Sales::default();
        let sold = with_market(&mut world, |market| {
            sell_player(&mut state, market, (SELLER, 5), &mut fixed(0))
        });
        assert_eq!(sold, Err(TransferError::Halt(NO_REPLACEMENT)));
        assert_eq!(state, before);
    }

    #[test]
    fn a_sale_brings_its_cash_in_a_purchase_takes_it_out() {
        let deal = Deal {
            team: SELLER,
            primary: 5,
            second: None,
            swap: None,
            extra: None,
            amount: 100,
        };
        let mut sale = career();
        sale.scalars.new_balance = 1000;
        sale.scalars.offer_swap_slot_limit = 1;
        let mut world = Sales::default();
        let word = with_market(&mut world, |market| {
            accept_sale(&mut sale, (market, &mut NoWorldMoney), &deal, &mut fixed(0))
        });
        // The last swap slot used: no further sales, the offers gone.
        assert_eq!(word, Ok(Some(ChairmanMessage::NoFurtherSales)));
        assert_eq!(
            (sale.scalars.new_balance, sale.scalars.player_sales),
            (101_000, 100_000)
        );
        assert_eq!(sale.scalars.num_offers, 0);
        let mut purchase = career();
        purchase.scalars.new_balance = 1000;
        let deal = Deal { primary: 3, ..deal };
        with_market(&mut world, |market| {
            accept_purchase(
                &mut purchase,
                (market, &mut NoWorldMoney),
                &deal,
                &mut fixed(0),
            )
        })
        .expect("bought");
        assert_eq!(
            (
                purchase.scalars.new_balance,
                purchase.scalars.player_purchases
            ),
            (-99_000, 100_000)
        );
        assert_eq!(purchase.scalars.career_num_players, CLUB_PLAYERS + 1);
    }
}
