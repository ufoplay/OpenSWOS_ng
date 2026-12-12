//! How a competition's fixture is played (docs/PLAN.md M8 #3b2; upstream src/diy_competition.c
//! `DIY_PlayOrSimulateLeagueFixture`'s selector, `DIY_PlayCupMatchAndAdvance`'s mode): its
//! result simulated (RESULT) or its match played by the engine (VIEW MATCH, MATCH, the match
//! watched), the line-up asked first (`SetupPlayers`, [`super::line_up`]), the played result
//! cached for the competition's asks; a canceled match leaves the competition begun. A world's
//! long bench (`LongBench_LeagueMatch`) is its component's.

use openswos_rng::Rng;
use openswos_team_resource::TeamControls;
use thiserror::Error;

use super::{
    FixtureGame, PlayedError, cup_game, cup_keeps_extra_parts, league_game, normal_time_alone,
};
use openswos_competition::cup::{
    CupFixture, CupHooks, CupPlayError, begin_cup_match, decide_cup_match, end_cup_round,
    record_cup_match,
};
use openswos_competition::league::{
    Components, Fixture, LeagueRules, PlayError, advance_result, begin_fixture, fixture_result,
    record_result,
};
use openswos_competition::results::{MatchResults, Played, Sides};
use openswos_competition::running::{RunningCompetition, TeamBytes};
use openswos_competition::start::LoadedTeam;
use openswos_competition::table::TableTeams;
use openswos_competition::tournament::TournamentState;
use openswos_sim::{Simulation, Squads};

/// The selectors' codes: RESULT, VIEW MATCH, MATCH, the match watched.
const SELECTORS: [Selector; 4] = [
    Selector::Result,
    Selector::ViewMatch,
    Selector::Match,
    Selector::Watched,
];

/// How a fixture is played: the competitions' menus' entries (upstream's selector, 0 to 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Selector {
    /// RESULT: simulated (0).
    Result,
    /// VIEW MATCH: played, the squad's changes the competition's (1).
    ViewMatch,
    /// MATCH: played, the squad's changes allowed (2).
    Match,
    /// Played and watched: nobody numbered (3, `SetupPlayers`' mode 1).
    Watched,
}

/// A selector's code past the four.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("selector {0} is none of the four")]
pub struct NotASelector(pub u16);

impl TryFrom<u16> for Selector {
    type Error = NotASelector;

    fn try_from(code: u16) -> Result<Self, Self::Error> {
        SELECTORS
            .get(usize::from(code))
            .copied()
            .ok_or(NotASelector(code))
    }
}

/// How the line-up is asked before a fixture's match (`SetupPlayers`' parameters).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineUpAsked {
    /// The bench's size shown (`maxSubs`: a league's `leagueMaxSubstitutes`, a cup's
    /// `pointsForAWin`).
    pub bench: i16,
    /// The menu's excluded entries (the competition's `substitutesCount`).
    pub exclude: i16,
    /// The squad's changes allowed.
    pub squad_changes: bool,
    /// Nobody numbered (a match watched).
    pub watched: bool,
}

impl Selector {
    /// Whether the engine plays the fixture's match (all but RESULT).
    #[must_use]
    pub const fn played(self) -> bool {
        match self {
            Self::Result => false,
            Self::ViewMatch | Self::Match | Self::Watched => true,
        }
    }

    /// The line-up asked before the fixture of `competition` (a cup's when `cup`), its squad's
    /// changes `squad_changes` (the competition's: `_diyTournamentType`, a career's): a played
    /// match's always (MATCH's changes allowed, the watched match's nobody numbered); a simulated
    /// one's only when a side's `controls` are a human's and no season's update or career's
    /// advance runs (`advancing`: upstream's own deviation), its changes none.
    #[must_use]
    pub fn line_up(
        self,
        competition: &RunningCompetition,
        cup: bool,
        (squad_changes, controls, advancing): (bool, [u8; 2], bool),
    ) -> Option<LineUpAsked> {
        let bench = if cup {
            competition.points_for_win()
        } else {
            competition.league_max_substitutes()
        };
        let asked = |squad_changes, watched| LineUpAsked {
            bench: bench.cast_signed(),
            exclude: competition.substitutes_count(),
            squad_changes,
            watched,
        };
        match self {
            Self::Result => {
                let human = controls
                    .iter()
                    .any(|&side| side == TeamControls::PlayerCoach || side == TeamControls::Coach);
                (human && !advancing).then(|| asked(false, false))
            }
            Self::ViewMatch => Some(asked(squad_changes, false)),
            Self::Match => Some(asked(true, false)),
            Self::Watched => Some(asked(squad_changes, true)),
        }
    }
}

