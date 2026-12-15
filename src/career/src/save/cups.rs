//! A career save's cups' sections (docs/PLAN.md M8 #6k2; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`'s and `SaveJson_LoadCareer`'s `world_cups`, `world_cupd`,
//! `world_supercup`, `cup_record`, `euro_title_holders`, `ic2026`): the world's seasons and its
//! national cups' state, its level's cup, its Super Cups, the cups' summary, the European title
//! holders and the world's first season's cup, to and from the save's model. Each is loaded over
//! its reset state (upstream's `WorldCups_Reset`, `CupD_Reset`, `SuperCup_Reset`,
//! `CupRecord_Reset`, `Ic2026_Reset`: zero), its lists as far as they reach within their
//! storage; a byte of no code of its field refused.

use openswos_career_save_resource::{
    CupMatch, CupRecord, EuroTitleHolders, Ic2026, WorldCupD, WorldCups, WorldSuperCup,
};

use super::{LoadError, flag};
use crate::cup_record::{
    CONTI_MATCHES, CupSummary, EURO_MATCHES, SummaryMatch, SummaryRow, TABLE_ROWS,
};
use openswos_competition::first_season_cup::FirstSeasonCupState;
use openswos_competition::level_cup::{LevelCupState, Side, TIES};
use openswos_competition::national_cups::{CupsState, SLOTS};
use openswos_competition::rules_library::PRELIMINARY_TIES;
use openswos_competition::super_cup::{
    KeptClubs, MAX as SUPER_CUPS, NONE, NationalRound, SuperCupState, TABLE, TieKind, UefaRound,
};
use openswos_competition::uefa_coef::Holders;

/// A country's first team file's slots: the places' list keeps them whatever their places
/// (upstream's trailing zeros dropped down to `256`).
const FILE_SLOTS: usize = SLOTS / 2;

/// A level cup's tie's result codes (`res`): its first side's, its second's (0 not decided).
const FIRST_WON: u8 = 1;

/// See [`FIRST_WON`].
const SECOND_WON: u8 = 2;

/// The world's seasons and its national cups' state `cups` as the save's `world_cups`: the
/// places' list without its trailing zeros past the first file's slots.
#[must_use]
pub fn cups(cups: &CupsState) -> WorldCups {
    let mut last = cups.places.len().min(SLOTS);
    while last > FILE_SLOTS && cups.places[last - 1] == 0 {
        last -= 1;
    }
    WorldCups {
        seasons: cups.seasons,
        league_cup_winner: cups.league_cup_winner,
        league_cup_season: cups.league_cup_season,
        places_season: cups.places_season,
        places_country: cups.places_country,
        places: cups.places[..last].to_vec(),
    }
}

/// The world's seasons and its national cups' state a save's `world_cups` `saved` holds, a new
/// career's without one (its first season): the places as many as saved (at most [`SLOTS`]).
#[must_use]
pub fn load_cups(saved: Option<&WorldCups>) -> CupsState {
    let mut cups = CupsState::new();
    let Some(saved) = saved else {
        return cups;
    };
    cups.seasons = saved.seasons;
    cups.league_cup_winner = saved.league_cup_winner;
    cups.league_cup_season = saved.league_cup_season;
    cups.places_season = saved.places_season;
    cups.places_country = saved.places_country;
    for (place, &saved) in cups.places.iter_mut().take(SLOTS).zip(&saved.places) {
        *place = saved;
    }
    cups
}

/// A side's index as a byte (0 the first, 1 the second).
fn side_byte(side: Side) -> u8 {
    match side {
        Side::First => 0,
        Side::Second => 1,
    }
}

/// The level's cup `cup` as the save's `world_cupd`: every tie's result and host, every drawn
/// round's side.
#[must_use]
pub fn level_cup(cup: &LevelCupState) -> WorldCupD {
    let [week1, week2] = cup.weeks;
    let [team_a, team_b] = cup.teams;
    WorldCupD {
        season: cup.season,
        round: cup.round,
        drawn: cup.drawn,
        drawn_ties: cup.drawn_ties,
        results: cup
            .results
            .iter()
            .map(|result| match result {
                None => 0,
                Some(Side::First) => FIRST_WON,
                Some(Side::Second) => SECOND_WON,
            })
            .collect(),
        hosts: cup.hosts.iter().copied().map(side_byte).collect(),
        built: u8::from(cup.built),
        tie: cup.built_tie,
        week1,
        week2,
        legs: cup.legs,
        team_a,
        team_b,
        generated: u8::from(cup.generated),
        preliminary_ties: cup.preliminary,
        sides: cup.sides.to_vec(),
        slot2: cup.slot2,
    }
}

