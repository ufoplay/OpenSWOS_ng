//! `openswos_core::competition::slot_cups` against upstream's three world cups of the play-offs'
//! slot run together (M8 #6e4a: src/world_cupd.c, src/world_supercup.c, src/ic2026.c, their
//! questions about the slot each other's own), in World 2026-27 (its completed package on our
//! side, its baked tables on upstream's). A career: its club (one of the level cup's, a Super
//! Cup's first entrants, the first season's cup's, any), the world's first season or a later
//! one, the game, a world play-off, the slots' holders; a run of steps: the calendar's days (on
//! and near the cups' weeks), the season's start, the next season, the career club's tie decided
//! (or any tie of any contest), a load's restore, a round's name, each cup's tie arranged (live,
//! decided this season or before, its week) so that the cups meet in the slot. Each answer, each
//! record built or restored, the slots' holders, the cups' states, the seasons' lines and the
//! generator after alike. Without the completed package (`just world_complete_2627`) the check
//! is skipped; without upstream's checkout the oracle is not built and these tests are not
//! either.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_common::TeamFileNumber;
use openswos_core::World;
use openswos_core::career::season_extra::SeasonExtras;
use openswos_core::competition::first_season_cup::{
    FirstSeasonCup, FirstSeasonCupState, ResultLine,
};
use openswos_core::competition::level_cup::{LevelCup, LevelCupSession, LevelCupState};
use openswos_core::competition::rules_library::Winners;
use openswos_core::competition::slot_cup::{SlotCup, SlotTie};
use openswos_core::competition::slot_cups::{
    LeagueCupHolder, PlayOffsHolder, SlotBuild, SlotCups, SlotCupsCareer, SlotCupsSeason,
    SlotCupsState, SlotHolders,
};
use openswos_core::competition::super_cup::{
    NationalRound, SuperCupState, SuperCups, TieKind, UefaRound,
};
use openswos_core::competition::team_pool::TeamPools;
use openswos_oracle::Oracle;
use openswos_oracle::first_season_cup::{EXTRA_LINES, EXTRA_SEASONS, ExtraLineRaw, Ic2026Raw};
use openswos_oracle::level_cup::{CupDRaw, CupDRecord, CupDSession, CupDSetup};
use openswos_oracle::rng::RandState;
use openswos_oracle::slot_cups::{
    LeagueCupHolder as TheirLeagueCup, PlayOffsHolder as TheirPlayOffs, SlotCupsAnswer, SlotCupsOp,
    SlotCupsSetup,
};
use openswos_oracle::super_cup::{KeptRaw, SuperCupRaw, WinnersRaw};
use openswos_rng::{Generator, Rng};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use openswos_world_rules_resource::{
    FirstSeasonCup as FirstSeasonCupData, LevelCup as LevelCupData, SuperCupLeague,
    SuperCups as SuperCupsData,
};
use proptest::prelude::*;
use proptest::sample::Index;

/// The global team numbers the season's offsets cover (`GLOBAL_TEAM_NUMBERS`).
const GLOBAL_TEAM_NUMBERS: usize = 2560;

/// The league cup's slot and the play-offs' (`Career_SetCurrentCompetitionSlot`'s slots).
const LEAGUE_CUP_SLOT: u16 = 2;

/// See [`LEAGUE_CUP_SLOT`].
const PLAY_OFFS_SLOT: u16 = 4;

/// A Super Cup's decided week drawn near the level cup's: one before it to one after it.
const NEAR_DECIDED: std::ops::RangeInclusive<i16> = -1..=1;

/// A slot's tie decided, still to play (`*_InSlot4`'s 1, 2; 0 not the cup's).
const IN_SLOT: [i32; 2] = [1, 2];

/// `WorldCups_RoundStringIndex`'s chain's answer for another contest.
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
const ADVANCE: u16 = 8;

/// The weeks a career's calendar reaches.
const LAST_WEEK: u16 = 130;

/// A day drawn near a cup's week: this many before its entry, to one after.
const NEAR: std::ops::RangeInclusive<i16> = -2..=1;

/// The seasons a case starts in at most, and reaches.
const SEASONS: u8 = 3;

/// The season's record's row the first season's cup's lines go to.
const SEASON_ROW: i32 = 0;

/// The competition ids a decided tie or a round's name is of besides the cups' own: a
/// play-off's, any.
const OTHER_COMP_IDS: [u8; 2] = [200, 47];

/// Clubs of none of the cups: Albania's first, Italy's last.
const OTHER_CLUBS: [u16; 2] = [0x0000, 0x14FF];

