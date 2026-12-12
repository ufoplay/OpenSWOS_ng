//! `openswos_core::career::euro_slot::into_euro_slot` against upstream's src/uefa_coef.c `slot3`
//! (the career's functions it calls, upstream's own, on a record built as `make_tie` builds it):
//! a career of England's league (its club one of its top division's, of a synthetic team file),
//! the league set into its slot, then a qualifying tie of two English clubs set into the European
//! cups' slot mid-season (the career club's, first as `make_tie` lists it, or two others', each
//! round's weeks, each cup's), the slot empty or holding the tie already (its entries retired):
//! the competition, the tournament's state, the career (its slots, its calendar and its position,
//! its selection, its season's row, the slot's index) and both generators after alike. So is a
//! main round of another confederation's cup (src/conti_season.c `into_slot3`'s, but its season
//! record's line): a group stage over the European Cup's record, a knockout over the Cup
//! Winners' Cup's, as `make_main` writes them.
#![cfg(not(oracle_unavailable))]

mod career_harness;
mod main_records;
mod phase_host;
mod season_harness;
mod sim_setup;
mod simulated;
mod squad_names;

use main_records::{groups_bytes, knockout_bytes, seeds as seeds_of};
use openswos_common::TeamFileNumber;
use openswos_competitions_json_resource::SymbolId;
use openswos_core::career::conti_season::MAIN_INDEX;
use openswos_core::career::euro_slot::{BuiltContest, EuroContest, EuroSlotError, into_euro_slot};
use openswos_core::career::match_stats::Game;
use openswos_core::career::new_season::Placing;
use openswos_core::career::round_names::engine_names;
use openswos_core::career::season_end::Quaternary;
use openswos_core::career::season_start::StartPlay;
use openswos_core::career::state::Contests;
use openswos_core::competition::cup::CupRecord;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::slot_cup::{BuiltCup, SlotCup};
use openswos_core::competition::start::Pitch;
use openswos_core::competition::tournament::{STAGES_BYTES, SeedRoom, TournamentRecord};
use openswos_core::world::CompetitionRef;
use openswos_oracle::Oracle;
use openswos_oracle::conti_season::RecordBytes;
use openswos_oracle::level_cup::CupDRecord;
use openswos_oracle::rng::RandState;
use openswos_rng::Generator;
use season_harness::{
    ORDINAL_OFFSET, Ours, Setting, WORLD, compare, english_career, files_of, no_adjust,
    play_prepared,
};

/// England's team file.
const ENGLAND: u8 = 8;

/// The cases.
const CASES: usize = 8;

/// The clubs of the top division the cases' clubs are among.
const CLUBS: usize = 20;

/// England's clubs of the synthetic file (its four divisions').
const FILE_CLUBS: usize = 92;

/// The first case whose slot holds its tie already.
const REWRITTEN: usize = 4;

/// The cases' rounds whose tie is two other clubs' (the career club's tie, its rounds over).
const OTHERS: usize = 2;

/// The ties' competition ids, each cup's (`UEFA_TIE_ID0` on).
const COMP_IDS: [u8; 3] = [239, 240, 241];

/// The ties' names, each cup's (`kTieName`).
const NAMES: [[&str; 2]; 3] = [
    ["QUAL. CHAMPIONS LEAGUE", "QUAL. CL"],
    ["QUAL. EUROPA LEAGUE", "QUAL. EL"],
    ["QUAL. CONFERENCE LEAGUE", "QUAL. UECL"],
];

/// The ties' first weeks, each round's (`tie_week`: the first, second and third rounds', the
/// play-offs').
const WEEKS: [u8; 4] = [0x31, 0x35, 0x39, 0x3C];

/// A tie's weeks from its first to its second leg's.
const SECOND_LEG_WEEKS: u8 = 2;

/// A tie's record's flags `make_tie` writes (`isPlayoff`, `reserved1`, `reserved2`,
/// `seedReorderFlag`).
const RECORD_FLAGS: [i8; 4] = [0, 15, 21, 1];

