//! A goal scored (upstream src/goal_scored.c): the score counted (a shoot-out's apart), the
//! scorer's game record and the own goals, and the scorer listed on the result's rows with his
//! goals' minutes. Whether a row holds a scorer's next minute is measured in the small font
//! (`rules::ScorerFont`, the view's metrics); drawing the rows is the view's
//! (`HWSprite_LoadFromSpriteGraphics`, `Text2Sprite`'s glyphs), as are the mods' events.

use openswos_common::{BugFixes, ByteWriter};
use openswos_hil_resource::{
    PLAYER_GAME_LEN, TEAM_GAME_LEN, TEAM_GAME_PLAYERS, TeamGame, WordOrder,
};
use thiserror::Error;

use super::portable::{Pointer, TeamSide};
use super::records::GoalInfo;
use super::rules::{MatchRules, ScorerFont};
use super::sprites::SpriteId;
use super::state::MatchState;
use super::stoppage::goal_minute;

/// The most goals a team's score counts.
const MOST_GOALS: u16 = 99;

/// A score's digit's base.
pub(crate) const DIGIT_BASE: u16 = 10;

/// The game's second team, as a goal's scoring team names it (else the first).
pub(crate) const SECOND_TEAM: i16 = 2;

/// The game's first team, as a goal's scoring team names it.
pub(crate) const FIRST_TEAM: i16 = 1;

/// A goal's type: a goal (`GT_NORMAL`).
const NORMAL_GOAL: i16 = 0;

/// A penalty (`GT_PENALTY`).
const PENALTY_GOAL: i16 = 1;

/// An own goal (`GT_OWN_GOAL`).
const OWN_GOAL: i16 = 2;

/// An own goal's scorer's key: his shirt number this much more.
const OWN_GOAL_KEY: i16 = 100;

/// A team's scorers' slots and rows.
pub(crate) const ROWS: usize = 8;

/// The most goals a scorer's slot holds.
const MOST_SCORER_GOALS: i16 = 10;

/// The space between a scorer's name and his goals' minutes, in pixels.
const NAME_GAP: u16 = 5;

/// The byte offset of a game record's players (42): its last bytes.
const PLAYERS_OFFSET: usize = TEAM_GAME_LEN - TEAM_GAME_PLAYERS * PLAYER_GAME_LEN;

/// The byte offset of a player's short name in his record (upstream `_ingameTeamPlayerOffsets`'
/// places plus 54, the first player's name).
const SHORT_NAME_IN_PLAYER: usize = 12;

/// An initial before the surname ("X. "), skipped: its dot and its space.
const INITIAL: [u8; 2] = *b". ";

/// A digit's character from its value.
const DIGIT_ZERO: u8 = b'0';

/// A minute's added time's mark ("45+2").
const ADDED_MARK: u8 = b'+';

/// The added minutes a goal's time names (`time[0]`), else none.
const ADDED_MINUTES: std::ops::RangeInclusive<u8> = 1..=9;

/// A goal's time's characters: its added minute, then its three digits.
const TIME_CHARS: usize = 4;

/// The rows a scorer steals from below are shifted from this one down (`scorerSprites + 6`).
const SHIFT_FROM: usize = 6;

/// A goal's text after its time: the last one's and the others', by its type (normal, penalty,
/// own goal: upstream `firstGoalScoredTable`, `alreadyScoredTable`), each own goal marked.
const AFTER_TIME: [[&[u8]; 3]; 2] = [[b"", b"(PEN)", b"(OG)"], [b",", b"(PEN),", b"(OG),"]];

/// The original's: an own goal not the scorer's last has no "(OG)" ([`BugFixes::OWN_GOAL_MARK`]).
const ORIGINAL_AFTER_TIME: [[&[u8]; 3]; 2] = [AFTER_TIME[0], [b",", b"(PEN),", b","]];

