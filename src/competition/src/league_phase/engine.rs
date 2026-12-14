//! The league phase in the engine (upstream src/league_phase.c `LeaguePhase_StageDays`,
//! `_StageStart`, `_Pair`, `_Result`, `_Sort`, `_GroupsEnd`, `_KnockoutDraw`; the Mod's lp36.py
//! `lp_days`, `lp_start`, `lp_pair`, `lp_res`, `lp_sort`, `lp_gend`, `lp_draw`). A contest the
//! world plays as a league phase ([`PhaseContests`]) whose stage is 2 groups of 18 is one table of
//! 36: its stage's matchdays its own, its matches its draw's (the pots by the clubs' pot keys),
//! its away figures and disciplinary points kept in the rows past its 36 (the running image's
//! `phase_*`), its table ranked by its own criteria, its final table setting the knockout
//! play-offs' ties and the round of 16's seeds. The world around it (the coefficients, the
//! prizes, the records, a team file's country, the season) answers through a [`PhaseHost`].

use openswos_rng::Rng;
use thiserror::Error;

use super::{CLUBS, Calendar, CalendarError, Format, PhaseRow, Progress, draw, pots, rank};
use crate::league::split::SplitDays;
use crate::running::RunningCompetition;
use crate::states::ContestHost;
use crate::table::{Line, ROW_BYTES, Score, TableTeams};
use crate::tournament::TournamentState;
use crate::uefa_coef::{Associations, Coefficients};

/// The groups of a league phase's stage (its 36 as the engine counts them: 2 groups of 18).
const STAGE_GROUPS: u16 = 2;

/// The clubs of each of its groups.
const GROUP_CLUBS: u16 = 18;

/// The seed's multiplier of the competition id (`field_2E * 7919u`).
const SEED_COMPETITION: u32 = 7919;

/// The seed's multiplier of the season (`_seasonPlaying * 131u`).
const SEED_SEASON: u32 = 131;

/// The seed's multiplier of each club (`seed * 31u`).
const SEED_CLUB: u32 = 31;

/// A byte's largest, the disciplinary points' cap.
const BYTE_MAX: i32 = 0xFF;

/// A sending-off's disciplinary points (a booking's 1).
const SENDING_OFF_POINTS: i32 = 3;

/// The Poisson thresholds of a simulated club's bookings, in 1/256 (the Mod's `lp_disc`: 1.90 a
/// club), read until the first 255.
const BOOKINGS: [u8; 7] = [38, 111, 180, 224, 245, 253, 255];

/// The thresholds of its sendings-off (0.119 a club).
const SENDINGS_OFF: [u8; 3] = [227, 254, 255];

/// A threshold table's end.
const TABLE_END: u8 = 0xFF;

/// The final table's places of the knockout play-offs' ties, unseeded first, in the order of the
/// round-of-16 bracket (the Mod's `playoff_slots()`, 0-based).
const PLAYOFF_TIES: [usize; 16] = [16, 9, 22, 13, 18, 11, 20, 15, 23, 8, 17, 12, 21, 10, 19, 14];

/// The final table's places of the round of 16's seeded clubs, tie by tie (lp36 `R16_SEEDS`).
const ROUND_OF_16_SEEDS: [usize; 8] = [0, 7, 2, 4, 1, 6, 3, 5];

/// The contest list's places the play-off ties and the seeds take.
const PLAY_OFF_PLACES: usize = 16;

/// See [`PLAY_OFF_PLACES`]: the seeds' 8 after them.
const SEEDED_PLACES: usize = 24;

/// The knockout draw's pairs of play-off ties and of seeds: which seeded club meets which, which
/// half each seeded pair goes in.
const DRAWN_PAIRS: usize = 4;

/// How far the second of a pair of play-off ties is in the list.
const TIE_PAIR_GAP: usize = 8;

/// The round of 16's teams, and the knockout stage it is.
const ROUND_OF_16: u16 = 16;

/// The play-offs' stage, after the league phase.
const PLAY_OFF_STAGE: i16 = 1;

/// See [`ROUND_OF_16`]: its stage (after the league phase and the play-offs).
const ROUND_OF_16_STAGE: i16 = 2;

/// A knockout round's teams the coefficients read at most.
const DRAWN_TEAMS: usize = 16;

/// The play-off winners of a round of 16's draw.
const PLAYOFF_WINNERS: usize = 8;

/// The contests a world plays as league phases (`rules/league_phases.json`): each competition
/// id's format, the first of an id's; the clubs' associations, in a world that keeps
/// coefficients.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct PhaseContests {
    /// Each contest's competition id and format.
    contests: Vec<(u8, Format)>,
    /// The associations the clubs' coefficients are read by, the table's last criterion but the
    /// names (upstream `UefaCoef_On`).
    associations: Option<Associations>,
}

impl PhaseContests {
    /// The contests `contests`, each its competition id and its format.
    #[must_use]
    pub fn new(contests: Vec<(u8, Format)>) -> Self {
        Self {
            contests,
            associations: None,
        }
    }

    /// These contests in a world of `associations`, none when it keeps no coefficients.
    #[must_use]
    pub fn with_associations(self, associations: Option<Associations>) -> Self {
        Self {
            associations,
            ..self
        }
    }

    /// The coefficient of the club of team word `team` in a career's `coefficients` (upstream
    /// `UefaCoef_Club`), none in a world that keeps none (`UefaCoef_On`).
    #[must_use]
    pub fn club_coefficient(&self, coefficients: &Coefficients, team: u16) -> Option<u32> {
        let associations = self.associations.as_ref()?;
        Some(coefficients.coefficient_by(associations, team))
    }

    /// None: a world that plays no league phase.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            contests: Vec::new(),
            associations: None,
        }
    }

    /// Whether the world plays any league phase (upstream `World_LeaguePhaseCups`' any).
    #[must_use]
    pub fn plays_any(&self) -> bool {
        !self.contests.is_empty()
    }

    /// The format of competition `competition`'s league phase, none when it plays none
    /// (upstream `ours_id`).
    #[must_use]
    pub fn format(&self, competition: u8) -> Option<Format> {
        self.contests
            .iter()
            .find(|&&(id, _)| id == competition)
            .map(|&(_, format)| format)
    }

    /// The contests' competition ids, in their order.
    pub fn ids(&self) -> impl Iterator<Item = u8> + '_ {
        self.contests.iter().map(|&(id, _)| id)
    }
}

