//! `openswos_core::competition::conti` against upstream's src/world_conti.c, in World 2026-27
//! (M8 #6h2: its twelve cups, the completed package's data on our side, the baked spec on
//! upstream's). Random tables: each association's clubs (their strengths, their ranking points
//! the spec's or not), its cup winner, now and then a split season's champions; the holders
//! (none, clubs of the tables or not, the editions' parity), the UEFA holder, the career club
//! (none, a champion, any club), the contests' lists, now and then a forced place. A run of
//! calls: the first season end's finish now and then, an edition built, the career club's
//! results, a resume, the edition finished, the next built. The state after each call alike:
//! the tables, holders, edition played, edition kept, segment, lists and generator. The season
//! end's calls and the game contest's hooks: [`season_end`]. Without the completed package
//! (`just world_complete_2627`) the check is skipped; without upstream's checkout the oracle is
//! not built and these tests are not either.
#![cfg(not(oracle_unavailable))]

#[path = "conti/conti_season.rs"]
mod conti_season;
mod main_records;
#[path = "conti/season_end.rs"]
mod season_end;

use std::sync::LazyLock;

use openswos_core::World;
use openswos_core::competition::conti::{
    ContestGroups, Conti, EditionResult, HOLDERS_MARK, SeenClub, Segment, TOP_RECORDS, contest_id,
    team_word,
};
use openswos_core::sim::RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::conti::{
    ContiCall, ContiClub, ContiEdition, ContiOut, ContiReply, ContiSegment, ContiState, GROUP_LIST,
};
use openswos_test_utils::world_2026_27_completed_path;
use openswos_world_package_resource::{PackageFiles, WorldPackage};
use openswos_world_rules_resource::{
    ContinentalCups, ForcedEntry, ForcedPlaces, ForcedRound, RoundKind, TieLevel,
};
use proptest::prelude::*;

/// World 2026-27, completed, none without its package.
static WORLD: LazyLock<Option<World>> = LazyLock::new(|| {
    let path = world_2026_27_completed_path().ok()?;
    let files = PackageFiles::read_dir(&path).expect("the completed package reads");
    let opened = WorldPackage::from_files(&files).expect("the package opens");
    Some(World::from_package(&opened.package).expect("a valid world"))
});

/// The world's cups.
fn data(world: &World) -> &ContinentalCups {
    world
        .continental_cups()
        .expect("World 2026-27's other confederations' cups")
}

/// A spec's forced entry's byte (the header's third) and round's (its fourth).
const FORCED_CUP_AT: usize = 2;

/// See [`FORCED_CUP_AT`].
const FORCED_ROUND_AT: usize = 3;

/// No forced cup.
const NO_FORCED_CUP: u8 = 0xFF;

/// A forced entry's replacing bit.
const REPLACING: u8 = 0x80;

/// The trailing bytes of a spec: the forced group place, the second cup and its round.
const FORCED_TAIL: usize = 3;

/// No team word; no next round (`ct_gamein`'s `nx`).
const NO_WORD: u16 = 0xFFFF;

/// A group end's list's empty place.
const NO_ROW: u8 = 0xFF;

/// A scaled strength's bits (an edition's entrant's).
const SLOT_SHIFT: u32 = 12;

/// A segment's kind's main round bit.
const MAIN_BIT: u8 = 0x80;

/// A segment's kind's live bit.
const LIVE_BIT: u8 = 0x40;

/// A club record's strength at most (16 players' values).
const STRENGTH: u32 = 4100;

/// A forced group place at most.
const GROUP_PLACES: u8 = 4;

/// A case's random tables' generator (xorshift), from proptest's seed.
struct Tables(u64);

impl Tables {
    /// The next draw below `bound`.
    fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % bound.max(1)
    }

    /// Whether a draw of `chance` in `of` hits.
    fn chance(&mut self, chance: u64, of: u64) -> bool {
        self.below(of) < chance
    }

    /// A draw as a `u32`.
    fn word(&mut self) -> u32 {
        u32::try_from(self.below(1 << 32)).expect("32 bits")
    }
}

