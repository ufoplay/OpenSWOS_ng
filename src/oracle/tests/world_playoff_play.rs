//! The contest's play's hooks (docs/PLAN.md M8 #6i6a: `PlayoffState::level_winner`,
//! `tie_decided`, `round_name_index`, `round_name`, `round_size`, `first_round`,
//! `arrange_next_round`; the calendar's `change_later`) against upstream's src/world_playoff.c
//! (`WorldPlayoff_LevelWinner`, `…TieDecided`, `…RoundStringIndex`, `…RoundName`,
//! `…RoundSize`, `…ArrangeNextRound`, the static `first_round`): World 2026-27's play-offs of a
//! spec played round by round from random entrants and results, and the fixed tiers', the
//! placement's and the groups' contests of random states; after each hook the state, the
//! competition, the round's places, the stage titles, the kept knockout and the calendar
//! compared.

use openswos_career_save_resource::CareerScalars;
use openswos_common::BugFixes;
use openswos_competitions_json_resource::SymbolId;
use openswos_core::career::calendar::change_later;
use openswos_core::career::state::{CareerState, Contests, Markets, SeasonTotals, Teams};
use openswos_core::competition::cup::TieSide;
use openswos_core::competition::league_playoffs::PlayoffRules;
use openswos_core::competition::rules_library::spec_at;
use openswos_core::competition::running::RunningCompetition;
use openswos_core::competition::world_playoff::{
    ContestKind, Entrant, NO_ENTRANT, PlayOff, PlayoffState, StageKnockout, StageTitles,
    TitleDecided, games,
};
use openswos_core::sim::CAREER_RECORD_LEN;
use openswos_oracle::Oracle;
use openswos_oracle::season_end::SeasonTables;
use openswos_oracle::world_playoff::{ENTRANTS, TitleAfter};
use openswos_oracle::world_playoff_hooks::{PlayAfter, PlayOp, PlaySetup, PlayState, ROUND_TIES};
use openswos_world_rules_resource::{
    ContestNames, FixedTiers, PlayOffTexts, PlayoffContests, PlayoffLeague, SecondTeam,
};
use proptest::collection::vec;
use proptest::prelude::*;

/// World 2026-27's competition ids: the knockout's, the groups' (`COMPID_worldPlayoff`,
/// `COMPID_worldGroups`).
const KNOCKOUT: u8 = 200;

/// See [`KNOCKOUT`].
const GROUPS: u8 = 248;

/// The competition ids a hook is asked of: the knockout's, the groups', another's.
const IDS: [u8; 3] = [KNOCKOUT, GROUPS, 7];

/// The upper tier's play-off's first round's name (upstream's `s_prelim`).
const PRELIMINARY: &str = "PRELIMINARY ROUND";

/// The contest's calendar slot; the others'.
const SLOT: u8 = 4;

/// A byte of the tables' meaning none.
const NONE_BYTE: u8 = 0xFF;

/// A calendar entry's header and a match's bytes.
const HEADER: usize = 10;

/// See [`HEADER`].
const MATCH: usize = 12;

/// The rounds a walk plays at most.
const MOST_ROUNDS: usize = 14;

/// The lower tier's entrants and its play-off's rounds and first places.
const LOWER_ENTRANTS: u8 = 28;

/// See [`LOWER_ENTRANTS`].
const LOWER_ROUNDS: i16 = 6;

/// See [`LOWER_ENTRANTS`]: a bracket of 64 (`c_playoff`'s record).
const LOWER_PLACES: i16 = 32;

/// The upper tier's entrants and its play-off's rounds.
const UPPER_ENTRANTS: u8 = 8;

/// See [`UPPER_ENTRANTS`].
const UPPER_ROUNDS: i16 = 3;

/// An entrant of the lower tier out (`prio` 0xFE).
const OUT: u8 = 0xFE;

