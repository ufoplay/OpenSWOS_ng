//! The contest's titles in the career's season record (upstream src/world_playoff.c
//! `WorldPlayoff_StageWins`, the lines of `WorldPlayoff_RecordLines`, `WorldPlayoff_TitleWon`,
//! `WorldPlayoff_IsTitleLine`; their `k_playoffs`, `k_name`, `same_text`; the Mod's gplay.c
//! `gp_stwins_c`): what the career club won of its league after the league this season (a title
//! play-off, a stage title, a group contest) and the places it reached in the others, from the
//! stage titles decided before and the contest still under way; the world's Super Cups' lines
//! after them. The career writes the lines into the season's record
//! (`career::record_lines`).

use super::build::{STAGE_AT, STAGE_MASK};
use super::knockout::RESULT_WINNERS;
use super::queries::spec_of;
use super::state::{ContestKind, PlayoffState, STAGES, StageTitle, StageTitles};
use crate::competition::league_playoffs::PlayoffRules;
use crate::world::World;

/// A play-off's kind (its spec's first byte): a title play-off's (`SR_KIND_TITLE`), a place in
/// Europe's (`SR_KIND_CONTINENTAL`), a promedio's (`SR_KIND_PROMEDIO`), a stage title's
/// (`SR_KIND_STAGE`).
const TITLE_KIND: u8 = 5;

/// See [`TITLE_KIND`].
const CONTINENTAL_KIND: u8 = 6;

/// See [`TITLE_KIND`].
const PROMEDIO_KIND: u8 = 7;

/// See [`TITLE_KIND`].
const STAGE_KIND: u8 = 8;

/// A stage title's play-off's division in its stage's byte (`s[3] >> 2`).
const DIVISION_SHIFT: u8 = 2;

/// The division's bits the combined lines read (`wd & 3`).
const DIVISION_MASK: u8 = 3;

/// The combined lines of a division (`8 * division`): one for each mask of the three stages.
const COMBINED_PER_DIVISION: usize = 8;

/// The combined lines read (`m < 32`).
const COMBINED_LINES: usize = 32;

/// The lines a season's titles give at most (`rln[4]`).
const MOST_LINES: usize = 4;

/// A season record's line a title of the league gives: its competition's name, the club's
/// result's code there ([`RESULT_WINNERS`] won).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RecordLine<'a> {
    /// The competition's name.
    pub name: &'a str,
    /// The club's result's code.
    pub code: i8,
}

/// What the contest's titles read of the career: the world (its leagues' play-off rules), the
/// career club's team word (`_selTeamNumber`) and its team file's country
/// (`World_FileCountry(_careerTeam.team.countryNumber)`), the world's seasons ended
/// (`g_worldCups.seasons`), the stage titles (`g_worldStageTitle`).
#[derive(Debug, Clone, Copy)]
pub struct TitlesRead<'a> {
    /// The world.
    pub world: &'a World,
    /// The career club's team word.
    pub club: u16,
    /// Its team file's country.
    pub country: u8,
    /// The world's seasons ended.
    pub seasons: u8,
    /// The stage titles.
    pub titles: &'a StageTitles,
}

impl TitlesRead<'_> {
    /// The season under way, the world's seasons ended + 1.
    fn season(&self) -> u8 {
        self.seasons.wrapping_add(1)
    }

    /// Stage title `title` decided this season with its play-off's name (`pidx1`).
    fn decided(&self, title: &StageTitle) -> bool {
        title.season == self.season() && title.done != 0 && title.play_off != 0
    }
}

/// Country `country`'s league's play-off rules (`k_playoffs`), none for none. Faithful to the
/// original: of two of one country the first (the rules library's `playoffs_of` the last).
fn playoffs_of(world: &World, country: u8) -> Option<&PlayoffRules> {
    world
        .play_off_rules()
        .iter()
        .find(|rules| rules.country().0 == country)
}

