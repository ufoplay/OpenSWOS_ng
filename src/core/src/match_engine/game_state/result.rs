//! The result panel and the clock's reset (upstream src/game_state.c): the clock reset, the result
//! panel hidden and its scorers cleared, the names' widths copied, the result shown and counted
//! down. A HUD sprite's x (and its on-screen flag) is the display's own (the registry's local
//! fields): placing the panel across the screen is the view's, so it is left as it was; its
//! heights, which order the draw list, are the match's, in the view the match is simulated in.

use super::super::camera::render_camera_x;
use super::super::display::{DisplayError, init_display_sprites};
use super::super::game_types::GameState;
use super::super::rules::MatchRules;
use super::super::sprites::SpriteId;
use super::super::state::MatchState;
use super::super::stoppage;

/// The clock's picture at the match's start (`SPR_8_MINS`).
const CLOCK_START: i16 = 214;

/// The game's first team's name's picture (`0xC1`), and the second's.
const TEAM_NAME_PICTURES: (i16, i16) = (0xC1, 0xC2);

/// A team's scorers' rows.
const ROWS: usize = 8;

/// The game's players a team's names' tables hold.
const GAME_PLAYERS: usize = 16;

/// A long bench's places past the game's 16, each team's.
const LONG_BENCH_PLACES: usize = 10;

/// The result's timer's starts and what each counts down from: half time's (the style's),
/// a break's (the style's), the game's end's (29000).
const HALF_TIME_RESULT: i16 = 30_000;

/// See [`HALF_TIME_RESULT`].
const BREAK_RESULT: i16 = 31_000;

/// See [`HALF_TIME_RESULT`].
const GAME_RESULT: i16 = 32_000;

/// See [`HALF_TIME_RESULT`]: the game's end's countdown.
const GAME_RESULT_LENGTH: i16 = 29_000;

/// The statistics' timer after a half's or the game's result (`0x7D00`).
const STATISTICS_AFTER: u16 = 0x7D00;

/// A digit's base.
const DIGIT_BASE: u16 = 10;

/// The rows the scorers add above the panel's base, each: 7 pixels, the panel raised by them.
const ROW_HEIGHT: i16 = 7;

/// The most the scorers raise the panel (`0xFFF2`).
const MOST_RAISED: i16 = -14;

/// The result panel's height above the view's bottom (`SIM_RESULT_PANEL_Y`).
const PANEL_ABOVE_BOTTOM: i16 = 26;

/// The HUD's sprites' heights' base: drawn over everything.
const HUD_Z: i16 = 10_000;

/// The grid's sprites' height, under the panel's.
const GRID_Z: i16 = 9000;

/// The grid's first row's height from the team names' (`-1015`).
const GRID_FROM_NAMES: i16 = -1015;

/// A grid row's height.
const GRID_ROW: i16 = 32;

/// The goals' digits' height from the names' row (`-5`).
const GOALS_ROW: i16 = -5;

/// The total goals' row's height from the names' row, and its depth's offset.
const TOTALS_ROW: i16 = 17;

/// See [`TOTALS_ROW`].
const TOTALS_Z: i16 = 2;

/// The dash's height from the names' row.
const DASH_ROW: i16 = 3;

/// The panel's columns in the original's view: the first team's name's and scorers' right
/// edge, the second's left; the goals' ones' (the first team's, the second's), the totals'
/// ones' (the first's, the second's), the dash's, the banners'.
const TEAM1_RIGHT: i16 = 136;

/// See [`TEAM1_RIGHT`].
const TEAM2_LEFT: i16 = 200;

/// See [`TEAM1_RIGHT`].
const TEAM1_GOALS: i16 = 151;

/// See [`TEAM1_RIGHT`].
const TEAM2_GOALS: i16 = 173;

/// See [`TEAM1_RIGHT`].
const TEAM1_TOTAL: i16 = 158;

/// See [`TEAM1_RIGHT`].
const TEAM2_TOTAL: i16 = 171;

/// See [`TEAM1_RIGHT`].
const DASH_X: i16 = 165;

/// See [`TEAM1_RIGHT`].
const BANNER_X: i16 = 168;

/// A big digit's width, a small one's, and a 1's nudge toward its neighbour.
const BIG_DIGIT_WIDTH: i16 = 12;

