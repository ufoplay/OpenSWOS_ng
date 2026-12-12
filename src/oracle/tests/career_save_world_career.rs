//! The career save's world career sections (M8 #6k3d; upstream src/save_format_json.c
//! `SaveJson_WriteCareer`, `SaveJson_LoadCareer`: `uefa_prizes`, `ffp`, `cpu_replacements`,
//! `squad_extras`, `b_team`, `world_rules`): ours' writer against upstream's over the same parts
//! in World 2026-27, ours' loader against upstream's of the same sections in upstream's save.
#![cfg(not(oracle_unavailable))]

use openswos_career_save_resource::{
    BTeamCall as SavedCall, BTeamCalls as SavedCalls, CareerSave, CareerSaveFormat,
    CpuReplacements, DepartedPlayer as SavedDeparted, Ffp, SquadExtras, UefaPrizes,
    UsedSquad as SavedUsed, WorldRules,
};
use openswos_common::{Exporter, Importer};
use openswos_core::career::save::world_career::{
    CareerRules, b_team, career_rules, cpu_replacements, ffp, load_keepers, load_money,
    load_squads, squad_extras, uefa_prizes, world_rules,
};
use openswos_core::career::squads::{
    BTeamCall, BTeamCalls, CALL_UPS_MAX, Departed, DepartedPlayer, Name, Replacements, SquadsState,
    UsedSquad,
};
use openswos_core::career::world_money::{FairPlay, MoneyState, PrizeState, Switch};
use openswos_core::sim::{KeeperDraws, ModRules};
use openswos_oracle::Oracle;
use openswos_oracle::b_team::CallRaw;
use openswos_oracle::squad_extras::DepartedRaw;
use openswos_oracle::world_career_save::WorldCareerParts;
use openswos_oracle::world_finance::{FairPlayRaw, PrizeRaw};
use openswos_save_json_resource::SaveString;
use openswos_team_resource::PLAYER_NAME_LEN;
use proptest::collection::vec;
use proptest::prelude::*;

/// The cases each property runs: each a whole save written or loaded.
const CASES: u32 = 64;

/// A list's entries a case holds at most.
const ENTRIES: usize = 10;

/// The clubs whose players a replacement used, at most (`CPU_REPL_CLUBS`).
const REPLACEMENT_CLUBS: usize = 64;

/// A name's longest a section holds (past upstream's buffer of 32).
const LONGEST_NAME: usize = 34;

/// The match rules' bits a career keeps (`WRULE_CPU_CARDS`, `WRULE_CPU_INJURIES`,
/// `WRULE_GK_INJURIES`).
const RULE_BITS: [u32; 3] = [1 << 1, 1 << 2, 1 << 3];

/// The rules' bits of `rules`.
fn bits(cpu_cards: bool, cpu_injuries: bool, keeper_injuries: bool) -> u32 {
    [cpu_cards, cpu_injuries, keeper_injuries]
        .iter()
        .zip(RULE_BITS)
        .filter(|&(&on, _)| on)
        .map(|(_, bit)| bit)
        .sum()
}

/// Our world's parts.
#[derive(Debug, Clone)]
struct Parts {
    /// The club money.
    money: MoneyState,
    /// The squads.
    squads: SquadsState,
    /// The rules the world plays.
    rules: ModRules,
    /// The keepers' generator.
    keepers: KeeperDraws,
}

/// Our money as upstream's.
fn money_raw(money: &MoneyState) -> (PrizeRaw, FairPlayRaw) {
    let prizes = money.prizes;
    let fair_play = money.fair_play;
    (
        PrizeRaw {
            ok: prizes.ok.0,
            cup: prizes.cup,
            season: prizes.season,
            flags: prizes.flags,
            wins: prizes.wins,
            draws: prizes.draws,
            stage: prizes.stage,
            off: prizes.off.0,
        },
        FairPlayRaw {
            on: fair_play.on.0,
            block: fair_play.blocked.0,
            valid: fair_play.valid.0,
            income: fair_play.income,
            last_income: fair_play.last_income,
            fine: fair_play.fine,
            charges: fair_play.charges,
        },
    )
}

