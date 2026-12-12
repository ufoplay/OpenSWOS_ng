//! `openswos_core::competition::super_cup` against upstream's src/world_supercup.c, in World
//! 2026-27 (M8 #6e3b: its ten Super Cups, its completed package's data on our side, the baked
//! table on upstream's). A career: its club, of the cups' leagues or another, the game (a club's
//! career or not, a national team's), the world's seasons, the play-offs' slot's holder, a world
//! play-off; a run of steps: season ends (a league's top table, its cup's winner and finalist,
//! the European holders, the SEASON WINNERS page), the next season, the season's start and the
//! calendar's weeks, the career club's tie decided (or any tie of any contest), the slot's tie,
//! a load's restore, a row's names, a round's name, the record's lines and kinds, the season
//! winners' line, a saved state loaded (its seasons mostly this one or the last), now and then a
//! state arranged at a boundary and the step meeting it (the final's week, a restore by the
//! level cup's decided week, the UEFA winner the tie's away club). Each answer, each slot's
//! record built or restored, the state after alike. Without the completed package (`just world_complete_2627`) the check is
//! skipped; without upstream's checkout the oracle is not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

use std::sync::LazyLock;

use openswos_core::World;
use openswos_core::competition::rules_library::{Winners, WinnersEntry};
use openswos_core::competition::slot_cup::{SlotCup, SlotTie};
use openswos_core::competition::super_cup::{
    HOLDERS, KeptClubs, LoadedSlot, MAX, NONE, NationalRound, SuperCupCareer, SuperCupState,
    SuperCups, TABLE, TieKind, UefaRound,
};
use openswos_oracle::Oracle;
use openswos_oracle::level_cup::CupDRecord;
use openswos_oracle::super_cup::{
    KeptRaw, SUPER_CUPS, SuperCupAnswer, SuperCupOp, SuperCupRaw, SuperCupSetup, SuperCupSlot,
    WinnersRaw,
};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use openswos_world_rules_resource::{SuperCupLeague, SuperCups as SuperCupsData};
use proptest::prelude::*;
use proptest::sample::Index;

/// The play-offs' slot (`Career_SetCurrentCompetitionSlot`'s slot).
const PLAY_OFFS_SLOT: u16 = 4;

/// `SuperCup_InSlot4`'s answers: the career club's tie decided, still to play.
const IN_SLOT: [i32; 2] = [1, 2];

/// `SuperCup_RoundStringIndex`'s answer for another contest.
const NOT_OURS: i32 = -1;

/// A cup record's fixed flags: not a play-off, its name's and list's offsets (inert), its clubs
/// as listed (`isPlayoff`, `reserved1`, `reserved2`, `seedReorderFlag`).
const RECORD_FLAGS: [i8; 4] = [0, 15, 21, 1];

/// A cup record's away goals (none) and its rounds' names' first (`awayGoalsMode`,
/// `roundStringBase`).
const RECORD_HEADER: [i8; 2] = [0, 1];

/// A round's rules a cup record holds.
const RECORD_ROUNDS: usize = 6;

/// A league without a Super Cup (Albania's file), beside the cups' leagues.
const OTHER_COUNTRY: u8 = 0;

/// The ordinals of a country's clubs drawn (beside its cup's first season's entrants).
const ORDINALS: u8 = 6;

/// The weeks a step reaches.
const WEEKS: std::ops::RangeInclusive<u16> = 0..=120;

/// A week drawn near a cup's own (its first match's or its final's): this many before it, to
/// one after it.
const NEAR_WEEKS: std::ops::RangeInclusive<i16> = -2..=1;

/// A level cup's decided week drawn near the Super Cups' tie's: one before it to one after it.
const NEAR_DECIDED: std::ops::RangeInclusive<i16> = -1..=1;

/// The seasons a case starts in and a loaded state's seasons.
const SEASONS: std::ops::RangeInclusive<u8> = 0..=3;

/// The seasons a case reaches.
const LAST_SEASON: u8 = 6;

/// The competition ids a decided tie or a round's name is of besides the Super Cups': the level
/// cup's, the first season's cup's, any.
const OTHER_COMP_IDS: [u8; 3] = [201, 250, 47];

/// The SEASON WINNERS page's entries' types: a play-off's winner, a division's first, the
/// division played in.
const WINNER_KINDS: &[u8; 3] = b"KLM";

/// The play-offs a page's entry is of.
const PLAY_OFFS: u8 = 4;