/// Why a goal cannot be counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GoalError {
    /// The scorer points nowhere (upstream reads through it).
    #[error("the scorer points nowhere")]
    NoScorer,
    /// The scorer's ordinal is no place of his record's (upstream reads past it).
    #[error("ordinal {0} is no place of a game record's 16")]
    PastRecord(i16),
    /// A scorer's goals are past his slot's 10 (upstream reads past them).
    #[error("{0} goals are past a scorer's slot")]
    PastGoals(i16),
    /// A goal's type is none of the three (upstream reads past its texts).
    #[error("goal type {0} is none of the three")]
    UnknownGoalType(i16),
    /// A name's character is before the font's (upstream reads before its table).
    #[error("character {0} is before the font's")]
    BeforeFont(u8),
    /// The scorer's name runs past his record unterminated.
    #[error("the scorer's name runs past his record")]
    Unterminated,
    /// The scorer's name does not fit his row (upstream reads an unset width).
    #[error("the scorer's name does not fit his row")]
    NameTooWide,
}

/// `text`'s width in `font` from `x` (upstream `GetTextWidth` plus the start), none when it does
/// not fit a row (`Text2Sprite`'s answer 1).
///
/// # Errors
///
/// [`GoalError::BeforeFont`] when a character is before the font's.
fn fits(font: &ScorerFont, x: u16, text: &[u8]) -> Result<Option<u16>, GoalError> {
    let mut width = x;
    for &ch in text {
        let glyph = match ch {
            b' ' | b'_' => font.space_width,
            _ => {
                let index = ch.checked_sub(b' ').ok_or(GoalError::BeforeFont(ch))?;
                font.glyph_widths[usize::from(index)].wrapping_add(font.char_spacing)
            }
        };
        width = width.wrapping_add(glyph);
    }
    Ok((width <= font.row_width).then_some(width))
}

/// The C string of `bytes`: up to its first NUL.
fn c_string(bytes: &[u8]) -> &[u8] {
    bytes
        .iter()
        .position(|&byte| byte == 0)
        .map_or(bytes, |end| &bytes[..end])
}

/// Goal `goal`'s text on its scorer's row, his last or not: its minute without its leading
/// zeros, its added minute ("45+2"), its type's mark; up to a NUL its time holds.
///
/// # Errors
///
/// [`GoalError::UnknownGoalType`] when its type is none of the three.
fn goal_text(goal: &GoalInfo, last: bool, fixes: BugFixes) -> Result<Vec<u8>, GoalError> {
    let texts = if fixes.contains(BugFixes::OWN_GOAL_MARK) {
        &AFTER_TIME
    } else {
        &ORIGINAL_AFTER_TIME
    };
    let after = usize::try_from(goal.goal_type)
        .ok()
        .and_then(|kind| texts[usize::from(!last)].get(kind))
        .ok_or(GoalError::UnknownGoalType(goal.goal_type))?;
    let template: Vec<u8> = goal.time.iter().chain(*after).copied().collect();
    let mut start = 1;
    if template[start] == DIGIT_ZERO {
        start += 1;
        if template[start] == DIGIT_ZERO {
            start += 1;
        }
    }
    let [added, ..] = goal.time;
    if !ADDED_MINUTES.contains(&added) {
        return Ok(c_string(&template[start..]).to_vec());
    }
    let marked: Vec<u8> = template[start..TIME_CHARS]
        .iter()
        .copied()
        .chain([ADDED_MARK, DIGIT_ZERO.wrapping_add(added)])
        .chain(c_string(&template[TIME_CHARS..]).iter().copied())
        .collect();
    Ok(c_string(&marked).to_vec())
}

/// The other side.
const fn other(side: TeamSide) -> TeamSide {
    match side {
        TeamSide::Top => TeamSide::Bottom,
        TeamSide::Bottom => TeamSide::Top,
    }
}

/// The game's first team's scorers' rows' sprites (`_team1ScorerSprite`).
const TEAM1_ROWS: [SpriteId; ROWS] = [
    SpriteId::Team1Scorer0,
    SpriteId::Team1Scorer1,
    SpriteId::Team1Scorer2,
    SpriteId::Team1Scorer3,
    SpriteId::Team1Scorer4,
    SpriteId::Team1Scorer5,
    SpriteId::Team1Scorer6,
    SpriteId::Team1Scorer7,
];