/// A club's cards in a match played (upstream `TeamStatisticsData`'s `bookings`,
/// `sendingsOff`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Cards {
    /// Its bookings.
    pub bookings: i16,
    /// Its sendings-off.
    pub sendings_off: i16,
}

/// The career club's result in a league phase, for its prizes (upstream `UefaPrize_Result`): its
/// row, its line after the match, whether it won or drew, every row's team word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CareerResult<'a> {
    /// The contest's competition id.
    pub competition: u8,
    /// Its row.
    pub row: usize,
    /// Its line after the match.
    pub line: Line,
    /// It won.
    pub won: bool,
    /// It drew.
    pub drawn: bool,
    /// Each row's team word.
    pub teams: &'a [u16; CLUBS],
}

/// The world around a league phase (upstream's calls out of src/league_phase.c: src/world.c,
/// src/uefa_coef.c, src/world_finance.c's prizes, src/cup_record.c, the match engine's
/// statistics).
pub trait PhaseHost {
    /// The country of team file `file` (upstream `World_FileCountry`: a second team file's its
    /// country's).
    fn file_country(&self, file: u8) -> u8;

    /// The season being played (upstream `_seasonPlaying`).
    fn season(&self) -> u8;

    /// The pot key of the club of word `team` in competition `competition`, `value` its valued
    /// players' prices (upstream `UefaCoef_PotKey`: `value` itself while the world keeps no
    /// coefficients).
    fn pot_key(&mut self, competition: u8, team: u16, value: u32) -> u32;

    /// The league phase's clubs drawn, in the contest's order (upstream `UefaCoef_StageStart`).
    fn stage_started(&mut self, competition: u8, teams: &[u16; CLUBS]);

    /// The cards of the match the engine played between the clubs of words `home` and `away`,
    /// its home side's then its away side's, forgotten once read; none when it played none
    /// (upstream `LeaguePhase_GameStarting`'s match and the match's statistics).
    fn played_cards(&mut self, home: u16, away: u16) -> Option<[Cards; 2]>;

    /// A league-phase result (upstream `UefaCoef_Result`).
    fn result(&mut self, competition: u8, home: u16, away: u16, score: Score);

    /// The career club's team word while the world pays its prizes, none otherwise (upstream
    /// `UefaPrize_On`, `_selTeamNumber`).
    fn prized_club(&self) -> Option<u16>;

    /// The career club's result in the league phase (upstream `UefaPrize_Result`).
    fn career_result(&mut self, result: CareerResult<'_>);

    /// The league phase over: its final table's team words and points, best first (upstream
    /// `UefaCoef_PhaseEnd`, `UefaPrize_PhaseEnd`, `CupRecord_LeaguePhaseEnd`).
    fn phase_ended(&mut self, competition: u8, order: &[u16; CLUBS], points: &[u16; CLUBS]);

    /// A knockout stage after the league phase drawn: its clubs' team words, 16 at most
    /// (upstream `UefaCoef_Draw`, `UefaPrize_Stage`).
    fn knockout_drawn(&mut self, competition: u8, stage: i16, teams: &[u16]);

    /// The career's state contest, whose hooks the engine calls beside the league phase's
    /// (upstream src/states.c); none for a world of none.
    fn state_contest(&mut self) -> Option<ContestHost<'_>>;

    /// A stage of groups of `competition` ended, before the game orders the next stage from
    /// it (upstream `Conti_GroupsEnd(diy, 0)`: a world's other confederations' cup's main
    /// round's), its table's teams `teams`. Nothing by default (a world of no such cups).
    ///
    /// # Errors
    ///
    /// [`PhaseError`] for a group's place the hook cannot read.
    fn groups_ending(
        &mut self,
        _competition: &RunningCompetition,
        _teams: &dyn TableTeams,
    ) -> Result<(), PhaseError> {
        Ok(())
    }

    /// A stage of groups of the competition of id `competition` ended, after the game ordered
    /// the next stage (`Conti_GroupsEnd(diy, 1)`): the order of `state` rewritten. Nothing by
    /// default.
    fn groups_ended(&mut self, _competition: u8, _state: &mut TournamentState) {}

    /// A split league's stage frozen in the career league: the career calendar's days from the
    /// stage's first told again, `days` (upstream src/league_split.c `calendar`: the career
    /// writes them). Nothing by default (no career's calendar).
    ///
    /// # Errors
    ///
    /// [`PhaseError::SplitCalendar`] for a calendar the days cannot be written into.
    fn split_days(&mut self, _days: &SplitDays) -> Result<(), PhaseError> {
        Ok(())
    }
}

/// The world around a league phase of a world that plays none (World 1996-97): nothing of it is
/// asked; were it asked, each team file its own country, the first season, a club's pot its
/// value, no prize, no cards, nothing told, no state contest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoPhaseHost;

impl PhaseHost for NoPhaseHost {
    fn file_country(&self, file: u8) -> u8 {
        file
    }

    fn season(&self) -> u8 {
        0
    }

    fn pot_key(&mut self, _competition: u8, _team: u16, value: u32) -> u32 {
        value
    }

    fn stage_started(&mut self, _competition: u8, _teams: &[u16; CLUBS]) {}

    fn played_cards(&mut self, _home: u16, _away: u16) -> Option<[Cards; 2]> {
        None
    }

    fn result(&mut self, _competition: u8, _home: u16, _away: u16, _score: Score) {}

    fn prized_club(&self) -> Option<u16> {
        None
    }