/// World 2026-27, completed, none without the package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// The world's three cups' data.
fn data(world: &World) -> (&LevelCupData, &SuperCupsData, &FirstSeasonCupData) {
    let simulated = world
        .simulated_cups()
        .expect("World 2026-27's simulated cups");
    (
        simulated.level_cup.as_ref().expect("its level cup"),
        world.super_cups().expect("its Super Cups"),
        simulated
            .first_season_cup
            .as_ref()
            .expect("its first season's cup"),
    )
}

/// The clubs drawn (team words, the file high): the level's, the Super Cups' first entrants,
/// the first season's cup's, two of none.
fn clubs(world: &World) -> Vec<u16> {
    let (level, super_cups, first) = data(world);
    let country = TeamFileNumber(level.country);
    let mut clubs: Vec<u16> = level
        .base
        .iter()
        .enumerate()
        .filter(|(_, base)| base.is_some())
        .map(|(slot, _)| {
            let slot = u16::try_from(slot).expect("512 slots");
            world.team_numbering().slot_team(country, slot)
        })
        .chain(super_cups.cups.iter().flat_map(|cup| {
            cup.entrants.iter().map(|entrant| {
                u16::from_be_bytes([entrant.first_season.file, entrant.first_season.ordinal])
            })
        }))
        .chain(
            first
                .rounds
                .iter()
                .flat_map(|round| round.first.into_iter().chain([round.second]))
                .map(|club| u16::from_be_bytes([club.file, club.ordinal])),
        )
        .chain(OTHER_CLUBS)
        .collect();
    clubs.sort_unstable();
    clubs.dedup();
    clubs
}

/// The cups' weeks: the level cup's rounds', the Super Cups' and their finals', the first
/// season's cup's rounds'.
fn cup_weeks(world: &World) -> Vec<u8> {
    let (level, super_cups, first) = data(world);
    let mut weeks: Vec<u8> = level
        .rounds
        .iter()
        .flat_map(|round| [round.week, round.second_week])
        .chain(
            super_cups
                .cups
                .iter()
                .flat_map(|cup| [cup.week, cup.final_week]),
        )
        .chain(first.rounds.iter().map(|round| round.week))
        .filter(|&week| week != 0)
        .collect();
    weeks.sort_unstable();
    weeks.dedup();
    weeks
}

/// A holder of the play-offs' slot drawn.
fn play_offs() -> impl Strategy<Value = PlayOffsHolder> {
    prop_oneof![
        3 => Just(PlayOffsHolder::Empty),
        1 => Just(PlayOffsHolder::LevelCup),
        1 => Just(PlayOffsHolder::SuperCup),
        1 => Just(PlayOffsHolder::FirstSeasonCup),
        1 => Just(PlayOffsHolder::Other),
    ]
}

/// A holder of the league cup's slot drawn.
fn league_cup() -> impl Strategy<Value = LeagueCupHolder> {
    prop_oneof![
        3 => Just(LeagueCupHolder::Empty),
        1 => Just(LeagueCupHolder::LevelCup),
        1 => Just(LeagueCupHolder::Other),
    ]
}

/// A tie arranged: still to play, its season this one, its other club, its week (and its
/// second leg's).
#[derive(Debug, Clone, Copy)]
struct Tie {
    /// Still to play (built).
    live: bool,
    /// Of this season (else the last).
    this: bool,
    /// The other club.
    other: Index,
    /// Its week.
    week: u8,
    /// Two legs (the level cup's), a final (a Super Cup's).
    second: bool,
}

/// A tie drawn.
fn tie() -> impl Strategy<Value = Tie> {
    (
        any::<bool>(),
        prop_oneof![3 => Just(true), 1 => Just(false)],
        any::<Index>(),
        1..=u8::try_from(LAST_WEEK).expect("a week"),
        any::<bool>(),
    )
        .prop_map(|(live, this, other, week, second)| Tie {
            live,
            this,
            other,
            week,
            second,
        })
}

