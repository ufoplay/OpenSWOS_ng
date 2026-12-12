//! The bench's menu (upstream `leaveSubsMenu`, `benchMenuHandleControls`,
//! `trainingSwapBenchTeams`, `isThisPlayerOkToSelect`, `firePressedInSubsMenu`,
//! `showFormationMenu`, `subsBenchOff`, `opponentListAllowed`, `opponentListControls`): the
//! cursor over the coach and the substitutes, a fire choosing one (or the marking from the
//! coach), left or right leaving; a training game's benches swapped; a world's opponent's squad
//! paged.

use super::super::game_state::init_current_goal_highlight;
use super::super::game_types::GameState;
use super::super::goalkeeper::check_if_goalkeeper_claimed_the_ball;
use super::super::portable::TeamSide;
use super::places::player;
use super::{Bench, BenchError, DOWN, LEFT, NO_DIRECTION, RIGHT, UP, side, word};
use crate::state::BenchMenu;

/// The places of the eleven (a substitute's place is the bench's index plus 10).
const ELEVEN: u16 = 11;

/// See [`ELEVEN`].
const SUBSTITUTES_FROM: u16 = 10;

/// The reserve goalkeeper's place.
const RESERVE_KEEPER: u16 = 11;

/// The bench's last index of the game's (its fifth substitute).
const GAME_LAST: u16 = 5;

/// A substitute's record's bytes: an unplaced one's answer is his place's offset.
const RECORD_BYTES: u16 = 61;

/// The bench's size over which its first place is the goalkeeper's only (`> 127`).
const KEEPER_FIRST_PLACE: u16 = 127;

/// The eleven's places a page of the opponent's squad shows.
const PAGE_PLACES: i32 = 11;

/// The cards a player sent off holds (two yellows).
pub(super) const SENT_OFF_CARDS: u8 = 2;

