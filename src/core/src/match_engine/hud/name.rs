//! The player's name in a corner of the view (upstream src/game_hud.c `SetCurrentPlayerName`):
//! the scorer's, blinking; the booked player's, blinking; the last player before the
//! goalkeeper's; the last player who played the ball's, for a while once nobody has it. Its
//! picture by his place's ordinal (a long bench's substitute from place 17 on his own), its
//! place by the corner across the HUD's box (the view's width, a widescreen's capped and
//! centred; the right corners less the name's width) and the release's view, as the screen the
//! view the match is simulated in sees the camera. The draw list's cull reads its x.

use super::super::camera::render_camera_x;
use super::super::game_types::PlayState;
use super::super::portable::{Pointer, TeamSide};
use super::super::records::TeamInfo;
use super::super::rules::MatchRules;
use super::super::sprites::SpriteId;
use super::super::state::{MatchState, PL_ORDINALS_TABLE_LEN};
use super::{HudError, NO_PICTURE};

/// No corner: the name never shown (`_currentPlayerIndicatorPosition`'s 0).
const NO_CORNER: u16 = 0;

/// The corners: bottom-left, bottom-right, top-right; any other the top-left.
const BOTTOM_LEFT: u16 = 1;

/// See [`BOTTOM_LEFT`].
const BOTTOM_RIGHT: u16 = 2;

/// See [`BOTTOM_LEFT`].
const TOP_RIGHT: u16 = 3;

/// The tick's bit the scorer's and the booked player's names blink by (bit 3).
const NAME_BLINK_BIT: u16 = 0x08;

/// The frames the last player's name stays once nobody has the ball (`_nobodysBallTimer`'s 50).
const NOBODYS_BALL_FRAMES: u16 = 50;

/// The places a team has in the name tables; the bottom team's entries follow the top's
/// (`LB_GAME_PLACES`).
const GAME_PLACES: usize = 16;

/// See [`GAME_PLACES`]: an ordinal from it is a long bench's substitute's.
const LONG_BENCH_ORDINAL: i16 = 16;

/// The top team's first name sprite (`SPR_TEAM1_PLAYER_NAMES_START`).
const TOP_NAMES: i16 = 0x8D;

/// The bottom team's first name sprite (`SPR_TEAM2_PLAYER_NAMES_START`).
const BOTTOM_NAMES: i16 = 0x9D;

/// A long bench's first name sprite (`LB_NAME_SPRITE_BASE`: the SDL build's `LOOKS_SPRITES_END`,
/// past the game's table and the looks' sets).
const LONG_BENCH_NAMES: i16 = 2910;

/// A long bench's places past the game's, each team's names in turn (`LB_EXTRA_PLACES`).
const LONG_BENCH_PLACES: i16 = 10;

/// The name's depth, also added to its height (`8000`).
const NAME_DEPTH: i16 = 8000;

/// The hidden name's place and depth (`25000`).
const HIDDEN: i16 = 25000;

/// The name's rows from the view's top at the bottom corners, the Amiga's and the DOS
/// release's: 21 rows off their screens' bottoms (272 and 200 lines).
const BOTTOM_ROWS: (i16, i16) = (251, 179);

/// The name's rows from the view's top at the top-right corner, the Amiga's and the DOS
/// release's.
const TOP_RIGHT_ROWS: (i16, i16) = (14, 8);

/// The name's rows from the view's top at the top-left corner, the Amiga's and the DOS
/// release's (flush with the top).
const TOP_LEFT_ROWS: (i16, i16) = (14, 0);

/// The name's columns in from the HUD box's left at the bottom-left corner (`+10`), and from
/// its right at the right corners (`HUD_WIDTH - 10`).
const SIDE_COLUMNS: i16 = 10;

/// The name's columns in from the HUD box's left at the top-left corner, the Amiga's and the
/// DOS release's.
const TOP_LEFT_COLUMNS: (i16, i16) = (20, 12);

/// Whose name is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Name {
    /// The player's, of the team.
    Of(Pointer<SpriteId>, Pointer<TeamSide>),
    /// None.
    Hidden,
    /// None, and the next frame out of play none either.
    Delayed,
}

