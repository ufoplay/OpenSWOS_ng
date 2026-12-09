//! `openswos_core::competition::level_cup` against upstream's src/world_cupd.c, in World 2026-27
//! (M8 #6e1: its Coppa Italia Serie D; its completed package's table, numbering and first year on
//! our side, its baked table on upstream's). A career: the world's first season or a later one (its
//! first rounds drawn), the career club one of the level's or any club, the season's league offsets
//! moving a few of the country's clubs, the country's pool giving a few slots other identities or
//! none; a run of steps: the calendar advancing, the season's start (its first entry's key or
//! none), the career club's tie decided (or any tie of any contest), the league cup's slot's ties
//! decided and its next round laid out, the season end's places and arrivals kept, a club's
//! membership, a round's name, the decided tie's week, the play-offs' slot's tie, a load's slots
//! restored, a new season, a new career, the career's slots taken and freed (a world play-off,
//! another contest, another world's decided tie giving way). Each answer, each slot's record built,
//! the cup's state and the session's season end after alike. Without the completed package (`just
//! world_complete_2627`) the check is skipped; without upstream's checkout the oracle is not built
//! and these tests are not either.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};
use openswos_core::World;
use openswos_core::competition::level_cup::{
    LevelCup, LevelCupBuild, LevelCupCareer, LevelCupSession, LevelCupState, Side, SlotTie,
};
use openswos_core::competition::rules_library::GroupedCupEnd;
use openswos_core::competition::slot_cup::SlotCup;
use openswos_core::competition::team_pool::{POOL_SLOTS, PoolState, TeamPools};
use openswos_oracle::Oracle;
use openswos_oracle::level_cup::{
    ARRIVAL_BYTES, CupDAnswer, CupDOp, CupDRaw, CupDRecord, CupDSession, CupDSetup, LeagueCupSlot,
    PlayOffsSlot, SLOT_CLUBS, SLOTS,
};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use openswos_world_rules_resource::LevelCup as LevelCupData;
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::Index;

/// The global team numbers the season's offsets cover (`GLOBAL_TEAM_NUMBERS`).
const GLOBAL_TEAM_NUMBERS: usize = 2560;

/// The play-offs' slot and the league cup's (`Career_SetCurrentCompetitionSlot`'s slots).
const PLAY_OFFS_SLOT: u16 = 4;

/// See [`PLAY_OFFS_SLOT`].
const LEAGUE_CUP_SLOT: u16 = 2;

/// `CupD_InSlot4`'s answer for the career club's tie decided in the play-offs' slot.
const IN_SLOT_DECIDED: i32 = 1;

/// `CupD_InSlot4`'s answer for the career club's tie still to play in the play-offs' slot.
const IN_SLOT_LIVE: i32 = 2;

/// A cup record's fixed flags: not a play-off, its name's and list's offsets (inert), its clubs
/// as listed (`isPlayoff`, `reserved1`, `reserved2`, `seedReorderFlag`).
const RECORD_FLAGS: [i8; 4] = [0, 15, 21, 1];

/// A cup record's away goals (none) and its rounds' names' first (`awayGoalsMode`,
/// `roundStringBase`).
const RECORD_HEADER: [i8; 2] = [0, 1];

/// A round's rules a cup record holds.
const RECORD_ROUNDS: usize = 6;

/// The weeks a step advances at most.
const ADVANCE: u16 = 14;

/// The weeks a career's calendar reaches: past the final's second leg.
const LAST_WEEK: u16 = 130;

/// The pool's identities drawn past the country's slots (its clubs', and past them).
const POOL_PAST: usize = 50;

/// The seasons a career starts from at most.
const SEASONS: u8 = 3;

/// The level's divisions drawn for a place kept: from above it to below it.
const DIVISIONS: std::ops::Range<u16> = 3..16;

/// The clubs of a division at most, and the places.
const CLUBS: i32 = 20;

/// The rounds of the league cup's slot drawn past.
const SLOT_ROUNDS: u16 = 8;

/// The countries a place or an arrival is kept for: the cup's, and others.
const COUNTRIES: [u8; 3] = [20, 13, 82];

/// The competition ids a decided tie or a round's name is of: the cup's two, a play-off's, any.
const COMP_IDS: [u8; 4] = [201, 202, 200, 47];