/// The lines a record's kind is asked of besides the cups' own.
const OTHER_LINES: [&str; 3] = ["SUPER CUP", "", "UEFA SUPER"];

/// A loaded state's rounds: the national one's codes, the UEFA one's, a tie's cup's.
const ROUNDS: [u8; 4] = [0, 1, 2, 3];

/// See [`ROUNDS`].
const UEFA_ROUNDS: [u8; 3] = [0, 1, 3];

/// See [`ROUNDS`].
const TIE_KINDS: [u8; 3] = [0, 1, 2];

/// A loaded state's entries: the cups' and two past them.
const ENTRIES: u8 = 12;

/// World 2026-27, completed, none without the package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// The world's Super Cups.
fn data(world: &World) -> &SuperCupsData {
    world.super_cups().expect("World 2026-27's Super Cups")
}

/// The cups' leagues' countries, and one without a Super Cup.
fn countries(data: &SuperCupsData) -> Vec<u8> {
    data.cups
        .iter()
        .filter_map(|cup| match cup.league {
            SuperCupLeague::Country(country) => Some(country),
            SuperCupLeague::Uefa => None,
        })
        .chain([OTHER_COUNTRY])
        .collect()
}

/// The clubs drawn: each country's first ordinals and the cups' first season's entrants.
fn clubs(data: &SuperCupsData) -> Vec<u16> {
    let mut clubs: Vec<u16> = countries(data)
        .into_iter()
        .flat_map(|country| {
            (0..ORDINALS).map(move |ordinal| u16::from_be_bytes([country, ordinal]))
        })
        .chain(data.cups.iter().flat_map(|cup| {
            cup.entrants.iter().map(|entrant| {
                u16::from_be_bytes([entrant.first_season.file, entrant.first_season.ordinal])
            })
        }))
        .collect();
    clubs.sort_unstable();
    clubs.dedup();
    clubs
}

/// The play-offs' slot as a step sets it.
#[derive(Debug, Clone, Copy)]
enum Slot {
    /// Nothing.
    Empty,
    /// The level cup's tie, decided or not, its decided week.
    LevelCup(bool, u16),
    /// The first season's cup's tie, decided or not.
    FirstSeasonCup(bool),
    /// Another contest.
    Held,
}

/// A step of the career.
#[derive(Debug, Clone)]
enum Step {
    /// A league's top table kept: its country, its clubs' ordinals.
    TableEnded(Index, Vec<u8>),
    /// A league's cup decided: its country, its winner's and finalist's ordinals (none).
    CupEnded(Index, Option<u8>, Option<u8>),
    /// The European holders kept, each a club or none.
    HoldersEnded([Option<Index>; HOLDERS]),
    /// The SEASON WINNERS page: last season's or another's, its entries (type, play-off, club).
    Winners(bool, Vec<(Index, u8, Index)>),
    /// The next season.
    NextSeason,
    /// Another career club.
    Club(Index),
    /// The game: a club's career, a national team's manager.
    Game(bool, bool),
    /// The play-offs' slot and a world play-off.
    Slot(Slot, bool),
    /// The season's start, the calendar's first key.
    SeasonStart(Option<u8>),
    /// The calendar at a week.
    Week(u16),
    /// The calendar near a cup's week: the cup (none: the career club's league's), its final's
    /// week or its first's, the weeks off.
    CupWeek(Option<Index>, bool, i16),
    /// The built tie decided: the second winning, its clubs swapped.
    DecideOwn(bool, bool),
    /// Any tie decided: its clubs, the second winning, the Super Cups' contest or another.
    DecideAny(Index, Index, bool, Option<Index>),
    /// The slot's tie.
    InSlot,
    /// The tie is the UEFA Super Cup's.
    UefaTie,
    /// A load's restore, the slot as loaded.
    Restore(Slot, Option<i16>),
    /// A row's names: its clubs.
    RowNames(Index, Index),
    /// A round's name: the Super Cups' contest or another.
    RoundName(Option<Index>),
    /// The record's line: the UEFA one's or the national one's.
    RecordLine(bool),
    /// A record line's kind: one of the cups' records or another line.
    RecordKind(Index),
    /// The season winners' line.
    WinnersLine,
    /// A saved state loaded.
    Load(Box<LoadDraw>),
    /// The state arranged at a boundary (and loaded), the slot empty, a club's career.
    Arrange(Arrange),
}

