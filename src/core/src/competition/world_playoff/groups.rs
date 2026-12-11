//! The career club's contest of groups (docs/PLAN.md M8 #6i9; upstream src/world_playoff.c
//! `groups_playoff`, `groups_record`, `WorldPlayoff_GroupsRecord`; the SWOS 96/97 Mod's ko_t2:
//! MIT, Davide Lorigliola): a title of groups then knockout stages (the Poule Scudetto, the
//! Serie D groups' winners) built at the league's end, the career club among its entrants, its
//! other divisions simulated now and kept for the season end; played as the game's own
//! tournament in the European cups' slot, its record written over the world's template.

use openswos_world_rules_resource::ContestNames;

use super::STAGE_CLUBS;
use super::build::{ContestCareer, contest_names, contest_row};
use super::state::{
    ContestKind, EARLY_DIVISIONS, EARLY_ROWS, Entrant, NO_ENTRANT, PlayoffState, SEASON_END, TIES,
    TableRow, TieResult,
};
use crate::competition::league_playoffs::PlayoffRules;
use crate::competition::rules_library::{
    ClubPlayOff, ContestEntrant, ContestTable, GroupShape, Row, RulesError, group_shape_of, spec_at,
};
use crate::competition::running::TeamBytes;
use crate::competition::tournament::{SEEDS, TournamentRecord};

/// The fewest entrants of a contest of groups (`groups_playoff`'s `ne < 2`).
const FEWEST_ENTRANTS: usize = 2;

/// The most entrants of a contest of groups (`groups_playoff`'s `ne > 32`).
const MOST_ENTRANTS: usize = 32;

/// The calendar key past which the contest starts in the last week (`now < 254`).
const LAST_START_KEY: u8 = 254;

/// The bytes of a stage in a tournament's record (`Round`: its teams, groups, teams a group).
const STAGE_BYTES: usize = 3;

/// The stages a tournament's record states (`rounds[6]`): their bytes, the reserved byte
/// after them apart.
const RECORD_STAGES: usize = 6;

/// A knockout stage's round byte's two legs (bit 7).
const TWO_LEGS: u8 = 0x80;

/// The days a two-legged knockout stage takes; a single leg takes one.
const TWO_LEG_DAYS: i32 = 2;

/// The last week a contest's dates reach (a byte's).
const LAST_WEEK: i32 = 255;

/// What the contest of groups' build reads of the career's slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupsAt {
    /// The European cups' slot holds a contest (`_quaternaryCompetitionPtr`): the season end
    /// decides the play-off.
    pub euro_slot_taken: bool,
    /// The calendar's entry's key now (its `sortKey`): the contest starts the week after.
    pub key: u8,
}

/// A contest of groups' record and what the European cups' slot shows of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupsRecord {
    /// Its record, written over the world's template's.
    pub record: TournamentRecord,
    /// The country before its name (`teamNumber`: the league's).
    pub country: u8,
    /// Its names (`s_kName`, `s_kShort`).
    pub names: [String; 2],
}

