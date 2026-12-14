//! `openswos_core::career::calendar` against upstream's src/career_teams.c key cache: a random
//! career's calendar (entries of a few matches each, their keys mostly in order, their flags and
//! counts random, the current one any), then one call on both sides: room for an entry
//! (`TeamSelectionKeyCache_InsertSpaceSorted`, past the buffer now and then), a random
//! competition slot's entries (`TeamSelectionKeyCache_BuildFromCompetitionBlock`: a league's, a
//! cup's, a tournament's; a career's game or a season's), an entry's and an element's offsets,
//! the current element's, the finished flag, the next day (a career's game or a season's, its
//! season's end and record now and then), a slot's entries retired (the slot holding a record of
//! names or none, its rows kept alike): the offset given, the buffer whole and the career after
//! alike, each halt alike.
#![cfg(not(oracle_unavailable))]

mod career_harness;

use career_harness::{load, read};
use openswos_career_save_resource::{CareerScalars, SeasonInformation};
use openswos_common::BugFixes;
use openswos_core::career::calendar::{
    CalendarError, KEY_CACHE_LEN, NoCalendarComponents, advance, build, current_element,
    insert_sorted, list, list_element, retire, update_finished,
};
use openswos_core::career::finances::NoWorldMoney;
use openswos_core::career::match_stats::Game;
use openswos_core::career::params::CareerParams;
use openswos_core::career::retired_rows::{HeldNames, RetiredRows};
use openswos_core::career::round_names::engine_names;
use openswos_core::career::season_record::{RecordComponents, fill_current_season};
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::career::trophies::{Class, Played};
use openswos_core::competition::league::split::SplitState;
use openswos_core::competition::league_phase::PhaseContests;
use openswos_core::competition::place::Zones;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::slot::{SLOT_LEN, SlotBuffer};
use openswos_core::competition::super_cup::TieKind;
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::play::CalendarCall;
use openswos_oracle::rows_save::RetiredRaw;
use openswos_rng::Rng;
use proptest::prelude::*;

/// The rows of the manager's record upstream holds (`CAREER_MAX_SEASONS`).
const ROWS: usize = 40;

/// An entry's header's bytes, a match's.
const HEADER: usize = 10;

/// See [`HEADER`].
const MATCH: usize = 12;

/// The text a tie of three or more scorers gives (upstream's `_aSeveral`).
const SEVERAL: &[u8] = b"SEVERAL";

/// The most a calendar holds in the tests.
const MOST_ENTRIES: usize = 60;

/// A world of none of its own trophies.
struct Base;

impl RecordComponents for Base {
    fn super_cup_won(&self, _: TieKind) -> bool {
        false
    }

    fn title_won(&self) -> bool {
        false
    }

    fn league_phases(&self) -> bool {
        false
    }

    fn conti_trophy_bit(&self) -> Option<u8> {
        None
    }
}

/// A calendar's entry: its slot, key, phase's flag, matches, matches left, round, legs, round's
/// name, its matches' bytes.
#[derive(Debug, Clone)]
struct Entry {
    /// Its slot.
    slot: u8,
    /// Its key.
    key: u8,
    /// Its flags and counts: phase, matches, left, round, legs, name.
    fields: [u8; 6],
    /// Its matches' bytes.
    matches: Vec<u8>,
}

/// An entry: one match mostly, a few now and then.
fn entry() -> impl Strategy<Value = Entry> {
    (
        0..5u8,
        any::<u8>(),
        (
            prop_oneof![3 => Just(0u8), 1 => Just(1u8)],
            0..3u8,
            prop_oneof![Just(0u8), Just(1u8), Just(0xFFu8)],
            any::<[u8; 3]>(),
        ),
        prop_oneof![4 => Just(1usize), 1 => 2..4usize],
    )
        .prop_flat_map(|(slot, key, (phase, total, left, rest), count)| {
            prop::collection::vec(any::<u8>(), count * MATCH).prop_map(move |matches| Entry {
                slot,
                key,
                fields: [phase, total, left, rest[0], rest[1], rest[2]],
                matches,
            })
        })
}

