//! The career club's next game as a contest of the game's (upstream src/conti_season.c
//! `make_tie`, `round_byte`, `month`, `main_round`, `make_main`, `make_game`,
//! `Conti_SeasonTie`, `Conti_RestoreTie`): a tie of one cup's round, or its cup's main round.

use openswos_world_rules_resource::{
    Confederation, ContinentalCup, ContinentalCups, RoundKind, TieLevel,
};

use super::{ContiSeason, FINAL_NAME, MAIN_INDEX, TIE_INDEX, swapped};
use openswos_competition::conti::{game_month, game_round_byte, main_round};
use openswos_competition::cup::CupRecord;
use openswos_competition::running::TeamBytes;
use openswos_competition::slot_cup::NO_COUNTRY;
use openswos_competition::slot_cup::{BuiltCup, SlotCup};
use openswos_competition::tournament::{SEEDS, STAGES_BYTES, TournamentRecord};

/// A tie's substitutes and a win's points (`subsAndPointsForWin` 0x35).
pub(crate) const TIE_SUBSTITUTES: u8 = 0x35;

/// The weeks from a tie's first leg to its last (`endMonth = begin + 2`).
const TIE_WEEKS: u8 = 2;

/// The knockout rounds a main round's contest keeps at most (`ko[8]`).
const KNOCKOUTS: usize = 8;

/// The knockout stages a group stage's tournament keeps after it (its last four).
const TOURNAMENT_KNOCKOUTS: usize = 4;

/// The knockout rounds a cup's contest plays at most (`nko > 5`: none).
const CUP_KNOCKOUTS: usize = 5;

/// A main round's contest's clubs at most (`n > 32`: none).
const CONTEST_CLUBS: usize = 32;

/// A one-round cup's window: a month (`begin + 8`).
const MONTH_WEEKS: u8 = 8;

/// A late main round's last week after the current one (`now + 3`), its first the next.
const LATE_WEEKS: u8 = 3;

/// A stage's bytes in a tournament's record: its teams, its groups, its teams a group.
const STAGE_BYTES: usize = 3;

/// A cup's round rules a cup's record holds (`roundRuleFlags[6]`).
const CUP_ROUND_RULES: usize = 6;

/// The world's records a main round's contest is made from (upstream `_euroCup`,
/// `_cupWinnersCup`: 96/97's European Cup's and Cup Winners' Cup's).
#[derive(Debug, Clone, Copy)]
pub struct MainTemplates<'a> {
    /// A group stage's tournament's (the European Cup's).
    pub groups: &'a TournamentRecord,
    /// A knockout main round's cup's (the Cup Winners' Cup's).
    pub knockout: &'a CupRecord,
}

/// A contest of the career club's for the European cups' slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContiContest {
    /// A knockout tie of a cup's round ([`TIE_INDEX`]).
    Tie(BuiltCup),
    /// A cup's main round, a group stage and its last four knockout rounds, as a tournament
    /// ([`MAIN_INDEX`]).
    Groups {
        /// Its record, the world's European Cup's rewritten.
        record: TournamentRecord,
        /// Its names: long, short.
        names: [String; 2],
    },
    /// A cup's knockout main round and the rounds after it, as a cup ([`MAIN_INDEX`]).
    Knockout {
        /// Its record, the world's Cup Winners' Cup's rewritten.
        record: CupRecord,
        /// Its names: long, short.
        names: [String; 2],
        /// Its clubs (ours), each tie's host first, 0 past them (`teamSeedList[32]`).
        teams: Vec<u16>,
    },
}

/// Weeks `week` past `weeks`, as the game's signed byte wraps.
const fn weeks_after(week: u8, weeks: u8) -> u8 {
    week.wrapping_add(weeks)
}

/// Our team number's bytes in a record's seeds (`countryNumber`, `teamOrdinal`).
const fn team_bytes(team: u16) -> TeamBytes {
    team.to_be_bytes()
}

/// What is kept of a tie of `cup`'s round `round` made: its cup's final or not, its cup's rank,
/// FIFA's or not (`s_final`, `s_tieRank`, `s_tieFifa`).
fn tie_facts(cup: &ContinentalCup, round: u8) -> (bool, u8, bool) {
    (
        cup.round_names.get(usize::from(round)) == Some(&FINAL_NAME),
        cup.rank,
        cup.confederation == Confederation::Fifa,
    )
}

