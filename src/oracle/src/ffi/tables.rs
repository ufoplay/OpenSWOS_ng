//! Upstream's data tables `world_extract` reads into its packages (src/strings_data.c,
//! src/swos_amiga_data_imports.c, src/competition_data.c), and World 2026-27's baked install
//! over them (src/world_data.c). Only that install writes them, once a process
//! (`tables::world_2627`): they are never reset.

use std::ffi::{CStr, c_char, c_void};

use super::bindings::{
    competition_data_c, fixture_data_c, fixture_rounds_c, string_symbols_c, strings_data_c,
    swos_amiga_data_imports_c, swos_amiga_ptr_imports_c, swos_amiga_strings_c,
    swos_data_bulk_imports_c, world_benches_c, world_data_c,
};
use super::classic_world;
use super::stubs::{self, LIST_END};
use crate::tables::{
    BakedBenches, BakedConti, BakedContiCup, BakedGroups, BakedLevelCup, BakedPlayoffs, BakedPool,
    BakedPromedio, BakedSplit, BakedStateContest, BakedStates, BakedSuperCup, BakedUefaSeeds,
    BakedWorld, CompetitionBase, CompetitionLists, CompiledNational, CompiledString, CountryEntry,
    CupRecord, DefaultNames, DrawTables, FixtureSchedule, InstallError, ListedRecord,
    TournamentRecord, WorldCupEntry,
};

/// The entries of `_countriesTable` (src/strings_data.c).
const COUNTRIES_TABLE_LEN: usize = 262;

/// The entries of `_teamsCountryNumbers` (src/swos_amiga_data_imports.c): one a team file.
pub(crate) const TEAM_FILES: usize = 256;

/// The entries of `_careerCompetitionIdRemapTable` (src/competition_data.c): 65 countries and
/// the end byte.
const SEASON_COUNTRIES_LEN: usize = 66;

/// What ends the season end's countries.
const END_OF_COUNTRIES: u8 = 0xFF;

/// The sizes upstream has a round robin for: 2 to 24 clubs (`_fixtureSchedulePtrTable[23]`).
pub(crate) const SCHEDULE_SIZES: usize = 23;

/// The smallest of them.
const FIRST_SCHEDULE_SIZE: u8 = 2;

/// The bytes of `_euroChampFixtureData`.
const EURO_CHAMPIONSHIP_FIXTURES_LEN: usize = 28;

/// The European cups a world's league phases replace: the Champions', Cup Winners' and UEFA
/// Cup's (upstream src/league_phase.c `LeaguePhase_InstallCups`).
const EUROPEAN_CUPS: usize = 3;

/// The country of number `number` in `_countriesTable`, if it has an entry.
pub(crate) fn country(number: usize) -> Option<CountryEntry> {
    // SAFETY: upstream defines the table with its 262 entries; a non-null entry points at
    // one of upstream's static strings (`"\000ALBANIA\000ALBANIAN"`): the continent byte,
    // then the name and the adjective, each ended by a NUL.
    unsafe {
        let table = (&raw const strings_data_c::_countriesTable)
            .cast::<[*mut c_void; COUNTRIES_TABLE_LEN]>()
            .read();
        let entry = table.get(number).copied()?;
        if entry.is_null() {
            return None;
        }
        let bytes = entry.cast::<u8>();
        let continent = bytes.read();
        let name = CStr::from_ptr(bytes.add(1).cast::<c_char>());
        let adjective = CStr::from_ptr(bytes.add(1 + name.to_bytes_with_nul().len()).cast());
        Some(CountryEntry {
            continent,
            name: name.to_bytes().to_vec(),
            adjective: adjective.to_bytes().to_vec(),
        })
    }
}

/// Each team file's first global team number.
pub(crate) fn team_file_bases() -> [u16; TEAM_FILES] {
    // SAFETY: upstream defines the table with its 256 entries.
    unsafe {
        (&raw const swos_amiga_data_imports_c::_teamsCountryNumbers)
            .cast::<[u16; TEAM_FILES]>()
            .read()
    }
}

/// The countries of the season end, in its order, without the end byte.
pub(crate) fn season_countries() -> Vec<u8> {
    // SAFETY: upstream defines the table with its 66 bytes.
    let table = unsafe {
        (&raw const competition_data_c::_careerCompetitionIdRemapTable)
            .cast::<[u8; SEASON_COUNTRIES_LEN]>()
            .read()
    };
    table
        .into_iter()
        .take_while(|&country| country != END_OF_COUNTRIES)
        .collect()
}

/// Points `_fixtureSchedulePtrTable` at the original's round robins, as upstream's data
/// section does (src/swos_amiga_ptr_imports.c): a world's install may have pointed its odd
/// ones at its rounds.
pub(crate) fn point_at_original_schedules() {
    macro_rules! originals {
        ($($table:ident),+ $(,)?) => {
            [$((&raw const fixture_data_c::$table).cast::<u8>()),+]
        };
    }
    let originals: [*const u8; SCHEDULE_SIZES] = originals!(
        _fixtureSchedule2Teams,
        _fixtureSchedule3Teams,
        _fixtureSchedule4Teams,
        _fixtureSchedule5Teams,
        _fixtureSchedule6Teams,
        _fixtureSchedule7Teams,
        _fixtureSchedule8Teams,
        _fixtureSchedule9Teams,
        _fixtureSchedule10Teams,
        _fixtureSchedule11Teams,
        _fixtureSchedule12Teams,
        _fixtureSchedule13Teams,
        _fixtureSchedule14Teams,
        _fixtureSchedule15Teams,
        _fixtureSchedule16Teams,
        _fixtureSchedule17Teams,
        _fixtureSchedule18Teams,
        _fixtureSchedule19Teams,
        _fixtureSchedule20Teams,
        _fixtureSchedule21Teams,
        _fixtureSchedule22Teams,
        _fixtureSchedule23Teams,
        _fixtureSchedule24Teams,
    );
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe { swos_amiga_ptr_imports_c::_fixtureSchedulePtrTable = originals };
}

