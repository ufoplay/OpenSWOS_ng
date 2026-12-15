//! The players' form (upstream src/match_sim.c `ApplyTeamTactics`, `AdjustPlayerSkills`,
//! `ScaleSkill`, `GetPlayerPricePercentageChange`; src/teams.c `GetPlayerRandomNum`): each of a
//! team's eleven's skills for the match, from his record's by his price for his place against
//! his file price, the team's controls, the away side's handicap, its standing and a draw seeded
//! by the player and the game, scaled by the team's appearance; a goalkeeper's own skill by his
//! price and the controls. Rolled at the match's set-up and again when the bench changes the
//! team (a substitution, a swap, a formation).
//!
//! The draws come from a generator seeded for each player (`Randomize2`) between a save and a
//! restore of the second one: the state's second generator is left as it was.

use thiserror::Error;

use openswos_common::BugFixes;
use openswos_math::{PERCENT, low_word};
use openswos_rng::{Generator, random_byte, scaled, scaled_word};
use openswos_team_resource::{POSITION_SHIFT, TeamControls};

use super::player_positioning::TacticsTable;
use super::portable::TeamSide;
use super::portable::{Pointer, TacticsByte};
use super::rules::MatchRules;
use super::state::MatchState;
use openswos_hil_resource::DosPlayerGame;
use openswos_sim::{Day, MatchTeam, SimError, player_price_and_sum};

/// The byte of a tactics record its players' cells start at (`_plPositions`, `+ 9`: after its
/// name).
pub(super) const CELLS_BYTE: u16 = 9;

/// The players whose form is rolled: the eleven.
const ON_PITCH: usize = 11;

/// The goalkeeper's place.
const GOALKEEPER: usize = 0;

/// A computer team's factor: its players as their file says.
const COMPUTER_FACTOR: i16 = 100;

/// The away side's handicap (percent).
const AWAY_HANDICAP: i16 = 12;

/// The factor's random move's span: from -12 to +11 (`Rand2 * 24 >> 8`).
const MOVE_SPAN: u16 = 24;

/// See [`MOVE_SPAN`]: its lowest.
const MOVE_LOW: i16 = 12;

/// The factor's clamp in a skill's scaling (percent).
const FACTOR_RANGE: std::ops::RangeInclusive<i16> = 75..=125;

/// The skills' nibbles in their record's four bytes (`0x07777777`: the passing byte's high nibble
/// unused).
const SKILL_NIBBLES: u32 = 0x0777_7777;

/// A nibble's bits.
const NIBBLE_BITS: u32 = 4;

/// A nibble's mask.
const NIBBLE: u32 = 0xF;

/// The outfield skills: passing, shooting, heading, tackling, ball control, speed, finishing.
const SKILLS: usize = 7;

/// A skill's best.
const BEST_SKILL: u16 = 7;

/// The bits of a record's position and face the player's draw keeps (`0xFB`).
const DRAW_FACE_MASK: u8 = 0xFB;

/// The name's byte the player's draw reads besides the first.
const DRAW_NAME_BYTE: usize = 10;

/// A goalkeeper's skill from his price: (price + 3) / 7.
const KEEPER_PRICE_ROUND: i16 = 3;

/// See [`KEEPER_PRICE_ROUND`].
const KEEPER_PRICE_STEP: u32 = 7;

/// The game's draw's bit for each side's goalkeeper: the top's, the bottom's.
const KEEPER_DRAW_BITS: (u16, u16) = (0b01, 0b10);

/// A goalkeeper's skill's lift against a player and his coach (`+= TEAM_COMPUTER`).
const KEEPER_LIFT: i16 = 1;

/// A goalkeeper's skill's range when it is clamped.
const KEEPER_RANGE: std::ops::RangeInclusive<i16> = 0..=7;

/// One of the game's two teams, as its form is rolled from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameTeam {
    /// Its record, its players' records with it (`_gameTeam1`, `_gameTeam2`; `GetPlayer`'s).
    pub record: MatchTeam,
    /// How its standing moves its strength in its competition, percent (upstream
    /// `CalcTeamPriceRankPercentOffset`, [`openswos_sim::price_rank`]: its league's prices, fixed
    /// for the match).
    pub price_rank: i16,
    /// Its players' appearance, percent (`_team1AppPercent`, `_team2AppPercent`).
    pub appearance: u16,
}