impl ContiSeason {
    /// The segment's tie as its contest (`make_tie`, the Mod's `ct_prep`), none when it is
    /// none: two legs or one under its cup's names, its clubs in draw order, the career's
    /// continental suspensions, away goals when its level has them. Its first leg in its
    /// round's month's first week, or the week after `now` when it is not past `now` (0: as
    /// drawn). The tie kept: its cup's final or not, its cup's rank, FIFA's or not.
    pub(super) fn make_tie(&mut self, cups: &ContinentalCups, now: u8) -> Option<BuiltCup> {
        let segment = self.conti.segment.as_ref()?;
        if segment.kind != RoundKind::Knockout
            || segment.main
            || segment.live
            || segment.clubs.len() != 2
        {
            return None;
        }
        let cup = cups.cups.get(usize::from(segment.cup))?;
        (self.final_tie, self.tie_rank, self.tie_fifa) = tie_facts(cup, segment.round);
        let begin = if now != 0 && segment.month <= now {
            now.wrapping_add(1)
        } else {
            segment.month
        };
        Some(BuiltCup {
            cup: SlotCup {
                comp_id: cups.tie_comp_id,
                team_number: NO_COUNTRY,
                weeks: [begin, weeks_after(begin, TIE_WEEKS)],
                round_rules: vec![segment.legs],
                names: cup.names.clone(),
                teams: segment.clubs.iter().map(|&word| swapped(word)).collect(),
                continental: true,
            },
            substitutes: TIE_SUBSTITUTES,
            away_goals: matches!(
                segment.level,
                TieLevel::AwayGoals | TieLevel::AwayGoalsExtraTime
            ),
        })
    }

    /// Cup `cup`'s main round as its contest (`make_main`), none when its cup has no contest,
    /// no main round, no list, or a shape the game's contests do not take: from its main round
    /// (a group stage's knockouts after it, the last four) to its last, its months' weeks (a
    /// one-round cup's a month), away goals when a round of the cup has them; its clubs its
    /// list's. A main round whose weeks are past `now` (0: as drawn) is played in the next weeks
    /// (the first and the one two after) when it is a knockout and the calendar's last week
    /// `last` leaves room, else not made (the season end plays it). The main round's cup and
    /// rank kept.
    pub(super) fn make_main(
        &mut self,
        cups: &ContinentalCups,
        cup: usize,
        (now, last): (u8, u8),
        templates: MainTemplates<'_>,
    ) -> Option<ContiContest> {
        let entry = cups.cups.get(cup)?;
        let main = main_round(cups, cup)?;
        if !entry.contest {
            return None;
        }
        let list = self.conti.lists.get(cup).copied().flatten()?;
        let rounds = &entry.rounds;
        let spec = &rounds[main];
        let away = rounds.iter().any(|round| {
            matches!(
                round.level,
                TieLevel::AwayGoals | TieLevel::AwayGoalsExtraTime
            )
        });
        let first = main + usize::from(spec.kind == RoundKind::Groups);
        let mut last_round = spec;
        let mut knockouts = Vec::with_capacity(KNOCKOUTS);
        for round in rounds.iter().skip(first) {
            if knockouts.len() >= KNOCKOUTS {
                break;
            }
            last_round = round;
            if round.kind == RoundKind::Knockout {
                knockouts.push(game_round_byte(round));
            }
        }
        let mut begin = game_month(spec.month);
        let mut end = game_month(last_round.month);
        if spec.kind != RoundKind::Groups && end <= begin {
            end = weeks_after(begin, MONTH_WEEKS);
        }
        if now != 0 && end <= now {
            if spec.kind != RoundKind::Knockout
                || u16::from(now) + u16::from(LATE_WEEKS) > u16::from(last)
            {
                return None;
            }
            begin = now.wrapping_add(1);
            end = now.wrapping_add(LATE_WEEKS);
        }
        self.rank = entry.rank;
        let teams = |count: usize| -> Vec<u16> {
            (0..SEEDS)
                .map(|index| {
                    if index < count {
                        swapped(list[index])
                    } else {
                        0
                    }
                })
                .collect()
        };
        let cup_byte = u8::try_from(cup).unwrap_or(u8::MAX);
        let weeks = (begin.cast_signed(), end.cast_signed());
        match spec.kind {
            RoundKind::Groups => {
                let (groups, size) = (spec.groups, spec.group_size);
                let clubs = usize::from(groups) * usize::from(size);
                let kept = knockouts.len().min(TOURNAMENT_KNOCKOUTS);
                if !(2..=CONTEST_CLUBS).contains(&clubs) || kept < 1 {
                    return None;
                }
                let skipped = knockouts.len() - kept;
                self.main_cup = cup_byte;
                let mut record = templates.groups.clone();
                record.comp_id = cups.main_comp_id;
                (record.begin_month, record.end_month) = weeks;
                record.seeding_type = 0;
                record.menu_state = i8::from(away);
                record.stage_count = i8::try_from(1 + kept).unwrap_or(i8::MAX);
                record.stages = [0; STAGES_BYTES];
                record.stages[..STAGE_BYTES].copy_from_slice(&[
                    u8::try_from(clubs).unwrap_or(u8::MAX),
                    groups,
                    size,
                ]);
                for stage in 0..kept {
                    let teams = 1u8 << (kept - stage);
                    let at = (1 + stage) * STAGE_BYTES;
                    record.stages[at] = teams;
                    record.stages[at + 2] = teams;
                }
                record.stages[(1 + kept) * STAGE_BYTES] = 1;
                record.round_rules = std::array::from_fn(|stage| {
                    if (1..=kept).contains(&stage) {
                        knockouts[skipped + stage - 1]
                    } else {
                        0
                    }
                });
                record.seeds = teams(clubs).into_iter().map(team_bytes).collect();
                Some(ContiContest::Groups {
                    record,
                    names: entry.names.clone(),
                })
            }
            RoundKind::Knockout => {
                let count = knockouts.len();
                if !(1..=CUP_KNOCKOUTS).contains(&count) {
                    return None;
                }
                let clubs = 1usize << count;
                self.main_cup = cup_byte;
                let mut record = templates.knockout.clone();
                record.comp_id = cups.main_comp_id;
                (record.begin_month, record.end_month) = weeks;
                record.teams = i8::try_from(clubs).unwrap_or(i8::MAX);
                record.round_rules = (0..CUP_ROUND_RULES)
                    .map(|round| knockouts.get(round).copied().unwrap_or(0))
                    .collect();
                Some(ContiContest::Knockout {
                    record,
                    names: entry.names.clone(),
                    teams: teams(clubs),
                })
            }
        }
    }