/// The round robins `_fixtureSchedulePtrTable` points at, each with whether it plays real
/// rounds (`FixtureRounds_Real`).
pub(crate) fn schedules() -> Vec<FixtureSchedule> {
    // SAFETY: a plain read of a global the lock's holder owns; each entry points at a table of
    // `teams * (teams - 1)` bytes (the original's, or `FixtureRounds_Install`'s rounds).
    let table = unsafe { swos_amiga_ptr_imports_c::_fixtureSchedulePtrTable };
    (FIRST_SCHEDULE_SIZE..)
        .zip(table)
        .map(|(teams, pointer)| {
            let len = usize::from(teams) * usize::from(teams - 1);
            // SAFETY: as above.
            let bytes = unsafe { std::slice::from_raw_parts(pointer, len) };
            FixtureSchedule {
                teams,
                // SAFETY: the function reads its own flag.
                rounds: unsafe { fixture_rounds_c::FixtureRounds_Real(i32::from(teams)) } != 0,
                pairs: bytes
                    .as_chunks()
                    .0
                    .iter()
                    .map(|&[home, away]| (home, away))
                    .collect(),
            }
        })
        .collect()
}

/// Upstream's real rounds for odd sizes installed (`FixtureRounds_Install`), the round robins
/// after.
pub(crate) fn install_fixture_rounds() -> Vec<FixtureSchedule> {
    // SAFETY: the install writes its own tables and `_fixtureSchedulePtrTable`'s odd entries.
    unsafe { fixture_rounds_c::FixtureRounds_Install() };
    schedules()
}

/// The original's round robins.
pub(crate) fn original_schedules() -> Vec<FixtureSchedule> {
    point_at_original_schedules();
    schedules()
}

/// The bytes of `_euroChampFixtureData`.
pub(crate) fn euro_championship_fixtures() -> Vec<u8> {
    // SAFETY: upstream defines the table with its 28 bytes.
    let table = unsafe {
        (&raw const swos_data_bulk_imports_c::_euroChampFixtureData)
            .cast::<[i8; EURO_CHAMPIONSHIP_FIXTURES_LEN]>()
            .read()
    };
    table.iter().map(|&byte| byte.cast_unsigned()).collect()
}

/// The draws' tables, as compiled.
pub(crate) fn draw_tables() -> DrawTables {
    // SAFETY: plain reads of upstream's arrays, of their declared lengths.
    unsafe {
        DrawTables {
            order_8: (&raw const swos_data_bulk_imports_c::_diyShuffleOrder8Teams)
                .read()
                .to_vec(),
            order_4: (&raw const swos_data_bulk_imports_c::_diyShuffleOrder4Teams)
                .read()
                .to_vec(),
            tournament_order_8: (&raw const swos_data_bulk_imports_c::_diyTournamentShuffleOrder8)
                .read()
                .to_vec(),
            group_patterns: (&raw const swos_data_bulk_imports_c::_diyGroupPatternLookup)
                .read()
                .to_vec(),
            best_placed_map: (&raw const swos_data_bulk_imports_c::_diyLeagueTeamShuffleMap)
                .read()
                .to_vec(),
            cup_weights: (&raw const competition_data_c::_careerRegionPickWeightsTable).read(),
            tournament_weights: (&raw const competition_data_c::_careerRegionPickWeightsTable2)
                .read(),
        }
    }
}

/// Every compiled string `_stringSymbols` lists, in its order: its symbol's name and its text.
pub(crate) fn string_table() -> Vec<(String, *const c_void)> {
    // SAFETY: upstream defines `_stringSymbols` with `_stringSymbolsCount` entries (the
    // binding declares it of none); each name is a static string ended by a NUL.
    unsafe {
        let count = usize::try_from(string_symbols_c::_stringSymbolsCount).unwrap_or_default();
        let first =
            (&raw const string_symbols_c::_stringSymbols).cast::<string_symbols_c::StringSymbol>();
        (0..count)
            .map(|index| {
                let entry = first.add(index).read();
                let name = CStr::from_ptr(entry.name).to_string_lossy().into_owned();
                (name, entry.addr.cast_const())
            })
            .collect()
    }
}

/// The text of the string at `address`, up to its NUL.
///
/// # Safety
///
/// `address` points at a string ended by a NUL.
unsafe fn text_at(address: *const c_void) -> Vec<u8> {
    // SAFETY: the caller's.
    unsafe { CStr::from_ptr(address.cast::<c_char>()) }
        .to_bytes()
        .to_vec()
}

/// Every compiled string `_stringSymbols` lists (src/string_symbols.c), in its order: its
/// symbol's name and its text.
pub(crate) fn string_symbols() -> Vec<(String, Vec<u8>)> {
    string_table()
        .into_iter()
        // SAFETY: each listed address is a compiled string, ended by a NUL.
        .map(|(name, address)| (name, unsafe { text_at(address) }))
        .collect()
}

/// The string at `address`, by its symbol's name when `table` lists it.
///
/// # Safety
///
/// `address` points at a string ended by a NUL.
unsafe fn compiled_string(
    table: &[(String, *const c_void)],
    address: *const c_void,
) -> CompiledString {
    CompiledString {
        symbol: table
            .iter()
            .find(|&&(_, listed)| listed == address)
            .map(|(name, _)| name.clone()),
        // SAFETY: the caller's.
        text: unsafe { text_at(address) },
    }
}

