//! The career club's day in another confederation's cup (upstream src/conti_season.c
//! `Conti_TieDecided`, `Conti_GroupsEnd`, `next_game`, `Conti_Daily`; the Mod's `ct_daily`):
//! its tie decided, its group stage ended, then its result to the edition and its next game
//! for the European cups' slot.

use openswos_world_rules_resource::{ContinentalCups, RoundKind};

use super::contests::{ContiContest, MainTemplates};
use super::{ContiSeason, MainTie, swapped};
use crate::competition::conti::{ContestGroups, contest_id, main_round};
use crate::competition::league_phase::PhaseError;
use crate::competition::running::{RunningCompetition, STANDINGS_ROWS};
use crate::competition::table::TableTeams;
use crate::competition::tournament::{TEAMS, TournamentState};

/// A group end's list's room (`s_list[64]`), and its contest's rows at most.
const LIST: usize = 64;

/// A group end's list's place of none.
const NO_ROW: u8 = 0xFF;

/// A standings row's bytes (`DIYTeamStats`: a place's entry offset counts them, `/ 18`).
const ROW_BYTES: u16 = 18;

/// The group places that stay in the cup (1st, 2nd); past them the club is out of its group
/// stage.
const STAYING_PLACES: u8 = 2;

/// A final won (`s_outCode`).
const WON_FINAL: i8 = 1;

/// A final lost (`s_outCode`).
const LOST_FINAL: i8 = -100;

/// Out in round n: `-(110 + n)`, n from 1 (`s_outCode`).
const OUT_BASE: i32 = 110;

/// A group stage of the game's contest as it ends (`Conti_GroupsEnd`'s arrays from the DIY
/// competition): `groups` groups of `size` rows, in the game's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestRows {
    /// Its groups (`matchPairsPerRound`).
    pub groups: usize,
    /// Each group's rows (`totalMatchesInRound`).
    pub size: usize,
    /// Each place's row in the standings (`teamEntryOffsets[i] / 18`).
    pub rows: Vec<u8>,
    /// Each place's team word, the Mod's.
    pub words: Vec<u16>,
    /// Each place's matches played.
    pub played: Vec<u16>,
    /// Each place's points.
    pub points: Vec<u16>,
}

impl ContestRows {
    /// The group stage of `competition` as it ends (`Conti_GroupsEnd`'s arrays from
    /// `_diyCompetitionStart`): its groups and their size, each place's row (its entry offset in
    /// rows, a byte), that row's team's word (of `teams`, swapped to the Mod's), matches played
    /// and points. None for a stage of fewer than 2 places or more than the list holds (nothing
    /// read).
    ///
    /// # Errors
    ///
    /// [`PhaseError::RowPast`] for a place's row past the standings,
    /// [`PhaseError::UnknownTeam`] for a row's team `teams` does not know.
    pub fn read(
        competition: &RunningCompetition,
        teams: &dyn TableTeams,
    ) -> Result<Option<Self>, PhaseError> {
        let groups = i32::from(competition.match_pairs_per_round());
        let size = i32::from(competition.total_matches_in_round());
        let places = groups * size;
        if !(2..=LIST_PLACES).contains(&places) {
            return Ok(None);
        }
        let places = usize::try_from(places).expect("within the list");
        let mut contest = Self {
            groups: usize::try_from(groups).expect("positive"),
            size: usize::try_from(size).expect("positive"),
            rows: Vec::with_capacity(places),
            words: Vec::with_capacity(places),
            played: Vec::with_capacity(places),
            points: Vec::with_capacity(places),
        };
        for place in 0..places {
            let [row, _] = (competition.team_entry_offset(place) / ROW_BYTES).to_le_bytes();
            if usize::from(row) >= STANDINGS_ROWS {
                return Err(PhaseError::RowPast(row));
            }
            let standing = competition.row(usize::from(row));
            let word = teams
                .numbers(standing.team)
                .ok_or(PhaseError::UnknownTeam(standing.team))?
                .word;
            contest.rows.push(row);
            contest.words.push(swapped(word));
            contest.played.push(standing.line.played);
            contest.points.push(standing.line.points);
        }
        Ok(Some(contest))
    }
}

/// The list's room as a stage's places are counted (`n > 64`).
const LIST_PLACES: i32 = 64;

/// The contest in the European cups' slot the day's result reads (`_careerCompetitionSlotPtrTable[3]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotContest {
    /// Its competition id (`field_2E`).
    pub comp_id: u8,
    /// Its winner (ours, `winnerTeam`).
    pub winner: u16,
}

