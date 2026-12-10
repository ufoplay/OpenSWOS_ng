//! `openswos_core::competition::world_playoff`'s contests built at the league's end against
//! upstream's src/world_playoff.c (M8 #6i4): random specs of play-outs, placement play-offs and
//! others (entrants by place of the division or not, past the table now and then, a tie's
//! members past the entrants; any legs, host, level tie's rule, gap) over a random final table
//! and career club, a group's play-out and placement play-off built alike, their names World
//! 2026-27's level names; and random lower tiers (the club's group's table and the other two
//! simulated early, of 9 to 26 clubs, the league cup's winner one of their clubs, another or
//! none, before or after it is played early) built alike, the early tables kept alike. Without
//! upstream's checkout the oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use openswos_core::competition::rules_library::FixedTiers;
use openswos_core::competition::running::{RunningCompetition, StandingsRow};
use openswos_core::competition::table::Line;
use openswos_core::competition::world_playoff::{
    ContestKind, EARLY_ROWS, EarlyRow, EarlySeasons, FinalPlaces, PlayoffState, TableRow,
    group_placement, group_tie, level_name, lower_play_off,
};
use openswos_oracle::Oracle;
use openswos_oracle::play::Teams;
use openswos_oracle::world_playoff::{
    BuildSetup, Builder, Built, EARLY_DIVISIONS, EarlySeason, EarlySetup, TableRowSetup,
};
use openswos_world_rules_resource::{GroupLeague, GroupLevel};
use proptest::collection::vec;
use proptest::prelude::*;
use std::convert::Infallible;
use std::sync::LazyLock;

/// A group's play-out's name's text before its level's (World 2026-27's `group_play_out`).
const PLAY_OUT: &str = "PLAY-OUT ";

/// A placement play-off's (`group_placement`).
const PLAY_OFF: &str = "PLAY-OFF ";

/// A placement play-off's kind (the pack's 3).
const PLACEMENT_KIND: u8 = 3;

/// A play-out's kind (the pack's 4).
const PLAY_OUT_KIND: u8 = 4;

/// A standings row's bytes (a team entry's offset per place).
const ROW_BYTES: u16 = 18;

/// World 2026-27's leagues with levels of groups, each its levels as core reads them.
static GROUPS: LazyLock<Vec<GroupLeague>> = LazyLock::new(|| {
    Oracle::lock()
        .world_2627_season_tables()
        .groups
        .iter()
        .map(|league| GroupLeague {
            country: league.country,
            levels: league
                .levels
                .iter()
                .map(|(first, groups, sizes, name)| GroupLevel {
                    first: *first,
                    sizes: sizes[..usize::from(*groups)].to_vec(),
                    name: name.clone(),
                })
                .collect(),
            clubs: Vec::new(),
        })
        .collect()
});

/// A play-off's bytes: of kind `kind`, its entrants (source, division, place from 1), its
/// rounds (legs, host, level, gap, members).
type PlayOffSetup = (u8, Vec<(u8, u8, u8)>, Vec<(u8, u8, u8, u8, Vec<u8>)>);

/// A round: its legs, host, level tie's rule, gap, its ties' members (each below `entrants`,
/// now and then below 20 when `strays`).
fn round(
    ties: usize,
    entrants: u8,
    strays: bool,
) -> impl Strategy<Value = (u8, u8, u8, u8, Vec<u8>)> {
    let within = 0..entrants.max(1);
    let member = if strays {
        prop_oneof![4 => within, 1 => 0..20u8].boxed()
    } else {
        within.boxed()
    };
    (
        0..4u8,
        prop::sample::select(vec![0u8, 1, 0x81, 2]),
        0..5u8,
        prop_oneof![2 => Just(0u8), 1 => 1..3u8, 1 => 1..12u8],
        vec(member, 2 * ties),
    )
}

/// An entrant: mostly by place of `division` (else of the next or another source), its place
/// mostly within the table of `clubs` (else up to past a table of 24).
fn entrant(division: u8, clubs: u8) -> impl Strategy<Value = (u8, u8, u8)> {
    (
        prop_oneof![8 => Just(0u8), 1 => 1..9u8],
        prop_oneof![8 => Just(division), 1 => Just(division + 1)],
        prop_oneof![8 => 1..=clubs, 1 => 0..26u8],
    )
}

