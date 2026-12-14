//! The career contest's pick (docs/PLAN.md M7 #5b; upstream src/transfer_market.c
//! `AddCareerTeamPlayer`, src/diy_competition.c `GetLowestAndHighestPlayerPrice`): a selected
//! team's player of the club's country, by the second generator, into the career contest (the
//! home market's list), after one of the club's offers took a player of its own away.
//!
//! Upstream counts the picks drawn without the price's check (`_homeMarketRandomPickRetries`),
//! which nothing reads: not kept.

use openswos_sim::record_number;
use thiserror::Error;

use openswos_common::TeamFileNumber;
use openswos_rng::{Rng, scaled};
use openswos_team_resource::PlayerFlags;

use super::market::{List, MarketError, add, find};
use super::params::CareerParams;
use super::roster::{ExtraPlayer, WorldSquad};
use super::state::{CareerState, CareerStateError};
use openswos_sim::{CAREER_LINE_UP, MatchTeam, PLAYERS};
use openswos_world::TeamNumbering;

/// The players a draw picks among (`& 0xF`).
const PLAYER_MASK: u16 = 0xF;

/// The steps past the club's dearest a pick may be priced (`addq.w #3`, in a byte).
pub(crate) const DEARER: u8 = 3;

/// The draws a pick makes at most before it is refused: with the checks ended ([`Checks`]),
/// no player is left to pick (upstream's never end).
pub(crate) const MOST_DRAWS: u32 = 1 << 20;

/// The unchecked draw a pick's checks end at: its second, 65,536 draws after its first.
const LAST_UNCHECKED: u32 = 2;

/// The checks of a pick's draws: each draw's within the club's price range but the one its
/// draws left reach 0 at; they count down from 65,535 past it, checked again, until they reach
/// 0 once more.
///
/// The original checks for ever. Its second generator comes back to where it was after 65,536
/// draws, so an unchecked draw that finds no player can be the same each time: with no player
/// in the range either (a club whose players are worth nothing), the pick never ended. Corrected
/// alike in the oracle's copy of the C.
pub(crate) struct Checks {
    /// The draws left before an unchecked one.
    left: u16,
    /// The unchecked draws made.
    unchecked: u32,
}

impl Checks {
    /// The checks of a pick of `left` draws.
    pub(crate) fn new(left: u16) -> Self {
        Self { left, unchecked: 0 }
    }

    /// Whether the next draw is checked.
    pub(crate) fn next(&mut self) -> bool {
        self.left = self.left.wrapping_sub(1);
        if self.left == 0 {
            self.unchecked += 1;
        }
        self.left != 0 && self.unchecked < LAST_UNCHECKED
    }
}