/// What the form is rolled from, fixed for the match: the match's set-up's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormRoll {
    /// The game's teams: its first (the top's form), its second.
    pub teams: [GameTeam; 2],
    /// The game's draw at its set-up (`_gameRandValue`).
    pub game_draw: u16,
    /// A friendly (`_isGameFriendly`): no team's standing counts.
    pub friendly: bool,
    /// The pitch drawn at random (`_plgD0Param`): no away handicap.
    pub random_pitch: bool,
    /// The day each player's draw is seeded by (its season and seed; its phase is not read).
    pub day: Day,
    /// The session's seed (`_randomSeed`, `Randomize2`'s).
    pub random_seed: u16,
}

/// Why the form cannot be rolled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FormError {
    /// A player's record index is past his team's records (upstream reads past them).
    #[error("player record {0} is past the team's")]
    RecordPastTeam(i8),
    /// A player's price cannot be reckoned.
    #[error("a player's price: {0}")]
    Price(SimError),
}

/// `team`'s eleven's form rolled (upstream `ApplyTeamTactics`): each player's draws seeded by
/// his record and the game's draw, his skills set.
///
/// # Errors
///
/// [`FormError`] when a player's record is past his team's or his price cannot be reckoned
/// (the players before him rolled).
pub fn apply_team_tactics(
    state: &mut MatchState,
    (rules, tactics): (&MatchRules, &TacticsTable),
    form: &FormRoll,
    team: TeamSide,
) -> Result<(), FormError> {
    let (own, other, chosen) = match team {
        TeamSide::Top => (&form.teams[0], &form.teams[1], state.teams.pl1_tactics),
        TeamSide::Bottom => (&form.teams[1], &form.teams[0], state.teams.pl2_tactics),
    };
    // Faithful to the original: the team's record plays the tactics its side chose (a word's
    // low byte), its own put back after.
    let mut record = own.record.clone();
    record.set_tactics(chosen.to_le_bytes()[0]);
    for place in 0..ON_PITCH {
        let player = &state.teams.in_game(team).players[place];
        let slot = usize::try_from(player.player_index)
            .ok()
            .filter(|&slot| slot < record.records())
            .ok_or(FormError::RecordPastTeam(player.player_index))?;
        let seed = player_draw(&record, slot, form.day) ^ form.game_draw;
        let [high, low] = (seed ^ form.random_seed).to_be_bytes();
        let mut draws = Draws {
            generator: Generator::new(high, low),
            fixed: rules.fixed_random,
        };
        let rolled = roll(
            (own, other, &record),
            (slot, place, team),
            (form, tactics, seed, rules.fixes),
            &mut draws,
        )?;
        let player = &mut state.teams.in_game_mut(team).players[place];
        set_skills(player, rolled);
        // Faithful to the original: a price leaves its sum and the tactics it read in the state.
        if let (_, _, Some(sum)) = rolled {
            state.ai.total_skills_factor_sum = sum;
            state.bench.pl_positions = Pointer::To(TacticsByte {
                tactics: record.tactics(),
                byte: CELLS_BYTE,
            });
        }
    }
    Ok(())
}

/// The draws of a player's roll: his own generator, or a recording's fixed value.
struct Draws {
    /// The generator seeded for him.
    generator: Generator,
    /// A recording's fixed value.
    fixed: Option<u8>,
}

impl Draws {
    /// The next draw (upstream `Rand2`).
    fn next(&mut self) -> u16 {
        self.fixed
            .map_or_else(|| self.generator.next_value(), u16::from)
    }
}

/// A player's draw by his record and the day (upstream `GetPlayerRandomNum`).
#[must_use]
pub fn player_draw(record: &MatchTeam, slot: usize, day: Day) -> u16 {
    let index = record.price(slot).cast_unsigned()
        ^ (record.position_and_face(slot) & DRAW_FACE_MASK)
        ^ record.name_byte(slot, 0)
        ^ record.name_byte(slot, DRAW_NAME_BYTE)
        ^ day.season.to_le_bytes()[0]
        ^ day.seed;
    u16::from(random_byte(index))
}

