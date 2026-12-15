//! The career club's state contest in the engine (upstream src/states.c's S2 hooks: `playing`,
//! `States_StageDays`, `calendar_on`, `States_StageStart`, `States_Pair`, `States_GroupsEnd`,
//! `rank0`, `States_KnockoutStart`, `States_KnockoutEnd`; the SWOS 96/97 Mod's lp36.FIXTURES,
//! st_rec, st_ko and st_kend). While the contest is the tournament under way: its first stage
//! is played on its fixed calendar, in the rows a league phase keeps its matches in; its group
//! stage's merit order is kept, and its first stage's final order is the season end's played
//! ranking; each knockout stage is its fixed draw over that order (a stage after one with byes
//! over its ties' winners and its byes), the better placed of the first stage at home when the
//! draw says so.

use openswos_competitions_json_resource::CompetitionType;
use openswos_world_rules_resource::{
    ContestCalendar, ContestDraw, DrawKind, StateContest, StateCountry,
};
use thiserror::Error;

use super::CLUBS;
use super::contest::entry_team;
use super::{StatesState, mod_word};
use crate::running::RunningCompetition;
use crate::tournament::TournamentState;

/// The group stage's merit order's rows kept (`s_merit[64]`).
pub const MERIT: usize = 64;

/// The round's list, then its ties' winners (`s_sb[48]`).
pub const ROUND_LIST: usize = 48;

/// Where the ties' winners start in the round's list (`s_sb + 16`).
const WINNERS: usize = 16;

/// The ties whose winners are kept at most (`k < 16`).
const TIES: usize = 16;

/// The round's list a labels draw clears (`i < 32`).
const CLEARED: usize = 32;

/// A list's place of no club.
const NONE: u8 = 0xFF;

/// The played ranking's bytes before its clubs' words: its key, its clubs, a zero.
const RANKING_HEADER: usize = 4;

/// The played ranking's byte of its clubs.
const RANKING_CLUBS: usize = 2;

/// The contest's knockout lists (upstream src/states.c's `s_merit`, `s_meritN`, `s_sb`): a
/// session's, never saved. Its default is a new session's (`States_Reset` clears the round's
/// list; the merit order, never cleared, is a fresh process's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestLists {
    /// The group stage's merit order: its rows, best first (`s_merit`).
    pub merit: [u8; MERIT],
    /// The rows it holds, its stage's teams (`s_meritN`).
    pub merit_count: u8,
    /// The round's list as drawn, then from the 16th its ties' winners (`s_sb`; 255 none).
    pub round: [u8; ROUND_LIST],
}

impl Default for ContestLists {
    fn default() -> Self {
        Self {
            merit: [0; MERIT],
            merit_count: 0,
            round: [NONE; ROUND_LIST],
        }
    }
}

/// The world around the career club's state contest (upstream `career_states`, `playing`).
#[derive(Debug, Clone, Copy)]
pub struct ContestWorld<'a> {
    /// The world's state contests' competition id (`COMPID_stateContest`).
    pub comp_id: u8,
    /// The career club's country's state championships: none for a national coach, or a
    /// country of none.
    pub states: Option<&'a StateCountry>,
    /// The id of the tournament under way (`_diyFileBufferCopy.header.field_2E`).
    pub tournament: u8,
}

/// The career's state contest as the engine's host lends it (upstream src/states.c's globals
/// and `career_states`).
#[derive(Debug)]
pub struct ContestHost<'a> {
    /// The world's state contests' competition id (`COMPID_stateContest`).
    pub comp_id: u8,
    /// The career club's country's state championships: none for a national coach, or a
    /// country of none.
    pub states: Option<&'a StateCountry>,
    /// The career's states.
    pub career: &'a mut StatesState,
}

impl<'a> ContestHost<'a> {
    /// The world around the contest while the tournament of id `tournament` is under way.
    #[must_use]
    pub fn world(&self, tournament: u8) -> ContestWorld<'a> {
        ContestWorld {
            comp_id: self.comp_id,
            states: self.states,
            tournament,
        }
    }
}

/// Why the contest's calendar cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ContestError {
    /// A match before the calendar's first (upstream reads before its rows).
    #[error("match {0} is before the state contest's calendar")]
    MatchBeforeCalendar(i32),
    /// A row of the first stage's order past the contest's clubs (upstream reads past its list).
    #[error("row {0} is past the state contest's clubs")]
    RowPastClubs(u8),
}

/// The contest the career club plays, the tournament under way.
#[derive(Debug, Clone, Copy)]
struct Played<'a> {
    /// Its country's state championships.
    states: &'a StateCountry,
    /// Its state.
    state: usize,
    /// Its state's key.
    key: u16,
    /// The contest.
    contest: &'a StateContest,
}