/// The second's (`_team2ScorerSprite`).
const TEAM2_ROWS: [SpriteId; ROWS] = [
    SpriteId::Team2Scorer0,
    SpriteId::Team2Scorer1,
    SpriteId::Team2Scorer2,
    SpriteId::Team2Scorer3,
    SpriteId::Team2Scorer4,
    SpriteId::Team2Scorer5,
    SpriteId::Team2Scorer6,
    SpriteId::Team2Scorer7,
];

/// The score counted for the game's second team (`second`) or first: its digits, its stats'
/// goals, and its goals or a shoot-out's; none once it has 99. Whether it was counted.
fn count(state: &mut MatchState, second: bool) -> bool {
    let shoot_out = state.penalties.playing_penalties != 0;
    let (result, penalties, flow) = (&mut state.result, &mut state.penalties, &mut state.flow);
    let (total, shoot_out_goals, stats, tens, ones) = if second {
        (
            &mut result.team2_total_goals,
            &mut penalties.team2_penalty_goals,
            &mut flow.stats_team2_goals,
            &mut penalties.team2_goals_digit1,
            &mut penalties.team2_goals_digit2,
        )
    } else {
        (
            &mut result.team1_total_goals,
            &mut penalties.team1_penalty_goals,
            &mut flow.stats_team1_goals,
            &mut penalties.team1_goals_digit1,
            &mut penalties.team1_goals_digit2,
        )
    };
    if *total == MOST_GOALS {
        return false;
    }
    if shoot_out {
        *shoot_out_goals = shoot_out_goals.wrapping_add(1);
    } else {
        *total = total.wrapping_add(1);
    }
    *stats = stats.wrapping_add(1);
    *ones = ones.wrapping_add(1);
    if *ones == DIGIT_BASE {
        *tens = tens.wrapping_add(1);
        *ones = 0;
    }
    true
}

/// The short name of `record`'s player at `place`, its initial ("X. ") skipped: its bytes up to
/// its NUL, which may lie past the name in the record.
///
/// # Errors
///
/// [`GoalError::Unterminated`] when no NUL follows within the record.
fn short_name(record: &TeamGame, place: usize) -> Result<Vec<u8>, GoalError> {
    let mut writer = ByteWriter::new();
    record.write(&mut writer, WordOrder::Big);
    let bytes = writer.into_bytes();
    let mut name = &bytes[PLAYERS_OFFSET + place * PLAYER_GAME_LEN + SHORT_NAME_IN_PLAYER..];
    if let [first, dot, space, rest @ ..] = name
        && *first != 0
        && [*dot, *space] == INITIAL
    {
        name = rest;
    }
    let end = name
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(GoalError::Unterminated)?;
    Ok(name[..end].to_vec())
}

