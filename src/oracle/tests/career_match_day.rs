//! `openswos_core::career::match_day`'s slot functions and the calendar's league record against
//! upstream's src/career_teams.c `Career_ProcessCurrentCompetitionSlotForMatch`,
//! `Career_ProcessCurrentCompetitionSlotAfterMatch` and src/diy_competition.c
//! `DIY_RecordLeagueFixtureResultAndAdvanceProgress`, `diy_ResetCompetitionStatsAndProgress`:
//! England's top division of a synthetic team file (its clubs England's real teams renumbered),
//! its slot the career's league's, the club (a coach's, of no offer to come) one of its clubs by
//! the case, its calendar built and its club's fixtures recorded in it; the season shown a
//! career's, its matches simulated (upstream's loader the career's held teams). The league's
//! record on its own, a friendly's now and then, its progress reset after now and then; a match
//! day up to the club's match, on after it, or both, a day or more in turn (the calendar moved on
//! between): the competition, the tournament's state, the menus, the career and both generators
//! after alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
#[path = "career_match_day/season_flow.rs"]
mod season_flow;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;
mod stand_in;

use openswos_career_save_resource::SeasonInformation;
use openswos_common::TeamFileNumber;
use openswos_core::career::auto_advance::{Running, Shown};
use openswos_core::career::calendar::{
    CalendarError, NoCalendarComponents, advance, build, record_league, reset_progress,
};
use openswos_core::career::european_entries::TMD_POOL;
use openswos_core::career::finances::NoWorldMoney;
use openswos_core::career::gate::GateError;
use openswos_core::career::job_offers::generate::JobWorld;
use openswos_core::career::match_day::{
    AfterMatch, Calendar, CupCommand, CupMenu, DayCalls, DayFlags, DayPlay, LeagueCommand,
    LeagueMenu, MatchDayError, MenuDriver, NoMatchDayComponents, PlayOffs, ResultWorld, next_match,
    play_after_match, play_match_menu_loop, simulate_until_club,
};
use openswos_core::career::match_stats::Game;
use openswos_core::career::offers::OfferWorld;
use openswos_core::career::params::CareerParams;
use openswos_core::career::play_offs::PlayOffsError;
use openswos_core::career::selection::SELECTED_TEAMS;
use openswos_core::career::state::{CareerState, Contests};
use openswos_core::career::trophies::{Class, Played};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league::{Components, LeagueRules};
use openswos_core::competition::league_phase::{NoPhaseHost, PhaseContests};
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::schedule::Schedule;
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::table::{TableTeams, TeamNumbers};
use openswos_core::competition::tournament::TournamentState as Stage;
use openswos_core::competition::tournament::{ResetNames, StageRules, TournamentState};
use openswos_core::competition::value::Prices;
use openswos_core::played::FixtureGame;
use openswos_core::sim::RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::play::{Advanced, CalendarCall, CalendarRecord, DaySequence, MenuCommand};
use openswos_oracle::played::StandIn;
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_team_resource::TeamControls;
use season_harness::{
    ORDINAL_OFFSET, Ours, SEASONAL, Setting, WORLD, compare, competitions, files_of, no_adjust,
    play_prepared, prepare_division,
};
use stand_in::game_of;

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// England's team file.
const ENGLAND: u8 = 8;

/// No league phase.
const NO_PHASES: &PhaseContests = &PhaseContests::none();

/// The cases of each test.
const CASES: usize = 12;

/// The kinds of a match day's cases ([`DayKind`]).
const KINDS: usize = 3;

/// The clubs of the division the cases' clubs are among.
const CLUBS: usize = 20;

/// The match days a match day's case plays at most, in turn.
const DAYS: usize = 4;

/// The cases whose matches are played by the engine: one in [`PLAYED_EVERY`], at
/// [`PLAYED_AT`] (both PLAY MATCH's and NEXT MATCH's days in turn).
const PLAYED_EVERY: usize = 3;

/// See [`PLAYED_EVERY`].
const PLAYED_AT: usize = 1;

/// A team record's controls' offset (`teamControls`).
const CONTROLS_AT: usize = 4;

/// The team value's divisor (the season's expected matches, the division's 38).
const SEASON_MATCHES: u16 = 38;

/// A calendar entry's key's offset (its day's month).
const KEY_AT: usize = 1;

/// An offer accepted (none to come: the job offers' parts stop at their gate).
const ACCEPTED: u16 = 0;

