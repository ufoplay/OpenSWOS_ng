//! What a season end keeps for the next season's Super Cups (upstream `SuperCup_TableEnded`,
//! `SuperCup_CupEnded`, `SuperCup_HoldersEnded`), the club each rule names from it (`rule_club`,
//! gplay.c `sc_rule`) and a tie nobody plays decided (`decide`).

use openswos_world_rules_resource::{EntrantRule, SuperCupLeague};

use super::{
    HOLDERS, KeptClubs, NONE, PAIR, SuperCupState, SuperCups, TABLE, last_season, this_season,
};
use crate::competition::rules_library::{WINNERS, Winners, below};

/// A club's place last season when it had none (`sc_rank`'s 9). Faithful to the original: a
/// club without one ranks above the 10th and those after it.
const NO_PLACE: usize = 9;

/// A decision's draw: below 5, the better placed winning below 3 (3 in 5).
const DECISION_DRAWS: u32 = 5;

/// See [`DECISION_DRAWS`].
const BETTER_WINS: u32 = 3;

/// A SEASON WINNERS page's entry of a knockout play-off's winner (`'K'`).
const KNOCKOUT_WINNER: u8 = b'K';

/// The places the rules name: the champion, the second, the third, the fourth.
const PLACES: [usize; 4] = [1, 2, 3, 4];

impl KeptClubs {
    /// Last season's club at place `place` (from 1), 0 none (`place`).
    fn place(&self, place: usize, seasons: u8) -> u16 {
        let kept = last_season(self.season, seasons)
            && place <= usize::from(self.clubs)
            && self.table[place - 1] != NONE;
        if kept { self.table[place - 1] } else { 0 }
    }

    /// `team`'s place last season (from 1), [`NO_PLACE`] none (`rank_of`).
    fn rank_of(&self, team: u16, seasons: u8) -> usize {
        if !last_season(self.season, seasons) {
            return NO_PLACE;
        }
        let clubs = usize::from(self.clubs).min(TABLE);
        self.table[..clubs]
            .iter()
            .position(|&listed| listed == team)
            .map_or(NO_PLACE, |at| at + 1)
    }
}

impl SuperCups<'_> {
    /// Country `country`'s top division's final order kept for its Super Cup (upstream
    /// `SuperCup_TableEnded`, `top_table` the season end's `LeaguePlayoffs_TopTable`): its first
    /// 24 places, none kept of fewer than 2.
    pub fn table_ended(
        &self,
        state: &mut SuperCupState,
        seasons: u8,
        country: u8,
        top_table: &[u16],
    ) {
        let Some(entry) = self.entry_of(SuperCupLeague::Country(country)) else {
            return;
        };
        let clubs = top_table.len().min(TABLE);
        if clubs < PAIR {
            return;
        }
        let kept = &mut state.kept[entry];
        for (at, place) in kept.table.iter_mut().enumerate() {
            *place = if at < clubs { top_table[at] } else { NONE };
        }
        kept.clubs = u8::try_from(clubs).expect("24 places at most");
        kept.season = this_season(seasons);
    }

    /// Country `country`'s national cup decided: its winner and finalist kept for its Super Cup
    /// (`SuperCup_CupEnded`).
    pub fn cup_ended(
        &self,
        state: &mut SuperCupState,
        seasons: u8,
        country: u8,
        (winner, finalist): (u16, u16),
    ) {
        let Some(entry) = self.entry_of(SuperCupLeague::Country(country)) else {
            return;
        };
        let kept = &mut state.kept[entry];
        kept.cup = [winner, finalist];
        kept.cup_season = this_season(seasons);
    }

    /// The European cups' holders kept for the UEFA Super Cup, when the world has one
    /// (`SuperCup_HoldersEnded`).
    pub fn holders_ended(&self, state: &mut SuperCupState, seasons: u8, holders: [u16; HOLDERS]) {
        if self.entry_of(SuperCupLeague::Uefa).is_none() {
            return;
        }
        state.holders = holders;
        state.holders_season = this_season(seasons);
    }

    /// The club `rule` names for Super Cup `entry` from what the season end just past kept
    /// (`winners`: its SEASON WINNERS page), 0 none or not known (`rule_club`).
    pub(super) fn rule_club(
        &self,
        (state, seasons, winners): (&SuperCupState, u8, &Winners),
        entry: usize,
        rule: Option<EntrantRule>,
    ) -> u16 {
        let Some(rule) = rule else {
            return 0;
        };
        let kept = &state.kept[entry];
        let known = |season: u8, club: u16| {
            if last_season(season, seasons) && club != NONE {
                club
            } else {
                0
            }
        };
        let holder = |at: usize| known(state.holders_season, state.holders[at]);
        let title = |at: usize| {
            let played_off = self.data.cups[entry].titles[at];
            if !last_season(winners.season, seasons) {
                return 0;
            }
            let count = usize::from(winners.count).min(WINNERS);
            winners.entries[..count]
                .iter()
                .find(|listed| listed.kind == KNOCKOUT_WINNER && listed.index == played_off)
                .map_or(0, |listed| listed.team)
        };
        let [champion, second, third, fourth] = PLACES;
        let [cup_winner, cup_finalist] = kept.cup;
        match rule {
            EntrantRule::Champion => kept.place(champion, seasons),
            EntrantRule::Second => kept.place(second, seasons),
            EntrantRule::Third => kept.place(third, seasons),
            EntrantRule::Fourth => kept.place(fourth, seasons),
            EntrantRule::CupWinner => known(kept.cup_season, cup_winner),
            EntrantRule::CupFinalist => known(kept.cup_season, cup_finalist),
            EntrantRule::ChampionsLeague => holder(0),
            EntrantRule::EuropaLeague => holder(1),
            EntrantRule::ConferenceLeague => holder(HOLDERS - 1),
            EntrantRule::FirstTitle => title(0),
            EntrantRule::SecondTitle => title(1),
        }
    }

    /// The winner of a tie of `a` and `b` nobody plays, Super Cup `entry`'s: the better placed
    /// of last season (the first of two alike) wins 3 draws in 5 of the generator seeded
    /// `seed` (`decide`).
    pub(super) fn decide(
        state: &SuperCupState,
        (seasons, entry): (u8, usize),
        (a, b): (u16, u16),
        seed: u32,
    ) -> u16 {
        let rank = |team| {
            state
                .kept
                .get(entry)
                .map_or(NO_PLACE, |kept| kept.rank_of(team, seasons))
        };
        let (better, worse) = if rank(a) <= rank(b) { (a, b) } else { (b, a) };
        let mut generator = seed;
        if below(&mut generator, DECISION_DRAWS) < BETTER_WINS {
            better
        } else {
            worse
        }
    }
}