/// A play-off of `division`: a play-out (one round at least, up to 18 entrants), a placement
/// play-off (four entrants, rounds of two ties then one), or another kind.
fn play_off(division: u8, clubs: u8) -> impl Strategy<Value = PlayOffSetup> {
    prop_oneof![
        3 => (prop_oneof![6 => 2..=8u8, 1 => 1..=18u8], 1..3usize).prop_flat_map(move |(entrants, rounds)| {
            (
                vec(entrant(division, clubs), usize::from(entrants)),
                vec(round(4, entrants, true), rounds),
            )
                .prop_map(|(entrants, rounds)| (PLAY_OUT_KIND, entrants, rounds))
        }),
        2 => (
            vec(entrant(division, clubs), 4),
            round(2, 4, false),
            round(1, 4, false)
        )
            .prop_map(|(entrants, first, second)| (PLACEMENT_KIND, entrants, vec![first, second])),
        1 => (
            prop_oneof![Just(1u8), Just(2), Just(5), Just(9)],
            vec(entrant(division, clubs), 0..4)
        )
            .prop_flat_map(|(kind, entrants)| {
                let count = u8::try_from(entrants.len()).expect("a few");
                (Just(kind), Just(entrants), vec(round(2, count, false), 0..3))
            }),
    ]
}

/// The bytes of `play_offs`, closed by a 0.
fn spec_bytes(play_offs: &[PlayOffSetup]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (kind, entrants, rounds) in play_offs {
        bytes.extend([
            *kind,
            u8::try_from(entrants.len()).expect("a few"),
            u8::try_from(rounds.len()).expect("a few"),
            0,
            0,
            0,
        ]);
        for &(source, division, place) in entrants {
            bytes.extend([source, division, place, 0]);
        }
        for (legs, host, level, gap, members) in rounds {
            let ties = u8::try_from(members.len() / 2).expect("a few");
            bytes.extend([ties, *legs, *host, *level, 0, *gap]);
            bytes.extend(members);
        }
    }
    bytes.push(0);
    bytes
}

/// A group's contest's case: the league of groups (its index), the division, the spec, the
/// final table's team words and points, the career club's place (-1 none), the test's hold.
#[derive(Debug, Clone)]
struct GroupCase {
    league: usize,
    division: u8,
    spec: Vec<u8>,
    teams: Vec<u16>,
    points: Vec<u16>,
    mine: i32,
    test_held: bool,
}

/// A group's contest's case: the career club mostly at an entrant's place.
fn group_case() -> impl Strategy<Value = GroupCase> {
    let leagues = GROUPS.len();
    (0..leagues, 0..12u8, 4..=24u8).prop_flat_map(|(league, division, clubs)| {
        let count = i32::from(clubs);
        (
            vec(play_off(division, clubs), 1..4),
            vec(any::<u16>(), usize::from(clubs)),
            vec(
                prop_oneof![1 => 0..60u16, 3 => 30..33u16],
                usize::from(clubs),
            ),
            (
                prop::bool::weighted(0.8),
                any::<prop::sample::Index>(),
                -1..count,
            ),
            any::<bool>(),
        )
            .prop_map(
                move |(play_offs, teams, points, (pick, index, mine), test_held)| {
                    let places: Vec<i32> = play_offs
                        .iter()
                        .flat_map(|(_, entrants, _)| entrants.iter().map(|e| i32::from(e.2) - 1))
                        .collect();
                    let mine = if pick && !places.is_empty() {
                        places[index.index(places.len())]
                    } else {
                        mine
                    };
                    GroupCase {
                        league,
                        division,
                        spec: spec_bytes(&play_offs),
                        teams,
                        points,
                        mine: if mine < count { mine } else { -1 },
                        test_held,
                    }
                },
            )
    })
}

/// Ours as upstream's [`Built`]: `state` after a build that returned `result`, the names
/// `names` (upstream's own when ours built none).
fn as_built(result: bool, state: &PlayoffState, names: (Vec<u8>, Vec<u8>)) -> Built {
    let mut rows = Box::new([[[0u16; 8]; EARLY_ROWS]; EARLY_DIVISIONS]);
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
    Built {
        result: i32::from(result),
        kind: ContestKind::byte(state.kind),
        count: state.count,
        penalties: state.penalties,
        rules: state.rules,
        final_rules: state.final_rules,
        cup: state.cup,
        entrants: state.entrants[..usize::from(state.count)]
            .iter()
            .map(|e| {
                (
                    e.team, e.priority, e.points, e.won, e.scored, e.place, e.group,
                )
            })
            .collect(),
        early: EarlySetup {
            early: state.early,
            divisions: state.early_tables.map(|table| table.division),
            counts: state.early_tables.map(|table| table.count),
            rows,
        },
        tie_name: names.0,
        placement_name: names.1,
    }
}