/// A league of no split nor league phase reads none of its teams' names, numbers or prices.
struct NoTeams;

impl TableTeams for NoTeams {
    fn name(&self, _: i32) -> Option<Vec<u8>> {
        None
    }

    fn numbers(&self, _: i32) -> Option<TeamNumbers> {
        None
    }

    fn prices(&self, _: i32) -> Option<Prices> {
        None
    }
}

/// The club of case `index`: one of the division's.
fn club_of(index: usize) -> u16 {
    let ordinal = u8::try_from(index * 7 % CLUBS).expect("a club") + ORDINAL_OFFSET;
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// Case `index`'s setting: England's files, its club.
fn setting(index: usize) -> Setting {
    Setting {
        files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
        index,
        club: club_of(index),
        contests: Contests::default(),
        adjust: no_adjust,
    }
}

/// The league's slot of the state's.
fn primary(state: &CareerState) -> SlotBuffer {
    let image: &[u8; SLOT_LEN] = state
        .scalars
        .primary_competition_context
        .as_slice()
        .try_into()
        .expect("a slot");
    SlotBuffer::from_image(image)
}

/// The round robin of `competition`'s groups, the world's.
fn schedule_of(competition: &RunningCompetition) -> Option<Schedule> {
    let size = u8::try_from(competition.total_matches_in_round()).expect("a size");
    WORLD.schedules().of_size(size).cloned()
}

/// The career of case `index` prepared on ours: the season shown, the records upstream holds,
/// no offer to come, the team value's divisor the season's matches, the club the player's, its
/// division at its
/// start in the league's slot (its selection in
/// play), its calendar built (the view's phase its first day's) and (with `recorded`) its
/// club's fixtures recorded.
fn prepare(ours: &mut Ours<'_, '_>, index: usize, recorded: bool) {
    let showing = u16::try_from(index).expect("a season");
    ours.simulation.session.day.season = showing;
    ours.preparation.session.day.season = showing;
    ours.state.seasons = vec![SeasonInformation::default(); ROWS];
    ours.state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL];
    ours.state.teams.parked.records = vec![[0; RECORD_LEN]; SELECTED_TEAMS];
    let scalars = &mut ours.state.scalars;
    scalars.current_season_showing = showing;
    scalars.current_division_index = 0;
    scalars.team_no_offer_accepted = ACCEPTED;
    scalars.team_value_divisor = SEASON_MATCHES;
    // The club the player's, as a career's is.
    ours.state.club[CONTROLS_AT] = TeamControls::PlayerCoach as u8;
    // Nothing running and no calendar yet: the division's advance stops at its start.
    ours.running = Running::default();
    let (league, _) = competitions(&WORLD, TeamFileNumber(ENGLAND));
    prepare_division(ours, (league, ENGLAND, 0));
    ours.state
        .restore_selected()
        .expect("the league's selection");
    let slot = primary(&ours.state);
    build(&mut ours.state, &slot, (Game::Career, &[])).expect("the calendar");
    if recorded {
        let mut competition = slot.competition();
        let schedule = schedule_of(&competition);
        let rules = LeagueRules {
            schedule: schedule.as_ref(),
            splits: WORLD.splits(),
            phases: NO_PHASES,
        };
        record_league(
            &mut ours.state,
            (&mut competition, &TournamentState::default()),
            (
                &rules,
                &mut Components {
                    split: &mut SplitState::default(),
                    phase: &mut NoPhaseHost,
                },
                &NoTeams,
            ),
            false,
        )
        .expect("the league's fixtures recorded");
    }
    // The view's phase the current entry's (as the career's menus leave it: upstream's
    // simulation reads its day off it).
    let scalars = &mut ours.state.scalars;
    let current = usize::from(scalars.team_selection_key_cache_offset);
    scalars.view_random_phase = scalars.team_selection_key_cache[current + KEY_AT];
}

/// Upstream's first generator as ours starts (the harness sets the second).
fn reset_primary(oracle: &mut Oracle) {
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = Generator::default();
    oracle.set_rand_state(RandState {
        seed,
        xor_index,
        xor_key,
    });
}

/// The first generator of ours and upstream's alike.
fn assert_primary_alike(oracle: &Oracle, id: &str, ours: Generator) {
    assert_eq!(
        oracle.rand_state(),
        RandState {
            seed: ours.seed,
            xor_index: ours.xor_index,
            xor_key: ours.xor_key,
        },
        "{id}: the first generator"
    );
}

