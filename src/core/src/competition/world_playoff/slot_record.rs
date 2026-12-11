//! The career club's contest's record for the career's slot 4 (upstream src/world_playoff.c
//! `make_record`, `bracket_size`, `WorldPlayoff_RestoreSlot`): a cup record headed as the
//! world's header play-off (its weeks, its substitutes), its clubs as listed (no draw), no away
//! goals, its places the bracket's, its rounds' rules and names the contest's kind's.

use openswos_world_rules_resource::{ContestNames, PlayoffContests, PlayoffLeague};

use super::build::contest_names;
use super::knockout::{game_rule, games};
use super::league_end::LevelNames;
use super::play::PlayOff;
use super::state::{ContestKind, ENTRANTS, PlayoffState};
use crate::competition::cup::CupRecord;

/// A cup record's rounds' rules (`roundRuleFlags[6]`): a part's game rounds' at most.
const ROUND_RULES: usize = 6;

/// The contest's draw: its clubs paired as listed (`seedReorderFlag` 1).
const SEEDS_KEPT: i8 = 1;

/// Its rounds' captions' base (`roundStringBase` 1).
const ROUND_NAMES_FROM: i8 = 1;

/// The lower tier's play-off's places: its 28 clubs in a bracket of 64 (the byes and the
/// fillers after each round's real ties).
const LOWER_BRACKET: i32 = 64;

/// The upper tier's play-off's rounds' rules: the 5th v the 8th and the 6th v the 7th single
/// with extra time; the semi-finals and the final two legs (the final's extra time and
/// penalties the next round's arrangement's).
const UPPER_PLAY_OFF_RULES: [u8; 3] = [0x10, 0x80, 0x80];

/// The lower tier's: its group rounds single (level, the better placed through), its national
/// rounds two legs (level, the seed), its Final Four two legs with extra time and penalties.
const LOWER_PLAY_OFF_RULES: [u8; 6] = [0x00, 0x00, 0x80, 0x80, 0x94, 0x94];

/// The upper tier's play-out's round: two legs, extra time and penalties (level on points).
const PLAY_OUT_PENALTIES: u8 = 0x94;

/// Two legs alone (the 16th clear).
const PLAY_OUT_LEGS: u8 = 0x80;

/// A spec round's legs of two: two days of a part's weeks (a leg a week).
const TWO_LEGS: u8 = 2;

/// The contest's record for slot 4.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContestRecord {
    /// The cup record.
    pub record: CupRecord,
    /// Its names: long, short.
    pub names: [String; 2],
    /// The country before its name (`teamNumber`): the career club's file's.
    pub country: u8,
    /// Its clubs as listed (`teamSeedList`: the entrants', [`ENTRANTS`] at most), `{file,
    /// ordinal}` words, the file high.
    pub teams: Vec<u16>,
}

/// What the record reads besides the contest's state.
#[derive(Debug, Clone, Copy)]
pub struct RecordFacts<'a> {
    /// The world's header play-off's record (`_div1Playoffs`: its weeks, its substitutes).
    pub header: &'a CupRecord,
    /// The contest's play-off (its competition id, its spec).
    pub play_off: &'a PlayOff<'a>,
    /// The world's contests (their names).
    pub contests: &'a PlayoffContests,
    /// The group contests' names the session holds.
    pub level_names: &'a LevelNames,
    /// The career club's file's country (`World_FileCountry`).
    pub country: u8,
}