/// A state arranged at a boundary the next step meets.
#[derive(Debug, Clone, Copy)]
enum Arrange {
    /// The career club's league's final due this season, the UEFA Super Cup done.
    Final,
    /// The career club's league's tie decided this season, built last: its other club, its week.
    NationalDecided(Index, u8),
    /// The UEFA Super Cup decided this season, won by the tie's second club (its other), none
    /// built last.
    UefaAway(Index),
}

/// A case: the career club, the first season, the steps.
#[derive(Debug, Clone)]
struct Case {
    /// The career club.
    club: Index,
    /// The world's seasons played.
    seasons: u8,
    /// The steps.
    steps: Vec<Step>,
}

/// A club word drawn from `pool`, none for 0.
fn word_or(pool: &[u16], club: Option<Index>, none: u16) -> u16 {
    club.map_or(none, |club| pool[club.index(pool.len())])
}

/// A slot drawn.
fn slot() -> impl Strategy<Value = Slot> {
    prop_oneof![
        3 => Just(Slot::Empty),
        2 => (any::<bool>(), WEEKS).prop_map(|(decided, week)| Slot::LevelCup(decided, week)),
        1 => any::<bool>().prop_map(Slot::FirstSeasonCup),
        1 => Just(Slot::Held),
    ]
}

/// A loaded state drawn, its clubs indices into the clubs drawn.
fn loaded() -> impl Strategy<Value = LoadDraw> {
    let club = || proptest::option::of(any::<Index>());
    let kept = (
        season(),
        0..=u8::try_from(TABLE).expect("24") + 2,
        proptest::collection::vec(club(), TABLE),
        season(),
        [club(), club()],
    );
    (
        proptest::collection::vec(kept, SUPER_CUPS),
        (season(), [club(), club(), club()]),
        (
            season(),
            0..ENTRIES,
            proptest::sample::select(&ROUNDS[..]),
            any::<bool>(),
            club(),
            club(),
        ),
        (
            season(),
            proptest::sample::select(&UEFA_ROUNDS[..]),
            any::<bool>(),
            club(),
            proptest::option::of(any::<bool>()),
        ),
        (
            proptest::sample::select(&TIE_KINDS[..]),
            any::<bool>(),
            WEEKS,
            [club(), club()],
            proptest::sample::select(&TIE_KINDS[..]),
        ),
    )
        .prop_map(|(kept, hold, national, uefa, tie)| LoadDraw {
            kept,
            hold,
            national,
            uefa,
            tie,
        })
}

/// A loaded state's season: this one (the seasons played plus 1), the last (theirs), any.
#[derive(Debug, Clone, Copy)]
enum Season {
    /// This season.
    This,
    /// The last.
    Last,
    /// Any.
    Any(u8),
}

impl Season {
    /// The season, the world having played `seasons`.
    fn of(self, seasons: u8) -> u8 {
        match self {
            Self::This => seasons.wrapping_add(1),
            Self::Last => seasons,
            Self::Any(season) => season,
        }
    }
}

/// A season drawn.
fn season() -> impl Strategy<Value = Season> {
    prop_oneof![
        2 => Just(Season::This),
        2 => Just(Season::Last),
        1 => (0..=LAST_SEASON).prop_map(Season::Any),
    ]
}

/// A kept Super Cup's draws: its season, clubs, table, cup season, cup.
type KeptDraw = (Season, u8, Vec<Option<Index>>, Season, [Option<Index>; 2]);

/// The draws of a loaded state.
#[derive(Debug, Clone)]
struct LoadDraw {
    /// The kept clubs.
    kept: Vec<KeptDraw>,
    /// The holders' season and clubs.
    hold: (Season, [Option<Index>; HOLDERS]),
    /// The national cup's season, entry, round, won, other, winner.
    national: (Season, u8, u8, bool, Option<Index>, Option<Index>),
    /// The UEFA one's season, state, won, winner (or the tie's first club's, its second's).
    uefa: (Season, u8, bool, Option<Index>, Option<bool>),
    /// The tie's cup, final, week, clubs, the last built's cup.
    tie: (u8, bool, u16, [Option<Index>; 2], u8),
}