/// The names a league, a cup and a tournament fall back on: the resets' (`_aDiyLeague`,
/// `_aDiyCup`, `_aDiyTournament`), each division's (`_divisionStringTable`), a cup's
/// (`_aCup_0`) and a tournament's (`_aLeague_1`), a cup's rounds' (`_cupRoundStringTable`).
pub(crate) fn default_names() -> DefaultNames {
    let table = string_table();
    // SAFETY: plain reads of globals the lock's holder owns; each is a compiled string, ended by
    // a NUL (the division table's entries point at upstream's static strings).
    unsafe {
        let divisions = swos_amiga_ptr_imports_c::_divisionStringTable;
        let cup_rounds = swos_amiga_ptr_imports_c::_cupRoundStringTable;
        DefaultNames {
            league_reset: compiled_string(
                &table,
                (&raw const swos_amiga_strings_c::_aDiyLeague).cast(),
            ),
            cup_reset: compiled_string(&table, (&raw const swos_amiga_strings_c::_aDiyCup).cast()),
            tournament_reset: compiled_string(
                &table,
                (&raw const swos_amiga_strings_c::_aDiyTournament).cast(),
            ),
            divisions: divisions
                .iter()
                .map(|&name| compiled_string(&table, name.cast_const()))
                .collect(),
            cup: compiled_string(&table, (&raw const swos_amiga_strings_c::_aCup_0).cast()),
            tournament: compiled_string(
                &table,
                (&raw const swos_amiga_strings_c::_aLeague_1).cast(),
            ),
            cup_rounds: cup_rounds
                .iter()
                .map(|&name| compiled_string(&table, name.cast_const()))
                .collect(),
        }
    }
}

/// The records a list of upstream's names (`entries`, up to its end), each by its compId and
/// whether it is a career's copy of the record (`_careerContests`): a copy is blank until a
/// career makes it, so its id is its template's.
///
/// # Safety
///
/// Each entry before the end points at a compiled record or at a copy `_careerContests` pairs.
unsafe fn listed_records(entries: &[*mut c_void]) -> Vec<ListedRecord> {
    // SAFETY: a plain read of a global the lock's holder owns.
    let contests = unsafe { competition_data_c::_careerContests };
    entries
        .iter()
        .take_while(|&&entry| entry.addr() != LIST_END)
        .map(|&entry| {
            let template = contests
                .iter()
                .find(|contest| {
                    !contest.competitionCopy.is_null() && contest.competitionCopy.cast() == entry
                })
                .map(|contest| contest.competition.cast::<c_void>());
            let record = template
                .unwrap_or(entry)
                .cast::<competition_data_c::Competition>();
            ListedRecord {
                // SAFETY: the caller's: a record starts with its base, compId first.
                comp_id: unsafe { record.read_unaligned() }.compId,
                copy: template.is_some(),
            }
        })
        .collect()
}

/// The national teams' competitions (`_nationalTeamCompetitionsAndQualifications1`) and the
/// contests of the continental suspensions' track
/// (`_europeanCupsandNationalTeamCompetitionsAndQualifications`).
pub(crate) fn competition_lists() -> CompetitionLists {
    // SAFETY: plain reads of globals the lock's holder owns; upstream's lists hold compiled
    // records and copies `_careerContests` pairs, up to their end.
    unsafe {
        let national = swos_amiga_ptr_imports_c::_nationalTeamCompetitionsAndQualifications1;
        let continental =
            swos_amiga_ptr_imports_c::_europeanCupsandNationalTeamCompetitionsAndQualifications;
        CompetitionLists {
            national_teams: listed_records(&national),
            continental: listed_records(&continental),
        }
    }
}

/// World 2026-27's baked install over 96/97's tables (upstream src/world_data.c
/// `WorldData2627_InstallBaked`, run as `World_InstallBaked` runs it at start-up), and what it
/// leaves: the team files' bases, the countries' table, and its accessors' answers. The
/// install writes 96/97's globals for good: the caller runs it once a process. Upstream's halt
/// (a world past the global team numbers) is its reason code.
pub(crate) fn install_world_2627() -> Result<BakedWorld, InstallError> {
    // SAFETY: a plain write to a global the lock's holder owns.
    unsafe { stubs::WORLD = stubs::WORLD_2627 };
    point_at_original_schedules();
    // SAFETY: the install writes upstream's tables within their sizes; its externs are the
    // compiled data's and the stubs.
    super::halting(|| unsafe { world_data_c::WorldData2627_InstallBaked() })
        .map_err(InstallError::Halted)?;
    let countries = (0..=u8::MAX)
        .filter_map(|number| country(usize::from(number)).map(|entry| (number, entry)))
        .collect();
    // SAFETY: the accessors read the generated tables; the season's list is a static array
    // ended by its end byte, read up to a team file's worth of numbers.
    let (season_countries, second_files, squad_numbers) = unsafe {
        let list = world_data_c::WorldData2627_SeasonCountries();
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
                let file = world_data_c::WorldData2627_SecondFile(country);
                (file != 0).then_some((country, file))
            })
            .collect();
        (
            season,
            second_files,
            world_data_c::WorldData2627_SquadNumbers() != 0,
        )
    };
    let country_team_files = (0..=u8::MAX)
        .filter_map(|number| {
            // SAFETY: the accessor answers one of its static strings, or null.
            let path = unsafe { world_data_c::WorldData2627_CountryTeamFile(number) };
            // SAFETY: a non-null answer is a NUL-ended static string.
            (!path.is_null()).then(|| (number, unsafe { CStr::from_ptr(path) }))
        })
        .map(|(number, path)| (number, path.to_string_lossy().into_owned()))
        .collect();
    // SAFETY: a plain read of a global the lock's holder owns.
    let league_phases = unsafe { stubs::LEAGUE_PHASES };
    // SAFETY: the accessors answer their static tables, or null.
    let (cup_clubs, europe_knockouts, nationals) = unsafe {
        (
            classic_world::cup_clubs(|country| world_data_c::WorldData2627_CupClubs(country)),
            classic_world::knockouts(world_data_c::WorldData2627_EuropeKnockouts()),
            classic_world::nationals(world_data_c::WorldData2627_Nationals()),
        )
    };
    // (Their install, `WorldNationals_Install`, runs on Europe 1984-85's alone: the oracle's
    // `World_Nationals`.)
    if nationals.is_some() {
        return Err(InstallError::Unread("national competitions"));
    }
    Ok(BakedWorld {
        bases: team_file_bases().to_vec(),
        countries,
        season_countries,
        second_files,
        country_team_files,
        squad_numbers,
        schedules: schedules(),
        league_phases,
        league_phase_cups: league_phase_cups(),
        cups: world_cups(),
        league_splits: league_splits(),
        league_playoffs: league_playoffs(),
        promedio: promedio(),
        league_groups: league_groups(),
        team_pools: team_pools(),
        uefa_seeds: uefa_seeds(),
        benches: benches(),
        level_cup: level_cup(),
        super_cups: super_cups(),
        states: states(),
        conti: conti(),
        cup_clubs,
        europe_knockouts,
        nationals: None,
    })
}

