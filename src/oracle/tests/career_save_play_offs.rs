//! The career save's play-off sections (M8 #6k1; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `world_playoff`, `stage_titles`,
//! `season_winners`, `league_stages`, `promedio`): ours' writer against upstream's over the same
//! parts, ours' loader against upstream's of the same sections in upstream's save.
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::{
    CareerSave, CareerSaveFormat, LeagueStage, Promedio as SavedPromedio, SeasonWinners,
    StageTitles as SavedTitles, WorldPlayoff,
};
use openswos_common::{Exporter, Importer};
use openswos_core::career::save::play_offs::{
    league_stages, load_league_stages, load_play_off, load_promedio, load_season_winners,
    load_stage_titles, play_off, promedio, season_winners, stage_titles,
};
use openswos_core::competition::league_playoffs::{STAGE_BANKS, StageBanks};
use openswos_core::competition::rules_library::{
    CLUBS, PROMEDIO_CLUBS, Promedio, PromedioClub, Row, STAGE_TABLES, StageBank, WINNERS, Winners,
    WinnersEntry,
};
use openswos_core::competition::world_playoff::{
    ContestKind, EARLY_DIVISIONS, EARLY_ROWS, ENTRANTS, EarlyRow, EarlyTable, Entrant,
    PlayoffState, ROUND_TIES, RoundTie, STAGES, StageTitle, StageTitles, TIES, TieResult,
};
use openswos_oracle::Oracle;
use openswos_oracle::knockouts::{BankSetup, PromedioSetup, RowSetup, WinnersSetup};
use openswos_oracle::play_off_save::PlayOffParts;
use openswos_oracle::world_playoff::{EarlySetup, TitleAfter};
use openswos_oracle::world_playoff_hooks::PlayState;
use proptest::collection::vec;
use proptest::prelude::*;

/// The cases each property runs: each a whole save written or loaded.
const CASES: u32 = 64;

/// The contests' kinds' bytes (none, then each kind).
const KINDS: std::ops::RangeInclusive<u8> = 0..=7;

// --- Ours as upstream's -------------------------------------------------------------------

/// Our contest's state as upstream's.
fn play_state(state: &PlayoffState) -> PlayState {
    let entrants = |field: fn(&Entrant) -> u16| state.entrants.map(|entrant| field(&entrant));
    let bytes = |field: fn(&Entrant) -> u8| state.entrants.map(|entrant| field(&entrant));
    let mut round = [[0u8; 3]; ROUND_TIES];
    for (slot, tie) in round.iter_mut().zip(&state.round) {
        *slot = [tie.first, tie.second, tie.tie];
    }
    PlayState {
        kind: ContestKind::byte(state.kind),
        count: state.count,
        penalties: state.penalties,
        rules: state.rules,
        final_rules: state.final_rules,
        teams: entrants(|entrant| entrant.team),
        priorities: bytes(|entrant| entrant.priority),
        points: entrants(|entrant| entrant.points),
        won: entrants(|entrant| entrant.won),
        scored: entrants(|entrant| entrant.scored),
        places: bytes(|entrant| entrant.place),
        groups: bytes(|entrant| entrant.group),
        cup: state.cup,
        ties: state.ties,
        round,
        winner: state.winner,
        country: state.country,
        play_off: state.play_off,
        stage: state.stage,
        season: state.season,
        week: state.week,
        winners: state.results.map(|result| result.winner),
        losers: state.results.map(|result| result.loser),
        globals: entrants(|entrant| entrant.global),
        first_game: state.first_game,
        skipped: state.skipped,
        part_end: state.part_end,
        more: state.more,
        series: state.results.map(|result| result.series),
    }
}

/// Our contest's early tables as upstream's.
fn early_setup(state: &PlayoffState) -> EarlySetup {
    let mut rows = Box::new([[[0u16; 8]; EARLY_ROWS]; EARLY_DIVISIONS]);
    for (table, ours) in rows.iter_mut().zip(&state.early_tables) {
        for (row, ours) in table.iter_mut().zip(&ours.rows) {
            *row = [
                ours.team,
                ours.played,
                ours.won,
                ours.drawn,
                ours.lost,
                ours.scored,
                ours.conceded,
                ours.points,
            ];
        }
    }
    EarlySetup {
        early: state.early,
        divisions: state.early_tables.map(|table| table.division),
        counts: state.early_tables.map(|table| table.count),
        rows,
    }
}

