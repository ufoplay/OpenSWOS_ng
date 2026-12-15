//! The career save's cups' sections (M8 #6k2; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `world_cups`, `world_cupd`, `world_supercup`,
//! `cup_record`, `euro_title_holders`, `ic2026`): ours' writer against upstream's over the same
//! parts in World 2026-27, ours' loader against upstream's of the same sections in upstream's
//! save.
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::{
    CareerSave, CareerSaveFormat, CupMatch, CupRecord, EuroTitleHolders, Ic2026, WorldCupD,
    WorldCups, WorldSuperCup,
};
use openswos_common::{Exporter, Importer};
use openswos_core::career::cup_record::{
    CONTI_MATCHES, CupSummary, EURO_MATCHES, SummaryMatch, SummaryRow, TABLE_ROWS,
};
use openswos_core::career::save::cups::{
    cup_record, cups, first_season_cup, level_cup, load_cup_record, load_cups,
    load_first_season_cup, load_level_cup, load_super_cups, load_title_holders, super_cups,
    title_holders,
};
use openswos_core::competition::first_season_cup::FirstSeasonCupState;
use openswos_core::competition::level_cup::{LevelCupState, Side, TIES};
use openswos_core::competition::national_cups::{CupsState, SLOTS};
use openswos_core::competition::rules_library::{PRELIMINARY_TIES, SIDES};
use openswos_core::competition::super_cup::{
    KeptClubs, MAX, NationalRound, SuperCupState, TABLE, TieKind, UefaRound,
};
use openswos_core::competition::uefa_coef::Holders;
use openswos_oracle::Oracle;
use openswos_oracle::cup_record::{CupGame, CupRecordState};
use openswos_oracle::cups_save::CupsParts;
use openswos_oracle::first_season_cup::Ic2026Raw;
use openswos_oracle::level_cup::CupDRaw;
use openswos_oracle::national_cups::CupsStateBytes;
use openswos_oracle::super_cup::{KeptRaw, SuperCupRaw};
use proptest::collection::vec;
use proptest::prelude::*;

/// The cases each property runs: each a whole save written or loaded.
const CASES: u32 = 64;

// --- Ours as upstream's -------------------------------------------------------------------

/// Our cups' state as upstream's.
fn cups_bytes(state: &CupsState) -> CupsStateBytes {
    CupsStateBytes {
        seasons: state.seasons,
        league_cup_season: state.league_cup_season,
        league_cup_winner: state.league_cup_winner,
        places_season: state.places_season,
        places_country: state.places_country,
        places: state.places.clone(),
    }
}

/// A side's index as upstream's byte.
fn side_byte(side: Side) -> u8 {
    u8::try_from(side.index()).expect("a side")
}

/// Our level's cup as upstream's.
fn level_raw(state: &LevelCupState) -> CupDRaw {
    CupDRaw {
        season: state.season,
        round: state.round,
        drawn: state.drawn,
        results: state
            .results
            .iter()
            .map(|result| result.map_or(0, |side| 1 + side_byte(side)))
            .collect(),
        hosts: state.hosts.iter().map(|&side| side_byte(side)).collect(),
        drawn_ties: state.drawn_ties,
        built: u8::from(state.built),
        built_tie: state.built_tie,
        weeks: state.weeks,
        legs: state.legs,
        teams: state.teams,
        generated: u8::from(state.generated),
        preliminary: state.preliminary,
        sides: state.sides.to_vec(),
        slot2: state.slot2,
    }
}

/// A tie's Super Cup's code, 0 none.
fn kind_code(kind: Option<TieKind>) -> u8 {
    kind.map_or(0, u8::from)
}

/// Our Super Cups' state as upstream's.
fn super_raw(state: &SuperCupState) -> SuperCupRaw {
    SuperCupRaw {
        kept: state
            .kept
            .iter()
            .map(|kept| KeptRaw {
                season: kept.season,
                clubs: kept.clubs,
                table: kept.table,
                cup_season: kept.cup_season,
                cup: kept.cup,
            })
            .collect(),
        hold_season: state.holders_season,
        hold: state.holders,
        season: state.season,
        entry: state.entry,
        round: u8::from(state.round),
        won: u8::from(state.won),
        other: state.other,
        winner: state.winner,
        u_season: state.uefa_season,
        u_state: u8::from(state.uefa_round),
        u_won: u8::from(state.uefa_won),
        u_winner: state.uefa_winner,
        built: kind_code(state.built),
        is_final: u8::from(state.is_final),
        week: state.week,
        teams: state.teams,
        last: kind_code(state.last),
    }
}