/// A goal scored by the game's `team` (1 its first, else its second) through `scorer` (upstream
/// `GoalScored`): the goal's flags, its scorer and team; the score counted (none past 99, a
/// shoot-out's only its own); his record's goals or the other's own goals; his slot of the
/// team's 8 found or taken by his shirt number (an own goal's 100 more), the goal's type and
/// minute recorded (none past 10); his rows measured in the small font: his name, then his
/// goals' minutes, each taking the next row when it does not fit, rows stolen from the scorers
/// below past his own. Faithful to the original: a row that overflows keeps the width of the
/// last text that fitted it.
///
/// # Errors
///
/// [`GoalError`] when the scorer points nowhere, his ordinal is no place of his record, his
/// goals are past his slot, a goal's type is unknown, his name runs past his record or does
/// not fit his row, or a character is before the font's.
pub fn goal_scored(
    state: &mut MatchState,
    rules: &MatchRules,
    team: i16,
    scorer: Pointer<SpriteId>,
) -> Result<(), GoalError> {
    let Pointer::To(scorer) = scorer else {
        return Err(GoalError::NoScorer);
    };
    state.flow.goal_scored = 1;
    state.flow.run_slower = 1;
    let ball = &mut state.ball;
    ball.last_team_scored_number = team.cast_unsigned();
    ball.last_player_scored = Pointer::To(scorer);
    ball.current_scorer = Pointer::To(scorer);
    let sprite = &state.sprites[scorer];
    let (number, ordinal) = (sprite.team_number, sprite.player_ordinal);
    let in_game = if number == FIRST_TEAM {
        TeamSide::Top
    } else {
        TeamSide::Bottom
    };
    state.ball.last_team_scored = Pointer::To(
        if state.teams.top_team_data.in_game_team == Pointer::To(in_game) {
            TeamSide::Top
        } else {
            TeamSide::Bottom
        },
    );
    if !count(state, team == SECOND_TEAM) || state.penalties.playing_penalties != 0 {
        return Ok(());
    }
    let kind = if state.bench.penalty != 0 {
        PENALTY_GOAL
    } else if number == team {
        NORMAL_GOAL
    } else {
        OWN_GOAL
    };
    let own = kind == OWN_GOAL;
    let scorers_side = if (team == FIRST_TEAM) == own {
        TeamSide::Bottom
    } else {
        TeamSide::Top
    };
    if own {
        let theirs = state.teams.in_game_mut(other(scorers_side));
        theirs.num_own_goals = theirs.num_own_goals.wrapping_add(1);
        state.ball.last_player_scored = Pointer::Null;
    }
    let place = ordinal
        .checked_sub(1)
        .and_then(|place| usize::try_from(place).ok())
        .filter(|&place| place < TEAM_GAME_PLAYERS)
        .ok_or(GoalError::PastRecord(ordinal))?;
    let player = &mut state.teams.in_game_mut(scorers_side).players[place];
    if !own {
        player.goals_scored = player.goals_scored.wrapping_add(1);
    }
    let mut key = i16::from(player.shirt_number);
    if own {
        key = key.wrapping_add(OWN_GOAL_KEY);
    }
    let [_, digits @ ..] = state.clock.game_time;
    let [ones, tens, hundreds] = digits.map(|digit| digit.wrapping_add(DIGIT_ZERO));
    let goal = GoalInfo {
        goal_type: kind,
        time: [goal_minute(state), ones, tens, hundreds],
    };
    let listed = Listed {
        first: team == FIRST_TEAM,
        key,
        goal,
        record: scorers_side,
        place,
    };
    list_scorer(state, rules, &listed)
}

/// A scorer to list: his team (the game's first or second), his key, his goal, his record and
/// place in it.
struct Listed {
    first: bool,
    key: i16,
    goal: GoalInfo,
    record: TeamSide,
    place: usize,
}

/// Scorer `listed` found or given a slot of his team's, his goal recorded, his rows measured.
fn list_scorer(
    state: &mut MatchState,
    rules: &MatchRules,
    listed: &Listed,
) -> Result<(), GoalError> {
    let font = &rules.scorer_font;
    let (slots, rows) = if listed.first {
        (&mut state.result.team1_scorers, TEAM1_ROWS)
    } else {
        (&mut state.result.team2_scorers, TEAM2_ROWS)
    };
    let mut row: u16 = 0;
    let mut found = None;
    for (index, slot) in slots.iter_mut().enumerate() {
        if slot.shirt_num == 0 {
            slot.num_goals = 0;
            slot.num_sprites_taken = 1;
            found = Some(index);
            break;
        }
        if slot.shirt_num == listed.key {
            found = Some(index);
            break;
        }
        row = row.wrapping_add(slot.num_sprites_taken.cast_unsigned());
        if usize::from(row) >= ROWS {
            return Ok(());
        }
    }
    let Some(index) = found else {
        return Ok(());
    };
    let slot = &mut slots[index];
    let mut spare = slot.num_sprites_taken.wrapping_sub(1);
    slot.shirt_num = listed.key;
    let goals = slot.num_goals;
    if goals == MOST_SCORER_GOALS {
        return Ok(());
    }
    let recorded = usize::try_from(goals)
        .ok()
        .and_then(|goal| slot.goals.get_mut(goal))
        .ok_or(GoalError::PastGoals(goals))?;
    *recorded = listed.goal;
    slot.num_goals = goals + 1;
    let total = usize::try_from(slot.num_goals).expect("1 to 10 goals");
    let goals = slot.goals;
    let name = short_name(state.teams.in_game_mut(listed.record), listed.place)?;
    let Some(name_width) = fits(font, 0, &name)? else {
        return Err(GoalError::NameTooWide);
    };
    let (slots, widths, sprites) = if listed.first {
        (
            &mut state.result.team1_scorers,
            &mut state.result.team1_scorer_sprites_widths,
            &mut state.sprites,
        )
    } else {
        (
            &mut state.result.team2_scorers,
            &mut state.result.team2_scorer_sprites_widths,
            &mut state.sprites,
        )
    };
    let mut row = usize::from(row);
    let mut fitted = name_width;
    let mut x = name_width.wrapping_add(NAME_GAP);
    let mut goal = 0;
    loop {
        let text = goal_text(&goals[goal], goal + 1 == total, rules.fixes)?;
        if let Some(width) = fits(font, x, &text)? {
            fitted = width;
            x = width;
            goal += 1;
            if goal == total {
                widths[row] = x;
                return Ok(());
            }
            continue;
        }
        widths[row] = fitted;
        row += 1;
        if row >= ROWS {
            return Ok(());
        }
        spare = spare.wrapping_sub(1);
        if spare < 0 {
            let slot = &mut slots[index];
            slot.num_sprites_taken = slot.num_sprites_taken.wrapping_add(1);
            let last = sprites[rows[ROWS - 1]].image_index;
            for shifted in (row..=SHIFT_FROM).rev() {
                sprites[rows[shifted + 1]].image_index = sprites[rows[shifted]].image_index;
                widths[shifted + 1] = widths[shifted];
            }
            sprites[rows[row]].image_index = last;
        }
        x = 0;
    }
}