/// Our stage titles as upstream's.
fn title_setups(titles: &StageTitles) -> [TitleAfter; 3] {
    titles.map(|title| {
        (
            title.season,
            title.done,
            title.teams,
            title.globals,
            title.club_result,
            title.play_off,
        )
    })
}

/// Our row as upstream's.
fn row_setup(row: &Row) -> RowSetup {
    [
        row.team,
        row.glob,
        row.won,
        row.goals_for,
        row.goals_against,
        row.points,
    ]
}

/// Our banks as upstream's.
fn bank_setups(banks: &StageBanks) -> Vec<BankSetup> {
    banks
        .banks()
        .iter()
        .cloned()
        .chain(std::iter::repeat_with(StageBank::default))
        .take(STAGE_BANKS)
        .map(|bank| BankSetup {
            used: bank.used,
            key: bank.key,
            fresh: bank.fresh,
            counts: bank.counts,
            tables: Box::new(bank.tables.map(|table| table.map(|row| row_setup(&row)))),
            kept_division: bank.kept_division,
            kept_count: bank.kept_count,
            kept: Box::new(bank.kept.map(|row| row_setup(&row))),
        })
        .collect()
}

/// Our promedio history as upstream's.
fn promedio_setup(history: &Promedio) -> PromedioSetup {
    PromedioSetup {
        init: u8::from(history.init),
        count: history.count,
        clubs: Box::new(
            history
                .clubs
                .map(|club| (club.glob, club.points, club.matches)),
        ),
    }
}

/// Our SEASON WINNERS record as upstream's.
fn winners_setup(winners: &Winners) -> WinnersSetup {
    WinnersSetup {
        season: winners.season,
        count: winners.count,
        fresh: winners.fresh,
        entries: winners
            .entries
            .map(|entry| (entry.kind, entry.index, entry.team)),
    }
}

/// Our parts.
#[derive(Debug, Clone)]
struct Parts {
    /// The career club's play-off.
    play_off: PlayoffState,
    /// The stage titles.
    titles: StageTitles,
    /// The stage tables.
    banks: StageBanks,
    /// The promedio's history.
    promedio: Promedio,
    /// The SEASON WINNERS page's record.
    winners: Winners,
}

impl Parts {
    /// As upstream's.
    fn setup(&self) -> PlayOffParts {
        PlayOffParts {
            state: play_state(&self.play_off),
            early: early_setup(&self.play_off),
            titles: title_setups(&self.titles),
            banks: bank_setups(&self.banks),
            promedio: promedio_setup(&self.promedio),
            winners: winners_setup(&self.winners),
        }
    }
}

// --- Our parts ----------------------------------------------------------------------------

/// An entrant, anything.
fn entrant() -> impl Strategy<Value = Entrant> {
    (any::<[u16; 5]>(), any::<[u8; 3]>()).prop_map(
        |([team, points, won, scored, global], [priority, place, group])| Entrant {
            team,
            priority,
            points,
            won,
            scored,
            place,
            group,
            global,
        },
    )
}

/// An early table: its count past its rows now and then.
fn early_table() -> impl Strategy<Value = EarlyTable> {
    (any::<u8>(), 0..=26u8, vec(any::<[u16; 8]>(), EARLY_ROWS)).prop_map(
        |(division, count, rows)| {
            let mut table = EarlyTable {
                division,
                count,
                ..EarlyTable::default()
            };
            for (row, &[team, played, won, drawn, lost, scored, conceded, points]) in
                table.rows.iter_mut().zip(&rows)
            {
                *row = EarlyRow {
                    team,
                    played,
                    won,
                    drawn,
                    lost,
                    scored,
                    conceded,
                    points,
                };
            }
            table
        },
    )
}