/// League `index`'s play-off rules as World 2026-27's tables state them: its names, the play-offs
/// their ends build and their game rounds' names among them.
fn playoff_league(tables: &SeasonTables, index: usize) -> PlayoffLeague {
    let league = &tables.playoffs[index];
    let some = |byte: u8| (byte != NONE_BYTE).then_some(byte);
    PlayoffLeague {
        country: league.country,
        divisions: league.divisions,
        promoted: league.promoted.clone(),
        relegated: league.relegated.clone(),
        fixed_tiers: (league.italy != 0).then_some(FixedTiers {
            upper: league.serie_b,
            lower_first: league.group_first,
            lower_groups: league.groups,
        }),
        spec: league.spec.clone(),
        second_teams: league
            .seconds
            .iter()
            .map(|&[ordinal, first]| SecondTeam {
                ordinal,
                first: some(first),
            })
            .collect(),
        second_top: some(league.second_top),
        second_play_offs: league.second_flags & 1 != 0,
        second_leave_lowest: league.second_flags & 2 != 0,
        play_offs: league
            .names
            .iter()
            .enumerate()
            .map(|(at, (name, short))| PlayOffTexts {
                name: name.clone(),
                short: short.clone(),
                // Faithful to the original: the pack's number + 1, 0 none.
                then: league.then.get(at).and_then(|&then| then.checked_sub(1)),
                rounds: league
                    .rounds
                    .get(at)
                    .map_or_else(Vec::new, |rounds| rounds.iter().map(|&n| some(n)).collect()),
                record: None,
            })
            .collect(),
        combined: None,
        winners: Vec::new(),
        promedio: Vec::new(),
    }
}

/// The world's contests' ids and names (World 2026-27's).
fn contests() -> PlayoffContests {
    let names = || ContestNames {
        name: "PLAY-OFF".to_owned(),
        short: "PLAY-OFF".to_owned(),
    };
    PlayoffContests {
        knockout_id: KNOCKOUT,
        groups_id: GROUPS,
        groups_template: SymbolId("_euroCup".to_owned()),
        default_names: names(),
        group_play_out: names(),
        group_placement: names(),
        upper_play_out: names(),
        upper_play_off: names(),
        lower_play_off: names(),
        preliminary_round: PRELIMINARY.to_owned(),
    }
}

/// Everything a hook reads and writes on our side.
#[derive(Debug, Clone)]
struct World {
    state: PlayoffState,
    competition: RunningCompetition,
    pairs: i32,
    titles: StageTitles,
    pending: Option<StageKnockout>,
    career: CareerState,
    club: u16,
    copy_id: u8,
}

/// A career whose calendar is `entries` (each its slot, its phase's flag, its matches, its
/// round and round's name), the current one at `current` (of them).
fn calendar(entries: &[(u8, u8, u8, u8)], current: usize) -> CareerState {
    let mut cache = Vec::new();
    let mut offset = 0;
    for (index, &(slot, phase, matches, round)) in entries.iter().enumerate() {
        if index == current {
            offset = cache.len();
        }
        let stride = HEADER + MATCH * usize::from(matches);
        let mut entry = vec![0; stride];
        entry[0] = slot;
        entry[1] = u8::try_from(index).expect("a few");
        entry[2..4].copy_from_slice(&u16::try_from(stride).expect("bytes").to_le_bytes());
        entry[4] = phase;
        entry[5] = matches;
        entry[6] = matches;
        entry[7] = round;
        entry[8] = 0;
        entry[9] = round.wrapping_add(3);
        cache.extend(entry);
    }
    CareerState {
        scalars: CareerScalars {
            team_selection_key_cache: cache,
            team_selection_key_cache_count: u16::try_from(entries.len()).expect("a few"),
            team_selection_key_cache_index: u16::try_from(current).expect("a few"),
            team_selection_key_cache_offset: u16::try_from(offset).expect("bytes"),
            ..CareerScalars::default()
        },
        club: Box::new([0; CAREER_RECORD_LEN]),
        season: SeasonTotals::default(),
        markets: Markets::default(),
        teams: Teams::default(),
        contests: Contests::default(),
        seasons: Vec::new().into(),
        world: Default::default(),
    }
}