/// A step of the career.
#[derive(Debug, Clone)]
enum Step {
    /// The calendar advances this many weeks, its day played.
    Advance(u16),
    /// The day near a cup's week: the week drawn, the weeks off.
    Near(Index, i16),
    /// The season's start, its first entry's key or none.
    SeasonStart(Option<u8>),
    /// The world's next season.
    NextSeason,
    /// The tie of the cup holding the slot (else the cup drawn) decided: the second winning,
    /// its clubs swapped.
    DecideOwn(Index, bool, bool),
    /// Any tie decided: its clubs, the second winning, the contest (the cups' or another).
    DecideAny(Index, Index, bool, Index),
    /// A load's restore: the play-offs' slot a play-off's, the league cup's slot another
    /// contest's, the slot's game in the season's list.
    Restore(bool, bool, bool),
    /// A round's name: the contest (the cups' or another), its round.
    RoundName(Index, u16),
    /// The slots' holders.
    Hold(PlayOffsHolder, LeagueCupHolder),
    /// A world play-off under way or not.
    WorldPlayoff(bool),
    /// The game: a club's career, a national team's manager.
    Game(bool, bool),
    /// Another career club.
    Club(Index),
    /// The level cup's tie arranged.
    Level(Tie),
    /// The Super Cups' tie arranged: the national one's or the UEFA one's, its last built.
    SuperCup(Tie, bool, Option<bool>),
    /// The first season's cup's tie arranged: its stage.
    FirstSeasonCup(Tie, u8),
    /// The Super Cups', the first season's cup's and the seasons' lines reset.
    Reset,
    /// A state arranged at a boundary the next step meets.
    Arrange(Arrange),
}

/// A state arranged at a boundary the next step meets.
#[derive(Debug, Clone, Copy)]
enum Arrange {
    /// The career club the second club of a round of the first season's cup, the round next,
    /// the day before its week, the slot empty: a world play-off or not, the world's first season
    /// or a later one.
    FirstSeasonDue(Index, bool, bool),
    /// The level cup's tie decided this season at a week, the career club's league's Super Cup
    /// decided this season at a week near it (the weeks off), the season's game in the list.
    RestoreMeet(u8, i16),
}

/// A case: the career club, the first season, the game's generator, the steps.
#[derive(Debug, Clone)]
struct Case {
    /// The career club.
    club: Index,
    /// The world's seasons played.
    seasons: u8,
    /// The generator's seed, index and key.
    generator: [u8; 3],
    /// The steps.
    steps: Vec<Step>,
}

/// A step drawn.
fn step() -> impl Strategy<Value = Step> {
    let index = any::<Index>;
    prop_oneof![
        6 => (0..=ADVANCE).prop_map(Step::Advance),
        6 => (index(), NEAR).prop_map(|(week, off)| Step::Near(week, off)),
        1 => proptest::option::of(any::<u8>()).prop_map(Step::SeasonStart),
        1 => Just(Step::NextSeason),
        3 => (index(), any::<bool>(), any::<bool>())
            .prop_map(|(cup, won, swapped)| Step::DecideOwn(cup, won, swapped)),
        1 => (index(), index(), any::<bool>(), index())
            .prop_map(|(a, b, won, comp)| Step::DecideAny(a, b, won, comp)),
        2 => (any::<bool>(), any::<bool>(), any::<bool>())
            .prop_map(|(other, league, listed)| Step::Restore(other, league, listed)),
        1 => (index(), 0..8u16).prop_map(|(comp, round)| Step::RoundName(comp, round)),
        2 => (play_offs(), league_cup()).prop_map(|(play_offs, league)| Step::Hold(play_offs, league)),
        1 => prop_oneof![4 => Just(false), 1 => Just(true)].prop_map(Step::WorldPlayoff),
        1 => (prop_oneof![9 => Just(true), 1 => Just(false)], prop_oneof![9 => Just(false), 1 => Just(true)])
            .prop_map(|(career, national)| Step::Game(career, national)),
        1 => index().prop_map(Step::Club),
        2 => tie().prop_map(Step::Level),
        2 => (tie(), any::<bool>(), proptest::option::of(any::<bool>()))
            .prop_map(|(tie, uefa, last)| Step::SuperCup(tie, uefa, last)),
        2 => (tie(), 0..=3u8).prop_map(|(tie, stage)| Step::FirstSeasonCup(tie, stage)),
        1 => Just(Step::Reset),
    ]
}

/// A run of steps drawn: a step, or a state arranged at a boundary and the step meeting it (the
/// first season's cup's round due with a world play-off or in a later season; a load's restore
/// of a Super Cup decided near the level cup's decided tie).
fn run() -> impl Strategy<Value = Vec<Step>> {
    let week = 1..=u8::try_from(LAST_WEEK).expect("a week");
    prop_oneof![
        14 => step().prop_map(|step| vec![step]),
        1 => (any::<Index>(), any::<bool>(), prop_oneof![3 => Just(false), 1 => Just(true)])
            .prop_map(|(round, playoff, later)| vec![
                Step::Arrange(Arrange::FirstSeasonDue(round, playoff, later)),
                Step::Advance(0),
            ]),
        1 => (week, NEAR_DECIDED).prop_map(|(week, off)| vec![
            Step::Arrange(Arrange::RestoreMeet(week, off)),
            Step::Restore(false, false, true),
        ]),
    ]
}