/// A contest of any kind (none now and then), its counts within their storage (upstream's
/// writer reads them unchecked), the rest anything.
fn contest() -> impl Strategy<Value = PlayoffState> {
    (
        (
            prop_oneof![1 => Just(0u8), 6 => KINDS],
            0..=u8::try_from(ENTRANTS).expect("a few"),
            0..=u8::try_from(ROUND_TIES).expect("a few"),
            0..=u8::try_from(EARLY_DIVISIONS).expect("a few"),
            any::<[u8; 5]>(),
            any::<u16>(),
            any::<[u8; 9]>(),
        ),
        vec(entrant(), ENTRANTS),
        vec(any::<[u8; 3]>(), ROUND_TIES),
        vec(early_table(), EARLY_DIVISIONS),
        vec(any::<[u8; 3]>(), TIES),
    )
        .prop_map(
            |(
                (kind, count, ties, early, [penalties, rules, final_rules, cup, _], winner, spec),
                entrants,
                round,
                tables,
                results,
            )| {
                let [
                    country,
                    play_off,
                    stage,
                    season,
                    week,
                    first_game,
                    skipped,
                    part_end,
                    more,
                ] = spec;
                let mut state = PlayoffState {
                    kind: ContestKind::of_byte(kind).expect("a kind"),
                    count,
                    penalties,
                    rules,
                    final_rules,
                    cup,
                    ties,
                    early,
                    winner,
                    country,
                    play_off,
                    stage,
                    season,
                    week,
                    first_game,
                    skipped,
                    part_end,
                    more,
                    ..PlayoffState::default()
                };
                state.entrants.copy_from_slice(&entrants);
                state.early_tables.copy_from_slice(&tables);
                for (tie, &[first, second, index]) in state.round.iter_mut().zip(&round) {
                    *tie = RoundTie {
                        first,
                        second,
                        tie: index,
                    };
                }
                for (result, &[winner, loser, series]) in state.results.iter_mut().zip(&results) {
                    *result = TieResult {
                        winner,
                        loser,
                        series,
                    };
                }
                state
            },
        )
}

/// The stage titles: decided mostly not, anything else.
fn titles() -> impl Strategy<Value = StageTitles> {
    vec(
        (
            any::<u8>(),
            prop_oneof![4 => Just(0u8), 2 => Just(1u8), 1 => any::<u8>()],
            any::<[u16; 4]>(),
            any::<i8>(),
            any::<u8>(),
        ),
        STAGES,
    )
    .prop_map(|titles| {
        let mut all = StageTitles::default();
        for (title, &(season, done, [champion, runner_up, first, second], club_result, play_off)) in
            all.iter_mut().zip(&titles)
        {
            *title = StageTitle {
                season,
                done,
                teams: [champion, runner_up],
                globals: [first, second],
                club_result,
                play_off,
            };
        }
        all
    })
}

/// A table's rows, anything.
fn rows() -> impl Strategy<Value = Vec<Row>> {
    vec(any::<[u16; 6]>(), CLUBS).prop_map(|rows| {
        rows.iter()
            .map(|&[team, glob, won, goals_for, goals_against, points]| Row {
                team,
                glob,
                won,
                goals_for,
                goals_against,
                points,
            })
            .collect()
    })
}

/// A bank: in use mostly, its counts past their storage now and then.
fn bank() -> impl Strategy<Value = StageBank> {
    (
        prop_oneof![3 => Just(1u8), 1 => Just(0u8)],
        any::<[u8; 3]>(),
        [0..=34u8, 0..=34u8, 0..=34u8, 0..=34u8],
        0..=34u8,
        vec(rows(), STAGE_TABLES),
        rows(),
    )
        .prop_map(
            |(used, [key, fresh, kept_division], counts, kept_count, tables, kept)| {
                let mut bank = StageBank {
                    used,
                    key,
                    fresh,
                    counts,
                    kept_division,
                    kept_count,
                    ..StageBank::default()
                };
                for (table, rows) in bank.tables.iter_mut().zip(&tables) {
                    table.copy_from_slice(rows);
                }
                bank.kept.copy_from_slice(&kept);
                bank
            },
        )
}

/// The banks: the first few made, the rest free.
fn banks() -> impl Strategy<Value = StageBanks> {
    vec(bank(), 0..=3).prop_map(|made| {
        let mut banks = StageBanks::default();
        for (index, bank) in made.into_iter().enumerate() {
            *banks.bank_mut(index) = bank;
        }
        banks
    })
}