impl PlayoffState {
    /// The contest's places (`bracket_size`): a spec's the halving bracket of its part's game
    /// rounds (`games` the spec's, none for none: its entrants), doubled to its entrants; the
    /// lower tier's 64; another's its entrants.
    fn bracket(&self, games: Option<u8>) -> i32 {
        let count = i32::from(self.count);
        match self.kind {
            Some(ContestKind::Spec) => {
                // A part starting past its end (no build makes one): one place, doubled.
                let mut size = games.map_or(count, |games| {
                    1 << self.part_end_of(games).saturating_sub(self.first_game)
                });
                while size < count {
                    size <<= 1;
                }
                size
            }
            Some(ContestKind::LowerPlayOff) => LOWER_BRACKET,
            Some(
                ContestKind::UpperPlayOff
                | ContestKind::UpperPlayOut
                | ContestKind::GroupTie
                | ContestKind::Placement
                | ContestKind::Groups,
            )
            | None => count,
        }
    }

    /// The contest's record (`make_record`): headed as `facts`' header play-off (its weeks,
    /// its substitutes), the world's knockouts' competition id, the career club's country before
    /// its name, its clubs as listed, its places the bracket's, no away goals, its rounds'
    /// captions from 1. Its rounds' rules and names its kind's: the upper tier's play-off's and
    /// the lower tier's fixed, a placement play-off's two rounds' and a group's play-out's
    /// round's its own (their names the session's `level_names`), a spec's each game round's
    /// of its part (six at most; a contest of its own weeks dated from its week, a leg a week;
    /// its rounds forced where the bracket is wider than its part's; its names `knockout`),
    /// the upper tier's play-out's (another's) two legs, with extra time and penalties when
    /// level on points.
    #[must_use]
    pub fn record(&self, facts: &RecordFacts<'_>, knockout: &ContestNames) -> ContestRecord {
        let RecordFacts {
            header,
            play_off,
            contests,
            level_names,
            country,
        } = *facts;
        let spec_games = play_off
            .spec
            .and_then(|spec| games(spec).map(|games| (spec, games)));
        let game_count = spec_games
            .as_ref()
            .map(|(_, games)| u8::try_from(games.len()).expect("12 game rounds"));
        let bracket = self.bracket(game_count);
        let mut record = CupRecord {
            comp_id: play_off.knockout_id,
            begin_month: header.begin_month,
            end_month: header.end_month,
            seed_reorder: SEEDS_KEPT,
            num_rounds_override: 0,
            // Faithful to the original: the places kept as a byte.
            teams: i8::from_le_bytes([bracket.to_le_bytes()[0]]),
            away_goals_mode: 0,
            substitutes: header.substitutes,
            round_string_base: ROUND_NAMES_FROM,
            round_rules: Vec::new(),
        };
        let [name, short] = self.names(contests, level_names, knockout);
        let rules = match self.kind {
            Some(ContestKind::UpperPlayOff) => UPPER_PLAY_OFF_RULES.to_vec(),
            Some(ContestKind::LowerPlayOff) => LOWER_PLAY_OFF_RULES.to_vec(),
            Some(ContestKind::Placement) => vec![self.rules, self.final_rules],
            Some(ContestKind::Spec) => {
                let mut rules = Vec::new();
                let mut days = 0;
                let end = game_count.map_or(0, |games| self.part_end_of(games));
                let part = end.saturating_sub(self.first_game);
                if let Some((spec, games)) = &spec_games {
                    let first = usize::from(self.first_game);
                    for game in games
                        .iter()
                        .skip(first)
                        .take(usize::from(part).min(ROUND_RULES))
                    {
                        let Some((legs, rule)) = game_rule(spec, game.round) else {
                            break;
                        };
                        rules.push(rule);
                        days += if legs == TWO_LEGS { 2 } else { 1 };
                    }
                    if bracket != 1 << part {
                        record.num_rounds_override = part.cast_signed();
                    }
                }
                if self.week != 0 {
                    record.begin_month = self.week.cast_signed();
                    let last = i32::from(self.week) + days - 1;
                    // Faithful to the original: the week kept as a byte.
                    record.end_month = i8::from_le_bytes([last.to_le_bytes()[0]]);
                }
                rules
            }
            Some(ContestKind::GroupTie) => vec![self.rules],
            Some(ContestKind::UpperPlayOut | ContestKind::Groups) | None => {
                vec![if self.penalties != 0 {
                    PLAY_OUT_PENALTIES
                } else {
                    PLAY_OUT_LEGS
                }]
            }
        };
        record.round_rules = rules;
        record.round_rules.resize(ROUND_RULES, 0);
        let listed = usize::from(self.count).min(ENTRANTS);
        ContestRecord {
            record,
            names: [name.clone(), short.clone()],
            country,
            teams: self.entrants[..listed]
                .iter()
                .map(|entrant| entrant.team)
                .collect(),
        }
    }

