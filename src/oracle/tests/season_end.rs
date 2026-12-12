//! `openswos_core::competition::league_playoffs::season_end` (with `team_pool`,
//! `league_groups`) against upstream's src/league_playoffs.c `LeaguePlayoffs_Decide` (with
//! src/team_pool.c, src/league_groups.c): World 2026-27's leagues as its tables state them
//! (their play-offs, promedio, groups, pools; each league's first global number this
//! process's), each division's final table random (its clubs the groups' sizes where the
//! league has groups), kept from a league image on both sides, the season's offsets random, the
//! career club among the clubs or not, its own contest random; the decision compared: the new
//! offsets, every place kept, the qualifiers' grid after its title champions, the pools'
//! states and the slots entering the groups, the Serie D cup's arrivals, the promotion
//! animations, the promedio's history, the SEASON WINNERS page, the top table. Without
//! upstream's checkout the oracle is not built and these tests are not either
//! (`tests/available.rs` says so).
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::CareerScalars;
use openswos_core::career::european_entries::Entrants;
use openswos_core::career::league_playoffs::champions_first;
use openswos_core::career::state::{
    CareerState, Contests, Markets, SeasonTotals, Teams as CareerTeams,
};
use openswos_core::competition::league_groups::{Entering, apply};
use openswos_core::competition::league_playoffs::season_end::{
    FinalTables, PlayedContests, SeasonEnd, SeasonEndState, decide,
};
use openswos_core::competition::league_playoffs::{PlayoffRules, StageBanks};
use openswos_core::competition::rules_library::PlayedTie;
use openswos_core::competition::running::{RunningCompetition, StandingsRow};
use openswos_core::competition::table::{Line, TableTeams, TeamNumbers};
use openswos_core::competition::team_pool::TeamPools;
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::knockouts::{PromedioSetup, WinnersSetup};
use openswos_oracle::play::Teams;
use openswos_oracle::season_end::{DecideSetup, Decided, GRID, PoolSetup, SeasonTables};
use openswos_world_rules_resource::{
    FixedTiers, GroupClub, GroupLeague, GroupLevel, PlayOffTexts, PlayoffLeague, PromedioClub,
    SecondTeam, TeamPool, WinnersLine,
};
use proptest::collection::vec;
use proptest::prelude::*;

/// World 2026-27's leagues with play-offs.
const LEAGUES: usize = 35;

/// The global numbers the season's tables hold here.
const GLOBALS: usize = 4096;

/// A division's clubs here, without groups.
const CLUBS: std::ops::RangeInclusive<u8> = 12..=22;

/// The career club's own contests' kinds (`WORLD_PLAYOFF_*`): none, the upper tier's play-out
/// and play-off, a group tie, the lower tier's play-off.
const KINDS: std::ops::RangeInclusive<u8> = 0..=4;

/// The upper tier's play-out (`WORLD_PLAYOFF_B_PLAYOUT`).
const B_PLAYOUT: u8 = 1;

/// The upper tier's play-off (`WORLD_PLAYOFF_B_PLAYOFF`).
const B_PLAYOFF: u8 = 2;

/// A group tie (`WORLD_PLAYOFF_GROUP_TIE`).
const GROUP_TIE: u8 = 3;

/// The lower tier's play-off (`WORLD_PLAYOFF_C_PLAYOFF`).
const C_PLAYOFF: u8 = 4;

/// A byte of none in upstream's tables.
const NONE_BYTE: u8 = 0xFF;

/// A club of a division: its slot's team word and global number, its line.
#[derive(Debug, Clone, Copy)]
struct Club {
    word: u16,
    global: u16,
    line: Line,
}

/// The core's view of a division's clubs: identity `n` its `n`th.
struct Division<'a>(&'a [Club]);

impl TableTeams for Division<'_> {
    fn name(&self, identity: i32) -> Option<Vec<u8>> {
        Some(identity.to_string().into_bytes())
    }

    fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
        let club = self.0.get(usize::try_from(identity).ok()?)?;
        Some(TeamNumbers {
            word: club.word,
            global: club.global,
        })
    }
}

/// `baked`'s league `index` as the play-offs file holds it (as World 2026-27's completion
/// writes it).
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