/// A case: the tables' seed and density, the calls.
#[derive(Debug, Clone)]
struct Case {
    /// The tables' generator's seed.
    tables: u64,
    /// An association's clubs at most.
    clubs: u64,
    /// The edition's seed.
    seed: u32,
    /// The first season end's finish first.
    finish_first: bool,
    /// The career club's results.
    results: Vec<u32>,
    /// The next edition built after the finish.
    next: bool,
    /// The forced places: none, an entry (replacing or not), a second cup's round, a group
    /// place.
    forced: (u8, u8, u8, bool),
}

fn case() -> impl Strategy<Value = Case> {
    (
        1..u64::MAX,
        0..12u64,
        any::<u32>(),
        any::<bool>(),
        prop::collection::vec(0..6u32, 0..12),
        any::<bool>(),
        (0..12u8, 0..16u8, 0..8u8, any::<bool>()),
    )
        .prop_map(
            |(tables, clubs, seed, finish_first, results, next, forced)| Case {
                tables,
                clubs,
                seed,
                finish_first,
                results,
                next,
                forced,
            },
        )
}

/// The case's forced places on the cups' data and the spec's bytes.
fn force(case: &Case, cups: &mut ContinentalCups, spec: &mut [u8]) {
    let (kind, cup, round, replacing) = case.forced;
    let count = u8::try_from(cups.cups.len()).expect("12 cups");
    let cup = cup % count;
    let rounds = u8::try_from(cups.cups[usize::from(cup)].rounds.len()).expect("8 rounds");
    let round = round % rounds;
    let tail = spec.len() - FORCED_TAIL;
    spec[FORCED_CUP_AT] = NO_FORCED_CUP;
    spec[FORCED_ROUND_AT] = 0;
    spec[tail..].copy_from_slice(&[0, NO_FORCED_CUP, 0]);
    cups.forced = match kind {
        0 => {
            spec[FORCED_CUP_AT] = cup;
            spec[FORCED_ROUND_AT] = round | if replacing { REPLACING } else { 0 };
            Some(ForcedPlaces {
                entry: Some(ForcedEntry {
                    at: ForcedRound { cup, round },
                    replacing,
                }),
                second: None,
                group_place: None,
            })
        }
        1 => {
            spec[tail + 1] = cup;
            spec[tail + 2] = round;
            Some(ForcedPlaces {
                entry: None,
                second: Some(ForcedRound { cup, round }),
                group_place: None,
            })
        }
        2 => {
            let place = round % GROUP_PLACES + 1;
            spec[tail] = place;
            Some(ForcedPlaces {
                entry: None,
                second: None,
                group_place: Some(place),
            })
        }
        _ => None,
    };
}