/// A case drawn.
fn case() -> impl Strategy<Value = Case> {
    (
        any::<Index>(),
        prop_oneof![2 => Just(0u8), 1 => 1..=SEASONS],
        any::<[u8; 3]>(),
        proptest::collection::vec(run(), 1..40),
    )
        .prop_map(|(club, seasons, generator, runs)| Case {
            club,
            seasons,
            generator,
            steps: runs.concat(),
        })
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
            i8::try_from(cup.teams.len()).expect("64 clubs at most"),
            away_goals,
            round_names,
        ],
        round_rules,
        names: cup.names.clone().map(String::into_bytes),
        clubs: cup.teams.clone(),
    }
}

/// The level cup's state as upstream holds it.
fn level_raw(state: &LevelCupState) -> CupDRaw {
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

/// The level cup's session as upstream holds it.
fn session_raw(session: &LevelCupSession) -> CupDSession {
    CupDSession {
        last_division: session.end.last_division.to_vec(),
        place: session.end.place.to_vec(),
        arrival: session.end.arrival.to_vec(),
        ranked: session.ranked,
    }
}

/// Upstream's level cup's state, its drawn sides past those its draw wrote taken from ours
/// (its static buffer's earlier draw's, never read).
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

/// A tie's cup's code, 0 none.
fn kind_code(kind: Option<TieKind>) -> u8 {
    kind.map_or(0, u8::from)
}

/// The Super Cups' state as upstream holds it.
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

/// The first season's cup's state as upstream holds it.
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

/// Our play-offs' slot's holder as upstream's test names it.
fn their_play_offs(holder: PlayOffsHolder) -> TheirPlayOffs {
    match holder {
        PlayOffsHolder::Empty => TheirPlayOffs::Empty,
        PlayOffsHolder::LevelCup => TheirPlayOffs::LevelCup,
        PlayOffsHolder::SuperCup => TheirPlayOffs::SuperCup,
        PlayOffsHolder::FirstSeasonCup => TheirPlayOffs::FirstSeasonCup,
        PlayOffsHolder::Other => TheirPlayOffs::Other,
    }
}

/// Our league cup's slot's holder as upstream's test names it.
fn their_league_cup(holder: LeagueCupHolder) -> TheirLeagueCup {
    match holder {
        LeagueCupHolder::Empty => TheirLeagueCup::Empty,
        LeagueCupHolder::LevelCup => TheirLeagueCup::LevelCup,
        LeagueCupHolder::Other => TheirLeagueCup::Other,
    }
}

/// A slot's tie as `*_InSlot4` answers it.
fn in_slot(tie: Option<SlotTie>) -> i32 {
    let [decided, live] = IN_SLOT;
    match tie {
        None => 0,
        Some(SlotTie::Decided) => decided,
        Some(SlotTie::Live) => live,
    }
}

/// Our answer to a step: upstream's op, its number, the records built, those restored.
#[derive(Default)]
struct Ours {
    /// Upstream's op, none for a step of the career only.
    op: Option<SlotCupsOp>,
    /// The number.
    number: i32,
    /// The records built, in turn.
    built: Vec<SlotBuild>,
    /// The records restored: the league cup's slot's, the play-offs'.
    restored: Option<(Option<SlotCup>, Option<SlotCup>)>,
}

/// A career's run on our side, and the setup upstream's is called with.
struct Career<'a> {
    /// The world.
    world: &'a World,
    /// The clubs drawn.
    clubs: Vec<u16>,
    /// The cups' weeks.
    weeks: Vec<u8>,
    /// The pools (none).
    pools: TeamPools,
    /// The setup.
    setup: SlotCupsSetup,
    /// The cups' states.
    state: SlotCupsState,
    /// The slots' holders.
    holders: SlotHolders,
    /// The level cup's session.
    session: LevelCupSession,
    /// The seasons' lines.
    extras: SeasonExtras,
    /// The generators.
    rng: Rng,
    /// The calendar's week.
    week: u16,
}