#[cfg(test)]
mod tests {
    use openswos_world_rules_resource::SuperCups as SuperCupsData;

    use super::super::test_cups;
    use super::*;
    use crate::competition::rules_library::WinnersEntry;

    /// The cups' state after season end `seasons` - 1 kept Italy's table of `clubs` clubs
    /// (words 0x1400 on) and its cup's `winner` and `finalist`.
    fn kept_italy(data: &SuperCupsData, seasons: u8, clubs: u16, cup: (u16, u16)) -> SuperCupState {
        let cups = SuperCups { data };
        let mut state = SuperCupState::default();
        let table: Vec<u16> = (0..clubs).map(|at| 0x1400 + at).collect();
        cups.table_ended(&mut state, seasons - 1, 20, &table);
        cups.cup_ended(&mut state, seasons - 1, 20, cup);
        state
    }

    #[test]
    fn a_season_end_keeps_a_league_s_first_24_places_and_its_cup() {
        let data = test_cups();
        let state = kept_italy(&data, 3, 30, (0x1407, 0x1409));
        let italy = &state.kept[0];
        assert_eq!((italy.season, italy.clubs, italy.cup_season), (3, 24, 3));
        assert_eq!(italy.table[23], 0x1417);
        assert_eq!(italy.cup, [0x1407, 0x1409]);
        let short = kept_italy(&data, 3, 18, (NONE, NONE));
        assert_eq!(short.kept[0].table[17..19], [0x1411, NONE], "none past it");
        assert_eq!(short.kept[0].cup, [NONE, NONE]);
        let none = kept_italy(&data, 3, 1, (0, 0));
        assert_eq!(none.kept[0].season, 0, "fewer than 2 clubs: none kept");
        assert_eq!(none.kept[0].table, [0; TABLE]);
    }

