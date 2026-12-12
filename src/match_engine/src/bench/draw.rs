//! The bench's drawing pass's simulation half (upstream src/bench_subs.c
//! `DrawBenchAndSubsMenu`): what it writes of the match's state. As the substitutes' menu
//! closes, the camera's lock on the bench released once the bench has left the view or the
//! camera has come to rest; while the bench is in the simulation's draw view, the menu's state
//! the coach is drawn by kept, and the substitutes' and the formation's menus' colours picked
//! from the bench team's kit. The bench's sprites, its menus, the opponent's squad and a world's
//! info strip are the view's (what they borrow of the state they put back).

use super::super::camera::{
    LEAVING_BENCH, NARROW_MARGIN, SCREEN_PAN, render_camera_x, sim_draw_camera_x,
};
use super::super::portable::TeamSide;
use super::super::rules::MatchRules;
use super::super::state::{BENCH_COLORS_LEN, BenchMenu, MatchState};
use super::{BENCH_X_LIMIT, BenchError, side};

/// How far past its x limit the bench reaches (`_benchXLimit + 8`).
const BENCH_REACH: u16 = 8;

/// The pixels short of its target the camera may rest (`MoveCamera`'s easing: a quarter of the
/// distance, nothing under 4 pixels).
const CAMERA_REST_SLACK: i16 = 3;

/// The menu's colours a team's kit is read for, then the defaults after it, its end (`-1`).
const DEFAULT_COLOURS: [u16; 5] = [3, 1, 3, 1, 0xFFFF];

/// The colours of the menus' boxes not picked: the pitch's (2) and white (15).
const UNPICKED: [u16; 2] = [2, 15];

/// The bench's drawing pass (upstream `DrawBenchAndSubsMenu` but the drawing): the camera's lock
/// on the bench released as the menu closes; with the bench in the simulation's draw view, the
/// menu's state the coach is drawn by kept and the menus' colours picked.
///
/// # Errors
///
/// [`BenchError::NoTeam`] when the bench's team, its opponents or its game record (upstream
/// reads through them), or in play with the bench on the screen the top team's record or its
/// opponents, is no team; [`BenchError::SendingOffDrawn`] when the menu's state is a
/// sending off's (upstream halts). Nothing changed.
pub fn draw_bench_and_subs_menu(
    state: &mut MatchState,
    rules: &MatchRules,
) -> Result<(), BenchError> {
    let bench = &state.bench;
    if bench.in_substitutes_menu == 0 {
        if bench.leaving_subs_menu == 0 {
            // The SDL build's widescreen draws the top team's bench and its opponents' in play
            // when the screen shows the bench: the view's, what it borrows put back.
            let edge = BENCH_X_LIMIT.wrapping_add(BENCH_REACH).cast_signed();
            if edge > render_camera_x(state, rules.view) {
                let top = &state.teams.top_team_data;
                side(top.in_game_team)?;
                side(top.opponents_team)?;
            }
            return Ok(());
        }
        if !holding_camera(state, rules) {
            state.bench.leaving_subs_menu = 0;
            return Ok(());
        }
    }
    let edge = state.bench.bench_xlimit.wrapping_add(BENCH_REACH);
    if i32::from(edge) <= i32::from(sim_draw_camera_x(state, rules.view)) {
        return Ok(());
    }
    let team = side(state.bench.bench_team)?;
    side(state.teams.info(team).opponents_team)?;
    let game = side(state.bench.bench_team_game)?;
    let subs_state = state.bench.subs_state;
    if subs_state == BenchMenu::SendingOff {
        return Err(BenchError::SendingOffDrawn);
    }
    state.bench.initial_subs_state = subs_state;
    if [
        BenchMenu::Substituting,
        BenchMenu::Marking,
        BenchMenu::Formation,
    ]
    .contains(&subs_state)
    {
        pick_menu_colours(state, game);
    }
    Ok(())
}

