//! The career contest's fill and updates (docs/PLAN.md M7 #6e; upstream src/transfer_market.c
//! `FillCareerTeamPlayers`, `UpdateHomeMarketPlayers`): a season's contest of the selected
//! teams' players (two fifths of their sixteens, a draw's cut, at most 25), and its updates (each
//! one in the backlog a sixteenth of its players out, as many picked in while there is room).

use openswos_rng::Rng;

use super::{ENTRY_LEN, List, remove};
use crate::career::contest::{PickError, pick_contest_player};
use crate::career::params::CareerParams;
use crate::career::roster::WorldSquad;
use crate::career::state::CareerState;
use crate::world::TeamNumbering;

/// The career contest's most players (`HOME_MARKET_MAX`).
const HOME_MOST: u16 = 25;

/// The share of the selected teams' players a fill picks: their sixteens' 40ths (`× 16 / 40`).
const FILL_SHARE: (u32, u32) = (16, 40);

/// A fill's cut's draw (`& 0x1F`, of 256ths), the draw a fill past the most is cut by (`& 7`).
const CUT_MASK: u16 = 0x1F;

/// See [`CUT_MASK`].
const PAST_MOST_MASK: u16 = 7;

/// A draw's shift.
const DRAW_SHIFT: u32 = 8;

/// The players an update's change counts in, rounded up (`+ 15 >> 4`).
const CHANGE_ROUND: u16 = 15;

/// See [`CHANGE_ROUND`].
const CHANGE_SHIFT: u16 = 4;

/// The career contest filled (`FillCareerTeamPlayers`): emptied; none for a national team's
/// manager; two fifths of the selected teams' sixteens, less a draw's cut, at most 25 (less a
/// draw of 8), picked ([`pick_contest_player`]).
///
/// # Errors
///
/// A [`PickError`]; the state is left (the generator moved).
pub fn fill_home_market<W: WorldSquad>(
    state: &mut CareerState,
    context: (&CareerParams, &TeamNumbering),
    world: &mut W,
    rng: &mut Rng,
) -> Result<(), PickError> {
    let mut next = state.clone();
    next.scalars.num_home_market_players = 0;
    if next.scalars.is_national_selector == 0 {
        let (sixteens, fortieths) = FILL_SHARE;
        let teams = u32::from(next.scalars.num_selected_teams_inner);
        let mut count = low_word(teams * sixteens / fortieths);
        if count != 0 {
            let cut = u32::from(rng.rand2() & CUT_MASK);
            count -= low_word((cut * u32::from(count)) >> DRAW_SHIFT);
            if count > HOME_MOST {
                count = HOME_MOST - (rng.rand2() & PAST_MOST_MASK);
            }
            for _ in 0..count {
                pick_contest_player(&mut next, context, world, rng)?;
            }
        }
    }
    *state = next;
    Ok(())
}

/// The career contest's updates (`UpdateHomeMarketPlayers`): while the backlog lasts
/// (`_homeMarketUpdateBacklog`), and for none of a national team's manager, one fewer and, of a
/// contest of players, a sixteenth of them (rounded up) drawn out, then as many picked in while
/// it has room.
///
/// # Errors
///
/// A [`PickError`]; the state is left (the generator moved).
pub fn update_home_market<W: WorldSquad>(
    state: &mut CareerState,
    context: (&CareerParams, &TeamNumbering),
    world: &mut W,
    rng: &mut Rng,
) -> Result<(), PickError> {
    let mut next = state.clone();
    while next.scalars.is_national_selector == 0 && next.scalars.home_market_update_backlog != 0 {
        next.scalars.home_market_update_backlog -= 1;
        let changes = next
            .scalars
            .num_home_market_players
            .wrapping_add(CHANGE_ROUND)
            >> CHANGE_SHIFT;
        if next.scalars.num_home_market_players == 0 || changes == 0 {
            break;
        }
        for _ in 0..changes {
            let players = next.scalars.num_home_market_players;
            if players == 0 {
                break;
            }
            let at = usize::try_from((u32::from(rng.rand2()) * u32::from(players)) >> DRAW_SHIFT)
                .expect("a word")
                * ENTRY_LEN;
            let entry = next
                .scalars
                .home_market_players
                .get(at..at + ENTRY_LEN)
                .ok_or(super::MarketError::List(players))?;
            let player = (u16::from_be_bytes([entry[0], entry[1]]), entry[2]);
            remove(&mut next, List::Contest, player)?;
        }
        for _ in 0..changes {
            if next.scalars.num_home_market_players >= HOME_MOST {
                break;
            }
            pick_contest_player(&mut next, context, world, rng)?;
        }
    }
    *state = next;
    Ok(())
}

