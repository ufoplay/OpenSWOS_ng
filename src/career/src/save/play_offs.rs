//! A career save's play-off sections (docs/PLAN.md M8 #6k1; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`'s and `SaveJson_LoadCareer`'s `world_playoff`, `stage_titles`,
//! `season_winners`, `league_stages`, `promedio`): the career club's own play-off, the stage
//! titles its division decided mid-season, the SEASON WINNERS page's record, the leagues' stage
//! tables and the promedio's history, to and from the save's model, each written only while in
//! use and each loaded over its reset state (upstream's `WorldPlayoff_Reset`,
//! `WorldPlayoff_ResetStageTitles`, `WorldWinners_Reset`, `LeaguePlayoffs_ResetStages`: zero),
//! its lists as far as they reach within their storage.

use openswos_career_save_resource::{
    LeagueStage, Promedio as SavedPromedio, SeasonWinners, StageTitles as SavedTitles, WorldPlayoff,
};

use openswos_competition::league_playoffs::{STAGE_BANKS, StageBanks};
use openswos_competition::rules_library::{
    CLUBS, PROMEDIO_CLUBS, Promedio, PromedioClub, Row, StageBank, WINNERS, Winners, WinnersEntry,
};
use openswos_competition::world_playoff::{
    ContestKind, EARLY_DIVISIONS, EARLY_ROWS, ENTRANTS, EarlyRow, NO_ENTRANT, PlayoffState,
    ROUND_TIES, StageTitles, UnknownKind,
};

/// A contest of the pack's spec's identity a save of none loads (an older save: its stage none,
/// no game rounds before it, none skipped, one part).
const OLDER_SPEC: [u8; 9] = [0, 0, NO_ENTRANT, 0, 0, 0, 0, 0, 0];

/// Whether a contest of kind `kind` is the pack's (`WORLD_PLAYOFF_SPEC`, `WORLD_PLAYOFF_GROUPS`:
/// the save holds its spec, its ties' results and its entrants' global numbers).
fn of_pack(kind: ContestKind) -> bool {
    match kind {
        ContestKind::Spec | ContestKind::Groups => true,
        ContestKind::UpperPlayOut
        | ContestKind::UpperPlayOff
        | ContestKind::GroupTie
        | ContestKind::LowerPlayOff
        | ContestKind::Placement => false,
    }
}

/// An early table's row as the save writes it: team, played, won, drawn, lost, for, against,
/// points.
fn early_row(row: &EarlyRow) -> [u16; 8] {
    [
        row.team,
        row.played,
        row.won,
        row.drawn,
        row.lost,
        row.scored,
        row.conceded,
        row.points,
    ]
}

/// The career club's play-off `state` as the save's `world_playoff`, none while it plays none:
/// its scalars, its entrants' lists, the round under way's ties, the divisions simulated early
/// with their rows; a contest of the pack's also its spec, its ties' results (all of them), the
/// round's ties' indices (all of them) and its entrants' global numbers.
#[must_use]
pub fn play_off(state: &PlayoffState) -> Option<WorldPlayoff> {
    let kind = state.kind?;
    let entrants = &state.entrants[..usize::from(state.count).min(ENTRANTS)];
    let round = &state.round[..usize::from(state.ties).min(ROUND_TIES)];
    let early = &state.early_tables[..usize::from(state.early).min(EARLY_DIVISIONS)];
    let pack = of_pack(kind);
    Some(WorldPlayoff {
        kind: ContestKind::byte(Some(kind)),
        etp: state.penalties,
        rules: state.rules,
        winner: state.winner,
        cup: state.cup,
        ties: state.ties,
        early: state.early,
        final_rules: state.final_rules,
        teams: entrants.iter().map(|entrant| entrant.team).collect(),
        places: entrants.iter().map(|entrant| entrant.priority).collect(),
        points: entrants.iter().map(|entrant| entrant.points).collect(),
        won: entrants.iter().map(|entrant| entrant.won).collect(),
        scored: entrants.iter().map(|entrant| entrant.scored).collect(),
        table_places: entrants.iter().map(|entrant| entrant.place).collect(),
        groups: entrants.iter().map(|entrant| entrant.group).collect(),
        tie_a: round.iter().map(|tie| tie.first).collect(),
        tie_b: round.iter().map(|tie| tie.second).collect(),
        early_divisions: early.iter().map(|table| table.division).collect(),
        early_counts: early.iter().map(|table| table.count).collect(),
        early_rows: early
            .iter()
            .flat_map(|table| {
                table.rows[..usize::from(table.count).min(EARLY_ROWS)]
                    .iter()
                    .map(early_row)
            })
            .collect(),
        spec: pack.then_some([
            state.country,
            state.play_off,
            state.stage,
            state.season,
            state.week,
            state.first_game,
            state.skipped,
            state.part_end,
            state.more,
        ]),
        series_wins: pack.then(|| state.results.iter().map(|tie| tie.series).collect()),
        tie_winners: pack.then(|| state.results.iter().map(|tie| tie.winner).collect()),
        tie_losers: pack.then(|| state.results.iter().map(|tie| tie.loser).collect()),
        round_ties: pack.then(|| state.round.iter().map(|tie| tie.tie).collect()),
        global_numbers: pack.then(|| entrants.iter().map(|entrant| entrant.global).collect()),
    })
}

