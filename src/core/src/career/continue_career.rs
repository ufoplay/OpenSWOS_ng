//! A career's next season (docs/PLAN.md M7 #9c3; upstream src/career_init.c
//! `ContinueCareerNextSeason`, `ContinueCareer`): the manager retired after the career's last
//! season; else the chairman's farewell to a manager leaving for the offer he took (none when
//! sacked) or his opinion of the season, the world's season ended, the season's update, the new
//! club taken on with its funds or the club's starting balance, the new season begun.
//!
//! Upstream's mods' hooks (`ModHooks_CareerEvent`, `ModHooks_CareerSeasonEnd`,
//! `ModHooks_CareerBeforeContinue`) and the menus (`SetExitMenuFlag`, `ActivateMenu`) are the
//! front end's.

use thiserror::Error;

use openswos_career_params_json_resource::UnsignedKnob;
use openswos_rng::Rng;
use openswos_tac_resource::TeamTactics;

use super::auto_advance::{Running, Show};
use super::career_start::{CareerStartError, next_club, start_variables};
use super::chairman::ChairmanMessage;
use super::finances::WorldMoney;
use super::from_record::CareerLoads;
use super::init_career::CareerComponents;
use super::match_stats::Game;
use super::new_season::{
    NewSeason, NewSeasonComponents, NewSeasonError, NewSeasonWorld, held_prices, new_season,
};
use super::params::CareerParams;
use super::roster::WorldSquad;
use super::season_end::{
    SeasonEndComponents, SeasonEndError, SeasonUpdate, UpdateRecords, update_season,
};
use super::season_money::{SeasonMoneyError, starting_balance};
use super::season_review::{ReviewError, chairman_opinion};
use super::season_start::StartPlay;
use super::squads::BTeamError;
use super::state::CareerState;
use super::team_file::TeamFiles;
use super::trophies::Played;
use crate::career::state_hooks::with_split;
use crate::competition::place::Zones;
use crate::competition::running::RunningCompetition;
use crate::competition::tournament::TournamentState;

/// No offer accepted (`_teamNoOfferAccepted` `0xFFFF`).
const NO_OFFER: u16 = u16::MAX;

/// The game's type a retired manager's variables take (`InitCareerVariables(0)`: none).
const NO_GAME: u16 = 0;