/// Our state as upstream's.
fn play_state(state: &PlayoffState) -> PlayState {
    let entrants = |field: fn(&Entrant) -> u16| state.entrants.map(|entrant| field(&entrant));
    let bytes = |field: fn(&Entrant) -> u8| state.entrants.map(|entrant| field(&entrant));
    let mut round = [[0u8; 3]; ROUND_TIES];
    for (slot, tie) in round.iter_mut().zip(&state.round) {
        *slot = [tie.first, tie.second, tie.tie];
    }
    PlayState {
        kind: ContestKind::byte(state.kind),
        count: state.count,
        penalties: state.penalties,
        rules: state.rules,
        final_rules: state.final_rules,
        teams: entrants(|entrant| entrant.team),
        priorities: bytes(|entrant| entrant.priority),
        points: entrants(|entrant| entrant.points),
        won: entrants(|entrant| entrant.won),
        scored: entrants(|entrant| entrant.scored),
        places: bytes(|entrant| entrant.place),
        groups: bytes(|entrant| entrant.group),
        cup: state.cup,
        ties: state.ties,
        round,
        winner: state.winner,
        country: state.country,
        play_off: state.play_off,
        stage: state.stage,
        season: state.season,
        week: state.week,
        winners: state.results.map(|result| result.winner),
        losers: state.results.map(|result| result.loser),
        globals: entrants(|entrant| entrant.global),
        first_game: state.first_game,
        skipped: state.skipped,
        part_end: state.part_end,
        more: state.more,
        series: state.results.map(|result| result.series),
    }
}

/// Our stage titles as upstream's.
fn titles(titles: &StageTitles) -> [TitleAfter; 3] {
    titles.map(|title| {
        (
            title.season,
            title.done,
            title.teams,
            title.globals,
            title.club_result,
            title.play_off,
        )
    })
}

/// Our kept knockout as upstream's `on` and play-off.
fn kept(pending: Option<&StageKnockout>) -> Option<(u8, u8)> {
    pending.map(|pending| (u8::from(pending.due), pending.play_off))
}

/// The setup of upstream's call over `world`.
fn setup(world: &World) -> PlaySetup {
    let scalars = &world.career.scalars;
    PlaySetup {
        state: play_state(&world.state),
        image: Box::new(*world.competition.image()),
        copy_id: world.copy_id,
        club: world.club,
        kept: kept(world.pending.as_ref()),
        titles: titles(&world.titles),
        pairs: world.pairs,
        cache: scalars.team_selection_key_cache.clone(),
        cache_position: (
            scalars.team_selection_key_cache_count,
            scalars.team_selection_key_cache_index,
            scalars.team_selection_key_cache_offset,
        ),
    }
}

/// `op` on our side over `world`: its return and the name it answered; none where our calendar
/// cannot follow (a walk past its bytes, upstream reading the memory past them) or the rules
/// library refuses the spec.
fn ours(
    world: &mut World,
    rules: Option<&PlayoffRules>,
    op: PlayOp,
) -> Option<(i32, Option<Vec<u8>>)> {
    let contests = contests();
    let play_off = PlayOff::of(&contests, rules, &world.state).ok()?;
    let World {
        state,
        competition,
        pairs,
        titles,
        pending,
        career,
        club,
        copy_id,
    } = world;
    let mut title = TitleDecided {
        club: *club,
        titles,
        pending: pending.as_mut(),
    };
    Some(match op {
        PlayOp::LevelWinner(team1, team2) => (
            match state.level_winner(competition, &play_off, (team1, team2)) {
                None => 0,
                Some(TieSide::First) => 1,
                Some(TieSide::Second) => 2,
            },
            None,
        ),
        PlayOp::TieDecided(team1, team2, second_won) => {
            state.tie_decided(
                (&*competition, *copy_id),
                &play_off,
                &mut title,
                (team1, team2, second_won),
            );
            (0, None)
        }
        PlayOp::RoundStringIndex(comp_id, round) => (
            state
                .round_name_index(&play_off, comp_id, round)
                .map_or(-1, i32::from),
            None,
        ),
        PlayOp::RoundName(round, rounds) => {
            match state.round_name(competition, &play_off, (round, rounds)) {
                None => (0, None),
                Some(name) => (1, Some(name.as_bytes().to_vec())),
            }
        }
        PlayOp::RoundSize => {
            state.round_size(competition, &play_off, *pairs);
            (0, None)
        }
        PlayOp::FirstRound => {
            state.first_round(competition, &play_off, pairs);
            (0, None)
        }
        PlayOp::ArrangeNextRound => {
            let changed = state.arrange_next_round(
                competition,
                &play_off,
                &mut title,
                pairs,
                BugFixes::UPSTREAM_RIGS,
            );
            change_later(career, &changed).ok()?;
            (0, None)
        }
    })
}

