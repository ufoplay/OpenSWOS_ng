//! Competitions' matches simulated (docs/PLAN.md M5 #8d; upstream src/diy_competition.c, the
//! simulated path of `DIY_PlayOrSimulateLeagueFixture` and `DIY_PlayCupMatchAndAdvance`, and
//! `getCachedOrCalcViewResult`, `getCachedOrCalcExtraTimeResult`,
//! `getCachedOrCalcPenaltyResult` with no result cached, the cache a played match's, M6). The
//! squads are kept by identity, as upstream keeps its loaded teams (`_selectedTeams`,
//! `_careerTeam`): each match's statuses, goals and own goals stay in them. Before each match
//! its sides' statuses count down ([`countdown`]) and their match flags' bit 0 is cleared; its
//! result is simulated ([`simulate`]) on the day of the competition's month (its
//! `viewRandomPhase`, which upstream mirrors into `_viewRandomPhase` with each of its writes),
//! the players' statuses in the competition's track.

use openswos_rng::Rng;

use super::countdown::countdown;
use super::mod_rules::KeeperDraws;
use super::pair::{MatchSide, Pair};
use super::result::{MatchSquads, Session, Simulated, extra_time, penalties, simulate};
use super::team::{CAREER_LINE_UP, MatchTeam};
use super::value::{SimError, StatusMode};
use openswos_competition::results::{MatchResults, MatchSetup, Played, Sides};
use openswos_competition::running::{RunningCompetition, TeamBytes};
use openswos_competition::start::LoadedTeam;
use openswos_competition::table::Score;

/// The bit of a team's match flags cleared before a simulated result (`andWith0xFE`).
const SIMULATED_FLAG: u8 = 0x01;

/// The teams a competition's matches are played by: the selected teams, by their index, and
/// the career club.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Squads {
    /// The selected teams, by their index among them.
    pub selected: Vec<MatchTeam>,
    /// The career club, when there is one.
    pub career: Option<MatchTeam>,
}

impl Squads {
    /// The squad of `identity`: the selected team of that index, the career club below 0.
    fn of(&mut self, identity: i32) -> Result<&mut MatchTeam, SimError> {
        match usize::try_from(identity) {
            Ok(index) => self.selected.get_mut(index),
            Err(_) => self.career.as_mut(),
        }
        .ok_or(SimError::NoSquad(identity))
    }

    /// The two sides' squads, the home side's first; the career club's when it plays in neither
    /// (a side may be the copy of it a competition plays with: upstream `CareerTeam_Is`).
    /// Faithful to the original: sides that name one team are its one squad ([`Pair::One`]).
    fn pair(&mut self, sides: Sides) -> Result<MatchSquads<'_>, SimError> {
        let Self { selected, career } = self;
        match (usize::try_from(sides.home), usize::try_from(sides.away)) {
            (Ok(home), Ok(away)) => {
                for (index, identity) in [(home, sides.home), (away, sides.away)] {
                    if index >= selected.len() {
                        return Err(SimError::NoSquad(identity));
                    }
                }
                if home == away {
                    let squad = selected
                        .get_mut(home)
                        .expect("a squad within the selected teams");
                    return Ok((Pair::One(squad), career.as_mut()));
                }
                let [home, away] = selected
                    .get_disjoint_mut([home, away])
                    .expect("two squads within the selected teams");
                Ok((Pair::Two([home, away]), career.as_mut()))
            }
            (Err(_), Ok(_)) => {
                let (career, away) = with_career(career, sides.home, selected, sides.away)?;
                Ok((Pair::Two([career, away]), None))
            }
            (Ok(_), Err(_)) => {
                let (career, home) = with_career(career, sides.away, selected, sides.home)?;
                Ok((Pair::Two([home, career]), None))
            }
            (Err(_), Err(_)) => {
                let career = career.as_mut().ok_or(SimError::NoSquad(sides.home))?;
                Ok((Pair::One(career), None))
            }
        }
    }
}