#[test]
fn the_league_s_calendar_records_as_upstream_s() {
    let mut oracle = Oracle::lock();
    for index in 0..CASES {
        let (friendly, reset) = (index % 3 == 1, index % 2 == 0);
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting(index),
            |ours| prepare(ours, index, false),
            |ours| {
                let slot = primary(&ours.state);
                slot.load(&mut ours.competition, &mut ours.tournament);
                if reset {
                    // A tournament's first stage, a league's (upstream's record and reset of a
                    // stage just loaded).
                    ours.tournament.set_slot_is_league_format(0, 1);
                }
                let schedule = schedule_of(&ours.competition);
                let rules = LeagueRules {
                    schedule: schedule.as_ref(),
                    splits: WORLD.splits(),
                    phases: NO_PHASES,
                };
                let recorded = record_league(
                    &mut ours.state,
                    (&mut ours.competition, &ours.tournament),
                    (
                        &rules,
                        &mut Components {
                            split: &mut SplitState::default(),
                            phase: &mut NoPhaseHost,
                        },
                        &NoTeams,
                    ),
                    friendly,
                );
                if reset && recorded.is_ok() {
                    reset_progress(&mut ours.competition);
                }
                recorded
            },
        );
        let id = format!("record {index}");
        outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let advanced = oracle
            .career_record(0, CalendarRecord::League { friendly, reset })
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        let primary_after = played.rng.primary;
        compare(&mut oracle, &id, played, advanced);
        assert_primary_alike(&oracle, &id, primary_after);
    }
}

/// Ours' match day of `days` days, each played as `day_kind` says (the calendar moved on
/// between days), on `ours`, with the world's 96/97 rules.
fn day_on_ours(
    ours: &mut Ours<'_, '_>,
    days: usize,
    day_kind: DayKind,
) -> Result<(), MatchDayError> {
    let params = CareerParams::of(None);
    let rules = ours.simulation.session.rules.status;
    let offers = OfferWorld {
        params: &params,
        outside_league: |_: u8, _: u8| false,
        top_twelve: false,
        rules,
    };
    let jobs = JobWorld {
        national: &[],
        picks: 0,
        hiring: (0, 0),
        outside_league: |_: u8, _: u8| false,
        confidence: |_: &CareerState| Ok(0),
        place: |_: &CareerState, _: u16| Ok(0),
    };
    let mut money = NoWorldMoney;
    let reader = ours.play.reader;
    let mut world = ResultWorld {
        params: &params,
        reader,
        offers: &offers,
        jobs: &jobs,
        money: &mut money,
        rules,
    };
    let schedule = |size: u8| WORLD.schedules().of_size(size).cloned();
    let none = |_: &RunningCompetition| false;
    let mut components = NoMatchDayComponents;
    let mut play = DayPlay {
        schedule: &schedule,
        splits: WORLD.splits(),
        phases: NO_PHASES,
        split: &mut *ours.play.split,
        host: &mut *ours.play.host,
        hooks: &mut *ours.play.hooks,
        stages: StageRules {
            reset_names: ResetNames {
                tournament: &[],
                league: &[],
                cup: &[],
            },
            own_draw: None,
            splits: WORLD.splits(),
            phases: NO_PHASES,
        },
        friendly: &none,
        tour: &none,
        components: &mut components,
    };
    let flags = DayFlags {
        running: Running::default(),
        game: Game::Career,
    };
    for day in 0..days {
        if day > 0 {
            advance(
                &mut ours.state,
                (Game::Career, &mut NoWorldMoney, &mut NoCalendarComponents),
                &mut |_| Ok(()),
                &mut Rng::default(),
            )?;
        }
        for &after in day_kind.calls() {
            let playing = (&mut ours.competition, &mut ours.tournament);
            if after {
                let ended = play_after_match(
                    &mut ours.state,
                    playing,
                    (&mut play, &mut world),
                    (&mut *ours.simulation, flags),
                    &mut ours.rng,
                )?;
                assert_eq!(ended, AfterMatch::Played, "a day of the season");
            } else {
                simulate_until_club(
                    &mut ours.state,
                    playing,
                    (&mut play, &mut world),
                    (&mut *ours.simulation, flags),
                    &mut ours.rng,
                )?;
            }
        }
    }
    Ok(())
}

/// What a case plays of each day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DayKind {
    /// Its matches up to the club's.
    UpToClub,
    /// Its matches on after the club's.
    AfterClub,
    /// Both in turn: a whole day.
    Whole,
}