    fn career_result(&mut self, _result: CareerResult<'_>) {}

    fn phase_ended(&mut self, _competition: u8, _order: &[u16; CLUBS], _points: &[u16; CLUBS]) {}

    fn knockout_drawn(&mut self, _competition: u8, _stage: i16, _teams: &[u16]) {}

    fn state_contest(&mut self) -> Option<ContestHost<'_>> {
        None
    }
}

/// Why a league phase cannot be played on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PhaseError {
    /// A row's team whose record is unknown (upstream reads a record of no team).
    #[error("the team of identity {0} is unknown")]
    UnknownTeam(i32),
    /// The league phase's matches hold a row past the 36 (upstream reads past its rows).
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// A match before the league phase's first (upstream reads before its calendar).
    #[error("match {0} is before the league phase's calendar")]
    MatchBeforeCalendar(i32),
    /// A group's place of a row past the standings' (upstream reads past them).
    #[error("a group's place of row {0}, past the standings")]
    RowPast(u8),
    /// The career calendar's days after a split's stage froze not written (upstream reads past
    /// the calendar's bytes, or the record of no team).
    #[error("the career calendar's days after a split's freeze not written")]
    SplitCalendar,
}

/// The matchdays of a tournament's stage of `groups` groups of `per_group` in competition
/// `competition` (upstream `LeaguePhase_StageDays`): a league phase's, none for another stage.
#[must_use]
pub fn stage_days(
    contests: &PhaseContests,
    competition: u8,
    groups: u16,
    per_group: u16,
) -> Option<u16> {
    let format = contests.format(competition)?;
    (groups == STAGE_GROUPS && per_group == GROUP_CLUBS)
        .then(|| u16::try_from(format.matchdays()).expect("8 matchdays"))
}

/// The league phase `competition` plays, none when it is none (upstream `ours`: a league-phase
/// contest's stage of 2 groups of 18).
fn active(contests: &PhaseContests, competition: &RunningCompetition) -> Option<Format> {
    let format = contests.format(competition.comp_id())?;
    (competition.match_pairs_per_round() == STAGE_GROUPS.cast_signed()
        && competition.total_matches_in_round() == GROUP_CLUBS.cast_signed())
    .then_some(format)
}

/// Whether a league phase of `contests` is the competition under way (upstream
/// `LeaguePhase_Showing`).
#[must_use]
pub fn showing(contests: &PhaseContests, competition: &RunningCompetition) -> bool {
    active(contests, competition).is_some()
}

/// The team word of `identity` in `teams`.
fn word(teams: &impl TableTeams, identity: i32) -> Result<u16, PhaseError> {
    teams
        .numbers(identity)
        .map(|numbers| numbers.word)
        .ok_or(PhaseError::UnknownTeam(identity))
}

/// The team word of `competition`'s row `row`.
fn row_word(
    competition: &RunningCompetition,
    teams: &impl TableTeams,
    row: usize,
) -> Result<u16, PhaseError> {
    word(teams, competition.row(row).team)
}

/// Every row's team word.
fn words(
    competition: &RunningCompetition,
    teams: &impl TableTeams,
) -> Result<[u16; CLUBS], PhaseError> {
    let mut words = [0; CLUBS];
    for (row, word) in words.iter_mut().enumerate() {
        *word = row_word(competition, teams, row)?;
    }
    Ok(words)
}

/// The league phase's start (upstream `LeaguePhase_StageStart`, the Mod's `lp_start`), after a
/// stage of groups is loaded: nothing unless `competition` plays a league phase of `contests`.
/// Its counters (its matches a pair step, its matchdays), the away figures cleared; the pots,
/// each position the contest list's (`shuffle_and_pad`) club by its pot key (its valued
/// players' prices, `host`'s key), its country capped; the draw over them from a seed of the
/// contest, the season and the clubs; its matches written by rows.
///
/// # Errors
///
/// [`PhaseError::UnknownTeam`] when a club's record is unknown in `teams`.
pub fn stage_start(
    competition: &mut RunningCompetition,
    contests: &PhaseContests,
    teams: &impl TableTeams,
    host: &mut dyn PhaseHost,
) -> Result<(), PhaseError> {
    let Some(format) = active(contests, competition) else {
        return Ok(());
    };
    let matches = format.matches();
    let section = u16::try_from(matches / 2).expect("72 pair steps");
    competition.set_total_matches_per_section(section);
    competition.set_total_matches_per_section_live(section);
    competition.set_league_total_matches(u16::try_from(format.matchdays()).expect("8 days"));
    for row in 0..CLUBS {
        competition.set_phase_away_goals(row, 0);
        competition.set_phase_away_wins(row, 0);
        competition.set_phase_discipline(row, 0);
    }
    let id = competition.comp_id();
    let mut seed = u32::from(id)
        .wrapping_mul(SEED_COMPETITION)
        .wrapping_add(u32::from(host.season()) * SEED_SEASON);
    let (mut rows, mut keys, mut countries, mut words) =
        ([0u8; CLUBS], [0u32; CLUBS], [0u8; CLUBS], [0u16; CLUBS]);
    for position in 0..CLUBS {
        let row = competition.shuffle_and_pad(position);
        rows[position] = row;
        let identity = competition.row(usize::from(row)).team;
        let value: u32 = teams.prices(identity).map_or(0, |prices| {
            prices.iter().map(|&price| u32::from(price)).sum()
        });
        let team = word(teams, identity)?;
        words[position] = team;
        keys[position] = host.pot_key(id, team, value);
        let [file, _] = team.to_be_bytes();
        countries[position] = host.file_country(file);
        seed = seed.wrapping_mul(SEED_CLUB).wrapping_add(u32::from(team));
    }
    let order = pots(&keys, &countries, format);
    let drawn_countries = order.map(|club| countries[usize::from(club)]);
    // Faithful to the original: never none (a relaxed draw at worst); none leaves it undrawn.
    let Some(drawn) = draw(&drawn_countries, format, seed) else {
        return Ok(());
    };
    let row_of = |position: u8| rows[usize::from(order[usize::from(position)])];
    for (index, &[home, away]) in drawn.calendar.matches().iter().enumerate() {
        competition.set_phase_calendar(2 * index, row_of(home));
        competition.set_phase_calendar(2 * index + 1, row_of(away));
    }
    host.stage_started(id, &words);
    Ok(())
}

/// The league phase's matches in `competition`'s image, its format's many.
fn calendar(competition: &RunningCompetition, format: Format) -> Result<Calendar, PhaseError> {
    let matches = (0..format.matches())
        .map(|index| {
            [
                competition.phase_calendar(2 * index),
                competition.phase_calendar(2 * index + 1),
            ]
        })
        .collect();
    Ok(Calendar::new(matches)?)
}

