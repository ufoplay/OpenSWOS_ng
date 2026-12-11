//! A classic world's baked install (upstream src/world_data_8485.c, Europe 1984-85: its
//! countries' clubs over 96/97's, its European cups as knockouts, its national competitions),
//! and what it leaves, for `world_extract`'s completion (`tables::world_8485`). As World
//! 2026-27's, the install writes 96/97's tables for good: the caller runs it once a process.

use std::ffi::CStr;

use openswos_world_rules_resource::{CompetitionCycle, CycleGroup, NationalCompetitions};

use super::bindings::{
    competition_data_c, world_cups_c, world_data_8485_c as world_8485, world_data_c, world_europe_c,
};
use super::stubs;
use super::tables::{
    TEAM_FILES, baked_groups, benches_of_none, country, cup_record, national, schedules,
    team_file_bases, tournament_record, world_cups_at,
};
use crate::tables::{
    BakedGroups, BakedKnockouts, BakedNationalCycle, BakedNationalGroup, BakedNationals,
    BakedWorld, InstallError, NationalInstall,
};

/// What ends a world's season's countries.
const END_OF_COUNTRIES: u8 = 0xFF;

/// The European cups a classic world plays as knockouts: the Champions', Cup Winners' and UEFA
/// Cup's (include/world_europe.h `WorldEuropeKO.cup[3]`).
const KNOCKOUT_CUPS: usize = 3;

/// A cycle's qualifying groups, each competition's (include/world_nationals.h
/// `WorldNatCycle.wcq[8]`, `ecq[8]`).
const CYCLE_GROUPS: usize = 8;

/// Europe 1984-85's baked install over 96/97's tables (upstream src/world_data_8485.c
/// `WorldData8485_InstallBaked`, run as `World_InstallBaked` runs it at start-up), then its cups
/// into their countries' tables (src/world_cups.c `WorldCups_Install`) and its national
/// competitions' (src/world_nationals.c `WorldNationals_Install`), as the front end's start runs
/// them (over the compiled national teams: the world has no file of them), and what the baked
/// install leaves: the team files' bases, the countries' table, the accessors' answers.
///
/// # Errors
///
/// Upstream's halt's reason, or [`InstallError::Unread`] for a table of the world's this does
/// not read (every one World 2026-27's alone has).
pub(crate) fn install_world_8485() -> Result<BakedWorld, InstallError> {
    // SAFETY: a plain write to a global the lock's holder owns: from now on the world played.
    unsafe { stubs::WORLD = stubs::WORLD_8485 };
    super::tables::point_at_original_schedules();
    // SAFETY: the installs write upstream's tables within their sizes; their externs are the
    // compiled data's and the stubs.
    super::halting(|| unsafe { world_8485::WorldData8485_InstallBaked() })
        .map_err(InstallError::Halted)?;
    unread()?;
    let countries = (0..=u8::MAX)
        .filter_map(|number| country(usize::from(number)).map(|entry| (number, entry)))
        .collect();
    // SAFETY: the accessors answer their static tables, or null: the season's list ended by its
    // end byte, read up to a team file's worth of numbers; each team file's path a NUL-ended
    // static string.
    let (season_countries, second_files, country_team_files, squad_numbers, cups) = unsafe {
        let list = world_8485::WorldData8485_SeasonCountries();
        let season = if list.is_null() {
            Vec::new()
        } else {
            (0..TEAM_FILES)
                .map(|index| list.add(index).read())
                .take_while(|&country| country != END_OF_COUNTRIES)
                .collect()
        };
        let second_files = (0..=u8::MAX)
            .filter_map(|country| {
                let file = world_8485::WorldData8485_SecondFile(country);
                (file != 0).then_some((country, file))
            })
            .collect();
        let team_files = (0..=u8::MAX)
            .filter_map(|number| {
                let path = world_8485::WorldData8485_CountryTeamFile(number);
                (!path.is_null()).then(|| {
                    let path = CStr::from_ptr(path).to_string_lossy().into_owned();
                    (number, path)
                })
            })
            .collect();
        let mut count = 0;
        let cups = world_8485::WorldData8485_Cups(&raw mut count);
        (
            season,
            second_files,
            team_files,
            world_8485::WorldData8485_SquadNumbers() != 0,
            world_cups_at(cups.cast(), count),
        )
    };
    // SAFETY: the accessors answer their static tables, or null; the bindings' structs are
    // upstream's same ones.
    let (cup_clubs, europe_knockouts, nationals) = unsafe {
        (
            cup_clubs(|country| world_8485::WorldData8485_CupClubs(country).cast()),
            knockouts(world_8485::WorldData8485_EuropeKnockouts().cast()),
            nationals(world_8485::WorldData8485_Nationals().cast()),
        )
    };
    // The front end's next steps (src/frontend.c `FrontEndPreLoopSetup`): the world's cups into
    // their countries' tables (`WorldCups_Install`), then its national competitions'.
    // SAFETY: the install writes upstream's tables within their sizes; `World_Cups` answers the
    // world's static table.
    super::halting(|| unsafe { world_cups_c::upstream_WorldCups_Install() })
        .map_err(InstallError::Halted)?;
    let nationals = match nationals {
        Some(nationals) => {
            // SAFETY: the install writes upstream's tables within their sizes.
            super::halting(|| unsafe {
                super::bindings::world_nationals_c::WorldNationals_Install()
            })
            .map_err(InstallError::Halted)?;
            Some((nationals, national_install()))
        }
        None => None,
    };
    Ok(BakedWorld {
        bases: team_file_bases().to_vec(),
        countries,
        season_countries,
        second_files,
        country_team_files,
        squad_numbers,
        schedules: schedules(),
        // SAFETY: a plain read of a global the lock's holder owns.
        league_phases: unsafe { stubs::LEAGUE_PHASES },
        league_phase_cups: Vec::new(),
        cups,
        league_splits: Vec::new(),
        league_playoffs: Vec::new(),
        promedio: Vec::new(),
        league_groups: Vec::new(),
        team_pools: Vec::new(),
        uefa_seeds: None,
        // World 2026-27's alone (src/long_bench.c `world_benches`).
        benches: benches_of_none(),
        level_cup: None,
        super_cups: Vec::new(),
        states: Vec::new(),
        conti: None,
        cup_clubs,
        europe_knockouts,
        nationals,
    })
}