/// The career club's next game for the European cups' slot after its day (`next_game`,
/// `into_slot3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextGame {
    /// The contest.
    pub contest: ContiContest,
    /// Its index in the slot.
    pub index: u16,
    /// The club's result in the contest leaving the slot, for the season's record's line
    /// (`keep_leaving_line`'s `s_outCode`): 1 won its final, -100 lost it, -(110 + n) out in
    /// round n, 0 none known.
    pub leaving: i8,
}

/// The out code of a club out in round `round` (from 0): `-(110 + round + 1)`, as the
/// game's signed byte wraps.
fn out_in(round: u8) -> i8 {
    let code = -(OUT_BASE + i32::from(round) + 1);
    i8::from_le_bytes([code.to_le_bytes()[0]])
}

impl ContiSeason {
    /// A two-legged tie decided (`Conti_TieDecided`), `first` against `second`, the second
    /// winning or not, in the contest under way (`comp_id`; the DIY file's copy's, `copy_id`),
    /// the career club `club` one of them: a tie's winner kept for the day's end; a game
    /// contest's knockout won or lost.
    pub fn tie_decided(
        &mut self,
        cups: &ContinentalCups,
        (first, second, second_won): (u16, u16, bool),
        (comp_id, copy_id): (u8, u8),
        club: u16,
    ) {
        if first != club && second != club {
            return;
        }
        let winner = if second_won { second } else { first };
        if comp_id == cups.tie_comp_id {
            self.tie_winner = winner;
        } else if comp_id == cups.main_comp_id || copy_id == cups.main_comp_id {
            self.main_tie = if winner == club {
                MainTie::Won
            } else {
                MainTie::Lost
            };
        }
    }

    /// A group stage of the game's contest `comp_id` about to end (`Conti_GroupsEnd`'s
    /// first call), its places `contest`: the career club's (`club`) place in its complete
    /// group kept for the day; its next stage's list as the real draw kept for
    /// [`Self::groups_ended`].
    pub fn groups_ending(
        &mut self,
        cups: &ContinentalCups,
        (comp_id, club): (u8, Option<u16>),
        contest: &ContestRows,
    ) {
        if comp_id != cups.main_comp_id {
            return;
        }
        let places = contest.groups * contest.size;
        if !(2..=LIST).contains(&places) {
            return;
        }
        let cup = usize::from(self.main_cup);
        let place = self.conti.group_place(
            cups,
            cup,
            ContestGroups {
                groups: contest.groups,
                size: contest.size,
                words: &contest.words,
                counts: &contest.played,
            },
        );
        self.group_place = place;
        self.list = vec![NO_ROW; LIST];
        let mut rows = contest.rows.clone();
        let ended = self.conti.group_end(
            cups,
            cup,
            ContestGroups {
                groups: contest.groups,
                size: contest.size,
                words: &contest.words,
                counts: &contest.points,
            },
            &mut rows,
            &mut self.list,
        );
        self.list_ok = self.list.iter().any(|&row| row != NO_ROW);
        if self.group_place == 0 && self.ours(club) {
            self.group_place = ended;
        }
    }

    /// A group stage of `competition` about to end (`Conti_GroupsEnd(diy, 0)`), its table's
    /// teams `teams`, the career club `club`: [`Self::groups_ending`] on its places
    /// ([`ContestRows::read`]) when it is the game's contest, of a stage the list holds.
    ///
    /// # Errors
    ///
    /// [`ContestRows::read`]'s.
    pub fn groups_end(
        &mut self,
        cups: &ContinentalCups,
        club: Option<u16>,
        (competition, teams): (&RunningCompetition, &dyn TableTeams),
    ) -> Result<(), PhaseError> {
        let comp_id = competition.comp_id();
        if comp_id != cups.main_comp_id {
            return Ok(());
        }
        if let Some(contest) = ContestRows::read(competition, teams)? {
            self.groups_ending(cups, (comp_id, club), &contest);
        }
        Ok(())
    }

    /// A group stage of the competition of id `comp_id` ended (`Conti_GroupsEnd(diy, 1)`):
    /// [`Self::groups_ended`] over the next stage's order of `state` (`teamIndexOrder`).
    pub fn groups_reordered(
        &mut self,
        cups: &ContinentalCups,
        comp_id: u8,
        state: &mut TournamentState,
    ) {
        let mut order: [u8; TEAMS] = std::array::from_fn(|place| state.team_index(place));
        self.groups_ended(cups, comp_id, &mut order);
        for (place, &row) in order.iter().enumerate() {
            state.set_team_index(place, row);
        }
    }