/// The career club's play-off a save's `world_playoff` `saved` holds, none without one: its
/// entrants as many as its teams (at most [`ENTRANTS`]), the round's ties as many as its first
/// entrants (at most [`ROUND_TIES`]), the divisions simulated early as many as their divisions
/// (at most [`EARLY_DIVISIONS`]), their rows filled in turn while the saved ones last; the counts
/// it writes beside them not read. A contest of the pack's also its spec (an older save's
/// `OLDER_SPEC` without one), its ties' results (none, [`NO_ENTRANT`], where the save holds
/// none), the round's ties' indices and its entrants' global numbers.
///
/// # Errors
///
/// [`UnknownKind`] for a kind of no contest.
pub fn load_play_off(saved: Option<&WorldPlayoff>) -> Result<PlayoffState, UnknownKind> {
    let mut state = PlayoffState::default();
    let Some(saved) = saved else {
        return Ok(state);
    };
    state.kind = ContestKind::of_byte(saved.kind)?;
    state.penalties = saved.etp;
    state.rules = saved.rules;
    state.final_rules = saved.final_rules;
    state.winner = saved.winner;
    state.cup = saved.cup;
    for (entrant, &team) in state.entrants.iter_mut().zip(&saved.teams) {
        entrant.team = team;
        state.count += 1;
    }
    for (entrant, &priority) in state.entrants.iter_mut().zip(&saved.places) {
        entrant.priority = priority;
    }
    for (entrant, &points) in state.entrants.iter_mut().zip(&saved.points) {
        entrant.points = points;
    }
    for (entrant, &won) in state.entrants.iter_mut().zip(&saved.won) {
        entrant.won = won;
    }
    for (entrant, &scored) in state.entrants.iter_mut().zip(&saved.scored) {
        entrant.scored = scored;
    }
    for (entrant, &place) in state.entrants.iter_mut().zip(&saved.table_places) {
        entrant.place = place;
    }
    for (entrant, &group) in state.entrants.iter_mut().zip(&saved.groups) {
        entrant.group = group;
    }
    for (tie, &first) in state.round.iter_mut().zip(&saved.tie_a) {
        tie.first = first;
        state.ties += 1;
    }
    for (tie, &second) in state.round.iter_mut().zip(&saved.tie_b) {
        tie.second = second;
    }
    for (table, &division) in state.early_tables.iter_mut().zip(&saved.early_divisions) {
        table.division = division;
        state.early += 1;
    }
    for (table, &count) in state.early_tables.iter_mut().zip(&saved.early_counts) {
        table.count = count;
    }
    let mut rows = saved.early_rows.iter();
    for table in &mut state.early_tables[..usize::from(state.early)] {
        let wanted = usize::from(table.count).min(EARLY_ROWS);
        for (row, saved) in table.rows[..wanted].iter_mut().zip(rows.by_ref()) {
            let &[team, played, won, drawn, lost, scored, conceded, points] = saved;
            *row = EarlyRow {
                team,
                played,
                won,
                drawn,
                lost,
                scored,
                conceded,
                points,
            };
        }
    }
    if state.kind.is_some_and(of_pack) {
        let [
            country,
            play_off,
            stage,
            season,
            week,
            first_game,
            skipped,
            part_end,
            more,
        ] = saved.spec.unwrap_or(OLDER_SPEC);
        state.country = country;
        state.play_off = play_off;
        state.stage = stage;
        state.season = season;
        state.week = week;
        state.first_game = first_game;
        state.skipped = skipped;
        state.part_end = part_end;
        state.more = more;
        for (tie, &series) in state
            .results
            .iter_mut()
            .zip(saved.series_wins.iter().flatten())
        {
            tie.series = series;
        }
        for tie in &mut state.results {
            tie.winner = NO_ENTRANT;
            tie.loser = NO_ENTRANT;
        }
        for (tie, &winner) in state
            .results
            .iter_mut()
            .zip(saved.tie_winners.iter().flatten())
        {
            tie.winner = winner;
        }
        for (tie, &loser) in state
            .results
            .iter_mut()
            .zip(saved.tie_losers.iter().flatten())
        {
            tie.loser = loser;
        }
        for (tie, &index) in state
            .round
            .iter_mut()
            .zip(saved.round_ties.iter().flatten())
        {
            tie.tie = index;
        }
        let globals = saved.global_numbers.iter().flatten();
        for (entrant, &global) in state.entrants.iter_mut().zip(globals) {
            entrant.global = global;
        }
    }
    Ok(state)
}

