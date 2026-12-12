//! The bench's substitutions, formation and marking (upstream
//! `selectPlayerToSubstituteMenuHandler`, `updateSubstitutePlayerIndices`,
//! `updatePlayerToBeSubstitutedPosition`, `isPlayerOkToSubstitute`,
//! `findInitialPlayerToBeSubstituted`, `substitutePlayer`, `state3HandleFirePress`,
//! `markPlayersMenuHandler`, `handleFormationMenuControls`, `handleFormationMenuMovement`,
//! `checkForThrowInAndGoalkeepersBall`): the eleven's cursor, the substitution confirmed and
//! made, two of the eleven swapped or one marked, the formation chosen.

use super::super::form::apply_team_tactics;
use super::super::game_types::PlayerState;
use super::super::goalkeeper::check_if_goalkeeper_claimed_the_ball;
use super::super::ids::AnimTable;
use super::super::player_anim::set_player_animation_table;
use super::super::player_sprites::initialize_player_sprite_frame_indices;
use super::super::portable::{Pointer, TeamSide};
use super::super::sound::{DosEvent, dos_event};
use super::super::sprites::SpriteId;
use super::menu::SENT_OFF_CARDS;
use super::places::{bench_player, player, set_player, swap_names, swap_players};
use super::{
    BENCH, Bench, BenchError, DOWN, LEFT, MARKING, NO_DIRECTION, RIGHT, SENDING_OFF, UP, info,
    info_mut, side,
};

/// The eleven's line-up places: the goalkeeper's first, the last.
const LAST_ORDINAL: u16 = 10;

/// See [`LAST_ORDINAL`]: past the last.
const PAST_ORDINALS: u16 = 11;

/// The reserve goalkeeper's place.
const RESERVE_KEEPER: u16 = 11;

/// The bench's size over which its first place is the goalkeeper's only (`> 127`).
const KEEPER_FIRST_PLACE: u16 = 127;

/// The game's places of a team in its game record: a swap past them reaches past it.
const GAME_PLACES: u16 = 16;

/// A held fire's frames that mark the cursor's player (8), that select him (the first).
const MARK_HOLD: u16 = 8;

/// See [`MARK_HOLD`].
const SELECT_HOLD: u16 = 1;

/// The formations: the last (17), the first chosen from none by a step left (7).
const LAST_FORMATION: u16 = 0x11;

/// See [`LAST_FORMATION`].
const FIRST_LEFT: u16 = 7;

/// No player marked (`-1`).
const NO_MARK: i16 = -1;

/// The frames the substitute takes to come on (`_waitForPlayerToGoInTimer`'s 100).
const GOING_IN_FRAMES: u16 = 100;

/// Where the man taken off is put (`_plSubstitutedX`, `_plSubstitutedY`).
const SUBSTITUTED_PLACE: (u16, u16) = (39, 449);

/// A position of no player (`-1`).
const NO_POSITION: i8 = -1;

/// The positions: the defenders', the midfielders' (`POS_*`).
const DEFENDERS: [i8; 3] = [3, 1, 2];

/// See [`DEFENDERS`].
const MIDFIELDERS: [i8; 3] = [6, 4, 5];

/// The most steps the eleven's cursor scans before upstream loops for ever (back and forth
/// over the eleven).
const MOST_SCAN_STEPS: u16 = 4 * PAST_ORDINALS;