impl LoadDraw {
    /// The state, its clubs `pool`'s, the world having played `seasons`.
    fn resolve(&self, pool: &[u16], seasons: u8) -> SuperCupRaw {
        let LoadDraw {
            kept,
            hold: (hold_season, hold),
            national: (season, entry, round, won, other, winner),
            uefa: (u_season, u_state, u_won, u_winner, tie_s_club),
            tie: (built, is_final, week, teams, last),
        } = self.clone();
        let teams = teams.map(|club| word_or(pool, club, 0));
        let [home, away] = teams;
        let u_winner = tie_s_club.map_or_else(
            || word_or(pool, u_winner, 0),
            |second| if second { away } else { home },
        );
        SuperCupRaw {
            kept: kept
                .into_iter()
                .map(|(season, clubs, table, cup_season, cup)| KeptRaw {
                    season: season.of(seasons),
                    clubs,
                    table: std::array::from_fn(|at| word_or(pool, table[at], NONE)),
                    cup_season: cup_season.of(seasons),
                    cup: cup.map(|club| word_or(pool, club, NONE)),
                })
                .collect(),
            hold_season: hold_season.of(seasons),
            hold: hold.map(|club| word_or(pool, club, NONE)),
            season: season.of(seasons),
            entry,
            round,
            won: u8::from(won),
            other: word_or(pool, other, 0),
            winner: word_or(pool, winner, 0),
            u_season: u_season.of(seasons),
            u_state,
            u_won: u8::from(u_won),
            u_winner,
            built,
            is_final: u8::from(is_final),
            week: u8::try_from(week).expect("a week"),
            teams,
            last,
        }
    }
}

/// A step drawn.
fn step() -> impl Strategy<Value = Step> {
    let club = any::<Index>;
    prop_oneof![
        3 => (club(), proptest::collection::vec(0..ORDINALS + 2, 0..8))
            .prop_map(|(country, ordinals)| Step::TableEnded(country, ordinals)),
        2 => (club(), proptest::option::of(0..ORDINALS), proptest::option::of(0..ORDINALS))
            .prop_map(|(country, winner, finalist)| Step::CupEnded(country, winner, finalist)),
        1 => [proptest::option::of(club()), proptest::option::of(club()), proptest::option::of(club())]
            .prop_map(Step::HoldersEnded),
        1 => (any::<bool>(), proptest::collection::vec((club(), 0..PLAY_OFFS, club()), 0..6))
            .prop_map(|(last, entries)| Step::Winners(last, entries)),
        2 => Just(Step::NextSeason),
        2 => club().prop_map(Step::Club),
        1 => (prop_oneof![9 => Just(true), 1 => Just(false)], prop_oneof![9 => Just(false), 1 => Just(true)])
            .prop_map(|(career, national)| Step::Game(career, national)),
        1 => (slot(), prop_oneof![5 => Just(false), 1 => Just(true)])
            .prop_map(|(slot, playoff)| Step::Slot(slot, playoff)),
        1 => proptest::option::of(any::<u8>()).prop_map(Step::SeasonStart),
        3 => WEEKS.prop_map(Step::Week),
        3 => (proptest::option::weighted(0.25, any::<Index>()), any::<bool>(), NEAR_WEEKS)
            .prop_map(|(cup, final_week, off)| Step::CupWeek(cup, final_week, off)),
        3 => (any::<bool>(), any::<bool>()).prop_map(|(won, swapped)| Step::DecideOwn(won, swapped)),
        1 => (club(), club(), any::<bool>(), proptest::option::of(club()))
            .prop_map(|(a, b, won, other)| Step::DecideAny(a, b, won, other)),
        1 => Just(Step::InSlot),
        1 => Just(Step::UefaTie),
        2 => (slot(), proptest::option::of(NEAR_DECIDED))
            .prop_map(|(slot, near)| Step::Restore(slot, near)),
        1 => (club(), club()).prop_map(|(top, bottom)| Step::RowNames(top, bottom)),
        1 => proptest::option::of(club()).prop_map(Step::RoundName),
        1 => any::<bool>().prop_map(Step::RecordLine),
        1 => club().prop_map(Step::RecordKind),
        1 => Just(Step::WinnersLine),
        2 => loaded().prop_map(|draw| Step::Load(Box::new(draw))),
    ]
}

