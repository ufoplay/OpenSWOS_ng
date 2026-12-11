//! The career club's knockout built (upstream src/world_playoff.c `k_names`, `k_make_ex`,
//! `k_make`, `spec_playoff`, `WorldPlayoff_Advance`; the Mod's gplay.c `ko_build`): a play-off
//! of its league's spec made the contest the club plays in the career's slot 4, at its league's
//! end or as a stage ends, and a contest's next part.

use openswos_world_rules_resource::{ContestNames, PlayoffLeague};

use super::fixed_tiers::EarlySeasons;
use super::group_contests::NAME_BYTES;
use super::knockout::{GROUP_ROUND, GameRound, SERIES, codes, games, header};
use super::spec::{round_ties, rounds};
use super::state::{
    ContestKind, EARLY_ROWS, ENTRANTS, Entrant, NO_ENTRANT, PlayoffState, SEASON_END, TIES,
    TableRow, TieResult,
};
use super::{STAGE_CLUBS, StageKnockout};
use crate::competition::league_playoffs::PlayoffRules;
use crate::competition::rules_library::{
    ClubPlayOff, Contest, ContestTable, KnockoutHost, KnockoutSeason, Knockouts, Levels, PlayedTie,
    Promedio, Row, RulesError, StageBank, Winners, spec_at,
};

/// A contest's short name's bytes at most (`s_kShort`: 16 with its closing 0).
pub const SHORT_BYTES: usize = 15;

/// The fewest entrants of a contest (`k_make_ex`).
const FEWEST_ENTRANTS: usize = 2;

/// The most rounds of a contest's spec (`k_make_ex`).
const MOST_ROUNDS: u8 = 8;

/// The game rounds the engine plays in one part: its six rounds (`k_make_ex`, the MLS's wild
/// card the rounds before them).
const PART_GAMES: i32 = 6;

/// The ties of a round the engine's grid holds (`k_make_ex`).
const GRID_TIES: usize = 32;

/// A play-off header's byte of its stage title's stage (`s[3]`).
pub(super) const STAGE_AT: usize = 3;

/// The stage's bits in it.
pub(super) const STAGE_MASK: u8 = 3;

/// Play-off `play_off`'s names (`k_names`: `s_kName`, `s_kShort`) in the league's file `data`:
/// its own when it has a name, else the world's `default` (PLAY-OFF); [`NAME_BYTES`] and
/// [`SHORT_BYTES`] at most.
#[must_use]
pub fn contest_names(
    data: Option<&PlayoffLeague>,
    play_off: u8,
    default: &ContestNames,
) -> ContestNames {
    let own = data
        .and_then(|data| data.play_offs.get(usize::from(play_off)))
        .filter(|texts| !texts.name.is_empty());
    let (name, short) = own.map_or((&default.name, &default.short), |texts| {
        (&texts.name, &texts.short)
    });
    ContestNames {
        name: clip(name, NAME_BYTES),
        short: clip(short, SHORT_BYTES),
    }
}

/// `text`'s characters within `bytes` bytes.
fn clip(text: &str, bytes: usize) -> String {
    let mut clipped = String::new();
    for character in text.chars() {
        if clipped.len() + character.len_utf8() > bytes {
            break;
        }
        clipped.push(character);
    }
    clipped
}

/// A career's knockouts' season for a league as upstream's `season_of` makes it: the career
/// club `manager`, no tie played, the league's stage tables `bank`, the promedio's history and
/// the SEASON WINNERS page, the game around `host`, the second teams in the knockouts, the
/// league's first global number `base` and its levels; not the preview.
#[must_use]
pub fn career_season<'a>(
    manager: u16,
    bank: Option<&'a mut StageBank>,
    (promedio, winners): (&'a mut Promedio, &'a mut Winners),
    host: &'a mut dyn KnockoutHost,
    base: u16,
    levels: Option<&'a Levels>,
) -> KnockoutSeason<'a> {
    KnockoutSeason {
        manager,
        played: PlayedTie::default(),
        bank,
        promedio: Some(promedio),
        winners: Some(winners),
        host: Some(host),
        preview: false,
        own_play_offs: [0; 2],
        second_teams_in_knockouts: true,
        base,
        levels,
    }
}

/// What a contest's build reads of the career (upstream's globals): the career club, the
/// world's seasons, its leagues' rules and their knockouts' season, the other divisions' seasons
/// simulated early; and the contest's names it sets.
pub trait ContestCareer: EarlySeasons {
    /// The career club's team word (`_selTeamNumber`).
    fn club(&self) -> u16;

    /// The world's seasons ended (`g_worldCups.seasons`).
    fn seasons(&self) -> u8;

    /// Country `country`'s league's play-off rules, none for none (`playoffs_of`).
    fn rules(&self, country: u8) -> Option<&PlayoffRules>;

    /// A play-off's names when its league names none (the world's contests' default names).
    fn default_names(&self) -> &ContestNames;