impl DayKind {
    /// The kind of case `index`.
    fn of(index: usize) -> Self {
        match index % KINDS {
            0 => Self::UpToClub,
            1 => Self::AfterClub,
            _ => Self::Whole,
        }
    }

    /// Its calls, each whether on after the club's match.
    fn calls(self) -> &'static [bool] {
        match self {
            Self::UpToClub => &[false],
            Self::AfterClub => &[true],
            Self::Whole => &[false, true],
        }
    }
}

#[test]
fn the_match_day_is_upstream_s() {
    let mut oracle = Oracle::lock();
    for index in 0..CASES {
        let day_kind = DayKind::of(index);
        let days = 1 + index % DAYS;
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting(index),
            |ours| prepare(ours, index, true),
            |ours| day_on_ours(ours, days, day_kind),
        );
        let id = format!("match day {index}");
        let session = ((false, false, false, false), SEASONAL);
        let mut theirs = || -> Result<Advanced, u16> {
            let mut advanced = None;
            for day in 0..days {
                if day > 0 {
                    oracle.calendar_call(CalendarCall::Advance, true)?;
                }
                for &after in day_kind.calls() {
                    advanced = Some(oracle.career_match_day(session, after)?);
                }
            }
            Ok(advanced.expect("a day"))
        };
        match outcome {
            Ok(()) => {
                let advanced =
                    theirs().unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
                let primary_after = played.rng.primary;
                compare(&mut oracle, &id, played, advanced);
                assert_primary_alike(&oracle, &id, primary_after);
            }
            Err(error) => {
                let code = halt_of(&error).unwrap_or_else(|| panic!("{id}: refused: {error}"));
                assert_eq!(theirs().err(), Some(code), "{id}: upstream's halt");
                panic!("{id}: a case's career halts with {code:#06x}");
            }
        }
    }
}

/// The halt a refusal of ours is, if it is one.
fn halt_of(error: &MatchDayError) -> Option<u16> {
    match *error {
        MatchDayError::Halt(code) => Some(code),
        MatchDayError::Gate(gate) => match gate {
            GateError::Halt(code) => Some(code),
            GateError::ValueDivisor
            | GateError::Price(_)
            | GateError::Round(_)
            | GateError::CupRound(_)
            | GateError::Stage(_)
            | GateError::Standing
            | GateError::Teams(_)
            | GateError::State(_) => None,
        },
        MatchDayError::Calendar(calendar) => match calendar {
            CalendarError::Halt(code) => Some(code),
            CalendarError::Past
            | CalendarError::Finance(_)
            | CalendarError::SeasonRecord(_)
            | CalendarError::NoTeam(_)
            | CalendarError::League(_)
            | CalendarError::Computer(_)
            | CalendarError::BTeam(_)
            | CalendarError::Endless => None,
        },
        MatchDayError::Form(_)
        | MatchDayError::Offer(_)
        | MatchDayError::JobOffer(_)
        | MatchDayError::Stats(_)
        | MatchDayError::Play(_)
        | MatchDayError::Cup(_)
        | MatchDayError::State(_)
        | MatchDayError::Team(_)
        | MatchDayError::Stage(_)
        | MatchDayError::Advance(_)
        | MatchDayError::Slot(_)
        | MatchDayError::NoStage(_)
        | MatchDayError::Endless
        | MatchDayError::PlayOffs(_)
        | MatchDayError::Squad(_)
        | MatchDayError::Identities(_)
        | MatchDayError::Game(_) => None,
    }
}

/// A league's fixtures' view of the next fixture (`_diyFixtureViewMode` 1).
const FIXTURE_VIEW: i16 = 1;

/// A league's menu's entries: RESULT (a player's fixture), VIEW RESULT (a computer's).
const RESULT_ENTRY: u16 = 5;

/// See [`RESULT_ENTRY`].
const VIEW_RESULT_ENTRY: u16 = 8;

/// The autopilot's choices in a league's menu (src/career_autopilot.c: NEXT MATCH, VIEW
/// RESULT, RESULT, the first shown): its next fixture viewed, the club's fixture's result (the
/// menu opens on it), a computer's after it; its exit once all are played. Each recorded, as
/// upstream's script.
/// With `plays`, its fixtures' matches played by the engine instead (the club's MATCH or the
/// match watched, a computer's VIEW MATCH), their results [`STAND_INS`]' in turn, each game
/// asked kept.
#[derive(Default)]
struct Autopilot {
    /// The choices made.
    recorded: Vec<MenuCommand>,
    /// Whether the club's fixture is played in the menu open.
    club_played: bool,
    /// Whether the fixtures' matches are played.
    plays: bool,
    /// The matches played so far.
    played: usize,
    /// The games asked of the matches played.
    seen: Vec<FixtureGame>,
}

