//! The SWOS 96/97 Mod 4.1's rules of the computer clubs' line-ups and of the keepers' injuries,
//! in a world that plays them (docs/PLAN.md M8 #6b; upstream src/world_rules.c
//! `WorldRules_CpuLineupsBegin`, `WorldRules_CpuLineupsEnd`, `gk_rng`, `gk_apply`,
//! `WorldRules_GkAfterSim`, `WorldRules_GkAfterMatch`'s roll, `WorldRules_CpuDay`). Before a
//! match, played or simulated, a computer club's starters that cannot play change places with
//! its available substitutes, the same role first; its order is put back after. After it, each
//! side's keeper is injured one time in 25, out of the next match or the next two, drawn by a
//! generator of its own, seeded from the game's two generators' states at its first draw (read,
//! not drawn). Each calendar day the computer's clubs' statuses count down.
//!
//! Copyright (c) 2026 Davide Lorigliola. MIT licence (the SWOS 96/97 Mod 4.1's cpucards.py and
//! gkinj.py, as upstream's world_rules.c ports them).

use openswos_rng::{Generator, Rng};
use openswos_team_resource::TeamControls;
use openswos_team_resource::layout::status_bits;
use openswos_world_rules_resource::RuleSettings;

use super::countdown::count_down_open;
use super::status::{ComputerStatuses, GameType};
use super::team::MatchTeam;
use super::value::{SimError, StatusMode, StatusRules, unavailable};

/// The places of a team's line-up (`playerNumbers[16]`).
const LINE_UP_PLACES: usize = 16;

/// The starters' places.
const STARTERS: usize = 11;

/// A line-up place's bits that name its record (`order[s] & 15`).
const RECORD_BITS: u8 = 0x0F;

/// A player's position's bits in `positionAndFace` (`PF_POSITION_MASK`): 0 a goalkeeper.
const POSITION_BITS: u8 = 0xE0;

/// A keeper is injured one time in this many (`GK_ODDS`).
const KEEPER_ODDS: u32 = 25;

/// A keeper's injury out of the next match: status bucket 2 (`GK_LVL1`).
const OUT_ONE: u8 = 0x40;

/// A keeper's injury out of the next two: status bucket 3 (`GK_LVL2`).
const OUT_TWO: u8 = 0x60;

/// The bit of the second draw that keeps an injured keeper out of two matches (`0x10000u`).
const TWO_MATCHES: u32 = 0x1_0000;

/// The seed's mix (`0x9E3779B9u`: the golden ratio's).
const SEED_MIX: u32 = 0x9E37_79B9;

/// How far the second generator's state is shifted in the seed (`<< 8`).
const SECOND_SHIFT: u32 = 8;

/// xorshift32's first shift (`x << 13`).
const FIRST_SHIFT: u32 = 13;

/// xorshift32's second shift (`x >> 17`).
const SECOND_STEP: u32 = 17;

/// xorshift32's third shift (`x << 5`).
const THIRD_SHIFT: u32 = 5;

/// The Mod's match rules a world plays, each by its setting (upstream `WorldRules_On`: the
/// world's mod's settings, SWOS.ini `[mod.world<tag>]`; a career's three its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModRules {
    /// STOPPAGE TIME: minutes added at the end of each half.
    pub stoppage: bool,
    /// CPU RED CARDS: the computer's players booked, sent off and suspended.
    pub cpu_cards: bool,
    /// CPU INJURIES: the computer's injured players out of the following matches.
    pub cpu_injuries: bool,
    /// GOALKEEPER INJURIES: a keeper injured one time in 25 after a match.
    pub keeper_injuries: bool,
}

impl ModRules {
    /// None of the rules: a world that plays none (upstream `WorldRules_World` false), or every
    /// setting off.
    pub const NONE: Self = Self {
        stoppage: false,
        cpu_cards: false,
        cpu_injuries: false,
        keeper_injuries: false,
    };

    /// The rules by their settings `settings`.
    #[must_use]
    pub fn of(settings: &RuleSettings) -> Self {
        let RuleSettings {
            stoppage_time,
            cpu_red_cards,
            cpu_injuries,
            goalkeeper_injuries,
        } = *settings;
        Self {
            stoppage: stoppage_time,
            cpu_cards: cpu_red_cards,
            cpu_injuries,
            keeper_injuries: goalkeeper_injuries,
        }
    }