/// `op` on both sides over `world`, ours kept: alike, or the case left where ours cannot
/// follow (`Ok(false)`).
fn step(
    oracle: &mut Oracle,
    world: &mut World,
    rules: Option<&PlayoffRules>,
    op: PlayOp,
) -> Result<bool, TestCaseError> {
    let theirs = oracle.world_playoff_play(&setup(world), op);
    let Some((result, name)) = ours(world, rules, op) else {
        return Ok(false);
    };
    let ours = PlayAfter {
        result,
        name,
        state: play_state(&world.state),
        image: Box::new(*world.competition.image()),
        pairs: world.pairs,
        titles: titles(&world.titles),
        pending: kept(world.pending.as_ref()).unwrap_or_default(),
        cache: world.career.scalars.team_selection_key_cache.clone(),
    };
    prop_assert_eq!(&ours.state, &theirs.state, "{:?}", op);
    prop_assert_eq!(ours, theirs, "{:?}", op);
    Ok(true)
}

/// What a walk draws: each real tie's winner (the second or not) in turn, or the better placed
/// always (a best of three won 2-0: its third game skipped); the round names and level ties
/// asked (a competition id's pick, a round, a count of rounds, a swap).
#[derive(Debug, Clone)]
struct Draws {
    picks: Vec<bool>,
    favourites: bool,
    asks: Vec<(usize, u16, u16, bool)>,
}

fn draws() -> impl Strategy<Value = Draws> {
    (
        vec(any::<bool>(), 64..=96),
        prop::bool::weighted(0.4),
        vec(
            (0..IDS.len(), 0..14u16, 0..8u16, any::<bool>()),
            MOST_ROUNDS..=MOST_ROUNDS,
        ),
    )
        .prop_map(|(picks, favourites, asks)| Draws {
            picks,
            favourites,
            asks,
        })
}

/// The walk's play: from the first round on, each round sized, its questions asked, its real
/// ties decided by `draws` (a tie of the last round decided as the engine reports it), its byes
/// through, the next arranged; till the contest ends.
fn walk(
    oracle: &mut Oracle,
    world: &mut World,
    rules: Option<&PlayoffRules>,
    draws: &Draws,
) -> Result<(), TestCaseError> {
    let mut picks = draws.picks.iter().cycle();
    if !step(oracle, world, rules, PlayOp::FirstRound)? {
        return Ok(());
    }
    for &(id, round, rounds, swap) in &draws.asks {
        if !step(oracle, world, rules, PlayOp::RoundSize)? {
            return Ok(());
        }
        let competition = &world.competition;
        let (current, all) = (competition.current_round_index(), competition.num_rounds());
        let asked_rounds = if rounds == 0 {
            all.cast_unsigned()
        } else {
            rounds
        };
        let mut questions = vec![
            PlayOp::RoundStringIndex(IDS[id], round),
            PlayOp::RoundName(round % asked_rounds.max(1), asked_rounds),
        ];
        let places = usize::try_from(competition.match_pairs_per_round()).unwrap_or(0);
        let real = usize::try_from(competition.total_matches_in_round()).unwrap_or(0);
        let entrants = world.state.entrants;
        let team = |entrant: u8| {
            entrants
                .get(usize::from(entrant))
                .map_or(0, |entrant| entrant.team)
        };
        let priority = |entrant: u8| {
            entrants
                .get(usize::from(entrant))
                .map_or(0, |entrant| entrant.priority)
        };
        let ties: Vec<(u8, u8)> = (0..places.min(32))
            .map(|place| {
                (
                    competition.grid_pairing(2 * place),
                    competition.grid_pairing(2 * place + 1),
                )
            })
            .collect();
        if let Some(&(first, second)) = ties.first() {
            let (team1, team2) = (team(first), team(second));
            questions.push(if swap {
                PlayOp::LevelWinner(team2, team1)
            } else {
                PlayOp::LevelWinner(team1, team2)
            });
        }
        for question in questions {
            if !step(oracle, world, rules, question)? {
                return Ok(());
            }
        }
        // The round played: each real tie's winner gathered first, the byes' clubs after.
        let winners: Vec<(u8, u8, bool)> = ties
            .iter()
            .enumerate()
            .map(|(place, &(first, second))| {
                let second_won = place < real
                    && if draws.favourites {
                        priority(second) < priority(first)
                    } else {
                        *picks.next().expect("cycled")
                    };
                (first, second, second_won)
            })
            .collect();
        for (place, &(first, second, second_won)) in winners.iter().enumerate() {
            world
                .competition
                .set_grid_pairing(place, if second_won { second } else { first });
        }
        if i32::from(current) + 1 == i32::from(all) {
            for &(first, second, second_won) in winners.iter().take(real) {
                let decided = PlayOp::TieDecided(team(first), team(second), second_won);
                if !step(oracle, world, rules, decided)? {
                    return Ok(());
                }
            }
        }
        if !step(oracle, world, rules, PlayOp::ArrangeNextRound)? {
            return Ok(());
        }
        let competition = &mut world.competition;
        if competition.competition_finished() != 0
            || competition.current_round_index() + 1 >= competition.num_rounds()
            || world.state.more != 0
        {
            return Ok(());
        }
        competition.set_current_round_index(current + 1);
        competition.set_match_pairs_per_round(competition.match_pairs_per_round() >> 1);
    }
    Ok(())
}