/// The player's name in its corner, or hidden (upstream `SetCurrentPlayerName`).
///
/// # Errors
///
/// [`HudError`] when upstream reads through a team or a player pointer that points nowhere, or
/// past the name tables by the player's ordinal.
pub fn set_current_player_name(state: &mut MatchState, rules: &MatchRules) -> Result<(), HudError> {
    state.sprites[SpriteId::CurrentPlayerName].visible = 1;
    match whose(state)? {
        Name::Of(player, team) => place(state, rules, player, team),
        Name::Delayed => {
            state.flow.nobodys_ball_last_frame = 1;
            hide(state);
            Ok(())
        }
        Name::Hidden => {
            hide(state);
            Ok(())
        }
    }
}

/// Whose name is shown this frame, the nobody's-ball counters counted.
fn whose(state: &mut MatchState) -> Result<Name, HudError> {
    let corner = state.result.current_player_indicator_position;
    if corner == NO_CORNER || (state.flow.result_timer != 0 && corner <= BOTTOM_RIGHT) {
        return Ok(Name::Hidden);
    }
    let blinked_off = state.clock.current_game_tick & NAME_BLINK_BIT == 0;
    let ball = &state.ball;
    if ball.current_scorer != Pointer::Null {
        return Ok(if blinked_off {
            Name::Hidden
        } else {
            Name::Of(ball.current_scorer, ball.last_team_scored)
        });
    }
    if state.referee.which_card != 0 {
        return Ok(if blinked_off {
            Name::Hidden
        } else {
            Name::Of(
                state.referee.booked_player,
                state.unregistered.last_team_booked,
            )
        });
    }
    if ball.last_player_before_goalkeeper != Pointer::Null {
        let name = Name::Of(ball.last_player_before_goalkeeper, ball.last_team_scored);
        return Ok(counted(state, name));
    }
    let (player, team) = (ball.last_player_played, ball.last_team_played);
    if state.flow.game_state_pl != PlayState::InProgress.word() {
        if player == Pointer::Null || info(state, team)?.controlled_player == Pointer::Null {
            return Ok(Name::Delayed);
        }
        if state.flow.nobodys_ball_last_frame != 0 {
            state.flow.nobodys_ball_last_frame -= 1;
            return Ok(Name::Hidden);
        }
        state.flow.nobodys_ball_timer = NOBODYS_BALL_FRAMES;
        return Ok(counted(state, Name::Of(player, team)));
    }
    if player == Pointer::Null {
        return Ok(Name::Hidden);
    }
    if info(state, team)?.player_has_ball == 0 {
        state.flow.nobodys_ball_timer = NOBODYS_BALL_FRAMES;
    }
    Ok(counted(state, Name::Of(player, team)))
}

/// `name` while the nobody's-ball timer runs, a frame of it spent; hidden once it has run out.
fn counted(state: &mut MatchState, name: Name) -> Name {
    if state.flow.nobodys_ball_timer == 0 {
        return Name::Hidden;
    }
    state.flow.nobodys_ball_timer -= 1;
    name
}

/// The match info `team` points at.
fn info(state: &MatchState, team: Pointer<TeamSide>) -> Result<&TeamInfo, HudError> {
    match team {
        Pointer::To(TeamSide::Top) => Ok(&state.teams.top_team_data),
        Pointer::To(TeamSide::Bottom) => Ok(&state.teams.bottom_team_data),
        Pointer::Null | Pointer::Sentinel => Err(HudError::NoTeam),
    }
}

/// The name sprite of the name tables' ordinal `entry` for `team`'s table: a long bench's own
/// from its places past the game's (upstream `LongBench_NameSprite`, whether the match has a
/// long bench or not).
fn name_sprite(entry: u8, team: TeamSide) -> i16 {
    let ordinal = i16::from(entry.cast_signed());
    let (names, long_bench) = match team {
        TeamSide::Top => (TOP_NAMES, LONG_BENCH_NAMES),
        TeamSide::Bottom => (BOTTOM_NAMES, LONG_BENCH_NAMES + LONG_BENCH_PLACES),
    };
    if ordinal >= LONG_BENCH_ORDINAL {
        long_bench + ordinal - LONG_BENCH_ORDINAL
    } else {
        names + ordinal
    }
}