/// The current match's rows, home then away (upstream `LeaguePhase_Pair`, the Mod's
/// `lp_pair`): the draw's, by the section's progress; none unless `competition` plays a league
/// phase of `contests`, or once its draw's matches are played (the engine's own fixture then).
///
/// # Errors
///
/// [`PhaseError::MatchBeforeCalendar`] when the progress counts before its first match.
pub fn pair(
    competition: &RunningCompetition,
    contests: &PhaseContests,
) -> Result<Option<(usize, usize)>, PhaseError> {
    let Some(format) = active(contests, competition) else {
        return Ok(None);
    };
    let index = 2 * i32::from(competition.section_matches_progress())
        + i32::from(competition.sub_round_counter());
    let Ok(at) = usize::try_from(index) else {
        return Err(PhaseError::MatchBeforeCalendar(index));
    };
    if at >= format.matches() {
        return Ok(None);
    }
    Ok(Some((
        usize::from(competition.phase_calendar(2 * at)),
        usize::from(competition.phase_calendar(2 * at + 1)),
    )))
}

/// Whether every match of the league phase `competition` plays is played (upstream
/// `LeaguePhase_AllPlayed`): no fixture left for a career's simulation to look for (past its
/// draw the engine's own pairing gives a club against itself, then a row past the table); never
/// unless `competition` plays a league phase of `contests`.
#[must_use]
pub fn all_played(competition: &RunningCompetition, contests: &PhaseContests) -> bool {
    active(contests, competition).is_some_and(|format| {
        let index = 2 * i32::from(competition.section_matches_progress())
            + i32::from(competition.sub_round_counter());
        usize::try_from(index).is_ok_and(|at| at >= format.matches())
    })
}

/// A simulated club's cards' disciplinary points from `rng` (upstream `cards`, twice).
fn simulated_points(rng: &mut Rng) -> i32 {
    let mut draw = |thresholds: &[u8]| {
        let [byte, ..] = rng.rand2().to_le_bytes();
        let count = thresholds
            .iter()
            .take_while(|&&threshold| threshold != TABLE_END && byte >= threshold)
            .count();
        i32::try_from(count).expect("a few cards")
    };
    let bookings = draw(&BOOKINGS);
    let sendings_off = draw(&SENDINGS_OFF);
    bookings + SENDING_OFF_POINTS * sendings_off
}

/// Row `row`'s disciplinary points plus `points`, capped at a byte (upstream `disc_add`).
fn add_discipline(competition: &mut RunningCompetition, row: usize, points: i32) {
    let total = i32::from(competition.phase_discipline(row)) + points;
    let [byte, ..] = total.min(BYTE_MAX).to_le_bytes();
    competition.set_phase_discipline(row, byte);
}

/// A result's league-phase figures (upstream `LeaguePhase_Result`, the Mod's `lp_res`), after
/// the table's lines: nothing unless `competition` plays a league phase of `contests`. The away
/// side's goals and win; each side's disciplinary points (the match's cards when the engine
/// played it, else drawn from `rng`: the home side's bookings and sendings-off, then the away
/// side's); the result told to `host`, and the career club's to its prizes.
///
/// # Errors
///
/// [`PhaseError::UnknownTeam`] when a club's record is unknown in `teams`.
pub fn after_result(
    competition: &mut RunningCompetition,
    contests: &PhaseContests,
    (home, away): (usize, usize),
    score: Score,
    (teams, host): (&impl TableTeams, &mut dyn PhaseHost),
    rng: &mut Rng,
) -> Result<(), PhaseError> {
    if active(contests, competition).is_none() || away >= CLUBS {
        return Ok(());
    }
    let [goals, ..] = score.away.to_le_bytes();
    competition.set_phase_away_goals(away, competition.phase_away_goals(away).wrapping_add(goals));
    if score.away > score.home {
        competition.set_phase_away_wins(away, competition.phase_away_wins(away).wrapping_add(1));
    }
    if home >= CLUBS {
        return Ok(());
    }
    let (home_word, away_word) = (
        row_word(competition, teams, home)?,
        row_word(competition, teams, away)?,
    );
    let points = match host.played_cards(home_word, away_word) {
        Some(cards) => cards.map(|cards| {
            i32::from(cards.bookings) + SENDING_OFF_POINTS * i32::from(cards.sendings_off)
        }),
        None => {
            let home_points = simulated_points(rng);
            [home_points, simulated_points(rng)]
        }
    };
    add_discipline(competition, home, points[0]);
    add_discipline(competition, away, points[1]);
    let id = competition.comp_id();
    host.result(id, home_word, away_word, score);
    if let Some(manager) = host.prized_club() {
        let me = if home_word == manager {
            Some((home, score.home, score.away))
        } else if away_word == manager {
            Some((away, score.away, score.home))
        } else {
            None
        };
        if let Some((row, scored, conceded)) = me {
            let words = words(competition, teams)?;
            host.career_result(CareerResult {
                competition: id,
                row,
                line: competition.row(row).line,
                won: scored > conceded,
                drawn: scored == conceded,
                teams: &words,
            });
        }
    }
    Ok(())
}

/// The name of `identity` as a C string's bytes, up to its first 0.
fn name(teams: &impl TableTeams, identity: i32) -> Result<Vec<u8>, PhaseError> {
    let mut name = teams
        .name(identity)
        .ok_or(PhaseError::UnknownTeam(identity))?;
    if let Some(end) = name.iter().position(|&byte| byte == 0) {
        name.truncate(end);
    }
    Ok(name)
}

/// The table's order of `competition`'s rows, best first (upstream `rank_rows`): each row's
/// line, its away figures and discipline, its coefficient (else its row's place from 255), its
/// name's rank among the 36, over the league phase's matches.
fn ranked(
    competition: &RunningCompetition,
    format: Format,
    teams: &impl TableTeams,
    progress: Progress,
) -> Result<[u8; CLUBS], PhaseError> {
    let names = (0..CLUBS)
        .map(|row| name(teams, competition.row(row).team))
        .collect::<Result<Vec<_>, _>>()?;
    let mut rows = [PhaseRow::default(); CLUBS];
    for (index, figures) in rows.iter_mut().enumerate() {
        let line = competition.row(index).line;
        let team = row_word(competition, teams, index)?;
        let place = u32::try_from(index).expect("36 rows");
        *figures = PhaseRow {
            points: line.points,
            goals_for: line.goals_for,
            goals_against: line.goals_against,
            wins: line.won,
            away_goals: competition.phase_away_goals(index),
            away_wins: competition.phase_away_wins(index),
            discipline: competition.phase_discipline(index),
            name_rank: u8::try_from(names.iter().filter(|other| *other < &names[index]).count())
                .expect("36 rows"),
            coefficient: teams
                .coefficient(team)
                .unwrap_or(u32::from(u8::MAX) - place),
        };
    }
    Ok(rank(&rows, &calendar(competition, format)?, progress))
}

