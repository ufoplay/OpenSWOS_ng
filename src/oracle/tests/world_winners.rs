//! `openswos_core::competition::season_winners` against upstream's src/world_winners.c (M8
//! #6j2). Random games (a league viewed of a few clubs, the career club's row among them now
//! and then, its places, matches and progress; a stage bank of the titles' country or another,
//! its tables' 1sts among a few clubs; the career club's play-off of any kind, of a league of
//! World 2026-27 with a spec or another, its stage titles) asked random sources' winners this
//! season: the lines alike. Random records asked last season's winners, and their season
//! decided or reset. Without upstream's checkout the oracle is not built and these tests are
//! not either.
#![cfg(not(oracle_unavailable))]

use openswos_core::competition::league_playoffs::StageBanks;
use openswos_core::competition::rules_library::{
    CLUBS, LAST_TIES, LEADER, League, PLAYED_IN, Row, STAGE_TABLES, WINNER, WINNERS, Winners,
    WinnersEntry, spec_at,
};
use openswos_core::competition::running::{ROW_LEN, RunningCompetition, StandingsRow};
use openswos_core::competition::season_winners::{SeasonWinner, ThisSeason};
use openswos_core::competition::table::{Line, TableTeams, TeamNumbers};
use openswos_core::competition::world_playoff::{
    ContestKind, PlayoffState, StageTitle, StageTitles, TieResult,
};
use openswos_oracle::Oracle;
use openswos_oracle::knockouts::{BankSetup, WinnersSetup};
use openswos_oracle::play::Teams;
use openswos_oracle::world_playoff::{ENTRANTS, QueryState, StageTitleSetup};
use openswos_oracle::world_winners::{ThisSeasonSetup, WinnerLine};
use openswos_world_rules_resource::WinnersSource;
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use std::sync::LazyLock;

/// No entrant (`NOC`).
const NOC: u8 = 0xFF;

/// [`ENTRANTS`] as a byte.
const ENTRANTS_BYTE: u8 = 32;

/// The team words the games take.
const WORDS: [u16; 6] = [0x0801, 0x0802, 0x0803, 0x2B04, 0x2B05, 0x4906];

/// A team word not among them (a career club elsewhere).
const ELSEWHERE: u16 = 0x7F01;

/// A state championship's winner not known.
const NO_WINNER: u16 = 0xFFFF;

/// A team word among a few.
fn word() -> impl Strategy<Value = u16> {
    prop::sample::select(WORDS.to_vec())
}

/// A tie's entrant: none now and then.
fn entrant() -> impl Strategy<Value = u8> {
    prop_oneof![1 => Just(NOC), 4 => 0..ENTRANTS_BYTE]
}

/// World 2026-27's leagues' countries with a spec, each its spec (the last of a country's).
static SPECS: LazyLock<Vec<(u8, Vec<u8>)>> = LazyLock::new(|| {
    let tables = Oracle::lock().world_2627_season_tables();
    let mut specs: Vec<(u8, Vec<u8>)> = Vec::new();
    for league in &tables.playoffs {
        specs.retain(|(country, _)| *country != league.country);
        if let Some(spec) = &league.spec {
            specs.push((league.country, spec.clone()));
        }
    }
    specs
});

/// A stage title's setup.
fn title() -> impl Strategy<Value = StageTitleSetup> {
    (0..4u8, 0..2u8, [word(), word()], 0..5u8).prop_map(|(season, done, teams, play_off)| {
        StageTitleSetup {
            season,
            done,
            teams,
            globals: [0; 2],
            play_off,
        }
    })
}

/// The career club's play-off, of `countries`' (one of them or another).
fn contest(countries: Vec<u8>) -> impl Strategy<Value = QueryState> {
    (
        (
            prop_oneof![1 => 0..=7u8, 2 => 6..=7u8],
            0..=ENTRANTS_BYTE,
            prop_oneof![3 => prop::sample::select(countries), 1 => any::<u8>()],
            0..5u8,
            prop_oneof![1 => (0..4u8).prop_map(Some), 3 => Just(None)],
            prop_oneof![Just(0), word()],
        ),
        (
            vec(word(), ENTRANTS),
            vec(entrant(), ENTRANTS),
            vec(entrant(), ENTRANTS),
            [title(), title(), title()],
            prop_oneof![0..3u8, Just(u8::MAX)],
        ),
    )
        .prop_map(
            |(
                (kind, count, country, play_off, season, winner),
                (teams, winners, losers, titles, seasons),
            )| QueryState {
                kind,
                count,
                country,
                play_off,
                season: season.unwrap_or(seasons.wrapping_add(1)),
                winner,
                teams: teams.try_into().expect("32 entrants"),
                winners: winners.try_into().expect("32 ties"),
                losers: losers.try_into().expect("32 ties"),
                titles,
                seasons,
            },
        )
}

