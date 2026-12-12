//! `openswos_core::competition::league::split` against upstream's src/league_split.c: a split
//! division of any even number of clubs, its split any that plays (`splits::split`: a stage at
//! least, and their rules; its days before, within the engine's season, and after, empty days
//! among them; other splits before it), started
//! by the port (`start_division`, the start `league.rs` checks), the split's state outside the
//! competition any, then played through its season on both sides match by match
//! (`DIY_PlayOrSimulateLeagueFixture`: the split's pairs, its days counted, its stages frozen,
//! its head-to-head points, its table in its groups, the qualifiers at the end; in the career
//! league, the career calendar's days told again as a stage starts: any calendar, any teams'
//! controls), the image, the split's statics and the calendar alike after each; or walked
//! through it as the career calendar walks a
//! season (`DIY_GetCurrentFixtureTeamPtrs`, `DIY_AdvanceLeagueProgressAfterMatch` in the walk:
//! no stage frozen, the places the rows). And World 2026-27's split divisions, upstream's own
//! tables, each played and walked through a season alike. Without upstream's checkout the
//! oracle is not built and these tests are not either (`tests/available.rs` says so).
#![cfg(not(oracle_unavailable))]

mod given;
mod splits;

mod phase_host;

use openswos_common::BugFixes;
use openswos_core::career::calendar::{CalendarError, DayTeam, rewrite_split_days};
use openswos_core::competition::league::Components;
use openswos_core::competition::league::split::SplitDays;
use openswos_core::competition::league_phase::{
    CLUBS, Cards, CareerResult, NoPhaseHost, PhaseContests, PhaseError, PhaseHost,
};
use openswos_core::competition::states::ContestHost;
use openswos_core::competition::table::Score;
use phase_host::Quiet;

/// No league phase.
const NO_PHASES: &PhaseContests = &PhaseContests::none();

use std::sync::LazyLock;

use given::Given;
use openswos_core::World;
use openswos_core::competition::league::split::{HEAD_TO_HEAD, Split, SplitState, zones};
use openswos_core::competition::league::{
    DivisionStart, LeagueRecord, LeagueRules, PlayError, advance, fixture, play_result,
    start_division,
};
use openswos_core::competition::league_playoffs::{STAGE_BANKS, StageBanks};
use openswos_core::competition::rules_library::Row;
use openswos_core::competition::rules_library::StageBank;
use openswos_core::competition::running::{IMAGE_LEN, RunningCompetition};
use openswos_core::competition::start::{LoadedTeam, Pitch};
use openswos_core::competition::table::{TableTeams, TeamNumbers};
use openswos_core::competition::tournament::{STATE_LEN, TournamentState};
use openswos_oracle::Oracle;
use openswos_oracle::knockouts::BankSetup;
use openswos_oracle::play::{ResultSetup, Teams, team_word};
use openswos_oracle::split::SplitStatics;
use openswos_rng::Rng;
use openswos_team_resource::TeamControls;
use openswos_test_utils::world_1996_97_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use openswos_world_rules_resource::league_splits::table;
use openswos_world_rules_resource::{LeagueSplit, SplitPair, SplitStage};
use proptest::collection::vec;
use proptest::prelude::*;
use splits::{split, split_stage};

/// The identity of the career club in a standings row.
const CAREER_CLUB: i32 = -1;

/// The career club's global team number here.
const CAREER_NUMBER: u16 = 1000;

/// Half the clubs of a split division here: an even number of clubs (World 1996-97's odd round
/// robins play no real rounds), 2 to 32 (past 24, no round robin: the split plays every day).
const HALF_CLUBS: std::ops::RangeInclusive<u8> = 1..=16;

/// World 2026-27's split divisions (`kWorld2627Splits`).
const WORLD_2627_SPLITS: usize = 38;

/// Its split divisions compared here: all but its 3 of no stage (only their cycles: the
/// engine's) and its odd one (Gibraltar's 11 clubs, whose real rounds World 1996-97's round
/// robins have not).
const WORLD_2627_COMPARED: usize = 34;

/// The letters of a team's name.
const LETTERS: u8 = 26;