/// A run of steps drawn: a step, or a state arranged at a boundary and the step meeting it (the
/// final's week, a restore by the level cup's decided week, the UEFA winner the away club).
fn run() -> impl Strategy<Value = Vec<Step>> {
    let week = || 0..=u8::try_from(*WEEKS.end()).expect("a week");
    prop_oneof![
        12 => step().prop_map(|step| vec![step]),
        1 => NEAR_WEEKS.prop_map(|off| vec![
            Step::Arrange(Arrange::Final),
            Step::CupWeek(None, true, off),
        ]),
        1 => (any::<Index>(), week(), NEAR_DECIDED).prop_map(|(other, week, off)| vec![
            Step::Arrange(Arrange::NationalDecided(other, week)),
            Step::Restore(Slot::LevelCup(true, 0), Some(off)),
        ]),
        1 => any::<Index>().prop_map(|other| vec![
            Step::Arrange(Arrange::UefaAway(other)),
            Step::Restore(Slot::Empty, None),
        ]),
    ]
}

/// A case drawn.
fn case() -> impl Strategy<Value = Case> {
    (
        any::<Index>(),
        SEASONS,
        proptest::collection::vec(run(), 1..40),
    )
        .prop_map(|(club, seasons, runs)| Case {
            club,
            seasons,
            steps: runs.concat(),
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

/// A tie's cup's code, 0 none.
fn kind_code(kind: Option<TieKind>) -> u8 {
    kind.map_or(0, u8::from)
}

/// A tie's cup from its code.
fn kind_of(code: u8) -> Option<TieKind> {
    (code != 0).then(|| TieKind::try_from(code).expect("a cup's code"))
}

/// Our state as upstream holds it.
fn raw(state: &SuperCupState) -> SuperCupRaw {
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

/// Upstream's state as ours.
fn state_of(raw: &SuperCupRaw) -> SuperCupState {
    let mut kept = [KeptClubs::default(); MAX];
    for (ours, raw) in kept.iter_mut().zip(&raw.kept) {
        *ours = KeptClubs {
            season: raw.season,
            clubs: raw.clubs,
            table: raw.table,
            cup_season: raw.cup_season,
            cup: raw.cup,
        };
    }
    SuperCupState {
        kept,
        holders_season: raw.hold_season,
        holders: raw.hold,
        season: raw.season,
        entry: raw.entry,
        round: NationalRound::try_from(raw.round).expect("a round"),
        won: raw.won != 0,
        other: raw.other,
        winner: raw.winner,
        uefa_season: raw.u_season,
        uefa_round: UefaRound::try_from(raw.u_state).expect("a round"),
        uefa_won: raw.u_won != 0,
        uefa_winner: raw.u_winner,
        built: kind_of(raw.built),
        is_final: raw.is_final != 0,
        week: raw.week,
        teams: raw.teams,
        last: kind_of(raw.last),
    }
}

/// Our answer to a step: upstream's op, its number, text, names, winner, the slot's record
/// built, the record restored.
#[derive(Default)]
struct Ours {
    /// Upstream's op, none for a step of the career only.
    op: Option<SuperCupOp>,
    /// The number.
    number: i32,
    /// The text.
    text: Option<Vec<u8>>,
    /// The names.
    names: Option<[Vec<u8>; 2]>,
    /// The winner written.
    winner: Option<u16>,
    /// The slot's record built.
    built: Option<SlotCup>,
    /// The record restored.
    restored: Option<SlotCup>,
}

/// A career's run on our side, and the setup upstream's is called with.
struct Career<'a> {
    /// The cups' data.
    data: &'a SuperCupsData,
    /// The countries drawn.
    countries: Vec<u8>,
    /// The clubs drawn.
    clubs: Vec<u16>,
    /// The record lines drawn.
    lines: Vec<String>,
    /// The setup.
    setup: SuperCupSetup,
    /// The cups' state.
    state: SuperCupState,
}

impl Career<'_> {
    /// A club drawn.
    fn club(&self, club: Index) -> u16 {
        self.clubs[club.index(self.clubs.len())]
    }

    /// A country drawn.
    fn country(&self, country: Index) -> u8 {
        self.countries[country.index(self.countries.len())]
    }

    /// The career club's league's Super Cup's index.
    fn own_entry(&self) -> Option<usize> {
        let [country, _] = self.setup.club.to_be_bytes();
        self.data
            .cups
            .iter()
            .position(|cup| cup.league == SuperCupLeague::Country(country))
    }

    /// A club drawn other than the career's.
    fn other_club(&self, other: Index) -> u16 {
        let at = other.index(self.clubs.len());
        let club = self.clubs[at];
        if club == self.setup.club {
            self.clubs[(at + 1) % self.clubs.len()]
        } else {
            club
        }
    }

    /// The state arranged at `arrange`, the slot empty, a club's career.
    fn arrange(&mut self, arrange: Arrange) {
        self.setup.slot = SuperCupSlot::Empty;
        self.setup.world_playoff = false;
        self.setup.career_game = true;
        self.setup.national_selector = false;
        let this = self.setup.seasons.wrapping_add(1);
        let own = self.own_entry();
        let club = self.setup.club;
        let other = match arrange {
            Arrange::Final => club,
            Arrange::NationalDecided(other, _) | Arrange::UefaAway(other) => self.other_club(other),
        };
        let state = &mut self.state;
        state.built = None;
        match arrange {
            Arrange::Final => {
                if let Some(own) = own {
                    state.entry = u8::try_from(own).expect("16 Super Cups at most");
                }
                state.season = this;
                state.round = NationalRound::FinalDue;
                state.uefa_season = this;
                state.uefa_round = UefaRound::Done;
            }
            Arrange::NationalDecided(_, week) => {
                state.entry = own.map_or(0, |own| u8::try_from(own).expect("16 at most"));
                state.season = this;
                state.round = NationalRound::Done;
                state.last = Some(TieKind::National);
                state.teams = [club, other];
                state.week = week;
            }
            Arrange::UefaAway(_) => {
                state.last = None;
                state.uefa_season = this;
                state.uefa_round = UefaRound::Done;
                state.teams = [club, other];
                state.uefa_winner = other;
            }
        }
    }

    /// The SEASON WINNERS page as ours.
    fn winners(&self) -> Winners {
        let mut winners = Winners {
            season: self.setup.winners.season,
            count: u8::try_from(self.setup.winners.entries.len()).expect("a few"),
            ..Winners::default()
        };
        for (ours, &(kind, index, team)) in
            winners.entries.iter_mut().zip(&self.setup.winners.entries)
        {
            *ours = WinnersEntry { kind, index, team };
        }
        winners
    }

    /// The career's facts a step reads.
    fn facts(&self) -> SuperCupCareer {
        let [country, _] = self.setup.club.to_be_bytes();
        SuperCupCareer {
            plays: self.setup.career_game && !self.setup.national_selector,
            seasons: self.setup.seasons,
            club: self.setup.club,
            country,
            slot_free: !self.setup.world_playoff
                && match self.setup.slot {
                    SuperCupSlot::Empty | SuperCupSlot::Own => true,
                    SuperCupSlot::LevelCup { decided, .. }
                    | SuperCupSlot::FirstSeasonCup { decided } => decided,
                    SuperCupSlot::Held => false,
                },
        }
    }

    /// `slot` as upstream's setup holds it.
    fn slot_setup(slot: Slot) -> SuperCupSlot {
        match slot {
            Slot::Empty => SuperCupSlot::Empty,
            Slot::LevelCup(decided, week) => SuperCupSlot::LevelCup {
                decided,
                week: i32::from(week),
            },
            Slot::FirstSeasonCup(decided) => SuperCupSlot::FirstSeasonCup { decided },
            Slot::Held => SuperCupSlot::Held,
        }
    }

    /// `slot` as a load leaves it for ours.
    fn loaded_slot(slot: Slot) -> LoadedSlot {
        match slot {
            Slot::Empty => LoadedSlot::Empty,
            Slot::LevelCup(true, week) => {
                LoadedSlot::LevelCupDecided(u8::try_from(week).ok().filter(|&week| week != 0))
            }
            Slot::LevelCup(false, _) | Slot::FirstSeasonCup(_) | Slot::Held => LoadedSlot::Taken,
        }
    }

    /// The calendar at week `week` on our side.
    fn week(&mut self, ours: &mut Ours, week: u16) {
        ours.op = Some(SuperCupOp::Step(week));
        let (facts, winners) = (self.facts(), self.winners());
        let cups = SuperCups { data: self.data };
        ours.built = cups.step(&mut self.state, (&facts, &winners), week);
    }

    /// The step `step` on our side, the setup made for upstream's.
    #[expect(clippy::too_many_lines, reason = "one arm a step")]
    fn ours(&mut self, step: &Step) -> Ours {
        let mut ours = Ours::default();
        let data = self.data;
        let cups = SuperCups { data };
        let seasons = self.setup.seasons;
        match step {
            Step::TableEnded(country, ordinals) => {
                let country = self.country(*country);
                let mut table: Vec<u16> = Vec::new();
                for &ordinal in ordinals {
                    let club = u16::from_be_bytes([country, ordinal]);
                    if !table.contains(&club) {
                        table.push(club);
                    }
                }
                self.setup.top_table = table;
                ours.op = Some(SuperCupOp::TableEnded(country));
                cups.table_ended(&mut self.state, seasons, country, &self.setup.top_table);
            }
            &Step::CupEnded(country, winner, finalist) => {
                let country = self.country(country);
                let word = |ordinal: Option<u8>| {
                    ordinal.map_or(NONE, |ordinal| u16::from_be_bytes([country, ordinal]))
                };
                let (winner, finalist) = (word(winner), word(finalist));
                ours.op = Some(SuperCupOp::CupEnded(country, winner, finalist));
                cups.cup_ended(&mut self.state, seasons, country, (winner, finalist));
            }
            Step::HoldersEnded(holders) => {
                let holders = holders.map(|club| word_or(&self.clubs, club, NONE));
                let [cl, el, ecl] = holders;
                ours.op = Some(SuperCupOp::HoldersEnded(cl, el, ecl));
                cups.holders_ended(&mut self.state, seasons, holders);
            }
            Step::Winners(last, entries) => {
                self.setup.winners = WinnersRaw {
                    season: if *last {
                        seasons
                    } else {
                        seasons.wrapping_add(1)
                    },
                    entries: entries
                        .iter()
                        .map(|&(kind, index, club)| {
                            (
                                WINNER_KINDS[kind.index(WINNER_KINDS.len())],
                                index,
                                self.club(club),
                            )
                        })
                        .collect(),
                };
            }
            Step::NextSeason => {
                self.setup.seasons = (seasons + 1).min(LAST_SEASON);
            }
            &Step::Club(club) => self.setup.club = self.club(club),
            &Step::Game(career, national) => {
                self.setup.career_game = career;
                self.setup.national_selector = national;
            }
            &Step::Slot(slot, playoff) => {
                self.setup.slot = Self::slot_setup(slot);
                self.setup.world_playoff = playoff;
            }
            &Step::SeasonStart(first_key) => {
                self.setup.first_key = first_key;
                ours.op = Some(SuperCupOp::SeasonStart);
                let (facts, winners) = (self.facts(), self.winners());
                ours.built = cups.season_start(&mut self.state, (&facts, &winners), first_key);
            }
            &Step::Week(week) => self.week(&mut ours, week),
            &Step::CupWeek(cup, final_week, off) => {
                let own = self.own_entry();
                let at = cup.map_or(own.unwrap_or(0), |cup| cup.index(data.cups.len()));
                let cup = &data.cups[at];
                let week = if final_week { cup.final_week } else { cup.week };
                let week = u16::try_from((i16::from(week) + off).max(0)).expect("a week");
                self.week(&mut ours, week);
            }
            &Step::DecideOwn(second_won, swapped) => {
                let [mut a, mut b] = self.state.teams;
                if swapped {
                    (a, b) = (b, a);
                }
                self.setup.comp_id = data.comp_id;
                ours.op = Some(SuperCupOp::TieDecided(a, b, i32::from(second_won)));
                let career = (seasons, self.setup.club, self.setup.comp_id);
                cups.tie_decided(&mut self.state, career, (a, b, second_won));
            }
            &Step::DecideAny(a, b, second_won, other) => {
                let (a, b) = (self.club(a), self.club(b));
                self.setup.comp_id = other.map_or(data.comp_id, |other| {
                    OTHER_COMP_IDS[other.index(OTHER_COMP_IDS.len())]
                });
                ours.op = Some(SuperCupOp::TieDecided(a, b, i32::from(second_won)));
                let career = (seasons, self.setup.club, self.setup.comp_id);
                cups.tie_decided(&mut self.state, career, (a, b, second_won));
            }
            Step::InSlot => {
                ours.op = Some(SuperCupOp::InSlot4);
                let [decided, live] = IN_SLOT;
                ours.number = match self.state.slot_tie(self.setup.slot == SuperCupSlot::Own) {
                    None => 0,
                    Some(SlotTie::Decided) => decided,
                    Some(SlotTie::Live) => live,
                };
            }
            Step::UefaTie => {
                ours.op = Some(SuperCupOp::UefaTie);
                ours.number = i32::from(self.state.uefa_tie());
            }
            &Step::Restore(slot, near) => {
                let slot = match (slot, near) {
                    (Slot::LevelCup(decided, _), Some(off)) => {
                        let week = (i16::from(self.state.week) + off).max(0);
                        Slot::LevelCup(decided, u16::try_from(week).expect("a week"))
                    }
                    (slot, _) => slot,
                };
                self.setup.slot = Self::slot_setup(slot);
                ours.op = Some(SuperCupOp::RestoreSlot);
                ours.restored = cups.restore_slot(&self.state, seasons, Self::loaded_slot(slot));
            }
            &Step::RowNames(top, bottom) => {
                let (top, bottom) = (self.club(top), self.club(bottom));
                ours.op = Some(SuperCupOp::RowNames(top, bottom));
                let holds = self.setup.slot == SuperCupSlot::Own;
                ours.names = cups
                    .row_names(&self.state, seasons, (holds, top, bottom))
                    .map(|names| names.clone().map(String::into_bytes));
            }
            &Step::RoundName(other) => {
                let comp_id = other.map_or(data.comp_id, |other| {
                    OTHER_COMP_IDS[other.index(OTHER_COMP_IDS.len())]
                });
                ours.op = Some(SuperCupOp::RoundStringIndex(comp_id));
                ours.number = cups
                    .round_name_index(&self.state, comp_id)
                    .map_or(NOT_OURS, i32::from);
            }
            &Step::RecordLine(uefa) => {
                ours.op = Some(SuperCupOp::RecordLine(i32::from(uefa)));
                let cup = if uefa {
                    TieKind::Uefa
                } else {
                    TieKind::National
                };
                ours.text = cups
                    .record_line(&self.state, seasons, cup)
                    .map(|line| line.as_bytes().to_vec());
            }
            &Step::RecordKind(line) => {
                let line = self.lines[line.index(self.lines.len())]
                    .clone()
                    .into_bytes();
                ours.number = i32::from(kind_code(cups.record_kind(&line)));
                ours.op = Some(SuperCupOp::RecordKind(line));
            }
            Step::WinnersLine => {
                ours.op = Some(SuperCupOp::WinnersLine);
                let [country, _] = self.setup.club.to_be_bytes();
                if let Some((line, winner)) = cups.winners_line(&self.state, seasons, country) {
                    ours.text = Some(line.as_bytes().to_vec());
                    ours.winner = Some(winner);
                }
            }
            Step::Load(draw) => {
                let raw = draw.resolve(&self.clubs, seasons);
                self.state = state_of(&raw);
                ours.op = Some(SuperCupOp::Load(raw));
            }
            &Step::Arrange(arrange) => {
                self.arrange(arrange);
                ours.op = Some(SuperCupOp::Load(raw(&self.state)));
            }
        }
        ours
    }
}

/// Runs `case` on both sides.
fn check(world: &World, case: &Case) -> Result<(), TestCaseError> {
    let data = data(world);
    let clubs = clubs(data);
    let club = clubs[case.club.index(clubs.len())];
    let lines = data
        .cups
        .iter()
        .map(|cup| cup.record.clone())
        .chain(OTHER_LINES.map(str::to_owned))
        .collect();
    let mut run = Career {
        data,
        countries: countries(data),
        clubs,
        lines,
        setup: SuperCupSetup {
            career_game: true,
            national_selector: false,
            seasons: case.seasons,
            club,
            ..SuperCupSetup::default()
        },
        state: SuperCupState::default(),
    };
    let mut oracle = Oracle::lock();
    let _ = oracle.super_cup(&run.setup, &SuperCupOp::Reset);
    for (index, step) in case.steps.iter().enumerate() {
        let ours = run.ours(step);
        let Some(op) = ours.op.clone() else {
            continue;
        };
        let theirs = oracle.super_cup(&run.setup, &op);
        let context = format!("step {index} {step:?}");
        let SuperCupAnswer {
            number,
            text,
            names,
            winner,
            set,
            retired,
            restored,
            state,
        } = theirs;
        prop_assert_eq!(number, ours.number, "{}", context);
        prop_assert_eq!(text, ours.text, "{}", context);
        prop_assert_eq!(names, ours.names, "{}", context);
        prop_assert_eq!(winner, ours.winner, "{}", context);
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
        if ours.built.is_some() || ours.restored.is_some() {
            run.setup.slot = SuperCupSlot::Own;
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_career_s_super_cups_are_upstream_s(case in case()) {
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
        data(world).cups.len(),
        10,
        "nine leagues' and the UEFA Super Cup"
    );
}
