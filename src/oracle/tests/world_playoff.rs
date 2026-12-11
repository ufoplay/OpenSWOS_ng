//! `openswos_core::competition::world_playoff`'s state and the season end's questions to it
//! against upstream's src/world_playoff.c (M8 #6i2). Random states (any kind, a few entrants'
//! team words, ties' winners and losers among them or none, this season's or another's, a
//! league of World 2026-27 with a spec or another country) asked random questions (a tie's
//! winner, the Italian contests', a stage title, a played tie, a played title): the answers
//! alike. And random early tables restored into a random league (its clubs' team words among a
//! few, a table's count past its rows): the competition after alike. Without upstream's
//! checkout the oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use openswos_core::competition::rules_library::KnockoutHost;
use openswos_core::competition::rules_library::{League, spec_at};
use openswos_core::competition::running::{RunningCompetition, StandingsRow};
use openswos_core::competition::table::{Line, TableTeams, TeamNumbers};
use openswos_core::competition::world_playoff::{
    ContestKind, ContestWinner, EARLY_ROWS, EarlyRow, EarlyTable, ItalianContest, PlayedHost,
    PlayoffState, StageTitle, StageTitles, TieResult,
};
use openswos_oracle::Oracle;
use openswos_oracle::play::Teams;
use openswos_oracle::world_playoff::{
    Answer, EARLY_DIVISIONS, ENTRANTS, EarlySetup, Query, QueryState, StageTitleSetup,
};
use proptest::collection::vec;
use proptest::prelude::*;
use std::sync::LazyLock;

/// No entrant (`NOC`).
const NOC: u8 = 0xFF;

/// [`ENTRANTS`] as a byte.
const ENTRANTS_BYTE: u8 = 32;

/// [`EARLY_DIVISIONS`] as a byte.
const EARLY_BYTE: u8 = 9;

/// [`EARLY_ROWS`] as a byte.
const EARLY_ROWS_BYTE: u8 = 24;

/// The team words the entrants and the questions take.
const WORDS: [u16; 6] = [0x0101, 0x0102, 0x0203, 0x0204, 0x1F05, 0x1F06];

/// A team word among a few.
fn word() -> impl Strategy<Value = u16> {
    prop::sample::select(WORDS.to_vec())
}

/// A tie's entrant: none now and then.
fn entrant() -> impl Strategy<Value = u8> {
    prop_oneof![1 => Just(NOC), 4 => 0..ENTRANTS_BYTE]
}

/// World 2026-27's leagues' countries with a spec, each its spec (the last of a country's, as
/// upstream's `playoffs_of` finds it).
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
    (0..4u8, 0..2u8, [word(), word()], any::<[u16; 2]>()).prop_map(
        |(season, done, teams, globals)| StageTitleSetup {
            season,
            done,
            teams,
            globals,
            play_off: 0,
        },
    )
}

/// A state of `countries`' (one of them or another): mostly a contest of a spec or of groups
/// built this season; the final's winner and loser now and then at the entrants' end.
fn state(countries: Vec<u8>) -> BoxedStrategy<QueryState> {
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
            (0..3u8, 0..3u8),
        ),
    )
        .prop_map(
            |(
                (kind, count, country, play_off, season, winner),
                (teams, mut winners, mut losers, titles, seasons, (final_winner, final_loser)),
            )| {
                let at_end = |pick: u8, random: u8| match pick {
                    0 => count,
                    1 => count.saturating_sub(1),
                    _ => random,
                };
                winners[0] = at_end(final_winner, winners[0]);
                losers[0] = at_end(final_loser, losers[0]);
                QueryState {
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
                }
            },
        )
        .boxed()
}

/// A question, mostly of play-off `play_off`.
fn query(play_off: u8) -> impl Strategy<Value = Query> {
    let index = prop_oneof![3 => Just(i32::from(play_off)), 1 => -1..6i32];
    prop_oneof![
        (index.clone(), -2..34i32).prop_map(|(play_off, tie)| Query::WinnerOf { play_off, tie }),
        (0..5i32).prop_map(Query::Italian),
        (-1..4i32).prop_map(Query::StageTitle),
        (index.clone(), word(), word()).prop_map(|(play_off, a, b)| Query::PlayedTie {
            play_off,
            a,
            b
        }),
        index.prop_map(Query::PlayedTitle),
    ]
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
        play_off: 0,
    });
    (state, titles)
}