impl PlayoffState {
    /// Play-off `found` of `country`'s league built as the career club's contest of groups
    /// (`groups_playoff`), division `division`'s final table `own`: none while the European
    /// cups' slot is taken, for more other divisions than the state keeps, or a play-off no
    /// group contest; the other divisions' seasons simulated now, in turn (none past a kept
    /// table's rows); then the state reset and the entrants resolved as the season end will
    /// ([`Knockouts::contest`](crate::competition::rules_library::Knockouts::contest)), the
    /// club among 2 to 32 of them; its season, its start the week after `at`'s key, its ties
    /// undecided, the other divisions' tables kept, its names set (`k_names`). Whether it was
    /// built (then into the European cups' slot: [`Self::groups_record`]).
    ///
    /// # Errors
    ///
    /// The career's, as an early season's or the library's (then the state reset).
    pub fn groups_play_off<C>(
        &mut self,
        career: &mut C,
        (country, division, own): (u8, u8, &[TableRow]),
        found: &ClubPlayOff,
        at: GroupsAt,
    ) -> Result<bool, C::Error>
    where
        C: ContestCareer,
        C::Error: From<RulesError>,
    {
        if at.euro_slot_taken || found.others.len() > EARLY_DIVISIONS {
            return Ok(false);
        }
        if shape_of(career.rules(country), found.index)?.is_none() {
            return Ok(false);
        }
        let own: Vec<Row> = own.iter().take(STAGE_CLUBS).map(contest_row).collect();
        let mut early = Vec::new();
        for &other in &found.others {
            let rows: Vec<TableRow> = career
                .season(other)?
                .into_iter()
                .take(STAGE_CLUBS)
                .collect();
            if rows.len() > EARLY_ROWS {
                return Ok(false);
            }
            early.push((other, rows));
        }
        let early_rows: Vec<Vec<Row>> = early
            .iter()
            .map(|(_, rows)| rows.iter().map(contest_row).collect())
            .collect();
        let mut tables = vec![ContestTable {
            division,
            rows: &own,
        }];
        tables.extend(
            early
                .iter()
                .zip(&early_rows)
                .map(|((division, _), rows)| ContestTable {
                    division: *division,
                    rows,
                }),
        );
        *self = Self::default();
        let reset = Self::default();
        let default = career.default_names().clone();
        // Faithful to the original: the play-off's index kept as a byte.
        let index = found.index.to_le_bytes()[0];
        let resolved = career.with_season(country, &reset, |knockouts, rules, season| {
            let entrants = knockouts
                .contest(rules.league(), season, &tables, found.index)?
                .map(|contest| contest.entrants().to_vec())
                .unwrap_or_default();
            Ok::<_, RulesError>((entrants, contest_names(Some(rules.data()), index, &default)))
        });
        let (entrants, names) = match resolved {
            None => return Ok(false),
            Some(Err(error)) => return Err(error.into()),
            Some(Ok(resolved)) => resolved,
        };
        let club = career.club();
        if !(FEWEST_ENTRANTS..=MOST_ENTRANTS).contains(&entrants.len())
            || !entrants.iter().any(|entrant| entrant.team == club)
        {
            return Ok(false);
        }
        self.enter(&entrants);
        self.kind = Some(ContestKind::Groups);
        self.country = country;
        self.play_off = index;
        self.stage = SEASON_END;
        self.season = career.seasons().wrapping_add(1);
        self.results = [TieResult {
            winner: NO_ENTRANT,
            loser: NO_ENTRANT,
            series: 0,
        }; TIES];
        self.week = if at.key < LAST_START_KEY {
            at.key + 1
        } else {
            u8::MAX
        };
        self.early = u8::try_from(early.len()).expect("nine divisions");
        for (table, (division, rows)) in self.early_tables.iter_mut().zip(&early) {
            table.division = *division;
            table.count = u8::try_from(rows.len()).expect("24 rows");
            for (kept, row) in table.rows.iter_mut().zip(rows) {
                *kept = row.row;
            }
        }
        career.set_names(names);
        Ok(true)
    }

    /// The entrants `entrants` (at most the state's), their count.
    fn enter(&mut self, entrants: &[ContestEntrant]) {
        self.count = u8::try_from(entrants.len()).expect("32 entrants");
        for (slot, entrant) in self.entrants.iter_mut().zip(entrants) {
            *slot = Entrant {
                team: entrant.team,
                priority: entrant.rank,
                points: entrant.points,
                won: 0,
                scored: 0,
                place: 0,
                group: 0,
                global: entrant.glob,
            };
        }
    }

