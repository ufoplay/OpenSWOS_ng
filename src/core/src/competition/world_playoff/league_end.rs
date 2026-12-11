//! The career club's contest at its league's end (upstream src/world_playoff.c `league_ended`,
//! `WorldPlayoff_CareerLeagueEnded`, `read_table`; the Mod's dplay.c `dp_lend`): the contest the
//! club plays of its division's final table, the first of the lower tier's play-off (a group's
//! play-out when it fails, its groups' seasons kept), a group's play-out, a group's placement
//! play-off, a play-off of the league's spec, the upper tier's play-off and play-out; a decided
//! stage title's contest kept when none is.

use openswos_world_rules_resource::{GroupLeague, PlayoffContests};

use super::build::{ClubContest, ContestCareer};
use super::fixed_tiers::{lower_play_off, upper_play_off, upper_play_out};
use super::group_contests::{FinalPlaces, group_placement, group_tie, level_name};
use super::groups::GroupsAt;
use super::state::{ContestKind, EarlyRow, PlayoffState, STAGES, TableRow};
use crate::competition::league::{CAREER_CLUB, PlayError, place_row};
use crate::competition::rules_library::RulesError;
use crate::competition::running::RunningCompetition;
use crate::competition::table::TableTeams;

/// A league's competition type (`competitionType` 0).
const LEAGUE: i16 = 0;

/// The fewest clubs of a division whose end builds a contest (`league_ended`).
const FEWEST_CLUBS: usize = 4;

/// The most.
const MOST_CLUBS: usize = 32;

/// The upper tier's clubs at least for its play-off and play-out (17: its 16th and 17th read).
const UPPER_CLUBS: usize = 17;

/// The last place (from 0) of a lower tier's group whose club plays for its play-off whatever
/// the cup: the 11th (the cup place's by default; past it, the league cup's winner alone).
const LOWER_LAST_PLACE: usize = 10;

/// The group contests' names a session holds (upstream's statics `s_tieName`, `s_pName`): set as
/// the league's end builds the contest, kept until the next; a session's first the world's
/// short names (a loaded career's contest's record takes them).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LevelNames {
    /// A group's play-out's (`s_tieName`).
    pub play_out: String,
    /// A group's placement play-off's (`s_pName`).
    pub placement: String,
}

impl LevelNames {
    /// A session's first: `contests`' short names.
    #[must_use]
    pub fn of(contests: &PlayoffContests) -> Self {
        Self {
            play_out: contests.group_play_out.short.clone(),
            placement: contests.group_placement.short.clone(),
        }
    }
}

/// What the league's end reads besides the contest's state and the career.
#[derive(Clone, Copy)]
pub struct LeagueEnd<'a> {
    /// The division's competition, its season just ended (`_diyCompetitionStart`).
    pub competition: &'a RunningCompetition,
    /// Its teams' numbers, the career club's by its identity -1.
    pub teams: &'a dyn TableTeams,
    /// The division (`_currentDivisionIndex`).
    pub division: u16,
    /// The career club's league's country: its file's (`World_FileCountry`).
    pub country: u8,
    /// The league's levels (`LeagueGroups_ForCountry`), none for none.
    pub groups: Option<&'a GroupLeague>,
    /// The world's contests (the group contests' names).
    pub contests: &'a PlayoffContests,
    /// The career's slot 4 holds another contest (`_diyCompetitionPtr`, no world's cup's
    /// decided tie giving way).
    pub slot_taken: bool,
    /// The European cups' slot holds a contest (`_quaternaryCompetitionPtr`): no contest of
    /// groups then.
    pub euro_slot_taken: bool,
    /// The calendar's entry's key now (its `sortKey`).
    pub key: u8,
    /// The week the world's header play-off begins (`_div1Playoffs`' `beginMonth`).
    pub header_begin: u8,
    /// The league cup's winner as known now (`WorldCups_LeagueCupWinner`: 0 none).
    pub cup_winner: u16,
}

/// What the league's end leaves for the career's slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeagueEnded {
    /// No contest: the play-offs' slot's own rebuild runs (0).
    None,
    /// The contest stays: one under way, or a decided stage title's kept.
    Kept,
    /// A contest made, to put into slot 4 (`put_in_slot4`).
    Slot4,
    /// A contest of groups made, to put into the European cups' slot (`groups_playoff`:
    /// [`PlayoffState::groups_record`]).
    Groups,
}