    /// The segment's contest and its index in the European cups' slot (`make_game`): its tie
    /// ([`TIE_INDEX`]; `now` [`Self::make_tie`]'s), else its main round ([`MAIN_INDEX`]). A
    /// game made `late` (after a result) is not made when its weeks are past the calendar's
    /// last week `last` (a tie's) or gone (a main round's: [`Self::make_main`]'s); the season
    /// end plays it.
    pub(super) fn make_game(
        &mut self,
        cups: &ContinentalCups,
        (now, last, late): (u8, u8, bool),
        templates: MainTemplates<'_>,
    ) -> (u16, Option<ContiContest>) {
        if let Some(tie) = self.make_tie(cups, now) {
            let [_, end] = tie.cup.weeks;
            if late && end > last {
                return (TIE_INDEX, None);
            }
            return (TIE_INDEX, Some(ContiContest::Tie(tie)));
        }
        let main = self
            .conti
            .segment
            .as_ref()
            .filter(|segment| segment.main)
            .map(|segment| usize::from(segment.cup));
        let contest = main.and_then(|cup| {
            let now = if late { now } else { 0 };
            self.make_main(cups, cup, (now, last), templates)
        });
        (MAIN_INDEX, contest)
    }

    /// The contest the career club `club` (none for a national coach) starts a season in
    /// (`Conti_SeasonTie`): its first tie or main round, and its index; none for another
    /// career's edition.
    pub fn season_tie(
        &mut self,
        cups: &ContinentalCups,
        club: Option<u16>,
        templates: MainTemplates<'_>,
    ) -> Option<(u16, ContiContest)> {
        if !self.ours(club) {
            return None;
        }
        match self.make_game(cups, (0, 0, false), templates) {
            (index, Some(contest)) => Some((index, contest)),
            (_, None) => None,
        }
    }

    /// A loaded career's game under way again (`Conti_RestoreTie`), for the European cups'
    /// slot's index `index`: the edition played again up to the segment; the main round of the
    /// cup kept when the slot's contest (`slot_comp_id`) is a main round's, else the segment's
    /// game when it has that index (`now` the calendar's current week). None for another
    /// index or another career's edition.
    pub fn restore_tie(
        &mut self,
        cups: &ContinentalCups,
        (index, club, slot_comp_id): (u16, Option<u16>, u8),
        now: u8,
        templates: MainTemplates<'_>,
    ) -> Option<ContiContest> {
        if (index != TIE_INDEX && index != MAIN_INDEX) || !self.ours(club) {
            return None;
        }
        self.lists(cups);
        self.conti.resume(cups);
        if index == MAIN_INDEX {
            if slot_comp_id != cups.main_comp_id {
                return None;
            }
            return self.make_main(cups, usize::from(self.main_cup), (0, 0), templates);
        }
        match self.make_game(cups, (now, 0, false), templates) {
            (made, contest) if made == index => contest,
            (_, _) => None,
        }
    }