/// A player's skills as rolled: the seven, then the goalkeeper's own (0 for an outfield
/// record); and his price's sum, none for the goalkeeper's place (it reckons no price).
type Rolled = ([u16; SKILLS], i16, Option<u16>);

/// A player's roll (upstream `AdjustPlayerSkills`): his factor by his price for his place
/// against his file price, the controls, the away handicap, the standing and a draw; his seven
/// skills scaled by it; a goalkeeper's record's own skill.
fn roll(
    (own, other, record): (&GameTeam, &GameTeam, &MatchTeam),
    (slot, place, team): (usize, usize, TeamSide),
    (form, tactics, seed, fixes): (&FormRoll, &TacticsTable, u16, BugFixes),
    draws: &mut Draws,
) -> Result<Rolled, FormError> {
    let file_price = i16::from(record.price(slot));
    let (price, sum) = if place == GOALKEEPER {
        (file_price, None)
    } else {
        let (price, sum) =
            player_price_and_sum(record, slot, place, &tactics.0).map_err(FormError::Price)?;
        (price, Some(sum))
    };
    let divisor = if file_price == 0 { 1 } else { file_price };
    let percent = u32::from(price.cast_unsigned()) * PERCENT / u32::from(divisor.cast_unsigned());
    let mut factor = low_word(percent).cast_signed();
    let controls = (record.controls(), other.record.controls());
    if controls.0 == TeamControls::Computer {
        factor = COMPUTER_FACTOR;
    }
    let spared = controls.0 == TeamControls::Computer && controls.1 == TeamControls::PlayerCoach;
    if !form.random_pitch && team == TeamSide::Bottom && !spared {
        factor = away_handicapped(factor);
    }
    if !form.friendly && controls.0 != TeamControls::PlayerCoach {
        // Faithful to the original: the player's seed is added to his factor.
        factor = factor
            .wrapping_add(seed.cast_signed())
            .wrapping_add(own.price_rank);
    }
    let moved = low_word(scaled(draws.next(), u32::from(MOVE_SPAN)));
    factor = factor
        .wrapping_add(moved.cast_signed())
        .wrapping_sub(MOVE_LOW);
    let mut nibbles = (u32::from_be_bytes(record.skills(slot)) & SKILL_NIBBLES) << NIBBLE_BITS;
    let mut skills = [0; SKILLS];
    for skill in &mut skills {
        nibbles = nibbles.rotate_left(NIBBLE_BITS);
        let raw = low_word(nibbles & NIBBLE);
        *skill = scale_skill(raw, factor, own.appearance, draws).min(BEST_SKILL);
    }
    let position = record.position_and_face(slot) >> POSITION_SHIFT;
    let keeper = if position == 0 {
        keeper_skill(file_price, team, form.game_draw, (controls, fixes))
    } else {
        0
    };
    Ok((skills, keeper, sum))
}

/// A factor less the away handicap, none below 0 (upstream `AdjustPlayerSkills`'s
/// `d4 -= 12; if (d4 < 0) d4 = 0;`): a word, wrapping as the C's does.
fn away_handicapped(factor: i16) -> i16 {
    factor.wrapping_sub(AWAY_HANDICAP).max(0)
}

/// A skill scaled by the factor and the appearance, a draw rounding its fraction (upstream
/// `ScaleSkill`).
fn scale_skill(skill: u16, factor: i16, appearance: u16, draws: &mut Draws) -> u16 {
    let factor = factor.clamp(*FACTOR_RANGE.start(), *FACTOR_RANGE.end());
    let factor = low_word(u32::from(factor.cast_unsigned()) * u32::from(appearance) / PERCENT);
    let product = u32::from(skill) * u32::from(factor);
    let (scaled, remainder) = (low_word(product / PERCENT), low_word(product % PERCENT));
    let draw = scaled_word(draws.next(), low_word(PERCENT));
    if draw < remainder {
        scaled.wrapping_add(1)
    } else {
        scaled
    }
}

