//! The golden careers' autopilot's national call-ups (src/career_autopilot.c `national_callups`,
//! static, through src/mod_career.c `ModApi_CallUpPlayer` and src/menus.c
//! `Career_ShowAddInternationalPlayerDialog`): the hub it draws again after them the view's.

use std::ffi::c_void;

use super::stubs;

/// A career's game type (`GAME_TYPE_CAREER`).
const CAREER: u16 = 4;

unsafe extern "C" {
    /// The address of `national_callups` (`int32_t(void)`, static).
    #[link_name = "oracle_static_career_autopilot_national_callups"]
    fn national_callups() -> *const c_void;
}

/// The hub drawn again (src/menus.c `ContestMenuOnReturn`, as src/career_autopilot.c calls it):
/// the view's, nothing here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_ContestMenuOnReturn() {}

/// The hub's national coach's buttons (src/menus.c `SetNationalSelectorButtons`, as
/// src/career_autopilot.c calls it): the view's, nothing here.
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn upstream_SetNationalSelectorButtons() {}

/// Whether the world has a team file of country `country` (src/data_json.c
/// `DataJson_CountryHasTeamFile`): the test's world files' ([`stubs::WORLD_FILES`]).
#[unsafe(no_mangle)]
pub(crate) extern "C-unwind" fn DataJson_CountryHasTeamFile(country: i32) -> i32 {
    let files = stubs::WORLD_FILES.lock().expect("the files");
    i32::from(
        files
            .iter()
            .any(|(number, _)| i32::from(*number) == country),
    )
}

/// Upstream's autopilot's national call-ups on the career's globals, a career's game, its teams
/// upstream's `GetTeamPointer`'s: whether it called some up; or its halt.
pub(crate) fn national_call_ups() -> Result<bool, u16> {
    // SAFETY: the lock's holder's globals set, then upstream's function on them, then reset; the
    // accessor's address is `national_callups`' (`int32_t(void)`).
    unsafe {
        let game = stubs::_gameType;
        stubs::_gameType = CAREER;
        stubs::CAREER_TEAMS = true;
        let call: unsafe extern "C-unwind" fn() -> i32 = std::mem::transmute(national_callups());
        let mut called = false;
        let halt = super::halting(|| called = call() != 0);
        stubs::CAREER_TEAMS = false;
        stubs::_gameType = game;
        halt.map(|()| called)
    }
}

/// The never reached stubs kept in the link.
pub(crate) fn keep_unreached() {
    use std::hint::black_box;
    black_box(unreached::Asset_PromptInsertSaveDiskDf0 as extern "C-unwind" fn() -> !);
    black_box(unreached::ContiView_Available as extern "C-unwind" fn() -> !);
    black_box(unreached::ContiView_CupName as extern "C-unwind" fn() -> !);
    black_box(unreached::ContiView_CupsOfContinent as extern "C-unwind" fn() -> !);
    black_box(unreached::ContiView_ShowCup as extern "C-unwind" fn() -> !);
    black_box(unreached::ModComps_Choose as extern "C-unwind" fn() -> !);
    black_box(unreached::ModComps_RowLabel as extern "C-unwind" fn() -> !);
    black_box(unreached::TeamPacks_Chosen as extern "C-unwind" fn() -> !);
    black_box(unreached::World_ContinentCountries as extern "C-unwind" fn() -> !);
    black_box(&raw const unreached::_chooseTeamsFriendlyMenu);
    black_box(&raw const unreached::_chooseTeamsFriendlyMenu2);
    black_box(&raw const unreached::_chooseTeamsMenu);
    black_box(&raw const unreached::_selectTeamsMenu);
    black_box(&raw const unreached::_viewSquadMenu);
}

/// What the call-up's dialog reaches besides a mod's pick (src/menus.c
/// `Career_ShowAddInternationalPlayerDialog`'s team choosing, `ChooseTeamsDialog`'s screens and
/// their helpers): never reached by the autopilot's pick, none of them the oracle's.
mod unreached {
    /// The menus' screens' packed data (src/menu_data.c): none.
    macro_rules! screens {
        ($($name:ident),* $(,)?) => {
            $(
                #[unsafe(no_mangle)]
                #[allow(non_upper_case_globals, reason = "upstream's symbol")]
                pub(crate) static mut $name: [u8; 1] = [0];
            )*
        };
    }

    screens!(
        _chooseTeamsFriendlyMenu,
        _chooseTeamsFriendlyMenu2,
        _chooseTeamsMenu,
        _selectTeamsMenu,
        _viewSquadMenu,
    );

    /// Functions a team's choice reaches: never reached here.
    macro_rules! unreached {
        ($($name:ident),* $(,)?) => {
            $(
                #[unsafe(no_mangle)]
                pub(crate) extern "C-unwind" fn $name() -> ! {
                    unreachable!(concat!(stringify!($name), ": a team's choice, not the oracle's"))
                }
            )*
        };
    }

    unreached!(
        Asset_PromptInsertSaveDiskDf0,
        ContiView_Available,
        ContiView_CupName,
        ContiView_CupsOfContinent,
        ContiView_ShowCup,
        ModComps_Choose,
        ModComps_RowLabel,
        TeamPacks_Chosen,
        World_ContinentCountries,
    );
}