/// The first `clubs` places of `competition`'s final table (`read_table`: each place's team
/// word, global number and figures, its teams' numbers from `teams`) and the career club's place
/// (the last place of identity -1), none for none.
///
/// # Errors
///
/// [`PlayError`] when a place is past the order, its entry no row's, or its team has no numbers
/// in `teams`.
pub fn final_table(
    competition: &RunningCompetition,
    teams: &(impl TableTeams + ?Sized),
    clubs: usize,
) -> Result<(Vec<TableRow>, Option<usize>), PlayError> {
    let mut mine = None;
    let mut rows = Vec::with_capacity(clubs);
    for place in 0..clubs {
        let standings = competition.row(place_row(competition, place)?);
        let numbers = teams
            .numbers(standings.team)
            .ok_or(PlayError::UnknownTeam(standings.team))?;
        if standings.team == CAREER_CLUB {
            mine = Some(place);
        }
        let line = standings.line;
        rows.push(TableRow {
            global: numbers.global,
            row: EarlyRow {
                team: numbers.word,
                played: line.played,
                won: line.won,
                drawn: line.drawn,
                lost: line.lost,
                scored: line.goals_for,
                conceded: line.goals_against,
                points: line.points,
            },
        });
    }
    Ok((rows, mine))
}

impl PlayoffState {
    /// The career's league's end (`WorldPlayoff_CareerLeagueEnded`): the contest
    /// [`Self::league_ended`] builds; a decided stage title's contest (of a stage, its winner
    /// known) kept when none is.
    ///
    /// # Errors
    ///
    /// As [`Self::league_ended`]'s, the state then part changed.
    pub fn career_league_ended<C>(
        &mut self,
        career: &mut C,
        end: &LeagueEnd<'_>,
        names: &mut LevelNames,
    ) -> Result<LeagueEnded, C::Error>
    where
        C: ContestCareer,
        C::Error: From<RulesError> + From<PlayError>,
    {
        let kept = (self.kind == Some(ContestKind::Spec)
            && self.winner != 0
            && usize::from(self.stage) < STAGES)
            .then(|| self.clone());
        let ended = self.league_ended(career, end, names)?;
        Ok(match (ended, kept) {
            (LeagueEnded::None, Some(kept)) => {
                *self = kept;
                LeagueEnded::Kept
            }
            (ended, _) => ended,
        })
    }