    #[test]
    fn a_league_without_a_super_cup_and_a_world_without_the_uefa_one_keep_nothing() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let mut state = SuperCupState::default();
        cups.table_ended(&mut state, 0, 8, &[0x0800, 0x0801]);
        cups.cup_ended(&mut state, 0, 8, (0x0800, 0x0801));
        assert_eq!(state, SuperCupState::default());
        cups.holders_ended(&mut state, 4, [0x0D00, 0x0803, NONE]);
        assert_eq!(
            (state.holders_season, state.holders),
            (5, [0x0D00, 0x0803, NONE])
        );
        let national = SuperCupsData {
            comp_id: 249,
            cups: data.cups[..1].to_vec(),
        };
        let mut state = SuperCupState::default();
        SuperCups { data: &national }.holders_ended(&mut state, 4, [1, 2, 3]);
        assert_eq!(state, SuperCupState::default());
    }

    #[test]
    fn a_rule_names_last_season_s_club_and_none_of_another_season() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let mut state = kept_italy(&data, 3, 20, (0x1407, NONE));
        cups.holders_ended(&mut state, 2, [0x0D00, 0x0803, 0x2301]);
        let winners = Winners::default();
        let club = |state: &SuperCupState, seasons, entry, rule| {
            cups.rule_club((state, seasons, &winners), entry, Some(rule))
        };
        assert_eq!(club(&state, 3, 0, EntrantRule::Champion), 0x1400);
        assert_eq!(club(&state, 3, 0, EntrantRule::Fourth), 0x1403);
        assert_eq!(club(&state, 3, 0, EntrantRule::CupWinner), 0x1407);
        assert_eq!(club(&state, 3, 0, EntrantRule::CupFinalist), 0, "none");
        assert_eq!(club(&state, 3, 3, EntrantRule::EuropaLeague), 0x0803);
        assert_eq!(club(&state, 3, 3, EntrantRule::ConferenceLeague), 0x2301);
        assert_eq!(
            club(&state, 4, 0, EntrantRule::Champion),
            0,
            "an older season's"
        );
        assert_eq!(club(&state, 4, 3, EntrantRule::ChampionsLeague), 0);
        assert_eq!(cups.rule_club((&state, 3, &winners), 0, None), 0);
        state.kept[0].table[1] = NONE;
        assert_eq!(club(&state, 3, 0, EntrantRule::Second), 0);
        state.kept[0].clubs = 2;
        assert_eq!(club(&state, 3, 0, EntrantRule::Third), 0, "past its clubs");
    }

    #[test]
    fn a_stage_title_s_winner_is_its_play_off_s_knockout_winner() {
        let data = test_cups();
        let cups = SuperCups { data: &data };
        let state = SuperCupState::default();
        let mut winners = Winners {
            season: 3,
            count: 3,
            ..Winners::default()
        };
        winners.entries[..3].copy_from_slice(&[
            WinnersEntry {
                kind: b'L',
                index: 3,
                team: 0x3C01,
            },
            WinnersEntry {
                kind: b'K',
                index: 3,
                team: 0x3C02,
            },
            WinnersEntry {
                kind: b'K',
                index: 5,
                team: 0x3C03,
            },
        ]);
        let title = |winners: &Winners, rule| cups.rule_club((&state, 3, winners), 2, Some(rule));
        assert_eq!(title(&winners, EntrantRule::FirstTitle), 0x3C02);
        assert_eq!(title(&winners, EntrantRule::SecondTitle), 0x3C03);
        winners.count = 2;
        assert_eq!(
            title(&winners, EntrantRule::SecondTitle),
            0,
            "past its entries"
        );
        winners.season = 2;
        assert_eq!(title(&winners, EntrantRule::FirstTitle), 0, "an older page");
    }

    #[test]
    fn the_better_placed_wins_three_draws_in_five() {
        let data = test_cups();
        let state = kept_italy(&data, 3, 20, (NONE, NONE));
        let decide = |a, b, seed| SuperCups::decide(&state, (3, 0), (a, b), seed);
        let draw = |seed: u32| {
            let mut generator = seed;
            below(&mut generator, DECISION_DRAWS)
        };
        let better = (0..)
            .find(|&seed| draw(seed) < BETTER_WINS)
            .expect("a seed");
        let worse = (0..)
            .find(|&seed| draw(seed) >= BETTER_WINS)
            .expect("a seed");
        assert_eq!(
            decide(0x1405, 0x1402, better),
            0x1402,
            "the 3rd over the 6th"
        );
        assert_eq!(decide(0x1402, 0x1405, better), 0x1402);
        assert_eq!(decide(0x1405, 0x1402, worse), 0x1405);
        assert_eq!(
            decide(0x0800, 0x0801, better),
            0x0800,
            "both unplaced: the first"
        );
        assert_eq!(decide(0x0800, 0x1407, better), 0x1407, "the 8th over none");
        assert_eq!(
            decide(0x1413, 0x0800, better),
            0x0800,
            "none (9th) over the 20th"
        );
        let at_the_boundary = (0..)
            .find(|&seed| draw(seed) == BETTER_WINS - 1)
            .expect("a seed");
        assert_eq!(decide(0x1405, 0x1402, at_the_boundary), 0x1402);
        let past = SuperCups::decide(&state, (3, super::super::MAX), (0x1405, 0x1402), better);
        assert_eq!(past, 0x1405, "no kept table past the cups': both unplaced");
    }
}