/// The case's tables, holders, lists and UEFA holder, as ours.
fn setup(case: &Case, cups: &ContinentalCups) -> Conti {
    let mut tables = Tables(case.tables);
    let mut conti = Conti::new();
    let input = &mut conti.input;
    input.seed = case.seed;
    let mut by_association = Vec::new();
    for (association, entry) in cups.associations.iter().enumerate() {
        let count = tables.below(case.clubs + 1);
        let mut numbers = Vec::new();
        for ordinal in 0..count {
            let index = usize::from(input.clubs_count);
            if index >= input.clubs.len() {
                break;
            }
            let id = u16::from_le_bytes([entry.file, u8::try_from(ordinal).expect("an ordinal")]);
            let ranked = cups
                .ranking
                .iter()
                .find(|ranked| team_word(ranked.club) == id)
                .map_or(0, |ranked| u32::from(ranked.points));
            input.clubs[index] = SeenClub {
                id,
                association: u8::try_from(association).expect("128 associations"),
                strength: if tables.chance(1, 16) {
                    tables.word()
                } else {
                    u32::try_from(tables.below(u64::from(STRENGTH))).expect("a strength")
                },
                points: match tables.below(4) {
                    0 | 1 => ranked,
                    2 => 0,
                    _ => u32::try_from(tables.below(1 << 16)).expect("16 bits"),
                },
            };
            input.clubs_count += 1;
            numbers.push(input.clubs_count);
        }
        for index in (1..numbers.len()).rev() {
            let other = usize::try_from(tables.below(u64::try_from(index + 1).expect("an index")))
                .expect("an index");
            numbers.swap(index, other);
        }
        for (slot, &number) in input.league[association].iter_mut().zip(&numbers) {
            *slot = number;
        }
        by_association.push(numbers);
    }
    let all = u64::from(input.clubs_count);
    let any_club = |tables: &mut Tables| {
        if all == 0 {
            0
        } else {
            u16::try_from(tables.below(all) + 1).expect("a club")
        }
    };
    for (association, numbers) in by_association.iter().enumerate() {
        input.cup[association] = if !numbers.is_empty() && tables.chance(1, 2) {
            numbers[usize::try_from(tables.below(numbers.len() as u64)).expect("an index")]
        } else if tables.chance(1, 10) {
            any_club(&mut tables)
        } else {
            0
        };
        if tables.chance(1, 20) {
            input.apertura[association] = any_club(&mut tables);
        }
        if tables.chance(1, 20) {
            input.clausura[association] = any_club(&mut tables);
        }
    }
    if tables.chance(1, 4) {
        for word in input.clausura.iter_mut().skip(cups.associations.len()) {
            *word = u16::try_from(tables.below(1 << 16)).expect("16 bits");
        }
    }
    input.manager = match tables.below(10) {
        0..=2 => 0,
        3..=6 => {
            let association =
                usize::try_from(tables.below(by_association.len() as u64)).expect("an association");
            by_association[association].first().copied().unwrap_or(0)
        }
        _ => any_club(&mut tables),
    };
    let clubs_seen = usize::from(conti.input.clubs_count);
    conti.holders.mark = if tables.chance(1, 2) { HOLDERS_MARK } else { 0 };
    conti.holders.season = u16::try_from(tables.below(5)).expect("a season");
    for held in conti.holders.hold.iter_mut().take(cups.cups.len()) {
        *held = match tables.below(10) {
            0..=2 => SeenClub::default(),
            3..=6 if clubs_seen != 0 => {
                let club = conti.input.clubs
                    [usize::try_from(tables.below(clubs_seen as u64)).expect("a club")];
                SeenClub {
                    strength: u32::try_from(tables.below(u64::from(STRENGTH))).expect("strength"),
                    ..club
                }
            }
            _ => {
                let file = cups.associations
                    [usize::try_from(tables.below(cups.associations.len() as u64)).expect("one")]
                .file;
                SeenClub {
                    id: u16::from_le_bytes([file, 200]),
                    association: u8::try_from(tables.below(130)).expect("an association"),
                    strength: u32::try_from(tables.below(u64::from(STRENGTH))).expect("strength"),
                    points: u32::try_from(tables.below(3000)).expect("points"),
                }
            }
        };
    }
    conti.uefa_holder = match tables.below(4) {
        0 => 0,
        1 => NO_WORD,
        2 => {
            let file = cups.world_files
                [usize::try_from(tables.below(cups.world_files.len() as u64)).expect("a file")];
            u16::from_le_bytes([file, u8::try_from(tables.below(20)).expect("an ordinal")])
        }
        _ if clubs_seen != 0 => {
            conti.input.clubs[usize::try_from(tables.below(clubs_seen as u64)).expect("a club")].id
        }
        _ => 0,
    };
    for (list, cup) in conti.lists.iter_mut().zip(&cups.cups) {
        if cup.contest {
            *list = Some(std::array::from_fn(|_| {
                u16::try_from(tables.below(1 << 16)).expect("16 bits")
            }));
        }
    }
    conti
}

/// A tie level's byte.
fn level(level: TieLevel) -> u8 {
    match level {
        TieLevel::Penalties => 0,
        TieLevel::ExtraTime => 1,
        TieLevel::AwayGoals => 2,
        TieLevel::AwayGoalsExtraTime => 3,
    }
}

