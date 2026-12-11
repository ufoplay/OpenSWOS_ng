//! A downloaded world, completed (docs/PLAN.md §5.2, docs/WORLD_INVENTORY.md §9): World
//! 2026-27, Europe 1984-85. Its download laid over World 1996-97's committed package as upstream
//! lays it at start-up, once and ahead of time, and its rules from its baked install. The result
//! is self-contained: the engine loads it alone.
//!
//! What it holds:
//!
//! - the download's identity, mod, rosters, national teams, B teams and stadiums, as they are
//!   (World 2026-27's 107 rosters hold every 96/97 country; a country Europe 1984-85 has no
//!   roster of keeps none: no career of the world loads its clubs);
//! - its foreign players' pool, unpacked (the caller unpacks it with upstream's decoder);
//! - 96/97's competition files, its leagues replaced by the world's and its new leagues with
//!   their countries and tables ([`competitions`]), its European cups its league phases or its
//!   knockouts ([`european_cups`]), its national and league cups the world's
//!   ([`national_cups`]), its national competitions' formats ([`nationals`]);
//! - 96/97's career params, which upstream plays every world with (D12);
//! - its rules ([`rules`]).

mod competitions;
mod continental_cups;
mod european_cups;
mod national_cups;
mod nationals;
mod records;
mod rules;
mod simulated_cups;
mod state_championships;
mod super_cups;

pub use european_cups::knockout_ids;
pub use national_cups::{CupRow, cup_rows};
pub use rules::{WORLD_2627_FACTS, WORLD_8485_FACTS, WorldFacts};

use openswos_competitions_json_resource::{CompetitionsFile, SymbolId};
use openswos_oracle::tables::{BakedWorld, DrawTables};
use openswos_poolplyr_resource::PoolFile;
use openswos_world_package_resource::{TEAMS_FOLDER, WorldPackage};

use crate::error::ExtractError;

/// The global team numbers there are, in upstream's worlds build (include/swos_types.h
/// `GLOBAL_TEAM_NUMBERS`, 2,000 without the worlds): past it, upstream halts (0x8F02).
pub const GLOBAL_TEAM_NUMBERS: u16 = 2560;

/// The world's leagues' file.
const LEAGUES: &str = "leagues.json";

/// The countries' file.
const COUNTRIES: &str = "countries.json";

/// What the completion takes from upstream.
#[derive(Debug, Clone, Copy)]
pub struct Upstream<'a> {
    /// What the world's baked install leaves.
    pub baked: &'a BakedWorld,
    /// Upstream's table of the world's cups ([`cup_rows`]).
    pub cup_rows: &'a [CupRow],
    /// The ids of its European knockouts' records ([`knockout_ids`]), none for none.
    pub knockouts: &'a [SymbolId],
    /// The draws' tables, read before the install (after which the oracle serves nothing
    /// else).
    pub draws: &'a DrawTables,
}

