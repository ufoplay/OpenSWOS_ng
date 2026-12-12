//! The career club's own play-off, played as a contest at its league's end (upstream
//! src/rules/sr_gplay.c `ce_tables`, `sr_club_playoff`, `sr_contest_entrants`,
//! `sr_contest_seed`, `sr_contest_tie`; the Mod's gplay.c `gp_need`, `ko_build`): which play-off
//! it is, and its entrants as the season end will resolve them, from the tables the career has
//! then (the club's division's and the ones simulated early); the ties of round 1 simulated at
//! the contest's build. The contest itself is the game's.
//!
//! Copyright (c) 2026 Davide Lorigliola, Ben Baker. MIT licence (`LICENSE-MIT` beside this
//! module).

use super::Knockouts;
use super::play::{Club, NONE, Play, club_at};
use super::shape::{group_shape_of, playable, spec_at};
use super::ties::Ties;
use super::{BY_RECORD, ENTRANT, ENTRANTS, HEADER};
use crate::rules_library::check::league_check;
use crate::rules_library::codes::{EntrantSource, PlayOffKind, TieLegs, TieLevel};
use crate::rules_library::league::League;
use crate::rules_library::season::{KnockoutSeason, StageBank, season_check};
use crate::rules_library::table::{CLUBS, DIVISIONS, Row, RulesError, Tables};

/// The tables a contest is built from at most: the club's division's and nine more.
const CONTEST_TABLES: usize = 10;

/// The clubs the career club's division's table has at least.
const OWN_CLUBS: usize = 2;

/// The other divisions a play-off's entrants may come from to be played now: a knockout's two, a
/// group contest's nine.
const OTHERS: usize = 2;
/// See [`OTHERS`].
const GROUP_OTHERS: usize = 9;

/// A contest's entrants at most (`SR_CONTEST_MAX`).
pub const CONTEST_CLUBS: usize = 32;

/// The highest rank a club's number gives.
const LAST_RANK: u8 = u8::MAX;

/// The seed's multiplier over the entrants' team words.
const SEED_MULTIPLIER: u32 = 31;

/// A division's final table a contest is built from (`divs`, `tables`, `ns`): its division, its
/// rows best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContestTable<'a> {
    /// The division.
    pub division: u8,
    /// Its rows, best first.
    pub rows: &'a [Row],
}

/// The tables `tables` as the season end reads them (upstream `ce_tables`): the divisions to
/// the last one named, each named division's rows (a later table of a division over an
/// earlier), the others empty.
///
/// # Errors
///
/// [`RulesError::ContestTables`] when a division is past the 16, the club's (the first) has
/// fewer than 2 clubs, another none, or one more than 32 (upstream refuses them).
fn contest_tables(tables: &[ContestTable<'_>]) -> Result<Tables, RulesError> {
    let mut divisions = 0;
    for (at, table) in tables.iter().enumerate() {
        let least = if at == 0 { OWN_CLUBS } else { 1 };
        if usize::from(table.division) >= DIVISIONS
            || table.rows.len() < least
            || table.rows.len() > CLUBS
        {
            return Err(RulesError::ContestTables);
        }
        divisions = divisions.max(table.division + 1);
    }
    let mut counts = [0; DIVISIONS];
    let mut rows = [[Row::default(); CLUBS]; DIVISIONS];
    for table in tables {
        let division = usize::from(table.division);
        counts[division] = u8::try_from(table.rows.len()).expect("32 clubs");
        rows[division][..table.rows.len()].copy_from_slice(table.rows);
    }
    Tables::new(divisions, counts, rows)
}

/// The career club's play-off at its league's end ([`Knockouts::club_play_off`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClubPlayOff {
    /// Its number in the spec.
    pub index: i32,
    /// Played as a group contest (a title of groups then knockouts).
    pub group: bool,
    /// The other divisions its entrants come from, to simulate now (2 at most, 9 for a group
    /// contest).
    pub others: Vec<u8>,
}

/// A contest's entrant (`sr_contest_entrants`' arrays): its team word, global number, rank (a
/// stage table's entrant its stage place, else its club's number; by record, the entrants
/// better than it) and points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContestEntrant {
    /// The team word.
    pub team: u16,
    /// The global number.
    pub glob: u16,
    /// The rank (`prio`).
    pub rank: u8,
    /// The points.
    pub points: u16,
}