/// A segment's kind byte.
fn kind(segment: &Segment) -> u8 {
    let kind = match segment.kind {
        RoundKind::Knockout => 0,
        RoundKind::Groups => 1,
    };
    kind | if segment.main { MAIN_BIT } else { 0 } | if segment.live { LIVE_BIT } else { 0 }
}

/// A club as the oracle's.
fn club(club: &SeenClub) -> ContiClub {
    ContiClub {
        id: club.id,
        assoc: club.association,
        strength: club.strength,
        points: club.points,
    }
}

/// Our engine's state as the oracle's.
fn state(conti: &Conti) -> ContiState {
    let result = |result: &EditionResult| [result.cup, result.round, result.value];
    ContiState {
        seed: conti.input.seed,
        nclub: conti.input.clubs_count,
        manager: conti.input.manager,
        league: conti.input.league.to_vec(),
        cup: conti.input.cup.to_vec(),
        ap: conti.input.apertura.to_vec(),
        cl: conti.input.clausura.to_vec(),
        clubs: conti.input.clubs.iter().map(club).collect(),
        holders_mark: conti.holders.mark,
        season: conti.holders.season,
        hold: conti.holders.hold.iter().map(club).collect(),
        out: ContiOut {
            ncup: conti.output.cups_count,
            winner: conti.output.winner.to_vec(),
            second: conti.output.second.to_vec(),
            last: conti.output.last.to_vec(),
            out_of: conti.output.out_of.to_vec(),
            nent: conti.output.entrants_count.to_vec(),
            ent: conti
                .output
                .entrants
                .iter()
                .flatten()
                .flatten()
                .copied()
                .collect(),
            res: conti
                .output
                .results
                .iter()
                .flatten()
                .flatten()
                .copied()
                .collect(),
        },
        edition: ContiEdition {
            mark: conti.edition.mark,
            seed: conti.edition.seed,
            mgr: conti.edition.manager,
            nf: conti.edition.results_count,
            pad: conti.edition.rules,
            f: std::array::from_fn(|index| result(&conti.edition.results[index])),
            e: conti
                .edition
                .entrants
                .iter()
                .map(|entrant| {
                    (
                        entrant.id,
                        entrant.place.byte(),
                        entrant.strength | u16::from(entrant.slot) << SLOT_SHIFT,
                    )
                })
                .collect(),
        },
        segment: conti.segment.as_ref().map(|segment| ContiSegment {
            cup: segment.cup,
            round: segment.round,
            kind: kind(segment),
            legs: segment.legs,
            level: level(segment.level),
            month: segment.month,
            pos: segment.position,
            clubs: segment.clubs.clone(),
        }),
        lists: conti.lists.to_vec(),
        uefa: conti.uefa_holder,
        rng: conti.rng(),
        table: conti.table().to_vec(),
        reply: ContiReply::default(),
    }
}

/// A count of a call's as ours.
fn index(value: i32) -> usize {
    usize::try_from(value).expect("a count")
}