/// A state pools' table's bytes a walk reads at most (upstream src/states.c's buffers'
/// sizes: `s_tab`).
const POOLS_WALK: usize = 4096;

/// A pools table's file header's bytes: its world, file, pools, base, map's offset and
/// length, spares (src/state_pool.c `ri_season`).
const POOL_FILE_HEADER: usize = 10;

/// The kind of a pools table's state pool (src/state_pool.c `ri_pool`: any other a league's).
const STATE_POOL_KIND: u8 = 1;

/// A league pool's bytes after its kind and clubs before its slots: a byte, the slots' count.
const LEAGUE_POOL_HEADER: usize = 3;

/// A state pool's bytes after its kind and clubs before its slots: its key, relegated, slots.
const STATE_POOL_HEADER: usize = 4;

/// A pool slot's bytes.
const POOL_SLOT: usize = 4;

/// A fixed draw's header's bytes: its clubs, byes, groups, size and flags (src/states.c
/// `States_KnockoutStart`).
const DRAW_HEADER: usize = 4;

/// A pools table's bytes, as upstream's `ri_season` walks them.
///
/// # Safety
///
/// `table` points at a pools table upstream compiled.
unsafe fn pools_bytes(table: *const u8) -> Vec<u8> {
    // SAFETY: the caller's.
    let byte = |at: usize| unsafe { table.add(at.min(POOLS_WALK)).read() };
    let word = |at: usize| usize::from(byte(at)) | usize::from(byte(at + 1)) << 8;
    let mut at = 1;
    for _ in 0..byte(0) {
        let pools = byte(at + 2);
        at += POOL_FILE_HEADER + usize::from(byte(at + 9));
        for _ in 0..pools {
            if at >= POOLS_WALK {
                break;
            }
            let (kind, clubs) = (byte(at), usize::from(byte(at + 1)));
            let pool = at + 2;
            at = if kind == STATE_POOL_KIND {
                let slots = pool + STATE_POOL_HEADER;
                let strengths = slots + POOL_SLOT * usize::from(byte(pool + 3));
                let entries = usize::from(byte(strengths + clubs));
                strengths + clubs + 1 + 2 * entries + clubs
            } else {
                pool + LEAGUE_POOL_HEADER + POOL_SLOT * word(pool + 1) + 2 * clubs
            };
        }
    }
    // SAFETY: the caller's: the walk's bytes are the table's.
    unsafe { std::slice::from_raw_parts(table, at.min(POOLS_WALK)) }.to_vec()
}

/// World 2026-27's state championships as compiled, by country, none outside a world.
pub(crate) fn states() -> Vec<BakedStates> {
    (0..=u8::MAX)
        .filter_map(|country| {
            // SAFETY: the accessor returns the country's static states (or null): its tables
            // hold as many bytes, words and contests as it states, each contest as many
            // clubs and calendar matches as it states and its draws' entries, its names
            // compiled strings.
            unsafe {
                let states = world_data_c::WorldData2627_States(country);
                (!states.is_null()).then(|| baked_states(&states.read()))
            }
        })
        .collect()
}

/// A country's compiled state championships.
///
/// # Safety
///
/// `states` is upstream's compiled `WorldStates`.
unsafe fn baked_states(states: &world_data_c::WorldStates) -> BakedStates {
    let count = usize::from(states.states);
    // SAFETY: the caller's.
    unsafe {
        BakedStates {
            country: states.country,
            states_file: states.statesFile,
            world: states.world,
            first_state: states.firstState,
            sim: std::slice::from_raw_parts(states.sim, usize::from(states.simBytes)).to_vec(),
            pools: pools_bytes(states.pools),
            words_at: std::slice::from_raw_parts(states.wordsAt, count).to_vec(),
            contests: std::slice::from_raw_parts(states.contest, count)
                .iter()
                .map(|contest| baked_contest(contest))
                .collect(),
        }
    }
}

/// A state's compiled contest.
///
/// # Safety
///
/// `contest` is upstream's compiled `WorldStateContest`.
unsafe fn baked_contest(contest: &world_data_c::WorldStateContest) -> BakedStateContest {
    // SAFETY: the caller's.
    unsafe {
        let mut draw_len = 0;
        for _ in 0..contest.draws {
            draw_len += DRAW_HEADER + usize::from(contest.draw.add(draw_len).read());
        }
        BakedStateContest {
            names: [
                text(contest.name).unwrap_or_default(),
                text(contest.shortName).unwrap_or_default(),
            ],
            clubs: contest.clubs,
            begin_month: contest.beginMonth,
            end_month: contest.endMonth,
            win_points: contest.winPoints,
            meetings: contest.meetings,
            stages: contest.stages,
            stage: contest.stage,
            stage_bytes: contest.stageByte,
            teams: std::slice::from_raw_parts(contest.teams, usize::from(contest.clubs)).to_vec(),
            cal_groups: contest.calGroups,
            cal_size: contest.calSize,
            cal_days: contest.calDays,
            cal: (!contest.cal.is_null()).then(|| {
                std::slice::from_raw_parts(contest.cal, usize::from(contest.calMatches)).to_vec()
            }),
            draws: contest.draws,
            draw: std::slice::from_raw_parts(contest.draw, draw_len).to_vec(),
            key: contest.key,
        }
    }
}

/// A country's slots a level cup's tables hold (include/world.h `WORLD_SLOTS`).
const LEVEL_CUP_SLOTS: usize = 512;