    /// `f` over the rules library's state (`s_rules`), country `country`'s rules and their
    /// season as upstream's `season_of` makes it ([`career_season`]), its host reading `state`
    /// and the career's stage titles; none for no rules of `country`.
    fn with_season<R>(
        &mut self,
        country: u8,
        state: &PlayoffState,
        f: impl FnOnce(&Knockouts, &PlayoffRules, &mut KnockoutSeason<'_>) -> R,
    ) -> Option<R>;

    /// The contest's names set (`s_kName`, `s_kShort`: kept until the next are).
    fn set_names(&mut self, names: ContestNames);
}

/// The career club's play-off at its league's end ([`PlayoffState::club_contest`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClubContest {
    /// None for the club to play now: the season end decides.
    None,
    /// A knockout made, the club's to play.
    Made,
    /// A group contest, to build in slot 3 (`groups_playoff`): the play-off and its other
    /// divisions.
    Groups(ClubPlayOff),
}

/// A row of a final table as a contest's table reads it (`LeagueStageRow`).
pub(super) fn contest_row(row: &TableRow) -> Row {
    Row {
        team: row.row.team,
        glob: row.global,
        won: row.row.won,
        goals_for: row.row.scored,
        goals_against: row.row.conceded,
        points: row.row.points,
    }
}