/// Whether the camera still holds on the bench as its menu closes: the bench not yet out of the
/// view's left edge, and the camera able to slide further toward where it comes to rest (the
/// leaving bench's target, as `MoveCamera` clamps it to the pan's margins).
fn holding_camera(state: &MatchState, rules: &MatchRules) -> bool {
    let threshold = state
        .bench
        .bench_xlimit
        .wrapping_add(BENCH_REACH)
        .cast_signed();
    // Faithful to the original: its clamp for a pan no wider than its margins cannot be reached
    // with the Amiga's pan, left out.
    let x_max = SCREEN_PAN - NARROW_MARGIN;
    let rest_x = (LEAVING_BENCH.0 - rules.view.width / 2).clamp(NARROW_MARGIN, x_max);
    let camera_x = state.camera.camera_x.whole();
    camera_x < threshold && camera_x < rest_x - CAMERA_REST_SLACK
}

/// The substitutes' and the formation's menus' colours picked from `game`'s kit (upstream
/// `drawSubstitutesMenu`, `drawFormationMenu`): its background the first of the shirt's,
/// stripes', shorts', socks' colours and the defaults neither the pitch's nor white, its
/// highlight the next such not the background, its entries' frame the first that is neither
/// (the highlight when that is the end).
fn pick_menu_colours(state: &mut MatchState, game: TeamSide) {
    let record = state.teams.in_game(game);
    let kit = &record.primary_kit;
    let kit_colours = [
        kit.shirt_colour,
        kit.stripes_colour,
        kit.shorts_colour,
        kit.socks_colour,
    ]
    .map(i16::cast_unsigned);
    let mut colours = [0; BENCH_COLORS_LEN];
    let (head, tail) = colours.split_at_mut(kit_colours.len());
    head.copy_from_slice(&kit_colours);
    tail.copy_from_slice(&DEFAULT_COLOURS);
    // The defaults hold three colours, two of them picked: every scan ends within them.
    let first = |skip: &dyn Fn(u16) -> bool| {
        *colours
            .iter()
            .find(|&&colour| !skip(colour))
            .expect("the defaults end the scan")
    };
    let background = first(&|colour| UNPICKED.contains(&colour));
    let highlight = first(&|colour| UNPICKED.contains(&colour) || colour == background);
    let frame = first(&|colour| colour == background || colour == highlight);
    let bench = &mut state.bench;
    bench.bench_colors = colours;
    bench.subs_menu_background_color = background;
    bench.subs_menu_highlight_color = highlight;
    bench.subs_menu_entry_frame_color = if frame.cast_signed() < 0 {
        highlight
    } else {
        frame
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portable::Pointer;
    use openswos_math::Fixed;

    /// A state of the bench's menu open on the top team, the camera at `camera_x`.
    fn open(camera_x: i16, subs_state: BenchMenu) -> MatchState {
        let mut state = MatchState::default();
        let bench = &mut state.bench;
        bench.in_substitutes_menu = 1;
        bench.bench_xlimit = 27;
        bench.bench_team = Pointer::To(TeamSide::Top);
        bench.bench_team_game = Pointer::To(TeamSide::Top);
        bench.subs_state = subs_state;
        state.teams.top_team_data.opponents_team = Pointer::To(TeamSide::Bottom);
        state.teams.top_team_data.in_game_team = Pointer::To(TeamSide::Top);
        state.camera.camera_x = Fixed::from_parts(camera_x, 0);
        state
    }

    /// The menus' colours picked from a top team's kit `kit`: background, highlight, frame.
    fn colours(kit: [i16; 4]) -> (u16, u16, u16) {
        let mut state = open(0, BenchMenu::Substituting);
        let record = &mut state.teams.top_team_in_game.primary_kit;
        [
            record.shirt_colour,
            record.stripes_colour,
            record.shorts_colour,
            record.socks_colour,
        ] = kit;
        draw_bench_and_subs_menu(&mut state, &MatchRules::default()).expect("drawn");
        let bench = &state.bench;
        (
            bench.subs_menu_background_color,
            bench.subs_menu_highlight_color,
            bench.subs_menu_entry_frame_color,
        )
    }

    #[test]
    fn the_menus_colours_pass_over_the_pitch_s_and_white() {
        assert_eq!(colours([2, 15, 5, 5]), (5, 3, 2));
        assert_eq!(colours([-1, -1, -1, -1]), (0xFFFF, 3, 1));
        assert_eq!(
            colours([3, 1, 3, 1]),
            (3, 1, 1),
            "the frame the highlight at the end"
        );
        assert_eq!(colours([5, 6, 0, 0]), (5, 6, 0), "a frame of colour 0 kept");
    }

    #[test]
    fn the_coach_s_menu_state_is_kept_while_the_bench_is_in_view() {
        let mut state = open(0, BenchMenu::Marking);
        draw_bench_and_subs_menu(&mut state, &MatchRules::default()).expect("drawn");
        assert_eq!(state.bench.initial_subs_state, BenchMenu::Marking);
        assert_eq!(state.bench.bench_colors[4..], DEFAULT_COLOURS);
        let mut past = open(35, BenchMenu::Marking);
        draw_bench_and_subs_menu(&mut past, &MatchRules::default()).expect("drawn");
        assert_eq!(
            past.bench.initial_subs_state,
            BenchMenu::Bench,
            "the bench out of the view"
        );
        let mut bench = open(34, BenchMenu::Bench);
        bench.bench.initial_subs_state = BenchMenu::Marking;
        draw_bench_and_subs_menu(&mut bench, &MatchRules::default()).expect("drawn");
        assert_eq!(bench.bench.initial_subs_state, BenchMenu::Bench);
        assert_eq!(
            bench.bench.subs_menu_background_color, 0,
            "no menu's colours"
        );
    }

    #[test]
    fn the_camera_is_released_once_the_bench_leaves_the_view_or_it_rests() {
        let released = |camera_x: i16, width: i16| {
            let mut state = open(camera_x, BenchMenu::Bench);
            state.bench.in_substitutes_menu = 0;
            state.bench.leaving_subs_menu = 1;
            let mut rules = MatchRules::default();
            rules.view.width = width;
            draw_bench_and_subs_menu(&mut state, &rules).expect("drawn");
            state.bench.leaving_subs_menu == 0
        };
        assert!(
            !released(34, 336),
            "the bench in view, the camera short of 43"
        );
        assert!(released(35, 336), "the bench out of view");
        // A view of 400: the camera rests at 37, 3 pixels short counting as come to rest.
        assert!(!released(33, 400));
        assert!(released(34, 400));
        let mut idle = open(0, BenchMenu::Bench);
        idle.bench.in_substitutes_menu = 0;
        draw_bench_and_subs_menu(&mut idle, &MatchRules::default()).expect("drawn");
        assert_eq!(
            idle.bench.initial_subs_state,
            BenchMenu::Bench,
            "nothing past the bench closed"
        );
    }

    #[test]
    fn a_sending_off_s_menu_or_no_team_is_refused() {
        let mut state = open(0, BenchMenu::SendingOff);
        let before = state.clone();
        assert_eq!(
            draw_bench_and_subs_menu(&mut state, &MatchRules::default()),
            Err(BenchError::SendingOffDrawn)
        );
        assert_eq!(state, before);
        for lost in 0..3 {
            let mut state = open(0, BenchMenu::Substituting);
            match lost {
                0 => state.bench.bench_team = Pointer::Null,
                1 => state.teams.top_team_data.opponents_team = Pointer::Null,
                _ => state.bench.bench_team_game = Pointer::Null,
            }
            assert_eq!(
                draw_bench_and_subs_menu(&mut state, &MatchRules::default()),
                Err(BenchError::NoTeam)
            );
        }
        // In play the top team's bench and its opponents' read only while the screen shows
        // them.
        for (camera_x, refused) in [(34, true), (35, false)] {
            for opponents in [false, true] {
                let mut state = open(camera_x, BenchMenu::Bench);
                state.bench.in_substitutes_menu = 0;
                let top = &mut state.teams.top_team_data;
                if opponents {
                    top.opponents_team = Pointer::Null;
                } else {
                    top.in_game_team = Pointer::Null;
                }
                assert_eq!(
                    draw_bench_and_subs_menu(&mut state, &MatchRules::default()).is_err(),
                    refused
                );
            }
        }
    }
}