/// Play-off `play_off`'s record line (`record`) or name (`k_name`): none for no rules, a
/// play-off past them, none given. The data keeps a record line for each of a league's
/// play-offs (none for none) and a name for each (empty for none).
fn name_of(rules: Option<&PlayoffRules>, play_off: i32, record: bool) -> Option<&str> {
    let texts = rules?
        .data()
        .play_offs
        .get(usize::try_from(play_off).ok()?)?;
    if record {
        texts.record.as_deref()
    } else {
        Some(texts.name.as_str()).filter(|name| !name.is_empty())
    }
}

/// A spec's kind and its stage title's byte (`s[0]`, `s[3]`), none for a spec too short.
fn kind_and_stage(spec: &[u8]) -> (Option<u8>, Option<u8>) {
    (spec.first().copied(), spec.get(STAGE_AT).copied())
}

/// The lines in the record's order (`RL_ADD`): the won ones first, in turn, the rest after; at
/// most [`MOST_LINES`], a line of no name none.
#[derive(Debug, Default)]
struct Lines<'a> {
    /// The lines.
    lines: Vec<RecordLine<'a>>,
    /// The won ones (at the front).
    won: usize,
}

impl<'a> Lines<'a> {
    /// Line `name` of code `code` added.
    fn add(&mut self, name: Option<&'a str>, code: i8) {
        let Some(name) = name else {
            return;
        };
        if self.lines.len() >= MOST_LINES {
            return;
        }
        let line = RecordLine { name, code };
        if code == RESULT_WINNERS {
            self.lines.insert(self.won, line);
            self.won += 1;
        } else {
            self.lines.push(line);
        }
    }
}

impl PlayoffState {
    /// A contest of this season of the kinds that give the record a line: a spec's, or
    /// (`groups`) a group contest's too.
    fn this_seasons(&self, read: &TitlesRead<'_>, groups: bool) -> bool {
        let kind = match self.kind {
            Some(ContestKind::Spec) => true,
            Some(ContestKind::Groups) => groups,
            Some(
                ContestKind::UpperPlayOut
                | ContestKind::UpperPlayOff
                | ContestKind::GroupTie
                | ContestKind::LowerPlayOff
                | ContestKind::Placement,
            )
            | None => false,
        };
        kind && self.season == read.season()
    }