/// The stage titles `titles` as the save's `stage_titles`, none while none is decided: each
/// stage's season, whether decided, the champion's and the runner-up's team words and global
/// numbers; the career club's result in it and its play-off + 1.
#[must_use]
pub fn stage_titles(titles: &StageTitles) -> Option<SavedTitles> {
    titles
        .iter()
        .any(|title| title.done != 0)
        .then(|| SavedTitles {
            version: 0,
            stages: titles
                .iter()
                .map(|title| {
                    let [champion, runner_up] = title.teams;
                    let [first, second] = title.globals;
                    [
                        title.season.into(),
                        title.done.into(),
                        champion,
                        runner_up,
                        first,
                        second,
                    ]
                })
                .collect(),
            club_results: titles
                .iter()
                .map(|title| {
                    [
                        u8::from_le_bytes(title.club_result.to_le_bytes()),
                        title.play_off,
                    ]
                })
                .collect(),
        })
}

/// The stage titles a save's `stage_titles` `saved` holds, none decided without one; its season
/// and decided flag as their bytes. Faithful to the original: the result's byte read signed.
#[must_use]
pub fn load_stage_titles(saved: Option<&SavedTitles>) -> StageTitles {
    let mut titles = StageTitles::default();
    let Some(saved) = saved else {
        return titles;
    };
    for (title, &[season, done, champion, runner_up, first, second]) in
        titles.iter_mut().zip(&saved.stages)
    {
        title.season = season.to_le_bytes()[0];
        title.done = done.to_le_bytes()[0];
        title.teams = [champion, runner_up];
        title.globals = [first, second];
    }
    for (title, &[result, play_off]) in titles.iter_mut().zip(&saved.club_results) {
        title.club_result = i8::from_le_bytes([result]);
        title.play_off = play_off;
    }
    titles
}

/// The SEASON WINNERS page's record `winners` as the save's `season_winners`, none before its
/// first season or while it holds no entry: its season, each entry's type, index and team word.
#[must_use]
pub fn season_winners(winners: &Winners) -> Option<SeasonWinners> {
    (winners.season != 0 && winners.count != 0).then(|| SeasonWinners {
        version: 0,
        season: winners.season,
        titles: winners.entries[..usize::from(winners.count).min(WINNERS)]
            .iter()
            .map(|entry| [entry.kind.into(), entry.index.into(), entry.team])
            .collect(),
    })
}

/// The SEASON WINNERS page's record a save's `season_winners` `saved` holds, empty without one:
/// its season, its entries (at most [`WINNERS`]; their type and index as their bytes), not
/// written this season.
#[must_use]
pub fn load_season_winners(saved: Option<&SeasonWinners>) -> Winners {
    let mut winners = Winners::default();
    let Some(saved) = saved else {
        return winners;
    };
    winners.season = saved.season;
    for (entry, &[kind, index, team]) in winners.entries.iter_mut().zip(&saved.titles) {
        *entry = WinnersEntry {
            kind: kind.to_le_bytes()[0],
            index: index.to_le_bytes()[0],
            team,
        };
        winners.count += 1;
    }
    winners
}

/// A stage table's row as the save writes it: team, global number, won, for, against, points.
fn stage_row(row: &Row) -> [u16; 6] {
    [
        row.team,
        row.glob,
        row.won,
        row.goals_for,
        row.goals_against,
        row.points,
    ]
}