/// Our parts as upstream's, the rules' bits `rules`.
fn setup(money: &MoneyState, squads: &SquadsState, rules: u32, seed: u32) -> WorldCareerParts {
    let (prizes, fair_play) = money_raw(money);
    WorldCareerParts {
        prizes,
        fair_play,
        from_squad: squads.replacements.from_squad,
        used: squads
            .replacements
            .used()
            .iter()
            .map(|used| (used.team, used.mask))
            .collect(),
        departed: DepartedRaw {
            ring: squads.departed.ring(),
            left: squads
                .departed
                .left()
                .iter()
                .map(|player| (player.team, player.index, player.name))
                .collect(),
        },
        calls: squads
            .b_team
            .called()
            .iter()
            .map(|call| CallRaw {
                kind: call.kind,
                index: call.index,
                team: call.team,
                name: call.name,
            })
            .collect(),
        rules: Some(rules),
        keeper_seed: seed,
    }
}

/// A name: printable bytes, its last 0.
fn name() -> impl Strategy<Value = Name> {
    vec(0x20..=0x7Eu8, 0..PLAYER_NAME_LEN).prop_map(|bytes| {
        let mut name = [0; PLAYER_NAME_LEN];
        name[..bytes.len()].copy_from_slice(&bytes);
        name
    })
}

/// Our squads: anything.
fn squads() -> impl Strategy<Value = SquadsState> {
    (
        any::<u16>(),
        vec((any::<u16>(), any::<u8>(), name()), 0..=ENTRIES),
        any::<bool>(),
        vec(any::<[u16; 2]>(), 0..=ENTRIES),
        vec((any::<[u8; 2]>(), any::<u16>(), name()), 0..=CALL_UPS_MAX),
    )
        .prop_map(|(ring, left, from_squad, used, called)| SquadsState {
            departed: Departed::new(
                ring,
                left.into_iter()
                    .map(|(team, index, name)| DepartedPlayer { team, index, name })
                    .collect(),
            ),
            replacements: Replacements::new(
                from_squad,
                used.into_iter()
                    .map(|[team, mask]| UsedSquad { team, mask })
                    .collect(),
            ),
            b_team: BTeamCalls::new(
                called
                    .into_iter()
                    .map(|([kind, index], team, name)| BTeamCall {
                        kind,
                        index,
                        team,
                        name,
                    })
                    .collect(),
            ),
        })
}

/// Our money: anything saved.
fn money() -> impl Strategy<Value = MoneyState> {
    (any::<[u8; 11]>(), any::<[i32; 3]>(), any::<u16>()).prop_map(
        |(
            [
                ok,
                cup,
                season,
                flags,
                wins,
                draws,
                stage,
                off,
                on,
                blocked,
                valid,
            ],
            [income, last_income, fine],
            charges,
        )| MoneyState {
            prizes: PrizeState {
                ok: Switch(ok),
                cup,
                season,
                flags,
                wins,
                draws,
                stage,
                off: Switch(off),
            },
            fair_play: FairPlay {
                on: Switch(on),
                blocked: Switch(blocked),
                valid: Switch(valid),
                income,
                last_income,
                fine,
                charges,
            },
            ..MoneyState::default()
        },
    )
}

/// Our parts: anything.
fn parts() -> impl Strategy<Value = Parts> {
    (money(), squads(), any::<[bool; 4]>(), any::<u32>()).prop_map(
        |(money, squads, [stoppage, cpu_cards, cpu_injuries, keeper_injuries], seed)| Parts {
            money,
            squads,
            rules: ModRules {
                stoppage,
                cpu_cards,
                cpu_injuries,
                keeper_injuries,
            },
            keepers: KeeperDraws { seed },
        },
    )
}

/// A section's name: printable, of any length up to past upstream's buffer.
fn saved_name() -> impl Strategy<Value = SaveString> {
    vec(0x20..=0x7Eu8, 0..=LONGEST_NAME).prop_map(SaveString)
}

/// The sections a save holds.
type Sections = (
    Option<UefaPrizes>,
    Option<Ffp>,
    Option<CpuReplacements>,
    Option<SquadExtras>,
    Option<SavedCalls>,
    Option<WorldRules>,
);

/// The sections of `save`.
fn sections_of(save: &CareerSave) -> Sections {
    (
        save.uefa_prizes,
        save.ffp,
        save.cpu_replacements.clone(),
        save.squad_extras.clone(),
        save.b_team.clone(),
        save.world_rules,
    )
}