/// World 2026-27, completed, none without the package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// The world's level cup.
fn data(world: &World) -> &LevelCupData {
    world
        .simulated_cups()
        .and_then(|cups| cups.level_cup.as_ref())
        .expect("World 2026-27's level cup")
}

/// A step of the career.
#[derive(Debug, Clone)]
enum Step {
    /// The calendar advances this many weeks (`CupD_Step`).
    Advance(u16),
    /// The season's start, its first entry's key or none.
    SeasonStart(Option<u8>),
    /// The career club's tie decided, the second club winning or not.
    DecideOwn(bool),
    /// Any tie of any contest decided.
    DecideAny(u16, u16, bool, Index),
    /// A tie of the league cup's slot's round decided: its pick, the second winning, its clubs
    /// swapped.
    DecideSlot(Index, bool, bool),
    /// The league cup's slot's next round laid out after its round under way, the pairings
    /// before.
    Arrange(u16, Vec<u8>),
    /// A club's final place kept: its slot (a level club's or any), its division, its place of
    /// its clubs, its country.
    Keep(Index, Option<u16>, u16, i32, i32, Index),
    /// A slot's arrival noted, its country.
    Arrival(u16, Index),
    /// A club's membership (a level club or any).
    Member(Index, Option<(u8, u8)>),
    /// A round's name, of a contest, its round.
    RoundName(Index, u16),
    /// The decided tie's week.
    DecidedWeek,
    /// The career club's tie in the play-offs' slot (`CupD_InSlot4`).
    InSlot,
    /// A load's slots restored: the play-offs' slot taken first, the tie's game in the list.
    Restore(bool, bool),
    /// The world's season ends: the next one's.
    NewSeason,
    /// A new career.
    Reset,
    /// The career's slots: a world play-off, the play-offs' slot's holder, another contest in the
    /// league cup's slot.
    Slots(bool, PlayOffsSlot, bool),
}

/// A career's case.
#[derive(Debug, Clone)]
struct Case {
    /// The world's seasons ended.
    seasons: u8,
    /// The career club: a level club's pick, or any club.
    career: (Index, Option<(u8, u8)>),
    /// The country's slots moved by the season's offsets.
    offsets: Vec<(u16, i8)>,
    /// The pool's slots given other identities (an identity plus 1), none without a state.
    pool: Option<Vec<(u16, u16)>>,
    /// The steps.
    steps: Vec<Step>,
}

/// A play-offs' slot's holder.
fn holder() -> impl Strategy<Value = PlayOffsSlot> {
    prop_oneof![
        Just(PlayOffsSlot::Empty),
        Just(PlayOffsSlot::Held),
        Just(PlayOffsSlot::GivingWay),
    ]
}

/// A step, the calendar's advances most often.
fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        12 => (0..=ADVANCE).prop_map(Step::Advance),
        1 => prop::option::of(any::<u8>()).prop_map(Step::SeasonStart),
        3 => any::<bool>().prop_map(Step::DecideOwn),
        1 => (any::<u16>(), any::<u16>(), any::<bool>(), any::<Index>())
            .prop_map(|(a, b, won, comp)| Step::DecideAny(a, b, won, comp)),
        4 => (any::<Index>(), any::<bool>(), any::<bool>())
            .prop_map(|(pick, won, swapped)| Step::DecideSlot(pick, won, swapped)),
        2 => (0..SLOT_ROUNDS, vec(any::<u8>(), 0..=SLOT_CLUBS))
            .prop_map(|(current, pairings)| Step::Arrange(current, pairings)),
        2 => (
            any::<Index>(),
            prop::option::of(any::<u16>()),
            DIVISIONS,
            0..CLUBS,
            1..=CLUBS,
            any::<Index>()
        )
            .prop_map(|(club, any, division, place, clubs, country)| {
                Step::Keep(club, any, division, place, clubs, country)
            }),
        1 => (0..1024u16, any::<Index>()).prop_map(|(slot, country)| Step::Arrival(slot, country)),
        1 => (any::<Index>(), prop::option::of(any::<(u8, u8)>()))
            .prop_map(|(club, any)| Step::Member(club, any)),
        1 => (any::<Index>(), 0..SLOT_ROUNDS).prop_map(|(comp, round)| Step::RoundName(comp, round)),
        1 => Just(Step::DecidedWeek),
        1 => Just(Step::InSlot),
        1 => (any::<bool>(), any::<bool>()).prop_map(|(taken, listed)| Step::Restore(taken, listed)),
        1 => Just(Step::NewSeason),
        1 => Just(Step::Reset),
        1 => (prop::bool::weighted(0.1), holder(), prop::bool::weighted(0.1))
            .prop_map(|(playoff, holder, held)| Step::Slots(playoff, holder, held)),
    ]
}