/// Our kept match as upstream's.
fn game_raw(game: &SummaryMatch) -> CupGame {
    CupGame {
        round: game.round,
        flags: game.flags,
        goals: game.goals,
        penalties: game.penalties,
        teams: game.teams,
    }
}

/// Our summary as upstream's.
fn summary_raw(summary: &CupSummary) -> CupRecordState {
    CupRecordState {
        euro_season: summary.euro_season,
        euro_comp: summary.euro_comp,
        table: summary
            .table
            .iter()
            .map(|row| (row.team, row.points))
            .collect(),
        games: summary.euro.iter().map(game_raw).collect(),
        conti_edition: summary.conti_edition,
        conti: summary.conti.iter().map(game_raw).collect(),
    }
}

/// Our first season's cup as upstream's.
fn first_raw(state: &FirstSeasonCupState) -> Ic2026Raw {
    Ic2026Raw {
        stage: state.stage,
        built: u8::from(state.built),
        lines_done: u8::from(state.lines_done),
        season: u8::from(state.running),
        teams: state.teams,
        winners: state.winners,
        week: state.week,
    }
}

/// Our parts.
#[derive(Debug, Clone)]
struct Parts {
    /// The world's seasons and national cups' state.
    cups: CupsState,
    /// Its level's cup.
    level_cup: LevelCupState,
    /// Its Super Cups.
    super_cups: SuperCupState,
    /// The cups' summary.
    summary: CupSummary,
    /// The European title holders.
    holders: Holders,
    /// The first season's cup.
    first_season_cup: FirstSeasonCupState,
}

impl Parts {
    /// As upstream's.
    fn setup(&self) -> CupsParts {
        CupsParts {
            cups: cups_bytes(&self.cups),
            level_cup: level_raw(&self.level_cup),
            super_cups: super_raw(&self.super_cups),
            summary: summary_raw(&self.summary),
            holders: self.holders,
            first_season_cup: first_raw(&self.first_season_cup),
        }
    }
}

// --- Our parts ----------------------------------------------------------------------------

/// A side.
fn side() -> impl Strategy<Value = Side> {
    any::<bool>().prop_map(Side::of)
}

/// The cups' state: its places' last one anywhere.
fn cups_state() -> impl Strategy<Value = CupsState> {
    (any::<[u8; 4]>(), any::<u16>(), vec(any::<u8>(), 0..=SLOTS)).prop_map(
        |([seasons, league_cup_season, places_season, places_country], winner, places)| {
            let mut state = CupsState::new();
            state.seasons = seasons;
            state.league_cup_season = league_cup_season;
            state.league_cup_winner = winner;
            state.places_season = places_season;
            state.places_country = places_country;
            state.places[..places.len()].copy_from_slice(&places);
            state
        },
    )
}

/// The level's cup: anything.
fn level_state() -> impl Strategy<Value = LevelCupState> {
    (
        any::<[u8; 9]>(),
        any::<[bool; 2]>(),
        any::<[u16; 2]>(),
        any::<[u8; 4]>(),
        vec(proptest::option::of(side()), TIES),
        vec(side(), TIES),
        vec(any::<u16>(), SIDES),
    )
        .prop_map(
            |(
                [
                    season,
                    round,
                    drawn,
                    built_tie,
                    week1,
                    week2,
                    legs,
                    preliminary,
                    slot2,
                ],
                [built, generated],
                teams,
                drawn_ties,
                results,
                hosts,
                sides,
            )| {
                let mut state = LevelCupState {
                    season,
                    round,
                    drawn,
                    drawn_ties,
                    built,
                    built_tie,
                    weeks: [week1, week2],
                    legs,
                    teams,
                    generated,
                    preliminary,
                    slot2,
                    ..LevelCupState::default()
                };
                state.results.copy_from_slice(&results);
                state.hosts.copy_from_slice(&hosts);
                state.sides.copy_from_slice(&sides);
                state
            },
        )
}