/// See [`BIG_DIGIT_WIDTH`].
const SMALL_DIGIT_WIDTH: i16 = 6;

/// See [`BIG_DIGIT_WIDTH`].
const ONE_NUDGE: i16 = 4;

/// A grid cell's width: the right cell's column from the left's, the extra's from the HUD box's
/// right.
const GRID_CELL: i16 = 168;

/// The grid's rows: the left, the right and the extra cell.
const GRID_ROWS: [[SpriteId; 3]; 3] = [
    [
        SpriteId::GridUpperRowLeft,
        SpriteId::GridUpperRowRight,
        SpriteId::GridUpperRowExtra,
    ],
    [
        SpriteId::GridMiddleRowLeft,
        SpriteId::GridMiddleRowRight,
        SpriteId::GridMiddleRowExtra,
    ],
    [
        SpriteId::GridBottomRowLeft,
        SpriteId::GridBottomRowRight,
        SpriteId::GridBottomRowExtra,
    ],
];

/// The scorers' first row's height from the names' row.
const SCORERS_ROW: i16 = 17;

/// The banners' height from the grid's first row.
const BANNER_FROM_GRID: i16 = 990;

/// A grid tile's width: two cover the original's HUD, a third shows on a wider one.
const GRID_TILE_WIDTH: i32 = 168;

/// The widest the HUD spreads (`WIDESCREEN_WIDTH`, 16:9's).
const WIDESCREEN_WIDTH: i32 = 480;

/// The big digits' first picture (`SPR_BIG_0`): the game's first team's goals.
const BIG_DIGITS: i16 = 173;

/// The second team's goals' digits' first picture (`SPR_SCROLL_ARROW_UP`).
const SECOND_DIGITS: i16 = 183;

/// The small digits' first picture (`SPR_SMALL_ZERO`): the total goals'.
const SMALL_DIGITS: i16 = 8;

/// The camera's y, whole: the view's top in the view the match is simulated in.
const fn camera_y(state: &MatchState) -> i16 {
    state.camera.camera_y.whole()
}

/// The clock reset (upstream `ResetTime`): no time played, its picture rebuilt at the start's,
/// hidden; the world's stoppage time reset by the match's era.
pub fn reset_time(state: &mut MatchState, rules: &MatchRules) {
    let clock = &mut state.clock;
    clock.game_seconds = 0;
    clock.game_time = Default::default();
    clock.seconds_switch_accumulator = 0;
    state.result.copy_time_sprite = 1;
    let time = &mut state.sprites[SpriteId::CurrentTime];
    time.image_index = CLOCK_START;
    time.visible = 0;
    stoppage::reset(state, rules.stoppage);
}

/// The result panel's sprites but the scorers' (banners, grid, names, digits, dash).
const PANEL: [SpriteId; 22] = [
    SpriteId::ResultOnHalftime,
    SpriteId::ResultAfterTheGame,
    SpriteId::GridUpperRowLeft,
    SpriteId::GridUpperRowRight,
    SpriteId::GridMiddleRowLeft,
    SpriteId::GridMiddleRowRight,
    SpriteId::GridBottomRowLeft,
    SpriteId::GridBottomRowRight,
    SpriteId::GridUpperRowExtra,
    SpriteId::GridMiddleRowExtra,
    SpriteId::GridBottomRowExtra,
    SpriteId::Team1Name,
    SpriteId::Team2Name,
    SpriteId::Team1GoalsDigit2,
    SpriteId::Team1GoalsDigit1,
    SpriteId::Team1TotalGoalsDigit2,
    SpriteId::Team1TotalGoalsDigit1,
    SpriteId::Team2GoalsDigit2,
    SpriteId::Team2GoalsDigit1,
    SpriteId::Team2TotalGoalsDigit2,
    SpriteId::Team2TotalGoalsDigit1,
    SpriteId::Dash,
];

