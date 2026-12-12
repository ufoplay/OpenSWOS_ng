//! A career save's world career sections (docs/PLAN.md M8 #6k3d; upstream
//! src/save_format_json.c `SaveJson_WriteCareer`'s and `SaveJson_LoadCareer`'s `uefa_prizes`,
//! `ffp`, `cpu_replacements`, `squad_extras`, `b_team`, `world_rules`): the UEFA prizes paid,
//! financial fair play, the computer clubs' replacements, the players past their clubs' 16 gone
//! from them, the B team's call-ups, and the match rules a career keeps with the keepers'
//! generator, to and from the save's model. Every world but World 1996-97 writes them (the
//! caller's choice). Each loads over a save without it (upstream's `UefaPrize_LoadedWithout`,
//! `Ffp_LoadedWithout`, `CpuRepl_LoadedWithout`, `SquadExtras_Reset`, `BTeam_Reset`: none, off,
//! nobody); a world's rules a save leaves out are all on.

use openswos_career_save_resource::{
    BTeamCall as SavedCall, BTeamCalls as SavedCalls, CpuReplacements,
    DepartedPlayer as SavedDeparted, Ffp, SquadExtras, UefaPrizes, UsedSquad as SavedUsed,
    WorldRules,
};
use openswos_save_json_resource::SaveString;
use openswos_team_resource::PLAYER_NAME_LEN;

use crate::squads::{
    BTeamCall, BTeamCalls, Departed, DepartedPlayer, Name, Replacements, SquadsState, UsedSquad,
};
use crate::world_money::{FairPlay, MoneyState, PrizeState, Switch};
use openswos_sim::{KeeperDraws, ModRules};

/// The bytes upstream's loader reads a name into (`char nm[32]`, its NUL's included): a longer
/// name is none.
const NAME_BUFFER: usize = 32;

/// The match rules a career keeps (upstream `WorldRules_CareerLoaded`'s bits: CPU RED CARDS,
/// CPU INJURIES, GOALKEEPER INJURIES), its world's settings once loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CareerRules {
    /// CPU RED CARDS.
    pub cpu_cards: bool,
    /// CPU INJURIES.
    pub cpu_injuries: bool,
    /// GOALKEEPER INJURIES.
    pub keeper_injuries: bool,
}

impl CareerRules {
    /// Every rule on: a save without them (an older career's, as the Mod's).
    pub(crate) const ALL_ON: Self = Self {
        cpu_cards: true,
        cpu_injuries: true,
        keeper_injuries: true,
    };
}

/// The UEFA prizes paid `prizes` as the save's `uefa_prizes`.
#[must_use]
pub fn uefa_prizes(prizes: &PrizeState) -> UefaPrizes {
    let PrizeState {
        ok,
        cup,
        season,
        flags,
        wins,
        draws,
        stage,
        off,
    } = *prizes;
    UefaPrizes {
        ok: ok.0,
        cup,
        season,
        flags,
        wins,
        draws,
        stage,
        off: off.0,
    }
}

/// Financial fair play `fair_play` as the save's `ffp`.
#[must_use]
pub fn ffp(fair_play: &FairPlay) -> Ffp {
    let FairPlay {
        on,
        blocked,
        valid,
        income,
        last_income,
        fine,
        charges,
    } = *fair_play;
    Ffp {
        on: on.0,
        block: blocked.0,
        valid: valid.0,
        income,
        last_income,
        fine,
        charges,
    }
}

/// The club money's state of the save's `uefa_prizes` and `ffp` (each none: an older save's,
/// nothing paid, the rule off); the period's TV share unknown (upstream `WorldFinance_Loaded`).
#[must_use]
pub fn load_money(prizes: Option<&UefaPrizes>, ffp: Option<&Ffp>) -> MoneyState {
    let mut money = MoneyState::default();
    if let Some(&UefaPrizes {
        ok,
        cup,
        season,
        flags,
        wins,
        draws,
        stage,
        off,
    }) = prizes
    {
        money.prizes = PrizeState {
            ok: Switch(ok),
            cup,
            season,
            flags,
            wins,
            draws,
            stage,
            off: Switch(off),
        };
    }
    if let Some(&Ffp {
        on,
        block,
        valid,
        income,
        last_income,
        fine,
        charges,
    }) = ffp
    {
        money.fair_play = FairPlay {
            on: Switch(on),
            blocked: Switch(block),
            valid: Switch(valid),
            income,
            last_income,
            fine,
            charges,
        };
    }
    money
}

/// The computer clubs' replacements `replacements` as the save's `cpu_replacements`.
#[must_use]
pub fn cpu_replacements(replacements: &Replacements) -> CpuReplacements {
    CpuReplacements {
        from_squad: u8::from(replacements.from_squad),
        used: replacements
            .used()
            .iter()
            .map(|&UsedSquad { team, mask }| SavedUsed { team, mask })
            .collect(),
    }
}

