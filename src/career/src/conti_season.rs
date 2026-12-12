//! A world's other confederations' cups in the career (docs/PLAN.md M8 #6h4; upstream
//! src/conti_season.c, the SWOS 96/97 Mod's tools/conti.py glue `ct_ctry`, `ct_fill`,
//! `ct_prep`, `ct_daily`): the season end fills the engine ([`Conti`]) country by country
//! ([`ContiSeason::country`]), then builds the next editions ([`ContiSeason::season_end`]).
//!
//! The career club's games ([`ContiSeason::season_tie`], [`ContiSeason::restore_tie`]): a
//! knockout tie is a contest of one tie under its cup's name ([`ContiContest::Tie`], the
//! European cups' slot's index [`TIE_INDEX`]); its cup's main round is the game's own contest
//! ([`MAIN_INDEX`]): a group stage and its last four knockout rounds as a tournament made from
//! the world's European Cup's record ([`ContiContest::Groups`]), a knockout main round as a cup
//! made from its Cup Winners' Cup's ([`ContiContest::Knockout`]), its clubs the engine's draw
//! (its contest lists). Each day's result goes to the edition, and the club's next game takes
//! the slot ([`ContiSeason::daily`], [`into_slot3`]), the leaving contest's line kept in the
//! season's record ([`keep_leaving_line`]).
//!
//! The Mod's team words are `file | ordinal << 8`; ours `{file, ordinal}` big-endian: swapped
//! here.

mod contests;
mod daily;
mod slot;

use openswos_common::Shared;
use openswos_world_rules_resource::{Confederation, ContinentalCups};

use openswos_competition::conti::{Conti, EDITION_MARK, Edition, Holders, LIST_ROOM, TOP_RECORDS};
use openswos_sim::RECORD_LEN;

pub(crate) use contests::TIE_SUBSTITUTES;
pub use contests::{ContiContest, MainTemplates};
pub use daily::SlotContest;
pub use slot::{MainRecords, keep_leaving_line};
pub(crate) use slot::{TemplateError, into_slot3};

/// The European cups' slot's index of a tie of another confederation's cup (`CONTI_TIE_INDEX`;
/// 0 to 2 the European cups, 3 the Copa, 4 to 6 UEFA qualifying ties).
pub const TIE_INDEX: u16 = 7;

/// The European cups' slot's index of another confederation's cup's main round
/// (`CONTI_MAIN_INDEX`).
pub const MAIN_INDEX: u16 = 8;

/// The records the season end gives a country: its top division's first, then its cup
/// winner's (`_primaryQualifiedTeamGrids`' run).
pub const COUNTRY_RECORDS: usize = TOP_RECORDS + 1;

/// No team (`0xFFFF`).
const NO_TEAM: u16 = 0xFFFF;

/// A cup's round name's key of a final (`_cupRoundStringTable`'s FINAL).
const FINAL_NAME: u8 = 8;

/// The round names of FIFA's cup's first rounds (`_cupRoundStringTable` 23 to 26: the
/// African-Asian-Pacific Cup's play-off and Cup, the Derby of the Americas, the Challenger Cup).
const FIFA_ROUND_NAMES: u8 = 23;

/// FIFA's cup's rounds of their own names (its fifth, the final, a cup's own).
const FIFA_NAMED_ROUNDS: u8 = 4;

/// The trophy tier of a final won as a tie (a Cup Winners' Cup's).
const FINAL_TIER: u8 = 1;

/// The trophy bit of a club world title (the World Cup's).
const WORLD_TITLE_BIT: u8 = 0;

/// The trophy bit of a confederation's first cup (the Champions Cup's).
const FIRST_CUP_BIT: u8 = 2;

/// The trophy bit of its second (the Cup Winners' Cup's).
const SECOND_CUP_BIT: u8 = 4;

/// The trophy bit of its third (the UEFA Cup's).
const THIRD_CUP_BIT: u8 = 3;

/// The career club's tie in its cup's game contest decided today (`s_mainTie`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MainTie {
    /// None.
    #[default]
    None,
    /// Won (`1`).
    Won,
    /// Lost (`2`).
    Lost,
}