/// The level's cup a save's `world_cupd` `saved` holds, not started without one: its ties'
/// results, hosts and drawn rounds' sides as far as saved within their storage.
///
/// # Errors
///
/// [`LoadError::Code`] for a result, a host or a flag of no code; for the career club's tie
/// built past the cup's ties, or more preliminary ties than a cup draws (upstream's step reads
/// and writes past its ties).
pub fn load_level_cup(saved: Option<&WorldCupD>) -> Result<LevelCupState, LoadError> {
    let mut cup = LevelCupState::default();
    let Some(saved) = saved else {
        return Ok(cup);
    };
    cup.season = saved.season;
    cup.round = saved.round;
    cup.drawn = saved.drawn;
    cup.drawn_ties = saved.drawn_ties;
    for (result, &code) in cup.results.iter_mut().zip(&saved.results) {
        *result = match code {
            0 => None,
            FIRST_WON => Some(Side::First),
            SECOND_WON => Some(Side::Second),
            code => {
                return Err(LoadError::Code {
                    what: "world_cupd results",
                    code,
                });
            }
        };
    }
    for (host, &code) in cup.hosts.iter_mut().zip(&saved.hosts) {
        *host = Side::of(flag(code, "world_cupd hosts")?);
    }
    cup.built = flag(saved.built, "world_cupd built")?;
    if cup.built && usize::from(saved.tie) >= TIES {
        return Err(LoadError::Code {
            what: "world_cupd tie",
            code: saved.tie,
        });
    }
    cup.built_tie = saved.tie;
    cup.weeks = [saved.week1, saved.week2];
    cup.legs = saved.legs;
    cup.teams = [saved.team_a, saved.team_b];
    cup.generated = flag(saved.generated, "world_cupd generated")?;
    if usize::from(saved.preliminary_ties) > PRELIMINARY_TIES {
        return Err(LoadError::Code {
            what: "world_cupd preliminary ties",
            code: saved.preliminary_ties,
        });
    }
    cup.preliminary = saved.preliminary_ties;
    for (side, &saved) in cup.sides.iter_mut().zip(&saved.sides) {
        *side = saved;
    }
    cup.slot2 = saved.slot2;
    Ok(cup)
}

/// A Super Cup's tie's code, 0 none.
fn tie_code(kind: Option<TieKind>) -> u8 {
    kind.map_or(0, u8::from)
}

/// The Super Cup of tie code `code`, none for 0.
///
/// # Errors
///
/// [`LoadError::Code`] for a code of no Super Cup.
fn tie_kind(code: u8, what: &'static str) -> Result<Option<TieKind>, LoadError> {
    if code == 0 {
        return Ok(None);
    }
    TieKind::try_from(code)
        .map(Some)
        .map_err(|code| LoadError::Code { what, code })
}

/// The Super Cups' state `state` as the save's `world_supercup`, none in a world of none: what
/// the season end left for each of the world's `count` Super Cups (at most [`SUPER_CUPS`]), the
/// European holders, this season's ties.
#[must_use]
pub fn super_cups(state: &SuperCupState, count: usize) -> Option<WorldSuperCup> {
    let kept = &state.kept[..count.min(SUPER_CUPS)];
    let count = u8::try_from(kept.len()).ok().filter(|&count| count != 0)?;
    let [team_a, team_b] = state.teams;
    Some(WorldSuperCup {
        count,
        table_seasons: kept.iter().map(|kept| kept.season).collect(),
        table_counts: kept.iter().map(|kept| kept.clubs).collect(),
        tables: kept.iter().flat_map(|kept| kept.table).collect(),
        cup_seasons: kept.iter().map(|kept| kept.cup_season).collect(),
        cups: kept.iter().flat_map(|kept| kept.cup).collect(),
        holders_season: state.holders_season,
        holders: state.holders,
        season: state.season,
        entry: state.entry,
        round: state.round.into(),
        won: u8::from(state.won),
        other: state.other,
        winner: state.winner,
        uefa_season: state.uefa_season,
        uefa_state: state.uefa_round.into(),
        uefa_won: u8::from(state.uefa_won),
        uefa_winner: state.uefa_winner,
        built: tie_code(state.built),
        is_final: u8::from(state.is_final),
        week: state.week,
        team_a,
        team_b,
        last_built: Some(tie_code(state.last)),
    })
}