/// `country`'s league with groups as the groups file holds it, none for none.
fn group_league(tables: &SeasonTables, country: u8) -> Option<GroupLeague> {
    tables
        .groups
        .iter()
        .find(|league| league.country == country)
        .map(|league| GroupLeague {
            country,
            levels: league
                .levels
                .iter()
                .map(|(first, groups, sizes, name)| GroupLevel {
                    first: *first,
                    sizes: sizes[..usize::from(*groups)].to_vec(),
                    name: name.clone(),
                })
                .collect(),
            clubs: league
                .clubs
                .iter()
                .map(|&(slot, division, areas)| GroupClub {
                    slot,
                    division,
                    areas,
                })
                .collect(),
        })
}

/// The world's pools as the pools file holds them.
fn pools(tables: &SeasonTables) -> Vec<TeamPool> {
    tables
        .pools
        .iter()
        .map(|pool| TeamPool {
            country: pool.country,
            file: pool.file,
            roster: pool.roster.clone(),
            areas: pool.areas.clone(),
        })
        .collect()
}

/// Division `division`'s clubs: its group's size in `groups`, else `free`.
fn division_clubs(groups: Option<&GroupLeague>, division: u8, free: u8) -> u8 {
    groups
        .and_then(|league| {
            league.levels.iter().rev().find_map(|level| {
                let group = usize::from(division.checked_sub(level.first)?);
                level.sizes.get(group).copied()
            })
        })
        .unwrap_or(free)
}

/// A league image of `clubs` in table order, club `n` row `n` of identity `n`.
fn league_image(clubs: &[Club]) -> RunningCompetition {
    let mut competition = RunningCompetition::default();
    competition.set_num_teams(i16::try_from(clubs.len()).expect("a few"));
    for (place, club) in clubs.iter().enumerate() {
        competition.set_team_entry_offset(place, u16::try_from(place * 18).expect("a row"));
        competition.set_row(
            place,
            StandingsRow {
                team: i32::try_from(place).expect("a few"),
                line: club.line,
            },
        );
    }
    competition
}

/// `grid` after the title champions `champions` (`champions_first`: the career's cache empty,
/// as upstream's finds none of a champion outside the grid here).
fn grid_after(grid: [u16; GRID], champions: &[u16]) -> [u16; GRID] {
    let mut entrants = Entrants::fresh();
    for ((record, number), &team) in entrants
        .records
        .iter_mut()
        .zip(entrants.primary.iter_mut())
        .zip(&grid)
    {
        record[..2].copy_from_slice(&team.to_be_bytes());
        *number = team;
    }
    let state = CareerState {
        scalars: CareerScalars::default(),
        club: Box::new([0; CAREER_RECORD_LEN]),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: CareerTeams::default(),
        contests: Contests::default(),
        seasons: Vec::new().into(),
        world: Default::default(),
    };
    champions_first(&mut entrants, champions, &state, false);
    let mut after = [0u16; GRID];
    for (to, record) in after.iter_mut().zip(&entrants.records) {
        *to = u16::from_be_bytes([record[0], record[1]]);
    }
    assert_eq!(
        after[..],
        entrants.primary[..GRID],
        "the numbers moved with the records"
    );
    after
}

/// A case: the league, each division's clubs and lines, the season's offsets, the career club,
/// its contest, the league cup's winner, the play-offs held.
#[derive(Debug, Clone)]
struct Case {
    league: usize,
    lines: Vec<[u16; 4]>,
    sizes: Vec<u8>,
    offsets: Vec<(i8, i8)>,
    career: Option<usize>,
    kind: u8,
    winner: Option<usize>,
    entrants: [usize; 2],
    cup_winner: Option<usize>,
    test_held: bool,
}

fn case() -> impl Strategy<Value = Case> {
    (
        0..LEAGUES,
        vec(
            any::<[u16; 4]>().prop_map(|[won, goals_for, goals_against, points]| {
                [won % 30, goals_for % 90, goals_against % 90, points % 90]
            }),
            600,
        ),
        vec(CLUBS, 16),
        vec((0..=3i8, -1..=1i8), 600),
        proptest::option::of(0..600usize),
        KINDS,
        (
            proptest::option::of(0..600usize),
            [0..600usize, 0..600usize],
        ),
        proptest::option::of(0..600usize),
        any::<bool>(),
    )
        .prop_map(
            |(
                league,
                lines,
                sizes,
                offsets,
                career,
                kind,
                (winner, entrants),
                cup_winner,
                test_held,
            )| {
                Case {
                    league,
                    lines,
                    sizes,
                    offsets,
                    career,
                    kind,
                    winner,
                    entrants,
                    cup_winner,
                    test_held,
                }
            },
        )
}

