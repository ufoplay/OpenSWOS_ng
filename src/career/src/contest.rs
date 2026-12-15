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

/// The draws a pick makes at most before it is refused: no player is left to pick (the
/// original's never end).
pub(crate) const MOST_DRAWS: u32 = 1 << 20;

/// The checks of a pick's draws: within the club's price range while its attempts last, then
/// none until a player is picked. Only a player refused for what he is worth (or a trialist)
/// takes an attempt; one of a club that cannot be picked from, or in the list already, is drawn
/// again without one.
///
/// Not upstream's: there each draw takes an attempt, so the attempts left count down past 0 from
/// 65,535, checked again; its second generator comes back to where it was after 65,536 draws, so
/// with no player in the range the pick never ended. Corrected alike in the oracle's copy of
/// the C.
pub(crate) struct Checks {
    /// The attempts left before the unchecked draws.
    left: u16,
}

impl Checks {
    /// The checks of a pick of `attempts`, the last unchecked. Faithful to the original: of none,
    /// a word's 65,535 are checked.
    pub(crate) fn new(attempts: u16) -> Self {
        Self {
            left: attempts.wrapping_sub(1),
        }
    }

    /// Whether the draw is checked.
    pub(crate) fn checked(&self) -> bool {
        self.left != 0
    }

    /// A checked draw's player refused: an attempt is taken.
    pub(crate) fn refused(&mut self) {
        self.left -= 1;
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
    /// No selected team has a player to pick (the original draws for ever).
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
/// range (its dearest three steps more, in a byte); no attempt with the range's check, or (an
/// odd first draw) half the selected teams' but one ([`Checks`]); each draw a selected team of
/// the club's file country, not the club, and one of its 16 (or a world club's own player past
/// them), within the range and not a trialist while the checks last, not in the contest already.
///
/// Not upstream's: its even first draw is the checked one. Corrected alike in the oracle's copy
/// of the C.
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
    let mut checks = Checks::new(if rng.rand2() & 1 == 0 { 1 } else { teams >> 1 });
    for _ in 0..MOST_DRAWS {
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
        if checks.checked() {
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
            let taken = player.is_some_and(|player| {
                (lowest..=highest).contains(&player.price)
                    && player.position_and_face & PlayerFlags::TRIALIST.bits() == 0
            });
            if !taken {
                checks.refused();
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
        // An even draw: no check (a team's player priced past the range taken).
        let mut state = with_teams(vec![team(COUNTRY, 2, 40)]);
        picked(&mut state, 2).expect("picked");
        assert_eq!(contest(&state), [(u16::from_be_bytes([COUNTRY, 2]), 2)]);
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

    /// A selected team's record of trialists alone: no checked draw takes one.
    fn trialists() -> [u8; RECORD_LEN] {
        let mut record = MatchTeam::selected(&team(COUNTRY, 2, 5));
        for slot in 0..PLAYERS {
            record.set_position_and_face(slot, PlayerFlags::TRIALIST.bits());
        }
        record.image().try_into().expect("a record")
    }

    #[test]
    fn the_attempts_are_the_trialists_refused_and_no_other_draw() {
        // Eight selected teams, the first `others` trialists', the rest the club's own record.
        for others in [8, 2, 1] {
            for seed in 1..=u8::MAX {
                let own = team(COUNTRY, 1, 5);
                let selected = (0..8)
                    .map(|at| if at < others { trialists() } else { own })
                    .collect();
                let mut state = with_teams(selected);
                let mut rng = seeded(seed);
                let mut expected = rng.clone();
                let params = CareerParams::default();
                pick_contest_player(
                    &mut state,
                    (&params, &numbering(false)),
                    &mut NoWorldSquad,
                    &mut rng,
                )
                .expect("picked");
                // An odd first draw: half the teams' attempts, three checked; an even one: one.
                let mut attempts = if expected.rand2() & 1 == 0 { 1 } else { 4 };
                while attempts > 0 {
                    if scaled(expected.rand2(), 8) < others {
                        expected.rand2();
                        attempts -= 1;
                    }
                }
                assert_eq!(rng, expected, "{others} clubs, seed {seed}");
            }
        }
    }

    #[test]
    fn the_checks_end_with_the_attempts_for_good() {
        let mut checks = Checks::new(3);
        for _ in 0..2 {
            assert!(checks.checked());
            checks.refused();
        }
        assert!(!checks.checked());
        assert!(!Checks::new(1).checked());
        // Half of one team: a word's attempts.
        let mut none = Checks::new(0);
        for _ in 0..u16::MAX {
            assert!(none.checked());
            none.refused();
        }
        assert!(!none.checked());
    }

    #[test]
    fn a_player_out_of_the_range_is_picked_once_the_attempts_are_used_up() {
        // The club's players worth nothing, another's 40 each: all of them picked in turn.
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
