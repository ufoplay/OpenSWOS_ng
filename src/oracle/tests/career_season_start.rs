//! `openswos_core::career::season_start::set_slot` against upstream's src/career_status.c
//! `Career_SetCurrentCompetitionSlot`: England's league (its division the club's, the club one of
//! its clubs of a synthetic team file) set into the league's slot of a career of no selection,
//! its slots empty and its calendar none, then (now and then) England's cup into the cup's slot,
//! its teams drawn into the selection: the competition, the tournament's state, the career
//! (its slots, its calendar and its records, its selection) and both generators after alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use openswos_career_save_resource::SeasonInformation;
use openswos_common::TeamFileNumber;
use openswos_core::career::european_entries::TMD_POOL;
use openswos_core::career::from_record::{FromRecord, RecordStart};
use openswos_core::career::match_stats::Game;
use openswos_core::career::round_names::engine_names;
use openswos_core::career::season_start::{SeasonStartError, SlotStart, StartPlay, set_slot};
use openswos_core::career::selection::{SELECTED_TEAMS, Spec};
use openswos_core::career::slots::CareerSlot;
use openswos_core::career::state::Contests;
use openswos_core::competition::cup::WorldKnockout;
use openswos_core::competition::league::WorldDivision;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::slot::SLOT_LEN;
use openswos_core::competition::start::Pitch;
use openswos_core::sim::RECORD_LEN;
use openswos_core::world::{CompetitionRef, Source, TableContent};
use openswos_oracle::Oracle;
use openswos_oracle::league::CompiledRecord;
use openswos_oracle::rng::RandState;
use openswos_rng::Generator;
use season_harness::{
    ORDINAL_OFFSET, Ours, Setting, WORLD, compare, files_of, no_adjust, play_prepared,
};

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// England's team file.
const ENGLAND: u8 = 8;

/// The cases.
const CASES: usize = 6;

/// The clubs of the top division the cases' clubs are among.
const CLUBS: usize = 20;

/// An offer accepted (none to come).
const ACCEPTED: u16 = 0;