/// The sides' simulated flags cleared (a match played or about to be simulated).
fn unsimulated(pair: &mut Pair<'_>) {
    for side in [MatchSide::Home, MatchSide::Away] {
        let team = pair.side(side);
        team.set_match_flags(team.match_flags() & !SIMULATED_FLAG);
    }
}

/// The career club (its side `career_side`) and the selected team of side `other` (at or above
/// 0).
fn with_career<'s>(
    career: &'s mut Option<MatchTeam>,
    career_side: i32,
    selected: &'s mut [MatchTeam],
    other: i32,
) -> Result<(&'s mut MatchTeam, &'s mut MatchTeam), SimError> {
    let career = career.as_mut().ok_or(SimError::NoSquad(career_side))?;
    let squad = usize::try_from(other)
        .ok()
        .and_then(|index| selected.get_mut(index))
        .ok_or(SimError::NoSquad(other))?;
    Ok((career, squad))
}

/// Matches simulated: the squads that play them, the session they are played in, the loader of
/// the competition's teams (their prices, for a side's rank), the last normal time's state
/// (for its extra time).
#[derive(Debug, Clone)]
pub struct Simulation<'a, L> {
    /// The squads, as the matches leave them.
    pub squads: Squads,
    /// The session: its day's month replaced at each match by the career's view phase when one
    /// is set, else by the competition's.
    pub session: Session<'a>,
    /// The loader of the competition's teams.
    teams: L,
    /// The last normal time's state.
    last: Option<Simulated>,
    /// The view's phase a career's match day simulates on (upstream `_viewRandomPhase`, the
    /// calendar's and its competitions' phase changes'): none, each competition's own.
    view_phase: Option<u8>,
    /// A played match's result, each part taken once when the competition asks for it.
    cached: Cached,
    /// The keepers' injuries' generator (upstream `g_gkInjurySeed`: a career's kept with it).
    pub keepers: KeeperDraws,
}

/// A played match's result kept until the competition asks for it (upstream's caches, each its
/// first team's goals -1 when empty): its normal time, its extra time, its shoot-out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Cached {
    /// Normal time's goals (`_cachedViewResultTeam1Goals`).
    normal_time: Option<Score>,
    /// Extra time's own goals (`_cachedExtraTimeTeam1Goals`).
    extra_time: Option<Score>,
    /// The shoot-out's penalties (`_cachedPenaltyShootoutTeam1Score`).
    penalties: Option<Score>,
}

impl<'a, L: Fn(TeamBytes) -> Option<LoadedTeam>> Simulation<'a, L> {
    /// The matches of `squads` simulated in `session`, the competition's teams loaded by
    /// `teams`.
    #[must_use]
    pub fn new(squads: Squads, session: Session<'a>, teams: L) -> Self {
        Self {
            squads,
            session,
            teams,
            last: None,
            view_phase: None,
            cached: Cached::default(),
            keepers: KeeperDraws::default(),
        }
    }

    /// The result of a match the engine played kept for the competition's next asks: its normal
    /// time always, its extra time and its shoot-out when played (upstream's caches, left as
    /// they were otherwise). Faithful to the original: the last match's goals by player
    /// ([`Simulation::last_scorers`]) stay the last simulated match's, as upstream's engine
    /// writes none of `_team1GoalCounterByPlayer`: a played match's form reads them.
    pub fn cache_played(&mut self, played: Played) {
        let Played {
            normal_time,
            extra_time,
            penalties,
        } = played;
        let cached = &mut self.cached;
        cached.normal_time = Some(normal_time);
        cached.extra_time = extra_time.or(cached.extra_time);
        cached.penalties = penalties.or(cached.penalties);
    }

    /// The view's phase a career's match day simulates on from now on: none, each
    /// competition's own.
    pub fn set_view_phase(&mut self, phase: Option<u8>) {
        self.view_phase = phase;
    }

    /// The view's phase a career's match day simulates on, none outside one.
    #[must_use]
    pub fn view_phase(&self) -> Option<u8> {
        self.view_phase
    }
    /// The competition's teams loaded by `teams` from now on (a competition the career started
    /// since).
    pub fn set_teams(&mut self, teams: L) {
        self.teams = teams;
    }