/// Why a career's next season is refused.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum NextSeasonError {
    /// The chairman's opinion.
    #[error(transparent)]
    Opinion(#[from] ReviewError),
    /// The season's update.
    #[error(transparent)]
    Update(#[from] SeasonEndError),
    /// The new club taken on.
    #[error(transparent)]
    Club(#[from] CareerStartError),
    /// The club's starting balance.
    #[error(transparent)]
    Balance(#[from] SeasonMoneyError),
    /// The new season.
    #[error(transparent)]
    NewSeason(#[from] NewSeasonError),
    /// The B team's call-ups back.
    #[error(transparent)]
    BTeam(#[from] BTeamError),
}

/// What a career's next season needs of the world: the season's update's, the new season's,
/// the career's competitions' classes in play (the chairman's opinion's).
pub struct NextSeasonWorld<'a, N> {
    /// The season's update's.
    pub update: &'a SeasonUpdate<'a, N>,
    /// The new season's.
    pub season: &'a NewSeasonWorld<'a, N>,
    /// The career's competitions' classes in play.
    pub played: &'a Played,
}

/// The world's components a career's next season goes through: the season's end's, the new
/// season's, the career's.
pub type NextSeasonComponents<'a> = (
    &'a mut dyn SeasonEndComponents,
    &'a mut dyn NewSeasonComponents,
    &'a mut dyn CareerComponents,
);

/// A career's next season: what the chairman said at the season's end, the season begun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextSeason {
    /// The chairman's message at the season's end: his farewell to a manager leaving for the
    /// offer he took (none when sacked), else his opinion of the season.
    pub said: Option<ChairmanMessage>,
    /// The new season.
    pub begun: NewSeason,
}

/// The manager retired after the career's last season (`ContinueCareer`'s: the season shown
/// the params' last): the chairman's message of retirement, the game's variables a game of
/// none's at tick `tick` (the session's tactics `table`'s user slots the career's:
/// [`start_variables`]); none in another season (the career goes on: [`next_season`]).
///
/// # Errors
///
/// [`start_variables`]'s; the state is left part changed.
pub fn retire(
    state: &mut CareerState,
    params: &CareerParams,
    (tick, table): (u16, &mut [TeamTactics]),
    rng: &mut Rng,
) -> Result<Option<ChairmanMessage>, CareerStartError> {
    let last = params.unsigned(UnsignedKnob::NumSeasons).wrapping_sub(1);
    if state.scalars.current_season_showing != last {
        return Ok(None);
    }
    let national = state.scalars.is_national_selector != 0;
    start_variables(state, (NO_GAME, tick), table, rng)?;
    Ok(Some(ChairmanMessage::Retirement { national }))
}

/// A career's next season (`ContinueCareerNextSeason`), in upstream's order: an offer accepted,
/// the chairman's farewell (none when sacked); else his opinion of the season
/// ([`chairman_opinion`], the world's stage titles [`CareerComponents::stage_titles`]). The
/// world's season ended (its squad's [`WorldSquad::season_ended`]), the season's update
/// ([`update_season`], its menus shown by `show`); the offer's club taken on with its funds
/// ([`next_club`]), else the club's starting balance ([`starting_balance`]); the new season
/// begun on the update's scratch ([`new_season`]).
///
/// # Errors
///
/// [`NextSeasonError`]'s; the state is left part changed, as upstream's halts leave it.
pub fn next_season<F, S, N, R, W, M>(
    state: &mut CareerState,
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (world, records): (&NextSeasonWorld<'_, N>, UpdateRecords<'_>),
    (play, results, squad, money): (&mut StartPlay<'_, '_, F, S>, &mut R, &mut W, &mut M),
    (season_end, components, career): NextSeasonComponents<'_>,
    (running, show): (Running, Show<'_>),
    rng: &mut Rng,
) -> Result<NextSeason, NextSeasonError>
where
    F: TeamFiles,
    S: Fn(u8) -> Option<u8>,
    N: Fn(u8) -> bool,
    R: CareerLoads,
    W: WorldSquad,
    M: WorldMoney,
{
    let national = state.scalars.is_national_selector != 0;
    let offer = state.scalars.team_no_offer_accepted;
    let said = if offer == NO_OFFER {
        let held = state.clone();
        let prices = move |number: u16| held_prices(&held, number);
        let stage_titles = career.stage_titles(state);
        Some(with_split(state, |split, state| {
            let zones = Zones {
                splits: world.season.splits,
                state: split,
            };
            chairman_opinion(
                state,
                (world.season.params, world.played, stage_titles),
                zones,
                &prices,
            )
        })?)
    } else {
        (state.scalars.youre_sacked == 0).then_some(ChairmanMessage::Leaving { national })
    };
    let context = (world.season.params, play.play.reader.numbering);
    squad.season_ended(state, context, rng)?;
    let mut scratch = update_season(
        state,
        (&mut *competition, &mut *tournament),
        (world.update, records),
        (&mut *play.play, results, season_end),
        (running, Game::Career),
        show,
        rng,
    )?;
    if offer == NO_OFFER {
        let held = state.clone();
        let prices = move |number: u16| held_prices(&held, number);
        with_split(state, |split, state| {
            let zones = Zones {
                splits: world.season.splits,
                state: split,
            };
            starting_balance(state, rng, zones, &prices)
        })?;
    } else {
        let funds = state.scalars.team_funds_accepted.cast_unsigned();
        next_club(state, (play.play.reader, &mut *squad), (offer, funds), rng)?;
    }
    let begun = new_season(
        state,
        (competition, tournament),
        world.season,
        (play, squad, money, components),
        (&mut scratch, Game::Career),
        rng,
    )?;
    Ok(NextSeason { said, begun })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::career_start::tests::table;
    use crate::career::state::{Contests, Markets, SeasonTotals, Teams};
    use crate::sim::CAREER_RECORD_LEN;
    use openswos_career_save_resource::CareerScalars;

    /// A career's game (`GAME_TYPE_CAREER`).
    const CAREER_GAME: u16 = 4;

    /// The game's tick at the retirement.
    const TICK: u16 = 0x1234;

    /// A career's state of season `showing`, a national coach's or not.
    fn state_of(showing: u16, national: bool) -> CareerState {
        CareerState {
            scalars: CareerScalars {
                current_season_showing: showing,
                is_national_selector: u16::from(national),
                game_type: CAREER_GAME,
                ..CareerScalars::default()
            },
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: Vec::new(),
            world: Default::default(),
        }
    }

    #[test]
    fn the_manager_retires_after_the_last_season_only() {
        let params = CareerParams::default();
        let last = params.unsigned(UnsignedKnob::NumSeasons) - 1;
        let mut table = table();
        for (showing, national, retired) in [
            (
                last,
                false,
                Some(ChairmanMessage::Retirement { national: false }),
            ),
            (
                last,
                true,
                Some(ChairmanMessage::Retirement { national: true }),
            ),
            (last - 1, false, None),
            (last + 1, true, None),
        ] {
            let mut state = state_of(showing, national);
            let mut rng = Rng::default();
            let said = retire(&mut state, &params, (TICK, &mut table), &mut rng);
            assert_eq!(said, Ok(retired), "season {showing}");
            let expected_game = if retired.is_some() {
                NO_GAME
            } else {
                CAREER_GAME
            };
            assert_eq!(state.scalars.game_type, expected_game, "season {showing}");
            if retired.is_some() {
                assert_eq!(state.scalars.random_seed, TICK, "the tick");
            }
        }
    }
}