    /// The contest the career club plays at its division's end (`league_ended`): none when one
    /// is under way (but a decided stage title's), when slot 4 holds another contest, for a
    /// league of no play-off rules, a competition no league's, a division of fewer than 4 or
    /// more than 32 clubs. The state reset, then of the division's final table: in the lower
    /// tier, the club 2nd to 11th of its group or the league cup's winner, its play-off (else,
    /// its groups' seasons simulated and kept, a group's play-out); elsewhere but the upper tier
    /// (17 clubs at least), a group's play-out, a group's placement play-off, else the play-off
    /// of the spec the club is an entrant of ([`Self::club_contest`]; a contest of groups
    /// [`Self::groups_play_off`]'s, for the European cups' slot); in the upper tier, its play-off, else its play-out. The names of a group's contest
    /// into `names` (its level's). A spec's contest of no week of its own, its league ended on
    /// or past the header play-off's first week, played from the week after the calendar's
    /// entry now.
    ///
    /// # Errors
    ///
    /// The career's when a season fails; a [`PlayError`] when the table's places are past the
    /// order or a team has no numbers; a [`RulesError`] where the library refuses (upstream's
    /// quiet refusals) or the C reads past its memory. The state then part changed.
    pub fn league_ended<C>(
        &mut self,
        career: &mut C,
        end: &LeagueEnd<'_>,
        names: &mut LevelNames,
    ) -> Result<LeagueEnded, C::Error>
    where
        C: ContestCareer,
        C::Error: From<RulesError> + From<PlayError>,
    {
        if self.kind.is_some() && !(self.kind == Some(ContestKind::Spec) && self.winner != 0) {
            return Ok(LeagueEnded::Kept);
        }
        if end.slot_taken {
            return Ok(LeagueEnded::None);
        }
        let Some(rules) = career.rules(end.country) else {
            return Ok(LeagueEnded::None);
        };
        let tiers = rules.league().fixed_tiers;
        let spec = rules.league().spec.clone().unwrap_or_default();
        if end.competition.competition_type() != LEAGUE {
            return Ok(LeagueEnded::None);
        }
        // Faithful to the original: the clubs read as an unsigned word.
        let clubs = usize::from(end.competition.num_teams().cast_unsigned());
        if !(FEWEST_CLUBS..=MOST_CLUBS).contains(&clubs) {
            return Ok(LeagueEnded::None);
        }
        let (own, mine) = final_table(end.competition, end.teams, clubs)?;
        let teams: Vec<u16> = own.iter().map(|row| row.row.team).collect();
        let points: Vec<u16> = own.iter().map(|row| row.row.points).collect();
        let places = FinalPlaces {
            teams: &teams,
            points: &points,
            mine,
        };
        let division = end.division;
        let upper =
            tiers.is_some_and(|tiers| division == u16::from(tiers.upper) && clubs >= UPPER_CLUBS);
        *self = Self::default();
        let lower = tiers.filter(|tiers| {
            let first = u16::from(tiers.lower_first);
            (first..first + u16::from(tiers.lower_groups)).contains(&division)
        });
        let lower_club = mine.filter(|&mine| {
            mine >= 1 && (mine <= LOWER_LAST_PLACE || end.cup_winner == teams[mine])
        });
        if let (Some(tiers), Some(mine)) = (lower, lower_club) {
            if !lower_play_off(self, &tiers, division, &own, Some(mine), career)? {
                let (early, early_tables) = (self.early, self.early_tables);
                *self = Self::default();
                if early == 0 || !group_tie(self, &spec, division, &places, false) {
                    return Ok(LeagueEnded::None);
                }
                names.play_out =
                    level_name(end.groups, division, &end.contests.group_play_out.name);
                self.early = early;
                self.early_tables = early_tables;
            }
        } else if !upper {
            if group_tie(self, &spec, division, &places, false) {
                names.play_out =
                    level_name(end.groups, division, &end.contests.group_play_out.name);
            } else if group_placement(self, &spec, division, &places) {
                names.placement =
                    level_name(end.groups, division, &end.contests.group_placement.name);
            } else {
                // A division past a byte's is no play-off's entrant: the spec's are bytes.
                let Ok(division) = u8::try_from(division) else {
                    return Ok(LeagueEnded::None);
                };
                match self.club_contest(career, end.country, division, &own)? {
                    ClubContest::None => return Ok(LeagueEnded::None),
                    ClubContest::Made => {}
                    ClubContest::Groups(found) => {
                        let at = GroupsAt {
                            euro_slot_taken: end.euro_slot_taken,
                            key: end.key,
                        };
                        let own = (end.country, division, own.as_slice());
                        return Ok(if self.groups_play_off(career, own, &found, at)? {
                            LeagueEnded::Groups
                        } else {
                            LeagueEnded::None
                        });
                    }
                }
            }
        } else if !upper_play_off(self, &places) && !upper_play_out(self, &places) {
            return Ok(LeagueEnded::None);
        }
        if self.kind == Some(ContestKind::Spec) && self.week == 0 && end.header_begin <= end.key {
            self.week = end.key.saturating_add(1);
        }
        Ok(LeagueEnded::Slot4)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use openswos_competitions_json_resource::SymbolId;
    use openswos_world_rules_resource::{ContestNames, FixedTiers as TiersData};

    use super::*;
    use crate::competition::league_playoffs::PlayoffRules;
    use crate::competition::running::StandingsRow;
    use crate::competition::table::{Line, TeamNumbers};
    use crate::competition::world_playoff::build::tests::{
        BASE, COUNTRY, Career, CareerError, four, play_off, table, team,
    };

    /// A group's placement play-off (`PLACEMENT`).
    const PLACEMENT: u8 = 3;

    /// A group's play-out (`PLAY-OUT`).
    const PLAY_OUT: u8 = 4;

    /// The week the tests' header play-off begins.
    const HEADER_BEGIN: u8 = 50;

    /// The world's contests of the tests (World 2026-27's names).
    pub(in crate::competition::world_playoff) fn contests() -> PlayoffContests {
        let names = |name: &str, short: &str| ContestNames {
            name: name.to_owned(),
            short: short.to_owned(),
        };
        PlayoffContests {
            knockout_id: 200,
            groups_id: 248,
            groups_template: SymbolId("_euroCup".to_owned()),
            default_names: names("PLAY-OFF", "PLAY-OFF"),
            group_play_out: names("PLAY-OUT ", "PLAY-OUT"),
            group_placement: names("PLAY-OFF ", "PLAY-OFF"),
            upper_play_out: names("PLAY-OUT SERIE B", "PLAY-OUT"),
            upper_play_off: names("PLAY-OFF SERIE B", "PLAY-OFF"),
            lower_play_off: names("PLAY-OFF SERIE C", "PLAY-OFF"),
            preliminary_round: "PRELIMINARY ROUND".to_owned(),
        }
    }

    /// A division's competition of `table`, place n's row n of identity n (the club's -1 at
    /// `mine`).
    fn league(table: &[TableRow], mine: Option<usize>) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(i16::try_from(table.len()).expect("a few"));
        for (place, kept) in table.iter().enumerate() {
            let identity = if mine == Some(place) {
                CAREER_CLUB
            } else {
                i32::try_from(place).expect("a few")
            };
            let row = kept.row;
            let line = Line {
                played: row.played,
                won: row.won,
                drawn: row.drawn,
                lost: row.lost,
                goals_for: row.scored,
                goals_against: row.conceded,
                points: row.points,
            };
            competition.set_row(
                place,
                StandingsRow {
                    team: identity,
                    line,
                },
            );
            competition.set_team_entry_offset(place, u16::try_from(place * 18).expect("a row"));
        }
        competition
    }