/// A stage bank of `country`'s or another's: its tables' 1sts among a few clubs.
fn bank(country: u8) -> impl Strategy<Value = BankSetup> {
    // Mostly in use, its tables mostly of clubs, their 1sts among two clubs: a club 1st of two
    // of them now and then (a title seed's double).
    let count = || prop_oneof![3 => 1..3u8, 1 => Just(0u8)];
    let leader = || prop::sample::select(WORDS[..2].to_vec());
    (
        prop_oneof![3 => Just(1u8), 1 => Just(0u8)],
        prop_oneof![3 => Just(country), 1 => any::<u8>()],
        any::<u8>(),
        [count(), count(), count(), count()],
        [leader(), leader(), leader(), leader()],
    )
        .prop_map(|(used, key, fresh, counts, leaders)| {
            let mut tables = Box::new([[[0; 6]; CLUBS]; STAGE_TABLES]);
            for (table, leader) in tables.iter_mut().zip(leaders) {
                table[0][0] = leader;
            }
            BankSetup {
                used,
                key,
                fresh,
                counts,
                tables,
                kept_division: 0,
                kept_count: 0,
                kept: Box::new([[0; 6]; CLUBS]),
            }
        })
}

/// A source, its play-offs and ties mostly ones a contest has.
fn source() -> impl Strategy<Value = WinnersSource> {
    let play_off = prop_oneof![4 => 0..5u8, 1 => any::<u8>()];
    let days = prop_oneof![4 => 0..8u8, 1 => Just(u8::MAX)];
    prop_oneof![
        1 => (0..5u8, any::<u8>()).prop_map(|(matches, index)| WinnersSource::Table { matches, index }),
        1 => (0..16u8, days.clone(), any::<u8>())
            .prop_map(|(table, days, index)| { WinnersSource::StageTable { table, days, index } }),
        1 => play_off
            .clone()
            .prop_map(|play_off| WinnersSource::PlayOff { play_off }),
        1 => (0..5u8, play_off.clone(), days).prop_map(|(stage, play_off, days)| {
            WinnersSource::StageTitle {
                stage,
                play_off,
                days,
            }
        }),
        3 => (0..4u8, play_off.clone())
            .prop_map(|(rule, play_off)| WinnersSource::TitleSeed { rule, play_off }),
        1 => (play_off, 0..34u8).prop_map(|(play_off, tie)| WinnersSource::Tie { play_off, tie }),
        1 => (0..5u8).prop_map(|contest| WinnersSource::Italian { contest }),
        1 => Just(WinnersSource::StateChampionship),
    ]
}

/// A league viewed: its rows' identities (the career club's, -1, now and then), their words,
/// matches, places; its count, progress and state championship's winner.
#[derive(Debug, Clone)]
struct Viewed {
    identities: Vec<i32>,
    words: Vec<u16>,
    played: Vec<u16>,
    places: Vec<usize>,
    count: i16,
    progress: u16,
    winner: u16,
}

/// A league viewed of 2 to 6 rows.
fn viewed() -> impl Strategy<Value = Viewed> {
    (2..=6usize).prop_flat_map(|rows| {
        (
            prop_oneof![2 => Just(None), 1 => (0..rows).prop_map(Some)],
            vec(word(), rows),
            vec(0..4u16, rows),
            Just((0..rows).collect::<Vec<_>>()).prop_shuffle(),
            -1..=i16::try_from(rows + 2).expect("a few"),
            0..8u16,
            prop_oneof![2 => Just(NO_WINNER), 1 => word()],
        )
            .prop_map(
                move |(career, words, played, places, count, progress, winner)| Viewed {
                    identities: (0..rows)
                        .map(|row| {
                            if Some(row) == career {
                                -1
                            } else {
                                i32::try_from(row).expect("a few")
                            }
                        })
                        .collect(),
                    words,
                    played,
                    places,
                    count,
                    progress,
                    winner,
                },
            )
    })
}