/// A team's scorers' rows' sprites (the game's first's, the second's).
const SCORER_ROWS: [[SpriteId; ROWS]; 2] = [
    [
        SpriteId::Team1Scorer0,
        SpriteId::Team1Scorer1,
        SpriteId::Team1Scorer2,
        SpriteId::Team1Scorer3,
        SpriteId::Team1Scorer4,
        SpriteId::Team1Scorer5,
        SpriteId::Team1Scorer6,
        SpriteId::Team1Scorer7,
    ],
    [
        SpriteId::Team2Scorer0,
        SpriteId::Team2Scorer1,
        SpriteId::Team2Scorer2,
        SpriteId::Team2Scorer3,
        SpriteId::Team2Scorer4,
        SpriteId::Team2Scorer5,
        SpriteId::Team2Scorer6,
        SpriteId::Team2Scorer7,
    ],
];

/// The result panel's and its scorers' sprites hidden.
fn hide_panel(state: &mut MatchState) {
    for sprite in PANEL.into_iter().chain(SCORER_ROWS.into_iter().flatten()) {
        state.sprites[sprite].visible = 0;
    }
}

/// The result panel hidden, its names' pictures the teams', its scorers cleared (upstream
/// `ResetResultSprites`).
///
/// # Errors
///
/// As [`init_display_sprites`].
pub fn reset_result_sprites(state: &mut MatchState) -> Result<(), DisplayError> {
    let (first, second) = TEAM_NAME_PICTURES;
    state.sprites[SpriteId::Team1Name].image_index = first;
    state.sprites[SpriteId::Team2Name].image_index = second;
    hide_panel(state);
    let result = &mut state.result;
    for scorer in result
        .team1_scorers
        .iter_mut()
        .chain(&mut result.team2_scorers)
    {
        scorer.shirt_num = 0;
    }
    result.team1_scorer_sprites_widths = [0; ROWS];
    result.team2_scorer_sprites_widths = [0; ROWS];
    init_display_sprites(state)
}

/// The players' names' widths copied into the match and their ordinals numbered (upstream
/// `CopyPlayerNameLengths`): each team's 16 places, and a long bench's past them
/// (`LongBench_InitNames`).
pub fn copy_player_name_lengths(state: &mut MatchState, rules: &MatchRules) {
    let bench = &mut state.bench;
    for place in 0..GAME_PLAYERS {
        let ordinal = u8::try_from(place).expect("16 places");
        bench.pl_ordinals_table[place] = ordinal;
        bench.pl_ordinals_table[place + GAME_PLAYERS] = ordinal;
    }
    bench.pl_names_length_table_copy = rules.name_widths.game;
    if let Some(long) = &mut state.long_bench {
        for (team, widths) in rules.name_widths.long_bench.iter().enumerate() {
            for (place, &width) in widths.iter().enumerate() {
                let at = team * LONG_BENCH_PLACES + place;
                long.lb_ordinals[at] = u8::try_from(GAME_PLAYERS + place).expect("26 places");
                long.lb_name_len_copy[at] = width;
            }
        }
    }
}

/// The result shown, counted down and hidden (upstream `ShowResult`): its timer's start (half
/// time's, a break's, the game's end's) shows the panel (its banner by the state, the total
/// goals with a second leg or a shoot-out, the scorers but in a shoot-out); counted down by the
/// frame's ticks, the panel at its heights; then hidden, the statistics after a half's or the
/// game's result.
///
/// # Errors
///
/// As [`init_display_sprites`].
pub fn show_result(
    state: &mut MatchState,
    rules: &MatchRules,
    style: &dyn openswos_game_style::GameStyle,
) -> Result<(), DisplayError> {
    let timer = state.flow.result_timer.cast_signed();
    if timer == 0 {
        return Ok(());
    }
    if timer > 0 {
        let start = match timer {
            HALF_TIME_RESULT => Some(style.timers().result_halftime_length),
            BREAK_RESULT => Some(style.timers().result_break_length),
            GAME_RESULT => Some(GAME_RESULT_LENGTH),
            _ => None,
        };
        if let Some(start) = start {
            state.flow.result_timer = start.cast_unsigned();
            show_panel(state, rules)?;
        }
        let left = state
            .flow
            .result_timer
            .cast_signed()
            .wrapping_sub(state.clock.last_frame_ticks.cast_signed());
        state.flow.result_timer = left.cast_unsigned();
        if left > 0 {
            place_panel(state, rules);
            return Ok(());
        }
    }
    if matches!(
        GameState::of_word(state.flow.game_state),
        Some(GameState::ResultOnHalftime | GameState::ResultAfterTheGame)
    ) {
        state.flow.stats_timer = STATISTICS_AFTER;
    }
    state.flow.result_timer = 0;
    if state.sprites[SpriteId::Team1Name].visible == 0 {
        return Ok(());
    }
    hide_panel(state);
    init_display_sprites(state)
}