    /// The last match's goals by each side's player record (`_team1GoalCounterByPlayer`,
    /// `_team2GoalCounterByPlayer`), none's before a match.
    #[must_use]
    pub fn last_scorers(&self) -> [[u8; CAREER_LINE_UP]; 2] {
        self.last
            .as_ref()
            .map_or([[0; CAREER_LINE_UP]; 2], |last| last.scorers)
    }

    /// The squad of `identity` (-1 the career club).
    ///
    /// # Errors
    ///
    /// [`SimError::NoSquad`] when it names none.
    pub fn squad(&mut self, identity: i32) -> Result<&mut MatchTeam, SimError> {
        self.squads.of(identity)
    }
}

impl<L: Fn(TeamBytes) -> Option<LoadedTeam>> MatchResults for Simulation<'_, L> {
    fn normal_time(
        &mut self,
        competition: &RunningCompetition,
        sides: Sides,
        setup: &MatchSetup,
        rng: &mut Rng,
    ) -> Result<Score, SimError> {
        if let Some(score) = self.cached.normal_time.take() {
            let (mut pair, _) = self.squads.pair(sides)?;
            unsimulated(&mut pair);
            return Ok(score);
        }
        let mut session = self.session;
        session.rules.status.mode = StatusMode::from(competition.substitutes_count());
        session.day.phase = self
            .view_phase
            .unwrap_or_else(|| competition.view_random_phase());
        let (mut pair, career) = self.squads.pair(sides)?;
        countdown(&mut pair, &session.rules, rng)?;
        unsimulated(&mut pair);
        let (score, simulated) = simulate(
            competition,
            setup,
            (pair, career),
            &self.teams,
            &session,
            &mut self.keepers,
            rng,
        )?;
        self.last = Some(simulated);
        Ok(score)
    }

    fn extra_time(&mut self, sides: Sides, rng: &mut Rng) -> Result<Score, SimError> {
        if let Some(score) = self.cached.extra_time.take() {
            return Ok(score);
        }
        let simulated = self.last.as_mut().ok_or(SimError::NoNormalTime)?;
        let (pair, _) = self.squads.pair(sides)?;
        extra_time(simulated, pair, self.session.tactics, rng)
    }

    fn penalties(&mut self, _sides: Sides, rng: &mut Rng) -> Result<Score, SimError> {
        Ok(self
            .cached
            .penalties
            .take()
            .unwrap_or_else(|| penalties(rng)))
    }
}

#[cfg(test)]
mod tests {
    use openswos_common::{FixedName, Tactics};
    use openswos_tac_resource::{
        BALL_AREA_COLUMNS, OUTFIELD_PLAYERS, PlayerSpots, Spot, TeamTactics,
    };

    use super::*;
    use crate::formation::formation_orders;
    use crate::mod_rules::ModRules;
    use crate::standing::Day;
    use crate::status::{ComputerStatuses, GameType, SimRules};
    use crate::tables::AREAS;
    use crate::team::{CAREER_RECORD_LEN, CareerLineUp, PLAYERS, RECORD_LEN};
    use crate::value::StatusRules;
    use openswos_competition::results::Venue;

    /// Tactics whose player `n` (1 to 10) always stands in column 7, row 11 - `n`.
    fn rows() -> TeamTactics {
        let spots = |row: u8| {
            PlayerSpots([[Spot::from(0x70 | row); BALL_AREA_COLUMNS]; AREAS / BALL_AREA_COLUMNS])
        };
        TeamTactics {
            name: FixedName::from_bytes([0; 9]),
            players: std::array::from_fn(|player| spots(u8::try_from(10 - player).expect("10"))),
            pairs: [None; OUTFIELD_PLAYERS],
            ball_out_of_play: Tactics::FourFourTwo,
        }
    }