impl Viewed {
    /// The league as a competition.
    fn competition(&self) -> RunningCompetition {
        let mut competition = RunningCompetition::default();
        competition.set_num_teams(self.count);
        competition.set_league_match_progress(self.progress);
        competition.set_winner_team(self.winner);
        for (row, (&team, &played)) in self.identities.iter().zip(&self.played).enumerate() {
            competition.set_row(
                row,
                StandingsRow {
                    team,
                    line: Line {
                        played,
                        ..Line::default()
                    },
                },
            );
        }
        for (place, &row) in self.places.iter().enumerate() {
            competition
                .set_team_entry_offset(place, u16::try_from(row * ROW_LEN).expect("an offset"));
        }
        competition
    }
}

/// The selected teams' words by identity, the career club's record's for -1.
struct Clubs<'a> {
    words: &'a [u16],
    career: u16,
}

impl TableTeams for Clubs<'_> {
    fn name(&self, _identity: i32) -> Option<Vec<u8>> {
        None
    }

    fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
        let word = if identity < 0 {
            self.career
        } else {
            *self.words.get(usize::try_from(identity).ok()?)?
        };
        Some(TeamNumbers { word, global: 0 })
    }
}

/// `setup` as our state and stage titles.
fn ours(setup: &QueryState) -> (PlayoffState, StageTitles) {
    let mut state = PlayoffState {
        kind: ContestKind::of_byte(setup.kind).expect("a kind"),
        count: setup.count,
        country: setup.country,
        play_off: setup.play_off,
        season: setup.season,
        winner: setup.winner,
        ..PlayoffState::default()
    };
    for (entrant, &team) in state.entrants.iter_mut().zip(&setup.teams) {
        entrant.team = team;
    }
    for ((result, &winner), &loser) in state
        .results
        .iter_mut()
        .zip(&setup.winners)
        .zip(&setup.losers)
    {
        *result = TieResult {
            winner,
            loser,
            series: 0,
        };
    }
    let titles = setup.titles.map(|title| StageTitle {
        season: title.season,
        done: title.done,
        teams: title.teams,
        globals: title.globals,
        club_result: 0,
        play_off: title.play_off,
    });
    (state, titles)
}

/// `bank` as our banks: the first.
fn our_banks(bank: &BankSetup) -> StageBanks {
    let mut banks = StageBanks::default();
    let ours = banks.bank_mut(0);
    ours.used = bank.used;
    ours.key = bank.key;
    ours.fresh = bank.fresh;
    ours.counts = bank.counts;
    for (table, rows) in ours.tables.iter_mut().zip(bank.tables.iter()) {
        for (row, &[team, glob, won, goals_for, goals_against, points]) in
            table.iter_mut().zip(rows)
        {
            *row = Row {
                team,
                glob,
                won,
                goals_for,
                goals_against,
                points,
            };
        }
    }
    banks
}

/// Our line as upstream writes it: a team's name read back as its team.
fn line(winner: Option<SeasonWinner>) -> WinnerLine {
    match winner {
        None => WinnerLine::None,
        Some(SeasonWinner::Leader(identity)) => WinnerLine::Selected(identity),
        Some(SeasonWinner::Team(word)) => WinnerLine::Club(word),
        Some(SeasonWinner::InProgress) => WinnerLine::InProgress,
        Some(SeasonWinner::ToBePlayed) => WinnerLine::ToBePlayed,
    }
}

/// A game: the league viewed, the career club's record's word and its team word, the
/// play-off, the bank, the titles' country, the sources.
type Game = (
    Viewed,
    u16,
    u16,
    QueryState,
    BankSetup,
    u8,
    Vec<WinnersSource>,
);