    /// The contest of groups' record (`groups_record`), its group contest's `shape`, written
    /// over the world's `template`: the world's contest of groups' id `groups_id`, the league's
    /// country before its names `knockout`; from its week, its days the groups' meetings (each
    /// round a club meets the others: an odd group's rounds its clubs', an even one's one less)
    /// and each knockout stage's legs; its entrants as listed, unseeded, no away goals, each
    /// meeting `meetings` times; its stages the groups' then the knockouts' (each the clubs it
    /// takes, two a tie), the last one's winners after them; the knockouts' rules; the
    /// template's stages' reserved byte, substitutes and points for a win kept.
    #[must_use]
    pub fn groups_record(
        &self,
        template: &TournamentRecord,
        shape: &GroupShape,
        (groups_id, knockout): (u8, &ContestNames),
    ) -> GroupsRecord {
        let members = i32::from(shape.members);
        let mut days = i32::from(shape.meetings)
            * if members & 1 != 0 {
                members
            } else {
                members - 1
            };
        for stage in &shape.stages {
            days += if stage.round_byte() & TWO_LEGS != 0 {
                TWO_LEG_DAYS
            } else {
                1
            };
        }
        let week = i32::from(self.week);
        let mut record = template.clone();
        record.comp_id = groups_id;
        record.begin_month = self.week.cast_signed();
        record.end_month = (week + days).min(LAST_WEEK).to_le_bytes()[0].cast_signed();
        record.seed_reorder = 1;
        record.seeding_type = 0;
        record.menu_state = 0;
        record.play_each_team = shape.meetings.cast_signed();
        let knockouts = shape.stages.len();
        record.stage_count = u8::try_from(1 + knockouts)
            .expect("four stages")
            .cast_signed();
        let mut stages = [[0u8; STAGE_BYTES]; RECORD_STAGES];
        stages[0] = [self.count, shape.groups, shape.members];
        for (at, stage) in shape.stages.iter().enumerate().take(RECORD_STAGES - 1) {
            let taken = match at.checked_sub(1) {
                Some(before) => shape.stages[before].ties,
                None => shape.qualified,
            };
            stages[1 + at] = [taken, 0, stage.ties.wrapping_mul(2)];
        }
        if let Some(last) = shape.stages.last()
            && 1 + knockouts < RECORD_STAGES
        {
            stages[1 + knockouts][0] = last.ties;
        }
        for (bytes, stage) in record
            .stages
            .as_chunks_mut::<STAGE_BYTES>()
            .0
            .iter_mut()
            .zip(stages)
        {
            *bytes = stage;
        }
        for (rule, at) in record.round_rules.iter_mut().zip(0usize..) {
            *rule = match at.checked_sub(1) {
                Some(stage) if stage < knockouts => shape.stages[stage].round_byte(),
                Some(_) | None => 0,
            };
        }
        let listed = usize::from(self.count);
        record.seeds = (0..SEEDS)
            .map(|at| -> TeamBytes {
                if at < listed {
                    self.entrants[at].team.to_be_bytes()
                } else {
                    [0; 2]
                }
            })
            .collect();
        GroupsRecord {
            record,
            country: self.country,
            names: [knockout.name.clone(), knockout.short.clone()],
        }
    }

    /// The record a loaded career's European cups' slot gets back (`WorldPlayoff_GroupsRecord`):
    /// none for no contest of groups; its names its play-off's again in its league's `rules`
    /// (`k_names`, into `knockout`: the world's `default` when it names none), then its record
    /// as [`Self::groups_record`] makes it (none when the play-off is no group contest).
    ///
    /// # Errors
    ///
    /// [`RulesError`] where the library reads the play-off past its memory.
    pub fn groups_slot(
        &self,
        template: &TournamentRecord,
        (groups_id, rules, default): (u8, Option<&PlayoffRules>, &ContestNames),
        knockout: &mut ContestNames,
    ) -> Result<Option<GroupsRecord>, RulesError> {
        if self.kind != Some(ContestKind::Groups) {
            return Ok(None);
        }
        *knockout = contest_names(rules.map(PlayoffRules::data), self.play_off, default);
        Ok(shape_of(rules, i32::from(self.play_off))?
            .map(|shape| self.groups_record(template, &shape, (groups_id, knockout))))
    }
}