/// A goalkeeper's own skill (upstream `AdjustPlayerSkills`' end): his price's sevenths, the
/// game's draw's bit of his side, one more; lifted against a player and his coach; clamped to
/// the skill tables' range. The original clamps it only against a player and his coach, or for
/// one against the computer: elsewhere an 8 or a 9 is looked up as a 0 or a 1
/// ([`BugFixes::KEEPER_SKILL`]).
fn keeper_skill(
    price: i16,
    team: TeamSide,
    game_draw: u16,
    (controls, fixes): ((u8, u8), BugFixes),
) -> i16 {
    // Faithful to the original: a negative price is divided as a long's unsigned value.
    let sevenths =
        u32::from_ne_bytes(i32::from(price + KEEPER_PRICE_ROUND).to_ne_bytes()) / KEEPER_PRICE_STEP;
    let bit = match team {
        TeamSide::Top => game_draw & KEEPER_DRAW_BITS.0,
        TeamSide::Bottom => (game_draw & KEEPER_DRAW_BITS.1) >> 1,
    };
    let mut skill = low_word(sevenths)
        .cast_signed()
        .wrapping_add(bit.cast_signed())
        .wrapping_add(1);
    let keeper = TeamControls::PlayerCoach;
    if controls.1 == keeper {
        skill = skill.wrapping_add(KEEPER_LIFT);
    }
    // Faithful to the original: its third case, the computer facing a player and his coach, is
    // the first's.
    let clamped = fixes.contains(BugFixes::KEEPER_SKILL)
        || controls.1 == keeper
        || (controls.0 == keeper && controls.1 == TeamControls::Computer);
    if clamped {
        skill = skill.clamp(*KEEPER_RANGE.start(), *KEEPER_RANGE.end());
    }
    skill
}

/// `player`'s skills set to `rolled`'s (each its low byte).
fn set_skills(player: &mut DosPlayerGame, (skills, keeper, _): Rolled) {
    let byte = |skill: u16| skill.to_le_bytes()[0].cast_signed();
    let [
        passing,
        shooting,
        heading,
        tackling,
        ball_control,
        speed,
        finishing,
    ] = skills.map(byte);
    player.passing = passing;
    player.shooting = shooting;
    player.heading = heading;
    player.tackling = tackling;
    player.ball_control = ball_control;
    player.speed = speed;
    player.finishing = finishing;
    player.goalie_skill = keeper.to_le_bytes()[0].cast_signed();
}

#[cfg(test)]
mod tests {
    use super::*;
    use openswos_common::ByteReader;
    use openswos_sim::RECORD_LEN;
    use openswos_tac_resource::TeamTactics;

    /// A fixed draw.
    const DRAW: u8 = 128;

    fn draws(fixed: u8) -> Draws {
        Draws {
            generator: Generator::default(),
            fixed: Some(fixed),
        }
    }

    #[test]
    fn a_skill_scales_by_the_factor_and_the_appearance() {
        // 7 * 100% * 100% = 7, nothing to round.
        assert_eq!(scale_skill(7, 100, 100, &mut draws(0)), 7);
        // The factor clamps to 75..125: 4 * 125% = 5.
        assert_eq!(scale_skill(4, 300, 100, &mut draws(0)), 5);
        // 3 * 75% = 2.25: a draw under 25 rounds it up.
        assert_eq!(scale_skill(3, 0, 100, &mut draws(0)), 3);
        assert_eq!(scale_skill(3, 0, 100, &mut draws(DRAW)), 2);
    }