/// The promedio's history: seeded or not, its count past its storage now and then.
fn history() -> impl Strategy<Value = Promedio> {
    (
        any::<bool>(),
        0..=50u8,
        vec(
            (any::<u16>(), any::<[u16; 2]>(), any::<[u8; 2]>()),
            PROMEDIO_CLUBS,
        ),
    )
        .prop_map(|(init, count, clubs)| {
            let mut history = Promedio {
                init,
                count,
                ..Promedio::default()
            };
            for (club, &(glob, points, matches)) in history.clubs.iter_mut().zip(&clubs) {
                *club = PromedioClub {
                    glob,
                    points,
                    matches,
                };
            }
            history
        })
}

/// The SEASON WINNERS page's record: no season now and then, its count past its storage now
/// and then.
fn record() -> impl Strategy<Value = Winners> {
    (
        prop_oneof![1 => Just(0u8), 4 => any::<u8>()],
        prop_oneof![1 => Just(0u8), 4 => 1..=42u8],
        any::<u8>(),
        vec(any::<(u8, u8, u16)>(), WINNERS),
    )
        .prop_map(|(season, count, fresh, entries)| {
            let mut winners = Winners {
                season,
                count,
                fresh,
                ..Winners::default()
            };
            for (entry, &(kind, index, team)) in winners.entries.iter_mut().zip(&entries) {
                *entry = WinnersEntry { kind, index, team };
            }
            winners
        })
}

/// Our parts, anything.
fn parts() -> impl Strategy<Value = Parts> {
    (contest(), titles(), banks(), history(), record()).prop_map(
        |(play_off, titles, banks, promedio, winners)| Parts {
            play_off,
            titles,
            banks,
            promedio,
            winners,
        },
    )
}

// --- The sections ---------------------------------------------------------------------------

/// A contest's section: its lists of any length, past their storage now and then.
fn play_off_section() -> impl Strategy<Value = WorldPlayoff> {
    let entrants = 0..=ENTRANTS + 8;
    (
        (KINDS, any::<[u8; 6]>(), any::<u16>()),
        (
            vec(any::<u16>(), entrants.clone()),
            vec(any::<u8>(), entrants.clone()),
            vec(any::<u16>(), entrants.clone()),
            vec(any::<u16>(), entrants.clone()),
            vec(any::<u16>(), entrants.clone()),
            vec(any::<u8>(), entrants.clone()),
            vec(any::<u8>(), entrants.clone()),
        ),
        (
            vec(any::<u8>(), 0..=ROUND_TIES + 4),
            vec(any::<u8>(), 0..=ROUND_TIES + 4),
            vec(any::<u8>(), 0..=EARLY_DIVISIONS + 2),
            vec(0..=30u8, 0..=EARLY_DIVISIONS + 2),
            vec(any::<[u16; 8]>(), 0..=60),
        ),
        (
            proptest::option::of(any::<[u8; 9]>()),
            proptest::option::of(vec(any::<u8>(), 0..=TIES + 4)),
            proptest::option::of(vec(any::<u8>(), 0..=TIES + 4)),
            proptest::option::of(vec(any::<u8>(), 0..=TIES + 4)),
            proptest::option::of(vec(any::<u8>(), 0..=ROUND_TIES + 4)),
            proptest::option::of(vec(any::<u16>(), entrants)),
        ),
    )
        .prop_map(
            |(
                (kind, [etp, rules, cup, ties, early, final_rules], winner),
                (teams, places, points, won, scored, table_places, groups),
                (tie_a, tie_b, early_divisions, early_counts, early_rows),
                (spec, series_wins, tie_winners, tie_losers, round_ties, global_numbers),
            )| WorldPlayoff {
                kind,
                etp,
                rules,
                winner,
                cup,
                ties,
                early,
                final_rules,
                teams,
                places,
                points,
                won,
                scored,
                table_places,
                groups,
                tie_a,
                tie_b,
                early_divisions,
                early_counts,
                early_rows,
                spec,
                series_wins,
                tie_winners,
                tie_losers,
                round_ties,
                global_numbers,
            },
        )
}

/// A stage titles' section: its lists of any length.
fn titles_section() -> impl Strategy<Value = SavedTitles> {
    (
        vec(any::<[u16; 6]>(), 0..=STAGES + 1),
        vec(any::<[u8; 2]>(), 0..=STAGES + 1),
    )
        .prop_map(|(stages, club_results)| SavedTitles {
            version: 0,
            stages,
            club_results,
        })
}