    /// A group stage of the game's contest `comp_id` ended (`Conti_GroupsEnd`'s second call):
    /// the list kept written over its next stage's order `order`, its places of none skipped.
    pub fn groups_ended(&mut self, cups: &ContinentalCups, comp_id: u8, order: &mut [u8]) {
        if comp_id != cups.main_comp_id {
            return;
        }
        if self.list_ok {
            for (slot, &row) in order.iter_mut().zip(&self.list) {
                if row != NO_ROW {
                    *slot = row;
                }
            }
        }
        self.list_ok = false;
    }

    /// The day just played (`Conti_Daily`), the career club `club` (none for a national
    /// coach), the slot's contest `slot`, the calendar's current week `now` and last week
    /// `last`: a group stage ended gives its place to the edition; a knockout of its cup's game
    /// contest got past or lost, its rounds; a tie decided, its result. Then its next game for
    /// the slot, none when it has none or plays it in the slot already.
    pub fn daily(
        &mut self,
        cups: &ContinentalCups,
        (club, slot): (Option<u16>, Option<SlotContest>),
        (now, last): (u8, u8),
        templates: MainTemplates<'_>,
    ) -> Option<NextGame> {
        if self.group_place != 0 {
            let place = std::mem::take(&mut self.group_place);
            if !self.ours(club) {
                return None;
            }
            let round = self.conti.segment.as_ref()?.round;
            self.out_code = if place > STAYING_PLACES {
                out_in(round)
            } else {
                0
            };
            self.conti.result(cups, u32::from(place));
            return self.next_game(cups, (now, last), templates);
        }
        if self.tie_winner == 0 {
            let tie = std::mem::take(&mut self.main_tie);
            if tie == MainTie::None || !self.ours(club) {
                return None;
            }
            let segment = self.conti.segment.as_ref()?;
            if !segment.live && !(segment.main && segment.kind == RoundKind::Knockout) {
                return None;
            }
            let slot = slot?;
            let (cup, round) = (usize::from(segment.cup), segment.round);
            // The tie is the main round's contest's (no other sets it): its cup's id, whatever
            // slot 3's record reads (a knockout main round's contest reads 0).
            let id = if usize::from(self.main_cup) == cup {
                contest_id(cups, cup)
            } else {
                slot.comp_id
            };
            let main = main_round(cups, cup);
            let rounds = cups.cups.get(cup).map_or(0, |entry| entry.rounds.len());
            let last_round = usize::from(round) + 1 >= rounds;
            let won_tie = tie == MainTie::Won;
            let next = match main {
                Some(main) if won_tie && !last_round => {
                    // (a main round past the round: never, its rounds are the main's on)
                    (usize::from(round) + 1)
                        .checked_sub(main)
                        .and_then(|next| u8::try_from(next).ok())
                }
                Some(_) | None => None,
            };
            let won = won_tie && (last_round || club == Some(slot.winner));
            self.out_code = if won && last_round {
                WON_FINAL
            } else if won_tie {
                0
            } else if last_round {
                LOST_FINAL
            } else {
                out_in(round)
            };
            if !self.conti.game_in(cups, id, (next, won)) {
                return None;
            }
            return self.next_game(cups, (now, last), templates);
        }
        let winner = std::mem::take(&mut self.tie_winner);
        if !self.ours(club) {
            return None;
        }
        let segment = self.conti.segment.as_ref()?;
        if segment.kind == RoundKind::Knockout && !segment.main && !segment.live {
            let won = club == Some(winner);
            self.out_code = match (won, self.final_tie) {
                (true, true) => WON_FINAL,
                (true, false) => 0,
                (false, true) => LOST_FINAL,
                (false, false) => out_in(segment.round),
            };
            self.conti.result(cups, u32::from(won));
        }
        self.next_game(cups, (now, last), templates)
    }