/// World 2026-27's level cup as compiled, none outside a world.
pub(crate) fn level_cup() -> Option<BakedLevelCup> {
    // SAFETY: the accessor returns the static cup (or null), whose tables hold as many rounds,
    // ties and pool clubs as it states and a country's slots' bases and strengths, its names
    // compiled strings.
    unsafe {
        let cup = world_data_c::WorldData2627_CupD();
        if cup.is_null() {
            return None;
        }
        let cup = cup.read();
        let [long, short] = cup.name;
        Some(BakedLevelCup {
            country: cup.country,
            rounds: std::slice::from_raw_parts(cup.round, usize::from(cup.rounds)).to_vec(),
            ties: std::slice::from_raw_parts(cup.tie, usize::from(cup.ties)).to_vec(),
            first: cup.first,
            groups: cup.groups,
            base: std::slice::from_raw_parts(cup.base, LEVEL_CUP_SLOTS).to_vec(),
            strength: std::slice::from_raw_parts(cup.strength, LEVEL_CUP_SLOTS).to_vec(),
            pool_strength: std::slice::from_raw_parts(cup.poolStrength, usize::from(cup.pool))
                .to_vec(),
            names: [
                text(long.cast_const()).unwrap_or_default(),
                text(short.cast_const()).unwrap_or_default(),
            ],
        })
    }
}

unsafe extern "C" {
    /// The size in bytes of `kWorld2627ContiSpec`.
    #[link_name = "oracle_static_size_world_data_kWorld2627ContiSpec"]
    fn conti_spec_size() -> usize;
}

/// World 2026-27's other confederations' cups as compiled (the spec's bytes, as many as the
/// array holds; the cups), none outside a world.
pub(crate) fn conti() -> Option<BakedConti> {
    let mut count = 0;
    // SAFETY: the accessors return the static spec (or null), of the array's size, and the
    // static table (or null) of as many cups as they state, each one's names compiled strings.
    unsafe {
        let spec = world_data_c::WorldData2627_ContiSpec();
        if spec.is_null() {
            return None;
        }
        let spec = std::slice::from_raw_parts(spec, conti_spec_size()).to_vec();
        let cups = world_data_c::WorldData2627_ContiCups(&raw mut count);
        let cups = if cups.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(cups, usize::try_from(count).unwrap_or_default())
                .iter()
                .map(|cup| BakedContiCup {
                    names: [
                        text(cup.name).unwrap_or_default(),
                        text(cup.shortName).unwrap_or_default(),
                    ],
                    round_names: cup.round,
                    rank: cup.rank,
                    contest: cup.contest,
                    confederation: cup.conf,
                })
                .collect()
        };
        Some(BakedConti { spec, cups })
    }
}

/// World 2026-27's Super Cups as compiled, none outside a world.
pub(crate) fn super_cups() -> Vec<BakedSuperCup> {
    let mut count = 0;
    // SAFETY: the accessor returns the static table (or null) of as many cups as it states,
    // each one's names and record compiled strings.
    unsafe {
        let cups = world_data_c::WorldData2627_SuperCups(&raw mut count);
        if cups.is_null() {
            return Vec::new();
        }
        std::slice::from_raw_parts(cups, usize::try_from(count).unwrap_or_default())
            .iter()
            .map(|cup| {
                let [long, short] = cup.name;
                BakedSuperCup {
                    country: cup.country,
                    seed: cup.seed,
                    from_season: cup.fromSeason,
                    early: cup.early,
                    week: cup.week,
                    final_week: cup.finalWeek,
                    level: cup.level,
                    n: cup.n,
                    rules: cup.rule,
                    first: cup.first.map(|club| [club.countryNumber, club.teamOrdinal]),
                    titles: cup.title,
                    names: [
                        text(long.cast_const()).unwrap_or_default(),
                        text(short.cast_const()).unwrap_or_default(),
                    ],
                    record: text(cup.record).unwrap_or_default(),
                }
            })
            .collect()
    }
}

/// World 2026-27's long benches as compiled.
pub(crate) fn benches() -> BakedBenches {
    // SAFETY: the tables are static arrays of as many entries as their counts state, each
    // title's name a static string.
    unsafe {
        let count = |count: i32| usize::try_from(count).unwrap_or_default();
        let divisions =
            (&raw const world_benches_c::g_worldBenchDivs).cast::<world_benches_c::LongBenchDiv>();
        let titles = (&raw const world_benches_c::g_worldBenchTitles)
            .cast::<world_benches_c::LongBenchTitle>();
        BakedBenches {
            divisions: (0..count(world_benches_c::g_worldBenchDivCount))
                .map(|at| {
                    let division = divisions.add(at).read();
                    [
                        division.country,
                        division.division,
                        division.named,
                        division.et,
                    ]
                })
                .collect(),
            titles: (0..count(world_benches_c::g_worldBenchTitleCount))
                .map(|at| {
                    let title = titles.add(at).read();
                    let name = CStr::from_ptr(title.name).to_string_lossy().into_owned();
                    (title.country, title.named, title.et, name)
                })
                .collect(),
        }
    }
}

/// No long benches (a world's other than World 2026-27's: src/long_bench.c `world_benches`).
pub(crate) fn benches_of_none() -> BakedBenches {
    BakedBenches {
        divisions: Vec::new(),
        titles: Vec::new(),
    }
}

/// World 2026-27's UEFA coefficients' seeds, none outside a world.
pub(crate) fn uefa_seeds() -> Option<BakedUefaSeeds> {
    // SAFETY: the accessor returns the static seeds (or null), whose arrays hold as many
    // countries and clubs as they state.
    unsafe {
        let seeds = world_data_c::WorldData2627_UefaSeeds();
        if seeds.is_null() {
            return None;
        }
        let seeds = seeds.read();
        let slice = |count: i32| usize::try_from(count).unwrap_or_default();
        Some(BakedUefaSeeds {
            countries: std::slice::from_raw_parts(seeds.countries, slice(seeds.nCountries))
                .iter()
                .map(|country| (country.country, country.seasons))
                .collect(),
            clubs: std::slice::from_raw_parts(seeds.clubs, slice(seeds.nClubs))
                .iter()
                .map(|club| (club.country, club.ordinal, club.units))
                .collect(),
            cup_only: seeds.cupOnly,
        })
    }
}