impl StatesState {
    /// The contest the career club plays while it is the tournament under way (`playing`).
    fn playing<'a>(&self, world: &ContestWorld<'a>) -> Option<Played<'a>> {
        let states = world.states?;
        let index = usize::from(self.played?);
        let state = states.states.get(index)?;
        (world.tournament == world.comp_id).then_some(Played {
            states,
            state: index,
            key: state.key,
            contest: &state.contest,
        })
    }

    /// The matchdays of a stage of `groups` groups of `per_group` (`States_StageDays`): the
    /// contest's first stage's on its calendar while it is the tournament under way, none for
    /// another stage (the game's own count).
    #[must_use]
    pub fn stage_days(&self, world: &ContestWorld<'_>, groups: u16, per_group: u16) -> Option<u16> {
        let played = self.playing(world)?;
        let calendar = played.contest.calendar.as_ref()?;
        let first = played.contest.stages.first()?;
        (groups == u16::from(first.groups) && per_group == u16::from(first.clubs))
            .then_some(u16::from(calendar.days))
            .filter(|&days| days != 0)
    }

    /// Its first stage's start (`States_StageStart`), after the stage is loaded: the counters
    /// of its calendar's matches and days, each match written in the league phase's rows (a
    /// list index read as its row through `shuffle_and_pad`). Nothing unless the contest is
    /// the tournament under way and `competition` its first stage.
    pub fn stage_start(&self, world: &ContestWorld<'_>, competition: &mut RunningCompetition) {
        let Some((calendar, groups)) = self
            .playing(world)
            .and_then(|played| calendar_on(played.contest, competition))
        else {
            return;
        };
        let matches = u16::try_from(calendar.matches.len()).expect("a world's 144 matches at most");
        competition.set_total_matches_per_section(matches / groups);
        competition.set_total_matches_per_section_live(matches / groups);
        competition.set_league_total_matches(u16::from(calendar.days));
        for (index, &[home, away]) in calendar.matches.iter().enumerate() {
            let home_row = competition.shuffle_and_pad(usize::from(home));
            let away_row = competition.shuffle_and_pad(usize::from(away));
            competition.set_phase_calendar(2 * index, home_row);
            competition.set_phase_calendar(2 * index + 1, away_row);
        }
    }

    /// The current match's rows, home then away (`States_Pair`): its calendar's, by the
    /// section's progress (a pair step a match of each group); none unless the contest is the
    /// tournament under way and `competition` its first stage, or once its calendar is played.
    ///
    /// # Errors
    ///
    /// [`ContestError::MatchBeforeCalendar`] when the progress counts before its first match.
    pub fn pair(
        &self,
        world: &ContestWorld<'_>,
        competition: &RunningCompetition,
    ) -> Result<Option<(usize, usize)>, ContestError> {
        let Some((calendar, groups)) = self
            .playing(world)
            .and_then(|played| calendar_on(played.contest, competition))
        else {
            return Ok(None);
        };
        let index = i32::from(groups) * i32::from(competition.section_matches_progress())
            + i32::from(competition.sub_round_counter());
        let Ok(at) = usize::try_from(index) else {
            return Err(ContestError::MatchBeforeCalendar(index));
        };
        if at >= calendar.matches.len() {
            return Ok(None);
        }
        Ok(Some((
            usize::from(competition.phase_calendar(2 * at)),
            usize::from(competition.phase_calendar(2 * at + 1)),
        )))
    }

    /// A group stage's end (`States_GroupsEnd`, after the game's merit order): `order`'s
    /// (the tournament's team order: its qualifiers best first) kept for the knockouts' draws;
    /// the first stage's (`competition` of the contest's clubs) the played ranking, its key,
    /// its clubs and their words as the tables have them. Nothing unless the contest is the
    /// tournament under way.
    ///
    /// # Errors
    ///
    /// [`ContestError::RowPastClubs`] when the first stage's order (a save's) holds a row past
    /// the contest's clubs: its merit order kept, the played ranking left.
    pub fn groups_end(
        &mut self,
        world: &ContestWorld<'_>,
        order: &TournamentState,
        competition: &RunningCompetition,
    ) -> Result<(), ContestError> {
        let Some(played) = self.playing(world) else {
            return Ok(());
        };
        let [count, _] = competition.num_teams().to_le_bytes();
        self.lists.merit_count = count;
        for (index, row) in self
            .lists
            .merit
            .iter_mut()
            .enumerate()
            .take(usize::from(count))
        {
            *row = order.team_index(index);
        }
        let clubs = played.contest.teams.len();
        if i16::try_from(clubs).ok() != Some(competition.num_teams()) {
            // A later group stage's: not the first's order.
            return Ok(());
        }
        let teams = self
            .lists
            .merit
            .iter()
            .take(clubs.min(CLUBS))
            .map(|&row| {
                entry_team(
                    played.states,
                    &self.pools.overrides,
                    played.state,
                    usize::from(row),
                )
                .ok_or(ContestError::RowPastClubs(row))
            })
            .collect::<Result<Vec<_>, _>>()?;
        // Faithful to the original: written over the last, its words past the clubs kept.
        let ranking = &mut self.played_ranking;
        ranking[..RANKING_CLUBS].copy_from_slice(&played.key.to_le_bytes());
        ranking[RANKING_CLUBS] = u8::try_from(clubs).expect("32 clubs at most");
        ranking[RANKING_CLUBS + 1] = 0;
        let (words, _) = ranking[RANKING_HEADER..].as_chunks_mut::<2>();
        for (word, team) in words.iter_mut().zip(teams) {
            *word = mod_word(played.states, team).to_le_bytes();
        }
        Ok(())
    }

    /// A knockout stage's start (`States_KnockoutStart`, after the game's draw): the first of
    /// the contest's fixed draws of `competition`'s teams written over the round's grid and
    /// kept as the round's list, its ties' winners none yet; of labels with byes, the ties
    /// alone played: their count, for the stage to set again once its bracket is made. Nothing
    /// unless the contest is the tournament under way and has a draw of as many, or the draw
    /// names a club not known (the game's draw then; of labels, the round's list cleared). A
    /// host's row past the contest's clubs (a save's) is of no place.
    pub fn knockout_start(
        &mut self,
        world: &ContestWorld<'_>,
        competition: &mut RunningCompetition,
    ) -> Option<i16> {
        let played = self.playing(world)?;
        let teams = competition.num_teams();
        let draw = played
            .contest
            .draws
            .iter()
            .find(|draw| i16::try_from(draw.codes.len()).ok() == Some(teams))?;
        let mut drawn = self.drawn(draw)?;
        if draw.host {
            self.host(played, draw, &mut drawn);
        }
        for (place, &row) in drawn.iter().enumerate() {
            competition.set_grid_pairing(place, row);
            self.lists.round[place] = row;
        }
        self.lists.round[WINNERS..WINNERS + TIES].fill(NONE);
        if let DrawKind::Labels(_) = draw.kind
            && draw.byes != 0
        {
            let played_ties = (codes(draw) - i32::from(draw.byes)) / 2;
            let played_ties = i16::try_from(played_ties).expect("a draw's 32 clubs at most");
            competition.set_match_pairs_per_round(played_ties);
            competition.set_total_matches_in_round(played_ties);
            return Some(played_ties);
        }
        None
    }

    /// The lists of a loaded career's contest again, its stage under way `competition`: a
    /// knockout stage's drawn round its grid's, its ties' winners none yet, as its start left
    /// them ([`StatesState::knockout_start`]). The original never saves them: a round drawn
    /// over the last one's winners and byes was the game's own draw after a load. Nothing
    /// unless the contest is the tournament under way and has a draw of as many teams.
    pub fn restore_lists(&mut self, world: &ContestWorld<'_>, competition: &RunningCompetition) {
        let teams = competition.num_teams();
        let drawn = self.playing(world).is_some_and(|played| {
            played
                .contest
                .draws
                .iter()
                .any(|draw| i16::try_from(draw.codes.len()).ok() == Some(teams))
        });
        if !drawn || competition.kind() != Some(CompetitionType::Cup) {
            return;
        }
        let teams = usize::try_from(teams).unwrap_or_default().min(WINNERS);
        for (place, row) in self.lists.round.iter_mut().enumerate().take(teams) {
            *row = competition.grid_pairing(place);
        }
        self.lists.round[WINNERS..WINNERS + TIES].fill(NONE);
    }

    /// The rows of `draw`, its codes read (none when one names a club not known): of pairs, a
    /// code below the byes a tie's winner, any other a bye of the round's list past them; of
    /// merit, merit positions; of labels (the round's list cleared first), the place-th row of
    /// a group (a row's group: the row over the draw's group size) in the merit order.
    fn drawn(&mut self, draw: &ContestDraw) -> Option<Vec<u8>> {
        let byes = usize::from(draw.byes);
        match draw.kind {
            DrawKind::Pairs => draw
                .codes
                .iter()
                .map(|&code| {
                    let code = usize::from(code);
                    let at = if code < byes {
                        WINNERS + code
                    } else {
                        code + byes
                    };
                    Some(self.lists.round[at]).filter(|&row| row != NONE)
                })
                .collect(),
            DrawKind::Merit => Some(
                draw.codes
                    .iter()
                    .map(|&code| self.lists.merit[usize::from(code)])
                    .collect(),
            ),
            DrawKind::Labels(groups) => {
                self.lists.round[..CLEARED].fill(NONE);
                let size = draw.size.max(1);
                let merit = &self.lists.merit[..usize::from(self.lists.merit_count).min(MERIT)];
                draw.codes
                    .iter()
                    .map(|&code| {
                        let (place, group) = (code / groups, code % groups);
                        merit
                            .iter()
                            .filter(|&&row| row / size == group)
                            .nth(usize::from(place))
                            .copied()
                    })
                    .collect()
            }
        }
    }

    /// Each tie of `drawn` hosted by the better placed of the first stage (a club of no place
    /// the worst): its first side, or of two legs its second. The ties of labels with byes
    /// alone.
    fn host(&self, played: Played<'_>, draw: &ContestDraw, drawn: &mut [u8]) {
        let sides = match draw.kind {
            DrawKind::Labels(_) => codes(draw) - i32::from(draw.byes),
            DrawKind::Pairs | DrawKind::Merit => codes(draw),
        };
        for tie in 0..usize::try_from(sides / 2).unwrap_or(0) {
            let first = self.rank(played, drawn[2 * tie]);
            let second = self.rank(played, drawn[2 * tie + 1]);
            let swapped = if draw.two_legs {
                second > first
            } else {
                second < first
            };
            if swapped {
                drawn.swap(2 * tie, 2 * tie + 1);
            }
        }
    }

    /// Row `row`'s place in the played ranking, 255 none (`rank0`): none for a row past the
    /// contest's clubs (a save's: upstream reads past its list).
    fn rank(&self, played: Played<'_>, row: u8) -> u8 {
        let Some(team) = entry_team(
            played.states,
            &self.pools.overrides,
            played.state,
            usize::from(row),
        ) else {
            return NONE;
        };
        let word = mod_word(played.states, team);
        let clubs = usize::from(self.played_ranking[RANKING_CLUBS]).min(CLUBS);
        let (words, _) = self.played_ranking[RANKING_HEADER..].as_chunks::<2>();
        words
            .iter()
            .take(clubs)
            .position(|&placed| u16::from_le_bytes(placed) == word)
            .map_or(NONE, |place| {
                u8::try_from(place).expect("16 places at most")
            })
    }

    /// A knockout stage's end (`States_KnockoutEnd`): each tie's winner of `competition`'s
    /// round (its grid's side its result's first bit names) kept for a stage after it, 16 at
    /// most. Nothing unless the contest is the tournament under way and drew the round.
    pub fn knockout_end(&mut self, world: &ContestWorld<'_>, competition: &RunningCompetition) {
        if self.playing(world).is_none() || self.lists.round[0] == NONE {
            return;
        }
        let ties = usize::try_from(competition.match_pairs_per_round()).unwrap_or(0);
        for tie in 0..ties.min(TIES) {
            let side = usize::from(competition.cup_round_result(tie) & 1);
            self.lists.round[WINNERS + tie] = competition.grid_pairing(2 * tie + side);
        }
    }
}

