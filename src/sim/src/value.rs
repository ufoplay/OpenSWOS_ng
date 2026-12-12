//! A player's match value and a team's strength (docs/PLAN.md M5 #8a; upstream src/match_sim.c
//! `UpdatePlayerPositionAndReturnRole`, `GetPlayerPrice`, `ComputeOldPlayerSkillForViewResult`;
//! src/diy_competition.c `CountNearnessFactor`; src/career_status.c `IsPlayerInjured`). An
//! outfield player's value is his price for his place in the team's tactics: his skills, each
//! weighed by every ball area's ponders, by how much the area counts for his position and how
//! near it is to where the tactics put him, then made a price step. Upstream also copies each
//! value into the edit-tactics screen's `_playerPositionsArray` and the strength into
//! `_teamSkillCurrent` (the view's).

use super::status::place_slot;
use openswos_common::{Nibble, Position};
use openswos_math::low_word;
use openswos_tac_resource::{BALL_AREA_COLUMNS, PlayerSpots, TeamTactics};
use openswos_team_resource::layout::status_bits;
use openswos_team_resource::{PlayerFlags, TeamControls, position_of};

use super::tables::{
    AREA_DISTANCES, AREA_PONDERS, AREAS, POSITION_WEIGHTS, PRICE_RISES, SKILL_PONDERS, SKILLS,
    SPOT_AREAS,
};
use super::team::MatchTeam;
pub use openswos_competition::results::SimError;

/// The goalkeeper's place in the line-up.
const KEEPER_PLACE: usize = 0;

/// The first substitute's place in the line-up (the eleven before it the team).
const FIRST_SUBSTITUTE: usize = 11;

/// The injury that does not keep a player out.
const MINOR_INJURY: u8 = 0x04;

/// The status bucket that does not keep a player out.
const MINOR_BUCKET: u8 = 0x20;

/// The bits of each skill nibble a value counts (3 of 4).
const SKILL_NIBBLES: u32 = 0x0777_7777;

/// What each skill nibble is raised by: 1 to 8.
const SKILL_ONE: u32 = 0x0111_1111;

/// A nibble.
const NIBBLE: u32 = 0xF;

/// A nibble's bits.
const NIBBLE_BITS: u32 = 4;

/// The first ball area where the teammates the tactics put in a player's area share his value
/// (the second band); [`SHARED_END`] the first past them.
const SHARED_FIRST: usize = 5;

/// The first ball area past those where teammates share a value (the seventh band's).
const SHARED_END: usize = 30;

/// The ball area of the shared bands where teammates do not share.
const NOT_SHARED: usize = 7;

/// How far an area's weighed value is shifted down for its distance.
const DISTANCE_SHIFT: u32 = 3;

/// What the summed values are divided by into a price step.
const PRICE_DIVISOR: u32 = 350;

/// The steps the price step is lowered by.
const PRICE_OFFSET: u16 = 8;

/// The highest price step.
const MAX_PRICE: u16 = 49;

/// The distance from which an area counts as near the player's area, for his nearness.
const NEAR_PLAYER: u8 = 8;

/// The distance from which a spot counts as near the ball's area.
const NEAR_BALL: u8 = 4;

/// What each substitute weighs in the team's strength against an outfield player's 1 (a
/// goalkeeper on the bench 1).
const SUBSTITUTE_WEIGHT: u16 = 4;

/// How far a substitute's value is shifted up for his weight.
const SUBSTITUTE_SHIFT: u16 = 2;

/// What the team's summed values are divided by.
const STRENGTH_DIVISOR: u16 = 15;

openswos_common::code_enum! {
    /// Which of a player's statuses keep him out of a match: upstream's mode (`IsPlayerInjured`'s
    /// argument; `_inEditTactics`, which a simulated result sets to its competition's
    /// suspensions' track, `substitutesCount`). Any other code below 0 counts both, any other
    /// above 1 his injuries.
    pub enum StatusMode: i16 {
        /// His injuries (a league's or a cup's match, the menus).
        Injuries = 0,
        /// His cards, not his injuries.
        Cards = 1,
        /// Both.
        Both = -1,
    }
}

