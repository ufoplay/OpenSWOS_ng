//! `openswos_core::competition::first_season_cup` and `openswos_core::career::season_extra`
//! against upstream's src/ic2026.c and src/season_extra.c, in World 2026-27 (M8 #6e2: its 2026
//! FIFA Intercontinental Cup, its completed package's data on our side, the file's own tables on
//! upstream's). A career: its club one of the cup's or any, the game (a club's career or not, a
//! national team's, the world's first season or a later one), the play-offs' slot's holder, the
//! season's record's row (one of the career's or past them); a run of steps: the calendar
//! advancing or jumping, the career club's tie decided (or any tie of any contest), the slot's
//! tie, a load's restore, a round's name, the winner, a saved state loaded, and the seasons'
//! lines cleared, added, frozen, counted, read. Each answer, each slot's record built, the cup's
//! state, the seasons' lines and the generator after alike. Without the completed package (`just
//! world_complete_2627`) the check is skipped; without upstream's checkout the oracle is not
//! built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_core::World;
use openswos_core::career::season_extra::{LINES, SeasonExtras};
use openswos_core::competition::first_season_cup::{
    FirstSeasonCareer, FirstSeasonCup, FirstSeasonCupState, ResultLine,
};
use openswos_core::competition::slot_cup::{SlotCup, SlotTie};
use openswos_oracle::Oracle;
use openswos_oracle::first_season_cup::{
    EXTRA_LINES, EXTRA_SEASONS, ExtraLineRaw, Ic2026Answer, Ic2026Op, Ic2026Raw, Ic2026Setup,
};
use openswos_oracle::level_cup::{CupDRecord, PlayOffsSlot};
use openswos_oracle::rng::RandState;
use openswos_rng::{Generator, Rng};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use openswos_world_rules_resource::FirstSeasonCup as FirstSeasonCupData;
use proptest::prelude::*;
use proptest::sample::Index;

/// The play-offs' slot (`Career_SetCurrentCompetitionSlot`'s slot).
const PLAY_OFFS_SLOT: u16 = 4;

/// `Ic2026_InSlot4`'s answer for the career club's tie decided in the play-offs' slot.
const IN_SLOT_DECIDED: i32 = 1;

/// `Ic2026_InSlot4`'s answer for the career club's tie still to play in the play-offs' slot.
const IN_SLOT_LIVE: i32 = 2;

/// `Ic2026_RoundStringIndex`'s answer for another contest.
const NOT_OURS: i32 = -1;

/// A cup record's fixed flags: not a play-off, its name's and list's offsets (inert), its clubs
/// as listed (`isPlayoff`, `reserved1`, `reserved2`, `seedReorderFlag`).
const RECORD_FLAGS: [i8; 4] = [0, 15, 21, 1];

/// A cup record's away goals (none) and its rounds' names' first (`awayGoalsMode`,
/// `roundStringBase`).
const RECORD_HEADER: [i8; 2] = [0, 1];

/// A round's rules a cup record holds.
const RECORD_ROUNDS: usize = 6;

/// The weeks a step advances at most.
const ADVANCE: u16 = 6;

/// The weeks a season's calendar reaches.
const LAST_WEEK: u16 = 110;

/// The weeks a case starts from: before the cup's rounds (89 to 91), and through them.
const START_WEEKS: std::ops::RangeInclusive<u16> = 70..=92;

/// The competition ids a decided tie or a round's name is of: the cup's, a Super Cup's, any.
const OTHER_COMP_IDS: [u8; 2] = [203, 47];

/// The season rows drawn: before the career's seasons, theirs, past them.
const SEASON_ROWS: std::ops::RangeInclusive<i32> = -2..=42;

/// A line's names drawn: the cup's own and others, empty, of 31, 32 and 40 bytes.
const NAMES: [&str; 8] = [
    "DERBY OF THE AMERICAS",
    "AFR.-ASIA-PAC. CUP",
    "INTERCONTINENTAL CUP",
    "SUPER CUP",
    "",
    "THIRTY-ONE BYTES OF A CUP'S NAM",
    "THIRTY-TWO BYTES OF A CUP'S NAME",
    "FORTY BYTES OF A CUP'S NAME, PAST THE 32",
];

/// World 2026-27, completed, none without the package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// The world's first season's cup.
fn data(world: &World) -> &FirstSeasonCupData {
    world
        .simulated_cups()
        .and_then(|cups| cups.first_season_cup.as_ref())
        .expect("World 2026-27's first season's cup")
}