/// A winner as upstream answers it.
fn winner_answer(winner: ContestWinner) -> Answer {
    match winner {
        ContestWinner::NoContest => Answer {
            result: -1,
            words: [0; 4],
        },
        ContestWinner::Playing => Answer::default(),
        ContestWinner::Decided(team) => Answer {
            result: 1,
            words: [team, 0, 0, 0],
        },
    }
}

/// Our answer to `query`, `spec` the state's play-off's.
fn answer(
    state: &PlayoffState,
    titles: &StageTitles,
    seasons: u8,
    spec: Option<&[u8]>,
    query: Query,
) -> Answer {
    let mut host = PlayedHost {
        state,
        titles,
        seasons,
    };
    match query {
        Query::WinnerOf { play_off, tie } => {
            winner_answer(state.winner_of(play_off, tie, seasons, spec))
        }
        Query::Italian(k) => {
            let contest = match k {
                1 => ItalianContest::UpperPlayOff,
                2 => ItalianContest::UpperPlayOut,
                3 => ItalianContest::LowerPlayOff,
                _ => return winner_answer(ContestWinner::NoContest),
            };
            winner_answer(state.italian_result(contest))
        }
        Query::StageTitle(stage) => match host.stage_title(stage) {
            None => Answer::default(),
            Some(([first, second], [third, fourth])) => Answer {
                result: 1,
                words: [first, second, third, fourth],
            },
        },
        Query::PlayedTie { play_off, a, b } => match host.played_tie(play_off, a, b) {
            None => Answer::default(),
            Some(winner) => Answer {
                result: 1,
                words: [winner, 0, 0, 0],
            },
        },
        Query::PlayedTitle(play_off) => match host.played_title(play_off) {
            None => Answer::default(),
            Some((champion, runner_up)) => Answer {
                result: 1,
                words: [champion, runner_up, 0, 0],
            },
        },
    }
}

/// `queries` of `setup` answered alike, `specs` World 2026-27's.
fn queries_alike(specs: &[(u8, Vec<u8>)], setup: &QueryState, queries: &[Query]) {
    let (state, titles) = ours(setup);
    let league = League {
        spec: specs
            .iter()
            .find(|(country, _)| *country == setup.country)
            .map(|(_, spec)| spec.clone()),
        ..League::default()
    };
    let spec = spec_at(&league, i32::from(setup.play_off)).expect("a sound spec");
    let mine: Vec<Answer> = queries
        .iter()
        .map(|&query| answer(&state, &titles, setup.seasons, spec, query))
        .collect();
    let theirs = Oracle::lock().world_playoff_queries(setup, queries);
    assert_eq!(mine, theirs, "{setup:?} {queries:?}");
}

/// The clubs' team words by identity.
struct Clubs<'a>(&'a [u16]);

impl TableTeams for Clubs<'_> {
    fn name(&self, identity: i32) -> Option<Vec<u8>> {
        Some(identity.to_string().into_bytes())
    }

    fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
        let word = *self.0.get(usize::try_from(identity).ok()?)?;
        Some(TeamNumbers { word, global: 0 })
    }
}

/// A league of `words`' clubs, row `n` club `n`, each line `lines`', the places `places`.
fn league(words: &[u16], lines: &[[u16; 7]], places: &[u16]) -> RunningCompetition {
    let mut competition = RunningCompetition::default();
    competition.set_num_teams(i16::try_from(words.len()).expect("a few"));
    for (row, line) in lines.iter().enumerate().take(words.len()) {
        let [played, won, drawn, lost, goals_for, goals_against, points] = *line;
        competition.set_row(
            row,
            StandingsRow {
                team: i32::try_from(row).expect("a few"),
                line: Line {
                    played,
                    won,
                    drawn,
                    lost,
                    goals_for,
                    goals_against,
                    points,
                },
            },
        );
    }
    for (place, &offset) in places.iter().enumerate() {
        competition.set_team_entry_offset(place, offset);
    }
    competition
}