/// The Super Cups' state a save's `world_supercup` `saved` holds, nothing known without one (until
/// the next season end): each Super Cup's kept clubs as many as its tables' seasons (at most
/// [`SUPER_CUPS`]), its clubs at most [`TABLE`], its table's and cup's clubs [`NONE`] past the
/// saved ones; an older save's last tie none.
///
/// # Errors
///
/// [`LoadError::Code`] for a round, a flag or a tie of no code.
pub fn load_super_cups(saved: Option<&WorldSuperCup>) -> Result<SuperCupState, LoadError> {
    let mut state = SuperCupState::default();
    let Some(saved) = saved else {
        return Ok(state);
    };
    let tables = |at: usize| saved.tables.get(at).copied().unwrap_or(NONE);
    let cups = |at: usize| saved.cups.get(at).copied().unwrap_or(NONE);
    for (index, (kept, &season)) in state.kept.iter_mut().zip(&saved.table_seasons).enumerate() {
        let clubs = saved.table_counts.get(index).copied().unwrap_or_default();
        *kept = KeptClubs {
            season,
            clubs: clubs.min(u8::try_from(TABLE).unwrap_or(u8::MAX)),
            table: std::array::from_fn(|row| tables(index * TABLE + row)),
            cup_season: saved.cup_seasons.get(index).copied().unwrap_or_default(),
            cup: [cups(2 * index), cups(2 * index + 1)],
        };
    }
    state.holders_season = saved.holders_season;
    state.holders = saved.holders;
    state.season = saved.season;
    state.entry = saved.entry;
    state.round = NationalRound::try_from(saved.round).map_err(|code| LoadError::Code {
        what: "world_supercup round",
        code,
    })?;
    state.won = flag(saved.won, "world_supercup won")?;
    state.other = saved.other;
    state.winner = saved.winner;
    state.uefa_season = saved.uefa_season;
    state.uefa_round = UefaRound::try_from(saved.uefa_state).map_err(|code| LoadError::Code {
        what: "world_supercup uefa_state",
        code,
    })?;
    state.uefa_won = flag(saved.uefa_won, "world_supercup uefa_won")?;
    state.uefa_winner = saved.uefa_winner;
    state.built = tie_kind(saved.built, "world_supercup built")?;
    state.is_final = flag(saved.is_final, "world_supercup final")?;
    state.week = saved.week;
    state.teams = [saved.team_a, saved.team_b];
    state.last = tie_kind(saved.last_built.unwrap_or(0), "world_supercup last_built")?;
    Ok(state)
}

/// A kept match as the save writes it.
fn cup_match(game: &SummaryMatch) -> CupMatch {
    let [home_goals, away_goals] = game.goals;
    let [home_penalties, away_penalties] = game.penalties;
    let [home, away] = game.teams;
    CupMatch {
        round: game.round,
        flags: game.flags,
        home_goals,
        away_goals,
        home_penalties,
        away_penalties,
        home,
        away,
    }
}

/// A saved match as kept.
fn summary_match(game: &CupMatch) -> SummaryMatch {
    SummaryMatch {
        round: game.round,
        flags: game.flags,
        goals: [game.home_goals, game.away_goals],
        penalties: [game.home_penalties, game.away_penalties],
        teams: [game.home, game.away],
    }
}

/// The cups' summary `summary` as the save's `cup_record`, none while it keeps neither a
/// European season nor a confederations' edition.
#[must_use]
pub fn cup_record(summary: &CupSummary) -> Option<CupRecord> {
    (summary.euro_season != 0 || summary.conti_edition != 0).then(|| CupRecord {
        euro_season: summary.euro_season,
        euro_contest: summary.euro_comp,
        conti_edition: summary.conti_edition,
        table: summary.table.iter().map(|row| row.team).collect(),
        points: summary.table.iter().map(|row| row.points).collect(),
        euro_matches: summary.euro.iter().map(cup_match).collect(),
        conti_matches: summary.conti.iter().map(cup_match).collect(),
    })
}

/// The cups' summary a save's `cup_record` `saved` holds, empty without one: its table's rows as
/// many as its clubs (at most [`TABLE_ROWS`]; their points 0 past the saved ones), its matches
/// at most [`EURO_MATCHES`] and [`CONTI_MATCHES`].
#[must_use]
pub fn load_cup_record(saved: Option<&CupRecord>) -> CupSummary {
    let Some(saved) = saved else {
        return CupSummary::default();
    };
    CupSummary {
        euro_season: saved.euro_season,
        euro_comp: saved.euro_contest,
        table: saved
            .table
            .iter()
            .take(TABLE_ROWS)
            .enumerate()
            .map(|(row, &team)| SummaryRow {
                team,
                points: saved.points.get(row).copied().unwrap_or_default(),
            })
            .collect(),
        euro: saved
            .euro_matches
            .iter()
            .take(EURO_MATCHES)
            .map(summary_match)
            .collect(),
        conti_edition: saved.conti_edition,
        conti: saved
            .conti_matches
            .iter()
            .take(CONTI_MATCHES)
            .map(summary_match)
            .collect(),
    }
}