/// A competition of the contest under way: its id, its rounds, its teams `teams` (the
/// entrants' words, big-endian).
fn running(id: u8, rounds: i16, teams: &[u16]) -> RunningCompetition {
    let mut competition = RunningCompetition::default();
    competition.set_comp_id(id);
    competition.set_comp_slot(SLOT);
    competition.set_num_rounds(rounds);
    for (index, &team) in teams.iter().enumerate() {
        competition.set_cup_team(index, team.to_be_bytes());
    }
    competition
}

/// Entrants of the test's: entrant `n` of `country`'s team `n + first` (`first` drawn), each
/// with its drawn figures (priority, points, wins, goals, place, group).
fn entrants(
    country: u8,
    first: u8,
    figures: &[(u8, u16, u16, u16, u8, u8)],
) -> [Entrant; ENTRANTS] {
    let mut entrants = [Entrant::default(); ENTRANTS];
    for (index, (entrant, &(priority, points, won, scored, place, group))) in
        entrants.iter_mut().zip(figures).enumerate()
    {
        let ordinal = first.wrapping_add(u8::try_from(index).expect("32"));
        *entrant = Entrant {
            team: u16::from_be_bytes([country, ordinal]),
            priority,
            points,
            won,
            scored,
            place,
            group,
            global: 300 + u16::try_from(index).expect("32"),
        };
    }
    entrants
}

/// A case's shared draws: the entrants' figures, the first ordinal, the season and stage, the
/// kept knockout, the calendar (its entries and the current one), the club's pick, the
/// tournament's copy's id, `s_pairs` at the start.
#[derive(Debug, Clone)]
struct Common {
    figures: Vec<(u8, u16, u16, u16, u8, u8)>,
    first: u8,
    season: u8,
    stage: u8,
    kept: Option<(bool, u8)>,
    entries: Vec<(bool, u8, u8, u8)>,
    current: usize,
    club: usize,
    copy_id: usize,
    pairs: i32,
}

fn common(priorities: u8) -> impl Strategy<Value = Common> {
    (
        vec(
            (0..priorities, 0..90u16, 0..30u16, 0..60u16, 0..12u8, 0..3u8),
            32..=32,
        ),
        any::<u8>(),
        any::<u8>(),
        prop_oneof![3 => 0..3u8, 1 => Just(0xFF)],
        proptest::option::of((any::<bool>(), 0..6u8)),
        vec((any::<bool>(), 0..2u8, 0..3u8, any::<u8>()), 0..24),
        any::<usize>(),
        any::<usize>(),
        0..IDS.len(),
        prop_oneof![1 => Just(0), 1 => 0..40i32],
    )
        .prop_map(
            |(figures, first, season, stage, kept, entries, current, club, copy_id, pairs)| {
                Common {
                    figures,
                    first,
                    season,
                    stage,
                    kept,
                    entries,
                    current,
                    club,
                    copy_id,
                    pairs,
                }
            },
        )
}

/// The world of `common` around `state` (its entrants the drawn ones) and `competition`.
fn world_of(common: &Common, mut state: PlayoffState, competition: RunningCompetition) -> World {
    state.entrants = entrants(state.country, common.first, &common.figures);
    state.season = common.season;
    state.stage = common.stage;
    let entries: Vec<(u8, u8, u8, u8)> = common
        .entries
        .iter()
        .map(|&(ours, phase, matches, round)| {
            (if ours { SLOT } else { round % 4 }, phase, matches, round)
        })
        .collect();
    let current = if entries.is_empty() {
        0
    } else {
        common.current % entries.len()
    };
    let club = state
        .entrant(u8::try_from(common.club % ENTRANTS).expect("32"))
        .map_or(0, |entrant| entrant.team);
    World {
        state,
        competition,
        pairs: common.pairs,
        titles: StageTitles::default(),
        pending: common.kept.map(|(due, play_off)| StageKnockout {
            due,
            country: 0,
            division: 0,
            play_off,
            week: 0,
            table: Vec::new(),
        }),
        career: calendar(&entries, current),
        club,
        copy_id: IDS[common.copy_id],
    }
}