/// A play-off's entrants as a contest ([`Knockouts::contest`]): its bytes, its entrants, and
/// what its ties at the build read (the tables, the clubs, whether by record).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contest<'l> {
    /// The play-off's bytes on.
    spec: &'l [u8],
    /// The entrants.
    entrants: Vec<ContestEntrant>,
    /// The tables it was built from.
    tables: Tables,
    /// The entrants' clubs.
    clubs: Vec<Club>,
    /// The better record hosts.
    by_record: bool,
}

impl Contest<'_> {
    /// The play-off's bytes, from its header on.
    #[must_use]
    pub fn spec(&self) -> &[u8] {
        self.spec
    }

    /// The entrants, in entrant order.
    #[must_use]
    pub fn entrants(&self) -> &[ContestEntrant] {
        &self.entrants
    }

    /// Its round-1 ties' draw at the build (upstream `sr_contest_seed`, the Mod's `hseed`):
    /// seeded from play-off `index` and the team words `teams`.
    #[must_use]
    pub fn draw(&self, index: i32, teams: &[u16]) -> ContestDraw<'_> {
        let rng = teams.iter().fold(index.cast_unsigned(), |seed, &team| {
            seed.wrapping_mul(SEED_MULTIPLIER)
                .wrapping_add(u32::from(team))
        });
        ContestDraw {
            ties: Ties {
                tables: &self.tables,
                by_record: self.by_record,
            },
            clubs: &self.clubs,
            rng,
        }
    }
}

/// A contest's ties simulated at its build, the career club waiting ([`Contest::draw`]).
#[derive(Debug, Clone)]
pub struct ContestDraw<'c> {
    /// The tie model over the contest's tables.
    ties: Ties<'c>,
    /// The entrants' clubs.
    clubs: &'c [Club],
    /// The generator.
    rng: u32,
}

impl ContestDraw<'_> {
    /// The tie of entrants `a` and `b` (upstream `sr_contest_tie`): of `legs` (3 a best of
    /// three), `host` and `level`, its winner, `a` or `b`; `a` when either is no entrant.
    pub fn tie(&mut self, a: i32, b: i32, legs: u8, host: u8, level: u8) -> i32 {
        let club = |entrant: i32| {
            usize::try_from(entrant)
                .ok()
                .and_then(|at| self.clubs.get(at).copied())
        };
        let (Some(first), Some(second)) = (club(a), club(b)) else {
            return a;
        };
        let (legs, level) = (TieLegs::from(legs), TieLevel::from(level));
        let won = if legs == TieLegs::Series {
            self.ties.series(&mut self.rng, (first, second), level)
        } else {
            self.ties
                .tie(&mut self.rng, (first, second), legs, host.into(), level)
        };
        if won == first { a } else { b }
    }
}

impl Knockouts {
    /// `f` over a play of `tables` for a contest (upstream `gp_begin`): the season's, its stage
    /// tables, the kept table when its division is the club's (`division`); this state's stage
    /// titles read, nothing kept.
    fn contest_play<R>(
        &self,
        tables: &Tables,
        league: &League,
        season: &mut KnockoutSeason<'_>,
        division: u8,
        f: impl FnOnce(&mut Play<'_, '_>) -> R,
    ) -> R {
        let mut scratch = self.clone();
        scratch.other_division = NONE;
        let kept = season
            .bank
            .as_deref()
            .filter(|bank| bank.kept_count != 0 && bank.kept_division == division)
            .map(|bank| bank.kept[..usize::from(bank.kept_count)].to_vec())
            .unwrap_or_default();
        let mut moves = Vec::new();
        let mut play = Play {
            tables,
            league,
            season,
            state: &mut scratch,
            moves: &mut moves,
            no_bank: StageBank::default(),
            kept,
            rng: 0,
            by_record: false,
            play_off: 0,
            stages_used: false,
            winners_on: false,
            read_unplayed: false,
        };
        f(&mut play)
    }