/// `call` made on our engine, its answer as the oracle's.
fn apply(ours: &mut Conti, world: &World, cups: &ContinentalCups, call: &ContiCall) -> ContiReply {
    let mut reply = ContiReply::default();
    match call {
        ContiCall::Season => ours.season(cups, world.first_year()),
        ContiCall::Finish => ours.finish(cups),
        ContiCall::Result(value) => ours.result(cups, *value),
        ContiCall::Resume => ours.resume(cups),
        ContiCall::Begin => ours.begin(cups),
        ContiCall::TableWords(words) => ours.table_words(words),
        ContiCall::Country {
            standing,
            cup_winner,
        } => {
            let records: [[u8; RECORD_LEN]; TOP_RECORDS] = std::array::from_fn(|place| {
                standing[place * RECORD_LEN..][..RECORD_LEN]
                    .try_into()
                    .expect("a record")
            });
            let winner: [u8; RECORD_LEN] = cup_winner.as_slice().try_into().expect("a record");
            ours.country(cups, &records, &winner);
        }
        ContiCall::Go {
            manager,
            seed,
            uefa,
        } => {
            let word = |value: u32| u16::try_from(value).expect("a team word");
            ours.go(
                cups,
                world.first_year(),
                (word(*manager), *seed, word(*uefa)),
            );
        }
        ContiCall::GameIn { id, next, won } => {
            let next = (*next != u32::from(NO_WORD)).then(|| u8::try_from(*next).expect("a round"));
            let id = u8::try_from(*id).expect("an id");
            reply.value = u32::from(ours.game_in(cups, id, (next, *won != 0)));
        }
        ContiCall::GroupPlace {
            cup,
            shape: (groups, size),
            words,
            played,
        } => {
            let contest = ContestGroups {
                groups: index(*groups),
                size: index(*size),
                words,
                counts: played,
            };
            reply.value = u32::from(ours.group_place(cups, index(*cup), contest));
        }
        ContiCall::GroupEnd {
            cup,
            shape: (groups, size),
            rows,
            words,
            points,
        } => {
            let contest = ContestGroups {
                groups: index(*groups),
                size: index(*size),
                words,
                counts: points,
            };
            reply.rows.clone_from(rows);
            reply.list = vec![NO_ROW; GROUP_LIST];
            reply.value = u32::from(ours.group_end(
                cups,
                index(*cup),
                contest,
                &mut reply.rows,
                &mut reply.list,
            ));
        }
        ContiCall::ContestId(cup) => reply.value = u32::from(contest_id(cups, index(*cup))),
    }
    reply
}

/// The case's calls.
fn calls(case: &Case) -> Vec<ContiCall> {
    let mut calls = Vec::new();
    if case.finish_first {
        calls.push(ContiCall::Finish);
    }
    calls.push(ContiCall::Season);
    calls.extend(case.results.iter().map(|&value| ContiCall::Result(value)));
    calls.push(ContiCall::Resume);
    calls.push(ContiCall::Finish);
    if case.next {
        calls.push(ContiCall::Season);
    }
    calls
}

/// The case run on both sides, the states after each call alike.
fn check(world: &World, case: &Case) -> Result<(), TestCaseError> {
    let mut cups = data(world).clone();
    let mut spec = Oracle::lock().conti_spec();
    force(case, &mut cups, &mut spec);
    let mut ours = setup(case, &cups);
    let calls = calls(case);
    let theirs = Oracle::lock().conti(&spec, &state(&ours), &calls);
    for (index, (call, theirs)) in calls.iter().zip(&theirs).enumerate() {
        let reply = apply(&mut ours, world, &cups, call);
        let mut ours = state(&ours);
        ours.reply = reply;
        let context = format!("call {index} ({call:?})");
        prop_assert_eq!(&ours.segment, &theirs.segment, "segment, {}", context);
        prop_assert_eq!(&ours.edition, &theirs.edition, "edition, {}", context);
        prop_assert_eq!(&ours.out, &theirs.out, "output, {}", context);
        prop_assert_eq!(&ours.hold, &theirs.hold, "holders, {}", context);
        prop_assert_eq!(&ours.lists, &theirs.lists, "lists, {}", context);
        prop_assert_eq!(&ours.clubs, &theirs.clubs, "clubs, {}", context);
        prop_assert_eq!(&ours, theirs, "{}", context);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn an_edition_of_the_other_confederations_cups_is_upstream_s(case in case()) {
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
    assert_eq!(data(world).cups.len(), 12, "the twelve cups");
}

#[test]
fn the_baked_spec_is_the_package_s() {
    let Some(world) = WORLD.as_ref() else {
        return;
    };
    let cups = data(world);
    let spec = Oracle::lock().conti_spec();
    assert_eq!(
        usize::from(spec[0]),
        cups.cups.len(),
        "the spec's cups are the package's"
    );
    assert_eq!(
        usize::from(spec[1]),
        cups.associations.len(),
        "its associations"
    );
}