/// The season end's input past the countries (`Conti_SeasonEnd`'s reads).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeasonEndInput {
    /// The career club (ours), none for a national coach's career (`_selTeamNumber`,
    /// `_isNationalSelector`).
    pub club: Option<u16>,
    /// The season's seed: the qualified teams' first record's first four bytes (the Mod's
    /// dword `[STAND]`; [`season_seed`]).
    pub seed: u32,
    /// The European Champions' Cup's holder (ours, 0 or `0xFFFF` none;
    /// `_euroCupTitleHolderTeamId`).
    pub uefa_holder: u16,
    /// The world's first season's cup's winner, FIFA's cup's holder (ours, 0 none;
    /// `Ic2026_Winner`).
    pub first_season_winner: u16,
}

/// The engine and the career's side of it (upstream src/conti_season.c's statics, and
/// `g_contiMainCup`, saved).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContiSeason {
    /// The engine.
    pub conti: Shared<Conti>,
    /// The cup of the main round in the European cups' slot (`g_contiMainCup`).
    pub main_cup: u8,
    /// A season end under way, its first country seen (`s_on`).
    pub on: bool,
    /// The career club's tie decided today: its winner, 0 none (`s_tieWinner`).
    pub tie_winner: u16,
    /// Its tie in its cup's game contest decided today (`s_mainTie`).
    pub main_tie: MainTie,
    /// The tie made last is its cup's final (`s_final`).
    pub final_tie: bool,
    /// That tie's cup's rank in its confederation (`s_tieRank`).
    pub tie_rank: u8,
    /// Whether that tie's cup is FIFA's (`s_tieFifa`).
    pub tie_fifa: bool,
    /// A group stage just ended: the career club's place, 0 none (`s_gplace`).
    pub group_place: u8,
    /// Its next stage's list as the real draw, `0xFF` none (`s_list`).
    pub list: Vec<u8>,
    /// Whether the list holds a place (`s_listOk`).
    pub list_ok: bool,
    /// The main round's cup's rank (`s_rank`).
    pub rank: u8,
    /// The career club's result in the contest leaving the slot (`s_outCode`): 1 won its
    /// final, -100 lost it, -(110 + n) out in round n, 0 none known.
    pub out_code: i8,
}

/// The season's seed of the qualified teams' first record `record` (its first four bytes,
/// little-endian).
#[must_use]
pub(crate) fn season_seed(record: &[u8; RECORD_LEN]) -> u32 {
    u32::from_le_bytes([record[0], record[1], record[2], record[3]])
}

/// The Mod's team word of our team number (`modWord`), and back (`ourId`).
const fn swapped(team: u16) -> u16 {
    team.swap_bytes()
}

impl ContiSeason {
    /// An engine as a process starts.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A new career (`Conti_Reset`): the holders and the edition cleared, no segment, nothing
    /// under way.
    pub fn reset(&mut self) {
        self.conti.holders = Holders::default();
        self.conti.edition = Edition::default();
        self.conti.segment = None;
        self.on = false;
        self.tie_winner = 0;
        self.main_tie = MainTie::None;
        self.group_place = 0;
        self.list_ok = false;
        self.main_cup = 0;
    }

    /// A country of the season end (`Conti_Country`), as it is processed: the first one
    /// finishes this season's edition first ([`Conti::begin`]); its top division's final table
    /// `table` (ours), its records `records` (its top 9, then its cup winner's).
    pub fn country(
        &mut self,
        cups: &ContinentalCups,
        table: &[u16],
        records: &[[u8; RECORD_LEN]; COUNTRY_RECORDS],
    ) {
        if !self.on {
            self.on = true;
            self.conti.begin(cups);
        }
        let words: Vec<u16> = table
            .iter()
            .take(LIST_ROOM)
            .map(|&team| swapped(team))
            .collect();
        self.conti.table_words(&words);
        let [standing @ .., cup_winner] = records;
        self.conti.country(cups, standing, cup_winner);
    }

    /// Every country seen (`Conti_SeasonEnd`): the next editions, for the career club, of the
    /// season's seed, the European holder (FIFA's cup's European); then FIFA's cup's holder is
    /// the world's first season's cup's winner when there is one. Nothing without a country
    /// seen.
    pub fn season_end(&mut self, cups: &ContinentalCups, first_year: u16, input: SeasonEndInput) {
        if !self.on {
            return;
        }
        self.on = false;
        self.lists(cups);
        let SeasonEndInput {
            club,
            seed,
            uefa_holder,
            first_season_winner,
        } = input;
        let holder = if uefa_holder != 0 && uefa_holder != NO_TEAM {
            swapped(uefa_holder)
        } else {
            NO_TEAM
        };
        let manager = club.map_or(0, swapped);
        self.conti.go(cups, first_year, (manager, seed, holder));
        if first_season_winner != 0 {
            for (cup, held) in cups.cups.iter().zip(&mut self.conti.holders.hold) {
                if cup.confederation == Confederation::Fifa {
                    held.id = swapped(first_season_winner);
                }
            }
        }
    }

