//! src/save_format_json.c's world career sections (M8 #6k3d: `uefa_prizes`, `ffp`,
//! `cpu_replacements`, `squad_extras`, `b_team`, `world_rules`): upstream's career save writer
//! over the oracle's career globals with the parts a test writes (src/world_finance.c's
//! `g_uefaPrize`, `g_ffp`; src/cpu_repl.c's `g_cpuRepl`; src/squad_extras.c's `g_sqx`;
//! src/bteam.c's `g_bteam`; src/world_rules.c's `g_gkInjurySeed`, `WorldRules_CareerBits`
//! answering the test's), in World 2026-27 (`World_Current` answering it), and its loader's
//! parts read back (`WorldRules_CareerLoaded`'s call kept); the parts zero before and after (the
//! loader's resets, stubbed, leave them as they are).

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use super::bindings::cpu_repl_c as replacements;
use super::bindings::world_rules_c as rules;
use super::{b_team, save, squad_extras, stubs, world_finance};
use crate::squad_extras::DepartedRaw;
use crate::world_career_save::WorldCareerParts;
use crate::world_finance::FinanceState;

/// The parts zero, no rule's bit, no load's rules kept.
fn clear() {
    world_finance::write_state(&FinanceState::default());
    squad_extras::write_used(false, &[]);
    squad_extras::write_departed(&DepartedRaw::default());
    b_team::write_calls(&[]);
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { rules::g_gkInjurySeed = 0 };
    save::RULE_BITS.store(0, Ordering::Relaxed);
    *save::LOADED_RULES
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = None;
}

/// See [`crate::Oracle::write_world_career_save`].
pub(crate) fn write(parts: &WorldCareerParts) -> Result<Vec<u8>, i16> {
    clear();
    world_finance::write_state(&FinanceState {
        prizes: parts.prizes,
        fair_play: parts.fair_play,
        ..FinanceState::default()
    });
    squad_extras::write_used(parts.from_squad, &parts.used);
    squad_extras::write_departed(&parts.departed);
    b_team::write_calls(&parts.calls);
    save::RULE_BITS.store(parts.rules.unwrap_or(0), Ordering::Relaxed);
    // SAFETY: plain reads and writes of globals the lock's holder owns, the world put back after.
    let world = unsafe {
        rules::g_gkInjurySeed = parts.keeper_seed;
        let world = stubs::WORLD;
        stubs::WORLD = stubs::WORLD_2627;
        world
    };
    let bytes = save::write_career();
    // SAFETY: as above.
    unsafe { stubs::WORLD = world };
    clear();
    bytes
}

/// See [`crate::Oracle::load_world_career_save`].
pub(crate) fn load(bytes: &[u8]) -> Result<(i16, WorldCareerParts), u16> {
    clear();
    let result = save::load_career(bytes);
    let finance = world_finance::read_state();
    let loaded = save::LOADED_RULES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let parts = WorldCareerParts {
        prizes: finance.prizes,
        fair_play: finance.fair_play,
        // SAFETY: a plain read of a global the lock's holder owns.
        from_squad: unsafe { replacements::g_cpuRepl.fromSquad } != 0,
        used: squad_extras::read_used(),
        departed: squad_extras::read_departed(),
        calls: b_team::read_calls(),
        rules: loaded.and_then(|(have, bits)| (have != 0).then_some(bits)),
        // SAFETY: a plain read of a global the lock's holder owns.
        keeper_seed: unsafe { rules::g_gkInjurySeed },
    };
    clear();
    result.map(|result| (result, parts))
}