/// The league phase's table (upstream `LeaguePhase_Sort`, the Mod's `lp_sort`): one table of 36
/// over both groups, its places 1-18 in the first group's entries, 19-36 in the second's; the
/// full criteria once the phase is over (its counter of matches left at 0). Whether
/// `competition` plays a league phase of `contests` (else the engine's own sort).
///
/// # Errors
///
/// [`PhaseError`] when a club's record is unknown in `teams`, or the matches hold a row past
/// the 36.
pub fn sort(
    competition: &mut RunningCompetition,
    contests: &PhaseContests,
    teams: &impl TableTeams,
) -> Result<bool, PhaseError> {
    let Some(format) = active(contests, competition) else {
        return Ok(false);
    };
    let progress = if competition.min_substitutes() == 0 {
        Progress::Finished
    } else {
        Progress::Running
    };
    let order = ranked(competition, format, teams, progress)?;
    for (place, &row) in order.iter().enumerate() {
        competition.set_team_entry_offset(place, u16::from(row) * ROW_BYTES);
    }
    Ok(true)
}

/// The league phase's final table at its stage's end (upstream `LeaguePhase_GroupsEnd` before
/// the bracket): its rows best first, told to `host` with its team words and points; none
/// unless `competition` plays a league phase of `contests`.
///
/// # Errors
///
/// [`PhaseError`] when a club's record is unknown in `teams`, or the matches hold a row past
/// the 36.
pub fn final_table(
    competition: &RunningCompetition,
    contests: &PhaseContests,
    teams: &impl TableTeams,
    host: &mut dyn PhaseHost,
) -> Result<Option<[u8; CLUBS]>, PhaseError> {
    let Some(format) = active(contests, competition) else {
        return Ok(None);
    };
    let order = ranked(competition, format, teams, Progress::Finished)?;
    let mut words = [0; CLUBS];
    for (word, &row) in words.iter_mut().zip(&order) {
        *word = row_word(competition, teams, usize::from(row))?;
    }
    let points = order.map(|row| competition.row(usize::from(row)).line.points);
    host.phase_ended(competition.comp_id(), &words, &points);
    Ok(Some(order))
}

/// The contest list after the league phase's stage end (upstream `LeaguePhase_GroupsEnd` after
/// the bracket, the Mod's `lp_gend`): its first 16 the knockout play-offs' ties, unseeded
/// first, then the round of 16's 8 seeded clubs, then places 25-36 (out), from `final_table`'s
/// rows; then the draws from `rng`: which seeded club meets which, which half each seeded pair
/// goes in.
pub(crate) fn seed_knockouts(
    state: &mut TournamentState,
    final_table: &[u8; CLUBS],
    rng: &mut Rng,
) {
    for (place, &at) in PLAYOFF_TIES.iter().enumerate() {
        state.set_team_index(place, final_table[at]);
    }
    for (tie, &at) in ROUND_OF_16_SEEDS.iter().enumerate() {
        state.set_team_index(PLAY_OFF_PLACES + tie, final_table[at]);
    }
    for (place, &row) in final_table.iter().enumerate().skip(SEEDED_PLACES) {
        state.set_team_index(place, row);
    }
    let swap = |state: &mut TournamentState, a: usize, b: usize| {
        let held = state.team_index(a);
        state.set_team_index(a, state.team_index(b));
        state.set_team_index(b, held);
    };
    for pair in 0..DRAWN_PAIRS {
        if rng.rand2() & 1 != 0 {
            swap(state, 2 * pair + 1, 2 * pair + 1 + TIE_PAIR_GAP);
        }
        if rng.rand2() & 1 != 0 {
            swap(
                state,
                PLAY_OFF_PLACES + pair,
                PLAY_OFF_PLACES + DRAWN_PAIRS + pair,
            );
        }
    }
}

/// Whether the tournament of `state` is a league-phase contest of `contests`: one of theirs,
/// its first stage 2 groups of 18.
fn of_league_phase(state: &TournamentState, contests: &PhaseContests) -> bool {
    contests.format(state.comp_id()).is_some()
        && state.slot_groups(0) == STAGE_GROUPS
        && state.slot_teams_per_group(0) == GROUP_CLUBS
}

/// Whether the club of place `place` in `state`'s order is a seed awaiting the round of 16 of
/// a league-phase contest of `contests`, whose play-offs are played (upstream
/// `LeaguePhase_SeedAwaitingR16`): still in the cup, though past the 16 clubs that play.
#[must_use]
pub fn awaits_round_of_16(state: &TournamentState, contests: &PhaseContests, place: u16) -> bool {
    of_league_phase(state, contests)
        && state.round_complete() == PLAY_OFF_STAGE
        && (PLAY_OFF_PLACES..SEEDED_PLACES).contains(&usize::from(place))
}

