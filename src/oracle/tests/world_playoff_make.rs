//! The pack's knockouts' build (docs/PLAN.md M8 #6i5b: `PlayoffState::make`, `club_contest`)
//! against upstream's src/world_playoff.c `k_make_ex` and `spec_playoff` (static: the oracle's
//! accessors), World 2026-27's leagues as its tables state them: their play-offs made from
//! random final tables, the career club one of the entrants or not, the other divisions'
//! seasons simulated early.

use openswos_core::competition::league_playoffs::PlayoffRules;
use openswos_core::competition::rules_library::{
    ContestTable, KnockoutSeason, Knockouts, Levels, Promedio, Row, RulesError, Winners,
};
use openswos_core::competition::running::{RunningCompetition, StandingsRow};
use openswos_core::competition::table::Line;
use openswos_core::competition::world_playoff::{
    ClubContest, ContestCareer, ContestKind, EarlyRow, EarlySeasons, PlayedHost, PlayoffState,
    SEASON_END, StageTitles, TableRow, career_season,
};
use openswos_oracle::Oracle;
use openswos_oracle::play::Teams;
use openswos_oracle::season_end::SeasonTables;
use openswos_oracle::world_playoff::{
    EarlySeason, EarlySetup, Made, MakeOp, MakeSetup, TableRowSetup,
};
use openswos_world_rules_resource::{
    ContestNames, FixedTiers, PlayOffTexts, PlayoffLeague, PromedioClub, SecondTeam, WinnersLine,
};
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::strategy::ValueTree;

/// A byte of the tables' meaning none.
const NONE_BYTE: u8 = 0xFF;

/// A table's places a division takes in the team words' ordinals.
const DIVISION_PLACES: u16 = 24;

/// The bytes of a standings row in a competition image.
const ROW_BYTES: u16 = 18;

/// The contests' default names (World 2026-27's, upstream's `s_kName`, `s_kShort`).
const DEFAULT_NAME: &str = "PLAY-OFF";

/// The stages a contest is made as: a stage title's, a play-off of the league's end.
const STAGES: [u8; 4] = [0, 1, 2, SEASON_END];

/// League `index`'s play-off rules as World 2026-27's tables state them (its names among
/// them).
fn playoff_league(tables: &SeasonTables, index: usize) -> PlayoffLeague {
    let league = &tables.playoffs[index];
    let some = |byte: u8| (byte != NONE_BYTE).then_some(byte);
    PlayoffLeague {
        country: league.country,
        divisions: league.divisions,
        promoted: league.promoted.clone(),
        relegated: league.relegated.clone(),
        fixed_tiers: (league.italy != 0).then_some(FixedTiers {
            upper: league.serie_b,
            lower_first: league.group_first,
            lower_groups: league.groups,
        }),
        spec: league.spec.clone(),
        second_teams: league
            .seconds
            .iter()
            .map(|&[ordinal, first]| SecondTeam {
                ordinal,
                first: some(first),
            })
            .collect(),
        second_top: some(league.second_top),
        second_play_offs: league.second_flags & 1 != 0,
        second_leave_lowest: league.second_flags & 2 != 0,
        play_offs: league
            .names
            .iter()
            .map(|(name, short)| PlayOffTexts {
                name: name.clone(),
                short: short.clone(),
                then: None,
                rounds: vec![None; 12],
                record: None,
            })
            .collect(),
        combined: None,
        winners: Vec::<WinnersLine>::new(),
        promedio: tables
            .promedio
            .iter()
            .find(|(country, _)| *country == league.country)
            .map_or_else(Vec::new, |(_, clubs)| {
                clubs
                    .iter()
                    .map(|club| PromedioClub {
                        ordinal: club.ordinal,
                        points: [club.points_two, club.points_one],
                        matches: [club.matches_two, club.matches_one],
                    })
                    .collect()
            }),
    }
}

/// `country`'s levels as the groups file holds them, none for none.
fn levels(tables: &SeasonTables, country: u8) -> Option<Levels> {
    tables
        .groups
        .iter()
        .find(|league| league.country == country)
        .map(|league| Levels {
            first: league.levels.iter().map(|level| level.0).collect(),
        })
}

/// A case: the league (among those with a spec), the career club's division, its table's
/// figures (wins, goals for and against, the points' drop a place), the other tables
/// (`k_make_ex`'s, or the seasons simulated early: a division and its clubs), the play-off, the
/// stage, the career club (an entrant or a row by index, else a stranger), the world's seasons,
/// `spec_playoff` or `k_make_ex`.
#[derive(Debug, Clone)]
struct Case {
    league: usize,
    division: u8,
    lines: Vec<(u16, u16, u16, u16)>,
    others: Vec<(u8, u8)>,
    play_off: u8,
    stage: u8,
    pick: Option<usize>,
    seasons: u8,
    club_op: bool,
}