/// A play-off of a spec: its pick among World 2026-27's (now and then among those with a best of
/// three), now and then a play-off past its league's instead; the part's end (none mostly).
#[derive(Debug, Clone)]
struct SpecCase {
    pick: usize,
    series: bool,
    past: Option<u8>,
    part_end: u8,
}

fn spec_case() -> impl Strategy<Value = SpecCase> {
    (
        any::<usize>(),
        prop::bool::weighted(0.3),
        prop_oneof![12 => Just(None), 1 => any::<u8>().prop_map(Some)],
        // 5: the MLS's best of three laid out in its places exactly, no fillers (whose first
        // tie's first club upstream takes for its winner), so a sweep's third game is skipped.
        prop_oneof![3 => Just(0u8), 1 => 1..8u8, 1 => Just(5u8)],
    )
        .prop_map(|(pick, series, past, part_end)| SpecCase {
            pick,
            series,
            past,
            part_end,
        })
}

/// Whether `spec` has a best of three (more game rounds than rounds).
fn has_series(spec: &[u8]) -> bool {
    let rounds = usize::from(spec.get(2).copied().unwrap_or(0));
    games(spec).is_some_and(|games| games.len() > rounds)
}

/// `case`'s play-off played on both sides.
fn spec_alike(case: &SpecCase, common: &Common, draws: &Draws) -> Result<(), TestCaseError> {
    let mut oracle = Oracle::lock();
    let tables = oracle.world_2627_season_tables();
    let leagues: Vec<PlayoffRules> = (0..tables.playoffs.len())
        .filter(|&index| tables.playoffs[index].spec.is_some())
        .map(|index| PlayoffRules::of(playoff_league(&tables, index), 0))
        .collect();
    // Every play-off of a spec: its league and number.
    let play_offs: Vec<(usize, u8)> = leagues
        .iter()
        .enumerate()
        .flat_map(|(league, rules)| {
            let count = u8::try_from(rules.data().play_offs.len()).unwrap_or(u8::MAX);
            (0..count.max(1)).filter_map(move |play_off| {
                let spec = spec_at(rules.league(), i32::from(play_off)).ok()??;
                (!case.series || has_series(spec)).then_some((league, play_off))
            })
        })
        .collect();
    let Some(&(league, play_off)) = play_offs.get(case.pick % play_offs.len().max(1)) else {
        return Ok(());
    };
    let rules = &leagues[league];
    let country = rules.country().0;
    let play_off = case.past.unwrap_or(play_off);
    let Ok(Some(spec)) = spec_at(rules.league(), i32::from(play_off)) else {
        return Ok(());
    };
    let Some(games) = games(spec) else {
        return Ok(());
    };
    let count = spec[1];
    let state = PlayoffState {
        kind: Some(ContestKind::Spec),
        count,
        country,
        play_off,
        part_end: case.part_end,
        ..PlayoffState::default()
    };
    let mut world = world_of(common, state, RunningCompetition::default());
    let state = &mut world.state;
    for result in &mut state.results {
        result.winner = NO_ENTRANT;
        result.loser = NO_ENTRANT;
    }
    if draws.favourites {
        // Seeded: the better placed wins every series 2-0.
        for (index, entrant) in state.entrants.iter_mut().enumerate() {
            entrant.priority = u8::try_from(index).expect("32");
        }
    }
    // The contest's first game round with a match, as its build finds it.
    let all = u8::try_from(games.len()).expect("12");
    let mut first = 0;
    loop {
        match state.build_game(spec, first, None) {
            Some(0) if first + 1 < all => first += 1,
            Some(real) if real > 0 => break,
            _ => return Ok(()),
        }
    }
    state.first_game = first;
    let rounds = i16::from(state.part_end_of(all)) - i16::from(first);
    if rounds < 1 {
        return Ok(());
    }
    let teams: Vec<u16> = state.entrants[..usize::from(count).min(ENTRANTS)]
        .iter()
        .map(|entrant| entrant.team)
        .collect();
    world.competition = running(KNOCKOUT, rounds, &teams);
    walk(&mut oracle, &mut world, Some(rules), draws)
}