/// The cup's clubs, team words (the file high).
fn cup_clubs(data: &FirstSeasonCupData) -> Vec<u16> {
    let mut clubs: Vec<u16> = data
        .rounds
        .iter()
        .flat_map(|round| round.first.into_iter().chain([round.second]))
        .chain(data.before.iter().map(|line| line.club))
        .map(|club| u16::from_be_bytes([club.file, club.ordinal]))
        .collect();
    clubs.sort_unstable();
    clubs.dedup();
    clubs
}

/// A step of the career.
#[derive(Debug, Clone)]
enum Step {
    /// The calendar advances this many weeks (`Ic2026_Step`).
    Advance(u16),
    /// The calendar at any week.
    JumpTo(u16),
    /// The built tie decided: the second winning, its clubs swapped.
    DecideOwn(bool, bool),
    /// Any tie decided: its clubs (the cup's or any), the second winning, the cup's or another
    /// contest's.
    DecideAny(Index, Option<u16>, Index, bool, bool),
    /// The slot's tie.
    InSlot,
    /// A load's restore (the slot empty then).
    Restore,
    /// A round's name, of the cup's contest or another.
    RoundName(bool, Index),
    /// The winner.
    Winner,
    /// A saved state loaded: its stage, flags, clubs (of the cup's), winners, week. Its tie built
    /// only before the rounds' end: a tie built past them is no game's save (upstream's decision
    /// of it reads and writes past its tables).
    Load(u8, [bool; 3], [Index; 2], [Option<Index>; 3], u8),
    /// The play-offs' slot's holder.
    Slot(PlayOffsSlot),
    /// The game: a club's career, a national team's, the world's seasons.
    Game(bool, bool, u8),
    /// The season's record's row.
    Row(i32),
    /// The seasons' lines begun again.
    ExtraReset,
    /// A season's lines cleared.
    ExtraClear(i32),
    /// Whether a season has a line.
    ExtraHas(i32, Index),
    /// A line added, its code.
    ExtraAdd(i32, Index, i8),
    /// A line frozen, its code.
    ExtraFreeze(i32, Index, i8),
    /// A season's lines counted.
    ExtraCount(i32),
    /// A season's line.
    ExtraGet(i32, i32),
}

/// A career's case: its club (one of the cup's or any), its first week, the first generator's
/// state, its steps.
#[derive(Debug, Clone)]
struct Case {
    /// The career club: one of the cup's, or any.
    club: (Index, Option<u16>),
    /// The calendar's first week.
    week: u16,
    /// The first generator's counter, key's index and key.
    generator: [u8; 3],
    /// The steps.
    steps: Vec<Step>,
}

/// The play-offs' slot's holders.
fn holder() -> impl Strategy<Value = PlayOffsSlot> {
    prop_oneof![
        Just(PlayOffsSlot::Empty),
        Just(PlayOffsSlot::Own),
        Just(PlayOffsSlot::Held),
        Just(PlayOffsSlot::GivingWay),
    ]
}

/// A season drawn: mostly the career's first ones.
fn season() -> impl Strategy<Value = i32> {
    prop_oneof![3 => 0..3i32, 1 => SEASON_ROWS]
}

/// A step, the calendar's advances most often.
fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        10 => (0..=ADVANCE).prop_map(Step::Advance),
        1 => any::<u16>().prop_map(Step::JumpTo),
        4 => (any::<bool>(), any::<bool>()).prop_map(|(won, swapped)| Step::DecideOwn(won, swapped)),
        1 => (any::<Index>(), prop::option::of(any::<u16>()), any::<Index>(), any::<bool>(), any::<bool>())
            .prop_map(|(a, any, b, won, ours)| Step::DecideAny(a, any, b, won, ours)),
        2 => Just(Step::InSlot),
        1 => Just(Step::Restore),
        1 => (any::<bool>(), any::<Index>()).prop_map(|(ours, other)| Step::RoundName(ours, other)),
        1 => Just(Step::Winner),
        1 => (0..=4u8, any::<[bool; 3]>(), any::<[Index; 2]>(), any::<[Option<Index>; 3]>(), any::<u8>())
            .prop_map(|(stage, flags, teams, winners, week)| Step::Load(stage, flags, teams, winners, week)),
        2 => holder().prop_map(Step::Slot),
        1 => (prop::bool::weighted(0.9), prop::bool::weighted(0.1), prop_oneof![4 => Just(0u8), 1 => 1..=3u8])
            .prop_map(|(career, national, seasons)| Step::Game(career, national, seasons)),
        1 => season().prop_map(Step::Row),
        1 => Just(Step::ExtraReset),
        1 => season().prop_map(Step::ExtraClear),
        1 => (season(), any::<Index>()).prop_map(|(season, name)| Step::ExtraHas(season, name)),
        2 => (season(), any::<Index>(), any::<i8>()).prop_map(|(season, name, code)| Step::ExtraAdd(season, name, code)),
        2 => (season(), any::<Index>(), any::<i8>()).prop_map(|(season, name, code)| Step::ExtraFreeze(season, name, code)),
        1 => season().prop_map(Step::ExtraCount),
        1 => (season(), -1..=2i32).prop_map(|(season, index)| Step::ExtraGet(season, index)),
    ]
}