/// The season end of `case` on both sides.
fn season_end(case: &Case) -> Result<(), TestCaseError> {
    let mut oracle = Oracle::lock();
    let tables = oracle.world_2627_season_tables();
    prop_assert_eq!(tables.playoffs.len(), LEAGUES);
    let data = playoff_league(&tables, case.league);
    let country = data.country;
    let base = oracle.team_file_base(country);
    let rules = PlayoffRules::of(data, base);
    let groups = group_league(&tables, country);
    let pools = pools(&tables);
    // The clubs, division by division.
    let mut divisions: Vec<Vec<Club>> = Vec::new();
    let mut slot: u16 = 0;
    for division in 0..rules.league().divisions {
        let free = case.sizes[usize::from(division) % case.sizes.len()];
        let clubs = division_clubs(groups.as_ref(), division, free);
        let mut table = Vec::new();
        for _ in 0..clubs {
            let [won, goals_for, goals_against, points] =
                case.lines[usize::from(slot) % case.lines.len()];
            table.push(Club {
                word: u16::from_be_bytes([country, slot.to_le_bytes()[0]]),
                global: base.wrapping_add(slot),
                line: Line {
                    played: 0,
                    won,
                    drawn: 0,
                    lost: 0,
                    goals_for,
                    goals_against,
                    points,
                },
            });
            slot += 1;
        }
        divisions.push(table);
    }
    let all: Vec<Club> = divisions.iter().flatten().copied().collect();
    let club = |pick: Option<usize>| pick.and_then(|index| all.get(index % (all.len() * 2)));
    let word = |pick: Option<usize>| club(pick).map_or(0, |club| club.word);
    let career = club(case.career);
    let (manager, career_global) = career.map_or((0, 0), |club| (club.word, club.global));
    let mut table = vec![0i8; GLOBALS];
    let mut scratch = vec![0i8; GLOBALS];
    for (index, club) in all.iter().enumerate() {
        let (offset, change) = case.offsets[index % case.offsets.len()];
        table[usize::from(club.global)] = offset;
        scratch[usize::from(club.global)] = offset + change;
    }
    let mut grid = [0u16; GRID];
    for (to, club) in grid.iter_mut().zip(&divisions[0]) {
        *to = club.word;
    }
    let winner = word(case.winner);
    let entrants = case.entrants.map(|index| all[index % all.len()].word);
    // Upstream.
    let setup = DecideSetup {
        country,
        divisions: divisions
            .iter()
            .map(|clubs| {
                let teams = Teams {
                    selected: clubs
                        .iter()
                        .enumerate()
                        .map(|(identity, club)| (identity.to_string().into_bytes(), club.global))
                        .collect(),
                    career: (b"CAREER".to_vec(), career_global),
                };
                let words = clubs.iter().map(|club| club.word).collect();
                (Box::new(*league_image(clubs).image()), teams, words)
            })
            .collect(),
        table: table.clone(),
        scratch: scratch.clone(),
        manager,
        career_global,
        test_held: case.test_held,
        played: (case.kind, winner, entrants),
        cup_winner: word(case.cup_winner),
        grid,
    };
    let theirs = oracle.decide(&setup);
    // The port.
    let mut finals = FinalTables::default();
    finals.begin();
    for (division, clubs) in divisions.iter().enumerate() {
        finals
            .keep_table(
                &league_image(clubs),
                &Division(clubs),
                u16::try_from(division).expect("16"),
            )
            .map_err(|error| TestCaseError::fail(error.to_string()))?;
    }
    let played = PlayedContests {
        cup_winner: word(case.cup_winner),
        lower_play_off: if case.kind == C_PLAYOFF { winner } else { 0 },
        upper_play_out: if case.kind == B_PLAYOUT { winner } else { 0 },
        upper_play_off: if case.kind == B_PLAYOFF { winner } else { 0 },
        group_tie: (case.kind == GROUP_TIE && winner != 0).then_some(PlayedTie {
            a: entrants[0],
            b: entrants[1],
            winner,
        }),
    };
    let mut state = SeasonEndState::default();
    let mut banks = StageBanks::default();
    let mut team_pools = TeamPools::new();
    let mut entering = Entering::new();
    let mut ours = scratch.clone();
    let decided = decide(
        SeasonEnd {
            rules: &rules,
            groups: groups.as_ref(),
            pools: &pools,
            base,
            manager,
            career_global,
            test_held: case.test_held,
            played,
            host: None,
        },
        &finals,
        (&mut state, &mut banks),
        (&mut team_pools, &mut entering),
        &table,
        &mut ours,
    )
    .map_err(|error| TestCaseError::fail(error.to_string()))?
    .expect("every division kept");
    prop_assume!(!decided.read_unplayed, "a round not played read");
    let all_groups: Vec<GroupLeague> = tables
        .groups
        .iter()
        .filter_map(|league| group_league(&tables, league.country))
        .collect();
    let bases: Vec<u16> = (0..=u8::MAX)
        .map(|country| oracle.team_file_base(country))
        .collect();
    let mut applied = ours.clone();
    let mut entering_after = entering.clone();
    apply(
        &all_groups,
        &|country: u8| bases[usize::from(country)],
        (&pools, &team_pools),
        &mut entering_after,
        &table,
        &mut applied,
    )
    .map_err(|error| TestCaseError::fail(error.to_string()))?;
    prop_assert!(entering_after.slots().is_empty(), "entering cleared");
    alike(
        &theirs,
        &Ours {
            scratch: &ours,
            decided: &decided,
            country,
            grid,
            state: &state,
            pools: &team_pools,
            entering: &entering,
            top: finals.top_table(),
            applied,
        },
    )
}