    /// The teams of a table by their identities (the club's at `mine`).
    struct Numbers<'a> {
        table: &'a [TableRow],
        mine: Option<usize>,
    }

    impl TableTeams for Numbers<'_> {
        fn name(&self, identity: i32) -> Option<Vec<u8>> {
            Some(identity.to_string().into_bytes())
        }

        fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
            let place = if identity == CAREER_CLUB {
                self.mine?
            } else {
                usize::try_from(identity).ok()?
            };
            let row = self.table.get(place)?;
            Some(TeamNumbers {
                word: row.row.team,
                global: row.global,
            })
        }
    }

    /// A league of fixed tiers' divisions: the top, the upper tier, the lower's three groups.
    const TIERED_DIVISIONS: u8 = 5;

    /// `career`'s league with fixed tiers: the upper tier division 1, the lower's three groups
    /// from division 2.
    fn with_tiers(career: &mut Career) {
        let mut data = career.rules.data().clone();
        data.divisions = TIERED_DIVISIONS;
        data.fixed_tiers = Some(TiersData {
            upper: 1,
            lower_first: 2,
            lower_groups: 3,
        });
        career.rules = PlayoffRules::of(data, BASE);
    }

    /// The league's end of division `division` of `clubs`, the club at `mine`, in `career`:
    /// what it builds, the state and the names after.
    fn ended(
        career: &mut Career,
        (division, clubs, mine): (u8, u8, Option<usize>),
        tweak: impl FnOnce(&mut LeagueEnd<'_>),
        state: &mut PlayoffState,
    ) -> (Result<LeagueEnded, CareerError>, LevelNames) {
        let rows = table(division, clubs);
        let competition = league(&rows, mine);
        let teams = Numbers { table: &rows, mine };
        let contests = contests();
        let mut end = LeagueEnd {
            competition: &competition,
            teams: &teams,
            division: u16::from(division),
            country: COUNTRY,
            groups: None,
            contests: &contests,
            slot_taken: false,
            euro_slot_taken: false,
            key: 0,
            header_begin: HEADER_BEGIN,
            cup_winner: 0,
        };
        tweak(&mut end);
        let mut names = LevelNames::of(&contests);
        let built = state.career_league_ended(career, &end, &mut names);
        (built, names)
    }

    #[test]
    fn a_final_table_is_read_by_place_with_the_club_s() {
        let rows = table(1, 5);
        let competition = league(&rows, Some(3));
        let teams = Numbers {
            table: &rows,
            mine: Some(3),
        };
        assert_eq!(
            final_table(&competition, &teams, 5),
            Ok((rows.clone(), Some(3)))
        );
        let (_, mine) = final_table(&competition, &teams, 3).expect("read");
        assert_eq!(mine, None, "the club past the places read");
        let nobody = |_: i32| None;
        assert_eq!(
            final_table(&competition, &nobody, 1),
            Err(PlayError::UnknownTeam(0))
        );
    }

    #[test]
    fn a_contest_under_way_a_slot_taken_or_no_league_builds_none() {
        let mut career = Career::new(&[four()], &[], team(1, 3));
        let mut under_way = PlayoffState {
            kind: Some(ContestKind::GroupTie),
            ..PlayoffState::default()
        };
        let before = under_way.clone();
        let (built, _) = ended(&mut career, (1, 8, Some(3)), |_| {}, &mut under_way);
        assert_eq!((built, under_way), (Ok(LeagueEnded::Kept), before));
        let cases: [fn(&mut LeagueEnd<'_>); 2] =
            [|end| end.slot_taken = true, |end| end.country = COUNTRY + 1];
        for tweak in cases {
            let mut state = PlayoffState::default();
            let (built, _) = ended(&mut career, (1, 8, Some(3)), tweak, &mut state);
            assert_eq!(built, Ok(LeagueEnded::None));
        }
        for clubs in [3, 33] {
            let mut state = PlayoffState::default();
            let (built, _) = ended(&mut career, (1, clubs, Some(3)), |_| {}, &mut state);
            assert_eq!(built, Ok(LeagueEnded::None), "{clubs} clubs");
        }
        let mut state = PlayoffState::default();
        let rows = table(1, 8);
        let mut competition = league(&rows, Some(3));
        competition.set_competition_type(1);
        let teams = Numbers {
            table: &rows,
            mine: Some(3),
        };
        let contests = contests();
        let end = LeagueEnd {
            competition: &competition,
            teams: &teams,
            division: 1,
            country: COUNTRY,
            groups: None,
            contests: &contests,
            slot_taken: false,
            euro_slot_taken: false,
            key: 0,
            header_begin: HEADER_BEGIN,
            cup_winner: 0,
        };
        let mut names = LevelNames::of(&contests);
        assert_eq!(
            state.league_ended(&mut career, &end, &mut names),
            Ok(LeagueEnded::None),
            "a cup"
        );
    }

    #[test]
    fn the_upper_tier_plays_its_play_off_then_its_play_out() {
        let mut career = Career::new(&[], &[], 0);
        with_tiers(&mut career);
        for (mine, kind) in [
            (5, Some(ContestKind::UpperPlayOff)),
            (15, Some(ContestKind::UpperPlayOut)),
            (10, None),
        ] {
            let mut state = PlayoffState::default();
            let (built, _) = ended(&mut career, (1, 20, Some(mine)), |_| {}, &mut state);
            let expected = if kind.is_some() {
                LeagueEnded::Slot4
            } else {
                LeagueEnded::None
            };
            assert_eq!((built, state.kind), (Ok(expected), kind), "the {mine}th");
        }
        let mut state = PlayoffState::default();
        let (built, _) = ended(&mut career, (1, 16, Some(5)), |_| {}, &mut state);
        assert_eq!(built, Ok(LeagueEnded::None), "16 clubs: no upper tier's");
    }

    #[test]
    fn a_group_s_play_out_or_placement_takes_its_level_s_name() {
        let play_out = play_off(PLAY_OUT, 0, &[(1, 7), (1, 8)], &[&[0, 1]]);
        let placement = play_off(
            PLACEMENT,
            0,
            &[(1, 1), (1, 2), (1, 3), (1, 4)],
            &[&[0, 3, 1, 2], &[0x80, 0x81]],
        );
        let mut career = Career::new(&[play_out, placement], &[], 0);
        let mut state = PlayoffState::default();
        let (built, names) = ended(&mut career, (1, 8, Some(7)), |_| {}, &mut state);
        assert_eq!(
            (built, state.kind),
            (Ok(LeagueEnded::Slot4), Some(ContestKind::GroupTie))
        );
        assert_eq!(
            (names.play_out.as_str(), names.placement.as_str()),
            ("PLAY-OUT ", "PLAY-OFF")
        );
        let mut state = PlayoffState::default();
        let (built, names) = ended(&mut career, (1, 8, Some(2)), |_| {}, &mut state);
        assert_eq!(
            (built, state.kind),
            (Ok(LeagueEnded::Slot4), Some(ContestKind::Placement))
        );
        assert_eq!(
            (names.play_out.as_str(), names.placement.as_str()),
            ("PLAY-OUT", "PLAY-OFF ")
        );
    }

    #[test]
    fn the_lower_tier_falls_back_on_a_play_out_keeping_its_groups_seasons() {
        let play_out = play_off(PLAY_OUT, 0, &[(3, 4), (3, 5)], &[&[0, 1]]);
        let mut career = Career::new(&[play_out], &[], 0);
        with_tiers(&mut career);
        career.early = vec![(2, table(2, 10)), (4, table(4, 10))];
        let mut state = PlayoffState::default();
        let (built, _) = ended(&mut career, (3, 12, Some(3)), |_| {}, &mut state);
        assert_eq!(
            (built, state.kind),
            (Ok(LeagueEnded::Slot4), Some(ContestKind::GroupTie))
        );
        assert_eq!(career.simulated, [2, 4], "the other groups simulated");
        assert_eq!(state.early, 2);
        assert_eq!(
            [
                state.early_tables[0].division,
                state.early_tables[1].division
            ],
            [2, 4]
        );
        assert_eq!(state.early_tables[1].count, 10);
        let mut state = PlayoffState::default();
        let (built, _) = ended(&mut career, (3, 12, Some(6)), |_| {}, &mut state);
        assert_eq!(built, Ok(LeagueEnded::None), "no play-out of the 7th");
        assert_eq!(state, PlayoffState::default(), "its seasons not kept");
        let mut state = PlayoffState::default();
        let (built, _) = ended(&mut career, (3, 12, Some(11)), |_| {}, &mut state);
        assert_eq!(
            built,
            Ok(LeagueEnded::None),
            "the 12th, not the cup's winner"
        );
        let simulated = career.simulated.len();
        let mut state = PlayoffState::default();
        let cup_winner = team(3, 11);
        let (built, _) = ended(
            &mut career,
            (3, 12, Some(11)),
            |end| end.cup_winner = cup_winner,
            &mut state,
        );
        assert_eq!(built, Ok(LeagueEnded::None));
        assert_eq!(
            career.simulated.len(),
            simulated + 2,
            "the cup's winner tried"
        );
    }

    #[test]
    fn a_spec_s_contest_after_the_header_s_first_week_plays_from_the_next() {
        let mut career = Career::new(&[four()], &[], team(1, 3));
        let mut state = PlayoffState::default();
        let (built, _) = ended(
            &mut career,
            (1, 8, Some(3)),
            |end| end.key = HEADER_BEGIN,
            &mut state,
        );
        assert_eq!(
            (built, state.kind),
            (Ok(LeagueEnded::Slot4), Some(ContestKind::Spec))
        );
        assert_eq!(state.week, HEADER_BEGIN + 1);
        let mut state = PlayoffState::default();
        let (built, _) = ended(
            &mut career,
            (1, 8, Some(3)),
            |end| end.key = HEADER_BEGIN - 1,
            &mut state,
        );
        assert_eq!(
            (built, state.week),
            (Ok(LeagueEnded::Slot4), 0),
            "before it"
        );
        let mut state = PlayoffState::default();
        let (built, _) = ended(
            &mut career,
            (1, 8, Some(3)),
            |end| end.key = u8::MAX,
            &mut state,
        );
        assert_eq!((built, state.week), (Ok(LeagueEnded::Slot4), u8::MAX));
        let mut career = Career::new(&[four()], &[], team(1, 7));
        let mut state = PlayoffState::default();
        let (built, _) = ended(&mut career, (1, 8, Some(7)), |_| {}, &mut state);
        assert_eq!(built, Ok(LeagueEnded::None), "the club no entrant");
    }

    #[test]
    fn a_decided_stage_title_s_contest_is_kept_when_none_is_built() {
        let mut career = Career::new(&[], &[], 0);
        let decided = PlayoffState {
            kind: Some(ContestKind::Spec),
            winner: team(1, 0),
            stage: 2,
            count: 4,
            ..PlayoffState::default()
        };
        let mut state = decided.clone();
        let (built, _) = ended(&mut career, (1, 8, Some(3)), |_| {}, &mut state);
        assert_eq!((built, &state), (Ok(LeagueEnded::Kept), &decided));
        let mut state = PlayoffState {
            stage: SEASON_END_STAGE,
            ..decided.clone()
        };
        let (built, _) = ended(&mut career, (1, 8, Some(3)), |_| {}, &mut state);
        assert_eq!(
            (built, state),
            (Ok(LeagueEnded::None), PlayoffState::default())
        );
        let mut career = Career::new(&[four()], &[], team(1, 3));
        let mut state = decided;
        let (built, _) = ended(&mut career, (1, 8, Some(3)), |_| {}, &mut state);
        assert_eq!(built, Ok(LeagueEnded::Slot4), "another contest built");
        assert_eq!(state.winner, 0);
    }

    /// A season-end play-off's stage.
    const SEASON_END_STAGE: u8 = crate::competition::world_playoff::SEASON_END;

    #[test]
    fn a_level_s_names_start_as_the_world_s_short_ones() {
        let contests = contests();
        assert_eq!(
            LevelNames::of(&contests),
            LevelNames {
                play_out: "PLAY-OUT".to_owned(),
                placement: "PLAY-OFF".to_owned(),
            }
        );
    }
}