/// `player`'s name placed in its corner, `team`'s table's: the top team's or any other's the
/// bottom's.
fn place(
    state: &mut MatchState,
    rules: &MatchRules,
    player: Pointer<SpriteId>,
    team: Pointer<TeamSide>,
) -> Result<(), HudError> {
    let player = match player {
        Pointer::To(player) => player,
        Pointer::Null => return Err(HudError::NullPlayer),
        Pointer::Sentinel => return Err(HudError::SentinelPlayer),
    };
    let ordinal = state.sprites[player].player_ordinal;
    let entry = |at: Option<usize>| {
        at.filter(|&at| at < PL_ORDINALS_TABLE_LEN)
            .map(|at| state.bench.pl_ordinals_table[at])
            .ok_or(HudError::NoPlace(ordinal))
    };
    let width = |at: Option<usize>| {
        at.and_then(|at| state.bench.pl_names_length_table_copy.get(at))
            .map(|&width| i16::from(width.cast_signed()))
            .ok_or(HudError::NoPlace(ordinal))
    };
    let at = usize::try_from(ordinal.wrapping_sub(1)).ok();
    let (mut picture, mut name_width) = (name_sprite(entry(at)?, TeamSide::Top), width(at)?);
    if info(state, team)?.in_game_team != Pointer::To(TeamSide::Top) {
        let at = at.map(|at| at + GAME_PLACES);
        (picture, name_width) = (name_sprite(entry(at)?, TeamSide::Bottom), width(at)?);
    }
    let corner = state.result.current_player_indicator_position;
    let (rows, columns) = match corner {
        BOTTOM_LEFT => (BOTTOM_ROWS, None),
        BOTTOM_RIGHT => (BOTTOM_ROWS, Some(name_width)),
        TOP_RIGHT => (TOP_RIGHT_ROWS, Some(name_width)),
        _ => (TOP_LEFT_ROWS, None),
    };
    let row = if rules.dos_view { rows.1 } else { rows.0 };
    // Against the game camera: y is match state, and the picture's origin may differ (a
    // taller picture shows a bottom corner lower: the view's).
    let y = state
        .camera
        .camera_y
        .whole()
        .wrapping_add(NAME_DEPTH)
        .wrapping_add(row);
    let (margin, box_width) = rules.view.hud_box();
    let left = render_camera_x(state, rules.view).wrapping_add(margin);
    let x = match (corner, columns) {
        (BOTTOM_LEFT, _) => left.wrapping_add(SIDE_COLUMNS),
        (_, Some(name_width)) => left
            .wrapping_add(box_width.wrapping_sub(SIDE_COLUMNS))
            .wrapping_sub(name_width),
        (_, None) => left.wrapping_add(if rules.dos_view {
            TOP_LEFT_COLUMNS.1
        } else {
            TOP_LEFT_COLUMNS.0
        }),
    };
    let name = &mut state.sprites[SpriteId::CurrentPlayerName];
    name.image_index = picture;
    name.x = name.x.with_whole(x);
    name.y = name.y.with_whole(y);
    name.z = name.z.with_whole(NAME_DEPTH);
    Ok(())
}