/// The panel shown: its banner, the total goals, the grid (its extra tiles when the HUD is
/// wider than two), the names, the goals' digits (the tens when there are), the dash, the rows
/// of scorers listed (none in a shoot-out).
fn show_panel(state: &mut MatchState, rules: &MatchRules) -> Result<(), DisplayError> {
    let game_state = GameState::of_word(state.flow.game_state);
    let sprites = &mut state.sprites;
    if game_state == Some(GameState::ResultOnHalftime) {
        sprites[SpriteId::ResultOnHalftime].visible = 1;
    }
    if game_state == Some(GameState::ResultAfterTheGame) {
        sprites[SpriteId::ResultAfterTheGame].visible = 1;
    }
    let shoot_out = state.penalties.dont_show_scorers != 0;
    if shoot_out || rules.second_leg.is_some() {
        let result = &state.result;
        for (goals, (ones, tens)) in [
            (
                result.team1_total_goals,
                (
                    SpriteId::Team1TotalGoalsDigit2,
                    SpriteId::Team1TotalGoalsDigit1,
                ),
            ),
            (
                result.team2_total_goals,
                (
                    SpriteId::Team2TotalGoalsDigit2,
                    SpriteId::Team2TotalGoalsDigit1,
                ),
            ),
        ] {
            sprites[ones].visible = 1;
            if goals / DIGIT_BASE != 0 {
                sprites[tens].visible = 1;
            }
        }
    }
    let hud = rules.view.draw_width.min(WIDESCREEN_WIDTH);
    let wide = hud > 2 * GRID_TILE_WIDTH;
    for sprite in [
        SpriteId::GridUpperRowLeft,
        SpriteId::GridUpperRowRight,
        SpriteId::GridMiddleRowLeft,
        SpriteId::GridMiddleRowRight,
        SpriteId::GridBottomRowLeft,
        SpriteId::GridBottomRowRight,
        SpriteId::Team1Name,
        SpriteId::Team2Name,
        SpriteId::Team1GoalsDigit2,
        SpriteId::Team2GoalsDigit2,
        SpriteId::Dash,
    ] {
        sprites[sprite].visible = 1;
    }
    for sprite in [
        SpriteId::GridUpperRowExtra,
        SpriteId::GridMiddleRowExtra,
        SpriteId::GridBottomRowExtra,
    ] {
        sprites[sprite].visible = i16::from(wide);
    }
    let p = &state.penalties;
    if p.team1_goals_digit1 != 0 {
        sprites[SpriteId::Team1GoalsDigit1].visible = 1;
    }
    if p.team2_goals_digit1 != 0 {
        sprites[SpriteId::Team2GoalsDigit1].visible = 1;
    }
    let result = &state.result;
    for (rows, widths) in SCORER_ROWS.iter().zip([
        &result.team1_scorer_sprites_widths,
        &result.team2_scorer_sprites_widths,
    ]) {
        for (&row, &width) in rows.iter().zip(widths.iter()) {
            if width == 0 || shoot_out {
                break;
            }
            sprites[row].visible = 1;
        }
    }
    init_display_sprites(state)
}