/// `case`'s contest built by `builder`, ours and upstream's alike.
fn group_alike(case: &GroupCase, builder: Builder) {
    let league = &GROUPS[case.league];
    let places = FinalPlaces {
        teams: &case.teams,
        points: &case.points,
        mine: usize::try_from(case.mine).ok(),
    };
    let division = u16::from(case.division);
    let mut state = PlayoffState::default();
    let built = match builder {
        Builder::GroupTie => group_tie(&mut state, &case.spec, division, &places, case.test_held),
        Builder::Placement => group_placement(&mut state, &case.spec, division, &places),
        Builder::LowerPlayOff => unreachable!("a group's contest"),
    };
    let setup = BuildSetup {
        country: league.country,
        tiers: [0; 3],
        spec: case.spec.clone(),
        division,
        table: case
            .teams
            .iter()
            .zip(&case.points)
            .map(|(&team, &points)| TableRowSetup {
                global: 0,
                row: [team, 0, 0, 0, 0, 0, 0, points],
            })
            .collect(),
        mine: case.mine,
        test_held: case.test_held,
        seasons: Vec::new(),
        cup_winner: 0,
        early_cup_winner: 0,
    };
    let theirs = Oracle::lock().world_playoff_build(builder, &setup);
    let name = |what: &str| level_name(Some(league), division, what).into_bytes();
    let names = match (built, builder) {
        (true, Builder::GroupTie) => (name(PLAY_OUT), theirs.placement_name.clone()),
        (true, Builder::Placement) => (theirs.tie_name.clone(), name(PLAY_OFF)),
        _ => (theirs.tie_name.clone(), theirs.placement_name.clone()),
    };
    assert_eq!(as_built(built, &state, names), theirs, "{case:?}");
}

/// A lower tier's group's table of `clubs`: each club's team word (its group's and place's, the
/// cup winner's now and then), global number and figures.
fn group_table(group: u8, clubs: usize) -> impl Strategy<Value = Vec<TableRow>> {
    vec(
        (
            prop_oneof![4 => Just(None), 1 => Just(Some(0x0E00_u16)), 1 => any::<u16>().prop_map(Some)],
            any::<u16>(),
            0..20u16,
            0..60u16,
            0..60u16,
        ),
        clubs,
    )
    .prop_map(move |rows| {
        let mut points = 70u16;
        rows.into_iter()
            .enumerate()
            .map(|(place, (word, global, won, scored, drop))| {
                points = points.saturating_sub(drop % 5);
                TableRow {
                    global,
                    row: EarlyRow {
                        team: word.unwrap_or(
                            u16::from(group) << 8 | u16::try_from(place).expect("26"),
                        ),
                        played: 38,
                        won,
                        drawn: 3,
                        lost: 4,
                        scored,
                        conceded: 30,
                        points,
                    },
                }
            })
            .collect()
    })
}

/// A lower tier's case: the tiers, the division (the club's group's, or past them), the three
/// groups' tables, the career club's place (-1 none), the league cup's winner before and after
/// it is played early.
#[derive(Debug, Clone)]
struct LowerCase {
    tiers: FixedTiers,
    division: u8,
    tables: Vec<Vec<TableRow>>,
    mine: i32,
    cup_winner: u16,
    early_cup_winner: u16,
}