/// A career's case.
fn case() -> impl Strategy<Value = Case> {
    let slots = u16::try_from(SLOTS).expect("512 slots");
    let offsets = prop_oneof![
        3 => Just(Vec::new()),
        1 => vec((0..slots, -3i8..=3), 0..40),
    ];
    let pool_identities = u16::try_from(POOL_SLOTS + POOL_PAST).expect("a pool's identities");
    let pool = prop::option::of(vec((0..slots, 0..=pool_identities), 0..30));
    (
        prop_oneof![3 => Just(0u8), 1 => 1..=SEASONS],
        (
            any::<Index>(),
            prop::option::weighted(0.2, any::<(u8, u8)>()),
        ),
        offsets,
        pool,
        vec(step(), 10..70),
    )
        .prop_map(|(seasons, career, offsets, pool, steps)| Case {
            seasons,
            career,
            offsets,
            pool,
            steps,
        })
}

/// The level's clubs (`{file, ordinal}` words): the slots of a division at the world's start.
fn level_clubs(world: &World) -> Vec<u16> {
    let data = data(world);
    let country = TeamFileNumber(data.country);
    data.base
        .iter()
        .enumerate()
        .filter(|(_, base)| base.is_some())
        .map(|(slot, _)| {
            let slot = u16::try_from(slot).expect("512 slots");
            world.team_numbering().slot_team(country, slot)
        })
        .collect()
}

/// `state` as upstream holds it.
fn raw(state: &LevelCupState) -> CupDRaw {
    CupDRaw {
        season: state.season,
        round: state.round,
        drawn: state.drawn,
        results: state
            .results
            .iter()
            .map(|result| result.map_or(0, |side| 1 + u8::try_from(side.index()).expect("a side")))
            .collect(),
        hosts: state
            .hosts
            .iter()
            .map(|side| u8::try_from(side.index()).expect("a side"))
            .collect(),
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

/// `session` as upstream holds it.
fn raw_session(session: &LevelCupSession) -> CupDSession {
    CupDSession {
        last_division: session.end.last_division.to_vec(),
        place: session.end.place.to_vec(),
        arrival: session.end.arrival.to_vec(),
        ranked: session.ranked,
    }
}

/// A slot's contest as upstream's record states it.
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
            i8::try_from(cup.teams.len()).expect("64 clubs"),
            away_goals,
            round_names,
        ],
        round_rules,
        names: cup.names.clone().map(String::into_bytes),
        clubs: cup.teams.clone(),
    }
}

/// The pools of the case: the country's state with its slots' identities, none.
fn pools(country: u8, pool: Option<&Vec<(u16, u16)>>) -> (TeamPools, Option<Vec<u16>>) {
    let Some(pool) = pool else {
        return (TeamPools::new(), None);
    };
    let mut map = vec![0u16; POOL_SLOTS];
    for &(slot, identity) in pool {
        map[usize::from(slot)] = identity;
    }
    let state = PoolState {
        country,
        queue: Vec::new(),
        map: map.iter().map(|&raw| raw.checked_sub(1)).collect(),
    };
    let pools = TeamPools::from_states(vec![state]).expect("a pool");
    (pools, Some(map))
}

/// What our side answers to a step: the operation, its answer, the slots set and retired.
struct Ours {
    /// The operation.
    op: CupDOp,
    /// Its answer.
    number: i32,
    /// The slot built, its record.
    built: Option<(u16, SlotCup)>,
    /// The pairings after.
    pairings: Vec<u8>,
    /// A load's slots restored: the league cup's, the play-offs'.
    restored: Option<(Option<SlotCup>, Option<SlotCup>)>,
}

/// The career as it runs a case.
struct Career<'a> {
    /// The world.
    world: &'a World,
    /// The cup's data.
    data: &'a LevelCupData,
    /// The pools.
    pools: TeamPools,
    /// The setup upstream reads.
    setup: CupDSetup,
    /// The cup's state.
    state: LevelCupState,
    /// The session's season end.
    session: LevelCupSession,
    /// The calendar's week.
    week: u16,
    /// The level's clubs.
    level: Vec<u16>,
}