    /// The record's names, long and short, its kind's (`make_record`'s `name[0]`, `name[1]`): the
    /// world's `contests`' tiers' play-off's and play-out's, a placement play-off's and a group's
    /// play-out's the session's `level_names` and the contests' short ones, a spec's `knockout`.
    #[must_use]
    pub fn names<'a>(
        &self,
        contests: &'a PlayoffContests,
        level_names: &'a LevelNames,
        knockout: &'a ContestNames,
    ) -> [&'a String; 2] {
        match self.kind {
            Some(ContestKind::UpperPlayOff) => [
                &contests.upper_play_off.name,
                &contests.upper_play_off.short,
            ],
            Some(ContestKind::LowerPlayOff) => [
                &contests.lower_play_off.name,
                &contests.lower_play_off.short,
            ],
            Some(ContestKind::Placement) => {
                [&level_names.placement, &contests.group_placement.short]
            }
            Some(ContestKind::Spec) => [&knockout.name, &knockout.short],
            Some(ContestKind::GroupTie) => [&level_names.play_out, &contests.group_play_out.short],
            Some(ContestKind::UpperPlayOut | ContestKind::Groups) | None => [
                &contests.upper_play_out.name,
                &contests.upper_play_out.short,
            ],
        }
    }

    /// The record a loaded career's slot 4 gets back (`WorldPlayoff_RestoreSlot`): none for no
    /// contest or a group contest (slot 3's); a spec's names its play-off's again in its league's
    /// file `data` (`k_names`, into `knockout`: the world's default when it names none), then
    /// the record as [`Self::record`] makes it.
    #[must_use]
    pub fn restore_slot(
        &self,
        facts: &RecordFacts<'_>,
        data: Option<&PlayoffLeague>,
        knockout: &mut ContestNames,
    ) -> Option<ContestRecord> {
        match self.kind {
            None | Some(ContestKind::Groups) => return None,
            Some(ContestKind::Spec) => {
                *knockout = contest_names(data, self.play_off, &facts.contests.default_names);
            }
            Some(
                ContestKind::UpperPlayOff
                | ContestKind::UpperPlayOut
                | ContestKind::LowerPlayOff
                | ContestKind::GroupTie
                | ContestKind::Placement,
            ) => {}
        }
        Some(self.record(facts, knockout))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::competition::world_playoff::build::tests::Career;
    use crate::competition::world_playoff::knockout::tests::{contest, spec};
    use crate::competition::world_playoff::league_end::tests::contests;
    use crate::competition::world_playoff::play::tests::{KNOCKOUT, play_off};

    /// The career club's file's country.
    const COUNTRY: u8 = 20;

    /// The header play-off's weeks.
    const WEEKS: [i8; 2] = [60, 70];

    /// Its substitutes and a win's points.
    const SUBSTITUTES: u8 = 0x52;

    /// The header play-off's record of the tests.
    fn header() -> CupRecord {
        CupRecord {
            comp_id: 9,
            begin_month: WEEKS[0],
            end_month: WEEKS[1],
            seed_reorder: 0,
            num_rounds_override: 3,
            teams: 8,
            away_goals_mode: 1,
            substitutes: SUBSTITUTES,
            round_string_base: 0,
            round_rules: vec![0x84, 0x84],
        }
    }

    /// The group contests' names held.
    fn level_names() -> LevelNames {
        LevelNames {
            play_out: "PLAY-OUT SERIE C".to_owned(),
            placement: "PLAY-OFF SERIE D".to_owned(),
        }
    }

    /// A knockout's names held.
    fn knockout() -> ContestNames {
        ContestNames {
            name: "SEMI-FINALS".to_owned(),
            short: "SEMIS".to_owned(),
        }
    }

    /// `state`'s record, its play-off's spec `spec`.
    fn recorded(state: &PlayoffState, spec: Option<&[u8]>) -> ContestRecord {
        let header = header();
        let play_off = play_off(spec, None);
        let contests = contests();
        let level_names = level_names();
        let facts = RecordFacts {
            header: &header,
            play_off: &play_off,
            contests: &contests,
            level_names: &level_names,
            country: COUNTRY,
        };
        state.record(&facts, &knockout())
    }

    /// A contest of `count` entrants of kind `kind`.
    fn of(kind: ContestKind, count: u8) -> PlayoffState {
        PlayoffState {
            kind: Some(kind),
            ..contest(count)
        }
    }

    /// The rules of a record: `rules` then 0s.
    fn rules(rules: &[u8]) -> Vec<u8> {
        let mut all = rules.to_vec();
        all.resize(ROUND_RULES, 0);
        all
    }

    /// Quarter-finals of two legs (extra time and penalties), semi-finals of one (penalties),
    /// a final best of three.
    fn eight() -> Vec<u8> {
        spec(
            8,
            &[
                (&[0, 7, 1, 6, 2, 5, 3, 4], 2, 1, 1, 0, 0),
                (&[0x80, 0x83, 0x81, 0x82], 1, 1, 3, 0, 0),
                (&[0x84, 0x85], 3, 1, 0, 0, 0),
            ],
        )
    }

    #[test]
    fn a_fixed_contest_s_record_is_headed_as_the_header_s_with_its_kind_s_rules() {
        let record = recorded(&of(ContestKind::UpperPlayOff, 8), None);
        assert_eq!(
            record.record,
            CupRecord {
                comp_id: KNOCKOUT,
                begin_month: WEEKS[0],
                end_month: WEEKS[1],
                seed_reorder: 1,
                num_rounds_override: 0,
                teams: 8,
                away_goals_mode: 0,
                substitutes: SUBSTITUTES,
                round_string_base: 1,
                round_rules: rules(&[0x10, 0x80, 0x80]),
            }
        );
        assert_eq!(record.names, ["PLAY-OFF SERIE B", "PLAY-OFF"]);
        assert_eq!(record.country, COUNTRY);
        let teams: Vec<u16> = (0..8).map(|n| 0x0100 + n).collect();
        assert_eq!(record.teams, teams);
        let record = recorded(&of(ContestKind::LowerPlayOff, 28), None);
        assert_eq!(record.record.teams, 64);
        assert_eq!(
            record.record.round_rules,
            rules(&[0, 0, 0x80, 0x80, 0x94, 0x94])
        );
        assert_eq!(record.names, ["PLAY-OFF SERIE C", "PLAY-OFF"]);
        assert_eq!(record.teams.len(), 28);
        let mut state = of(ContestKind::UpperPlayOut, 2);
        let record = recorded(&state, None);
        assert_eq!(record.record.round_rules, rules(&[0x80]));
        assert_eq!(record.names, ["PLAY-OUT SERIE B", "PLAY-OUT"]);
        state.penalties = 1;
        assert_eq!(recorded(&state, None).record.round_rules, rules(&[0x94]));
        state.kind = None;
        assert_eq!(
            recorded(&state, None).names,
            ["PLAY-OUT SERIE B", "PLAY-OUT"]
        );
    }

    #[test]
    fn a_group_s_contest_takes_its_rules_and_the_names_held() {
        let mut state = of(ContestKind::GroupTie, 2);
        state.rules = 0x94;
        state.final_rules = 0x10;
        let record = recorded(&state, None);
        assert_eq!(record.record.round_rules, rules(&[0x94]));
        assert_eq!(record.names, ["PLAY-OUT SERIE C", "PLAY-OUT"]);
        state.kind = Some(ContestKind::Placement);
        state.count = 4;
        let record = recorded(&state, None);
        assert_eq!(record.record.round_rules, rules(&[0x94, 0x10]));
        assert_eq!(record.names, ["PLAY-OFF SERIE D", "PLAY-OFF"]);
        assert_eq!((record.record.teams, record.teams.len()), (4, 4));
    }

    #[test]
    fn a_spec_s_record_rules_its_part_s_game_rounds_and_dates_its_own_weeks() {
        let eight = eight();
        let mut state = contest(8);
        let record = recorded(&state, Some(&eight));
        assert_eq!(
            record.record.round_rules,
            rules(&[0x94, 0x04, 0x00, 0x00, 0x00])
        );
        assert_eq!(
            (record.record.teams, record.record.num_rounds_override),
            (32, 0),
            "five game rounds: 32 places"
        );
        assert_eq!([record.record.begin_month, record.record.end_month], WEEKS);
        assert_eq!(record.names, ["SEMI-FINALS", "SEMIS"]);
        state.week = 80;
        let record = recorded(&state, Some(&eight));
        assert_eq!(
            [record.record.begin_month, record.record.end_month],
            [80, 85],
            "six days"
        );
        state.first_game = 1;
        state.part_end = 3;
        let record = recorded(&state, Some(&eight));
        assert_eq!(record.record.round_rules, rules(&[0x04, 0x00]));
        assert_eq!(
            (record.record.teams, record.record.num_rounds_override),
            (8, 2),
            "two rounds in a bracket of its eight"
        );
        assert_eq!(
            [record.record.begin_month, record.record.end_month],
            [80, 81]
        );
        state.week = 250;
        state.first_game = 0;
        state.part_end = 0;
        let record = recorded(&state, Some(&eight));
        assert_eq!(
            [record.record.begin_month, record.record.end_month],
            [-6, -1],
            "kept as bytes"
        );
        state.part_end = 0;
        state.week = 0;
        let record = recorded(&state, None);
        assert_eq!(
            (record.record.teams, record.record.round_rules.clone()),
            (8, rules(&[])),
            "no spec: its entrants"
        );
    }

    #[test]
    fn a_loaded_career_s_slot_gets_its_contest_s_record_back() {
        let career = Career::new(&[eight()], &["", "SECOND"], 0);
        let header = header();
        let spec = eight();
        let play_off = play_off(Some(&spec), None);
        let contests = contests();
        let level_names = level_names();
        let facts = RecordFacts {
            header: &header,
            play_off: &play_off,
            contests: &contests,
            level_names: &level_names,
            country: COUNTRY,
        };
        let mut names = knockout();
        let mut state = contest(8);
        state.play_off = 1;
        let record = state
            .restore_slot(&facts, Some(career.rules.data()), &mut names)
            .expect("a knockout");
        assert_eq!(names.name, "SECOND");
        assert_eq!(record, state.record(&facts, &names));
        state.play_off = 0;
        let record = state
            .restore_slot(&facts, Some(career.rules.data()), &mut names)
            .expect("a knockout");
        assert_eq!(
            record.names,
            ["PLAY-OFF", "PLAY-OFF"],
            "no name: the default"
        );
        let mut names = knockout();
        let fixed = of(ContestKind::UpperPlayOff, 8);
        let record = fixed.restore_slot(&facts, None, &mut names);
        assert_eq!(record, Some(fixed.record(&facts, &names)));
        assert_eq!(names, knockout(), "the names kept");
        for kind in [None, Some(ContestKind::Groups)] {
            let state = PlayoffState { kind, ..contest(8) };
            assert_eq!(state.restore_slot(&facts, None, &mut names), None);
        }
    }
}