/// The row a save's stage table's `row` is.
fn row_of(&[team, glob, won, goals_for, goals_against, points]: &[u16; 6]) -> Row {
    Row {
        team,
        glob,
        won,
        goals_for,
        goals_against,
        points,
    }
}

/// The leagues' stage tables `banks` as the save's `league_stages`, none while no bank is in
/// use: each bank in use, its country, fresh tables, kept division, its tables' clubs and rows,
/// its kept table's rows.
#[must_use]
pub fn league_stages(banks: &StageBanks) -> Option<Vec<LeagueStage>> {
    let stages: Vec<_> = banks
        .banks()
        .iter()
        .filter(|bank| bank.used != 0)
        .map(league_stage)
        .collect();
    (!stages.is_empty()).then_some(stages)
}

/// A bank in use as the save writes it.
fn league_stage(bank: &StageBank) -> LeagueStage {
    LeagueStage {
        country: bank.key,
        fresh: bank.fresh,
        kept_division: bank.kept_division,
        clubs: bank.counts.to_vec(),
        tables: bank
            .tables
            .iter()
            .zip(bank.counts)
            .flat_map(|(table, count)| table[..usize::from(count).min(CLUBS)].iter().map(stage_row))
            .collect(),
        kept: bank.kept[..usize::from(bank.kept_count).min(CLUBS)]
            .iter()
            .map(stage_row)
            .collect(),
    }
}

/// The leagues' stage tables a save's `league_stages` `saved` holds, every bank free without
/// them: a bank in use for each saved one, in turn while banks are free; each table's clubs (at
/// most [`CLUBS`]) cut where the saved rows run out, the kept table's clubs as many as its rows
/// (at most [`CLUBS`]).
#[must_use]
pub fn load_league_stages(saved: Option<&[LeagueStage]>) -> StageBanks {
    let mut banks = StageBanks::default();
    for (index, stage) in saved
        .unwrap_or_default()
        .iter()
        .enumerate()
        .take(STAGE_BANKS)
    {
        let bank = banks.bank_mut(index);
        bank.used = 1;
        bank.key = stage.country;
        bank.fresh = stage.fresh;
        bank.kept_division = stage.kept_division;
        for (count, &clubs) in bank.counts.iter_mut().zip(&stage.clubs) {
            *count = clubs;
        }
        let mut rows = stage.tables.iter();
        for (table, count) in bank.tables.iter_mut().zip(&mut bank.counts) {
            let wanted = usize::from(*count).min(CLUBS);
            *count = 0;
            for (row, saved) in table[..wanted].iter_mut().zip(rows.by_ref()) {
                *row = row_of(saved);
                *count += 1;
            }
        }
        for (row, saved) in bank.kept.iter_mut().zip(&stage.kept) {
            *row = row_of(saved);
            bank.kept_count += 1;
        }
    }
    banks
}

/// The promedio's history `promedio` as the save's `promedio`, none before it is seeded: its
/// clubs' count, each club's global number, then its points and matches of each season before.
#[must_use]
pub fn promedio(promedio: &Promedio) -> Option<SavedPromedio> {
    promedio.init.then(|| SavedPromedio {
        clubs_count: promedio.count,
        clubs: promedio.clubs[..usize::from(promedio.count).min(PROMEDIO_CLUBS)]
            .iter()
            .map(|club| {
                let [two_ago, last] = club.points;
                let [two_ago_played, last_played] = club.matches;
                [
                    club.glob,
                    two_ago,
                    two_ago_played.into(),
                    last,
                    last_played.into(),
                ]
            })
            .collect(),
    })
}