    /// The career club `club`'s play-off at its league's end (upstream `sr_club_playoff`, the
    /// Mod's `gp_need`), from its division's final `table` (best first): the first in the
    /// spec's order it is an entrant of, a knockout contest it can play or a group contest (no
    /// stage title: those are built mid-season), whose other entrants come from 2 other
    /// divisions at most (9 for a group contest); none when the club is not in the table.
    /// Faithful to the original: past a group contest the search goes on, the last group
    /// contest or the first knockout after it taken, and its other divisions are what the
    /// last play-off the club entered wrote over them.
    ///
    /// # Errors
    ///
    /// [`RulesError::Check`] when the league's rules or the season's state are not sound,
    /// [`RulesError::ContestTables`] when upstream refuses the table, [`RulesError`] where the C
    /// reads past its memory (an entrant's).
    pub fn club_play_off(
        &self,
        league: &League,
        season: &mut KnockoutSeason<'_>,
        table: ContestTable<'_>,
        club: u16,
    ) -> Result<Option<ClubPlayOff>, RulesError> {
        league_check(league).map_err(RulesError::Check)?;
        season_check(season).map_err(RulesError::Check)?;
        let tables = contest_tables(&[table])?;
        let division = table.division;
        let Some(place) = table.rows.iter().rposition(|row| row.team == club) else {
            return Ok(None);
        };
        let own = club_at(i32::from(division), i32::try_from(place).expect("32 clubs"));
        self.contest_play(&tables, league, season, division, |play| {
            let mut others = [0; GROUP_OTHERS];
            let mut found = None;
            let mut index = 0;
            while let Some(spec) = spec_at(league, index)? {
                if let Some((group, count)) = entered(play, spec, own, division, &mut others)? {
                    found = Some((index, group, count));
                    // Faithful to the original: a group contest's number is below 0, the search
                    // goes on (a later play-off of the club's over it).
                    if !group {
                        break;
                    }
                }
                index += 1;
            }
            Ok(found.map(|(index, group, count)| ClubPlayOff {
                index,
                group,
                others: others[..count].to_vec(),
            }))
        })
    }

    /// Play-off `index`'s entrants as a contest, as the season end will resolve them (upstream
    /// `sr_contest_entrants`, the Mod's `ko_build`), from `tables` (the club's division's first,
    /// then the ones simulated early; the stage tables the season's): their team words, global
    /// numbers, points and ranks; none when the play-off is none, has more than 32 entrants or
    /// one not known.
    ///
    /// # Errors
    ///
    /// [`RulesError::Check`] when the league's rules or the season's state are not sound,
    /// [`RulesError::ContestTables`] when upstream refuses the tables (none, more than 10, or
    /// as [`Knockouts::club_play_off`]), [`RulesError`] where the C reads past its memory (an
    /// entrant's).
    pub fn contest<'l>(
        &self,
        league: &'l League,
        season: &mut KnockoutSeason<'_>,
        tables: &[ContestTable<'_>],
        index: i32,
    ) -> Result<Option<Contest<'l>>, RulesError> {
        league_check(league).map_err(RulesError::Check)?;
        season_check(season).map_err(RulesError::Check)?;
        let Some(spec) = spec_at(league, index)? else {
            return Ok(None);
        };
        let Some(own) = tables.first().filter(|_| tables.len() <= CONTEST_TABLES) else {
            return Err(RulesError::ContestTables);
        };
        let built = contest_tables(tables)?;
        let by_record = spec[HEADER - 1] & BY_RECORD != 0;
        let entrants = usize::from(spec[1]);
        if entrants > CONTEST_CLUBS {
            return Ok(None);
        }
        let resolved = self.contest_play(&built, league, season, own.division, |play| {
            play.by_record = by_record;
            let mut clubs = [NONE; ENTRANTS];
            if !play.resolve_entrants(spec, NONE, &mut clubs, false)? {
                return Ok(None);
            }
            let clubs = clubs[..entrants].to_vec();
            let mut ranked: Vec<ContestEntrant> = clubs
                .iter()
                .enumerate()
                .map(|(at, &club)| {
                    let row = play.row(club);
                    let entrant = &spec[HEADER + ENTRANT * at..HEADER + ENTRANT * (at + 1)];
                    let rank = if EntrantSource::from(entrant[0]) == EntrantSource::StagePlace {
                        entrant[2] - 1
                    } else {
                        u8::try_from(club).unwrap_or(LAST_RANK)
                    };
                    ContestEntrant {
                        team: row.team,
                        glob: row.glob,
                        rank,
                        points: row.points,
                    }
                })
                .collect();
            if by_record {
                for (at, entrant) in ranked.iter_mut().enumerate() {
                    let better = clubs
                        .iter()
                        .enumerate()
                        .filter(|&(other, &club)| other != at && play.better(club, clubs[at]))
                        .count();
                    entrant.rank = u8::try_from(better).expect("32 entrants");
                }
            }
            Ok(Some((ranked, clubs)))
        })?;
        Ok(resolved.map(|(entrants, clubs)| Contest {
            spec,
            entrants,
            tables: built,
            clubs,
            by_record,
        }))
    }
}