/// The club of case `index`: one of the top division's.
fn club_of(index: usize) -> u16 {
    let ordinal = u8::try_from(index * 7 % CLUBS).expect("a club") + ORDINAL_OFFSET;
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// England's league and its first cup, its table's.
fn england() -> (
    openswos_core::world::LeagueRef,
    openswos_core::world::CupRef,
) {
    let table = WORLD
        .country_tables()
        .iter()
        .find(|table| table.number == TeamFileNumber(ENGLAND))
        .expect("England's table");
    let TableContent::Own { leagues, cups, .. } = &table.content else {
        panic!("a country's table");
    };
    (leagues[0], cups[0])
}

/// The career of case `index` prepared on ours: the season shown, the records upstream holds,
/// no offer to come, its slots empty, no team selected or team file loaded, no calendar.
fn prepare(ours: &mut Ours<'_, '_>, index: usize) {
    let showing = u16::try_from(index).expect("a season");
    ours.simulation.session.day.season = showing;
    ours.preparation.session.day.season = showing;
    ours.state.seasons = vec![SeasonInformation::default(); ROWS];
    ours.state.teams.tmd = vec![[0; RECORD_LEN]; TMD_POOL];
    ours.state.teams.parked.records = vec![[0; RECORD_LEN]; SELECTED_TEAMS];
    // No team file loaded yet.
    ours.state.teams.file = None;
    let scalars = &mut ours.state.scalars;
    scalars.current_season_showing = showing;
    scalars.current_division_index = 0;
    scalars.team_no_offer_accepted = ACCEPTED;
    scalars.num_selected_teams_inner = 0;
    scalars.team_selection_key_cache_count = 0;
    for slot in [
        CareerSlot::Primary,
        CareerSlot::Secondary,
        CareerSlot::Tertiary,
        CareerSlot::EuroCups,
        CareerSlot::Diy,
    ] {
        let buffer = openswos_core::competition::slot::SlotBuffer::from_image(&[0; SLOT_LEN]);
        slot.store(&mut ours.state, &buffer);
    }
}

/// England's league and (with `cup`) its cup set into their slots on ours.
fn set_on_ours(ours: &mut Ours<'_, '_>, cup: bool) -> Result<(), SeasonStartError> {
    let (league, cup_ref) = england();
    let record = &WORLD.league(league).record;
    let resolved =
        WorldDivision::resolve(&WORLD, CompetitionRef::League(league), Source::Record, 0)
            .expect("the division");
    let start = resolved.start(Pitch::Seasonal);
    let league_record = FromRecord {
        start: RecordStart::Division(&start),
        spec: Spec::Division {
            file: record.comp.team_number.byte(),
            division: 0,
            teams: i16::from(record.divisions[0].teams.byte().cast_signed()),
        },
        comp_id: record.comp.comp_id.byte(),
    };
    let none = |_: &RunningCompetition| false;
    let mut play = StartPlay {
        play: &mut *ours.play,
        round_names: &engine_names,
        friendly: &none,
    };
    set_slot(
        &mut ours.state,
        (&mut ours.competition, &mut ours.tournament),
        &SlotStart {
            slot: CareerSlot::Primary,
            record: &league_record,
            names: None,
            division: 0,
            selected: false,
            state_contest: false,
        },
        (&mut play, Game::Career),
        &mut ours.rng,
    )?;
    if !cup {
        return Ok(());
    }
    let resolved = WorldKnockout::resolve(&WORLD, CompetitionRef::Cup(cup_ref), Source::Record)
        .expect("the cup");
    let cup_start = resolved.start(Pitch::Seasonal);
    let cup_record = &WORLD.cup(cup_ref).record;
    let header = &cup_record.comp;
    assert_eq!(
        header.team_list_offset.byte(),
        0,
        "a cup of its file's clubs"
    );
    let cup_from = FromRecord {
        start: RecordStart::Cup(&cup_start),
        spec: Spec::Cup {
            file: header.team_number.byte(),
            teams: i16::from(cup_record.teams.byte().cast_signed()),
        },
        comp_id: header.comp_id.byte(),
    };
    set_slot(
        &mut ours.state,
        (&mut ours.competition, &mut ours.tournament),
        &SlotStart {
            slot: CareerSlot::Secondary,
            record: &cup_from,
            names: None,
            division: 0,
            selected: false,
            state_contest: false,
        },
        (&mut play, Game::Career),
        &mut ours.rng,
    )
}

/// Upstream's first generator as ours starts (the harness sets the second).
fn reset_primary(oracle: &mut Oracle) {
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = Generator::default();
    oracle.set_rand_state(RandState {
        seed,
        xor_index,
        xor_key,
    });
}

#[test]
fn a_competition_is_set_into_its_slot_as_upstream_s() {
    let mut oracle = Oracle::lock();
    for index in 0..CASES {
        let cup = index % 2 == 1;
        let setting = Setting {
            files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
            index,
            club: club_of(index),
            contests: Contests::default(),
            adjust: no_adjust,
        };
        reset_primary(&mut oracle);
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting,
            |ours| prepare(ours, index),
            |ours| set_on_ours(ours, cup),
        );
        let id = format!("case {index}");
        outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let mut advanced = oracle
            .career_set_slot(CompiledRecord::CountryLeague(ENGLAND), (0, 0, false))
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        if cup {
            advanced = oracle
                .career_set_slot(
                    CompiledRecord::CountryCup {
                        country: ENGLAND,
                        slot: 0,
                    },
                    (1, 0, false),
                )
                .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
        }
        let primary = played.rng.primary;
        compare(&mut oracle, &id, played, advanced);
        assert_eq!(
            oracle.rand_state(),
            RandState {
                seed: primary.seed,
                xor_index: primary.xor_index,
                xor_key: primary.xor_key,
            },
            "{id}: the first generator"
        );
    }
}