impl Bench<'_> {
    /// The bench's team's side, its game record's.
    fn teams(&self) -> Result<(TeamSide, TeamSide), BenchError> {
        Ok((
            side(self.state.bench.bench_team)?,
            side(self.state.bench.bench_team_game)?,
        ))
    }

    /// The team's form and faces rolled again (upstream `InitializePlayerSpriteFrameIndices`,
    /// `ApplyTeamTactics`).
    fn roll_again(&mut self, game: TeamSide) -> Result<(), BenchError> {
        initialize_player_sprite_frame_indices(self.state, self.set_up.faces)
            .map_err(BenchError::Faces)?;
        apply_team_tactics(
            self.state,
            (self.rules, self.set_up.tactics),
            self.set_up.form,
            game,
        )
        .map_err(BenchError::Form)
    }

    /// The sprite of the bench's team's sprites' table's place `place`.
    pub(super) fn table_sprite(&self, team: TeamSide, place: u16) -> Result<SpriteId, BenchError> {
        let Pointer::To(first) = info(self.state, team).sprites_table else {
            return Err(BenchError::NoSprite(place));
        };
        first
            .0
            .checked_add(place)
            .and_then(SpriteId::at_slot)
            .ok_or(BenchError::NoSprite(place))
    }

    /// Whom to take off (upstream `selectPlayerToSubstituteMenuHandler`): the cursor moved, or
    /// fire counting the substitution and sending the cursor's player off.
    pub(super) fn select_player_to_substitute(&mut self) -> Result<(), BenchError> {
        if self.state.controls.subs_fire == 0 {
            return self.update_substitute_player_indices();
        }
        self.state.unregistered.overlay_active = 0;
        let (team, _) = self.teams()?;
        let keeper = self.state.bench.pl_to_enter_game_index == RESERVE_KEEPER;
        let bench = &mut self.state.bench;
        bench.substitute_in_progress = 1;
        let (made, keepers) = if info(self.state, team).team_number == 1 {
            (
                &mut self.state.bench.team1_num_subs,
                &mut self.state.bench.team1_goalkeeper_replaced,
            )
        } else {
            (
                &mut self.state.bench.team2_num_subs,
                &mut self.state.bench.team2_goalkeeper_replaced,
            )
        };
        *made = made.wrapping_add(1);
        if keeper {
            *keepers = keepers.wrapping_add(1);
        }
        let bench = &mut self.state.bench;
        bench.subs_block_fire = 1;
        bench.subs_state = BENCH;
        bench.team_that_substitutes = Pointer::To(team);
        let sprite = self.table_sprite(team, self.state.bench.pl_to_be_substituted_pos)?;
        let bench = &mut self.state.bench;
        bench.substituted_pl_sprite = Pointer::To(sprite);
        bench.substituted_pl_dest_x = bench.pl_leaving_x;
        bench.substituted_pl_dest_y = bench.pl_coming_ytmp;
        (bench.pl_substituted_x, bench.pl_substituted_y) = SUBSTITUTED_PLACE;
        // Faithful to the original: `_substitutedPlX`, `_substitutedPlY`, the man's place, are
        // read by nothing.
        self.state.sprites[sprite].cards = 0;
        Ok(())
    }

    /// A sending off's fire (upstream `state3HandleFirePress`): the overlay off; the cursor moved
    /// without it.
    pub(super) fn sending_off_fire(&mut self) -> Result<(), BenchError> {
        if self.state.controls.subs_fire != 0 {
            self.state.unregistered.overlay_active = 0;
            return Ok(());
        }
        self.update_substitute_player_indices()
    }

    /// The eleven's cursor (upstream `updateSubstitutePlayerIndices`): left or right back to the
    /// bench; up and down to the previous or next player who may come off (the marking's from
    /// the formation entry, none for the goalkeeper), a reserve goalkeeper's held on the
    /// goalkeeper when the bench's first place is his only.
    ///
    /// # Errors
    ///
    /// [`BenchError`] as the places read; also when no player of the eleven may come off
    /// (upstream scans for ever).
    pub(super) fn update_substitute_player_indices(&mut self) -> Result<(), BenchError> {
        let direction = self.state.bench.subs_direction;
        if direction == RIGHT || direction == LEFT {
            self.subs_bench_off();
            return Ok(());
        }
        let bench = &self.state.bench;
        if bench.subs_state != MARKING
            && bench.pl_to_enter_game_index == RESERVE_KEEPER
            && self.rules.bench_size > KEEPER_FIRST_PLACE
        {
            return Ok(());
        }
        let marking = bench.subs_state == MARKING;
        if direction == DOWN {
            self.state.bench.subs_block_directions = 1;
            let ordinal = self.state.bench.pl_to_be_substituted_ord;
            if marking && ordinal.cast_signed() < 0 {
                self.state.bench.pl_to_be_substituted_ord = 1;
                return self.update_position();
            }
            if ordinal == LAST_ORDINAL {
                return Ok(());
            }
            return self.scan(Scan::Forward);
        }
        if direction == UP {
            self.state.bench.subs_block_directions = 1;
            let ordinal = self.state.bench.pl_to_be_substituted_ord;
            if marking {
                if ordinal.cast_signed() < 0 {
                    return Ok(());
                }
                if ordinal == 1 {
                    let bench = &mut self.state.bench;
                    bench.pl_to_be_substituted_ord = NO_DIRECTION;
                    bench.pl_to_be_substituted_pos = NO_DIRECTION;
                    return Ok(());
                }
            }
            if ordinal == 0 {
                return Ok(());
            }
            return self.scan(Scan::Back);
        }
        Ok(())
    }

    /// The cursor's scan from its place, back then forward or forward then back at the
    /// eleven's ends, to the first player who may come off.
    fn scan(&mut self, mut way: Scan) -> Result<(), BenchError> {
        for _ in 0..MOST_SCAN_STEPS {
            let bench = &mut self.state.bench;
            match way {
                Scan::Forward => {
                    bench.pl_to_be_substituted_ord = bench.pl_to_be_substituted_ord.wrapping_add(1);
                    if bench.pl_to_be_substituted_ord == PAST_ORDINALS {
                        way = Scan::Back;
                        continue;
                    }
                }
                Scan::Back => {
                    bench.pl_to_be_substituted_ord = bench.pl_to_be_substituted_ord.wrapping_sub(1);
                    if bench.pl_to_be_substituted_ord.cast_signed() < 0 {
                        way = Scan::Forward;
                        continue;
                    }
                }
            }
            self.update_position()?;
            if !self.skipped()? {
                return Ok(());
            }
        }
        Err(BenchError::NoneToSubstitute)
    }

    /// The cursor's player's place (upstream `updatePlayerToBeSubstitutedPosition`).
    fn update_position(&mut self) -> Result<(), BenchError> {
        let (_, place) = bench_player(self.state, self.state.bench.pl_to_be_substituted_ord)?;
        self.state.bench.pl_to_be_substituted_pos = place;
        Ok(())
    }

    /// Whether the cursor passes over its player (upstream `isPlayerOkToSubstitute`, its 1): the
    /// marking's goalkeeper; a player sent off; in a sending off's state one who may not be
    /// substituted.
    fn skipped(&self) -> Result<bool, BenchError> {
        let bench = &self.state.bench;
        if bench.subs_state == MARKING {
            return Ok(bench.pl_to_be_substituted_ord == 0);
        }
        let (_, game) = self.teams()?;
        let cursor = player(self.state, game, bench.pl_to_be_substituted_pos)?;
        if cursor.num_yellow_cards.cast_unsigned() >= SENT_OFF_CARDS {
            return Ok(true);
        }
        Ok(bench.subs_state == SENDING_OFF && cursor.field_b < 0)
    }

    /// The first player to take off for the substitute coming on (upstream
    /// `findInitialPlayerToBeSubstituted`): the first of his position, else of his line, else
    /// the first not sent off, in the formation's order.
    pub(super) fn find_initial_player_to_be_substituted(&mut self) -> Result<(), BenchError> {
        let (_, game) = self.teams()?;
        let target = player(self.state, game, self.state.bench.pl_to_enter_game_index)?.position;
        let (mut first, mut exact, mut line) = (None, None, None);
        for ordinal in 0..PAST_ORDINALS {
            let (cursor, _) = bench_player(self.state, ordinal)?;
            if cursor.num_yellow_cards.cast_unsigned() >= SENT_OFF_CARDS {
                continue;
            }
            first = first.or(Some(ordinal));
            if line.is_none() {
                let same_line = [DEFENDERS, MIDFIELDERS].iter().any(|positions| {
                    positions.contains(&target) && positions.contains(&cursor.position)
                });
                if same_line {
                    line = Some(ordinal);
                }
            }
            if exact.is_none() && cursor.position == target {
                exact = Some(ordinal);
            }
        }
        let chosen = exact.or(line).or(first).unwrap_or(NO_DIRECTION);
        self.state.bench.pl_to_be_substituted_ord = chosen;
        let (_, place) = bench_player(self.state, chosen)?;
        self.state.bench.pl_to_be_substituted_pos = place;
        Ok(())
    }

    /// The substitution made (upstream `substitutePlayer`): the man taken off made well, the
    /// mark moved off him, the two places' names and records swapped (his of no position), the
    /// team's form and faces rolled again, the bench left.
    pub(super) fn substitute_player(&mut self) -> Result<(), BenchError> {
        let Pointer::To(sprite) = self.state.bench.substituted_pl_sprite else {
            return Err(BenchError::NoSubstituted);
        };
        let leaving = &mut self.state.sprites[sprite];
        leaving.injury_level = 0;
        leaving.sent_away = 0;
        let (_, game) = self.teams()?;
        let out = self.state.bench.pl_to_be_substituted_pos;
        let on = self.state.bench.pl_to_enter_game_index;
        let record = self.game_mut(game);
        if record.marked_player.cast_unsigned() == out {
            record.marked_player = NO_MARK;
        }
        if record.marked_player.cast_unsigned() == on {
            record.marked_player = if out == 0 { NO_MARK } else { out.cast_signed() };
        }
        swap_names(self.state, game, (on.cast_signed(), out.cast_signed()))?;
        let mut taken_off = player(self.state, game, out)?;
        taken_off.position = NO_POSITION;
        set_player(self.state, game, out, taken_off)?;
        swap_players(self.state, game, (on, out))?;
        self.roll_again(game)?;
        self.state.flow.wait_for_player_to_go_in_timer = GOING_IN_FRAMES;
        self.state.bench.subs_block_fire = 1;
        dos_event(self.state, DosEvent::Substitution, false);
        self.leave_subs_menu()
    }

    /// The marking (upstream `markPlayersMenuHandler`): a held fire marks or unmarks the cursor's
    /// player; fire on the formation entry its menu; on a player, his selection, then on another
    /// the two swapped (their places, names, records and sprites, each keeping his ordinal);
    /// else the cursor moved.
    pub(super) fn mark_players(&mut self) -> Result<(), BenchError> {
        let (team, game) = self.teams()?;
        let bench = &self.state.bench;
        let cursor = bench.pl_to_be_substituted_pos;
        if cursor < GAME_PLACES {
            let marked = player(self.state, game, cursor)?;
            if marked.num_yellow_cards.cast_unsigned() < SENT_OFF_CARDS
                && self.state.bench.subs_fire_timer == MARK_HOLD
            {
                let record = self.game_mut(game);
                record.marked_player = if record.marked_player.cast_unsigned() == cursor {
                    NO_MARK
                } else {
                    cursor.cast_signed()
                };
                self.state.bench.selected_player_in_subs = NO_DIRECTION;
                return Ok(());
            }
        }
        let bench = &self.state.bench;
        if self.state.controls.subs_fire == 0 {
            return self.update_substitute_player_indices();
        }
        if bench.pl_to_be_substituted_ord.cast_signed() < 0 {
            return self.show_formation_menu();
        }
        if bench.pl_to_be_substituted_ord == 0 {
            return Ok(());
        }
        let selected = bench.selected_player_in_subs;
        if selected.cast_signed() < 0 || selected == cursor {
            if bench.subs_fire_timer == SELECT_HOLD {
                self.state.bench.selected_player_in_subs = if selected == cursor {
                    NO_DIRECTION
                } else {
                    cursor
                };
            }
            return Ok(());
        }
        let record = self.game_mut(game);
        if record.marked_player.cast_unsigned() == cursor {
            record.marked_player = selected.cast_signed();
        } else if record.marked_player.cast_unsigned() == selected {
            record.marked_player = cursor.cast_signed();
        }
        swap_names(
            self.state,
            game,
            (cursor.cast_signed(), selected.cast_signed()),
        )?;
        // Faithful to the original: the records are swapped within the team's game record (a
        // place past its 16 reaches past it).
        for place in [cursor, selected] {
            if place >= GAME_PLACES {
                return Err(BenchError::PastPlaces(i32::from(place)));
            }
        }
        swap_players(self.state, game, (cursor, selected))?;
        let (one, other) = (
            self.table_sprite(team, cursor)?,
            self.table_sprite(team, selected)?,
        );
        let (first, second) = (self.state.sprites[one], self.state.sprites[other]);
        self.state.sprites[one] = super::super::records::Sprite {
            player_ordinal: first.player_ordinal,
            ..second
        };
        self.state.sprites[other] = super::super::records::Sprite {
            player_ordinal: second.player_ordinal,
            ..first
        };
        self.roll_again(game)?;
        self.state.bench.selected_player_in_subs = NO_DIRECTION;
        // Upstream hides the overlay here too; back to the bench hides it.
        dos_event(self.state, DosEvent::Tactics, false);
        self.subs_bench_off();
        Ok(())
    }

    /// The formation's menu (upstream `handleFormationMenuControls`): fire choosing the entry
    /// (the team's tactics and its side's, its form rolled again); else the entry moved.
    pub(super) fn formation_controls(&mut self) -> Result<(), BenchError> {
        if self.state.controls.subs_fire == 0 {
            self.formation_movement();
            return Ok(());
        }
        self.state.unregistered.overlay_active = 0;
        let (team, game) = self.teams()?;
        let entry = self.state.bench.selected_formation_entry;
        let info = info_mut(self.state, team);
        info.tactics = entry.cast_signed();
        if info.team_number == 1 {
            self.state.teams.pl1_tactics = entry;
        } else {
            self.state.teams.pl2_tactics = entry;
        }
        apply_team_tactics(
            self.state,
            (self.rules, self.set_up.tactics),
            self.set_up.form,
            game,
        )
        .map_err(BenchError::Form)?;
        dos_event(self.state, DosEvent::Tactics, false);
        self.subs_bench_off();
        Ok(())
    }

    /// The formation's entry moved (upstream `handleFormationMenuMovement`): up the previous
    /// (none's a step left the eighth), down the next, left or right back to the bench.
    fn formation_movement(&mut self) {
        let direction = self.state.bench.subs_direction;
        if direction == RIGHT || direction == LEFT {
            self.subs_bench_off();
            return;
        }
        if direction != UP && direction != DOWN {
            return;
        }
        let bench = &mut self.state.bench;
        bench.subs_block_directions = 1;
        let entry = bench.selected_formation_entry;
        if entry.cast_signed() < 0 {
            bench.selected_formation_entry = if direction == UP { FIRST_LEFT } else { 0 };
            return;
        }
        if direction == UP && entry != 0 {
            bench.selected_formation_entry = entry - 1;
        } else if direction == DOWN && entry != LAST_FORMATION {
            bench.selected_formation_entry = entry + 1;
        }
    }

    /// A throw-in's taker and a keeper's ball settled as the bench opens (upstream
    /// `checkForThrowInAndGoalkeepersBall`): the restart's team's controlled player about to
    /// throw the ball in stands normally again, the ball shown; the keeper's claim checked.
    pub(super) fn check_for_throw_in_and_goalkeepers_ball(&mut self) -> Result<(), BenchError> {
        let team = side(self.state.ball.last_team_played_before_break)?;
        match info(self.state, team).controlled_player {
            Pointer::To(taker) => {
                if PlayerState::try_from(self.state.sprites[taker].player_state)
                    == Ok(PlayerState::ThrowIn)
                {
                    self.state.flow.hide_ball = 0;
                    self.state.sprites[taker].player_state = u8::from(PlayerState::Normal);
                    set_player_animation_table(self.state, AnimTable::PlayerNormalStanding, taker)
                        .map_err(BenchError::Anim)?;
                }
            }
            Pointer::Null => {}
            Pointer::Sentinel => return Err(BenchError::NoTeam),
        }
        check_if_goalkeeper_claimed_the_ball(self.state, self.style).map_err(BenchError::Keeper)
    }

    /// `game`'s game record.
    fn game_mut(&mut self, game: TeamSide) -> &mut openswos_hil_resource::TeamGame {
        match game {
            TeamSide::Top => &mut self.state.teams.top_team_in_game,
            TeamSide::Bottom => &mut self.state.teams.bottom_team_in_game,
        }
    }
}

