//! The bench (upstream src/bench_subs.c's simulation half): each frame out of play a human's
//! double tap of a direction, or the bench's call, opens it; then the bench's menu by its
//! player's stick (the substitutes, the formation, the players' marking and swaps, a world's
//! opponent's squad) and the substitution itself; the computer's injured players substituted
//! when a tweak says so; what the bench's drawing pass writes (`draw`). Drawing the bench and
//! its menus is the view's.

mod computer;
mod draw;
mod menu;
mod places;
mod subs;

use thiserror::Error;

pub use draw::draw_bench_and_subs_menu;
pub(crate) use places::{player as place_player, set_player as set_place_player};

use openswos_game_style::{GameStyle, Release};

use super::form::{FormError, FormRoll};
use super::game_state::HighlightError;
use super::game_types::{GameState, PlayState};
use super::goalkeeper::KeeperError;
use super::input::{Controls, Player, player_status};
use super::player_anim::AnimError;
use super::player_positioning::TacticsTable;
use super::player_sprites::{Faces, FacesError};
use super::portable::{Pointer, TeamSide};
use super::records::TeamInfo;
use super::rules::MatchRules;
use super::state::MatchState;

/// The bench's menu open (`_inSubstitutesMenu`'s 30).
const MENU_OPEN: u16 = 30;

/// The frames the camera takes to the bench before its menu answers (`_goToSubsTimer`'s 15).
const GO_TO_SUBS_FRAMES: u16 = 15;

/// No direction (`-1`).
const NO_DIRECTION: u16 = 0xFFFF;

/// The frames a released direction waits for its second tap (15).
const TAP_TIMEOUT: u16 = 15;

/// The taps that call the bench.
const TAPS: u16 = 2;

/// The menu's states: the bench, choosing whom to take off, the formation, a sending off's
/// (never reached), the players' marking and swaps, a world's opponent's squad.
const BENCH: u16 = 0;

/// See [`BENCH`].
const SUBSTITUTING: u16 = 1;

/// See [`BENCH`].
const FORMATION: u16 = 2;

/// See [`BENCH`].
const SENDING_OFF: u16 = 3;

/// See [`BENCH`].
const MARKING: u16 = 4;

/// See [`BENCH`].
const OPPONENT: u16 = 5;

/// The stick's directions the menu reads: up, right, down, left.
const UP: u16 = 0;

/// See [`UP`].
const RIGHT: u16 = 2;

/// See [`UP`].
const DOWN: u16 = 4;

/// See [`UP`].
const LEFT: u16 = 6;

/// The benches' heights (y): the top's, the bottom's; a training game's shared bench.
const BENCH_YS: (u16, u16) = (389, 485);

/// See [`BENCH_YS`]: a training game's moves of them.
const TRAINING_BENCH_MOVES: (u16, u16) = (67, 29);

/// The bit of the game's first team's name's first byte that swaps the benches.
const BENCHES_SWAPPED_BIT: u8 = 2;

/// Where a substitute comes on (y) and from (x), where the man leaving walks to (x), the
/// bench's gate (x), the menus' x.
const COMING_Y: u16 = 449;

/// See [`COMING_Y`].
const COMING_X: u16 = 26;

/// See [`COMING_Y`].
const LEAVING_X: u16 = 39;

/// See [`COMING_Y`].
const BENCH_X_LIMIT: u16 = 27;

/// See [`COMING_Y`].
const MENU_X: u16 = 100;

/// What the bench rolls a team's form and faces with when it changes the team.
#[derive(Debug, Clone, Copy)]
pub struct BenchSetUp<'a> {
    /// The players' form's (the match's set-up's).
    pub form: &'a FormRoll,
    /// The faces the players' pictures are drawn with.
    pub faces: &'a Faces,
    /// The session's tactics.
    pub tactics: &'a TacticsTable,
}