impl Selector {
    /// The line-up asked before a played fixture of `competition` (a cup's when `cup`), its
    /// squad's changes `squad_changes` (the competition's): none for RESULT, which the engine
    /// does not play.
    #[must_use]
    pub fn played_line_up(
        self,
        competition: &RunningCompetition,
        cup: bool,
        squad_changes: bool,
    ) -> Option<LineUpAsked> {
        if self.played() {
            self.line_up(competition, cup, (squad_changes, [0; 2], false))
        } else {
            None
        }
    }
}

/// A match the engine plays, as a competition's menu asks for it: its game, its sides, the
/// line-up's call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchAsked {
    /// The game.
    pub game: FixtureGame,
    /// The sides, the home side first.
    pub sides: Sides,
    /// The line-up's call.
    pub line_up: LineUpAsked,
}

/// Who plays a match the engine plays (the line-up's menu, the match, its end kept in the
/// squads): the view's player, or a driver's.
pub trait MatchPlayer {
    /// The match `asked` played by the sides' squads in `squads`: its result, none when the
    /// game was left or canceled.
    fn play(&mut self, asked: &MatchAsked, squads: &mut Squads) -> Option<Played>;
}

/// A competition's results that keep a played match's result for its asks (upstream's
/// caches).
pub trait CachePlayed {
    /// `played` kept for the competition's next asks.
    fn cache_played(&mut self, played: Played);
}

impl<L: Fn(TeamBytes) -> Option<LoadedTeam>> CachePlayed for Simulation<'_, L> {
    fn cache_played(&mut self, played: Played) {
        Simulation::cache_played(self, played);
    }
}