/// Half the clubs of a small one: up to 8, whose groups may count head-to-head points.
const HALF_SMALL: std::ops::RangeInclusive<u8> = 1..=4;

/// The country of the split division here, and of the other splits (another country).
const COUNTRY: u8 = 31;

/// The other splits' country.
const OTHER_COUNTRY: u8 = 32;

/// The league's competition id here (a league's: below the continental contests).
const COMP_ID: u8 = 40;

/// The league's first month and last (`beginMonth`, `endMonth`): a season's.
const MONTHS: (i8, i8) = (0x40, 0x20);

/// A team's controls: the computer's; a player's (as a coach).
const COMPUTER: u8 = 1;

/// See [`COMPUTER`].
const PLAYER_COACH: u8 = 2;

/// A team's controls here: up to a player's as a coach.
const CONTROLS: std::ops::RangeInclusive<u8> = 0..=PLAYER_COACH;

/// A calendar entry's header's bytes (`KEYCACHE_STRIDE_MIN`) and a match's.
const HEADER: u16 = 10;

/// See [`HEADER`].
const MATCH_LEN: u16 = 12;

/// The entries of a calendar here at most, and their matches each (their stride's).
const MOST_ENTRIES: usize = 60;

/// See [`MOST_ENTRIES`].
const ENTRY_MATCHES: std::ops::RangeInclusive<u8> = 1..=2;

/// The weights of an entry of matches and of one of none (whose match the freeze writes into
/// the next entry's header: the walk then mostly goes past upstream's buffer).
const MATCHES_WEIGHTS: (u32, u32) = (9, 1);

/// The entries a calendar's count leaves out at most here.
const SHORT: std::ops::RangeInclusive<u16> = 0..=2;

/// The share of a calendar's entries that are the league's here.
const LEAGUE_SHARE: f64 = 0.8;

/// A win's points here.
const WIN_POINTS: std::ops::RangeInclusive<i8> = 2..=3;

/// The most matches a season plays here.
const MAX_MATCHES: usize = 4000;

/// The goals a side scores here: below this.
const GOALS: u64 = 4;

/// A multiplier mixing a season's seed with a match's number (Knuth's MMIX LCG's).
const MIX: u64 = 6_364_136_223_846_793_005;

/// The high bits of the mix the goals are drawn from.
const MIX_SHIFT: u32 = 33;

/// The name pointer's bytes (an address: the C's own).
const NAME_POINTER: std::ops::Range<usize> = 40..48;

/// A `WORLD.ini` for the committed package, which holds none.
const WORLD_INI: &str = "tag = 9697\nname = World 1996-97\nfingerprint = 0000000000000000\n";

/// World 1996-97, from its committed package: its round robins are the ones upstream compiles.
static WORLD: LazyLock<World> = LazyLock::new(|| {
    let mut files = PackageFiles::read_dir(&world_1996_97_path()).expect("the committed package");
    files
        .insert("WORLD.ini", WORLD_INI.as_bytes().to_vec())
        .expect("a safe path");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    World::with_fixes(&opened.package, BugFixes::UPSTREAM_RIGS).expect("a valid world")
});

/// A split league's case: its country, division and clubs, the world's splits (the division's
/// last), whether the career club is its first row, the teams' names, the state outside the
/// competition, the season's seed, a win's points.
#[derive(Debug, Clone)]
struct Case {
    country: u8,
    division: u8,
    clubs: u8,
    splits: Vec<LeagueSplit>,
    career: bool,
    names: Vec<Vec<u8>>,
    head_to_head: (Vec<u8>, Vec<u8>),
    seed: u64,
    win: i8,
    calendar: CalendarCase,
}

/// The career calendar a case's freezes tell again: each selected team's controls, the career
/// club's; its entries, each the league's or another slot's, its matches (its stride), its
/// other bytes; the entries its count leaves out.
#[derive(Debug, Clone)]
struct CalendarCase {
    controls: Vec<u8>,
    career: u8,
    entries: Vec<(bool, u8, u8)>,
    short: u16,
}