impl StatusMode {
    /// Whether a player's injuries keep him out.
    const fn injuries(self) -> bool {
        match self {
            Self::Cards => false,
            Self::Injuries | Self::Both | Self::Other(_) => true,
        }
    }

    /// Whether a player's cards keep him out.
    const fn cards(self) -> bool {
        match self {
            Self::Injuries => false,
            Self::Cards | Self::Both => true,
            Self::Other(code) => code < 0,
        }
    }
}

/// What makes a player unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StatusRules {
    /// The statuses that count.
    pub mode: StatusMode,
    /// A training game (`_trainingGame`): only the status bucket counts.
    pub training: bool,
    /// The testers' rule (`TestRules_NoInjuriesCards`, SWOS.ini's `[testing]
    /// no_injuries_cards`): nobody is unavailable.
    pub no_injuries_cards: bool,
}

/// A player's match value and his position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MatchValue {
    /// His position.
    pub role: Position,
    /// His value (a signed byte's, as a word).
    pub value: u16,
    /// The areas' sum his price was stepped from (upstream's `_totalSkillsFactorSum`, the match
    /// state a price leaves: [`player_price_and_sum`]); none when no price was reckoned.
    pub skills_sum: Option<u16>,
}

/// Whether a player of `cards_injuries` is unavailable under `rules` (upstream
/// `IsPlayerInjured`): his injuries (a minor one aside) unless his cards count, his cards
/// where they count, his status bucket (a minor one aside) always; in a training game only his
/// bucket; nobody under the testers' rule.
#[must_use]
pub fn unavailable(cards_injuries: u8, rules: &StatusRules) -> bool {
    if rules.no_injuries_cards {
        return false;
    }
    if !rules.training {
        if rules.mode.injuries() {
            let injury = cards_injuries & status_bits::INJURY;
            if injury != 0 && injury != MINOR_INJURY {
                return true;
            }
        }
        if rules.mode.cards() && cards_injuries & status_bits::CARDS != 0 {
            return true;
        }
    }
    let bucket = cards_injuries & status_bits::BUCKET;
    bucket != 0 && bucket != MINOR_BUCKET
}

/// The tactics `team` plays, from the session's `tactics` (upstream `_teamTacticsTable`).
fn team_tactics<'a>(
    team: &MatchTeam,
    tactics: &'a [TeamTactics],
) -> Result<&'a TeamTactics, SimError> {
    let index = team.tactics().cast_signed();
    usize::try_from(index)
        .ok()
        .and_then(|index| tactics.get(index))
        .ok_or(SimError::TacticsPastTable(index))
}

/// The spot `spots` puts a player in when the ball is in area `area`.
fn spot(spots: &PlayerSpots, area: usize) -> u8 {
    u8::from(spots.0[area / BALL_AREA_COLUMNS][area % BALL_AREA_COLUMNS])
}

/// The ball area of spot `spot` (upstream `_quadrantCoordinatesToBallQuadrant`).
fn spot_area(spot: u8) -> Result<usize, SimError> {
    let (row, column) = Nibble::split(spot);
    SPOT_AREAS
        .get(usize::from(row.value()))
        .map(|row| usize::from(row[usize::from(column.value())]))
        .ok_or(SimError::SpotPastPitch(spot))
}

/// A value scaled by how near the ball's area `ball` is to where `spots` puts the player for
/// the areas near area `area` (upstream `CountNearnessFactor`): `price` times the near areas
/// whose spot is near the ball, over the near areas.
///
/// # Errors
///
/// [`SimError`] when an area is past the pitch or a spot past the pitch grid.
pub fn nearness(
    area: usize,
    ball: usize,
    price: u16,
    spots: &PlayerSpots,
) -> Result<u16, SimError> {
    for checked in [area, ball] {
        if checked >= AREAS {
            return Err(SimError::AreaPastPitch(checked));
        }
    }
    let (mut near_ball, mut near_player) = (0u32, 0u32);
    for other in (0..AREAS).rev() {
        if other == area || AREA_DISTANCES[area][other] < NEAR_PLAYER {
            continue;
        }
        near_player += 1;
        if AREA_DISTANCES[ball][spot_area(spot(spots, other))?] >= NEAR_BALL {
            near_ball += 1;
        }
    }
    let scaled = u32::from(price) * near_ball / near_player;
    Ok(low_word(scaled))
}