impl Career<'_> {
    /// The cups.
    fn cups(&self) -> SlotCups<'_> {
        let (level, super_cups, first) = data(self.world);
        SlotCups {
            level_cup: Some(LevelCup {
                data: level,
                numbering: self.world.team_numbering(),
                pools: &self.pools,
                seasons: self.setup.level_cup.seasons,
                first_year: self.world.first_year(),
            }),
            super_cups: Some(SuperCups { data: super_cups }),
            first_season_cup: Some(FirstSeasonCup { data: first }),
        }
    }

    /// The career's facts.
    fn facts(&self) -> SlotCupsCareer {
        SlotCupsCareer {
            club: self.setup.level_cup.career,
            plays: self.setup.career_game && !self.setup.national_selector,
            seasons: self.setup.level_cup.seasons,
            world_playoff: self.setup.level_cup.world_playoff,
        }
    }

    /// A club drawn.
    fn club(&self, club: Index) -> u16 {
        self.clubs[club.index(self.clubs.len())]
    }

    /// The lines a step gave kept, frozen, in the season's row.
    fn keep(&mut self, lines: Vec<ResultLine>) {
        let row = usize::try_from(SEASON_ROW).expect("a row");
        for line in lines {
            let _ = self.extras.freeze(row, line.name.as_bytes(), line.code);
        }
    }

    /// The day of key `key` on our side.
    fn day(&mut self, ours: &mut Ours, key: u8) -> Result<(), TestCaseError> {
        ours.op = Some(SlotCupsOp::Day(key));
        let (facts, winners) = (self.facts(), Winners::default());
        let offsets = vec![0i8; GLOBAL_TEAM_NUMBERS];
        let session = self.session.clone();
        let season = SlotCupsSeason {
            session: &session,
            offsets: &offsets,
            winners: &winners,
        };
        let mut lines = Vec::new();
        let mut state = std::mem::take(&mut self.state);
        let mut holders = self.holders;
        let mut rng = std::mem::take(&mut self.rng);
        let built = self
            .cups()
            .day(
                (&mut state, &mut holders),
                (&facts, &season),
                key,
                (&mut rng, &mut lines),
            )
            .map_err(|error| TestCaseError::fail(format!("the level cup: {error}")))?;
        (self.state, self.holders, self.rng) = (state, holders, rng);
        self.keep(lines);
        ours.built = built;
        Ok(())
    }

    /// The other club of a tie arranged: drawn, not the career's.
    fn other(&self, other: Index) -> u16 {
        let at = other.index(self.clubs.len());
        let club = self.clubs[at];
        if club == self.setup.level_cup.career {
            self.clubs[(at + 1) % self.clubs.len()]
        } else {
            club
        }
    }

    /// A tie arranged's season.
    fn season_of(&self, this: bool) -> u8 {
        let seasons = self.setup.level_cup.seasons;
        if this {
            seasons.wrapping_add(1)
        } else {
            seasons
        }
    }

    /// The comp id of contest `comp` drawn: the level cup's two, a Super Cup's, the first
    /// season's cup's, another's.
    fn comp_id(&self, comp: Index) -> u8 {
        let (level, super_cups, first) = data(self.world);
        let ids: Vec<u8> = [
            level.tie_comp_id,
            level.round_of_64_comp_id,
            super_cups.comp_id,
            first.comp_id,
        ]
        .into_iter()
        .chain(OTHER_COMP_IDS)
        .collect();
        ids[comp.index(ids.len())]
    }

    /// The step `step` on our side, the setup made for upstream's.
    #[expect(clippy::too_many_lines, reason = "one arm a step")]
    fn ours(&mut self, step: &Step) -> Result<Ours, TestCaseError> {
        let mut ours = Ours::default();
        let (level, super_cups, first) = data(self.world);
        match step {
            &Step::Advance(weeks) => {
                self.week = (self.week + weeks).min(LAST_WEEK);
                let key = u8::try_from(self.week).expect("a week");
                self.day(&mut ours, key)?;
            }
            &Step::Near(week, off) => {
                let week = i16::from(self.weeks[week.index(self.weeks.len())]);
                let key = (week - 1 + off).max(0);
                self.week = u16::try_from(key).expect("a week");
                self.day(&mut ours, u8::try_from(key).expect("a key"))?;
            }
            &Step::SeasonStart(first_key) => {
                self.setup.level_cup.first_key = first_key;
                ours.op = Some(SlotCupsOp::SeasonStart);
                let (facts, winners) = (self.facts(), Winners::default());
                let offsets = vec![0i8; GLOBAL_TEAM_NUMBERS];
                let session = self.session.clone();
                let season = SlotCupsSeason {
                    session: &session,
                    offsets: &offsets,
                    winners: &winners,
                };
                let mut state = std::mem::take(&mut self.state);
                let mut holders = self.holders;
                ours.built = self
                    .cups()
                    .season_start((&mut state, &mut holders), (&facts, &season), first_key)
                    .map_err(|error| TestCaseError::fail(format!("the level cup: {error}")))?;
                (self.state, self.holders) = (state, holders);
            }
            Step::NextSeason => {
                let seasons = &mut self.setup.level_cup.seasons;
                *seasons = (*seasons + 1).min(SEASONS);
                self.week = 0;
            }
            &Step::DecideOwn(cup, second_won, swapped) => {
                let holder = match self.holders.play_offs {
                    PlayOffsHolder::Empty | PlayOffsHolder::Other => [
                        PlayOffsHolder::LevelCup,
                        PlayOffsHolder::SuperCup,
                        PlayOffsHolder::FirstSeasonCup,
                    ][cup.index(3)],
                    holder @ (PlayOffsHolder::LevelCup
                    | PlayOffsHolder::SuperCup
                    | PlayOffsHolder::FirstSeasonCup) => holder,
                };
                let (teams, comp_id) = match holder {
                    PlayOffsHolder::LevelCup => (self.state.level_cup.teams, level.tie_comp_id),
                    PlayOffsHolder::SuperCup => (self.state.super_cup.teams, super_cups.comp_id),
                    PlayOffsHolder::FirstSeasonCup
                    | PlayOffsHolder::Empty
                    | PlayOffsHolder::Other => (self.state.first_season_cup.teams, first.comp_id),
                };
                let [mut a, mut b] = teams;
                if swapped {
                    (a, b) = (b, a);
                }
                self.decide(&mut ours, (a, b, second_won), comp_id);
            }
            &Step::DecideAny(a, b, second_won, comp) => {
                let (a, b) = (self.club(a), self.club(b));
                let comp_id = self.comp_id(comp);
                self.decide(&mut ours, (a, b, second_won), comp_id);
            }
            &Step::Restore(other, league, listed) => {
                self.holders = SlotHolders {
                    play_offs: if other {
                        PlayOffsHolder::Other
                    } else {
                        PlayOffsHolder::Empty
                    },
                    league_cup: if league {
                        LeagueCupHolder::Other
                    } else {
                        LeagueCupHolder::Empty
                    },
                };
                self.sync_holders();
                self.setup.level_cup.slot_in_calendar = listed;
                ours.op = Some(SlotCupsOp::Restore);
                let seasons = self.setup.level_cup.seasons;
                let mut holders = self.holders;
                let restored = self
                    .cups()
                    .restore(&self.state, &mut holders, (seasons, listed));
                self.holders = holders;
                ours.restored = Some((restored.league_cup, restored.play_offs));
            }
            &Step::RoundName(comp, round) => {
                let comp_id = self.comp_id(comp);
                ours.op = Some(SlotCupsOp::RoundName(comp_id, round));
                ours.number = self
                    .cups()
                    .round_name_index(&self.state, comp_id, round)
                    .map_or(NOT_OURS, i32::from);
            }
            &Step::Hold(play_offs, league_cup) => {
                self.holders = SlotHolders {
                    play_offs,
                    league_cup,
                };
            }
            &Step::WorldPlayoff(playoff) => self.setup.level_cup.world_playoff = playoff,
            &Step::Game(career, national) => {
                self.setup.career_game = career;
                self.setup.national_selector = national;
            }
            &Step::Club(club) => self.setup.level_cup.career = self.club(club),
            &Step::Level(tie) => {
                let other = self.other(tie.other);
                let season = self.season_of(tie.this);
                let state = &mut self.state.level_cup;
                state.built = tie.live;
                state.season = season;
                state.teams = [self.setup.level_cup.career, other];
                state.legs = if tie.second { 2 } else { 1 };
                state.weeks = [tie.week, tie.week.saturating_add(1)];
            }
            &Step::SuperCup(tie, uefa, last) => {
                let other = self.other(tie.other);
                let season = self.season_of(tie.this);
                let [country, _] = self.setup.level_cup.career.to_be_bytes();
                let entry = super_cups
                    .cups
                    .iter()
                    .position(|cup| {
                        cup.league
                            == if uefa {
                                SuperCupLeague::Uefa
                            } else {
                                SuperCupLeague::Country(country)
                            }
                    })
                    .unwrap_or(0);
                let kind = if uefa {
                    TieKind::Uefa
                } else {
                    TieKind::National
                };
                let state = &mut self.state.super_cup;
                state.built = tie.live.then_some(kind);
                state.is_final = tie.second;
                state.week = tie.week;
                state.teams = [self.setup.level_cup.career, other];
                state.last = last.map(|uefa| {
                    if uefa {
                        TieKind::Uefa
                    } else {
                        TieKind::National
                    }
                });
                if uefa {
                    state.uefa_season = season;
                    state.uefa_round = if tie.live {
                        UefaRound::Built
                    } else {
                        UefaRound::Done
                    };
                    state.uefa_winner = if tie.second { other } else { 0 };
                } else {
                    state.season = season;
                    state.entry = u8::try_from(entry).expect("16 Super Cups at most");
                    state.round = if tie.live {
                        NationalRound::FinalDue
                    } else {
                        NationalRound::Done
                    };
                }
                ours.op = Some(self.load());
            }
            &Step::FirstSeasonCup(tie, stage) => {
                let other = self.other(tie.other);
                let last = u8::try_from(first.rounds.len() - 1).expect("3 rounds");
                let state = &mut self.state.first_season_cup;
                state.built = tie.live;
                // A tie built past the rounds is not drawn: upstream's decision of it reads and
                // writes past its tables (#6e2).
                state.stage = if tie.live { stage.min(last) } else { stage };
                state.running = tie.this;
                state.lines_done = tie.second;
                state.week = tie.week;
                state.teams = [self.setup.level_cup.career, other];
                ours.op = Some(self.load());
            }
            // Arranged before the step (`check`): both sides load it.
            Step::Arrange(_) => ours.op = Some(self.load()),
            Step::Reset => {
                self.state.super_cup = SuperCupState::default();
                self.state.first_season_cup = FirstSeasonCupState::default();
                self.extras = SeasonExtras::default();
                ours.op = Some(SlotCupsOp::Reset);
            }
        }
        Ok(ours)
    }

    /// A tie decided in contest `comp_id` on our side.
    fn decide(&mut self, ours: &mut Ours, (a, b, second_won): (u16, u16, bool), comp_id: u8) {
        self.setup.level_cup.comp_id = comp_id;
        ours.op = Some(SlotCupsOp::TieDecided(a, b, i32::from(second_won)));
        let facts = self.facts();
        let mut lines = Vec::new();
        let mut state = std::mem::take(&mut self.state);
        self.cups().tie_decided(
            &mut state,
            (&facts, comp_id),
            (a, b, second_won),
            &mut lines,
        );
        self.state = state;
        self.keep(lines);
    }

    /// The Super Cups' and the first season's cup's states loaded into upstream's.
    fn load(&self) -> SlotCupsOp {
        SlotCupsOp::Load(
            Box::new(super_raw(&self.state.super_cup)),
            first_raw(&self.state.first_season_cup),
        )
    }

    /// The state arranged at `arrange`.
    fn arrange(&mut self, arrange: Arrange) {
        let (_, super_cups, first) = data(self.world);
        match arrange {
            Arrange::FirstSeasonDue(round, playoff, later) => {
                let at = round.index(first.rounds.len());
                let listed = &first.rounds[at];
                self.setup.level_cup.career =
                    u16::from_be_bytes([listed.second.file, listed.second.ordinal]);
                self.setup.level_cup.seasons = u8::from(later);
                self.setup.level_cup.world_playoff = playoff;
                self.setup.career_game = true;
                self.setup.national_selector = false;
                self.holders = SlotHolders::default();
                self.state.first_season_cup = FirstSeasonCupState {
                    stage: u8::try_from(at).expect("3 rounds"),
                    running: true,
                    lines_done: true,
                    ..FirstSeasonCupState::default()
                };
                self.week = u16::from(listed.week.saturating_sub(1));
            }
            Arrange::RestoreMeet(week, off) => {
                let career = self.setup.level_cup.career;
                let other = self
                    .clubs
                    .iter()
                    .copied()
                    .find(|&club| club != career)
                    .unwrap_or(0);
                let this = self.season_of(true);
                let level = &mut self.state.level_cup;
                level.built = false;
                level.season = this;
                level.teams = [career, other];
                level.legs = 1;
                level.weeks = [week, week];
                level.slot2 = 0;
                let [country, _] = career.to_be_bytes();
                let entry = super_cups
                    .cups
                    .iter()
                    .position(|cup| cup.league == SuperCupLeague::Country(country))
                    .unwrap_or(0);
                let decided = (i16::from(week) + off).clamp(0, i16::from(u8::MAX));
                let super_cup = &mut self.state.super_cup;
                super_cup.built = None;
                super_cup.season = this;
                super_cup.entry = u8::try_from(entry).expect("16 Super Cups at most");
                super_cup.round = NationalRound::Done;
                super_cup.last = Some(TieKind::National);
                super_cup.teams = [career, other];
                super_cup.week = u8::try_from(decided).expect("a week");
            }
        }
    }

    /// The setup's holders ours.
    fn sync_holders(&mut self) {
        self.setup.play_offs = their_play_offs(self.holders.play_offs);
        self.setup.league_cup = their_league_cup(self.holders.league_cup);
    }
}