/// A tie's record's away goals and rounds' captions' base.
const RECORD_HEADER: [i8; 2] = [0, 1];

/// A record's round rules.
const RECORD_ROUNDS: usize = 6;

/// A tie's round's rules: two legs, extra time, penalties.
const TIE_RULES: u8 = 0x94;

/// A tie's substitutes (`subsAndPointsForWin`).
const TIE_SUBSTITUTES: u8 = 0x35;

/// A cup's record's type (`Competition.type`).
const CUP_KIND: i8 = 1;

/// A tie's country: none.
const NO_COUNTRY: i8 = -1;

/// The European cups' slot's first tie's index (`4 + c`).
const FIRST_TIE_INDEX: u16 = 4;

/// The main rounds' cases.
const MAIN_CASES: usize = 8;

/// The main rounds' cases whose clubs hold the career club.
const MAIN_THEIRS: [usize; 6] = [0, 1, 2, 3, 5, 6];

/// A main round's contest id (`COMPID_contiMain`).
const MAIN_COMP_ID: u8 = 243;

/// A main round's names (a cup's: long, short).
const MAIN_NAMES: [&str; 2] = ["CAF CHAMPIONS LEAGUE", "CAF CL"];

/// A group stage main round's groups and their clubs.
const MAIN_GROUPS: (u8, u8) = (8, 4);

/// A main round's knockouts' rules: two legs, extra time, penalties.
const MAIN_RULES: u8 = 0x94;

/// A tournament's stage's bytes (its teams, groups, a group's teams).
const STAGE_BYTES: usize = 3;