/// Any calendar of `clubs` clubs.
fn calendar_case(clubs: u8) -> impl Strategy<Value = CalendarCase> {
    (
        vec(CONTROLS, usize::from(clubs)),
        CONTROLS,
        vec(
            (
                prop::bool::weighted(LEAGUE_SHARE),
                prop_oneof![
                    MATCHES_WEIGHTS.0 => ENTRY_MATCHES,
                    MATCHES_WEIGHTS.1 => Just(0),
                ],
                any::<u8>(),
            ),
            0..=MOST_ENTRIES,
        ),
        SHORT,
    )
        .prop_map(|(controls, career, entries, short)| CalendarCase {
            controls,
            career,
            entries,
            short,
        })
}

/// The calendar of `case` for the league of key `key`: its bytes and its count.
fn calendar_of(case: &CalendarCase, key: u8) -> (Vec<u8>, u16) {
    let mut cache = Vec::new();
    for &(league, matches, fill) in &case.entries {
        let stride = HEADER + u16::from(matches) * MATCH_LEN;
        let mut entry = vec![fill; usize::from(stride)];
        entry[0] = if league { key } else { key.wrapping_add(1) };
        entry[2..4].copy_from_slice(&stride.to_le_bytes());
        cache.extend(entry);
    }
    let count = u16::try_from(case.entries.len()).expect("60 entries");
    (cache, count.saturating_sub(case.short))
}

/// The quiet world around a league phase that writes the split's days it is told into the
/// career calendar `cache` of `count` entries, each team's record its number (its team word's
/// bytes, as the oracle's records hold it) and its controls.
struct CalendarHost<'a> {
    cache: Vec<u8>,
    count: u16,
    teams: &'a Teams,
    controls: &'a CalendarCase,
    refused: Option<CalendarError>,
}

impl CalendarHost<'_> {
    /// The record of the team of `identity`.
    fn team(&self, identity: i32) -> Result<DayTeam, CalendarError> {
        let unknown = || CalendarError::NoTeam(identity);
        let (number, controls) = match identity {
            CAREER_CLUB => (self.teams.career.1, self.controls.career),
            _ => {
                let index = usize::try_from(identity).map_err(|_| unknown())?;
                let number = self.teams.selected.get(index).ok_or_else(unknown)?.1;
                (
                    number,
                    *self.controls.controls.get(index).ok_or_else(unknown)?,
                )
            }
        };
        Ok((team_word(number).to_be_bytes(), controls))
    }
}

impl PhaseHost for CalendarHost<'_> {
    fn file_country(&self, file: u8) -> u8 {
        Quiet.file_country(file)
    }

    fn season(&self) -> u8 {
        Quiet.season()
    }

    fn pot_key(&mut self, competition: u8, team: u16, value: u32) -> u32 {
        Quiet.pot_key(competition, team, value)
    }

    fn stage_started(&mut self, _competition: u8, _teams: &[u16; CLUBS]) {}

    fn played_cards(&mut self, home: u16, away: u16) -> Option<[Cards; 2]> {
        Quiet.played_cards(home, away)
    }

    fn result(&mut self, _competition: u8, _home: u16, _away: u16, _score: Score) {}

    fn prized_club(&self) -> Option<u16> {
        Quiet.prized_club()
    }

    fn career_result(&mut self, _result: CareerResult<'_>) {}

    fn phase_ended(&mut self, _competition: u8, _order: &[u16; CLUBS], _points: &[u16; CLUBS]) {}

    fn knockout_drawn(&mut self, _competition: u8, _stage: i16, _teams: &[u16]) {}

    fn state_contest(&mut self) -> Option<ContestHost<'_>> {
        None
    }

    fn split_days(&mut self, days: &SplitDays) -> Result<(), PhaseError> {
        let mut cache = std::mem::take(&mut self.cache);
        let written = rewrite_split_days(&mut cache, self.count, days, &|identity| {
            self.team(identity)
        });
        self.cache = cache;
        written.map_err(|error| {
            self.refused = Some(error);
            PhaseError::SplitCalendar
        })
    }
}

/// Our calendar alike with upstream's buffer `theirs` (its bytes past ours none).
fn calendar_alike(ours: &[u8], theirs: &[u8], what: &str) -> Result<(), TestCaseError> {
    prop_assert!(
        ours.len() <= theirs.len(),
        "{}: a calendar past upstream's",
        what
    );
    let (head, rest) = theirs.split_at(ours.len());
    prop_assert_eq!(ours, head, "{}: the calendar", what);
    prop_assert!(
        rest.iter().all(|&byte| byte == 0),
        "{}: the calendar's rest",
        what
    );
    Ok(())
}