    /// A selected team the computer plays, its records in order, its first record a
    /// goalkeeper, an injured player's who heals by a step; its flags all set.
    fn squad(ordinal: u8) -> MatchTeam {
        let mut team = MatchTeam::selected(&[0; RECORD_LEN]);
        team.set_ordinal(ordinal);
        team.set_controls(1);
        team.set_match_flags(u8::MAX);
        for slot in 0..PLAYERS {
            team.set_player_number(slot, u8::try_from(slot).expect("16"));
            let position = if slot == 0 { 0 } else { 7 << 5 };
            team.set_position_and_face(slot, position);
        }
        team.set_cards_injuries(5, 0x10);
        team
    }

    /// No team is loaded: both sides the computer's, no rank is reckoned.
    fn no_teams(_team: TeamBytes) -> Option<LoadedTeam> {
        None
    }

    /// The match's setup.
    const SETUP: MatchSetup = MatchSetup {
        venue: Venue::Home,
        substitutes: (3, 5),
        column: 0,
    };

    #[test]
    fn a_normal_time_counts_down_clears_the_flags_then_simulates() {
        let tactics = [rows()];
        let orders = formation_orders(&tactics);
        let rules = SimRules {
            status: StatusRules {
                mode: StatusMode::Injuries,
                training: false,
                no_injuries_cards: false,
            },
            game: GameType::Competition,
            computer: ComputerStatuses {
                cards: true,
                injuries: true,
            },
        };
        let session = Session {
            tactics: &tactics,
            orders: &orders,
            rules,
            mod_rules: ModRules::NONE,
            statuses_apply: true,
            national_selector: false,
            career_copy: None,
            day: Day {
                season: 1996,
                seed: 7,
                phase: 0,
            },
        };
        let mut competition = RunningCompetition::default();
        competition.set_view_random_phase(9);
        let squads = Squads {
            selected: vec![squad(0), squad(1)],
            career: None,
        };
        let mut simulation = Simulation::new(squads.clone(), session, no_teams);
        let sides = Sides { home: 1, away: 0 };
        let mut rng = Rng::default();
        let score = simulation.normal_time(&competition, sides, &SETUP, &mut rng);
        // The same by hand: the countdown, the flags, the simulation on the competition's day.
        let (mut home, mut away) = (squads.selected[1].clone(), squads.selected[0].clone());
        let mut by_hand = Rng::default();
        countdown(&mut Pair::Two([&mut home, &mut away]), &rules, &mut by_hand)
            .expect("counted down");
        assert_eq!(home.cards_injuries(5), 0x0C, "a step healed");
        home.set_match_flags(0xFE);
        away.set_match_flags(0xFE);
        let day = Session {
            day: Day {
                phase: 9,
                ..session.day
            },
            ..session
        };
        let simulated = simulate(
            &competition,
            &SETUP,
            (Pair::Two([&mut home, &mut away]), None),
            no_teams,
            &day,
            &mut KeeperDraws::default(),
            &mut by_hand,
        );
        let (expected, _) = simulated.expect("simulated");
        assert_eq!(score, Ok(expected));
        assert_eq!(simulation.squads.selected, [away, home]);
        assert_eq!(rng, by_hand);
        let extra = simulation.extra_time(sides, &mut rng);
        assert!(extra.is_ok(), "{extra:?}");
        // A career's day: the view's phase set, the matches simulated on it, not the
        // competition's (a phase whose result differs from the competition's).
        let on_phase = |phase: u8| {
            let (mut home, mut away) = (squads.selected[1].clone(), squads.selected[0].clone());
            let mut by_hand = Rng::default();
            countdown(&mut Pair::Two([&mut home, &mut away]), &rules, &mut by_hand)
                .expect("counted down");
            home.set_match_flags(0xFE);
            away.set_match_flags(0xFE);
            let day = Session {
                day: Day {
                    phase,
                    ..session.day
                },
                ..session
            };
            simulate(
                &competition,
                &SETUP,
                (Pair::Two([&mut home, &mut away]), None),
                no_teams,
                &day,
                &mut KeeperDraws::default(),
                &mut by_hand,
            )
            .expect("simulated")
        };
        let competition_phase = competition.view_random_phase();
        let career_phase = (0..=u8::MAX)
            .find(|&phase| on_phase(phase) != on_phase(competition_phase))
            .expect("a phase of another result");
        let mut career = Simulation::new(squads.clone(), session, no_teams);
        career.set_view_phase(Some(career_phase));
        assert_eq!(career.view_phase(), Some(career_phase));
        let mut rng = Rng::default();
        let score = career.normal_time(&competition, sides, &SETUP, &mut rng);
        let (expected, simulated) = on_phase(career_phase);
        assert_eq!(score, Ok(expected));
        assert_eq!(
            career.last,
            Some(simulated),
            "the forms of the career's phase"
        );
        assert!(simulation.penalties(sides, &mut rng).is_ok());
    }