/// A career's case.
fn case() -> impl Strategy<Value = Case> {
    (
        (any::<Index>(), prop::option::weighted(0.2, any::<u16>())),
        START_WEEKS,
        any::<[u8; 3]>(),
        prop::collection::vec(step(), 10..60),
    )
        .prop_map(|(club, week, generator, steps)| Case {
            club,
            week,
            generator,
            steps,
        })
}

/// Our slot cup as upstream's record holds it.
fn record(cup: &SlotCup) -> CupDRecord {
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
            i8::try_from(cup.teams.len()).expect("2 clubs"),
            away_goals,
            round_names,
        ],
        round_rules,
        names: cup.names.clone().map(String::into_bytes),
        clubs: cup.teams.clone(),
    }
}

/// Our state as upstream holds it.
fn raw(state: &FirstSeasonCupState) -> Ic2026Raw {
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

/// Our seasons' lines as upstream holds them.
fn raw_lines(extras: &SeasonExtras) -> Vec<[ExtraLineRaw; EXTRA_LINES]> {
    (0..EXTRA_SEASONS)
        .map(|season| {
            std::array::from_fn(|index| {
                extras
                    .get(season, index)
                    .map(|line| ExtraLineRaw {
                        name: line.name.clone(),
                        code: line.code,
                        frozen: u8::from(line.frozen),
                    })
                    .unwrap_or_default()
            })
        })
        .collect()
}

/// A season row as ours: one of the seasons', none past them.
fn row(season: i32) -> Option<usize> {
    usize::try_from(season)
        .ok()
        .filter(|&season| season < EXTRA_SEASONS)
}

/// The generator's state as upstream's.
fn rand_state(generator: Generator) -> RandState {
    let Generator {
        seed,
        xor_index,
        xor_key,
    } = generator;
    RandState {
        seed,
        xor_index,
        xor_key,
    }
}

/// Our answer to a step: upstream's op, its number, the line read, the slot's record built, the
/// record restored.
struct Ours {
    /// Upstream's op.
    op: Ic2026Op,
    /// The number.
    number: i32,
    /// The line read.
    line: Option<ExtraLineRaw>,
    /// The slot's record built.
    built: Option<SlotCup>,
    /// The record restored.
    restored: Option<SlotCup>,
}

/// A career's run on our side, and the setup upstream's is called with.
struct Career<'a> {
    /// The cup's data.
    data: &'a FirstSeasonCupData,
    /// The cup's clubs.
    clubs: Vec<u16>,
    /// The setup.
    setup: Ic2026Setup,
    /// The cup's state.
    state: FirstSeasonCupState,
    /// The seasons' lines.
    extras: SeasonExtras,
    /// The generators.
    rng: Rng,
    /// The calendar's week.
    week: u16,
}