/// The panel placed at its heights while it is up: raised by the scorers' rows (two at most),
/// at the view's bottom, across it (`place_panel_across`); its digits' pictures the score's.
fn place_panel(state: &mut MatchState, rules: &MatchRules) {
    let result = &state.result;
    let rows = result
        .team1_scorer_sprites_widths
        .iter()
        .zip(&result.team2_scorer_sprites_widths)
        .take_while(|&(&one, &two)| one.wrapping_add(two) != 0)
        .count();
    let raised = i16::try_from(rows)
        .expect("8 rows")
        .wrapping_mul(-ROW_HEIGHT)
        .min(MOST_RAISED);
    let base = camera_y(state)
        .wrapping_add(rules.view.height)
        .wrapping_sub(PANEL_ABOVE_BOTTOM)
        .wrapping_add(raised);
    let names = base.wrapping_add(HUD_Z);
    let at = |state: &mut MatchState, sprite: SpriteId, y: i16, z: i16| {
        let placed = &mut state.sprites[sprite];
        placed.y = placed.y.with_whole(y);
        placed.z = placed.z.with_whole(z);
    };
    at(state, SpriteId::Team1Name, names, HUD_Z);
    at(state, SpriteId::Team2Name, names, HUD_Z);
    let mut grid = names.wrapping_add(GRID_FROM_NAMES);
    for row in GRID_ROWS {
        for sprite in row {
            at(state, sprite, grid, GRID_Z);
        }
        grid = grid.wrapping_add(GRID_ROW);
    }
    let goals = base.wrapping_add(GOALS_ROW).wrapping_add(HUD_Z);
    let p = &state.penalties;
    let digits = [
        (SpriteId::Team1GoalsDigit2, BIG_DIGITS, p.team1_goals_digit2),
        (SpriteId::Team1GoalsDigit1, BIG_DIGITS, p.team1_goals_digit1),
        (
            SpriteId::Team2GoalsDigit2,
            SECOND_DIGITS,
            p.team2_goals_digit2,
        ),
        (
            SpriteId::Team2GoalsDigit1,
            SECOND_DIGITS,
            p.team2_goals_digit1,
        ),
    ];
    for (index, (sprite, first, digit)) in digits.into_iter().enumerate() {
        let tens = index % 2 == 1;
        if tens && state.sprites[sprite].visible == 0 {
            continue;
        }
        at(state, sprite, goals, HUD_Z);
        state.sprites[sprite].image_index = first.wrapping_add(digit.cast_signed());
    }
    let totals = base.wrapping_add(TOTALS_ROW).wrapping_add(HUD_Z + TOTALS_Z);
    let result = &state.result;
    let total_digits = [
        (
            result.team1_total_goals,
            SpriteId::Team1TotalGoalsDigit2,
            SpriteId::Team1TotalGoalsDigit1,
        ),
        (
            result.team2_total_goals,
            SpriteId::Team2TotalGoalsDigit2,
            SpriteId::Team2TotalGoalsDigit1,
        ),
    ];
    for (total, ones, tens) in total_digits {
        if state.sprites[ones].visible == 0 {
            continue;
        }
        at(state, ones, totals, HUD_Z + TOTALS_Z);
        state.sprites[ones].image_index =
            SMALL_DIGITS.wrapping_add((total % DIGIT_BASE).cast_signed());
        if state.sprites[tens].visible != 0 {
            at(state, tens, totals.wrapping_sub(1), HUD_Z + TOTALS_Z - 1);
            state.sprites[tens].image_index =
                SMALL_DIGITS.wrapping_add((total / DIGIT_BASE).cast_signed());
        }
    }
    at(
        state,
        SpriteId::Dash,
        base.wrapping_add(DASH_ROW).wrapping_add(HUD_Z),
        HUD_Z,
    );
    let result = &state.result;
    let widths = [
        result.team1_scorer_sprites_widths,
        result.team2_scorer_sprites_widths,
    ];
    for (rows, widths) in SCORER_ROWS.iter().zip(widths) {
        let mut y = base.wrapping_add(SCORERS_ROW).wrapping_add(HUD_Z);
        for (&row, &width) in rows.iter().zip(widths.iter()) {
            if width == 0 {
                break;
            }
            at(state, row, y, HUD_Z);
            y = y.wrapping_add(ROW_HEIGHT);
        }
    }
    let banner = state.sprites[SpriteId::GridUpperRowLeft]
        .y
        .whole()
        .wrapping_add(BANNER_FROM_GRID);
    at(state, SpriteId::ResultOnHalftime, banner, HUD_Z);
    at(state, SpriteId::ResultAfterTheGame, banner, HUD_Z);
    place_panel_across(state, rules);
}