/// The low word of `value`.
fn low_word(value: u32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::roster::NoWorldSquad;
    use crate::career::roster::tests::{COUNTRY, career, fixed, numbering};
    use crate::sim::RECORD_LEN;
    use openswos_rng::Generator;

    /// The contest's entries.
    const ENTRIES: usize = 25;

    /// The club's career, `teams` selected teams of its country (another club), an empty
    /// contest.
    fn with_teams(teams: usize) -> CareerState {
        let mut state = career();
        let mut record = [0; RECORD_LEN];
        record[0] = COUNTRY;
        record[1] = 2;
        state.teams.selected = vec![record; teams];
        state.scalars.num_selected_teams_inner = u16::try_from(teams).expect("few");
        state.scalars.home_market_players = vec![0; ENTRY_LEN * ENTRIES];
        state
    }

    /// A generator at `seed`.
    fn seeded(seed: u8) -> Rng {
        let mut rng = Rng::default();
        rng.secondary = Generator::new(seed, seed);
        rng
    }

    #[test]
    fn a_fill_picks_two_fifths_of_the_teams_sixteens_less_a_cut() {
        let mut state = with_teams(10);
        state.scalars.num_home_market_players = 3;
        let params = CareerParams::default();
        // 10 × 16 / 40: 4, the cut a draw of 0's none.
        let mut rng = seeded(1);
        let mut first = rng.clone();
        let cut = (u32::from(first.rand2() & CUT_MASK) * 4) >> DRAW_SHIFT;
        fill_home_market(
            &mut state,
            (&params, &numbering(false)),
            &mut NoWorldSquad,
            &mut rng,
        )
        .expect("filled");
        assert_eq!(u32::from(state.scalars.num_home_market_players), 4 - cut);
        let mut national = with_teams(10);
        national.scalars.num_home_market_players = 3;
        national.scalars.is_national_selector = 1;
        fill_home_market(
            &mut national,
            (&params, &numbering(false)),
            &mut NoWorldSquad,
            &mut fixed(0),
        )
        .expect("emptied");
        assert_eq!(national.scalars.num_home_market_players, 0);
        let mut none = with_teams(2);
        fill_home_market(
            &mut none,
            (&params, &numbering(false)),
            &mut NoWorldSquad,
            &mut fixed(0),
        )
        .expect("none");
        assert_eq!(none.scalars.num_home_market_players, 0);
    }

    #[test]
    fn an_update_takes_a_sixteenth_out_and_as_many_in_for_each_in_the_backlog() {
        let mut state = with_teams(10);
        let params = CareerParams::default();
        fill_home_market(
            &mut state,
            (&params, &numbering(false)),
            &mut NoWorldSquad,
            &mut seeded(7),
        )
        .expect("filled");
        let filled = state.scalars.num_home_market_players;
        let before = state.clone();
        update_home_market(
            &mut state,
            (&params, &numbering(false)),
            &mut NoWorldSquad,
            &mut seeded(9),
        )
        .expect("none in the backlog");
        assert_eq!(state, before);
        state.scalars.home_market_update_backlog = 2;
        update_home_market(
            &mut state,
            (&params, &numbering(false)),
            &mut NoWorldSquad,
            &mut seeded(9),
        )
        .expect("updated");
        assert_eq!(state.scalars.home_market_update_backlog, 0);
        assert_eq!(state.scalars.num_home_market_players, filled);
        assert_ne!(
            state.scalars.home_market_players,
            before.scalars.home_market_players
        );
    }
}