    /// The kinds of statuses a computer club's records keep (upstream `WorldRules_CpuOpen`).
    #[must_use]
    pub fn computer(&self) -> ComputerStatuses {
        ComputerStatuses {
            cards: self.cpu_cards,
            injuries: self.cpu_injuries,
        }
    }

    /// Whether a computer club's records keep either kind (upstream `WorldRules_CpuAny`).
    #[must_use]
    pub fn computer_any(&self) -> bool {
        self.cpu_cards || self.cpu_injuries
    }
}

/// A computer club's line-up order before its swaps (upstream `LineupSlot`'s `order`): put back
/// after the match ([`restore_order`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HeldOrder([u8; LINE_UP_PLACES]);

/// Whether `team`'s player of line-up place `place` is a goalkeeper.
fn keeper_at(team: &MatchTeam, place: usize) -> bool {
    let slot = usize::from(team.player_number(place) & RECORD_BITS);
    team.position_and_face(slot) & POSITION_BITS == 0
}

/// Whether `team`'s player of line-up place `place` cannot play under card mode `mode`
/// (upstream `unavailable`: `IsPlayerInjured`'s test, training and the testers' rule aside).
fn out_at(team: &MatchTeam, place: usize, mode: StatusMode) -> bool {
    let slot = usize::from(team.player_number(place) & RECORD_BITS);
    let rules = StatusRules {
        mode,
        training: false,
        no_injuries_cards: false,
    };
    unavailable(team.cards_injuries(slot), &rules)
}

/// `team`'s starters that cannot play under card mode `mode` changed places with its available
/// substitutes (upstream `swap_unavailable`): each starter in turn the first substitute
/// available of his role (a keeper or not), else the first available; none for a team not the
/// computer's, or `rules` keeping neither status. Its order before, to put back after the
/// match ([`restore_order`]).
pub fn field_available(
    team: &mut MatchTeam,
    mode: StatusMode,
    rules: &ModRules,
) -> Option<HeldOrder> {
    if team.controls() != TeamControls::Computer || !rules.computer_any() {
        return None;
    }
    let held = HeldOrder(std::array::from_fn(|place| team.player_number(place)));
    for starter in 0..STARTERS {
        if !out_at(team, starter, mode) {
            continue;
        }
        let keeper = keeper_at(team, starter);
        let substitute = [true, false].into_iter().find_map(|same_role| {
            (STARTERS..LINE_UP_PLACES).find(|&place| {
                !out_at(team, place, mode) && (!same_role || keeper_at(team, place) == keeper)
            })
        });
        if let Some(place) = substitute {
            let (out, on) = (team.player_number(starter), team.player_number(place));
            team.set_player_number(starter, on);
            team.set_player_number(place, out);
        }
    }
    Some(held)
}

/// `team`'s line-up order put back as it was before its swaps (upstream
/// `WorldRules_CpuLineupsEnd`).
pub(crate) fn restore_order(team: &mut MatchTeam, held: HeldOrder) {
    for (place, &number) in held.0.iter().enumerate() {
        team.set_player_number(place, number);
    }
}

/// The keepers' injuries' generator (upstream `g_gkInjurySeed`, kept with the career): 0 not
/// seeded yet (a new career's, `WorldRules_NewCareer`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct KeeperDraws {
    /// Its state.
    pub seed: u32,
}

/// A generator's state as a word: its counter, its key's index, its key.
fn state_word(generator: &Generator) -> u32 {
    u32::from_le_bytes([generator.seed, generator.xor_index, generator.xor_key, 0])
}

impl KeeperDraws {
    /// The next draw (upstream `gk_rng`): xorshift32; not seeded yet, seeded from `rng`'s two
    /// generators' states (read, not drawn: the game's own draws untouched), never 0.
    pub fn next(&mut self, rng: &Rng) -> u32 {
        let mut x = self.seed;
        if x == 0 {
            x = state_word(&rng.primary) ^ (state_word(&rng.secondary) << SECOND_SHIFT) ^ SEED_MIX;
            if x == 0 {
                x = 1;
            }
        }
        x ^= x << FIRST_SHIFT;
        x ^= x >> SECOND_STEP;
        x ^= x << THIRD_SHIFT;
        self.seed = x;
        x
    }
}