    /// The contests' lists for the engine (`lists`, the Mod's `ct_lp`): each cup's with a
    /// contest of its own.
    ///
    /// Faithful to the original: a list keeps its words while its cup has a contest (upstream's
    /// `s_lp`); one world's cups keep their contests.
    fn lists(&mut self, cups: &ContinentalCups) {
        for (index, list) in self.conti.lists.iter_mut().enumerate() {
            let contest = cups.cups.get(index).is_some_and(|cup| cup.contest);
            *list = if contest {
                Some(list.unwrap_or([0; LIST_ROOM]))
            } else {
                None
            };
        }
    }

    /// Whether the edition is the career club `club`'s (`ours`): under way, its club the one
    /// managed (none for a national coach's).
    fn ours(&self, club: Option<u16>) -> bool {
        let edition = &self.conti.edition;
        edition.mark == EDITION_MARK
            && edition.manager != 0
            && club.is_some_and(|club| edition.manager == swapped(club))
    }

    /// The name of a round of the contest of competition id `comp_id`
    /// (`Conti_RoundStringIndex`), a tie of the world's: its segment's round's, by key; FIFA's
    /// cup's first four rounds their own. None for another contest.
    #[must_use]
    pub fn round_name_index(&self, cups: &ContinentalCups, comp_id: u8) -> Option<u8> {
        let (cup, round) = self.conti.last_segment;
        let entry = cups.cups.get(usize::from(cup))?;
        let name = entry.round_names.get(usize::from(round))?;
        if comp_id != cups.tie_comp_id {
            return None;
        }
        if entry.confederation == Confederation::Fifa && round < FIFA_NAMED_ROUNDS {
            return Some(FIFA_ROUND_NAMES + round);
        }
        Some(*name)
    }

    /// Whether the tie made last was its cup's final (`Conti_TieIsFinal`).
    #[must_use]
    pub const fn tie_is_final(&self) -> bool {
        self.final_tie
    }

    /// The trophy tier of the contest in the European cups' slot of index `index`
    /// (`Conti_TrophyTier`): a final as a tie's (a Cup Winners' Cup's), a main round's its cup's
    /// rank; none for a tie before a final, another index.
    #[must_use]
    pub const fn trophy_tier(&self, index: u16) -> Option<u8> {
        match index {
            TIE_INDEX if self.final_tie => Some(FINAL_TIER),
            MAIN_INDEX => Some(self.rank),
            _ => None,
        }
    }