/// World 2026-27's leagues with parallel groups, in their order, none outside a world.
pub(crate) fn league_groups() -> Vec<BakedGroups> {
    let mut count = 0;
    // SAFETY: the accessor writes its count and returns the static array of that many leagues
    // (or null); each league's arrays hold as many levels and clubs as it states, each name a
    // compiled string or null.
    unsafe {
        let leagues = world_data_c::WorldData2627_LeagueGroups(&raw mut count);
        if leagues.is_null() {
            return Vec::new();
        }
        (0..usize::try_from(count).unwrap_or_default())
            .map(|index| baked_groups(&leagues.add(index).read()))
            .collect()
    }
}

/// A league's groups as upstream lists them (include/league_groups.h `LeagueGroups`).
///
/// # Safety
///
/// `league`'s arrays are null (a classic world's cup clubs have no levels) or hold as many levels
/// and clubs as it states, each name a compiled string or null.
pub(crate) unsafe fn baked_groups(league: &world_data_c::LeagueGroups) -> BakedGroups {
    // SAFETY: the caller's.
    unsafe {
        BakedGroups {
            country: league.country,
            levels: array_at(league.level, usize::from(league.levels))
                .iter()
                .map(|level| (level.first, level.groups, level.sizes, text(level.name)))
                .collect(),
            clubs: array_at(league.club, usize::from(league.clubs))
                .iter()
                .map(|club| (club.slot, club.base, club.area))
                .collect(),
        }
    }
}

/// The `count` entries at `entries`, none for null.
///
/// # Safety
///
/// `entries` is null, or `count` entries to read for the slice's life.
unsafe fn array_at<'a, T>(entries: *const T, count: usize) -> &'a [T] {
    if entries.is_null() {
        return &[];
    }
    // SAFETY: the caller's.
    unsafe { std::slice::from_raw_parts(entries, count) }
}

/// World 2026-27's off-file pools, in their order, none outside a world.
pub(crate) fn team_pools() -> Vec<BakedPool> {
    let mut count = 0;
    // SAFETY: the accessor writes its count and returns the static array of that many pools
    // (or null); each pool's areas hold as many clubs as it states, its roster's name a
    // compiled string.
    unsafe {
        let pools = world_data_c::WorldData2627_TeamPools(&raw mut count);
        if pools.is_null() {
            return Vec::new();
        }
        (0..usize::try_from(count).unwrap_or_default())
            .map(|index| {
                let pool = pools.add(index).read();
                BakedPool {
                    country: pool.country,
                    file: pool.file,
                    roster: text(pool.json).unwrap_or_default(),
                    areas: std::slice::from_raw_parts(pool.area, usize::from(pool.count)).to_vec(),
                }
            })
            .collect()
    }
}

/// The play-offs a spec walk reads at most (upstream league_playoffs.c `spec_bytes`).
const SPEC_WALK: usize = 4096;

/// A spec's play-off kind that has no entrants' rounds (the promedio).
const PROMEDIO_KIND: u8 = 7;

/// A spec's bytes, as upstream's `spec_bytes` walks them: its play-offs, its closing 0 included.
///
/// # Safety
///
/// `spec` points at a spec upstream compiled.
unsafe fn spec_bytes(spec: *const u8) -> Vec<u8> {
    // SAFETY: the caller's.
    let byte = |at: usize| unsafe { spec.add(at).read() };
    let mut at = 0;
    while at < SPEC_WALK && byte(at) != 0 {
        let mut next = at + 6 + 4 * usize::from(byte(at + 1));
        if byte(at) != PROMEDIO_KIND {
            for _ in 0..byte(at + 2) {
                if next >= SPEC_WALK {
                    break;
                }
                next += 6 + 2 * usize::from(byte(next));
            }
        }
        at = next;
    }
    // SAFETY: the caller's: the walk's bytes and the closing 0 are the spec's.
    unsafe { std::slice::from_raw_parts(spec, at + 1) }.to_vec()
}

/// A C string's text, none for null.
///
/// # Safety
///
/// `text` is null or a string upstream compiled.
unsafe fn text(text: *const c_char) -> Option<String> {
    // SAFETY: the caller's.
    (!text.is_null()).then(|| {
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    })
}

/// The lines a league's combined stage titles hold.
const COMBINED: usize = 32;

/// World 2026-27's leagues' play-off rules, in their order, none outside a world.
pub(crate) fn league_playoffs() -> Vec<BakedPlayoffs> {
    let mut count = 0;
    // SAFETY: the accessor writes its count and returns the static array of that many leagues
    // (or null); each array a league points at holds as many entries as its count states (a
    // division each, a play-off each, 32 combined lines), each string a compiled one.
    unsafe {
        let leagues = world_data_c::WorldData2627_LeaguePlayoffs(&raw mut count);
        if leagues.is_null() {
            return Vec::new();
        }
        (0..usize::try_from(count).unwrap_or_default())
            .map(|index| {
                let league = leagues.add(index).read();
                let divisions = usize::from(league.divisions);
                let play_offs = usize::from(league.nnames);
                let bytes =
                    |at: *const u8, len: usize| std::slice::from_raw_parts(at, len).to_vec();
                BakedPlayoffs {
                    country: league.country,
                    divisions: league.divisions,
                    promoted: bytes(league.promoted, divisions),
                    relegated: bytes(league.relegated, divisions),
                    italy: league.italy,
                    serie_b: league.serieB,
                    group_first: league.groupFirst,
                    groups: league.groups,
                    spec: (!league.spec.is_null()).then(|| spec_bytes(league.spec)),
                    seconds: std::slice::from_raw_parts(league.second, usize::from(league.seconds))
                        .to_vec(),
                    second_top: league.secondTop,
                    second_flags: league.secondFlags,
                    names: (0..play_offs)
                        .map(|play_off| {
                            let [long, short] = league.names.add(play_off).read();
                            (
                                text(long).unwrap_or_default(),
                                text(short).unwrap_or_default(),
                            )
                        })
                        .collect(),
                    then: bytes(league.then, play_offs),
                    rounds: std::slice::from_raw_parts(league.rounds, play_offs).to_vec(),
                    records: (0..play_offs)
                        .map(|play_off| text(league.records.add(play_off).read()))
                        .collect(),
                    combined: (!league.combined.is_null()).then(|| {
                        (0..COMBINED)
                            .map(|line| text(league.combined.add(line).read()))
                            .collect()
                    }),
                    winners: (0..usize::from(league.nwinners))
                        .map(|line| {
                            let entry = league.winners.add(line).read();
                            (
                                entry.division,
                                text(entry.title),
                                text(entry.src).unwrap_or_default(),
                            )
                        })
                        .collect(),
                }
            })
            .collect()
    }
}