/// The played matches' results in turn: a home win, a draw, a game left, an away win.
const STAND_INS: [StandIn; 4] = [
    StandIn::Played {
        normal: [2, 1],
        total: [2, 1],
        penalties: [0, 0],
        states: [0, 0],
    },
    StandIn::Played {
        normal: [0, 0],
        total: [0, 0],
        penalties: [0, 0],
        states: [0, 0],
    },
    StandIn::Canceled,
    StandIn::Played {
        normal: [1, 3],
        total: [1, 3],
        penalties: [0, 0],
        states: [0, 0],
    },
];

impl Autopilot {
    /// The next played match's result.
    fn stand_in(&self) -> StandIn {
        STAND_INS[self.played % STAND_INS.len()]
    }
}

impl openswos_core::played::selector::MatchPlayer for Autopilot {
    fn play(
        &mut self,
        asked: &openswos_core::played::selector::MatchAsked,
        _squads: &mut openswos_core::sim::Squads,
    ) -> Option<openswos_core::competition::results::Played> {
        assert!(self.plays, "a match asked of an autopilot of results");
        self.seen.push(asked.game);
        let result = stand_in::played(self.stand_in());
        self.played += 1;
        result
    }
}

impl MenuDriver for Autopilot {
    fn league(&mut self, menu: &LeagueMenu, _: &RunningCompetition) -> LeagueCommand {
        let (command, recorded) = if menu.all_played() {
            self.club_played = false;
            (LeagueCommand::Exit, MenuCommand::LeagueExit)
        } else if menu.view_mode() != FIXTURE_VIEW {
            (LeagueCommand::NextMatch, MenuCommand::LeagueNext)
        } else if self.club_played {
            let entry = VIEW_RESULT_ENTRY;
            if self.plays {
                (
                    LeagueCommand::ViewMatch { entry },
                    MenuCommand::LeagueViewMatch(entry, self.stand_in()),
                )
            } else {
                (
                    LeagueCommand::ViewResult { entry },
                    MenuCommand::LeagueViewResult(entry),
                )
            }
        } else {
            self.club_played = true;
            let entry = RESULT_ENTRY;
            if !self.plays {
                (
                    LeagueCommand::Result { entry },
                    MenuCommand::LeagueResult(entry),
                )
            } else if self.played.is_multiple_of(2) {
                (
                    LeagueCommand::Match { entry },
                    MenuCommand::LeagueMatch(entry, self.stand_in()),
                )
            } else {
                (
                    LeagueCommand::Watch { entry },
                    MenuCommand::LeagueWatch(entry, self.stand_in()),
                )
            }
        };
        self.recorded.push(recorded);
        command
    }

    fn cup(&mut self, _: &CupMenu, _: &RunningCompetition) -> CupCommand {
        panic!("a league's career's cup");
    }
}

/// England's top division: no play-off.
struct NoPlayOffs;

impl<R> PlayOffs<R> for NoPlayOffs {
    fn rebuild(
        &mut self,
        _: &mut CareerState,
        _: (&mut RunningCompetition, &mut Stage),
        _: (&mut R, DayFlags),
        _: &mut openswos_rng::Rng,
    ) -> Result<(), PlayOffsError> {
        Ok(())
    }
}