#[cfg(test)]
mod tests {
    use openswos_common::FixedName;
    use openswos_hil_resource::SHORT_NAME_LEN;

    use super::*;
    use crate::records::{SCORER_GOALS, ScorerInfo};
    use crate::rules::FONT_CHARS;

    /// A font of glyphs 4 wide, 1 apart, spaces 3, rows `row` wide.
    fn font(row: u16) -> ScorerFont {
        ScorerFont {
            glyph_widths: [4; FONT_CHARS],
            char_spacing: 1,
            space_width: 3,
            row_width: row,
        }
    }

    /// `name` as a short name.
    fn named(name: &[u8]) -> FixedName<SHORT_NAME_LEN> {
        let mut bytes = [0; SHORT_NAME_LEN];
        bytes[..name.len()].copy_from_slice(name);
        FixedName::from_bytes(bytes)
    }

    /// A goal at minute `digits` of type `kind`, `added` minutes added.
    fn goal(kind: i16, added: u8, digits: &[u8; 3]) -> GoalInfo {
        GoalInfo {
            goal_type: kind,
            time: [added, digits[0], digits[1], digits[2]],
        }
    }

    /// A state with the game's first team's records the top's, its 9th player `name` with shirt
    /// 9 the scorer.
    fn scoring(name: &[u8]) -> MatchState {
        let mut state = MatchState::default();
        state.teams.top_team_data.in_game_team = Pointer::To(TeamSide::Top);
        let player = &mut state.teams.top_team_in_game.players[8];
        player.short_name = named(name);
        player.shirt_number = 9;
        let scorer = &mut state.sprites[SpriteId::Team1Player9];
        scorer.team_number = 1;
        scorer.player_ordinal = 9;
        state.clock.game_time = [0, 0, 4, 5];
        state
    }

    #[test]
    fn a_text_fits_a_row_from_its_start() {
        assert_eq!(fits(&font(20), 0, b"AB C"), Ok(Some(18)));
        assert_eq!(fits(&font(20), 3, b"AB C"), Ok(None));
        assert_eq!(fits(&font(20), 0, b"A_"), Ok(Some(8)));
        assert_eq!(
            fits(&font(20), 0, b"\x1F"),
            Err(GoalError::BeforeFont(0x1F))
        );
    }