/// Whether the calendar's walk went past upstream's buffer (upstream reads past it).
fn past_calendar(host: &CalendarHost<'_>) -> bool {
    host.refused == Some(CalendarError::Past)
}

/// The division's split made one that plays: a stage at least (`stage` when it has none), its
/// split within the engine's season (its cycles of `clubs - 1` days; from the first day for a
/// size of no round robin), its last day a match at least (upstream reads past its pairs for
/// none: the port refuses, `split::play`'s tests), its weeks as many as its days.
fn playing(mut split: LeagueSplit, stage: SplitStage, clubs: u8) -> LeagueSplit {
    if split.stages.is_empty() {
        split.stages.push(stage);
    }
    while split.days.last().is_some_and(Vec::is_empty) {
        split.days.pop();
    }
    let season = if WORLD.schedules().of_size(clubs).is_some() {
        u16::from(split.cycles) * u16::from(clubs - 1)
    } else {
        0
    };
    split.days_before = u8::try_from(u16::from(split.days_before) % (season + 1)).expect("a day");
    if split.days.is_empty() {
        split.days_before = split.days_before.max(1);
        if season == 0 {
            split.days.push(vec![SplitPair {
                home: 0,
                away: 1,
                matrix: false,
            }]);
            split.days_before = 0;
        }
    }
    let days = usize::from(split.days_before) + split.days.len();
    if let Some(weeks) = &mut split.weeks {
        weeks.resize(days, 0);
    }
    split
}

/// Any case.
fn case() -> impl Strategy<Value = Case> {
    prop_oneof![HALF_SMALL, HALF_CLUBS].prop_flat_map(|half| {
        let clubs = half * 2;
        (
            (split(COUNTRY, 0, clubs), split_stage(clubs))
                .prop_map(move |(own, stage)| playing(own, stage, clubs)),
            vec(split(OTHER_COUNTRY, 0, clubs), 0..=2),
            any::<bool>(),
            vec(vec(b'A'..=b'C', 1..=3), usize::from(clubs)),
            (
                vec(any::<u8>(), HEAD_TO_HEAD),
                vec(any::<u8>(), HEAD_TO_HEAD),
            ),
            any::<u64>(),
            WIN_POINTS,
            calendar_case(clubs),
        )
            .prop_map(
                move |(own, others, career, names, head_to_head, seed, win, calendar)| Case {
                    country: COUNTRY,
                    division: 0,
                    clubs,
                    splits: others.into_iter().chain([own]).collect(),
                    career,
                    names,
                    head_to_head,
                    seed,
                    win,
                    calendar,
                },
            )
    })
}

/// Match `number`'s goals in the season of `seed`.
fn result(seed: u64, number: usize) -> (u16, u16) {
    let mixed = seed
        .wrapping_add(u64::try_from(number).expect("a few matches"))
        .wrapping_mul(MIX)
        >> MIX_SHIFT;
    let goals = |value: u64| u16::try_from(value % GOALS).expect("a few goals");
    (goals(mixed), goals(mixed / GOALS))
}

/// The identity of the league's team `ordinal`: the career club the first when it plays.
fn identity(career: bool, ordinal: u8) -> i32 {
    if career && ordinal == 0 {
        CAREER_CLUB
    } else {
        i32::from(ordinal)
    }
}

/// The teams upstream names: each club its name and its ordinal as its number, the career
/// club the first's name.
fn teams(case: &Case) -> Teams {
    Teams {
        selected: case.names.iter().cloned().zip(0..).collect(),
        career: (case.names[0].clone(), CAREER_NUMBER),
    }
}

/// The core's view of `Teams`: each identity's name and numbers, its team word the oracle's
/// records' ([`team_word`], `Oracle::set_team_words`).
struct Numbered<'a>(&'a Teams);

