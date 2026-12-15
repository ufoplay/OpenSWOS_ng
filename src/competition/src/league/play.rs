//! A league played (docs/PLAN.md M5 #5): its fixtures in order, a result recorded and the
//! progress advanced, the table sorted, its winner and qualifiers, and its season's moves
//! (upstream diy_competition.c `getCurrentFixtureTeamPtrs`, `DIY_AdvanceLeagueProgressAfterMatch`,
//! the bookkeeping of `DIY_PlayOrSimulateLeagueFixture`, `DIY_SortLeagueTableByStandings`,
//! `DIY_UpdateLeagueQualifiers`, `DIY_UpdatePromotionRelegationScratchCounts`). The match
//! itself is played or simulated elsewhere (M5 #8, M6); the career walks a season's fixtures
//! into its calendar (`recordLeagueFixtures`) with M7.
//!
//! A world's league split pairs, counts, records and sorts its own way where its division has
//! one ([`split`](super::split), `LeagueSplit_*`, M5 #9b2b), and so does a world's league phase
//! ([`league_phase`](crate::league_phase), `LeaguePhase_*`, M5 #9b6b). A world's
//! state championships (`States_Pair`) join with their component (M5 #9).

use crate::codes::{CAREER_CLUB, Groups};
use openswos_competitions_json_resource::CompetitionType;
use openswos_math::walked;
use openswos_rng::Rng;
use thiserror::Error;

use super::split::{self, Split, SplitState};
use crate::league::PLACES;
use crate::league_phase::{self, PhaseContests, PhaseError, PhaseHost};
use crate::results::SimError;
use crate::results::{MatchResults, MatchSetup, Sides, Venue};
use crate::running::{IMAGE_LEN, PHASE_MONTHS, RunningCompetition, STANDINGS_ROWS};
use crate::schedule::Schedule;
use crate::states::ContestError;
use crate::table::{Line, ROW_BYTES, Score, TableTeams, record, sort_groups};
use crate::tournament::TournamentState;

/// The league's rounds (`playEachTeam`) whose matches are played on neutral ground: once each
/// way round.
const NEUTRAL_ROUNDS: i16 = 1;

/// The phases whose months the image holds: from the months' table to its end.
const MAX_PHASES: usize = IMAGE_LEN - PHASE_MONTHS;

/// What a league's play takes from the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeagueRules<'a> {
    /// The round robin the league's groups play (the world's of their size, or the
    /// competition's own): none for a size the world has none of, whose days a split plays.
    pub schedule: Option<&'a Schedule>,
    /// The world's splits (`World::splits`).
    pub splits: &'a [Split],
    /// The contests the world plays as league phases
    /// (`World::league_phases`).
    pub phases: &'a PhaseContests,
}

/// What the world's components keep or are told of a league's play (D6): a split league's state
/// outside the competition, the world around a league phase.
pub struct Components<'a> {
    /// A split league's state ([`split`](super::split)).
    pub split: &'a mut SplitState,
    /// The world around a league phase ([`league_phase`](crate::league_phase)).
    pub phase: &'a mut dyn PhaseHost,
}

/// A match of the league: its two sides' standings rows, the side at home first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fixture {
    /// The home side's row.
    home: usize,
    /// The away side's row.
    away: usize,
}

impl Fixture {
    /// The home side's standings row.
    #[must_use]
    pub fn home(self) -> usize {
        self.home
    }

    /// The away side's standings row.
    #[must_use]
    pub fn away(self) -> usize {
        self.away
    }
}

/// The teams a league's season moves: its promoted and its relegated, each its identity in
/// the standings, in upstream's order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Moves {
    /// The promoted, from the top of the table.
    pub promoted: Vec<i32>,
    /// The relegated, from the bottom of the table.
    pub relegated: Vec<i32>,
}