/// The promedio's history a save's `promedio` `saved` holds: seeded, its clubs as many as the
/// saved ones (at most [`PROMEDIO_CLUBS`]; their matches as their bytes), the count it writes
/// beside them not read. Without one, none seeded: the season end seeds the world's again.
#[must_use]
pub fn load_promedio(saved: Option<&SavedPromedio>) -> Promedio {
    let mut promedio = Promedio::default();
    let Some(saved) = saved else {
        return promedio;
    };
    for (club, &[glob, two_ago, two_ago_played, last, last_played]) in
        promedio.clubs.iter_mut().zip(&saved.clubs)
    {
        *club = PromedioClub {
            glob,
            points: [two_ago, last],
            matches: [
                two_ago_played.to_le_bytes()[0],
                last_played.to_le_bytes()[0],
            ],
        };
        promedio.count += 1;
    }
    promedio.init = true;
    promedio
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_competition::world_playoff::{
        EarlyTable, Entrant, RoundTie, StageTitle, TieResult,
    };

    /// A contest of `kind` with three entrants, two ties, a table simulated early; a contest of
    /// the pack's also its spec, its ties' results and indices, its entrants' global numbers.
    fn contest(kind: ContestKind) -> PlayoffState {
        let pack = of_pack(kind);
        let mut state = PlayoffState {
            kind: Some(kind),
            count: 3,
            penalties: 1,
            rules: 0x12,
            final_rules: 0x21,
            cup: 2,
            ties: 2,
            early: 1,
            winner: 0x0405,
            ..PlayoffState::default()
        };
        for (index, entrant) in (1u8..).zip(&mut state.entrants[..3]) {
            *entrant = Entrant {
                team: 0x0400 + u16::from(index),
                priority: index,
                points: 10 * u16::from(index),
                won: u16::from(index),
                scored: 3 * u16::from(index),
                place: index,
                group: 1,
                global: if pack { 100 + u16::from(index) } else { 0 },
            };
        }
        state.round[0] = RoundTie {
            first: 0,
            second: 2,
            tie: 5,
        };
        state.round[1] = RoundTie {
            first: 1,
            second: 0,
            tie: 6,
        };
        state.early_tables[0] = EarlyTable {
            division: 3,
            count: 2,
            ..EarlyTable::default()
        };
        state.early_tables[0].rows[0] = EarlyRow {
            team: 7,
            played: 30,
            won: 20,
            drawn: 5,
            lost: 5,
            scored: 60,
            conceded: 20,
            points: 65,
        };
        state.early_tables[0].rows[1].team = 8;
        if !pack {
            state.round[0].tie = 0;
            state.round[1].tie = 0;
        }
        if pack {
            state.country = 4;
            state.play_off = 1;
            state.stage = 2;
            state.season = 3;
            state.week = 9;
            state.first_game = 1;
            state.part_end = 4;
            state.more = 1;
            state.results.fill(TieResult {
                winner: NO_ENTRANT,
                loser: NO_ENTRANT,
                series: 0,
            });
            state.results[0] = TieResult {
                winner: 2,
                loser: 0,
                series: 1,
            };
        }
        state
    }

    #[test]
    fn a_play_off_is_saved_while_one_is_played_and_loads_back() {
        assert_eq!(play_off(&PlayoffState::default()), None);
        assert_eq!(load_play_off(None), Ok(PlayoffState::default()));
        for kind in [
            ContestKind::GroupTie,
            ContestKind::Spec,
            ContestKind::Groups,
        ] {
            let state = contest(kind);
            let saved = play_off(&state).expect("a contest");
            assert_eq!(saved.teams, [0x0401, 0x0402, 0x0403]);
            assert_eq!(saved.early_rows.len(), 2, "the counted rows");
            assert_eq!(saved.spec.is_some(), of_pack(kind));
            assert_eq!(
                saved.tie_winners.as_ref().map(Vec::len),
                of_pack(kind).then_some(32)
            );
            assert_eq!(load_play_off(Some(&saved)), Ok(state), "{kind:?}");
        }
    }

    #[test]
    fn a_play_off_loads_as_far_as_its_lists_reach() {
        let mut saved = play_off(&contest(ContestKind::Spec)).expect("a contest");
        saved.teams = (0..40).collect();
        saved.tie_a = vec![1; 20];
        saved.early_counts = vec![30];
        saved.spec = None;
        saved.tie_winners = None;
        let loaded = load_play_off(Some(&saved)).expect("a contest");
        assert_eq!(loaded.count, 32, "the entrants' storage");
        assert_eq!(loaded.ties, 16, "the round's storage");
        assert_eq!(loaded.early_tables[0].count, 30, "the count as read");
        assert_eq!(loaded.early_tables[0].rows[1].team, 8, "the rows saved");
        assert_eq!(loaded.early_tables[0].rows[2], EarlyRow::default());
        assert_eq!(loaded.stage, NO_ENTRANT, "an older save's spec");
        assert_eq!(loaded.results[0].winner, NO_ENTRANT, "none saved");
        assert_eq!(loaded.results[0].loser, 0, "the saved");
        saved.kind = 8;
        assert_eq!(load_play_off(Some(&saved)), Err(UnknownKind(8)));
        let mut other = play_off(&contest(ContestKind::Placement)).expect("a contest");
        other.tie_losers = Some(vec![1; 32]);
        let loaded = load_play_off(Some(&other)).expect("a contest");
        assert_eq!(loaded.results[0], TieResult::default(), "not the pack's");
    }

    #[test]
    fn stage_titles_are_saved_once_one_is_decided() {
        let mut titles = StageTitles::default();
        titles[2].season = 3;
        assert_eq!(stage_titles(&titles), None, "none decided");
        assert_eq!(load_stage_titles(None), StageTitles::default());
        titles[1] = StageTitle {
            season: 3,
            done: 1,
            teams: [0x0401, 0xFFFF],
            globals: [7, 8],
            club_result: -1,
            play_off: 2,
        };
        let saved = stage_titles(&titles).expect("one decided");
        assert_eq!(saved.club_results[1], [0xFF, 2]);
        assert_eq!(load_stage_titles(Some(&saved)), titles);
        let mut wide = saved;
        wide.stages[0][0] = 0x0105;
        assert_eq!(load_stage_titles(Some(&wide))[0].season, 5, "its byte");
    }

    #[test]
    fn the_season_winners_are_saved_once_written() {
        let mut winners = Winners {
            season: 2,
            ..Winners::default()
        };
        assert_eq!(season_winners(&winners), None, "no entry");
        winners.count = 2;
        winners.entries[0] = WinnersEntry {
            kind: b'L',
            index: 1,
            team: 0x0401,
        };
        winners.entries[1].kind = 0x83;
        let saved = season_winners(&winners).expect("written");
        assert_eq!(saved.titles, [[u16::from(b'L'), 1, 0x0401], [0x83, 0, 0]]);
        assert_eq!(load_season_winners(Some(&saved)), winners);
        winners.season = 0;
        assert_eq!(season_winners(&winners), None, "no season");
        let mut many = saved;
        many.titles = vec![[0x0141, 0x0102, 9]; 45];
        let loaded = load_season_winners(Some(&many));
        assert_eq!(loaded.count, 40, "the page's storage");
        assert_eq!(loaded.entries[39].kind, 0x41, "its byte");
        assert_eq!(loaded.entries[39].index, 2, "its byte");
        assert_eq!(load_season_winners(None), Winners::default());
    }

    #[test]
    fn the_stage_tables_saved_are_the_banks_in_use() {
        let mut banks = StageBanks::default();
        assert_eq!(league_stages(&banks), None);
        let bank = banks.bank_mut(0);
        bank.used = 1;
        bank.key = 4;
        bank.fresh = 0b11;
        bank.counts = [2, 1, 0, 0];
        bank.tables[0][0].team = 1;
        bank.tables[0][1].team = 2;
        bank.tables[1][0].points = 9;
        bank.kept_division = 1;
        bank.kept_count = 1;
        bank.kept[0].glob = 5;
        let saved = league_stages(&banks).expect("one in use");
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].tables.len(), 3);
        assert_eq!(load_league_stages(Some(&saved)), banks);
        let mut short = saved;
        short[0].clubs = vec![40, 3];
        short[0].tables.pop();
        let loaded = load_league_stages(Some(&short));
        assert_eq!(
            loaded.banks()[0].counts,
            [2, 0, 0, 0],
            "cut where the rows run out"
        );
        let many = vec![short[0].clone(); 30];
        let loaded = load_league_stages(Some(&many));
        assert!(
            loaded.banks().iter().all(|bank| bank.used == 1),
            "every bank"
        );
        assert_eq!(load_league_stages(None), StageBanks::default());
    }

    #[test]
    fn the_promedio_is_saved_once_seeded() {
        let mut history = Promedio {
            count: 1,
            ..Promedio::default()
        };
        assert_eq!(promedio(&history), None, "not seeded");
        history.init = true;
        history.clubs[0] = PromedioClub {
            glob: 7,
            points: [50, 60],
            matches: [38, 19],
        };
        let saved = promedio(&history).expect("seeded");
        assert_eq!(saved.clubs, [[7, 50, 38, 60, 19]]);
        assert_eq!(load_promedio(Some(&saved)), history);
        let mut wide = saved;
        wide.clubs_count = 9;
        wide.clubs = vec![[1, 2, 0x0103, 4, 5]; 50];
        let loaded = load_promedio(Some(&wide));
        assert_eq!(
            loaded.count, 48,
            "the history's storage, not the count saved"
        );
        assert_eq!(loaded.clubs[47].matches, [3, 5], "their bytes");
        assert_eq!(
            load_promedio(None),
            Promedio::default(),
            "the world's again"
        );
    }
}