impl Bench<'_> {
    /// The bench's last index (upstream `LongBench_Last`): a long bench's last substitute's
    /// outside training, the game's fifth.
    pub(super) fn last_index(&self) -> u16 {
        let places = self.rules.bench_places.0;
        if places > super::super::rules::GAME_PLACES && !self.rules.training {
            places - ELEVEN
        } else {
            GAME_LAST
        }
    }

    /// The substitutes a team may make (upstream `LongBench_SubsAllowed`): the competition's, one
    /// more once extra time is on when it allows one.
    pub(super) fn subs_allowed(&self) -> u16 {
        let extra = self.rules.extra_time_sub && self.state.flow.extra_time_state.cast_signed() < 0;
        self.rules.max_subs.wrapping_add(u16::from(extra))
    }

    /// The bench left (upstream `leaveSubsMenu`): the goal highlight restarted, the camera's
    /// way back timed, a keeper's ball claimed again, the menu and the taps cleared.
    pub(super) fn leave_subs_menu(&mut self) -> Result<(), BenchError> {
        init_current_goal_highlight(self.state).map_err(BenchError::Highlight)?;
        self.state.bench.bench_off = 1;
        self.state.camera.camera_leaving_subs_timer =
            self.style.timers().camera_leaving_subs.cast_unsigned();
        self.state.bench.leaving_subs_menu = 1;
        check_if_goalkeeper_claimed_the_ball(self.state, self.style).map_err(BenchError::Keeper)?;
        let bench = &mut self.state.bench;
        bench.bench1_called = 0;
        bench.bench2_called = 0;
        bench.in_substitutes_menu = 0;
        bench.subs_teams_swapped = 0;
        bench.subs_state = BenchMenu::Bench;
        bench.pl_to_be_substituted_pos = NO_DIRECTION;
        bench.pl1_bench_timeout_counter = 0;
        bench.pl2_bench_timeout_counter = 0;
        bench.subs_prev_pl1_direction = NO_DIRECTION;
        bench.subs_prev_pl2_direction = NO_DIRECTION;
        bench.subs_pl1_tap_count = 0;
        bench.subs_pl2_tap_count = 0;
        self.state.unregistered.overlay_active = 0;
        Ok(())
    }

    /// The menu's controls (upstream `benchMenuHandleControls`): each state's handler; on the
    /// bench itself, the bench called again or left or right leaving, up and down the cursor,
    /// fire the substitute's (or the coach's marking).
    pub(super) fn menu_controls(&mut self) -> Result<(), BenchError> {
        let bench = &self.state.bench;
        if bench.substitute_in_progress != 0 {
            return Ok(());
        }
        match bench.subs_state {
            BenchMenu::Bench => {}
            BenchMenu::Substituting => return self.select_player_to_substitute(),
            BenchMenu::SendingOff => return self.sending_off_fire(),
            BenchMenu::Formation => return self.formation_controls(),
            BenchMenu::Marking => return self.mark_players(),
            BenchMenu::Opponent => {
                self.opponent_list_controls();
                return Ok(());
            }
            BenchMenu::Other(_) => return Ok(()),
        }
        let called = match side(bench.bench_team)? {
            TeamSide::Top => bench.bench1_called,
            TeamSide::Bottom => bench.bench2_called,
        };
        if called != 0 {
            return self.leave_subs_menu();
        }
        let direction = bench.subs_direction;
        let inverted = self.rules.training && bench.subs_training_top_team != 0;
        let (down, up) = if inverted { (UP, DOWN) } else { (DOWN, UP) };
        if direction == down {
            return self.cursor_down();
        }
        if direction == up {
            return self.cursor_up();
        }
        if direction == RIGHT || direction == LEFT {
            return self.leave_subs_menu();
        }
        if self.state.controls.subs_fire != 0 {
            return self.fire_pressed();
        }
        Ok(())
    }

    /// Whether the keeper holds the ball.
    fn keeper_holds_ball(&self) -> bool {
        self.state.flow.game_state == word(GameState::KeeperHoldsBall)
    }

    /// The cursor down the bench to the next substitute who may come on, back up from past the
    /// last (upstream `move_down`).
    fn cursor_down(&mut self) -> Result<(), BenchError> {
        if self.keeper_holds_ball() {
            return Ok(());
        }
        self.state.bench.subs_block_directions = 1;
        let last = self.last_index();
        if self.state.bench.bench_player_index == last {
            return Ok(());
        }
        loop {
            let bench = &mut self.state.bench;
            bench.bench_player_index = bench.bench_player_index.wrapping_add(1);
            if bench.bench_player_index == last.wrapping_add(1) {
                return self.scan_back();
            }
            if self.ok_to_select()? >= 0 {
                return Ok(());
            }
        }
    }

    /// The cursor up the bench (upstream `move_up`): from the coach a training game's benches
    /// swapped or a world's opponent's squad shown.
    fn cursor_up(&mut self) -> Result<(), BenchError> {
        let training = self.rules.training;
        if training && self.state.bench.bench_player_index == 0 {
            return self.training_swap();
        }
        if self.keeper_holds_ball() && !training {
            return Ok(());
        }
        self.state.bench.subs_block_directions = 1;
        if self.state.bench.bench_player_index == 0 {
            if self.rules.opponent_squad && !self.rules.online {
                self.state.bench.subs_state = BenchMenu::Opponent;
                self.state.unregistered.opponent_page = 0;
                self.state.bench.subs_block_fire = 1;
                self.state.unregistered.overlay_active = 1;
            }
            return Ok(());
        }
        self.scan_back()
    }

    /// The cursor back up to the previous substitute who may come on, the coach at most
    /// (upstream `scan_backward`).
    fn scan_back(&mut self) -> Result<(), BenchError> {
        loop {
            let bench = &mut self.state.bench;
            bench.bench_player_index = bench.bench_player_index.wrapping_sub(1);
            if bench.bench_player_index == 0 {
                return Ok(());
            }
            if self.ok_to_select()? >= 0 {
                return Ok(());
            }
        }
    }

    /// A training game's two benches swapped (upstream `trainingSwapBenchTeams`): the other
    /// team's bench, its game record.
    fn training_swap(&mut self) -> Result<(), BenchError> {
        let team = side(self.state.bench.bench_team)?;
        let other = side(self.state.teams.info(team).opponents_team)?;
        let game = if self.state.teams.info(other).team_number == 2 {
            TeamSide::Bottom
        } else {
            TeamSide::Top
        };
        let bench = &mut self.state.bench;
        bench.subs_teams_swapped ^= 1;
        bench.subs_training_top_team ^= 1;
        std::mem::swap(&mut bench.bench_y, &mut bench.opponent_bench_y);
        bench.bench_team = super::super::portable::Pointer::To(other);
        bench.bench_team_game = super::super::portable::Pointer::To(game);
        Ok(())
    }

    /// Whether the cursor's substitute may come on (upstream `isThisPlayerOkToSelect`): negative
    /// when the team has made its substitutions, he is not on the bench or he was sent off.
    /// Faithful to the original: a substitute of no position answers his place's offset, not
    /// negative: he may.
    pub(super) fn ok_to_select(&self) -> Result<i16, BenchError> {
        let bench = &self.state.bench;
        let team = side(bench.bench_team)?;
        let made = if self.state.teams.info(team).team_number == 1 {
            bench.team1_num_subs
        } else {
            bench.team2_num_subs
        };
        if made == self.subs_allowed() {
            return Ok(-1);
        }
        let place = bench.bench_player_index.wrapping_add(SUBSTITUTES_FROM);
        let substitute = player(self.state, side(bench.bench_team_game)?, place)?;
        if substitute.skip != 0 {
            return Ok(-1);
        }
        if substitute.position < 0 {
            return Ok(place.wrapping_mul(RECORD_BYTES).cast_signed());
        }
        if substitute.num_yellow_cards.cast_unsigned() >= SENT_OFF_CARDS {
            return Ok(-1);
        }
        Ok(0)
    }

    /// Fire on the bench (upstream `firePressedInSubsMenu`): on the coach the marking; on a
    /// substitute who may come on, whom to take off, from the eleven's player of his position.
    fn fire_pressed(&mut self) -> Result<(), BenchError> {
        let index = self.state.bench.bench_player_index;
        if index == 0 {
            let bench = &mut self.state.bench;
            bench.selected_player_in_subs = NO_DIRECTION;
            bench.subs_state = BenchMenu::Marking;
            bench.subs_block_fire = 1;
            bench.pl_to_be_substituted_ord = NO_DIRECTION;
            bench.pl_to_be_substituted_pos = NO_DIRECTION;
            self.state.unregistered.overlay_active = 1;
            return Ok(());
        }
        let before = index - 1;
        if before.cast_signed() < 0 {
            return Ok(());
        }
        let place = before.wrapping_add(ELEVEN);
        let substitute = player(self.state, side(self.state.bench.bench_team_game)?, place)?;
        if substitute.position < 0 || substitute.num_yellow_cards.cast_unsigned() >= SENT_OFF_CARDS
        {
            return Ok(());
        }
        let bench = &mut self.state.bench;
        bench.subs_state = BenchMenu::Substituting;
        bench.subs_block_fire = 1;
        bench.pl_to_enter_game_index = index.wrapping_add(SUBSTITUTES_FROM);
        self.state.unregistered.overlay_active = 1;
        if self.rules.bench_size > KEEPER_FIRST_PLACE
            && self.state.bench.pl_to_enter_game_index == RESERVE_KEEPER
        {
            self.state.bench.pl_to_be_substituted_pos = 0;
            return Ok(());
        }
        self.find_initial_player_to_be_substituted()
    }

    /// The formation's menu (upstream `showFormationMenu`): its entry the team's tactics.
    pub(super) fn show_formation_menu(&mut self) -> Result<(), BenchError> {
        let team = side(self.state.bench.bench_team)?;
        let tactics = self.state.teams.info(team).tactics;
        let bench = &mut self.state.bench;
        bench.subs_state = BenchMenu::Formation;
        bench.subs_block_fire = 1;
        bench.selected_formation_entry = tactics.cast_unsigned();
        self.state.unregistered.overlay_active = 1;
        Ok(())
    }

    /// Back to the bench (upstream `subsBenchOff`).
    pub(super) fn subs_bench_off(&mut self) {
        let bench = &mut self.state.bench;
        bench.subs_state = BenchMenu::Bench;
        bench.subs_block_directions = 1;
        bench.subs_block_fire = 1;
        self.state.unregistered.overlay_active = 0;
    }

    /// The opponent's squad's pages (upstream `opponentListControls`): fire, left or right back
    /// to the bench; down and up the pages, the eleven's and the bench's eleven a page.
    fn opponent_list_controls(&mut self) {
        let direction = self.state.bench.subs_direction;
        if self.state.controls.subs_fire != 0 || direction == RIGHT || direction == LEFT {
            self.subs_bench_off();
            return;
        }
        let places = i32::from(self.rules.bench_places.0);
        let pages = 1 + (places - PAGE_PLACES + PAGE_PLACES - 1) / PAGE_PLACES;
        let page = i32::from(self.state.unregistered.opponent_page);
        if direction == DOWN && page + 1 < pages {
            self.state.unregistered.opponent_page += 1;
            self.state.bench.subs_block_directions = 1;
        } else if direction == UP && page > 0 {
            self.state.unregistered.opponent_page -= 1;
            self.state.bench.subs_block_directions = 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::rules::{BenchPlaces, MatchRules};
    use super::super::super::state::MatchState;
    use super::super::tests::{Fixture, stopped};
    use super::*;
    use crate::portable::Pointer;
    use openswos_game_style::Amiga50Hz;

    /// `check` run on a bench of `state` under `rules`.
    fn on_bench<T>(
        state: &mut MatchState,
        rules: &MatchRules,
        check: impl FnOnce(&mut Bench<'_>) -> T,
    ) -> T {
        let fixture = Fixture::new();
        let mut bench = Bench {
            state,
            style: &Amiga50Hz,
            rules,
            set_up: fixture.set_up(),
        };
        check(&mut bench)
    }

    #[test]
    fn a_long_bench_s_last_index_is_its_last_substitute_s() {
        let mut state = stopped();
        let long = MatchRules {
            bench_places: BenchPlaces(20),
            ..MatchRules::default()
        };
        assert_eq!(
            on_bench(&mut state, &MatchRules::default(), |b| b.last_index()),
            GAME_LAST
        );
        assert_eq!(on_bench(&mut state, &long, |b| b.last_index()), 9);
        let training = MatchRules {
            training: true,
            ..long
        };
        assert_eq!(
            on_bench(&mut state, &training, |b| b.last_index()),
            GAME_LAST
        );
    }

    #[test]
    fn extra_time_allows_a_substitute_more() {
        let mut state = stopped();
        let rules = MatchRules {
            max_subs: 3,
            extra_time_sub: true,
            ..MatchRules::default()
        };
        assert_eq!(on_bench(&mut state, &rules, |b| b.subs_allowed()), 3);
        state.flow.extra_time_state = 1u16.wrapping_neg();
        assert_eq!(on_bench(&mut state, &rules, |b| b.subs_allowed()), 4);
    }

    /// A state with the top team's bench open on its coach, its substitutes on the bench.
    fn bench_open() -> MatchState {
        let mut state = stopped();
        state.bench.bench_team = Pointer::To(TeamSide::Top);
        state.bench.bench_team_game = Pointer::To(TeamSide::Top);
        for player in &mut state.teams.top_team_in_game.players {
            player.position = 3;
        }
        state
    }

    #[test]
    fn the_cursor_moves_down_to_a_substitute_who_may_come_on() {
        let mut state = bench_open();
        state.teams.top_team_in_game.players[11].skip = 1;
        let rules = MatchRules {
            max_subs: 3,
            ..MatchRules::default()
        };
        state.bench.subs_direction = DOWN;
        on_bench(&mut state, &rules, |b| b.menu_controls()).expect("moved");
        assert_eq!(state.bench.bench_player_index, 2);
        state.flow.game_state = word(GameState::KeeperHoldsBall);
        on_bench(&mut state, &rules, |b| b.menu_controls()).expect("held");
        assert_eq!(state.bench.bench_player_index, 2);
    }

    #[test]
    fn no_substitutes_left_none_may_be_selected() {
        let mut state = bench_open();
        state.bench.bench_player_index = 1;
        state.bench.team1_num_subs = 3;
        let rules = MatchRules {
            max_subs: 3,
            ..MatchRules::default()
        };
        assert_eq!(on_bench(&mut state, &rules, |b| b.ok_to_select()), Ok(-1));
        state.bench.team1_num_subs = 0;
        state.teams.top_team_in_game.players[11].position = -1;
        assert_eq!(
            on_bench(&mut state, &rules, |b| b.ok_to_select()),
            Ok(11 * 61)
        );
    }

    #[test]
    fn the_cursor_stops_at_the_last_substitute() {
        let mut state = bench_open();
        state.bench.bench_player_index = GAME_LAST;
        state.bench.subs_direction = DOWN;
        let rules = MatchRules {
            max_subs: 3,
            ..MatchRules::default()
        };
        on_bench(&mut state, &rules, |b| b.menu_controls()).expect("held");
        assert_eq!(state.bench.bench_player_index, GAME_LAST);
        state.bench.bench_player_index = GAME_LAST - 1;
        state.teams.top_team_in_game.players[usize::from(GAME_LAST + SUBSTITUTES_FROM)].skip = 1;
        on_bench(&mut state, &rules, |b| b.menu_controls()).expect("back");
        assert_eq!(state.bench.bench_player_index, GAME_LAST - 1);
    }

    #[test]
    fn up_from_the_coach_swaps_a_training_game_s_benches() {
        let mut state = bench_open();
        state.bench.subs_direction = UP;
        state.bench.bench_y = 1;
        state.bench.opponent_bench_y = 2;
        let training = MatchRules {
            training: true,
            ..MatchRules::default()
        };
        on_bench(&mut state, &training, |b| b.menu_controls()).expect("swapped");
        let bench = &state.bench;
        assert_eq!(bench.bench_team, Pointer::To(TeamSide::Bottom));
        assert_eq!(bench.bench_team_game, Pointer::To(TeamSide::Bottom));
        assert_eq!((bench.bench_y, bench.opponent_bench_y), (2, 1));
        assert_eq!(
            (bench.subs_teams_swapped, bench.subs_training_top_team),
            (1, 1)
        );
        assert_eq!(bench.subs_block_directions, 0);
    }

    #[test]
    fn up_from_the_coach_shows_a_world_s_opponent_s_squad() {
        let mut state = bench_open();
        state.bench.subs_direction = UP;
        state.unregistered.opponent_page = 3;
        let squad = MatchRules {
            opponent_squad: true,
            ..MatchRules::default()
        };
        on_bench(&mut state, &squad, |b| b.menu_controls()).expect("shown");
        assert_eq!(state.bench.subs_state, BenchMenu::Opponent);
        assert_eq!(state.unregistered.opponent_page, 0);
        assert_eq!(state.unregistered.overlay_active, 1);
        assert_eq!(state.bench.subs_block_fire, 1);
        let mut state = bench_open();
        state.bench.subs_direction = UP;
        let online = MatchRules {
            online: true,
            ..squad
        };
        on_bench(&mut state, &online, |b| b.menu_controls()).expect("none");
        assert_eq!(state.bench.subs_state, BenchMenu::Bench);
    }

    #[test]
    fn a_reserve_keeper_takes_the_keeper_s_place_on_a_big_bench() {
        let mut state = bench_open();
        state.bench.bench_player_index = 1;
        state.controls.subs_fire = 1;
        state.bench.subs_direction = NO_DIRECTION;
        let big = MatchRules {
            bench_size: KEEPER_FIRST_PLACE + 1,
            ..MatchRules::default()
        };
        on_bench(&mut state, &big, |b| b.menu_controls()).expect("chosen");
        assert_eq!(state.bench.subs_state, BenchMenu::Substituting);
        assert_eq!(state.bench.pl_to_enter_game_index, RESERVE_KEEPER);
        assert_eq!(state.bench.pl_to_be_substituted_pos, 0);
    }

    #[test]
    fn a_substitute_of_any_position_not_sent_off_is_chosen() {
        for (position, cards, chosen) in [(0, 0, true), (-1, 0, false), (3, 2, false), (3, 1, true)]
        {
            let mut state = bench_open();
            state.bench.bench_player_index = 2;
            state.controls.subs_fire = 1;
            state.bench.subs_direction = NO_DIRECTION;
            let substitute = &mut state.teams.top_team_in_game.players[12];
            substitute.position = position;
            substitute.num_yellow_cards = cards;
            on_bench(&mut state, &MatchRules::default(), |b| b.menu_controls()).expect("fired");
            assert_eq!(
                state.bench.subs_state == BenchMenu::Substituting,
                chosen,
                "{position} {cards}"
            );
        }
    }

    #[test]
    fn only_the_reserve_keeper_takes_the_keeper_s_place() {
        // Upstream's edge: a bench over 127.
        for (size, index, keeper) in [(127, 1, false), (128, 1, true), (128, 2, false)] {
            let mut state = bench_open();
            state.teams.top_team_in_game.players[0].num_yellow_cards = 2;
            state.bench.bench_player_index = index;
            state.controls.subs_fire = 1;
            state.bench.subs_direction = NO_DIRECTION;
            let rules = MatchRules {
                bench_size: size,
                ..MatchRules::default()
            };
            on_bench(&mut state, &rules, |b| b.menu_controls()).expect("chosen");
            assert_eq!(
                state.bench.pl_to_be_substituted_pos == 0,
                keeper,
                "{size} {index}"
            );
        }
    }

    #[test]
    fn a_long_bench_s_pages_are_its_places_by_eleven() {
        let mut state = bench_open();
        state.bench.subs_state = BenchMenu::Opponent;
        state.bench.subs_direction = DOWN;
        let rules = MatchRules {
            bench_places: BenchPlaces(23),
            ..MatchRules::default()
        };
        for _ in 0..3 {
            on_bench(&mut state, &rules, |b| b.menu_controls()).expect("paged");
        }
        assert_eq!(state.unregistered.opponent_page, 2);
    }

    #[test]
    fn fire_on_the_coach_is_the_marking() {
        let mut state = bench_open();
        state.controls.subs_fire = 1;
        state.bench.subs_direction = NO_DIRECTION;
        on_bench(&mut state, &MatchRules::default(), |b| b.menu_controls()).expect("marking");
        assert_eq!(state.bench.subs_state, BenchMenu::Marking);
        assert_eq!(state.unregistered.overlay_active, 1);
    }

    #[test]
    fn the_opponent_s_squad_pages_by_the_places() {
        let mut state = bench_open();
        state.bench.subs_state = BenchMenu::Opponent;
        state.bench.subs_direction = DOWN;
        let rules = MatchRules {
            bench_places: BenchPlaces(26),
            ..MatchRules::default()
        };
        for page in 1..=2 {
            on_bench(&mut state, &rules, |b| b.menu_controls()).expect("paged");
            assert_eq!(state.unregistered.opponent_page, page);
        }
        on_bench(&mut state, &rules, |b| b.menu_controls()).expect("last");
        assert_eq!(state.unregistered.opponent_page, 2);
        state.controls.subs_fire = 1;
        on_bench(&mut state, &rules, |b| b.menu_controls()).expect("back");
        assert_eq!(state.bench.subs_state, BenchMenu::Bench);
    }
}