impl Numbered<'_> {
    /// The name and global number of the team of `identity`.
    fn team(&self, identity: i32) -> Option<&(Vec<u8>, u16)> {
        match identity {
            CAREER_CLUB => Some(&self.0.career),
            _ => usize::try_from(identity)
                .ok()
                .and_then(|index| self.0.selected.get(index)),
        }
    }
}

impl TableTeams for Numbered<'_> {
    fn name(&self, identity: i32) -> Option<Vec<u8>> {
        self.team(identity).map(|(name, _)| name.clone())
    }

    fn numbers(&self, identity: i32) -> Option<TeamNumbers> {
        self.team(identity).map(|&(_, number)| TeamNumbers {
            word: team_word(number),
            global: number,
        })
    }
}

/// `banks` as the oracle reads upstream's.
fn bank_setups(banks: &StageBanks) -> Vec<BankSetup> {
    let row = |row: &Row| {
        [
            row.team,
            row.glob,
            row.won,
            row.goals_for,
            row.goals_against,
            row.points,
        ]
    };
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
            tables: Box::new(bank.tables.map(|table| table.map(|kept| row(&kept)))),
            kept_division: bank.kept_division,
            kept_count: bank.kept_count,
            kept: Box::new(bank.kept.map(|kept| row(&kept))),
        })
        .collect()
}

/// The division of `case` started by the port with the world's splits `splits`, or why not.
fn started(case: &Case, splits: &[Split]) -> Result<RunningCompetition, String> {
    let clubs = i8::try_from(case.clubs).expect("16 clubs");
    let record = LeagueRecord {
        comp_id: COMP_ID,
        country: case.country,
        begin_month: MONTHS.0,
        end_month: MONTHS.1,
        rounds: 1,
        points_for_win: case.win,
        substitutes: 0x35,
        divisions: vec![[clubs, 1, 0, 1, 0, 0]; usize::from(case.division) + 1],
    };
    let start = DivisionStart {
        record: &record,
        division: usize::from(case.division),
        name: Some(b"SPLIT"),
        prefix: None,
        default_name: b"DIY LEAGUE",
        continental: false,
        pitch: Pitch::Seasonal,
    };
    let mut competition = RunningCompetition::default();
    for ordinal in 0..case.clubs {
        competition.set_league_team(usize::from(ordinal), [case.country, ordinal]);
    }
    let career = case.career;
    start_division(
        &mut competition,
        &start,
        WORLD.schedules(),
        splits,
        |[_, ordinal]| {
            Some(LoadedTeam {
                identity: identity(career, ordinal),
                controls: TeamControls::Computer,
                prices: [ordinal; 16],
            })
        },
        &mut Rng::default(),
    )
    .map_err(|error| error.to_string())?;
    Ok(competition)
}

/// `state` as upstream's statics.
fn statics(state: &SplitState) -> SplitStatics {
    SplitStatics {
        career: state.career,
        simulated: state.simulated,
        pending: state.pending,
        ended: state.ended,
        walking: u8::from(state.walking),
    }
}

/// The images alike, the name pointer aside.
fn alike(
    ours: &[u8; IMAGE_LEN],
    theirs: &[u8; IMAGE_LEN],
    what: &str,
) -> Result<(), TestCaseError> {
    for (offset, (&mine, &upstream)) in ours.iter().zip(theirs.iter()).enumerate() {
        if !NAME_POINTER.contains(&offset) {
            prop_assert_eq!(mine, upstream, "{}: byte {}", what, offset);
        }
    }
    Ok(())
}