    /// The segment's game into the slot, as after a tie (`next_game`): none for no segment or
    /// a later round of the contest in the slot already; made late (`make_game`).
    fn next_game(
        &mut self,
        cups: &ContinentalCups,
        (now, last): (u8, u8),
        templates: MainTemplates<'_>,
    ) -> Option<NextGame> {
        if self
            .conti
            .segment
            .as_ref()
            .is_none_or(|segment| segment.live)
        {
            return None;
        }
        let (index, contest) = self.make_game(cups, (now, last, true), templates);
        let contest = contest?;
        Some(NextGame {
            contest,
            index,
            leaving: std::mem::take(&mut self.out_code),
        })
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::{Draw, TieLevel};

    use super::*;
    use crate::career::conti_season::TIE_INDEX;
    use crate::career::conti_season::tests::{
        CLUB, groups_template, knockout_template, ours, segment,
    };
    use crate::competition::conti::tests::cups;
    use crate::competition::conti::{EditionResult, RESULTS};

    /// Another club.
    const OTHER: u16 = 0x0B01;

    /// The results kept: cup, round, value.
    fn results(season: &ContiSeason) -> Vec<(u8, u8, u8)> {
        let edition = &season.conti.edition;
        edition.results[..usize::from(edition.results_count).min(RESULTS)]
            .iter()
            .map(|&EditionResult { cup, round, value }| (cup, round, value))
            .collect()
    }

    #[test]
    fn a_decided_tie_of_the_career_club_s_is_kept_by_its_contest() {
        let cups = cups();
        let mut season = ContiSeason::new();
        season.tie_decided(&cups, (OTHER, 0x0C02, true), (cups.tie_comp_id, 0), CLUB);
        assert_eq!(season.tie_winner, 0, "not the club's");
        season.tie_decided(&cups, (CLUB, OTHER, true), (cups.tie_comp_id, 0), CLUB);
        assert_eq!(season.tie_winner, OTHER);
        season.tie_decided(&cups, (OTHER, CLUB, true), (cups.main_comp_id, 0), CLUB);
        assert_eq!(season.main_tie, MainTie::Won);
        season.tie_decided(&cups, (CLUB, OTHER, true), (1, cups.main_comp_id), CLUB);
        assert_eq!(season.main_tie, MainTie::Lost, "the file's copy's");
        season.main_tie = MainTie::None;
        season.tie_decided(&cups, (CLUB, OTHER, false), (1, 2), CLUB);
        assert_eq!(season.main_tie, MainTie::None, "another contest");
    }

    #[test]
    fn a_group_stage_s_end_keeps_the_place_and_the_next_stage_s_list() {
        let mut cups = cups();
        cups.cups[1].rounds[0].league_stage = 2;
        cups.cups[1].rounds[1].draw = Draw::Place;
        let mut season = ours();
        season.main_cup = 1;
        let manager = season.conti.edition.manager;
        let contest = ContestRows {
            groups: 2,
            size: 2,
            rows: vec![5, 6, 7, 8],
            words: vec![1, 2, manager, 4],
            played: vec![2; 4],
            points: vec![0; 4],
        };
        season.groups_ending(&cups, (cups.tie_comp_id, Some(CLUB)), &contest);
        assert_eq!(season.group_place, 0, "another contest");
        season.groups_ending(&cups, (cups.main_comp_id, Some(CLUB)), &contest);
        assert_eq!(season.group_place, 1);
        assert!(season.list_ok);
        assert_eq!(&season.list[..5], &[6, 5, 8, 7, NO_ROW]);
        let incomplete = ContestRows {
            played: vec![2, 2, 1, 2],
            ..contest.clone()
        };
        season.groups_ending(&cups, (cups.main_comp_id, Some(CLUB)), &incomplete);
        assert_eq!(season.group_place, 1, "the place in the group as it ends");
        season.groups_ending(&cups, (cups.main_comp_id, None), &incomplete);
        assert_eq!(season.group_place, 0, "another career's");
        let mut order = [0; LIST];
        season.groups_ended(&cups, cups.tie_comp_id, &mut order);
        assert_eq!(order, [0; LIST]);
        season.groups_ended(&cups, cups.main_comp_id, &mut order);
        assert_eq!(&order[..5], &[6, 5, 8, 7, 0]);
        assert!(!season.list_ok);
        let mut again = [0; LIST];
        season.groups_ended(&cups, cups.main_comp_id, &mut again);
        assert_eq!(again, [0; LIST], "once");
    }

    #[test]
    fn a_group_place_goes_to_the_edition() {
        let cups = cups();
        let (groups, knockout) = (groups_template(), knockout_template());
        let templates = MainTemplates {
            groups: &groups,
            knockout: &knockout,
        };
        let mut season = ours();
        season.conti.segment = Some(segment((1, 0), RoundKind::Groups, (true, false), vec![]));
        season.group_place = 3;
        assert_eq!(
            season.daily(&cups, (Some(CLUB), None), (0, 0), templates),
            None
        );
        assert_eq!(results(&season), vec![(1, 0, 3)]);
        assert_eq!(season.out_code, out_in(0));
        assert_eq!(season.group_place, 0);
        season.group_place = 1;
        assert_eq!(
            season.daily(&cups, (Some(0x0A01), None), (0, 0), templates),
            None
        );
        assert_eq!(season.group_place, 0, "taken by another career's day");
    }

    #[test]
    fn a_game_contest_s_knockout_goes_to_the_edition() {
        let mut cups = cups();
        cups.cups[1].contest_id = Some(9);
        let (groups, knockout) = (groups_template(), knockout_template());
        let templates = MainTemplates {
            groups: &groups,
            knockout: &knockout,
        };
        let mut season = ours();
        season.main_cup = 1;
        season.conti.segment = Some(segment((1, 1), RoundKind::Knockout, (false, true), vec![]));
        season.main_tie = MainTie::Won;
        let slot = SlotContest {
            comp_id: cups.main_comp_id,
            winner: CLUB,
        };
        assert_eq!(
            season.daily(&cups, (Some(CLUB), Some(slot)), (0, 0), templates),
            None
        );
        assert_eq!(results(&season), vec![(1, 1, 1)], "its final won");
        assert_eq!(season.out_code, WON_FINAL);

        let mut season = ours();
        season.main_cup = 1;
        season.conti.segment = Some(segment((1, 0), RoundKind::Knockout, (true, false), vec![]));
        season.main_tie = MainTie::Won;
        assert_eq!(
            season.daily(&cups, (Some(CLUB), Some(slot)), (0, 0), templates),
            None
        );
        assert_eq!(results(&season), vec![(1, 0, 1)], "got past");
        assert_eq!(season.out_code, 0);

        let mut season = ours();
        season.conti.segment = Some(segment((1, 0), RoundKind::Groups, (true, false), vec![]));
        season.main_tie = MainTie::Lost;
        assert_eq!(
            season.daily(&cups, (Some(CLUB), Some(slot)), (0, 0), templates),
            None
        );
        assert_eq!(results(&season), vec![], "a group stage's main round");
        assert_eq!(season.main_tie, MainTie::None);

        // A knockout main round's cup has no contest id, and slot 3's record reads 0.
        let mut plain = cups.clone();
        plain.cups[1].contest_id = None;
        let mut season = ours();
        season.main_cup = 1;
        season.conti.segment = Some(segment((1, 0), RoundKind::Knockout, (true, false), vec![]));
        season.main_tie = MainTie::Won;
        let read_zero = SlotContest {
            comp_id: 0,
            winner: CLUB,
        };
        assert_eq!(
            season.daily(&plain, (Some(CLUB), Some(read_zero)), (0, 0), templates),
            None
        );
        assert_eq!(
            results(&season),
            vec![(1, 0, 1)],
            "its result reaches the cup"
        );
    }

    #[test]
    fn a_tie_s_result_goes_to_the_edition_and_its_next_game_to_the_slot() {
        let cups = cups();
        let (groups, knockout) = (groups_template(), knockout_template());
        let templates = MainTemplates {
            groups: &groups,
            knockout: &knockout,
        };
        let mut season = ours();
        season.conti.segment = Some(segment((0, 0), RoundKind::Knockout, (false, false), vec![]));
        season.tie_winner = OTHER;
        assert_eq!(
            season.daily(&cups, (Some(CLUB), None), (0, 0), templates),
            None
        );
        assert_eq!(results(&season), vec![(0, 0, 0)], "lost");
        assert_eq!(season.out_code, out_in(0));
        assert_eq!(season.tie_winner, 0);

        let mut season = ours();
        let mut segment = segment((0, 0), RoundKind::Knockout, (false, false), vec![1, 2]);
        segment.level = TieLevel::Penalties;
        season.conti.segment = Some(segment);
        season.out_code = -7;
        let next = season
            .next_game(&cups, (0, 0x60), templates)
            .expect("its tie");
        assert_eq!(next.index, TIE_INDEX);
        assert_eq!(next.leaving, -7);
        assert_eq!(season.out_code, 0, "taken by the slot's line");
    }

    #[test]
    fn an_out_code_is_its_round_s() {
        assert_eq!(out_in(0), -111);
        assert_eq!(out_in(16), -127);
        assert_eq!(out_in(17), -128);
        assert_eq!(out_in(18), 127, "the signed byte wraps");
    }
}