/// The departed list `departed` as the save's `squad_extras`.
#[must_use]
pub fn squad_extras(departed: &Departed) -> SquadExtras {
    SquadExtras {
        ring: departed.ring(),
        left: departed
            .left()
            .iter()
            .map(|player| SavedDeparted {
                team: player.team,
                index: player.index,
                name: name_text(&player.name),
            })
            .collect(),
    }
}

/// The B team's call-ups `calls` as the save's `b_team`.
#[must_use]
pub fn b_team(calls: &BTeamCalls) -> SavedCalls {
    SavedCalls {
        called: calls
            .called()
            .iter()
            .map(|call| SavedCall {
                kind: call.kind,
                index: call.index,
                team: call.team,
                name: name_text(&call.name),
            })
            .collect(),
    }
}

/// The squads' state of the save's `cpu_replacements`, `squad_extras` and `b_team` (each none:
/// INVENTED and nobody used, nobody gone, nobody called): each list's first entries its storage
/// holds; an entry whose name upstream's loader does not read (empty, or past its buffer) none.
#[must_use]
pub fn load_squads(
    replacements: Option<&CpuReplacements>,
    extras: Option<&SquadExtras>,
    calls: Option<&SavedCalls>,
) -> SquadsState {
    SquadsState {
        departed: extras.map_or_else(Departed::default, |extras| {
            Departed::new(
                extras.ring,
                extras
                    .left
                    .iter()
                    .filter_map(|player| {
                        Some(DepartedPlayer {
                            team: player.team,
                            index: player.index,
                            name: saved_name(&player.name)?,
                        })
                    })
                    .collect(),
            )
        }),
        replacements: replacements.map_or_else(Replacements::default, |replacements| {
            Replacements::new(
                replacements.from_squad != 0,
                replacements
                    .used
                    .iter()
                    .map(|&SavedUsed { team, mask }| UsedSquad { team, mask })
                    .collect(),
            )
        }),
        b_team: calls.map_or_else(BTeamCalls::default, |calls| {
            BTeamCalls::new(
                calls
                    .called
                    .iter()
                    .filter_map(|call| {
                        Some(BTeamCall {
                            kind: call.kind,
                            index: call.index,
                            team: call.team,
                            name: saved_name(&call.name)?,
                        })
                    })
                    .collect(),
            )
        }),
    }
}

/// The world's match rules `rules` (those it plays now: each on while the world plays it and its
/// setting is on) and the keepers' generator `keepers` as the save's `world_rules`.
#[must_use]
pub fn world_rules(rules: &ModRules, keepers: &KeeperDraws) -> WorldRules {
    WorldRules {
        cpu_red_cards: u8::from(rules.cpu_cards),
        cpu_injuries: u8::from(rules.cpu_injuries),
        goalkeeper_injuries: u8::from(rules.keeper_injuries),
        // Faithful to the original: written signed, the Amiga's `long`.
        gk_seed: keepers.seed.cast_signed(),
    }
}

/// The keepers' generator of the save's `world_rules` (none: not seeded yet).
#[must_use]
pub fn load_keepers(saved: Option<&WorldRules>) -> KeeperDraws {
    KeeperDraws {
        seed: saved.map_or(0, |rules| rules.gk_seed.cast_unsigned()),
    }
}

/// The match rules the save's `world_rules` keeps (none: all on), each on unless 0.
#[must_use]
pub fn career_rules(saved: Option<&WorldRules>) -> CareerRules {
    saved.map_or(CareerRules::ALL_ON, |rules| CareerRules {
        cpu_cards: rules.cpu_red_cards != 0,
        cpu_injuries: rules.cpu_injuries != 0,
        keeper_injuries: rules.goalkeeper_injuries != 0,
    })
}

/// The match rules a loaded career plays (`WorldRules_CareerLoaded`): `rules`, its world's by
/// the player's settings, but in a world that plays them (`plays`) the career's own three its
/// save's, `career` ([`career_rules`]).
#[must_use]
pub fn loaded_rules(rules: ModRules, career: CareerRules, plays: bool) -> ModRules {
    if !plays {
        return rules;
    }
    let CareerRules {
        cpu_cards,
        cpu_injuries,
        keeper_injuries,
    } = career;
    ModRules {
        cpu_cards,
        cpu_injuries,
        keeper_injuries,
        ..rules
    }
}

/// A name's bytes up to its first NUL.
fn name_text(name: &Name) -> SaveString {
    let len = name
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(PLAYER_NAME_LEN);
    SaveString(name[..len].to_vec())
}