    #[test]
    fn a_goal_s_text_drops_leading_zeros_and_marks_its_type() {
        let text =
            |goal: &GoalInfo, last| goal_text(goal, last, BugFixes::default()).expect("a type");
        assert_eq!(text(&goal(NORMAL_GOAL, 0, b"045"), true), b"45");
        assert_eq!(text(&goal(NORMAL_GOAL, 0, b"045"), false), b"45,");
        assert_eq!(text(&goal(PENALTY_GOAL, 0, b"005"), true), b"5(PEN)");
        assert_eq!(text(&goal(OWN_GOAL, 0, b"090"), true), b"90(OG)");
        assert_eq!(text(&goal(OWN_GOAL, 0, b"090"), false), b"90(OG),");
        assert_eq!(
            goal_text(
                &goal(OWN_GOAL, 0, b"090"),
                false,
                BugFixes::all() - BugFixes::OWN_GOAL_MARK
            ),
            Ok(b"90,".to_vec()),
            "the original marks the last alone"
        );
        assert_eq!(text(&goal(NORMAL_GOAL, 0, b"000"), true), b"0");
        assert_eq!(text(&goal(PENALTY_GOAL, 2, b"045"), false), b"45+2(PEN),");
        assert_eq!(
            text(&goal(NORMAL_GOAL, 0, b"0\x005"), true),
            b"",
            "up to a NUL"
        );
        assert_eq!(
            text(&goal(NORMAL_GOAL, 2, b"0\x005"), true),
            b"",
            "added, up to a NUL"
        );
        assert_eq!(
            goal_text(&goal(3, 0, b"045"), true, BugFixes::default()),
            Err(GoalError::UnknownGoalType(3))
        );
    }

    #[test]
    fn a_goal_is_counted_and_its_scorer_listed() {
        let mut state = scoring(b"J. SMITH");
        let rules = MatchRules {
            scorer_font: font(100),
            ..MatchRules::default()
        };
        let scorer = Pointer::To(SpriteId::Team1Player9);
        assert_eq!(goal_scored(&mut state, &rules, FIRST_TEAM, scorer), Ok(()));
        assert_eq!(
            (state.result.team1_total_goals, state.flow.stats_team1_goals),
            (1, 1)
        );
        assert_eq!(state.ball.last_team_scored, Pointer::To(TeamSide::Top));
        assert_eq!(state.teams.top_team_in_game.players[8].goals_scored, 1);
        let slot = &state.result.team1_scorers[0];
        assert_eq!(
            (slot.shirt_num, slot.num_goals, slot.num_sprites_taken),
            (9, 1, 1)
        );
        assert_eq!(slot.goals[0], goal(NORMAL_GOAL, 0, b"045"));
        // "SMITH" (25) and its gap (5), then "45" (10).
        assert_eq!(state.result.team1_scorer_sprites_widths[0], 40);
    }

    #[test]
    fn an_own_goal_is_the_other_team_s() {
        let mut state = scoring(b"SMITH");
        let scorer = Pointer::To(SpriteId::Team1Player9);
        assert_eq!(
            goal_scored(&mut state, &MatchRules::default(), SECOND_TEAM, scorer),
            Ok(())
        );
        assert_eq!(state.result.team2_total_goals, 1);
        assert_eq!(state.teams.bottom_team_in_game.num_own_goals, 1);
        assert_eq!(state.ball.last_player_scored, Pointer::Null);
        assert_eq!(state.teams.top_team_in_game.players[8].goals_scored, 0);
        assert_eq!(state.result.team2_scorers[0].shirt_num, 9 + OWN_GOAL_KEY);
    }

    #[test]
    fn no_more_than_99_goals_and_a_shoot_out_s_apart() {
        let mut state = scoring(b"SMITH");
        state.result.team1_total_goals = MOST_GOALS;
        let scorer = Pointer::To(SpriteId::Team1Player9);
        assert_eq!(
            goal_scored(&mut state, &MatchRules::default(), 1, scorer),
            Ok(())
        );
        assert_eq!(state.flow.stats_team1_goals, 0);
        let mut state = scoring(b"SMITH");
        state.penalties.playing_penalties = 1;
        state.penalties.team1_goals_digit2 = DIGIT_BASE - 1;
        assert_eq!(
            goal_scored(&mut state, &MatchRules::default(), 1, scorer),
            Ok(())
        );
        let p = &state.penalties;
        assert_eq!(
            (
                p.team1_penalty_goals,
                p.team1_goals_digit1,
                p.team1_goals_digit2
            ),
            (1, 1, 0)
        );
        assert_eq!(state.result.team1_scorers[0].shirt_num, 0, "not listed");
        assert_eq!(
            goal_scored(&mut state, &MatchRules::default(), 1, Pointer::Null),
            Err(GoalError::NoScorer)
        );
    }