/// Ours' PLAY MATCH (or with `next` NEXT MATCH) on `days` days in turn on `ours` (the world's
/// 96/97 rules): the menus' choices made.
fn play_match_on_ours(
    ours: &mut Ours<'_, '_>,
    (days, next, plays): (usize, bool, bool),
) -> Result<(Vec<MenuCommand>, Vec<FixtureGame>), MatchDayError> {
    let params = CareerParams::of(None);
    let rules = ours.simulation.session.rules.status;
    let offers = OfferWorld {
        params: &params,
        outside_league: |_: u8, _: u8| false,
        top_twelve: false,
        rules,
    };
    let jobs = JobWorld {
        national: &[],
        picks: 0,
        hiring: (0, 0),
        outside_league: |_: u8, _: u8| false,
        confidence: |_: &CareerState| Ok(0),
        place: |_: &CareerState, _: u16| Ok(0),
    };
    let mut money = NoWorldMoney;
    let reader = ours.play.reader;
    let mut world = ResultWorld {
        params: &params,
        reader,
        offers: &offers,
        jobs: &jobs,
        money: &mut money,
        rules,
    };
    let schedule = |size: u8| WORLD.schedules().of_size(size).cloned();
    let none = |_: &RunningCompetition| false;
    let mut components = NoMatchDayComponents;
    let mut play = DayPlay {
        schedule: &schedule,
        splits: WORLD.splits(),
        phases: NO_PHASES,
        split: &mut *ours.play.split,
        host: &mut *ours.play.host,
        hooks: &mut *ours.play.hooks,
        stages: StageRules {
            reset_names: ResetNames {
                tournament: &[],
                league: &[],
                cup: &[],
            },
            own_draw: None,
            splits: WORLD.splits(),
            phases: NO_PHASES,
        },
        friendly: &none,
        tour: &none,
        components: &mut components,
    };
    let flags = DayFlags {
        running: Running::default(),
        game: Game::Career,
    };
    let mut autopilot = Autopilot {
        plays,
        ..Autopilot::default()
    };
    let played = Played {
        current: Class::Other,
        secondary: None,
        tertiary: None,
        european: None,
        conti_tier: None,
    };
    let mut calendar_money = NoWorldMoney;
    let mut calendar_components = NoCalendarComponents;
    let mut fill = |_: &mut CareerState| Ok(());
    let mut calendar = Calendar {
        money: &mut calendar_money,
        components: &mut calendar_components,
        fill: &mut fill,
    };
    let mut calls = DayCalls {
        play: &mut play,
        records: &mut world,
        play_offs: &mut NoPlayOffs,
        driver: &mut autopilot,
        played: &played,
        calendar: &mut calendar,
    };
    for _ in 0..days {
        let day = if next {
            next_match
        } else {
            play_match_menu_loop
        };
        day(
            &mut ours.state,
            (&mut ours.competition, &mut ours.tournament),
            &mut calls,
            (&mut *ours.simulation, flags),
            &mut ours.rng,
        )?;
    }
    // Each league's menu shown once, left by its exit (as the harness logs upstream's).
    let menus = autopilot
        .recorded
        .iter()
        .filter(|&&command| command == MenuCommand::LeagueExit)
        .count();
    ours.shown.extend(std::iter::repeat_n(
        Shown::League { view_only: false },
        menus,
    ));
    Ok((autopilot.recorded, autopilot.seen))
}

#[test]
fn play_match_s_and_next_match_s_days_are_upstream_s() {
    let mut oracle = Oracle::lock();
    for index in 0..CASES {
        let days = 1 + index % DAYS;
        let next = index % 2 == 1;
        // Some cases' matches played by the engine (the oracle's stand-in's results).
        let plays = index % PLAYED_EVERY == PLAYED_AT;
        let sequence = if next {
            DaySequence::NextMatch
        } else {
            DaySequence::PlayMatchMenuLoop
        };
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting(index),
            |ours| {
                prepare(ours, index, true);
                // A club's career's simulated matches' statuses apply
                // (`ShouldApplyRandomPlayerStatusAfterSim`), whatever the session's case.
                ours.simulation.session.statuses_apply = true;
            },
            |ours| play_match_on_ours(ours, (days, next, plays)),
        );
        oracle.set_statuses_apply(true);
        let id = format!("play match {index}");
        let (script, seen) = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let session = ((false, false, false, false), SEASONAL);
        let mut script = script;
        let mut advanced = None;
        let mut menus = Vec::new();
        for _ in 0..days {
            let (after, left) = oracle
                .career_day_sequence(session, sequence, script)
                .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
            // The script's entries left for the next day's; each day's menus logged.
            script = left;
            menus.extend(after.2.iter().copied());
            advanced = Some((after.0, after.1, menus.clone()));
        }
        assert_eq!(script, [], "{id}: upstream chose every entry ours did");
        let started: Vec<FixtureGame> = oracle.scripted_games().iter().map(game_of).collect();
        assert_eq!(seen, started, "{id}: the played matches' games");
        assert_eq!(plays, !seen.is_empty(), "{id}: matches played");
        let primary_after = played.rng.primary;
        compare(&mut oracle, &id, played, advanced.expect("a day"));
        assert_primary_alike(&oracle, &id, primary_after);
    }
}