    /// The season's trophy bit of a cup of the world's won in the European cups' slot of index
    /// `index` (`Conti_TrophyBit`): FIFA's cup's the club world title's (the World Cup's), a
    /// confederation's first cup the Champions Cup's, its second the Cup Winners' Cup's, its
    /// third the UEFA Cup's. None for a tie before a final, another index.
    #[must_use]
    pub fn trophy_bit(&self, cups: &ContinentalCups, index: u16) -> Option<u8> {
        let (rank, fifa) = match index {
            TIE_INDEX if self.final_tie => (self.tie_rank, self.tie_fifa),
            MAIN_INDEX => {
                let fifa = cups
                    .cups
                    .get(usize::from(self.main_cup))
                    .is_some_and(|cup| cup.confederation == Confederation::Fifa);
                (self.rank, fifa)
            }
            _ => return None,
        };
        Some(if fifa {
            WORLD_TITLE_BIT
        } else {
            match rank {
                0 => FIRST_CUP_BIT,
                1 => SECOND_CUP_BIT,
                _ => THIRD_CUP_BIT,
            }
        })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use openswos_world_rules_resource::{RoundKind, TieLevel};

    use super::*;
    use openswos_competition::conti::fixture::{club, cups};
    use openswos_competition::conti::{HOLDERS_MARK, Segment, team_word};
    use openswos_competition::cup::CupRecord;
    use openswos_competition::round_rules::TWO_LEGS_PENALTIES;
    use openswos_competition::tournament::{ROUND_RULES, SEEDS, STAGES_BYTES, TournamentRecord};

    /// The career club (ours: file 10's first).
    pub(in crate::conti_season) const CLUB: u16 = 0x0A00;

    /// The group stage's template (the European Cup's record).
    pub(in crate::conti_season) fn groups_template() -> TournamentRecord {
        TournamentRecord {
            comp_id: 1,
            begin_month: 2,
            end_month: 3,
            seed_reorder: 1,
            seeding_type: 1,
            menu_state: 0,
            play_each_team: 2,
            away_goals_mode: 3,
            substitutes: 0x35,
            stage_count: 7,
            stages: [9; STAGES_BYTES],
            round_rules: [7; ROUND_RULES],
            seeds: vec![[1, 1]; SEEDS],
        }
    }

    /// The knockout's template (the Cup Winners' Cup's record).
    pub(in crate::conti_season) fn knockout_template() -> CupRecord {
        CupRecord {
            comp_id: 2,
            begin_month: 4,
            end_month: 5,
            seed_reorder: 1,
            num_rounds_override: 0,
            teams: 16,
            away_goals_mode: 0,
            substitutes: 0x35,
            round_string_base: 1,
            round_rules: vec![0x84; 6],
        }
    }

    /// A segment of cup `cup`'s round `round`, of kind `kind`, main or live, its clubs `clubs`
    /// (the Mod's words).
    pub(in crate::conti_season) fn segment(
        (cup, round): (u8, u8),
        kind: RoundKind,
        (main, live): (bool, bool),
        clubs: Vec<u16>,
    ) -> Segment {
        Segment {
            cup,
            round,
            kind,
            main,
            live,
            legs: TWO_LEGS_PENALTIES,
            level: TieLevel::AwayGoals,
            month: 0x48,
            position: 0,
            clubs,
        }
    }

    /// An engine whose edition under way is the career club's.
    pub(in crate::conti_season) fn ours() -> ContiSeason {
        let mut season = ContiSeason::new();
        season.conti.edition.mark = EDITION_MARK;
        season.conti.edition.manager = swapped(CLUB);
        season
    }

    /// A country's records: its top clubs `ordinals` of file `file`, each player priced
    /// `price`, then its cup winner (none for 0).
    fn records(file: u8, ordinals: &[u8], winner: u8) -> [[u8; RECORD_LEN]; COUNTRY_RECORDS] {
        let mut records = [[0; RECORD_LEN]; COUNTRY_RECORDS];
        for (record, &ordinal) in records.iter_mut().zip(ordinals) {
            record[..2].copy_from_slice(&[file, ordinal]);
        }
        if winner != 0 {
            records[TOP_RECORDS][..2].copy_from_slice(&[file, winner]);
        }
        records
    }

    #[test]
    fn a_new_career_clears_the_holders_the_edition_and_the_day() {
        let mut season = ours();
        season.conti.holders.mark = HOLDERS_MARK;
        season.conti.segment = Some(segment((0, 0), RoundKind::Knockout, (false, false), vec![]));
        season.on = true;
        season.tie_winner = 5;
        season.main_tie = MainTie::Won;
        season.group_place = 2;
        season.list_ok = true;
        season.main_cup = 3;
        season.final_tie = true;
        season.reset();
        assert_eq!(season.conti.holders, Holders::default());
        assert_eq!(season.conti.edition, Edition::default());
        assert_eq!(season.conti.segment, None);
        assert!(!season.on && !season.list_ok);
        assert_eq!(
            (
                season.tie_winner,
                season.main_tie,
                season.group_place,
                season.main_cup
            ),
            (0, MainTie::None, 0, 0)
        );
        assert!(season.final_tie, "kept");
    }

    #[test]
    fn the_first_country_finishes_the_edition_once() {
        let cups = cups();
        let mut season = ContiSeason::new();
        season.country(&cups, &[0x0A01, 0x0A00], &records(10, &[1, 0], 2));
        assert!(season.on);
        assert_eq!(
            season.conti.holders.hold[0].id,
            team_word(club(10, 5)),
            "the first holders"
        );
        let league: Vec<u16> = season.conti.input.league[0][..3].to_vec();
        assert_eq!(league, vec![1, 2, 0], "its table");
        assert_eq!(season.conti.input.clubs[0].id, team_word(club(10, 1)));
        assert_eq!(season.conti.input.cup[0], 3, "its cup winner");
        season.conti.holders.hold[0].id = 0;
        season.country(&cups, &[0x0B00], &records(11, &[0], 0));
        assert_eq!(season.conti.holders.hold[0].id, 0, "begun once");
        assert_eq!(season.conti.input.league[1][0], 4);
    }

    #[test]
    fn the_season_end_builds_the_editions_after_a_country() {
        let mut cups = cups();
        let input = SeasonEndInput {
            club: Some(CLUB),
            seed: 7,
            uefa_holder: 0x0B02,
            first_season_winner: 0,
        };
        let mut season = ContiSeason::new();
        season.season_end(&cups, 2026, input);
        assert_eq!(season.conti.edition.mark, 0, "no country seen");
        season.country(&cups, &[CLUB, 0x0A01], &records(10, &[0, 1], 0));
        season.season_end(&cups, 2026, input);
        assert!(!season.on);
        assert_eq!(season.conti.edition.mark, EDITION_MARK);
        assert_eq!(season.conti.edition.manager, swapped(CLUB));
        assert_eq!(season.conti.uefa_holder, 0x020B);
        assert!(season.conti.lists[..2].iter().all(Option::is_some));
        assert!(season.conti.lists[2..].iter().all(Option::is_none));

        cups.cups[1].confederation = Confederation::Fifa;
        let mut season = ContiSeason::new();
        season.country(&cups, &[CLUB], &records(10, &[0], 0));
        season.season_end(
            &cups,
            2026,
            SeasonEndInput {
                club: None,
                uefa_holder: NO_TEAM,
                first_season_winner: 0x0C03,
                ..input
            },
        );
        assert_eq!(season.conti.uefa_holder, NO_TEAM);
        assert_eq!(season.conti.edition.manager, 0, "a national coach's");
        assert_eq!(
            season.conti.holders.hold[1].id, 0x030C,
            "FIFA's cup's holder"
        );
        assert_ne!(season.conti.holders.hold[0].id, 0x030C);
    }

    #[test]
    fn a_season_s_seed_is_its_first_record_s_first_dword() {
        let mut record = [0; RECORD_LEN];
        record[..5].copy_from_slice(&[1, 2, 3, 4, 5]);
        assert_eq!(season_seed(&record), 0x0403_0201);
    }

    #[test]
    fn a_tie_s_round_name_is_its_cup_s_by_the_last_segment() {
        let mut cups = cups();
        cups.cups[0].round_names = [1, 2, 3, 4, 5, 6, 7, 8];
        let mut season = ContiSeason::new();
        season.conti.last_segment = (0, 1);
        assert_eq!(season.round_name_index(&cups, cups.tie_comp_id), Some(2));
        assert_eq!(season.round_name_index(&cups, cups.main_comp_id), None);
        cups.cups[0].confederation = Confederation::Fifa;
        assert_eq!(season.round_name_index(&cups, cups.tie_comp_id), Some(24));
        season.conti.last_segment = (0, 5);
        assert_eq!(season.round_name_index(&cups, cups.tie_comp_id), Some(6));
        season.conti.last_segment = (2, 0);
        assert_eq!(season.round_name_index(&cups, cups.tie_comp_id), None);
    }

    #[test]
    fn a_trophy_is_a_final_s_or_a_main_round_s_cup_s() {
        let mut cups = cups();
        let mut season = ContiSeason::new();
        assert_eq!(season.trophy_tier(TIE_INDEX), None, "a tie before a final");
        assert_eq!(season.trophy_bit(&cups, TIE_INDEX), None);
        season.final_tie = true;
        assert_eq!(season.trophy_tier(TIE_INDEX), Some(FINAL_TIER));
        for (rank, bit) in [(0, FIRST_CUP_BIT), (1, SECOND_CUP_BIT), (2, THIRD_CUP_BIT)] {
            season.tie_rank = rank;
            assert_eq!(season.trophy_bit(&cups, TIE_INDEX), Some(bit));
        }
        season.tie_fifa = true;
        assert_eq!(season.trophy_bit(&cups, TIE_INDEX), Some(WORLD_TITLE_BIT));
        season.rank = 1;
        season.main_cup = 1;
        assert_eq!(season.trophy_tier(MAIN_INDEX), Some(1));
        assert_eq!(season.trophy_bit(&cups, MAIN_INDEX), Some(SECOND_CUP_BIT));
        cups.cups[1].confederation = Confederation::Fifa;
        assert_eq!(season.trophy_bit(&cups, MAIN_INDEX), Some(WORLD_TITLE_BIT));
        assert_eq!(season.trophy_tier(3), None);
        assert_eq!(season.trophy_bit(&cups, 3), None);
    }
}
