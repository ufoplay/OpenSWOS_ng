//! src/save_format_json.c's continental cups' sections (M8 #6k3b: `conti_holders`,
//! `conti_edition`): upstream's career save writer over the oracle's career globals with the
//! cups' holders and edition a test writes (src/world_conti.c's `CT_ST`, `CT_ED`; the oracle's
//! `g_contiMainCup`), and its loader's read back; the engine reset before and after (the
//! loader's `Conti_Reset`, stubbed, leaves them as they are).

use super::{conti, save};
use crate::conti::ContiState;
use crate::conti_save::ContiParts;

/// The engine as a process starts, the main cup 0.
fn clear() {
    conti::reset();
    // SAFETY: a plain write of a global the lock's holder owns.
    unsafe { save::g_contiMainCup = 0 };
}

/// `parts` written.
fn set(parts: &ContiParts) {
    // SAFETY: plain writes of globals the lock's holder owns.
    unsafe {
        conti::write_holders(&ContiState {
            holders_mark: parts.holders_mark,
            season: parts.season,
            hold: parts.hold.clone(),
            ..ContiState::default()
        });
        conti::write_edition(&parts.edition);
        save::g_contiMainCup = parts.main_cup;
    }
}

/// The parts now.
fn read() -> ContiParts {
    let state = conti::read();
    ContiParts {
        holders_mark: state.holders_mark,
        season: state.season,
        hold: state.hold,
        edition: state.edition,
        // SAFETY: a plain read of a global the lock's holder owns.
        main_cup: unsafe { save::g_contiMainCup },
    }
}

/// See [`crate::Oracle::write_conti_save`].
pub(crate) fn write(parts: &ContiParts) -> Result<Vec<u8>, i16> {
    clear();
    set(parts);
    let bytes = save::write_career();
    clear();
    bytes
}

/// See [`crate::Oracle::load_conti_save`].
pub(crate) fn load(bytes: &[u8]) -> Result<(i16, ContiParts), u16> {
    clear();
    let result = save::load_career(bytes);
    let parts = read();
    clear();
    result.map(|result| (result, parts))
}