impl Career<'_> {
    /// The cup this season.
    fn cup(&self) -> LevelCup<'_> {
        LevelCup {
            data: self.data,
            numbering: self.world.team_numbering(),
            pools: &self.pools,
            seasons: self.setup.seasons,
            first_year: self.world.first_year(),
        }
    }

    /// The career's facts a step reads.
    fn facts(&self) -> LevelCupCareer {
        LevelCupCareer {
            club: self.setup.career.swap_bytes(),
            play_offs_slot_free: !self.setup.world_playoff
                && self.setup.play_offs_slot != PlayOffsSlot::Held,
            league_cup_slot_taken: self.setup.league_cup_slot != LeagueCupSlot::Empty,
        }
    }

    /// The pairings the contest under way holds.
    fn pairings(&self) -> Vec<u8> {
        let mut pairings = self.setup.pairings.clone();
        pairings.resize(SLOT_CLUBS, 0);
        pairings
    }

    /// The slot a step's build goes in.
    fn built(build: Option<LevelCupBuild>) -> Option<(u16, SlotCup)> {
        match build? {
            LevelCupBuild::Tie(record) => Some((PLAY_OFFS_SLOT, record)),
            LevelCupBuild::RoundOf64(record) => Some((LEAGUE_CUP_SLOT, record)),
        }
    }

    /// The career's slot set to a step's build, once both sides ran it.
    fn take_slot(&mut self, built: Option<&(u16, SlotCup)>) {
        match built {
            Some((PLAY_OFFS_SLOT, _)) => self.setup.play_offs_slot = PlayOffsSlot::Own,
            Some((_, record)) => {
                self.setup.league_cup_slot = LeagueCupSlot::Own;
                self.setup.cup_teams.clone_from(&record.teams);
            }
            None => {}
        }
    }

    /// The step `step` on our side, the setup made for upstream's.
    fn ours(&mut self, step: &Step) -> Result<Ours, TestCaseError> {
        let mut ours = Ours {
            op: CupDOp::DecidedWeek,
            number: 0,
            built: None,
            pairings: Vec::new(),
            restored: None,
        };
        let offsets = self.setup.offsets.clone();
        let facts = self.facts();
        let mut state = std::mem::take(&mut self.state);
        let mut session = std::mem::take(&mut self.session);
        match step {
            &Step::Advance(weeks) => {
                self.week = (self.week + weeks).min(LAST_WEEK);
                ours.op = CupDOp::Step(self.week);
                let cup = self.cup();
                let build = cup
                    .step(&mut state, (&session, &offsets), &facts, self.week)
                    .map_err(|error| TestCaseError::fail(format!("{error}")))?;
                ours.built = Self::built(build);
            }
            &Step::SeasonStart(key) => {
                self.setup.first_key = key;
                ours.op = CupDOp::SeasonStart;
                if let Some(key) = key {
                    let cup = self.cup();
                    let build = cup
                        .season_start(&mut state, (&session, &offsets), &facts, key)
                        .map_err(|error| TestCaseError::fail(format!("{error}")))?;
                    ours.built = Self::built(build);
                }
            }
            &Step::DecideOwn(second_won) => {
                let [home, away] = state.teams;
                self.setup.comp_id = self.data.tie_comp_id;
                ours.op = CupDOp::TieDecided(home, away, i32::from(second_won));
                let cup = self.cup();
                cup.tie_decided(&mut state, self.setup.comp_id, (home, away, second_won));
            }
            &Step::DecideAny(first, second, second_won, comp) => {
                self.setup.comp_id = COMP_IDS[comp.index(COMP_IDS.len())];
                ours.op = CupDOp::TieDecided(first, second, i32::from(second_won));
                let cup = self.cup();
                cup.tie_decided(&mut state, self.setup.comp_id, (first, second, second_won));
            }
            &Step::DecideSlot(pick, second_won, swapped) => {
                self.setup.comp_id = self.data.round_of_64_comp_id;
                let cup = self.cup();
                let ties = cup.round_ties(&state, usize::from(state.round));
                let (mut first, mut second) = (0, 0);
                if !ties.is_empty() {
                    let tie = ties.start + pick.index(ties.len());
                    first = cup.side(&state, tie, Side::First).swap_bytes();
                    second = cup.side(&state, tie, Side::Second).swap_bytes();
                }
                if swapped {
                    (first, second) = (second, first);
                }
                ours.op = CupDOp::TieDecided(first, second, i32::from(second_won));
                cup.tie_decided(&mut state, self.setup.comp_id, (first, second, second_won));
            }
            Step::Arrange(current, pairings) => {
                self.setup.comp_id = self.data.round_of_64_comp_id;
                self.setup.current_round = i16::try_from(*current).expect("8 rounds");
                self.setup.pairings.clone_from(pairings);
                ours.op = CupDOp::ArrangeNextRound;
                let mut arranged = self.pairings();
                let cup = self.cup();
                cup.arrange_next_round(
                    &mut state,
                    (self.setup.comp_id, *current),
                    &self.setup.cup_teams,
                    &mut arranged,
                );
                ours.pairings = arranged;
            }
            &Step::Keep(club, any, division, place, clubs, country) => {
                let team = any.unwrap_or_else(|| self.level[club.index(self.level.len())]);
                let country = COUNTRIES[country.index(COUNTRIES.len())];
                ours.op = CupDOp::KeepPlace(country, division, team, place, clubs);
                let cup = self.cup();
                cup.keep_place(&mut session, (country, division), team, (place, clubs));
            }
            &Step::Arrival(slot, country) => {
                let country = COUNTRIES[country.index(COUNTRIES.len())];
                ours.op = CupDOp::NoteArrival(country, slot);
                let cup = self.cup();
                cup.note_arrival(&mut session, country, slot);
            }
            &Step::Member(club, any) => {
                let [file, ordinal] = any.map_or_else(
                    || self.level[club.index(self.level.len())].to_be_bytes(),
                    |(file, ordinal)| [file, ordinal],
                );
                ours.op = CupDOp::Member(file, ordinal);
                let team = TeamId {
                    file: TeamFileNumber(file),
                    ordinal: TeamOrdinal(ordinal),
                };
                ours.number = i32::from(self.cup().member(team, &offsets));
            }
            &Step::RoundName(comp, round) => {
                let comp = COMP_IDS[comp.index(COMP_IDS.len())];
                ours.op = CupDOp::RoundStringIndex(comp, round);
                ours.number = self
                    .cup()
                    .round_name_index(&state, comp, round)
                    .map_or(-1, i32::from);
            }
            Step::DecidedWeek => {
                ours.number = self.cup().decided_week(&state).map_or(0, i32::from);
            }
            Step::InSlot => {
                ours.op = CupDOp::InSlot4;
                let holds = self.setup.play_offs_slot == PlayOffsSlot::Own;
                ours.number = match state.slot_tie(holds) {
                    None => 0,
                    Some(SlotTie::Decided) => IN_SLOT_DECIDED,
                    Some(SlotTie::Live) => IN_SLOT_LIVE,
                };
            }
            &Step::Restore(taken, listed) => {
                self.setup.play_offs_slot = if taken {
                    PlayOffsSlot::Held
                } else {
                    PlayOffsSlot::Empty
                };
                self.setup.league_cup_slot = LeagueCupSlot::Empty;
                self.setup.slot_in_calendar = listed;
                ours.op = CupDOp::RestoreSlot;
                let restored = self.cup().restore_slots(&state, taken, listed);
                ours.restored = Some((restored.league_cup, restored.play_offs));
            }
            Step::NewSeason => {
                self.setup.seasons = self.setup.seasons.saturating_add(1);
                self.week = 0;
                ours.op = CupDOp::DecidedWeek;
                ours.number = self.cup().decided_week(&state).map_or(0, i32::from);
            }
            Step::Reset => {
                ours.op = CupDOp::Reset;
                state = LevelCupState::default();
            }
            &Step::Slots(playoff, holder, held) => {
                self.setup.world_playoff = playoff;
                if self.setup.play_offs_slot != PlayOffsSlot::Own || holder != PlayOffsSlot::Empty {
                    self.setup.play_offs_slot = holder;
                }
                if held {
                    self.setup.league_cup_slot = LeagueCupSlot::Held;
                }
                ours.number = self.cup().decided_week(&state).map_or(0, i32::from);
            }
        }
        if ours.pairings.is_empty() {
            ours.pairings = self.pairings();
        }
        self.state = state;
        self.session = session;
        Ok(ours)
    }

    /// The slots after a load's restore, as it set them.
    fn restored(&mut self, restored: &(Option<SlotCup>, Option<SlotCup>)) {
        if let Some(league_cup) = &restored.0 {
            self.setup.league_cup_slot = LeagueCupSlot::Own;
            self.setup.cup_teams.clone_from(&league_cup.teams);
        }
        if restored.1.is_some() {
            self.setup.play_offs_slot = PlayOffsSlot::Own;
        }
    }
}