/// A lower tier's case.
fn lower_case() -> impl Strategy<Value = LowerCase> {
    (
        1..4u8,
        prop_oneof![6 => Just(3u8), 1 => Just(2u8)],
        prop_oneof![8 => 0..3u8, 1 => 3..4u8],
        [9..=26usize, 9..=26usize, 9..=26usize],
    )
        .prop_flat_map(|(lower_first, groups, group, clubs)| {
            let own = if group < 3 {
                clubs[usize::from(group)].min(24)
            } else {
                clubs[0]
            };
            let mut clubs = clubs;
            if group < 3 {
                clubs[usize::from(group)] = own;
            }
            let count = i32::try_from(own).expect("26");
            let winner = prop_oneof![
                2 => Just(0u16),
                1 => Just(0x0E00),
                2 => (0..3u16, 0..26u16).prop_map(|(group, place)| group << 8 | place),
            ];
            (
                Just((lower_first, groups, group)),
                group_table(0, clubs[0]),
                group_table(1, clubs[1]),
                group_table(2, clubs[2]),
                -1..count,
                winner.clone(),
                winner,
                any::<bool>(),
            )
        })
        .prop_map(
            |(
                (lower_first, groups, group),
                first,
                second,
                mut third,
                mine,
                cup_winner,
                early_cup_winner,
                level,
            )| {
                // The 11ths level now and then (their lot decides): the third group's as the
                // first's.
                if level && let (Some(eleventh), Some(other)) = (first.get(10), third.get_mut(10)) {
                    other.row.points = eleventh.row.points;
                    other.row.won = eleventh.row.won;
                    other.row.scored = eleventh.row.scored;
                }
                LowerCase {
                    tiers: FixedTiers {
                        upper: 0,
                        lower_first,
                        lower_groups: groups,
                    },
                    division: lower_first + group,
                    tables: vec![first, second, third],
                    mine,
                    cup_winner,
                    early_cup_winner,
                }
            },
        )
}

/// The other groups' seasons and the league cup, as a case has them.
struct Seasons<'a> {
    case: &'a LowerCase,
    winner: u16,
}

impl EarlySeasons for Seasons<'_> {
    type Error = Infallible;

    fn season(&mut self, division: u8) -> Result<Vec<TableRow>, Infallible> {
        let group = usize::from(division - self.case.tiers.lower_first);
        Ok(self.case.tables.get(group).cloned().unwrap_or_default())
    }

    fn league_cup_winner(&mut self) -> Result<Option<u16>, Infallible> {
        if self.winner == 0 {
            self.winner = self.case.early_cup_winner;
        }
        Ok((self.winner != 0).then_some(self.winner))
    }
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

/// `case`'s lower tier's play-off, ours and upstream's alike.
fn lower_alike(case: &LowerCase) {
    let own_group = usize::from(case.division - case.tiers.lower_first);
    let own: &[TableRow] = case
        .tables
        .get(own_group)
        .map_or(&case.tables[0], Vec::as_slice);
    let mut state = PlayoffState::default();
    let mut seasons = Seasons {
        case,
        winner: case.cup_winner,
    };
    let Ok(built) = lower_play_off(
        &mut state,
        &case.tiers,
        u16::from(case.division),
        own,
        usize::try_from(case.mine).ok(),
        &mut seasons,
    );
    let setup = BuildSetup {
        country: 0,
        tiers: [
            case.tiers.upper,
            case.tiers.lower_first,
            case.tiers.lower_groups,
        ],
        spec: vec![0],
        division: u16::from(case.division),
        table: row_setups(own),
        mine: case.mine,
        test_held: false,
        seasons: case
            .tables
            .iter()
            .enumerate()
            .map(|(group, table)| {
                let division = u16::from(case.tiers.lower_first) + u16::try_from(group).expect("3");
                early_season(division, table)
            })
            .collect(),
        cup_winner: case.cup_winner,
        early_cup_winner: case.early_cup_winner,
    };
    let theirs = Oracle::lock().world_playoff_build(Builder::LowerPlayOff, &setup);
    let names = (theirs.tie_name.clone(), theirs.placement_name.clone());
    assert_eq!(as_built(built, &state, names), theirs, "{case:?}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn a_group_s_play_out_is_built_as_upstream_builds_it(case in group_case()) {
        group_alike(&case, Builder::GroupTie);
    }

    #[test]
    fn a_group_s_placement_play_off_is_built_as_upstream_builds_it(case in group_case()) {
        group_alike(&case, Builder::Placement);
    }

    #[test]
    fn the_lower_tier_s_play_off_is_built_as_upstream_builds_it(case in lower_case()) {
        lower_alike(&case);
    }
}

/// World 2026-27's leagues of groups are there to name the levels.
#[test]
fn the_levels_have_names() {
    assert!(
        GROUPS
            .iter()
            .any(|league| league.levels.iter().any(|level| level.name.is_some())),
        "a named level"
    );
}