/// Why a fixture cannot be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FixtureError {
    /// The league's fixture cannot be played.
    #[error(transparent)]
    League(#[from] PlayError),
    /// The cup's match cannot be played.
    #[error(transparent)]
    Cup(#[from] CupPlayError),
    /// The game cannot be set up.
    #[error(transparent)]
    Game(#[from] PlayedError),
}

/// What a fixture's play leaves: its fixture played, or its match canceled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome<F> {
    /// Played: the fixture.
    Played(F),
    /// The match canceled, the competition left begun (upstream's answer 1).
    Canceled,
}

/// The match of `game` between `sides` played by the caller (the line-up asked, the engine's
/// match, its end kept in the squads `results` holds): its result, none when canceled.
pub type PlayMatch<'p, R> = &'p mut dyn FnMut(&FixtureGame, Sides, &mut R) -> Option<Played>;

/// The league's next fixture played as `selector` says (upstream
/// `DIY_PlayOrSimulateLeagueFixture`'s bookkeeping): begun ([`begin_fixture`]); when the engine
/// plays it, its game set up ([`league_game`]) and played by `play`, its normal time cached in
/// `results` ([`normal_time_alone`]; none: canceled, the league left begun); its result asked of
/// `results` ([`fixture_result`]), its progress and its record as a simulated one's
/// ([`advance_result`], [`record_result`]).
///
/// # Errors
///
/// [`FixtureError`] when the fixture cannot be found, set up or recorded, or its result given.
pub fn play_league_fixture<R: MatchResults + CachePlayed>(
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (rules, components): (&LeagueRules<'_>, &mut Components<'_>),
    (results, teams): (&mut R, &impl TableTeams),
    (selector, play): (Selector, PlayMatch<'_, R>),
    rng: &mut Rng,
) -> Result<Outcome<Fixture>, FixtureError> {
    let begun = begin_fixture(competition, tournament, (rules, &mut *components), teams)?;
    if selector.played() {
        let game = league_game(competition)?;
        let Some(played) = play(&game, begun.sides, results) else {
            return Ok(Outcome::Canceled);
        };
        results.cache_played(normal_time_alone(played));
    }
    let played = fixture_result(competition, &begun, results, rng)?;
    advance_result(competition, tournament, (rules, components.split), &played)?;
    record_result(
        competition,
        tournament,
        (rules, components),
        &played,
        teams,
        rng,
    )?;
    Ok(Outcome::Played(played.fixture))
}

/// The cup's next match played as `selector` says (upstream `DIY_PlayCupMatchAndAdvance`'s
/// bookkeeping): begun ([`begin_cup_match`]); when the engine plays it, its game set up
/// ([`cup_game`]) and played by `play`, its result cached in `results` (a first leg's normal
/// time alone, [`cup_keeps_extra_parts`]; none: canceled, the cup left begun); its tie decided
/// from `results` ([`decide_cup_match`]), recorded and the round ended as a simulated one's
/// ([`record_cup_match`], [`end_cup_round`]).
///
/// # Errors
///
/// [`FixtureError`] when the match cannot be found, set up, decided or recorded.
pub fn play_cup_fixture<R: MatchResults + CachePlayed>(
    (competition, tournament): (&mut RunningCompetition, &mut TournamentState),
    (results, teams, hooks): (
        &mut R,
        impl Fn(TeamBytes) -> Option<LoadedTeam>,
        &mut dyn CupHooks,
    ),
    (selector, play): (Selector, PlayMatch<'_, R>),
    rng: &mut Rng,
) -> Result<Outcome<CupFixture>, FixtureError> {
    let fixture = begin_cup_match(competition, tournament)?;
    if selector.played() {
        let game = cup_game(competition)?;
        let whole = cup_keeps_extra_parts(competition)?;
        let sides = Sides {
            home: fixture.home,
            away: fixture.away,
        };
        let Some(played) = play(&game, sides, results) else {
            return Ok(Outcome::Canceled);
        };
        results.cache_played(if whole {
            played
        } else {
            normal_time_alone(played)
        });
    }
    let played = decide_cup_match(competition, tournament, (results, &mut *hooks), rng)?;
    record_cup_match(competition, tournament, &played, &mut *hooks)?;
    end_cup_round(competition, tournament, (teams, hooks), rng)?;
    Ok(Outcome::Played(played.fixture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selector_is_one_of_the_four() {
        assert_eq!(Selector::try_from(0), Ok(Selector::Result));
        assert_eq!(Selector::try_from(3), Ok(Selector::Watched));
        assert_eq!(Selector::try_from(4), Err(NotASelector(4)));
        assert!(!Selector::Result.played());
        assert!(Selector::ViewMatch.played() && Selector::Match.played());
        assert!(Selector::Watched.played());
    }

    #[test]
    fn the_line_up_is_asked_by_the_selector() {
        let mut competition = RunningCompetition::default();
        competition.set_league_max_substitutes(5);
        competition.set_points_for_win(3);
        competition.set_substitutes_count(2);
        let computer = [1, 1];
        let human = [1, TeamControls::Coach.into()];
        let asked = |selector: Selector, cup, how| selector.line_up(&competition, cup, how);
        assert_eq!(
            asked(Selector::Result, false, (true, computer, false)),
            None
        );
        assert_eq!(
            asked(Selector::Result, false, (true, human, false)),
            Some(LineUpAsked {
                bench: 5,
                exclude: 2,
                squad_changes: false,
                watched: false
            })
        );
        assert_eq!(
            asked(
                Selector::Result,
                false,
                (true, [TeamControls::PlayerCoach.into(), 1], true)
            ),
            None,
            "advancing"
        );
        let view = asked(Selector::ViewMatch, true, (false, computer, true)).expect("asked");
        assert_eq!(
            (view.bench, view.squad_changes, view.watched),
            (3, false, false)
        );
        let matched = asked(Selector::Match, false, (false, computer, false)).expect("asked");
        assert!(matched.squad_changes && !matched.watched);
        let watched = asked(Selector::Watched, false, (true, computer, false)).expect("asked");
        assert!(watched.squad_changes && watched.watched);
        assert_eq!(
            Selector::Result.played_line_up(&competition, false, true),
            None
        );
        assert_eq!(
            Selector::ViewMatch.played_line_up(&competition, true, true),
            asked(Selector::ViewMatch, true, (true, computer, false))
        );
    }
}