    /// The contest's play-off's spec (`k_spec`), none for none.
    fn spec_in<'w>(&self, world: &'w World) -> Option<&'w [u8]> {
        spec_of(world, self.country, i32::from(self.play_off))
    }

    /// A group contest's final won by the career club (`tw[0]` its entrant).
    fn groups_won(&self, club: u16) -> bool {
        let winner = self.results[0].winner;
        winner < self.count && self.team(winner) == Some(club)
    }

    /// The stage titles the career club won this season (`WorldPlayoff_StageWins`): those
    /// decided before (but the stage of the stage knockout under way), and that knockout won.
    #[must_use]
    pub fn stage_wins(&self, read: &TitlesRead<'_>) -> i32 {
        let spec = self
            .this_seasons(read, false)
            .then(|| self.spec_in(read.world))
            .flatten();
        let stage = spec.and_then(|spec| match kind_and_stage(spec) {
            (Some(STAGE_KIND), Some(byte)) => Some(byte & STAGE_MASK),
            _ => None,
        });
        let mut wins = 0;
        for (index, title) in read.titles.iter().enumerate().take(STAGES) {
            if stage.is_some_and(|stage| usize::from(stage) == index) || !read.decided(title) {
                continue;
            }
            wins += i32::from(title.club_result == RESULT_WINNERS);
        }
        if let (Some(spec), Some(_)) = (spec, stage)
            && self.club_result(spec, read.club) == RESULT_WINNERS
        {
            wins += 1;
        }
        wins
    }

    /// Whether the career club won a title of its league after the league this season
    /// (`WorldPlayoff_TitleWon`): a stage title decided, or the contest under way's title play-off,
    /// stage knockout or group contest won. The caller is a club's career (`_gameType` 4).
    #[must_use]
    pub fn title_won(&self, read: &TitlesRead<'_>) -> bool {
        if read
            .titles
            .iter()
            .any(|title| read.decided(title) && title.club_result == RESULT_WINNERS)
        {
            return true;
        }
        if !self.this_seasons(read, true) {
            return false;
        }
        if self.kind == Some(ContestKind::Groups) {
            return self.groups_won(read.club);
        }
        self.spec_in(read.world).is_some_and(|spec| {
            matches!(kind_and_stage(spec).0, Some(TITLE_KIND | STAGE_KIND))
                && self.club_result(spec, read.club) == RESULT_WINNERS
        })
    }

    /// The season record's lines of the career club's league's titles this season (the lines of
    /// `WorldPlayoff_RecordLines`): each stage title decided before it was in (but the stage
    /// knockout's under way), the contest under way's (a group contest's won, a title
    /// play-off's or a stage knockout's reached), the stage titles won together as their
    /// combined line when the league has one, then the world's Super Cups' lines won
    /// (`super_cups`: the national one's, the UEFA one's; `SuperCup_RecordLine`). The won ones
    /// first, four at most. The caller is a club's career (`_gameType` 4).
    #[must_use]
    pub fn record_lines<'a>(
        &self,
        read: &TitlesRead<'a>,
        super_cups: [Option<&'a str>; 2],
    ) -> Vec<RecordLine<'a>> {
        let world = read.world;
        let live = self.this_seasons(read, true);
        let rules = playoffs_of(world, if live { self.country } else { read.country });
        let spec = live.then(|| self.spec_in(world)).flatten();
        let mut lines = Lines::default();
        let (mut stage, mut division) = (None, 0u8);
        if self.kind == Some(ContestKind::Spec)
            && let Some((Some(STAGE_KIND), Some(byte))) = spec.map(kind_and_stage)
        {
            stage = Some(byte & STAGE_MASK);
            division = byte >> DIVISION_SHIFT;
        }
        let mut won = [None; STAGES];
        if let Some(rules) = rules {
            for (index, title) in read.titles.iter().enumerate().take(STAGES) {
                if stage.is_some_and(|stage| usize::from(stage) == index)
                    || !read.decided(title)
                    || title.club_result == 0
                {
                    continue;
                }
                let play_off = i32::from(title.play_off) - 1;
                let name = name_of(Some(rules), play_off, false);
                if title.club_result == RESULT_WINNERS {
                    won[index] = Some(name);
                    if let Some((Some(STAGE_KIND), Some(byte))) =
                        spec_of(world, rules.country().0, play_off).map(kind_and_stage)
                    {
                        division = byte >> DIVISION_SHIFT;
                    }
                } else {
                    lines.add(name, title.club_result);
                }
            }
        }
        let play_off = i32::from(self.play_off);
        let mut contest = None;
        if live && self.kind == Some(ContestKind::Groups) {
            if self.groups_won(read.club) {
                contest = Some((name_of(rules, play_off, true), RESULT_WINNERS));
            }
        } else if let Some(spec) = spec
            && let kind @ Some(TITLE_KIND | STAGE_KIND) = kind_and_stage(spec).0
        {
            let result = self.club_result(spec, read.club);
            match stage.map(usize::from) {
                Some(index)
                    if result == RESULT_WINNERS && kind == Some(STAGE_KIND) && index < STAGES =>
                {
                    won[index] = Some(name_of(rules, play_off, false));
                }
                Some(_) | None if result != 0 => {
                    let record = result == RESULT_WINNERS && kind == Some(TITLE_KIND);
                    contest = Some((name_of(rules, play_off, record), result));
                }
                Some(_) | None => {}
            }
        }
        let mask: usize = won
            .iter()
            .enumerate()
            .filter(|(_, name)| name.is_some())
            .map(|(index, _)| 1 << index)
            .sum();
        let combined = rules
            .and_then(|rules| rules.data().combined.as_ref())
            .and_then(|combined| {
                let at = mask + COMBINED_PER_DIVISION * usize::from(division & DIVISION_MASK);
                combined.get(at)?.as_deref()
            });
        if mask & mask.wrapping_sub(1) != 0
            && let Some(combined) = combined
        {
            lines.add(Some(combined), RESULT_WINNERS);
        } else {
            for name in won.into_iter().flatten() {
                lines.add(name, RESULT_WINNERS);
            }
        }
        if let Some((name, code)) = contest {
            lines.add(name, code);
        }
        for line in super_cups {
            lines.add(line, RESULT_WINNERS);
        }
        lines.lines
    }
}