/// A fixed draw's clubs (`N`).
fn codes(draw: &ContestDraw) -> i32 {
    i32::try_from(draw.codes.len()).expect("32 clubs at most")
}

/// `contest`'s calendar and its first stage's groups (at least one) while `competition` is its
/// first stage (`calendar_on`: its groups, a group's teams and its teams the stage's).
fn calendar_on<'c>(
    contest: &'c StateContest,
    competition: &RunningCompetition,
) -> Option<(&'c ContestCalendar, u16)> {
    let calendar = contest.calendar.as_ref()?;
    let first = contest.stages.first()?;
    (competition.match_pairs_per_round() == i16::from(first.groups)
        && competition.total_matches_in_round() == i16::from(first.clubs)
        && i16::try_from(contest.teams.len()).ok() == Some(competition.num_teams()))
    .then_some((calendar, u16::from(first.groups.max(1))))
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{
        ContestStage, Relegation, State, StatePoolFile, StateSimulation,
    };

    use super::*;
    use crate::states::RANKING_BYTES;

    /// The test's country.
    const COUNTRY: u16 = 30;

    /// Its states' file.
    const FILE: u8 = 0xC8;

    /// Its first state-only club's slot.
    const FIRST: u8 = 100;

    /// The world's state contests' id.
    const CONTEST: u8 = 247;

    /// The state's key.
    const KEY: u16 = 0x162E;

    /// A club of the country, ours.
    fn club(ordinal: u16) -> u16 {
        COUNTRY << 8 | ordinal
    }

    /// A draw of `codes`.
    fn draw(kind: DrawKind, byes: u8, size: u8, codes: &[u8]) -> ContestDraw {
        ContestDraw {
            byes,
            kind,
            size,
            host: false,
            two_legs: false,
            codes: codes.to_vec(),
        }
    }

    /// One state: 4 clubs (the last state-only) in a group of 4 on a calendar of 3 days, then a
    /// semi-final (labels, the group's places 1-4 and 2-3) and a final (pairs: the semi-finals'
    /// winners).
    fn country() -> StateCountry {
        let teams = vec![club(1), club(2), club(3), club(u16::from(FIRST))];
        StateCountry {
            country: 30,
            states_file: FILE,
            first_state: FIRST,
            states: vec![State {
                key: KEY,
                contest: StateContest {
                    names: ["PAULISTA A1".to_owned(), "PAULISTA".to_owned()],
                    begin_month: 1,
                    end_month: 4,
                    win_points: 3,
                    meetings: 1,
                    stages: [[1, 4, 4], [0, 4, 2], [0, 2, 1]]
                        .iter()
                        .map(|&[groups, clubs, qualifiers]| ContestStage {
                            groups,
                            clubs,
                            qualifiers,
                            round: 0,
                        })
                        .collect(),
                    teams: teams.clone(),
                    calendar: Some(ContestCalendar {
                        days: 3,
                        matches: vec![[0, 1], [2, 3], [0, 2], [1, 3], [0, 3], [1, 2]],
                    }),
                    draws: vec![
                        draw(DrawKind::Labels(1), 0, 4, &[0, 3, 1, 2]),
                        draw(DrawKind::Pairs, 2, 0, &[0, 1]),
                    ],
                },
                simulation: StateSimulation {
                    groups: 1,
                    group_size: 4,
                    relegated: 0,
                    qualifiers: 0,
                    clubs: Vec::new(),
                    matches: Vec::new(),
                    relegation: Relegation::Bottom,
                    knockouts: Vec::new(),
                },
            }],
            pool_files: vec![StatePoolFile {
                runs: true,
                file: FILE,
                map_at: 0,
                map_len: 0,
                spares: Vec::new(),
                pools: Vec::new(),
            }],
        }
    }

    /// The contest as the tournament under way.
    fn world(states: &StateCountry) -> ContestWorld<'_> {
        ContestWorld {
            comp_id: CONTEST,
            states: Some(states),
            tournament: CONTEST,
        }
    }

    /// A career that plays the first state.
    fn career() -> StatesState {
        StatesState {
            played: Some(0),
            ..StatesState::default()
        }
    }

    /// A stage of `teams` in `groups` of `per_group`.
    fn stage(teams: i16, groups: i16, per_group: i16) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(teams);
        competition.set_match_pairs_per_round(groups);
        competition.set_total_matches_in_round(per_group);
        competition
    }

    /// A tournament whose team order is `order`.
    fn ordered(order: &[u8]) -> TournamentState {
        let mut state = TournamentState::default();
        for (index, &row) in order.iter().enumerate() {
            state.set_team_index(index, row);
        }
        state
    }

    #[test]
    fn the_contest_is_played_only_as_the_career_clubs_tournament_under_way() {
        let states = country();
        let career = career();
        assert_eq!(career.stage_days(&world(&states), 1, 4), Some(3));
        let other = ContestWorld {
            tournament: CONTEST - 1,
            ..world(&states)
        };
        assert_eq!(career.stage_days(&other, 1, 4), None);
        let national = ContestWorld {
            states: None,
            ..world(&states)
        };
        assert_eq!(career.stage_days(&national, 1, 4), None);
        for played in [None, Some(1)] {
            let career = StatesState {
                played,
                ..StatesState::default()
            };
            assert_eq!(career.stage_days(&world(&states), 1, 4), None);
        }
    }

    #[test]
    fn its_first_stage_counts_its_calendars_days() {
        let mut states = country();
        let career = career();
        assert_eq!(career.stage_days(&world(&states), 1, 5), None);
        assert_eq!(career.stage_days(&world(&states), 2, 4), None);
        states.states[0].contest.calendar = Some(ContestCalendar {
            days: 0,
            matches: Vec::new(),
        });
        assert_eq!(career.stage_days(&world(&states), 1, 4), None, "the game's");
        states.states[0].contest.calendar = None;
        assert_eq!(career.stage_days(&world(&states), 1, 4), None);
    }

    #[test]
    fn its_first_stage_is_played_on_its_calendar() {
        let states = country();
        let career = career();
        let mut competition = stage(4, 1, 4);
        for (position, row) in [3, 1, 0, 2].into_iter().enumerate() {
            competition.set_shuffle_and_pad(position, row);
        }
        career.stage_start(&world(&states), &mut competition);
        assert_eq!(competition.total_matches_per_section(), 6);
        assert_eq!(competition.total_matches_per_section_live(), 6);
        assert_eq!(competition.league_total_matches(), 3);
        let calendar: Vec<u8> = (0..12).map(|at| competition.phase_calendar(at)).collect();
        assert_eq!(calendar, [3, 1, 0, 2, 3, 0, 1, 2, 3, 2, 1, 0]);
        assert_eq!(career.pair(&world(&states), &competition), Ok(Some((3, 1))));
        competition.set_section_matches_progress(2);
        competition.set_sub_round_counter(1);
        assert_eq!(career.pair(&world(&states), &competition), Ok(Some((1, 2))));
        competition.set_section_matches_progress(6);
        competition.set_sub_round_counter(0);
        assert_eq!(
            career.pair(&world(&states), &competition),
            Ok(None),
            "played"
        );
        competition.set_section_matches_progress(0);
        competition.set_sub_round_counter(-1);
        assert_eq!(
            career.pair(&world(&states), &competition),
            Err(ContestError::MatchBeforeCalendar(-1))
        );
    }

    #[test]
    fn a_calendar_of_groups_counts_a_match_of_each_a_pair_step() {
        let mut states = country();
        states.states[0].contest.stages[0].groups = 2;
        states.states[0].contest.stages[0].clubs = 2;
        let career = career();
        let mut competition = stage(4, 2, 2);
        for position in 0..4 {
            competition.set_shuffle_and_pad(position, position.try_into().expect("4 rows"));
        }
        career.stage_start(&world(&states), &mut competition);
        assert_eq!(competition.total_matches_per_section(), 3);
        competition.set_section_matches_progress(1);
        competition.set_sub_round_counter(1);
        assert_eq!(career.pair(&world(&states), &competition), Ok(Some((1, 3))));
    }

    #[test]
    fn another_stage_keeps_the_games_own_calendar() {
        let states = country();
        let career = career();
        for mut competition in [stage(3, 1, 4), stage(4, 2, 4), stage(4, 1, 3)] {
            let before = competition.clone();
            career.stage_start(&world(&states), &mut competition);
            assert_eq!(competition, before);
            assert_eq!(career.pair(&world(&states), &competition), Ok(None));
        }
        let mut competition = stage(4, 1, 4);
        let before = competition.clone();
        StatesState::default().stage_start(&world(&states), &mut competition);
        assert_eq!(competition, before, "not played");
    }

    #[test]
    fn the_first_stages_end_keeps_its_merit_order_and_is_the_played_ranking() {
        let states = country();
        let mut career = career();
        // A spare (the states' file's 5th) in the second entry's place.
        career.pools.overrides[0][1] = u16::from(FILE) | 5 << 8;
        career.played_ranking[20] = 0xAA;
        career
            .groups_end(&world(&states), &ordered(&[2, 0, 3, 1]), &stage(4, 1, 4))
            .expect("ended");
        assert_eq!(career.lists.merit_count, 4);
        assert_eq!(career.lists.merit[..5], [2, 0, 3, 1, 0]);
        let mut ranking = [0; RANKING_BYTES];
        ranking[..4].copy_from_slice(&[0x2E, 0x16, 4, 0]);
        for (at, word) in [0x031E, 0x011E, 0x00C8, 0x05C8].into_iter().enumerate() {
            ranking[4 + 2 * at..6 + 2 * at].copy_from_slice(&u16::to_le_bytes(word));
        }
        ranking[20] = 0xAA;
        assert_eq!(
            career.played_ranking, ranking,
            "the words past its clubs kept"
        );
    }

    #[test]
    fn a_first_stage_s_row_past_the_contest_s_clubs_is_refused() {
        let states = country();
        let mut career = career();
        assert_eq!(
            career.groups_end(&world(&states), &ordered(&[2, 0, 9, 1]), &stage(4, 1, 4)),
            Err(ContestError::RowPastClubs(9))
        );
        assert_eq!(
            career.lists.merit[..4],
            [2, 0, 9, 1],
            "its merit order kept"
        );
        assert_eq!(
            career.played_ranking, [0; RANKING_BYTES],
            "the ranking left"
        );
        let played = career.playing(&world(&states)).expect("played");
        assert_eq!(
            career.rank(played, 9),
            NONE,
            "a row of no club has no place"
        );
    }

    #[test]
    fn a_later_group_stage_keeps_its_merit_order_only() {
        let states = country();
        let mut career = career();
        career
            .groups_end(&world(&states), &ordered(&[1, 0, 2]), &stage(3, 1, 3))
            .expect("ended");
        assert_eq!(career.lists.merit_count, 3);
        assert_eq!(career.lists.merit[..3], [1, 0, 2]);
        assert_eq!(career.played_ranking, [0; RANKING_BYTES]);
        let mut other = StatesState::default();
        other
            .groups_end(&world(&states), &ordered(&[1, 0, 2]), &stage(3, 1, 3))
            .expect("not played");
        assert_eq!(other.lists, ContestLists::default(), "not played");
    }

    #[test]
    fn a_labels_draw_takes_each_groups_places_in_the_merit_order() {
        let mut states = country();
        let mut career = career();
        career.lists.merit[..4].copy_from_slice(&[2, 0, 3, 1]);
        career.lists.merit_count = 4;
        career.lists.round[WINNERS] = 7;
        let mut competition = stage(4, 0, 0);
        assert_eq!(
            career.knockout_start(&world(&states), &mut competition),
            None,
            "every tie played"
        );
        let grid: Vec<u8> = (0..4).map(|at| competition.grid_pairing(at)).collect();
        assert_eq!(
            grid,
            [2, 1, 0, 3],
            "the 1st against the 4th, the 2nd the 3rd"
        );
        assert_eq!(career.lists.round[..4], [2, 1, 0, 3]);
        assert_eq!(career.lists.round[WINNERS..WINNERS + TIES], [NONE; TIES]);
        assert_eq!(competition.match_pairs_per_round(), 0, "no byes");
        // Two groups of two (a row's group: the row over 2), the 2nd of group 1 waiting.
        states.states[0].contest.draws = vec![draw(DrawKind::Labels(2), 2, 2, &[0, 1, 2, 3])];
        let mut competition = stage(4, 0, 0);
        assert_eq!(
            career.knockout_start(&world(&states), &mut competition),
            Some(1)
        );
        let grid: Vec<u8> = (0..4).map(|at| competition.grid_pairing(at)).collect();
        assert_eq!(grid, [0, 2, 1, 3]);
        assert_eq!(
            competition.match_pairs_per_round(),
            1,
            "the tie before the byes"
        );
        assert_eq!(competition.total_matches_in_round(), 1);
    }

    #[test]
    fn a_loaded_career_s_round_is_its_grid_s_its_winners_none_yet() {
        let states = country();
        let mut started = career();
        started.lists.merit[..4].copy_from_slice(&[2, 0, 3, 1]);
        started.lists.merit_count = 4;
        let mut competition = stage(4, 0, 0);
        started.knockout_start(&world(&states), &mut competition);
        competition.set_kind(CompetitionType::Cup);
        let mut loaded = career();
        loaded.restore_lists(&world(&states), &competition);
        assert_eq!(loaded.lists.round, started.lists.round);
        // Not a group stage's, not a round of no draw's, not another tournament's.
        let mut other = career();
        let before = other.clone();
        competition.set_kind(CompetitionType::League);
        other.restore_lists(&world(&states), &competition);
        competition.set_kind(CompetitionType::Cup);
        competition.set_num_teams(3);
        other.restore_lists(&world(&states), &competition);
        competition.set_num_teams(4);
        let elsewhere = ContestWorld {
            tournament: CONTEST - 1,
            ..world(&states)
        };
        other.restore_lists(&elsewhere, &competition);
        assert_eq!(other, before);
    }

    #[test]
    fn a_labels_draw_of_a_club_not_in_the_merit_order_leaves_the_games() {
        let states = country();
        let mut career = career();
        career.lists.merit[..3].copy_from_slice(&[2, 0, 3]);
        career.lists.merit_count = 3;
        career.lists.round[0] = 5;
        let mut competition = stage(4, 0, 0);
        let before = competition.clone();
        career.knockout_start(&world(&states), &mut competition);
        assert_eq!(competition, before);
        assert_eq!(career.lists.round[..CLEARED], [NONE; CLEARED], "cleared");
    }

    #[test]
    fn the_better_placed_hosts_and_of_two_legs_plays_at_home_second() {
        let mut states = country();
        states.states[0].contest.draws[0].host = true;
        let mut career = career();
        career
            .groups_end(&world(&states), &ordered(&[2, 0, 3, 1]), &stage(4, 1, 4))
            .expect("ended");
        // The semi-finals as drawn, the worse placed first.
        career.lists.merit[..4].copy_from_slice(&[1, 3, 0, 2]);
        let mut competition = stage(4, 0, 0);
        career.knockout_start(&world(&states), &mut competition);
        let grid: Vec<u8> = (0..4).map(|at| competition.grid_pairing(at)).collect();
        assert_eq!(grid, [2, 1, 0, 3], "the ranking's 1st and 2nd at home");
        states.states[0].contest.draws[0].two_legs = true;
        let mut competition = stage(4, 0, 0);
        career.knockout_start(&world(&states), &mut competition);
        let grid: Vec<u8> = (0..4).map(|at| competition.grid_pairing(at)).collect();
        assert_eq!(grid, [1, 2, 3, 0]);
    }

    #[test]
    fn a_club_of_no_place_is_hosted() {
        let mut states = country();
        states.states[0].contest.draws[0].host = true;
        let mut career = career();
        career.lists.merit[..4].copy_from_slice(&[2, 0, 3, 1]);
        career.lists.merit_count = 4;
        // Ranked: row 1 (the tables' 021Eh), then row 0 (011Eh).
        career.played_ranking[..8].copy_from_slice(&[0x2E, 0x16, 2, 0, 0x1E, 0x02, 0x1E, 0x01]);
        let mut competition = stage(4, 0, 0);
        career.knockout_start(&world(&states), &mut competition);
        let grid: Vec<u8> = (0..4).map(|at| competition.grid_pairing(at)).collect();
        assert_eq!(
            grid,
            [1, 2, 0, 3],
            "row 1 ranked, row 2 not: row 0 ranked, row 3 not"
        );
    }

    #[test]
    fn a_pairs_draw_reads_its_ties_winners_and_its_byes() {
        let mut states = country();
        let mut career = career();
        career.lists.round[..4].copy_from_slice(&[2, 1, 0, 3]);
        let mut competition = stage(4, 2, 2);
        for (at, row) in [2, 1, 0, 3].into_iter().enumerate() {
            competition.set_grid_pairing(at, row);
        }
        competition.set_cup_round_result(0, 0x11);
        competition.set_cup_round_result(1, 0x10);
        career.knockout_end(&world(&states), &competition);
        assert_eq!(career.lists.round[WINNERS..WINNERS + 3], [1, 0, NONE]);
        let mut final_stage = stage(2, 0, 0);
        career.knockout_start(&world(&states), &mut final_stage);
        assert_eq!(
            [final_stage.grid_pairing(0), final_stage.grid_pairing(1)],
            [1, 0]
        );
        // A bye: code 2 past a tie's winner reads the list past the byes.
        states.states[0].contest.draws[1] = draw(DrawKind::Pairs, 1, 0, &[0, 2]);
        career.lists.round[WINNERS] = 3;
        career.lists.round[3] = 2;
        let mut final_stage = stage(2, 0, 0);
        career.knockout_start(&world(&states), &mut final_stage);
        assert_eq!(
            [final_stage.grid_pairing(0), final_stage.grid_pairing(1)],
            [3, 2]
        );
        // Its winners not known: the game's draw.
        let mut final_stage = stage(2, 0, 0);
        let before = final_stage.clone();
        career.knockout_start(&world(&states), &mut final_stage);
        assert_eq!(final_stage, before);
    }

    #[test]
    fn a_merit_draw_reads_merit_positions() {
        let mut states = country();
        states.states[0].contest.draws = vec![draw(DrawKind::Merit, 0, 0, &[0, 3, 63, 1])];
        let mut career = career();
        career.lists.merit[..4].copy_from_slice(&[2, 0, 3, 1]);
        career.lists.merit[63] = 9;
        let mut competition = stage(4, 0, 0);
        career.knockout_start(&world(&states), &mut competition);
        let grid: Vec<u8> = (0..4).map(|at| competition.grid_pairing(at)).collect();
        assert_eq!(grid, [2, 1, 9, 0]);
    }

    #[test]
    fn a_knockouts_end_keeps_its_winners_only_after_a_drawn_round() {
        let states = country();
        let mut career = career();
        let mut competition = stage(4, 2, 2);
        competition.set_grid_pairing(1, 3);
        competition.set_cup_round_result(0, 1);
        career.knockout_end(&world(&states), &competition);
        assert_eq!(career.lists, ContestLists::default(), "no round drawn");
        career.lists.round[0] = 0;
        competition.set_match_pairs_per_round(-1);
        career.knockout_end(&world(&states), &competition);
        assert_eq!(career.lists.round[WINNERS], NONE, "no ties");
        competition.set_match_pairs_per_round(1);
        career.knockout_end(&world(&states), &competition);
        assert_eq!(career.lists.round[WINNERS], 3);
    }
}