/// The way the eleven's cursor scans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scan {
    /// To the next.
    Forward,
    /// To the previous.
    Back,
}

#[cfg(test)]
mod tests {
    use super::super::super::rules::MatchRules;
    use super::super::super::state::MatchState;
    use super::super::tests::{Fixture, stopped};
    use super::*;
    use openswos_game_style::Amiga50Hz;

    /// `check` run on a bench of `state`.
    fn on_bench<T>(state: &mut MatchState, check: impl FnOnce(&mut Bench<'_>) -> T) -> T {
        let fixture = Fixture::new();
        let rules = MatchRules::default();
        let mut bench = Bench {
            state,
            style: &Amiga50Hz,
            rules: &rules,
            set_up: fixture.set_up(),
        };
        check(&mut bench)
    }

    /// A state with the top team's bench open.
    fn open() -> MatchState {
        let mut state = stopped();
        state.bench.bench_team = Pointer::To(TeamSide::Top);
        state.bench.bench_team_game = Pointer::To(TeamSide::Top);
        state
    }

    #[test]
    fn the_marking_s_cursor_comes_from_and_goes_back_to_none() {
        let mut state = open();
        state.bench.subs_state = MARKING;
        state.bench.pl_to_be_substituted_ord = NO_DIRECTION;
        state.bench.subs_direction = DOWN;
        on_bench(&mut state, |b| b.update_substitute_player_indices()).expect("moved");
        assert_eq!(state.bench.pl_to_be_substituted_ord, 1);
        assert_eq!(state.bench.pl_to_be_substituted_pos, 1);
        state.bench.subs_direction = UP;
        on_bench(&mut state, |b| b.update_substitute_player_indices()).expect("moved");
        assert_eq!(state.bench.pl_to_be_substituted_ord, NO_DIRECTION);
        assert_eq!(state.bench.pl_to_be_substituted_pos, NO_DIRECTION);
    }

    #[test]
    fn the_cursor_turns_at_the_eleven_s_start() {
        let mut state = open();
        state.teams.top_team_in_game.players[0].num_yellow_cards = 2;
        state.bench.subs_state = super::super::SUBSTITUTING;
        state.bench.pl_to_be_substituted_ord = 1;
        state.bench.subs_direction = UP;
        on_bench(&mut state, |b| b.update_substitute_player_indices()).expect("moved");
        assert_eq!(state.bench.pl_to_be_substituted_ord, 1);
        state.teams.top_team_in_game.players[0].num_yellow_cards = 1;
        on_bench(&mut state, |b| b.update_substitute_player_indices()).expect("moved");
        assert_eq!(state.bench.pl_to_be_substituted_ord, 0);
    }

    #[test]
    fn a_sending_off_passes_over_those_who_may_not_be_substituted() {
        let mut state = open();
        state.bench.subs_state = SENDING_OFF;
        state.bench.pl_to_be_substituted_pos = 2;
        state.teams.top_team_in_game.players[2].field_b = -1;
        assert_eq!(on_bench(&mut state, |b| b.skipped()), Ok(true));
        state.bench.subs_state = super::super::SUBSTITUTING;
        assert_eq!(on_bench(&mut state, |b| b.skipped()), Ok(false));
    }

    #[test]
    fn with_none_of_his_position_or_line_the_first_comes_off() {
        let mut state = open();
        let players = &mut state.teams.top_team_in_game.players;
        players[0].num_yellow_cards = 2;
        for player in players.iter_mut().take(11) {
            player.position = 0;
        }
        players[11].position = 7;
        state.bench.pl_to_enter_game_index = 11;
        on_bench(&mut state, |b| b.find_initial_player_to_be_substituted()).expect("found");
        assert_eq!(state.bench.pl_to_be_substituted_ord, 1);
        assert_eq!(state.bench.pl_to_be_substituted_pos, 1);
    }

    #[test]
    fn the_mark_moves_to_the_place_of_the_substitute() {
        let mut state = open();
        state.bench.substituted_pl_sprite = Pointer::To(SpriteId::Team1Player3);
        state.bench.pl_to_be_substituted_pos = 2;
        state.bench.pl_to_enter_game_index = 11;
        state.teams.top_team_in_game.marked_player = 11;
        state.teams.top_team_in_game.players[11].shirt_number = 5;
        state.bench.subs_state = super::super::FORMATION;
        on_bench(&mut state, |b| b.substitute_player()).expect("substituted");
        assert_eq!(state.bench.subs_state, BENCH);
        let game = &state.teams.top_team_in_game;
        assert_eq!(game.marked_player, 2);
        assert_eq!(game.players[2].shirt_number, 5);
        assert_eq!(game.players[11].position, NO_POSITION);
        assert_eq!(state.flow.wait_for_player_to_go_in_timer, GOING_IN_FRAMES);
        assert_eq!(state.bench.in_substitutes_menu, 0);
    }

    #[test]
    fn a_reserve_keeper_s_cursor_holds_on_a_big_bench() {
        // Upstream's edge: a bench over 127.
        for (size, held) in [(127, false), (128, true)] {
            let mut state = open();
            state.bench.subs_state = super::super::SUBSTITUTING;
            state.bench.pl_to_enter_game_index = RESERVE_KEEPER;
            state.bench.pl_to_be_substituted_ord = 1;
            state.bench.subs_direction = DOWN;
            let fixture = Fixture::new();
            let rules = MatchRules {
                bench_size: size,
                ..MatchRules::default()
            };
            let mut bench = Bench {
                state: &mut state,
                style: &Amiga50Hz,
                rules: &rules,
                set_up: fixture.set_up(),
            };
            bench.update_substitute_player_indices().expect("moved");
            assert_eq!(state.bench.pl_to_be_substituted_ord == 1, held, "{size}");
        }
    }

    #[test]
    fn the_lines_are_the_backs_and_defenders_the_wings_and_midfielders() {
        for (target, line) in [(1, 3), (3, 1), (2, 1), (6, 4), (6, 5), (4, 6)] {
            let mut state = open();
            let players = &mut state.teams.top_team_in_game.players;
            for player in players.iter_mut().take(11) {
                player.position = 7;
            }
            players[0].num_yellow_cards = 2;
            players[5].position = line;
            players[11].position = target;
            state.bench.pl_to_enter_game_index = 11;
            on_bench(&mut state, |b| b.find_initial_player_to_be_substituted()).expect("found");
            assert_eq!(state.bench.pl_to_be_substituted_pos, 5, "{target} {line}");
        }
    }

    /// A state of the marking, the cursor on place `cursor`.
    fn marking(cursor: u16) -> MatchState {
        let mut state = open();
        state.bench.subs_state = MARKING;
        state.bench.pl_to_be_substituted_ord = cursor;
        state.bench.pl_to_be_substituted_pos = cursor;
        state.bench.subs_direction = NO_DIRECTION;
        state
    }

    #[test]
    fn a_held_fire_marks_and_unmarks_a_player_not_sent_off() {
        let mut state = marking(3);
        state.bench.subs_fire_timer = MARK_HOLD;
        state.teams.top_team_in_game.marked_player = NO_MARK;
        on_bench(&mut state, |b| b.mark_players()).expect("marked");
        assert_eq!(state.teams.top_team_in_game.marked_player, 3);
        on_bench(&mut state, |b| b.mark_players()).expect("unmarked");
        assert_eq!(state.teams.top_team_in_game.marked_player, NO_MARK);
        state.teams.top_team_in_game.players[3].num_yellow_cards = 2;
        on_bench(&mut state, |b| b.mark_players()).expect("held");
        assert_eq!(state.teams.top_team_in_game.marked_player, NO_MARK);
    }

    #[test]
    fn a_held_fire_past_the_game_s_places_marks_none() {
        let mut state = MatchState::of_shape(super::super::super::state::Shape {
            long_bench: true,
            mod_words: false,
        });
        // The game's 16 places: the 17th a long bench's.
        let open = marking(16);
        (state.bench, state.teams, state.sprites) = (open.bench, open.teams, open.sprites);
        state.bench.subs_fire_timer = MARK_HOLD;
        state.teams.top_team_in_game.marked_player = NO_MARK;
        let _ = on_bench(&mut state, |b| b.mark_players());
        assert_eq!(state.teams.top_team_in_game.marked_player, NO_MARK);
    }

    #[test]
    fn fire_selects_a_player_and_again_unselects_him() {
        let mut state = marking(3);
        state.controls.subs_fire = 1;
        state.bench.subs_fire_timer = SELECT_HOLD;
        state.bench.selected_player_in_subs = NO_DIRECTION;
        on_bench(&mut state, |b| b.mark_players()).expect("selected");
        assert_eq!(state.bench.selected_player_in_subs, 3);
        on_bench(&mut state, |b| b.mark_players()).expect("unselected");
        assert_eq!(state.bench.selected_player_in_subs, NO_DIRECTION);
    }

    #[test]
    fn a_swap_past_the_game_s_places_is_refused() {
        let mut state = MatchState::of_shape(super::super::super::state::Shape {
            long_bench: true,
            mod_words: false,
        });
        let open = marking(3);
        (state.bench, state.teams, state.sprites) = (open.bench, open.teams, open.sprites);
        state.controls.subs_fire = 1;
        // The game's 16 places: the 17th a long bench's.
        state.bench.selected_player_in_subs = 16;
        assert_eq!(
            on_bench(&mut state, |b| b.mark_players()),
            Err(BenchError::PastPlaces(16))
        );
    }

    #[test]
    fn fire_confirms_the_substitution() {
        let mut state = open();
        state.bench.subs_state = super::super::SUBSTITUTING;
        state.controls.subs_fire = 1;
        state.bench.pl_to_be_substituted_pos = 2;
        state.bench.pl_to_enter_game_index = RESERVE_KEEPER;
        state.unregistered.overlay_active = 1;
        on_bench(&mut state, |b| b.select_player_to_substitute()).expect("confirmed");
        let bench = &state.bench;
        assert_eq!(state.unregistered.overlay_active, 0);
        assert_eq!(
            (bench.team1_num_subs, bench.team1_goalkeeper_replaced),
            (1, 1)
        );
        assert_eq!(
            bench.substituted_pl_sprite,
            Pointer::To(SpriteId::Team1Player3)
        );
        assert_eq!(bench.substitute_in_progress, 1);
        assert_eq!(bench.subs_state, BENCH);
    }

    #[test]
    fn a_sending_off_s_fire_hides_the_overlay() {
        let mut state = open();
        state.bench.subs_state = SENDING_OFF;
        state.controls.subs_fire = 1;
        state.unregistered.overlay_active = 1;
        on_bench(&mut state, |b| b.sending_off_fire()).expect("hidden");
        assert_eq!(state.unregistered.overlay_active, 0);
    }

    #[test]
    fn the_bench_opening_stands_a_throw_in_s_taker_up() {
        let mut state = open();
        state.teams.top_team_data.controlled_player = Pointer::To(SpriteId::Team1Player4);
        state.sprites[SpriteId::Team1Player4].player_state = u8::from(PlayerState::ThrowIn);
        state.sprites[SpriteId::Team1Player4].team_number = 1;
        state.flow.hide_ball = 1;
        on_bench(&mut state, |b| b.check_for_throw_in_and_goalkeepers_ball()).expect("stood");
        assert_eq!(state.flow.hide_ball, 0);
        assert_eq!(
            state.sprites[SpriteId::Team1Player4].player_state,
            u8::from(PlayerState::Normal)
        );
    }

    #[test]
    fn the_formation_s_entry_steps_within_the_formations() {
        let mut state = open();
        for (entry, direction, after) in [
            (NO_DIRECTION, UP, FIRST_LEFT),
            (NO_DIRECTION, DOWN, 0),
            (0, UP, 0),
            (3, UP, 2),
            (LAST_FORMATION, DOWN, LAST_FORMATION),
            (3, DOWN, 4),
        ] {
            state.bench.selected_formation_entry = entry;
            state.bench.subs_direction = direction;
            on_bench(&mut state, |b| b.formation_movement());
            assert_eq!(
                state.bench.selected_formation_entry, after,
                "{entry} {direction}"
            );
        }
    }

    #[test]
    fn a_cursor_with_none_to_take_off_is_refused() {
        let mut state = open();
        for player in &mut state.teams.top_team_in_game.players {
            player.num_yellow_cards = 2;
        }
        state.bench.subs_state = super::super::SUBSTITUTING;
        state.bench.subs_direction = DOWN;
        state.bench.pl_to_be_substituted_ord = 0;
        assert_eq!(
            on_bench(&mut state, |b| b.update_substitute_player_indices()),
            Err(BenchError::NoneToSubstitute)
        );
    }

    #[test]
    fn the_first_to_take_off_is_of_his_position_then_his_line() {
        let mut state = open();
        let players = &mut state.teams.top_team_in_game.players;
        for (place, position) in [(1, 6), (2, 1), (3, 2), (4, 3)] {
            players[place].position = position;
        }
        players[11].position = 2;
        state.bench.pl_to_enter_game_index = 11;
        on_bench(&mut state, |b| b.find_initial_player_to_be_substituted()).expect("found");
        assert_eq!(state.bench.pl_to_be_substituted_pos, 3);
        state.teams.top_team_in_game.players[3].position = 6;
        on_bench(&mut state, |b| b.find_initial_player_to_be_substituted()).expect("found");
        assert_eq!(state.bench.pl_to_be_substituted_pos, 2);
    }
}