/// A Super Cup's tie, none now and then.
fn tie_kind() -> impl Strategy<Value = Option<TieKind>> {
    prop_oneof![
        Just(None),
        Just(Some(TieKind::National)),
        Just(Some(TieKind::Uefa))
    ]
}

/// What a season end left for a Super Cup.
fn kept() -> impl Strategy<Value = KeptClubs> {
    (
        any::<[u8; 3]>(),
        vec(any::<u16>(), TABLE),
        any::<[u16; 2]>(),
    )
        .prop_map(|([season, clubs, cup_season], table, cup)| KeptClubs {
            season,
            clubs,
            table: table.try_into().expect("a table"),
            cup_season,
            cup,
        })
}

/// The Super Cups' state: anything of their codes.
fn super_state() -> impl Strategy<Value = SuperCupState> {
    (
        vec(kept(), MAX),
        (any::<[u8; 5]>(), any::<[u16; 3]>(), any::<[u16; 6]>()),
        (
            prop_oneof![
                Just(NationalRound::Open),
                Just(NationalRound::SemiFinal),
                Just(NationalRound::FinalDue),
                Just(NationalRound::Done),
            ],
            prop_oneof![
                Just(UefaRound::Open),
                Just(UefaRound::Built),
                Just(UefaRound::Done)
            ],
            any::<[bool; 3]>(),
            tie_kind(),
            tie_kind(),
        ),
    )
        .prop_map(
            |(
                kept,
                ([holders_season, season, entry, uefa_season, week], holders, words),
                (round, uefa_round, [won, uefa_won, is_final], built, last),
            )| {
                let [other, winner, uefa_winner, home, away, _] = words;
                SuperCupState {
                    kept: kept.try_into().expect("the Super Cups"),
                    holders_season,
                    holders,
                    season,
                    entry,
                    round,
                    won,
                    other,
                    winner,
                    uefa_season,
                    uefa_round,
                    uefa_won,
                    uefa_winner,
                    built,
                    is_final,
                    week,
                    teams: [home, away],
                    last,
                }
            },
        )
}

/// A kept match.
fn summary_match() -> impl Strategy<Value = SummaryMatch> {
    (any::<[u8; 6]>(), any::<[u16; 2]>()).prop_map(|([round, flags, g1, g2, p1, p2], teams)| {
        SummaryMatch {
            round,
            flags,
            goals: [g1, g2],
            penalties: [p1, p2],
            teams,
        }
    })
}

/// The cups' summary: no season now and then, its lists within their storage.
fn summary() -> impl Strategy<Value = CupSummary> {
    (
        prop_oneof![1 => Just(0u8), 2 => any::<u8>()],
        any::<u8>(),
        prop_oneof![1 => Just(0u8), 2 => any::<u8>()],
        vec(any::<(u16, u8)>(), 0..=TABLE_ROWS),
        vec(summary_match(), 0..=12),
        vec(summary_match(), 0..=12),
    )
        .prop_map(
            |(euro_season, euro_comp, conti_edition, table, euro, conti)| CupSummary {
                euro_season,
                euro_comp,
                table: table
                    .into_iter()
                    .map(|(team, points)| SummaryRow { team, points })
                    .collect(),
                euro,
                conti_edition,
                conti,
            },
        )
}

/// The first season's cup: running now and then.
fn first_state() -> impl Strategy<Value = FirstSeasonCupState> {
    (
        any::<[u8; 2]>(),
        any::<[bool; 3]>(),
        any::<[u16; 2]>(),
        any::<[u16; 3]>(),
    )
        .prop_map(
            |([stage, week], [built, lines_done, running], teams, winners)| FirstSeasonCupState {
                stage,
                built,
                lines_done,
                running,
                teams,
                winners,
                week,
            },
        )
}

/// Our parts, anything.
fn parts() -> impl Strategy<Value = Parts> {
    (
        cups_state(),
        level_state(),
        super_state(),
        summary(),
        any::<Holders>(),
        first_state(),
    )
        .prop_map(
            |(cups, level_cup, super_cups, summary, holders, first_season_cup)| Parts {
                cups,
                level_cup,
                super_cups,
                summary,
                holders,
                first_season_cup,
            },
        )
}

// --- The sections ---------------------------------------------------------------------------