/// The panel's sprites' columns (upstream `ShowResult`'s): the original's 336 columns centred
/// in the view (the names, the goals, the dash, the scorers, the banners), the grid across the
/// HUD's box; the second team's tens left of its ones, the first's right, a total's 1s nudged.
fn place_panel_across(state: &mut MatchState, rules: &MatchRules) {
    let left = render_camera_x(state, rules.view);
    let wide = left.wrapping_add(rules.view.wide_margin());
    let (margin, box_width) = rules.view.hud_box();
    let hud = left.wrapping_add(margin);
    let mut at = |sprite: SpriteId, x: i16| {
        let placed = &mut state.sprites[sprite];
        placed.x = placed.x.with_whole(x);
    };
    let team1_width = rules.name_widths.team1.cast_signed();
    at(
        SpriteId::Team1Name,
        wide.wrapping_add(TEAM1_RIGHT).wrapping_sub(team1_width),
    );
    for [left_cell, right_cell, extra] in GRID_ROWS {
        at(left_cell, hud);
        at(right_cell, hud.wrapping_add(GRID_CELL));
        at(extra, hud.wrapping_add(box_width).wrapping_sub(GRID_CELL));
    }
    at(SpriteId::Team2Name, wide.wrapping_add(TEAM2_LEFT));
    let column = |state: &MatchState, sprite: SpriteId| state.sprites[sprite].x.whole();
    let visible = |state: &MatchState, sprite: SpriteId| state.sprites[sprite].visible != 0;
    let at = |state: &mut MatchState, sprite: SpriteId, x: i16| {
        let placed = &mut state.sprites[sprite];
        placed.x = placed.x.with_whole(x);
    };
    at(
        state,
        SpriteId::Team1GoalsDigit2,
        wide.wrapping_add(TEAM1_GOALS),
    );
    if visible(state, SpriteId::Team1GoalsDigit1) {
        let x = column(state, SpriteId::Team1GoalsDigit2).wrapping_sub(BIG_DIGIT_WIDTH);
        at(state, SpriteId::Team1GoalsDigit1, x);
    }
    let [team1_tens, team1_ones] = digits(state.result.team1_total_goals);
    if visible(state, SpriteId::Team1TotalGoalsDigit2) {
        let mut x = wide.wrapping_add(TEAM1_TOTAL);
        if team1_ones == 1 {
            x = x.wrapping_add(ONE_NUDGE);
        }
        at(state, SpriteId::Team1TotalGoalsDigit2, x);
        if visible(state, SpriteId::Team1TotalGoalsDigit1) {
            let mut x = x.wrapping_sub(SMALL_DIGIT_WIDTH);
            if team1_tens == 1 {
                x = x.wrapping_add(ONE_NUDGE);
            }
            at(state, SpriteId::Team1TotalGoalsDigit1, x);
        }
    }
    let goals = wide.wrapping_add(TEAM2_GOALS);
    at(state, SpriteId::Team2GoalsDigit2, goals);
    if visible(state, SpriteId::Team2GoalsDigit1) {
        at(state, SpriteId::Team2GoalsDigit1, goals);
        at(
            state,
            SpriteId::Team2GoalsDigit2,
            goals.wrapping_add(BIG_DIGIT_WIDTH),
        );
    }
    let [team2_tens, _] = digits(state.result.team2_total_goals);
    if visible(state, SpriteId::Team2TotalGoalsDigit2) {
        let total = wide.wrapping_add(TEAM2_TOTAL);
        at(state, SpriteId::Team2TotalGoalsDigit2, total);
        if visible(state, SpriteId::Team2TotalGoalsDigit1) {
            at(state, SpriteId::Team2TotalGoalsDigit1, total);
            let mut ones = total.wrapping_add(SMALL_DIGIT_WIDTH);
            if team2_tens == 1 {
                ones = ones.wrapping_sub(ONE_NUDGE);
            }
            at(state, SpriteId::Team2TotalGoalsDigit2, ones);
        }
    }
    at(state, SpriteId::Dash, wide.wrapping_add(DASH_X));
    let widths = [
        state.result.team1_scorer_sprites_widths,
        state.result.team2_scorer_sprites_widths,
    ];
    for (team, (rows, widths)) in SCORER_ROWS.iter().zip(widths).enumerate() {
        for (&row, &width) in rows.iter().zip(widths.iter()) {
            if width == 0 {
                break;
            }
            let x = if team == 0 {
                wide.wrapping_add(TEAM1_RIGHT)
                    .wrapping_sub(width.cast_signed())
            } else {
                wide.wrapping_add(TEAM2_LEFT)
            };
            at(state, row, x);
        }
    }
    at(
        state,
        SpriteId::ResultOnHalftime,
        wide.wrapping_add(BANNER_X),
    );
    at(
        state,
        SpriteId::ResultAfterTheGame,
        wide.wrapping_add(BANNER_X),
    );
}