    #[test]
    fn a_copy_of_the_career_club_is_valued_on_the_club_s_players() {
        let tactics = [rows()];
        let orders = formation_orders(&tactics);
        let session = Session {
            tactics: &tactics,
            orders: &orders,
            rules: SimRules {
                status: StatusRules {
                    mode: StatusMode::Injuries,
                    training: false,
                    no_injuries_cards: false,
                },
                game: GameType::Competition,
                computer: ComputerStatuses {
                    cards: false,
                    injuries: false,
                },
            },
            mod_rules: ModRules::NONE,
            statuses_apply: true,
            national_selector: false,
            career_copy: None,
            day: Day {
                season: 0,
                seed: 0,
                phase: 0,
            },
        };
        let mut copy = squad(1);
        copy.set_values_dirty(1);
        let order = std::array::from_fn(|place| u8::try_from(place).expect("32"));
        let club = MatchTeam::career(
            &[0; CAREER_RECORD_LEN],
            CareerLineUp {
                order,
                players: 16,
                form_modifiers: [0; CAREER_LINE_UP],
            },
        );
        let squads = Squads {
            selected: vec![squad(0), copy],
            career: Some(club.clone()),
        };
        let competition = RunningCompetition::default();
        let club_after = |career_copy| {
            let session = Session {
                career_copy,
                ..session
            };
            let mut simulation = Simulation::new(squads.clone(), session, no_teams);
            let sides = Sides { home: 1, away: 0 };
            let score = simulation.normal_time(&competition, sides, &SETUP, &mut Rng::default());
            assert!(score.is_ok(), "{score:?}");
            simulation.squads.career.expect("the club")
        };
        assert_eq!(club_after(None), club, "a selected team of its own");
        let copied = club_after(Some(squads.selected[1].number()));
        assert_eq!(copied.match_value(0), 1, "the club's keeper valued");
    }

    #[test]
    fn the_sides_must_name_squads_one_maybe_both() {
        let tactics = [rows()];
        let orders = formation_orders(&tactics);
        let session = Session {
            tactics: &tactics,
            orders: &orders,
            rules: SimRules {
                status: StatusRules {
                    mode: StatusMode::Injuries,
                    training: false,
                    no_injuries_cards: false,
                },
                game: GameType::Competition,
                computer: ComputerStatuses {
                    cards: false,
                    injuries: false,
                },
            },
            mod_rules: ModRules::NONE,
            statuses_apply: true,
            national_selector: false,
            career_copy: None,
            day: Day {
                season: 0,
                seed: 0,
                phase: 0,
            },
        };
        let squads = Squads {
            selected: vec![squad(0), squad(1)],
            career: None,
        };
        let mut simulation = Simulation::new(squads, session, no_teams);
        let competition = RunningCompetition::default();
        let mut rng = Rng::default();
        let mut asked = |home, away| {
            simulation.normal_time(&competition, Sides { home, away }, &SETUP, &mut rng)
        };
        assert_eq!(asked(0, 2), Err(SimError::NoSquad(2)));
        assert_eq!(asked(-1, -1), Err(SimError::NoSquad(-1)), "no career club");
        assert_eq!(asked(0, -1), Err(SimError::NoSquad(-1)));
        assert_eq!(
            simulation.extra_time(Sides { home: 0, away: 1 }, &mut Rng::default()),
            Err(SimError::NoNormalTime)
        );
        assert_eq!(simulation.squad(1).map(|team| team.ordinal()), Ok(1));
        assert_eq!(
            simulation.squad(-1).map(|team| team.ordinal()),
            Err(SimError::NoSquad(-1))
        );
        // One team both sides: its one squad, each side's step on it in turn.
        let mut alone = simulation.squads.selected[1].clone();
        let mut by_hand = rng.clone();
        let one =
            simulation.normal_time(&competition, Sides { home: 1, away: 1 }, &SETUP, &mut rng);
        let mut day = session;
        day.rules.status.mode = StatusMode::from(competition.substitutes_count());
        day.day.phase = competition.view_random_phase();
        let mut pair = Pair::One(&mut alone);
        countdown(&mut pair, &day.rules, &mut by_hand).expect("counted down");
        unsimulated(&mut pair);
        let (expected, _) = simulate(
            &competition,
            &SETUP,
            (pair, None),
            no_teams,
            &day,
            &mut KeeperDraws::default(),
            &mut by_hand,
        )
        .expect("simulated");
        assert_eq!(one, Ok(expected));
        assert_eq!(simulation.squads.selected[1], alone);
        assert_eq!(rng, by_hand);
    }