/// A game, the titles' country mostly the play-off's.
fn game() -> impl Strategy<Value = Game> {
    let countries: Vec<u8> = SPECS.iter().map(|(country, _)| *country).collect();
    (
        viewed(),
        word(),
        prop_oneof![3 => word(), 1 => Just(ELSEWHERE)],
        contest(countries),
    )
        .prop_flat_map(|(viewed, career, manager, contest)| {
            let country = contest.country;
            (
                Just(viewed),
                Just(career),
                Just(manager),
                Just(contest),
                bank(country),
                prop_oneof![3 => Just(country), 1 => any::<u8>()],
                vec(source(), 1..10),
            )
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_title_s_winner_this_season_is_upstream_s(
        (viewed, career, manager, contest, bank, country, sources) in game()
    ) {
        let competition = viewed.competition();
        let (state, titles) = ours(&contest);
        let league = League {
            spec: SPECS
                .iter()
                .find(|(country, _)| *country == contest.country)
                .map(|(_, spec)| spec.clone()),
            ..League::default()
        };
        let spec = spec_at(&league, i32::from(contest.play_off)).expect("a sound spec");
        let banks = our_banks(&bank);
        let teams = Clubs {
            words: &viewed.words,
            career,
        };
        let this_season = ThisSeason {
            viewed: &competition,
            teams: &teams,
            country,
            manager,
            banks: &banks,
            contest: &state,
            spec,
            titles: &titles,
            seasons: contest.seasons,
        };
        let mine: Vec<WinnerLine> = sources
            .iter()
            .map(|&source| line(this_season.winner(source)))
            .collect();
        let theirs = upstream_lines(&(viewed, career, manager, contest, bank, country, sources.clone()));
        prop_assert_eq!(mine, theirs, "{:?}", sources);
    }
}

/// Upstream's lines of `game`.
fn upstream_lines(game: &Game) -> Vec<WinnerLine> {
    let (viewed, career, manager, contest, bank, country, sources) = game;
    let setup = ThisSeasonSetup {
        viewed: Box::new(*viewed.competition().image()),
        teams: Teams {
            selected: viewed.words.iter().map(|_| (b"CLUB".to_vec(), 0)).collect(),
            career: (b"CAREER".to_vec(), 0),
        },
        words: viewed.words.clone(),
        career_word: *career,
        manager: *manager,
        bank: bank.clone(),
        contest: contest.clone(),
        clubs: WORDS.to_vec(),
    };
    let texts: Vec<String> = sources.iter().map(ToString::to_string).collect();
    Oracle::lock().world_winners_this_season(&setup, *country, &texts)
}

#[test]
fn the_games_reach_every_kind_of_line() {
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let mut kinds = [0usize; 5];
    for _ in 0..256 {
        let game = game().new_tree(&mut runner).expect("a game").current();
        for line in upstream_lines(&game) {
            let kind = match line {
                WinnerLine::None => 0,
                WinnerLine::Selected(_) => 1,
                WinnerLine::Club(_) => 2,
                WinnerLine::InProgress => 3,
                WinnerLine::ToBePlayed => 4,
            };
            kinds[kind] += 1;
        }
    }
    assert!(kinds.iter().all(|&count| count > 0), "{kinds:?}");
}

/// A record: its season, count (past the entries now and then), freshness, entries of the
/// page's types among a few indices and clubs.
fn record() -> impl Strategy<Value = WinnersSetup> {
    let kind = prop_oneof![
        Just(PLAYED_IN),
        Just(LEADER),
        Just(WINNER),
        (0..3u8).prop_map(|play_off| LAST_TIES | play_off),
    ];
    (
        0..4u8,
        0..=u8::try_from(WINNERS).expect("40"),
        0..2u8,
        vec((kind, 0..4u8, word()), WINNERS),
    )
        .prop_map(|(season, count, fresh, entries)| WinnersSetup {
            season,
            count,
            fresh,
            entries: entries.try_into().expect("40 entries"),
        })
}

/// `record` as ours.
fn our_record(record: &WinnersSetup) -> Winners {
    Winners {
        season: record.season,
        count: record.count,
        fresh: record.fresh,
        entries: record
            .entries
            .map(|(kind, index, team)| WinnersEntry { kind, index, team }),
    }
}

/// A last season's source: a play-off's, a tie's, a table's among a few indices, or another.
fn last_source() -> impl Strategy<Value = WinnersSource> {
    prop_oneof![
        (0..5u8).prop_map(|play_off| WinnersSource::PlayOff { play_off }),
        (0..5u8, 0..5u8, 0..8u8).prop_map(|(stage, play_off, days)| WinnersSource::StageTitle {
            stage,
            play_off,
            days
        }),
        (0..4u8, 0..5u8).prop_map(|(rule, play_off)| WinnersSource::TitleSeed { rule, play_off }),
        (prop_oneof![0..3u8, 0x80..0x83u8], 0..5u8)
            .prop_map(|(play_off, tie)| WinnersSource::Tie { play_off, tie }),
        (0..5u8, 0..5u8).prop_map(|(matches, index)| WinnersSource::Table { matches, index }),
        (0..5u8, 0..5u8, 0..5u8).prop_map(|(table, days, index)| WinnersSource::StageTable {
            table,
            days,
            index
        }),
        (0..4u8).prop_map(|contest| WinnersSource::Italian { contest }),
        Just(WinnersSource::StateChampionship),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn last_season_s_winners_are_upstream_s(
        record in record(),
        sources in vec(last_source(), 1..10),
    ) {
        let ours = our_record(&record);
        let mine: Vec<Option<u16>> = sources.iter().map(|&source| ours.last_season(source)).collect();
        let texts: Vec<String> = sources.iter().map(ToString::to_string).collect();
        let theirs = Oracle::lock().world_winners_last_season(&record, &WORDS, &texts);
        prop_assert_eq!(mine, theirs, "{:?}", texts);
    }

    #[test]
    fn the_record_s_season_is_upstream_s(
        record in record(),
        seasons in prop_oneof![0..4u8, Just(u8::MAX)],
        reset in any::<bool>(),
    ) {
        let mut ours = our_record(&record);
        let known_before = ours.last_known(seasons);
        if reset {
            ours.reset();
        } else {
            ours.season_decided(seasons);
        }
        let theirs = Oracle::lock().world_winners_season(&record, seasons, reset);
        prop_assert_eq!(known_before, theirs.known_before);
        prop_assert_eq!(ours.last_known(seasons), theirs.known_after);
        prop_assert_eq!(ours, our_record(&theirs.record));
    }
}

#[test]
fn a_title_seed_without_its_play_off_crowns_the_club_that_won_both_tournaments() {
    let viewed = Viewed {
        identities: vec![0, 1],
        words: WORDS[..2].to_vec(),
        played: vec![1, 1],
        places: vec![0, 1],
        count: 2,
        progress: 4,
        winner: NO_WINNER,
    };
    let contest = QueryState {
        kind: 0,
        count: 0,
        country: 8,
        play_off: 0,
        season: 0,
        winner: 0,
        teams: [0; ENTRANTS],
        winners: [NOC; ENTRANTS],
        losers: [NOC; ENTRANTS],
        titles: [StageTitleSetup::default(); 3],
        seasons: 2,
    };
    let mut tables = Box::new([[[0; 6]; CLUBS]; STAGE_TABLES]);
    for (table, leader) in tables
        .iter_mut()
        .zip([WORDS[2], WORDS[3], WORDS[4], WORDS[2]])
    {
        table[0][0] = leader;
    }
    let bank = BankSetup {
        used: 1,
        key: 8,
        fresh: 0b1011,
        counts: [2, 2, 0, 2],
        tables,
        kept_division: 0,
        kept_count: 0,
        kept: Box::new([[0; 6]; CLUBS]),
    };
    let sources = vec![
        WinnersSource::TitleSeed {
            rule: 1,
            play_off: 0,
        },
        WinnersSource::TitleSeed {
            rule: 2,
            play_off: 0,
        },
    ];
    let game: Game = (viewed, WORDS[0], WORDS[0], contest, bank, 8, sources);
    // Rule 1: tables 0 and 3, one club 1st of both; rule 2: tables 0 and 1, not.
    assert_eq!(
        upstream_lines(&game),
        [WinnerLine::Club(WORDS[2]), WinnerLine::ToBePlayed]
    );
    let (viewed, career, manager, contest, bank, country, sources) = game;
    let competition = viewed.competition();
    let (state, titles) = ours(&contest);
    let banks = our_banks(&bank);
    let teams = Clubs {
        words: &viewed.words,
        career,
    };
    let this_season = ThisSeason {
        viewed: &competition,
        teams: &teams,
        country,
        manager,
        banks: &banks,
        contest: &state,
        spec: None,
        titles: &titles,
        seasons: contest.seasons,
    };
    let mine: Vec<WinnerLine> = sources
        .iter()
        .map(|&source| line(this_season.winner(source)))
        .collect();
    assert_eq!(mine, [WinnerLine::Club(WORDS[2]), WinnerLine::ToBePlayed]);
}