/// Why the bench's frame cannot be run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BenchError {
    /// A team pointer upstream reads through is no team's.
    #[error("a team pointer the bench reads through is no team's")]
    NoTeam,
    /// A team's sprites' table holds no sprite at a place (upstream reads past it).
    #[error("a team's sprites' table holds no sprite at place {0}")]
    NoSprite(u16),
    /// The substituted player's pointer is no sprite.
    #[error("the substituted player's pointer is no sprite")]
    NoSubstituted,
    /// A place past the places' table (upstream reads past it).
    #[error("place {0} is past the places")]
    PastPlaces(i32),
    /// A long bench's place without a long bench.
    #[error("place {0} is a long bench's, the match has none")]
    NoLongBench(u16),
    /// The formation's order past its table (upstream reads past it).
    #[error("the formation order {0}'s place {1} is past the table")]
    PastLineUpOrders(u16, u16),
    /// The goal highlight cannot be started.
    #[error("the goal highlight: {0}")]
    Highlight(HighlightError),
    /// The goalkeeper's claim cannot be checked.
    #[error("the goalkeeper's claim: {0}")]
    Keeper(KeeperError),
    /// A player's animation cannot be set.
    #[error("a player's animation: {0}")]
    Anim(AnimError),
    /// The team's form cannot be rolled.
    #[error("the team's form: {0}")]
    Form(FormError),
    /// The players' faces cannot be set.
    #[error("the players' faces: {0}")]
    Faces(FacesError),
    /// No player of the eleven may come off (upstream's cursor scans for ever).
    #[error("no player of the eleven may come off")]
    NoneToSubstitute,
    /// The menu of a sending off drawn (upstream halts).
    #[error("the menu of a sending off is drawn")]
    SendingOffDrawn,
}

/// The bench's frame: the state, the style and rules, what it rolls the form with.
struct Bench<'a> {
    /// The match's state.
    state: &'a mut MatchState,
    /// The game style.
    style: &'a dyn GameStyle,
    /// The rules.
    rules: &'a MatchRules,
    /// What it rolls the form with.
    set_up: BenchSetUp<'a>,
}

/// The side a team pointer points at.
fn side(pointer: Pointer<TeamSide>) -> Result<TeamSide, BenchError> {
    match pointer {
        Pointer::To(side) => Ok(side),
        Pointer::Null | Pointer::Sentinel => Err(BenchError::NoTeam),
    }
}

/// The match info of `team`.
fn info(state: &MatchState, team: TeamSide) -> &TeamInfo {
    match team {
        TeamSide::Top => &state.teams.top_team_data,
        TeamSide::Bottom => &state.teams.bottom_team_data,
    }
}

/// Whether the taps of the player behind team `info` call no bench (upstream `bench_taps_off`):
/// his own setting of `settings` (the team's player's, else its player-coach's); a team of no
/// player's, the computer's, counts them.
fn taps_off(settings: &[bool; 2], info: &TeamInfo) -> bool {
    let player = if info.player_number != 0 {
        info.player_number
    } else {
        info.player_coach_number
    };
    player
        .checked_sub(1)
        .and_then(|at| usize::try_from(at).ok())
        .and_then(|at| settings.get(at))
        .copied()
        .unwrap_or(false)
}

/// As [`info`].
fn info_mut(state: &mut MatchState, team: TeamSide) -> &mut TeamInfo {
    match team {
        TeamSide::Top => &mut state.teams.top_team_data,
        TeamSide::Bottom => &mut state.teams.bottom_team_data,
    }
}

/// The bench's frame (upstream `BenchCheckControls`): its menu by its player's stick while it
/// is open; else, out of play and after the camera's and the substitution's waits, the
/// computer's injured players substituted, then the bench called or a human's double tap.
///
/// # Errors
///
/// [`BenchError`] when upstream reads through a pointer to nothing or past its tables.
pub fn bench_check_controls(
    state: &mut MatchState,
    (style, rules): (&dyn GameStyle, &MatchRules),
    set_up: BenchSetUp<'_>,
    inputs: [Controls; 2],
) -> Result<(), BenchError> {
    let mut bench = Bench {
        state,
        style,
        rules,
        set_up,
    };
    bench.check_controls(inputs)
}

