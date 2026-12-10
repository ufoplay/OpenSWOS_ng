//! The season end's calls (`ct_begin`, `ct_table_words`, `ct_country`, `ct_go`) and the game
//! contest's hooks (`ct_gamein`, `ct_gplace`, `ct_gend`, `ct_contest_id`) against upstream's
//! (M8 #6h3). A case: the tables of [`super::setup`], an edition built over them now and then;
//! the season end's first country, then each association's in a random order, now and then
//! skipped: its table (its file's clubs, now and then none caught), its top records (its
//! champion first: its table's leader, a play-off's winner, a club not in it, none, another
//! file's; the others its table's or not, a record of none ending them; random players' prices),
//! its cup winner (of its file or not); the career club (none, a club seen, one not seen, one of
//! no association's file), the season's seed, the UEFA holder; the edition built. Then steps
//! from our engine's segment: the club's results, its game contest's rounds, its group's place
//! and end (any cup's group stage too), a resume; the edition finished, the contests' ids. The
//! calls follow our state; each call's state and answer alike on both sides.

use super::*;

/// The prices of a record's players at most.
const PRICE: u64 = 256;

/// A table's words caught at most (past the engine's 32).
const TABLE_WORDS: u64 = 40;

/// The ordinal of a champion not in its table.
const ABSENT_ORDINAL: u8 = 60;

/// The ordinal of a career club not seen.
const UNSEEN_ORDINAL: u8 = 70;

/// The ordinal of a club of another file.
const OTHER_ORDINAL: u8 = 50;

/// A contest's group stage's shape at most when its cup has none: groups, rows.
const SHAPE: (u64, u64) = (8, 8);

/// A row's points at most.
const POINTS: u64 = 20;

/// A group stage's matches against each other club when its round says none.
const DEFAULT_GROUNDS: u8 = 2;

/// A contest's next round at most (`nx`).
const NEXT_ROUNDS: u64 = 5;

/// A contest id's draw past the cups' (a wrong id).
const WRONG_ID: u32 = 250;

/// The cups' count with room past them (`ct_contest_id`'s none).
const CUPS_PAST: u64 = 2;

/// A season-end case: the tables' case, an edition built first, the steps' generator's seed,
/// the steps.
#[derive(Debug, Clone)]
struct SeasonCase {
    /// The tables, the edition's seed, the forced places.
    base: Case,
    /// An edition built over the tables first.
    prior: bool,
    /// The season end's and the steps' generator's seed.
    draws: u64,
    /// The steps after the edition built.
    steps: usize,
}

fn season_case() -> impl Strategy<Value = SeasonCase> {
    (case(), any::<bool>(), 1..u64::MAX, 0..24usize).prop_map(|(base, prior, draws, steps)| {
        SeasonCase {
            base,
            prior,
            draws,
            steps,
        }
    })
}

/// The calls made on our engine as they are chosen, our state and answer after each.
struct Play<'a> {
    /// The world.
    world: &'a World,
    /// Its cups, forced.
    cups: &'a ContinentalCups,
    /// Our engine.
    ours: Conti,
    /// The calls made.
    calls: Vec<ContiCall>,
    /// Our state after each, its answer.
    states: Vec<ContiState>,
}

impl Play<'_> {
    /// `call` made on our engine.
    fn make(&mut self, call: ContiCall) {
        let reply = apply(&mut self.ours, self.world, self.cups, &call);
        let mut state = state(&self.ours);
        state.reply = reply;
        self.states.push(state);
        self.calls.push(call);
    }
}

/// A draw of `items`' indices below `count`.
fn pick(draws: &mut Tables, count: usize) -> usize {
    usize::try_from(draws.below(count as u64)).expect("an index")
}

/// The team word of file `file`'s club `ordinal`.
fn word(file: u8, ordinal: u8) -> u16 {
    u16::from_le_bytes([file, ordinal])
}

/// A record of team word `id`, its players' prices drawn.
fn record(draws: &mut Tables, id: u16) -> Vec<u8> {
    let mut record = vec![0; RECORD_LEN];
    record[..2].copy_from_slice(&id.to_le_bytes());
    for byte in record.iter_mut().skip(2) {
        *byte = u8::try_from(draws.below(PRICE)).expect("a byte");
    }
    record
}

/// A file of no association's.
fn foreign_file(cups: &ContinentalCups) -> u8 {
    (1..=u8::MAX)
        .find(|file| cups.associations.iter().all(|entry| entry.file != *file))
        .expect("a free file")
}