impl PlayoffState {
    /// Play-off `play_off` of country `country`'s league made the career club's contest
    /// (`k_make_ex`, the Mod's `ko_build`) from `tables` (the club's division's first), a stage
    /// title of stage `stage` (0 to 2; [`SEASON_END`] a play-off of the league's end): the state
    /// reset; its entrants as the season end will resolve them ([`Knockouts::contest`], the
    /// host reading the reset state), the contest's names set, its ties undecided; when the
    /// club waits in round 1, that round simulated now ([`Contest::draw`]); the game rounds
    /// with every tie decided passed (its first game round); a contest of more than six game
    /// rounds left played in parts. Whether it was made: of 2 to 32 entrants and 1 to 8 rounds,
    /// no group round, a best of three not last, the club in its first game round's ties, the
    /// rounds and ties within the engine's (else the state reset).
    ///
    /// # Errors
    ///
    /// [`RulesError`] where the library refuses (upstream's quiet refusals:
    /// [`RulesError::Check`], [`RulesError::ContestTables`]) or the C reads past its memory; the
    /// state reset.
    pub fn make<C: ContestCareer>(
        &mut self,
        career: &mut C,
        country: u8,
        tables: &[ContestTable<'_>],
        play_off: i32,
        stage: u8,
    ) -> Result<bool, RulesError> {
        *self = Self::default();
        let reset = Self::default();
        let club = career.club();
        let season = career.seasons().wrapping_add(1);
        let default = career.default_names().clone();
        // Faithful to the original: the play-off's index kept as a byte.
        let index = play_off.to_le_bytes()[0];
        let built = career.with_season(country, &reset, |knockouts, rules, knockout_season| {
            let Some(contest) =
                knockouts.contest(rules.league(), knockout_season, tables, play_off)?
            else {
                return Ok((None, false));
            };
            let spec = contest.spec();
            let count = contest.entrants().len();
            if count < FEWEST_ENTRANTS
                || !rounds(spec).is_some_and(|rounds| (1..=MOST_ROUNDS).contains(&rounds))
            {
                return Ok((None, false));
            }
            let names = contest_names(Some(rules.data()), index, &default);
            self.kind = Some(ContestKind::Spec);
            self.count = u8::try_from(count).expect("32 entrants");
            self.country = country;
            self.play_off = index;
            self.stage = stage;
            self.season = season;
            for (slot, entrant) in self.entrants.iter_mut().zip(contest.entrants()) {
                *slot = Entrant {
                    team: entrant.team,
                    priority: entrant.rank,
                    points: entrant.points,
                    won: 0,
                    scored: 0,
                    place: 0,
                    group: 0,
                    global: entrant.glob,
                };
            }
            self.results = [TieResult {
                winner: NO_ENTRANT,
                loser: NO_ENTRANT,
                series: 0,
            }; TIES];
            Ok((Some(names), self.first_part(&contest, play_off, club)))
        });
        let made = match built {
            Some(Ok((names, made))) => {
                if let Some(names) = names {
                    career.set_names(names);
                }
                made
            }
            Some(Err(error)) => {
                *self = Self::default();
                return Err(error);
            }
            None => false,
        };
        if !made {
            *self = Self::default();
        }
        Ok(made)
    }

    /// The contest's first game round with the career club `club` in it (`k_make_ex`'s rest):
    /// round 1 simulated when the club waits in it, the game rounds decided passed, the parts.
    /// Whether the contest can be played.
    fn first_part(&mut self, contest: &Contest<'_>, play_off: i32, club: u16) -> bool {
        let spec = contest.spec();
        let (Some(games), Some(rounds)) = (games(spec), rounds(spec)) else {
            return false;
        };
        let count = usize::from(self.count);
        let mut playable = true;
        for round in 0..rounds {
            let Some([_, legs, ..]) = header(spec, i32::from(round)) else {
                return false;
            };
            if legs & GROUP_ROUND != 0 || (legs == SERIES && round == rounds - 1) {
                playable = false;
            }
        }
        let teams: Vec<u16> = (0..self.count)
            .map(|entrant| self.team_of(entrant))
            .collect();
        let entered = teams.contains(&club);
        let Some(first_codes) = codes(spec, 0) else {
            return false;
        };
        // The club in a round-1 tie: one of one club twice (Malta's split seeds) is no match.
        let in_first = first_codes.as_chunks::<2>().0.iter().any(|&[a, b]| {
            let (a, b) = (usize::from(a), usize::from(b));
            a < count && b < count && teams[a] != teams[b] && (teams[a] == club || teams[b] == club)
        });
        let mut draw = (entered && !in_first).then(|| contest.draw(play_off, &teams));
        let mut real = if playable {
            self.build_game(spec, 0, draw.as_mut())
        } else {
            None
        };
        let Some((first, ties)) = self.decided_passed(spec, &games, 0, real) else {
            return false;
        };
        real = ties;
        self.first_game = first;
        let all = i32::from(u8::try_from(games.len()).expect("12 game rounds"));
        if all - i32::from(first) > PART_GAMES {
            self.part_end = u8::try_from(all - PART_GAMES).expect("12 game rounds");
        }
        let end = self.part_end_of(u8::try_from(all).expect("12 game rounds"));
        for game in &games[usize::from(first)..usize::from(end)] {
            if game.game == 0
                && round_ties(spec, i32::from(game.round))
                    .is_none_or(|ties| usize::from(ties) > GRID_TIES)
            {
                real = None;
            }
        }
        let Some(real) = real.filter(|&real| real > 0) else {
            return false;
        };
        if !self.club_in_round(club)
            || count > ENTRANTS
            || i32::from(end) - i32::from(first) > PART_GAMES
        {
            return false;
        }
        let byes = if first + 1 >= end {
            Some(0)
        } else {
            self.waiting(spec, i32::from(games[usize::from(first)].round))
                .map(|byes| byes.len())
        };
        byes.is_some_and(|byes| usize::from(real) + byes <= GRID_TIES)
    }

    /// From game round `game`, its real ties `real`: the game rounds whose ties were all
    /// decided passed while the next is a series' first (`while (nt == 0 && ...)`), each built in
    /// turn; the game round reached and its real ties. None past the game rounds.
    fn decided_passed(
        &mut self,
        spec: &[u8],
        games: &[GameRound],
        game: u8,
        mut real: Option<u8>,
    ) -> Option<(u8, Option<u8>)> {
        let mut game = game;
        while real == Some(0)
            && usize::from(game) + 1 < games.len()
            && games.get(usize::from(game) + 1)?.game == 0
        {
            game += 1;
            real = self.build_game(spec, game, None);
        }
        Some((game, real))
    }

    /// Whether the career club `club` is in a real tie of the round under way.
    fn club_in_round(&self, club: u16) -> bool {
        self.round[..usize::from(self.ties).min(self.round.len())]
            .iter()
            .any(|tie| self.team_of(tie.first) == club || self.team_of(tie.second) == club)
    }

    /// The career club's play-off at its division `division`'s end (`spec_playoff`), from the
    /// division's final table `own` (32 places at most) of country `country`'s league: the
    /// first it is an entrant of ([`Knockouts::club_play_off`], the host reading this state); a
    /// group contest's to build in slot 3; else its other divisions (two at most) simulated now
    /// ([`EarlySeasons::season`]: none made for one of more clubs than an early table keeps),
    /// the contest made from the tables as a play-off of the league's end
    /// ([`PlayoffState::make`]) and those divisions' tables kept for the season end.
    ///
    /// # Errors
    ///
    /// The career's when a season fails; a [`RulesError`] (into the career's) where the library
    /// refuses (upstream's quiet refusals) or the C reads past its memory.
    pub fn club_contest<C>(
        &mut self,
        career: &mut C,
        country: u8,
        division: u8,
        own: &[TableRow],
    ) -> Result<ClubContest, C::Error>
    where
        C: ContestCareer,
        C::Error: From<RulesError>,
    {
        let own: Vec<Row> = own.iter().take(STAGE_CLUBS).map(contest_row).collect();
        let club = career.club();
        let found = career.with_season(country, self, |knockouts, rules, season| {
            knockouts.club_play_off(
                rules.league(),
                season,
                ContestTable {
                    division,
                    rows: &own,
                },
                club,
            )
        });
        let Some(found) = found.transpose()?.flatten() else {
            return Ok(ClubContest::None);
        };
        if found.group {
            return Ok(ClubContest::Groups(found));
        }
        let mut early = Vec::new();
        for &other in &found.others {
            let rows: Vec<TableRow> = career
                .season(other)?
                .into_iter()
                .take(STAGE_CLUBS)
                .collect();
            if rows.len() > EARLY_ROWS {
                return Ok(ClubContest::None);
            }
            early.push((other, rows));
        }
        let early_rows: Vec<Vec<Row>> = early
            .iter()
            .map(|(_, rows)| rows.iter().map(contest_row).collect())
            .collect();
        let mut tables = vec![ContestTable {
            division,
            rows: &own,
        }];
        tables.extend(
            early
                .iter()
                .zip(&early_rows)
                .map(|((division, _), rows)| ContestTable {
                    division: *division,
                    rows,
                }),
        );
        if !self.make(career, country, &tables, found.index, SEASON_END)? {
            return Ok(ClubContest::None);
        }
        self.early = u8::try_from(early.len()).expect("two divisions");
        for (table, (division, rows)) in self.early_tables.iter_mut().zip(&early) {
            table.division = *division;
            table.count = u8::try_from(rows.len()).expect("24 rows");
            for (kept, row) in table.rows.iter_mut().zip(rows) {
                *kept = row.row;
            }
        }
        Ok(ClubContest::Made)
    }

    /// The calendar's advance in week `week` (`WorldPlayoff_Advance`, beside the national cups'
    /// step): a contest's next part due (its part's rounds decided) built from the game round
    /// after, the career club in it (else the season end decides the rest: its part's end past
    /// the game rounds); else a stage's knockout due (`pending`) made from the stage's table,
    /// played from the week after the stage's last and this one, not while a contest is under
    /// way nor when slot 4 holds another competition (`slot_taken`: the career's slot 4 used,
    /// not by the national cup, the super cup or the intercontinental cup). Whether the contest
    /// is to lay into slot 4 (`k_slot4`).
    ///
    /// # Errors
    ///
    /// [`RulesError`] as [`PlayoffState::make`], or where the library reads a spec past its
    /// memory.
    pub fn advance<C: ContestCareer>(
        &mut self,
        career: &mut C,
        pending: Option<&mut StageKnockout>,
        slot_taken: bool,
        week: u16,
    ) -> Result<bool, RulesError> {
        let next_week = |from: u16| u8::try_from(from.saturating_add(1)).unwrap_or(u8::MAX);
        if self.kind == Some(ContestKind::Spec) && self.more != 0 {
            self.more = 0;
            let club = career.club();
            let Some(spec) = spec_of(career, self.country, self.play_off)? else {
                return Ok(false);
            };
            let Some(games) = games(spec) else {
                return Ok(false);
            };
            let all = u8::try_from(games.len()).expect("12 game rounds");
            let first = self.part_end;
            let real = self.build_game(spec, first, None);
            let Some((first, real)) = self.decided_passed(spec, &games, first, real) else {
                return Ok(false);
            };
            if !real.is_some_and(|real| real > 0) || !self.club_in_round(club) {
                self.part_end = all;
                return Ok(false);
            }
            self.first_game = first;
            self.skipped = 0;
            self.part_end = if i32::from(all) - i32::from(first) > PART_GAMES {
                u8::try_from(i32::from(all) - PART_GAMES).expect("12 game rounds")
            } else {
                0
            };
            self.week = next_week(week);
            return Ok(true);
        }
        let Some(pending) = pending.filter(|pending| pending.due) else {
            return Ok(false);
        };
        pending.due = false;
        let Some(stage) = spec_of(career, pending.country, pending.play_off)?
            .and_then(|spec| spec.get(STAGE_AT).copied())
            .map(|byte| byte & STAGE_MASK)
        else {
            return Ok(false);
        };
        if self.kind.is_some() && self.winner == 0 {
            return Ok(false);
        }
        if slot_taken && self.kind.is_none() {
            return Ok(false);
        }
        let table = ContestTable {
            division: pending.division,
            rows: &pending.table,
        };
        if !self.make(
            career,
            pending.country,
            &[table],
            i32::from(pending.play_off),
            stage,
        )? {
            return Ok(false);
        }
        self.week = next_week(u16::from(pending.week).max(week));
        Ok(true)
    }
}

/// Play-off `play_off`'s bytes of country `country`'s league (`LeaguePlayoffs_SpecAt`), none
/// for no league or no such play-off.
///
/// # Errors
///
/// [`RulesError`] where the library reads the spec past its memory.
fn spec_of<C: ContestCareer>(
    career: &C,
    country: u8,
    play_off: u8,
) -> Result<Option<&[u8]>, RulesError> {
    match career.rules(country) {
        Some(rules) => spec_at(rules.league(), i32::from(play_off)),
        None => Ok(None),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use openswos_world_rules_resource::PlayOffTexts;

    use super::*;
    use crate::competition::world_playoff::{
        EarlyRow, PlayedHost, RoundTie, StageTitles, queries::NO_TEAM,
    };

    /// The league's country (its team file).
    pub(in crate::competition::world_playoff) const COUNTRY: u8 = 31;

    /// Its first global number.
    pub(in crate::competition::world_playoff) const BASE: u16 = 500;

    /// The world's seasons ended.
    const SEASONS: u8 = 4;

    /// A promotion play-off (`PROMOTION`).
    const PROMOTION: u8 = 1;

    /// A title play-off (`TITLE`).
    const TITLE: u8 = 5;

    /// The world's default names.
    const DEFAULT_NAME: &str = "PLAY-OFF";

    /// The world's default names (the world's contests').
    pub(in crate::competition::world_playoff) fn default_names() -> ContestNames {
        ContestNames {
            name: DEFAULT_NAME.to_owned(),
            short: DEFAULT_NAME.to_owned(),
        }
    }

    /// The team word of division `division`'s club at place `place` (0 the top).
    pub(in crate::competition::world_playoff) fn team(division: u8, place: u8) -> u16 {
        u16::from_be_bytes([COUNTRY + division, place])
    }

    /// Division `division`'s final table of `clubs`, points falling a place.
    pub(in crate::competition::world_playoff) fn table(division: u8, clubs: u8) -> Vec<TableRow> {
        (0..clubs)
            .map(|place| TableRow {
                global: BASE + u16::from(division) * 32 + u16::from(place),
                row: EarlyRow {
                    team: team(division, place),
                    played: 10,
                    won: 5,
                    drawn: 0,
                    lost: 5,
                    scored: 10,
                    conceded: 10,
                    points: 100 - 3 * u16::from(place),
                },
            })
            .collect()
    }

    /// A play-off of `kind` whose header's stage byte is `stage`, its entrants by place
    /// `(division, place)` (1 the top), its single-leg rounds of `members`.
    pub(in crate::competition::world_playoff) fn play_off(
        kind: u8,
        stage: u8,
        entrants: &[(u8, u8)],
        rounds: &[&[u8]],
    ) -> Vec<u8> {
        let count = |len: usize| u8::try_from(len).expect("a few");
        let mut bytes = vec![
            kind,
            count(entrants.len()),
            count(rounds.len()),
            stage,
            1,
            0,
        ];
        for &(division, place) in entrants {
            bytes.extend([0, division, place, 0]);
        }
        for members in rounds {
            bytes.extend([count(members.len() / 2), 1, 0, 0, 0, 0]);
            bytes.extend(*members);
        }
        bytes
    }

    /// Division 1's places 3 to 6 in two semi-finals, then the final.
    pub(in crate::competition::world_playoff) fn four() -> Vec<u8> {
        play_off(
            PROMOTION,
            0,
            &[(1, 3), (1, 4), (1, 5), (1, 6)],
            &[&[0, 3, 1, 2], &[0x80, 0x81]],
        )
    }

    /// Division 1's 2nd waiting for the winner of its 3rd and 4th.
    fn waits() -> Vec<u8> {
        play_off(
            PROMOTION,
            2,
            &[(1, 2), (1, 3), (1, 4)],
            &[&[1, 2], &[0, 0x80]],
        )
    }

    /// A career of a league of three divisions and `play_offs` (named `names`): its club
    /// `club`, the other divisions' tables `early`.
    pub(in crate::competition::world_playoff) struct Career {
        pub(in crate::competition::world_playoff) rules: PlayoffRules,
        knockouts: Knockouts,
        titles: StageTitles,
        promedio: Promedio,
        winners: Winners,
        club: u16,
        pub(in crate::competition::world_playoff) early: Vec<(u8, Vec<TableRow>)>,
        pub(in crate::competition::world_playoff) simulated: Vec<u8>,
        pub(in crate::competition::world_playoff) names: Option<ContestNames>,
        defaults: ContestNames,
    }

    impl Career {
        pub(in crate::competition::world_playoff) fn new(
            play_offs: &[Vec<u8>],
            names: &[&str],
            club: u16,
        ) -> Self {
            let mut spec: Vec<u8> = play_offs.iter().flatten().copied().collect();
            spec.push(0);
            let data = PlayoffLeague {
                country: COUNTRY,
                divisions: 3,
                promoted: Vec::new(),
                relegated: Vec::new(),
                fixed_tiers: None,
                spec: Some(spec),
                second_teams: Vec::new(),
                second_top: None,
                second_play_offs: false,
                second_leave_lowest: false,
                play_offs: names
                    .iter()
                    .map(|name| PlayOffTexts {
                        name: (*name).to_owned(),
                        short: "SHORT".to_owned(),
                        then: None,
                        rounds: Vec::new(),
                        record: None,
                    })
                    .collect(),
                combined: None,
                winners: Vec::new(),
                promedio: Vec::new(),
            };
            Self {
                rules: PlayoffRules::of(data, BASE),
                knockouts: Knockouts::default(),
                titles: StageTitles::default(),
                promedio: Promedio::default(),
                winners: Winners::default(),
                club,
                early: Vec::new(),
                simulated: Vec::new(),
                names: None,
                defaults: default_names(),
            }
        }
    }

    /// A test career's error: the library's, or a table's.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(in crate::competition::world_playoff) enum CareerError {
        /// The library's.
        Rules(RulesError),
        /// A table's.
        Play(crate::competition::league::PlayError),
    }

    impl From<RulesError> for CareerError {
        fn from(error: RulesError) -> Self {
            Self::Rules(error)
        }
    }

    impl From<crate::competition::league::PlayError> for CareerError {
        fn from(error: crate::competition::league::PlayError) -> Self {
            Self::Play(error)
        }
    }

    impl EarlySeasons for Career {
        type Error = CareerError;

        fn season(&mut self, division: u8) -> Result<Vec<TableRow>, CareerError> {
            self.simulated.push(division);
            Ok(self
                .early
                .iter()
                .find(|(early, _)| *early == division)
                .map(|(_, rows)| rows.clone())
                .unwrap_or_default())
        }

        fn league_cup_winner(&mut self) -> Result<Option<u16>, CareerError> {
            Ok(None)
        }
    }

    impl ContestCareer for Career {
        fn club(&self) -> u16 {
            self.club
        }

        fn seasons(&self) -> u8 {
            SEASONS
        }

        fn rules(&self, country: u8) -> Option<&PlayoffRules> {
            (country == COUNTRY).then_some(&self.rules)
        }

        fn default_names(&self) -> &ContestNames {
            &self.defaults
        }

        fn with_season<R>(
            &mut self,
            country: u8,
            state: &PlayoffState,
            f: impl FnOnce(&Knockouts, &PlayoffRules, &mut KnockoutSeason<'_>) -> R,
        ) -> Option<R> {
            if country != COUNTRY {
                return None;
            }
            let mut host = PlayedHost {
                state,
                titles: &self.titles,
                seasons: SEASONS,
            };
            let mut season = career_season(
                self.club,
                None,
                (&mut self.promedio, &mut self.winners),
                &mut host,
                BASE,
                None,
            );
            Some(f(&self.knockouts, &self.rules, &mut season))
        }

        fn set_names(&mut self, names: ContestNames) {
            self.names = Some(names);
        }
    }

    /// Rows of the contest tables of `rows`.
    fn rows_of(rows: &[TableRow]) -> Vec<Row> {
        rows.iter().map(contest_row).collect()
    }

    #[test]
    fn a_contest_s_names_are_its_play_off_s_clipped_else_play_off() {
        let career = Career::new(&[four()], &["SEMI-FINALS", ""], 0);
        let data = career.rules.data();
        assert_eq!(
            contest_names(Some(data), 0, &default_names()),
            ContestNames {
                name: "SEMI-FINALS".to_owned(),
                short: "SHORT".to_owned()
            }
        );
        let default = ContestNames {
            name: DEFAULT_NAME.to_owned(),
            short: DEFAULT_NAME.to_owned(),
        };
        assert_eq!(
            contest_names(Some(data), 1, &default_names()),
            default,
            "an empty name"
        );
        assert_eq!(
            contest_names(Some(data), 2, &default_names()),
            default,
            "past the names"
        );
        assert_eq!(contest_names(None, 0, &default_names()), default);
        let long = Career::new(&[four()], &["A PLAY-OFF OF A VERY LONG NAME"], 0);
        let mut texts = long.rules.data().clone();
        texts.play_offs[0].short = "SHORT NAME TOO LONG".to_owned();
        let names = contest_names(Some(&texts), 0, &default_names());
        assert_eq!(names.name, "A PLAY-OFF OF A VERY LO");
        assert_eq!(names.short.len(), SHORT_BYTES);
    }

    #[test]
    fn a_play_off_with_the_club_in_round_1_is_made_its_ties_to_play() {
        let rows = rows_of(&table(1, 8));
        let mut career = Career::new(&[four()], &["SEMI-FINALS"], team(1, 2));
        let mut state = PlayoffState {
            winner: 9,
            ..PlayoffState::default()
        };
        let tables = [ContestTable {
            division: 1,
            rows: &rows,
        }];
        assert_eq!(state.make(&mut career, COUNTRY, &tables, 0, 1), Ok(true));
        assert_eq!(
            (state.kind, state.count, state.country, state.play_off),
            (Some(ContestKind::Spec), 4, COUNTRY, 0)
        );
        assert_eq!(
            (state.stage, state.season, state.winner),
            (1, SEASONS + 1, 0)
        );
        assert_eq!(state.entrants[0].team, team(1, 2));
        assert_eq!(state.entrants[3].global, BASE + 32 + 5);
        assert_eq!(state.entrants[1].points, 100 - 3 * 3);
        assert_eq!((state.first_game, state.part_end, state.ties), (0, 0, 2));
        assert_eq!(
            state.round[0],
            RoundTie {
                first: 0,
                second: 3,
                tie: 0
            }
        );
        assert_eq!(state.results[2].winner, NO_ENTRANT);
        assert_eq!(
            career.names.map(|names| names.name).as_deref(),
            Some("SEMI-FINALS")
        );
    }

    #[test]
    fn a_club_waiting_in_round_1_has_it_simulated_and_starts_after_it() {
        let rows = rows_of(&table(1, 8));
        let mut career = Career::new(&[waits()], &[], team(1, 1));
        let mut state = PlayoffState::default();
        let tables = [ContestTable {
            division: 1,
            rows: &rows,
        }];
        assert_eq!(state.make(&mut career, COUNTRY, &tables, 0, 2), Ok(true));
        assert_eq!((state.first_game, state.ties), (1, 1));
        let winner = state.results[0].winner;
        assert!(winner == 1 || winner == 2, "round 1 simulated: {winner}");
        assert_eq!(state.results[0].loser, 3 - winner);
        assert_eq!(
            state.round[0],
            RoundTie {
                first: 0,
                second: winner,
                tie: 1
            }
        );
        let names = career.names.expect("set");
        assert_eq!(
            (names.name.as_str(), names.short.as_str()),
            (DEFAULT_NAME, DEFAULT_NAME)
        );
    }

    #[test]
    fn a_play_off_not_the_club_s_is_not_made_its_names_set() {
        let rows = rows_of(&table(1, 8));
        let tables = [ContestTable {
            division: 1,
            rows: &rows,
        }];
        let mut career = Career::new(&[four()], &["SEMI-FINALS"], team(1, 0));
        let mut state = PlayoffState::default();
        assert_eq!(state.make(&mut career, COUNTRY, &tables, 0, 1), Ok(false));
        assert_eq!(state, PlayoffState::default());
        assert!(career.names.is_some(), "k_names before the checks");
        // No such play-off, no such league: nothing named.
        let mut career = Career::new(&[four()], &["SEMI-FINALS"], team(1, 2));
        assert_eq!(state.make(&mut career, COUNTRY, &tables, 1, 1), Ok(false));
        assert_eq!(
            state.make(&mut career, COUNTRY + 1, &tables, 0, 1),
            Ok(false)
        );
        assert_eq!(career.names, None);
        // A best of three last.
        let mut series = four();
        let last = series.len() - 2 - 6 + 1;
        series[last] = SERIES;
        let mut career = Career::new(&[series], &[], team(1, 2));
        assert_eq!(state.make(&mut career, COUNTRY, &tables, 0, 1), Ok(false));
        assert_eq!(state, PlayoffState::default());
    }

    #[test]
    fn a_refused_table_is_an_error_the_state_reset() {
        let rows = rows_of(&table(1, 8));
        let mut career = Career::new(&[four()], &[], team(1, 2));
        let mut state = PlayoffState {
            count: 3,
            ..PlayoffState::default()
        };
        let tables = [ContestTable {
            division: 16,
            rows: &rows,
        }];
        assert_eq!(
            state.make(&mut career, COUNTRY, &tables, 0, 1),
            Err(RulesError::ContestTables)
        );
        assert_eq!(state, PlayoffState::default());
    }

    #[test]
    fn the_club_s_contest_simulates_its_other_divisions_and_keeps_them() {
        let spec = play_off(
            PROMOTION,
            0,
            &[(1, 3), (2, 1), (1, 4), (2, 2)],
            &[&[0, 1, 2, 3], &[0x80, 0x81]],
        );
        let mut career = Career::new(&[spec], &[], team(1, 2));
        career.early = vec![(2, table(2, 6))];
        let mut state = PlayoffState::default();
        assert_eq!(
            state.club_contest(&mut career, COUNTRY, 1, &table(1, 8)),
            Ok(ClubContest::Made)
        );
        assert_eq!(career.simulated, [2]);
        assert_eq!((state.stage, state.early), (SEASON_END, 1));
        let kept = &state.early_tables[0];
        assert_eq!((kept.division, kept.count), (2, 6));
        assert_eq!(kept.rows[1], table(2, 6)[1].row);
        assert_eq!(state.entrants[1].team, team(2, 0));
        // More clubs than an early table keeps: none made.
        career.early = vec![(2, table(2, 25))];
        assert_eq!(
            state.club_contest(&mut career, COUNTRY, 1, &table(1, 8)),
            Ok(ClubContest::None)
        );
        // Not in a play-off, no league: none.
        career.club = team(1, 0);
        career.simulated.clear();
        assert_eq!(
            state.club_contest(&mut career, COUNTRY, 1, &table(1, 8)),
            Ok(ClubContest::None)
        );
        assert!(career.simulated.is_empty());
        assert_eq!(
            state.club_contest(&mut career, COUNTRY + 1, 1, &table(1, 8)),
            Ok(ClubContest::None)
        );
    }

    /// A title of division 0's top four in two groups of two, then their winners' final (their
    /// placings).
    pub(in crate::competition::world_playoff) fn groups_spec() -> Vec<u8> {
        let mut spec = vec![TITLE, 4, 3, 0, 0, 0];
        for place in 1..=4 {
            spec.extend([0, 0, place, 0]);
        }
        spec.extend([2, 0x81, 0, 0, 0, 0, 0, 1, 0, 0]);
        spec.extend([2, 0x81, 0, 0, 0, 0, 2, 3, 0, 0]);
        spec.extend([1, 1, 0, 0, 0, 0, 0x40, 0x42]);
        spec
    }

    #[test]
    fn a_group_contest_is_left_to_slot_3() {
        let mut career = Career::new(&[groups_spec()], &[], team(0, 0));
        let mut state = PlayoffState::default();
        let found = state
            .club_contest(&mut career, COUNTRY, 0, &table(0, 8))
            .expect("found");
        let ClubContest::Groups(play_off) = found else {
            panic!("a group contest: {found:?}");
        };
        assert_eq!((play_off.index, play_off.group), (0, true));
        assert_eq!(state, PlayoffState::default(), "left to groups_playoff");
    }

    /// A pending stage's knockout of play-off `play_off`, division 1's table of 8, the stage's
    /// last day in week `week`.
    fn pending(play_off: u8, week: u8) -> StageKnockout {
        StageKnockout {
            due: true,
            country: COUNTRY,
            division: 1,
            play_off,
            week,
            table: rows_of(&table(1, 8)),
        }
    }

    #[test]
    fn a_stage_s_knockout_due_is_made_from_the_week_after() {
        let mut career = Career::new(&[four(), waits()], &[], team(1, 1));
        let mut state = PlayoffState::default();
        let mut due = pending(1, 20);
        assert_eq!(
            state.advance(&mut career, Some(&mut due), false, 10),
            Ok(true)
        );
        assert!(!due.due);
        assert_eq!((state.stage, state.play_off, state.week), (2, 1, 21));
        let mut due = pending(1, 20);
        let mut state = PlayoffState::default();
        assert_eq!(
            state.advance(&mut career, Some(&mut due), false, 30),
            Ok(true)
        );
        assert_eq!(state.week, 31);
        let mut due = pending(1, u8::MAX);
        let mut state = PlayoffState::default();
        assert_eq!(
            state.advance(&mut career, Some(&mut due), false, 10),
            Ok(true)
        );
        assert_eq!(state.week, u8::MAX);
    }

    #[test]
    fn a_stage_s_knockout_waits_for_none_under_way_and_a_free_slot() {
        let mut career = Career::new(&[four(), waits()], &[], team(1, 1));
        let mut state = PlayoffState::default();
        assert_eq!(state.advance(&mut career, None, false, 10), Ok(false));
        let mut due = pending(1, 20);
        due.due = false;
        assert_eq!(
            state.advance(&mut career, Some(&mut due), false, 10),
            Ok(false)
        );
        let mut due = pending(1, 20);
        assert_eq!(
            state.advance(&mut career, Some(&mut due), true, 10),
            Ok(false)
        );
        assert!(!due.due, "no longer due");
        assert_eq!(state, PlayoffState::default());
        // A contest under way; one decided gives way.
        let mut under_way = PlayoffState {
            kind: Some(ContestKind::Spec),
            ..PlayoffState::default()
        };
        let mut due = pending(1, 20);
        assert_eq!(
            under_way.advance(&mut career, Some(&mut due), true, 10),
            Ok(false)
        );
        assert_eq!(under_way.kind, Some(ContestKind::Spec));
        under_way.winner = team(1, 3);
        let mut due = pending(1, 20);
        assert_eq!(
            under_way.advance(&mut career, Some(&mut due), true, 10),
            Ok(true)
        );
        assert_eq!(under_way.winner, 0);
        // No such play-off: none.
        let mut due = pending(2, 20);
        let mut state = PlayoffState::default();
        assert_eq!(
            state.advance(&mut career, Some(&mut due), false, 10),
            Ok(false)
        );
        assert!(!due.due);
    }

    /// The four's contest made, the career club division 1's 3rd, its semi-final won.
    fn semi_final_won() -> (Career, PlayoffState) {
        let rows = rows_of(&table(1, 8));
        let mut career = Career::new(&[four()], &[], team(1, 2));
        let mut state = PlayoffState::default();
        let tables = [ContestTable {
            division: 1,
            rows: &rows,
        }];
        assert_eq!(
            state.make(&mut career, COUNTRY, &tables, 0, SEASON_END),
            Ok(true)
        );
        state.results[0] = TieResult {
            winner: 0,
            loser: 3,
            series: 0,
        };
        state.results[1] = TieResult {
            winner: 2,
            loser: 1,
            series: 0,
        };
        state.more = 1;
        state.part_end = 1;
        state.skipped = 2;
        (career, state)
    }

    #[test]
    fn a_contest_s_next_part_is_built_with_the_club_in_it() {
        let (mut career, mut state) = semi_final_won();
        let mut due = pending(0, 20);
        assert_eq!(
            state.advance(&mut career, Some(&mut due), false, 40),
            Ok(true)
        );
        assert!(due.due, "the next part first");
        assert_eq!(
            (
                state.more,
                state.first_game,
                state.skipped,
                state.part_end,
                state.week
            ),
            (0, 1, 0, 0, 41)
        );
        assert_eq!(
            state.round[0],
            RoundTie {
                first: 0,
                second: 2,
                tie: 2
            }
        );
    }

    #[test]
    fn a_contest_s_next_part_without_the_club_is_the_season_end_s() {
        let (mut career, mut state) = semi_final_won();
        state.results[0] = TieResult {
            winner: 3,
            loser: 0,
            series: 0,
        };
        assert_eq!(state.advance(&mut career, None, false, 40), Ok(false));
        assert_eq!((state.more, state.part_end, state.first_game), (0, 2, 0));
        // Its play-off gone: nothing.
        let (mut career, mut state) = semi_final_won();
        state.play_off = 1;
        assert_eq!(state.advance(&mut career, None, false, 40), Ok(false));
        assert_eq!((state.more, state.part_end), (0, 1));
        assert_eq!(NO_TEAM, u16::MAX);
    }
}