/// The price of the player of record `slot` at line-up place `place` (1 to 10) for his place
/// in `team`'s tactics (upstream `GetPlayerPrice`): over the 35 ball areas, his seven skills
/// (each 1 to 8) weighed by the area's ponders, halved, by how much the area counts for his
/// position and how near it is; a team the computer does not play shares an area's value
/// among the teammates the tactics put there and scales it by its nearness. The sum, as a
/// price step, is the player's price, or a step above it.
///
/// # Errors
///
/// [`SimError`] when the record is past the team's, the tactics past the session's table, the
/// place has no outfield player in them, a spot is past the pitch grid, or the price is past
/// the steps.
pub fn player_price(
    team: &MatchTeam,
    slot: usize,
    place: usize,
    tactics: &[TeamTactics],
) -> Result<i16, SimError> {
    player_price_and_sum(team, slot, place, tactics).map(|(price, _)| price)
}

/// As [`player_price`], with the areas' sum it is stepped from (upstream's
/// `_totalSkillsFactorSum`, match state the price leaves).
///
/// # Errors
///
/// As [`player_price`].
pub fn player_price_and_sum(
    team: &MatchTeam,
    slot: usize,
    place: usize,
    tactics: &[TeamTactics],
) -> Result<(i16, u16), SimError> {
    price_and_sum(team, team, slot, place, tactics)
}

/// As [`player_price_and_sum`], the player's record `players`' (`team`'s, or the career team's
/// when `team` is the copy of it a competition plays with), the tactics and controls `team`'s.
fn price_and_sum(
    team: &MatchTeam,
    players: &MatchTeam,
    slot: usize,
    place: usize,
    tactics: &[TeamTactics],
) -> Result<(i16, u16), SimError> {
    if slot >= players.records() {
        return Err(SimError::RecordPastTeam(slot));
    }
    let position = players.position(slot);
    let skills = u32::from_be_bytes(players.skills(slot)) & SKILL_NIBBLES;
    let skills = skills + SKILL_ONE;
    let tactics = team_tactics(team, tactics)?;
    let spots = place
        .checked_sub(1)
        .and_then(|player| tactics.players.get(player))
        .ok_or(SimError::PlayerPastTactics(place))?;
    let human = team.controls() != TeamControls::Computer;
    let mut sum: u16 = 0;
    for area in (0..AREAS).rev() {
        let ball = spot_area(spot(spots, area))?;
        let mut sharing: u16 = 1;
        if human && (SHARED_FIRST..SHARED_END).contains(&area) && area != NOT_SHARED {
            sharing = 0;
            for other in &tactics.players {
                if spot_area(spot(other, area))? == ball {
                    sharing += 1;
                }
            }
        }
        let mut weighed: u16 = 0;
        let (mut nibbles, mut ponders) = (skills, AREA_PONDERS[ball]);
        for _ in 0..SKILLS {
            let ponder = ponders & NIBBLE;
            if ponder != 0 {
                let skill = u16::try_from(nibbles & NIBBLE).expect("a nibble");
                let ponder = usize::try_from(ponder).expect("a nibble");
                weighed += skill * u16::from(SKILL_PONDERS[ponder]);
            }
            nibbles >>= NIBBLE_BITS;
            ponders >>= NIBBLE_BITS;
        }
        weighed >>= 1;
        // No row is the goalkeeper's: nothing of his is weighed.
        let row = position.index().checked_sub(1);
        let weight = row.map_or(0, |row| POSITION_WEIGHTS[row][ball]);
        let weighted = low_word(u32::from(weighed) * u32::from(weight));
        let mut distant =
            (u32::from(weighted) * u32::from(AREA_DISTANCES[area][ball])) >> DISTANCE_SHIFT;
        if human {
            // Faithful to the original: one teammate less, a word (none, the player alone).
            let others = sharing.wrapping_sub(1);
            if others != 0 {
                distant /= u32::from(others);
            }
        }
        let mut value = low_word(distant);
        if human {
            value = nearness(area, ball, value, spots)?;
        }
        sum = sum.wrapping_add(value);
    }
    // Faithful to the original: the sum sign-extended, then divided as unsigned.
    let step = i32::from(sum.cast_signed()).cast_unsigned() / PRICE_DIVISOR;
    let step = low_word(step).wrapping_sub(PRICE_OFFSET);
    let step = if step.cast_signed() < 0 {
        0
    } else {
        step.min(MAX_PRICE)
    };
    let [step, _] = step.to_le_bytes();
    let price = players.price(slot).cast_unsigned();
    let above = step.wrapping_sub(price);
    if above.cast_signed() < 0 {
        return Ok((i16::from(step), sum));
    }
    let rise = PRICE_RISES
        .get(usize::from(above))
        .ok_or(SimError::RisePastTable(above))?;
    Ok((i16::from(rise.wrapping_add(price)), sum))
}