/// Whether `line` is a season record's line of a title of `country`'s league won after the
/// league (`WorldPlayoff_IsTitleLine`): a play-off's record line or name (not a place in
/// Europe's or a promedio's), or a combined line of its stage titles; never an empty line.
#[must_use]
pub fn is_title_line(world: &World, country: u8, line: &[u8]) -> bool {
    let Some(rules) = playoffs_of(world, country) else {
        return false;
    };
    if line.is_empty() {
        return false;
    }
    let titled = rules
        .data()
        .play_offs
        .iter()
        .enumerate()
        .any(|(index, texts)| {
            let play_off = i32::try_from(index).unwrap_or(i32::MAX);
            let kind = spec_of(world, rules.country().0, play_off).and_then(|spec| spec.first());
            if matches!(kind, Some(&(CONTINENTAL_KIND | PROMEDIO_KIND))) {
                return false;
            }
            texts
                .record
                .as_deref()
                .is_some_and(|record| record.as_bytes() == line)
                || texts.name.as_bytes() == line
        });
    titled
        || rules.data().combined.as_ref().is_some_and(|combined| {
            combined
                .iter()
                .take(COMBINED_LINES)
                .flatten()
                .any(|combined| combined.as_bytes() == line)
        })
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource as rules_file;

    use super::super::knockout::tests::contest;
    use super::*;
    use crate::competition::world_playoff::{
        RESULT_FINALIST, RESULT_QUARTER_FINAL, RESULT_SEMI_FINAL, TieResult,
    };
    use crate::fixture::package;

    /// The tests' league's country (team file 0).
    const COUNTRY: u8 = 0;

    /// The career club: the tests' contests' entrant 0.
    const CLUB: u16 = 0x0100;

    /// The world's seasons ended.
    const SEASONS: u8 = 6;

    /// A promotion play-off's kind.
    const PROMOTION_KIND: u8 = 1;

    /// The tests' league's play-offs: Clausura (a stage title, stage 1 of division 2), MLS CUP
    /// (a title), a place in Europe, Apertura (stage 0 of division 2), a promotion.
    const CLAUSURA: u8 = 0;

    /// See [`CLAUSURA`].
    const MLS_CUP: u8 = 1;

    /// See [`CLAUSURA`].
    const EUROPE: u8 = 2;

    /// See [`CLAUSURA`].
    const APERTURA: u8 = 3;

    /// A play-off of `kind` and stage byte `stage`, of 4 entrants: semi-finals 0 v 3 and 1 v 2
    /// (ties 0 and 1), the final (tie 2); no closing 0.
    fn play_off(kind: u8, stage: u8) -> Vec<u8> {
        let mut bytes = vec![kind, 4, 2, stage, 0, 0];
        bytes.extend([0; 16]);
        bytes.extend([2, 1, 1, 0, 0, 0, 0, 3, 1, 2]);
        bytes.extend([1, 1, 1, 0, 0, 0, 0x80, 0x81]);
        bytes
    }

    /// The world of the tests' league: its play-offs, their names (MLS CUP's record line its
    /// own), the Apertura and Clausura won together's line, the Apertura alone's.
    fn world() -> World {
        let spec = [
            play_off(STAGE_KIND, 1 | 2 << DIVISION_SHIFT),
            play_off(TITLE_KIND, 0),
            play_off(CONTINENTAL_KIND, 0),
            play_off(STAGE_KIND, 2 << DIVISION_SHIFT),
            play_off(PROMOTION_KIND, 0),
            vec![0],
        ]
        .concat();
        let texts = |name: &str, record: Option<&str>| rules_file::PlayOffTexts {
            name: name.to_owned(),
            short: name.to_owned(),
            then: None,
            rounds: vec![None; 12],
            record: record.map(str::to_owned),
        };
        let mut combined = vec![None; COMBINED_LINES];
        combined[0b011 + 2 * COMBINED_PER_DIVISION] = Some("APERTURA Y CLAUSURA".to_owned());
        // A line of one stage: never read (a stage won alone is its own line).
        combined[0b001 + 2 * COMBINED_PER_DIVISION] = Some("APERTURA ALONE".to_owned());
        let mut package = package();
        package.rules.league_playoffs = Some(rules_file::LeaguePlayoffs {
            leagues: vec![rules_file::PlayoffLeague {
                country: COUNTRY,
                divisions: 2,
                promoted: vec![0, 1],
                relegated: vec![1, 0],
                fixed_tiers: None,
                spec: Some(spec),
                second_teams: Vec::new(),
                second_top: None,
                second_play_offs: false,
                second_leave_lowest: false,
                play_offs: vec![
                    texts("CLAUSURA", None),
                    texts("MLS CUP", Some("MLS CUP CHAMPIONS")),
                    texts("EUROPE PLAY-OFF", None),
                    texts("APERTURA", None),
                    texts("PROMOTION", None),
                ],
                combined: Some(combined),
                winners: Vec::new(),
                promedio: Vec::new(),
            }],
            contests: None,
        });
        World::from_package(&package).expect("a valid world")
    }

    /// What the titles read: the club of the tests' league, `titles`.
    fn read<'a>(world: &'a World, titles: &'a StageTitles) -> TitlesRead<'a> {
        TitlesRead {
            world,
            club: CLUB,
            country: COUNTRY,
            seasons: SEASONS,
            titles,
        }
    }

    /// A stage title decided this season of play-off `play_off`, the club's result `result`.
    fn decided(play_off: u8, result: i8) -> StageTitle {
        StageTitle {
            season: SEASONS + 1,
            done: 1,
            teams: [CLUB, 0x0101],
            globals: [200, 201],
            club_result: result,
            play_off: play_off + 1,
        }
    }

    /// This season's contest of play-off `play_off`, its final's winner `winner` over `loser`.
    fn under_way(play_off: u8, (winner, loser): (u8, u8)) -> PlayoffState {
        let mut state = contest(4);
        state.country = COUNTRY;
        state.play_off = play_off;
        state.season = SEASONS + 1;
        state.results[2] = TieResult {
            winner,
            loser,
            series: 0,
        };
        state
    }

    /// The lines `names` and `codes`, in turn.
    fn lines<'a>(lines: &[(&'a str, i8)]) -> Vec<RecordLine<'a>> {
        lines
            .iter()
            .map(|&(name, code)| RecordLine { name, code })
            .collect()
    }

    #[test]
    fn the_stage_titles_won_are_those_decided_and_the_knockout_under_way() {
        let world = world();
        let mut titles = StageTitles::default();
        titles[0] = decided(APERTURA, RESULT_WINNERS);
        titles[1] = decided(CLAUSURA, RESULT_FINALIST);
        titles[2] = decided(MLS_CUP, RESULT_WINNERS);
        let none = PlayoffState::default();
        assert_eq!(none.stage_wins(&read(&world, &titles)), 2);
        titles[2].season = SEASONS;
        assert_eq!(
            none.stage_wins(&read(&world, &titles)),
            1,
            "a past season's"
        );
        titles[0].play_off = 0;
        assert_eq!(none.stage_wins(&read(&world, &titles)), 0, "no play-off's");
        // The Clausura's knockout under way, won: its stage's title decided before not counted.
        titles[0] = decided(APERTURA, RESULT_WINNERS);
        titles[1] = decided(CLAUSURA, RESULT_WINNERS);
        let won = under_way(CLAUSURA, (0, 1));
        assert_eq!(won.stage_wins(&read(&world, &titles)), 2);
        let lost = under_way(CLAUSURA, (1, 0));
        assert_eq!(lost.stage_wins(&read(&world, &titles)), 1);
        // A title play-off under way is no stage.
        assert_eq!(
            under_way(MLS_CUP, (0, 1)).stage_wins(&read(&world, &titles)),
            2
        );
    }

    #[test]
    fn a_title_won_is_a_stage_title_decided_or_the_contest_under_way_won() {
        let world = world();
        let mut titles = StageTitles::default();
        let none = PlayoffState::default();
        assert!(!none.title_won(&read(&world, &titles)));
        titles[2] = decided(APERTURA, RESULT_WINNERS);
        assert!(none.title_won(&read(&world, &titles)));
        titles[2].done = 0;
        assert!(!none.title_won(&read(&world, &titles)), "not decided");
        let titles = StageTitles::default();
        assert!(under_way(MLS_CUP, (0, 1)).title_won(&read(&world, &titles)));
        assert!(!under_way(CLAUSURA, (3, 0)).title_won(&read(&world, &titles)));
        assert!(under_way(CLAUSURA, (0, 3)).title_won(&read(&world, &titles)));
        assert!(
            !under_way(EUROPE, (0, 1)).title_won(&read(&world, &titles)),
            "a place in Europe is no title"
        );
        let mut past = under_way(MLS_CUP, (0, 1));
        past.season = SEASONS;
        assert!(!past.title_won(&read(&world, &titles)), "a past season's");
        let mut groups = under_way(MLS_CUP, (1, 0));
        groups.kind = Some(ContestKind::Groups);
        groups.results[0].winner = 0;
        assert!(groups.title_won(&read(&world, &titles)), "its final won");
        groups.results[0].winner = 1;
        assert!(!groups.title_won(&read(&world, &titles)));
        groups.results[0].winner = 4;
        assert!(
            !groups.title_won(&read(&world, &titles)),
            "past its entrants"
        );
    }

    #[test]
    fn the_record_lines_are_the_titles_won_first_then_the_places_reached() {
        let world = world();
        let mut titles = StageTitles::default();
        titles[0] = decided(MLS_CUP, RESULT_SEMI_FINAL);
        titles[1] = decided(APERTURA, RESULT_WINNERS);
        let none = PlayoffState::default();
        assert_eq!(
            none.record_lines(&read(&world, &titles), [Some("SUPER CUP"), None]),
            lines(&[
                ("APERTURA", RESULT_WINNERS),
                ("SUPER CUP", RESULT_WINNERS),
                ("MLS CUP", RESULT_SEMI_FINAL)
            ])
        );
        // The club not in a decided title: no line.
        titles[0].club_result = 0;
        assert_eq!(
            none.record_lines(&read(&world, &titles), [None, None]),
            lines(&[("APERTURA", RESULT_WINNERS)])
        );
        // Another country's league: none (the club's own read with no contest under way).
        let elsewhere = TitlesRead {
            country: COUNTRY + 1,
            ..read(&world, &titles)
        };
        assert_eq!(none.record_lines(&elsewhere, [None, None]), []);
    }

    #[test]
    fn the_stage_titles_won_together_are_their_combined_line() {
        let world = world();
        let mut titles = StageTitles::default();
        titles[0] = decided(APERTURA, RESULT_WINNERS);
        titles[1] = decided(CLAUSURA, RESULT_WINNERS);
        let none = PlayoffState::default();
        assert_eq!(
            none.record_lines(&read(&world, &titles), [None, Some("UEFA SUPER CUP")]),
            lines(&[
                ("APERTURA Y CLAUSURA", RESULT_WINNERS),
                ("UEFA SUPER CUP", RESULT_WINNERS)
            ])
        );
        // The Clausura's knockout under way and won: with the Apertura's, combined.
        titles[1] = StageTitle::default();
        assert_eq!(
            under_way(CLAUSURA, (0, 1)).record_lines(&read(&world, &titles), [None, None]),
            lines(&[("APERTURA Y CLAUSURA", RESULT_WINNERS)])
        );
        // Lost: the Apertura's line, then the final's.
        assert_eq!(
            under_way(CLAUSURA, (1, 0)).record_lines(&read(&world, &titles), [None, None]),
            lines(&[("APERTURA", RESULT_WINNERS), ("CLAUSURA", RESULT_FINALIST)])
        );
        // No combined line for the stages won: each its own.
        titles[2] = decided(CLAUSURA, RESULT_WINNERS);
        assert_eq!(
            none.record_lines(&read(&world, &titles), [None, None]),
            lines(&[("APERTURA", RESULT_WINNERS), ("CLAUSURA", RESULT_WINNERS)])
        );
    }

    #[test]
    fn the_contest_under_way_gives_its_record_line_won_its_name_else() {
        let world = world();
        let titles = StageTitles::default();
        assert_eq!(
            under_way(MLS_CUP, (0, 1)).record_lines(&read(&world, &titles), [None, None]),
            lines(&[("MLS CUP CHAMPIONS", RESULT_WINNERS)])
        );
        assert_eq!(
            under_way(MLS_CUP, (1, 0)).record_lines(&read(&world, &titles), [None, None]),
            lines(&[("MLS CUP", RESULT_FINALIST)])
        );
        assert_eq!(
            under_way(EUROPE, (0, 1)).record_lines(&read(&world, &titles), [None, None]),
            [],
            "a place in Europe: none"
        );
        let mut groups = under_way(MLS_CUP, (1, 0));
        groups.kind = Some(ContestKind::Groups);
        groups.results[0].winner = 0;
        assert_eq!(
            groups.record_lines(&read(&world, &titles), [None, None]),
            lines(&[("MLS CUP CHAMPIONS", RESULT_WINNERS)])
        );
        groups.play_off = APERTURA;
        assert_eq!(
            groups.record_lines(&read(&world, &titles), [None, None]),
            [],
            "no record line"
        );
    }

    #[test]
    fn the_record_takes_four_lines_at_most() {
        let world = world();
        let mut titles = StageTitles::default();
        titles[0] = decided(MLS_CUP, RESULT_SEMI_FINAL);
        titles[1] = decided(CLAUSURA, RESULT_FINALIST);
        titles[2] = decided(APERTURA, RESULT_QUARTER_FINAL);
        // Faithful to the original: the Super Cups won come last, past the four: left out.
        assert_eq!(
            under_way(MLS_CUP, (1, 0))
                .record_lines(&read(&world, &titles), [Some("SUPER CUP"), Some("UEFA")]),
            lines(&[
                ("MLS CUP", RESULT_SEMI_FINAL),
                ("CLAUSURA", RESULT_FINALIST),
                ("APERTURA", RESULT_QUARTER_FINAL),
                ("MLS CUP", RESULT_FINALIST),
            ])
        );
        titles[0] = decided(MLS_CUP, RESULT_WINNERS);
        assert_eq!(
            PlayoffState::default()
                .record_lines(&read(&world, &titles), [Some("SUPER CUP"), Some("UEFA")]),
            lines(&[
                ("MLS CUP", RESULT_WINNERS),
                ("SUPER CUP", RESULT_WINNERS),
                ("CLAUSURA", RESULT_FINALIST),
                ("APERTURA", RESULT_QUARTER_FINAL),
            ]),
            "a won line before the others, the fifth left out"
        );
    }

    #[test]
    fn a_title_line_is_a_play_offs_name_or_record_or_a_combined_line() {
        let world = world();
        for line in [
            "MLS CUP",
            "MLS CUP CHAMPIONS",
            "APERTURA",
            "APERTURA Y CLAUSURA",
        ] {
            assert!(is_title_line(&world, COUNTRY, line.as_bytes()), "{line}");
        }
        for line in ["EUROPE PLAY-OFF", "MLS", "", "SUPER CUP"] {
            assert!(!is_title_line(&world, COUNTRY, line.as_bytes()), "{line}");
        }
        assert!(
            !is_title_line(&world, COUNTRY + 1, b"MLS CUP"),
            "another league"
        );
    }
}