/// A cups' section: its places past their storage now and then.
fn cups_section() -> impl Strategy<Value = WorldCups> {
    (
        any::<[u8; 4]>(),
        any::<u16>(),
        vec(any::<u8>(), 0..=SLOTS + 8),
    )
        .prop_map(
            |([seasons, league_cup_season, places_season, places_country], winner, places)| {
                WorldCups {
                    seasons,
                    league_cup_winner: winner,
                    league_cup_season,
                    places_season,
                    places_country,
                    places,
                }
            },
        )
}

/// A level's cup's section: its lists of any length, their codes; a tie built one of the
/// cup's, its preliminary ties at most a cup's (ours refuses others, which upstream's step reads
/// past).
fn level_section() -> impl Strategy<Value = WorldCupD> {
    (
        any::<[u8; 9]>(),
        [0..=1u8, 0..=1u8],
        any::<[u16; 2]>(),
        any::<[u8; 4]>(),
        vec(0..=2u8, 0..=TIES + 4),
        vec(0..=1u8, 0..=TIES + 4),
        vec(any::<u16>(), 0..=SIDES + 4),
    )
        .prop_map(
            |(
                [
                    season,
                    round,
                    drawn,
                    tie,
                    week1,
                    week2,
                    legs,
                    preliminary_ties,
                    slot2,
                ],
                [built, generated],
                [team_a, team_b],
                drawn_ties,
                results,
                hosts,
                sides,
            )| WorldCupD {
                season,
                round,
                drawn,
                drawn_ties,
                results,
                hosts,
                built,
                tie: if built == 1 {
                    tie % u8::try_from(TIES).expect("a byte")
                } else {
                    tie
                },
                week1,
                week2,
                legs,
                team_a,
                team_b,
                generated,
                preliminary_ties: preliminary_ties
                    % u8::try_from(PRELIMINARY_TIES + 1).expect("a byte"),
                sides,
                slot2,
            },
        )
}

/// A Super Cups' section: its kept lists alike in length (upstream reads the others' unwritten
/// bytes past a shorter one), its tables and cups of any length, their codes.
fn super_section() -> impl Strategy<Value = WorldSuperCup> {
    (0..=MAX + 1)
        .prop_flat_map(|count| {
            (
                vec(any::<u8>(), count),
                vec(0..=30u8, count),
                vec(any::<u8>(), count),
                vec(any::<u16>(), 0..=count * TABLE + 2),
                vec(any::<u16>(), 0..=2 * count + 1),
                (any::<[u8; 5]>(), any::<[u16; 3]>(), any::<[u16; 5]>()),
                (
                    0..=3u8,
                    prop_oneof![Just(0u8), Just(1u8), Just(3u8)],
                    [0..=1u8, 0..=1u8, 0..=1u8],
                    0..=2u8,
                    proptest::option::of(0..=2u8),
                ),
            )
        })
        .prop_map(
            |(
                table_seasons,
                table_counts,
                cup_seasons,
                tables,
                cups,
                ([holders_season, season, entry, uefa_season, week], holders, words),
                (round, uefa_state, [won, uefa_won, is_final], built, last_built),
            )| {
                let [other, winner, uefa_winner, team_a, team_b] = words;
                WorldSuperCup {
                    count: u8::try_from(table_seasons.len()).expect("a few"),
                    table_seasons,
                    table_counts,
                    tables,
                    cup_seasons,
                    cups,
                    holders_season,
                    holders,
                    season,
                    entry,
                    round,
                    won,
                    other,
                    winner,
                    uefa_season,
                    uefa_state,
                    uefa_won,
                    uefa_winner,
                    built,
                    is_final,
                    week,
                    team_a,
                    team_b,
                    last_built,
                }
            },
        )
}

/// A saved match.
fn cup_match() -> impl Strategy<Value = CupMatch> {
    (any::<[u8; 6]>(), any::<[u16; 2]>()).prop_map(
        |(
            [
                round,
                flags,
                home_goals,
                away_goals,
                home_penalties,
                away_penalties,
            ],
            [home, away],
        )| CupMatch {
            round,
            flags,
            home_goals,
            away_goals,
            home_penalties,
            away_penalties,
            home,
            away,
        },
    )
}