fn case() -> impl Strategy<Value = Case> {
    (
        any::<usize>(),
        any::<u8>(),
        vec((0..20u16, 0..60u16, 0..60u16, 0..4u16), 1..=26),
        vec(
            (any::<u8>(), prop_oneof![6 => 2..=24u8, 1 => 0..=26u8]),
            0..=3,
        ),
        prop_oneof![3 => 0..6u8, 1 => any::<u8>()],
        prop::sample::select(STAGES.to_vec()),
        prop_oneof![6 => any::<usize>().prop_map(Some), 1 => Just(None)],
        any::<u8>(),
        any::<bool>(),
    )
        .prop_map(
            |(league, division, lines, others, play_off, stage, pick, seasons, club_op)| Case {
                league,
                division,
                lines,
                others,
                play_off,
                stage,
                pick,
                seasons,
                club_op,
            },
        )
}

/// Division `division`'s table of `country` (its first global number `base`): `clubs` rows of
/// `lines`' figures in turn, the points falling by their drops.
fn table(
    country: u8,
    base: u16,
    division: u8,
    clubs: usize,
    lines: &[(u16, u16, u16, u16)],
) -> Vec<TableRow> {
    let mut points = 80u16;
    (0..clubs)
        .map(|place| {
            let (won, scored, conceded, drop) = lines[place % lines.len()];
            points = points.saturating_sub(drop);
            let slot =
                u16::from(division) * DIVISION_PLACES + u16::try_from(place).expect("32 places");
            TableRow {
                global: base.wrapping_add(slot),
                row: EarlyRow {
                    team: u16::from_be_bytes([country, slot.to_le_bytes()[0]]),
                    played: 30,
                    won,
                    drawn: 5,
                    lost: 5,
                    scored,
                    conceded,
                    points,
                },
            }
        })
        .collect()
}

/// A table's rows as a contest's table reads them.
fn contest_rows(table: &[TableRow]) -> Vec<Row> {
    table
        .iter()
        .map(|row| Row {
            team: row.row.team,
            glob: row.global,
            won: row.row.won,
            goals_for: row.row.scored,
            goals_against: row.row.conceded,
            points: row.row.points,
        })
        .collect()
}

/// A table's rows as upstream's setup.
fn row_setups(table: &[TableRow]) -> Vec<TableRowSetup> {
    table
        .iter()
        .map(|row| {
            let EarlyRow {
                team,
                played,
                won,
                drawn,
                lost,
                scored,
                conceded,
                points,
            } = row.row;
            TableRowSetup {
                global: row.global,
                row: [team, played, won, drawn, lost, scored, conceded, points],
            }
        })
        .collect()
}

/// `table`'s season, simulated early as division `division`: a league by place, row `n` club
/// `n`.
fn early_season(division: u16, table: &[TableRow]) -> EarlySeason {
    let mut competition = RunningCompetition::default();
    competition.set_num_teams(i16::try_from(table.len()).expect("26"));
    for (row, club) in table.iter().enumerate() {
        competition.set_row(
            row,
            StandingsRow {
                team: i32::try_from(row).expect("26"),
                line: Line {
                    played: club.row.played,
                    won: club.row.won,
                    drawn: club.row.drawn,
                    lost: club.row.lost,
                    goals_for: club.row.scored,
                    goals_against: club.row.conceded,
                    points: club.row.points,
                },
            },
        );
        competition.set_team_entry_offset(row, u16::try_from(row).expect("26") * ROW_BYTES);
    }
    EarlySeason {
        division,
        image: Box::new(*competition.image()),
        teams: Teams {
            selected: table
                .iter()
                .enumerate()
                .map(|(index, club)| (format!("T{index}").into_bytes(), club.global))
                .collect(),
            career: (b"CAREER".to_vec(), 0),
        },
        words: table.iter().map(|club| club.row.team).collect(),
    }
}

/// The career as a case has it: the league's rules, first global number and levels, the
/// library's state reset, the club, the world's seasons, the other divisions' tables; the names
/// set, the default ones.
struct Career {
    rules: PlayoffRules,
    base: u16,
    levels: Option<Levels>,
    knockouts: Knockouts,
    titles: StageTitles,
    promedio: Promedio,
    winners: Winners,
    club: u16,
    seasons: u8,
    early: Vec<(u8, Vec<TableRow>)>,
    names: Option<ContestNames>,
    defaults: ContestNames,
}

impl EarlySeasons for Career {
    type Error = RulesError;

    fn season(&mut self, division: u8) -> Result<Vec<TableRow>, RulesError> {
        Ok(self
            .early
            .iter()
            .find(|(early, _)| *early == division)
            .map(|(_, rows)| rows.clone())
            .unwrap_or_default())
    }

    fn league_cup_winner(&mut self) -> Result<Option<u16>, RulesError> {
        Ok(None)
    }
}