/// Play-off `play_off`'s group contest in its league's `rules` (`LeaguePlayoffs_GroupShape`),
/// none for no league, no such play-off or one no group contest.
///
/// # Errors
///
/// [`RulesError`] where the library reads the play-off past its memory.
fn shape_of(rules: Option<&PlayoffRules>, play_off: i32) -> Result<Option<GroupShape>, RulesError> {
    let Some(rules) = rules else {
        return Ok(None);
    };
    match spec_at(rules.league(), play_off)? {
        Some(spec) => group_shape_of(spec),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::competition::rules_library::{KnockoutStage, StageLegs, StageLevel};
    use crate::competition::world_playoff::build::tests::{
        COUNTRY, Career, default_names, groups_spec, table, team,
    };

    /// The calendar's key the tests' league ends at.
    const KEY: u8 = 40;

    /// The world's contest of groups' id.
    const GROUPS_ID: u8 = 248;

    /// The slots as the tests' league ends: the European cups' slot free.
    const FREE: GroupsAt = GroupsAt {
        euro_slot_taken: false,
        key: KEY,
    };

    /// The group spec's play-off, its divisions none but its own.
    fn found() -> ClubPlayOff {
        ClubPlayOff {
            index: 0,
            group: true,
            others: Vec::new(),
        }
    }

    /// A template's record: its reserved byte, substitutes and points for a win to keep.
    fn template() -> TournamentRecord {
        let mut stages = [9; 19];
        stages[18] = 7;
        TournamentRecord {
            comp_id: 1,
            begin_month: 2,
            end_month: 3,
            seed_reorder: 0,
            seeding_type: 2,
            menu_state: 1,
            play_each_team: 2,
            away_goals_mode: 3,
            substitutes: 0x35,
            stage_count: 4,
            stages,
            round_rules: [1; 6],
            seeds: vec![[1, 1]; SEEDS],
        }
    }

    #[test]
    fn the_club_s_group_contest_is_built_from_its_league_s_end() {
        let mut career = Career::new(&[groups_spec()], &[], team(0, 1));
        let mut state = PlayoffState {
            winner: 5,
            ..PlayoffState::default()
        };
        assert_eq!(
            state.groups_play_off(&mut career, (COUNTRY, 0, &table(0, 8)), &found(), FREE),
            Ok(true)
        );
        assert_eq!(state.kind, Some(ContestKind::Groups));
        assert_eq!(state.count, 4);
        assert_eq!(
            state.entrants[..4]
                .iter()
                .map(|entrant| entrant.team)
                .collect::<Vec<_>>(),
            (0..4).map(|place| team(0, place)).collect::<Vec<_>>()
        );
        assert_eq!(
            (state.stage, state.week, state.winner),
            (SEASON_END, KEY + 1, 0)
        );
        assert_eq!(state.season, 5, "the world's seasons ended, plus one");
        assert!(
            state
                .results
                .iter()
                .all(|result| result.winner == NO_ENTRANT)
        );
        assert_eq!(career.names, Some(default_names()), "k_names");
    }

    #[test]
    fn a_taken_slot_a_stranger_or_too_many_divisions_build_none() {
        let mut career = Career::new(&[groups_spec()], &[], team(0, 1));
        let mut state = PlayoffState {
            winner: 5,
            ..PlayoffState::default()
        };
        let taken = GroupsAt {
            euro_slot_taken: true,
            ..FREE
        };
        let own = table(0, 8);
        assert_eq!(
            state.groups_play_off(&mut career, (COUNTRY, 0, &own), &found(), taken),
            Ok(false)
        );
        assert_eq!(state.winner, 5, "left as it was");
        let many = ClubPlayOff {
            others: vec![1; EARLY_DIVISIONS + 1],
            ..found()
        };
        assert_eq!(
            state.groups_play_off(&mut career, (COUNTRY, 0, &own), &many, FREE),
            Ok(false)
        );
        assert!(career.simulated.is_empty(), "none simulated");
        let mut stranger = Career::new(&[groups_spec()], &[], team(0, 6));
        assert_eq!(
            state.groups_play_off(&mut stranger, (COUNTRY, 0, &own), &found(), FREE),
            Ok(false)
        );
        assert_eq!(state, PlayoffState::default(), "reset");
    }

    #[test]
    fn its_record_is_its_shape_s_over_the_template() {
        let mut state = PlayoffState {
            kind: Some(ContestKind::Groups),
            count: 3,
            week: 250,
            country: COUNTRY,
            ..PlayoffState::default()
        };
        for (entrant, team) in state.entrants.iter_mut().zip([0x1F01, 0x1F02, 0x1F03]) {
            entrant.team = team;
        }
        let stage = |ties, legs| KnockoutStage {
            ties,
            legs,
            level: StageLevel::ExtraTimePenalties,
        };
        let shape = GroupShape {
            groups: 2,
            members: 3,
            meetings: 2,
            qualified: 4,
            stages: vec![stage(2, StageLegs::Two), stage(1, StageLegs::One)],
        };
        let built = state.groups_record(&template(), &shape, (GROUPS_ID, &default_names()));
        let record = &built.record;
        assert_eq!(
            (built.country, built.names[0].as_str()),
            (COUNTRY, "PLAY-OFF")
        );
        assert_eq!(
            (record.comp_id, record.begin_month),
            (GROUPS_ID, 250u8.cast_signed())
        );
        assert_eq!(record.end_month, -1, "past the last week: 255");
        assert_eq!(
            (record.seed_reorder, record.seeding_type, record.menu_state),
            (1, 0, 0)
        );
        assert_eq!((record.play_each_team, record.stage_count), (2, 3));
        assert_eq!(
            record.stages,
            [3, 2, 3, 4, 0, 4, 2, 0, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 7]
        );
        assert_eq!(record.round_rules[0], 0);
        assert_eq!(record.round_rules[1], shape.stages[0].round_byte());
        assert_eq!(record.round_rules[2], shape.stages[1].round_byte());
        assert_eq!(record.round_rules[3..], [0; 3]);
        assert_eq!(record.seeds[..4], [[0x1F, 1], [0x1F, 2], [0x1F, 3], [0, 0]]);
        assert_eq!(record.seeds.len(), SEEDS);
        assert_eq!((record.substitutes, record.away_goals_mode), (0x35, 3));
        state.week = 10;
        let record = state.groups_record(&template(), &shape, (GROUPS_ID, &default_names()));
        // Two groups of three meeting twice: 6 days; the knockouts' 2 + 1.
        assert_eq!(record.record.end_month, 19);
        let four = GroupShape {
            members: 4,
            ..shape.clone()
        };
        let record = state.groups_record(&template(), &four, (GROUPS_ID, &default_names()));
        // Groups of four meeting twice: a round robin's 3 days each time, 6; the knockouts' 3.
        assert_eq!(record.record.end_month, 19);
        let five = GroupShape {
            members: 5,
            ..shape.clone()
        };
        let record = state.groups_record(&template(), &five, (GROUPS_ID, &default_names()));
        // Groups of five: a club rests each day, 5 days a meeting, 10; the knockouts' 3.
        assert_eq!(record.record.end_month, 23);
    }

    #[test]
    fn a_loaded_career_s_slot_gets_its_contest_of_groups_back() {
        let career = Career::new(&[groups_spec()], &["SCUDETTO"], team(0, 1));
        let mut state = PlayoffState {
            kind: Some(ContestKind::Spec),
            count: 4,
            ..PlayoffState::default()
        };
        let mut names = ContestNames {
            name: "BEFORE".to_owned(),
            short: "BEFORE".to_owned(),
        };
        let facts = (GROUPS_ID, Some(&career.rules), &default_names());
        assert_eq!(state.groups_slot(&template(), facts, &mut names), Ok(None));
        assert_eq!(names.name, "BEFORE", "no contest of groups: untouched");
        state.kind = Some(ContestKind::Groups);
        let record = state
            .groups_slot(&template(), facts, &mut names)
            .expect("read")
            .expect("its record");
        assert_eq!(names.name, "SCUDETTO", "k_names again");
        assert_eq!(record.names[0], "SCUDETTO");
        assert_eq!(record.record.stages[..3], [4, 2, 2]);
        let no_league = (GROUPS_ID, None, &default_names());
        assert_eq!(
            state.groups_slot(&template(), no_league, &mut names),
            Ok(None)
        );
        assert_eq!(names, default_names(), "the default without a league");
    }
}