/// The match value of the player at line-up place `place` of `team` (upstream
/// `UpdatePlayerPositionAndReturnRole`), kept in his record: the value kept, while the team's
/// values are; else a goalkeeper's price in goal, a substitute's price, an outfield player's
/// price for his place in the tactics ([`player_price`]), 0 for a player out of his place
/// (an outfield player in goal, a goalkeeper outfield); at least 1; for a team the computer
/// does not play, 1 on loan and 0 unavailable ([`unavailable`]). When `team` is the copy of
/// the career team a competition plays with (upstream `CareerTeam_Is`), `squad` is the career
/// team: its line-up and players are the place's and his record (the value kept in it), the
/// copy's record gives the rest (whether its values are kept, its controls, its tactics).
///
/// # Errors
///
/// [`SimError`] when the place is past the line-up, names no record of the team, or the price
/// cannot be reckoned.
pub fn match_value(
    team: &mut MatchTeam,
    squad: Option<&mut MatchTeam>,
    place: usize,
    tactics: &[TeamTactics],
    rules: &StatusRules,
) -> Result<MatchValue, SimError> {
    let players: &MatchTeam = squad.as_deref().unwrap_or(team);
    let slot = place_slot(players, place)?;
    let position_and_face = players.position_and_face(slot);
    let role = position_of(position_and_face);
    if team.values_dirty() == 0 {
        let value = i16::from(players.match_value(slot)).cast_unsigned();
        return Ok(MatchValue {
            role,
            value,
            skills_sum: None,
        });
    }
    let in_goal = place == KEEPER_PLACE;
    let mut skills_sum = None;
    let value = if in_goal || place >= FIRST_SUBSTITUTE {
        if in_goal && role != Position::Goalkeeper {
            None
        } else {
            Some(i16::from(players.price(slot)))
        }
    } else if role == Position::Goalkeeper {
        None
    } else {
        let (price, sum) = price_and_sum(team, players, slot, place, tactics)?;
        skills_sum = Some(sum);
        Some(price)
    };
    let value = match value {
        None => 0,
        Some(value) => {
            let mut value = if value == 0 { 1 } else { value };
            if team.controls() != TeamControls::Computer {
                if position_and_face & PlayerFlags::ON_LOAN.bits() != 0 {
                    value = 1;
                }
                if unavailable(players.cards_injuries(slot), rules) {
                    value = 0;
                }
            }
            value
        }
    };
    let [low, _] = value.to_le_bytes();
    squad
        .unwrap_or(team)
        .set_match_value(slot, low.cast_signed());
    Ok(MatchValue {
        role,
        value: value.cast_unsigned(),
        skills_sum,
    })
}