/// What a keeper's roll is made in: the rules, the kind of game, the generator, the game's
/// generators its seed is read from.
pub struct KeeperRoll<'a> {
    /// The rules.
    pub rules: &'a ModRules,
    /// The kind of game.
    pub game: GameType,
    /// The keepers' generator.
    pub draws: &'a mut KeeperDraws,
    /// The game's generators.
    pub rng: &'a Rng,
}

/// The status of a keeper of `status` after a match (upstream `gk_apply`), of a team the
/// computer plays if `computer`: with GOALKEEPER INJURIES on, a human's keeper always, the
/// computer's only with CPU INJURIES on in a competition; one in a status bucket never; else
/// one time in 25 out of the next match, or by the next draw the next two.
#[must_use]
pub fn keeper_injury(status: u8, computer: bool, roll: &mut KeeperRoll<'_>) -> u8 {
    if !roll.rules.keeper_injuries {
        return status;
    }
    if computer && (!roll.rules.cpu_injuries || roll.game == GameType::NoCompetition) {
        return status;
    }
    if status & status_bits::BUCKET != 0 {
        return status;
    }
    if !roll.draws.next(roll.rng).is_multiple_of(KEEPER_ODDS) {
        return status;
    }
    let out = if roll.draws.next(roll.rng) & TWO_MATCHES != 0 {
        OUT_TWO
    } else {
        OUT_ONE
    };
    (status & !status_bits::BUCKET) | out
}

/// `team`'s first-choice keeper after a simulated result (upstream `WorldRules_GkAfterSim`):
/// its line-up's first (the career club's match order), none past its 16 records; none in a
/// training game.
pub(crate) fn keeper_after_sim(team: &mut MatchTeam, training: bool, roll: &mut KeeperRoll<'_>) {
    if training {
        return;
    }
    let Some(slot) = team
        .line_up(0)
        .and_then(|slot| usize::try_from(slot).ok())
        .filter(|&slot| slot < LINE_UP_PLACES)
    else {
        return;
    };
    let computer = team.controls() == TeamControls::Computer;
    let status = keeper_injury(team.cards_injuries(slot), computer, roll);
    team.set_cards_injuries(slot, status);
}

/// A calendar day's countdowns of the computer's clubs (upstream `WorldRules_CpuDay`): with
/// either status kept, each of `selected` the computer plays counted down once
/// (`CareerStatus_CountdownTeam`, its countdowns open), its cards by `status`'s mode.
///
/// # Errors
///
/// [`SimError`] as a countdown's.
pub fn computer_day(
    selected: &mut [MatchTeam],
    status: &StatusRules,
    rules: &ModRules,
    rng: &mut Rng,
) -> Result<(), SimError> {
    if !rules.computer_any() {
        return Ok(());
    }
    for team in selected
        .iter_mut()
        .filter(|team| team.controls() == TeamControls::Computer)
    {
        count_down_open(team, status, rng)?;
    }
    Ok(())
}