/// The name a save's `text` is (upstream's loader: none for an empty one or one past its
/// buffer; its bytes to its first NUL, at most [`PLAYER_NAME_LEN`] - 1, the rest 0).
fn saved_name(text: &SaveString) -> Option<Name> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() >= NAME_BUFFER {
        return None;
    }
    let mut name = [0; PLAYER_NAME_LEN];
    for (slot, &byte) in name[..PLAYER_NAME_LEN - 1]
        .iter_mut()
        .zip(bytes.iter().take_while(|&&byte| byte != 0))
    {
        *slot = byte;
    }
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name of `text`.
    fn name(text: &[u8]) -> Name {
        let mut name = [0; PLAYER_NAME_LEN];
        name[..text.len()].copy_from_slice(text);
        name
    }

    #[test]
    fn the_money_round_trips() {
        let money = MoneyState {
            prizes: PrizeState {
                ok: Switch(2),
                cup: 1,
                season: 3,
                flags: PrizeState::WON,
                wins: 4,
                draws: 5,
                stage: 1,
                off: Switch::ON,
            },
            fair_play: FairPlay {
                on: Switch::ON,
                blocked: Switch::OFF,
                valid: Switch::ON,
                income: -7,
                last_income: 8,
                fine: 9,
                charges: 10,
            },
            ..MoneyState::default()
        };
        let loaded = load_money(
            Some(&uefa_prizes(&money.prizes)),
            Some(&ffp(&money.fair_play)),
        );
        assert_eq!(loaded, money);
        assert_eq!(load_money(None, None), MoneyState::default());
    }

    #[test]
    fn the_squads_round_trip() {
        let squads = SquadsState {
            departed: Departed::new(
                3,
                vec![DepartedPlayer {
                    team: 0x0102,
                    index: 16,
                    name: name(b"A. PLAYER"),
                }],
            ),
            replacements: Replacements::new(true, vec![UsedSquad { team: 5, mask: 6 }]),
            b_team: BTeamCalls::new(vec![BTeamCall {
                kind: 1,
                index: 17,
                team: 0x0203,
                name: name(b"B. PLAYER"),
            }]),
        };
        let extras = squad_extras(&squads.departed);
        assert_eq!(extras.left[0].name, SaveString(b"A. PLAYER".to_vec()));
        let loaded = load_squads(
            Some(&cpu_replacements(&squads.replacements)),
            Some(&extras),
            Some(&b_team(&squads.b_team)),
        );
        assert_eq!(loaded, squads);
        assert_eq!(load_squads(None, None, None), SquadsState::default());
    }

    #[test]
    fn a_name_upstream_does_not_read_drops_its_entry() {
        let entry = |text: &[u8]| SavedDeparted {
            team: 1,
            index: 16,
            name: SaveString(text.to_vec()),
        };
        let extras = SquadExtras {
            ring: 300,
            left: vec![
                entry(b""),
                entry(&[b'X'; NAME_BUFFER]),
                entry(&[b'Y'; NAME_BUFFER - 1]),
                entry(b"AB\0CD"),
            ],
        };
        let departed = load_squads(None, Some(&extras), None).departed;
        assert_eq!(departed.ring(), 300 % 256);
        let names: Vec<Name> = departed.left().iter().map(|player| player.name).collect();
        assert_eq!(names, vec![name(&[b'Y'; PLAYER_NAME_LEN - 1]), name(b"AB")]);
    }

    #[test]
    fn the_rules_and_the_keepers_round_trip() {
        let rules = ModRules {
            stoppage: true,
            cpu_cards: true,
            cpu_injuries: false,
            keeper_injuries: true,
        };
        let keepers = KeeperDraws { seed: 0xFFFF_FFFE };
        let saved = world_rules(&rules, &keepers);
        assert_eq!(saved.gk_seed, -2);
        assert_eq!(load_keepers(Some(&saved)), keepers);
        assert_eq!(
            career_rules(Some(&saved)),
            CareerRules {
                cpu_cards: true,
                cpu_injuries: false,
                keeper_injuries: true,
            }
        );
        assert_eq!(career_rules(None), CareerRules::ALL_ON);
        let off = CareerRules {
            cpu_cards: false,
            cpu_injuries: false,
            keeper_injuries: true,
        };
        let settings = ModRules {
            stoppage: true,
            cpu_cards: true,
            cpu_injuries: true,
            keeper_injuries: false,
        };
        assert_eq!(
            loaded_rules(settings, off, true),
            ModRules {
                stoppage: true,
                cpu_cards: false,
                cpu_injuries: false,
                keeper_injuries: true,
            },
            "the career's three, the settings' stoppage"
        );
        assert_eq!(loaded_rules(ModRules::NONE, off, false), ModRules::NONE);
        assert_eq!(load_keepers(None), KeeperDraws::default());
    }
}