/// The club of case `index`: one of the top division's.
fn club_of(index: usize) -> u16 {
    let ordinal = u8::try_from(index * 7 % CLUBS).expect("a club") + ORDINAL_OFFSET;
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// England's club of the synthetic file at `place`.
fn english(place: usize) -> u16 {
    let ordinal = u8::try_from(place).expect("a club") + ORDINAL_OFFSET;
    u16::from_be_bytes([ENGLAND, ordinal])
}

/// The tie of case `index` and its slot's index: of cup `index % 3`, round `index % 4`'s weeks,
/// the career club first and another (as `make_tie` lists them), or two others; continental (its
/// id one of upstream's continental records').
fn tie_of(index: usize) -> (BuiltContest, u16) {
    let cup = index % COMP_IDS.len();
    let round = index % WEEKS.len();
    let other = english((index * 11 + 3) % FILE_CLUBS);
    let teams = if round == OTHERS {
        vec![other, english((index * 5 + 40) % FILE_CLUBS)]
    } else {
        vec![club_of(index), other]
    };
    let week = WEEKS[round];
    let built = BuiltContest::Cup(BuiltCup {
        cup: SlotCup {
            comp_id: COMP_IDS[cup],
            team_number: NO_COUNTRY,
            weeks: [week, week + SECOND_LEG_WEEKS],
            round_rules: vec![TIE_RULES],
            names: NAMES[cup].map(str::to_owned),
            teams,
            continental: true,
        },
        substitutes: TIE_SUBSTITUTES,
        away_goals: false,
    });
    let index = FIRST_TIE_INDEX + u16::try_from(cup).expect("a cup");
    (built, index)
}

/// A tie as upstream's record states it (`make_tie`'s fields).
fn record(built: &BuiltContest) -> CupDRecord {
    let BuiltContest::Cup(BuiltCup { cup, .. }) = built else {
        panic!("a tie");
    };
    let mut round_rules = [0i8; RECORD_ROUNDS];
    for (rule, &ours) in round_rules.iter_mut().zip(&cup.round_rules) {
        *rule = ours.cast_signed();
    }
    let [away_goals, round_names] = RECORD_HEADER;
    CupDRecord {
        comp_id: cup.comp_id,
        team_number: cup.team_number,
        weeks: cup.weeks.map(u8::cast_signed),
        flags: RECORD_FLAGS,
        header: [
            i8::try_from(cup.teams.len()).expect("two clubs"),
            away_goals,
            round_names,
        ],
        round_rules,
        names: cup.names.clone().map(String::into_bytes),
        clubs: cup.teams.clone(),
    }
}

/// A main round's clubs: the career club's division's clubs left out but the club itself in
/// the cases that hold it, the rest of the file's others in turn from case `index`'s place.
fn main_clubs(index: usize, count: usize, theirs: bool) -> Vec<u16> {
    let others = FILE_CLUBS - CLUBS;
    let mut clubs: Vec<u16> = (0..count)
        .map(|place| english(CLUBS + (index * 5 + place) % others))
        .collect();
    if theirs {
        clubs[index % count] = club_of(index);
    }
    clubs
}

/// The main round of case `index` and its slot's record as upstream's bytes: a group stage
/// (even cases: 8 groups of 4, then 2 to 4 knockout stages) over the European Cup, or a
/// knockout (odd: 3 or 4 rounds) over the Cup Winners' Cup, as `make_main` writes them; the
/// career club among its clubs in the cases [`MAIN_THEIRS`] holds.
fn main_of(oracle: &mut Oracle, index: usize) -> (BuiltContest, RecordBytes) {
    let (groups_template, knockout_template) = oracle.conti_templates();
    let theirs = MAIN_THEIRS.contains(&index);
    let names = MAIN_NAMES.map(str::to_owned);
    if index.is_multiple_of(2) {
        let Some(CompetitionRef::Tournament(template)) =
            WORLD.competition(&SymbolId("_euroCup".to_owned()))
        else {
            panic!("the European Cup");
        };
        let tournament = WORLD.tournament(template);
        let seeds: Vec<[u8; 2]> = tournament
            .seeds
            .iter()
            .map(|seed| seed.to_bytes())
            .collect();
        let mut record =
            TournamentRecord::from_tournament(&tournament.record, &seeds, SeedRoom::Tournament)
                .expect("the European Cup's record");
        let (groups, size) = MAIN_GROUPS;
        let clubs = groups * size;
        let stages = 2 + index / 2 % 3;
        record.comp_id = MAIN_COMP_ID;
        record.seeding_type = 0;
        record.menu_state = i8::from(index.is_multiple_of(4));
        record.stage_count = i8::try_from(1 + stages).expect("a count");
        record.stages = [0; STAGES_BYTES];
        record.stages[..STAGE_BYTES].copy_from_slice(&[clubs, groups, size]);
        for stage in 0..stages {
            let teams = 1 << (stages - stage);
            record.stages[(1 + stage) * STAGE_BYTES] = teams;
            record.stages[(1 + stage) * STAGE_BYTES + 2] = teams;
        }
        record.stages[(1 + stages) * STAGE_BYTES] = 1;
        record.round_rules = std::array::from_fn(|stage| {
            if (1..=stages).contains(&stage) {
                MAIN_RULES
            } else {
                0
            }
        });
        let teams = main_clubs(index, usize::from(clubs), theirs);
        record.seeds = seeds_of(&teams);
        let bytes = groups_bytes(&groups_template, &record, &names);
        let [name, short] = names;
        let built = BuiltContest::Tournament {
            record,
            template,
            name,
            short,
            continental: true,
            country: None,
        };
        return (built, bytes);
    }
    let Some(CompetitionRef::Cup(template)) =
        WORLD.competition(&SymbolId("_cupWinnersCup".to_owned()))
    else {
        panic!("the Cup Winners' Cup");
    };
    let mut record =
        CupRecord::from_cup(&WORLD.cup(template).record).expect("the Cup Winners' Cup's record");
    let rounds = 3 + index / 2 % 2;
    let clubs = 1usize << rounds;
    record.comp_id = MAIN_COMP_ID;
    record.teams = i8::try_from(clubs).expect("a count");
    record.round_rules = (0..RECORD_ROUNDS)
        .map(|round| if round < rounds { MAIN_RULES } else { 0 })
        .collect();
    let teams = main_clubs(index, clubs, theirs);
    let bytes = knockout_bytes(&knockout_template, (&record, &teams), &names);
    let [name, short] = names;
    let built = BuiltContest::Knockout {
        record,
        template,
        name,
        short,
        teams,
        continental: true,
    };
    (built, bytes)
}

/// The career of case `index` prepared on ours ([`english_career`]); from case [`REWRITTEN`] on,
/// its tie set once already, the calendar's current entry its last (the slot's earlier entries
/// retired again).
fn prepare(ours: &mut Ours<'_, '_>, index: usize, tie: &(BuiltContest, u16)) {
    english_career(ours, index);
    if index >= REWRITTEN {
        into_slot_on_ours(ours, tie).expect("set once");
        let scalars = &mut ours.state.scalars;
        scalars.team_selection_key_cache_index =
            scalars.team_selection_key_cache_count.saturating_sub(1);
    }
}

/// `tie` into the European cups' slot on ours.
fn into_slot_on_ours(
    ours: &mut Ours<'_, '_>,
    (built, index): &(BuiltContest, u16),
) -> Result<Option<Quaternary>, EuroSlotError> {
    let none = |_: &RunningCompetition| false;
    let mut play = StartPlay {
        play: &mut *ours.play,
        round_names: &engine_names,
        friendly: &none,
    };
    let mut placing = Placing {
        world: &WORLD,
        pitch: Pitch::Seasonal,
        play: &mut play,
        game: Game::Career,
    };
    into_euro_slot(
        &mut ours.state,
        (&mut ours.competition, &mut ours.tournament),
        &mut placing,
        (EuroContest::Built(built), *index),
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
fn a_main_round_is_set_into_the_european_cups_slot_as_upstream_s() {
    let mut oracle = Oracle::lock();
    for index in 0..MAIN_CASES {
        let (built, bytes) = main_of(&mut oracle, index);
        let setting = Setting {
            files: files_of(&WORLD, TeamFileNumber(ENGLAND)),
            index,
            club: club_of(index),
            contests: Contests::default(),
            adjust: no_adjust,
        };
        reset_primary(&mut oracle);
        let contest = (built, MAIN_INDEX);
        let (outcome, played) = play_prepared(
            &mut oracle,
            &setting,
            |ours| english_career(ours, index),
            |ours| into_slot_on_ours(ours, &contest),
        );
        let id = format!("main case {index}");
        let selected = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        assert_eq!(
            selected,
            MAIN_THEIRS.contains(&index).then_some(Quaternary::Built),
            "{id}: the club's main round selected"
        );
        let advanced = oracle
            .career_euro_slot_bytes(&bytes, MAIN_INDEX)
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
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

#[test]
fn a_qualifying_tie_is_set_into_the_european_cups_slot_as_upstream_s() {
    let mut oracle = Oracle::lock();
    for index in 0..CASES {
        let tie = tie_of(index);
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
            |ours| prepare(ours, index, &tie),
            |ours| into_slot_on_ours(ours, &tie),
        );
        let id = format!("case {index}");
        let selected = outcome.unwrap_or_else(|error| panic!("{id}: refused: {error}"));
        let theirs = index % WEEKS.len() != OTHERS;
        assert_eq!(
            selected,
            theirs.then_some(Quaternary::Built),
            "{id}: the club's tie selected"
        );
        assert_eq!(
            played.state.scalars.competition_slot_updated_flag, 1,
            "{id}"
        );
        let (built, slot_index) = &tie;
        let advanced = oracle
            .career_euro_slot(
                &record(built),
                (CUP_KIND, TIE_SUBSTITUTES.cast_signed()),
                *slot_index,
            )
            .unwrap_or_else(|code| panic!("{id}: upstream halts with {code:#06x}"));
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