/// The zones of `ours` as the career judges its club (`league::split::zones`) alike with
/// upstream's of the same image: whether it is in zones, each place's zone place and what it
/// notes, the season record's codes after it, each club's zone and its counts scaled.
fn zones_alike(
    oracle: &mut Oracle,
    ours: &RunningCompetition,
    splits: &[Split],
    case: &Case,
    what: &str,
) -> Result<(), TestCaseError> {
    let image = ours.image();
    prop_assert_eq!(
        zones::in_zones(ours, splits),
        oracle.in_zones(image),
        "{}: in zones",
        what
    );
    let mut state = SplitState::default();
    for place in 0..=u16::from(case.clubs) {
        let found = zones::zone_find(ours, splits, &mut state, place)
            .map_err(|error| TestCaseError::fail(format!("{what}: {error}")))?;
        let noted = state.zone.map(|zone| (zone.place, zone.scaled));
        prop_assert_eq!(
            (found, noted),
            oracle.zone_find(image, place),
            "{}: place {}",
            what,
            place
        );
        for code in 0..=i8::try_from(case.clubs).expect("32") + 1 {
            prop_assert_eq!(
                zones::zone_record(&state, code),
                oracle.zone_record(code),
                "{}: place {}, code {}",
                what,
                place,
                code
            );
        }
    }
    for ordinal in 0..case.clubs {
        let team = [case.country, ordinal];
        let ours = zones::zone_of_team(ours, splits, team);
        let theirs = oracle.zone_of_team(image, u16::from_be_bytes(team));
        prop_assert_eq!(
            ours.map(|(row, zones)| (i32::try_from(row).expect("32"), zones.to_vec())),
            theirs.clone(),
            "{}: team {}",
            what,
            ordinal
        );
        if let Some((row, zones)) = theirs {
            for count in [0, 1, u16::from(case.clubs) / 2, u16::from(case.clubs)] {
                let at = usize::try_from(row).expect("a row");
                prop_assert_eq!(
                    zones::zone_scale(&zones, at, count),
                    oracle.zone_scale(&zones, row, count),
                    "{}: team {}, count {}",
                    what,
                    ordinal,
                    count
                );
            }
        }
    }
    Ok(())
}

/// Whether a refusal is the port's where upstream reads its split's table past its pairs (a
/// last day of no match).
fn refused_past_pairs(error: &PlayError) -> bool {
    matches!(error, PlayError::SplitPairPastDays { .. })
}

/// The case's split league played (or walked) through its season on both sides.
fn season(case: &Case, walking: bool) -> Result<(), TestCaseError> {
    let splits: Vec<Split> = case
        .splits
        .iter()
        .map(|split| Split::new(split.clone()).expect("a split"))
        .collect();
    let started = started(case, &splits);
    prop_assume!(started.is_ok(), "{:?}", started);
    let mut ours = started.expect("started");
    let tables: Vec<(u8, u8, Vec<u8>)> = case
        .splits
        .iter()
        .map(|split| {
            (
                split.country,
                split.division,
                table::encode(split, 0).expect("a table"),
            )
        })
        .collect();
    let teams = teams(case);
    let (career, simulated) = &case.head_to_head;
    let mut state = SplitState {
        career: career.as_slice().try_into().expect("64 points"),
        simulated: simulated.as_slice().try_into().expect("64 points"),
        pending: 0,
        ended: 0,
        walking,
        stages: StageBanks::default(),
        stage_knockout: None,
        zone: None,
        calendar: None,
    };
    let (cache, count) = calendar_of(&case.calendar, ours.comp_slot());
    let mut host = CalendarHost {
        cache,
        count,
        teams: &teams,
        controls: &case.calendar,
        refused: None,
    };
    let mut oracle = Oracle::lock();
    oracle.set_team_words(&teams);
    oracle.set_league_splits(&tables);
    oracle.set_split_statics(&statics(&state));
    oracle.set_calendar(&host.cache);
    oracle.set_split_calendar_reads(count, &case.calendar.controls, case.calendar.career);
    let rules = LeagueRules {
        schedule: WORLD.schedules().of_size(case.clubs),
        splits: &splits,
        phases: NO_PHASES,
    };
    let mut tournament = TournamentState::default();
    let mut number = 0;
    while ours.min_substitutes() != 0 {
        prop_assert!(number < MAX_MATCHES, "a season that never ends");
        let what = format!("match {number}");
        let before = *ours.image();
        if walking {
            let next = fixture(
                &mut ours,
                (&rules, tournament.comp_id()),
                &mut Components {
                    split: &mut state,
                    phase: &mut NoPhaseHost,
                },
                &Numbered(&teams),
            );
            if let Err(error) = &next {
                prop_assert!(refused_past_pairs(error), "{}: {:?}", what, error);
                return Ok(());
            }
            let next = next.expect("a fixture");
            let (theirs, rows) = oracle.fixture(&before, &teams);
            alike(ours.image(), &theirs, &what)?;
            prop_assert_eq!((next.home(), next.away()), rows, "{}", what);
            let before = *ours.image();
            advance(&mut ours, next, &splits, &mut state)
                .map_err(|error| TestCaseError::fail(format!("{what}: {error}")))?;
            let theirs = oracle.advance(&before, next.home(), next.away());
            alike(ours.image(), &theirs, &what)?;
        } else {
            let goals = result(case.seed, number);
            let played = play_result(
                &mut ours,
                &mut tournament,
                &rules,
                &mut Components {
                    split: &mut state,
                    phase: &mut host,
                },
                &mut Given::goals(goals),
                &Numbered(&teams),
                &mut Rng::default(),
            );
            if let Err(error) = &played {
                prop_assert!(
                    refused_past_pairs(error) || past_calendar(&host),
                    "{}: {:?}",
                    what,
                    error
                );
                return Ok(());
            }
            let (theirs, _) = oracle.play_result(&ResultSetup {
                competition: Box::new(before),
                state: Box::new([0; STATE_LEN]),
                teams: teams.clone(),
                goals: Some(goals),
            });
            alike(ours.image(), &theirs, &what)?;
        }
        prop_assert_eq!(statics(&state), oracle.split_statics(), "{}", what);
        calendar_alike(&host.cache, &oracle.calendar(), &what)?;
        prop_assert!(
            bank_setups(&state.stages) == oracle.stage_banks(),
            "{}: the stage tables",
            what
        );
        let due = state.stage_knockout.as_ref().map(|due| {
            (
                due.country,
                u16::from(due.division),
                i32::from(due.play_off),
                due.week,
            )
        });
        prop_assert_eq!(
            due,
            oracle.stage_knockout_due(),
            "{}: the stage knockout due",
            what
        );
        zones_alike(&mut oracle, &ours, &splits, case, &what)?;
        number += 1;
    }
    Ok(())
}

