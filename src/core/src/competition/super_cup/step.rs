//! The career club's Super Cup tie built in the play-offs' slot at its week and decided (upstream
//! `build`, `slot4_free`, `uefa_step`, `step`, `SuperCup_SeasonStart`, `SuperCup_Step`,
//! `SuperCup_TieDecided`).

use openswos_world_rules_resource::{SuperCup as SuperCupData, SuperCupLeague};

use super::{
    NationalRound, PAIR, SuperCupCareer, SuperCupState, SuperCups, TieKind, UefaRound,
    decision_seed, this_season, word,
};
use crate::competition::rules_library::Winners;
use crate::competition::slot_cup::SlotCup;

/// A final four's entrants (`n` 4).
const FINAL_FOUR: usize = 4;

/// What the UEFA Super Cup's step did (`uefa_step`'s 1, -1, 0).
enum UefaStep {
    /// The career club's tie built.
    Built(SlotCup),
    /// Its tie still to play.
    Pending,
    /// Nothing: the national one's turn.
    Nothing,
}

impl SuperCups<'_> {
    /// The career club's tie of `home` and `away` built for the slot (`build`): a final at the
    /// cup's final's week, a semi-final at its week, never before `floor` (cut to a byte as
    /// upstream's).
    fn build(
        &self,
        state: &mut SuperCupState,
        (cup, kind): (&SuperCupData, TieKind),
        (home, away): (u16, u16),
        (is_final, floor): (bool, u16),
    ) -> SlotCup {
        let week = if is_final { cup.final_week } else { cup.week };
        state.built = Some(kind);
        state.last = Some(kind);
        state.is_final = is_final;
        let [week, ..] = u16::from(week).max(floor).to_le_bytes();
        state.week = week;
        state.teams = [home, away];
        self.record(state, cup)
    }

    /// Whether the slot can take a tie (`slot4_free`): the career's, none of the Super Cups'
    /// still to play.
    fn slot_free(state: &SuperCupState, career: &SuperCupCareer) -> bool {
        career.slot_free && state.built.is_none()
    }

    /// The UEFA Super Cup's step (`uefa_step`): once a season, when the slot is free, its
    /// edition of last season's holders (the Conference League's for a club holding both), the
    /// career club's tie built when it is one of them.
    fn uefa_step(
        &self,
        state: &mut SuperCupState,
        (career, winners): (&SuperCupCareer, &Winners),
        floor: u16,
    ) -> UefaStep {
        let Some(entry) = self.entry_of(SuperCupLeague::Uefa) else {
            return UefaStep::Nothing;
        };
        let cup = &self.data.cups[entry];
        let seasons = career.seasons;
        if state.uefa_season == this_season(seasons) {
            return if state.uefa_round == UefaRound::Built {
                UefaStep::Pending
            } else {
                UefaStep::Nothing
            };
        }
        if !Self::slot_free(state, career) {
            return UefaStep::Nothing;
        }
        state.uefa_season = this_season(seasons);
        state.uefa_round = UefaRound::Done;
        state.uefa_won = false;
        state.uefa_winner = 0;
        if seasons == 0 && cup.from_second_season {
            return UefaStep::Nothing;
        }
        let (first, second) = {
            let club = |rule| self.rule_club((state, seasons, winners), entry, rule);
            let entrant = |at: usize| cup.entrants.get(at);
            let first = club(entrant(0).map(|entrant| entrant.rule));
            let second = club(entrant(1).map(|entrant| entrant.rule));
            let second = if second != 0 && second == first {
                club(entrant(1).and_then(|entrant| entrant.fallback))
            } else {
                second
            };
            (first, second)
        };
        if first == 0 || second == 0 || first == second {
            return UefaStep::Nothing;
        }
        if first != career.club && second != career.club {
            return UefaStep::Nothing;
        }
        let built = self.build(state, (cup, TieKind::Uefa), (first, second), (true, floor));
        state.uefa_round = UefaRound::Built;
        UefaStep::Built(built)
    }

    /// The entrants of Super Cup `entry`, 2 or 4 (`step`'s `c`): the first season's real ones,
    /// else last season's clubs its rules name, a double's fallback's, none twice; none when one
    /// is not known.
    fn entrants(
        &self,
        state: &SuperCupState,
        (career, winners): (&SuperCupCareer, &Winners),
        entry: usize,
    ) -> Option<Vec<u16>> {
        let cup = &self.data.cups[entry];
        let seasons = career.seasons;
        let count = if cup.entrants.len() == FINAL_FOUR {
            FINAL_FOUR
        } else {
            PAIR
        };
        let mut clubs = vec![0; count];
        for at in 0..count {
            let Some(entrant) = cup.entrants.get(at) else {
                continue;
            };
            if seasons == 0 {
                clubs[at] = word(entrant.first_season);
                continue;
            }
            let club = |rule| self.rule_club((state, seasons, winners), entry, rule);
            clubs[at] = club(Some(entrant.rule));
            for earlier in 0..at {
                if clubs[at] != 0 && clubs[at] == clubs[earlier] {
                    clubs[at] = club(entrant.fallback);
                }
            }
            for earlier in 0..at {
                if clubs[at] == clubs[earlier] {
                    clubs[at] = 0;
                }
            }
        }
        (!clubs.contains(&0)).then_some(clubs)
    }

    /// The step at week `week`, the tie never before `floor` (`step`): the UEFA Super Cup's
    /// first; then the career club's league's, once a season from its week (or the season's
    /// start for an early one) when the slot is free: its entrants, the career club's tie built
    /// when it is one of them (a final four's semi-final, the other decided now); a semi-final
    /// won, the final at its week.
    fn step_at(
        &self,
        state: &mut SuperCupState,
        (career, winners): (&SuperCupCareer, &Winners),
        (week, floor): (u16, u16),
    ) -> Option<SlotCup> {
        if !career.plays {
            return None;
        }
        match self.uefa_step(state, (career, winners), floor) {
            UefaStep::Built(built) => return Some(built),
            UefaStep::Pending => return None,
            UefaStep::Nothing => {}
        }
        let entry = self.entry_of(SuperCupLeague::Country(career.country))?;
        let cup = &self.data.cups[entry];
        let seasons = career.seasons;
        let next_week = i32::from(week) + 1;
        if state.season == this_season(seasons) {
            if state.round != NationalRound::FinalDue
                || next_week < i32::from(cup.final_week)
                || !Self::slot_free(state, career)
            {
                return None;
            }
            let other = state.other;
            let built = self.build(
                state,
                (cup, TieKind::National),
                (career.club, other),
                (true, floor),
            );
            state.round = NationalRound::Done;
            return Some(built);
        }
        if (next_week < i32::from(cup.week) && !cup.early) || !Self::slot_free(state, career) {
            return None;
        }
        state.season = this_season(seasons);
        state.entry = u8::try_from(entry).expect("16 Super Cups at most");
        state.round = NationalRound::Open;
        state.won = false;
        state.other = 0;
        state.winner = 0;
        if seasons == 0 && cup.from_second_season {
            return None;
        }
        let clubs = self.entrants(state, (career, winners), entry)?;
        let own = clubs.iter().rposition(|&club| club == career.club)?;
        let pair = own / PAIR * PAIR;
        if clubs.len() == FINAL_FOUR {
            let other = if own < PAIR { PAIR } else { 0 };
            let seed = decision_seed(seasons, u32::from(cup.seed));
            let tie = (clubs[other], clubs[other + 1]);
            state.other = Self::decide(state, (seasons, entry), tie, seed);
            state.round = NationalRound::SemiFinal;
        }
        Some(self.build(
            state,
            (cup, TieKind::National),
            (clubs[pair], clubs[pair + 1]),
            (clubs.len() == PAIR, floor),
        ))
    }

    /// The season's start (`SuperCup_SeasonStart`): an early tie built, at the week before the
    /// calendar's first entry's (`first_key`, its key; none without entries).
    pub fn season_start(
        &self,
        state: &mut SuperCupState,
        (career, winners): (&SuperCupCareer, &Winners),
        first_key: Option<u8>,
    ) -> Option<SlotCup> {
        let week = u16::from(first_key?.saturating_sub(1));
        self.step_at(state, (career, winners), (week, 0))
    }

    /// The calendar at week `week` (`SuperCup_Step`): the career club's tie built for the slot,
    /// never before next week; none.
    pub fn step(
        &self,
        state: &mut SuperCupState,
        (career, winners): (&SuperCupCareer, &Winners),
        week: u16,
    ) -> Option<SlotCup> {
        self.step_at(state, (career, winners), (week, week.wrapping_add(1)))
    }

    /// The decided tie of `team1` and `team2` (`second_won`: the second won), the contest
    /// `comp_id`'s (`SuperCup_TieDecided`): when it is the career club's (`club`) tie built,
    /// its Super Cup's winner kept; a final four's semi-final lost, its final decided now as the
    /// other semi-final was.
    pub fn tie_decided(
        &self,
        state: &mut SuperCupState,
        (seasons, club, comp_id): (u8, u16, u8),
        (team1, team2, second_won): (u16, u16, bool),
    ) {
        let Some(kind) = state.built else {
            return;
        };
        let [home, away] = state.teams;
        let ours = (team1 == home && team2 == away) || (team1 == away && team2 == home);
        if comp_id != self.data.comp_id || !ours {
            return;
        }
        let won = (if second_won { team2 } else { team1 }) == club;
        let winner = if won {
            club
        } else if team1 == club {
            team2
        } else {
            team1
        };
        state.built = None;
        match kind {
            TieKind::Uefa => {
                state.uefa_round = UefaRound::Done;
                state.uefa_won = won;
                state.uefa_winner = winner;
            }
            TieKind::National if state.round == NationalRound::SemiFinal => {
                state.round = if won {
                    NationalRound::FinalDue
                } else {
                    NationalRound::Done
                };
                if !won && state.other != 0 {
                    let entry = usize::from(state.entry);
                    let seed = self
                        .data
                        .cups
                        .get(entry)
                        .map_or(0, |cup| u32::from(cup.seed));
                    let seed = decision_seed(seasons, seed).wrapping_add(1);
                    let tie = (winner, state.other);
                    state.winner = Self::decide(state, (seasons, entry), tie, seed);
                }
            }
            TieKind::National => {
                state.won = won;
                state.round = NationalRound::Done;
                state.winner = winner;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::SuperCups as SuperCupsData;

    use super::super::{NONE, test_cups};
    use super::*;

    /// Season 3's career of `club` of file `country`, the slot free.
    fn career(club: u16, country: u8) -> SuperCupCareer {
        SuperCupCareer {
            plays: true,
            seasons: 3,
            club,
            country,
            slot_free: true,
        }
    }

    /// The cups' state after season end 2: Italy's table (0x1400 first) and its cup (0x1405
    /// winner, 0x1400 finalist: a double), Spain's (0x2300 first, cup 0x2304 over 0x2306), the
    /// European holders (0x0D00, 0x0803, 0x2301).
    fn kept(data: &SuperCupsData) -> SuperCupState {
        let cups = SuperCups { data };
        let mut state = SuperCupState::default();
        let italy: Vec<u16> = (0..20).map(|at| 0x1400 + at).collect();
        let spain: Vec<u16> = (0..20).map(|at| 0x2300 + at).collect();
        cups.table_ended(&mut state, 2, 20, &italy);
        cups.cup_ended(&mut state, 2, 20, (0x1405, 0x1400));
        cups.table_ended(&mut state, 2, 35, &spain);
        cups.cup_ended(&mut state, 2, 35, (0x2304, 0x2306));
        cups.holders_ended(&mut state, 2, [0x0D00, 0x0803, 0x2301]);
        state
    }

    #[test]
    fn a_one_match_super_cup_is_built_from_its_week_as_a_final() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let mut state = kept(&data);
        let winners = Winners::default();
        let champion = career(0x1400, 20);
        assert_eq!(
            cups.step(&mut state, (&champion, &winners), 90),
            None,
            "before its week"
        );
        assert_eq!(state.season, 0, "not handled");
        let built = cups
            .step(&mut state, (&champion, &winners), 92)
            .expect("built");
        assert_eq!(built.teams, vec![0x1400, 0x1405]);
        assert_eq!(built.weeks, [93, 93]);
        assert_eq!(
            (state.built, state.last, state.is_final, state.round),
            (
                Some(TieKind::National),
                Some(TieKind::National),
                true,
                NationalRound::Open
            )
        );
        assert_eq!((state.season, state.entry), (4, 0));
        assert_eq!(
            state.uefa_round,
            UefaRound::Done,
            "not the UEFA Super Cup's club"
        );
        let later = cups.step(&mut state, (&champion, &winners), 100);
        assert_eq!(later, None, "once a season");
        let mut late = kept(&data);
        let built = cups
            .step(&mut late, (&champion, &winners), 120)
            .expect("built");
        assert_eq!(built.weeks, [121, 121], "never before next week");
    }

    #[test]
    fn a_double_takes_the_fallback_and_a_club_not_in_it_plays_nothing() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let winners = Winners::default();
        let mut state = kept(&data);
        state.kept[0].cup = [0x1400, 0x1406];
        let built = cups.step(&mut state, (&career(0x1406, 20), &winners), 92);
        assert_eq!(built.map(|built| built.teams), Some(vec![0x1400, 0x1406]));
        let mut state = kept(&data);
        assert_eq!(
            cups.step(&mut state, (&career(0x1407, 20), &winners), 92),
            None
        );
        assert_eq!(state.season, 4, "handled: neither played nor simulated");
        assert_eq!(state.built, None);
        let mut state = kept(&data);
        state.kept[0].cup = [0x1400, NONE];
        assert_eq!(
            cups.step(&mut state, (&career(0x1400, 20), &winners), 92),
            None,
            "not known"
        );
    }

    #[test]
    fn a_final_four_s_other_semi_final_is_decided_and_its_final_follows_a_win() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let winners = Winners::default();
        let mut state = kept(&data);
        let second = career(0x2301, 35);
        let semi = cups
            .season_start(&mut state, (&second, &winners), Some(60))
            .expect("early");
        assert_eq!(
            semi.teams,
            vec![0x2304, 0x2301],
            "the cup's winner v the second"
        );
        assert_eq!(semi.weeks, [104, 104]);
        assert_eq!(semi.round_rules, vec![0x14]);
        assert_eq!(
            (state.round, state.is_final),
            (NationalRound::SemiFinal, false)
        );
        assert!(
            [0x2300, 0x2306].contains(&state.other),
            "the champion v the finalist: {:04X}",
            state.other
        );
        let other = state.other;
        cups.tie_decided(&mut state, (3, 0x2301, 249), (0x2304, 0x2301, true));
        assert_eq!(
            (state.built, state.round, state.winner),
            (None, NationalRound::FinalDue, 0)
        );
        assert_eq!(
            cups.step(&mut state, (&second, &winners), 103),
            None,
            "before the final's week"
        );
        let final_tie = cups
            .step(&mut state, (&second, &winners), 104)
            .expect("the final");
        assert_eq!(final_tie.teams, vec![0x2301, other]);
        assert_eq!(final_tie.weeks, [105, 105]);
        assert_eq!((state.round, state.is_final), (NationalRound::Done, true));
        cups.tie_decided(&mut state, (3, 0x2301, 249), (0x2301, other, false));
        assert_eq!((state.won, state.winner), (true, 0x2301));
    }

    #[test]
    fn a_lost_semi_final_decides_the_final() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let winners = Winners::default();
        let mut state = kept(&data);
        let champion = career(0x2300, 35);
        let semi = cups
            .step(&mut state, (&champion, &winners), 10)
            .expect("early");
        assert_eq!(semi.teams, vec![0x2300, 0x2306]);
        let other = state.other;
        cups.tie_decided(&mut state, (3, 0x2300, 249), (0x2300, 0x2306, true));
        assert_eq!(state.round, NationalRound::Done);
        assert!(
            [0x2306, other].contains(&state.winner),
            "{:04X}",
            state.winner
        );
        assert!(!state.won);
        let expected = SuperCups::decide(
            &state,
            (3, 1),
            (0x2306, other),
            decision_seed(3, 132).wrapping_add(1),
        );
        assert_eq!(state.winner, expected);
    }

    #[test]
    fn the_uefa_super_cup_comes_first_and_waits_while_its_tie_is_played() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let winners = Winners::default();
        let mut state = kept(&data);
        let holder = career(0x0803, 8);
        let built = cups
            .step(&mut state, (&holder, &winners), 30)
            .expect("early");
        assert_eq!(built.teams, vec![0x0D00, 0x0803]);
        assert_eq!(built.names[0], "UEFA SUPER CUP");
        assert_eq!(
            (state.built, state.uefa_round),
            (Some(TieKind::Uefa), UefaRound::Built)
        );
        assert_eq!(
            cups.step(&mut state, (&holder, &winners), 31),
            None,
            "pending"
        );
        cups.tie_decided(&mut state, (3, 0x0803, 249), (0x0D00, 0x0803, false));
        assert_eq!(
            (
                state.uefa_round,
                state.uefa_won,
                state.uefa_winner,
                state.built
            ),
            (UefaRound::Done, false, 0x0D00, None)
        );
        let mut both = kept(&data);
        both.holders = [0x0D00, 0x0D00, 0x2301];
        let spain = career(0x2301, 35);
        let built = cups
            .step(&mut both, (&spain, &winners), 30)
            .expect("the Conference's");
        assert_eq!(built.teams, vec![0x0D00, 0x2301]);
        let national = cups.step(&mut both, (&spain, &winners), 31);
        assert_eq!(national, None, "the national one waits for the slot");
    }

    #[test]
    fn the_first_season_plays_its_real_entrants_but_a_summer_one() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let winners = Winners::default();
        let first = |club, country| SuperCupCareer {
            seasons: 0,
            ..career(club, country)
        };
        let mut state = SuperCupState::default();
        let built = cups.step(&mut state, (&first(0x1408, 20), &winners), 92);
        assert_eq!(built.map(|built| built.teams), Some(vec![0x1400, 0x1408]));
        let mut state = SuperCupState::default();
        assert_eq!(
            cups.step(&mut state, (&first(0x3C04, 60), &winners), 60),
            None
        );
        assert_eq!(
            (state.season, state.uefa_season),
            (1, 1),
            "handled, not played"
        );
        assert_eq!(state.uefa_round, UefaRound::Done);
    }

    #[test]
    fn nothing_is_built_outside_a_club_s_career_or_with_the_slot_taken() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let winners = Winners::default();
        let mut state = kept(&data);
        let national = SuperCupCareer {
            plays: false,
            ..career(0x1400, 20)
        };
        assert_eq!(cups.step(&mut state, (&national, &winners), 92), None);
        assert_eq!(state, kept(&data));
        let taken = SuperCupCareer {
            slot_free: false,
            ..career(0x1400, 20)
        };
        assert_eq!(cups.step(&mut state, (&taken, &winners), 92), None);
        assert_eq!(state, kept(&data), "nothing handled");
        state.built = Some(TieKind::Uefa);
        state.uefa_season = 4;
        state.uefa_round = UefaRound::Done;
        let free = career(0x1400, 20);
        assert_eq!(
            cups.step(&mut state, (&free, &winners), 92),
            None,
            "its own tie to play"
        );
        assert_eq!(cups.season_start(&mut state, (&free, &winners), None), None);
    }

    #[test]
    fn another_contest_s_or_another_tie_s_result_is_not_the_super_cup_s() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let mut state = SuperCupState {
            built: Some(TieKind::National),
            teams: [0x1400, 0x1405],
            ..SuperCupState::default()
        };
        let before = state.clone();
        cups.tie_decided(&mut state, (3, 0x1400, 201), (0x1400, 0x1405, false));
        assert_eq!(state, before, "another contest");
        cups.tie_decided(&mut state, (3, 0x1400, 249), (0x1400, 0x1406, false));
        assert_eq!(state, before, "another tie");
        cups.tie_decided(&mut state, (3, 0x1400, 249), (0x1405, 0x1400, false));
        assert_eq!(
            (state.won, state.winner, state.round),
            (false, 0x1405, NationalRound::Done)
        );
    }
}