    #[test]
    fn a_goalkeeper_s_own_skill_by_his_price_and_the_controls() {
        let original = |price, team, game_draw, controls| {
            keeper_skill(price, team, game_draw, (controls, BugFixes::empty()))
        };
        let (computer, player) = (
            TeamControls::Computer.into(),
            TeamControls::PlayerCoach.into(),
        );
        // (25 + 3) / 7 = 4, the top's bit 1, one more: 6.
        assert_eq!(original(25, TeamSide::Top, 0b01, (0, 0)), 6);
        assert_eq!(original(25, TeamSide::Bottom, 0b01, (0, 0)), 5);
        // Against a player and his coach: lifted, then clamped.
        assert_eq!(original(25, TeamSide::Top, 0b01, (0, player)), 7);
        assert_eq!(original(60, TeamSide::Top, 0, (0, 0)), 10);
        assert_eq!(original(60, TeamSide::Top, 0, (player, computer)), 7);
        assert_eq!(original(60, TeamSide::Top, 0, (computer, player)), 7);
        // A negative price: its long's unsigned sevenths.
        assert_eq!(original(-10, TeamSide::Top, 0, (0, 0)), 18_724);
    }

    #[test]
    fn the_best_goalkeepers_skill_is_the_tables_best_in_every_match() {
        let fixed = BugFixes::KEEPER_SKILL;
        let codes: [u8; 3] = [
            TeamControls::Computer.into(),
            TeamControls::PlayerCoach.into(),
            TeamControls::Coach.into(),
        ];
        // A price of the sixth level (39 to 45) and of the seventh (46 on), the draw's bit off
        // and on: the original's between computers, and as fixed.
        for (price, draw, skill) in [(42, 0, 7), (42, 1, 8), (49, 0, 8), (49, 1, 9)] {
            let between = (codes[0], codes[0]);
            let at = |fixes| keeper_skill(price, TeamSide::Top, draw, (between, fixes));
            assert_eq!(at(BugFixes::all().difference(fixed)), skill, "{price}");
            assert_eq!(at(fixed), 7, "{price}");
        }
        // Whoever plays, a better goalkeeper is never a worse one, and a skill in the tables'
        // range is the original's.
        for controls in codes
            .into_iter()
            .flat_map(|own| codes.map(|other| (own, other)))
        {
            for draw in [0, 1] {
                let skills: Vec<i16> = (0..50)
                    .map(|price| keeper_skill(price, TeamSide::Top, draw, (controls, fixed)))
                    .collect();
                assert!(skills.is_sorted(), "{controls:?}");
                for (price, &skill) in (0..50).zip(&skills) {
                    let original =
                        keeper_skill(price, TeamSide::Top, draw, (controls, BugFixes::empty()));
                    assert_eq!(skill, original.min(7), "{controls:?} {price}");
                }
            }
        }
    }

    #[test]
    fn the_match_s_fixes_reach_its_goalkeepers() {
        // The best goalkeeper's record, the computer's on both sides, the top's draw's bit on.
        let mut image = [0; RECORD_LEN];
        image[76 + 32] = 49;
        let mut roll = form([team(&image, 0), team(&image, 0)]);
        roll.game_draw = KEEPER_DRAW_BITS.0;
        for (fixes, skill) in [
            (BugFixes::default(), 7),
            (BugFixes::all().difference(BugFixes::KEEPER_SKILL), 9),
        ] {
            let mut state = MatchState::default();
            let rules = MatchRules {
                fixes,
                ..MatchRules::default()
            };
            apply_team_tactics(&mut state, (&rules, &blank_tactics()), &roll, TeamSide::Top)
                .expect("rolled");
            let keeper = &state.teams.top_team_in_game.players[GOALKEEPER];
            assert_eq!(keeper.goalie_skill, skill, "{fixes:?}");
        }
    }

    #[test]
    fn a_player_s_draw_mixes_his_record_and_the_day() {
        let mut image = [0; RECORD_LEN];
        image[76 + 32] = 5;
        image[76 + 26] = 0xFF;
        let record = MatchTeam::selected(&image);
        let day = Day {
            season: 0x0102,
            seed: 3,
            phase: 0,
        };
        assert_eq!(
            player_draw(&record, 0, day),
            u16::from(random_byte(5 ^ DRAW_FACE_MASK ^ 2 ^ 3))
        );
    }

    /// A team of record `image` its standing `price_rank`, at a whole appearance.
    fn team(image: &[u8; RECORD_LEN], price_rank: i16) -> GameTeam {
        GameTeam {
            record: MatchTeam::selected(image),
            price_rank,
            appearance: 100,
        }
    }