/// Why the pick cannot be made as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PickError {
    /// The club's players past its line-up's places (`_careerNumPlayers`).
    #[error("the club's {0} players past its line-up's places")]
    Players(u16),
    /// A line-up place fielding a record past the club's 32 (upstream reads past them).
    #[error("record {0} past the club's")]
    Record(usize),
    /// A team drawn past the selected teams held (upstream reads past them).
    #[error("team {0} past the selected teams held")]
    Team(usize),
    /// No selected team has a player to pick (upstream draws for ever).
    #[error("no player to pick")]
    NoPick,
    /// The contest's list.
    #[error(transparent)]
    Market(#[from] MarketError),
    /// The club's state does not give its team.
    #[error(transparent)]
    State(#[from] CareerStateError),
}

/// The cheapest and the dearest of the club's players (`GetLowestAndHighestPlayerPrice`): the
/// prices of the club's record (`_careerTeam`) its line-up's first `_careerNumPlayers` places
/// field; 255 and 0 without players.
///
/// # Errors
///
/// [`PickError::Players`] past the line-up's places, [`PickError::Record`] for a place's record
/// past the club's.
pub(crate) fn price_range(state: &CareerState) -> Result<(u8, u8), PickError> {
    let players = state.scalars.career_num_players;
    let line_up = state
        .scalars
        .current_match_players
        .get(..usize::from(players))
        .ok_or(PickError::Players(players))?;
    let club = state.club_team()?;
    line_up
        .iter()
        .try_fold((u8::MAX, 0), |(lowest, highest), &record| {
            let record = usize::from(record);
            if record >= CAREER_LINE_UP {
                return Err(PickError::Record(record));
            }
            let price = club.price(record).cast_unsigned();
            Ok((lowest.min(price), highest.max(price)))
        })
}

/// A selected team's player into the career contest (`AddCareerTeamPlayer`): the club's price
/// range (its dearest three steps more, in a byte); a draw without the range's check, or (an
/// even first draw) half the selected teams' draws, the last without it; each draw a selected
/// team of the club's file country, not the club, and one of its 16 (or a world club's own
/// player past them), within the range and not a trialist while the checks last, not in the
/// contest already.
///
/// Faithful to the original: past the unchecked draw the draws left count down from 65,535,
/// checked again (until the next: [`Checks`]).
///
/// # Errors
///
/// A [`PickError`]; the state is left (the generator moved).
pub fn pick_contest_player<W: WorldSquad>(
    state: &mut CareerState,
    (params, numbering): (&CareerParams, &TeamNumbering),
    world: &mut W,
    rng: &mut Rng,
) -> Result<(), PickError> {
    let (lowest, highest) = price_range(state)?;
    let highest = highest.wrapping_add(DEARER);
    let club = state.scalars.sel_team_number;
    let [country, _] = club.to_be_bytes();
    let home = numbering.file_country(TeamFileNumber(country));
    let teams = state.scalars.num_selected_teams_inner;
    let mut checks = Checks::new(if rng.rand2() & 1 == 0 { teams >> 1 } else { 1 });
    for _ in 0..MOST_DRAWS {
        let checked = checks.next();
        let at = usize::try_from(scaled(rng.rand2(), u32::from(teams))).expect("a word");
        let record = state.teams.selected.get(at).ok_or(PickError::Team(at))?;
        if numbering.file_country(TeamFileNumber(record[0])) != home {
            continue;
        }
        let team = record_number(record);
        if team == club {
            continue;
        }
        let pick = world.market_pick(state, team, rng.rand2() & PLAYER_MASK, rng);
        if checked {
            let player = if usize::from(pick) < PLAYERS {
                let drawn = MatchTeam::selected(record);
                let slot = usize::from(pick);
                Some(ExtraPlayer {
                    price: drawn.price(slot).cast_unsigned(),
                    position_and_face: drawn.position_and_face(slot),
                })
            } else {
                world.extra_player(state, team, pick)
            };
            let Some(player) = player else {
                continue;
            };
            let priced = (lowest..=highest).contains(&player.price);
            if !priced || player.position_and_face & PlayerFlags::TRIALIST.bits() != 0 {
                continue;
            }
        }
        let [ordinal, _] = pick.to_le_bytes();
        if find(state, List::Contest, (team, ordinal))?.is_some() {
            continue;
        }
        let mut next = state.clone();
        add(&mut next, params, List::Contest, (team, ordinal))?;
        *state = next;
        return Ok(());
    }
    Err(PickError::NoPick)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::NoWorldSquad;
    use crate::roster::tests::{CLUB, COUNTRY, career, fixed, numbering};
    use openswos_rng::Generator;
    use openswos_sim::RECORD_LEN;

    /// The contest's list's entries' bytes, its entries (the original's 25).
    const ENTRY_LEN: usize = 4;

    /// See [`ENTRY_LEN`].
    const ENTRIES: usize = 25;

    /// A selected team's record: `country`'s `ordinal`, its players priced `price`.
    fn team(country: u8, ordinal: u8, price: u8) -> [u8; RECORD_LEN] {
        let mut record = [0; RECORD_LEN];
        record[0] = country;
        record[1] = ordinal;
        let mut team = MatchTeam::selected(&record);
        for slot in 0..PLAYERS {
            team.set_price(slot, price.cast_signed());
        }
        team.image().try_into().expect("a record")
    }

    /// `state`'s career contest's entries: each team's number and player.
    fn contest(state: &CareerState) -> Vec<(u16, u8)> {
        let scalars = &state.scalars;
        scalars
            .home_market_players
            .chunks(ENTRY_LEN)
            .take(usize::from(scalars.num_home_market_players))
            .map(|entry| (u16::from_be_bytes([entry[0], entry[1]]), entry[2]))
            .collect()
    }

    /// A generator at `seed`.
    fn seeded(seed: u8) -> Rng {
        let mut rng = Rng::default();
        rng.secondary = Generator::new(seed, seed);
        rng
    }

    /// The pick on `state`, the generator's draws all `draw`.
    fn picked(state: &mut CareerState, draw: u8) -> Result<(), PickError> {
        let params = CareerParams::default();
        pick_contest_player(
            state,
            (&params, &numbering(false)),
            &mut NoWorldSquad,
            &mut fixed(draw),
        )
    }

    /// The club's career, its selected teams `selected`, an empty contest.
    fn with_teams(selected: Vec<[u8; RECORD_LEN]>) -> CareerState {
        let mut state = career();
        state.scalars.num_selected_teams_inner = u16::try_from(selected.len()).expect("few");
        state.teams.selected = selected.into();
        state.scalars.home_market_players = vec![0; ENTRY_LEN * ENTRIES];
        state
    }

    #[test]
    fn the_club_s_price_range_is_its_line_up_s() {
        // Its 20 players' prices: their records' in 10.
        assert_eq!(price_range(&career()), Ok((0, 9)));
        let mut none = career();
        none.scalars.career_num_players = 0;
        assert_eq!(price_range(&none), Ok((u8::MAX, 0)));
        let mut wild = career();
        wild.scalars.current_match_players[3] = 40;
        assert_eq!(price_range(&wild), Err(PickError::Record(40)));
        wild.scalars.career_num_players = 33;
        assert_eq!(price_range(&wild), Err(PickError::Players(33)));
    }

    #[test]
    fn a_player_of_another_club_of_the_country_is_picked() {
        // An odd draw: one unchecked draw (a team's player priced past the range taken).
        let mut state = with_teams(vec![team(COUNTRY, 2, 40)]);
        picked(&mut state, 1).expect("picked");
        assert_eq!(contest(&state), [(u16::from_be_bytes([COUNTRY, 2]), 1)]);
    }

    #[test]
    fn a_draw_of_the_club_or_another_country_is_drawn_again_for_ever() {
        let mut state = with_teams(vec![team(COUNTRY, 1, 5)]);
        assert_eq!(
            u16::from_be_bytes([state.teams.selected[0][0], state.teams.selected[0][1]]),
            CLUB
        );
        let before = state.clone();
        assert_eq!(picked(&mut state, 1), Err(PickError::NoPick));
        assert_eq!(state, before);
        let mut abroad = with_teams(vec![team(COUNTRY + 1, 2, 5)]);
        assert_eq!(picked(&mut abroad, 1), Err(PickError::NoPick));
    }

    #[test]
    fn a_player_in_the_contest_is_not_picked_twice() {
        let mut state = with_teams(vec![team(COUNTRY, 2, 5)]);
        picked(&mut state, 1).expect("picked");
        // The draws all 1: the same player, ever in the contest.
        assert_eq!(picked(&mut state, 1), Err(PickError::NoPick));
        assert_eq!(contest(&state).len(), 1);
    }

    #[test]
    fn a_checked_draw_leaves_trialists_and_the_last_is_unchecked() {
        // An even draw (0), two teams: one draw, unchecked.
        let mut state = with_teams(vec![team(COUNTRY, 2, 5), team(COUNTRY, 3, 5)]);
        picked(&mut state, 0).expect("picked");
        assert_eq!(contest(&state), [(u16::from_be_bytes([COUNTRY, 2]), 0)]);
        // Four teams: a checked draw (the trialist left), then the unchecked one takes him.
        let mut trialist = with_teams(vec![team(COUNTRY, 2, 5); 4]);
        let mut drawn = MatchTeam::selected(&trialist.teams.selected[0]);
        drawn.set_position_and_face(0, PlayerFlags::TRIALIST.bits());
        trialist.teams.selected[0] = drawn.image().try_into().expect("a record");
        picked(&mut trialist, 0).expect("picked");
        assert_eq!(contest(&trialist), [(u16::from_be_bytes([COUNTRY, 2]), 0)]);
    }

    #[test]
    fn the_checks_end_at_the_second_unchecked_draw() {
        let mut checks = Checks::new(3);
        let first = (1..)
            .find(|_| !checks.next())
            .expect("the first unchecked draw");
        assert_eq!(first, 3);
        let period = usize::from(u16::MAX);
        assert!((0..period).all(|_| checks.next()), "checked again");
        assert!((0..2 * period).all(|_| !checks.next()), "checked no more");
    }

    #[test]
    fn a_player_out_of_the_range_is_picked_when_the_unchecked_draw_finds_none() {
        // The club's players worth nothing, another's 40 each: all of them picked in turn, the
        // unchecked draws' ones in the contest already in the end.
        let mut state = with_teams(vec![team(COUNTRY, 2, 40)]);
        state.scalars.current_match_players[..].fill(0);
        let params = CareerParams::default();
        let mut rng = seeded(9);
        let picks = usize::from(PLAYER_MASK) + 1;
        for picked in 1..=picks {
            pick_contest_player(
                &mut state,
                (&params, &numbering(false)),
                &mut NoWorldSquad,
                &mut rng,
            )
            .expect("picked");
            assert_eq!(contest(&state).len(), picked);
        }
    }

    #[test]
    fn a_draw_past_the_teams_held_is_refused() {
        let mut state = with_teams(Vec::new());
        state.scalars.num_selected_teams_inner = 2;
        assert_eq!(picked(&mut state, 0x80), Err(PickError::Team(1)));
    }
}