/// `early`'s tables restored into `competition`, ours and upstream's alike.
fn restore_alike(
    early: &EarlySetup,
    words: &[u16],
    competition: &RunningCompetition,
    division: u16,
) {
    let mut state = PlayoffState {
        early: early.early,
        ..PlayoffState::default()
    };
    for (index, table) in state.early_tables.iter_mut().enumerate() {
        *table = EarlyTable {
            division: early.divisions[index],
            count: early.counts[index],
            rows: early.rows[index].map(|row| {
                let [team, played, won, drawn, lost, scored, conceded, points] = row;
                EarlyRow {
                    team,
                    played,
                    won,
                    drawn,
                    lost,
                    scored,
                    conceded,
                    points,
                }
            }),
        };
    }
    let mut mine = competition.clone();
    state
        .restore_early_table(division, &mut mine, &Clubs(words))
        .expect("known clubs");
    let teams = Teams {
        selected: (0..words.len())
            .map(|index| (format!("T{index}").into_bytes(), 0))
            .collect(),
        career: (b"CAREER".to_vec(), 0),
    };
    let theirs =
        Oracle::lock().world_playoff_restore(early, competition.image(), &teams, words, division);
    assert_eq!(mine.image(), &*theirs, "{early:?} {words:04X?} {division}");
}

/// Early tables: up to 10 (one past the room), their divisions among a few, their counts up to
/// past their rows (the last table's within its own: upstream reads past the state).
fn early() -> impl Strategy<Value = EarlySetup> {
    let row = (word(), any::<[u16; 7]>()).prop_map(|(team, figures)| {
        let [played, won, drawn, lost, scored, conceded, points] = figures;
        [team, played, won, drawn, lost, scored, conceded, points]
    });
    (
        0..=EARLY_BYTE + 1,
        prop::array::uniform9(0..4u8),
        prop::array::uniform9(0..30u8),
        vec(row, EARLY_DIVISIONS * EARLY_ROWS),
    )
        .prop_map(|(early, divisions, mut counts, rows)| {
            counts[EARLY_DIVISIONS - 1] = counts[EARLY_DIVISIONS - 1].min(EARLY_ROWS_BYTE);
            let mut tables = Box::new([[[0u16; 8]; EARLY_ROWS]; EARLY_DIVISIONS]);
            for (slot, row) in tables.iter_mut().flatten().zip(rows) {
                *slot = row;
            }
            EarlySetup {
                early,
                divisions,
                counts,
                rows: tables,
            }
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_season_end_s_questions_are_answered_as_upstream_answers_them(
        (setup, queries) in {
            let countries: Vec<u8> = SPECS.iter().map(|(country, _)| *country).collect();
            state(countries).prop_flat_map(|setup| {
                let play_off = setup.play_off;
                (Just(setup), vec(query(play_off), 1..12))
            })
        }
    ) {
        queries_alike(&SPECS, &setup, &queries);
    }

    #[test]
    fn an_early_table_is_restored_as_upstream_restores_it(
        early in early(),
        words in vec(word(), 2..=24),
        lines in vec(any::<[u16; 7]>(), 24),
        places in vec(0..24u16, 24),
        division in 0..4u16,
    ) {
        let places: Vec<u16> = places.iter().map(|place| place * 18).collect();
        restore_alike(&early, &words, &league(&words, &lines, &places), division);
    }
}

/// Every spec league's last round's last tie decided: its winner the SEASON WINNERS page's.
#[test]
fn a_spec_contest_s_final_is_found_in_each_league() {
    assert!(!SPECS.is_empty(), "World 2026-27's leagues with a spec");
    for (country, _) in SPECS.iter() {
        let setup = QueryState {
            kind: ContestKind::Spec as u8,
            count: 4,
            country: *country,
            play_off: 0,
            season: 1,
            winner: 0,
            teams: std::array::from_fn(|entrant| 0x0100 + u16::try_from(entrant).expect("32")),
            winners: std::array::from_fn(|tie| u8::try_from(tie % 4).expect("4")),
            losers: [NOC; ENTRANTS],
            titles: [StageTitleSetup::default(); 3],
            seasons: 0,
        };
        queries_alike(
            &SPECS,
            &setup,
            &[Query::WinnerOf {
                play_off: 0,
                tie: -1,
            }],
        );
    }
}