/// Association `association`'s country: its table caught (now and then none), its top records,
/// its cup winner.
fn country(play: &mut Play<'_>, draws: &mut Tables, association: usize) {
    let cups = play.cups;
    let file = cups.associations[association].file;
    let count = draws.below(TABLE_WORDS + 1);
    let words: Vec<u16> = (0..count)
        .map(|ordinal| word(file, u8::try_from(ordinal).expect("an ordinal")))
        .collect();
    let other = cups.associations[pick(draws, cups.associations.len())].file;
    let champion = match draws.below(12) {
        0 => 0,
        1 => NO_WORD,
        2 => word(other, OTHER_ORDINAL),
        3..=5 if !words.is_empty() => words[pick(draws, words.len())],
        6..=9 if !words.is_empty() => words[0],
        _ => word(file, ABSENT_ORDINAL),
    };
    let mut standing = record(draws, champion);
    for place in 1..TOP_RECORDS {
        let id = match draws.below(10) {
            0 => 0,
            1 => word(file, ABSENT_ORDINAL + 1),
            _ => words.get(place).copied().unwrap_or(0),
        };
        standing.extend(record(draws, id));
    }
    let winner = match draws.below(4) {
        0 => 0,
        1 => word(other, OTHER_ORDINAL),
        _ => word(
            file,
            u8::try_from(draws.below(TABLE_WORDS)).expect("an ordinal"),
        ),
    };
    let cup_winner = record(draws, winner);
    if !draws.chance(1, 6) {
        play.make(ContiCall::TableWords(words));
    }
    play.make(ContiCall::Country {
        standing,
        cup_winner,
    });
}

/// The season end: its first country, the countries in a random order, the career club, the
/// edition built.
fn season_end(play: &mut Play<'_>, draws: &mut Tables) {
    let cups = play.cups;
    play.make(ContiCall::Begin);
    let mut order: Vec<usize> = (0..cups.associations.len()).collect();
    for index in (1..order.len()).rev() {
        order.swap(index, pick(draws, index + 1));
    }
    for association in order {
        if !draws.chance(1, 8) {
            country(play, draws, association);
        }
    }
    let seen = usize::from(play.ours.input.clubs_count);
    let some_file = cups.associations[pick(draws, cups.associations.len())].file;
    let manager = match draws.below(10) {
        0 => 0,
        1 => NO_WORD,
        2..=6 if seen != 0 => play.ours.input.clubs[pick(draws, seen)].id,
        7 => word(foreign_file(cups), 1),
        _ => word(some_file, UNSEEN_ORDINAL),
    };
    let uefa = match draws.below(3) {
        0 => NO_WORD,
        1 if seen != 0 => play.ours.input.clubs[pick(draws, seen)].id,
        _ => word(some_file, 1),
    };
    play.make(ContiCall::Go {
        manager: u32::from(manager),
        seed: draws.word(),
        uefa: u32::from(uefa),
    });
}

/// A group stage's shape for cup `cup`: its main round's, else drawn; its matches each.
fn shape(cups: &ContinentalCups, draws: &mut Tables, cup: usize) -> ((usize, usize), usize) {
    let main = cups.cups[cup].rounds.iter().rev().find(|round| round.main);
    match main {
        Some(round) if round.kind == RoundKind::Groups && !draws.chance(1, 10) => {
            let grounds = if round.grounds == 0 {
                DEFAULT_GROUNDS
            } else {
                round.grounds
            };
            let size = usize::from(round.group_size);
            (
                (usize::from(round.groups), size),
                (size - 1) * usize::from(grounds),
            )
        }
        Some(_) | None => {
            let groups = usize::try_from(draws.below(SHAPE.0) + 1).expect("groups");
            let size = usize::try_from(draws.below(SHAPE.1 - 1) + 2).expect("rows");
            ((groups, size), (size - 1) * usize::from(DEFAULT_GROUNDS))
        }
    }
}

/// A contest's rows' team words, the career club's now and then among the first `rows`.
fn contest_words(play: &Play<'_>, draws: &mut Tables, rows: usize) -> Vec<u16> {
    let mut words: Vec<u16> = (0..GROUP_LIST)
        .map(|_| u16::try_from(draws.below(1 << 16)).expect("16 bits"))
        .collect();
    if draws.chance(3, 4) {
        words[pick(draws, rows)] = play.ours.edition.manager;
    }
    words
}

/// A group hook's cup: the segment's, else any.
fn hook_cup(play: &Play<'_>, draws: &mut Tables) -> usize {
    match &play.ours.segment {
        Some(segment) if draws.chance(2, 3) => usize::from(segment.cup),
        Some(_) | None => pick(draws, play.cups.cups.len()),
    }
}