/// The European title holders `holders` as the save's `euro_title_holders`.
#[must_use]
pub fn title_holders(holders: &Holders) -> EuroTitleHolders {
    let &[champions, cup_winners, uefa] = holders;
    EuroTitleHolders {
        champions,
        cup_winners,
        uefa,
    }
}

/// The European title holders a save's `euro_title_holders` `saved` holds, none without one
/// (upstream's loader leaves the holders the game held: none in a game just started).
#[must_use]
pub fn load_title_holders(saved: Option<&EuroTitleHolders>) -> Holders {
    saved.map_or_else(Holders::default, |saved| {
        [saved.champions, saved.cup_winners, saved.uefa]
    })
}

/// The world's first season's cup `cup` as the save's `ic2026`, none but while it runs.
#[must_use]
pub fn first_season_cup(cup: &FirstSeasonCupState) -> Option<Ic2026> {
    let [team_a, team_b] = cup.teams;
    cup.running.then(|| Ic2026 {
        week: cup.week,
        stage: cup.stage,
        built: u8::from(cup.built),
        lines_done: u8::from(cup.lines_done),
        season: u8::from(cup.running),
        team_a,
        team_b,
        winners: cup.winners,
    })
}

/// The world's first season's cup a save's `ic2026` `saved` holds, not running without one.
///
/// # Errors
///
/// [`LoadError::Code`] for a flag of no code.
pub fn load_first_season_cup(saved: Option<&Ic2026>) -> Result<FirstSeasonCupState, LoadError> {
    let Some(saved) = saved else {
        return Ok(FirstSeasonCupState::default());
    };
    Ok(FirstSeasonCupState {
        stage: saved.stage,
        built: flag(saved.built, "ic2026 built")?,
        lines_done: flag(saved.lines_done, "ic2026 lines_done")?,
        running: flag(saved.season, "ic2026 season")?,
        teams: [saved.team_a, saved.team_b],
        winners: saved.winners,
        week: saved.week,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_competition::level_cup::TIES;
    use openswos_competition::super_cup::HOLDERS;

    #[test]
    fn the_cups_places_are_saved_to_their_last_past_the_first_file() {
        let mut state = CupsState::new();
        state.seasons = 3;
        state.places[10] = 7;
        assert_eq!(
            cups(&state).places.len(),
            FILE_SLOTS,
            "the first file's whatever"
        );
        state.places[400] = 9;
        let saved = cups(&state);
        assert_eq!(saved.places.len(), 401);
        assert_eq!(load_cups(Some(&saved)), state);
        assert_eq!(load_cups(None), CupsState::new());
        let mut long = saved;
        long.places = vec![1; SLOTS + 4];
        assert_eq!(load_cups(Some(&long)).places.len(), SLOTS, "its storage");
    }

    #[test]
    fn the_level_cup_loads_back_and_refuses_a_code_of_none() {
        let mut cup = LevelCupState {
            season: 2,
            built: true,
            built_tie: 4,
            weeks: [3, 5],
            teams: [0x0401, 0x0402],
            generated: true,
            preliminary: 9,
            slot2: 6,
            ..LevelCupState::default()
        };
        cup.results[0] = Some(Side::First);
        cup.results[1] = Some(Side::Second);
        cup.hosts[1] = Side::Second;
        cup.sides[3] = 0x0405;
        let saved = level_cup(&cup);
        assert_eq!(saved.results.len(), TIES);
        assert_eq!(&saved.results[..3], [FIRST_WON, SECOND_WON, 0]);
        assert_eq!(load_level_cup(Some(&saved)), Ok(cup));
        let mut wrong = saved.clone();
        wrong.results[2] = 3;
        assert_eq!(
            load_level_cup(Some(&wrong)),
            Err(LoadError::Code {
                what: "world_cupd results",
                code: 3
            })
        );
        let mut wrong = saved.clone();
        wrong.built = 2;
        assert!(load_level_cup(Some(&wrong)).is_err());
        assert_eq!(load_level_cup(None), Ok(LevelCupState::default()));
        let past = u8::try_from(TIES).expect("a byte");
        let mut wrong = saved.clone();
        wrong.tie = past;
        assert_eq!(
            load_level_cup(Some(&wrong)),
            Err(LoadError::Code {
                what: "world_cupd tie",
                code: past
            })
        );
        wrong.built = 0;
        assert_eq!(
            load_level_cup(Some(&wrong)).map(|cup| cup.built_tie),
            Ok(past),
            "a tie not built, kept as saved"
        );
        let most = u8::try_from(PRELIMINARY_TIES).expect("a byte");
        let mut wrong = saved;
        wrong.preliminary_ties = most;
        assert_eq!(
            load_level_cup(Some(&wrong)).map(|cup| cup.preliminary),
            Ok(most)
        );
        wrong.preliminary_ties = most + 1;
        assert_eq!(
            load_level_cup(Some(&wrong)),
            Err(LoadError::Code {
                what: "world_cupd preliminary ties",
                code: most + 1
            })
        );
    }

    #[test]
    fn the_super_cups_are_saved_in_a_world_of_some() {
        let mut state = SuperCupState {
            holders_season: 2,
            holders: [1, 2, NONE],
            season: 3,
            round: NationalRound::FinalDue,
            won: true,
            uefa_round: UefaRound::Done,
            built: Some(TieKind::Uefa),
            is_final: true,
            teams: [7, 8],
            last: Some(TieKind::National),
            ..SuperCupState::default()
        };
        state.kept[1] = KeptClubs {
            season: 2,
            clubs: 3,
            table: [NONE; TABLE],
            cup_season: 2,
            cup: [5, NONE],
        };
        assert_eq!(super_cups(&state, 0), None, "a world of none");
        let saved = super_cups(&state, 2).expect("two");
        assert_eq!(saved.tables.len(), 2 * TABLE);
        assert_eq!(saved.holders.len(), HOLDERS);
        assert_eq!(load_super_cups(Some(&saved)), Ok(state.clone()));
        let mut short = saved.clone();
        short.tables.truncate(TABLE + 1);
        short.cups.truncate(1);
        short.table_counts = vec![0, 30];
        let loaded = load_super_cups(Some(&short)).expect("loaded");
        assert_eq!(loaded.kept[1].table[1], NONE, "past the saved");
        assert_eq!(loaded.kept[1].cup, [NONE; 2]);
        assert_eq!(usize::from(loaded.kept[1].clubs), TABLE, "its table's");
        let mut older = saved.clone();
        older.last_built = None;
        assert_eq!(load_super_cups(Some(&older)).expect("loaded").last, None);
        let mut wrong = saved;
        wrong.round = 4;
        assert!(load_super_cups(Some(&wrong)).is_err());
    }

    #[test]
    fn the_summary_is_saved_once_it_keeps_a_season() {
        let mut summary = CupSummary::default();
        assert_eq!(cup_record(&summary), None);
        summary.conti_edition = 2;
        summary.table = vec![
            SummaryRow {
                team: 0x0401,
                points: 18,
            };
            2
        ];
        summary.conti = vec![SummaryMatch {
            round: 0x12,
            flags: 0x20,
            goals: [2, 1],
            penalties: [0, 0],
            teams: [3, 4],
        }];
        let saved = cup_record(&summary).expect("kept");
        assert_eq!(load_cup_record(Some(&saved)), summary);
        let mut long = saved;
        long.table = vec![1; TABLE_ROWS + 2];
        long.points = vec![3];
        let loaded = load_cup_record(Some(&long));
        assert_eq!(loaded.table.len(), TABLE_ROWS);
        assert_eq!(loaded.table[1].points, 0, "past the saved points");
        assert_eq!(load_cup_record(None), CupSummary::default());
    }

    #[test]
    fn the_holders_and_the_first_season_s_cup_load_back() {
        let holders = [1, 2, 3];
        assert_eq!(load_title_holders(Some(&title_holders(&holders))), holders);
        assert_eq!(load_title_holders(None), [0; 3]);
        let mut cup = FirstSeasonCupState {
            stage: 1,
            built: true,
            teams: [5, 6],
            winners: [7, 0, 0],
            week: 4,
            ..FirstSeasonCupState::default()
        };
        assert_eq!(first_season_cup(&cup), None, "not running");
        cup.running = true;
        let saved = first_season_cup(&cup).expect("running");
        assert_eq!(saved.season, 1);
        assert_eq!(load_first_season_cup(Some(&saved)), Ok(cup));
        let mut wrong = saved;
        wrong.lines_done = 2;
        assert!(load_first_season_cup(Some(&wrong)).is_err());
    }
}