/// A SEASON WINNERS section: its titles past the page's storage now and then.
fn winners_section() -> impl Strategy<Value = SeasonWinners> {
    (any::<u8>(), vec(any::<[u16; 3]>(), 0..=WINNERS + 5)).prop_map(|(season, titles)| {
        SeasonWinners {
            version: 0,
            season,
            titles,
        }
    })
}

/// A league's stage tables' section: its counts and rows of any length.
fn stage_section() -> impl Strategy<Value = LeagueStage> {
    (
        any::<[u8; 3]>(),
        vec(0..=40u8, 0..=STAGE_TABLES + 1),
        vec(any::<[u16; 6]>(), 0..=80),
        vec(any::<[u16; 6]>(), 0..=CLUBS + 3),
    )
        .prop_map(
            |([country, fresh, kept_division], clubs, tables, kept)| LeagueStage {
                country,
                fresh,
                kept_division,
                clubs,
                tables,
                kept,
            },
        )
}

/// A promedio section: its clubs past the history's storage now and then.
fn promedio_section() -> impl Strategy<Value = SavedPromedio> {
    (any::<u8>(), vec(any::<[u16; 5]>(), 0..=PROMEDIO_CLUBS + 3))
        .prop_map(|(clubs_count, clubs)| SavedPromedio { clubs_count, clubs })
}

/// The sections, each none now and then.
type Sections = (
    Option<WorldPlayoff>,
    Option<SavedTitles>,
    Option<SeasonWinners>,
    Option<Vec<LeagueStage>>,
    Option<SavedPromedio>,
);

/// The sections, anything.
fn sections() -> impl Strategy<Value = Sections> {
    (
        proptest::option::of(play_off_section()),
        proptest::option::of(titles_section()),
        proptest::option::of(winners_section()),
        proptest::option::of(vec(stage_section(), 0..=STAGE_BANKS + 1)),
        proptest::option::of(promedio_section()),
    )
}

/// The sections a save holds.
fn sections_of(save: &CareerSave) -> Sections {
    (
        save.world_playoff.clone(),
        save.stage_titles.clone(),
        save.season_winners.clone(),
        save.league_stages.clone(),
        save.promedio.clone(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    #[test]
    fn ours_saves_the_play_off_parts_as_upstream(parts in parts()) {
        let mut oracle = Oracle::lock();
        let bytes = oracle.write_play_off_save(&parts.setup()).expect("written");
        let save = CareerSaveFormat::import(&bytes).expect("a career save");
        let ours = (
            play_off(&parts.play_off),
            stage_titles(&parts.titles),
            season_winners(&parts.winners),
            league_stages(&parts.banks),
            promedio(&parts.promedio),
        );
        prop_assert_eq!(sections_of(&save), ours);
    }

    #[test]
    fn ours_loads_the_play_off_sections_as_upstream(sections in sections()) {
        let mut oracle = Oracle::lock();
        let none = Parts {
            play_off: PlayoffState::default(),
            titles: StageTitles::default(),
            banks: StageBanks::default(),
            promedio: Promedio::default(),
            winners: Winners::default(),
        };
        let written = oracle.write_play_off_save(&none.setup()).expect("written");
        let mut save = CareerSaveFormat::import(&written).expect("a career save");
        (
            save.world_playoff,
            save.stage_titles,
            save.season_winners,
            save.league_stages,
            save.promedio,
        ) = sections.clone();
        let bytes = CareerSaveFormat::export(&save).expect("written back");
        let (result, theirs) = oracle.load_play_off_save(&bytes).expect("loaded");
        prop_assert_eq!(result, 0, "upstream's load");
        let (contest, titles, winners, stages, history) = sections;
        let ours = Parts {
            play_off: load_play_off(contest.as_ref()).expect("a kind"),
            titles: load_stage_titles(titles.as_ref()),
            banks: load_league_stages(stages.as_deref()),
            promedio: load_promedio(history.as_ref()),
            winners: load_season_winners(winners.as_ref()),
        };
        prop_assert_eq!(theirs, ours.setup());
    }
}