/// One step from our engine's segment.
fn step(play: &mut Play<'_>, draws: &mut Tables) {
    let cups = play.cups;
    match draws.below(6) {
        0 => play.make(ContiCall::Result(
            u32::try_from(draws.below(6)).expect("a result"),
        )),
        1 | 2 => {
            let Some(segment) = play.ours.segment.clone() else {
                play.make(ContiCall::Resume);
                return;
            };
            let cup = usize::from(segment.cup);
            let id = if draws.chance(1, 8) {
                WRONG_ID
            } else {
                u32::from(contest_id(cups, cup))
            };
            let main = cups.cups[cup].rounds.iter().rposition(|round| round.main);
            let next = match (draws.below(4), main) {
                (0 | 1, Some(main)) if main <= usize::from(segment.round) + 1 => {
                    u32::try_from(usize::from(segment.round) + 1 - main).expect("a round")
                }
                (2, _) => u32::try_from(draws.below(NEXT_ROUNDS)).expect("a round"),
                _ => u32::from(NO_WORD),
            };
            play.make(ContiCall::GameIn {
                id,
                next,
                won: u32::from(draws.chance(1, 2)),
            });
        }
        3 => {
            let cup = hook_cup(play, draws);
            let ((groups, size), need) = shape(cups, draws, cup);
            let words = contest_words(play, draws, groups * size);
            let mut played = vec![u16::try_from(need).expect("matches"); GROUP_LIST];
            if draws.chance(1, 4) {
                played[pick(draws, groups * size)] = 0;
            }
            play.make(ContiCall::GroupPlace {
                cup: i32::try_from(cup).expect("a cup"),
                shape: (
                    i32::try_from(groups).expect("groups"),
                    i32::try_from(size).expect("rows"),
                ),
                words,
                played,
            });
        }
        4 => {
            let cup = hook_cup(play, draws);
            let ((groups, size), _) = shape(cups, draws, cup);
            let words = contest_words(play, draws, groups * size);
            let mut rows: Vec<u8> = (0..GROUP_LIST)
                .map(|row| u8::try_from(row).expect("a row"))
                .collect();
            for index in (1..groups * size).rev() {
                rows.swap(index, pick(draws, index + 1));
            }
            let points = (0..GROUP_LIST)
                .map(|_| u16::try_from(draws.below(POINTS)).expect("points"))
                .collect();
            play.make(ContiCall::GroupEnd {
                cup: i32::try_from(cup).expect("a cup"),
                shape: (
                    i32::try_from(groups).expect("groups"),
                    i32::try_from(size).expect("rows"),
                ),
                rows,
                words,
                points,
            });
        }
        _ => play.make(ContiCall::Resume),
    }
}

/// The case played on both sides, the states and answers after each call alike.
fn check(world: &World, case: &SeasonCase) -> Result<(), TestCaseError> {
    let mut cups = data(world).clone();
    let mut spec = Oracle::lock().conti_spec();
    force(&case.base, &mut cups, &mut spec);
    let ours = setup(&case.base, &cups);
    let initial = state(&ours);
    let mut play = Play {
        world,
        cups: &cups,
        ours,
        calls: Vec::new(),
        states: Vec::new(),
    };
    let mut draws = Tables(case.draws);
    if case.prior {
        play.make(ContiCall::Season);
    }
    season_end(&mut play, &mut draws);
    for _ in 0..case.steps {
        step(&mut play, &mut draws);
    }
    play.make(ContiCall::Finish);
    let past = u64::try_from(cups.cups.len()).expect("12 cups") + CUPS_PAST;
    play.make(ContiCall::ContestId(
        i32::try_from(draws.below(past)).expect("a cup"),
    ));
    let theirs = Oracle::lock().conti(&spec, &initial, &play.calls);
    for (index, ((call, ours), theirs)) in
        play.calls.iter().zip(&play.states).zip(&theirs).enumerate()
    {
        let context = format!("call {index} ({})", describe(call));
        prop_assert_eq!(&ours.reply, &theirs.reply, "answer, {}", context);
        prop_assert_eq!(&ours.table, &theirs.table, "table, {}", context);
        prop_assert_eq!(&ours.league, &theirs.league, "leagues, {}", context);
        prop_assert_eq!(&ours.cup, &theirs.cup, "cup winners, {}", context);
        prop_assert_eq!(&ours.clubs, &theirs.clubs, "clubs, {}", context);
        prop_assert_eq!(&ours.segment, &theirs.segment, "segment, {}", context);
        prop_assert_eq!(&ours.edition, &theirs.edition, "edition, {}", context);
        prop_assert_eq!(&ours.out, &theirs.out, "output, {}", context);
        prop_assert_eq!(ours, theirs, "{}", context);
    }
    Ok(())
}

/// A call's name, its buffers left out.
fn describe(call: &ContiCall) -> String {
    match call {
        ContiCall::Country { standing, .. } => {
            format!("Country of {:02X}{:02X}", standing[1], standing[0])
        }
        ContiCall::GroupPlace {
            cup, shape, words, ..
        }
        | ContiCall::GroupEnd {
            cup, shape, words, ..
        } => format!("group hook of cup {cup}, shape {shape:?}, words {words:04X?}"),
        ContiCall::Season
        | ContiCall::Finish
        | ContiCall::Result(_)
        | ContiCall::Resume
        | ContiCall::Begin
        | ContiCall::TableWords(_)
        | ContiCall::Go { .. }
        | ContiCall::GameIn { .. }
        | ContiCall::ContestId(_) => format!("{call:?}"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_season_end_and_the_game_contest_s_hooks_are_upstream_s(case in season_case()) {
        let Some(world) = WORLD.as_ref() else {
            return Ok(());
        };
        check(world, &case)?;
    }
}