/// Why a league cannot be played on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlayError {
    /// A league phase's team or match unknown.
    #[error(transparent)]
    Phase(#[from] PhaseError),
    /// The state contest's calendar not read.
    #[error(transparent)]
    Contest(#[from] ContestError),
    /// A round robin of another size than the league's groups.
    #[error("a round robin of {schedule} clubs for groups of {groups}")]
    WrongSchedule {
        /// The round robin's clubs.
        schedule: u8,
        /// A group's clubs.
        groups: i16,
    },
    /// The season played (upstream reads past its round robin).
    #[error("the season is over: match {0} is past the round robin")]
    SeasonOver(u16),
    /// A place past the league's order (upstream reads the fields after it).
    #[error("place {0} is past the league's 64")]
    PlacePastOrder(usize),
    /// A place naming no standings row (upstream reads past the rows).
    #[error("place {place} names row {row}")]
    NotARow {
        /// The place.
        place: usize,
        /// The row it names.
        row: i16,
    },
    /// A place's entry that is no standings row's (upstream's entries are rows, 18 bytes a
    /// row).
    #[error("entry {0} is no standings row's")]
    EntryNotRow(u16),
    /// A phase whose month is past the competition (upstream reads past it).
    #[error("phase {0}'s month is past the competition")]
    MonthPastImage(u16),
    /// A team of the table with no name.
    #[error("team {0} has no name")]
    UnknownTeam(i32),
    /// No round robin of the league's groups' size, and no split's day to play (upstream reads
    /// past its round robins).
    #[error("no round robin of groups of {0}")]
    NoSchedule(i16),
    /// A row past the table's 64 (upstream reads past the competition).
    #[error("row {0} is past the table's 64")]
    RowPastTable(usize),
    /// A stage the split does not have (upstream reads its table's other bytes as its record).
    #[error("stage {0} is not one of the split's")]
    SplitStage(usize),
    /// A match past the split's pairs (upstream reads its table's other bytes).
    #[error("day {day} after the split, match {pair}: past the split's pairs")]
    SplitPairPastDays {
        /// The day after the split.
        day: usize,
        /// The match.
        pair: usize,
    },
    /// Head-to-head points past the split's 64 (upstream reads past them).
    #[error("head-to-head points {0}: past the split's 64")]
    HeadToHeadPast(usize),
    /// A match's result that its source cannot give.
    #[error(transparent)]
    Match(#[from] SimError),
}

/// The career calendar's days a split's freeze told again, written by `components`' host
/// ([`PhaseHost::split_days`]) as upstream's freeze writes them, before anything reads them.
///
/// # Errors
///
/// [`PlayError::Phase`] for days the host cannot write.
fn split_days(components: &mut Components<'_>) -> Result<(), PlayError> {
    if let Some(days) = components.split.calendar.take() {
        components.phase.split_days(&days)?;
    }
    Ok(())
}

/// The fixture the league plays next (upstream `getCurrentFixtureTeamPtrs`): from a split on,
/// the split's (its stage frozen first when due, the table sorted by `teams`' names, by the
/// team's identity; the career calendar's days it tells again written by `components`' host;
/// [`split`](super::split)); a league phase's its draw's; the first stage of
/// the state contest of `components`' host its calendar's while it is the tournament of id
/// `tournament` (`StatesState::pair`); otherwise the current pair of `rules`' round robin in
/// the current group, each side the row of its place, its sides the other way round in every
/// other cycle.
///
/// # Errors
///
/// [`PlayError`] when a split's stage cannot freeze or its match is past its pairs or the
/// table; when a league phase's or the state contest's side (a save's) is past the table; when
/// the round robin is none or not of the league's groups' size, the season is over, or a place
/// is past the order or names no row (nothing written then).
pub fn fixture(
    competition: &mut RunningCompetition,
    (rules, tournament): (&LeagueRules<'_>, u8),
    components: &mut Components<'_>,
    teams: &impl TableTeams,
) -> Result<Fixture, PlayError> {
    let paired = split::pair(competition, rules.splits, components.split, teams)?;
    split_days(components)?;
    if let Some((home, away)) = paired {
        return Ok(Fixture { home, away });
    }
    if let Some((home, away)) = league_phase::pair(competition, rules.phases)? {
        return within_table(home, away);
    }
    if let Some(contest) = components.phase.state_contest() {
        let world = contest.world(tournament);
        if let Some((home, away)) = contest.career.pair(&world, competition)? {
            return within_table(home, away);
        }
    }
    let groups = competition.total_matches_in_round();
    let schedule = rules.schedule.ok_or(PlayError::NoSchedule(groups))?;
    if i16::from(schedule.teams()) != groups {
        return Err(PlayError::WrongSchedule {
            schedule: schedule.teams(),
            groups,
        });
    }
    let base = usize::from(
        competition
            .sub_round_counter()
            .cast_unsigned()
            .wrapping_mul(groups.cast_unsigned()),
    );
    let day = competition.section_matches_progress();
    let pair = schedule
        .pairs()
        .get(usize::from(day))
        .ok_or(PlayError::SeasonOver(day))?;
    let row = |position: u8| {
        let place = base + usize::from(position);
        if place >= PLACES {
            return Err(PlayError::PlacePastOrder(place));
        }
        let row = i16::from(competition.shuffle_and_pad(place).cast_signed());
        usize::try_from(row)
            .ok()
            .filter(|&row| row < STANDINGS_ROWS)
            .ok_or(PlayError::NotARow { place, row })
    };
    let (first, second) = (row(pair.home)?, row(pair.away)?);
    // The cycle's flag (`minSubstitutes`, a cycle counted down): odd, the other way round.
    Ok(if competition.min_substitutes() & 1 != 0 {
        Fixture {
            home: second,
            away: first,
        }
    } else {
        Fixture {
            home: first,
            away: second,
        }
    })
}

/// The fixture of the rows `home` and `away`, a draw's or a calendar's.
///
/// # Errors
///
/// [`PlayError::RowPastTable`] for a row past the table (upstream reads past the competition).
fn within_table(home: usize, away: usize) -> Result<Fixture, PlayError> {
    match [home, away].into_iter().find(|&row| row >= STANDINGS_ROWS) {
        Some(row) => Err(PlayError::RowPastTable(row)),
        None => Ok(Fixture { home, away }),
    }
}

/// The league's progress after `fixture` (upstream `DIY_AdvanceLeagueProgressAfterMatch`): its
/// sides' games counted; from a split on, its day counted by the split (`state` noting what is
/// due once the result is in; [`split`](super::split)); otherwise the group, the day, the phase
/// and its month, the cycle advanced.
///
/// # Errors
///
/// [`PlayError::MonthPastImage`] when a new phase's month is past the competition. Nothing is
/// written then.
pub fn advance(
    competition: &mut RunningCompetition,
    fixture: Fixture,
    splits: &[Split],
    state: &mut SplitState,
) -> Result<(), PlayError> {
    // (A split counting the day, the day is one of its 48 at most: the check never refuses.)
    let (mut slot, mut half) = (
        competition.league_current_slot(),
        competition.half_groups_counter(),
    );
    if slot != 0 {
        slot = 0;
        half = 0;
    }
    half = half.wrapping_add(1);
    let mut group = competition.sub_round_counter().wrapping_add(1);
    let day_done = group.cast_unsigned() == competition.match_pairs_per_round().cast_unsigned();
    let phase_done = day_done && half == competition.matches_per_half();
    let phase = competition.league_match_progress().wrapping_add(1);
    if phase_done && usize::from(phase) >= MAX_PHASES {
        return Err(PlayError::MonthPastImage(phase));
    }
    for row in [fixture.home, fixture.away] {
        let mut standings = competition.row(row);
        standings.line.count_game();
        competition.set_row(row, standings);
    }
    if split::count(competition, splits, state) {
        return Ok(());
    }
    competition.set_half_groups_counter(half);
    if !day_done {
        competition.set_league_current_slot(slot);
        competition.set_sub_round_counter(group);
        return Ok(());
    }
    group = 0;
    competition.set_sub_round_counter(group);
    competition
        .set_section_matches_progress(competition.section_matches_progress().wrapping_add(1));
    competition.set_league_current_slot(0);
    if phase_done {
        competition.set_league_current_slot(1);
        competition.set_league_match_progress(phase);
        competition.set_view_random_phase(competition.phase_start_month(usize::from(phase)));
    }
    let live = competition.total_matches_per_section_live().wrapping_sub(1);
    competition.set_total_matches_per_section_live(live);
    if live != 0 {
        return Ok(());
    }
    let cycles = competition.min_substitutes().wrapping_sub(1);
    competition.set_min_substitutes(cycles);
    if cycles != 0 {
        competition.set_total_matches_per_section_live(competition.total_matches_per_section());
        competition.set_section_matches_progress(0);
    }
    Ok(())
}

/// The league's next fixture played (upstream `DIY_PlayOrSimulateLeagueFixture`, its
/// bookkeeping and `ProcessDIYLeagueMatchResultAndCareerUpdates`'s result): the fixture of
/// `rules` ([`fixture`]); the match begun and kept in the tournament's state when the league is
/// its stage; its normal time asked of `results` (drawn by `rng`), on neutral ground in a
/// league played once each way round, the benches the league's (`leagueMinSubstitutes`,
/// `leagueMaxSubstitutes`); the progress advanced ([`advance`]), the career club's part noted
/// and kept, the match counted, the result in the table, a split's part after it (its
/// head-to-head points, a stage's end and start, `components`' split), a league phase's (its
/// away figures and disciplinary points, the result told to `components`' phase host), and once
/// the season is played the table sorted and its winner and qualifiers found
/// ([`update_qualifiers`], the teams named by `teams`). The career's own records of the match are
/// M7's.
///
/// # Errors
///
/// [`PlayError`] when the fixture cannot be found, the result cannot be given, the progress
/// cannot advance, a split's stage cannot freeze, or the table cannot be sorted.
pub fn play_result(
    competition: &mut RunningCompetition,
    tournament: &mut TournamentState,
    rules: &LeagueRules<'_>,
    components: &mut Components<'_>,
    results: &mut impl MatchResults,
    teams: &impl TableTeams,
    rng: &mut Rng,
) -> Result<Fixture, PlayError> {
    let played = begin_result(
        competition,
        tournament,
        (rules, &mut *components),
        results,
        teams,
        rng,
    )?;
    advance_result(competition, tournament, (rules, components.split), &played)?;
    record_result(
        competition,
        tournament,
        (rules, components),
        &played,
        teams,
        rng,
    )?;
    Ok(played.fixture)
}

/// A league's fixture played as far as its result: its fixture, its sides and its normal time's
/// score.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeagueResult {
    /// The fixture.
    pub fixture: Fixture,
    /// Its sides.
    pub sides: Sides,
    /// Its score.
    pub score: Score,
}

/// A league's fixture begun: its fixture, its sides, its match's setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Begun {
    /// The fixture.
    pub fixture: Fixture,
    /// Its sides.
    pub sides: Sides,
    /// Its match's setup.
    pub setup: MatchSetup,
}

/// The league's next fixture's result ([`play_result`]'s first part, upstream's up to
/// `ProcessDIYLeagueMatchResultAndCareerUpdates`'s result, which the career's records follow):
/// the fixture begun ([`begin_fixture`]), its normal time asked of `results`
/// ([`fixture_result`]).
///
/// # Errors
///
/// [`PlayError`] when the fixture cannot be found or the result cannot be given.
pub fn begin_result(
    competition: &mut RunningCompetition,
    tournament: &mut TournamentState,
    (rules, components): (&LeagueRules<'_>, &mut Components<'_>),
    results: &mut impl MatchResults,
    teams: &impl TableTeams,
    rng: &mut Rng,
) -> Result<LeagueResult, PlayError> {
    let begun = begin_fixture(competition, tournament, (rules, components), teams)?;
    fixture_result(competition, &begun, results, rng)
}

/// The normal time of the fixture `begun` asked of `results` (drawn by `rng`; a match the
/// engine played its cached result, `ProcessDIYLeagueMatchResultAndCareerUpdates`').
///
/// # Errors
///
/// [`PlayError::Match`] when the result cannot be given.
pub fn fixture_result(
    competition: &RunningCompetition,
    begun: &Begun,
    results: &mut impl MatchResults,
    rng: &mut Rng,
) -> Result<LeagueResult, PlayError> {
    let Begun {
        fixture,
        sides,
        setup,
    } = *begun;
    let score: Score = results.normal_time(competition, sides, &setup, rng)?;
    Ok(LeagueResult {
        fixture,
        sides,
        score,
    })
}

/// The league's next fixture begun (upstream `DIY_PlayOrSimulateLeagueFixture` before its
/// match): its fixture found ([`fixture`]), the match begun and kept in the tournament's state
/// when the league is its stage; its sides and its setup (on neutral ground in a league played
/// once each way round, the benches the league's). A match the engine plays comes next; one
/// canceled leaves the league begun.
///
/// # Errors
///
/// [`PlayError`] when the fixture cannot be found.
pub fn begin_fixture(
    competition: &mut RunningCompetition,
    tournament: &mut TournamentState,
    (rules, components): (&LeagueRules<'_>, &mut Components<'_>),
    teams: &impl TableTeams,
) -> Result<Begun, PlayError> {
    let fixture = fixture(
        competition,
        (rules, tournament.comp_id()),
        components,
        teams,
    )?;
    competition.set_match_started(1);
    keep_progress(competition, tournament);
    let venue = if competition.play_each_team() == NEUTRAL_ROUNDS {
        Venue::Neutral
    } else {
        Venue::Home
    };
    let substitutes = (
        competition.league_min_substitutes(),
        competition.league_max_substitutes(),
    );
    let setup = MatchSetup::of(competition, venue, substitutes);
    let sides = Sides {
        home: competition.row(fixture.home).team,
        away: competition.row(fixture.away).team,
    };
    Ok(Begun {
        fixture,
        sides,
        setup,
    })
}

/// A played fixture's progress ([`play_result`]'s second part, upstream's
/// `DIY_AdvanceLeagueProgressAfterMatch` and the sync after it, which the career's statistics
/// follow): the progress advanced, the career club's part noted and kept.
///
/// # Errors
///
/// [`PlayError`] when the progress cannot advance.
pub fn advance_result(
    competition: &mut RunningCompetition,
    tournament: &mut TournamentState,
    (rules, split): (&LeagueRules<'_>, &mut SplitState),
    played: &LeagueResult,
) -> Result<(), PlayError> {
    let fixture = played.fixture;
    advance(competition, fixture, rules.splits, split)?;
    let career = [fixture.home, fixture.away]
        .into_iter()
        .any(|row| competition.row(row).team == CAREER_CLUB);
    if career {
        competition.set_career_team_involved(1);
    }
    keep_progress(competition, tournament);
    Ok(())
}

/// A played fixture's result recorded ([`play_result`]'s last part): the match counted, the
/// result in the table, a split's (the career calendar's days its freeze tells again written by
/// `components`' host) and a league phase's parts, the qualifiers once the season is played.
///
/// # Errors
///
/// [`PlayError`] when a split's stage cannot freeze, or the table cannot be sorted.
pub fn record_result(
    competition: &mut RunningCompetition,
    tournament: &mut TournamentState,
    (rules, components): (&LeagueRules<'_>, &mut Components<'_>),
    played: &LeagueResult,
    teams: &impl TableTeams,
    rng: &mut Rng,
) -> Result<(), PlayError> {
    let LeagueResult { fixture, score, .. } = *played;
    competition.set_matches_played_count(competition.matches_played_count().wrapping_add(1));
    let points = competition.points_for_win();
    if fixture.home == fixture.away {
        // Faithful to the original: a row that plays itself takes both sides' counts.
        let mut row = competition.row(fixture.home);
        let (mut home, mut away) = (row.line, row.line);
        record(&mut home, &mut away, score, points);
        row.line = both_sides(row.line, home, away);
        competition.set_row(fixture.home, row);
    } else {
        let (mut home, mut away) = (competition.row(fixture.home), competition.row(fixture.away));
        record(&mut home.line, &mut away.line, score, points);
        competition.set_row(fixture.home, home);
        competition.set_row(fixture.away, away);
    }
    split::after_result(
        competition,
        rules.splits,
        components.split,
        (fixture.home, fixture.away),
        score,
        teams,
    )?;
    split_days(components)?;
    league_phase::after_result(
        competition,
        rules.phases,
        (fixture.home, fixture.away),
        score,
        (teams, &mut *components.phase),
        rng,
    )?;
    if competition.min_substitutes() == 0 {
        update_qualifiers(competition, tournament, rules, teams)?;
    }
    Ok(())
}

/// A line that was `before` with both sides' counts of a match: `home`'s and `away`'s, each
/// recorded from it, added up as words.
fn both_sides(before: Line, home: Line, away: Line) -> Line {
    let sum = |before: u16, home: u16, away: u16| home.wrapping_add(away).wrapping_sub(before);
    Line {
        played: sum(before.played, home.played, away.played),
        won: sum(before.won, home.won, away.won),
        drawn: sum(before.drawn, home.drawn, away.drawn),
        lost: sum(before.lost, home.lost, away.lost),
        goals_for: sum(before.goals_for, home.goals_for, away.goals_for),
        goals_against: sum(before.goals_against, home.goals_against, away.goals_against),
        points: sum(before.points, home.points, away.points),
    }
}

/// The match's progress kept in the tournament's state when the league is its stage
/// (upstream `DIY_SyncProgressToDiyFileBufferCopy`).
pub(crate) fn keep_progress(competition: &RunningCompetition, tournament: &mut TournamentState) {
    if competition.has_groups() == Groups::None {
        return;
    }
    tournament.set_match_started(competition.match_started());
    tournament.set_career_team_involved(competition.career_team_involved());
}

/// The row `entry` names (a place's entry: its row's offset, 18 bytes a row).
pub(super) fn entry_row(entry: u16) -> Result<usize, PlayError> {
    let row = usize::from(entry / ROW_BYTES);
    if !entry.is_multiple_of(ROW_BYTES) || row >= STANDINGS_ROWS {
        return Err(PlayError::EntryNotRow(entry));
    }
    Ok(row)
}

/// The row of place `place` of the table.
pub(crate) fn place_row(
    competition: &RunningCompetition,
    place: usize,
) -> Result<usize, PlayError> {
    if place >= PLACES {
        return Err(PlayError::PlacePastOrder(place));
    }
    entry_row(competition.team_entry_offset(place))
}

/// The table sorted, group by group (upstream `DIY_SortLeagueTableByStandings`): a league phase
/// of `rules`' its own way, its one table of 36 ([`league_phase::sort`]); otherwise each group's
/// places by points, goal difference, goals, then name (`teams`', by the team's identity), as
/// [`sort_groups`] orders them; then, a split of `rules`' frozen, in its groups
/// ([`split`](super::split)).
///
/// # Errors
///
/// [`PlayError`] when the groups' places are past the order, a place's entry is no row's, a
/// team has no name, a split's frozen stage is not one of its own, or a league phase's team or
/// match is unknown.
pub fn sort_table(
    competition: &mut RunningCompetition,
    rules: &LeagueRules<'_>,
    teams: &impl TableTeams,
) -> Result<(), PlayError> {
    if league_phase::sort(competition, rules.phases, teams)? {
        return Ok(());
    }
    let groups = walked(competition.match_pairs_per_round());
    let per_group = walked(competition.total_matches_in_round());
    let places = groups * per_group;
    if places > PLACES {
        return Err(PlayError::PlacePastOrder(places));
    }
    let mut rows = (0..places)
        .map(|place| place_row(competition, place))
        .collect::<Result<Vec<_>, _>>()?;
    let lines: Vec<_> = (0..STANDINGS_ROWS)
        .map(|row| competition.row(row).line)
        .collect();
    let mut names = vec![Vec::new(); STANDINGS_ROWS];
    for &row in &rows {
        let team = competition.row(row).team;
        names[row] = teams.name(team).ok_or(PlayError::UnknownTeam(team))?;
    }
    let names: Vec<&[u8]> = names.iter().map(Vec::as_slice).collect();
    sort_groups(&mut rows, per_group, &lines, &names);
    for (place, row) in rows.into_iter().enumerate() {
        let entry = u16::try_from(row).expect("64 rows") * ROW_BYTES;
        competition.set_team_entry_offset(place, entry);
    }
    split::sort(competition, rules.splits)
}

/// A split league's table sorted ([`sort_table`] by `splits`): a split's league is one group,
/// never a league phase's 2 of 18, so no league phase sorts it.
pub(super) fn sort_split_table(
    competition: &mut RunningCompetition,
    splits: &[Split],
    teams: &impl TableTeams,
) -> Result<(), PlayError> {
    let none = PhaseContests::none();
    let rules = LeagueRules {
        schedule: None,
        splits,
        phases: &none,
    };
    sort_table(competition, &rules, teams)
}

/// The table sorted by `rules` ([`sort_table`]), then its winner and its play-offs'
/// qualifiers (upstream `DIY_UpdateLeagueQualifiers`): the winner, the top of the table, unless
/// the league is a
/// tournament's stage before its last (`tournament`, the state, tells); the places after the
/// promoted that go to the promotion play-offs, then the places above the relegated that go to
/// the relegation play-offs, each team into the qualifiers in turn.
///
/// # Errors
///
/// [`PlayError`] when the table cannot be sorted, or a qualifier's place is past the order or
/// its entry no row's.
pub fn update_qualifiers(
    competition: &mut RunningCompetition,
    tournament: &TournamentState,
    rules: &LeagueRules<'_>,
    teams: &impl TableTeams,
) -> Result<(), PlayError> {
    sort_table(competition, rules, teams)?;
    // Faithful to the original: the next stage's index is an int, past a word.
    let last_stage = u32::from(tournament.round_complete().cast_unsigned()) + 1
        == u32::from(tournament.total_matches_in_round().cast_unsigned());
    if competition.has_groups() == Groups::None || last_stage {
        let row = place_row(competition, 0)?;
        competition.set_result_code(i16::from_be_bytes(competition.league_team(row)));
    }
    let mut places = Vec::new();
    let promotions = usize::from(competition.competition_finished().cast_unsigned());
    let promoted = usize::from(competition.round_complete().cast_unsigned());
    places.extend((0..promotions).map(|place| promoted + place));
    let relegations = competition.num_rounds().cast_unsigned();
    if relegations != 0 {
        let first = competition
            .num_teams()
            .cast_unsigned()
            .wrapping_sub(competition.current_round_index().cast_unsigned())
            .wrapping_sub(relegations);
        places.extend((0..usize::from(relegations)).map(|place| usize::from(first) + place));
    }
    let rows = places
        .into_iter()
        .map(|place| place_row(competition, place))
        .collect::<Result<Vec<_>, _>>()?;
    for (qualifier, row) in rows.into_iter().enumerate() {
        let team = competition.league_team(row);
        competition.set_qualified_team_by_division(qualifier, u16::from_le_bytes(team));
    }
    Ok(())
}

/// The teams the league's season moves (upstream `DIY_UpdatePromotionRelegationScratchCounts`):
/// a league's promoted from the top of its table, its relegated from the bottom; none for a
/// cup or a tournament. Upstream counts each in its scratch of the teams' divisions, by global
/// team number, and flags the career club's: the season end's (M7).
///
/// # Errors
///
/// [`PlayError`] when a place is past the order or its entry no row's.
pub fn season_moves(competition: &RunningCompetition) -> Result<Moves, PlayError> {
    if competition.kind() != Some(CompetitionType::League) {
        return Ok(Moves::default());
    }
    let team = |place: usize| place_row(competition, place).map(|row| competition.row(row).team);
    let promoted = (0..walked(competition.round_complete()))
        .map(team)
        .collect::<Result<Vec<_>, _>>()?;
    let teams = usize::from(competition.num_teams().cast_unsigned());
    let relegated = (0..walked(competition.current_round_index()))
        .map(|from_bottom| {
            let place = teams
                .checked_sub(from_bottom + 1)
                .ok_or(PlayError::PlacePastOrder(teams))?;
            team(place)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Moves {
        promoted,
        relegated,
    })
}

#[cfg(test)]
mod tests {
    use crate::league_phase::testing::{Quiet, Told};
    use std::collections::BTreeMap;

    use openswos_rng::Rng;
    use openswos_team_resource::TeamControls;

    use super::*;
    use crate::league::split::SplitDays;
    use crate::league::{DivisionStart, LeagueRecord, start_division};
    use crate::league_phase::NoPhaseHost;
    use crate::schedule::{Pair, Schedules};
    use crate::start::{LoadedTeam, Pitch};
    use crate::table::Score;

    #[test]
    fn a_split_s_days_told_again_are_written_by_the_host_once() {
        let days = SplitDays {
            slot: 1,
            before: 2,
            from: 3,
            days: vec![vec![[4, 5]]],
        };
        let mut split = SplitState {
            calendar: Some(days.clone()),
            ..SplitState::default()
        };
        let mut told = Told::default();
        let mut components = Components {
            split: &mut split,
            phase: &mut told,
        };
        split_days(&mut components).expect("written");
        split_days(&mut components).expect("none");
        assert_eq!(told.0, [days]);
        assert_eq!(split.calendar, None);
    }

    #[test]
    fn a_drawn_side_past_the_table_is_refused() {
        let last = STANDINGS_ROWS - 1;
        assert_eq!(
            within_table(0, last),
            Ok(Fixture {
                home: 0,
                away: last
            })
        );
        assert_eq!(
            within_table(STANDINGS_ROWS, 0),
            Err(PlayError::RowPastTable(STANDINGS_ROWS))
        );
        assert_eq!(
            within_table(0, usize::MAX),
            Err(PlayError::RowPastTable(usize::MAX))
        );
    }

    /// The round robin of 4 clubs, in real rounds: three days of two pairs.
    fn schedules() -> Schedules {
        let pair = |home, away| Pair { home, away };
        let pairs = vec![
            pair(0, 1),
            pair(2, 3),
            pair(0, 2),
            pair(1, 3),
            pair(3, 0),
            pair(1, 2),
        ];
        Schedules::new(
            BTreeMap::from([(4, Schedule::new(4, true, pairs))]),
            BTreeMap::new(),
        )
    }

    /// Team `[0, n]` the selected team `n`; team 3 the career club.
    fn teams(team: [u8; 2]) -> Option<LoadedTeam> {
        let [_, ordinal] = team;
        Some(LoadedTeam {
            identity: if ordinal == 3 {
                CAREER_CLUB
            } else {
                i32::from(ordinal)
            },
            controls: TeamControls::Computer,
            prices: [ordinal; 16],
        })
    }

    /// Each team's name: `A`, `B`, `C`, the career club `Z`.
    fn name(identity: i32) -> Option<Vec<u8>> {
        Some(match identity {
            CAREER_CLUB => b"Z".to_vec(),
            0 => b"A".to_vec(),
            1 => b"B".to_vec(),
            _ => b"C".to_vec(),
        })
    }

    /// A league of 4 started, twice round, its places in order (a draw of no change): one
    /// promoted, one through the play-offs; one relegated, one through the play-offs.
    fn started() -> RunningCompetition {
        let record = LeagueRecord {
            country: 0,
            comp_id: 40,
            begin_month: 0x40,
            end_month: 0x60,
            rounds: 2,
            points_for_win: 3,
            substitutes: 0x35,
            divisions: vec![[4, 1, 1, 1, 1, 0]],
        };
        let mut competition = RunningCompetition::default();
        for ordinal in 0..4 {
            competition.set_league_team(usize::from(ordinal), [0, ordinal]);
        }
        let start = DivisionStart {
            record: &record,
            division: 0,
            name: Some(b"PREMIER"),
            prefix: None,
            default_name: b"DIY LEAGUE",
            continental: false,
            pitch: Pitch::Seasonal,
        };
        let mut rng = Rng::default();
        rng.fixed = Some(255);
        start_division(&mut competition, &start, &schedules(), &[], teams, &mut rng)
            .expect("started");
        for place in 0..4 {
            competition.set_shuffle_and_pad(place, u8::try_from(place).expect("4"));
            competition.set_team_entry_offset(place, u16::try_from(place).expect("4") * ROW_BYTES);
        }
        competition
    }

    fn schedule() -> Schedule {
        schedules().of_size(4).expect("4").clone()
    }

    /// The rules of a league of `schedule`, of a world without splits or league phases.
    fn rules(schedule: &Schedule) -> LeagueRules<'_> {
        LeagueRules {
            schedule: Some(schedule),
            splits: &[],
            phases: NO_PHASES,
        }
    }

    /// No league phase.
    const NO_PHASES: &PhaseContests = &PhaseContests::none();

    /// The rules of a league of no round robin, split or league phase.
    fn plain() -> LeagueRules<'static> {
        LeagueRules {
            schedule: None,
            splits: &[],
            phases: NO_PHASES,
        }
    }

    /// The next fixture of `competition` playing `schedule`, no split running.
    fn next(
        competition: &mut RunningCompetition,
        schedule: &Schedule,
    ) -> Result<Fixture, PlayError> {
        fixture(
            competition,
            (&rules(schedule), 0),
            &mut Components {
                split: &mut SplitState::default(),
                phase: &mut NoPhaseHost,
            },
            &name,
        )
    }

    /// `competition`'s progress after `fixture`, no split running.
    fn advanced(competition: &mut RunningCompetition, fixture: Fixture) -> Result<(), PlayError> {
        advance(competition, fixture, &[], &mut SplitState::default())
    }

    #[test]
    fn the_fixtures_follow_the_round_robin_the_other_way_round_in_the_second_cycle() {
        let mut competition = started();
        let schedule = schedule();
        let mut played = Vec::new();
        while competition.min_substitutes() != 0 {
            let fixture = next(&mut competition, &schedule).expect("a fixture");
            played.push((fixture.home(), fixture.away()));
            advanced(&mut competition, fixture).expect("advanced");
        }
        assert_eq!(played.len(), 12, "six pairs, twice");
        // Two cycles counted down from 2: the first even, the second odd and swapped.
        assert_eq!(&played[..2], &[(0, 1), (2, 3)]);
        assert_eq!(&played[6..8], &[(1, 0), (3, 2)]);
        assert_eq!(competition.row(0).line.played, 6);
        assert_eq!(competition.league_match_progress(), 6, "six match days");
        assert_eq!(
            next(&mut competition, &schedule),
            Err(PlayError::SeasonOver(6)),
            "the last cycle's progress kept"
        );
    }

    #[test]
    fn a_day_ends_with_its_last_group_and_a_phase_with_its_matches() {
        let mut competition = started();
        let schedule = schedule();
        let first = next(&mut competition, &schedule).expect("a fixture");
        advanced(&mut competition, first).expect("advanced");
        assert_eq!(
            (
                competition.sub_round_counter(),
                competition.section_matches_progress()
            ),
            (0, 1),
            "one group: each match its day's"
        );
        assert_eq!(
            competition.league_current_slot(),
            0,
            "half the day's matches"
        );
        let second = next(&mut competition, &schedule).expect("a fixture");
        advanced(&mut competition, second).expect("advanced");
        assert_eq!(competition.league_current_slot(), 1, "the day played");
        assert_eq!(competition.league_match_progress(), 1);
        assert_eq!(
            competition.view_random_phase(),
            competition.phase_start_month(1),
            "the next day's month"
        );
    }

    /// A source whose normal time is its function's of the sides, the setups and the progress
    /// it was asked at kept.
    struct Given<F> {
        /// The goals of a match's sides.
        goals: F,
        /// Each match's setup, and the games its home side had played when asked.
        asked: Vec<(MatchSetup, u16)>,
    }

    impl<F: FnMut(Sides) -> Score> MatchResults for Given<F> {
        fn normal_time(
            &mut self,
            competition: &RunningCompetition,
            sides: Sides,
            setup: &MatchSetup,
            _rng: &mut Rng,
        ) -> Result<Score, SimError> {
            let row = (0..STANDINGS_ROWS)
                .find(|&row| competition.row(row).team == sides.home)
                .expect("the home side's row");
            self.asked.push((*setup, competition.row(row).line.played));
            Ok((self.goals)(sides))
        }

        fn extra_time(&mut self, _sides: Sides, _rng: &mut Rng) -> Result<Score, SimError> {
            unreachable!("a league plays no extra time")
        }

        fn penalties(&mut self, _sides: Sides, _rng: &mut Rng) -> Result<Score, SimError> {
            unreachable!("a league plays no shoot-out")
        }
    }

    #[test]
    fn a_result_is_recorded_and_the_season_s_end_finds_its_qualifiers() {
        let mut competition = started();
        competition.set_league_min_substitutes(2);
        competition.set_league_max_substitutes(5);
        let mut tournament = TournamentState::default();
        let schedule = schedule();
        // The home side wins every match by its row's number of goals plus one (the career
        // club's row the last).
        let mut given = Given {
            goals: |sides: Sides| Score {
                home: u16::try_from(if sides.home == CAREER_CLUB {
                    3
                } else {
                    sides.home
                })
                .expect("4")
                    + 1,
                away: 0,
            },
            asked: Vec::new(),
        };
        let mut fixtures = Vec::new();
        let mut rng = Rng::default();
        while competition.min_substitutes() != 0 {
            fixtures.push(
                play_result(
                    &mut competition,
                    &mut tournament,
                    &rules(&schedule),
                    &mut Components {
                        split: &mut SplitState::default(),
                        phase: &mut Quiet,
                    },
                    &mut given,
                    &name,
                    &mut rng,
                )
                .expect("played"),
            );
        }
        assert_eq!(fixtures.len(), 12);
        // Twice round: at home, the league's benches, each asked before its games counted.
        let (setup, played) = given.asked[0];
        assert_eq!(
            (setup.venue, setup.substitutes, played),
            (Venue::Home, (2, 5), 0)
        );
        assert_eq!(given.asked[11].1, 5);
        // Once each way round: on neutral ground.
        let mut once = started();
        once.set_play_each_team(1);
        play_result(
            &mut once,
            &mut TournamentState::default(),
            &rules(&schedule),
            &mut Components {
                split: &mut SplitState::default(),
                phase: &mut Quiet,
            },
            &mut given,
            &name,
            &mut rng,
        )
        .expect("played");
        assert_eq!(given.asked[12].0.venue, Venue::Neutral);
        assert_eq!(competition.matches_played_count(), 12);
        assert_eq!(
            competition.career_team_involved(),
            1,
            "the career club plays"
        );
        assert_eq!(competition.match_started(), 1);
        let points: Vec<u16> = (0..4).map(|row| competition.row(row).line.points).collect();
        // Each wins its three home matches.
        assert_eq!(points, [9, 9, 9, 9]);
        // All level on points: goal difference orders them, the higher rows scoring more.
        let order: Vec<u16> = (0..4)
            .map(|place| competition.team_entry_offset(place) / ROW_BYTES)
            .collect();
        assert_eq!(order, [3, 2, 1, 0]);
        assert_eq!(
            competition.result_code(),
            0x0003,
            "the career club's team bytes"
        );
        // One promoted, then one to the promotion play-offs; one to the relegation play-offs,
        // above the one relegated.
        assert_eq!(
            competition.qualified_team_by_division(0),
            u16::from_le_bytes([0, 2])
        );
        assert_eq!(
            competition.qualified_team_by_division(1),
            u16::from_le_bytes([0, 1])
        );
        let moves = season_moves(&competition).expect("moves");
        assert_eq!(moves.promoted, [CAREER_CLUB]);
        assert_eq!(moves.relegated, [0]);
    }

    #[test]
    fn a_stage_s_winner_waits_for_the_last_stage() {
        let mut competition = started();
        competition.set_has_groups(Groups::Stage);
        competition.set_result_code(-1);
        let mut tournament = TournamentState::default();
        tournament.set_round_complete(0);
        tournament.set_total_matches_in_round(2);
        update_qualifiers(&mut competition, &tournament, &plain(), &name).expect("updated");
        assert_eq!(competition.result_code(), -1, "a stage before the last");
        tournament.set_round_complete(1);
        update_qualifiers(&mut competition, &tournament, &plain(), &name).expect("updated");
        assert_ne!(competition.result_code(), -1, "the last stage");
        competition.set_match_started(1);
        competition.set_career_team_involved(1);
        keep_progress(&competition, &mut tournament);
        assert_eq!(
            (
                tournament.match_started(),
                tournament.career_team_involved()
            ),
            (1, 1),
            "a stage's progress kept in the tournament"
        );
    }

    #[test]
    fn what_cannot_be_played_is_refused() {
        let competition = started();
        let three = Schedule::new(3, false, vec![Pair { home: 0, away: 1 }]);
        assert_eq!(
            next(&mut competition.clone(), &three),
            Err(PlayError::WrongSchedule {
                schedule: 3,
                groups: 4
            })
        );
        let mut broken = competition.clone();
        broken.set_shuffle_and_pad(0, 0x80);
        assert_eq!(
            next(&mut broken, &schedule()),
            Err(PlayError::NotARow {
                place: 0,
                row: -128
            })
        );
        let mut broken = competition.clone();
        broken.set_team_entry_offset(1, 19);
        assert_eq!(
            sort_table(&mut broken, &plain(), &name),
            Err(PlayError::EntryNotRow(19))
        );
        assert_eq!(
            sort_table(&mut competition.clone(), &plain(), &|_: i32| None),
            Err(PlayError::UnknownTeam(0))
        );
        let mut broken = competition.clone();
        broken.set_league_current_slot(0);
        broken.set_half_groups_counter(1);
        broken.set_sub_round_counter(0);
        broken.set_match_pairs_per_round(1);
        broken.set_league_match_progress(u16::try_from(MAX_PHASES).expect("a word"));
        let before = broken.clone();
        let fixture = next(&mut competition.clone(), &schedule()).expect("a fixture");
        assert_eq!(
            advanced(&mut broken, fixture),
            Err(PlayError::MonthPastImage(2171))
        );
        assert_eq!(broken, before, "nothing written");
    }

    #[test]
    fn a_split_league_plays_its_own_days_into_its_groups() {
        use openswos_world_rules_resource::{
            LeagueSplit, PointsRule, SplitGroup, SplitPair, SplitStage,
        };
        let pair = |home, away| SplitPair {
            home,
            away,
            matrix: false,
        };
        let group = |first| SplitGroup {
            first,
            size: 2,
            points: PointsRule::Kept,
        };
        // Every day its own (rows, a fixture list): rows 0 and 3 a group, 1 and 2 the other.
        let split = Split::new(LeagueSplit {
            country: 0,
            division: 0,
            clubs: 4,
            cycles: 1,
            days_before: 0,
            days: vec![vec![pair(0, 1), pair(2, 3)], vec![pair(3, 0), pair(1, 2)]],
            weeks: None,
            stages: vec![SplitStage {
                first_day: 0,
                groups: vec![group(0), group(2)],
                reset: false,
                keep: false,
                rows: true,
                wins: false,
                hosts: None,
                places: None,
                members: Some(vec![0, 1, 1, 0]),
                stage_title: None,
                table: None,
                annual: false,
            }],
        })
        .expect("a split");
        let splits = [split];
        let mut competition = started();
        // The start's, with the split: its state, its cycle and its days.
        competition.set_split_magic(split::SPLIT_MAGIC);
        competition.set_split_entry(1);
        competition.set_split_clubs(4);
        competition.set_split_comp_id(competition.comp_id());
        competition.set_league_total_matches(2);
        competition.set_min_substitutes(1);
        let rules = LeagueRules {
            schedule: None,
            splits: &splits,
            phases: NO_PHASES,
        };
        let mut state = SplitState::default();
        let mut given = Given {
            goals: |_| Score { home: 1, away: 0 },
            asked: Vec::new(),
        };
        let mut fixtures = Vec::new();
        while competition.min_substitutes() != 0 {
            assert!(fixtures.len() < 4, "a season of four matches");
            let fixture = play_result(
                &mut competition,
                &mut TournamentState::default(),
                &rules,
                &mut Components {
                    split: &mut state,
                    phase: &mut Quiet,
                },
                &mut given,
                &name,
                &mut Rng::default(),
            )
            .expect("played");
            fixtures.push((fixture.home(), fixture.away()));
        }
        assert_eq!(fixtures, [(0, 1), (2, 3), (3, 0), (1, 2)]);
        assert_eq!(competition.split_frozen(), 1);
        // All level: rows 0 and 3 (A, Z), then 1 and 2 (B, C), each group by name.
        let order: Vec<u16> = (0..4)
            .map(|place| competition.team_entry_offset(place) / ROW_BYTES)
            .collect();
        assert_eq!(order, [0, 3, 1, 2]);
        // No split: no round robin to play.
        assert_eq!(
            fixture(
                &mut started(),
                (&plain(), 0),
                &mut Components {
                    split: &mut SplitState::default(),
                    phase: &mut NoPhaseHost,
                },
                &name,
            ),
            Err(PlayError::NoSchedule(4))
        );
    }

    #[test]
    fn a_cup_moves_no_team() {
        let mut competition = started();
        competition.set_kind(CompetitionType::Cup);
        assert_eq!(season_moves(&competition), Ok(Moves::default()));
    }

    #[test]
    fn a_row_that_plays_itself_takes_both_sides() {
        let before = Line::default();
        let (mut home, mut away) = (before, before);
        record(&mut home, &mut away, Score { home: 2, away: 1 }, 3);
        let both = both_sides(before, home, away);
        assert_eq!((both.won, both.lost, both.points), (1, 1, 3));
        assert_eq!((both.goals_for, both.goals_against), (3, 3));
    }
}