    #[test]
    fn a_minute_that_does_not_fit_takes_the_next_row() {
        let mut state = scoring(b"SMITH");
        state.result.team1_scorers[0] = ScorerInfo {
            shirt_num: 9,
            num_sprites_taken: 1,
            num_goals: 1,
            goals: [goal(NORMAL_GOAL, 0, b"010"); SCORER_GOALS],
        };
        state.result.team1_scorers[1].shirt_num = 4;
        state.sprites[SpriteId::Team1Scorer1].image_index = 11;
        state.sprites[SpriteId::Team1Scorer7].image_index = 17;
        state.result.team1_scorer_sprites_widths[1] = 6;
        let rules = MatchRules {
            scorer_font: font(40),
            ..MatchRules::default()
        };
        let scorer = Pointer::To(SpriteId::Team1Player9);
        assert_eq!(goal_scored(&mut state, &rules, 1, scorer), Ok(()));
        // "SMITH" (25) + 5, "10," (15) overflows: the row keeps 25, a row stolen below.
        let widths = state.result.team1_scorer_sprites_widths;
        assert_eq!((widths[0], widths[1], widths[2]), (25, 25, 6));
        assert_eq!(state.result.team1_scorers[0].num_sprites_taken, 2);
        assert_eq!(state.sprites[SpriteId::Team1Scorer1].image_index, 17);
        assert_eq!(state.sprites[SpriteId::Team1Scorer2].image_index, 11);
    }

    #[test]
    fn the_record_s_last_place_scores() {
        let mut state = scoring(b"SMITH");
        state.teams.top_team_in_game.players[15].short_name = named(b"JONES");
        state.sprites[SpriteId::Team1Player9].player_ordinal = 16;
        let scorer = Pointer::To(SpriteId::Team1Player9);
        assert_eq!(
            goal_scored(&mut state, &MatchRules::default(), 1, scorer),
            Ok(())
        );
        assert_eq!(state.teams.top_team_in_game.players[15].goals_scored, 1);
    }

    #[test]
    fn a_name_too_wide_for_its_row_is_refused() {
        let mut state = scoring(b"SMITH");
        let rules = MatchRules {
            scorer_font: font(10),
            ..MatchRules::default()
        };
        let scorer = Pointer::To(SpriteId::Team1Player9);
        assert_eq!(
            goal_scored(&mut state, &rules, 1, scorer),
            Err(GoalError::NameTooWide)
        );
        state.sprites[SpriteId::Team1Player9].player_ordinal = 17;
        assert_eq!(
            goal_scored(&mut state, &rules, 1, scorer),
            Err(GoalError::PastRecord(17))
        );
    }

    #[test]
    fn each_own_goal_s_mark_widens_its_row() {
        // The width of the row of a scorer of two own goals under `fixes`.
        let width = |fixes: BugFixes| {
            let mut state = scoring(b"SMITH");
            let rules = MatchRules {
                scorer_font: font(200),
                fixes,
                ..MatchRules::default()
            };
            for _ in 0..2 {
                assert_eq!(
                    goal_scored(
                        &mut state,
                        &rules,
                        SECOND_TEAM,
                        Pointer::To(SpriteId::Team1Player9)
                    ),
                    Ok(())
                );
            }
            state.result.team2_scorer_sprites_widths[0]
        };
        // "SMITH" (25) and its gap (5), "45," (15) and "45(OG)" (30).
        assert_eq!(width(BugFixes::empty()), 75);
        // "(OG)" (20) on the first too.
        assert_eq!(width(BugFixes::default()), 95);
    }
}