/// The world's tables this reading leaves empty are: none of World 2026-27's own (its league
/// phases, splits, play-offs, promedio, groups, pools, UEFA seeds, level cup, Super Cups,
/// states, other confederations' cups).
fn unread() -> Result<(), InstallError> {
    let mut count = 0;
    let mut places = std::ptr::null();
    // SAFETY: the accessors write their counts and answer their static tables, or null.
    let held = unsafe {
        [
            (
                "league phases",
                !world_8485::WorldData8485_LeaguePhaseCups(&raw mut places, &raw mut count)
                    .is_null(),
            ),
            (
                "league splits",
                !world_8485::WorldData8485_LeagueSplits(&raw mut count).is_null() && count > 0,
            ),
            (
                "league play-offs",
                !world_8485::WorldData8485_LeaguePlayoffs(&raw mut count).is_null() && count > 0,
            ),
            (
                "league groups",
                !world_8485::WorldData8485_LeagueGroups(&raw mut count).is_null() && count > 0,
            ),
            (
                "team pools",
                !world_8485::WorldData8485_TeamPools(&raw mut count).is_null() && count > 0,
            ),
            (
                "UEFA seeds",
                !world_8485::WorldData8485_UefaSeeds().is_null(),
            ),
            ("level cup", !world_8485::WorldData8485_CupD().is_null()),
            (
                "Super Cups",
                !world_8485::WorldData8485_SuperCups(&raw mut count).is_null() && count > 0,
            ),
            (
                "other confederations' spec",
                !world_8485::WorldData8485_ContiSpec().is_null(),
            ),
            (
                "other confederations' cups",
                !world_8485::WorldData8485_ContiCups(&raw mut count).is_null() && count > 0,
            ),
        ]
    };
    if let Some(&(table, _)) = held.iter().find(|&&(_, held)| held) {
        return Err(InstallError::Unread(table));
    }
    for country in 0..=u8::MAX {
        // SAFETY: as above.
        let (states, promedio) = unsafe {
            (
                !world_8485::WorldData8485_States(country).is_null(),
                !world_8485::WorldData8485_Promedio(country, &raw mut count).is_null() && count > 0,
            )
        };
        if states {
            return Err(InstallError::Unread("states"));
        }
        if promedio {
            return Err(InstallError::Unread("promedio"));
        }
    }
    Ok(())
}

/// Each country's cup clubs `of` answers (`World_CupClubs`), by country.
///
/// # Safety
///
/// `of` answers a country's static groups, or null.
pub(crate) unsafe fn cup_clubs(
    of: impl Fn(u16) -> *const world_data_c::LeagueGroups,
) -> Vec<BakedGroups> {
    (0..=u16::from(u8::MAX))
        .filter_map(|country| {
            let groups = of(country);
            // SAFETY: the caller's.
            (!groups.is_null()).then(|| unsafe { baked_groups(&groups.read()) })
        })
        .collect()
}