/// A knockout stage after a league phase drawn (upstream `LeaguePhase_KnockoutDraw`, the Mod's
/// `lp_draw`): the stage keeps its order (no shuffle); the round of 16 its play-off winners
/// against the seeds, the play-off's losers taking the seeds' places (the list stays the 36
/// once each); its clubs told to `host`. Whether the tournament of `state` is a league-phase
/// contest of `contests` past its first stage of 2 groups of 18 (else the engine's draw).
pub fn knockout_drawn(
    state: &mut TournamentState,
    contests: &PhaseContests,
    teams_count: u16,
    host: &mut dyn PhaseHost,
) -> bool {
    let id = state.comp_id();
    if !of_league_phase(state, contests) || state.round_complete() == 0 {
        return false;
    }
    if teams_count == ROUND_OF_16 && state.round_complete() == ROUND_OF_16_STAGE {
        let listed: Vec<u8> = (0..SEEDED_PLACES)
            .map(|place| state.team_index(place))
            .collect();
        for tie in 0..PLAYOFF_WINNERS {
            state.set_team_index(2 * tie, listed[tie]);
            state.set_team_index(2 * tie + 1, listed[PLAY_OFF_PLACES + tie]);
            state.set_team_index(PLAY_OFF_PLACES + tie, listed[PLAYOFF_WINNERS + tie]);
        }
    }
    let count = usize::from(teams_count).min(DRAWN_TEAMS);
    let words: Vec<u16> = (0..count)
        .map(|place| u16::from_be_bytes(state.team(usize::from(state.team_index(place)))))
        .collect();
    host.knockout_drawn(id, state.round_complete(), &words);
    true
}

/// A host for the tests: no coefficients, prizes or records, each team file its own country,
/// the first season.
#[cfg(test)]
pub(crate) mod testing {
    use super::{CLUBS, Cards, CareerResult, ContestHost, PhaseError, PhaseHost, Score, SplitDays};

    /// The quiet world around a league phase.
    #[derive(Debug, Default)]
    pub(crate) struct Quiet;

    impl PhaseHost for Quiet {
        fn file_country(&self, file: u8) -> u8 {
            file
        }

        fn season(&self) -> u8 {
            0
        }

        fn pot_key(&mut self, _competition: u8, _team: u16, value: u32) -> u32 {
            value
        }

        fn stage_started(&mut self, _competition: u8, _teams: &[u16; CLUBS]) {}

        fn played_cards(&mut self, _home: u16, _away: u16) -> Option<[Cards; 2]> {
            None
        }

        fn result(&mut self, _competition: u8, _home: u16, _away: u16, _score: Score) {}

        fn prized_club(&self) -> Option<u16> {
            None
        }

        fn career_result(&mut self, _result: CareerResult<'_>) {}

        fn phase_ended(&mut self, _competition: u8, _order: &[u16; CLUBS], _points: &[u16; CLUBS]) {
        }

        fn knockout_drawn(&mut self, _competition: u8, _stage: i16, _teams: &[u16]) {}

        fn state_contest(&mut self) -> Option<ContestHost<'_>> {
            None
        }
    }

    /// The quiet world around a league phase that keeps the split's days it is told.
    #[derive(Debug, Default)]
    pub(crate) struct Told(pub(crate) Vec<SplitDays>);

    impl PhaseHost for Told {
        fn file_country(&self, file: u8) -> u8 {
            Quiet.file_country(file)
        }

        fn season(&self) -> u8 {
            Quiet.season()
        }

        fn pot_key(&mut self, competition: u8, team: u16, value: u32) -> u32 {
            Quiet.pot_key(competition, team, value)
        }

        fn stage_started(&mut self, _competition: u8, _teams: &[u16; CLUBS]) {}

        fn played_cards(&mut self, home: u16, away: u16) -> Option<[Cards; 2]> {
            Quiet.played_cards(home, away)
        }

        fn result(&mut self, _competition: u8, _home: u16, _away: u16, _score: Score) {}

        fn prized_club(&self) -> Option<u16> {
            Quiet.prized_club()
        }

        fn career_result(&mut self, _result: CareerResult<'_>) {}

        fn phase_ended(&mut self, _competition: u8, _order: &[u16; CLUBS], _points: &[u16; CLUBS]) {
        }

        fn knockout_drawn(&mut self, _competition: u8, _stage: i16, _teams: &[u16]) {}

        fn state_contest(&mut self) -> Option<ContestHost<'_>> {
            None
        }

        fn split_days(&mut self, days: &SplitDays) -> Result<(), PhaseError> {
            self.0.push(days.clone());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_rng::Rng;

    use super::testing::Quiet;
    use super::*;
    use crate::league_phase::DAY_MATCHES;
    use crate::running::StandingsRow;
    use crate::table::TeamNumbers;

    /// The Champions League's id here, and the Conference League's.
    const FOUR: u8 = 0;

    /// See [`FOUR`].
    const SIX: u8 = 2;

    /// Both contests.
    fn contests() -> PhaseContests {
        PhaseContests::new(vec![(FOUR, Format::FourPots), (SIX, Format::SixPots)])
    }

    /// Club `n` (identity `n`): named `n`, its word its country (`n % 9 + 1`) and its ordinal,
    /// its squad priced `n`.
    struct Clubs;

    impl TableTeams for Clubs {
        fn name(&self, identity: i32) -> Option<Vec<u8>> {
            Some(format!("{identity:02}").into_bytes())
        }

        fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
            let ordinal = u8::try_from(identity).ok()?;
            Some(TeamNumbers {
                word: u16::from_be_bytes([ordinal % 9 + 1, ordinal]),
                global: u16::from(ordinal),
            })
        }

        fn prices(&self, identity: i32) -> Option<crate::value::Prices> {
            u8::try_from(identity).ok().map(|price| [price; 16])
        }
    }

    /// A league phase of competition `id` under way: 2 groups of 18, rows 0-35 the clubs of
    /// identity 0-35 in the contest's order.
    fn phase(id: u8) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_comp_id(id);
        competition.set_match_pairs_per_round(2);
        competition.set_total_matches_in_round(18);
        competition.set_num_teams(36);
        for row in 0..CLUBS {
            competition.set_row(
                row,
                StandingsRow {
                    team: i32::try_from(row).expect("36"),
                    line: Line::default(),
                },
            );
            competition.set_shuffle_and_pad(row, u8::try_from(row).expect("36"));
        }
        competition
    }

    /// A recording host: the quiet one's answers, the results and the ends kept.
    #[derive(Default)]
    struct Recording {
        /// The clubs drawn.
        started: Option<Vec<u16>>,
        /// The results told.
        results: Vec<(u16, u16, Score)>,
        /// The career club's results.
        prized: Vec<(usize, bool, bool)>,
        /// The final table told.
        ended: Option<(Vec<u16>, Vec<u16>)>,
        /// The knockout stages drawn.
        drawn: Vec<(i16, Vec<u16>)>,
        /// The career club, prizes paid.
        manager: Option<u16>,
        /// The played match's cards.
        cards: Option<[Cards; 2]>,
    }