/// The sections, anything: lists past their storage now and then.
fn sections() -> impl Strategy<Value = Sections> {
    (
        proptest::option::of(any::<[u8; 8]>().prop_map(
            |[ok, cup, season, flags, wins, draws, stage, off]| UefaPrizes {
                ok,
                cup,
                season,
                flags,
                wins,
                draws,
                stage,
                off,
            },
        )),
        proptest::option::of(
            (any::<[u8; 3]>(), any::<[i32; 3]>(), any::<u16>()).prop_map(
                |([on, block, valid], [income, last_income, fine], charges)| Ffp {
                    on,
                    block,
                    valid,
                    income,
                    last_income,
                    fine,
                    charges,
                },
            ),
        ),
        proptest::option::of(
            (
                any::<u8>(),
                vec(any::<[u16; 2]>(), 0..=REPLACEMENT_CLUBS + 2),
            )
                .prop_map(|(from_squad, used)| CpuReplacements {
                    from_squad,
                    used: used
                        .into_iter()
                        .map(|[team, mask]| SavedUsed { team, mask })
                        .collect(),
                }),
        ),
        proptest::option::of(
            (
                any::<u16>(),
                vec((any::<u16>(), any::<u8>(), saved_name()), 0..=ENTRIES),
            )
                .prop_map(|(ring, left)| SquadExtras {
                    ring,
                    left: left
                        .into_iter()
                        .map(|(team, index, name)| SavedDeparted { team, index, name })
                        .collect(),
                }),
        ),
        proptest::option::of(
            vec(
                (any::<[u8; 2]>(), any::<u16>(), saved_name()),
                0..=CALL_UPS_MAX + 2,
            )
            .prop_map(|called| SavedCalls {
                called: called
                    .into_iter()
                    .map(|([kind, index], team, name)| SavedCall {
                        kind,
                        index,
                        team,
                        name,
                    })
                    .collect(),
            }),
        ),
        proptest::option::of((any::<[u8; 3]>(), any::<i32>()).prop_map(
            |([cpu_red_cards, cpu_injuries, goalkeeper_injuries], gk_seed)| WorldRules {
                cpu_red_cards,
                cpu_injuries,
                goalkeeper_injuries,
                gk_seed,
            },
        )),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    #[test]
    fn ours_saves_the_world_career_as_upstream(parts in parts()) {
        let mut oracle = Oracle::lock();
        let rules = &parts.rules;
        let bytes = oracle
            .write_world_career_save(&setup(
                &parts.money,
                &parts.squads,
                bits(rules.cpu_cards, rules.cpu_injuries, rules.keeper_injuries),
                parts.keepers.seed,
            ))
            .expect("written");
        let save = CareerSaveFormat::import(&bytes).expect("a career save");
        let ours = (
            Some(uefa_prizes(&parts.money.prizes)),
            Some(ffp(&parts.money.fair_play)),
            Some(cpu_replacements(&parts.squads.replacements)),
            Some(squad_extras(&parts.squads.departed)),
            Some(b_team(&parts.squads.b_team)),
            Some(world_rules(&parts.rules, &parts.keepers)),
        );
        prop_assert_eq!(sections_of(&save), ours);
    }

    #[test]
    fn ours_loads_the_world_career_as_upstream(sections in sections()) {
        let mut oracle = Oracle::lock();
        let written = oracle.write_career_save().expect("written");
        let mut save = CareerSaveFormat::import(&written).expect("a career save");
        (
            save.uefa_prizes,
            save.ffp,
            save.cpu_replacements,
            save.squad_extras,
            save.b_team,
            save.world_rules,
        ) = sections.clone();
        let bytes = CareerSaveFormat::export(&save).expect("written back");
        let (result, mut theirs) = oracle.load_world_career_save(&bytes).expect("loaded");
        prop_assert_eq!(result, 0, "upstream's load");
        let (prizes, fair_play, replacements, extras, calls, rules) = sections;
        let CareerRules {
            cpu_cards,
            cpu_injuries,
            keeper_injuries,
        } = career_rules(rules.as_ref());
        let ours = setup(
            &load_money(prizes.as_ref(), fair_play.as_ref()),
            &load_squads(replacements.as_ref(), extras.as_ref(), calls.as_ref()),
            bits(cpu_cards, cpu_injuries, keeper_injuries),
            load_keepers(rules.as_ref()).seed,
        );
        // (a save without them: every rule on, as `WorldRules_CareerLoaded` takes no bits)
        theirs.rules = Some(theirs.rules.unwrap_or_else(|| bits(true, true, true)));
        prop_assert_eq!(theirs, ours);
    }
}