/// A contest of the fixed tiers or the groups: its kind, its count and its rules' bytes.
#[derive(Debug, Clone)]
struct FixedCase {
    kind: Option<ContestKind>,
    count: u8,
    penalties: u8,
    final_rules: u8,
    cup: u8,
    out: Vec<u8>,
    grid: Vec<u8>,
}

fn fixed_case() -> impl Strategy<Value = FixedCase> {
    (
        prop_oneof![
            4 => Just(Some(ContestKind::LowerPlayOff)),
            4 => Just(Some(ContestKind::UpperPlayOff)),
            2 => Just(Some(ContestKind::Placement)),
            2 => Just(Some(ContestKind::Groups)),
            1 => Just(Some(ContestKind::UpperPlayOut)),
            1 => Just(Some(ContestKind::GroupTie)),
            1 => Just(None),
        ],
        prop_oneof![3 => Just(0u8), 1 => 2..=32u8],
        0..2u8,
        prop_oneof![Just(0u8), Just(0x80u8), any::<u8>()],
        21..=24u8,
        vec(18..28u8, 0..3),
        vec(0..10u8, 8..=8),
    )
        .prop_map(
            |(kind, count, penalties, final_rules, cup, out, grid)| FixedCase {
                kind,
                count,
                penalties,
                final_rules,
                cup,
                out,
                grid,
            },
        )
}

/// `case`'s contest played on both sides.
fn fixed_alike(case: &FixedCase, common: &Common, draws: &Draws) -> Result<(), TestCaseError> {
    let mut oracle = Oracle::lock();
    let (count, rounds, places) = match case.kind {
        Some(ContestKind::LowerPlayOff) => (LOWER_ENTRANTS, LOWER_ROUNDS, LOWER_PLACES),
        Some(ContestKind::UpperPlayOff) => (UPPER_ENTRANTS, UPPER_ROUNDS, 4),
        Some(ContestKind::Placement) => (4, 2, 1),
        Some(ContestKind::Groups | ContestKind::UpperPlayOut | ContestKind::GroupTie) | None => {
            (8, 2, 2)
        }
        Some(ContestKind::Spec) => unreachable!("the spec's walk"),
    };
    let count = if case.count == 0 { count } else { case.count };
    let state = PlayoffState {
        kind: case.kind,
        count,
        penalties: case.penalties,
        final_rules: case.final_rules,
        cup: case.cup,
        ..PlayoffState::default()
    };
    let mut world = world_of(common, state, RunningCompetition::default());
    for &out in &case.out {
        world.state.entrants[usize::from(out)].priority = OUT;
    }
    let teams: Vec<u16> = world
        .state
        .entrants
        .iter()
        .map(|entrant| entrant.team)
        .collect();
    let id = if case.kind == Some(ContestKind::Groups) {
        GROUPS
    } else {
        KNOCKOUT
    };
    world.competition = running(id, rounds, &teams);
    world.competition.set_match_pairs_per_round(places);
    // The first round's grid as its build lays it out: the upper tier's 5th v 8th, 6th v 7th,
    // the 3rd's and 4th's byes; else drawn.
    let grid: Vec<u8> = if case.kind == Some(ContestKind::UpperPlayOff) && case.grid[0] < 8 {
        vec![0, 1, 2, 3, 4, 4, 6, 6]
    } else {
        case.grid.clone()
    };
    for (at, &place) in grid.iter().enumerate() {
        world.competition.set_grid_pairing(at, place);
    }
    world.competition.set_total_matches_in_round(2);
    walk(&mut oracle, &mut world, None, draws)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    #[test]
    fn a_play_off_of_a_spec_plays_as_upstream_s(
        case in spec_case(),
        common in common(16),
        draws in draws(),
    ) {
        spec_alike(&case, &common, &draws)?;
    }

    #[test]
    fn the_fixed_tiers_and_the_groups_contests_play_as_upstream_s(
        case in fixed_case(),
        common in common(32),
        draws in draws(),
    ) {
        fixed_alike(&case, &common, &draws)?;
    }
}