    /// A loaded career's tie decided in the European cups' slot, the club `club`'s last result's,
    /// as the one made last again: its cup's names. None without a result or for another
    /// career's edition. The original's load looks for the next tie only
    /// ([`restore_tie`](Self::restore_tie)).
    pub fn restore_decided(
        &mut self,
        cups: &ContinentalCups,
        club: Option<u16>,
    ) -> Option<[String; 2]> {
        if !self.ours(club) {
            return None;
        }
        let edition = &self.conti.edition;
        let last = usize::from(edition.results_count).checked_sub(1)?;
        let result = edition.results.get(last)?;
        let cup = cups.cups.get(usize::from(result.cup))?;
        (self.final_tie, self.tie_rank, self.tie_fifa) = tie_facts(cup, result.round);
        Some(cup.names.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conti_season::tests::{CLUB, groups_template, knockout_template, ours, segment};
    use openswos_competition::conti::fixture::cups;
    use openswos_competition::conti::{EditionResult, LIST_ROOM};
    use openswos_competition::round_rules::{ONE_MATCH_EXTRA_TIME, TWO_LEGS_PENALTIES};

    /// The Mod's words of the tie's clubs.
    const CLUBS: [u16; 2] = [0x000A, 0x010B];

    /// A list of the Mod's words 1, 2, …
    fn list() -> [u16; LIST_ROOM] {
        std::array::from_fn(|index| swapped(u16::try_from(index + 1).expect("32")))
    }

    fn templates<'a>(groups: &'a TournamentRecord, knockout: &'a CupRecord) -> MainTemplates<'a> {
        MainTemplates { groups, knockout }
    }

    #[test]
    fn a_tie_is_its_round_s_clubs_under_its_cup_s_names() {
        let mut cups = cups();
        cups.cups[0].round_names[1] = FINAL_NAME;
        cups.cups[0].rank = 2;
        let mut season = ours();
        season.conti.segment = Some(segment(
            (0, 1),
            RoundKind::Knockout,
            (false, false),
            CLUBS.to_vec(),
        ));
        let tie = season.make_tie(&cups, 0).expect("a tie");
        assert_eq!(
            tie,
            BuiltCup {
                cup: SlotCup {
                    comp_id: cups.tie_comp_id,
                    team_number: NO_COUNTRY,
                    weeks: [0x48, 0x4A],
                    round_rules: vec![TWO_LEGS_PENALTIES],
                    names: ["A".to_owned(), "A".to_owned()],
                    teams: vec![0x0A00, 0x0B01],
                    continental: true,
                },
                substitutes: TIE_SUBSTITUTES,
                away_goals: true,
            }
        );
        assert!(season.final_tie);
        assert_eq!((season.tie_rank, season.tie_fifa), (2, false));
        let late = season.make_tie(&cups, 0x48).expect("a tie");
        assert_eq!(late.cup.weeks, [0x49, 0x4B], "the week after");
        assert_eq!(
            season.make_tie(&cups, 0x47).expect("a tie").cup.weeks[0],
            0x48
        );
    }

    #[test]
    fn a_tie_is_none_of_a_main_round_or_a_group_stage() {
        let cups = cups();
        let mut season = ours();
        for (cup, kind, flags, clubs) in [
            (0, RoundKind::Knockout, (true, false), CLUBS.to_vec()),
            (0, RoundKind::Knockout, (false, true), CLUBS.to_vec()),
            (1, RoundKind::Groups, (false, false), CLUBS.to_vec()),
            (0, RoundKind::Knockout, (false, false), vec![1]),
            (2, RoundKind::Knockout, (false, false), CLUBS.to_vec()),
        ] {
            season.conti.segment = Some(segment((cup, 0), kind, flags, clubs));
            assert_eq!(season.make_tie(&cups, 0), None);
        }
        season.conti.segment = None;
        assert_eq!(season.make_tie(&cups, 0), None);
    }

    #[test]
    fn a_group_stage_s_contest_is_the_european_cup_s_record_rewritten() {
        let cups = cups();
        let (groups, knockout) = (groups_template(), knockout_template());
        let mut season = ours();
        season.conti.lists[1] = Some(list());
        let Some(ContiContest::Groups { record, names }) =
            season.make_main(&cups, 1, (0, 0), templates(&groups, &knockout))
        else {
            panic!("a group stage's contest");
        };
        assert_eq!(names, ["B".to_owned(), "B".to_owned()]);
        let mut stages = [0; STAGES_BYTES];
        stages[..7].copy_from_slice(&[4, 2, 2, 2, 0, 2, 1]);
        let mut seeds = vec![[0, 0]; SEEDS];
        for (index, seed) in seeds.iter_mut().take(4).enumerate() {
            *seed = [0, u8::try_from(index + 1).expect("4")];
        }
        assert_eq!(
            record,
            TournamentRecord {
                comp_id: cups.main_comp_id,
                begin_month: 0x40,
                end_month: 0x50,
                seeding_type: 0,
                menu_state: 1,
                stage_count: 2,
                stages,
                round_rules: [0, TWO_LEGS_PENALTIES, 0, 0, 0, 0],
                seeds,
                ..groups
            }
        );
        assert_eq!((season.main_cup, season.rank), (1, 0));
    }

    #[test]
    fn a_knockout_main_round_s_contest_is_the_cup_winners_cup_s_record_rewritten() {
        let mut cups = cups();
        cups.cups[0].rank = 1;
        let (groups, knockout) = (groups_template(), knockout_template());
        let mut season = ours();
        season.conti.lists[0] = Some(list());
        let made = season.make_main(&cups, 0, (0, 0), templates(&groups, &knockout));
        let Some(ContiContest::Knockout {
            record,
            names,
            teams,
        }) = made
        else {
            panic!("a knockout's contest");
        };
        assert_eq!(names, ["A".to_owned(), "A".to_owned()]);
        assert_eq!(&teams[..3], &[1, 2, 0]);
        assert_eq!(teams.len(), SEEDS);
        assert_eq!(
            record,
            CupRecord {
                comp_id: cups.main_comp_id,
                begin_month: 0x48,
                end_month: 0x50,
                teams: 2,
                round_rules: vec![ONE_MATCH_EXTRA_TIME, 0, 0, 0, 0, 0],
                ..knockout
            },
            "a one-round cup's month"
        );
        assert_eq!((season.main_cup, season.rank), (0, 1));
    }

    #[test]
    fn a_main_round_past_now_is_played_next_or_not_made() {
        let cups = cups();
        let (groups, knockout) = (groups_template(), knockout_template());
        let templates = templates(&groups, &knockout);
        let mut season = ours();
        season.conti.lists = [Some(list()); _];
        let Some(ContiContest::Knockout { record, .. }) =
            season.make_main(&cups, 0, (0x60, 0x63), templates)
        else {
            panic!("a knockout's contest");
        };
        assert_eq!((record.begin_month, record.end_month), (0x61, 0x63));
        assert_eq!(
            season.make_main(&cups, 0, (0x60, 0x62), templates),
            None,
            "no room"
        );
        assert_eq!(
            season.make_main(&cups, 1, (0x60, 0x70), templates),
            None,
            "groups"
        );
        assert!(
            season
                .make_main(&cups, 0, (0x40, 0x70), templates)
                .is_some(),
            "not past"
        );
    }

    #[test]
    fn a_main_round_needs_its_contest_and_its_list() {
        let mut cups = cups();
        let (groups, knockout) = (groups_template(), knockout_template());
        let templates = templates(&groups, &knockout);
        let mut season = ours();
        assert_eq!(
            season.make_main(&cups, 0, (0, 0), templates),
            None,
            "no list"
        );
        season.conti.lists[0] = Some(list());
        cups.cups[0].contest = false;
        assert_eq!(
            season.make_main(&cups, 0, (0, 0), templates),
            None,
            "no contest"
        );
        assert_eq!(
            season.make_main(&cups, 5, (0, 0), templates),
            None,
            "no cup"
        );
        cups.cups[0].contest = true;
        cups.cups[0].rounds[1].main = false;
        assert_eq!(
            season.make_main(&cups, 0, (0, 0), templates),
            None,
            "no main round"
        );
    }

    #[test]
    fn a_game_is_its_tie_or_its_main_round() {
        let cups = cups();
        let (groups, knockout) = (groups_template(), knockout_template());
        let templates = templates(&groups, &knockout);
        let mut season = ours();
        season.conti.lists[0] = Some(list());
        season.conti.segment = Some(segment(
            (0, 0),
            RoundKind::Knockout,
            (false, false),
            CLUBS.to_vec(),
        ));
        assert!(matches!(
            season.make_game(&cups, (0x40, 0x4A, true), templates),
            (TIE_INDEX, Some(ContiContest::Tie(_)))
        ));
        assert!(matches!(
            season.make_game(&cups, (0x40, 0x49, true), templates),
            (TIE_INDEX, None)
        ));
        assert!(matches!(
            season.make_game(&cups, (0x40, 0x49, false), templates),
            (TIE_INDEX, Some(_))
        ));
        season.conti.segment = Some(segment(
            (0, 1),
            RoundKind::Knockout,
            (true, false),
            CLUBS.to_vec(),
        ));
        assert!(matches!(
            season.make_game(&cups, (0, 0, false), templates),
            (MAIN_INDEX, Some(ContiContest::Knockout { .. }))
        ));
        season.conti.segment = None;
        assert!(matches!(
            season.make_game(&cups, (0, 0, false), templates),
            (MAIN_INDEX, None)
        ));
    }

    #[test]
    fn the_season_starts_with_the_career_club_s_game_only() {
        let cups = cups();
        let (groups, knockout) = (groups_template(), knockout_template());
        let templates = templates(&groups, &knockout);
        let mut season = ours();
        season.conti.segment = Some(segment(
            (0, 0),
            RoundKind::Knockout,
            (false, false),
            CLUBS.to_vec(),
        ));
        assert!(matches!(
            season.season_tie(&cups, Some(CLUB), templates),
            Some((TIE_INDEX, ContiContest::Tie(_)))
        ));
        assert_eq!(season.season_tie(&cups, Some(0x0A01), templates), None);
        assert_eq!(season.season_tie(&cups, None, templates), None);
        season.conti.segment = None;
        assert_eq!(season.season_tie(&cups, Some(CLUB), templates), None);
    }

    #[test]
    fn a_loaded_career_s_main_round_is_the_slot_s_cup_s() {
        let cups = cups();
        let (groups, knockout) = (groups_template(), knockout_template());
        let templates = templates(&groups, &knockout);
        let mut season = ours();
        season.main_cup = 1;
        let restored = season.restore_tie(
            &cups,
            (MAIN_INDEX, Some(CLUB), cups.main_comp_id),
            0,
            templates,
        );
        assert!(matches!(restored, Some(ContiContest::Groups { .. })));
        assert!(season.conti.lists[1].is_some(), "the lists set");
        let other = (MAIN_INDEX, Some(CLUB), cups.tie_comp_id);
        assert_eq!(season.restore_tie(&cups, other, 0, templates), None);
        let tie = (TIE_INDEX, Some(CLUB), 0);
        assert_eq!(
            season.restore_tie(&cups, tie, 0, templates),
            None,
            "no segment"
        );
        let unknown = (3, Some(CLUB), cups.main_comp_id);
        assert_eq!(season.restore_tie(&cups, unknown, 0, templates), None);
        let theirs = (MAIN_INDEX, Some(0x0A01), cups.main_comp_id);
        assert_eq!(season.restore_tie(&cups, theirs, 0, templates), None);
    }

    #[test]
    fn a_loaded_career_s_decided_tie_is_its_last_result_s() {
        let mut cups = cups();
        cups.cups[1].round_names[1] = FINAL_NAME;
        cups.cups[1].rank = 2;
        cups.cups[1].confederation = Confederation::Fifa;
        let mut season = ours();
        assert_eq!(season.restore_decided(&cups, Some(CLUB)), None, "no result");
        season.conti.edition.results[1] = EditionResult {
            cup: 1,
            round: 1,
            value: 1,
        };
        season.conti.edition.results_count = 2;
        let names = cups.cups[1].names.clone();
        assert_eq!(season.restore_decided(&cups, Some(CLUB)), Some(names));
        assert_eq!(
            (season.final_tie, season.tie_rank, season.tie_fifa),
            (true, 2, true)
        );
        assert_eq!(season.restore_decided(&cups, None), None, "no club");
        season.conti.edition.results_count = 1;
        season.restore_decided(&cups, Some(CLUB));
        assert_eq!(
            (season.final_tie, season.tie_rank, season.tie_fifa),
            (false, 0, false),
            "cup A's first round's"
        );
    }
}