impl Bench<'_> {
    /// See [`bench_check_controls`].
    fn check_controls(&mut self, inputs: [Controls; 2]) -> Result<(), BenchError> {
        let menu = self.state.bench.in_substitutes_menu;
        if menu != 0 {
            if menu.cast_signed() < 0 {
                return Ok(());
            }
            let mut team = side(self.state.bench.bench_team)?;
            if self.state.bench.subs_teams_swapped != 0 {
                team = side(info(self.state, team).opponents_team)?;
            }
            let info = info(self.state, team);
            let player = if info.player_number == 1
                || (info.player_number != 2 && info.player_coach_number == 1)
            {
                Player::One
            } else {
                Player::Two
            };
            self.read_stick(player, inputs);
            return self.menu_active();
        }
        if self.state.bench.bench_off != 0 && self.state.camera.camera_coordinates_valid != 0 {
            self.state.bench.bench_off = 0;
        }
        if self.state.flow.wait_for_player_to_go_in_timer != 0 {
            self.state.flow.wait_for_player_to_go_in_timer -= 1;
            return Ok(());
        }
        if self.state.camera.camera_leaving_subs_timer != 0 {
            self.state.camera.camera_leaving_subs_timer -= 1;
            return Ok(());
        }
        // Faithful to the original: `_injuriesForever` never set, folded.
        if self.state.bench.substitute_in_progress != 0
            || self.state.referee.ref_state != 0
            || self.state.flow.stats_timer != 0
        {
            return Ok(());
        }
        if self.stopped_for_the_bench() {
            self.reset_taps();
            return Ok(());
        }
        self.check_injured_subs()?;
        if self.state.bench.bench1_called != 0 {
            return self.activate(TeamSide::Top);
        }
        if self.state.bench.bench2_called != 0 {
            return self.activate(TeamSide::Bottom);
        }
        let pick = match self.style.release() {
            Release::Dos => {
                let bench = &mut self.state.bench;
                bench.bench_pick_team_counter = bench.bench_pick_team_counter.wrapping_add(1);
                bench.bench_pick_team_counter
            }
            Release::Amiga => self.state.clock.frame_count,
        };
        let team = if pick & 1 != 0 {
            TeamSide::Top
        } else {
            TeamSide::Bottom
        };
        let info = *info(self.state, team);
        if info.player_number != 0 {
            self.state.bench.subs_direction = info.direction.cast_unsigned();
            self.state.controls.subs_fire = info.fire_pressed.cast_unsigned();
        } else if info.player_coach_number == 0 {
            return Ok(());
        } else if info.player_coach_number != 2 {
            self.read_stick(Player::One, inputs);
        } else {
            self.read_stick(Player::Two, inputs);
        }
        self.double_tap(team)
    }

    /// Whether play is on or stopped for no bench: in play, a card shown, a shoot-out, the game
    /// starting or over.
    fn stopped_for_the_bench(&self) -> bool {
        let flow = &self.state.flow;
        let game = flow.game_state;
        flow.game_state_pl == PlayState::InProgress.word()
            || self.state.referee.which_card != 0
            || self.state.penalties.playing_penalties != 0
            || (word(GameState::StartingGame)..=word(GameState::GameEnded)).contains(&game)
    }

    /// `player`'s stick read into the bench's direction and fire (upstream `Player1StatusProc`,
    /// `Player2StatusProc`).
    fn read_stick(&mut self, player: Player, inputs: [Controls; 2]) {
        let controls = match player {
            Player::One => inputs[0],
            Player::Two => inputs[1],
        };
        player_status(self.state, player, controls);
        let (direction, fire) = match player {
            Player::One => (
                self.state.controls.pl1_direction,
                self.state.controls.pl1_fire,
            ),
            Player::Two => (
                self.state.controls.pl2_direction,
                self.state.controls.pl2_fire,
            ),
        };
        self.state.bench.subs_direction = direction;
        self.state.controls.subs_fire = fire;
    }

    /// Both players' taps forgotten, the benches' calls too.
    fn reset_taps(&mut self) {
        let bench = &mut self.state.bench;
        bench.subs_prev_pl1_direction = NO_DIRECTION;
        bench.subs_pl1_tap_count = 0;
        bench.pl1_bench_timeout_counter = 0;
        bench.subs_prev_pl2_direction = NO_DIRECTION;
        bench.subs_pl2_tap_count = 0;
        bench.pl2_bench_timeout_counter = 0;
        bench.bench1_called = 0;
        bench.bench2_called = 0;
    }

    /// `team`'s player's double tap of a direction (the top team's by the first player's
    /// counters, the bottom's by the second's): the second tap of the same direction within the
    /// timeout calls the bench.
    fn double_tap(&mut self, team: TeamSide) -> Result<(), BenchError> {
        if taps_off(&self.rules.bench_taps_off, info(self.state, team)) {
            self.state.bench.subs_direction = NO_DIRECTION;
        }
        let bench = &self.state.bench;
        let direction = bench.subs_direction;
        let mut taps = match team {
            TeamSide::Top => Taps {
                previous: bench.subs_prev_pl1_direction,
                count: bench.subs_pl1_tap_count,
                timeout: bench.pl1_bench_timeout_counter,
                block: bench.pl1_bench_block_while_holding_direction,
            },
            TeamSide::Bottom => Taps {
                previous: bench.subs_prev_pl2_direction,
                count: bench.subs_pl2_tap_count,
                timeout: bench.pl2_bench_timeout_counter,
                block: bench.pl2_bench_block_while_holding_direction,
            },
        };
        let called = taps.tapped(direction);
        let bench = &mut self.state.bench;
        match team {
            TeamSide::Top => {
                bench.subs_prev_pl1_direction = taps.previous;
                bench.subs_pl1_tap_count = taps.count;
                bench.pl1_bench_timeout_counter = taps.timeout;
                bench.pl1_bench_block_while_holding_direction = taps.block;
            }
            TeamSide::Bottom => {
                bench.subs_prev_pl2_direction = taps.previous;
                bench.subs_pl2_tap_count = taps.count;
                bench.pl2_bench_timeout_counter = taps.timeout;
                bench.pl2_bench_block_while_holding_direction = taps.block;
            }
        }
        if called {
            self.activate(team)?;
        }
        Ok(())
    }

    /// `team`'s bench opened (upstream `activate_bench`): its menu at its coach, the timers
    /// negated, the benches placed, a throw-in's taker and a keeper's ball settled.
    fn activate(&mut self, team: TeamSide) -> Result<(), BenchError> {
        let game = if info(self.state, team).team_number == 2 {
            TeamSide::Bottom
        } else {
            TeamSide::Top
        };
        let bench = &mut self.state.bench;
        bench.bench1_called = 0;
        bench.bench2_called = 0;
        bench.bench_team = Pointer::To(team);
        bench.bench_team_game = Pointer::To(game);
        bench.pl_to_be_substituted_pos = NO_DIRECTION;
        bench.subs_state = BENCH;
        bench.bench_player_index = 0;
        bench.subs_block_fire = 1;
        bench.subs_block_directions = 1;
        bench.in_substitutes_menu = MENU_OPEN;
        bench.go_to_subs_timer = GO_TO_SUBS_FRAMES;
        // Faithful to the original: `_timeVar`, negated too, is read by nothing; the statistics'
        // timer is negated too, 0 whenever the bench opens.
        let flow = &mut self.state.flow;
        flow.result_timer = flow.result_timer.wrapping_neg();
        let (mut ours, mut theirs) = BENCH_YS;
        if self.rules.training {
            // Faithful to the original: the two moved apart are swapped, both the shared bench's.
            ours += TRAINING_BENCH_MOVES.0;
            theirs -= TRAINING_BENCH_MOVES.1;
            self.state.bench.subs_training_top_team = u16::from(game != TeamSide::Top);
        } else {
            let name = self.state.teams.top_team_in_game.name.as_bytes()[0];
            if name & BENCHES_SWAPPED_BIT != 0 {
                std::mem::swap(&mut ours, &mut theirs);
            }
            if game != TeamSide::Top {
                std::mem::swap(&mut ours, &mut theirs);
            }
        }
        let bench = &mut self.state.bench;
        bench.bench_y = ours;
        bench.opponent_bench_y = theirs;
        bench.pl_coming_ytmp = COMING_Y;
        bench.pl_coming_y = COMING_Y;
        bench.bench_xlimit = BENCH_X_LIMIT;
        bench.subs_menu_x = MENU_X;
        bench.formation_menu_x = MENU_X;
        bench.pl_leaving_x = LEAVING_X;
        bench.pl_coming_x = COMING_X;
        self.check_for_throw_in_and_goalkeepers_ball()
    }

    /// The open menu's frame (upstream `menu_active_phase`): after the camera's wait, a
    /// substitution under way finished, else the stick's direction (a held one repeating) and
    /// fire to the menu.
    fn menu_active(&mut self) -> Result<(), BenchError> {
        if self.state.camera.camera_coordinates_valid == 0 {
            self.state.bench.go_to_subs_timer = GO_TO_SUBS_FRAMES;
            return Ok(());
        }
        if self.state.bench.go_to_subs_timer != 0 {
            self.state.bench.go_to_subs_timer -= 1;
            return Ok(());
        }
        // Faithful to the original: the bench's team is compared with itself.
        let bench = &mut self.state.bench;
        if bench.in_substitutes_menu.cast_signed() < MENU_OPEN.cast_signed() {
            return Ok(());
        }
        if bench.substitute_in_progress.cast_signed() < 0 {
            return self.substitute_player();
        }
        let direction = bench.subs_direction;
        if direction.cast_signed() >= 0
            && bench.subs_block_directions != 0
            && direction == bench.subs_prev_direction
        {
            if bench.subs_state == BENCH {
                return Ok(());
            }
            if bench.subs_prev_direction != UP && bench.subs_prev_direction != DOWN {
                return Ok(());
            }
            bench.subs_movement_delay_timer = bench.subs_movement_delay_timer.wrapping_add(1);
            if bench.subs_movement_delay_timer.cast_signed()
                != self.style.timers().subs_movement_delay
            {
                return Ok(());
            }
        }
        bench.subs_block_directions = 0;
        bench.subs_movement_delay_timer = 0;
        bench.subs_prev_direction = direction;
        bench.subs_fire_timer = if self.state.controls.subs_fire != 0 {
            bench.subs_fire_timer.wrapping_add(1)
        } else {
            0
        };
        if bench.subs_block_fire != 0 {
            if self.state.controls.subs_fire != 0 {
                return Ok(());
            }
            bench.subs_block_fire = 0;
        }
        if bench.in_substitutes_menu == MENU_OPEN {
            return self.menu_controls();
        }
        Ok(())
    }
}