/// The European cups as knockouts at `knockouts` (`World_EuropeKnockouts`), none for null.
///
/// # Safety
///
/// `knockouts` is null, or a world's static table: its three records each a struct holding
/// its `teams` clubs from its seed list on, its `count` places.
pub(crate) unsafe fn knockouts(
    knockouts: *const world_data_c::WorldEuropeKO,
) -> Option<BakedKnockouts> {
    if knockouts.is_null() {
        return None;
    }
    // SAFETY: the caller's.
    unsafe {
        let table = knockouts.read();
        let cups = table.cup[..KNOCKOUT_CUPS]
            .iter()
            .map(|&record| {
                let teams = record.read_unaligned().header.teams;
                cup_record(record, usize::try_from(teams).unwrap_or_default())
            })
            .collect();
        let places = (0..usize::try_from(table.count).unwrap_or_default())
            .map(|at| {
                let [country, champions, winners, uefa] = table.places.add(at).read();
                (country, [champions, winners, uefa])
            })
            .collect();
        Some(BakedKnockouts { cups, places })
    }
}

/// The national competitions at `nationals` (`World_Nationals`), none for null.
///
/// # Safety
///
/// `nationals` is null, or a world's static table: its `cycles` cycles, each's direct
/// qualifiers as many as it states.
pub(crate) unsafe fn nationals(
    nationals: *const world_data_c::WorldNationals,
) -> Option<BakedNationals> {
    if nationals.is_null() {
        return None;
    }
    let groups = |groups: &[world_data_c::WorldNatGroup; CYCLE_GROUPS]| -> Vec<BakedNationalGroup> {
        groups
            .iter()
            .map(|group| BakedNationalGroup {
                places: group.places,
                teams: group.team[..usize::from(group.teams).min(group.team.len())].to_vec(),
            })
            .collect()
    };
    // SAFETY: the caller's.
    unsafe {
        let table = nationals.read();
        let cycles = (0..usize::from(table.cycles))
            .map(|at| {
                let cycle = table.cycle.add(at).read().read();
                BakedNationalCycle {
                    world_cup_host: cycle.wcHost,
                    championship_host: cycle.ecHost,
                    world_cup_groups: groups(&cycle.wcq),
                    championship_groups: groups(&cycle.ecq),
                    direct: if cycle.directTeam.is_null() {
                        Vec::new()
                    } else {
                        std::slice::from_raw_parts(cycle.directTeam, usize::from(cycle.direct))
                            .to_vec()
                    },
                }
            })
            .collect();
        Some(BakedNationals {
            holder: table.holder,
            points: table.points,
            world_cup_teams: table.wcTeams,
            cycles,
        })
    }
}

/// What the national competitions' install leaves: the national coach's seasons' tables, the
/// World Cup's and the European Championship's records.
fn national_install() -> NationalInstall {
    // SAFETY: the records are upstream's compiled tournaments, which the lock's holder owns;
    // the bindings' structs are upstream's same one.
    unsafe {
        NationalInstall {
            national: national(),
            world_cup: tournament_record((&raw const competition_data_c::_worldCup2).cast()),
            championship: tournament_record(
                (&raw const competition_data_c::_europeanChampionships2).cast(),
            ),
        }
    }
}

/// The career index's first three entries' records and sizes, and Europe's group's records:
/// what `WorldEurope_Install` writes.
type KnockoutGlobals = (
    [(*mut competition_data_c::Competition, u16); KNOCKOUT_CUPS],
    [*mut competition_data_c::Competition; EUROPE_TABLE_CUPS],
);

/// Europe's group's records (`QualifyingGroup.compCup[9]`).
const EUROPE_TABLE_CUPS: usize = 9;

/// `run` with Europe 1984-85's knockouts in play: the world its, its table installed
/// (`WorldEurope_Install`: `WorldEurope_Active` true); then the world and what the install wrote
/// put back (`WorldEurope_Active` false again, the world no more its). Its other tables are not
/// installed: the oracle serves 96/97's on.
///
/// # Safety
///
/// The lock is held.
pub(crate) unsafe fn with_knockouts<T>(run: impl FnOnce() -> T) -> T {
    // SAFETY: plain reads and writes of the lock's holder's globals; upstream's install of its
    // static table.
    unsafe {
        let contests = &raw mut competition_data_c::_careerContests;
        let table = &raw mut competition_data_c::_europeTable;
        let saved: KnockoutGlobals = (
            std::array::from_fn(|at| {
                let contest = (*contests)[at];
                (contest.competition, contest.templateSize)
            }),
            std::array::from_fn(|at| (*table).compCup[at]),
        );
        let world = stubs::WORLD;
        stubs::WORLD = stubs::WORLD_8485;
        world_europe_c::WorldEurope_Install(world_8485::WorldData8485_EuropeKnockouts().cast());
        let answer = run();
        stubs::WORLD = world;
        let (entries, cups) = saved;
        for (at, (competition, size)) in entries.into_iter().enumerate() {
            (*contests)[at].competition = competition;
            (*contests)[at].templateSize = size;
        }
        (*table).compCup = cups;
        answer
    }
}