impl ContestCareer for Career {
    fn club(&self) -> u16 {
        self.club
    }

    fn seasons(&self) -> u8 {
        self.seasons
    }

    fn rules(&self, country: u8) -> Option<&PlayoffRules> {
        (country == self.rules.country().0).then_some(&self.rules)
    }

    fn default_names(&self) -> &ContestNames {
        &self.defaults
    }

    fn with_season<R>(
        &mut self,
        country: u8,
        state: &PlayoffState,
        f: impl FnOnce(&Knockouts, &PlayoffRules, &mut KnockoutSeason<'_>) -> R,
    ) -> Option<R> {
        if country != self.rules.country().0 {
            return None;
        }
        // The oracle's host answers none, as a reset state's does.
        let mut host = PlayedHost {
            state,
            titles: &self.titles,
            seasons: self.seasons,
        };
        let mut season = career_season(
            self.club,
            None,
            (&mut self.promedio, &mut self.winners),
            &mut host,
            self.base,
            self.levels.as_ref(),
        );
        Some(f(&self.knockouts, &self.rules, &mut season))
    }

    fn set_names(&mut self, names: ContestNames) {
        self.names = Some(names);
    }
}

/// Our state as upstream's, `result` the build's return.
fn as_made(result: i32, state: &PlayoffState, names: Option<&ContestNames>) -> Made {
    let count = usize::from(state.count);
    let mut round = [[0u8; 3]; 16];
    for (slot, tie) in round.iter_mut().zip(&state.round) {
        *slot = [tie.first, tie.second, tie.tie];
    }
    let mut rows = Box::new([[[0u16; 8]; 24]; 9]);
    for (table, kept) in rows.iter_mut().zip(&state.early_tables) {
        for (row, kept) in table.iter_mut().zip(&kept.rows) {
            *row = [
                kept.team,
                kept.played,
                kept.won,
                kept.drawn,
                kept.lost,
                kept.scored,
                kept.conceded,
                kept.points,
            ];
        }
    }
    Made {
        result,
        kind: ContestKind::byte(state.kind),
        count: state.count,
        contest: [state.country, state.play_off, state.stage, state.season],
        entrants: state.entrants[..count]
            .iter()
            .map(|entrant| {
                (
                    entrant.team,
                    entrant.global,
                    entrant.priority,
                    entrant.points,
                )
            })
            .collect(),
        winners: state.results.map(|result| result.winner),
        losers: state.results.map(|result| result.loser),
        ties: state.ties,
        round,
        parts: [
            state.first_game,
            state.skipped,
            state.part_end,
            state.more,
            state.week,
        ],
        early: EarlySetup {
            early: state.early,
            divisions: state.early_tables.map(|table| table.division),
            counts: state.early_tables.map(|table| table.count),
            rows,
        },
        names: names.map_or_else(Default::default, |names| {
            (
                names.name.clone().into_bytes(),
                names.short.clone().into_bytes(),
            )
        }),
    }
}

/// `case`'s build on both sides: whether it made a contest, with early tables kept.
fn made_alike(case: &Case) -> Result<(bool, bool), TestCaseError> {
    let mut oracle = Oracle::lock();
    let tables = oracle.world_2627_season_tables();
    let with_spec: Vec<usize> = (0..tables.playoffs.len())
        .filter(|&index| tables.playoffs[index].spec.is_some())
        .collect();
    let index = with_spec[case.league % with_spec.len()];
    let data = playoff_league(&tables, index);
    let country = data.country;
    let divisions = data.divisions.max(1);
    let play_offs = u8::try_from(data.play_offs.len()).unwrap_or(u8::MAX);
    let base = oracle.team_file_base(country);
    let division = case.division % divisions;
    let own = table(country, base, division, case.lines.len(), &case.lines);
    // `k_make_ex`'s other tables; `spec_playoff`'s every other division's season, its clubs
    // the others' in turn.
    let others: Vec<(u8, Vec<TableRow>)> = if case.club_op {
        (0..divisions)
            .filter(|&other| other != division)
            .map(|other| {
                let clubs = case
                    .others
                    .get(usize::from(other) % case.others.len().max(1))
                    .map_or(DIVISION_PLACES.to_le_bytes()[0] - 4, |&(_, clubs)| clubs);
                (
                    other,
                    table(country, base, other, usize::from(clubs), &case.lines),
                )
            })
            .collect()
    } else {
        case.others
            .iter()
            .map(|&(other, clubs)| {
                let other = other % divisions;
                let rows = table(country, base, other, usize::from(clubs), &case.lines);
                (other, rows)
            })
            .collect()
    };
    let play_off = if case.play_off < 6 {
        case.play_off % play_offs.saturating_add(1).max(1)
    } else {
        case.play_off
    };
    let mut career = Career {
        rules: PlayoffRules::of(data, base),
        base,
        levels: levels(&tables, country),
        knockouts: Knockouts::default(),
        titles: StageTitles::default(),
        promedio: Promedio::default(),
        winners: Winners::default(),
        club: 0,
        seasons: case.seasons,
        early: others.clone(),
        names: None,
        defaults: ContestNames {
            name: DEFAULT_NAME.to_owned(),
            short: DEFAULT_NAME.to_owned(),
        },
    };
    let own_rows = contest_rows(&own);
    let other_rows: Vec<(u8, Vec<Row>)> = others
        .iter()
        .map(|(other, rows)| (*other, contest_rows(rows)))
        .collect();
    let mut contest_tables = vec![ContestTable {
        division,
        rows: &own_rows,
    }];
    contest_tables.extend(
        other_rows
            .iter()
            .filter(|_| !case.club_op)
            .map(|(other, rows)| ContestTable {
                division: *other,
                rows,
            }),
    );
    // The club's play-off's entrants, the others' tables too (nine at most: a contest's ten).
    let all_tables: Vec<ContestTable<'_>> = std::iter::once(ContestTable {
        division,
        rows: &own_rows,
    })
    .chain(
        other_rows
            .iter()
            .filter(|(_, rows)| !rows.is_empty())
            .take(9)
            .map(|(other, rows)| ContestTable {
                division: *other,
                rows,
            }),
    )
    .collect();
    // The career club: an entrant of the play-off (by the library's resolution), a row, a
    // stranger.
    career.club = match case.pick {
        Some(pick) => {
            let entrants = career
                .with_season(
                    country,
                    &PlayoffState::default(),
                    |knockouts, rules, season| {
                        knockouts
                            .contest(rules.league(), season, &all_tables, i32::from(play_off))
                            .ok()
                            .flatten()
                            .map(|contest| {
                                contest
                                    .entrants()
                                    .iter()
                                    .map(|entrant| entrant.team)
                                    .collect::<Vec<u16>>()
                            })
                    },
                )
                .flatten()
                .unwrap_or_default();
            entrants
                .get(pick % entrants.len().max(1))
                .copied()
                .unwrap_or(own[pick % own.len()].row.team)
        }
        None => u16::from_be_bytes([country, NONE_BYTE]),
    };
    let mut state = PlayoffState::default();
    let (result, op) = if case.club_op {
        let made = match state.club_contest(&mut career, country, division, &own) {
            Ok(ClubContest::Groups(_)) => return Ok((false, false)),
            Ok(ClubContest::Made) => 1,
            Ok(ClubContest::None) | Err(RulesError::Check(_) | RulesError::ContestTables) => 0,
            Err(error) => return Err(TestCaseError::fail(format!("{error}"))),
        };
        let seasons = others
            .iter()
            .map(|(other, rows)| early_season(u16::from(*other), rows))
            .collect();
        (
            made,
            MakeOp::Club {
                division: i32::from(division),
                own: row_setups(&own),
                seasons,
            },
        )
    } else {
        let made = match state.make(
            &mut career,
            country,
            &contest_tables,
            i32::from(play_off),
            case.stage,
        ) {
            Ok(made) => i32::from(made),
            Err(RulesError::Check(_) | RulesError::ContestTables) => 0,
            Err(error) => return Err(TestCaseError::fail(format!("{error}"))),
        };
        (
            made,
            MakeOp::Make {
                tables: contest_tables
                    .iter()
                    .map(|table| {
                        (
                            i32::from(table.division),
                            table
                                .rows
                                .iter()
                                .map(|row| {
                                    [
                                        row.team,
                                        row.glob,
                                        row.won,
                                        row.goals_for,
                                        row.goals_against,
                                        row.points,
                                    ]
                                })
                                .collect(),
                        )
                    })
                    .collect(),
                play_off: i32::from(play_off),
                stage: i32::from(case.stage),
            },
        )
    };
    let setup = MakeSetup {
        country,
        club: career.club,
        seasons: case.seasons,
        op,
    };
    let theirs = oracle.world_playoff_make(&setup);
    let ours = as_made(result, &state, career.names.as_ref());
    prop_assert_eq!(&ours, &theirs, "{:?}", case);
    Ok((result != 0, state.early != 0))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn a_contest_is_made_as_upstream_makes_it(case in case()) {
        made_alike(&case)?;
    }
}

#[test]
fn some_contests_are_made() {
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let mut made = [0; 3];
    for _ in 0..256 {
        let case = case().new_tree(&mut runner).expect("a case").current();
        let (built, early) = made_alike(&case).expect("alike");
        if built {
            made[usize::from(case.club_op)] += 1;
        }
        if early {
            made[2] += 1;
        }
    }
    assert!(made.iter().all(|&count| count > 0), "made, early: {made:?}");
}