/// A calendar's bytes of `entries` (its keys sorted when `sorted`), its entries' offsets.
fn calendar(entries: &mut [Entry], sorted: bool) -> (Vec<u8>, Vec<usize>) {
    if sorted {
        entries.sort_by_key(|entry| entry.key);
    }
    let mut cache = vec![0; KEY_CACHE_LEN];
    let mut offsets = Vec::new();
    let mut at = 0;
    for entry in entries.iter() {
        offsets.push(at);
        let stride = u16::try_from(HEADER + entry.matches.len()).expect("a stride");
        let [phase, total, left, round, legs, name] = entry.fields;
        cache[at..at + HEADER].copy_from_slice(&[
            entry.slot,
            entry.key,
            stride.to_le_bytes()[0],
            stride.to_le_bytes()[1],
            phase,
            total,
            left,
            round,
            legs,
            name,
        ]);
        cache[at + HEADER..at + HEADER + entry.matches.len()].copy_from_slice(&entry.matches);
        at += HEADER + entry.matches.len();
    }
    (cache, offsets)
}

/// A competition slot's bytes: a league's, a cup's or a tournament's, its rounds few.
fn slot() -> impl Strategy<Value = Vec<u8>> {
    (
        0..3u8,
        0..5u8,
        (2..64i16, 0..30u16, 0..6i16, 0..3i16),
        prop::collection::vec(any::<u8>(), 64),
        (
            prop::collection::vec((0..2u16, 2..65u16, 1..3u16, 0..2u16, 0..5u16), 0..5),
            any::<bool>(),
        ),
    )
        .prop_map(
            |(kind, comp_slot, (teams, days, rounds, first_round), months, (stages, third))| {
                let mut image = [0; SLOT_LEN];
                if kind < 2 {
                    let mut competition = RunningCompetition::default();
                    competition.set_competition_type(i16::from(kind));
                    competition.set_comp_slot(comp_slot);
                    competition.set_num_teams(teams);
                    competition.set_league_total_matches(days);
                    competition.set_num_rounds(rounds);
                    competition.set_sub_round_counter(first_round);
                    for (at, &month) in months.iter().enumerate() {
                        competition.set_phase_start_month(at, month);
                        if at < 12 {
                            competition.set_prog_table(at, month);
                        }
                    }
                    for (round, &month) in months.iter().take(6).enumerate() {
                        competition.set_cup_round_legs(round, 1 + u16::from(month % 2));
                        competition.set_cup_round_penalties(round, u16::from(month % 3 == 0));
                    }
                    image[..IMAGE_LEN].copy_from_slice(competition.image());
                } else {
                    let mut tournament = TournamentState::default();
                    tournament.set_competition_type(2);
                    tournament.set_comp_slot(comp_slot);
                    tournament.set_total_matches_in_round(
                        i16::try_from(stages.len()).expect("few stages"),
                    );
                    tournament.set_slot_pad(0, u16::from(third));
                    for (stage, &(format, count, legs, penalties, matches)) in
                        stages.iter().enumerate()
                    {
                        tournament.set_slot_is_league_format(stage, format);
                        tournament.set_slot_num_teams(stage, count);
                        tournament.set_slot_legs(stage, legs);
                        tournament.set_slot_penalties(stage, penalties);
                        tournament.set_slot_matches(stage, matches);
                        for index in 0..8 {
                            tournament.set_slot_month(stage, index, months[stage * 8 + index]);
                        }
                    }
                    image[..STATE_LEN].copy_from_slice(tournament.image());
                }
                image.to_vec()
            },
        )
}