    impl PhaseHost for Recording {
        fn file_country(&self, file: u8) -> u8 {
            file
        }

        fn season(&self) -> u8 {
            3
        }

        fn pot_key(&mut self, _competition: u8, _team: u16, value: u32) -> u32 {
            value
        }

        fn stage_started(&mut self, _competition: u8, teams: &[u16; CLUBS]) {
            self.started = Some(teams.to_vec());
        }

        fn played_cards(&mut self, _home: u16, _away: u16) -> Option<[Cards; 2]> {
            self.cards.take()
        }

        fn result(&mut self, _competition: u8, home: u16, away: u16, score: Score) {
            self.results.push((home, away, score));
        }

        fn prized_club(&self) -> Option<u16> {
            self.manager
        }

        fn career_result(&mut self, result: CareerResult<'_>) {
            self.prized.push((result.row, result.won, result.drawn));
        }

        fn phase_ended(&mut self, _competition: u8, order: &[u16; CLUBS], points: &[u16; CLUBS]) {
            self.ended = Some((order.to_vec(), points.to_vec()));
        }

        fn knockout_drawn(&mut self, _competition: u8, stage: i16, teams: &[u16]) {
            self.drawn.push((stage, teams.to_vec()));
        }

        fn state_contest(&mut self) -> Option<ContestHost<'_>> {
            None
        }
    }

    #[test]
    fn a_league_phase_shows_in_its_stage_of_two_groups_of_eighteen() {
        let contests = contests();
        assert!(showing(&contests, &phase(FOUR)));
        let mut other = phase(FOUR);
        other.set_total_matches_in_round(16);
        assert!(!showing(&contests, &other), "another stage");
        assert!(
            !showing(&PhaseContests::none(), &phase(FOUR)),
            "no league phase"
        );
    }

    #[test]
    fn a_league_phase_s_stage_counts_its_own_matchdays() {
        let contests = contests();
        assert_eq!(stage_days(&contests, FOUR, 2, 18), Some(8));
        assert_eq!(stage_days(&contests, SIX, 2, 18), Some(6));
        assert_eq!(stage_days(&contests, FOUR, 4, 9), None, "another shape");
        assert_eq!(stage_days(&contests, 1, 2, 18), None, "no league phase");
        assert_eq!(stage_days(&PhaseContests::none(), FOUR, 2, 18), None);
    }

    #[test]
    fn a_league_phase_starts_with_its_counters_cleared_figures_and_draw() {
        for (id, format) in [(FOUR, Format::FourPots), (SIX, Format::SixPots)] {
            let mut competition = phase(id);
            competition.set_phase_away_goals(3, 5);
            competition.set_phase_discipline(35, 9);
            let mut host = Recording::default();
            stage_start(&mut competition, &contests(), &Clubs, &mut host).expect("started");
            let matches = format.matches();
            assert_eq!(
                (
                    usize::from(competition.total_matches_per_section()),
                    usize::from(competition.total_matches_per_section_live()),
                    usize::from(competition.league_total_matches())
                ),
                (matches / 2, matches / 2, format.matchdays())
            );
            assert_eq!(
                (
                    competition.phase_away_goals(3),
                    competition.phase_discipline(35)
                ),
                (0, 0)
            );
            // Every club once a matchday, its matches the format's.
            let calendar = calendar(&competition, format).expect("rows of the 36");
            for day in calendar.matches().chunks(DAY_MATCHES) {
                let mut seen = [0; CLUBS];
                for &club in day.iter().flatten() {
                    seen[usize::from(club)] += 1;
                }
                assert_eq!(seen, [1; CLUBS]);
            }
            let words: Vec<u16> = (0..36)
                .map(|club| Clubs.numbers(club).expect("numbered").word)
                .collect();
            assert_eq!(host.started, Some(words));
        }
        // No league phase: nothing.
        let mut other = phase(1);
        other.set_phase_away_goals(3, 5);
        stage_start(&mut other, &contests(), &Clubs, &mut Quiet).expect("none");
        assert_eq!(other.phase_away_goals(3), 5);
        let mut unknown = phase(FOUR);
        unknown.set_row(
            7,
            StandingsRow {
                team: -1,
                line: Line::default(),
            },
        );
        assert_eq!(
            stage_start(&mut unknown, &contests(), &Clubs, &mut Quiet),
            Err(PhaseError::UnknownTeam(-1))
        );
    }

    #[test]
    fn the_draw_pairs_the_matches_by_the_progress() {
        let mut competition = phase(SIX);
        competition.set_phase_calendar(2 * 5, 7);
        competition.set_phase_calendar(2 * 5 + 1, 30);
        competition.set_section_matches_progress(2);
        competition.set_sub_round_counter(1);
        assert_eq!(pair(&competition, &contests()), Ok(Some((7, 30))));
        // Past its 108 matches: the engine's own fixture.
        competition.set_section_matches_progress(54);
        competition.set_sub_round_counter(0);
        assert_eq!(pair(&competition, &contests()), Ok(None));
        competition.set_section_matches_progress(0);
        competition.set_sub_round_counter(-1);
        assert_eq!(
            pair(&competition, &contests()),
            Err(PhaseError::MatchBeforeCalendar(-1))
        );
        assert_eq!(pair(&phase(1), &contests()), Ok(None));
    }

    #[test]
    fn a_league_phase_is_all_played_past_its_draw_s_matches() {
        let mut competition = phase(SIX);
        competition.set_section_matches_progress(53);
        competition.set_sub_round_counter(1);
        assert!(!all_played(&competition, &contests()), "the 108th to play");
        competition.set_sub_round_counter(2);
        assert!(all_played(&competition, &contests()), "108 played");
        let mut four = phase(FOUR);
        four.set_section_matches_progress(54);
        assert!(!all_played(&four, &contests()), "144 for four pots");
        four.set_section_matches_progress(72);
        assert!(all_played(&four, &contests()));
        four.set_sub_round_counter(-1);
        four.set_section_matches_progress(0);
        assert!(!all_played(&four, &contests()), "before its first");
        let mut other = phase(1);
        other.set_section_matches_progress(72);
        assert!(!all_played(&other, &contests()), "no league phase");
    }

    #[test]
    fn a_result_counts_the_away_side_s_figures_and_both_sides_cards() {
        let mut competition = phase(FOUR);
        competition.set_phase_away_goals(4, 254);
        let mut rng = Rng::default();
        let score = Score { home: 1, away: 3 };
        let mut host = Recording {
            cards: Some([
                Cards {
                    bookings: 2,
                    sendings_off: 1,
                },
                Cards {
                    bookings: 1,
                    sendings_off: 0,
                },
            ]),
            ..Recording::default()
        };
        after_result(
            &mut competition,
            &contests(),
            (2, 4),
            score,
            (&Clubs, &mut host),
            &mut rng,
        )
        .expect("recorded");
        assert_eq!(competition.phase_away_goals(4), 1, "a byte, wrapping");
        assert_eq!(competition.phase_away_wins(4), 1);
        assert_eq!(
            (
                competition.phase_discipline(2),
                competition.phase_discipline(4)
            ),
            (5, 1),
            "the played match's cards"
        );
        let word = |identity: i32| Clubs.numbers(identity).expect("numbered").word;
        assert_eq!(host.results, [(word(2), word(4), score)]);
        assert!(host.prized.is_empty(), "no prizes");
        // Simulated: the generator's draws, capped at a byte.
        competition.set_phase_discipline(2, 255);
        host.manager = Some(word(4));
        let before = rng.clone();
        after_result(
            &mut competition,
            &contests(),
            (2, 4),
            Score { home: 2, away: 2 },
            (&Clubs, &mut host),
            &mut rng,
        )
        .expect("recorded");
        assert_ne!(rng, before, "the cards drawn");
        assert_eq!(competition.phase_discipline(2), 255);
        assert_eq!(competition.phase_away_wins(4), 1, "a draw away");
        assert_eq!(host.prized, [(4, false, true)]);
        // No league phase, or an away row past the 36: nothing.
        let mut other = phase(1);
        after_result(
            &mut other,
            &contests(),
            (2, 4),
            score,
            (&Clubs, &mut host),
            &mut rng,
        )
        .expect("none");
        assert_eq!(other.phase_away_goals(4), 0);
        after_result(
            &mut competition,
            &contests(),
            (2, 40),
            score,
            (&Clubs, &mut host),
            &mut rng,
        )
        .expect("none");
    }

    #[test]
    fn the_table_is_one_of_36_by_its_own_criteria() {
        let mut competition = phase(FOUR);
        let mut leader = competition.row(30);
        leader.line.points = 3;
        competition.set_row(30, leader);
        competition.set_min_substitutes(1);
        assert_eq!(sort(&mut competition, &contests(), &Clubs), Ok(true));
        assert_eq!(competition.team_entry_offset(0), 30 * ROW_BYTES);
        // While it runs the rest by name: "00" first.
        assert_eq!(competition.team_entry_offset(1), 0);
        assert_eq!(sort(&mut phase(1), &contests(), &Clubs), Ok(false));
    }

    #[test]
    fn the_final_table_is_told_and_seeds_the_knockouts() {
        let mut competition = phase(FOUR);
        for row in 0..CLUBS {
            let mut standing = competition.row(row);
            standing.line.points = u16::try_from(100 - row).expect("points");
            competition.set_row(row, standing);
        }
        let mut host = Recording::default();
        let order = final_table(&competition, &contests(), &Clubs, &mut host)
            .expect("ranked")
            .expect("a league phase");
        let expected: Vec<u8> = (0..36).collect();
        assert_eq!(order.to_vec(), expected);
        let (words, points) = host.ended.take().expect("told");
        assert_eq!(points[0], 100);
        assert_eq!(words[35], Clubs.numbers(35).expect("numbered").word);
        assert_eq!(
            final_table(&phase(1), &contests(), &Clubs, &mut host),
            Ok(None)
        );
        let mut state = TournamentState::default();
        seed_knockouts(&mut state, &order, &mut Rng::default());
        // The even places of the play-off ties are never swapped; nor are places 25-36.
        for (place, &at) in PLAYOFF_TIES.iter().enumerate().step_by(2) {
            assert_eq!(usize::from(state.team_index(place)), at);
        }
        for place in SEEDED_PLACES..CLUBS {
            assert_eq!(usize::from(state.team_index(place)), place);
        }
        let mut seeds: Vec<u8> = (PLAY_OFF_PLACES..SEEDED_PLACES)
            .map(|place| state.team_index(place))
            .collect();
        seeds.sort_unstable();
        assert_eq!(seeds, (0..8).collect::<Vec<u8>>(), "the top 8 seeded");
    }

    #[test]
    fn a_knockout_after_the_league_phase_keeps_its_order() {
        let mut state = TournamentState::default();
        state.set_comp_id(FOUR);
        state.set_slot_groups(0, 2);
        state.set_slot_teams_per_group(0, 18);
        for place in 0..CLUBS {
            let index = u8::try_from(place).expect("36");
            state.set_team_index(place, index);
            state.set_team(place, [1, index]);
        }
        let mut host = Recording::default();
        assert!(
            !knockout_drawn(&mut state, &contests(), 16, &mut host),
            "its first stage"
        );
        state.set_round_complete(1);
        assert!(knockout_drawn(&mut state, &contests(), 16, &mut host));
        assert_eq!(state.team_index(1), 1, "the play-offs keep their order");
        state.set_round_complete(2);
        assert!(knockout_drawn(&mut state, &contests(), 16, &mut host));
        // Tie k: the play-off winner k against the seed k; the losers in the seeds' places.
        let order: Vec<u8> = (0..24).map(|place| state.team_index(place)).collect();
        assert_eq!(&order[..4], &[0, 16, 1, 17]);
        assert_eq!(&order[16..18], &[8, 9]);
        assert_eq!(host.drawn.len(), 2);
        assert_eq!(host.drawn[1].0, 2);
        assert_eq!(host.drawn[1].1[1], u16::from_be_bytes([1, 16]));
        state.set_comp_id(5);
        assert!(
            !knockout_drawn(&mut state, &contests(), 16, &mut host),
            "no league phase"
        );
    }
}
