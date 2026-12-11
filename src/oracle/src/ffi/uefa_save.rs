//! src/save_format_json.c's UEFA sections (M8 #6k3c: `uefa_coef`, `uefa_qualifying`):
//! upstream's career save writer over the oracle's career globals with the coefficients and
//! qualifying state a test writes (src/uefa_coef.c's `g_uefaCoef`, `g_uqState`), and its
//! loader's read back; both zero before and after.

use super::bindings::uefa_access_c as access;
use super::bindings::uefa_coef_c as coef;
use super::{save, uefa_access, uefa_coef};
use crate::uefa_access::QualState;
use crate::uefa_coef::CoefState;
use crate::uefa_save::UefaParts;

/// `qualifying` written as `g_uqState`.
fn write_qualifying(qualifying: &QualState) {
    let state = uefa_access::write_state(qualifying);
    // SAFETY: a plain write of a global the lock's holder owns; `g_uqState` is the uefa_access
    // unit's `uq_state`.
    unsafe {
        (&raw mut coef::g_uqState)
            .cast::<access::uq_state>()
            .write(*state);
    }
}

/// Both zero.
fn clear() {
    uefa_coef::write_state(&CoefState::default());
    write_qualifying(&QualState::default());
}

/// See [`crate::Oracle::write_uefa_save`].
pub(crate) fn write(parts: &UefaParts) -> Result<Vec<u8>, i16> {
    clear();
    uefa_coef::write_state(&parts.coef);
    write_qualifying(&parts.qualifying);
    let bytes = save::write_career();
    clear();
    bytes
}

/// See [`crate::Oracle::load_uefa_save`].
pub(crate) fn load(bytes: &[u8]) -> Result<(i16, UefaParts), u16> {
    clear();
    let result = save::load_career(bytes);
    // SAFETY: a plain read of a global the lock's holder owns; `g_uqState` is the uefa_access
    // unit's `uq_state`.
    let qualifying = unsafe {
        uefa_access::read_state(&*(&raw const coef::g_uqState).cast::<access::uq_state>())
    };
    let parts = UefaParts {
        coef: uefa_coef::read_state(),
        qualifying,
    };
    clear();
    result.map(|result| (result, parts))
}