/// A stoppage time's era (the SWOS 96/97 Mod's `era(y)`): the most minutes each half may add,
/// the minutes every half adds, and the dead-ball ticks that count as an event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct StoppageEra {
    /// The most minutes added: the first half, the second, each half of extra time.
    pub caps: [u8; 3],
    /// The minutes every half adds.
    pub base: u8,
    /// The dead-ball ticks a 10-second unit of events is worth, 0 none counted.
    pub dead_ball_ticks: u8,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team::RECORD_LEN;

    /// Every rule on.
    const ALL: ModRules = ModRules {
        stoppage: true,
        cpu_cards: true,
        cpu_injuries: true,
        keeper_injuries: true,
    };

    /// A status that keeps a player out by its card mode 0: a moderate injury.
    const INJURED: u8 = 0x0C;

    /// A red card, which keeps a player out only by card mode 1 or below 0.
    const RED: u8 = 0x02;

    /// An outfield player's position byte (a defender).
    const DEFENDER: u8 = 0x20;

    /// A seed whose next draw injures a keeper, out of one match (18: 4,866,675, of 25).
    const INJURING_ONE: u32 = 18;

    /// A seed whose next draw injures a keeper, out of two (36: 9,733,350).
    const INJURING_TWO: u32 = 36;

    /// A selected team the computer plays, its line-up its records in order, its first and
    /// twelfth players keepers.
    fn team() -> MatchTeam {
        let mut team = MatchTeam::selected(&[0; RECORD_LEN]);
        team.set_controls(TeamControls::Computer.into());
        for place in 0..LINE_UP_PLACES {
            team.set_player_number(place, u8::try_from(place).expect("a place"));
            team.set_position_and_face(place, DEFENDER);
        }
        team.set_position_and_face(0, 0);
        team.set_position_and_face(STARTERS, 0);
        team
    }

    /// `team`'s line-up order.
    fn order(team: &MatchTeam) -> Vec<u8> {
        (0..LINE_UP_PLACES)
            .map(|place| team.player_number(place))
            .collect()
    }

    #[test]
    fn a_computer_club_s_unavailable_starters_change_places_with_its_substitutes() {
        let mut fielded = team();
        // The keeper out: the substitute keeper (12th) in, though the 13th is fit.
        fielded.set_cards_injuries(0, INJURED);
        // Starter 3 out: the first fit outfield substitute in, the 13th (the 12th's place now
        // holds the injured keeper).
        fielded.set_cards_injuries(3, INJURED);
        // Starter 5 suspended: fit by card mode 0.
        fielded.set_cards_injuries(5, RED);
        let before = fielded.clone();
        let held =
            field_available(&mut fielded, StatusMode::Injuries, &ALL).expect("the computer's");
        let mut expected = order(&before);
        expected.swap(0, STARTERS);
        expected.swap(3, STARTERS + 1);
        assert_eq!(order(&fielded), expected);
        restore_order(&mut fielded, held);
        assert_eq!(fielded, before, "its order back");
        // By card mode 1 only the suspended one is out: the first fit outfield substitute in.
        let mut carded = before.clone();
        field_available(&mut carded, StatusMode::Cards, &ALL).expect("the computer's");
        assert_eq!(order(&carded)[5], u8::try_from(STARTERS + 1).expect("13th"));
    }

    #[test]
    fn a_starter_with_no_substitute_fit_stays_and_a_human_s_team_is_left() {
        let mut fielded = team();
        for place in 0..LINE_UP_PLACES {
            fielded.set_cards_injuries(place, INJURED);
        }
        let before = fielded.clone();
        assert!(field_available(&mut fielded, StatusMode::Injuries, &ALL).is_some());
        assert_eq!(fielded, before, "none fit");
        // With the keeper's substitute out, an outfield substitute goes in goal.
        let mut keeper_out = team();
        keeper_out.set_cards_injuries(0, INJURED);
        keeper_out.set_cards_injuries(STARTERS, INJURED);
        field_available(&mut keeper_out, StatusMode::Injuries, &ALL);
        assert_eq!(
            order(&keeper_out)[0],
            u8::try_from(STARTERS + 1).expect("13th")
        );
        let mut human = team();
        human.set_controls(0);
        human.set_cards_injuries(0, INJURED);
        let before = human.clone();
        assert_eq!(
            field_available(&mut human, StatusMode::Injuries, &ALL),
            None
        );
        assert_eq!(human, before);
        let neither = ModRules {
            cpu_cards: false,
            cpu_injuries: false,
            ..ALL
        };
        let mut computer = team();
        computer.set_cards_injuries(0, INJURED);
        assert_eq!(
            field_available(&mut computer, StatusMode::Injuries, &neither),
            None
        );
    }

    #[test]
    fn the_keepers_generator_is_xorshift32_seeded_from_the_game_s_generators() {
        let rng = Rng::default();
        let mut draws = KeeperDraws { seed: 1 };
        assert_eq!(draws.next(&rng), 270_369);
        assert_eq!(draws.seed, 270_369);
        let mut fresh = KeeperDraws::default();
        assert_eq!(fresh.next(&rng), 0x510C_4619, "from 0x9E3779B9");
        let mut moved = Rng::default();
        moved.primary.seed = 1;
        moved.secondary.xor_key = 1;
        let mut other = KeeperDraws::default();
        let mut expected = KeeperDraws {
            seed: 1 ^ (1 << (u8::BITS * 2 + SECOND_SHIFT)) ^ SEED_MIX,
        };
        assert_eq!(other.next(&moved), expected.next(&rng), "its states read");
    }

    #[test]
    fn a_keeper_is_injured_one_time_in_25_by_the_rules_and_the_game() {
        let rng = Rng::default();
        let roll = |status, computer, rules: &ModRules, game, seed| {
            let mut draws = KeeperDraws { seed };
            let mut roll = KeeperRoll {
                rules,
                game,
                draws: &mut draws,
                rng: &rng,
            };
            (keeper_injury(status, computer, &mut roll), draws.seed)
        };
        assert_eq!(
            roll(RED, false, &ALL, GameType::Career, INJURING_ONE).0,
            RED | OUT_ONE
        );
        assert_eq!(
            roll(0, false, &ALL, GameType::Career, INJURING_TWO).0,
            OUT_TWO
        );
        assert_eq!(
            roll(0, false, &ALL, GameType::Career, 1),
            (0, 270_369),
            "spared"
        );
        let off = ModRules {
            keeper_injuries: false,
            ..ALL
        };
        assert_eq!(
            roll(0, false, &off, GameType::Career, INJURING_ONE),
            (0, INJURING_ONE)
        );
        let no_cpu = ModRules {
            cpu_injuries: false,
            ..ALL
        };
        assert_eq!(roll(0, true, &no_cpu, GameType::Career, INJURING_ONE).0, 0);
        assert_eq!(
            roll(0, false, &no_cpu, GameType::Career, INJURING_ONE).0,
            OUT_ONE
        );
        assert_eq!(
            roll(0, true, &ALL, GameType::NoCompetition, INJURING_ONE).0,
            0,
            "the computer's in a friendly"
        );
        assert_eq!(
            roll(0, true, &ALL, GameType::Competition, INJURING_ONE).0,
            OUT_ONE
        );
        assert_eq!(
            roll(OUT_ONE, false, &ALL, GameType::Career, INJURING_ONE),
            (OUT_ONE, INJURING_ONE),
            "in a bucket: no draw"
        );
    }

    #[test]
    fn a_simulated_result_s_keeper_is_its_line_up_s_first() {
        let rng = Rng::default();
        let mut draws = KeeperDraws { seed: INJURING_ONE };
        let mut roll = KeeperRoll {
            rules: &ALL,
            game: GameType::Career,
            draws: &mut draws,
            rng: &rng,
        };
        let mut fielded = team();
        fielded.set_player_number(0, 3);
        keeper_after_sim(&mut fielded, true, &mut roll);
        assert_eq!(fielded.cards_injuries(3), 0, "a training game");
        keeper_after_sim(&mut fielded, false, &mut roll);
        assert_eq!(fielded.cards_injuries(3), OUT_ONE);
        let mut past = team();
        past.set_player_number(0, u8::try_from(LINE_UP_PLACES).expect("16"));
        let before = past.clone();
        roll.draws.seed = INJURING_ONE;
        keeper_after_sim(&mut past, false, &mut roll);
        assert_eq!((past, roll.draws.seed), (before, INJURING_ONE), "past 15");
    }

    #[test]
    fn a_day_counts_the_computer_s_clubs_down_alone() {
        let status = StatusRules {
            mode: StatusMode::Injuries,
            training: false,
            no_injuries_cards: false,
        };
        let mut human = team();
        human.set_controls(0);
        let mut selected = [team(), human];
        for team in &mut selected {
            team.set_cards_injuries(1, INJURED);
        }
        let mut rng = Rng::default();
        let neither = ModRules {
            cpu_cards: false,
            cpu_injuries: false,
            ..ALL
        };
        computer_day(&mut selected, &status, &neither, &mut rng).expect("counted");
        assert_eq!(selected[0].cards_injuries(1), INJURED, "neither kept");
        computer_day(&mut selected, &status, &ALL, &mut rng).expect("counted");
        assert_ne!(selected[0].cards_injuries(1), INJURED, "healed a step");
        assert_eq!(selected[1].cards_injuries(1), INJURED, "a human's");
    }
}