/// A total's digits: its tens (all of them past its ones), its ones.
fn digits(total: u16) -> [u16; 2] {
    [total / DIGIT_BASE, total % DIGIT_BASE]
}

#[cfg(test)]
mod tests {
    use openswos_game_style::{Amiga50Hz, GameStyle};
    use openswos_math::Fixed;

    use super::*;
    use crate::match_engine::rules::NameWidths;

    #[test]
    fn the_clock_resets_at_the_start_s_picture() {
        let mut state = MatchState::default();
        state.clock.game_time = [0, 0, 4, 5];
        state.sprites[SpriteId::CurrentTime].visible = 1;
        reset_time(&mut state, &MatchRules::default());
        assert_eq!(state.clock.game_time, [0; 4]);
        let time = &state.sprites[SpriteId::CurrentTime];
        assert_eq!((time.image_index, time.visible), (CLOCK_START, 0));
        assert_eq!(state.result.copy_time_sprite, 1);
    }

    #[test]
    fn the_panel_is_hidden_and_its_scorers_cleared() {
        let mut state = MatchState::default();
        state.sprites[SpriteId::Dash].visible = 1;
        state.result.team1_scorers[3].shirt_num = 9;
        state.result.team2_scorer_sprites_widths[0] = 40;
        assert_eq!(reset_result_sprites(&mut state), Ok(()));
        assert_eq!(state.sprites[SpriteId::Dash].visible, 0);
        assert_eq!(state.result.team1_scorers[3].shirt_num, 0);
        assert_eq!(state.result.team2_scorer_sprites_widths[0], 0);
        assert_eq!(
            state.sprites[SpriteId::Team2Name].image_index,
            TEAM_NAME_PICTURES.1
        );
    }

    #[test]
    fn the_names_widths_are_copied_with_their_ordinals() {
        let mut state = MatchState::default();
        state.long_bench = Some(crate::match_engine::state::LongBench::default());
        let mut widths = NameWidths::default();
        widths.game[5] = 33;
        widths.long_bench[1][2] = 44;
        copy_player_name_lengths(
            &mut state,
            &MatchRules {
                name_widths: widths,
                ..MatchRules::default()
            },
        );
        assert_eq!(state.bench.pl_names_length_table_copy[5], 33);
        assert_eq!(
            state.bench.pl_ordinals_table[21], 5,
            "the second team's sixth"
        );
        let long = state.long_bench.as_ref().expect("a long bench");
        assert_eq!((long.lb_ordinals[12], long.lb_name_len_copy[12]), (18, 44));
    }

    #[test]
    fn the_result_shows_counts_down_and_hides() {
        let mut state = MatchState::default();
        state.flow.result_timer = HALF_TIME_RESULT.cast_unsigned();
        state.flow.game_state = u16::from(u8::from(GameState::ResultOnHalftime));
        state.clock.last_frame_ticks = 1;
        state.camera.camera_y = Fixed::from_parts(100, 0);
        state.result.team1_scorer_sprites_widths[0] = 30;
        let rules = MatchRules::default();
        assert_eq!(show_result(&mut state, &rules, &Amiga50Hz), Ok(()));
        let length = Amiga50Hz.timers().result_halftime_length;
        assert_eq!(state.flow.result_timer, (length - 1).cast_unsigned());
        assert_eq!(state.sprites[SpriteId::ResultOnHalftime].visible, 1);
        assert_eq!(state.sprites[SpriteId::Team1Scorer0].visible, 1);
        let base = 100 + rules.view.height - PANEL_ABOVE_BOTTOM + MOST_RAISED;
        assert_eq!(state.sprites[SpriteId::Team1Name].y.whole(), base + HUD_Z);
        state.flow.result_timer = 1;
        assert_eq!(show_result(&mut state, &rules, &Amiga50Hz), Ok(()));
        assert_eq!(state.flow.result_timer, 0);
        assert_eq!(state.flow.stats_timer, STATISTICS_AFTER);
        assert_eq!(state.sprites[SpriteId::Team1Name].visible, 0, "hidden");
    }
}