/// Runs `case` on both sides.
fn check(world: &World, case: &Case) -> Result<(), TestCaseError> {
    let (level, _, _) = data(world);
    let numbering = world.team_numbering();
    let country = TeamFileNumber(level.country);
    let clubs = clubs(world);
    let club = clubs[case.club.index(clubs.len())];
    let mut run = Career {
        world,
        weeks: cup_weeks(world),
        clubs,
        pools: TeamPools::new(),
        setup: SlotCupsSetup {
            level_cup: CupDSetup {
                seasons: case.seasons,
                second_files: numbering
                    .second_files
                    .iter()
                    .map(|second| (second.country.0, second.file.0))
                    .collect(),
                country_base: numbering.base(country),
                offsets: vec![0; GLOBAL_TEAM_NUMBERS],
                career: club,
                ..CupDSetup::default()
            },
            career_game: true,
            season_row: SEASON_ROW,
            winners: WinnersRaw::default(),
            ..SlotCupsSetup::default()
        },
        state: SlotCupsState::default(),
        holders: SlotHolders::default(),
        session: LevelCupSession::default(),
        extras: SeasonExtras::default(),
        rng: Rng::default(),
        week: 0,
    };
    let [seed, xor_index, xor_key] = case.generator;
    run.rng.primary = Generator {
        seed,
        xor_index,
        xor_key,
    };
    let mut oracle = Oracle::lock();
    let level_state = (level_raw(&run.state.level_cup), session_raw(&run.session));
    let _ = oracle.slot_cups(
        &run.setup,
        (&level_state.0, &level_state.1),
        &SlotCupsOp::Reset,
    );
    for (index, step) in case.steps.iter().enumerate() {
        oracle.set_rand_state(rand_state(run.rng.primary));
        if let &Step::Arrange(arrange) = step {
            run.arrange(arrange);
        }
        let before = (level_raw(&run.state.level_cup), session_raw(&run.session));
        run.sync_holders();
        let ours = run.ours(step)?;
        let Some(op) = ours.op.clone() else {
            continue;
        };
        let theirs = oracle.slot_cups(&run.setup, (&before.0, &before.1), &op);
        let context = format!("step {index} {step:?}");
        let SlotCupsAnswer {
            number,
            in_slot: their_in_slot,
            set,
            retired,
            play_offs,
            league_cup,
            play_offs_record,
            league_cup_record,
            level_cup: (their_level, their_session),
            super_cup,
            first_season_cup,
            lines,
        } = theirs;
        prop_assert_eq!(number, ours.number, "{}", context);
        let built: Vec<_> = ours
            .built
            .iter()
            .map(|build| match build {
                SlotBuild::PlayOffs(cup) => (PLAY_OFFS_SLOT, record(cup)),
                SlotBuild::LeagueCup(cup) => (LEAGUE_CUP_SLOT, record(cup)),
            })
            .collect();
        prop_assert_eq!(&set, &built, "{}", context);
        let retired_ours: Vec<u8> = built
            .iter()
            .map(|&(slot, _)| u8::try_from(slot).expect("a slot"))
            .collect();
        prop_assert_eq!(retired, retired_ours, "{}", context);
        prop_assert_eq!(
            play_offs,
            their_play_offs(run.holders.play_offs),
            "{}",
            context
        );
        prop_assert_eq!(
            league_cup,
            their_league_cup(run.holders.league_cup),
            "{}",
            context
        );
        if let Some((league, play)) = &ours.restored {
            prop_assert_eq!(
                &league_cup_record,
                &league.as_ref().map(record),
                "{}",
                context
            );
            prop_assert_eq!(&play_offs_record, &play.as_ref().map(record), "{}", context);
        }
        let holder = run.holders.play_offs;
        let ours_in_slot = [
            run.state
                .level_cup
                .slot_tie(holder == PlayOffsHolder::LevelCup),
            run.state
                .super_cup
                .slot_tie(holder == PlayOffsHolder::SuperCup),
            run.state
                .first_season_cup
                .slot_tie(holder == PlayOffsHolder::FirstSeasonCup),
        ]
        .map(in_slot);
        prop_assert_eq!(their_in_slot, ours_in_slot, "{}", context);
        let mine = level_raw(&run.state.level_cup);
        prop_assert_eq!(
            masked(their_level, &mine, level.rounds.len()),
            mine,
            "{}",
            context
        );
        prop_assert_eq!(their_session, session_raw(&run.session), "{}", context);
        prop_assert_eq!(super_cup, super_raw(&run.state.super_cup), "{}", context);
        prop_assert_eq!(
            first_season_cup,
            first_raw(&run.state.first_season_cup),
            "{}",
            context
        );
        prop_assert_eq!(&lines, &raw_lines(&run.extras), "{}", context);
        prop_assert_eq!(
            oracle.rand_state(),
            rand_state(run.rng.primary),
            "{}",
            context
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_career_s_cups_of_the_play_offs_slot_are_upstream_s(case in case()) {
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
    assert!(!clubs(world).is_empty());
    assert!(!cup_weeks(world).is_empty());
}