/// A world completed: its `download` over World 1996-97's committed package `base`, with the
/// rules, the European cups, the national cups and the national competitions its baked install
/// (`upstream`'s) leaves (its cups named by upstream's table of them), its facts upstream keeps
/// in code (`facts`), its own draws by upstream's tables, and its foreign players' `pool`,
/// unpacked.
///
/// # Errors
///
/// When the download has no leagues, `base` lacks a competition file the merge edits, a new
/// country has no roster, `cup_rows` and the baked cups disagree, a cup's country has no
/// table, or the tables lack what the world needs.
pub fn world(
    facts: &WorldFacts,
    base: &WorldPackage,
    download: &WorldPackage,
    upstream: &Upstream<'_>,
    pool: Option<PoolFile>,
) -> Result<WorldPackage, ExtractError> {
    let Upstream {
        baked,
        cup_rows,
        knockouts,
        draws: draw_tables,
    } = *upstream;
    let Some(CompetitionsFile::Leagues(world_leagues)) = download
        .competitions
        .get(LEAGUES)
        .map(|document| &document.file)
    else {
        return Err(ExtractError::NoCompetitionFile(LEAGUES));
    };
    let mut competitions = base.competitions.clone();
    competitions::merge(&mut competitions, world_leagues, &download.teams)?;
    european_cups::install(&mut competitions, &baked.league_phase_cups, &download.teams)?;
    let knockout_records = baked
        .europe_knockouts
        .as_ref()
        .map_or(&[][..], |knockouts| &knockouts.cups);
    european_cups::install_knockouts(
        &mut competitions,
        knockout_records,
        knockouts,
        &download.teams,
    )?;
    national_cups::install(&mut competitions, &baked.cups, cup_rows, &download.teams)?;
    if let Some((_, install)) = &baked.nationals {
        nationals::install_formats(&mut competitions, install)?;
    }
    keep_rostered(&mut competitions, download)?;
    let countries = competitions
        .values()
        .find_map(|document| match &document.file {
            CompetitionsFile::Countries(file) => Some(file),
            CompetitionsFile::Leagues(_)
            | CompetitionsFile::Cups(_)
            | CompetitionsFile::Tournaments(_)
            | CompetitionsFile::Playoffs(_)
            | CompetitionsFile::Qualifying(_)
            | CompetitionsFile::LeagueBlocks(_)
            | CompetitionsFile::Career(_)
            | CompetitionsFile::CountryCompetitions(_)
            | CompetitionsFile::SeedBuckets(_) => None,
        })
        .ok_or(ExtractError::NoCountries)?;
    // A world of no national teams of its own plays the compiled ones, as its install leaves
    // them (`WorldNationals_Install`), else 96/97's.
    let (national, national_teams) = match (&download.national_teams, &baked.nationals) {
        (Some(teams), _) => (None, Some(teams.clone())),
        (None, Some((_, install))) => {
            let (seasons, teams) = crate::national::national(&competitions, &install.national)?;
            (Some(seasons), Some(teams))
        }
        (None, None) => (None, base.national_teams.clone()),
    };
    let continental = crate::texts::continental_records(&competitions);
    let draws = crate::draws::draws(&competitions, draw_tables)?;
    let mut rules = rules::world(
        countries,
        &download.teams,
        baked,
        &base.rules,
        rules::WorldInputs {
            facts,
            continental,
            draws,
            knockouts,
            national,
        },
    )?;
    rules.national_cups = Some(national_cups::draws(&baked.cups, cup_rows));
    Ok(WorldPackage {
        identity: download.identity.clone(),
        manifest: download.manifest.clone(),
        teams: download.teams.clone(),
        competitions,
        national_teams,
        bteams: download.bteams.clone(),
        stadiums: download.stadiums.clone(),
        career_params: base.career_params.clone(),
        rules,
        pool,
        // Its first season's foreign clubs its European cups' lists (`Career_LoadWorldEuropeTmd`,
        // a component's), not 96/97's files.
        first_season: std::collections::BTreeMap::new(),
    })
}

/// Each country of `competitions` whose roster `download` lacks keeps none: a world of its own
/// countries (Europe 1984-85) carries none of 96/97's others, whose clubs no career of it loads
/// (its season's countries are its own: `World_SeasonCountries`).
fn keep_rostered(
    competitions: &mut std::collections::BTreeMap<
        String,
        openswos_competitions_json_resource::CompetitionsDocument,
    >,
    download: &WorldPackage,
) -> Result<(), ExtractError> {
    let Some(CompetitionsFile::Countries(file)) = competitions
        .get_mut(COUNTRIES)
        .map(|document| &mut document.file)
    else {
        return Err(ExtractError::NoCompetitionFile(COUNTRIES));
    };
    for country in &mut file.countries {
        let held = country.team_file.as_deref().is_some_and(|path| {
            path.strip_prefix(TEAMS_FOLDER)
                .and_then(|rest| rest.strip_prefix('/'))
                .is_some_and(|roster| download.teams.contains_key(roster))
        });
        if !held {
            country.team_file = None;
        }
    }
    Ok(())
}