    /// The form of `teams`, a competition's match on the pitch of the game's draw 0.
    fn form(teams: [GameTeam; 2]) -> FormRoll {
        FormRoll {
            teams,
            game_draw: 0,
            friendly: false,
            random_pitch: true,
            day: Day {
                season: 0,
                seed: 0,
                phase: 0,
            },
            random_seed: 0,
        }
    }

    /// The session's tactics, blank.
    fn blank_tactics() -> TacticsTable {
        let blank = [0; openswos_tac_resource::TACTICS_RECORD_LEN];
        TacticsTable(std::array::from_fn(|_| {
            TeamTactics::read(&mut ByteReader::new(&blank)).expect("a tactics record")
        }))
    }

    #[test]
    fn the_away_handicap_wraps_as_a_word() {
        assert_eq!(away_handicapped(AWAY_HANDICAP + 1), 1);
        assert_eq!(away_handicapped(AWAY_HANDICAP - 1), 0, "none below 0");
        // A price's percentage past a word's sign wraps to the top, as the C's word does.
        assert_eq!(away_handicapped(i16::MIN), i16::MAX - (AWAY_HANDICAP - 1));
    }

    #[test]
    fn the_standing_moves_a_competition_s_player() {
        // A goalkeeper's record of price 10, his skills all 7; a fixed draw cancels the move.
        let mut image = [0; RECORD_LEN];
        image[76 + 32] = 10;
        image[76 + 28..76 + 32].copy_from_slice(&[0x07, 0x77, 0x77, 0x77]);
        let tactics = blank_tactics();
        let rolled = |price_rank: i16, friendly: bool| {
            let teams = [team(&image, price_rank), team(&image, 0)];
            let form = FormRoll {
                friendly,
                ..form(teams.clone())
            };
            let record = MatchTeam::selected(&image);
            roll(
                (&teams[0], &teams[1], &record),
                (0, GOALKEEPER, TeamSide::Top),
                (&form, &tactics, 0, BugFixes::empty()),
                &mut draws(DRAW),
            )
            .expect("rolled")
            .0
        };
        assert_eq!(rolled(0, false), [7; SKILLS]);
        assert_eq!(rolled(-25, false), [5; SKILLS]);
        assert_eq!(rolled(-25, true), [7; SKILLS]);
    }

    #[test]
    fn the_eleven_are_rolled_and_no_more() {
        // Blank records: every price 0, every record a goalkeeper's.
        let image = [0; RECORD_LEN];
        let mut state = MatchState::default();
        for (index, player) in (0..).zip(state.teams.top_team_in_game.players.iter_mut()) {
            player.player_index = index;
        }
        let substitute = &mut state.teams.top_team_in_game.players[ON_PITCH];
        substitute.passing = i8::MAX;
        let rules = MatchRules {
            fixed_random: Some(0),
            ..MatchRules::default()
        };
        let roll = form([team(&image, 0), team(&image, 0)]);
        apply_team_tactics(&mut state, (&rules, &blank_tactics()), &roll, TeamSide::Top)
            .expect("rolled");
        let players = &state.teams.top_team_in_game.players;
        assert_eq!(players[ON_PITCH].passing, i8::MAX);
        assert_eq!(players[GOALKEEPER].passing, 0);
        assert_eq!(state.ai.total_skills_factor_sum, 0);
        assert_eq!(
            state.bench.pl_positions,
            Pointer::To(TacticsByte {
                tactics: 0,
                byte: CELLS_BYTE
            })
        );
    }

    #[test]
    fn a_record_past_the_team_is_refused() {
        let mut state = MatchState::default();
        state.teams.top_team_in_game.players[0].player_index = -1;
        let team = GameTeam {
            record: MatchTeam::selected(&[0; RECORD_LEN]),
            price_rank: 0,
            appearance: 100,
        };
        let form = FormRoll {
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
        };
        let tactics = blank_tactics();
        assert_eq!(
            apply_team_tactics(
                &mut state,
                (&MatchRules::default(), &tactics),
                &form,
                TeamSide::Top
            ),
            Err(FormError::RecordPastTeam(-1))
        );
    }
}