/// World 2026-27's leagues' promedio histories, by the play-off leagues' countries that have one.
pub(crate) fn promedio() -> Vec<(u8, Vec<BakedPromedio>)> {
    league_playoffs()
        .into_iter()
        .filter_map(|league| {
            let mut count = 0;
            // SAFETY: the accessor writes its count and returns the static array of that many
            // clubs (or null).
            let clubs = unsafe {
                let clubs = world_data_c::WorldData2627_Promedio(league.country, &raw mut count);
                if clubs.is_null() {
                    return None;
                }
                std::slice::from_raw_parts(clubs, usize::try_from(count).unwrap_or_default())
            };
            Some((
                league.country,
                clubs
                    .iter()
                    .map(|club| BakedPromedio {
                        ordinal: club.ordinal,
                        matches_two: club.matches2,
                        matches_one: club.matches1,
                        points_two: club.points2,
                        points_one: club.points1,
                    })
                    .collect(),
            ))
        })
        .collect()
}

/// The byte of a split table's word that states its length.
const SPLIT_LENGTH: usize = 14;

/// World 2026-27's split divisions, in their order, none outside a world.
pub(crate) fn league_splits() -> Vec<BakedSplit> {
    let mut count = 0;
    // SAFETY: the accessor writes its count and returns the static array of that many splits
    // (or null); each table is a static array of as many bytes as its little-endian word at 14
    // states.
    unsafe {
        let splits = world_data_c::WorldData2627_LeagueSplits(&raw mut count);
        if splits.is_null() {
            return Vec::new();
        }
        (0..usize::try_from(count).unwrap_or_default())
            .map(|index| {
                let split = splits.add(index).read();
                let table = split.table;
                let length = usize::from(u16::from_le_bytes([
                    table.add(SPLIT_LENGTH).read(),
                    table.add(SPLIT_LENGTH + 1).read(),
                ]));
                BakedSplit {
                    country: split.country,
                    division: split.division,
                    table: std::slice::from_raw_parts(table, length).to_vec(),
                }
            })
            .collect()
    }
}

/// A record's base as upstream compiles it.
fn base(comp: world_data_c::Competition) -> CompetitionBase {
    CompetitionBase {
        comp_id: comp.compId,
        kind: comp.type_,
        team_number: comp.teamNumber,
        begin_month: comp.beginMonth,
        end_month: comp.endMonth,
        reserved1: comp.reserved1,
        is_playoff: comp.isPlayoff,
        reserved2: comp.reserved2,
        seed_reorder_flag: comp.seedReorderFlag,
    }
}

/// A name's text, none for a null pointer.
///
/// # Safety
///
/// A non-null `name` points at a string ended by a NUL.
unsafe fn name_text(name: *const c_char) -> Option<Vec<u8>> {
    // SAFETY: the caller's.
    (!name.is_null()).then(|| unsafe { CStr::from_ptr(name) }.to_bytes().to_vec())
}

/// World 2026-27's national and league cups, in the order `WorldCups_Install` installs them.
pub(crate) fn world_cups() -> Vec<WorldCupEntry> {
    let mut count = 0;
    // SAFETY: the accessor writes its count and returns the static array of that many cups (or
    // null).
    unsafe {
        let cups = world_data_c::WorldData2627_Cups(&raw mut count);
        world_cups_at(cups, count)
    }
}

/// The `count` cups at `cups`, none for null.
///
/// # Safety
///
/// `cups` is null, or a world's static array of `count` cups (an accessor's).
pub(crate) unsafe fn world_cups_at(
    cups: *const world_data_c::WorldCup,
    count: i32,
) -> Vec<WorldCupEntry> {
    if cups.is_null() {
        return Vec::new();
    }
    // SAFETY: the caller's; each cup's record is a packed `CompetitionCup` of `n` clubs, its
    // names static strings; its arrays hold as many entries as its counts state.
    unsafe {
        (0..usize::try_from(count).unwrap_or_default())
            .map(|index| {
                let cup = cups.add(index).read();
                WorldCupEntry {
                    country: cup.country,
                    slot: cup.slot,
                    record: cup_record(cup.record.cast(), usize::from(cup.n)),
                    ties: cup.ties,
                    europe: cup.europe,
                    rounds: cup.rounds,
                    flips: words_at(cup.flips, usize::from(cup.rounds).saturating_sub(1)),
                    quotas: if cup.quota.is_null() {
                        Vec::new()
                    } else {
                        (0..usize::from(cup.groups))
                            .map(|group| cup.quota.add(group).read())
                            .collect()
                    },
                    order1: (!cup.order1.is_null()).then(|| {
                        let count = usize::from(cup.n).saturating_sub(usize::from(cup.ties));
                        std::slice::from_raw_parts(cup.order1, count).to_vec()
                    }),
                    numbered: (cup.numbered, cup.firstRound),
                }
            })
            .collect()
    }
}