/// Whether play-off `spec` is one the career club `own` (of `division`) enters: a knockout
/// contest it can play or a group contest, no stage title; the club among its entrants; its other
/// divisions few enough, written into `others` (upstream's `other`: the divisions of a play-off
/// the club is among the entrants of are written whether few enough or not). Whether a group
/// contest, and its other divisions' count, then.
fn entered(
    play: &mut Play<'_, '_>,
    spec: &[u8],
    own: Club,
    division: u8,
    others: &mut [u8; GROUP_OTHERS],
) -> Result<Option<(bool, usize)>, RulesError> {
    let group = group_shape_of(spec)?.is_some();
    if (!playable(spec) && !group) || PlayOffKind::from(spec[0]) == PlayOffKind::Stage {
        return Ok(None);
    }
    play.by_record = spec[HEADER - 1] & BY_RECORD != 0;
    let entrants: Vec<&[u8]> = spec[HEADER..]
        .chunks(ENTRANT)
        .take(usize::from(spec[1]))
        .collect();
    let mut found = false;
    for entrant in &entrants {
        found |= play.entrant_club(entrant, NONE, spec[0].into())? == own;
    }
    if !found {
        return Ok(None);
    }
    let most = if group { GROUP_OTHERS } else { OTHERS };
    let mut count = 0;
    for entrant in &entrants {
        let other = entrant[1];
        if other == division || others[..count].contains(&other) {
            continue;
        }
        if count >= most {
            return Ok(None);
        }
        others[count] = other;
        count += 1;
    }
    Ok(Some((group, count)))
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{glob, league, rows, season, team};
    use super::*;
    use crate::rules_library::check::CheckCode;
    use crate::rules_library::codes::TieHost;
    use crate::rules_library::season::Winners;

    /// The divisions' tables of the tests: three of six clubs.
    const COUNTS: [u8; 3] = [6, 6, 6];

    /// A play-off of `kind` and `flags`, its entrants, one knockout round of `members`.
    fn play_off(
        kind: PlayOffKind,
        flags: u8,
        entrants: &[[u8; ENTRANT]],
        members: &[u8],
    ) -> Vec<u8> {
        let count = |len: usize| u8::try_from(len).expect("a few");
        let mut bytes = vec![kind.into(), count(entrants.len()), 1, 0, 1, flags];
        bytes.extend(entrants.iter().flatten());
        bytes.extend([count(members.len() / 2), 1, 0, 0, 0, 0]);
        bytes.extend(members);
        bytes
    }

    /// A spec of `play_offs`.
    fn spec(play_offs: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes: Vec<u8> = play_offs.iter().flatten().copied().collect();
        bytes.push(0);
        bytes
    }

    /// Entrant by place `place` of `division`.
    fn place(division: u8, place: u8) -> [u8; ENTRANT] {
        [0, division, place, 0]
    }

    /// Division `division`'s table.
    fn table(all: &[[Row; CLUBS]; DIVISIONS], division: u8) -> ContestTable<'_> {
        let at = usize::from(division);
        ContestTable {
            division,
            rows: &all[at][..usize::from(COUNTS[at])],
        }
    }

    #[test]
    fn a_contest_s_tables_are_the_divisions_named_a_later_over_an_earlier() {
        let all = rows(&COUNTS);
        let built = contest_tables(&[table(&all, 2), table(&all, 0)]).expect("tables");
        assert_eq!(
            (
                built.divisions(),
                built.count(0),
                built.count(1),
                built.count(2)
            ),
            (3, 6, 0, 6)
        );
        let fewer = ContestTable {
            division: 2,
            rows: &all[1][..3],
        };
        let built = contest_tables(&[table(&all, 2), fewer]).expect("tables");
        assert_eq!((built.count(2), built.row(2, 0).glob), (3, glob(1, 0)));
        let too_many = [all[0][0]; CLUBS + 1];
        let refused = [
            vec![ContestTable {
                division: 16,
                rows: &all[0][..6],
            }],
            vec![ContestTable {
                division: 0,
                rows: &all[0][..1],
            }],
            vec![
                table(&all, 0),
                ContestTable {
                    division: 1,
                    rows: &[],
                },
            ],
            vec![ContestTable {
                division: 0,
                rows: &too_many,
            }],
        ];
        for tables in refused {
            assert_eq!(contest_tables(&tables), Err(RulesError::ContestTables));
        }
        assert!(
            contest_tables(&[ContestTable {
                division: 1,
                rows: &all[1][..1]
            }])
            .is_err()
        );
    }

    #[test]
    fn the_club_s_play_off_is_the_first_it_can_play_with_few_other_divisions() {
        let all = rows(&COUNTS);
        // A stage title (built mid-season), a play-off of three other divisions, then two it
        // can play.
        let stage = play_off(PlayOffKind::Stage, 0, &[place(1, 1), place(1, 2)], &[0, 1]);
        let wide = play_off(
            PlayOffKind::Promotion,
            0,
            &[place(1, 1), place(0, 6), place(2, 1), [4, 3, 0, 0]],
            &[0, 1, 2, 3],
        );
        let own = play_off(
            PlayOffKind::Promotion,
            0,
            &[place(0, 5), place(1, 1), place(2, 2), place(1, 3)],
            &[0, 1, 2, 3],
        );
        let later = play_off(
            PlayOffKind::Promotion,
            0,
            &[place(1, 1), place(1, 2)],
            &[0, 1],
        );
        let league = league(3, Some(spec(&[stage, wide, own, later])));
        let found =
            Knockouts::default().club_play_off(&league, &mut season(), table(&all, 1), team(1, 0));
        assert_eq!(
            found,
            Ok(Some(ClubPlayOff {
                index: 2,
                group: false,
                others: vec![0, 2]
            }))
        );
        let none =
            Knockouts::default().club_play_off(&league, &mut season(), table(&all, 1), team(2, 0));
        assert_eq!(none, Ok(None), "not in the table");
        let elsewhere =
            Knockouts::default().club_play_off(&league, &mut season(), table(&all, 1), team(1, 5));
        assert_eq!(elsewhere, Ok(None), "in no play-off");
        let mut damaged = Winners {
            count: 41,
            ..Winners::default()
        };
        let mut refused = season();
        refused.winners = Some(&mut damaged);
        let refused =
            Knockouts::default().club_play_off(&league, &mut refused, table(&all, 1), team(1, 0));
        assert!(matches!(refused, Err(RulesError::Check(error)) if error.code == CheckCode::Count));
    }

    /// A group contest (a title of a group of `entrants`, then a final of its top two).
    fn group_contest(entrants: &[[u8; ENTRANT]]) -> Vec<u8> {
        let count = u8::try_from(entrants.len()).expect("a few");
        let mut bytes = vec![PlayOffKind::Title.into(), count, 2, 0, 0, 0];
        bytes.extend(entrants.iter().flatten());
        bytes.extend([count, 0x81, 0, 0, 0, 0]);
        bytes.extend(0..count);
        bytes.extend(vec![0; usize::from(count)]);
        bytes.extend([1, 1, 0, 0, 0, 0, 0x40, 0x41]);
        bytes
    }

    #[test]
    fn past_a_group_contest_the_search_goes_on_over_its_other_divisions() {
        let all = rows(&COUNTS);
        let first = group_contest(&[place(1, 1), place(0, 1), place(1, 2)]);
        let second = group_contest(&[place(1, 1), place(2, 1)]);
        let groups = league(3, Some(spec(&[first.clone(), second])));
        let found =
            Knockouts::default().club_play_off(&groups, &mut season(), table(&all, 1), team(1, 0));
        assert_eq!(
            found,
            Ok(Some(ClubPlayOff {
                index: 1,
                group: true,
                others: vec![2]
            }))
        );
        // A knockout the club enters with too many other divisions writes them over the group
        // contest's; a knockout after it ends the search.
        let wide = play_off(
            PlayOffKind::Promotion,
            0,
            &[place(1, 1), place(2, 1), place(0, 2), place(3, 1)],
            &[0, 1, 2, 3],
        );
        let after = play_off(
            PlayOffKind::Promotion,
            0,
            &[place(1, 1), place(1, 2)],
            &[0, 1],
        );
        let knockout = league(4, Some(spec(&[first.clone(), wide.clone(), after])));
        let found = Knockouts::default().club_play_off(
            &knockout,
            &mut season(),
            table(&all, 1),
            team(1, 0),
        );
        assert_eq!(
            found,
            Ok(Some(ClubPlayOff {
                index: 2,
                group: false,
                others: vec![]
            }))
        );
        let written = league(4, Some(spec(&[first, wide])));
        let found =
            Knockouts::default().club_play_off(&written, &mut season(), table(&all, 1), team(1, 0));
        assert_eq!(
            found,
            Ok(Some(ClubPlayOff {
                index: 0,
                group: true,
                others: vec![2]
            }))
        );
    }

    #[test]
    fn a_contest_s_entrants_are_its_clubs_ranked_by_number_stage_place_or_record() {
        let all = rows(&COUNTS);
        let stage_place = [EntrantSource::StagePlace.into(), 1, 3, 4];
        let ranked = play_off(
            PlayOffKind::Title,
            0,
            &[place(0, 2), stage_place, place(1, 1), place(2, 6)],
            &[0, 1, 2, 3],
        );
        let by_record = play_off(
            PlayOffKind::Title,
            BY_RECORD,
            &[place(1, 2), place(0, 2), place(1, 1)],
            &[0, 1, 1, 2],
        );
        let league = league(3, Some(spec(&[ranked, by_record])));
        let tables = [table(&all, 1), table(&all, 0), table(&all, 2)];
        let contest = Knockouts::default()
            .contest(&league, &mut season(), &tables, 0)
            .expect("sound")
            .expect("its entrants");
        let entrants = contest.entrants();
        assert_eq!(
            entrants
                .iter()
                .map(|entrant| entrant.rank)
                .collect::<Vec<_>>(),
            [1, 2, 32, 69]
        );
        assert_eq!(
            entrants[0],
            ContestEntrant {
                team: team(0, 1),
                glob: glob(0, 1),
                rank: 1,
                points: 57
            }
        );
        assert_eq!(entrants[1].team, team(1, 2), "the final table's 3rd");
        assert_eq!(
            contest.spec(),
            spec_at(&league, 0).expect("sound").expect("a play-off")
        );
        let by_record = Knockouts::default()
            .contest(&league, &mut season(), &tables, 1)
            .expect("sound")
            .expect("its entrants");
        assert_eq!(
            by_record
                .entrants()
                .iter()
                .map(|entrant| entrant.rank)
                .collect::<Vec<_>>(),
            [2, 0, 1]
        );
    }

    #[test]
    fn a_contest_takes_32_entrants_and_its_division_s_kept_table() {
        let all = rows(&COUNTS);
        let most: Vec<[u8; ENTRANT]> = (0..CONTEST_CLUBS).map(|_| place(0, 1)).collect();
        let full = league(
            3,
            Some(spec(&[play_off(PlayOffKind::Title, 0, &most, &[0, 1])])),
        );
        let contest = Knockouts::default().contest(&full, &mut season(), &[table(&all, 0)], 0);
        assert_eq!(
            contest.map(|contest| contest.map(|contest| contest.entrants().len())),
            Ok(Some(CONTEST_CLUBS))
        );
        // Division 0's kept table: read for a contest of division 0's club only.
        let mut bank = StageBank {
            kept_count: 2,
            kept_division: 0,
            ..StageBank::default()
        };
        bank.kept[..2].copy_from_slice(&[all[0][2], all[0][0]]);
        let kept = play_off(
            PlayOffKind::Title,
            0,
            &[[EntrantSource::StagePlace.into(), 0, 1, 0], place(1, 1)],
            &[0, 1],
        );
        let with_kept = league(3, Some(spec(&[kept])));
        for (tables, expected) in [
            ([table(&all, 1), table(&all, 0)], None),
            ([table(&all, 0), table(&all, 1)], Some(team(0, 2))),
        ] {
            let mut with_bank = season();
            with_bank.bank = Some(&mut bank);
            let contest = Knockouts::default()
                .contest(&with_kept, &mut with_bank, &tables, 0)
                .expect("sound");
            assert_eq!(contest.map(|contest| contest.entrants()[0].team), expected);
        }
    }

    #[test]
    fn a_contest_of_a_play_off_not_known_is_none_or_refused() {
        let all = rows(&COUNTS);
        let many: Vec<[u8; ENTRANT]> = (0..=CONTEST_CLUBS).map(|_| place(0, 1)).collect();
        let unknown = play_off(PlayOffKind::Title, 0, &[place(0, 1), place(0, 9)], &[0, 1]);
        let league = league(
            3,
            Some(spec(&[
                play_off(PlayOffKind::Title, 0, &many, &[0, 1]),
                unknown,
            ])),
        );
        let tables = [table(&all, 0)];
        let state = Knockouts::default();
        assert_eq!(
            state.contest(&league, &mut season(), &tables, 0),
            Ok(None),
            "33 entrants"
        );
        assert_eq!(
            state.contest(&league, &mut season(), &tables, 1),
            Ok(None),
            "a place past"
        );
        assert_eq!(
            state.contest(&league, &mut season(), &tables, 2),
            Ok(None),
            "no play-off"
        );
        assert_eq!(
            state.contest(&league, &mut season(), &[], 1),
            Err(RulesError::ContestTables)
        );
        let eleven = [table(&all, 0); CONTEST_TABLES + 1];
        assert_eq!(
            state.contest(&league, &mut season(), &eleven, 1),
            Err(RulesError::ContestTables)
        );
    }

    #[test]
    fn a_contest_s_ties_at_its_build_are_drawn_from_its_seed() {
        let all = rows(&COUNTS);
        let entrants = [place(0, 1), place(0, 4), place(1, 1), place(1, 2)];
        let league = league(
            3,
            Some(spec(&[play_off(
                PlayOffKind::Title,
                0,
                &entrants,
                &[0, 1, 2, 3],
            )])),
        );
        let tables = [table(&all, 0), table(&all, 1)];
        let contest = Knockouts::default()
            .contest(&league, &mut season(), &tables, 0)
            .expect("sound")
            .expect("its entrants");
        let teams: Vec<u16> = contest
            .entrants()
            .iter()
            .map(|entrant| entrant.team)
            .collect();
        let mut draw = contest.draw(7, &teams);
        let seed = teams.iter().fold(7u32, |seed, &team| {
            seed.wrapping_mul(31).wrapping_add(u32::from(team))
        });
        assert_eq!(draw.rng, seed);
        assert_eq!(draw.tie(-1, 0, 1, 0, 0), -1, "no entrant");
        assert_eq!(draw.tie(0, 4, 1, 0, 0), 0);
        assert_eq!(draw.rng, seed, "nothing drawn");
        let ties = Ties {
            tables: &contest.tables,
            by_record: false,
        };
        for (legs, (a, b)) in [(TieLegs::One, (2, 1)), (TieLegs::Series, (0, 3))] {
            let mut rng = draw.rng;
            let pair = (contest.clubs[a], contest.clubs[b]);
            let won = if legs == TieLegs::Series {
                ties.series(&mut rng, pair, TieLevel::Better)
            } else {
                ties.tie(&mut rng, pair, legs, TieHost::Listed, TieLevel::Better)
            };
            let (a, b) = (i32::try_from(a).expect("4"), i32::try_from(b).expect("4"));
            let expected = if won == pair.0 { a } else { b };
            assert_eq!(draw.tie(a, b, legs.into(), 0, 0), expected);
            assert_eq!(draw.rng, rng);
        }
    }
}