proptest! {
    #[test]
    fn a_split_league_plays_its_season_as_upstream_s(case in case()) {
        season(&case, false)?;
    }

    #[test]
    fn the_calendar_walks_a_split_league_s_season_as_upstream_s(case in case()) {
        season(&case, true)?;
    }
}

/// World 2026-27's split divisions, as upstream compiles them (decoded as its completion
/// decodes them): each of a stage at least played and walked through a season against
/// upstream, its record of its own country, division and clubs, its world's splits all 38.
#[test]
fn world_2026_27s_splits_play_their_seasons_as_upstream_s() {
    let tables = Oracle::lock().world_2627_league_splits();
    assert_eq!(tables.len(), WORLD_2627_SPLITS);
    let splits: Vec<LeagueSplit> = tables
        .iter()
        .map(|(_, _, bytes)| table::decode(bytes).expect("a table upstream compiles"))
        .collect();
    let mut compared = 0;
    for (index, split) in splits.iter().enumerate() {
        if split.stages.is_empty() {
            continue;
        }
        let what = format!("country {}, division {}", split.country, split.division);
        let case = Case {
            country: split.country,
            division: split.division,
            clubs: split.clubs,
            splits: splits.clone(),
            career: index % 2 == 0,
            names: (0..split.clubs)
                .map(|ordinal| vec![b'A' + ordinal / LETTERS, b'A' + ordinal % LETTERS])
                .collect(),
            head_to_head: (vec![0; HEAD_TO_HEAD], vec![0; HEAD_TO_HEAD]),
            seed: u64::try_from(index).expect("38"),
            win: *WIN_POINTS.end(),
            calendar: CalendarCase {
                controls: vec![COMPUTER; usize::from(split.clubs)],
                career: PLAYER_COACH,
                entries: vec![(true, 1, 0); usize::from(split.days_before) + split.days.len()],
                short: 0,
            },
        };
        let played = [false, true].map(|walking| season(&case, walking));
        match played {
            [Ok(()), Ok(())] => compared += 1,
            [Err(TestCaseError::Reject(_)), Err(TestCaseError::Reject(_))] => {}
            [first, second] => panic!("{what}: {first:?}, walked {second:?}"),
        }
    }
    assert_eq!(compared, WORLD_2627_COMPARED);
}