/// Europe 1984-85's knockouts' places (`kWorld8485EuropeKO`'s), each country's in each cup.
pub(crate) fn knockout_places() -> Vec<(u8, [u8; KNOCKOUT_CUPS])> {
    // SAFETY: its static table, read with the world its; the world put back.
    unsafe {
        let world = stubs::WORLD;
        stubs::WORLD = stubs::WORLD_8485;
        let places = knockouts(world_8485::WorldData8485_EuropeKnockouts().cast())
            .map_or_else(Vec::new, |knockouts| knockouts.places);
        stubs::WORLD = world;
        places
    }
}

/// Upstream's `hook` on the cup `cup` in Europe 1984-85's knockouts ([`with_knockouts`]): its
/// grid after; the game's type and the second files put back.
pub(crate) fn knockout_draw(
    cup: &crate::european_knockouts::KnockoutCup,
    hook: crate::european_knockouts::KnockoutHook,
) -> Vec<u8> {
    use super::bindings::diy_competition_c as diy;
    use crate::european_knockouts::{KnockoutHook, PLACES};
    assert_eq!(
        (cup.cup_teams.len(), cup.grid.len()),
        (PLACES, PLACES),
        "a cup's places"
    );
    // SAFETY: plain writes and reads of the lock's holder's globals, within their arrays;
    // upstream's hooks on them.
    unsafe {
        let game_type = stubs::_gameType;
        stubs::_gameType = cup.game_type;
        stubs::set_second_files(&cup.second_files);
        let contest = &raw mut diy::_diyCompetitionStart;
        let contest = &mut *contest;
        contest.base.field_2E = cup.comp_id;
        contest.base.__bindgen_anon_8.currentRoundIndex = cup.current_round;
        contest.base.matchPairsPerRound = cup.pairs;
        for (slot, &team) in contest.cupTeamIds.iter_mut().zip(&cup.cup_teams) {
            *slot = u16::from_ne_bytes(team.to_be_bytes());
        }
        contest.teamGridPairings.copy_from_slice(&cup.grid);
        with_knockouts(|| match hook {
            KnockoutHook::DrawMade => world_europe_c::WorldEurope_DrawMade(cup.comp_id),
            KnockoutHook::RoundPlayed => world_europe_c::WorldEurope_RoundPlayed(),
        });
        let after = &raw const diy::_diyCompetitionStart;
        let grid = (*after).teamGridPairings.to_vec();
        stubs::_gameType = game_type;
        stubs::set_second_files(&[]);
        grid
    }
}

/// Europe 1984-85's national competitions (`kWorld8485Nationals`'s), its baked install not run,
/// as a world's rules hold them.
pub(crate) fn classic_nationals() -> Option<NationalCompetitions> {
    // SAFETY: its static table, read with the world its; the world put back.
    let baked = unsafe {
        let world = stubs::WORLD;
        stubs::WORLD = stubs::WORLD_8485;
        let nationals = nationals(world_8485::WorldData8485_Nationals().cast());
        stubs::WORLD = world;
        nationals
    }?;
    let groups = |groups: &[BakedNationalGroup]| -> Vec<CycleGroup> {
        groups
            .iter()
            .map(|group| CycleGroup {
                places: group.places,
                teams: group.teams.clone(),
            })
            .collect()
    };
    Some(NationalCompetitions {
        holder: baked.holder,
        points_for_win: baked.points,
        world_cup_teams: baked.world_cup_teams,
        cycles: baked
            .cycles
            .iter()
            .map(|cycle| CompetitionCycle {
                world_cup_host: cycle.world_cup_host,
                championship_host: cycle.championship_host,
                world_cup_groups: groups(&cycle.world_cup_groups),
                championship_groups: groups(&cycle.championship_groups),
                direct: cycle.direct.clone(),
            })
            .collect(),
    })
}

/// Europe 1984-85's national competitions played (`World_Nationals` answering them) while `on`,
/// World 1996-97's none else; the world played and its tables left.
pub(crate) fn play_classic_nationals(on: bool) {
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe { stubs::NATIONALS_8485 = on };
}