/// A summary's section: its lists past their storage now and then.
fn summary_section() -> impl Strategy<Value = CupRecord> {
    (
        any::<[u8; 3]>(),
        vec(any::<u16>(), 0..=TABLE_ROWS + 3),
        vec(any::<u8>(), 0..=TABLE_ROWS + 3),
        prop_oneof![4 => vec(cup_match(), 0..=8), 1 => vec(cup_match(), EURO_MATCHES..=EURO_MATCHES + 2)],
        prop_oneof![4 => vec(cup_match(), 0..=8), 1 => vec(cup_match(), CONTI_MATCHES..=CONTI_MATCHES + 2)],
    )
        .prop_map(
            |([euro_season, euro_contest, conti_edition], table, points, euro, conti)| CupRecord {
                euro_season,
                euro_contest,
                conti_edition,
                table,
                points,
                euro_matches: euro,
                conti_matches: conti,
            },
        )
}

/// A first season's cup's section: its flags' codes.
fn first_section() -> impl Strategy<Value = Ic2026> {
    (
        any::<[u8; 2]>(),
        [0..=1u8, 0..=1u8, 0..=1u8],
        any::<[u16; 2]>(),
        any::<[u16; 3]>(),
    )
        .prop_map(
            |([week, stage], [built, lines_done, season], [team_a, team_b], winners)| Ic2026 {
                week,
                stage,
                built,
                lines_done,
                season,
                team_a,
                team_b,
                winners,
            },
        )
}

/// The sections, each none now and then.
type Sections = (
    Option<WorldCups>,
    Option<WorldCupD>,
    Option<WorldSuperCup>,
    Option<CupRecord>,
    Option<EuroTitleHolders>,
    Option<Ic2026>,
);

/// The sections, anything.
fn sections() -> impl Strategy<Value = Sections> {
    (
        proptest::option::of(cups_section()),
        proptest::option::of(level_section()),
        proptest::option::of(super_section()),
        proptest::option::of(summary_section()),
        proptest::option::of(
            any::<[u16; 3]>().prop_map(|[champions, cup_winners, uefa]| EuroTitleHolders {
                champions,
                cup_winners,
                uefa,
            }),
        ),
        proptest::option::of(first_section()),
    )
}

/// The sections a save holds.
fn sections_of(save: &CareerSave) -> Sections {
    (
        save.world_cups.clone(),
        save.world_cupd.clone(),
        save.world_supercup.clone(),
        save.cup_record.clone(),
        save.euro_title_holders,
        save.ic2026,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    #[test]
    fn ours_saves_the_cups_as_upstream(
        parts in parts(),
        count in 0..=MAX + 1,
        level in any::<bool>(),
    ) {
        let mut oracle = Oracle::lock();
        let bytes = oracle
            .write_cups_save(&parts.setup(), i32::try_from(count).expect("a few"), level)
            .expect("written");
        let save = CareerSaveFormat::import(&bytes).expect("a career save");
        let ours = (
            Some(cups(&parts.cups)),
            level.then(|| level_cup(&parts.level_cup)),
            super_cups(&parts.super_cups, count),
            cup_record(&parts.summary),
            Some(title_holders(&parts.holders)),
            first_season_cup(&parts.first_season_cup),
        );
        prop_assert_eq!(sections_of(&save), ours);
    }

    #[test]
    fn ours_loads_the_cups_as_upstream(sections in sections()) {
        let mut oracle = Oracle::lock();
        let written = oracle.write_career_save().expect("written");
        let mut save = CareerSaveFormat::import(&written).expect("a career save");
        (
            save.world_cups,
            save.world_cupd,
            save.world_supercup,
            save.cup_record,
            save.euro_title_holders,
            save.ic2026,
        ) = sections.clone();
        let bytes = CareerSaveFormat::export(&save).expect("written back");
        let (result, theirs) = oracle.load_cups_save(&bytes).expect("loaded");
        prop_assert_eq!(result, 0, "upstream's load");
        let (world_cups, world_cupd, world_supercup, record, holders, ic2026) = sections;
        let ours = Parts {
            cups: load_cups(world_cups.as_ref()),
            level_cup: load_level_cup(world_cupd.as_ref()).expect("its codes"),
            super_cups: load_super_cups(world_supercup.as_ref()).expect("its codes"),
            summary: load_cup_record(record.as_ref()),
            holders: load_title_holders(holders.as_ref()),
            first_season_cup: load_first_season_cup(ic2026.as_ref()).expect("its codes"),
        };
        prop_assert_eq!(theirs, ours.setup());
    }
}