/// The strength of `team` for a simulated result (upstream
/// `ComputeOldPlayerSkillForViewResult`), its `substitutes` on the bench counted: the
/// substitutes' values, each weighing 4 (a goalkeeper 1), averaged, rounded; plus the eleven's,
/// over 15; halved when no goalkeeper is in goal; divided by one more for each outfield player
/// of no value. Every value is reckoned again ([`match_value`], the career team `squad`'s
/// players when `team` is the copy of it a competition plays with), then kept.
///
/// # Errors
///
/// [`SimError`] when a value cannot be reckoned, or the substitutes are counted to no weight
/// (more than a signed word holds: upstream divides by 0).
pub fn strength(
    team: &mut MatchTeam,
    squad: Option<&mut MatchTeam>,
    substitutes: u16,
    tactics: &[TeamTactics],
    rules: &StatusRules,
) -> Result<u16, SimError> {
    strength_and_sum(team, squad, substitutes, tactics, rules).map(|(strength, _)| strength)
}

/// As [`strength`], with the areas' sum of the last price reckoned (upstream's
/// `_totalSkillsFactorSum`, [`MatchValue::skills_sum`]), none when none was.
///
/// # Errors
///
/// As [`strength`].
pub fn strength_and_sum(
    team: &mut MatchTeam,
    mut squad: Option<&mut MatchTeam>,
    substitutes: u16,
    tactics: &[TeamTactics],
    rules: &StatusRules,
) -> Result<(u16, Option<u16>), SimError> {
    let mut last_sum = None;
    let mut divisor: u16 = 1;
    let mut sum: u16 = 0;
    if substitutes != 0 {
        let counted = usize::try_from(substitutes.cast_signed()).unwrap_or_default();
        let mut weight: u16 = 0;
        for place in FIRST_SUBSTITUTE..FIRST_SUBSTITUTE + counted {
            let MatchValue {
                role,
                value,
                skills_sum,
            } = match_value(team, squad.as_deref_mut(), place, tactics, rules)?;
            last_sum = skills_sum.or(last_sum);
            let (scaled, weighs) = if role == Position::Goalkeeper {
                (value, 1)
            } else {
                (value << SUBSTITUTE_SHIFT, SUBSTITUTE_WEIGHT)
            };
            weight = weight.wrapping_add(weighs);
            sum = sum.wrapping_add(scaled);
        }
        if weight == 0 {
            return Err(SimError::NoWeight(substitutes));
        }
        let rounded = u32::from(weight >> 1) + u32::from(sum);
        sum = low_word(rounded / u32::from(weight));
    }
    for place in 0..FIRST_SUBSTITUTE {
        let MatchValue {
            role,
            value,
            skills_sum,
        } = match_value(team, squad.as_deref_mut(), place, tactics, rules)?;
        last_sum = skills_sum.or(last_sum);
        if value == 0 && role != Position::Goalkeeper {
            divisor += 1;
        }
        sum = sum.wrapping_add(value);
    }
    let mut strength = sum / STRENGTH_DIVISOR;
    // Faithful to the original: the keeper's role is the copy's own (its line-up, its record),
    // the career team's only for the career team itself (a test of its pointer alone).
    let keeper = place_slot(team, KEEPER_PLACE)?;
    if team.position(keeper) != Position::Goalkeeper {
        strength >>= 1;
    }
    team.set_values_dirty(0);
    Ok((strength / divisor, last_sum))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules of a competition whose injuries count.
    const INJURIES: StatusRules = StatusRules {
        mode: StatusMode::Injuries,
        training: false,
        no_injuries_cards: false,
    };

    #[test]
    fn a_mode_s_statuses_are_its_code_s() {
        for (code, injuries, cards) in [
            (0, true, false),
            (1, false, true),
            (-1, true, true),
            (-2, true, true),
            (2, true, false),
        ] {
            let mode = StatusMode::from(code);
            assert_eq!((mode.injuries(), mode.cards()), (injuries, cards), "{code}");
            assert_eq!(i16::from(mode), code);
        }
    }

    #[test]
    fn a_copy_of_the_career_team_values_its_players_by_its_own_header() {
        use super::super::team::{CAREER_LINE_UP, CAREER_RECORD_LEN, CareerLineUp, RECORD_LEN};
        let mut copy = MatchTeam::selected(&[0; RECORD_LEN]);
        copy.set_values_dirty(1);
        copy.set_price(9, 3);
        let mut order: [u8; CAREER_LINE_UP] =
            std::array::from_fn(|place| u8::try_from(place).expect("32"));
        order[FIRST_SUBSTITUTE] = 20;
        let mut club = MatchTeam::career(
            &[0; CAREER_RECORD_LEN],
            CareerLineUp {
                order,
                players: 21,
                form_modifiers: [0; CAREER_LINE_UP],
            },
        );
        club.set_controls(TeamControls::Computer.into());
        club.set_price(20, 9);
        let value = |copy: &mut MatchTeam, club: &mut MatchTeam| {
            match_value(copy, Some(club), FIRST_SUBSTITUTE, &[], &INJURIES).map(|value| value.value)
        };
        let before = copy.clone();
        assert_eq!(
            value(&mut copy, &mut club),
            Ok(9),
            "the club's record of its line-up's"
        );
        assert_eq!(club.match_value(20), 9, "kept in the club's record");
        assert_eq!(copy, before, "the copy's left");
        club.set_position_and_face(20, PlayerFlags::ON_LOAN.bits());
        assert_eq!(
            value(&mut copy, &mut club),
            Ok(1),
            "the copy's controls: a human's"
        );
        copy.set_values_dirty(0);
        club.set_match_value(20, 5);
        assert_eq!(
            value(&mut copy, &mut club),
            Ok(5),
            "the copy's values kept: the club's"
        );
        copy.set_values_dirty(1);
        let strength = strength(&mut copy, Some(&mut club), 0, &[], &INJURIES);
        assert_eq!(copy.values_dirty(), 0, "the copy's values kept after");
        assert_eq!(club.match_value(0), 1, "the club's keeper valued");
        assert!(strength.is_ok(), "{strength:?}");
    }

    #[test]
    fn a_player_is_out_by_his_injuries_his_cards_or_his_bucket_as_the_mode_says() {
        let cards = StatusRules {
            mode: StatusMode::Cards,
            ..INJURIES
        };
        let both = StatusRules {
            mode: StatusMode::Both,
            ..INJURIES
        };
        // A serious injury (8), a minor one (4), a card (1), a serious bucket (0x40).
        assert!(unavailable(0x08, &INJURIES));
        assert!(!unavailable(0x04, &INJURIES));
        assert!(!unavailable(0x01, &INJURIES));
        assert!(!unavailable(0x08, &cards));
        assert!(unavailable(0x01, &cards));
        assert!(unavailable(0x01, &both) && unavailable(0x08, &both));
        assert!(unavailable(0x40, &INJURIES) && !unavailable(0x20, &INJURIES));
        let training = StatusRules {
            training: true,
            ..both
        };
        assert!(!unavailable(0x09, &training) && unavailable(0x40, &training));
        let testers = StatusRules {
            no_injuries_cards: true,
            ..both
        };
        assert!(!unavailable(0xFF, &testers));
    }

    #[test]
    fn a_spot_past_the_grid_s_rows_is_refused() {
        assert_eq!(spot_area(0x00), Ok(0));
        assert_eq!(spot_area(0xE5), Ok(usize::from(SPOT_AREAS[14][5])));
        assert_eq!(spot_area(0xF0), Err(SimError::SpotPastPitch(0xF0)));
    }

    #[test]
    fn a_word_s_low_half_is_kept() {
        assert_eq!(low_word(0x0001_2345), 0x2345);
    }
}