impl Career<'_> {
    /// The career's facts a step reads.
    fn facts(&self) -> FirstSeasonCareer {
        FirstSeasonCareer {
            plays: self.setup.career_game
                && !self.setup.national_selector
                && self.setup.seasons == 0,
            club: self.setup.club,
            slot_free: matches!(
                self.setup.slot,
                PlayOffsSlot::Empty | PlayOffsSlot::Own | PlayOffsSlot::GivingWay
            ),
        }
    }

    /// The lines a step gave kept, frozen, in the season's row.
    fn keep(&mut self, lines: Vec<ResultLine>) {
        if let Some(season) = row(self.setup.season_row) {
            for line in lines {
                let _ = self.extras.freeze(season, line.name.as_bytes(), line.code);
            }
        }
    }

    /// A name drawn.
    fn name(name: Index) -> &'static [u8] {
        NAMES[name.index(NAMES.len())].as_bytes()
    }

    /// The step `step` on our side, the setup made for upstream's.
    fn ours(&mut self, step: &Step) -> Ours {
        let mut ours = Ours {
            op: Ic2026Op::Winner,
            number: 0,
            line: None,
            built: None,
            restored: None,
        };
        let cup = FirstSeasonCup { data: self.data };
        let facts = self.facts();
        let mut lines = Vec::new();
        match step {
            &Step::Advance(weeks) | &Step::JumpTo(weeks) => {
                self.week = if matches!(step, Step::Advance(_)) {
                    (self.week + weeks).min(LAST_WEEK)
                } else {
                    weeks
                };
                ours.op = Ic2026Op::Step(self.week);
                ours.built = cup.step(
                    &mut self.state,
                    &facts,
                    self.week,
                    (&mut self.rng, &mut lines),
                );
            }
            &Step::DecideOwn(second_won, swapped) => {
                let [mut a, mut b] = self.state.teams;
                if swapped {
                    (a, b) = (b, a);
                }
                self.setup.comp_id = self.data.comp_id;
                ours.op = Ic2026Op::TieDecided(a, b, i32::from(second_won));
                cup.tie_decided(
                    &mut self.state,
                    self.setup.comp_id,
                    (a, b, second_won),
                    self.setup.club,
                    &mut lines,
                );
            }
            &Step::DecideAny(first, any, second, second_won, cup_s) => {
                let a = self.clubs[first.index(self.clubs.len())];
                let b = any.unwrap_or_else(|| self.clubs[second.index(self.clubs.len())]);
                self.setup.comp_id = if cup_s {
                    self.data.comp_id
                } else {
                    OTHER_COMP_IDS[0]
                };
                ours.op = Ic2026Op::TieDecided(a, b, i32::from(second_won));
                cup.tie_decided(
                    &mut self.state,
                    self.setup.comp_id,
                    (a, b, second_won),
                    self.setup.club,
                    &mut lines,
                );
            }
            Step::InSlot => {
                ours.op = Ic2026Op::InSlot4;
                ours.number = match self.state.slot_tie(self.setup.slot == PlayOffsSlot::Own) {
                    None => 0,
                    Some(SlotTie::Decided) => IN_SLOT_DECIDED,
                    Some(SlotTie::Live) => IN_SLOT_LIVE,
                };
            }
            Step::Restore => {
                self.setup.slot = PlayOffsSlot::Empty;
                ours.op = Ic2026Op::RestoreSlot;
                ours.restored = cup.restore_slot(&self.state);
            }
            &Step::RoundName(cup_s, other) => {
                let comp_id = if cup_s {
                    self.data.comp_id
                } else {
                    OTHER_COMP_IDS[other.index(OTHER_COMP_IDS.len())]
                };
                ours.op = Ic2026Op::RoundStringIndex(comp_id);
                ours.number = cup
                    .round_name_index(&self.state, comp_id)
                    .map_or(NOT_OURS, i32::from);
            }
            Step::Winner => {
                ours.number = cup.winner(&self.state).map_or(0, i32::from);
            }
            &Step::Load(stage, [built, lines_done, running], teams, winners, week) => {
                let club = |index: Index| self.clubs[index.index(self.clubs.len())];
                self.state = FirstSeasonCupState {
                    stage,
                    built: built && usize::from(stage) < self.data.rounds.len(),
                    lines_done,
                    running,
                    teams: teams.map(club),
                    winners: winners.map(|winner| winner.map_or(0, club)),
                    week,
                };
                ours.op = Ic2026Op::Load(raw(&self.state));
            }
            &Step::Slot(holder) => {
                self.setup.slot = holder;
                ours.number = cup.winner(&self.state).map_or(0, i32::from);
            }
            &Step::Game(career, national, seasons) => {
                self.setup.career_game = career;
                self.setup.national_selector = national;
                self.setup.seasons = seasons;
                ours.number = cup.winner(&self.state).map_or(0, i32::from);
            }
            &Step::Row(season) => {
                self.setup.season_row = season;
                ours.number = cup.winner(&self.state).map_or(0, i32::from);
            }
            Step::ExtraReset => {
                ours.op = Ic2026Op::ExtraReset;
                self.extras = SeasonExtras::default();
            }
            &Step::ExtraClear(season) => {
                ours.op = Ic2026Op::ExtraClear(season);
                if let Some(season) = row(season) {
                    self.extras.clear(season);
                }
            }
            &Step::ExtraHas(season, name) => {
                let name = Self::name(name);
                ours.op = Ic2026Op::ExtraHas(season, name.to_vec());
                ours.number =
                    row(season).map_or(0, |season| i32::from(self.extras.has(season, name)));
            }
            &Step::ExtraAdd(season, name, code) => {
                let name = Self::name(name);
                ours.op = Ic2026Op::ExtraAdd(season, name.to_vec(), code);
                ours.number =
                    row(season).map_or(0, |season| i32::from(self.extras.add(season, name, code)));
            }
            &Step::ExtraFreeze(season, name, code) => {
                let name = Self::name(name);
                ours.op = Ic2026Op::ExtraFreeze(season, name.to_vec(), code);
                ours.number = row(season).map_or(0, |season| {
                    i32::from(self.extras.freeze(season, name, code))
                });
            }
            &Step::ExtraCount(season) => {
                ours.op = Ic2026Op::ExtraCount(season);
                ours.number = row(season).map_or(0, |season| {
                    i32::try_from(self.extras.count(season)).expect("2 lines")
                });
            }
            &Step::ExtraGet(season, index) => {
                ours.op = Ic2026Op::ExtraGet(season, index);
                let line = row(season)
                    .zip(usize::try_from(index).ok().filter(|&index| index < LINES))
                    .and_then(|(season, index)| self.extras.get(season, index));
                ours.line = line.map(|line| ExtraLineRaw {
                    name: line.name.clone(),
                    code: line.code,
                    frozen: u8::from(line.frozen),
                });
                ours.number = i32::from(ours.line.is_some());
            }
        }
        self.keep(lines);
        ours
    }
}