/// A call of the test's: its upstream's.
#[derive(Debug, Clone)]
enum Call {
    /// Room for an entry.
    Insert(u8, u16),
    /// A slot's entries.
    Build(Vec<u8>),
    /// An entry's offset.
    List(u16),
    /// An element's offset.
    Element(u16, u16),
    /// The current element's offset.
    CurrentElement,
    /// The finished flag.
    Finished,
    /// The next day.
    Advance,
    /// A slot's entries retired, the slot holding a record of these names (long, short) or none.
    Retire(u8, Option<Names>),
}

/// A record's names: its long one, its short one (none: a null one).
type Names = (Vec<u8>, Option<Vec<u8>>);

/// A name: letters, past the most a retired row keeps now and then.
fn name() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(b'A'..=b'Z', 0..40)
}

/// A call.
fn call() -> impl Strategy<Value = Call> {
    prop_oneof![
        2 => (any::<u8>(), prop_oneof![10 => (5..150u16).prop_map(|half| 2 * half), 1 => Just(9000u16)])
            .prop_map(|(key, bytes)| Call::Insert(key, bytes)),
        3 => slot().prop_map(Call::Build),
        1 => any::<u16>().prop_map(Call::List),
        1 => (0..40u16, any::<u16>()).prop_map(|(index, element)| Call::Element(index, element)),
        1 => Just(Call::CurrentElement),
        1 => Just(Call::Finished),
        3 => Just(Call::Advance),
        2 => (0..5u8, prop::option::weighted(0.8, (name(), prop::option::weighted(0.8, name()))))
            .prop_map(|(slot, names)| Call::Retire(slot, names)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_calendar_is_upstream_s(
        (mut entries, sorted, extra) in (prop::collection::vec(entry(), 0..MOST_ENTRIES), prop::bool::weighted(0.8), 0..3u16),
        (place, call, career) in (any::<prop::sample::Index>(), call(), any::<bool>()),
        (season, finished, week) in (0..ROWS, prop::bool::weighted(0.1), 0..60u8),
    ) {
        let mut oracle = Oracle::lock();
        let fields = oracle.career_scalar_fields();
        let (cache, offsets) = calendar(&mut entries, sorted);
        let count = u16::try_from(offsets.len()).expect("few");
        let index = if offsets.is_empty() { 0 } else { place.index(offsets.len()) };
        let scalars = CareerScalars {
            team_selection_key_cache: cache[..1870].to_vec(),
            // Now and then fewer counted than held.
            team_selection_key_cache_count: count.saturating_sub(extra % 2),
            team_selection_key_cache_index: u16::try_from(index).expect("few"),
            team_selection_key_cache_offset: u16::try_from(offsets.get(index).copied().unwrap_or(0)).expect("an offset"),
            season_finished: u16::from(finished),
            current_season_showing: u16::try_from(season).expect("a season"),
            last_financial_week_index: week,
            is_national_selector: 1,
            sel_team_number: 0x0807,
            current_team_number: 0xFFFF,
            current_match_players: (0..32).collect(),
            player_positions: (0..32).collect(),
            primary_competition_context: vec![0; SLOT_LEN],
            competition_context: vec![0; SLOT_LEN],
            tertiary_competition_context: vec![0; SLOT_LEN],
            euro_cups_competition_context: vec![0; SLOT_LEN],
            weekly_wage_by_player_index: vec![0; 32],
            wage_scaling_divisor: 1,
            ..CareerScalars::default()
        };
        let drawn = CareerState {
            scalars,
            club: Box::new([0; CAREER_RECORD_LEN]),
            season: SeasonTotals::default(),
            markets: Markets::default(),
            teams: Teams::default(),
            contests: Contests::default(),
            seasons: vec![SeasonInformation::default(); ROWS].into(),
            world: Default::default(),
        };
        load(&mut oracle, &fields, &drawn).map_err(TestCaseError::fail)?;
        oracle.set_calendar(&cache);
        let mut ours = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        ours.scalars.team_selection_key_cache.clone_from(&cache);
        let game = if career { Game::Career } else { Game::Season };
        let (outcome, theirs) = match &call {
            Call::Insert(key, bytes) => (
                insert_sorted(&mut ours, *key, *bytes),
                oracle.calendar_call(CalendarCall::Insert { key: u16::from(*key), bytes: *bytes }, career),
            ),
            Call::Build(slot) => {
                let image: [u8; SLOT_LEN] = slot.as_slice().try_into().expect("a slot");
                let outcome = build(&mut ours, &SlotBuffer::from_image(&image), (game, &engine_names)).map(|()| 0);
                if outcome == Err(CalendarError::Past) {
                    return Ok(());
                }
                (outcome, oracle.calendar_call(CalendarCall::Build(slot.clone()), career))
            }
            Call::List(index) => (list(&ours, *index), oracle.calendar_call(CalendarCall::List(*index), career)),
            Call::Element(index, element) => (
                list_element(&ours, *index, *element),
                oracle.calendar_call(CalendarCall::Element { index: *index, element: *element }, career),
            ),
            Call::CurrentElement => (current_element(&ours), oracle.calendar_call(CalendarCall::CurrentElement, career)),
            Call::Finished => (update_finished(&mut ours).map(|()| 0), oracle.calendar_call(CalendarCall::Finished, career)),
            Call::Advance => {
                let params = CareerParams::default();
                let played = Played { current: Class::Other, secondary: None, tertiary: None, european: None, conti_tier: None, fixes: BugFixes::UPSTREAM_RIGS };
                let mut fill = |state: &mut CareerState| {
                    let mut split = SplitState::default();
                    fill_current_season(
                        state,
                        (game, &params, &played),
                        (&Base, SEVERAL),
                        Zones { splits: &[], state: &mut split, phases: &PhaseContests::none() },
                        &|_| None,
                    )
                };
                let outcome = advance(&mut ours, (&mut RunningCompetition::default(), &mut TournamentState::default()), (game, &mut NoWorldMoney, &mut NoCalendarComponents), &mut fill, &mut Rng::default()).map(|()| 0);
                (outcome, oracle.calendar_call(CalendarCall::Advance, career))
            }
            Call::Retire(slot, names) => {
                if let Some(held) = ours.world.session.slot_names.get_mut(usize::from(*slot)) {
                    *held = names.clone().map(|(long, short)| HeldNames { long, short });
                }
                let outcome = retire(&mut ours, *slot).map(|()| 0);
                let (theirs, rows) = oracle.calendar_retire_named(*slot, names.as_ref(), career);
                let kept: Vec<_> = ours
                    .world
                    .retired_rows
                    .rows()
                    .iter()
                    .map(|row| RetiredRaw {
                        slot: row.slot,
                        season: row.season,
                        key: row.key,
                        long: row.long.clone(),
                        short: row.short.clone(),
                    })
                    .collect();
                prop_assert_eq!(kept, rows, "the rows kept");
                // Upstream's are none again, its slots holding none.
                ours.world.retired_rows = RetiredRows::default();
                ours.world.session.slot_names = Default::default();
                (outcome, theirs)
            }
        };
        match outcome {
            Ok(offset) => prop_assert_eq!(theirs, Ok(offset), "the offset"),
            Err(CalendarError::Halt(code)) => {
                prop_assert_eq!(theirs.err(), Some(code), "the halt");
                return Ok(());
            }
            Err(error) => {
                prop_assert!(matches!(error, CalendarError::Past), "refused: {}", error);
                return Ok(());
            }
        }
        let theirs_cache = oracle.calendar();
        let mut ours_cache = ours.scalars.team_selection_key_cache.clone();
        ours_cache.resize(theirs_cache.len(), 0);
        prop_assert_eq!(&ours_cache, &theirs_cache, "the calendar");
        let mut theirs_state = read(&mut oracle, &fields).map_err(TestCaseError::fail)?;
        theirs_state.scalars.team_selection_key_cache = ours.scalars.team_selection_key_cache.clone();
        prop_assert_eq!(theirs_state, ours, "the career");
    }
}