    #[test]
    fn a_played_match_s_parts_are_taken_once_each_then_simulated() {
        let tactics = [rows()];
        let orders = formation_orders(&tactics);
        let session = Session {
            tactics: &tactics,
            orders: &orders,
            rules: SimRules {
                status: StatusRules {
                    mode: StatusMode::Injuries,
                    training: false,
                    no_injuries_cards: false,
                },
                game: GameType::Competition,
                computer: ComputerStatuses {
                    cards: false,
                    injuries: false,
                },
            },
            mod_rules: ModRules::NONE,
            statuses_apply: true,
            national_selector: false,
            career_copy: None,
            day: Day {
                season: 0,
                seed: 0,
                phase: 0,
            },
        };
        let squads = Squads {
            selected: vec![squad(0), squad(1)],
            career: None,
        };
        let mut simulation = Simulation::new(squads.clone(), session, no_teams);
        let competition = RunningCompetition::default();
        let sides = Sides { home: 1, away: 0 };
        let score = |home, away| Score { home, away };
        simulation.cache_played(Played {
            normal_time: score(2, 2),
            extra_time: Some(score(1, 0)),
            penalties: Some(score(5, 4)),
        });
        simulation.cache_played(Played {
            normal_time: score(3, 3),
            extra_time: None,
            penalties: None,
        });
        let mut rng = Rng::default();
        assert_eq!(
            simulation.normal_time(&competition, sides, &SETUP, &mut rng),
            Ok(score(3, 3)),
            "the last normal time"
        );
        assert_eq!(rng, Rng::default(), "nothing drawn");
        let flags = |simulation: &Simulation<'_, _>| {
            simulation
                .squads
                .selected
                .iter()
                .map(MatchTeam::match_flags)
                .collect::<Vec<_>>()
        };
        assert_eq!(flags(&simulation), [0xFE, 0xFE], "the flags cleared");
        assert_eq!(
            simulation.squads.selected[0].cards_injuries(5),
            squads.selected[0].cards_injuries(5),
            "no countdown"
        );
        assert_eq!(
            simulation.extra_time(sides, &mut rng),
            Ok(score(1, 0)),
            "an earlier extra time kept"
        );
        assert_eq!(
            simulation.extra_time(sides, &mut rng),
            Err(SimError::NoNormalTime),
            "taken: none simulated before"
        );
        assert_eq!(
            simulation.penalties(sides, &mut rng),
            Ok(score(5, 4)),
            "an earlier shoot-out kept"
        );
        assert_eq!(rng, Rng::default(), "nothing drawn");
        // Taken: the next match simulated.
        let simulated = simulation.normal_time(&competition, sides, &SETUP, &mut rng);
        assert!(simulated.is_ok(), "{simulated:?}");
        assert_ne!(rng, Rng::default(), "simulated");
        let mut by_hand = rng.clone();
        assert_eq!(
            simulation.penalties(sides, &mut rng),
            Ok(penalties(&mut by_hand)),
            "the shoot-out drawn"
        );
    }
}