/// Runs `case` on both sides.
fn check(world: &World, case: &Case) -> Result<(), TestCaseError> {
    let data = data(world);
    let clubs = cup_clubs(data);
    let club = case
        .club
        .1
        .unwrap_or_else(|| clubs[case.club.0.index(clubs.len())]);
    let mut run = Career {
        data,
        clubs,
        setup: Ic2026Setup {
            career_game: true,
            national_selector: false,
            seasons: 0,
            club,
            slot: PlayOffsSlot::Empty,
            season_row: 0,
            comp_id: 0,
        },
        state: FirstSeasonCupState::default(),
        extras: SeasonExtras::default(),
        rng: Rng::default(),
        week: case.week,
    };
    let [seed, xor_index, xor_key] = case.generator;
    run.rng.primary = Generator {
        seed,
        xor_index,
        xor_key,
    };
    let mut oracle = Oracle::lock();
    for op in [Ic2026Op::Reset, Ic2026Op::ExtraReset] {
        let _ = oracle.first_season_cup(&run.setup, &op);
    }
    for (index, step) in case.steps.iter().enumerate() {
        oracle.set_rand_state(rand_state(run.rng.primary));
        let ours = run.ours(step);
        let theirs = oracle.first_season_cup(&run.setup, &ours.op);
        let context = format!("step {index} {step:?}");
        let Ic2026Answer {
            number,
            line,
            set,
            retired,
            restored,
            state,
            lines,
        } = theirs;
        prop_assert_eq!(number, ours.number, "{}", context);
        prop_assert_eq!(line, ours.line, "{}", context);
        let built: Vec<_> = ours
            .built
            .iter()
            .map(|cup| (PLAY_OFFS_SLOT, record(cup)))
            .collect();
        prop_assert_eq!(&set, &built, "{}", context);
        let slot = u8::try_from(PLAY_OFFS_SLOT).expect("a slot");
        let retired_ours: Vec<u8> = ours.built.iter().map(|_| slot).collect();
        prop_assert_eq!(retired, retired_ours, "{}", context);
        prop_assert_eq!(restored, ours.restored.as_ref().map(record), "{}", context);
        prop_assert_eq!(state, raw(&run.state), "{}", context);
        prop_assert_eq!(&lines, &raw_lines(&run.extras), "{}", context);
        prop_assert_eq!(
            oracle.rand_state(),
            rand_state(run.rng.primary),
            "{}",
            context
        );
        if ours.built.is_some() || ours.restored.is_some() {
            run.setup.slot = PlayOffsSlot::Own;
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_career_s_first_season_cup_is_upstream_s(case in case()) {
        let Some(world) = WORLD.as_ref() else {
            return Ok(());
        };
        check(world, &case)?;
    }
}

#[test]
fn the_completed_package_is_there_or_skipped() {
    openswos_test_utils::require!(world_2026_27_completed_path());
    let world = WORLD.as_ref().expect("the world");
    assert_eq!(
        data(world).rounds.len(),
        3,
        "the Derby, the Challenger Cup, the final"
    );
}