/// The cup record at `record` with its first `clubs` clubs: the record read unaligned (the
/// struct is packed), its names up to their NULs, its clubs from its seed list on, a list past
/// the record's 32 continuing in the struct around it (`kWorld2627_englishCupExt`), as upstream
/// reads them (src/world_cups.c `WorldCups_Install`, src/career_teams.c
/// `Career_LoadWorldEuropeTmd`).
///
/// # Safety
///
/// `record` points at a compiled record whose struct holds `clubs` clubs from its seed list on.
pub(crate) unsafe fn cup_record(
    record: *const world_data_c::CompetitionCup,
    clubs: usize,
) -> CupRecord {
    // SAFETY: the caller's.
    unsafe {
        let read = record.read_unaligned();
        let header = read.header;
        let seeds = (&raw const (*record).teamSeedList).cast::<world_data_c::TeamId>();
        CupRecord {
            comp: base(header.comp),
            num_rounds_override: header.numRoundsOverride,
            teams: header.teams,
            away_goals_mode: header.awayGoalsMode,
            subs_and_points_for_win: header.subsAndPointsForWin,
            round_string_base: header.roundStringBase,
            round_rule_flags: read.roundRuleFlags.to_vec(),
            names: read.name.map(|name| name_text(name)).to_vec(),
            team_seed_list: (0..clubs)
                .map(|club| {
                    let team = seeds.add(club).read_unaligned();
                    (team.countryNumber, team.teamOrdinal)
                })
                .collect(),
        }
    }
}

/// `count` words at `words`, none for a null array.
///
/// # Safety
///
/// `words` is null, or `count` words to read.
unsafe fn words_at(words: *const u16, count: usize) -> Vec<u16> {
    if words.is_null() {
        return Vec::new();
    }
    // SAFETY: the caller's.
    unsafe { std::slice::from_raw_parts(words, count).to_vec() }
}

/// The tournament record at `record`: read unaligned (the struct is packed), its names up to
/// their NULs, its 32 clubs' list.
///
/// # Safety
///
/// `record` points at a compiled tournament.
pub(crate) unsafe fn tournament_record(
    record: *const world_data_c::CompetitionTournament,
) -> TournamentRecord {
    // SAFETY: the caller's.
    unsafe {
        let record = record.read_unaligned();
        let header = record.header;
        TournamentRecord {
            comp: base(header.comp),
            seeding_type: header.seedingType,
            menu_state: header.menuState,
            play_each_team: header.playEachTeam,
            away_goals_mode: header.awayGoalsMode,
            subs_and_points_for_win: header.subsAndPointsForWin,
            round_string_base: header.roundStringBase,
            rounds: header
                .rounds
                .iter()
                .map(|round| [round.teamCount, round.groupCount, round.teamGroupCount])
                .collect(),
            reserved: header.reserved,
            round_rule_flags: record.roundRuleFlags.to_vec(),
            names: record.name.map(|name| name_text(name)).to_vec(),
            team_seed_list: record
                .teamSeedList
                .iter()
                .map(|team| (team.countryNumber, team.teamOrdinal))
                .collect(),
        }
    }
}

/// The league-phase records of World 2026-27's European cups, none without them.
fn league_phase_cups() -> Vec<TournamentRecord> {
    let mut places: *const [u8; 4] = std::ptr::null();
    let mut count = 0;
    // SAFETY: the accessor writes its two out-parameters and returns the static array of the
    // three records (or null); each record is read whole, unaligned (the struct is packed),
    // and its names are static strings ended by a NUL.
    unsafe {
        let cups = world_data_c::WorldData2627_LeaguePhaseCups(&raw mut places, &raw mut count);
        if cups.is_null() {
            return Vec::new();
        }
        (0..EUROPEAN_CUPS)
            .map(|index| {
                let record = cups.add(index).read_unaligned();
                let header = record.header;
                TournamentRecord {
                    comp: base(header.comp),
                    seeding_type: header.seedingType,
                    menu_state: header.menuState,
                    play_each_team: header.playEachTeam,
                    away_goals_mode: header.awayGoalsMode,
                    subs_and_points_for_win: header.subsAndPointsForWin,
                    round_string_base: header.roundStringBase,
                    rounds: header
                        .rounds
                        .iter()
                        .map(|round| [round.teamCount, round.groupCount, round.teamGroupCount])
                        .collect(),
                    reserved: header.reserved,
                    round_rule_flags: record.roundRuleFlags.to_vec(),
                    names: record.name.map(|name| name_text(name)).to_vec(),
                    team_seed_list: record
                        .teamSeedList
                        .iter()
                        .map(|team| (team.countryNumber, team.teamOrdinal))
                        .collect(),
                }
            })
            .collect()
    }
}

/// The national regions' season kinds' bytes (`_careerTeamFlagsBySeason0[20]`, `…1`).
const KIND_SEASONS: usize = 20;

/// The career manager's nationalities' end (OTHER).
const OTHER_NATIONALITY: u8 = 0xFF;

/// A national coach's seasons as upstream compiles them.
pub(crate) fn national() -> CompiledNational {
    let (records, (job_offer_pick, counted), hiring) = super::career::national_jobs();
    let tables = super::career::national_tables();
    // SAFETY: plain reads of the compiled tables the lock's holder owns; each region's kinds
    // table is a `uint8_t[20]` (src/competition_data.c).
    unsafe {
        let regions = swos_amiga_ptr_imports_c::_careerTeamFlagsByRegionTable;
        let kinds = regions
            .iter()
            .map(|&table| std::slice::from_raw_parts(table.cast::<u8>(), KIND_SEASONS).to_vec())
            .collect();
        let ordinals = swos_data_bulk_imports_c::_nationalityOrdinalsArray;
        let nationalities = ordinals
            .iter()
            .copied()
            .take_while(|&nationality| nationality != OTHER_NATIONALITY)
            .collect();
        let qualifying = competition_data_c::_seasonCycleNationalFlagsA;
        let cycles = qualifying
            .iter()
            .zip(competition_data_c::_seasonCycleNationalFlagsB)
            .map(|(&world_cup, championship)| (world_cup, championship))
            .collect();
        CompiledNational {
            records,
            counted,
            job_offer_pick,
            drawn: tables.drawn,
            nationalities,
            hiring,
            picks: tables.picks,
            world_groups: tables.world_groups,
            championship_groups: tables.championship_groups,
            kinds,
            cycles,
            tours: tables.tours,
        }
    }
}