/// Upstream's state, its drawn sides past those its draw wrote taken from ours (its static
/// buffer's earlier draw's, never read).
fn masked(mut theirs: CupDRaw, ours: &CupDRaw, rounds: usize) -> CupDRaw {
    if theirs.generated != 0 {
        let first_round = 1usize << (rounds - 2);
        let written = 2 * (usize::from(theirs.preliminary) + first_round);
        for (side, &mine) in theirs.sides.iter_mut().zip(&ours.sides).skip(written) {
            *side = mine;
        }
    }
    theirs
}

/// Runs `case` on both sides.
fn check(world: &World, case: &Case) -> Result<(), TestCaseError> {
    let data = data(world);
    let numbering = world.team_numbering();
    let country = TeamFileNumber(data.country);
    let level = level_clubs(world);
    let base = usize::from(numbering.base(country));
    let mut offsets = vec![0i8; GLOBAL_TEAM_NUMBERS];
    for &(slot, offset) in &case.offsets {
        offsets[base + usize::from(slot)] = offset;
    }
    let (pools, pool_map) = pools(data.country, case.pool.as_ref());
    let career = case.career.1.map_or_else(
        || level[case.career.0.index(level.len())],
        |(file, ordinal)| u16::from_be_bytes([file, ordinal]),
    );
    let mut run = Career {
        world,
        data,
        pools,
        setup: CupDSetup {
            seasons: case.seasons,
            second_files: numbering
                .second_files
                .iter()
                .map(|second| (second.country.0, second.file.0))
                .collect(),
            country_base: numbering.base(country),
            offsets,
            pool_map,
            career,
            ..CupDSetup::default()
        },
        state: LevelCupState::default(),
        session: LevelCupSession {
            end: GroupedCupEnd {
                last_division: [0; SLOTS],
                place: [0; SLOTS],
                arrival: [0; ARRIVAL_BYTES],
            },
            ranked: 0,
        },
        week: 0,
        level,
    };
    let mut oracle = Oracle::lock();
    for (index, step) in case.steps.iter().enumerate() {
        let before = (raw(&run.state), raw_session(&run.session));
        let ours = run.ours(step)?;
        let (answer, theirs, their_session) =
            oracle.level_cup(&run.setup, (&before.0, &before.1), ours.op);
        run.take_slot(ours.built.as_ref());
        let mine = raw(&run.state);
        let context = format!("step {index} {step:?}");
        let CupDAnswer {
            number,
            set,
            retired,
            pairings,
            league_cup,
            play_offs,
        } = answer;
        prop_assert_eq!(number, ours.number, "{}", context);
        let built: Vec<_> = ours
            .built
            .iter()
            .map(|(slot, cup)| (*slot, record(cup)))
            .collect();
        prop_assert_eq!(&set, &built, "{}", context);
        let retired_ours: Vec<u8> = ours
            .built
            .iter()
            .map(|&(slot, _)| u8::try_from(slot).expect("a slot"))
            .collect();
        prop_assert_eq!(retired, retired_ours, "{}", context);
        prop_assert_eq!(pairings, ours.pairings, "{}", context);
        if let Some(restored) = &ours.restored {
            prop_assert_eq!(league_cup, restored.0.as_ref().map(record), "{}", context);
            prop_assert_eq!(play_offs, restored.1.as_ref().map(record), "{}", context);
            run.restored(restored);
        }
        prop_assert_eq!(
            masked(theirs, &mine, data.rounds.len()),
            mine,
            "{}",
            context
        );
        prop_assert_eq!(their_session, raw_session(&run.session), "{}", context);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_career_s_level_cup_is_upstream_s(case in case()) {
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
    let data = data(world);
    assert_eq!(data.rounds.len(), 8, "the Coppa Italia Serie D's rounds");
    assert!(!level_clubs(world).is_empty());
}
