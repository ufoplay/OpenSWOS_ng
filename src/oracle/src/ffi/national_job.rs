//! Upstream's golden careers' national coach (`SWOS_TEST_NATIONAL_JOB`, a test switch of its SDL
//! build: src/job_offers.c, src/career_status.c): the switch upstream reads from the process's
//! environment, its offer made once (`s_testNationalOffered`, static).

use std::ffi::c_void;

use crate::career::NationalSwitch;

/// The switch's variable.
const SWITCH: &str = "SWOS_TEST_NATIONAL_JOB";

/// The switch's value (any: upstream asks whether it is set).
const ON: &str = "1";

unsafe extern "C" {
    /// The address of `s_testNationalOffered` (`int32_t`).
    #[link_name = "oracle_static_job_offers_s_testNationalOffered"]
    fn offered_flag() -> *mut c_void;
}

/// The switch set as `switch` says: on, its offer made or not, or off.
pub(crate) fn set(switch: NationalSwitch) {
    let (on, offered) = match switch {
        NationalSwitch::Off => (false, false),
        NationalSwitch::Waiting => (true, false),
        NationalSwitch::Offered => (true, true),
    };
    // SAFETY: the lock's holder alone runs upstream, which reads the variable; the flag's
    // accessor gives its address, an `int32_t`.
    unsafe {
        if on {
            std::env::set_var(SWITCH, ON);
        } else {
            std::env::remove_var(SWITCH);
        }
        offered_flag().cast::<i32>().write(i32::from(offered));
    }
}

/// The switch as upstream has it.
pub(crate) fn switch() -> NationalSwitch {
    // SAFETY: a read of the flag, an `int32_t`, at the accessor's address.
    let offered = unsafe { offered_flag().cast::<i32>().read() != 0 };
    match (std::env::var_os(SWITCH), offered) {
        (None, _) => NationalSwitch::Off,
        (Some(_), false) => NationalSwitch::Waiting,
        (Some(_), true) => NationalSwitch::Offered,
    }
}

/// The switch off.
pub(crate) fn reset() {
    set(NationalSwitch::Off);
}