/// A player's taps of the stick: the direction tapped, the taps, the frames since the last
/// release, whether the direction is still held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Taps {
    /// The direction last tapped, none (`-1`).
    previous: u16,
    /// The taps of it.
    count: u16,
    /// The frames since the stick was released.
    timeout: u16,
    /// The direction still held.
    block: u16,
}

impl Taps {
    /// The taps after the stick held in `direction` this frame (none: released); whether they
    /// call the bench.
    fn tapped(&mut self, direction: u16) -> bool {
        if direction.cast_signed() >= 0 {
            if self.block != 0 {
                return false;
            }
            if self.previous.cast_signed() >= 0 {
                if direction != self.previous {
                    self.forget();
                    return false;
                }
                self.count = self.count.wrapping_add(1);
                self.timeout = 0;
                if self.count == TAPS {
                    return true;
                }
            }
            self.previous = direction;
            self.block = 1;
            return false;
        }
        self.block = 0;
        self.timeout = self.timeout.wrapping_add(1);
        if self.timeout == TAP_TIMEOUT {
            self.forget();
        }
        false
    }

    /// The taps forgotten.
    fn forget(&mut self) {
        self.previous = NO_DIRECTION;
        self.count = 0;
        self.timeout = 0;
    }
}

/// A game state's word.
fn word(state: GameState) -> u16 {
    u16::from(u8::from(state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_engine::portable::SpritesTableSlot;
    use crate::sim::{Day, MatchTeam, RECORD_LEN};
    use openswos_common::ByteReader;
    use openswos_game_style::{Amiga50Hz, Dos70Hz};
    use openswos_tac_resource::{TACTICS_RECORD_LEN, TeamTactics};

    /// What a test's bench rolls the form with: blank records and tactics.
    pub(super) struct Fixture {
        /// The form's.
        pub(super) form: FormRoll,
        /// The faces.
        pub(super) faces: Faces,
        /// The tactics.
        pub(super) tactics: TacticsTable,
    }

    impl Fixture {
        pub(super) fn new() -> Self {
            let team = crate::match_engine::form::GameTeam {
                record: MatchTeam::selected(&[0; RECORD_LEN]),
                price_rank: 0,
                appearance: 100,
            };
            let blank = [0; TACTICS_RECORD_LEN];
            Self {
                form: FormRoll {
                    teams: [team.clone(), team],
                    game_draw: 0,
                    friendly: true,
                    random_pitch: true,
                    day: Day {
                        season: 0,
                        seed: 0,
                        phase: 0,
                    },
                    random_seed: 0,
                },
                faces: Faces::default(),
                tactics: TacticsTable(std::array::from_fn(|_| {
                    TeamTactics::read(&mut ByteReader::new(&blank)).expect("a tactics record")
                })),
            }
        }

        pub(super) fn set_up(&self) -> BenchSetUp<'_> {
            BenchSetUp {
                form: &self.form,
                faces: &self.faces,
                tactics: &self.tactics,
            }
        }
    }

    /// A state out of play, the teams the game's, the ring the match's own.
    pub(super) fn stopped() -> MatchState {
        let mut state = MatchState::default();
        state.flow.game_state_pl = PlayState::Stopped.word();
        state.flow.game_state = word(GameState::GoalOutLeft);
        for (team, other, first, number) in [
            (TeamSide::Top, TeamSide::Bottom, 0, 1),
            (TeamSide::Bottom, TeamSide::Top, 11, 2),
        ] {
            let held = info_mut(&mut state, team);
            held.sprites_table = Pointer::To(SpritesTableSlot(first));
            held.opponents_team = Pointer::To(other);
            held.team_number = number;
        }
        state.ball.last_team_played_before_break = Pointer::To(TeamSide::Top);
        state.highlights.goal_base_ptr = Pointer::To(super::super::portable::RingByte(0));
        state
    }

    fn run(state: &mut MatchState, style: &dyn GameStyle, inputs: [Controls; 2]) {
        let fixture = Fixture::new();
        bench_check_controls(
            state,
            (style, &MatchRules::default()),
            fixture.set_up(),
            inputs,
        )
        .expect("run");
    }

    #[test]
    fn the_third_press_of_the_same_direction_calls_the_bench() {
        let mut taps = Taps {
            previous: NO_DIRECTION,
            count: 0,
            timeout: 0,
            block: 0,
        };
        assert!(!taps.tapped(UP));
        assert_eq!((taps.previous, taps.block), (UP, 1));
        assert!(!taps.tapped(UP));
        assert!(!taps.tapped(NO_DIRECTION));
        assert_eq!((taps.block, taps.timeout), (0, 1));
        // The second press is the first tap, the third the second.
        assert!(!taps.tapped(UP));
        assert_eq!((taps.count, taps.timeout), (1, 0));
        assert!(!taps.tapped(NO_DIRECTION));
        assert!(taps.tapped(UP));
        assert_eq!(taps.count, TAPS);
    }

    #[test]
    fn a_different_direction_or_the_timeout_forgets_the_taps() {
        let mut taps = Taps {
            previous: UP,
            count: 1,
            timeout: 0,
            block: 0,
        };
        assert!(!taps.tapped(DOWN));
        assert_eq!((taps.previous, taps.count), (NO_DIRECTION, 0));
        let mut taps = Taps {
            previous: UP,
            count: 0,
            timeout: TAP_TIMEOUT - 1,
            block: 1,
        };
        assert!(!taps.tapped(NO_DIRECTION));
        assert_eq!(
            (taps.previous, taps.timeout, taps.block),
            (NO_DIRECTION, 0, 0)
        );
    }

    #[test]
    fn the_bench_called_opens_its_menu() {
        let mut state = stopped();
        state.bench.bench2_called = 1;
        state.flow.result_timer = 5;
        run(&mut state, &Amiga50Hz, [Controls(0); 2]);
        let bench = &state.bench;
        assert_eq!(bench.in_substitutes_menu, MENU_OPEN);
        assert_eq!(bench.bench_team, Pointer::To(TeamSide::Bottom));
        assert_eq!(bench.bench_team_game, Pointer::To(TeamSide::Bottom));
        assert_eq!(
            (bench.bench_y, bench.opponent_bench_y),
            (BENCH_YS.1, BENCH_YS.0)
        );
        assert_eq!(state.flow.result_timer, 5u16.wrapping_neg());
        assert_eq!(bench.go_to_subs_timer, GO_TO_SUBS_FRAMES);
    }

    #[test]
    fn in_play_the_taps_are_forgotten() {
        let mut state = stopped();
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.bench.subs_pl1_tap_count = 1;
        state.bench.bench1_called = 1;
        run(&mut state, &Amiga50Hz, [Controls(0); 2]);
        assert_eq!(state.bench.subs_pl1_tap_count, 0);
        assert_eq!(state.bench.bench1_called, 0);
        assert_eq!(state.bench.in_substitutes_menu, 0);
    }

    #[test]
    fn the_releases_pick_the_team_to_sample_differently() {
        let mut state = stopped();
        state.teams.top_team_data.player_number = 1;
        state.teams.top_team_data.direction = 2;
        state.bench.subs_prev_pl1_direction = NO_DIRECTION;
        state.clock.frame_count = 1;
        run(&mut state, &Amiga50Hz, [Controls(0); 2]);
        assert_eq!(state.bench.subs_prev_pl1_direction, 2);
        let mut state = stopped();
        state.teams.top_team_data.player_number = 1;
        state.teams.top_team_data.direction = 2;
        state.bench.subs_prev_pl1_direction = NO_DIRECTION;
        state.bench.bench_pick_team_counter = 0;
        run(&mut state, &Dos70Hz, [Controls(0); 2]);
        assert_eq!(state.bench.bench_pick_team_counter, 1);
        assert_eq!(state.bench.subs_prev_pl1_direction, 2);
    }

    #[test]
    fn the_open_menu_waits_for_the_camera() {
        let mut state = stopped();
        state.bench.in_substitutes_menu = MENU_OPEN;
        state.bench.bench_team = Pointer::To(TeamSide::Top);
        state.bench.go_to_subs_timer = 3;
        run(&mut state, &Amiga50Hz, [Controls(0); 2]);
        assert_eq!(state.bench.go_to_subs_timer, GO_TO_SUBS_FRAMES);
        state.camera.camera_coordinates_valid = 1;
        run(&mut state, &Amiga50Hz, [Controls(0); 2]);
        assert_eq!(state.bench.go_to_subs_timer, GO_TO_SUBS_FRAMES - 1);
    }
}