/// The name hidden, the last player before the goalkeeper forgotten.
fn hide(state: &mut MatchState) {
    let name = &mut state.sprites[SpriteId::CurrentPlayerName];
    name.image_index = NO_PICTURE;
    name.x = name.x.with_whole(HIDDEN);
    name.y = name.y.with_whole(HIDDEN);
    name.z = name.z.with_whole(HIDDEN);
    state.ball.last_player_before_goalkeeper = Pointer::Null;
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_math::Fixed;

    /// A camera's height.
    const CAMERA_Y: i16 = 100;

    /// A state with the name in `corner`, a top team's player the last to play.
    fn last_played(corner: u16) -> MatchState {
        let mut state = MatchState::default();
        state.result.current_player_indicator_position = corner;
        state.camera.camera_y = Fixed::from_parts(CAMERA_Y, 0);
        state.flow.game_state_pl = PlayState::InProgress.word();
        state.ball.last_player_played = Pointer::To(SpriteId::Team1Player9);
        state.ball.last_team_played = Pointer::To(TeamSide::Top);
        state.teams.top_team_data.in_game_team = Pointer::To(TeamSide::Top);
        state.sprites[SpriteId::Team1Player9].player_ordinal = 1;
        state
    }

    fn name(state: &MatchState) -> (i16, i16, i16) {
        let name = &state.sprites[SpriteId::CurrentPlayerName];
        (name.image_index, name.y.whole(), name.z.whole())
    }

    #[test]
    fn no_corner_hides_the_name() {
        let mut state = last_played(NO_CORNER);
        state.ball.last_player_before_goalkeeper = Pointer::To(SpriteId::Team1Player2);
        set_current_player_name(&mut state, &MatchRules::default()).expect("hidden");
        assert_eq!(name(&state), (NO_PICTURE, HIDDEN, HIDDEN));
        assert_eq!(state.sprites[SpriteId::CurrentPlayerName].visible, 1);
        assert_eq!(state.ball.last_player_before_goalkeeper, Pointer::Null);
    }

    #[test]
    fn the_result_hides_the_bottom_corners_only() {
        for (corner, shown) in [(BOTTOM_RIGHT, false), (TOP_RIGHT, true)] {
            let mut state = last_played(corner);
            state.flow.result_timer = 1;
            set_current_player_name(&mut state, &MatchRules::default()).expect("placed");
            assert_eq!(name(&state).0 != NO_PICTURE, shown, "corner {corner}");
        }
    }

    #[test]
    fn the_corners_rows_by_the_view() {
        for (corner, rows) in [
            (BOTTOM_LEFT, BOTTOM_ROWS),
            (BOTTOM_RIGHT, BOTTOM_ROWS),
            (TOP_RIGHT, TOP_RIGHT_ROWS),
            (TOP_RIGHT + 1, TOP_LEFT_ROWS),
        ] {
            for (dos_view, row) in [(false, rows.0), (true, rows.1)] {
                let mut state = last_played(corner);
                let rules = MatchRules {
                    dos_view,
                    ..MatchRules::default()
                };
                set_current_player_name(&mut state, &rules).expect("placed");
                assert_eq!(
                    name(&state),
                    (TOP_NAMES, CAMERA_Y + NAME_DEPTH + row, NAME_DEPTH)
                );
                assert_eq!(state.flow.nobodys_ball_timer, NOBODYS_BALL_FRAMES - 1);
            }
        }
    }

    #[test]
    fn the_scorer_blinks() {
        let mut state = last_played(TOP_RIGHT);
        state.ball.current_scorer = Pointer::To(SpriteId::Team2Player3);
        state.ball.last_team_scored = Pointer::To(TeamSide::Bottom);
        state.teams.bottom_team_data.in_game_team = Pointer::To(TeamSide::Bottom);
        state.sprites[SpriteId::Team2Player3].player_ordinal = 3;
        state.bench.pl_ordinals_table[GAME_PLACES + 2] = 2;
        set_current_player_name(&mut state, &MatchRules::default()).expect("hidden");
        assert_eq!(name(&state).0, NO_PICTURE);
        state.clock.current_game_tick = NAME_BLINK_BIT;
        set_current_player_name(&mut state, &MatchRules::default()).expect("placed");
        assert_eq!(name(&state).0, BOTTOM_NAMES + 2);
        assert_eq!(state.flow.nobodys_ball_timer, 0);
    }

    #[test]
    fn the_booked_player_blinks_by_the_team_last_booked() {
        let mut state = last_played(TOP_RIGHT);
        state.referee.which_card = 1;
        state.referee.booked_player = Pointer::To(SpriteId::Team1Player4);
        state.sprites[SpriteId::Team1Player4].player_ordinal = 4;
        state.bench.pl_ordinals_table[3] = 3;
        state.unregistered.last_team_booked = Pointer::Null;
        state.clock.current_game_tick = NAME_BLINK_BIT;
        assert_eq!(
            set_current_player_name(&mut state, &MatchRules::default()),
            Err(HudError::NoTeam)
        );
        state.unregistered.last_team_booked = Pointer::To(TeamSide::Top);
        set_current_player_name(&mut state, &MatchRules::default()).expect("placed");
        assert_eq!(name(&state).0, TOP_NAMES + 3);
    }

    #[test]
    fn the_last_player_before_the_goalkeeper_lasts_the_timer() {
        let mut state = last_played(TOP_RIGHT);
        state.ball.last_player_before_goalkeeper = Pointer::To(SpriteId::Team1Player9);
        state.ball.last_team_scored = Pointer::To(TeamSide::Top);
        state.flow.nobodys_ball_timer = 1;
        set_current_player_name(&mut state, &MatchRules::default()).expect("placed");
        assert_eq!(name(&state).0, TOP_NAMES);
        assert_eq!(state.flow.nobodys_ball_timer, 0);
        assert_eq!(
            state.ball.last_player_before_goalkeeper,
            Pointer::To(SpriteId::Team1Player9)
        );
        set_current_player_name(&mut state, &MatchRules::default()).expect("hidden");
        assert_eq!(name(&state).0, NO_PICTURE);
        assert_eq!(state.ball.last_player_before_goalkeeper, Pointer::Null);
    }

    #[test]
    fn in_play_the_team_with_the_ball_spends_the_timer() {
        let mut state = last_played(TOP_RIGHT);
        state.teams.top_team_data.player_has_ball = 1;
        set_current_player_name(&mut state, &MatchRules::default()).expect("hidden");
        assert_eq!(name(&state).0, NO_PICTURE);
        state.ball.last_player_played = Pointer::Null;
        state.flow.nobodys_ball_timer = 1;
        set_current_player_name(&mut state, &MatchRules::default()).expect("hidden");
        assert_eq!(state.flow.nobodys_ball_timer, 1);
    }

    #[test]
    fn out_of_play_the_name_waits_a_frame() {
        let mut state = last_played(TOP_RIGHT);
        state.flow.game_state_pl = PlayState::Stopped.word();
        set_current_player_name(&mut state, &MatchRules::default()).expect("delayed");
        assert_eq!(state.flow.nobodys_ball_last_frame, 1);
        assert_eq!(name(&state).0, NO_PICTURE);
        state.teams.top_team_data.controlled_player = Pointer::To(SpriteId::Team1Player9);
        set_current_player_name(&mut state, &MatchRules::default()).expect("waited");
        assert_eq!(state.flow.nobodys_ball_last_frame, 0);
        assert_eq!(name(&state).0, NO_PICTURE);
        set_current_player_name(&mut state, &MatchRules::default()).expect("placed");
        assert_eq!(name(&state).0, TOP_NAMES);
        assert_eq!(state.flow.nobodys_ball_timer, NOBODYS_BALL_FRAMES - 1);
    }

    #[test]
    fn a_long_bench_s_substitute_has_his_own_name() {
        assert_eq!(name_sprite(15, TeamSide::Top), TOP_NAMES + 15);
        assert_eq!(name_sprite(16, TeamSide::Top), LONG_BENCH_NAMES);
        assert_eq!(
            name_sprite(17, TeamSide::Bottom),
            LONG_BENCH_NAMES + LONG_BENCH_PLACES + 1
        );
        assert_eq!(name_sprite(0xFF, TeamSide::Bottom), BOTTOM_NAMES - 1);
    }

    #[test]
    fn an_ordinal_past_the_tables_is_refused() {
        let mut state = last_played(TOP_RIGHT);
        state.sprites[SpriteId::Team1Player9].player_ordinal = 0;
        assert_eq!(
            set_current_player_name(&mut state, &MatchRules::default()),
            Err(HudError::NoPlace(0))
        );
        let top = i16::try_from(PL_ORDINALS_TABLE_LEN).expect("32");
        state.sprites[SpriteId::Team1Player9].player_ordinal = top;
        state.flow.nobodys_ball_timer = 0;
        assert!(set_current_player_name(&mut state, &MatchRules::default()).is_ok());
        state.teams.top_team_data.in_game_team = Pointer::To(TeamSide::Bottom);
        let bottom = i16::try_from(GAME_PLACES + 1).expect("17");
        state.sprites[SpriteId::Team1Player9].player_ordinal = bottom;
        assert_eq!(
            set_current_player_name(&mut state, &MatchRules::default()),
            Err(HudError::NoPlace(bottom))
        );
    }
}