/// The port's side of a season end.
struct Ours<'a> {
    scratch: &'a [i8],
    decided: &'a openswos_core::competition::league_playoffs::season_end::Decision,
    country: u8,
    grid: [u16; GRID],
    state: &'a SeasonEndState,
    pools: &'a TeamPools,
    entering: &'a Entering,
    top: Vec<u16>,
    applied: Vec<i8>,
}

/// Both sides' season ends alike.
fn alike(theirs: &Decided, ours: &Ours<'_>) -> Result<(), TestCaseError> {
    prop_assert!(theirs.scratch == ours.scratch, "the new offsets");
    let places: Vec<(u8, u16, u16, i32, i32)> = ours
        .decided
        .places
        .iter()
        .map(|place| {
            (
                ours.country,
                u16::from(place.division),
                place.team,
                i32::try_from(place.place).expect("32"),
                i32::from(place.clubs),
            )
        })
        .collect();
    prop_assert_eq!(&theirs.places, &places, "the places kept");
    prop_assert_eq!(
        theirs.grid,
        grid_after(ours.grid, &ours.decided.champions),
        "the grid"
    );
    let arrivals: Vec<(u8, u16)> = ours
        .decided
        .swaps
        .iter()
        .map(|&(slot, _)| (ours.country, slot))
        .collect();
    prop_assert_eq!(&theirs.arrivals, &arrivals, "the arrivals");
    let career = ours.decided.career.unwrap_or(0);
    prop_assert_eq!(
        theirs.animations,
        (career < 0, career > 0),
        "the animations"
    );
    let promedio = &ours.state.promedio;
    prop_assert_eq!(
        &theirs.promedio,
        &PromedioSetup {
            init: u8::from(promedio.init),
            count: promedio.count,
            clubs: Box::new(
                promedio
                    .clubs
                    .map(|club| (club.glob, club.points, club.matches))
            ),
        },
        "the promedio"
    );
    let winners = &ours.state.winners;
    prop_assert_eq!(
        &theirs.winners,
        &WinnersSetup {
            season: winners.season,
            count: winners.count,
            fresh: winners.fresh,
            entries: winners
                .entries
                .map(|entry| (entry.kind, entry.index, entry.team)),
        },
        "the winners"
    );
    let pools: Vec<PoolSetup> = ours
        .pools
        .states()
        .iter()
        .map(|state| PoolSetup {
            country: state.country,
            queue: state.queue.clone(),
            map: state
                .map
                .iter()
                .map(|identity| identity.map_or(0, |identity| identity + 1))
                .collect(),
        })
        .collect();
    prop_assert_eq!(&theirs.pools, &pools, "the pools");
    prop_assert_eq!(
        &theirs.entering,
        ours.entering.slots(),
        "the slots entering"
    );
    prop_assert_eq!(&theirs.top, &ours.top, "the top table");
    prop_assert!(
        theirs.applied == ours.applied,
        "the new offsets after the groups"
    );
    Ok(())
}

proptest! {
    #[test]
    fn a_season_end_decides_as_upstream_s(case in case()) {
        season_end(&case)?;
    }
}
